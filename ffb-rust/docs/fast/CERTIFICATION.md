# Fast BB2025 core: certification report (m37, 2026-12-29)

This report is for sign-off. It says what was compared, how, what came out, what is not
covered, and how fast the fast core is. The machine-readable record is
[`docs/fast_cert_manifest.json`](../fast_cert_manifest.json); the run-by-run detail is in
[COVERAGE_STATUS.md](COVERAGE_STATUS.md) (top section "m37 certified", rounds 16-19 of lane S,
lane T's sections) and [SPEED.md](SPEED.md) ("State at m37"). m37 replaces the m36 certificate
of 12-27; what m36 left open and how m37 closed it is in section 6.

**Source certified:** commit `886f5ca35` (branch `fast-core-start`, merged into `fast-core`).
After it, only harness and documentation commits: `0e1ca7bba` (cache_run.rs: the team-file
digest is read under the teams lock, section 5), the docs and tools of the finalize, and the
merge of `ff980598d` (one matchup file: lane T's bncrush scene lines at scene version 3).
**Builds certified (frozen copies):**

| exe | sha256 | profile and flags |
|---|---|---|
| `D:/ffb_fast/m37.exe` | `35bc07a63673b29ba9a75c6d3f3c515854e9ea88eff55b35313216e04ac1aab0` | `release` (opt-level 3), `RUSTFLAGS=-Awarnings`, `cargo build --release -j 3 -p ffb-fast-bridge --bin fast-bench` |
| `D:/ffb_fast/m37_debug.exe` | `36de831793d6cd9e0ce7661900183e06d2c83be802236fff8a16af5b65c375e1` | `debugopt` (release with opt-level 1, `debug-assertions` and `overflow-checks` on), same command with `--profile debugopt` |

The same two files ran lane S's sets as `D:/ffb_fast/runs_start/m37s_cert.exe` and
`m37s_cert_debug.exe`; lane T ran its sets on its own build of the same source in its own
target directory, `D:/ffb_fast/m37t_cand.exe` (sha256 `74e4620c…3e9bb`) and
`m37t_cand_debug.exe` (`e3b895ff…44957`) by their names (lane T's round 17 report is the
record; another target directory gives other bytes). m36 was built with the `fast` profile (fat LTO); m37 is the plain release profile, so
the speed figures below are not a profile gain.

**Oracle:** the existing Rust engine in the same tree (`crates/ffb-engine`, unchanged since
`ffe455631`, the behaviour-neutral m34 exception). Java was never run (decision N6), so there is
no Java figure anywhere in this report.

## 1. What "parity" means here

The fast core (`crates/ffb-fast`) is a second BB2025 simulation. It is at parity with the
existing engine when, for the same teams, options, seed and actions:

- the same dice are drawn in the same order, on both random streams;
- the game stops for a decision at the same moments, with the same prompt;
- the state at every decision is the same, field by field (the fast `Position` built from the
  existing engine by `ffb-fast-bridge/src/convert.rs` against the fast engine's own,
  `runner::compare_view`; nothing skipped, masked or inferred since m34).

Each set is played by the differential runner (`fast-bench --diff`): one process, both
engines, one agent choosing on the existing engine's state, the action applied to both. The
slow engine's side is recorded once per key and replayed later; a recording is decoded and
compared when it is made. New in m37, on every set:

- `--legal-oracle`: at every decision the fast `legal()` list is compared code by code with
  the commands the existing engine accepts there (missing = a command the engine takes that the
  list lacks; extra = a listed code the engine refuses or the fast core cannot play).
- `--legal-early`: `legal()` stops a trial at its first die (on by default since m37, section
  3); the side check runs the full trial for every stopped one and counts a verdict that
  differs ("early wrong").

## 2. Coverage and results

### Lane S: the eleven sets, with the skill echo

The m36 sets with `harnessForce=skillecho@3` (the engine's random agent answers a skill prompt
with the skill it is asked about; section 6), recorded fresh into `D:/ffb_fast/cache_m37_cert`
(full: 3,400 games replayed from that cache after a restart, 10,212 recorded). Command:
`m37s_cert.exe --diff --cache D:/ffb_fast/cache_m37_cert --legal-oracle --legal-early
--threads 3-6 --agent both [set flags] --matchups D:/ffb_fast/runs_start/matchups/m37s_r17e_<set>.txt
--out D:/ffb_fast/cert_m37/<set>` (`docs/fast/tools/cert_m37s.sh`).

| set | flags | games | decisions | differences | panics | STOPs | OUTs | oracle equal = checks | missing | extra | early stops | early wrong |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| full | | 13,612 | 10,240,160 | 0 | 0 | 0 | 0 | 10,220,525 | 0 | 0 | 3,770,557 | 0 |
| star | | 6,560 | 4,959,042 | 0 | 0 | 0 | 0 | 4,946,203 | 0 | 0 | 1,914,581 | 0 |
| options | | 1,000 | 758,401 | 0 | 0 | 0 | 0 | 758,318 | 0 | 0 | 344,776 | 0 |
| skill_dir | | 862 | 646,446 | 0 | 0 | 0 | 0 | 646,002 | 0 | 0 | 247,328 | 0 |
| forced2 | bias, cash | 760 | 525,383 | 0 | 0 | 0 | 0 | 523,719 | 0 | 0 | 590,540 | 0 |
| forced | bias | 720 | 492,960 | 0 | 0 | 0 | 0 | 491,680 | 0 | 0 | 283,625 | 0 |
| bias | bias | 492 | 335,936 | 0 | 0 | 0 | 0 | 335,929 | 0 | 0 | 157,310 | 0 |
| forced3 | bias, cash | 460 | 319,527 | 0 | 0 | 0 | 0 | 318,607 | 0 | 0 | 336,960 | 0 |
| options2 | bias, cash | 280 | 219,106 | 0 | 0 | 0 | 0 | 218,498 | 0 | 0 | 193,152 | 0 |
| inducement | bias, cash | 200 | 136,967 | 0 | 0 | 0 | 0 | 136,423 | 0 | 0 | 165,529 | 0 |
| inducement_same | bias, cash, same star | 20 | 14,033 | 0 | 0 | 0 | 0 | 13,993 | 0 | 0 | 9,122 | 0 |
| **total** | | **24,966** | **18,647,961** | **0** | **0** | **0** | **0** | **18,609,897** | **0** | **0** | **8,013,480** | **0** |

(bias = `--coverage-bias 1`, cash = `--inducement-cash 2000000`, same star =
`--hire-same-star`.) The oracle checks are fewer than the decisions by the waits `legal()` does
not list whole: the purchase at BuyInducements (`Unsupported`) and the kick-off result's
overflow (`Overflow`); never a cut list.

### Lane S: scenes and forced sets

| set | what it holds | games | decisions | differences | panics | STOPs | OUTs | oracle equal = checks | missing / extra | early stops (wrong) |
|---|---|---|---|---|---|---|---|---|---|---|
| scenes | the searched scenes fourth, regen2, raise, even2, guffle, root (`m37s_r16_search_probe`, 116 entries) | 72 | 52,726 | 0 | 0 | 0 | 0 | 52,582 | 0 / 0 | 12,910 (0) |
| wisdom_forced | Wisdom of the White Dwarf with tracked-skill stars, both grant entries | 120 | 92,734 | 0 | 0 | 0 | 0 | 92,494 | 0 / 0 | 20,407 (0) |
| setup | `maxPlayersOnField` set, the random agent (`--agent random`, bias, cash) | 10 | 7,802 | 0 | 0 | 0 | 0 | 7,782 | 0 / 0 | 3,276 (0) |
| bc1 | the BlockRollMultiple die index past the roll (round 18 red 1) | 2 | 1,351 | 0 | 0 | 0 | 0 | 1,347 | 0 / 0 | 553 (0) |
| rg1 | the regenerated Stunty crowd push (round 18 red 2) | 2 | 1,567 | 0 | 0 | 0 | 0 | 1,563 | 0 / 0 | 274 (0) |
| debug_scenes (`m37_debug.exe`) | scenes, debug asserts on | 72 | 52,726 | 0 | 0 | 0 | 0 | 52,582 | 0 / 0 | |
| debug_wisdom_forced (`m37_debug.exe`) | wisdom_forced, debug asserts on | 120 | 92,734 | 0 | 0 | 0 | 0 | 92,494 | 0 / 0 | |

Fast paths (`--speed --verify-fastpath`): lineman 18,885 decisions checked, 87.5 % fast,
0 mismatches; nurgle_sk mirror 18,862, 83.3 %, 0.

### Lane T: forced sets, scenes, oracle, legal, dialog, engine self-play, debug

From lane T's round 17 report (runs `D:/ffb_fast/runs_legal/m37t_c17_<set>`; matchup files
`docs/fast/matchups/m37t_<set>.txt`; caches `cache_m37t` and `cache2`, now in `cache_m37`).
Each line `--diff --ledger --cache ... --threads 5 --agent both --coverage-bias 1 [extra]`;
games are twice the seeds, one per agent.

| set | options in the lines | games | decisions | differences | panics | STOPs | OUTs |
|---|---|---|---|---|---|---|---|
| bnc | goblin Ball & Chain lines | 120 | 84,938 | 0 | 0 | 6 | 0 |
| bnc2 | `harnessForce=targetbnc@3` | 240 | 160,555 | 0 | 0 | 0 | 0 |
| feed | `harnessForce=feed@3` | 360 | 225,774 | 0 | 0 | 3 | 0 |
| options | lash-out, chainsaw turnover, MVP, swoop options | 640 | 438,714 | 0 | 0 | 9 | 0 |
| fo | `harnessForce=foendturn@3` | 200 | 118,800 | 0 | 0 | 64 | 0 |
| lashout | `animalSavageryLashOutEndsActivation=false,harnessForce=lashout@3` | 600 | 412,641 | 0 | 0 | 10 | 0 |
| lashany | the same plus `lashany` | 600 | 399,710 | 0 | 0 | 13 | 0 |
| lashmate | the same with `lashball+lashmate` | 600 | 415,900 | 0 | 0 | 13 | 0 |
| zapwisdom | `harnessForce=zapwisdom@3`, cash | 640 | 471,404 | 0 | 0 | 1 | 0 |
| zap2 | `inducementWizardsMax=2,harnessForce=zap2@3`, cash | 320 | 225,530 | 0 | 0 | 0 | 0 |
| mercvi | `harnessForce=mercvi+itpick@3`, cash | 960 | 666,183 | 0 | 0 | 0 | 0 |
| mercvll | `harnessForce=mercvll+itpick@3`, cash | 960 | 677,746 | 0 | 0 | 0 | 0 |
| **total** | | **6,240** | **4,297,895** | **0** | **0** | **119** | **0** |
| bncrush (scenes: bncrush, trapdoors; live, 1,733 entries) | `--coverage-bias 1` | 320 | 208,437 | 0 | 0 | 0 | 0 |

The STOPs are the engine random agent's known skill loops (section 4) and fo's 64 games that end
with no prompt (section 4); both engines agree up to each stop.

| check (lane T) | games | decisions | result |
|---|---|---|---|
| `--legal-oracle --legal-early` skill_dir (m36 file, no echo) | 862 | 655,604 | oracle 655,160 = 655,160, missing 0, extra 0; early 295,967 stops, 0 wrong; 38 STOPs |
| the same, forced2 (m36 file) | 760 | 533,534 | oracle 531,885 = 531,885, 0 / 0; early 606,657, 0 wrong; 15 STOPs; 1 difference = the harness race (section 5), re-recorded: 0 |
| the same, zapwisdom | 640 | 471,404 | oracle 470,124 = 470,124, 0 / 0; early 250,402, 0 wrong |
| the same, lashout | 600 | 412,641 | oracle 411,921 = 411,921, 0 / 0; early 198,250, 0 wrong |
| the same, bncrush | 320 | 208,437 | oracle 208,117 = 208,117, 0 / 0; early 119,439, 0 wrong |
| `--legal` skill_dir | 862 | 655,604 | agent misses 0, sound refused 0, sound unported 0, bad codes 0 |
| `--legal-dialog` skill_dir and k1_scope | 862 + 400 | 655,604 + 308,488 | 0 listed codes outside the open dialog |
| `--legal-engine-selfplay` k1_scope and f1 (every listed code put to the existing engine) | 200 + 720 | 43,304 + 152,978 | 0 differences, 0 out of sync; f1 ends 2 games at JD-002 (section 4) |
| debug (`--diff` on the debug build): zap2, lashmate, mercvi, bncrush, forced2, engine self-play f1, fast self-play f1 | 320, 600, 960, 320, 760, 720 | | 0 differences, 0 panics, no assert; bncrush oracle 208,117 equal |

### Unit tests and the site table

- Unit tests on `886f5ca35` and again on the finalize tip (debug and release): `ffb-fast`
  1,616 debug / 1,610 release passed (the six extra debug tests check debug asserts), 6
  ignored, plus the source checks that keep allocations and strings out of the hot path;
  `ffb-fast-bridge` 122; `ffb-fast-start` 9; 0 failed.
- `python -I docs/fast/tools/unported_sites.py --check`: up to date, **748 sites, 0 blocking
  post-die sites, 0 unclassified, early-stop set 178 of 178 step kinds**
  ([UNPORTED_SITES.md](UNPORTED_SITES.md)).

A site is a place where the fast core answers `Flow::Unported`, `Recv::Unknown` or an
`Unported("..")` error. Classes:

- **a**, impossible by construction: a written proof at the site and a `debug_assert!` that
  fires if it is ever reached (in release the engine's behaviour is kept);
- **b**, a bb2025 rule the fast core does not play;
- **c**, a game the entry refuses (`entry::class_c` at every game start and bridge entry: other
  editions, never-fielded skills and properties, the stated limits), asserted at the site;
- **d**, a command refused at the decision: one no `legal()` list offers (the oracle counts
  every engine command the lists lack: 0 everywhere).

| phase | a | b | c | d | total |
|---|---|---|---|---|---|
| post-die (reachable after a trial's first die) | 321 | 0 | 89 | 8 | 418 |
| decision (only from a step's command) | 78 | 1 | 7 | 240 | 326 |
| other | 4 | 0 | 0 | 0 | 4 |
| **all** | **403** | **1** | **96** | **248** | **748** |

The one b site is a decision site: a deselect after the Zoat's gaze target selection
(`init_selecting.rs` deselect, line 603); no list offers that deselect, so no game played from
`legal()` reaches it, and no engine agent sent it in any set (oracle missing 0).

## 3. Stated limits and entry refusals

- **At most 8 zaps a game** (an option gate). The fast state holds `players::ZAP_HELD` = 8
  zapped players. Only the wizard zaps, once per wizard bought; `inducementWizardsMax` has no
  maximum in the engine (default 1). A game that could zap a ninth time is refused at its start
  (`entry::zaps_possible`) and at the purchase that would go above 8; a converted position with
  more than 8 zapped players is refused at entry (`drive_end_unheld`, `entry::class_c`).
- **A raising team is held up to 31 players; the board holds 32 per team** (a size gate). A team
  that can still raise with 32 players is refused at entry (`entry::raise_unheld`); a hire or
  riotous rookies that would bring it to 32 are refused (`buy_inducements::remake_with`); above
  32 the conversion, the start and the hire refuse.
- **The class-c gates** (96 sites): other editions' rules, skills and properties no bb2025
  roster or star fields (cards, Two for One, Dwarfen Grit, ...), a block modification with
  Animal Savagery, more than 12 distinct trap-door entrants in a loaded entry, the
  BuyInducements step with an inducement already in a team's set (the recording lacks its
  per-inducement use).
- **Counts over every set of both halves:** 0 games refused at entry (every set's `entered` is
  at least its games; the extra entries of scenes, bc1, rg1 and bncrush are re-entries), 0
  OUTs, the zap and raise gates fired 0 times.

`SEARCH_API.md` Guarantees states the same limits.

### Class-a sites closed by proof, not by a comparison

These sites cannot be reached by random or forced play often enough to show in a comparison;
each is closed by a written proof at the site (UNPORTED_SITES.md, `unported_classes.tsv`) and a
debug assert, and the debug runs above never fired one.

- **Root** (`pushback::hold_root`, lane S r19): the multiple block's second target is pushed
  only from the square he stands on. Engine: `step_block_choice.rs:224-261` and
  `util_block_sequence.rs:22-31` call `find_starting_square(attacker, defender's current
  square)`, `util_server_pushback.rs:42` builds the push from it,
  `step_block_roll_multiple.rs:51-83` publishes no starting square. Evidence: the root scene
  (12 games, about 21,900 tried windows with both targets pushed) never pushed a player from a
  square he had left; the debug build 12 of 12, oracle 9,101 equal.
- **Trap door, both doors** (`trap_door.rs` start, lane T r16): the tie of two entrants on both
  doors is decided as the engine does (the on-door player whose last entry came latest); every
  consumed PLAYER_ENTERING_SQUARE records which door the latest door entry was on, and a loaded
  entry carries the publish order (`order_cont`). Real play would need a push chain of more
  than 22 players; unit tests cover both doors.
- **The drive end's unzap** (`end_turn.rs` 732, lane T r16): a proof for each of the six ways
  the table's unzap could fail.
- **special_effect 226** (lane S r18): a zap of a grant holder. The wizard casts only at the
  END_OF_OWN_TURN / END_OF_OPPONENT_TURN windows, after StepEndFeeding has removed the acting
  player's enhancement; every tracked grant is the acting player's.
- **special_effect 182 and prayer 198/212** (lane T r16): the temporaries a bb2025 player can
  hold at a zap are all in the code (six prayer bits and Intensive Training's skill), and the
  Intensive Training count can always be made before the kick-off.
- **The team-mate throw and kick lash-out resets** (lane T r11-r16): the lash-out's reset
  action (StepResetToMove) for the throw and kick team-mate actions, and the hand-off and pass
  resets, which the lashmate set reaches (18 HandOverMove and 36 Pass resets, 0 differences).

## 4. Known stops, and what is not covered

- **JD-002** (a recorded Java defect, `docs/JAVA_DEFECTS.md`): a foul on a prone Ball & Chain
  player reaches the Sneaky Git referee hook with no armour roll; Java throws, the Rust engine
  waits (`defect_fixes.referee_survives_missing_armour_roll`, default off), the fast core waits
  in the same state. Fast self-play f1: goblin v snotling seed 61089; engine self-play f1:
  seeds 61081 and 61095.
- **The engine random agent's skill loops** in lane T's sets (they do not use the skill echo):
  the random agent answers a skill prompt (Juggernaut, Saboteur, Kick, Kaboom, Safe Pass) with
  `UseSkill { Block }` and the game loops; the runner stops it after 1,000 identical decisions.
  bnc 6, feed 3, options 9, lashout 10, lashany 13, lashmate 13, zapwisdom 1 (and skill_dir 38,
  forced2 15 on the m36 files). Only random-agent games stop.
- **fo's 64 no-prompt endings**: the `foendturn` force sends the end of the turn where the
  existing engine then has no prompt and the game is not over (both engines with an empty
  stack); the runner stops the game there.
- **Not covered:** bb2016 and bb2020 (the fast core is BB2025 only), anything outside the stated
  limits (more than 8 zaps, a raising team of 32, the class-c gates), the never-native rows of
  the ledger (the Kick Team-Mate chain and `MULTI_BLOCK_FORK` are never reached; the pregame
  steps run before the first decision and are compared at it by the stand-alone start), and
  what a stopped game would have covered after its stop.
- **Hash order** (`nondeterminism.md`): the engine iterates hash containers in places that can
  reach dice or prompts; the fast core uses one fixed order. Round 19 found a live one (below).

### Known after certification (12-29)

Lane T found these with fast self-play under `FFB_COVERAGE_BIAS=1`, on 3,000 games of
`m37t_store_a`. Lane S reproduced them on `m37.exe`. The details and the fixes are in
COVERAGE_STATUS.md, "12-29 After m37".

- **4 of 3,000 biased self-play games stop on m37:**
  - 3 are `overflow ApplyKickoffResult`. A Charge with eleven free kicking players has 2,048
    player sets, and `legal()` refused more than 1,024. This was a list limit, not an engine
    difference.
  - 1 is `unported MoveDodge`. A re-roll accept naming Break Tackle was listed. Then, after the
    re-roll's die, Break Tackle's modifier choice made the step wait again with a source it
    cannot hold.
  - That second site was in the table as class d. It is in fact reachable after a die, so the
    statement "0 blocking post-die sites" (sections 3 and 6) does not hold for m37.
  - The 0-difference and oracle statements of the sets stand, because no set's agent picked
    that code.
- **The oracle counts cover only the decisions `legal()` listed.** The decisions it did not
  list were in each set's `legal.txt` but not in the tables above:
  - unsupported, nearly all BuyInducements;
  - overflow: forced2 130 (120 Mvp, 10 ApplyKickoffResult), star 7.
  - `cert_table.py` prints both columns from 12-29.
- Fixed after m37, on branch `fast-core-start`. The biased self-play job (0 stops, release and
  debug) is now a certification job for the next certificate.

### Suspected existing-engine observations: reported to the user, not fixed

ffb-engine is read-only for the fast-core work; in each case the fast core follows the engine.

1. *Pick-me-up order* (lane S r19): `step_pick_me_up.rs:78-103` collects the players in a std
   `HashSet` (RandomState), so the order of the Pick-me-up rolls changes from process to
   process. Java uses `Collectors.toSet()` into an ArrayList (StepPickMeUp.java:98-106), a fixed
   `HashSet<String>` order. Seen as 38 of 862 skill_dir recordings that differ only in a
   `playerIds` order; in 5 of them the game then takes another course. The fast core keeps the
   set and rolls in the command's order (`SEARCH_API.md` "One order for player sets").
2. *Other hash-order sites that can reach dice*: the skill hook registry for same-priority
   hooks (`registry.rs:67`, e.g. Take Root and Monstrous Mouth at StepPushback: the report
   differs), Animal Savagery's player list (`animal_savagery_behaviour.rs:297`), Swoop's squares
   (`step_swoop` bb2025 :477, mixed :228 / :324), the first inducement with a usage
   (`inducement_set.rs:49`), the prayer-end reports (`:113`, reports only).
3. *The block re-roll decline does not show the dialog again* (m36 report): after a declined
   team re-roll with a negative dice count the engine leaves `dialog_parameter` naming the
   attacker (`step_block_roll.rs` `after_team_reroll_prompt`).
4. *A stored pass result stands at the next pass* (`step_pass.rs` lines 490, 713-714).
5. *A skill answer for another skill ends the game with an empty stack* at the Bullseye prompt
   (`step_init_scatter_player.rs` `handle_bullseye`).
6. *StepTrickster on an ineligible square* runs the used branch again (`step_trickster.rs`
   :154-182; Java leaves the command unhandled).
7. *StepDoubleStrength (Indomitable) waits with no agent prompt* (an agent-prompt gap; the step
   is faithful to Java).
8. *Take Root and Monstrous Mouth in HashMap order* at StepPushback (the report text only).

(3-8 are the six of the m36 report and rounds 10-12; details in COVERAGE_STATUS "Suspected
engine defects".)

## 5. The harness race and the two re-recorded games

The cache identity of a game ends in the digest of its two team files
(`jobs::team_files_digest`, r19). A side without its own team directory reads `FFB_TEAMS_DIR`,
which `side_team_locked` changed briefly on another thread, so a recording made at that moment
could carry another directory's digest; a later `--cache-only` run then misses it. Found by lane
T (guffle v elf seed 46031 missed in its oracle forced2 run: "a recording of another game or
key", the run's one difference). Fixed in `0e1ca7bba` (cache_run.rs: the digest is read under
`jobs::TEAMS`; harness only, no engine or fast-core change). `docs/fast/tools/check_digests.py`
checks every recording's digest: cache2's `cashbias1700` key had 2 wrong (46031, and Griff v
dwarf 48161, random agent), re-recorded with the fixed build, 0 differences (and lane T's live
46031: 748 decisions, 0 differences, oracle 746 equal); every other key 0 wrong;
`cache_m37_cert` 0 wrong in all six keys (25,086 recordings); the consolidated `cache_m37` (both
lanes' certified recordings, 56,292) 0 wrong.

## 6. What m36 left open, and how m37 closed it

| m36 gap | m37 |
|---|---|
| 324 STOPs (the engine random agent's wrong-skill answers) and 4 star games ending with no prompt | the skill echo (`harnessForce=skillecho@3`, `forced.rs`): 0 STOPs on all eleven sets; options2's 10 setup loops were the random agent's confirm under `maxPlayersOnField` (fixed in `harness.rs`, `AGENT_VERSION` 1). Lane T's forced sets keep the plain agent (section 4). |
| `legal()` exact only by running every trial to its end (982 unported / refusal sites, a trial could not stop at its first die) | every site classified (748; a 403, b 1, c 96, d 248), 0 blocking post-die sites, so the early stop is on by default; checked by `--legal-early` (0 wrong verdicts over every set) and the debug asserts |
| `legal()` lists with "extra unported" codes (7 on skill_dir) | the oracle on every set: missing 0, extra 0 |
| the BuyInducements refusal with an inducement in the set | kept, class c, reached by no set |
| the three suspected engine defects | reported again (section 4), not fixed: the user's decision |
| `legal()` targets of 3 µs (lineman) and 5 µs (k1_scope) not met | lineman 2.86 µs on a quiet machine (lane T), 3.8-4.2 µs shared; k1_scope 5.4-5.6 µs shared (section 7) |
| hash-order sites not proved order-free | still not proved; one live case found and reported (Pick-me-up) |

## 7. Speed

One thread, frozen candidate exe, three repeats (`docs/fast/tools/speed_m37s.sh`). **Shared
machine**: the certification runs of both lanes ran at the same time, so absolute figures are
high; lane T's quiet interleaved figures for the same source are given beside them.

| measure | lineman | k1_scope | star (Morg v Varag) |
|---|---|---|---|
| self-play ns per decision (start + legal + pick + apply) | 12,175 / 10,682 / 10,672 | 14,045 / 13,158 / 13,734 | 15,846 / 15,510 / 13,830 |
| `legal()` per decision (`legal_hot` TOTAL) | 3,882 / 3,800 / 4,198 | 5,639 / 5,600 / 5,417 | 5,945 / 6,190 / 5,541 |
| `--speed` fast copy + apply ns | 346 / 330 / 319 | (nurgle_sk) 398 / 386 / 378 | 357 / 350 / 352 |
| `--speed` existing engine ns, same decisions | 113,029 / 106,139 / 100,382 | (nurgle_sk) 120,377 / 112,260 / 110,837 | 116,064 / 111,163 / 112,665 |
| lane T, quiet machine, interleaved (its `s1` build) | copy + apply (min) 170.9 ns; `legal_hot` 2,858 ns | | |

Lane T's `s1` build is `886f5ca35` plus a change to a read API (lane T's table / Position
split work), not the frozen exe; its figures are for the same rules code on a quiet machine.
Against m36 (no early stop): `legal()` from about 6,800 to about 3,900 ns on lineman and from
13,300 to 5,600 on k1_scope (shared machine both, r19 back-to-back). On the shared machine the
fast copy + apply is 300-350 times faster than the existing engine on the same decisions.

The top costs left (for the tuning rounds): the select lister of InitSelecting (no trials,
about 800-1,500 ns a decision), InitThrowTeamMate's 83-112 trials (about 1,100 ns on k1_scope
and star), InitBlocking's 23 trials (570-1,000 ns), BlockRoll (about 1,000 ns on lineman).

## 8. Search API

How a search copies, steps and hashes a fast game, starts one from two team specifications,
or enters a running game of the existing engine: [SEARCH_API.md](SEARCH_API.md) (the early stop
on by default, action code 92, `prompt().block.chooser_home`, "One order for player sets", the
stated limits).

## 9. What follows and the user's decisions

- **Left in §F** (`FAST_CORE_SPEC.md`): F15 tuning on the certified base (the costs above), F16
  the search layer, F17 replacing the existing engine for BB2025.
- **Decisions for the user:**
  1. Sign-off of this certification (F14.4 is a gate on the user's word).
  2. The suspected engine observations (section 4): fix in the existing engine against Java, or
     keep; either way the fast core follows and the sets are re-recorded.
  3. The engine random agent's wrong-skill answers (lane T's sets): make the skill echo the
     agent's default (changes the slow key, one re-record).
  4. Starting F17.
