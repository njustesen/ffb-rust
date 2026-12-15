# Upstream merge (backlog §U1)

Upstream: `https://github.com/christerk/ffb`, branch `master`. A history-only clone for this work
lives at `D:/ffb_upstream` (not version-controlled here; re-create with
`git clone --no-checkout https://github.com/christerk/ffb.git D:/ffb_upstream`).

## U1.1 The base (2026-12-13)

**`ffb-java/ffb` derives from upstream `1888d61294e7a0fe0efd3bf0154c413a2a91c6a7`**
(2026-03-31, "Filter out config records with null entries as those result from unknown
skills/injuries e.g. from a different ruleset"), on upstream `master`, project version 3.2.0.
Upstream `master` was 875 commits further on 2026-12-13 (head `25e2eec3e`).

How it was found (`scripts/upstream_base.py`): the git blob of every `src/main` file of
`ffb-common` and `ffb-server` at our import commit `60ad6f0fd` (2026-06-01) against the tree of
each of the 1,219 upstream commits from 2025-10-01 to 2026-06-02. `1888d612` differs in 8 of
2,310 files; the next best commits differ in 9. At our HEAD 17 files differ, all listed below.

The earlier note that "our engine differs from `../ffb` in 66 server and 10 common files"
compared against a later upstream checkout; it is not a measure of local patches.

## Every local engine patch

As a patch series on the base: `ffb-java/upstream_patches/0001..0005` (built by
`scripts/upstream_patches.py`, branch `local-hooks` in `D:/ffb_upstream`). Base plus the series
equals our HEAD in every engine file (`upstream_base.py --list local-hooks` prints nothing).

| # | Kind | Files | What |
|---|---|---|---|
| 0001 | hook | `util/rng/Fortuna`, `DiceRoller` | `Fortuna.IDiceRoller` delegate (the seeded Xoshiro256** of the parity harness), `getCallCount()`; `DiceRoller` die probe behind `ffb.parityDebug` |
| 0002 | hook | `GameState` | step-chain depth guard (200) for MCTS rollouts; off unless `setStepDepthLimitEnabled(true)` on the thread, so the normal flow is unchanged |
| 0003 | debug | `mechanics/mixed/StatsMechanic` (common); bb2016 / bb2020 / bb2025 `StepApplyKickoffResult`, bb2025 `StepEndTurn`, `StepKickoffScatterRoll`, `StepGoForIt`, `StepPickUp`, `StepCatchScatterThrowIn`, mixed `StepPassBlock`, `StepSpectators`, `prayers/PlayerSelector` | stderr probes only, no state change and no die. Most are behind `ffb.parityDebug`, `FFB_TRACE` or `FFB_ET_TRACE`; four print unconditionally (bb2025 kick-off pitch invasion, kick-off scatter, pick-up, spectators). `StepPickUp` calls `getCallCount()`, which reads and rolls nothing |
| 0004 | upstream fix | bb2025 `foul/StepEndFouling` | imports the bb2025 `Move` generator where the base imports bb2020's: upstream `421834c89` (2026-04-17, "Reference correct generator") taken early. Upstream head has it, so the head oracle needs no switch; a FUMBBL server from before 2026-04-17 ran the bb2020 `Move` here (a revision point for U1.2) |
| 0005 | local, engine-neutral | `factory/DodgeModifierFactory` (common) | Prehensile Tail counted for the `DodgeContext`'s acting player instead of `game.getActingPlayer()`, 0 when there is none. All 13 engine sites (`StepMoveDodge` ×3 editions, `DivingTackleBehaviour` ×3, `UtilServerPlayerMove`) build the context from `game.getActingPlayer()`, so the engine path is unchanged; the harness's path finder asks for other players |

No other engine file differs. The merge (U1.4) rebases 0001-0003 and 0005 onto the upstream
head; 0004 drops out as already upstream.

## U1.2 The delta (2026-12-13)

Data: `docs/upstream/upstream_delta.csv` (one row per engine commit: hash, date, pom version, date
on master, subject, files, editions, mechanic, kind, limits, protocol, note; every row classified
from its diff, not its subject), `docs/upstream/UPSTREAM_DELTA_TABLES.md` (counts, behaviour and
game-option commits by mechanic in master order, every protocol change),
`docs/upstream/replay_builds_bb2025.csv` (per replay of the 791: start, finish, build bucket,
markers). Scripts that made them: `D:/ffb_scratch/u12/`.

**Upstream since the base:** 875 commits (223 merges, 146 of them empty). 420 touch the engine
(`ffb-server` / `ffb-common` `src/main`): behaviour 233, refactor 125, client-only 26, protocol
16, data 9, game-option 8, debug 3. By edition: bb2025 only 289 (197 behaviour), several
editions 34 (17), common 91 (15), bb2020 only 6 (4), bb2016 only 0. Biggest behaviour groups:
I'll Carry You 20 (WIP rows that flip back; port the net effect), command validation 14, Squig
Rage 13, re-roll dialogs 12, bomb 10, Dwarfen Grit / injury modification 9, optional roll
modifiers ~10, Dwarfen Wisdom 6, Bretonnian Pastries 7.

**Versions on master** (no tags after v2.2.1): 3.2.0 03-31 (base) · 3.2.1 04-03 · 3.2.2 04-04 ·
3.2.3 04-06 · 3.3.0 06-06 · 3.3.1 08-02 · 3.4.0 08-06 · 3.5.0 11-21, set back to 3.4.1 11-23 ·
3.5.0 12-02 · 3.6.0 12-04 · 3.6.1 12-12 (head).

### Which server played a replay

A `.ffbr` names no server version (`replayId`, `source`, `commandArray`: one `serverGameState`
whose `gameOptions` give only `rulesVersion`, then the syncs). The build shows in the protocol
vocabulary: the dialog `reRollModifierChoice` (upstream 10-23 merge `33cf474b3`) is in 85 of the
89 games started on 2026-11-21 at 09:47 or later and in none of the 691 finished before 09:00;
`dodgeBlockAlways` likewise (50 / 0). **FUMBBL deployed once inside the corpus window, on
2026-11-21 between 08:36 and 09:47.**

| bucket | games | played | upstream master it matches | stops |
|---|---|---|---|---|
| A | 3 | 2026-04-12 | 3.2.3 | (the three T4 TOUCHBACK games, upstream `e571c04ed` 04-03) |
| B | 1 | 2026-05-06 | 3.2.3 | |
| OLD | 691 | 11-13 to 11-21 08:36 | between 08-23 and 10-22 (best guess 09-09, `b53c68235`) | 283 (41 %) |
| STR | 7 | straddle the deploy | resumed on NEW | |
| NEW | 89 | 11-21 09:47 to 23:47 | 11-12 to 11-21 (3.4.0) | 58 (65 %) |

**Neither oracle point of the backlog is a build FUMBBL ran:** 3.2.0 is five months before OLD,
the head three weeks after NEW. Following the corpus to the whistle needs oracle points at about
09-09 (691 games) and 11-21 (89 games); the head then serves the Rust server only. This is the
U1.4 go / no-go question.

### The named limits and drifts mapped to commits

"matched": the diff introduces exactly that behaviour; "probable": it fits, not traced on a
replay.

| stop | upstream commit, date on master | verdict |
|---|---|---|
| K1 Foul Appearance in a blitz | `9519cdc3f` 08-23 (bb2025 StepEndMoving clears the defender at each move end) | probable |
| K2 | `778143d60`, `476352626` 06-19 | matched |
| K3 Ball & Chain | `2b9c0a9ee` 08-06: `InjuryTypeBallAndChain` rolls `new int[]{5,5}/*diceRoller.rollInjury()*/`, all editions, **still at head** (checked: head line 28) | probable; a debug leftover upstream, so a Java defect of the head oracle |
| K4 | `e2334d816` 07-18, `85d65415b` 07-28 (advancement counting) | probable; the out-of-turn part unmatched |
| K5 | `581341a53` 06-21, `ea244a6d7` 07-19 | matched |
| K6, K13 | none | unmatched |
| K7 | `02ec68aa9` 10-23 and follow-ups | matched for NEW; the 3 OLD "K7?" stops need a re-check |
| K8 | option GRAB_CANCELS_SIDESTEP_DURING_BLITZ `53edd9e15`/`ff9c4c237` 06-19 (default false), default flipped back `e707f646b` 12-09 | matched: a game option, head behaves as 3.2.0 |
| K10 | `5f87cd7f6`, `87b9fb036` 07-07; `5f36d8db7` 12-09 removes Team Captain saving | matched: three states (3.2.0, replay builds, head) |
| K11 | `666d08759`, `e9f17d18a` 11-04 | matched (NEW only) |
| K12 | none | unmatched |
| K14 Swoop | none | **not a version difference**: 3.2.0's SwoopBehaviour already does this; look at the follower's CLIENT_SWOOP answer |
| K15 | none | unmatched |
| K16 | `2a460b85d` 04-06 | matched |
| K17 | `c090a6396`, `c512d46f4` 07-18/20; option ENABLE_GETTING_EVEN | matched |
| K18 | none | unmatched (timeout enforcement: probably FUMBBL-side) |
| K19 | `6de4a3ebb` 06-09 and follow-ups | matched |
| K20 | `beeff0090`, `1a9a8aba5` 10-23 | matched (NEW only) |
| T4 TOUCHBACK (3) | `e571c04ed` 04-03 | matched: exactly the three April games |
| T2 / T3 / T4 others | see the csv `limits` column | mostly probable; T3 Solid Defence, Dedicated Fans, T2 FIRST_MOVE_FURIOUS_OUTBURST, T4 BLOCK_CHAINSAW unmatched |

Drifts: D1 `ea244a6d7`, D3 (re-roll modifier dialog) 10-23 merge, D6 `58555bf7e`, D8
`8d971ca81`, D9 `f6129738a`, D10 `bc130db9d`, D13 `666d08759`, D16 `61df45fe6`/`89c9e67de`
matched; D7, D11, D15 probable; D2, D4, D5, D12, D14 unmatched.

### Protocol changes (for U1.7, the Swing client)

New dialog `reRollModifierChoice` with `CLIENT_RE_ROLL_MODIFIER_CHOICE` (fields
`modifierCombinations`, DialogSkillUse `messageArray`); re-roll property LEADER / DRIVE_BONUS,
new ReRollSources, DialogId RE_ROLL_FALLBACK, `reRollForTargetsProperties`;
`ClientCommandApothecaryChoice` reshaped (playerId + `choiceNewInjury`); `ClientCommandJoin` and
`JoinReplay` gain `protocolVersion`, `clientName`, `clientVersion` (10-27); new turn modes
(DWARFEN_WISDOM, PLACE_CARRIED_PLAYER, DUMP_OFF_PASS_BLOCK), inducement types, model-change ids
and game options. Whether a 3.2.0 Swing client can still join and play on a head server (the
join command gained fields; the new dialogs it cannot show) is to be tried in U1.7, not assumed.

## U1.4 The series on the head (started 2026-12-14)

The patch series applied onto upstream head `25e2eec3e` (2026-12-13, 3.6.1), branch `u14-head`
of the upstream clone `D:/ffb_upstream` (worktree `D:/ffb_scratch/u14_head`):

| patch | on the head |
|---|---|
| 0001 RNG hook | applied cleanly (`dcf2a32aa`) |
| 0002 depth guard | conflict in `GameState.startNextStep`: upstream moved step execution into `StepExecutor`, an iterative do/while (no recursion). Resolved by keeping the guard's API and wrapping the one `stepExecutor.startNextStep()` call (`afa67e16a`). On the head the guard counts nested entries only, so it is nominal; it serves only the MCTS rollouts (out of scope) and keeps ffb-ai compiling. |
| 0003 debug probes | conflicts in bb2025 `StepPickUp` and `StepCatchScatterThrowIn` (upstream rewrote both for the modifier-choice dialogs); upstream's code kept, those two files lose their probes (`a17629391`). Debug output only. |
| 0004 upstream `421834c89` | not applied: the head contains it. |
| 0005 Prehensile Tail | applied cleanly (`2460697ca`). Still engine-neutral on the head: every `DodgeContext` site, the new bb2025 `DodgeModifierSelectionService` and `OptionalDodgeModifierService` callers included (`StepMoveDodge`, `StepJump`, `DivingTackleBehaviour`, `UtilServerPlayerMove.minimumRollDodgePreview`), passes `game.getActingPlayer()`. |

Not compiled yet. Next: build the head jar under its own name (`ffb-ai-head.jar`, never the
in-repo or cert jar), the harness (`ffb-ai`) compiled against it, then the measurement.

## U1.5 groups 6-12

Bomb, dwarfen grit, pass block, catch, bretonnian pastries, jump, dwarfen wisdom (agent, own
worktree, 12-14). Switches in their own block of `server_revision.rs` (`SWITCHES` rows and `sw`
consts marked "§U1.5 groups 6-12"). One switch per behaviour as it stands at the oracle point
that ships it; all of these ship by 0909 (`b53c68235`), so `ServerRevision::at("0909")` and later
turn them on, 3.2.0 (the default) keeps them off.

### Bomb (10 rows)

| switch (master date) | rows | 3.2.0 / 0909 Java | Rust | tests (base side / switch side) |
|---|---|---|---|---|
| `BOMB_RECHECK_EXPLODE_SKILL` (04-02) | n17 | 0909 `bb2025/special/StepRecheckExplodeSkill.java` (new), `generator/bb2025/Bomb.java` RECHECK_EXPLODE_SKILL after the bounce, `StepInitBomb.java` publishes SKIP=false on a bounce onto a player | new `step/bb2025/special/step_recheck_explode_skill.rs` (StepId::RecheckExplodeSkill, StepParameter::Skip), `generator/bb2025/bomb.rs`, `step_init_bomb.rs` | `bomb.rs` 5-step base / `from_the_recheck_switch_bomb_rechecks_kaboom_after_the_bounce`; `step_init_bomb.rs` `a_bomb_caught_on_the_bounce_..._no_skip` / `from_the_recheck_switch_..._publishes_skip_false`; 6 step tests |
| `BOMB_BALL_AND_CHAIN_NO_ARMOUR_ROLL` (04-07) | n28 | 3.2.0 `InjuryTypeBombWithModifier.java:36-37` always rolls; 0909 `AbstractInjuryTypeBombWithModifier.java:35-43` skips for placedProneCausesInjuryRoll | `injury_type_bomb_with_modifier{,_for_spp}.rs` | `ball_and_chain_skips_the_armour_roll_from_the_switch_on` (both sides in one test) |
| `BOMB_SEND_TO_BOX_TURN_OF_BOMBARDIER` (07-20) | n161 | `UtilServerInjury.evaluateInjuryContext` sendToBoxTurn | `util_server_injury.rs::send_to_box_turn_data` | `a_bomb_turn_sends_to_the_box_at_the_bombardier_teams_turn` |
| `BOMB_END_RESTORES_BOMBER_BASE` (08-02) | n160, n186 (n185 reverted by n186) | mixed `StepEndBomb` (bb2020: base + active; bb2025 copy: base only) | `step/mixed/special/step_end_bomb.rs` | `the_intercepted_bombers_base_is_restored_from_the_switch_on` |
| `BOMB_TURNOVER_WHEN_DOWN` (08-06) | n179, n180, n181 | 0909 `DropPlayerFromBombCommand.java:47-53`, `bb2025/StepSpecialEffect.java:177,196-200,213-225`, `generator/bb2025/SpecialEffect.java:28-29`, `bb2025/StepSteadyFooting.java:81-83,223-225` | `drop_player_from_bomb_command.rs` (`causes_turnover`), bb2025 `step_special_effect.rs` (`causes_turnover`, BOMB out of the end-turn check), `generator/bb2025/special_effect.rs` (REVERT_END_TURN=false), bb2025 `step_steady_footing.rs` (`revert_end_turn`) | `from_the_switch_a_downed_acting_team_player_raises_the_turnover`, `from_the_switch_the_bomb_turnover_moves_into_the_drop_command` (base: `bomb_original_bombardier_is_same_as_player_and_option_disabled_suppresses_end_turn`, pinned to base), `from_the_switch_steady_footing_does_not_revert_the_turnover`, `from_the_switch_revert_end_turn_false_keeps_the_turnover` |

n128 (bomb injuries modification-aware + bomb victims in a DropPlayerContext) is ported with the
dwarfen grit group: it only matters through a defender-side modification (Dwarfen Grit) and
needs the SpecialEffect sequence's HANDLE_DROP_PLAYER_CONTEXT of n127.

### Dwarfen grit (10 rows) -- started, NOT done

| switch (master date) | rows | 0909 Java | Rust | tests |
|---|---|---|---|---|
| `DWARFEN_GRIT` (07-06, end state `c4f069a34`) | n54, n121 (n120's validity set superseded by n121's validForAllInjuryTypes) | `skill/bb2025/special/DwarfenGrit.java`, `injury/modification/bb2025/DwarfenGritModification.java`, `InjuryContextModification.isValidType` / `appliesToDefender`, `ModificationAwareInjuryTypeServer.java:36-63` (defender branch), `bb2025/shared/StepHandleDropPlayerContext.java:134-140` (dialog to the defender) | `SkillId::DwarfenGrit` + `SkillFactory::UPSTREAM_SKILL_NAMES` (same shape as groups 1-5, resolved at the loading revision; `LoadingRevision::set` in runner.rs / tape.rs, identical lines to groups 1-5), `injury/modification/bb2025/dwarfen_grit_modification.rs`, `applies_to_defender` on the trait, `modification_aware_injury_type_server.rs`, bb2025 `step_handle_drop_player_context.rs` | `dwarfen_grit_resolves_only_from_its_switch_on`, `only_a_rolled_broken_armour_is_re_rolled`, `a_broken_armour_offers_the_defenders_dwarfen_grit_from_the_switch_on`, `a_dwarfen_grit_re_roll_asks_the_defenders_coach_from_the_switch_on` |

Left for this group (one more switch, master 07-06): n120 / n122 / n123 / n124 / n125 / n127 /
n128 / n129 / n130 -- InjuryTypeDropDodge(ForSpp), DropGFI, DropJump, KegHit, TTMLanding,
TTMHitPlayer(ForSpp), Fireball, BombWithModifier(ForSpp), Sabotaged made modification-aware
(same dice without a Dwarfen Grit), and the bb2025 routing through a DropPlayerContext +
HANDLE_DROP_PLAYER_CONTEXT: StepRightStuff (RightStuffCommand replaced), StepInitScatterPlayer
(DropPlayerCommand replaced), StepSpecialEffect fireball + bomb, StepDropFallingPlayers'
attacker injury; generators ThrowTeamMate, ScatterPlayer, SpecialEffect, Block, BlitzBlock gain
HANDLE_DROP_PLAYER_CONTEXT after STEADY_FOOTING (step and model-change order change on every
attacker-down block at 0909). Until then Dwarfen Grit fires only for injury types that were
modification-aware at 3.2.0 (Block, Foul, Chainsaw, Stab, ...). Related rows of other groups the
full grit behaviour needs: n119 (bb2025 StepFallDown publishes DROP_PLAYER_CONTEXT, "drop player
context") and n204 (dialog to `fAttackerId`, "injury modifier prompt").

### Both groups: notes

Bomb, not ported: 0909 StepInitBomb's `outOfBounds` JSON field (Rust's `json_fields` has no game
access; no behaviour). Checkers: `check_generator_ports.py` drops `is_on(..sw::..)` blocks (the
other U1.5 agent's change, taken over verbatim); `check_step_parameters.py` gains
`UPSTREAM_CLASS_KEYS` for keys a switch adds to one class only (SKIP on StepInitBomb,
REVERT_END_TURN on StepSteadyFooting). Merged with branch `u15` (groups 1-5): the ILL_CARRY_YOU
row sits at its master date (07-19) between DWARFEN_GRIT and BOMB_SEND_TO_BOX_TURN_OF_BOMBARDIER.

## U1.5 groups 1-5 (started 2026-12-14)

Switches in `crates/ffb-model/src/model/server_revision.rs`, block "§U1.5 groups 1-5". 3.2.0
stays the default of parity and tapes; every switch-gated statement is dead at the base.

### Group 1: I'll Carry You (20 rows)

One switch, **`ILL_CARRY_YOU`** (`17ae749fd`, 2026-07-19 on master): the WIP rows between the
first commit and 0909 flip ONCE_PER_TURN / ONCE_PER_HALF and back; no oracle ran them, so they are
ticked with this switch. The mechanic is identical at 0909, 1121 and the head (`git diff
b53c68235 25e2eec3e` on StepIllCarryYou, StepPlaceCarriedPlayer, the IllCarryYou and
CarriedPlayerScatter generators, the skill and CarriedPlayer is empty; the one bb2025
EndPlayerAction change between them is Steady Footing, `d2e1502ec`, another group).

| behaviour (Java at 0909 `b53c68235`) | Rust | 3.2.0 side |
|---|---|---|
| skill `IllCarryYou` (ffb-common skill/bb2025/IllCarryYou.java), property `canCarryPartner` | `SkillId::IllCarryYou`; the name resolves only while the loaded data's revision has the switch (`skill_factory.rs` UPSTREAM_SKILL_NAMES, `LoadingRevision`) | no such skill: name unknown, as 3.2.0 |
| `CarriedPlayer` model, `FieldModel` observer | `model/carried_player.rs`, `FieldModel.carried_player` | field stays `None` |
| `ActingPlayer.initialAdjacentPartnerIds` (ActingPlayer.java:513-526, JSON :567/:614) | `acting_player.rs`; JSON key written/read only under the switch | key absent |
| StepInitSelecting :144 (partners at selection), :153-200 (undo on deselect), :435-452 (CLIENT_USE_SKILL) | `bb2025/shared/step_init_selecting.rs` gated arms | 3.2.0 StepInitSelecting |
| StepInitMoving :318-325 | `bb2025/move_/step_init_moving.rs` | 3.2.0 StepInitMoving |
| StepSelectBlitzTarget :154-160, :236-239 | `bb2025/step_select_blitz_target.rs` | 3.2.0 file |
| StepIllCarryYou (whole class) | `step/bb2025/step_ill_carry_you.rs` (new) | step absent |
| StepPlaceCarriedPlayer (whole class) | `step/bb2025/step_place_carried_player.rs` (new); `StepOutcome.ordered` keeps Java's interleaved pushSequence / publishParameter order (scatterCarriedPlayer) | step absent |
| generators IllCarryYou, CarriedPlayerScatter | `generator/bb2025/ill_carry_you.rs`, `carried_player_scatter.rs` | absent |
| generator bb2025 EndPlayerAction :25-27 (PLACE_CARRIED_PLAYER, APOTHECARY CROWD_PUSH, CATCH_SCATTER_THROW_IN first) | `generator/bb2025/end_player_action.rs`, `EndPlayerActionParams.revision` | 3.2.0 EndPlayerAction (11 steps) |
| StepInit/End/DispatchScatterPlayer IS_CARRIED_PLAYER | `bb2025/ttm/*` gated | key never published |
| UtilServerGame.undoPickUpPartner :237-250 | `util/util_server_game.rs` | unused |
| game option `carriedPlayerBouncesFromCarrier` (default false) | `CARRIED_PLAYER_BOUNCES_FROM_CARRIER` | option only (Java default) |
| TurnMode PLACE_CARRIED_PLAYER, PlayerChoiceMode / SkillUse ILL_CARRY_YOU | enums | unused |

Tests: base side and switch side per step (step_ill_carry_you 7, step_place_carried_player 7,
generators 2, end_player_action `ill_carry_you_prepends_place_carried_player` base 11 v 0909 14,
skill_factory `ill_carry_you_resolves_only_from_its_switch_on`, carried_player 3, server_revision
`oracle_points_resolve_by_name_and_commit_to_their_master_date`).

`Game::new` runs the NEWEST revision (U1.3), so the existing unit tests of the steps that push
the bb2025 EndPlayerAction (end blocking / fouling / passing ×2 / punt / selecting / furious
outburst / end TTM / end bomb, 9 files) now pin their test game to `ServerRevision::base()`:
they assert the 3.2.0 sequence they cite. The next groups will meet the same: a test asserting
3.2.0 behaviour pins the base.

Checkers: `check_generator_ports.py` now drops a Rust `if ..is_on(..sw::..) {..}` block before
comparing (the in-repo Java is 3.2.0): 77 equal, 0 differ. `check_step_parameters.py`:
IS_CARRIED_PLAYER listed as an upstream key (`UPSTREAM_KEYS`), no new row. Skill behaviours 0
differ; skill properties 0/0. Tracker: 0 `○` / 0 `~` (missing 0, found 0).

Harness: `ffb-parity` (`runner.rs`) and `tape.rs` set `LoadingRevision` from the game's revision
while they read the data, so a 0909 game reads `I'll Carry You` and the partner ids.

Acceptance replays: the 88 rows of `docs/upstream/U14_FIXED_BY_BUILD.txt` were replayed with the
Rust `tape_replay` at each tape's own meta revision (`b53c68235` / `e078d7989` now resolve as
oracle points): **0 / 88 OK**, and none gets past loading its init state: 84 stop on `unknown
step id dwarfenWisdom` (the 0909/1121 stack holds StepDwarfenWisdom, U1.5 group 12) and 4 on
`prayer "Blessing of Nuffle" unknown in Bb2025` (an upstream prayer). Nothing in them is an
I'll Carry You stop; they measure the later groups. The group is accepted by its unit tests and
the base gate.
Base revision unchanged: the 10-matchup strict gate (`--mask 0x1F --n 3`, bb2025 human / vampire
/ ogre / dwarf:elf, bb2020 and bb2016 human / vampire / ogre, in-repo jar) is 30/30 on parity,
reports, events and stack (seeds 1199934-1199968); `cargo test --workspace` green. Smoke at the
0909 / 1121 oracle points: not run for this group; a game there still meets every later group's
change (the tapes above stop on Dwarfen Wisdom before the first turn).

Not ported here (protocol, U1.7): the model change `actingPlayerSetInitialAdjacentPartnerIds` to
the Swing client, and a `ClientCommand` for the PLACE_CARRIED_PLAYER square (the Rust action is
`Action::PlaceCarriedPlayerSquare`).

## U1.5 groups 2-5 (started 2026-12-14)

Same switch block as group 1. Every switch here only refuses a client command (or trims a
malformed move path), so a legal game at any revision plays the same; the switch side is
reached only by commands a normal client does not send.

### Group 2: command validation (14 rows, plus TurnActionLimitService and OfferedSkillService)

Engine steps do not see the sender: sender checks (`checkCommandIsFrom…`) live in the ffb-server
bridge (`server_command_handler_factory.rs`), which tapes and parity do not use.

| switch (end-state commit, master) | first oracle point | rows | Java 3.2.0 → upstream | Rust |
|---|---|---|---|---|
| `PASS_RANGE_GUARD` (`1a45f7b3e`, 07-18) | 0909 | n137 | mixed StepInitPassing CLIENT_PASS sets the model unconditionally → `PassRangeService.isInRange` first, else ignored | `mechanic/pass_range_service.rs` (new); `mixed/pass/step_init_passing.rs` guarded `Action::Pass` arm |
| `TTM_DUPLICATE_GUARD` (`948263e57`, 07-26) | 0909 | n170, n173 | bb2025 StepInitThrowTeamMate re-takes the thrown player on every CLIENT_THROW_TEAM_MATE → a known thrown player keeps; a PICKED_UP one is SKIP_STEP | `bb2025/ttm/step_init_throw_team_mate.rs` guarded arm |
| `END_TURN_COMMAND_VALIDATOR` (`546c2fbcc`, 09-04) | 0909 | n209, n221 | StepSetup / StepApplyKickoffResult / StepSwarming take any CLIENT_END_TURN → `EndTurnCommandValidator` (expected turn modes per step; the command's mode must match) | `step/end_turn_command_validator.rs` (new); bridge `end_turn_rejected_by_validator` (the turn mode rides on the wire command only). StepDwarfenWisdom is group 12 |
| `TRIM_UNSAFE_MOVE_STACK` (`e9cb1348a`, 09-06) | 0909 | n218, n228, n229 | bb2025 StepInitMoving / StepInitSelecting take a CLIENT_MOVE / CLIENT_BLITZ_MOVE path whole → `trimUnsafeMoveStack` (first square adjacent or a valid flagged jump, cut before the first later dodge / rush / non-adjacent square); StepInitMoving goes to its end label on an emptied stack | `UtilServerPlayerMove::trim_unsafe_move_stack` (0909 form: `turnMode == PASS_BLOCK`, the head's `isPassBlock()` is the dump-off group); `StepInitMoving.move_stack_emptied`; StepInitSelecting `trimmed_path` |
| `TURN_ACTION_LIMIT` (`49b73d029`, 10-27) | 1121 | n288 | no server check of once-per-turn actions → `TurnActionLimitService.isActionAvailable` in bb2025 StepInitSelecting (CLIENT_ACTING_PLAYER, CLIENT_PASS, CLIENT_HAND_OVER, CLIENT_THROW_TEAM_MATE replacing `!ttmUsed \|\| kicked`) and the CLIENT_ACTING_PLAYER arms of StepInitMoving / Blocking / Fouling / Punt / ThrowTeamMate (SKIP_STEP), StepInitMoving CLIENT_THROW_TEAM_MATE | `util/turn_action_limit_service.rs` (new) |
| `FEEDING_VICTIM_SERVICE` (`44dd0f5b7`, 11-14) | 1121 | n342 | bb2025 StepInitFeeding bites any named team-mate / opponent → only a victim of `FeedingVictimService.findVictims`, else unhandled | `util/feeding_victim_service.rs` (new; the offer list uses it at every revision, it is 3.2.0's inline list moved) |
| `APOTHECARY_SENDER` (`22a925262`, 12-05) | u14head | n382, n383, n386 | bb2025 StepApothecary / StepApothecaryMultiple take apothecary, inducement and regeneration re-roll / skill answers from either coach → only the injured team's coach | bridge `apothecary_answer_reaches_step`: base lets either coach through (the bridge's addressee filter was a deviation there), the switch keeps the addressee |
| `SWOOP_ANSWER` (`1a1594a2e`, 12-09) | u14head | n402 | bb2025 StepSwoop takes any CLIENT_USE_SKILL → once, for an offered skill (`OfferedSkillService`), from the current player | `bb2025/ttm/step_swoop.rs`; `util/offered_skill_service.rs` (new, `isOffered` + `offeringPlayerId`). The current-player part is the bridge's addressee filter |
| `BLOCK_COMMAND_VALIDATOR` (`dbf7c0891`, 12-12) | u14head | n416 | CLIENT_BLOCK naming the acting player is taken → ignored (`BlockCommandValidator`) in StepInitSelecting / StepInitMoving / StepInitBlocking of the three editions | `step/block_command_validator.rs` (new), a `refuses` check heading the 9 steps' `handle_command` (Block / BlockKind / Stab) |

Tests (base side and switch side each): `step_init_passing` 2, `step_init_throw_team_mate` 2,
server `base_setup_and_swarming_take_any_end_turn` / `the_end_turn_command_validator_checks_the_turn_modes`,
`end_turn_command_validator` 2, `util_server_player_move` trim 3, bb2025 `step_init_moving`
`base_a_move_path_is_taken_whole` / `trim_unsafe_move_stack_ends_the_move_on_an_emptied_path`,
`turn_action_limit_service` 3, bb2025 `step_init_blocking` `turn_action_limit_skips_a_used_action_switch` /
`block_command_validator_refuses_a_self_block`, bb2025 `step_init_feeding`
`base_a_feed_choice_takes_any_team_mate` / `feeding_victim_service_refuses_a_victim_not_offered`,
server `apothecary_answers_follow_the_sender_switch`, `offered_skill_service` 1, bb2025 `step_swoop`
`swoop_answer_is_taken_once_and_only_for_the_offered_skill` (two older StepSwoop tests that answer
without a dialog pin the base), `block_command_validator` 1, `pass_range_service` 2.

Not ported in this group: n271 `d47bab219` (refactor row, master 10-23), the OfferedSkillService
checks in AbstractStepWithReRoll (all editions), StepCatchScatterThrowIn (bb2020 + bb2025) and the
bb2025 JumpUp / Jump / Dodge / PickUp / Catch modifier choices, with `hasUnused` and
`isOfferedModifierOption`. They read DialogReRollModifierChoiceParameter, which arrives with the
optional roll modifier group (5), so they belong with it; the service itself (`isOffered`,
`offeringPlayerId`) is in, for StepSwoop.

Checkers: generator ports 77 equal / 0 differ; step parameters no new row; skill behaviours 0
differ; skill properties 0/0; tracker 0 `○` / 0 `~` (missing 0, found 0). Base revision
unchanged: the 10-matchup strict gate (`--mask 0x1F --n 3`, in-repo jar) is 30/30 on parity,
reports, events and stack (seeds 1200026-1200055); `cargo test --workspace` green.

Groups 3-5 (squig rage, re-roll dialogs, optional roll modifiers): see the section "U1.5 groups squig rage, re-roll dialogs, optional roll modifiers" below.

## U1.5 groups wisdom, prayers, grit, pass block, catch, pastries, jump (2026-12-14)

Agent `u15d`, own worktree. Switches in `server_revision.rs`, rows marked "§U1.5 groups
wisdom-prayers-grit", interleaved by master date with the other blocks (merged with `u15` at
`6387f61a9`: END_TURN_COMMAND_VALIDATOR and TRIM_UNSAFE_MOVE_STACK sit before the 10-25 rows,
FEEDING_VICTIM_SERVICE (n342) before THROW_A_ROCK_SINGLE_INJURY (n343) on 11-14). `sw` consts
in their own block. Test `wisdom_and_prayer_switches_by_oracle_point` pins each to its oracle
point.

### Dwarfen wisdom (rows n58, n59, n60, n68, n84, n286)

| switch (end-state commit, master) | first oracle | Java 3.2.0 → upstream | Rust | tests |
|---|---|---|---|---|
| `DWARFEN_WISDOM` (`cddbe82fd`, 06-09; PR #251 merged `dd87f2817`) | 0909 | no such step / inducements → bb2025 `kickoff/StepDwarfenWisdom.java` (0909, whole class), `generator/bb2025/Kickoff.java:34-35` (two DWARFEN_WISDOM after the SETUPs, HANDLE_RECEIVING_TEAM false/true), `InducementCollection` josefBugman / bugmansXXXXXX (ADD_TO_KO_RECOVERY) / dwarfenWisdom (RESETUP_D3_PLAYERS), `StepBuyInducements` replaces a bought Josef Bugman, TurnMode / PlayerChoiceMode DWARFEN_WISDOM, `ReportDwarfenWisdomRoll`, options `inducementJosefBugmanCost/Max` | new `step/bb2025/kickoff/step_dwarfen_wisdom.rs` (StepId::DwarfenWisdom, factory id `dwarfenWisdom`), `sequences::apply_dwarfen_wisdom` (driver opening kickoff, StepBuyInducements leave, bb2025 StepEndTurn kickoff), `inducement_collection.rs::new_at`, `step_buy_inducements.rs::replace_bugman_inducement`, `usage.rs`, `turn.rs`, `player_choice_mode.rs`, `report_dwarfen_wisdom_roll.rs`, `game_option_*`; ffb-server placement mode `DwarfenWisdom` + BY_MODE; client state mapping (ClientStateFactory 0909 :355-361) | `step_dwarfen_wisdom` 6 (no inducement → NEXT_STEP no die; declined dialog; full re-setup flow 0909 v 1121; validDwarfenWisdom; JSON; end turn v validator), `dwarfen_wisdom_follows_the_setups_from_its_switch_on` (base none / 0909 two / bb2020 none), `a_bought_josef_bugman_is_replaced_from_the_dwarfen_wisdom_switch_on`, inducement collection, report JSON |
| `DWARFEN_WISDOM_REACTIVATE` (`edddf92a1`, 10-25) | 1121 | `leave` :273-276 reactivates the eligible, unchosen, locked players | `step_dwarfen_wisdom.rs::leave` | `the_re_setup_reactivates_locked_players_only_from_its_switch` |

With u15's `END_TURN_COMMAND_VALIDATOR`: StepDwarfenWisdom's CLIENT_END_TURN is the sender test only
before it (`cddbe82fd` :116, any turn mode) and `EndTurnCommandValidator(DWARFEN_WISDOM)` from it
(`546c2fbcc` :117); `EndTurnCommandValidator::expected_turn_modes` lists the step, and the step
applies the same test for engine-only callers (`an_end_turn_outside_the_re_setup_is_ignored_from_the_validator_switch`).
Not ported: `ClientStateDwarfenWisdom` (the GUI client maps the mode to WaitForSetup / none);
`setPlayerCoordinates` from the end-turn command (no Rust step applies it; the bridge sends the
placements as setup commands); Bugman's XXXXXX's KO recovery in bb2025 StepEndTurn (`f25ace7e0`,
inducements row n82, other group): the ADD_TO_KO_RECOVERY usage exists, nothing reads it yet.

### Prayers (rows n16, n24, n284, n287, n343)

| switch (commit, master) | first oracle | Java 3.2.0 → upstream | Rust | tests |
|---|---|---|---|---|
| `PRAYER_BLESSING_OF_NUFFLE` (`44a4a49ff`, 04-01) | 0909 | bb2025 prayer 8 BLESSED_STATUE_OF_NUFFLE (dialog) → BLESSING_OF_NUFFLE "Blessing of Nuffle" (`RandomSelectionPrayerHandler`, one random player gains Pro), plus a hard-coded roll 8 in StepPrayers | `prayer.rs` BLESSING_OF_NUFFLE + `Prayer::ALL` (VALUES keeps the 3.2.0 16), `prayers.rs::new_at` (table at the loading revision, data/prayers/bb2025_prayers.json unchanged), `prayer_factory` `initialize_at`, `BlessingOfNuffleHandler` in `blessed_statue_of_nuffle_handler.rs`, both handler factories, model change Pro | `roll_8_follows_the_blessing_of_nuffle_switch`, prayer factory at LoadingRevision 0909, `blessing_tests`, handler factory count |
| `PRAYER_ROLL_NOT_HARD_CODED` (`c94dc4f2b`, 04-04) | 0909 | the debug roll 8 removed | `step_prayers.rs` `hard_coded_roll_8` only between the two switches | `the_hard_coded_roll_8_lives_between_its_two_commits` |
| `PRAYER_COST_ZERO_SKIPS` (`5a4bee139`, 10-25) | 1121 | bb2025 StepPrayers divides by INDUCEMENT_PRAYERS_COST → 0 prayers at cost 0 | bb2025 `start/step_prayers.rs` | `a_zero_prayer_cost_grants_nothing_from_its_switch_on` |
| `PRAYER_COST_ZERO_SKIPS_BB2020` (`5ba9f662b`, 10-25) | 1121 | the same, bb2020 StepPrayers :65 | `bb2020/step_prayers.rs` | bb2020 twin test |
| `THROW_A_ROCK_SINGLE_INJURY` (`73a2da642`, 11-14) | 1121 | generator bb2025 ThrowARock pushes APOTHECARY(DEFENDER) + CATCH_SCATTER_THROW_IN → ends at PLACE_BALL | `generator/bb2025/throw_a_rock.rs` (`ThrowARockParams.server_revision`) | base 6 steps / 1121 4 steps |

### Dwarfen grit, pass block, catch, bretonnian pastries, jump: not done

Dwarfen grit stays as the g6-12 record above describes (the skill and the modification-aware
defender branch are in; the remaining injury types and the DropPlayerContext routing are not).
Pass block, catch, pastries and jump are not started.

### Acceptance replays (88 tapes of `U14_FIXED_BY_BUILD.txt`, merged tree)

Rust `tape_replay` at each tape's meta revision: **1 / 88 OK** (1965242, 0909, 1245 commands to
the whistle; before: 0 / 88, all stopping while loading on `dwarfenWisdom` / "Blessing of
Nuffle"). Every tape now loads and plays; the first stop of each failing one, classified by
dumping the Java oracle's state (the matching `ffb-ai-u14-*-f2.jar`, TapeReplay
`FFB_TAPE_DUMP_AT`) and Rust's at the stopping command and diffing:

| first stop | tapes | upstream (group) |
|---|---|---|
| Leader skill not marked used after the setups (bb2025 StepMasterChef marks every unused Leader used) | 50 (12 of 1121, 38 of 0909), all at the first kick-off | `ea244a6d7` n155, "leader / team captain re-roll" |
| an acting player Rust keeps at a turn start where Java has none (Really Stupid / Projectile Vomit / TTM big guys) | 5 (1966087, 1963770, 1965310, 1965407, 1965795) | not identified |
| acting player's used Break Tackle / Fury / Unchannelled differ | 3 (1966074, 1966143, 1966148) | optional roll modifiers (group 5) likely |
| a defender id Rust keeps during selectBlitzTarget / betweenTurns | 4 (1966131, 1964371, 1963780, 1965634) | not identified |
| move tracks: the jump flag of a square (`001` v `000`) | 5 (1964442, 1964529, 1965137, 1965611, 1965897) | jump (this record's group, not done) |
| one die more or fewer at an equal or near state | 6 (1965471, 1965767, 1966058, 1963945, 1964661, 1965221) | not identified |
| player results (completions, casualties, SPP, turns played) | 5 (1963991, 1964342, 1964851, 1963722, 1966068) | not identified |
| turn-data flags | 2 (1964000, 1964507) | not identified |
| a temporary "Getting Even" enhancement only in Rust | 2 (1965288, 1965529) | not identified |
| other single fields (weather 1963849, prone v standing 1963977, prone v reserve 1966002, ball square 1966067, kick-off numbers 1966069) | 5 | not identified |

The Leader row alone unblocks 50 of the 87; it is not in this record's groups.

### Checks

Checkers equal to `u15` (`6387f61a9`): generator ports 77 equal / 0 differ; step parameters
249 lines, no new row; skill behaviours 0 differ; skill properties 0/0; tracker 0 `○` / 0 `~`.
`cargo test --workspace` green on the merged tree. Base gate on the merged tree (`--mask 0x1F
--n 3`, 10 matchups, in-repo jar): 30/30 on parity, reports, events and stack (seeds
1200092-1200121). ffb-model tests that used `dwarfenWisdom` as the example of an unknown newer
server name now use another name; ReportId has 165 constants.

## U1.5 groups squig rage, re-roll dialogs, optional roll modifiers (started 2026-12-14)

### Group 3: squig rage (14 rows)

One switch, **`SQUIG_RAGE`** (end state `9946dfdfd`, 2026-12-13 on master; first commit
`d97d0232f` 11-18). Oracle point: **u14head** only (`d97d0232f` is not an ancestor of 1121
`e078d7989`); 1121 and 0909 have neither skill. The rows between d97d0232f and the end state
(47f456de4 shared-code split, 846e1a8c0 / 55c538e13 / 51da3975b / 798d53405 declared-action
change, a68cef3e7 Ball & Chain follow-up, e38ee4ad1 dice decorations, e3198551a stalling,
4c566ffa4 Old Pro / Savage Mauling) are one feature never shipped in between, so they share the
switch. Java references below are the head files (`D:/ffb_scratch/u14_head`).

| behaviour (head Java) | Rust | 3.2.0 side |
|---|---|---|
| skills `SquigRage` (TRAIT, `requiresRageRollBeforeDeclaringAction`), `SquigRestraint` (TRAIT, `preventsRageRollOfNearbyTeamMates`), ffb-common skill/bb2025 | `SkillId::SquigRage` / `SquigRestraint`, `UPSTREAM_SKILL_NAMES` (resolved at the loading revision), named properties; client confusion text "flies into a rage" | names unknown |
| `util/bb2025/SquigRageService` (whole class) | `ffb-mechanics/src/bb2025/squig_rage_service.rs` (new; needs `GameMechanic.isBlockActionAllowed`), `find_standing_players` (UtilPlayer.findStandingPlayers :217-223) | unused |
| `GameMechanic` hooks `isActivationWithoutDeclaredAction`, `remainsProneWhenDeactivated`, `actionForChangingDeclaredAction` (bb2025 overrides) | `game_mechanic.rs` trait defaults + `bb2025/game_mechanic.rs` | defaults false / None |
| `PlayerAction.SQUIG_RAGE` (forceDispatch), `PlayerChoiceMode.SQUIG_RAGE` (texts :79-81, :184-186, :288-290), `ApothecaryMode.SQUIG_RAGE`, `ReRolledActions.SQUIG_RAGE`, `ReportId.SQUIG_RAGE` + `ReportSquigRage` | enums; `report/bb2025/report_squig_rage.rs` (registered by hand in `report_factory::init_from`) | unused |
| `ActingPlayer.awaitingActionDeclaration` (JSON key) | `acting_player.rs`; key written only when the loading revision has the switch; `has_acted_ignoring` | key absent; state hash unchanged |
| `UtilActingPlayer.changeActingPlayer` :44-46, :53-56, :86-105 | `util_server_steps.rs` `retire_old_acting_player` / `change_player_action_to_none` (`squig_rage_retired_base`, `squig_rage_deactivate_undeclared`), `change_acting_player` (keep the base / MOVING on declaring / restore on withdrawing) | every activation MOVING |
| `UtilServerGame.changeActingPlayer` :87-90 (`declaredAfterActivation` report) | `change_player_action` | — |
| `StepSquigRage` (whole class) | `step/bb2025/step_squig_rage.rs` (new) | step absent |
| `StepEndSquigRage` (whole class) | `step/bb2025/step_end_squig_rage.rs` (new) | step absent |
| generator bb2025 `SquigRage`; StepEndSelecting :410-414 | `generator/bb2025/squig_rage.rs`; `step_end_selecting.rs` SQUIG_RAGE arm | arm unreachable (no such action) |
| bb2025 StepInitSelecting :113-116, :124-139, :145, :200-203, :371-373 | `bb2025/shared/step_init_selecting.rs` gated arms (DeclarePlayer / EndPlayerAction / CONFIRM / EndTurn / deselect), and a gated park in `start_after_blitz_continuation` so the Rust-only acted gate does not retire a player who only rolled | 3.2.0 StepInitSelecting |
| `DeclaredActionChange` (whole class) | `bb2025/shared/declared_action_change.rs` (new; `applies`, `has_acted_apart_from_roll`) | absent |
| bb2025 StepSelectBlitzTarget :179-188, :248-252, :269; StepSelectBlitzTargetEnd :85-89 | `bb2025/step_select_blitz_target.rs`, `mixed/blitz/step_select_blitz_target_end.rs` (`has_acted_apart_from_roll` is 3.2.0 `hasActed()` off the switch and in bb2020) | 3.2.0 hasActed |
| bb2025 StepInitFuriousOutburst :82-91, StepThenIStartedBlastin :87-95, StepInitPunt :88-94 | `mixed/step_init_furious_outburst.rs`, `bb2025/step_then_i_started_blastin.rs`, `bb2025/punt/step_init_punt.rs` | unchanged |
| bb2025 StepFollowup :165-166 / :217-220 (Ball & Chain forced block) | `bb2025/block/step_followup.rs` | unchanged |
| ServerUtilBlock.updateDiceDecorations :42-44 | `util/server_util_block.rs` | unchanged |
| bb2025 StallingExtension `rollsForSquigRage` (:57, :63-66) | `bb2025/shared/stalling_extension.rs` | unchanged |
| bb2025 OldProModification / SavageMaulingModification `isLashOut` (4c566ffa4) | `injury/modification/old_pro_modification.rs`, `savage_mauling_modification.rs` (only the gated step writes the mode) | mode never written |

Tests (base side / switch side): `step_squig_rage` 8 (no roll off the action, success, team
re-roll offer, forced block, team-mate choice + knock-down, skip = distracted, alone = distracted,
JSON), `step_end_squig_rage` 3, generator 1, `declared_action_change` 4 (incl.
`acted_apart_from_roll_follows_the_switch`, base and switch), `util_server_steps`
`squig_rage_activation_keeps_the_base_until_an_action_is_declared` (base: MOVING) /
`an_undeclared_squig_rage_activation_is_used_up_on_deselect`, `stalling_extension`
`squig_rage_carrier_is_not_stalling_from_the_switch_on` (base and switch), `skill_factory`
`squig_rage_and_restraint_resolve_only_from_their_switch_on` (1121 v head), `report_squig_rage`
round trip, `squig_rage_service` 4, StepId count 196+2+1+2.

Agents: no roster carries the trait, and the agents' folded `ActivatePlayer` path is left without
the `requiresRoll` gate (it would need an agent-side SQUIG_RAGE declaration first). The GUI path
(`DeclarePlayer` = CLIENT_ACTING_PLAYER) has the full gate. The team-mate dialog is answered by
`Action::PlayerChoice{mode: "SQUIG_RAGE"}` or the generic `SelectPlayer` ("" = skip).

Protocol for U1.7 (not ported): ModelChangeId `ACTING_PLAYER_SET_AWAITING_ACTION_DECLARATION`,
the `awaitingActionDeclaration` key on the client's ActingPlayer, `PlayerAction.SQUIG_RAGE` /
`PlayerChoiceMode.SQUIG_RAGE` / `ReportSquigRage` on the wire, and the client side
(SquigRageMessage, bb2025 SelectLogicModule / BlockLogicModule, ClientStateSelect, popup menu
keys, PlayerIconFactory).

Checkers: generator ports 77 equal / 0 differ (the 3.2.0 jar has no SquigRage generator); step
parameters no new row (the two new steps have no 3.2.0 class); skill behaviours 0 differ; skill
properties 0/0; tracker 0 `○` / 0 `~` (missing 0, found 0).

Merged with `u15` (wisdom-prayers-grit block; StepId, PlayerChoiceMode and ReportId keep both
additions, DWARFEN_WISDOM before SQUIG_RAGE by master date; ReportId 166 constants; SWITCHES
date-sorted, SQUIG_RAGE last on 12-13). On the merged tree: checkers unchanged (generator ports
77/0, step parameters 107 rows as before, skill behaviours 0 differ, skill properties 0/0, tracker
missing 0 / found 0); `cargo test --workspace` green; base gate (`--mask 0x1F --n 3`, 10 matchups,
in-repo jar) 30/30 on parity, reports, events and stack (seeds 1200158-1200202, shared allocator).

### Groups 4 (re-roll dialogs) and 5 (optional roll modifiers): not started

Both groups rest on upstream's re-roll service layer, which Rust does not have:
`ReRollService` / `ReRollRequest` / `ReRollSourceComposer` / `OfferedReRollSourceService`
(introduced `10cf6f3fe`, 2026-08-01, and extended after), with the reworked bb2025
`RollMechanic` (~400 changed lines), `StepJump`, `StepMoveDodge`, `StepPickUp`,
`UtilServerReRoll`, `DialogReRollModifierChoiceParameter` and the rest of `OfferedSkillService`
(`d47bab219`, deferred from group 2). That is a port of its own; no row of groups 4 or 5 is
ticked.

## U1.5 acceptance-driven groups (u15f, 2026-12-14)

Method: run the 88 acceptance tapes (`U14_FIXED_BY_BUILD.txt`) through Rust `tape_replay` at
each tape's meta revision, dump both engines' state at the first stop (Java: the matching
`ffb-ai-u14-*-f2.jar` TapeReplay, `FFB_TAPE_DUMP_AT`), group the stops, and port the largest
class that maps to an upstream behaviour. Every port is one `ServerRevision` switch at the
commit's master date (first-parent of `b53c68235`); 3.2.0 stays byte-identical, and every
3.2.0 unit test that the newer behaviour would change is pinned to `ServerRevision::base()`.
All switches are on at 0909 and 1121 (`acceptance_driven_switches_by_oracle_point`).

| # | switch | upstream (master date) | Java (oracle side) | Rust | unit test |
|---|---|---|---|---|---|
| 1 | APOTHECARY_MULTIPLE_UPDATES_STATS | `55ffd9303` (04-14) | bb2025 StepApothecaryMultiple | `step/bb2025/mutliblock/step_apothecary_multiple.rs` | in file |
| 1 | FOUL_CLEARS_DEFENDER | `c7d5669ea` via `61fbce103` (06-19) | bb2025 StepEndFouling | `step/bb2025/foul/step_end_fouling.rs` | in file |
| 1 | PV_BLITZ_ENDS_ACTIVATION | `778143d60` via `762e8ab06` (06-19) | bb2025 StepEndBlocking (Projectile Vomit blitz) | `step/bb2025/block/step_end_blocking.rs` | in file |
| 1 | TEAM_CAPTAIN_SAVES_LEADER | `87b9fb036` (07-07) | bb2025 RollMechanic.useTeamReRoll | `step/util_server_re_roll.rs` | in file |
| 1 | LEADER_MARKED_USED_ON_PITCH | `ea244a6d7` (07-19) | bb2025 StepMasterChef | `step/bb2025/start/step_master_chef.rs` | in file |
| 1 | GETTING_EVEN_NOT_FOR_STARS | `c512d46f4` (07-20) | bb2025 StepGettingEven | `step/bb2025/shared/step_getting_even.rs` | in file |
| 1 | END_MOVING_CLEARS_DEFENDER | `9519cdc3f` (08-23) | bb2025 StepEndMoving | `step/bb2025/move_/step_end_moving.rs` | in file |
| 2 | GRAB_SIDESTEP_BLITZ_OPTION | `53edd9e15` + `ff9c4c237` via `da065677a` (06-19) | GameOptionId grabCancelsSidestepDuringBlitz; bb2025 GrabBehaviour / SidestepBehaviour | `skill_behaviour/bb2025/grab_behaviour.rs`, `sidestep_behaviour.rs`, game options | both files |
| 3 | ENABLE_GETTING_EVEN_OPTION | `ee5cf6c52` (07-18) | option enableGettingEven; bb2025 StepApothecary / StepApothecaryMultiple | `step/bb2025/shared/step_apothecary.rs`, `mutliblock/step_apothecary_multiple.rs` | both files |
| 4 | WEATHER_MAGE_STAYS | `2a460b85d` (04-06) | mixed StepWeatherMage, bb2025 StepEndTurn (no restore) | `step/mixed/inducements/step_weather_mage.rs`, `step/bb2025/step_end_turn.rs` | in file |
| 5 | STAND_UP_CONFUSION | `8d971ca81` (04-06) | a failed Bone Head / Really Stupid / Animal Savagery while standing up: Prone and Confused | `step/action/common/mod.rs` (`cancel_negatrait_player_action`), `skill_behaviour/bb2025/animal_savagery_behaviour.rs` | both files |
| 6 | CHAINSAW_KICKBACK_KNOCKS_DOWN | `aacc69585` (07-22) | bb2025 StepBlockChainsaw / mixed StepFoulChainsaw backfire without `requiresArmourBreak` | `step/bb2025/block/step_block_chainsaw.rs`, `step/mixed/foul/step_foul_chainsaw.rs` | both files |
| 7 | JUMP_UP_BEFORE_FOUL_APPEARANCE | `ef74589d0` (07-19) | generator bb2025/Block: JUMP_UP, FOUL_APPEARANCE, DUMP_OFF, no STAND_UP; bb2025 FoulAppearanceBehaviour keeps the stand-up | `step/generator/bb2025/block.rs` (BlockParams.server_revision), `skill_behaviour/bb2025/foul_appearance_behaviour.rs` | both files |
| 8 | TTM_OUT_OF_BOUNDS_ENDS_TURN | `9dbc01c1f` (07-23) | bb2025 StepRightStuff: a falling / boxed thrown player ends the turn with or without the ball | `step/bb2025/ttm/step_right_stuff.rs` | in file |
| 9 | PASS_BLOCK_KEEPS_OLD_PLAYER_STATE | `f6129738a` via `9dbf0e1a5` (06-19) | mixed StepPassBlock saves and restores the thrower's oldPlayerState around the window | `step/mixed/pass/step_pass_block.rs` | in file |
| 10 | CONCESSION_CLEARS_SPP | `d0c1610be` (07-19) | bb2025 StepInitEndGame.adjustScore -> PlayerResult.clearSpp for the conceding team | `step/bb2025/end/step_init_end_game.rs`, `PlayerResult::clear_spp` | in file |
| 11 | ASSIGN_TOUCHDOWNS | `ed017f81c` (07-18) | bb2025 StepInitEndGame publishes TOUCHDOWNS = max(0, 2 - winner) and TEAM_ID; generator bb2025/EndGame adds ASSIGN_TOUCHDOWNS; bb2025 StepAssignTouchdowns = bb2020's without the legal-concession cap | `step/bb2025/end/step_init_end_game.rs`, `step/generator/bb2025/end_game.rs` (EndGameParams.server_revision, `sequences::end_game_sequence_at`), `step/bb2020/end/step_assign_touchdowns.rs` | all three |
| 12 | PLAYER_LOSS_SKILL_MECHANIC_COUNT | `85d65415b` (07-28; property `3dc9070dc`, 07-18) | bb2025 StepPlayerLoss :63-64 `mechanic.countAdvancements(player) >= 3`; bb2025 SkillMechanic.countAdvancements :84-101 (gained skills as a set, no STAT_DECREASE, no Hatred / Team Captain, minus one for canSaveReRolls) | `step/bb2025/end/step_player_loss.rs` (`count_advancements_by_mechanic`) | both in file |

Fixes found on the way (Java 3.2.0 truth, no switch):

- mixed StepFoulChainsaw (3.2.0 `mixed/foul/StepFoulChainsaw.java:150-152`) sets
  `requiresArmourBreak = true` on the backfire; Rust had dropped it.
- StepAssignTouchdowns (`bb2020/end/StepAssignTouchdowns.java:68-75`) reads the coach's pick
  from CLIENT_PLAYER_CHOICE in mode ASSIGN_TOUCHDOWN; Rust took only the agents' SelectPlayer,
  so a GUI client's or a tape's pick was dropped and the step asked again.

Notes:

- GRAB_SIDESTEP_BLITZ_OPTION was first dated 05-22 (the commit date); it landed on master via
  `da065677a` on 06-19 19:34, so it sits between PV_BLITZ_ENDS_ACTIVATION (18:49) and
  FOUL_CLEARS_DEFENDER (19:44) in merge order.
- PASS_BLOCK_KEEPS_OLD_PLAYER_STATE: upstream also writes the saved state to the step's JSON
  (`IServerJsonOption.PLAYER_STATE_OLD`, StepPassBlock `toJsonValue` / `initFrom`). Rust does
  not: `json_fields` sees the rules, not the revision, and the 3.2.0 JSON must stay as it is.
  Open gap for save games and step-stack dumps at a newer revision.
- The generator checker drops `if ..is_on(sw::..) { .. }` blocks, so the JUMP_UP block names
  the switch in its `if`. check_step_parameters lists the two new bb2025 INIT_END_GAME
  publishes under UPSTREAM_CLASS_KEYS.

- PLAYER_LOSS_SKILL_MECHANIC_COUNT names Hatred and Team Captain in the step: the 3.2.0 skill
  tables have no `doesNotCountAsAdvancement`, and adding it would change the 3.2.0 property
  check. The bb2025 `SkillMechanic::calculate_player_level` (GUI only) still reads "Rookie".
- The four "die past the end of the tape" stops (1963991, 1964342, 1964535, 1964851) were all
  concessions: the assign-touchdown pick (CLIENT_PLAYER_CHOICE) and then a defection roll Java
  no longer makes for a player whose third "advancement" is Hatred.

Acceptance (OK of 88): 33 after group 1, 39 after group 2, 50 after groups 3-6, 56 after
groups 7-11, **60** after group 12 and the CLIENT_PLAYER_CHOICE fix (merged with `u15`, squig
rage in).

First stops left (28), from the state dump at each stop:

| first stop | tapes | owner / upstream |
|---|---|---|
| team re-roll flags and counts (`used` v `available`, one re-roll more in Rust): Leader / Brilliant Coaching / mascot at 1121 | 9 (1966039, 1966098, 1966123, 1966131, 1966142, 1966165, 1966058, 1966068, 1966076) | group 4, re-roll dialogs (other agent) |
| used Break Tackle / Fury / Unchannelled of the acting player | 4 (1966074, 1966136, 1966143, 1966148) | group 5, optional roll modifiers (other agent) |
| one kick-off / scatter coordinate (same square, one axis differs) | 4 (1966067, 1966069, 1966087, 1966109) | not identified (1121) |
| TTM with Bullseye (The Ballista): thrown player lands in Reserve in Rust, Prone on the pitch in Java | 2 (1965146, 1965900) | not identified |
| an acting player Rust keeps at selectBlitzTarget | 1 (1966062) | not identified |
| Rust ends the turn (betweenTurns) where Java is at selectBlitzTarget | 1 (1964012) | not identified |
| single fields: turn-data flag (1963722), a number (1963966, 1964567, 1964661, 1965221), a coordinate (1964135), prone v reserve (1966002) | 7 | not identified |

Checks at the end (merged with `u15`): generator ports 77 equal / 0 differ; step parameters 107
differ (baseline); skill behaviours 0 differ; skill properties 0/0; tracker missing 0 / found 0.
`cargo test --workspace` green. Base gate (`--mask 0x1F --n 3`, 10 matchups, in-repo jar): 30/30
on parity, reports, events and stack (seeds 1206820-1206935).

## U1.5 re-roll service layer (u15g, 2026-12-14)

Same method as the acceptance-driven groups (88 tapes of `U14_FIXED_BY_BUILD.txt`, 60 OK before).
Upstream's service classes (`ReRollService`, `ReRollRequest`, `OfferedReRollSourceService`) only
build dialogs and check what a client may answer; what changes the game state at 1121 is the
bb2025 `RollMechanic.useReRoll` rework, and that is what was ported, as one change set.

| # | switch | upstream (master date) | Java 3.2.0 side | Java oracle side (1121) | Rust | unit tests |
|---|---|---|---|---|---|---|
| 4 | EXPLICIT_TEAM_RE_ROLL_SOURCES | `666d08759`, `5ef01d4d1`, `e9f17d18a`, `b6fedf466` (rows n321-n325), PR #349 `29c205e32` (11-04) | bb2025 `RollMechanic.java:289-330` (useReRoll by source name), `:432-488` (useTeamReRoll, findUsedTeamReRollSource: first special source, then Leader) | bb2025 `RollMechanic.java:289-320` (ReRollSourceComposer compositions), `:336-353` useProReRoll, `:367-389` useTeamReRolls (an unavailable part fails, nothing spent), `:397-404` regularReRolls, `:434-447` useTeamReRoll, `:463-477` findUsedTeamReRollSource (TEAM_RE_ROLL: Leader, then a regular re-roll, a drive bonus re-roll last; DRIVE_BONUS_RE_ROLL: the first of BC / PUTC / SotS), `:491-495`; `ReRollSources.java:39-42` (DRIVE_BONUS_RE_ROLL "Drive Bonus ReRoll", MASCOT_DRIVE_BONUS, PRO_DRIVE_BONUS, PRO_MASCOT_DRIVE_BONUS) | `step/util_server_re_roll.rs` (`decompose`, `use_pro_re_roll`, `use_team_re_rolls`, `regular_re_rolls`, `find_used_team_re_roll_source_by_selection`), `ffb-model/src/model/re_roll_sources.rs` (`UPSTREAM_SOURCES`, outside the 3.2.0 registry), `ffb-server` `upstream_source_at_revision` (an upstream source is a decline below the switch, as `ReRollSources.forName` gives null) | `a_team_re_roll_spends_the_leader_before_a_drive_bonus_re_roll_from_the_switch_on`, `a_drive_bonus_re_roll_spends_the_one_drive_re_roll_from_the_switch_on`, `a_team_re_roll_from_an_empty_bank_fails_from_the_switch_on` (v `a_team_reroll_spend_at_bank_zero_still_consumes_and_goes_negative` at base), `a_drive_bonus_source_is_a_decline_below_the_switch` (server) |
| 4b | APOTHECARY_CHOICE_FROM_DIALOG | `aa579730e` + `a02ae611c`, PR #325 `294f6a58e` (10-27, after TURN_ACTION_LIMIT) | `ClientCommandApothecaryChoice` carries playerState / seriousInjury; bb2025 `StepApothecary` takes them | `ClientCommandApothecaryChoice.java` (`choiceNewInjury` only); bb2025 `StepApothecary.java:136-148, 545-554`, `StepApothecaryMultiple.java:225-239, 654-660`: the old or new injury of the shown DialogApothecaryChoiceParameter, for the dialog's player only | `ffb-protocol` `ClientCommandApothecaryChoice.choice_new_injury` (read when present, written only when set), `ffb-server` `apothecary_choice_from_dialog` | `an_apothecary_choice_takes_the_dialogs_injury_from_the_switch_on` (server) |

Notes:

- 4b was found on the way: 1966039 sent the 1121 `clientApothecaryChoice` (`choiceNewInjury`), which
  Rust failed to decode (no `playerState`) and dropped.
- Five 3.2.0 unit tests spent a team re-roll for a player that is not on the acting team (or with
  no player at all); 1121 refuses that (`isTeamReRollAvailable`). They are pinned to
  `ServerRevision::base()`: `util_server_re_roll` (`make_game`, the Loner test, the bb2016 latch
  test, the empty-bank test), bb2025 `step_block_roll::trr_reroll_produces_fresh_set_of_dice`,
  bb2025 `step_stand_up::accept_reroll_then_success_returns_next_step`.
- Not ported: the 1121 dialogs and offers (`OfferedReRollSourceService`, the DRIVE_BONUS / LEADER
  re-roll properties, `ReRollRequest`), and the pass-block team re-roll (`e8b09ee60`,
  `findReRollTeam`); no acceptance tape needs them.

Acceptance (OK of 88): **67** after group 4 (65 with EXPLICIT_TEAM_RE_ROLL_SOURCES, 67 with
APOTHECARY_CHOICE_FROM_DIALOG). Of the 9 group-4 tapes, 8 now run to the end; 1966068 runs past
its re-roll stop and stops later on a bb2025 serious injury name (below), and 1966165 / 1966123
now stop on group 5.

Group 5 (optional roll modifiers) is not ported. It is the whole 1121 bb2025 `StepMoveDodge`
(15 commits from `02ec68aa9` to `43a845f6c`, master 10-23 / 10-24, one unit-port behind one switch):
Break Tackle's modifiers become optional (`BreakTackle.java` 1121 `isSkillSelected`), a failed
or Diving-Tackle-threatened dodge offers the minimal rescuing modifier sets
(`DodgeModifierSelectionService`, `AgilityModifierSelectionService`,
`OptionalRollModifierService`) in DialogReRollModifierChoiceParameter together with the re-roll,
the coach answers with the new `clientReRollModifierChoice` (playerId, skillArray,
reRolledAction), the step commits the skills (`commitModifierSkills`, ReportSkillUse
ADD_DODGE_MODIFIER) and re-evaluates the same die; the Dodge skill re-roll is no longer used
automatically when options exist; new step parameters SELECTED_DODGE_MODIFIER_SKILLS and
MODIFIER_CHOICE_OFFERED; and the move-square preview (`AgilityMechanic.minimumRollDodgePreview`)
counts optional every-turn bonuses and a Diving Tackle. 17 of the 88 tapes send
`clientReRollModifierChoice` (all Break Tackle on a Dodge).

First stops left (21):

| first stop | tapes | owner / upstream |
|---|---|---|
| optional dodge modifiers: `clientReRollModifierChoice` (Break Tackle), or the dodge preview in the field markers (Java needs 2 more: Diving Tackle, or 1 less: Break Tackle) | 6 (1966074, 1966136, 1966143, 1966148, 1966165, 1966123) | group 5, 1121 bb2025 StepMoveDodge (`02ec68aa9`..`43a845f6c`, 10-23) |
| bb2025 serious injury "Broken Shoulder (-ST)" where Rust rolls "Dislocated Shoulder (-ST)" | 1 (1966068) | `1c7a152b2` via PR #364 `33cf26ae5` (11-15): bb2025 `SeriousInjury.BROKEN_SHOULDER`, `RollMechanic.java:101`. Rust's `SeriousInjuryKind::BrokenShoulder` is a bb2016 stand-in today, so the port needs its own variant |
| one kick-off / scatter coordinate (same square, one axis differs) | 4 (1966067, 1966069, 1966087, 1966109) | not identified (1121) |
| TTM with Bullseye (The Ballista): thrown player lands in Reserve in Rust, Prone on the pitch in Java | 2 (1965146, 1965900) | not identified |
| Rust ends the turn (betweenTurns) where Java is at selectBlitzTarget | 1 (1964012) | not identified |
| single fields: turn-data flag (1963722), a number (1963966, 1964567, 1964661, 1965221), a coordinate (1964135), prone v reserve (1966002) | 7 | not identified |

(1966062, an acting player Rust kept at selectBlitzTarget, runs to the end since group 4.)

Checks (merged with `u15`): generator ports 77 equal / 0 differ; step parameters 107 differ
(baseline); skill behaviours 0 differ; skill properties 0/0; tracker missing 0 / found 0.
`cargo test --workspace` green. Base gate (`--mask 0x1F --n 3`, 10 matchups, in-repo jar): 30/30
on parity, reports, events and stack (seeds 1209677-1209864).

## U1.5 dodge rework (u15h, 2026-12-14)

Same method (88 tapes, 67 OK before). Java 3.2.0 = `ffb-java/ffb`, 1121 = `D:/ffb_scratch/u14_1121`.

| # | switch | upstream (master date) | Java 3.2.0 side | Java oracle side (1121) | Rust | unit tests |
|---|---|---|---|---|---|---|
| 5 | OPTIONAL_DODGE_MODIFIERS | 15 commits `02ec68aa9`..`43a845f6c`, PR #323 `33cf474b3` (10-23 / 10-24), one unit-port | bb2025 `StepMoveDodge.java:188-213` (handleCommand: Dodge skill re-roll by clientUseSkill), `:215-298` (executeStep: the Dodge skill re-roll used automatically, then the team re-roll dialog), `:300-525` (dodge); `skill/bb2025/BreakTackle.java:28-47` (Break Tackle applies by itself); `UtilServerPlayerMove` dodge preview = `minimumRollDodge` | bb2025 `StepMoveDodge.java:188-235` handleCommand (`clientReRollModifierChoice`, `acceptModifierChoice` :237-254 checked by `OfferedSkillService.isOfferedModifierOption` :77-95 / `hasUnused` :97), `:260-296` executeStep, `:298-321` handleStatus, `:356-395` dodge, `:397-429` divingTackleLookAhead, `:431-518` offerRescue, `:520-536` askForRescue, `:538-551` commitModifierSkills (ReportSkillUse ADD_DODGE_MODIFIER), `:557-560` setModifierChoiceOffered, `:568-595` uncanceledDodgeRerollSource; `BreakTackle.java:27-46` (`optional`, `isSkillSelected`); `DodgeModifierSelectionService`, `AgilityModifierSelectionService`, `OptionalRollModifierService`; `ReRollModifierChoiceDialogParameterFactory.create` :41-63; `RollMechanic.askForReRollIfAvailable` :266-287, `findReRollOptions` :681-703; `ReRollService.java:18-43`; bb2025 `DivingTackleBehaviour` (always asks when a tackler can trip the dodger; no Break Tackle re-check); `AgilityMechanic.minimumRollDodgePreview` (bb2025 :57) from `UtilServerPlayerMove.java:163` | `step/bb2025/move_/step_move_dodge.rs` (`handle_command_1121`, `execute_step_1121`, `dodge_1121`, `diving_tackle_look_ahead`, `offer_rescue`, `ask_for_rescue`, `commit_modifier_skills`, `accept_modifier_choice`); `util/dodge_modifier_selection_service.rs`, `util/agility_modifier_selection_service.rs` (new); `util/offered_skill_service.rs` (`is_offered_modifier_option`, `has_unused`); `step/util_server_re_roll.rs` (`ask_for_re_roll_modifier_choice`); `skill_behaviour/bb2025/diving_tackle_behaviour.rs`; `step/action/move_/step_diving_tackle.rs`; `util/util_server_player_move.rs` (preview); `ffb-mechanics` `DodgeModifier.optional`, `DodgeContext.selected_skills`, `DodgeModifierFactory` BT arm; `ffb-model` `DialogReRollModifierChoiceParameter`, `ModifierChoiceOption`, `SkillUse::ADD_DODGE_MODIFIER`; `ffb-protocol` `ClientCommandReRollModifierChoice` (`clientReRollModifierChoice`), decoded to `Action::ReRollModifierChoice`; step parameters SELECTED_DODGE_MODIFIER_SKILLS / MODIFIER_CHOICE_OFFERED (JSON written only when set) | `step_move_dodge::optional_dodge_modifiers` (5: BT offered in the rescue dialog at 1121 v BT applied by itself at base, a choice not offered is refused, the Dodge skill re-roll is used when no option exists, the Diving Tackle look-ahead offers the re-roll and a decline keeps the success); `dodge_modifier_selection_service` (3); `agility_modifier_selection_service` (2); `client_command_re_roll_modifier_choice` round trip (tape 1966143 cmd 1184); `dodge_rework_switch_by_oracle_point` |
| 5b | BROKEN_SHOULDER | `1c7a152b2` via PR #364 `33cf26ae5` (11-15) | `bb2025/SeriousInjury.java:9-24` (no BROKEN_SHOULDER), bb2025 `RollMechanic.java` orderedInjuries[5] = DISLOCATED_SHOULDER | `bb2025/SeriousInjury.java:21-26` (BROKEN_SHOULDER before the legacy DISLOCATED_SHOULDER), `RollMechanic.java:95-102` orderedInjuries[5] = BROKEN_SHOULDER | `ffb-model` `bb2025::SeriousInjury::BROKEN_SHOULDER`, `SeriousInjuryKind::BrokenShoulderSt` (not the bb2016 stand-in `BrokenShoulder`), `serious_injury_factory` (`all_bb2025_at`: listed from the switch on, by `loading_revision()` for `for_name_in` and by `game.server_revision` for `initialize`; `of_kind_in` / `name_of_kind_in` name every kind of the newest revision); `ffb-engine` `mechanic/bb2025/roll_mechanic.rs` `map_si_roll_bb2025` | `the_si_table_six_is_a_broken_shoulder_from_the_switch_on`, `broken_shoulder_is_a_bb2025_value_from_the_switch_on` |

Notes:

- The Rust bb2025 StepMoveDodge also runs BB2020 games, so the new path is gated on
  `rules == Bb2025 && is_on(OPTIONAL_DODGE_MODIFIERS)`.
- 3.2.0 tests pinned to `ServerRevision::base()`: the bb2025 StepMoveDodge fixtures
  (`make_game`, `dt_threat_fixture_for`, `bt_dodge_fixture`, two inline games) and the
  `serious_injury_factory` tests (`make_game`).
- check_step_parameters: the new StepMoveDodge accept/publish keys (MODIFIER_CHOICE_OFFERED,
  SELECTED_DODGE_MODIFIER_SKILLS) and StepDivingTackle's SELECTED_DODGE_MODIFIER_SKILLS are under
  UPSTREAM_CLASS_KEYS; 107 differ as before.
- Not ported (no acceptance tape needs them): 43a845f6c's DUMP_OFF_PASS_BLOCK turn mode (Rust has
  no such TurnMode; the pass-block re-roll source check uses PassBlock only); a bb2025 optional
  Consummate Professional modifier; the bb2025 Move generator's HANDLE_DROP_PLAYER_CONTEXT
  (separate commit); the `isReRollSourceOffered` check of a re-roll answer; the same modifier
  choice on the other 1121 rolls (`isOfferedModifierOption` in StepJump, StepJumpUp, StepPickUp,
  StepIntercept, StepCatchScatterThrowIn, StepRightStuff; later commits).

Acceptance (OK of 88): **76** after group 5 (the six group-5 tapes 1966074, 1966136, 1966143,
1966148, 1966165, 1966123 run to the end, and so do the three kick-off / scatter tapes 1966069,
1966087, 1966109); **77** after BROKEN_SHOULDER (1966068 runs to the end). 1966068 also needed the
model-change self-check in `ffb-server` `server_game_sync::sync_to` to read the list back at the
game's revision (`LoadingRevision::set(before.server_revision)`); at the default 3.2.0 loading
revision "Broken Shoulder (-ST)" decoded to null and the sync fell back to sending the whole game
(the tape stayed OK; a GUI client would have seen a full reload).

First stops left (11), the same stops as before this item:

| first stop | tapes | owner / upstream |
|---|---|---|
| one kick-off / scatter coordinate (same square, one axis differs) | 1 (1966067) | not identified (1121); the other three of this class ran to the end with the dodge rework |
| TTM with Bullseye (The Ballista): thrown player lands in Reserve in Rust, Prone on the pitch in Java | 2 (1965146, 1965900) | not identified. Both tapes: Bullseye (`clientUseSkill` Bullseye) onto a square held by an opposing player, who then answers Steady Footing (`clientUseSkill` "Steady Footing", home coach); Java then rolls 18-20 more dice and ends the action (thrown player bounces and is Stunned / Prone, the landed-on player is down), Rust rolls 8 / 6 and stays in the TTM with the thrown player off the pitch. Upstream candidates between 3.2.0 and 0909 touching these steps: `6285f48f7` (07-22, StepSteadyFooting fails for a prone/stunned player), `974f223f7` (PR #287, 07-18, TTM to crowd ends the turn), `0c87c4d36` (PR #291, 08-06) |
| Rust ends the turn (betweenTurns) where Java is at selectBlitzTarget | 1 (1964012) | not identified |
| single fields: turn-data flag (1963722), a number (1963966, 1964567, 1964661, 1965221), a coordinate (1964135), prone v reserve (1966002) | 7 | not identified |

Checks: generator ports 77 equal / 0 differ; step parameters 107 differ (baseline); skill
behaviours 0 differ; skill properties 0/0; tracker missing 0 / found 0. `cargo test --workspace`
green. Merged with `u15` (already up to date). Base gate (`--mask 0x1F --n 3`, 10 matchups,
in-repo jar): 30/30 on parity, reports, events and stack (seeds 1216782-1216979).

## U1.5 kick-off, Bullseye and singles (u15i, 2026-12-14)

Same method (88 tapes; 77 OK at the start, after the merged dodge rework and Broken Shoulder).
Java 3.2.0 = `ffb-java/ffb`, the oracle side = `D:/ffb_scratch/u14_0909` (every stop here is an
OLD tape, played at 0909). Every switch is bb2025 only and named in `SWITCHES` by master date.

| # | switch | upstream (master date) | Java 3.2.0 side | Java oracle side (0909) | Rust | unit tests | tapes |
|---|---|---|---|---|---|---|---|
| i1 | DODGE_ARM_BAR_AND_BREAK_TACKLE_FIX | `1179e94be` (04-02) | bb2025 `StepMoveDodge.java` handleCommand Arm Bar answer re-enters the re-roll path (JD-005); `:426` the Break Tackle + Diving Tackle what-if compares `getUnusedSkillWithProperty(...) != null` (an Optional, always true) | `StepMoveDodge.java:226` the Arm Bar choice fails the dodge; `:430` `.isPresent()` (Break Tackle needs the skill) | `step/bb2025/move_/step_move_dodge.rs` | `the_arm_bar_answer_fails_the_dodge_from_the_switch_on`, `break_tackle_does_not_answer_a_diving_tackle_threat_from_the_switch_on` | 1964661, 1965221 (Arm Bar); 1963966, 1964567 (DT threat, the pre-DT re-roll is offered) |
| i2 | DT_RE_ROLL_FAILURE_KEEPS_ROLL | `95f4deee4` (07-08) | `StepMoveDodge.java:229-236` a failed pre-Diving-Tackle re-roll (Loner) fails the dodge | `:230-231` the successful dodge stands, Diving Tackle is asked next | `step_move_dodge.rs` | `a_failed_loner_roll_on_the_diving_tackle_re_roll_keeps_the_dodge_from_the_switch_on` | 1964012 |
| i3 | PLAGUE_RIDDEN_BLOCK_ONLY | `2ef664d8c` (07-19) | `mechanics/bb2025/InjuryMechanic.java:36-42` raises whatever the action | `InjuryMechanic.java:37-41` only for `playerAction.isBlock()` (`PlayerAction.java:167-169`: Block, Blitz, Vicious Vines) | `ffb-mechanics` `InjuryMechanic::can_raise_infected_players_in` (bb2025 override); callers `step_apothecary.rs`, `util_server_injury.rs` | `plague_ridden_raises_only_during_a_block_from_the_switch_on` | 1963722 (a foul casualty) |
| i4 | STEADY_FOOTING_NOT_ON_GROUND | `6285f48f7` (07-22) | bb2025 `StepSteadyFooting.java:181` rolls for any player | `StepSteadyFooting.java:185` fails at once for a prone / stunned player | `step/bb2025/shared/step_steady_footing.rs` | `a_player_already_down_gets_no_steady_footing_from_the_switch_on` | 1964135, 1965146 (Bullseye onto a square whose holder answers Steady Footing) |
| i5 | BALLISTA_RE_ROLL_OFFERED | `61df45fe6` (07-25) | bb2025 `ThrowTeamMateBehaviour.java:113-114` passes `reRollSkill = null` | `ThrowTeamMateBehaviour.java:113-114` -> `UtilServerReRoll.java:104-121` (`getRollSkill`, `getReRollSkill` :146-151): the acting player's unused re-roll skill for the action | `skill_behaviour/bb2025/throw_team_mate_behaviour.rs` | `the_ballista_is_offered_on_a_failed_throw_from_the_switch_on` | 1965900 |
| i6 | TAUNT_NOT_WHEN_DISTRACTED | `bf8e33160`, `76e63e18a`, `c3c495221` (06-19), `9feb550c5` (06-19, refactor), end state `f441545ba` (08-02) | bb2025 `block/StepFollowup.java:169` asks Taunt whatever the defender's state | `StepFollowup.java:169-170` adds `!defenderState.isDistracted()` (current state, :125) | `step/bb2025/block/step_followup.rs` | `a_distracted_defender_gets_no_taunt_dialog_from_the_switch_on` | 1966002 (a Confused Taunt defender) |
| i7 | DIVING_CATCH_CHOICE | `c9f8dc6b4` (08-28) | bb2025 `StepCatchScatterThrowIn.java:143-160` (DECLARE_DIVING_CATCH / DIVING_CATCH answers), `:318-331`, `:443-500` (`divingCatch`) | `StepCatchScatterThrowIn.java:147-174` (one CATCH answer: catcher set, ball / bomb moved), `:433-495` `askForDivingCatch` (acting team then the other team, PlayerChoiceMode CATCH, the direct catcher first), `:497-503`; no-catcher throw-in and bomb scatter | `step/bb2025/shared/step_catch_scatter_throw_in.rs` (phases AskActive / AskPassive, `ask_for_diving_catch`, `catch_coordinate`, `direct_catcher`); `ffb-model` `PlayerChoiceMode::CATCH` | `a_diving_catch_on_the_kick_off_is_one_catcher_choice_from_the_switch_on` | 1966067 (kick-off) |

Notes:

- `SWITCHES` needs one commit per switch (`tag()` names the last switch on); the Arm Bar and the
  Break Tackle fixes are one commit, so they are one switch.
- 3.2.0 tests pinned to `ServerRevision::base()`: `diving_catch_phase_progression_via_select_player`.
- Upstream fixed JD-005 (the Arm Bar answer re-entering the re-roll) for bb2025 at 04-02
  (`1179e94be`); at base Rust keeps the 3.2.0 behaviour.
- Not ported: `c84a23c86` (07-24, a report-only null-skill guard); the DEFLECTED branches of the
  bb2025 StepCatchScatterThrowIn, which `c9f8dc6b4` removes (only bb2020 produces them, so they
  stay); the local-game BOMB_BOUNCES_ON_EMPTY_SQUARES option of `c9f8dc6b4`; the Taunt interim
  state 06-19..08-02 (standing and not distracted), which no oracle point plays.

Acceptance (OK of 88): **77** at the start; **86** after i1-i4 and i7 (1963722, 1963966, 1964012,
1964135, 1964567, 1964661, 1965146, 1965221, 1966067 run to the end; 1965900 moved on to the
Ballista dialog); **88** after i5 and i6 (1965900, 1966002 run to the end). No first stop is
left.

Checks after each group: generator ports 77 equal / 0 differ; step parameters 107 differ
(baseline); skill behaviours 0 differ (5 no Rust file); skill properties 0/0; tracker missing 0 /
found 0. Merged with `u15` (abda8f64a). `cargo test --workspace` green. Base gate (`--mask 0x1F
--n 3`, 10 matchups, in-repo jar): 30/30 on parity, reports, events and stack (seeds
1224487-1224564).

<!-- u15j ledger begin -->
## U1.5 ledger (u15j)

Agent `u15j`, 2026-12-15, on `u15` after the acceptance (88/88). The column `port` of
`docs/upstream/upstream_delta.csv` says for each of the 420 engine commits what carries it in Rust:

- `switch:<NAME>`: the `ServerRevision` switch of `server_revision.rs` that ports the behaviour as
  it stands at its oracle point (the 12-14 decision: WIP rows between two oracle points carry the
  switch of the point that ships their end state). Taken from the switch's cited rows in the U1.5
  sections above and its commit / doc comment.
- `option:<GameOptionId>`: a game-option row ported as that option.
- `none:<reason>`: nothing in Rust must change. Refactor rows cite the U1.2 diff read
  (`note` column, classified from each diff); a revert or a superseded WIP row names the row
  that undoes or replaces it inside the same oracle interval (base..0909, 0909..1121,
  1121..head); client-only and debug rows; display text the Rust engine and server never send.
  Two crash fixes (n91, n101) are `none` because Rust already runs the fixed path (checked in
  the named file).
- `open`: a behaviour, protocol, data or option change Rust does not have yet.

Script: `u15j_ledger.py` (scratchpad; the mapping per row, writes the column and this section).

Found on the way (n27, 04-07): Rust's bomb injury types passed the attacker the 0909 way at base
(Bomb: none, BombForSpp: the attacker; 3.2.0 `InjuryTypeBombWithModifier.java:47` passes the
attacker, `InjuryTypeBombWithModifierForSpp.java:48` null), an earlier "fix" taken from a later
Java, so the base was not 3.2.0 there. Now ported as BOMB_INJURY_ATTACKER_BY_CAUSE (group u15j-1):
the base passes the attacker as 3.2.0 does.

### Counts (kind x port class)

| kind | switch | option | none | open | total |
|---|---|---|---|---|---|
| behaviour | 216 | 1 | 16 | 0 | 233 |
| refactor | 32 | 0 | 93 | 0 | 125 |
| client-only | 1 | 0 | 25 | 0 | 26 |
| protocol | 14 | 0 | 2 | 0 | 16 |
| data | 5 | 0 | 4 | 0 | 9 |
| game-option | 3 | 5 | 0 | 0 | 8 |
| debug | 0 | 0 | 3 | 0 | 3 |
| all | 271 | 6 | 143 | 0 | 420 |

### Groups closed by u15j

Every switch is off at `ServerRevision::base()`, so 3.2.0 stays byte-identical. Older tests that
ran at the newest revision and touch a switched path are pinned to `base()` and kept unchanged.
The test `u15j_switches_by_oracle_point` (`server_revision.rs`) checks where each switch turns on.
Checkers: generator ports 77 equal; step parameters unchanged; skill behaviours 0 differ; skill
properties 0/0; the translation tracker is unchanged.

**Group u15j-1, singles (5 rows, 5 switches; open 149 -> 144).**

| row | switch (master) | Java 3.2.0 (`ffb-java/ffb`) | Java oracle point | Rust | tests |
|---|---|---|---|---|---|
| n27 | BOMB_INJURY_ATTACKER_BY_CAUSE (04-07, on at 0909) | `InjuryTypeBombWithModifier.java:47` passes the attacker; `InjuryTypeBombWithModifierForSpp.java:48` passes null | 0909 `AbstractInjuryTypeBombWithModifier.java:59`: attacker only if `isCausedByOpponent()` (Bomb: no, ForSpp: yes) | `injury/injuryType/injury_type_bomb_with_modifier{,_for_spp}.rs` | `base_bomb_applies_the_attackers_mighty_blow`, `base_bomb_for_spp_ignores_the_attackers_mighty_blow` (base); the existing newest-revision tests keep the switch-on side |
| n295 | APOTHECARY_CHOICE_FROM_DIALOG (existing, PR #325) | bb2025 `StepApothecary.java:134` / `StepApothecaryMultiple.java:194`: the choice is taken from any sender | 1121 `StepApothecary.java:146` / `StepApothecaryMultiple.java:237`: `checkCommandIsFromPlayerTeam` | `ffb-server/src/handler/server_command_handler_factory.rs` `apothecary_choice_reaches_step` (bridge) | `apothecary_choice_follows_the_injured_coach_from_1121` |
| n346 | ARGUE_THE_CALL_NATURAL_BAN (11-18, on at 1121) | bb2025 `StepEndTurn.java:821` `isCoachBanned(modifiedRoll)` | 1121 / head `StepEndTurn.java:817` `isCoachBanned(roll)` | `step/bb2025/step_end_turn.rs` `argue_the_call` | `a_natural_one_bans_the_coach_despite_a_biased_referee_from_the_switch_on` (base, 0909, 1121) |
| n347 | REALLY_STUPID_DISTRACTED_NO_HELP (11-19, on at 1121) | bb2025 `ReallyStupidBehaviour.java:79`: any adjacent non-RS team-mate helps | 1121 / head `ReallyStupidBehaviour.java:80`: `&& !isDistracted()` | `skill_behaviour/bb2025/really_stupid_behaviour.rs`, `step/action/common/step_really_stupid.rs` `has_helping_adjacent_teammate` (bb2020 / bb2016 unchanged) | `a_distracted_team_mate_gives_no_help_from_the_switch_on` (base, 0909, 1121) |
| n394 | PASS_MODIFIED_ONE_INACCURATE (12-09, PR #390 before the Swoop PR; on at head) | bb2025 `PassMechanic.java:85` `<= 1`; `PassBehaviour.java:148` `max(2, 2 + ...)` | head `PassMechanic.java:82` `<= 0`; `PassBehaviour.java:147` `max(2, 1 + ...)` | `ffb-mechanics/src/bb2025/pass_mechanic.rs` (`modified_one_is_inaccurate`), `mechanic::pass_mechanic_in`, bb2025 `step_pass.rs`, bb2025 `pass_behaviour.rs` | `a_modified_one_is_inaccurate_from_the_switch_on`, `a_modified_one_hail_mary_deviates_from_the_switch_on`; `modified_result_of_one_or_less_is_a_fumble` and `minimum_roll_is_computed_from_thrower_passing_stat_as_a_long_bomb` pinned to base |

**Group u15j-2, singles (7 rows, 7 switches; open 144 -> 137).**

| row | switch (master) | Java 3.2.0 (`ffb-java/ffb`) | Java oracle point | Rust | tests |
|---|---|---|---|---|---|
| n166 | TTM_NO_STRENGTH_REQUIREMENT (07-24, on at 0909) | bb2025 `TtmMechanic.java:83` `... && getStrengthWithModifiers() >= 5` | 0909 `TtmMechanic.java:83` without it | `ffb-mechanics/src/bb2025/ttm_mechanic.rs` `can_throw` | `a_strength_four_thrower_can_throw_from_the_switch_on` |
| n207 | STUNTY_NO_EASIER_INTERCEPTION (08-23, PR #304 first; on at 0909) | `skill/mixed/Stunty.java:50` registers passesAreInterceptedEasier for bb2020 and bb2025 | 0909 `skill/bb2025/Stunty.java` (new) without it; the bb2025 collection's "Thrower has Stunty" never applies (no other skill has the property) | `ffb-mechanics/src/modifiers/bb2025/interception_modifier_collection.rs` (the predicate; the skill table stays at 3.2.0) | `a_stunty_thrower_is_not_intercepted_easier_from_the_switch_on` |
| n219 | CROWD_INJURY_NO_ATTACKER_MODIFIERS (09-04, PR #310 before #311; on at 0909) | `InjuryTypeCrowd.java:33` passes pAttacker (all editions) | 0909 `InjuryTypeCrowd.java:35` passes null | `injury/injuryType/injury_type_crowd.rs` | `crowd_injury_ignores_the_pushers_mighty_blow_from_the_switch_on` (3 editions); `mighty_blow_adds_injury_modifier` pinned to base |
| n222 | BLOCK_FALL_NO_DEFENDER_CHAINSAW (09-04, after #311; on at 0909) | bb2025 `StepDropFallingPlayers.java:196` `new InjuryTypeBlock()` | 0909 `:196` `new InjuryTypeBlock(Mode.REGULAR, false)` | `step/bb2025/shared/step_drop_falling_players.rs` (`InjuryTypeBlockNoAttackerChainsaw`) | `a_failed_block_on_a_chainsaw_player_gets_no_chainsaw_modifier_from_the_switch_on` |
| n396 | GRAB_BLITZ_DEFAULT_ON (12-09, PR #392; on at head) | (no option at 3.2.0; GRAB_SIDESTEP_BLITZ_OPTION) | 1121 `GameOptionFactory` default false; head `GameOptionFactory.java:430` `setDefault(true)` | `ffb-model/src/option/util_game_option.rs` `is_option_enabled` (unset option at the revision's default) | `grab_cancels_sidestep_during_blitz_defaults_on_from_the_switch_on` |
| n397 | TEAM_CAPTAIN_NO_RE_ROLL_SAVE (12-09, PR #393; on at head) | bb2025 `RollMechanic.java:411` / `:416-430` / `:435` checkTeamCaptain | head `RollMechanic.java:408` (mascot always used), `:416` (re-roll always spent) | `step/util_server_re_roll.rs` `check_team_captain` | `a_team_captain_saves_nothing_from_the_switch_on`; `team_captain_saves_the_team_reroll_on_a_six_bb2025_only` pinned to base |
| n405 | DIVING_TACKLE_NOT_PINNED (12-12, PR #398 before dbf7c0891; on at head) | `UtilPlayer.java:655-664` findEligibleDivingTacklers keeps pinned players | head `UtilPlayer.java:680-686` drops chomped or rooted | `ffb-model/src/util/util_player.rs` `filter_pinned_diving_tacklers` (dodge and jump) | `pinned_diving_tacklers_are_not_eligible_from_the_switch_on` (the Java test's cases) |

**Group u15j-3, wizard and punt (3 rows, 3 switches; open 137 -> 134).**

| row | switch (master) | Java 3.2.0 (`ffb-java/ffb`) | Java oracle point | Rust | tests |
|---|---|---|---|---|---|
| n187 | WIZARD_HITS_DOWN_PLAYERS (08-06, PR #294 before #291; on at 0909) | mixed `StepWizard.java:194-195` addToAffectedPlayers skips prone / stunned (bb2020 and bb2025) | 0909 bb2025 `StepWizard.java:189` (new class) keeps any placed player; bb2020 keeps the filter | `step/mixed/step_wizard.rs` (bb2025 only) | `a_fireball_hits_a_stunned_player_in_bb2025_from_the_switch_on`; `stunned_player_not_affected_by_fireball` pinned to base |
| n188 | WIZARD_NO_LIGHTNING (08-06, same PR; on at 0909) | mixed `StepWizard.java:155-158` Lightning animates and hits the target | 0909 bb2025 StepWizard has no LIGHTNING branch (the blood spot stays); the Lightning armour / injury modifiers are gone from the bb2025 factories, unreachable without a hit player | `step/mixed/step_wizard.rs` (bb2025 only) | `lightning_does_nothing_in_bb2025_from_the_switch_on`; `lightning_on_standing_player_pushes_sequence` pinned to base |
| n31 | PUNT_CLEARS_OUT_OF_BOUNDS (04-15, direct to master; on at 0909) | bb2025 `punt/StepPuntDirection.java:146-150` and `StepPuntDistance.java:110-113` never set outOfBounds false (JD-001) | 0909 `StepPuntDirection.java:148`, `StepPuntDistance.java:110-111` `setOutOfBounds(false)` in bounds | `step/bb2025/punt/step_punt_direction.rs`, `step_punt_distance.rs` (the JD-001 opt-in fix still clears it at base) | `an_in_bounds_direction_clears_out_of_bounds_from_the_switch_on`, `an_on_pitch_landing_clears_out_of_bounds_from_the_switch_on`; `jd001_...` pinned to base |

n397 also renames canSaveReRolls to includesProWithoutAdvancement (only the SkillMechanic
advancement count reads it). That is a name change only; Rust keeps the 3.2.0 name.

n295 note: at the base the bridge now lets either coach's apothecary choice reach the step, as
3.2.0 does. Before, the generic addressee filter applied. This follows the group-2 precedent: the
base has no sender check.

### Groups closed by u15ka

Same rules as u15j: every switch is off at `base()`, options act only when set. Switch-on
tests run at `ServerRevision::at("0909")`; older tests on a switched path are pinned to `base()`.

**Group u15ka-1, regeneration re-roll sources (7 rows, 1 switch).**

| row | switch (master) | Java 3.2.0 (`ffb-java/ffb`) | Java oracle point | Rust | tests |
|---|---|---|---|---|---|
| n1, n2, n6, n10, n11, n12, n15 | REGENERATION_RE_ROLL_SOURCES (PR #238 merged 192d950d3, 04-01 22:48, before n16; on at 0909) | bb2025 `StepApothecary.java:190-207` and `StepApothecaryMultiple.java:168-193` re-roll a failed Regeneration only with TEAM_RE_ROLL; no CLIENT_USE_SKILL / CLIENT_USE_RE_ROLL_FOR_TARGET arms; `regenerationReRollsAvailable` = `isTeamReRollAvailable` (:692-695); `DialogReRollRegenerationMultipleParameter` writes `inducementType` (null too), no `reRollOptions`; `RollMechanic.passiveReRollActions` (:68-71) swoop only | 0909 `StepApothecary.java:195-211`, `rerollRegen` :247-259; `StepApothecaryMultiple.java:174-224`, `rerollRegen` :326-338, `regenerationReRollsAvailable` :751-757, dialog :731-745; `DialogReRollRegenerationMultipleParameter.java:72-82` (`reRollOptions`, `inducementType` only when set); `ReRollOptions.java` (properties + skill, `canActuallyReRoll`); bb2025 `RollMechanic.java:68-77` (REGENERATION passive), `findReRollOptions` :615-645 | `step/bb2025/shared/step_apothecary.rs`, `step/bb2025/mutliblock/step_apothecary_multiple.rs`, `step/util_server_re_roll.rs` (`find_re_roll_options`, `is_passive_re_roll_action`), `ffb-model` `enums/reroll.rs` (`ReRollOptions.re_roll_skill`, JSON), `dialog/dialog_re_roll_regeneration_multiple_parameter.rs` (`re_roll_options_on_wire`) | `a_mascot_answer_re_rolls_regeneration_from_the_switch_on`, `thinking_mans_troll_re_rolls_regeneration_from_the_switch_on`, `a_mascot_re_rolls_a_multi_block_regeneration_from_the_switch_on`, `re_roll_options_are_on_the_wire_from_the_switch_on`, the REGENERATION part of `bb2025_excludes_the_passive_swoop_actions_from_the_pro_offer`; `a_mascot_answer_does_not_re_roll_regeneration` pinned to base |

Base change in StepApothecaryMultiple: 3.2.0 (:176) re-rolls only for a TEAM_RE_ROLL answer and
otherwise passes; Rust spent whatever source the answer named (`use_reroll` takes the command's
source). The base now spends the team re-roll only for a TRR answer, as Java.

**Group u15ka-2, timer / underdog options, Bugman KO recovery (5 rows: 2 options, 1 switch, 1 none).**

| row | port | Java 3.2.0 | Java oracle point | Rust | tests |
|---|---|---|---|---|---|
| n20, n21 | option TIMEOUT_ALLOWED (default true) | `UtilServerTimer.java:29-45` sets timeoutPossible once TURNTIME is spent | u14head `UtilServerTimer.java:34-40`: also `&& isOptionEnabled(TIMEOUT_ALLOWED)` (n21 moved it off the turn-time update); `GameOptionFactory.java:263-265`; `UtilServerStartGame` only creates it (commented out) | `ffb-model` `game_option_id.rs`, `game_option_factory.rs`; `util/util_server_timer.rs` | `timeouts_not_allowed_keep_the_timer_but_no_timeout` |
| n53 | option INDUCEMENTS_ALLOW_UNDERDOG_SPENDING (default true) | bb2025 `StepBuyInducements.getAvailableGold`: `min(MAX_UNDERDOG_ALLOWANCE, treasury)` | b7f707453: `min(option ? MAX_UNDERDOG_ALLOWANCE : 0, treasury)`; `GameOptionFactory.java:391-394` | `step/bb2025/start/step_buy_inducements.rs` | `underdog_spending_disallowed_adds_no_treasury` |
| n57 | BUGMANS_KO_RECOVERY_MODIFIER (f25ace7e0 in PR #251, merged with DWARFEN_WISDOM 06-09; on at 0909) | bb2025 `StepEndTurn.recoverKnockout`: a 1 is re-rolled with a REROLL_ONES_ON_KOS inducement; `KnockoutRecovery` JSON has no Bugman field | f25ace7e0: `bugmansXXXXXXValue = inducementSet.value(ADD_TO_KO_RECOVERY)` added to the keg value, no re-roll; `KnockoutRecovery.bugmansXXXXXXModifier` written for every edition | `step/bb2025/step_end_turn.rs`; bb2016 / bb2020 `step_end_turn.rs` (modifier 0 on the wire); `ffb-model` `report/mixed/report_turn_end.rs` | `bugmans_xxxxxx_adds_to_ko_recovery_from_the_switch_on`; `bugmans_xxxxxx_re_rolls_a_natural_one_ko_recovery_once` pinned to base |
| n211 | none | USE_PREDEFINED_INDUCEMENTS: Java NPEs in leaveStep | dfb059cf3 defaults the gold fields | Rust does not model predefined sets (init goes DONE) | - |

**Group u15ka-3, Bretonnian Pastries (6 of 15 rows closed as none).** n309 (NPE guard), n310
(refactor into KnockoutReserveService), n312 / n314 / n315 / n331 (StepApothecaryMultiple save and
reload format) need no port.

### Group C (u15kc)

Rows closed by the parallel group-C agent, all behind their own switches (off at `base()`), each
with a Rust unit test of both sides. Java 3.2.0 = `ffb-java/ffb`; the oracle point is the first
of 0909 / 1121 / u14head that carries the change.

| row | switch (master, first on at) | Java oracle point | Rust | test |
|---|---|---|---|---|
| n18 | TENTACLES_HOLD_SKIPS_PICK_UP (04-02, 0909) | bb2025 `TentaclesBehaviour.java:124` SKIP true; `StepPickUp.java:97-99` SKIP sets ignore | `skill_behaviour/bb2025/tentacles_behaviour.rs`, bb2025 `step_pick_up.rs` | `a_held_mover_skips_the_pick_up_and_ends_the_action_from_the_switches_on`, `set_parameter_skip_sets_ignore` |
| n22 | TOUCHBACK_NO_PLAYER_NO_BOUNCE (04-03, 0909) | `StepTouchback`: no CATCH_KICKOFF on an empty square; turn mode REGULAR | `step/phase/kickoff/step_touchback.rs` | `an_empty_touchback_square_keeps_the_ball_from_the_switch_on` |
| n23 | STALLING_REPORT_ONLY_WHEN_STALLING (04-03, 0909) | bb2025 `StepStallingPlayer`: the report only for a player who was stalling | `step/bb2025/shared/step_stalling_player.rs` | `a_scorer_who_was_not_stalling_gets_no_report_from_the_switch_on` |
| n29 | DODGY_SNACK_MARKINGS (04-07, 0909) | bb2025 `StepApplyKickoffResult.java:772-774`, `StepEndTurn.java:494-497` updatePlayerMarkings | bb2025 `step_apply_kickoff_result.rs`, `step_end_turn.rs` (`player_markings_update_pending`) | `dodgy_snack_updates_the_markings_from_the_switches_on`, `removing_dodgy_snack_updates_the_markings_from_the_switch_on` |
| n34 | KEYWORDS_SPITE_AND_ZOAT (04-19, 0909) | `Keyword` SPITE / ZOAT | `ffb-model` `enums/keyword.rs`, `model/keyword.rs` (`for_name_at`; the Getting Even call sites resolve at the game's revision) | `zoat_and_spite_resolve_from_the_switch_on` |
| n80 | STAB_INJURY_IN_GIVEN_CONTEXT (06-08, 0909) | `InjuryTypeStab(ForSpp).injuryRoll` sets the injury on the given context | `injury/injuryType/injury_type_stab{,_for_spp}.rs`, `modification_aware_injury_type_server.rs` (`interprets_member_injury_in`); JD-007 test pinned to base | `the_rerolled_stab_interprets_the_alternate_from_the_switch_on` |
| n99 | SELF_INJURY_HAS_ATTACKER (06-21, 0909) | bb2025 chainsaw kickback / Breathe Fire failure / vomit self-hit pass the acting player as attacker (n100 keeps bb2020 at null) | bb2025 `step_block_chainsaw.rs`, `step_breathe_fire.rs`, mixed `step_projectile_vomit.rs` (bb2025 only) | `a_failed_vomit_names_the_vomiter_as_attacker_from_the_switch_on` |
| n147, n150 | CROWD_TURNOVER_BB2025 (07-18, 0909; one switch: n147's bb2020 part is undone by n150 the same day) | bb2025 pushback / Ball & Chain / TTM crowd and trap door: an acting-team player ends the turn without the ball | bb2025 `step_pushback.rs`, mixed `step_move_ball_and_chain.rs`, `step_trap_door.rs`, bb2025 `ttm/step_init_scatter_player.rs` | `an_own_player_pushed_into_the_crowd_ends_the_turn_from_the_switch_on`, `a_ball_and_chain_player_into_the_crowd_ends_the_turn_from_the_switch_on`, `a_player_without_the_ball_who_falls_through_ends_the_turn_from_the_switch_on` |
| n152 | TRAP_DOOR_TURNOVER_WITHOUT_BALL_BB2020 (07-18, 0909) | bb2020 `StepTrapDoor` drops hasBall | mixed `step_trap_door.rs` | (same trap door test, bb2020 cases) |
| n168 | TOUCHBACK_KICKOFF_BB2025 (07-25, 0909) | bb2025 `StepTouchback` sets KICKOFF again | `step/phase/kickoff/step_touchback.rs` | `bb2025_touchback_is_kickoff_again_from_the_split_switch_on` |
| n169 | PUNT_OUT_OF_BOUNDS_TURNOVER (07-25, 0909) | bb2025 `StepCatchScatterThrowIn.java:753` BALL_OUT_OF_BOUNDS; `StepEndPunt.java:45-49` ends the turn | bb2025 `step_catch_scatter_throw_in.rs`, `punt/step_end_punt.rs`; new `StepParameter::BallOutOfBounds` | `a_bounce_out_of_the_field_publishes_ball_out_of_bounds_from_the_switch_on`, `ball_out_of_bounds_ends_the_turn` |
| n199 | TENTACLES_HOLD_ENDS_ACTION (08-08, 0909) | bb2025 `TentaclesBehaviour.java:125` END_PLAYER_ACTION true | `skill_behaviour/bb2025/tentacles_behaviour.rs` | (the n18 test) |
| n204 | INJURY_DIALOG_TO_ATTACKER (08-14, 0909; net of n203 + n204) | bb2025 `StepHandleDropPlayerContext.java:136-137` dialog to fAttackerId | bb2025 `shared/step_handle_drop_player_context.rs` | `an_attacker_side_modification_asks_the_attacker_from_the_switch_on` |
| n213 | KICKOFF_RETURN_FROM_LOS (08-29, 0909) | bb2025 `kickoff/StepKickoffReturn.java:159-165` (new class) has no LoS exclusion | `step/phase/kickoff/step_kickoff_return.rs` (bb2025 only) | `a_kick_off_returner_on_the_los_may_return_from_the_switch_on` |
| n277 | OPTIONAL_DODGE_MODIFIERS (existing; master 10-23 right after 33cf474b3, no oracle point between) | 1121 `StepMoveDodge.java:583-592` PASS_BLOCK re-roll source | already in `find_skill_reroll_source_regular_blitz_or_pass_block` on the switched path | (existing OPTIONAL_DODGE_MODIFIERS tests) |
| n285 | STRIP_BALL_NO_SAFE_PAIR_OF_HANDS (10-27, 1121) | bb2025 `StepDropFallingPlayers.java:176-177` eligible = !ballKnockedLoose | bb2025 `shared/step_drop_falling_players.rs` (BALL_KNOCKED_LOSE read, not consumed) | `a_stripped_ball_leaves_no_safe_pair_of_hands_from_the_switch_on` |
| n291 | DUMP_OFF_COUNTS_STOOD_UP_BLOCKER (10-27, 1121) | bb2025 `PassMechanic.java:109-112` all tackle zones count | `ffb-mechanics/src/bb2025/pass_mechanic.rs` | `a_stood_up_blocker_marks_the_dump_off_thrower_from_the_switch_on` |
| n292 | LONE_FOULER_DOUBLE_OR_STALLING (10-27, 1121; net of n289 + n292) | bb2025 `LoneFoulerModification.java:38-62`: assists forbid it; offered on unbroken, broken double or stalling | `injury/modification/bb2025/lone_fouler_modification.rs` | `a_broken_double_is_re_rollable_from_the_switch_on` |
| n320 | DODGY_SNACK_UPDATES_STATE_PROPERTIES (10-31, 1121) | bb2025 `StepApplyKickoffResult.java:771-772` updatePlayerStateDependentProperties + markings | bb2025 `step_apply_kickoff_result.rs` | `dodgy_snack_updates_the_markings_from_the_switches_on` |
| n36 | CHEERING_FANS_IN_TURN_DATA (06-06, 0909) | bb2025 `StepApplyKickoffResult.java:512-513`, `StepEndTurn.java:238`, `StepBlockRoll.java:237`, `StepBlockRollMultiple.java:243` mirror `getAdditionalAssist` into `TurnData.cheeringFansBlockAssist`; JSON key `cheeringFansBlockAssist`, `TURN_DATA_SET_CHEERING_FANS_BLOCK_ASSIST` | `ffb-model` `turn_data.rs` (field, JSON from the switch on via the loading revision), `model_change.rs` / processor / diff (new id), the four bb2025 steps | `cheering_fans_mirror_the_assist_into_turn_data_from_the_switch_on`, `a_spent_cheering_fans_assist_clears_the_turn_data_mirror_from_the_switch_on`, `cheering_fans_block_assist_is_in_the_json_from_the_switch_on` |
| n302 | CUSTOM_KEYWORDS (10-27, 1121) | `Keyword.java` at 1121 (value class: `forName` blank -> UNKNOWN, official by trimmed lower-case key, else a custom keyword keeping its spelling; `equals` / `hashCode` / `compareTo` by key, official first; `getDisplayName`); bb2025 `Animosity.java` / `Hatred.java` `keywords()` | `ffb-model` `model/keyword.rs` + `enums/keyword.rs` (`CUSTOM(CustomKeyword)`, interned, `is_custom`, `get_display_name`, `sort_key`); Getting Even sorts by `sort_key`; bb2025 Animosity resolves at the game revision. Evaluator `sanitize` display strings are client-side (not carried) | `custom_keywords_from_the_switch_on` (upstream `KeywordTest`), `custom_keyword_resolves_and_sorts_last_from_the_switch_on`, `getting_even_keeps_custom_keywords_from_the_switch_on`, `custom_keywords_stay_apart_for_animosity_from_the_switch_on` |
| n395 | STEADY_FOOTING_OWN_ACTIVATION (12-09, u14head) | head `StepSteadyFooting.java:186` adds `!isDuringActivation` (:264-270: acting player, not PASS_BLOCK / KICKOFF_RETURN, in a bomb turn only the original bombardier); head `ThrowARock.java:25-26` drops STEADY_FOOTING; head `StepThrowARock.java:127-128` publishes DROP_PLAYER_CONTEXT; head `StallingExtension.java:140-141` rock bypasses it | bb2025 `step_steady_footing.rs` (`is_during_activation`; the stalling rock's InjuryResult-with-commands context fails at once, as head's DROP_PLAYER_CONTEXT path needs n126's HANDLE_DROP_PLAYER_CONTEXT in EndTurn, now with the apothecary agent); generator `throw_a_rock.rs`; `step_throw_a_rock.rs`. DUMP_OFF pass-block turn mode does not exist before group 8 | `steady_footing_only_in_the_players_own_activation_from_the_switch_on` (upstream `StepSteadyFootingTest`), `the_stalling_rock_bypasses_steady_footing_from_the_switch_on`, `the_rock_sequence_has_no_steady_footing_from_the_switch_on`, `step_throw_a_rock` test (on: DROP_PLAYER_CONTEXT) |
| n398, n400, n401, n404 | BULLSEYE_SCATTER_CHOICE (12-09, u14head; one switch for the chain, at 93d2af347) | head `ThrowTeamMateBehaviour.java:94-95, :115-118, :139-150` (no Bullseye dialog, PASS_RESULT only, the new re-roll message); head `StepDispatchScatterPlayer.java:102-120` (always scatter, PASS_RESULT published); head `StepSwoop.java:221-263` (Bullseye as the dialog's modifying skill, `handleSkillChoice`); head `StepInitScatterPlayer.java:217-438` (`handleBullseye`, `scatterThrownPlayer`: reduction asked before the first scatter, a re-roll offered after each roll while Bullseye is unused, 2 or 3 scatters); `SkillUse.REDUCE_TTM_SCATTER` | bb2025 `throw_team_mate_behaviour.rs`, `step_throw_team_mate.rs` (Bullseye answer unhandled), `step_dispatch_scatter_player.rs`, `step_swoop.rs`, `step_init_scatter_player.rs`; `ffb-model` `skill_use.rs`. Bullseye keeps its 3.2.0 property (head renames it `canReRollTtmScatter` + `reducesTtmScatterOnSuperbThrow`); the dialogs' `messages` / thrown-player square are client display | `a_superb_throw_scatters_twice_with_bullseye_from_the_switch_on`, `a_declined_reduction_scatters_three_times_from_the_switch_on`, `a_re_rolled_scatter_is_replaced_and_not_offered_again_from_the_switch_on`, `a_subpar_throw_with_bullseye_scatters_three_times_from_the_switch_on`, `a_bullseye_choice_from_swoop_is_not_asked_again_from_the_switch_on`, `without_bullseye_the_throw_scatter_is_unchanged_by_the_switch`, `using_bullseye_lands_on_the_target_only_before_the_switch` (upstream `StepInitScatterPlayerTest`), `swoop_or_bullseye_is_one_choice_from_the_switch_on`, `the_pass_result_goes_on_to_the_scatter_from_the_switch_on`, `a_superb_throw_asks_no_bullseye_from_the_switch_on` |
| n406, n413 | TRICKSTER_RELEASES_CHOMPS (12-12, u14head; at 3e260320d) | head `FieldModel.java:998-1066` (`removeChomp`, `releaseAllChomps`); bb2025 `StepTrickster.java:208-214` (release before the move, ReportChompRemoved each; a stored chomped OLD_DEFENDER_STATE republished unchomped); new bb2025 `StepFirstMoveFuriousOutburst.java:164-165`; bb2025 `StepBlockRollMultiple.java:459-501` (`oldDefenderState`) | `ffb-model` `field_model.rs` (`remove_chomp`, `release_all_chomps`); bb2025 `step_trickster.rs`; `mixed/step_first_move_furious_outburst.rs` (bb2025 games, Rust serves both editions from it); bb2025 `step_block_roll_multiple.rs` | `release_all_chomps_frees_both_directions` (upstream `FieldModelReleaseAllChompsTest`), `trickster_releases_all_chomps_from_the_switch_on`, `furious_outburst_releases_all_chomps_from_the_switch_on` |
| n326, n327, n337, n338 | DODGE_BLOCK_SETTING (11-12, oracle 1121; at a43be1b60) | head `GameState.java:64-65, 255-280, 403-404, 464-467` (per-side gameplay settings); `ServerCommandHandlerUserSettings.java:52-77` and `UtilServerStartGame.java:74-76` (n327: the user-settings flow fills them, the n326 dedicated command is gone again); bb2025 `StepBlockDodge.java:86-90` + `DodgeBlockChoiceService.java:33-105` (Never / Wide Zone / Situational / Always; missing = Situational, n338); `FieldCoordinateBounds.java:56-60` (n337); bb2025 `AbstractDodgingBehaviour.java:47-48` (the dialog names the setting); bb2020 + bb2025 `StepMoveBallAndChain.java:191-195` (n338: no re-roll asked without a setting) | `ffb-model` `game.rs` (`gameplay_settings_home/away`, `set_gameplay_setting(s)`, `get_gameplay_setting`), `field_coordinate.rs`; `driver.rs` state JSON; `mixed/step_block_dodge.rs` (`ask_for_dodge`, `is_critical_push`; Rust serves bb2025 from this file); `mixed/move_/step_move_ball_and_chain.rs`; `ffb-server` `server_command_handler_user_settings.rs`, `util/server_start_game.rs` | `gameplay_settings_are_kept_per_side`, `ask_for_dodge_follows_the_setting` (upstream `DodgeBlockSettingTest`), `the_defending_coach_setting_decides_the_dodge_question_from_the_switch_on`, `whirling_dervish_reroll_needs_a_setting_from_the_switch_on` |
| n341 | MOVE_NEEDS_SERVER_MOVE_SQUARE (11-12, 1121) | bb2025 `StepInitMoving.java:364-375` updateMoveSquares; no move square -> empty MOVE_STACK, goto end | bb2025 `move_/step_init_moving.rs` | `a_square_beyond_the_rush_limit_ends_the_move_from_the_switch_on` |
| n391 | DECLINED_MODIFICATION_REPORTED_ONCE (12-04, head) | bb2025 `StateMechanic.java:132` `&& isPreRegeneration()` | `mechanic/state_mechanic.rs` (bb2025 default `report_injury`) | `a_declined_modification_reports_only_cas_after_regeneration_from_the_switch_on` |
| n417 | CHOMP_AFTER_STAND_UP_IN_BLITZ (12-12, head; net of n415 + n417) | bb2025 `StepChomp.java:86-90` | bb2025 `block/step_chomp.rs` | `a_stood_up_blitzer_chomps_from_the_switch_on` |

n290 (join log) and n392 (reload NPE) are `none`. Base change: StepTouchback now publishes
CATCH_KICKOFF for an empty touchback square as 3.2.0 does (`(player != null) && ...` else
publish); unreachable in Rust, where the touchback coordinate always comes from a player.

**Group u15kb-1, group B singles: dodge report, re-roll skill resolution, forgoing, catch modes (9 rows to switches: 6 new switches and OPTIONAL_DODGE_MODIFIERS; 12 none; open 134 -> 113).**

| row | switch (master) | Java 3.2.0 (`ffb-java/ffb`) | Java oracle point | Rust | tests |
|---|---|---|---|---|---|
| n165 | DODGE_NO_NULL_SKILL_REPORT (07-24, before 88a18c1c8; on at 0909) | bb2025 `StepMoveDodge.java:552` `if (addReport)` reports a null skill | 0909 `StepMoveDodge.java:556` `if (addReport && modifyingSkill != null)` | `step/bb2025/move_/step_move_dodge.rs` (failed-re-roll arm) | `no_null_skill_dodge_report_from_the_switch_on` |
| n195, n216, n217 | RE_ROLL_SKILL_ALWAYS_RESOLVED (08-08 / 08-31 / 09-02, one switch: no oracle point between them, end state d56f686bf; on at 0909) | `UtilServerReRoll.java` player overloads pass reRollSkill null; the mechanic adds only a canRerollSingleDieOncePerPeriod skill | 0909 `ReRollService.java:38-43` (null skill: the acting player's `getUnusedRerollSource`, any other player's `getRerollSource`), `UtilServerReRoll.java:56-62` (the modification-skill overload always `getRerollSource(player)`) | `step/util_server_re_roll.rs` `resolve_re_roll_skill`, `ask_core`, `ask_for_reroll_if_available_for_modifying` (all editions) | `a_null_re_roll_skill_is_resolved_from_the_player_from_the_switch_on`; pinned to base: bb2016 `tackle_opponent_cancels_dodge_skill_reroll_bb2016`, bb2020 `tackle_cancelled_dodge_reroll_is_not_re_offered_with_an_empty_bank`, bb2025 `secure_the_ball_with_sure_hands_and_no_team_re_roll_asks_nothing` |
| n361 | FORGONE_COUNTS_AS_ACTED (12-02; on at head) | `ActingPlayer.java` hasActedIgnoringNegativeTraits: forgone only inside the used-skill predicate | head `ActingPlayer.java` `hasMoved \|\| ... \|\| forgone \|\| usedSkills.stream().anyMatch(!negative)` | `ffb-model/src/model/acting_player.rs` `has_acted_ignoring_negative_traits(rules, revision)` (callers: Treacherous bb2020 / bb2025, PlaceCarriedPlayer, SkillMechanic.eligibleForPro bb2020 / bb2025, SquigRageService) | `forgoing_counts_as_acted_without_used_skills_from_the_switch_on`; `acted_ignoring_negative_traits` pinned to base |
| n349 | CATCH_MISSED_PASS_KEEPS_MODE (11-22; on at head) | (3.2.0 catch flow, DIVING_CATCH_CHOICE off) | 1121 `StepCatchScatterThrowIn.java:323-330` CATCH_MISSED_PASS -> CATCH_SCATTER (-1); head `:377-386` caught in its own mode | `step/bb2025/shared/step_catch_scatter_throw_in.rs` (0909 catch-choice flow only) | `a_missed_pass_is_caught_in_its_own_mode_from_the_switch_on` |
| n350 | CATCH_MISSED_BOMB (11-22 after b3d067bf7; on at head) | bb2025 `StepResolvePass` CATCH_BOMB | 1121 `StepResolvePass.java:57`, `:90` CATCH_BOMB; head the new `CATCH_MISSED_BOMB` (`CatchScatterThrowInMode.java:16`, bomb), caught with CATCH_BOMB (`StepCatchScatterThrowIn.java:349-352`) without the scatter -1 | `ffb-model` `CatchScatterThrowInMode::CatchMissedBomb`; `step/bb2025/pass/step_resolve_pass.rs` `missed_bomb_mode` (bb2025 games); catch step bomb arms | `an_inaccurate_bomb_lands_as_a_missed_bomb_from_the_switch_on`, `a_missed_bomb_is_caught_without_the_scatter_modifier`; step_resolve_pass `make_game` pinned to base |
| n418 | CATCH_ACCURATE_EMPTY_SQUARE_KEEPS_MODE (12-12, PR #399 after #398; on at head) | (as n349) | 1121 `:323-330` CATCH_ACCURATE_PASS_EMPTY_SQUARE -> CATCH_SCATTER; head `:377-386` own mode (no -1, no Diving Catch accurate-pass bonus) | as n349 | as n349 (both modes) |
| n267 | OPTIONAL_DODGE_MODIFIERS (10-23) | | | the dodge parts (Swift As The Breeze as a reRollModifierChoice option, offered-only validation, every-turn preview filter, DivingTackleBehaviour description) are in the u15h 1121 end-state port; the StepJumpUp re-roll-skill rejection is command validation (honest clients unchanged) | (u15h tests) |

The n349 and n350 lines in `mayUseSkillReRollAutomatically` (the Catch skill re-roll is never
automatic for CATCH_MISSED_PASS / CATCH_MISSED_BOMB) belong to a method that only exists after the
catch rework n251, which stays open; its port takes the head state of that method.

none rows of this group:

- n373, n374: net no behaviour change at any oracle point. The Tackle-cancelled Dodge goes in as
  ignoreSkills, the acting overload resolves a null skill and passes it to the 7-arg player
  overload, and ReRollService (0909 / head `ReRollService.java:38-43`) resolves it again with the
  request's empty ignore set, so the Dodge re-roll is offered as before (RE_ROLL_SKILL_ALWAYS_RESOLVED).
- n242, n243, n244, n246, n247, n254: refactors inside the pick-up (n239) and Jump Up (n241..n247)
  reworks of PR #323 (all 10-23): no state of their own at an oracle point, no behaviour change for an
  honest client; the reworks' behaviour rows (n239, n240, n241, n245) stay open.
- n261, n271, n272: command validation (OfferedSkillService, accepted-answer checks); honest
  clients and the harness see no change.
- n276: command validation of StepIntercept / StepRightStuff; the re-roll source
  `skill.getRerollSource(RIGHT_STUFF)` is SWOOP's own source; the report dedupe is inside the
  Right Stuff rework n248 (open).

**Group u15kb-2, re-roll dialogs (6 rows to EXPLICIT_TEAM_RE_ROLL_SOURCES; open 70 -> 64).** All six are PR #349 (master 11-04), with no oracle point between them, so they extend the existing switch (on at 1121). n321's per-source properties (BRILLIANT_COACHING / PUMP_UP_THE_CROWD / SHOW_STAR listed one by one) and n322's SINGLE_USE property never reach an oracle point. They share the switch, which ports the end state (b6fedf466 DRIVE_BONUS, d0bd0f579 / 4f32a2865).

| row | switch | Java 3.2.0 (`ffb-java/ffb`) | Java oracle point (1121) | Rust | tests |
|---|---|---|---|---|---|
| n321, n322, n325 | EXPLICIT_TEAM_RE_ROLL_SOURCES (dialog side) | bb2025 `RollMechanic.findReRollOptions`: MASCOT, TRR, `findAdditionalReRollProperty` (one of BRILLIANT_COACHING / PUMP_UP_THE_CROWD / SHOW_STAR); `StepBlockRoll.showBlockRollDialog`: TRR, sources, additional property, MASCOT; `StepBlockRollMultiple.addReRollData` :332-341 TRR, MASCOT, additional; `ClientCommandUseProReRollForBlock` proIndex only, StepBlockRoll :114-119 always PRO | `ReRollProperty.java` (DRIVE_BONUS, LEADER; not actual re-rolls); `RollMechanic.findTeamReRollProperties` :630-647 (MASCOT; with a team re-roll TRR, DRIVE_BONUS when `findDriveBonusReRollSource` is set, LEADER when Leader is available), `findReRollOptions` :655-683; `StepBlockRoll.java:361-362` (after the action sources), `:126-138` (the command's Pro composition, null = PRO), `:263-275` (`composition.isPro()`); `StepBlockRollMultiple.java:228-229`, `:277-278`, `addReRollData` (`teamReRollProperties.forEach(roll::add)`); `ClientCommandUseProReRollForBlock.java:18-60` (reRollSource) | `ffb-model` `enums/reroll.rs` (`DriveBonus`, `Leader`); `step/util_server_re_roll.rs` (`explicit_team_re_roll_sources`, `find_team_re_roll_properties`, `re_roll_properties`, `is_pro_composition`); bb2025 `block/step_block_roll.rs` (`show_block_roll_dialog`, the Pro command arm, the Pro branch); bb2025 `mutliblock/step_block_roll_multiple.rs` (`ask_for_block_dice`); `ffb-protocol` `client_command_use_pro_re_roll_for_block.rs` (reRollSource, written only when set); `Action::UseNamedProReRollForBlock` (ffb-server decode, the driver parks the source) | `team_re_roll_properties_are_explicit_from_the_switch_on`, `the_block_dialog_lists_team_re_roll_properties_explicitly_from_the_switch_on`, `a_named_pro_composition_is_the_block_re_roll_source_from_the_switch_on`, `re_roll_source_round_trips_and_is_absent_when_unset` |
| n323 | EXPLICIT_TEAM_RE_ROLL_SOURCES | `ReRollPropertyFactory`: the 3.2.0 names | `ReRollPropertyFactory.java:19-28`: BRILLIANT_COACHING / PUMP_UP_THE_CROWD / SHOW_STAR read as DRIVE_BONUS | `ReRollProperty::for_name_ignore_case` at the loading revision | `legacy_drive_bonus_names_read_as_drive_bonus_from_the_switch_on` |
| n328, n329 | EXPLICIT_TEAM_RE_ROLL_SOURCES | `AbstractStepModifierMultipleBlock.createDialogParameter`: `DialogReRollForTargetsParameter` (reRollForTargets) | bb2025 `AbstractStepModifierMultipleBlock.java:24-36`: `DialogReRollForTargetsPropertiesParameter` (`DialogId.java:13` reRollForTargetsProperties) with findTeamReRollProperties, PRO, LONER; bb2020 keeps reRollForTargets; the Dauntless / base-class split is a refactor | `ffb-model` `DialogId::RE_ROLL_FOR_TARGETS_PROPERTIES`, `dialog_re_roll_for_targets_parameter.rs` (`re_roll_properties`: set = the properties form); `step/mixed/multiblock/abstract_step_multiple.rs` `build_reroll_prompt` | `the_bb2025_dialog_carries_re_roll_properties_from_the_switch_on`, `properties_form_json_round_trip` |

Not ported, as command validation (honest clients unchanged): n325's OfferedReRollSourceService (StepBlockRoll / StepBlockRollMultiple / AbstractStepWithReRoll / StepApothecary(Multiple) / StepSwoop / multi-block Dauntless and Foul Appearance ignore a source the dialog did not offer), StepBlockRoll's `break` on a non-Pro command source, and n321's client-only RE_ROLL_FALLBACK dialog. The agents answer the explicit dialogs as before: the team re-roll is "Team ReRoll", which `use_reroll` decomposes at the switch.

**Group u15kb-3, pick-up (3 rows; open 64 -> 61).** n239 and n240 are PR #323 (master 10-23), the same PR as the dodge rework, so they join OPTIONAL_DODGE_MODIFIERS (on at 1121). n239's stalling check (Sure Hands asked instead of used when failing would trigger a stalling roll) is an intermediate state that n240 removes the same day; no oracle point carries it, so the switch ports the end state. n369 (PR #375, master 11-22) ships only at the head and gets its own switch.

| row | switch | Java 3.2.0 (`ffb-java/ffb`) | Java oracle point | Rust | tests |
|---|---|---|---|---|---|
| n239, n240 | OPTIONAL_DODGE_MODIFIERS | bb2025 `StepPickUp.java:139-219` executeStep (a re-roll rolls a fresh die), `:221-268` pickUp: the pick-up player's skill re-roll (Sure Hands) used by itself unless Secure the Ball (:248-254), else `askForReRollIfAvailable(player, PICK_UP, min, false)` (:256, reRollProperties dialog); the report on every roll (:243) | 1121 bb2025 `StepPickUp.java:145-188` handleCommand (CLIENT_RE_ROLL_MODIFIER_CHOICE: skills marked used, ReportSkillUse ADD_AGILITY_MODIFIER, the same die re-evaluated; the accepted-answer checks :152-159 are command validation), `:190-263` executeStep, `:282-315` pickUp (`pickupRoll` kept; the report only on a rolled die :300-308), `:317-347` offerRescue (Secure the Ball keeps the old prompt; otherwise PickupModifierSelectionService options, the skill re-roll used by itself only when no option exists, else ReRollService with `ReRollModifierChoiceDialogParameterFactory(pickupRoll, options, combinations, !reRollUsed)`), `:352-396` JSON (PICKUP_ROLL, RE_ROLL_USED, AWAITING_RESCUE, SELECTED_AGILITY_MODIFIER_SKILLS); `PickupModifierSelectionService.java`; `OptionalRollModifierService.java:16-32`; `skill/bb2025/special/ConsummateProfessional.java:44-49` (optional PickupModifier -1); `SkillUse` ADD_AGILITY_MODIFIER; `ReRollService.java:24-44` (the null re-roll skill of another player is `UtilCards.getRerollSource`) | bb2025 `move_/step_pick_up.rs` (`rework_on`, `handle_command_1121`, `execute_step_1121`, `pick_up_1121`, `offer_rescue`, JSON keys written only by the rework); `util/pickup_modifier_selection_service.rs`, `util/optional_roll_modifier_service.rs` (new; Consummate Professional's optional -1 on the agility tests, bb2025 from the switch on); `step/util_server_re_roll.rs` (`ask_for_re_roll_modifier_choice_for`: any player, ReRollService resolution); `SkillUse::ADD_AGILITY_MODIFIER` | `step_pick_up::optional_pickup_modifiers` (`a_failed_pick_up_is_asked_in_the_modifier_choice_dialog_from_the_switch_on`, `sure_hands_re_rolls_by_itself_without_a_modifier_option`, `consummate_professional_rescues_the_kept_die`, `the_rescue_state_round_trips_in_json`) |
| n369 | SECURE_THE_BALL_IGNORES_SURE_HANDS | as above (:256, no re-roll skill) | head `StepPickUp.java:323-328`: `ReRollService` with `ignoreSkills` = the skills with `canRerollPickUp` (Sure Hands, `SureHands.java`); 1121 `:320-323` (the player overload, Sure Hands resolved by RE_ROLL_SKILL_ALWAYS_RESOLVED); n368 (658695091, all skills ignored) is superseded the same day | `step_pick_up.rs` `offer_rescue`; `step/util_server_re_roll.rs` `ask_for_reroll_if_available_request` (a request with an ignore set) | `secure_the_ball_ignores_sure_hands_from_the_switch_on`, `u15j_switches_by_oracle_point` |

Notes: the 3.2.0 pick-up tests are pinned to `ServerRevision::base()` (`make_game`). Consummate Professional has no bb2025 skill definition in Rust yet (the bb2025 star data drops it, `data/star_players/bb2025.json`), so no bb2025 player can field it; the optional-modifier path is ported and unit-tested with the skill added to a test player.

**Group u15kb-4, catch (3 rows; open 61 -> 58).** n251, n252 and n273 are PR #323 (master 10-23), the same PR as the dodge and pick-up reworks, so they join OPTIONAL_DODGE_MODIFIERS (on at 1121); none of their intermediate states reaches an oracle point. The head lines of `mayUseSkillReRollAutomatically` from n349 (CATCH_MISSED_PASS) and n350 (CATCH_MISSED_BOMB) are ported behind those rows' own switches.

| row | switch | Java 3.2.0 (`ffb-java/ffb`) | Java oracle point (1121) | Rust | tests |
|---|---|---|---|---|---|
| n251, n252, n273 | OPTIONAL_DODGE_MODIFIERS (+ CATCH_MISSED_PASS_KEEPS_MODE / CATCH_MISSED_BOMB for the head lines) | bb2025 `StepCatchScatterThrowIn.java:167-192` (CLIENT_USE_SKILL: Blast It, the catch re-roll skill), `:503-600` catchBall (a re-roll rolls a fresh die; the report on every evaluation :537; the CatchBehaviour hook :577 used the Catch re-roll by itself on every mode, else the team re-roll `askForReRollIfAvailable(catcher, CATCH, min, false)` :592, reRollProperties dialog) | `StepCatchScatterThrowIn.java:126-129` (reRollUsed, awaitingRescue, modifierChosen, selectedModifierSkills), `:188-230` handleCommand (CLIENT_USE_SKILL for the catch re-roll skill; CLIENT_RE_ROLL_MODIFIER_CHOICE), `:242-266` handleModifierChoice (ReportSkillUse ADD_AGILITY_MODIFIER; the accepted-answer checks :246-252 are command validation), `:605-763` catchBall (the die kept; `modifierSelected` evaluates it again with no ReportCatchRoll :646-651 (n273); the Catch re-roll used by itself only when no option exists and `mayUseSkillReRollAutomatically` :732-734, else offered with the options), `:771-778` mayUseSkillReRollAutomatically (CATCH_SCATTER n251, CATCH_BOMB n252, a stalling roll), `:780-792` offerRescue (ReRollService for the catcher, any player; `ReRollModifierChoiceDialogParameterFactory(roll, options, combinations, reRollAllowed)`), `:797-804` resetCatchAttempt (scatterBall :813, bounceBall :869), `:973-977` / `:1010-1021` JSON; `CatchModifierSelectionService.java`; `CatchContext.java` (selectedSkills); `ConsummateProfessional.java:68-73`; head `:774-783` (CATCH_MISSED_PASS, CATCH_MISSED_BOMB) | bb2025 `shared/step_catch_scatter_throw_in.rs` (`rework_on`, `handle_command_1121`, `catch_ball_1121`, `may_use_skill_re_roll_automatically`, `reset_catch_attempt`, JSON keys written only by the rework); `util/catch_modifier_selection_service.rs` (new); `ask_for_re_roll_modifier_choice_for` (group u15kb-3) for a catcher who is not the acting player | `step_catch_scatter_throw_in::optional_catch_modifiers` (`a_loose_ball_catch_re_roll_is_asked_from_the_switch_on`, `may_use_the_catch_re_roll_automatically_by_mode`, `consummate_professional_rescues_the_kept_catch_die`, `the_rescue_state_round_trips_in_json`) |

Notes: the 3.2.0 tests `accepting_a_catch_reroll_does_not_itself_spend_from_the_bank` and `consumed_catch_reroll_rolls_a_fresh_die_not_the_stale_failed_roll` are pinned to `ServerRevision::base()`. The Blast It prompts of the failure path (3.2.0 :580-596, 1121 :676-727) stay as the 3.2.0 Rust port has them (not raised headless; unchanged by these rows). check_step_parameters: StepCatchScatterThrowIn's REPORTSKILLUSE is already listed for Java.

**Group u15kb-5, Right Stuff and interception (2 rows; open 58 -> 56).** n248 and n249 are PR #323 (master 10-23), the same PR as the dodge, pick-up and catch reworks, so they join OPTIONAL_DODGE_MODIFIERS (on at 1121), bb2025-gated because both Rust steps also serve the older editions. No intermediate state reaches an oracle point.

| row | switch | Java 3.2.0 (`ffb-java/ffb`) | Java oracle point (1121) | Rust | tests |
|---|---|---|---|---|---|
| n248 | OPTIONAL_DODGE_MODIFIERS | bb2025 `ttm/StepRightStuff.java:168-262` executeStep (a re-roll rolls a fresh die; ReportRightStuffRoll on every evaluation :208; the Swoop re-roll used by itself, else `askForReRollIfAvailable(thrownPlayer, RIGHT_STUFF, ...)` :245), `:265-` JSON | `ttm/StepRightStuff.java:88-90` (landingRoll, reRollUsed, awaitingRescue, selectedModifierSkills), `:217-239` handleModifierChoice (ReportSkillUse ADD_AGILITY_MODIFIER; the accepted-answer checks are command validation), `:262-271` the rescue answer, `:278-293` the die kept, the roll and FUMBLED_PLAYER_LANDS_SAFELY reported only on a fresh die, `:322` / `:343-363` offerRescue (Swoop used by itself only when no option exists, else listed as the dialog's reRollSkill; `ReRollModifierChoiceDialogParameterFactory`), `:378-383` / `:399-411` JSON; `RightStuffModifierSelectionService.java`; `ConsummateProfessional.java` RightStuffModifier | `ttm/step_right_stuff.rs` (`rework_on`, `offer_rescue`, the rework branches of `handle_command` / `execute_step`, JSON keys written only by the rework); `util/right_stuff_modifier_selection_service.rs` (new) | `step_right_stuff::optional_right_stuff_modifiers` (`consummate_professional_rescues_the_kept_landing_die`, `the_rescue_state_round_trips_in_json`) |
| n249 | OPTIONAL_DODGE_MODIFIERS | bb2025 `pass/StepIntercept.java:118-` executeStep, `:188-254` intercept (a fresh die every call; ReportInterceptionRoll :218; the interceptor's skill re-roll `UtilCards.getRerollSource(INTERCEPTION)` :237 used by itself, else `askForReRollIfAvailable` :243), `:256-` JSON | `pass/StepIntercept.java:78-80` (interceptionRoll, reRollUsed, awaitingRescue, selectedModifierSkills), `:177-197` handleModifierChoice (refused on an easy interception; the accepted-answer checks :182-189 are command validation), `:218-226` the rescue answer, `:283-337` intercept (the die kept; the report and EASY_INTERCEPT only on a fresh die), `:339-368` offerRescue (no options on an easy interception; the skill re-roll used by itself only when no option exists, else the ReRollService dialog for the interceptor), `:378-383` / `:393-405` JSON; `InterceptionModifierSelectionService.java`; `ConsummateProfessional.java` InterceptionModifier | `pass/step_intercept.rs` (`rework_on`, `intercept_1121`, the rework branches of `handle_command` / `execute_step`, JSON keys written only by the rework); `util/interception_modifier_selection_service.rs` (new) | `step_intercept::optional_interception_modifiers` (`consummate_professional_rescues_the_kept_interception_die`, `the_rescue_state_round_trips_in_json`) |

Notes: the dialog goes through `ask_for_re_roll_modifier_choice_for` (group u15kb-3), so the thrown player or the interceptor (not the acting player) is asked; the agents answer it with the existing ReRollModifierChoice / UseReRoll actions. Consummate Professional is not fielded in bb2025 Rust (dropped from the star data), so the path is proven by unit tests only. The other lines of the 1121 StepRightStuff diff (END_TURN, DropPlayerContext, THROWN_PLAYER_COORDINATE) belong to other rows and are not ported here.

**Group u15kb-6, Jump Up (2 rows; open 56 -> 54).** n241 (09-20) and n245 (10-03) reached master together on 10-23 with PR #323, so they join OPTIONAL_DODGE_MODIFIERS (on at 1121). n241's intermediate state (the modifier dialog with no team or Pro re-roll) reaches no oracle point; the port is the net 1121 state. bb2025 only; bb2016 / bb2020 keep the 3.2.0 classes (1121 only moved them to `mixed` / `bb2020`).

| row | switch | Java 3.2.0 (`ffb-java/ffb`) | Java oracle point (1121) | Rust | tests |
|---|---|---|---|---|---|
| n241, n245 | OPTIONAL_DODGE_MODIFIERS | `skillbehaviour/mixed/JumpUpBehaviour.java:44-95` (a re-roll rolls a fresh die; ReportJumpUpRoll on every roll :72; `askForReRollIfAvailable(..., JUMP_UP, minimumRoll, false)` :80, reRollProperties dialog; the re-roll used at the head of the hook :54-63); `step/action/select/StepJumpUp.java` (COMMON, AbstractStepWithReRoll keys only) | bb2025 `step/bb2025/action/select/StepJumpUp.java:44-51` (StepState roll, awaitingRescue, reRollUsed, endPlayerAction, selectedModifierSkills), `:86-90` / `:101-120` handleCommand (the offered re-roll skill; CLIENT_RE_ROLL_MODIFIER_CHOICE, ReportSkillUse ADD_AGILITY_MODIFIER; the accepted-answer checks :104-110 are command validation), `:152-162` failJumpUp, `:164-191` executeStep (the rescue answer: the re-roll used, roll reset; the reconnect guard :170-175 has no headless counterpart), `:194-224` JSON; bb2025 `skillbehaviour/bb2025/JumpUpBehaviour.java:43-91` (the die kept; ReportJumpUpRoll only on a fresh die with `reRolled = reRollUsed`; a failure asks the ReRollService with `ReRollModifierChoiceDialogParameterFactory(roll, options, combinations, !reRollUsed)`, else failJumpUp); `util/bb2025/JumpUpModifierSelectionService.java`; `ConsummateProfessional.java` JumpUpModifier | `step/action/select/step_jump_up.rs` (`rework_on`, `fail_jump_up`, the rework branches of `execute_step` / `handle_command`, JSON keys written only by the rework); `skill_behaviour/mixed/jump_up_behaviour.rs` (`execute_hook_1121`); `util/jump_up_modifier_selection_service.rs` (new) | `step_jump_up::optional_jump_up_modifiers` (`consummate_professional_rescues_the_kept_jump_up_die`, `the_team_re_roll_is_offered_and_a_decline_fails`, `nothing_to_offer_fails_at_once`, `the_rescue_state_round_trips_in_json`) |

Notes: the 3.2.0 tests of `step_jump_up.rs` are pinned to `ServerRevision::base()`. The `isBlockAction` -> `isBlockOrSpecialAction` rename belongs to n158 (a refactor). Consummate Professional is not fielded in bb2025 Rust; the path is proven by unit tests only.

**Group u15kb-7, Jump (11 rows; open 54 -> 43).** n250 (10-06) to n266 (10-15) reached master together on 10-23 with PR #323, so all join OPTIONAL_DODGE_MODIFIERS (on at 1121). Their intermediate states (n250's free modifiers asked inside the modifier dialog, n255's DT-less preview, n258's after-roll skill dialog, n259's Bounding Leap re-roll in the DT rescue, n266's automaticReRoll before the simplification) reach no oracle point and share the switch; the port is the net 1121 state. bb2025 only: the shared Rust `StepJump` keeps the 3.2.0 flow for bb2020 games and at base; the bb2020 JumpModifierFactory/JumpModifierCollection moves (n250, n256) change no outcome.

| row | switch | Java 3.2.0 (`ffb-java/ffb`) | Java oracle point (1121) | Rust | tests |
|---|---|---|---|---|---|
| n250, n257, n258, n259, n260, n262, n264, n266 | OPTIONAL_DODGE_MODIFIERS | `ffb-server/.../step/bb2025/move/StepJump.java:123-160` handleCommand (DIVING_TACKLE choice; the after-roll skill's CLIENT_USE_SKILL), `:161-208` executeStep (Bounding Leap re-resolved on every pass, DT forced off), `:225-337` leap (the after-roll skill asked with its own dialog / as `modificationSkill`; the skill re-roll used unless it is the undeclared Bounding Leap), `:339-388` checkDivingTackle (WOULD_NOT_HELP report and no dialog when DT cannot trip; re-roll offer, then the choice without description), `:390-420` JSON (USING_MODIFIER_IGNORING_SKILL_BEFORE_ROLL holding the after-roll flag) | bb2025 `step/bb2025/move/StepJump.java:83-107` (explanations; selectedModifierSkills, declinedFreeSkills, pendingFreeSkill, modifierChoiceOffered, freeModifiersOptional, modifierChoiceApplied), `:147-181` handleCommand (CLIENT_USE_SKILL only for the pending free skill :186-193; CLIENT_RE_ROLL_MODIFIER_CHOICE `commitModifierChoice` :206-236 incl. Swift As The Breeze as an option needing `succeedsWithoutModifiers` :241-245; `commitFreeModifierSkill` :251-263), `:278-327` executeStep (Bounding Leap resolved once :294-307), `:344-487` leap (the die kept for a modifier choice, `doRoll` :386-394; the pending Diving Tackle in the options :437-455; a declined free skill ends the rescue :443-461; Bounding Leap's re-roll automatic :465-471; askForRescue :524-538 via ReRollModifierChoiceDialogParameterFactory or the plain request with messages), `:489-517` findOptions / reRollSkillsToIgnore, `:547-577` askForFreeModifierSkill / freeModifiersOptional (StallingExtension.wouldEndOfTurnTriggerStallingRoll), `:579-652` checkDivingTackle (rescue first when DT trips; the DIVING_TACKLE choice always shown with a description), `:656-722` JSON; `ffb-common/.../factory/bb2025/JumpModifierFactory.java:94-191` (findDeclared / findUndeclared, preventsFreeSkillEffect, numberOfTacklezones); `modifiers/DivingTackleModifierService.java:27-39`; `ffb-server/.../util/bb2025/JumpModifierSelectionService.java` | `step/bb2025/move_/step_jump.rs` (`execute_step_1121`, `leap_1121`, `check_diving_tackle_1121`, `handle_command_1121`, `commit_modifier_choice`, `commit_free_modifier_skill`, `ask_for_free_modifier_skill`, `ask_for_rescue`, `free_modifiers_optional`, `json_fields_1121` / `init_json_fields_1121`; dispatched when `jump_modifier_selection_service::rework_on`); `util/jump_modifier_selection_service.rs` (new); `step/util_server_re_roll.rs` (`ask_for_reroll_if_available_request_with_messages`) | `step_jump::optional_jump_modifiers` (`consummate_professional_rescues_a_failed_jump`, `a_declined_rescue_fails_the_jump`, `the_team_re_roll_is_offered_and_rolls_again`, `swift_as_the_breeze_is_a_modifier_option`, `diving_tackle_is_always_asked`, `an_undeclared_diving_tackle_counts_in_the_rescue_options`, `a_free_jump_skill_is_asked_when_a_stalling_roll_is_at_stake`, `a_declined_free_skill_fails_the_jump`, `the_1121_state_round_trips_in_json`) |
| n255 (protocol) | OPTIONAL_DODGE_MODIFIERS | `ffb-common/.../dialog/DialogSkillUseParameter.java` (no messages) | `ffb-common/.../dialog/DialogSkillUseParameter.java` `messages`, toJsonValue `MESSAGE_ARRAY` | `ffb-model/src/dialog/dialog_skill_use_parameter.rs` `messages: Option<Vec<String>>`, written as `messageArray` only when set; only the 1121 jump's free-skill question sets it (init_from stays 3.2.0) | `dialog_skill_use_parameter::the_1121_messages_are_written_as_message_array`, `a_free_jump_skill_is_asked_when_a_stalling_roll_is_at_stake` |
| n255, n256, n263 (preview) | OPTIONAL_DODGE_MODIFIERS | `ffb-server/.../util/UtilServerPlayerMove.java` jumping branch (JumpModifierFactory over the 4-arg JumpContext: tackle zones, Prehensile Tail, Leap) | `UtilServerPlayerMove.java:147-153` with bb2025 `JumpModifierFactory.findUndeclaredModifiers:134-147` (every optional modifier of an every-turn skill, `SkillUsageType.isUsableEveryTurn`, plus an undeclared Diving Tackle accumulated before Leap); the dodge half of n263 (`minimumRollDodgePreview`) was ported with the dodge rows | `util/util_server_player_move.rs` (`add_move_square`, the rework arm); `jump_modifier_selection_service::find_undeclared` | `jump_modifier_selection_service::tests::the_preview_counts_an_undeclared_diving_tackle_and_every_turn_skills_only` |

Notes: the 3.2.0 tests of `step_jump.rs` are pinned to `ServerRevision::base()`. n256 (JumpModifierCollection to `mixed`, `UtilCards.getSkillToCancelProperty`) and n266 (findDeclared / findUndeclared split) are refactors folded into the port; their only behaviour (the 4-arg context becoming the preview) is the preview row. The 1121 `commitModifierChoice` / `isPendingFreeSkill` checks are ported as command validation (OfferedSkillService). Consummate Professional and Swift As The Breeze are not fielded in bb2025 Rust; those paths are proven by unit tests only. Rust bridge: the plain reRollModifierChoice / re-roll prompts are answered by the agents with `UseReRoll`, the free-skill question with `UseSkill`, the DIVING_TACKLE choice as before.

**Group u15ka-3b, Bretonnian Pastries feature (9 rows: 8 switch, 1 option).** Every pastries
commit (PR #381) and APOTHECARY_SENDER reach master in the one merge af63f5f66 (12-05), so no
oracle point sees an intermediate state: the 12-05 shape is ported behind one switch, on at
u14head only.

| row | port | Java 3.2.0 (`ffb-java/ffb`) | Java oracle point (u14head) | Rust | tests |
|---|---|---|---|---|---|
| n296, n381, n384, n380 | BRETONNIAN_PASTRIES | no pastries: bb2025 `StepApothecary.java` NO_APOTHECARY applies the injury; DO_REQUEST shows `DialogUseApothecaryParameter` without an inducement; `StepApothecaryMultiple.java:345-366` asks only about apothecaries | `KnockoutReserveService.java` (offer :59-65, isAnswer :72-79, decline :84-86, resetOffer :93-101, use :111-130); bb2025 `StepApothecary.java:157-165, 213-218, 368-375, 400-406`; `StepApothecaryMultiple.java:125-134, 278-292, 329, 462-519, 650-664`; `ReportBretonnianPastriesRoll`; `ApothecaryStatus` WAIT_FOR_PASTRIES_USE / USE_PASTRIES / DO_NOT_USE_PASTRIES; `Usage.KNOCKOUT_RESERVE`; bb2025 `InducementCollection` bretonnianPastries; `mixed/InjuryDescription.java:68-90` and `DialogUseApothecaryParameter` `inducementType` | `util/knockout_reserve_service.rs` (new), `step/bb2025/shared/step_apothecary.rs`, `step/bb2025/mutliblock/step_apothecary_multiple.rs`; `ffb-model` `report/bb2025/report_bretonnian_pastries_roll.rs` (new), `report_id.rs`, `report_factory.rs`, `enums/apothecary.rs`, `inducement/usage.rs`, `inducement/bb2025/inducement_collection.rs`, `bb2020/injury_description.rs`, `dialog/dialog_use_apothecary_parameter.rs` | service: `the_inducement_is_offered_for_a_knock_out_with_uses_left`, `a_two_moves_the_player_to_reserves_and_a_one_resets_the_offer`, `an_answer_names_the_injured_player_and_the_pastries`; StepApothecary: `a_knock_out_without_apothecary_is_offered_the_pastries_from_the_switch_on`, `used_pastries_on_a_two_put_the_player_in_reserves`, `a_failed_pastries_roll_offers_them_again_while_any_are_left`, `declining_the_pastries_alone_applies_the_knock_out`, `the_apothecary_dialog_carries_the_pastries_for_a_knock_out_from_the_switch_on`; StepApothecaryMultiple: `knock_outs_without_apothecary_are_offered_the_pastries_from_the_switch_on`, `the_apothecary_offer_carries_the_pastries_for_a_knock_out`, `used_pastries_put_one_player_in_reserves_and_the_other_is_asked_again`, `a_failed_pastries_roll_asks_again_while_any_are_left`; model: `bretonnian_pastries_exist_from_the_switch_on`, the report and description JSON tests |
| n311, n313 | BRETONNIAN_PASTRIES | as above | `StepApothecaryMultiple.java:380-388` (once per player), `:424-432` (success drops the player's results from `regenerationFailedResults`), `:439-449` (`canBeMovedToReserves`), `:451-456` + `:525-529` (double attacker down: successful pastries decide) | `step_apothecary_multiple.rs` (`knockout_reserve_players`, `can_be_moved_to_reserves`, the double attacker down branch) | `a_double_attacker_down_gets_the_pastries_once_and_they_decide_the_outcome` |
| n335 | BRETONNIAN_PASTRIES | `StepApothecaryMultiple.java:128-153` takes any CLIENT_USE_INDUCEMENT as the regeneration answer | `:124, :135, :146`: only no inducement or a REGENERATION one; `KnockoutReserveService.isAnswer` (the sender part is the server's APOTHECARY_SENDER check) | `step_apothecary_multiple.rs` UseInducement arms | `pastries_for_a_player_not_offered_them_are_unhandled` |
| n389 | BRETONNIAN_PASTRIES | `UtilServerStartGame` local defaults have no pastries option | `UtilServerStartGame.java:325-327` adds INDUCEMENT_BRETONNIAN_PASTRIES_MAX=5 | `util/util_server_start_game.rs` `add_default_game_options` (Rust's equivalent) | `local_games_allow_five_pastries_from_the_switch_on` |
| n336 | option INDUCEMENT_BRETONNIAN_PASTRIES_MAX (default 0, as Java); COST 15000 | - | `GameOptionFactory` (MAX 0, COST 15000); the collection entry reads both ids | `ffb-model` `game_option_id.rs`, `game_option_factory.rs`, the collection entry | `bretonnian_pastries_options_default_to_15000_and_0` |

Not ported with these rows: n380's legacy team id (`legacyTeamId`, a step loaded from an old
save) is save / reload only; the "DO_REQUEST with no apothecary left" branch of bb2025
StepApothecary belongs to n177 (group u15ka-4). Java's null apothecary status is Rust's NO_APOTHECARY
(`InjuryContext.apothecary_status` is not optional), so n380's null case is the NO_APOTHECARY
branch. The sender checks (`isFromHandledTeam`, `checkCommandIsFromPlayerTeam`) are the server's
APOTHECARY_SENDER check (`apothecary_answer_reaches_step`). StepApothecaryMultiple's working list
is Java's `regenerationFailedResults`; the players whose pastries succeeded are kept apart
(`knockout_reserve_players`) instead of being removed, so their results are still applied as
Java applies `injuryResults`.

**Group u15ka-4, Ball & Chain pitch invasion (1 row: switch).** PR #295 (2b9c0a9ee) reaches master
in 29e7b0cfd (08-06, after #291); on at 0909.

| row | port | Java 3.2.0 (`ffb-java/ffb`) | Java oracle point (0909) | Rust | tests |
|---|---|---|---|---|---|
| n177 | BALL_AND_CHAIN_PITCH_INVASION | `InjuryTypeBallAndChain.java:28` rolls the injury; bb2025 `StepApplyKickoffResult.java` `stunPlayers` publishes `stunPlayer`'s parameters and nothing consumes the chain INJURY_RESULT (JD-008); bb2025 `StepApothecary.java:327-340` DO_REQUEST always shows the dialog | `InjuryTypeBallAndChain.java:28` injury roll fixed {5,5}; bb2025 `StepApplyKickoffResult.java:821-846` pushes APOTHECARY(team mode: HOME / AWAY) + CONSUME_PARAMETER(INJURY_RESULT) per stunned player (:835-841) and publishes the result; bb2025 `StepApothecary.java:327-351` DO_REQUEST with no apothecary / plague doctor left: DO_NOT_USE_APOTHECARY + its ReportApothecaryRoll, no dialog (u14head :362-386 also offers the pastries alone) | `injury/injuryType/injury_type_ball_and_chain.rs`, `step/bb2025/kickoff/step_apply_kickoff_result.rs` (`stun_players`, ordered push/publish), `step/bb2025/shared/step_apothecary.rs` (DoRequest arm) | `the_injury_roll_is_a_fixed_five_five_from_the_switch_on` (base: `injury_is_set`), `a_pitch_invasion_pushes_an_apothecary_step_per_stunned_player_from_the_switch_on`, `a_request_without_apothecaries_is_declined_from_the_switch_on`, `a_request_without_apothecaries_offers_the_pastries_alone`; pinned to base: `officious_ref_stun_rolls_the_ball_and_chain_injury`, `a_pitch_invasion_discards_scatter_parameters_and_bb2025_drops_the_chain_injury`, `jd008_bb2025_pitch_invasion_hands_on_the_chain_injury_only_when_fixed` |

JD-008 (docs/JAVA_DEFECTS.md) is the 3.2.0 defect this row fixes upstream; the flag still applies
before the switch. The bb2025 Kickoff.java change of the commit is a comment only.

**Group u15ka-5, Dwarfen Grit / drop-player-context chain (11 rows: switch).** All eleven commits
are PR #273 (Garcangel/injury-modification), which reaches master as one merge, a2af67139
(2026-07-06), together with n121 (c4f069a34), whose switch DWARFEN_GRIT already exists. The rows
are therefore gated by DWARFEN_GRIT, on at 0909. In 3.2.0 every injury type below extends
InjuryTypeServer; at 0909 it extends ModificationAwareInjuryTypeServer (armourRoll / injuryRoll
under the shared handleInjury, `modification_aware_handle_injury` in Rust), so a broken armour
offers the defender's Dwarfen Grit. Steps and generators are gated on BB2025 as well
(`generator::bb2025::bb2025_revision`).

| row | port | Java 3.2.0 (`ffb-java/ffb`) | Java oracle point (0909) | Rust | tests |
|---|---|---|---|---|---|
| n119 | DWARFEN_GRIT | bb2025 `StepFallDown.java:86-95` drops the player, publishes INJURY_RESULT and END_TURN; `generator/bb2025/Move.java`, `BlitzMove.java`, `BlitzBlock.java` go FALL_DOWN → PLACE_BALL / GOTO | `StepFallDown.java:84-93` publishes only DROP_PLAYER_CONTEXT(ir, endTurn, true, …, ATTACKER, …, modifiedInjuryEndsTurn = endTurn); HANDLE_DROP_PLAYER_CONTEXT after FALL_DOWN in `Move.java:66`, `BlitzMove.java:57`, `BlitzBlock.java:89` | `step/bb2025/move_/step_fall_down.rs`; `generator/bb2025/{move_,blitz_move,blitz_block}.rs` (+ `server_revision` params, set at every push site) | `the_fall_is_a_drop_player_context_from_the_switch_on`, `the_fall_down_context_is_handled_from_the_switch_on` (Move, BlitzMove), `the_attacker_drop_contexts_are_handled_from_the_switch_on` (BlitzBlock); step_fall_down tests pinned to base |
| n120 | DWARFEN_GRIT | `InjuryTypeDropDodge.java:50`, `InjuryTypeDropDodgeForSpp.java:32` | `InjuryTypeDropDodge.java:47/77`, `InjuryTypeDropDodgeForSpp.java:29/57` (Arm Bar after the armour holds; on the injury only if not spent on the armour) | `injury_type_drop_dodge.rs`, `injury_type_drop_dodge_for_spp.rs`, helpers `standard_armour_roll` / `standard_injury_roll` | `the_drop_and_effect_injuries_offer_dwarfen_grit_from_the_switch_on` |
| n122 | DWARFEN_GRIT | `InjuryTypeDropGFI.java:28` | `InjuryTypeDropGFI.java:25/44` | `injury_type_drop_gfi.rs` | same |
| n123 | DWARFEN_GRIT | `InjuryTypeDropJump.java:42` | `InjuryTypeDropJump.java:38/64` | `injury_type_drop_jump.rs` | same |
| n124 | DWARFEN_GRIT | `InjuryTypeTTMLanding.java:27`; bb2025 `StepRightStuff.java:256-257` SteadyFootingContext(ir, [RightStuffCommand]); `ThrowTeamMate.java` no HANDLE | `InjuryTypeTTMLanding.java:24/43`; `StepRightStuff.java:255-258` DropPlayerContext(ir, hasBall, false, …, THROWN_PLAYER, …, hasBall); `ThrowTeamMate.java:44` HANDLE after STEADY_FOOTING | `injury_type_ttm_landing.rs`, `step/bb2025/ttm/step_right_stuff.rs`, `generator/bb2025/throw_team_mate.rs` | same; `a_failed_landing_is_a_drop_player_context_from_the_switch_on`, `the_landing_context_is_handled_from_the_switch_on` |
| n125 | DWARFEN_GRIT | `InjuryTypeTTMHitPlayer.java:27`, `InjuryTypeTTMHitPlayerForSpp.java:28`; bb2025 `StepInitScatterPlayer.java:336-340` DropPlayerCommand | `InjuryTypeTTMHitPlayer.java:24/43`, `…ForSpp.java:25/54`; `StepInitScatterPlayer.java:336-342` DropPlayerContext(ir, false, true, …, HIT_PLAYER); `ScatterPlayer.java:44` HANDLE | `injury_type_ttm_hit_player.rs`, `injury_type_ttm_hit_player_for_spp.rs`, `step/bb2025/ttm/step_init_scatter_player.rs`, `generator/bb2025/scatter_player.rs` | same; `the_landed_upon_player_is_a_drop_player_context_from_the_switch_on`, `the_hit_player_context_is_handled_from_the_switch_on`; three deferred-command tests pinned to base |
| n126 | DWARFEN_GRIT | `InjuryTypeThrowARockStalling.java:23`; bb2025 `StallingExtension.java:99-101` DropPlayerCommand | `InjuryTypeThrowARockStalling.java:20/33`; `StallingExtension.java:100-103` DropPlayerContext(ir, false, true, …, HIT_PLAYER); `EndPlayerAction.java:35`, `EndTurn.java:26` HANDLE | `injury_type_throw_a_rock_stalling.rs`, `step/bb2025/shared/stalling_extension.rs`, `generator/bb2025/{end_player_action,end_turn}.rs` | same; `a_connecting_rock_is_a_drop_player_context_from_the_switch_on`, `the_stalling_rock_context_is_handled_from_the_switch_on` (×2); `a_connecting_rock_carries_an_injury_result` pinned to base |
| n127 | DWARFEN_GRIT | `InjuryTypeFireball.java:28`; bb2025 `StepSpecialEffect.java:157-160` DropPlayerCommand | `InjuryTypeFireball.java:25/43`; `StepSpecialEffect.java:156-161` DropPlayerContext(ir, false, true, …, SPECIAL_EFFECT); `SpecialEffect.java:30` HANDLE | `injury_type_fireball.rs`, `step/bb2025/special/step_special_effect.rs`, `generator/bb2025/special_effect.rs` | same; `fireball_and_bomb_are_drop_player_contexts_from_the_switch_on`, `the_effect_drop_context_is_handled_from_the_switch_on`; fireball command test pinned to base |
| n128 | DWARFEN_GRIT | `InjuryTypeBombWithModifier.java:29`, `…ForSpp.java:29`; bb2025 `StepSpecialEffect.java:183` SteadyFootingContext(ir, [command]) | `AbstractInjuryTypeBombWithModifier.java:27/53`; `StepSpecialEffect.java:183-184` DropPlayerContext(ir, playerId, SPECIAL_EFFECT, true) + the DropPlayerFromBombCommand | `injury_type_bomb_with_modifier.rs` (`bomb_armour_roll`, `bomb_injury_roll`), `injury_type_bomb_with_modifier_for_spp.rs`, `step_special_effect.rs` | same |
| n129 | DWARFEN_GRIT | `InjuryTypeKegHit.java:27` | `InjuryTypeKegHit.java:24/43` | `injury_type_keg_hit.rs` | same |
| n130 | DWARFEN_GRIT | `InjuryTypeSabotaged.java:22`; bb2025 `StepDropFallingPlayers.java:213-214` SteadyFootingContext(ir, commands); `Block.java` / `BlitzBlock.java` no HANDLE after the attacker STEADY_FOOTING | `InjuryTypeSabotaged.java:19/31`; `StepDropFallingPlayers.java:212-216` DropPlayerContext(ir, actingPlayerId, ATTACKER, true) + commands; `Block.java:101`, `BlitzBlock.java:103` HANDLE | `injury_type_sabotaged.rs`, `step/bb2025/shared/step_drop_falling_players.rs`, `generator/bb2025/{block,blitz_block}.rs` | same; `a_falling_attacker_is_a_drop_player_context_from_the_switch_on`, `the_attacker_drop_context_is_handled_from_the_switch_on`, `the_attacker_drop_contexts_are_handled_from_the_switch_on` |

**Group u15ka-6, base fix (no row).** 3.2.0 and 0909 `StepHandleDropPlayerContext` call
`UtilServerPlayerMove.updateMoveSquares(gameState, actingPlayer.isJumping())` after every handled
context (bb2020 `:160`, bb2025 `:161`); the Rust steps did not, so the move squares the agents
read stayed stale after a drop. Fixed at base in both editions, no switch
(`a_handled_context_updates_the_move_squares` ×2).

Group C base change (n36 commit): bb2025 StepBlockRollMultiple now removes the acting team's
Cheering Fans assist after each target's roll, as 3.2.0 does (`StepBlockRollMultiple.java:234`);
Rust had dropped the call, so the assist survived a multiple block. n177 was ported twice
(u15kc and u15ka-4); the merge keeps u15ka-4's port.

Group C rows left open by u15kc, n393 + n410 (Trickster against Hypnotic Gaze, Black Ink, the
Zoat gaze and Look Into My Eyes), are closed by group u15kd below.

**Consummate Professional, bb2025 (mismatch fix, no ledger row).** 3.2.0 has only `skill/bb2020/special/ConsummateProfessional.java` (:26 canRerollSingleDieOncePerPeriod, :27 SINGLE_DIE -> CONSUMMATE_PROFESSIONAL); its bb2025 SkillFactory does not resolve the skill. The bb2025 class arrives with 02ec68aa9 (n226, OPTIONAL_DODGE_MODIFIERS; 1121 and head `skill/bb2025/special/ConsummateProfessional.java:36-79`): seven -1 optional modifiers, no property, no re-roll source. Rust's one `SkillId::ConsummateProfessional` carried the bb2020 property and source in every edition; `properties_for` / `reroll_sources_for` now give none for bb2025, and the single-die re-roll lookups (`step/util_server_re_roll.rs`, bb2025 `step_block_roll.rs`, `step_block_roll_multiple.rs`, mixed `abstract_step_multiple.rs`, bb2025 `step_apothecary.rs`, `step_apothecary_multiple.rs`) read the edition's properties. Base-neutral: no bb2025 team or star fields the skill (`data/star_players/bb2025.json` lists it under Griff Oberwald's `dropped_skills`). The server's command decoding and `bot_wire.rs` keep the union (no rules there; the engine never offers a bb2025 CP re-roll). Tests: `consummate_professional_re_roll_properties_are_bb2020_only`, `consummate_professional_is_a_re_roll_skill_in_bb2020_only`.

**Checked, matches Java (u15ka, no change):** with RE_ROLL_SKILL_ALWAYS_RESOLVED on and the jump rework off, Rust `ask_core` re-resolves a missing re-roll skill without the caller's ignore set, so the 3.2.0-shaped StepJump can list an unused, undeclared Bounding Leap. 0909 Java does the same: bb2025 `StepJump.java:309-324` passes `ignoreSkills`; `UtilServerReRoll.java:48` gets null, and `:51` hands that null to the player overload, whose `ReRollRequest.forPlayer` (`:85`) has an empty ignore set; then `ReRollService.java:37-40` resolves the Bounding Leap. The 1121 code is unchanged on that overload (`UtilServerReRoll.java:44-48`). The 1121 StepJump asks through `ReRollRequest.forActingPlayer(...).ignoreSkills(...)` (`StepJump.java:529-537`), which Rust's `ask_for_reroll_if_available_request_with_messages` mirrors.

### Group u15kd, Trickster against gazes and star player rules

**Group u15kd, Trickster against Hypnotic Gaze, Black Ink, the Zoat gaze and Look Into My Eyes (2 rows, 1 switch; open 9 -> 7).**
n393 (15a4fc06e, FOR_GAZE) and n410 (3251a6f1f, TricksterTrigger replaces FOR_GAZE) reached
master together on 12-12, so no oracle point sees n393's state; one switch ports the end state at
3251a6f1f (on at u14head). 3.2.0 has no `init` in StepTrickster and no TRICKSTER outside the block
sequences, so the base keeps the BLOCK default and the 3.2.0 sequences.

| row | switch (master) | Java 3.2.0 (`ffb-java/ffb`) | Java oracle point (head) | Rust | tests |
|---|---|---|---|---|---|
| n393, n410 | TRICKSTER_GAZE (12-12, u14head; at 3251a6f1f) | bb2025 `StepTrickster.java`: no `init`, the game's defender, `cancelsSkill` always counts, DEFENDER_POSITION always; `generator/bb2025/Move.java:31-32` DUMP_OFF, HYPNOTIC_GAZE; `generator/bb2025/LookIntoMyEyes.java:25-26` no TRICKSTER; `StepBlackInk` / `StepAutoGazeZoat` confuse the chosen target at once | head `StepTrickster.java:84-100` (`init`: TRICKSTER_TRIGGER, TARGET_PLAYER_ID), `:203` (target), `:210-213` (HYPNOTIC_GAZE needs `isGazeAttempted` :286-294; the cancelling skill counts for BLOCK only), `:253-255` (DEFENDER_POSITION for BLOCK only), `:267-269` + `pushPickUpSequence` `:300-305` (PICK_UP failure to its own SCATTER_BALL), `:313-316` (STAR_PLAYER_RULE `updateMoveSquares` in `leave`), `:341-342`, `:371-373` (JSON); `TricksterTrigger.java`; `TricksterService.java:26-37`; `StepBlackInk.java:175-180`, `StepAutoGazeZoat.java:175-180` (`tricksterHandled`, JSON `:211/:226`, `:210/:225`); `generator/bb2025/Move.java:33`; `generator/bb2025/LookIntoMyEyes.java:28` | bb2025 `block/step_trickster.rs` (`trigger`, `target_player_id`, `init_parameter`, `is_gaze_attempted`, `pick_up_sequence` through `StepOutcome::ordered` so the push lands between Java's publishes); new `block/trickster_trigger.rs`, `util/trickster_service.rs`, `StepParameter::TricksterTrigger`; `step_black_ink.rs`, `step_auto_gaze_zoat.rs`; generators `bb2025/move_.rs`, `bb2025/look_into_my_eyes.rs` (`server_revision` in the params; callers pass `game.server_revision`). The generator changes sit in switch blocks, which `check_generator_ports.py` drops (77 equal); `check_step_parameters.py` lists TRICKSTER_TRIGGER as an upstream key and StepTrickster's TARGET_PLAYER_ID accept and GOTO_LABEL_ON_FAILURE sequence parameter under the switch | `trigger_and_target_are_init_parameters`, `hypnotic_gaze_trigger_needs_an_attempted_gaze`, `star_player_rule_moves_the_target_and_restores_move_squares`, `outside_a_block_the_pick_up_steps_are_pushed`, `trigger_and_target_in_the_json_from_the_switch_on`, `names_round_trip` (TricksterTrigger), `no_trickster_target_pushes_nothing`, `trickster_target_pushes_the_step_over_the_caller` (upstream `TricksterServiceTest`), `a_trickster_target_may_move_before_the_ink_from_the_switch_on`, `a_trickster_target_may_move_before_the_zoat_gaze_from_the_switch_on`, `trickster_handled_in_the_json_from_the_switch_on`, `trickster_precedes_the_gaze_from_the_switch_on` (Move), `trickster_precedes_the_steal_roll_from_the_switch_on` (LookIntoMyEyes) |

Checks (u15kd): `cargo test --workspace` green, no existing test needed pinning; generator ports
77 equal / 0 differ; step parameters 107 differ (baseline); skill behaviours 0 differ; skill
properties 0/0; tracker 0 missing; acceptance tapes 88 / 88; base gate (`--mask 0x1F --n 3`, 10
cells, in-repo jar) 30/30 on parity, reports, events and stack (seeds 1243835-1244014).

**Group u15kb-8, dump-off pass block (7 rows to 2 switches; open 7 -> 0).** n278, n280, n281 and n283 (b3664af23, 1cc47fa52, 43a845f6c, 351cdeed9) reach master together in PR #331 (922a3244d, 10-24): DUMP_OFF_PASS_BLOCK. n317, n318 and n319 (a7f1bfe9a, e0cc1b05e, ea4c4c2da) reach master together in PR #348 (e8b09ee60, 10-30): PASS_BLOCK_TEAM_RE_ROLL. Both are on at 1121; no oracle point sees the states inside a PR (n318's pass-blocker drop change is reverted by n319 in the same PR). n278's bb2020 half is reverted by n279 (none). Every switched path is bb2025.

| row | port | Java 3.2.0 (`ffb-java/ffb`) | Java oracle point (1121) | Rust | tests |
|---|---|---|---|---|---|
| n278, n280 | DUMP_OFF_PASS_BLOCK | mixed `StepPassBlock.java:125-131` no pass block on a DUMP_OFF throw | bb2025 `StepPassBlock.java:130-133` (dump off allowed), `:305-313` findPassBlockers without the interrupted player, `:246-255` the active team keeps playing, `ActingPlayer.snapshot()`, defender cleared; `:193-197` `restoreFrom` + defender at the end; json ACTING_PLAYER / DEFENDER_ID | `step/mixed/pass/step_pass_block.rs` (`dump_off_pass_block`, `find_pass_blockers_excluding_interrupted`, `old_acting_player`, `old_defender_id`) | `a_dump_off_opens_the_pass_block_of_the_active_team_from_the_switch_on` |
| n281 (protocol: TurnMode `dumpOffPassBlock`) | DUMP_OFF_PASS_BLOCK | `TurnMode` without DUMP_OFF_PASS_BLOCK; PASS_BLOCK checks | `TurnMode.java:26, :45-50` (DUMP_OFF_PASS_BLOCK, `isPassBlock()`); bb2025 `StepPassBlock` sets it and saves / restores the target selection; `RollMechanic.java:526-530` no Pro in it; `DumpOffBehaviour.java:48-51` no Dump-off in it; `isPassBlock()` in `UtilPlayer`, `StepEndTurn`, `StepFallDown`, `StepMoveDodge`, `StepEndFeeding`, `UtilServerInjury`, `UtilServerPlayerMove`, client `ClientStateFactory` / `MoveLogicModule` | `ffb-model` `turn.rs` (`DumpOffPassBlock`, `is_pass_block`), `util_player.rs`; engine `roll_mechanic.rs` (`is_pro_re_roll_available`), `skill_behaviour/bb2025/dump_off_behaviour.rs`, bb2025 `step_end_turn.rs`, `move_/step_fall_down.rs`, `shared/step_end_feeding.rs`, `abstract_step_with_re_roll.rs`, `util_server_injury.rs`, `util_server_player_move.rs`, bb2025 `shared/step_steady_footing.rs` `is_during_activation` (head :267 `isPassBlock()`); `ffb-client` state factory / dispatch / move logic; agents' pass-block window rules (`agent/mod.rs`, `random_agent.rs`) | `no_pro_but_team_re_rolls_in_a_dump_off_pass_block`; `a_dump_off_pass_block_offers_no_dump_off`; the step test above |
| n283 | DUMP_OFF_PASS_BLOCK | `UtilActingPlayer.java` resets every other MOVING player to STANDING; StepPassBlock sets every player's active flag | `UtilActingPlayer.java:105-109` not in DUMP_OFF_PASS_BLOCK; bb2025 `StepPassBlock.java:266-275` skips the interrupted player; bb2025 `StepInitSelecting.java:117-119` rejects a MOVING player in a pass block mode | `util_server_steps.rs` `reset_blocked_and_moving_players`; `step_pass_block.rs`; bb2025 `shared/step_init_selecting.rs` `interrupted_by_dump_off` | `the_interrupted_player_keeps_moving_in_a_dump_off_pass_block`; `the_interrupted_player_cannot_be_selected_in_a_pass_block_from_the_switch_on` |
| n317 | PASS_BLOCK_TEAM_RE_ROLL | bb2025 `RollMechanic` prohibits team re-rolls in PASS_BLOCK; acting team / `getTurnData()` | bb2025 `RollMechanic.java:67-72` (PASS_BLOCK not prohibiting), `:570-581` `isHomeTeamActive` / `findReRollTeam` / `findReRollTurnData` used by `useTeamReRolls` :369, `useMascot` :409, `checkTeamCaptain` :420, `isMascotAvailable` :536, `isSingleUseReRollAvailable` :547, `isTeamReRollAvailable` :553-568, `findTeamReRollProperties` :657 | `mechanic/bb2025/roll_mechanic.rs` (`re_roll_home_team`, `re_roll_team`, `re_roll_turn_data(_mut)`), `mechanic/roll_mechanic.rs` availability, `step/util_server_re_roll.rs` (offer, properties, use, mascot, Team Captain) | `the_thrower_s_team_re_rolls_in_a_pass_block_from_the_switch_on` |
| n318, n319 | PASS_BLOCK_TEAM_RE_ROLL | `StepPassBlock` leaves the last pass blocker's move squares | bb2025 `StepPassBlock.java:214-218` clearMoveSquares, recomputed for a dump-off's interrupted action (n318's drop change reverted by n319) | `step_pass_block.rs` (`pass_block_clears_move_squares`) | `the_last_pass_blocker_s_move_squares_go_from_the_switch_on`; the dump-off step test |

Notes: the 3.2.0 tests of `step_pass_block.rs` are pinned to `ServerRevision::base()`. The new step state (oldActingPlayer, oldDefenderId, oldTargetSelectionState) is not written to the step json, like PASS_BLOCK_KEEPS_OLD_PLAYER_STATE's: `json_fields` sees only the rules. `restoreFrom` is a copy of the snapshot (every field Java restores; the used skills are the snapshot's after `setPlayerId`). The ParityRunner and the 3.2.0 jar never see DUMP_OFF_PASS_BLOCK; the Rust agents treat it as a pass-block window. The BC decision-record filters (`decision_record.rs`, `replay/decisions.rs`, `model_agent.rs`) still list PASS_BLOCK only.

### Open rows (0)

None.
<!-- u15j ledger end -->

## U1.6 Follower clean-up (2026-12-15)

### Jar and profile per replay

`scripts/replay_profile.py` picks a replay's oracle point from its date: the replay's
`game.started` (the first `"started"` of the `.ffbr`) against the first start each point serves.
The table, its reasons and the jar paths are in the script's docstring:

| point | serves replays started from | jar |
|---|---|---|
| 3.2.0 | (before 0909; buckets A, B, bb2020, the 2011-era bb2016) | the base jar (`--jar`) |
| 0909 | 2026-09-09T19:34 (b53c68235's commit time) | `D:/ffb_star/bin/ffb-ai-u14-0909-f3.jar` |
| 1121 | 2026-11-21T09:00 (the deploy, between 08:36 and 09:47) | `D:/ffb_star/bin/ffb-ai-u14-1121-f3.jar` |
| u14head | 2026-12-13T00:00 | `D:/ffb_star/bin/ffb-ai-u14-head-f3.jar` |

The dates agree with `docs/upstream/replay_builds_bb2025.csv` on all 776 rows found (OLD → 0909
690, NEW → 1121 82, the STR games by their start → 0909 4). The follower writes its point into
the tape's `meta.json` (`revision`: "3.2.0" or the point's short commit), and Rust's
`tape_replay` replays at that `ServerRevision`, so the jar chooses both sides' profile.

`scripts/replay_suite.py` groups a run's replays by jar and runs at most `--workers` JVMs at a
time, replays each tape with Java's TapeReplay on the jar that recorded it, and `check` lists a
tape whose meta revision is not the point its date picks (`profile ... (N off)`).
`--profile auto` picks a point per replay and `--profile <point>` uses one point for all. With
no flag, the manifest's `profile` holds, else 3.2.0. `docs/replay_suite.json` was recorded on the
3.2.0 jar, and auto is not better everywhere (below). `FFB_ORACLE_JAR_BUILD` selects another
`-fN` build of the oracle jars, to compare followers.

### Exclusions: none deleted

Each exclusion was mapped to its switch (U1.4 table, "The named limits and drifts mapped to
commits"). The ones with a switch were then deleted, in-repo and in the three u14 followers
(`-f4` jars):

- K1 (END_MOVING_CLEARS_DEFENDER)
- K2 (PV_BLITZ_ENDS_ACTIVATION)
- K7 and K20 (OPTIONAL_DODGE_MODIFIERS)
- K8 (GRAB_SIDESTEP_BLITZ_OPTION)
- the always-asked Dodge round trip and the defaultValueKey (DODGE_BLOCK_SETTING)
- D1 (LEADER_MARKED_USED_ON_PITCH)
- D3 (OPTIONAL_DODGE_MODIFIERS)
- D7 and D15 (TEAM_CAPTAIN_SAVES_LEADER)
- D9 (PASS_BLOCK_KEEPS_OLD_PLAYER_STATE)
- D10 (SELF_INJURY_HAS_ATTACKER)
- D13 (EXPLICIT_TEAM_RE_ROLL_SOURCES)
- D16 (BALLISTA_RE_ROLL_OFFERED)

The re-follow below showed that the oracle jars still need them, so every deletion was reverted.
The follower is unchanged from a1c60c412, and the u14 branches went back to the f3 sources
(revert commits on top: u14-0909 502ecb3a3, u14-1121 14ab8958f, u14-head 47a7152b4). Same jar,
with and without the exclusions, on the 30 replays that stopped earlier:

- 17 went further with the exclusions; 13 stopped at the same place.
- On the 88 acceptance tapes, 73 reached the whistle without the exclusions and 88 with them.

Evidence the mapping is wrong for the step-over, not that the step-over is wrong:

- **K1.** The 0909 jar (after 9519cdc3f, 08-23) and the 1121 jar still roll Foul Appearance at
  the blitz move (`foulAppearanceRoll` in the move's sync, then the blitz ends at the block).
  The replays roll it once, at the block: 1965673 sync 84 and 1964135 sync 436 (OLD), 1966164
  sync 327 (NEW), 1897800 (B, 3.2.0 jar).
- **D15.** The 0909 jar reports "Team ReRoll" where the OLD replay reports "Leader" (1965883 sync
  465).
- **D7.** A failed Mascot followed by the team re-roll: the OLD replays report `mascotUsed`, then
  "Team ReRoll" (1965062 sync 1728).

Kept, by reason:

| exclusion | why kept |
|---|---|
| K1, K2, K7, K8, K20, the Dodge round trip, D1, D3, D7, D9, D10, D13, D15, D16 | The switch exists in Rust, but the oracle jar of the replay's date does not reproduce the replay's server; deleting the exclusion stops replays earlier. |
| D2, D4, D11, D12, D14 | Display bookkeeping, unmatched upstream, no switch. |
| D5 | Unmatched upstream. |
| D6, D8 | Switches exist (04-03, 04-06), but buckets A and B (a 3.2.3 server) have no oracle point and follow on 3.2.0. |
| D17–D22 | 2011-era bb2016 servers; no jar exists. |
| Multi-block numbering and re-send, late dialog close, timer flag, marker syncs, inducement order | No rule difference. |

### Validation

Sample: 139 replays. The 88 acceptance tapes of `U14_FIXED_BY_BUILD.txt`, plus 51 more
(`random.Random(1216)`, not in the acceptance set):

- bb2025: A 3, B 1, STR 3, NEW 12, OLD 21
- 5 bb2020 and 5 bb2016 from the suite manifest
- the one 2026-11 bb2016 replay

Columns:

- **old**: every replay on the 3.2.0 jar.
- **auto f3**: a point per replay, all exclusions (what this item ships).
- **auto f4**: a point per replay, exclusions deleted (reverted).

| group | n | whistles old | auto f3 | auto f4 | f3 vs old: later / earlier / same |
|---|---|---|---|---|---|
| acceptance OLD (0909) | 67 | 0 | 67 | 55 | 67 / 0 / 0 |
| acceptance NEW (1121) | 21 | 0 | 21 | 18 | 21 / 0 / 0 |
| sample OLD (0909) | 21 | 16 | 7 | 3 | 3 / 11 / 7 |
| sample NEW (1121) | 12 | 5 | 3 | 2 | 6 / 2 / 4 |
| sample STR (0909) | 3 | 0 | 0 | 0 | 1 / 1 / 1 |
| sample A, B (3.2.0) | 4 | 1 | 1 | 0 | 0 / 0 / 4 |
| sample bb2020 / bb2016 (3.2.0) | 10 | 3 | 3 | 3 | 0 / 0 / 10 |
| sample bb2016 2026-11 (0909) | 1 | 0 | 0 | 0 | 0 / 0 / 1 |
| **total** | 139 | 25 | 102 | 81 | 98 / 14 / 27 |

Tapes:

- Both tapes OK on all 139 in every run: no tape got worse.
- Auto f3 compared 143,931 commands per side; old compared 100,595.
- `profile` 0 off.

The Rust side is the u15 head (a1c60c412).

On the jar of their date, the stops the acceptance replays were selected for (all 88) now pass.

The 14 that stop earlier are not caused by exclusions: they stop at the same place with or without
them. The replay's server played them the way 3.2.0 does, and the upstream point of its date does
not. Examples:

- **Re-roll source.** A block re-roll the replay takes as "Team ReRoll" or "Brilliant Coaching
  ReRoll", where the 0909 engine offers Pro or Hatred (1963918, 1964597, 1964726, 1964861,
  1964935, 1965510).
- **Quick Snap.** The `kickoffSequenceActivations` reports (1963753 sync 44).
- **Kick-off return.** 1964250 sync 64.

### Middle oracle point

Both buckets are mixed. The OLD replays show changes dated after 0909: the explicit re-roll
sources (11-04) and Foul Appearance at the block. They also show 3.2.0 behaviour that master at
0909 has lost (the 14 above).

Moving OLD to the 1121 jar is no better. On 35 OLD-dated replays (25 sample, 10 acceptance) the
1121 jar:

- went further on 4;
- stopped earlier on 8 (e.g. 1965041 1232 → 72, 1963966 1247 → 333);
- left the rest within a few commands.

So FUMBBL did not run master at any one commit. Its builds look like a release line (3.2.x)
with cherry-picks. A middle point between two master commits would not fit. What would fit is
the FUMBBL build itself: the 3.2.x release with the same cherry-picks, plus one for buckets A
and B (3.2.3). That point needs an upstream jar built outside this repo, so it is a decision for
U1.4's owner, not done here.

Until then, auto is opt-in, used for re-follows that target the acceptance set, and the suite
stays on 3.2.0.
