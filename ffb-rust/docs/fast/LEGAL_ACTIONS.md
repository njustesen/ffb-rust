# Legal actions of the fast core (F13)

Design: `docs/fast/LEGAL_ACTIONS_DESIGN.md`. Code: `crates/ffb-fast/src/legal.rs`,
`crates/ffb-fast/src/legal/routes.rs`. Differential: `crates/ffb-fast-bridge/src/legal_probe.rs`
(with the reference route search `legal_routes_ref.rs`), run by `fast-bench --diff --legal`;
the check on the existing engine: `crates/ffb-fast-bridge/src/legal_bridge.rs`
(`fast-bench --diff --legal-bridge N`).

## API

```rust
use ffb_fast::legal::{self, LegalBuf, Scratch, Status};

let mut buf = Box::new(LegalBuf::new());   // keep and reuse (fixed arrays, no allocation)
let mut scratch = Box::new(Scratch::new()); // the apply scratch of the verified lists
match legal::legal(&machine, &ctx, &mut buf, &mut scratch) {
    Status::Listed => {
        for &code in buf.as_slice() {
            let action = legal::decode(code, &buf);   // the `Action` to apply
            let p = buf.prob(code);                   // a move's route success probability, else 1.0
            // machine.apply::<Bb25<_>>(&mut ctx, action, &mut fx) ...
        }
    }
    Status::Unsupported(step) => { /* BuyInducements only, see below */ }
    Status::NoDecision | Status::Overflow => {}
}
```

On a `Game` (the search's form, `SEARCH_API.md`; defined in `legal.rs`, so `game.rs` does not
depend on the generator):

```rust
let st = game.legal(&mut buf, &mut scratch);                 // legal::Status
let next = game.apply_code(code, &buf, seed, &mut fx);       // game::Status (Game<SeededDice>)
let next = game.apply_code_own(code, &buf, &mut fx);         // on the game's own dice
```

- `Game::legal(&self, buf: &mut LegalBuf, s: &mut Scratch) -> Status` (`NoDecision` with an
  empty list when the game is not at a decision)
- `Game::apply_code(&mut self, code: Code, buf: &LegalBuf, seed: u64, fx: &mut Fx) -> game::Status`
  (`decode` + `apply_seeded`), `Game::apply_code_own(&mut self, code, buf, fx)` (`decode` + `apply`)
- `legal::selfplay::play_random(g, prev, buf, s, fx, seed, max_decisions, pick, check) -> Played`:
  the reference loop (legal → a random listed code → apply), see Self-play below.
- `legal<D: Dice + Clone>(m: &Machine<Action>, ctx: &Ctx<D>, buf: &mut LegalBuf, s: &mut Scratch) -> Status`
- `decode(c: Code, buf: &LegalBuf) -> Action`, `encode(a: &Action) -> Option<Code>` (not for moves)
- `trial(m, ctx, a, s) -> Trial` (`Accepted` / `Refused` / `Unported`): one apply on copies.
- `Scratch::oracle` (default false): when set, every list is made by the trial path (one
  apply per candidate) instead of the direct rules; the probe's `--legal-oracle` mode sets it
  to compare the two on every decision.
- `LegalBuf { codes: [Code; CAP], n, routes: Routes, unported, trials }`, `LegalBuf::prob(code)`.
- `Routes::search(&Position)`, `search_with(&Position, first_steps)`, `first(sq)`,
  `cell(i) -> (steps, next)`, `prob(sq, steps)`, `path(sq, steps) -> Path`; `through_ball`.

Nothing in `legal.rs` / `legal/routes.rs` allocates (source check
`legal::tests::the_lists_do_not_allocate`).

### What the search agent should call

`legal()` at every node, nothing else. The engine's own select → declare → move structure is
already the two-level form of the design:

- **Level 1, a selection** (StepInitSelecting, nobody declared): players × declarations
  (ACTIVATE, the block with or without its defender, the composite declarations with their
  target, the skill moves) and END_TURN. No routes are searched here. About 55 codes.
- **Level 2, the chosen player** (StepInitSelecting with the player declared, StepInitMoving,
  StepInitPassing, ...): his routes with their probabilities (`buf.prob`), his targets, the
  end of his action, and (at a declared node) the other players' declarations, since the
  engine lets the coach switch.

So the routes and probabilities are computed only for the player the search descends into,
which is the "level 2 on demand" of the design; no separate lazy API is needed. A search that
wants to rank the declarations before descending can read the route table of one player
cheaply by applying the declaration on a copy and calling `legal()` there.

## Code format

`Code = u32`, the action kind (`rules::act`) in the top byte. Below it, by kind:

| form | kinds | bits 23..0 |
|---|---|---|
| route | MOVE, BLITZ_MOVE | player 6, target square 9 (pitch index x*15+y), route length 9 |
| square | PUSH_TO, KICK_BALL, PASS, PUNT, PLACE_BALL_SQUARE, HIT_AND_RUN, TRICKSTER_MOVE, SWOOP, RAIDING_PARTY_TARGET | 0, square 9, `b` 9 |
| player+square | PLACE_PLAYER, THROW_TEAM_MATE | player 6, square 9 (a pitch index, or 390 + row for a row of the home reserve box: the setup's "back to the reserve"), 0 |
| arg+square | WIZARD_SPELL | spell 6, square 9 (the packed square does not fit the small form's 12 bits), 0 |
| none | BUY_INDUCEMENTS (the purchase list travels in `Action::path`) | `encode` gives `None` |
| player+arg | ACTIVATE, ACTIVATE_BLOCK (0x1ff = no defender), SELECT_PLAYER, BLOCK, TOUCHBACK, HAND_OFF, SAVAGERY_TARGET, USE_APOTHECARY, KEYWORD_SELECTION | player 6, 0, `b` 9 |
| player+target | ACTIVATE_WITH_TARGET, ACTIVATE_SKILL_MOVE | player 6, target player 9, low byte of `b` 8 + FIRED 1 |
| players | MVP_NOMINATION, PICK_ME_UP, KICKOFF_CHOICE, ARGUE_PLAYERS, BRIBE_PLAYERS, DWARFEN_WISDOM_CHOICE, the End Turn prompts | team bit 23, `b` 1 bit (bit 20; only KICKOFF_CHOICE's mode 0/1 uses it); three sub-forms (12-27, `players_code`): **low** (bits 21, 22 clear) the set as a 20-bit mask of team slots 0..20, the code of before for every such set; **high** (bit 21) a 20-bit mask of slots 12..32; **sparse** (bit 22) one to four slots, 5 bits each, ascending, the last repeated. A set of five or more players across slot 0-11 and slot 20-31 has no code (the list is then Unsupported). The empty set is team 0, low |
| small | every other kind | `a` 12, `b` 12 |

A move code names a square and a route length; `decode` rebuilds the route's squares from the
buffer's route table, so a move code is valid with the buffer of its list only. Order:
generation order, which is canonical for a position (players by slot, squares by pitch index,
route lengths increasing; player sets by size, then in slot order).

## How a list is made

Direct rules (no machine apply) cover every decision the probe sees in bulk; the trial path
(one apply per candidate on a copy) is kept for the rare prompts and as the oracle.

- **Selection (direct)**: a player is selectable when he is on the active team, on the pitch,
  active and not the mover a dump-off interrupted; a declaration is taken when
  `limits::allows` it and the step would change something (StepInitSelecting's arms):
  - MOVE, BLITZ, PASS_MOVE, HAND_OVER_MOVE, THROW_BOMB, SECURE_THE_BALL: always
    (a declared MOVE is not listed again unless he jumps);
  - with a player declared already, every declaration (it switches the acting player); FOUL
    only with its target;
  - with nobody declared, the declarations that end at once (the throws without a target,
    GAZE, THROW_KEG; the block alternatives STAB, CHAINSAW, BREATHE_FIRE, PROJECTILE_VOMIT,
    CHOMP; PUNT; the block without a defender) only when something still changes: the pass
    state a declaration resets (a bombardier left from before), an enforced time-out, and for the
    block kinds and the punt a prone player (he stands up), a block target next to him
    (InitBlocking waits) or a carrier the stalling check marks before turn 7 (the stalling
    roll); a punter always punts;
  - the skills' own declarations (RAIDING_PARTY, AUTO_GAZE_ZOAT, BALEFUL_HEX,
    THEN_I_STARTED_BLASTIN, WISDOM_OF_THE_WHITE_DWARF, TREACHEROUS) only for players with the
    skill (tried; Java's client offers them to those players only; the fast step takes them
    from anybody, and for TREACHEROUS the existing engine does not: the bridge found it);
  - composites (ACTIVATE_WITH_TARGET) for the players who can make them: PASS / HAIL MARY /
    HAND_OVER for the carrier, the team-mate throws, GAZE, THROW_KEG, THROW_BOMB and the block
    alternatives for players with the skill, FOUL (a downed opponent) and CHOMP for all;
  - ACTIVATE_BLOCK with a defender: an opponent next to him that can be blocked;
  - the Incorporeal and Shot to Nothing skill moves for players with the skill; END_TURN;
  - in a kick-off return (about 60 decisions in 862 games) the declarations are tried: there
    a declaration that ends at once sometimes ends the turn and sometimes not, by more than
    these rules read.
- **Declared player and StepInitMoving (direct)**: the routes (below), the jump, the deselect,
  END_TURN, the throw of a PASS_MOVE (any square) or HAND_OVER_MOVE (a player next to him),
  Fumblerooskie and the jump-without-modifiers skills, plus (at StepInitSelecting) the other
  players' declarations.
- **Moves**: the route search of the full-game policy (`ffb-parity/src/replay/mde.rs`
  `find_routes`) over fixed arrays: layers by step count, dodge probability with the policy's
  dodge minimum, rush probability for steps past MA, a route kept when it beats every shorter
  one by more than 1e-12, first parent wins ties. One code per square and route length. The
  first steps: at StepInitMoving the move squares the step computes; for a declared player
  every free square next to him (the Move sequence takes the path as given). `legal` searches
  with `through_ball` set: a loose ball does not end a route (a path over the ball is a legal
  command; the pick-up roll is not in the route probability). Outside a regular or blitz turn
  (pass block, kick-off return) every route is tried on a copy.
- **Setup (direct)**: every player of the setting-up team in the reserve or on the pitch to
  every free square of the team's half; every player on the pitch back to the reserve (the
  first free row of the team's reserve box; `setup_player` takes a box square and makes him a
  RESERVE: without it a team of more than 11 players placed by a random policy can never reach
  a legal formation; added 12-26 by the self-play run); plus CONFIRM_SETUP when the formation
  is legal (tried).
- **Jumps (tried, 12-26)**: a player with the JUMPING flag (after DECLARE_JUMP) starts his
  route with a jump to a square the step computes (`update_move_squares` with `jumping`, the
  probability the jump roll's and a rush's), which costs two squares, then goes on with
  ordinary steps (`Routes::jump_search`); every such route is tried. Before, the ordinary
  route table was listed and the step refused it (self-play, lineman seeds 3 and 4), and a
  one-jump-only table missed the agents' longer paths (skill set, 3 misses).
- **The 12-26 merge's prompts**: the Kick question of the kick-off scatter
  (StepKickoffScatterRoll and StepKickoffScatterRollAskAfter: USE_SKILL no / yes for the
  kicker's distance-reducing skill, the kicker found on the step's square); the inducement
  window StepInitInducement (ACKNOWLEDGE and USE_INDUCEMENT of every type, tried); the Weather
  Mage (ACKNOWLEDGE and every weather: the step takes any, the rolled options are not kept in
  the fast state); the wizard (ACKNOWLEDGE and each spell on each square, tried); a prayer's
  player choice and Intensive Training's skill (PRAYER_CHOICE with nobody or each player in
  each mode, SELECT_SKILL of every skill, tried); the Igor / Plague Doctor offer at the
  Apothecary step (ACKNOWLEDGE, USE_INDUCEMENT of the two regeneration types, tried); the foul
  of a FOUL_MOVE player at StepInitMoving (`act::FOUL` on a downed opponent next to him,
  direct; tried in the oracle). Pile Driver (the chainsaw question), Black Ink, Trap Door's
  re-roll, The Flashing Blade, Treacherous and Blastin take the answers of the default arm
  (re-rolls, skill uses of the players the prompt is about, a player, none, the ends).
- **Kick-off (direct)**: every square. **InitPassing (direct)**: every square in range of the
  thrower, the two ends. **Coin / receive choice**: both answers.
- **MVP and Pick-Me-Up (direct)**: MVP: every set of 1..=k eligible players of the team, k the
  number of nominations (the step takes any non-empty list; the die picks among the nominees
  in order). Pick-Me-Up: every subset of the players left, the empty one included. A list
  past `CAP` is `Status::Overflow` (MVP with more than about 16 eligible players and three
  nominations).
- **Everything else (verified)**: a candidate set per waiting step (the kinds its command
  reads, over their argument domain), each applied to a copy of the machine; a candidate the
  step turns away (same position, stack, dice calls and path after the apply) or that reaches
  an unported branch is not listed. This now covers ApplyKickoffResult, InitThrowTeamMate,
  Shadowing, the End Turn prompts, Getting Even, Tentacles, Wisdom of the White Dwarf and
  the multi-player answers.

## Status per prompt kind

Cost: `fast-bench --legal-timing`, `fast` profile, one thread, the skill set
(`D:/ffb_fast/runs/matchups/skill.txt`, 862 games, both agents, from the cache, 641,730
decisions; run `D:/ffb_fast/runs_legal/timing2`; the machine was not idle, other agents
built in other worktrees). µs = average per `legal()` call; total = decisions × µs, the order
in which to optimise. Phase 1 (`skill_live5`, three threads, all trials) for comparison.

| Prompt kind | How | Decisions | n avg / max | µs now | µs phase 1 | total s now |
|---|---|---:|---:|---:|---:|---:|
| InitSelecting, declared player | direct | 163,776 | 536 / 1452 | 27.7 | 340 | 4.54 |
| InitMoving | direct | 171,441 | 133 / 778 | 10.0 | 30 | 1.71 |
| InitSelecting, no player (select) | direct | 189,888 | 55 / 234 | 4.1 | 590 | 0.78 |
| Juggernaut | verified | 5,312 | 2 / 2 | 146 | 290 | 0.78 |
| Setup | direct | 43,366 | 2096 / 3315 | 7.5 | 12 | 0.32 |
| BlockRoll | verified | 23,751 | 8 / 8 | 9.7 | 21 | 0.23 |
| MoveDodge | verified | 3,693 | 29 / 39 | 48.8 | 82 | 0.18 |
| Pushback | verified | 8,387 | 42 / 69 | 17.6 | 33 | 0.15 |
| Apothecary | verified | 3,189 | 4 / 10 | 40.6 | 91 | 0.13 |
| Followup | verified | 7,794 | 2 / 28 | 12.4 | 22 | 0.10 |
| SelectBlitzTarget | verified | 6,901 | 21 / 23 | 14.6 | 27 | 0.10 |
| Mvp | direct | 1,714 | 2115 / 14892 | 44.6 | 9 (singles only) | 0.08 |
| ApplyKickoffResult | verified (new) | 677 | 104 / 651 | 86.9 | unsupported | 0.06 |
| GoForIt | verified | 2,674 | 8 / 19 | 18.8 | 36 | 0.05 |
| InitThrowTeamMate | verified (new) | 201 | 392 / 392 | 149 | unsupported | 0.03 |
| Kickoff | direct | 1,871 | 390 / 390 | 2.0 | 840 | 0.004 |
| InitPassing | direct | 52 | 301 / 365 | 3.2 | 1,046 | 0.0002 |
| Shadowing, EndTurn, GettingEven | verified (new) | 127 / 98 / 17 | 11 / 25 / 13 | 24 / 37 / 9 | unsupported | 0.01 |
| The other 35 kinds seen | verified | 1 to 737 each | 2 / 96 | 3-1,086 | | 0.2 |
| BuyInducements | **unsupported** | 444 | - | 0.2 | 0.2 | - |
| **All** | | 641,730 | 339 / 14892 | **14.6** | 277 | 9.4 |

Against the target of 100-500 ns per list: not met. Per code the direct lists are 7-40 ns
(selection 75 ns, kick-off 5 ns, setup 4 ns, a route 40-75 ns), so the remaining cost is the
size of the lists and the route search: a declared player's list is about 240 routes for
MOVE and as many for BLITZ_MOVE plus the other players' declarations. The next steps, by
total time: (1) the route search of a declared player (about 20 µs: one search per decision
with every free first step, MA up to 9 plus two rushes; candidates: incremental layers, a
dodge-probability table per square computed once per position instead of per step; the
MOVE and BLITZ_MOVE codes share one table already, and the step accepts both); (2) InitMoving (the
position copy for the move squares, then the same search); (3) Juggernaut, MoveDodge,
Apothecary, Pushback (still one apply per candidate; direct arms like the selection's).

### Cost after the step-3 work (12-26)

Done: the route search builds a per-square dodge table once per search (`DodgeTable`:
opponent zones, the squares that do not count, the Diving-Tackle-like "harder" marks, the
base agility) and tests occupancy on a bitset, instead of scanning the neighbours at every
step; Juggernaut, Trickster, BlockRoll and the Saboteur question (DropFallingPlayers) got
direct or narrowed arms; the skill loops walk the set bits (`SkillBits`) instead of all
skill ids; a bomb by a non-bombardier is put without a trial; the Charge / Solid Defence
sets only of the result's mode and size. The routes now carry the pick-up roll.

`--legal-timing`, one thread, skill set with the squads fielded (`skill_dir.txt`, 655,559
decisions, from the cache), `D:/ffb_fast/runs_legal/timing_final`; "before" is the live
probe on the same set before the work (`oracle_skill_dir`, five threads). The machine was
loaded (other agents' builds, the CPU at up to 100 %), so the absolute µs are high by 20-50
% and only the large ratios are firm.

| Prompt kind | Decisions | n avg | trials avg | µs before | µs after | total s after |
|---|---:|---:|---:|---:|---:|---:|
| InitSelecting, declared player | 154,475 | 526 | 10.9 | 46.5 | 30.9 | 4.77 |
| InitSelecting, select | 182,836 | 56 | 0.6 | 24.5 | 9.9 | 1.81 |
| InitMoving | 159,778 | 128 | 0.0 | 16.1 | 8.6 | 1.37 |
| Setup | 43,783 | 2,322 | 1.0 | 13.2 | 11.7 | 0.51 |
| BlockRoll | 25,038 | 8 | 18.9 | 17.7 | 13.5 | 0.34 |
| DropFallingPlayers | 8,515 | 2 | 60 → 2 | 251 | 3.4 (oracle run) | 0.03 |
| Juggernaut | 9,574 | 2 | 0.0 | 146 | 0.08 | 0.001 |
| Trickster | 133 | 67 | 51 | 147 | 121 | 0.02 |
| Pushback / Followup / SelectBlitzTarget / MoveDodge | 9,505 / 7,731 / 7,405 / 3,389 | 43 / 2 / 25 / 32 | 57 / 11 / 51 / 40 | | 29 / 48 / 37 / 77 | 0.28 / 0.37 / 0.27 / 0.26 |
| **All** | 655,559 | 341 | 8.1 | 33.7 | **≈17** (20.3 before the Saboteur arm) | ≈11 |

End to end (`--selfplay`, start + `legal()` + pick + apply, one thread, `fast` profile):
the final 18-matchup set 28,127 ns/decision before (`selfplay_final`) → **23,782**
(`selfplay_cost2`, 157.6 games/s); lineman v lineman 18,659 → **17,031** (`selfplay_lineman2`,
ten reps, 277 games/s). Self-play's mix is heavier than the probe's in Trickster (21 %) and
BlockRoll (20 %) decisions, which are trial lists.

**The team-mate throw's squares (12-26, `k1_ttm_*`).**
- The rule: a square in range ends StepInitThrowTeamMate, and the throw's sequence then runs. Every step before StepThrowTeamMate leaves `pass_coordinate` unread; the activation's negative traits only clear it. StepThrowTeamMate reads the square only for its band (Quick or Short).
- So a trial that stops at a decision with StepThrowTeamMate still waiting or still on the stack stands for every square of its band (`Lister::try_before_throw`, then `put_alike`). That stop is the throw's re-roll offer or a decision of the activation before it.
- A completed throw scatters from the square and is still tried square by square.
- Trials per throw decision: 126.8 → 55.2 on the search team's scope self-play, and 135.7 → 35.3 on the skill set.

Cost on the scope self-play (`k1_scope.txt`, 200 games, five threads, `--kinds 1`, ns per decision, both builds run back to back):

| Run | TTM `legal()` | TTM trials | All kinds `legal()` | copy | apply |
|---|---:|---:|---:|---:|---:|
| before, `k1_ttm_sp_base` (1 rep) | 148,325 | 126.8 | 15,176 | 33 | 865 |
| after, `k1_ttm_sp1` (1 rep) | 115,152 | 55.2 | 14,147 | 32 | 885 |
| before, `k1_ttm_sp_base2` (3 reps) | 155,006 | 126.8 | 15,818 | 32 | 908 |
| after, `k1_ttm_sp1b` (3 reps; machine about 14 % slower, apply 1,032) | 134,527 | 55.2 | 16,253 | 34 | 1,032 |

- Normalised by apply time, the throw list is about 22-25 % cheaper, and the scope's lists as a whole about 7 %.
- The throw kind's share of list time drops from 37.5 % to 31 %. What is left there is the completed throws, about 2 µs each.

Checks:
- The oracle run on the skill set (`k1_ttm_oracle_skill`, from cache2) matches the baseline (`k1_oracle_b2`): 654,812 lists equal, the same 3 missing and 849 extra-unported, sound_refused 0, agent_miss 1, agent_unported 15. InitThrowTeamMate is 682 of 682 equal.
- The scope engine self-play (`k1_ttm_esp_scope`): 200 games, 0 differences, 0 out of sync, OUTS 0.

Where the rest goes and a realistic floor. A direct code costs 4-10 ns to put; a trial (a
copy of the machine and the position, one apply, a compare) 0.4-3 µs. The declared
player's list is half trials (10.9 a decision: the skill uses and the special declarations
that have no direct rule yet) and half the route search over about 530 codes; the
selection and the mover are now close to their list sizes; Setup is bounded by its 2,300
placement codes. With every remaining trial list replaced by a direct rule the lists would
cost roughly: declared 10-12 µs (route search plus 530 codes), select 1-2 µs, mover 3-5 µs,
setup 9-10 µs, block roll and the other small prompts under 1 µs, i.e. **about 5-8 µs per
decision for `legal()`** over the probe's mix and 8-10 µs end to end with the apply. Below
that the list format itself has to change (a setup list as squares × players on demand,
the route table handed over as a table instead of 500 codes); the 100-500 ns target is not
reachable with full code lists at a declared player or at Setup.

## Completeness, oracle equality and soundness

Three checks, all from `fast-bench --diff --legal` (live: the agents play, the list is
built at every decision; three threads, `fast` profile):

- **Completeness**: the agent's command (a composite declaration by its declaration) is in
  the list. **Soundness**: every listed code applied to a copy is accepted (not refused, not
  unported, encodes back to itself). **Routes**: the route table equals the policy's
  `find_routes` (masked: decoded paths compared when the step's move squares differ).
- **Oracle** (`--legal-oracle`): the direct lists against the all-trials lists at every
  decision.
- **Bridge** (`--legal-bridge N`): every N-th decision, up to 8 listed codes applied to the
  existing engine (ffb-engine, the truth) and to the fast core, the states compared.

| Run | Games | Decisions | Complete | Misses | Codes tried | Refused | Unported | Routes equal |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| skill set (`skill_live7`) | 862 | 641,730 | 100.000 % | 1 | 215,338,113 | 0 | 66 | 335,200 / 335,200 |
| star slice (`star_live4`, 160 lines of star.txt) | 320 | 246,124 | 100.000 % | 0 | 89,331,886 | 0 | 1,984 | 123,587 / 123,587 |
| options slice (`options_live2`, 3 seeds a line) | 300 | 229,228 | 100.000 % | 0 | 84,800,957 | 0 | 95,055 | 115,360 / 115,360 |
| full slice (`full_live1`, 120 lines of full.txt) | 400 | 304,126 | 100.000 % | 0 | 107,282,361 | 0 | 23 | 154,458 / 154,458 |

**Note on the skill set**: the old `skill.txt` played lineman teams for most of its lines (a
roster it could not field fell back to linemen), so the `skill_live7` numbers above are mostly
lineman games. `D:/ffb_fast/runs/matchups/skill_dir.txt` really fields the squads.

After the 12-26 merge of fast-core (`five threads`, `fast` profile, live):

| Run | Games | Decisions | Complete | Misses | Codes tried | Refused | Unported | Unsupported | Overflow | Routes equal |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| skill set, squads fielded (`skill_dir2`, skill_dir.txt) | 862 | 655,559 | 100.000 % | 1 | 222,803,271 | 0 | 6,996 | 444 | 0 | 314,216 / 314,218 |
| star slice (`star_slice2`) | 320 | 246,114 | 100.000 % | 0 | 89,425,110 | 0 | 1,748 | 632 | 0 | 123,587 / 123,587 |
| options slice (`options_slice2`) | 300 | 229,217 | 100.000 % | 0 | 84,954,031 | 0 | 33,164 | 24 | 0 | 115,360 / 115,360 |
| inducement set (`inducement5`, inducement.txt, `--coverage-bias 1 --inducement-cash 2000000`) | 200 | 149,211 | 100.000 % | 0 | 56,225,725 | 0 | 3,339 | 467 | 72 | 55,322 / 60,547 |
| full slice (`full_slice2`) | 400 | 304,126 | 100.000 % | 0 | 107,609,648 | 0 | 23 | 612 | 1 | 154,458 / 154,458 |

Unsupported is BuyInducements (all sets) and, in the inducement set, MVP and Charge / Solid
Defence choices of rosters bought past 16 players (a player past the code's bits); overflow is
MVP with three nominations of many players and a Charge / Solid Defence choice of more than 10
eligible players. The inducement set's route differences are probabilities only (same cells
or fewer): the fast core reads a 3+ rush minimum there, the policy pathfinder a 2+ (0.444
against 0.694 for two rushes). The 3+ is right: the samples are in nice weather with no
Drunkard, so the +1 is the Moles under the Pitch prayer (`moves::minimum_roll_gfi` reads
`pos.g.moles`), and the existing engine's rush roll applies the same modifier
(`ffb-engine/src/step/bb2025/move_/step_go_for_it.rs:235`, `GoForItContext::new_with_moles`,
Java `StepGoForIt.java:214`; its test `moles_under_the_pitch_raises_the_rush_minimum`). The
policy's `find_routes` does not know the prayer. The skill-set, star and options runs predate the last fixes (High Kick, Quick Snap
movers, Blastin' Solves Everything, the oversized kick-off choices), which touch only
ApplyKickoffResult and one declaration.

Fixes from these runs: the jump goes on (a jumping player's route is the jump, then ordinary
steps; the agents' paths do so); the move squares of a blood-lusting vampire are empty while
the step takes a path (first steps tried); THE_FLASHING_BLADE (block alternative with its
target, tried) and BLACK_INK (skill declaration) declared; THEN_I_STARTED_BLASTIN also for a
player with Blastin' Solves Everything; the High Kick placement (any free square, as the step
takes it); the Quick Snap movers (the playing team's active players; the step keeps no
eligible set).

The one miss of the skill set is a Fumblerooskie use at a declared player's decision that
the all-trials oracle does not list either. Looked into (12-26): the agent sends
`UseSkill { Fumblerooskie, true }` (USE_SKILL a 1 b 35) for a player at InitSelecting
before any move (move 0, no flag), the ball under him; the trial shows the arm changes
nothing there (it needs a moving action and the ball held). StepInitSelecting's
CLIENT_USE_FUMBLEROOSKIE arm (`init_moving::fumblerooskie`, the engine's
`use_fumblerooskie_is_noop_without_ball` / the action's `allowsFumblerooskie`) then changes
nothing: same machine, position, dice and path, so the command is a no-op the list leaves
out by the soundness rule. Not a list fault; the probe counts it as a miss because the
agent's command is not in the list. "Unported" codes are commands the fast core does
not play yet (composite throws of some carriers, END_TURN under some options); they are not
listed as legal by the live search, only counted here.

Oracle (skill set, `oracle12`): 641,260 of 641,286 listed decisions equal; the 26 others
are composites the fast core leaves unported (extra_unported) and one decision where the
trials miss eight no-op throw declarations. Select decisions: 189,875 of 189,888 equal,
0 extra refused.

Oracle after the merge and the cost work (skill set with the squads fielded, from the cache
`D:/ffb_fast/cache_legal`, `oracle_skill_dir7`, final code): 655,115 listed decisions, 0
extra refused (no direct code the trials refuse), 3 codes missing at 2 decisions, the rest
of the differences are composites the fast core leaves unported (6,929 extra_unported, not
legal). Per kind every decision of Setup (43,783), BlockRoll (25,038), Juggernaut (9,574),
ApplyKickoffResult (654) and Trickster (133) is equal; the selection's 182,836 have 0
missing, 0 extra refused.

- The 2,407 selection codes missing at 189 decisions before (`oracle_skill_dir4`) were
  declarations that end at once in a state where a CatchScatterThrowIn of the selection
  sequence still holds a phase from an earlier run (`Entry::phase` 128 = `PH_IDS`, left
  after a blitz target selection given up). The declaration resets that phase, so the trial
  sees a change and accepts the code, though the game is where it was. A direct rule that
  put these codes made 650 of 182,836 selections different the other way (the declaration
  sometimes keeps the phase), so the selection is now tried when such an entry is on the
  stack (`activations`, `stale_scatter`; about 0.1 trials a selection more). A fast-core
  finding: the phase should be cleared when the stack is cleared.
- The 3 declared codes missing (2 decisions): an empty MOVE path for a player standing next
  to a moving ball (the trial reaches `Unported(InitSelecting)`, i.e. a change), and a MOVE
  and BLITZ_MOVE path (8,5) (9,5) onto a moving ball whose scatter the fast core does not
  port (`Unported(CatchScatterThrowIn)`). Both are fast-core ends, not commands the fast
  core plays; the direct list leaves them out on purpose.

Oracle on the inducement set (`oracle_inducement1`, live, `--coverage-bias 1
--inducement-cash 2000000`, 200 games, 149,211 decisions): 0 extra refused; 4 codes missing
at 2 decisions, MOVE / BLITZ_MOVE onto a trap door square (`Unported(TrapDoor)`, a
fast-core end as above). ApplyKickoffResult: 580 listed, all equal, 25 overflow (72
overflows over all kinds before the mode-and-size rule, 51 now: 25 kick-off choices, 26
MVP), 19 unsupported (a player past the 16th).

Bridge (skill set, one seed a roster, `bridge1`): 86 games, 3,342 sampled decisions, 21,151
codes; 18,936 equal states on both engines, 0 refused by the engine, 0 unported by the fast
core, 2,213 with no inverse into an engine action yet (re-rolls, apothecary, MVP, savagery,
skill uses, argue, bribes, shadowing, Brawler, Pro: the bridge does not map these kinds
back), and 2 different: TREACHEROUS declared by a player without the skill, which the fast
step takes and the engine ignores. Fixed: the list holds it for players with the skill
only. Run again after the fix (`bridge2`): 21,120 codes, 18,903 equal, 2,217 with no
inverse, 0 different, 0 refused, 0 unported, 0 replay mismatches.

Bridge on the final code (12-26, skill set with the squads fielded, `--max-seconds 600`,
`D:/ffb_fast/runs_legal/bridge4`): 115 games, 11,092 sampled decisions, 39,623 codes;
39,455 equal on both engines, 0 different, 0 refused by the engine, 0 unported, 0 replay
mismatches. The bridge now maps back the re-roll uses (team, named and skill re-rolls),
USE_SKILL, Brawler, Pro, the single-die block re-roll, the apothecary answers and
ACKNOWLEDGE, so codes without an inverse fell from 2,217 to 168: THROW_TEAM_MATE (8),
MVP_NOMINATION (72), ARGUE_THE_CALL (40), SHADOW_CHOICE (16), HIT_AND_RUN (32).

Fixes from these runs: Swarming placements and confirm, the raise-dead position and the
Getting Even keyword at the Apothecary prompt, the single-die block re-rolls (Lord of Chaos,
Unstoppable Momentum, Woodland Fury, Working in Tandem), skill uses at the blitz-target
prompt, the Raiding Party player choice, ALL_YOU_CAN_EAT with its target (any player), the
keg composite only while the skill is unused, the bare team-mate throws of a thrower with
the skill tried.

## Whole games on the lists (self-play, 12-26)

`fast-bench --selfplay` (`legal_selfplay.rs`, the loop in `legal/selfplay.rs`) plays whole
games on the lists alone: `start_game` from team files, then `g.legal` → a listed code picked
with a seeded generator → `g.apply_code`, to game over. Pass 1 (five threads) applies every
code with a copy kept and reports a code that leaves machine, position, dice and path as
they were as REFUSED; pass 2 (one thread, no copy) measures. The default pick is `guided`:
at Setup / ApplyKickoffResult / Swarming it still picks only listed codes, but prefers the
confirmation and placements toward a legal formation (a uniform random setup almost never
reaches one); elsewhere it picks a kind first, then a code of that kind. Purchases
(BuyInducements, unsupported) are answered with BUY_NOTHING and counted as fallbacks.

| Run | Games | Over | Refused | Other ends | Decisions | Codes / decision | games/s | ns / decision |
|---|---:|---:|---:|---|---:|---:|---:|---:|
| lineman v lineman, seeds 1-20 (`selfplay_lineman`) | 20 | 20 | 0 | - | 4,262 | 517 | 252 | 18,659 |
| 10 matchups × 10 seeds (`selfplay_teams2`) | 100 | 97 | 0 | 3 unported BlockRoll | 21,069 | 629 | 195 | 24,370 |
| 15 bb2025 matchups (every race) × 20 seeds (`selfplay_teams3`) | 300 | 289 | 0 | 6 stopped Empty, 3 unported BlockRoll, 1 unported Pass, 1 capped | 83,282 | 503 | 137 | 26,340 |
| final build: those 15 + human:orc, dwarf:wood_elf, lineman × 20 seeds (`selfplay_final`) | 360 | 348 | 0 | 6 stopped Empty, 4 unported BlockRoll, 1 unported Pass, 1 capped | 96,086 | 510 | 133 | 28,127 |
| after the cost work, same set (`selfplay_cost2`) | 360 | 346 | 0 | 6 stopped Empty, 4 unported BlockRoll, 1 unported Pass, 1 unported GoForIt, 1 unported HailMaryPass, 1 capped | 96,027 | 511 | 158 | 23,782 |
| lineman v lineman, seeds 1-20, ten reps (`selfplay_lineman2`) | 20 | 20 | 0 | - | 4,240 | 521 | 277 | 17,031 |

The two new ends of `selfplay_cost2` come from the pick-up in the route probabilities (the
guided pick weighs routes, so other routes are chosen): slann v underworld seed 13, a MOVE
to (0,2) after 159 decisions reaches `Unported(GoForIt)`; lizardman v skaven seed 11, a
HAIL_MARY_PASS to packed square 5390 after 140 decisions reaches `Unported(HailMaryPass)`.
Both are commands the fast core accepts as legal and then cannot finish (fast-core ports).

ns / decision is start + `legal()` + pick + apply, one thread, `fast` profile; `legal()`
is most of it (not split out; the per-list costs are in the probe tables: 15-45 µs for the
selection, mover and declared-player lists, ~16 µs a block roll).

Found and fixed by self-play (refused codes the agents never chose): a jumping mover was
listed ordinary routes (now the jump, then ordinary steps; see Jumps);
teams with more than 11 players could not set up (placements back to the reserve added); at
StepInitPassing an end whose flag the payload already holds (no thrower yet) changes nothing
(not listed again); a bomb declared by a player without Bombardier is tried, not put.

Not list faults, fast-core ends: `unported BlockRoll` after BLOCK (ogre, khorne, chaos,
gnome, treeman lines), `unported Pass` (one game), `stopped Empty` (the machine runs out of
stack: END_TURN in a kick-off Blitz turn; a block during a Trickster turn). The capped game
is a Trickster cycle: TRICKSTER_MOVE / USE_SKILL / PICK_UP_CHOICE each change the step's
payload (accepted) and overwrite each other, so a random pick can circle; Trickster was 24 %
of the decisions of the bb2025 sample.

## Fast-core findings from self-play

The standalone self-play (`fast-bench --selfplay`) has no engine beside it, so its ends
cannot be put to the existing engine as they stand. `fast-bench --diff
--legal-engine-selfplay` (`legal_bridge.rs`, 12-26) plays the same loop through the
existing engine: the engine game from its start, the fast core following it; at each
decision a listed code (guided pick, a code with an engine command) is played on both; the
agent's command where no listed code maps to an engine command. Each finding below is from
that run (`D:/ffb_fast/runs_legal/engine_selfplay5`, matchups
`D:/ffb_fast/runs_legal/engine_selfplay.txt`, 12 matchups × 20 seeds, random agent for the
fallback), so the engine's answer is from the same state: reproduce with
`fast-bench --diff --legal-engine-selfplay --no-cache --matchups <one line> --agent random`.

Result: 240 games, 226 over, 0 listed codes the engine refuses, 0 positions that differ after
a listed code. The fast core and the engine part in three ways:

**A. The engine plays it, the fast core does not (fast-core faults, for the fast-core agent):**

| Game | Decision | Code / command | Fast core | Engine after |
|---|---:|---|---|---|
| goblin v snotling seed 60050 | 66 | MOVE path (1,9) (0,8) (1,7) (1,6) (2,5), `Move` | Unported(MoveBallAndChain) | goes on (ActivatePlayer prompt) |
| gnome v imperial_nobility seed 60021 | 492 | agent `TricksterMove (11,11)` | Unported(BlockRoll) | ReRollOffer (TRR, BLOCK) |
| gnome v imperial_nobility seed 60037 | 3251 | agent `TricksterMove (13,7)` | Unported(BlockRoll) | ReRollOffer (TRR, BLOCK) |
| gnome v imperial_nobility seed 60038 | 4702 | agent `TricksterMove (11,6)` | Unported(BlockRoll) | BlockChoice (one die, own choice) |
| gnome v imperial_nobility seed 60026 | 8706 | agent `TricksterMove (12,9)` | Unported(BlockRoll) | BlockChoice (one die) |
| old_world_alliance_treeman v renegades seed 60081 | 46 | agent `UseReRoll false` | Unported(BlockRoll) | ReRollOffer (TRR, BLOCK) |

The standalone "unported BlockRoll after BLOCK" ends (ogre v halfling 1, snotling v khorne 6,
undead v chaos 7, gnome v imperial_nobility 5 and 6, human v orc 12, treeman v renegades 6)
are this family: a block roll the fast core does not port (after a Trickster move, after a
declined team re-roll). The standalone `unported Pass` (lizardman v skaven seed 20, after 246
decisions, PASS to packed square 2572 = (10,12)) did not recur in the engine run.

**B. Both engines run out of stack (the engine takes the command, then waits for nothing and
the game is not over):** the fast core's `Stopped(Empty)` is the engine's own end here, so the
fast core is faithful to the existing engine.

| Game | Decision | Step | Code / command | Fast core | Engine after |
|---|---:|---|---|---|---|
| amazon v undead seed 60010 | 188 | SelectBlitzTarget | END_TURN | Empty | no prompt, not over |
| gnome v imperial_nobility seed 60030 | 1272 | SelectBlitzTarget | END_TURN | Empty | no prompt |
| lizardman v skaven seed 60068 | 132 | SelectBlitzTarget | END_TURN | Empty | no prompt |
| gnome v imperial_nobility seed 60021 | 497 | InitBlocking | END_TURN | Empty | no prompt |
| gnome v imperial_nobility seed 60022 | 3182 | InitSelecting | END_TURN | Empty | no prompt |
| gnome v imperial_nobility seed 60035 | 4504 | InitSelecting | END_TURN | Empty | no prompt |
| goblin v snotling seed 60049 | 50 | InitThrowTeamMate | END_TURN | Empty | no prompt |
| gnome v imperial_nobility seed 60038 | 4706 | Followup | FOLLOWUP 1 | Empty | no prompt |
| gnome v imperial_nobility seed 60026 | 8711 | Followup | FOLLOWUP 0 | Empty | no prompt |
| gnome v imperial_nobility seed 60031 | 2533 | (agent) | `UseApothecary false` | Empty | no prompt |
| gnome v imperial_nobility seed 60037 | 3254 | (agent) | `UseSkill Block` | Empty | no prompt |
| lizardman v skaven seed 60063 | 60 | InitMoving | HAND_OFF 7 (after DeclareJump) | Unported(CatchScatterThrowIn) | no prompt |

The END_TURN rows: the engine's `StepSelectBlitzTarget::execute_step` (and the other
declaration steps) does Java's `stepStack.clear()` and pushes the EndPlayerAction sequence;
in a turn whose sequence lives below the cleared steps (a kick-off Blitz turn, a Trickster
or other interrupting turn, as the standalone ends: amazon v undead 4 and 20, gnome v
imperial_nobility 8 and 11, goblin v snotling 15, lizardman v skaven 15) nothing is left to
run. The gnome rows after a block are inside a Trickster turn. Whether Java plays on there
cannot be checked (Java is not run); the list keeps these codes because both engines take
them. For a search agent they end the game abnormally: treat `Stopped(Empty)` as a terminal
node without a score.

**C. Both engines circle (the capped games):** amazon v undead seed 60014 and vampire v
wood_elf seed 60228 reach 20,000 decisions repeating `UseSkill Block true`, which both
engines take without progress (the probe's "no progress: SkillUse ... UseSkill Block"
stops are the same); the standalone capped game (gnome v imperial_nobility 18) circles
through TRICKSTER_MOVE / USE_SKILL / PICK_UP_CHOICE, each of which changes the fast step's
payload (that cycle did not recur in the engine run, so the engine's answer there is not
checked). Not a list fault by the soundness rule (the code changes the
state); a search needs a repetition guard.

**Re-run on the final code (`engine_selfplay7`, same 240 games):** with the new bridge
inverses (re-rolls, skill uses, Brawler, Pro, apothecary) the guided pick plays listed codes
at the re-roll and skill prompts too, so the games take other lines: 47,895 decisions played
with a listed code (was 68,376 of more decisions; 799 with no inverse, was 40,942), 232
over, 0 listed codes the engine refuses, 7 + 1 class-B ends (END_TURN at SelectBlitzTarget:
amazon v undead 60017 d132; at InitSelecting: gnome 60032 d162, vampire v wood_elf 60228 d69;
at InitMoving: goblin v snotling 60047 d60; at InitThrowTeamMate: goblin v snotling 60049
d52; BLOCK_CHOICE 1 at BlockRoll: gnome 60026 d52; DECLINE_RE_ROLL at Pass: gnome 60038 d82;
HAND_OFF 7 after DeclareJump: lizardman v skaven 60063 d61, fast Unported
(CatchScatterThrowIn)), each with the engine also left without a prompt; 3 class-A
`Unported(BlockRoll)` on the agent's command (ogre v halfling 60125 d175 `UseReRoll false`;
vampire v wood_elf 60227 d202 and 60229 d167 `BloodlustAction { change: false }`); no capped
game. And **one new class-A difference** (the engine plays the listed code, the fast core
reaches another state; for the fast-core agent): amazon v undead seed 60004, decision 148,
InitMoving, home, PASS to (9,4) (code 0x1e011600), Blizzard, right after a pass block turn
(`last_turn_mode` PassBlock). Engine after: ball at rest on (8,5), `pass_coordinate` unset,
`pass_result` 1. Fast core after: ball moving on (9,3), `pass_coordinate` (9,4),
`pass_skill_used` true. The full line is in `D:/ffb_fast/runs_legal/engine_selfplay7/
engine_selfplay.txt` (DIFFER lines now keep 4,000 characters).

**D. Found by the oracle, not by self-play (for the fast-core agent):** a CatchScatterThrowIn
entry of the selection sequence keeps `Entry::phase` = 128 (`PH_IDS`) from an earlier run
after a blitz target selection is given up; a declaration that ends at once then clears it
(sometimes), so a no-op declaration counts as a change. 189 selections of the skill set
(`oracle_skill_dir5`, the CHANGES line of the ORACLE samples shows the phase 128 → 0 and
nothing else). The list tries the selection in that state; the stale phase itself is the
fast core's to clear. Also: `unported GoForIt` (slann v underworld seed 13, decision 159,
MOVE to (0,2)) and `unported HailMaryPass` (lizardman v skaven seed 11, decision 140,
HAIL_MARY_PASS 5390) in the standalone self-play after the routes got the pick-up (not
yet put to the engine).

**E. Suspected engine defect (the fast core follows the engine): a stored pass result
stands at the next pass.** The amazon v undead 60004 d148 difference above. The pass
blocker's own pass leaves `game.pass_result` ACCURATE; at the next StepPass the existing
engine loads it (`ffb-engine/src/step/bb2025/pass/step_pass.rs` line 490, `execute_step`, from Java's pass state)
and on a fresh roll evaluates only while it is unset (lines 713-714, `if
self.pass_result.is_none()`), so the new die is drawn but the old result stands. Java's
StepPass evaluates on every fresh roll (`ffb-server/.../step/bb2025/pass/StepPass.java`
line 222, `state.setResult(mechanic.evaluatePass(...))` inside `if (roll == 0)`; line 213
for the modifying skill). The fast core mirrors the engine (`steps/pass_steps.rs`
`pass::run`, test `a_result_left_in_the_pass_state_stands`); if the engine is changed to
Java's behaviour, that match goes back to `evaluate_pass` alone.

**Round 3 (`f2_*`, 12-26).** amazon v undead 62010: the comparison now takes the pass-block
team from the engine's saved states (one per player of the opposing roster; the turn mode,
with an interception's `pass_old_turn_mode`, where the rosters are of one size), so d59 (an
interception inside the window) no longer differs. A pass blocker's own pass, once the window
closes, hands the interrupted pass on with him as its thrower, who is not on the playing
team: the engine (`re_roll_offer`, RE_ROLL_SKILL_ALWAYS_RESOLVED) still offers his unused
Pass skill (or a single-die skill), never his team's re-roll, mascot or Pro; `reroll::offer`
decided "unknown" for him (62010 d60, 61002 d103 `Unported(Pass)`). The d62 ball (15,0) /
(15,1) was no step fault: the interception of the blocker's pass is published to the
interrupted pass's StepResolvePass too (nothing consumes it), which keeps it with no JSON key;
the fast core entered at d61 without it and scattered the ball the engine does not. The
runner now refuses to load a ResolvePass while the thrower is not on the team the mode
expects. goblin v snotling 61113 d103: a Ball & Chain player's SECURE_THE_BALL block ends at
StepEndBlocking as a plain block (`Unported(EndBlocking)` before). Both 720-game sets
(`f2_esp18a`, `f2_esp18b`): 0 positions differ, 0 out of sync.

**Round 4 (`f2_*`, 12-26).** goblin v snotling 62085 d80: a Ball & Chain player who scatters
off the pitch falls into the crowd (`StepMoveBallAndChain`: InjuryTypeCrowdPush to
StepFallDown, END_TURN for a player of the playing team); the fast core rolls the crowd injury
in attacker mode as the engine (armour broken, short of KO = reserve, a KO without the
apothecary), its drop ends no turn (`Unported(MoveBallAndChain)` before; `fall::CROWD_PUSH`,
JSON "crowdpush"). goblin v snotling 62108 d137: a foul on a Ball & Chain defender (not a plain
player): the engine breaks the armour without a roll, rolls the injury with Dirty Player and
converts a stun to KO; its StepReferee then finds no armour roll and waits without a prompt
(JD-002, Java's NullPointerException; `sneaky_git_behaviour.rs` referee). The fast core does
both (`FOUL_NO_ARMOUR_ROLL`, `referee::F_NO_ARMOUR_ROLL`), so the game ends as class B
(`Unported(Foul)` before). snotling v khorne 62311 d157 `ArgueTheCall {away_11}` (class B,
established): the engine ejects the fouler and runs EjectPlayer, EndFouling, the
EndPlayerAction sequence and StepEndFeeding, which pushes nothing (its end-turn arm for a turn
mode other than Regular, PassBlock and KickoffReturn, or its KickoffReturn / PassBlock
publish), so the stack is empty, no prompt, the game not over; the fast core stops `Empty`
there. Section D's stale CatchScatterThrowIn phase is now a direct rule: with it inside the
selection sequence (above its EndSelecting), a declaration given up at once ends the
sequence, whose fresh copy has the phase cleared, so every such declaration is taken; one
below the EndSelecting (an inducement sequence under it) is never reached and changes
nothing. The trial fallback is gone. Third set (`f2_matchups18c.txt`, seeds 63001-63720), two
class-A ends: slann v underworld 63512 d130, StepEndTurn in QUICK_SNAP (`Unported(EndTurn)`):
the engine's mode match has no arm for it (`_ => {}`, step_end_turn.rs 1024-1044), the turn
and the play stay, and `push_next_sequence` pushes the Kickoff sequence for any mode other
than REGULAR (1416-1420, removing the used secret weapons); the fast core does the same.
amazon v undead 63017 d156, a scatter caught by a player of the thrower's team during
PASS_BLOCK (`Unported(CatchScatterThrowIn)`): with PASS_BLOCK_TEAM_RE_ROLL the re-roll team is
the thrower's (`re_roll_home_team`, roll_mechanic.rs 111-117), so his team's re-roll and
mascot are offered and spent; `reroll.rs` decides it now (only DUMP_OFF_PASS_BLOCK stays
undecided). Self-play on the final code: 61001-61720 720 games, 155,703 decisions, 698 over,
22 class B; 62001-62720 720 games, 156,230 decisions, 694 over, 24 + 1 (62108) + 1 (62311)
class B; 63001-63720 720 games, 155,453 decisions, 701 over, 18 + 1 class B; 0 out of sync and
0 position differences in all three. The skill set was re-recorded (`f2_skill_rec`): round 3's
`view.rs` change moved the slow key (7c9bc5667b889269 to 32c995918d83b0db).

**Round 5 (`h1_*`, 12-26): the merge's kinds and prompts.** The 12-26 merge brought Multiple
Block, Furious Outburst, Quick Bite, the overtime kick-off choice, the penalty shoot-out and
the Kick 'Em / Vicious Vines blocks. New list rules (direct = listed without a trial, tried
= listed when a trial on a copy is accepted):

| Kind / prompt | Code form | Rule |
|---|---|---|
| 80 `MULTI_BLOCK` | new `Form::Wide` (a in 15 bits: two 7-bit slot+1 fields and the Stab bit 14, b 0) | declared MultipleBlock player: every block target alone and every ordered pair of two, each as a block and (with Stab) as a stab for the first; tried |
| 81 `BLOCK_CHOICE_FOR_TARGET` | Small | StepBlockRollMultiple: every die of the roll for each target of the roll; tried |
| 82 `RE_ROLL_FOR_TARGET` | Small | StepBlockRollMultiple, StepDauntlessMultiple, StepFoulAppearanceMultiple: re-roll for target 0, 1, 2 and ACKNOWLEDGE; tried |
| 90 `FURIOUS_OUTBURST_SQUARE` | SquareA | StepFirstMoveFuriousOutburst: the squares within 1 of the selected opponent; StepSecondMoveFuriousOutburst: within 3 of the mover; with the ends; tried |
| 92 `RE_ROLL_MODIFIER_CHOICE` (m37 round 11) | Small (a = `SkillId`, b 0) | StepJump waiting in the failed jump's re-roll offer whose `modifierOptions` hold the one skill (Swift as the Breeze, which saves the jump without a roll): that skill (`jump::modifier_option`), beside the offer's re-rolls and its decline; tried. Additive: the codes before it, their order in the lists and the list format are unchanged. `legal_bridge.rs` maps it to the engine's `ReRollModifierChoice` (re-rolled action JUMP) |
| 100 `KICKOFF_RESULT_CHOICE` | Small | StepKickoffResultRoll (overtime choice): results 2..=12; tried |
| ACKNOWLEDGE at StepPenaltyShootout | NoCode | tried |
| StepQuickBite | existing | USE_SKILL yes/no for the on-pitch players with the catch-attack property, SELECT_PLAYER of the candidates the step holds, SELECT_NONE; tried |
| ACTIVATE FuriousOutburst / MultipleBlock, ACTIVATE_WITH_TARGET KickEmBlock (adjacent, any state) / ViciousVines (two squares) | existing | players with the skill (as Java's client offers them); tried |
| `USE_MULTI_BLOCK_DICE` at StepBlockRoll | Small | Savage Blow: every non-empty set of the dice in increasing order (`block_roll::pack_indexes`); tried |
| StepRightStuff | existing | the default answers plus USE_RE_ROLL of the thrown player's own re-roll skills (Halfling Luck), whom `about` does not name; tried |

Two direct rules were corrected from the oracle samples: a declaration given up at once by a
player who holds a Wisdom of the White Dwarf enhancement while nobody acts takes it away
(`cleanup_granted_skills_on_deselect`), so it is taken (121 selections of the star slice;
test `a_wisdom_holder_lists_the_declarations_that_take_it_away`; the bare keg is the
exception, the step does not deselect him, 10 refused codes); Incorporeal's
ACTIVATE_SKILL_MOVE is not listed again for the declared mover who already holds it or whose
skill is used (11 refused codes of the star slice). `legal_bridge.rs` maps every new kind to
its engine command (`MultiBlock` with the targets' states, `BlockChoice` with a target,
`UseReRollForTarget` with DAUNTLESS / FOUL_APPEARANCE / none, `FuriousOutburstSquare`,
`KickOffResultChoice`, `UseMultiBlockDiceReRoll`), so the self-play plays them.

Oracle (direct == trial, `extra_refused` 0 in both): skill set (`h1_oracle_skill1`, 862
games, 655,604 decisions, 0 differences, 16 OUTs) 655,159 lists, 3 missing (the
pre-existing ones: two routes and a HAND_OVER-route whose trial ends `Unported
(CatchScatterThrowIn)`, the Fumblerooskie no-op), 0 extra refused; before round 5 the
same set missed BlockRollMultiple 20/20 and 11 MultipleBlock declarations. Star slice
(`h1_star_slice.txt`: the 94 lines of `star.txt` with Grim Ironjaw, Maple Highgrove,
Nobbla Blackwart or Swiftvine Glimmershard and every k-th other line, 250 lines, 1,000
games, `h1_oracle_star3`): 758,100 lists, 760,008 decisions, 0 differences, 15 OUTs,
121 missing before the Wisdom rule (fixed after that run), 0 extra refused. Engine
self-play on the three 720-game sets (`h1_esp_a/b/c`): 155,511 / 156,395 / 155,409
decisions, 697 / 694 / 701 over, 23 / 25+1 / 18+1 class B, 0 out of sync, 0 positions
differ, 0 class A. On the final code: star slice oracle (`h1_oracle_star5`) 0 missing,
0 extra refused; `--legal-bridge 25` on 30 lines of the star slice (`h1_bridge2`, 120
games) 32,253 codes, 0 refused by the engine, 0 differ, 163 without an inverse; the full
matrix (`h1_legal_full`, `--legal` from the cache, 13,612 games, 10,310,090 decisions) 0
differences, 0 OUTs, 0 refused of 3,633,909,479 codes tried, 33 misses (32 the
Fumblerooskie no-op, 1 a Pushback PUSH). The Pushback miss (chaos_troll v vampire seed
2000077, heuristic agent; PUSH_TO (10,9), the blitzer on (14,7)) is a long chain push:
the player the coming push moves stands three squares from the attacker, so his free
squares lie past the ring of three the list read around the acting player. The list now
adds the squares next to `pushback::waiting_player` that the ring does not reach (test
`a_long_chain_push_lists_the_squares_next_to_the_last_pushed_player`); the game lists it
(`h1_push_one_new`). The engine takes nothing it should not there. The full run's 178
unported codes are known hand-backs: 152 at InitSelecting (select 88, declared 64) are
composite HAIL_MARY_PASS declarations with a target (ACTIVATE_WITH_TARGET; every sample by
slot 35; Known gaps), 26 at InitMoving PASS squares the fast core hands back. Its 19,616 unsupported are BuyInducements
(no list by design) and its 19 overflows ApplyKickoffResult Charge / Solid Defence choices
past 1,024 sets (Known gaps). No fast-core change was needed: every class-A candidate
of the three sets is a class-B end (the engine accepts the command and is left without a
prompt). Not changed: `view.rs` and the other slow-key files (no re-record), no new
`Position` state; one step-file hunk (`pushback::waiting_player` made `pub`).

## Capacities

| Buffer | Capacity | Largest seen |
|---|---:|---:|
| `LegalBuf::codes` (`CAP`) | 16384 | 14892 (Mvp, 3 nominations), 3315 (Setup), 1512 (declared player) |
| Route cells (`routes::CELLS`) | 4096 | 612 |
| Route layers (`routes::LAYERS`) | 24 | 12 |

A list that would pass a capacity returns `Status::Overflow` (never a cut list).

## The dialog rule (12-26, round n1)

**Rule.** At each wait the list holds the answers that the dialog of that wait offers to the
coach who is asked, as a real client (the Java client's `Dialog*Handler`, or its client state
for a wait without a dialog) could send them. It does not hold every command the waiting
step's `command` happens to accept. A step that takes an off-dialog command (most do: `_ =>
execute_step`, or an answer filed against the wrong question) would otherwise hand a search
moves no coach can make, some of them better than any real answer.

The reference is the existing engine's prompt at the same decision: `AgentPrompt` plus the Java
dialog parameter (`Game::dialog_parameter`: dialog id, `nrOfDice`, `teamId`, `minSelects`, the
players it names). `crates/ffb-fast-bridge/src/legal_dialog.rs` maps each prompt to the set of
fast action kinds its dialog offers (and the players, where the dialog names them). The waits
without a dialog (activation, the move, set-up, target squares) are kept broad on purpose; the
dialogs are mapped exactly.

Where the fast state cannot tell two dialogs apart (same step payload, same position), the list
holds the union of both dialogs' answers, minus answers that would only be real at one of the
two and harmful at the other (MoveDodge below). Soundness stays: every listed code is accepted
by a trial.

**Probe.** `fast-bench --diff --legal-dialog --no-cache` (live games only; `legal_probe.rs`
`check_dialog`): at every decision it takes the list and the engine's offer, and for each
listed code whose kind the dialog does not offer (or a player kind naming a player the dialog
does not list) it counts `DIALOG_OFF <step> | <prompt>/<dialog> | listed kind k: codes,
decisions`, with two `DIALOG_SAMPLE` lines (what the code changes, by trial). The agent's own
answer, when off-dialog by the same map, is counted as `agent kind k` with whether it is in
the list. `DIALOG_SEEN` gives decisions per (step, prompt) and how many had an off-dialog code.
Completeness is still measured (the agent's answer must be listed); soundness, oracle and
routes are left to `--legal`. No slow-key file is touched.

### Audit: off-dialog rows before the fix (exe `n1_base.exe`)

Counts are decisions with at least one such code (codes in brackets), skill set
(`skill_dir.txt`, 862 games) / star slice (`k1_star300.txt`, 600 games) / forced set
(`forced.txt`, 720 games). Kinds by number: 3 END_PLAYER_ACTION, 4 END_TURN, 7 DECLINE_RE_ROLL,
8 PUSH_TO, 9 FOLLOWUP, 10 SELECT_PLAYER, 15 USE_RE_ROLL, 17 TOUCHBACK, 24 SAVAGERY_TARGET,
25 USE_SKILL, 26 SELECT_NONE, 34 SHADOW_CHOICE, 41 PICK_UP_CHOICE, 42/43 USE_BRAWLER/PRO_BLOCK.

| Step / wait (dialog) | Kinds listed | Kinds the dialog offers | Off-dialog kinds listed, and what they do | skill / star / forced | Fixed |
|---|---|---|---|---:|---|
| MoveDodge, the dodge re-roll (ReRollModifierChoice DODGE) | re-rolls, SELECT_PLAYER (every player), SELECT_NONE | DECLINE, USE_RE_ROLL[source] | SELECT_PLAYER x: decline + Arm Bar applied with player x, adjacent or not, Arm Bar or not. SELECT_NONE: decline + the opponents' Arm Bar cancelled | 3,380 [70,808 + 3,380] / 2,346 / 3,217 | yes |
| MoveDodge, the Arm Bar choice (PlayerChoice ARM_BAR, other coach) | re-rolls, SELECT_PLAYER (every player), SELECT_NONE | SELECT_PLAYER (the Arm Bar players), SELECT_NONE | SELECT_PLAYER of a non-Arm-Bar player: applies Arm Bar with him; USE_RE_ROLL: the other coach spends the dodger's re-roll | 8 / 5 / 0 | yes where the wait is known (`prompt::arm_bar_wait`); else the union, see below |
| GoForIt, the rush re-roll (ReRollProperties GFI) | re-rolls, USE_SKILL (all skills), SELECT_PLAYER, SELECT_NONE, ends | re-rolls; USE_SKILL of the skill that ignores the rush modifiers | ends, SELECT_PLAYER, USE_SKILL of another skill: `_ => execute_step`, i.e. the recorded team re-roll is spent: a duplicate of USE_RE_ROLL | 2,669 / 1,887 / 2,200 | yes |
| BreatheFire, HypnoticGaze, PuntDirection, PuntDistance, Dauntless re-roll | as GoForIt | re-rolls | as GoForIt (duplicates of the re-roll) | 12+22+4+4+1 / 8+13+2+2+9 / 0+3+0+0+10 | yes |
| SelectBlitzTarget (selectBlitzTarget) | SELECT_PLAYER of every player on the pitch | SELECT_PLAYER of the blitzer (end) or a valid blitz target (opponent who can be blocked, with a path) | a team-mate or a fallen opponent as the blitz target | 7,405 [145,553] / 5,184 / 6,589 | yes (path not checked) |
| Pushback, the Stand Firm / Side Step question (SkillUse) | PUSH_TO squares, USE_SKILL | USE_SKILL | PUSH_TO: skips the defender's question and pushes to the square named (by whoever answers) | 911 [37,854] / 690 / 985 | yes |
| BlockRoll, the defender's die (`nrOfDice < 0`), the attacker's re-roll dialog and the defender's die dialog | block re-rolls, BLOCK_CHOICE | attacker: block re-rolls only; defender: BLOCK_CHOICE only | the attacker can choose the defender's die (BLOCK_CHOICE while a re-roll is open = decline + the die of the attacker's pick); the defender's coach can be listed re-rolls | 2,027 + 1,887 + 40 / 2,205 + 2,100 + 17 / 2,754 + 2,599 + 25 | no: same fast state for both dialogs (needs a step bit, `block_roll.rs`) |
| Followup, the Fend / Taunt question (SkillUse) | FOLLOWUP, USE_SKILL | USE_SKILL | FOLLOWUP: the defender's coach answers the follow-up | 157+79 / 92+34 / 98+0 | round 2 |
| Pass re-roll (ReRollProperties PASS) | re-rolls, USE_SKILL | re-rolls | USE_SKILL: the Pass-skill / Safe Pass answer at the re-roll offer | 664 / 425 / 340 | no (the step's other waits need USE_SKILL) |
| RightStuff re-roll | re-rolls, USE_SKILL, SELECT_PLAYER, ends | re-rolls | duplicates of the re-roll | 243 / 209 / 304 | no (left) |
| Touchback, Shadowing / Tentacles, Animal Savagery, DivingTackle, Catch choice, Charge / Solid Defence | the player kind for every player on the pitch | the players the dialog names | a player the dialog does not name | 418, 333+74, 124+523, 112, 31, 154+132 / 260, 150+44, 122+546, 66, 10, 98+135 / 344, 145+133, 248+1,007, 69, 1, 126+123 | no (left; partly the probe's map) |

The search scope (`k1_scope.txt`, human v human, 200 games) before the fix: MoveDodge offer
2,033 decisions, GoForIt 1,205, SelectBlitzTarget 3,635, BlockRoll defender's die 1,193 +
1,162, Pass re-roll 166, Touchback 195, Charge / Solid Defence 71 + 84, PickUp 228 (kind 41 at
the re-roll: the probe map's ReRollModifierChoice does not include the pick-up choice). After
(`n1_dialog_scope_fix`): MoveDodge 0, GoForIt 0, SelectBlitzTarget the probe-map residue only
(34,810 codes, from 72,350). The BlockRoll rows also flag the agent's own DECLINE at the
attacker's re-roll offer as "defender die": the probe map reads the dialog's `teamId`, which
there already names the defender while the engine prompt is still the attacker's re-roll offer;
that row is the map's limit.

The rows marked "left" were not reached in this round; some are the probe map's limits rather
than list faults (the Charge / Solid Defence and Bribes rows: the agent's own answer is flagged
too, so the map is narrower than the step's real dialog). See Known gaps.

### What the fixed arms list now

- **MoveDodge, since m32**: the step's `ARM_BAR_WAIT` bit decides. Set: SELECT_PLAYER of each
  Arm Bar player and SELECT_NONE. Clear: the re-roll answers only. The text below is the
  pre-m32 rule.
- **MoveDodge** (`legal.rs`, `StepId::MoveDodge`): with fewer than two Arm Bar players next to
  the square left, the re-roll answers only. With two or more: where the wait can only be the
  Arm Bar choice (`prompt::arm_bar_wait`: a re-roll used, or no offer open), SELECT_PLAYER of
  each Arm Bar player and SELECT_NONE, no re-roll. Otherwise (the offer, or a declined offer's
  Arm Bar choice, which the payload cannot tell apart): the re-roll answers, SELECT_PLAYER of
  each Arm Bar player and SELECT_NONE (the agents answer "nobody" at that wait when it is the
  choice: leaving it out cost 5 misses on the skill set). Residual: at a real offer,
  SELECT_PLAYER(x) (x an Arm Bar player) = decline + the choice of x, and SELECT_NONE = decline
  + the Arm Bar cancelled, both made by the dodging coach. Players without Arm Bar and
  non-adjacent players are no longer listed (70,808 codes on the skill set). The
  DECLINE itself is not listed there: it leads to the Arm Bar wait, whose payload equals the
  offer's, so the trial sees no change (as before).
- **GoForIt, BreatheFire, HypnoticGaze, PuntDirection, PuntDistance, Dauntless**: the re-roll
  answers; GoForIt also USE_SKILL no/yes of the acting player's skill with
  `CAN_CHOOSE_TO_IGNORE_RUSH_MODIFIER_AFTER_ROLL`.
- **SelectBlitzTarget** (direct and oracle): SELECT_PLAYER of the blitzer and of the opposing
  players on the pitch who can be blocked (`blitz_targets`). The client's path condition is not
  checked: an unreachable target is still listed.
- **Pushback**: with `pushback::hooks` asking Stand Firm, Side Step or Grab, USE_SKILL only.

Unit tests: `a_failed_dodge_lists_the_dialogs_answers_only`,
`a_failed_rush_lists_the_re_roll_answers_only`,
`a_blitz_target_names_the_blitzer_or_a_standing_opponent`,
`a_push_with_the_stand_firm_question_open_lists_the_answers_only`.

### After the fix (exe `n1_fix2.exe`)

- **Dialog probe, skill set** (`n1_dialog_skill_fix`, exe `n1_fix` before the SELECT_NONE was
  put back at the ambiguous MoveDodge wait): MoveDodge 7 + 5 decisions with off-dialog codes
  (the union at the ambiguous wait: SELECT_PLAYER of an Arm Bar player at an offer, USE_RE_ROLL
  at an Arm Bar choice), GoForIt / BreatheFire / HypnoticGaze / Punt / Dauntless 0, Pushback 0.
  SelectBlitzTarget still shows 7,405 decisions [69,209 codes, from 145,553]: the engine's
  `BlitzTarget` prompt names only the adjacent opponents (the parity runner's pick), while the
  client also sends the blitzer himself and reachable opponents further away. That residue is
  the probe map, not the list.
- **`--legal` from cache2**: skill set (`n1_legal_skill2`) 655,603 decisions, 0 refused, 1 miss
  (the known Fumblerooskie no-op), the same as before. (With the first fix the MoveDodge
  Arm Bar choice had 5 misses: the opponent's "nobody" at the ambiguous wait; SELECT_NONE is
  listed there again.) Full matrix (`n1_legal_full`, 13,612 games): 10,310,090 decisions,
  0 refused of 3,629,766,408 codes tried, 32 misses (all the Fumblerooskie no-op, as before;
  the earlier Pushback miss stays fixed), 178 unported, 19,616 unsupported (BuyInducements),
  19 overflows: unchanged apart from the codes no longer listed (avg list 352.7).
- **`--legal-oracle` on the skill set** (`n1_oracle_skill`): 654,812 of 655,159 lists equal, 3
  missing, 849 extra-unported, 0 extra refused: the same as the baseline (`k1_oracle_b2`).
  "Equal" is unchanged in form: the oracle is the same arm with every candidate tried. The dialog
  filters (Arm Bar players, blitz targets, the open Pushback question, the re-roll-only steps)
  sit in the arms both paths share, so the oracle tries only the dialog's candidates; soundness
  is still checked on every listed code (sound_refused 0).
- **Engine self-play** (`--legal-engine-selfplay`, random picks): set a (`f1_matchups18`) 720
  games, 156,521 decisions, 700 over, 20 class B (23 before), **1 out of sync** and **1
  positions differ**; set b 720 / 158,684 / 694 over / 25 + 1 class B (25 + 1), 0 out of sync;
  set c 720 / 156,643 / 699 over / 20 + 1 class B (18 + 1), 0 out of sync; the scope
  (`k1_scope.txt`) 200 games, 44,276 decisions, 200 over, nothing else. 0 class A. The two new
  events in set a come from new random paths (the lists changed, so the random picks did), not
  from a list code the fast core refuses: goblin v snotling seed 61085 decision 179, the
  agent's PUSH_TO (7,5) is `Unported(EndBlocking)` in the fast core while the engine goes on;
  lizardman v skaven seed 61143 decision 258, ACTIVATE_BLOCK (a 36, b 1): "EndSelecting
  .blockDefenderId is set" differs after the code. Both are fast-core findings for the step
  lane.
- **Tests**: ffb-fast 1,415 + 3, ffb-fast-bridge 98 + 2, ffb-fast-io 2, ffb-fast-start 4, all
  pass. `--speed --verify-fastpath` (lineman v lineman, seeds 1-20, reps 100, while a `--legal`
  run used 5 threads): 18,885 decisions, 0 differences, fast paths 87.5 %, 0 mismatches; apply
  277 ns mean (no apply code changed).
- Files: `legal.rs` (the four arms, `blitz_targets`, `arm_bar_players`, tests),
  `legal/prompt.rs` (`arm_bar_wait` pub(crate)), `steps/pushback.rs` (`Outcome` and `hooks`
  made `pub`), bridge `legal_dialog.rs` (new), `legal_probe.rs`, `lib.rs`, `bin/fast_bench.rs`
  (`--legal-dialog`). No slow-key file, no new `Position` state, list format unchanged.

## The dialog rule, round 2 (12-27)

### The two self-play events of round n1

- **goblin v snotling, seed 61085, decision 179** (`Unported(EndBlocking)`): a fast-core step
  bug. The acting player is a Ball & Chain player (goblin.fanatic) on a HAND_OVER_MOVE action
  (a hand-over declared by a player who must move randomly); his move blocks, and
  `end_blocking.rs`'s action whitelist did not hold the composite *Move actions, so the step
  handed back Unported where the engine ends the block (the engine continues only a MOVE,
  `step_end_blocking.rs` line 796; every other action ends as a plain block). Fixed in
  `steps/end_blocking.rs`: `HandOverMove | PassMove | FoulMove | ThrowTeamMateMove |
  KickTeamMateMove | GazeMove | PuntMove` join the whitelist and end as a plain block. Unit
  test `a_ball_and_chain_hand_over_move_block_ends`. Not on `origin/fast-core` yet: the lane
  agents should take it at the next merge.
- **lizardman v skaven, seed 61143, decision 258** ("EndSelecting.blockDefenderId is set"): a
  bridge load gap, not a list or step fault: `runner.rs` `load_payload` did not load
  `blockDefenderId` into the EndSelecting entry. Already fixed on `origin/fast-core` in
  d5f3d349a (`end_selecting_defender`, slot + 1 in `Entry::phase`, compared in
  `compare_view`, test from seed 61157). Not merged here.

### Arms changed (all in `legal.rs`; the step helpers are `pub(crate)` reads of the step's own search)

| Step / wait | Before | Now (the dialog's answers) |
|---|---|---|
| Followup | FOLLOWUP and USE_SKILL at every wait | the Fend / Taunt question open (`prompt::followup_question`: the defender has an unanswered Fend or Taunt): USE_SKILL only; else FOLLOWUP yes / no only |
| Pass, HailMaryPass | re-rolls and USE_SKILL | the team re-roll offer (re-rolled action PASS with a source): re-rolls only; the Pass-skill and Safe Pass questions: USE_SKILL only |
| RightStuff | re-rolls, USE_SKILL, SELECT_PLAYER, SELECT_NONE, ends | re-rolls, USE_SKILL and the thrown player's re-roll skills (the pure duplicates of the re-roll removed). Merge point: the star lane's `right_stuff.rs` rework (the re-roll dialog for a thrown player's single-die skill, USE_SKILL incl. Swoop) |
| Touchback | TOUCHBACK of every player | the receiving team's players on the pitch with tackle zones (`TouchbackLogicModule`) |
| Shadowing, Tentacles | SHADOW_CHOICE of every opponent | nobody, or a player next to the square left whom the step's own search offers (`shadowing::is_shadower`, `tentacles::is_holder`) |
| AnimalSavagery | SAVAGERY_TARGET of every player at every wait | while the step holds a target list: its targets only (`animal_savagery::choice_targets`); at the re-roll offer and the Primal Savagery question: no target |
| DivingTackle | the default arm (every player) | nobody, or an eligible diving tackler (`moves::eligible_diving_tacklers`) |
| CatchScatterThrowIn, the Diving Catch choice | the default arm | nobody, or the asked team's candidates (`catch_scatter_throw_in::choice_candidates`: its divers next to the ball and the player under it when he is theirs) |
| EndBlocking | the default arm (every player) | the Pile Driver choice names a knocked-down player only (`end_blocking::pile_driver_candidates`) |
| Bribes | ARGUE_THE_CALL and USE_BRIBE, naming any player | the argue question while the argue is unanswered, else the bribe question; each names nobody or the fouler |
| PickUp | PICK_UP_CHOICE and re-rolls | at the re-roll offer of a failed pick-up (`pick_up::re_roll_wait`): re-rolls only |
| Trickster | squares, PICK_UP_CHOICE and USE_SKILL at every wait | the skill question: USE_SKILL; the square: TRICKSTER_MOVE; the pick-up: PICK_UP_CHOICE (`trickster::wait`) |
| PlaceBall | squares and USE_SKILL | the Safe Pair of Hands question (ASK): USE_SKILL; the square (SELECT): squares |
| SteadyFooting | the default arm | with the re-roll offer open (RR_ACTION and RR_SOURCE set): re-rolls only |

The step files gained read-only helpers only (`is_shadower`, `is_holder`, `choice_targets`,
`choice_candidates`, `pile_driver_candidates`, `re_roll_wait`, `wait`, `place_ball::ASK /
SELECT` made `pub(crate)`); `shadowing::start`, `tentacles::start`, `animal_savagery::failure`
and `moves::has_eligible_tackler` now call them, with the same logic as before (a refactor,
checked by the step tests and the plain differential below). The probe map
(`legal_dialog.rs`): the Charge / Solid Defence player choice also offers KICKOFF_CHOICE,
SELECT_PLAYER, SELECT_NONE, END_TURN and CONFIRM_SETUP (the step shares its state with the
placement that follows, so those are the union and the agents' own SELECT_NONE is no longer
flagged).

Unit tests: `the_shadowing_and_tentacles_choices_name_the_offered_players_only`,
`the_diving_tackle_choice_names_an_eligible_tackler_only`,
`the_savagery_target_is_one_of_the_step_targets`,
`the_argue_and_bribe_questions_are_told_apart`,
`a_touchback_names_a_receiving_player_with_tackle_zones`,
`steps_with_several_dialogs_list_the_open_dialogs_answers`,
`the_follow_up_lists_the_fend_question_or_the_follow_up`.

### Left as documented (no change)

- **Weather Mage**: closed in round q1 (the sum in payload word 0, see "Round q1").
- **SelectBlitzTarget reachability**: the client sends a target only with a path to it. The
  fast core has no cheap path test at that wait: the route search (`routes.rs`) runs per list
  for the MOVE codes, not at SelectBlitzTarget, and a full search per target costs about a
  move list (several µs). Not done; an unreachable target stays listed (the blitz then ends
  without a block). The probe's residue there is its own map: the engine's `BlitzTarget`
  prompt names only adjacent opponents.
- **Swoop** (re-roll offer lists the SWOOP squares): the star lane reworked `swoop` and
  `right_stuff.rs`; left to that merge.
- **InitSelecting** (BlitzBlockSkill, MultiBlockTargets): the selection shares its state with
  the activation's move list; the union is the rule there.

### Designs for the two waits that need a step bit (implemented in m32, the certification re-record)

Both change a step payload, so the step hash, `compare_view` and the cache's slow key change:
they belong in the next re-record, not in a list round.

**Implemented in m32** (see COVERAGE_STATUS.md, m32). The recording now keeps the engine's open
dialog (`View::dialog`, cache format `FFBDIFF3`). `runner::dialog_loads` sets the bits from it on
the live path and the cached path alike. Where m32 differs from the designs below:
- BlockRoll: the bit is computed when the step starts waiting
  (`block_roll::defender_chooses` / `attacker_re_rolls`, the actual re-roll properties plus
  `actionToSource` of the newest revision). The engine does not show a dialog again after the
  attacker declines (`after_team_reroll_prompt`), so its last dialog stays the attacker's. The
  fast step keeps the bit as it was, and with the bit clear the list still holds BLOCK_CHOICE
  next to the re-roll answers: the post-decline wait needs it, and the payload cannot tell it
  from the offer.
- The loader reads `choosingTeamId` (the block dialog has no `teamId`; before m32 the dialog
  probe read `teamId`, so it labelled every negative-count dialog "(defender die)").
- MoveDodge: as designed. The offer lists the re-roll answers only, and the Arm Bar wait lists
  the Arm Bar players and SELECT_NONE.

**1. MoveDodge, the Arm Bar choice vs the re-roll offer.**
- *Bit*: `ARM_BAR_WAIT = 1 << 12` in the `ROLL` word (`move_dodge.rs`: bits 0-3 the roll,
  bit 4 `ARM_BAR_CHOICE`, bits 5-11 the Arm Bar player + 1; bits 12-15 are free).
- *Set*: in `fail_dodge`, on the `several` path, just before `return Flow::Continue` (the
  step waits for the other coach's Arm Bar choice).
- *Cleared*: in `command`, by the SELECT_PLAYER and SELECT_NONE answers (where
  `ARM_BAR_CHOICE` / the player are written), and wherever a re-roll offer is (re)opened for
  the dodge (`reroll::ask` / the offer path of `fail` before `fail_dodge`), so a wait with the
  bit clear is always the offer.
- *Bridge load* (`runner.rs` `load_payload`, MoveDodge): set the bit when the engine's game
  has a dialog parameter `DialogPlayerChoiceParameter` with mode `ARM_BAR`
  (`Game::dialog_parameter`), else clear it. A cached recording does not keep the dialog: the
  recording must add it (hence the re-record).
- *Lists*: `legal.rs` MoveDodge reads the bit instead of `prompt::arm_bar_wait`: set → the Arm
  Bar players and SELECT_NONE only; clear → the re-roll answers only. `decider()` then gives
  the other coach exactly where the bit is set. The 5 + 2 decider mismatches and the
  exploitable SELECT_NONE at the offer go away.

**2. BlockRoll, the defender's die vs the attacker's re-roll (`NR_OF_DICE < 0`).**
- *Bit*: `PH_DEFENDER_DIE = 1 << 1` in `Entry::phase` (bit 0 is `PH_DOUBLE_TARGET_STRENGTH`,
  bits 1-7 are free; the STATE word's bits 10-15 are free too, but the phase keeps it next to
  the other non-JSON flag).
- *Set*: in `block_roll.rs`, where the step returns `Continue` for the defender's choice: no
  re-roll open to the attacker (the same test `prompt` uses now: team re-roll, Pro, Brawler on
  a Both Down outside a blitz), or the attacker declined (the DECLINE_RE_ROLL arm of `command`
  with `NR_OF_DICE < 0`), or a re-roll used.
- *Cleared*: by BLOCK_CHOICE (the die is chosen), and when the attacker's re-roll offer is
  opened (the wait is then the attacker's).
- *Bridge load*: set when the engine's dialog parameter is `DialogBlockRollPropertiesParameter`
  (or the block-choice dialog) with `nrOfDice < 0` and `teamId` != the acting team's id; clear
  otherwise. Again live only; the recording must carry the dialog.
- *Lists*: set → BLOCK_CHOICE only (the defender's dice); clear → the block re-roll answers
  only. `decider()` reads the bit; the "attacker picks the defender's die" code disappears, and
  so does the probe's teamId caveat.

### Checklist: waits from other lanes that `legal.rs` must list after the next merge

Not merged here; each needs an arm (or a check that the default arm lists exactly the dialog):

- [ ] **Look Into My Eyes**: the declaration code (the action kind the lane adds, for players
      with the skill only), ACKNOWLEDGE at its information dialog, and the re-roll answers.
- [ ] **Tentacles re-roll offer**: the re-roll answers for the Tentacles player's failed roll
      (today `failed_roll_stands` hands an offer back Unported); the other coach answers.
- [ ] **Catch of the Day**: its declaration / use answer.
- [ ] **Star of the Show**: its answer (skill use or choice, per the lane's step).
- [ ] **Blast It**: its target / use answers.
- [ ] **The jump dialog**: the jump's square / confirmation answers (and its re-roll).
- [x] **RightStuff / Swoop** (m34): the RIGHT_STUFF dialog is a `DialogReRollProperties`;
      the client sends USE_RE_ROLL (team re-roll, or a named re-roll skill of the thrown player)
      and never USE_SKILL there. The arm lists the re-rolls plus the thrown player's named
      re-roll skills; `skill_uses()` and USE_SKILL Swoop are gone (test
      `a_failed_landing_of_a_swooping_player_lists_his_swoop`, rewritten).

### m34: the last off-dialog rows (12-27)

What the Java client can send was read off `DialogReRollPropertiesHandler`: a re-roll dialog
answers with `sendUseReRoll`, except its `reRollSkill` (JSON `skill`) and `modifyingSkill`
buttons, which send `sendUseSkill(skill, true)`. The dialog probe now reads those two keys
(`legal_dialog.rs`, `Offer::skills_yes`): a USE_SKILL is on-dialog only as a yes for a skill the
dialog names. The arms changed in `legal.rs`:

| step | before | now |
|---|---|---|
| GoForIt | re-rolls plus USE_SKILL of the rush skill always | `go_for_it::dialog`: a skill-only question lists USE_SKILL 0/1; a re-roll dialog with a modifying skill lists the re-rolls plus USE_SKILL(1, skill); else the re-rolls |
| UnchannelledFury | re-rolls plus USE_SKILL | the re-rolls only |
| AnimalSavagery | USE_SKILL at the re-roll offer; re-rolls and players at the Primal Savagery question | `primal_question`: USE_SKILL 0/1 of the lash-out skill; else the re-rolls only |
| AutoGazeZoat, BlackInk | the targets, ends | the targets plus SELECT_NONE |
| BalefulHex | players and re-rolls together | the targets plus SELECT_NONE before a player is chosen; the re-rolls after |
| ThenIStartedBlastin | targets and re-rolls together | the re-rolls at the re-roll wait (`offer_wait`); else the targets plus END_TURN |
| RaidingParty | players and squares together | no player yet: the players plus SELECT_NONE; then the squares only |
| WisdomOfTheWhiteDwarf | players and skills together | the players, or the skills (SELECT_SKILL) once a player is chosen |
| RightStuff | re-rolls, USE_SKILL incl. Swoop | the re-rolls plus the thrown player's named re-roll skills |

Result (`m34_dialog_*`, live): 0 off-dialog rows on k1_scope, skill_dir and star slice 300.
`--legal` still has 0 agent misses and 0 sound refused on skill_dir, forced, forced2 and full.

### Verification on the final code (exe `n2_final.exe`, 12-27)

- **Plain differential from cache2** (a step file changed): skill set (`n2_diff_skill`) 862
  games, 655,604 decisions, **0 differences**, OUTs 16 (unchanged: 6 CatchScatterThrowIn, 5
  Apothecary, 2 + 1 ApothecaryMultiple, 1 AnimalSavagery, 1 Jump); full matrix
  (`n2_diff_full`) 13,612 games, 10,310,090 decisions, **0 differences**, OUTs 0 (unchanged).
  Every game a cache hit (the refactored step helpers do not touch the slow key).
- **`--legal` from cache2**: skill set (`n2_legal_skill`) 655,603 decisions, 1 miss (the
  Fumblerooskie no-op), 0 refused; full matrix (`n2_legal_full`) 10,310,090 decisions, 32 misses
  (all the Fumblerooskie no-op), 0 refused of 3,628,918,562 codes (847,846 fewer than round n1),
  178 unported, 19,616 unsupported, 19 overflows: the same as round n1 apart from the codes
  no longer listed.
- **`--legal-oracle`, skill set** (`n2_oracle_skill`): 654,812 of 655,159 lists equal, 3
  missing, 849 extra-unported, 0 extra refused (identical to round n1).
- **Dialog probe** (`n2_dialog_*`; completeness on the same runs: skill 1 miss, star 1, forced
  0, scope 0). What is left:
  - skill set: BlockRoll (the bit design above), InitSelecting BlitzBlockSkill /
    MultiBlockTargets (19 decisions, the union), MoveDodge 5 + 7 (the bit design above),
    SelectBlitzTarget (the probe map's residue), Swoop 2 (the star lane's merge). Every round-2
    row is gone: Followup, Pass, HailMaryPass, RightStuff, Touchback, Shadowing, Tentacles,
    AnimalSavagery's targets, DivingTackle, the Catch choice, Pile Driver, Bribes, Charge /
    Solid Defence, PickUp, PlaceBall, SteadyFooting, Trickster.
  - star slice: 110 off-dialog rows before, 53 now; besides the rows above, small star rows
    (1-19 decisions each): AnimalSavagery USE_SKILL at its re-roll offer (19, kept on
    purpose: the Primal Savagery question shares the state) and re-rolls at the Primal
    Savagery question (1), AutoGazeZoat, BalefulHex, BlackInk, RaidingParty,
    WisdomOfTheWhiteDwarf, ThenIStartedBlastin, UnchannelledFury, Dauntless/Indomitable,
    GoForIt's star skill (3). Left for the star lane's merge (checklist above).
  - forced set: BlockRoll, InitSelecting (BombRethrow 2, MultiBlockTargets 26),
    SelectBlitzTarget, GoForIt 12 (USE_SKILL of the rush-modifier skill: the probe map lists
    re-rolls only there, the dialog does offer it).
  - scope (`k1_scope.txt`): BlockRoll and SelectBlitzTarget only.
- **Engine self-play**: set a 720 games, 157,796 decisions, 709 over, 9 + 1 class B (20
  before), 10 + 1 engine without prompt, **0 out of sync, 0 positions differ**: the 61085
  `Unported(EndBlocking)` is gone (the random path changed too, so the end_blocking unit test
  is the proof). Set b 720 / 160,121 / 716 over / 4 class B / 4 engine without prompt / **1
  positions differ**: lizardman v skaven seed 62158 decision 53, "EndSelecting.blockDefenderId
  is set" after a Chomp declaration, the same bridge load gap as 61143 (fixed on
  `origin/fast-core`, d5f3d349a). Set c 720 / 195,561 / 708 over / 9 class B / 9 + 1 engine
  without prompt / 2 capped at 20,000 decisions (goblin v snotling 63098, black orc v dark elf
  63556: both engines circle at BlockRoll, the re-roll / die answers in turn; in sync) / 0 out
  of sync. Scope 200 games, 44,111 decisions, 200 over, nothing else.
- **Tests**: ffb-fast 1,423 + 3, ffb-fast-bridge 98 + 2, ffb-fast-io 2, ffb-fast-start 4,
  all pass.
- **Speed** (`--speed --verify-fastpath`, lineman v lineman, seeds 1-20, reps 100, while a
  `--legal` run used 5 threads): 18,885 decisions, 0 differences, fast paths 87.5 %, 0
  mismatches; apply 211 ns mean, copy 69 ns.
- `FFB_ESP_DUMP` (the self-play halt dump, `legal_bridge.rs`): kept; the env lookup is done
  once (`OnceLock`) and the machine copy is made only when it is set.

## Round q1 (12-27): the misses of m31, the off-dialog rows, the self-play stalls

All in `legal.rs` (no step file changed; `steps::swoop` constants read only). Probe and driver
changes in `legal_probe.rs` (the miss sample names the acting action), `legal_dialog.rs` (the
probe map) and `legal_bridge.rs` (the self-play findings carry the state before the code, the
last six codes played, and what the fast core waited for at a "no listed code" end).

### Fixed

- **Player sets past slot 20** (`Form::Players`). Every kind of this form (MVP_NOMINATION,
  PICK_ME_UP, KICKOFF_CHOICE, ARGUE_PLAYERS, BRIBE_PLAYERS, DWARFEN_WISDOM_CHOICE) had a
  20-bit mask of the team's first 20 slots; a list with an eligible player in slot 20-31 was
  `Unsupported` (DwarfenWisdom 38 of 640 on forced2; MVP 102, ApplyKickoffResult 52), and the
  End Turn weapons loop silently skipped such players. Now `players_code` gives every set a code
  without changing any existing one: the old (low) form for sets within slots 0-19 (bits 21
  and 22 clear, `b` in bit 20 as before: no list used `b` > 1); bit 21 = a mask of slots 12-31;
  bit 22 = up to four slots of 5 bits each. Left: a set of five or more players spread over
  slot 0-11 and slot 20-31 has no code (`Unsupported`, never cut): ApplyKickoffResult 14 of
  2,206 on forced2 (Charge / Solid Defence sets of a roster bought past 20 players).
  - **Format proposal for those (not shipped)**: a fourth sub-form with bits 21 and 22 both set,
    the low 20 bits a mask over the *ranks* of the list's eligible set (bit i = the i-th
    eligible slot), the eligible set kept in `LegalBuf` (one `u32` per list), so the code is
    valid with its list's buffer only, as a move code already is. It covers every set of up to
    20 eligible players. `decode` already takes the buffer.
- **Fumblerooskie** (m31: 32 misses on full, 4 forced2, 1 skill_dir). Not a no-op problem: the
  players had the bb2025 roster skill **Fumblerooski** (a second `SkillId` with the same
  `canDropBall` property), while the client's command is `UseSkill { Fumblerooskie, true }`
  whatever the skill (`isFumblerooskieAvailable`: a `canDropBall` skill, a moving action, the
  ball held). `skill_uses_direct` now lists that command for an acting player with
  `CAN_DROP_BALL`; the oracle's `skill_uses` tries it too.
- **The parked thrower's PASS at StepInitSelecting** (m31 forced: 1 miss, the Treacherous
  thrower). `parked_passes`: as `PassLogicModule`, a PASS / HAIL_MARY_PASS player with the ball
  (Hail Mary also without) passes to any square; a PASS_MOVE player with the ball who has not
  passed, to a team-mate with tackle zones; a THROW_BOMB / HAIL_MARY_BOMB player (the BOMB
  state) to a square in range / any square (tried). Taken only where `limits::allows` the throw.
- **MultiBlockTargets** (skill_dir: 11 off-dialog decisions): a declared multiple blocker waits
  in the client's SYNCHRONOUS_MULTI_BLOCK state; the list is now the target pairs, the deselect,
  END_TURN and his own skill declarations (Treacherous, Wisdom, Raiding Party, Look Into My
  Eyes, Baleful Hex, Black Ink, Zoat gaze), no route and no other player (`multi_block_wait`).
- **BlitzBlockSkill** (8): a probe-map limit, not a list fault. The Gored by the Bull question
  at a blitz leaves the client in its BLITZ state, which sends moves, the jump and the ends; the
  map now names them.
- **SelectBlitzTarget** (7,405 "residue"): the map took the engine prompt's `eligible_players`
  (the opponents next to the blitzer only), while `SelectBlitzTargetLogicModule.canBeBlitzed`
  also takes a reachable opponent and the blitzer himself. The map no longer restricts the
  players; the list's own rule is now the client's: next to him, or a free square next to the
  target within MA - moved + 1 (+2 with Sprint) on foot (`blitz_reach`, a flood fill over the
  column bit sets of the free squares, run only when a target is not adjacent; a target only a
  jump reaches is left out). Unit test `a_blitz_target_must_be_in_reach`.
- **Swoop** (2 decisions, 780 codes): while the direction re-roll is offered the list holds the
  re-roll answers only (the step would also take a new swoop square).
- **Kick-off return and pass block** (engine self-play: 5 of 8 class B in set c, 1 in b): the
  client's KICKOFF_RETURN and PASS_BLOCK states offer the MOVE declaration only; the list held
  every declaration, a blitz there led to END_TURN at SelectBlitzTarget, where the engine's
  step clears the stack (Java: `getStepStack().clear()` on endTurn) and both engines stalled.
  Now MOVE only (`move_only_turn`, direct and trial forms).
- **Bomb turn**: the client's BOMB state offers a declared bomb catcher neither the deselect nor
  END_TURN (`isEndTurnActionAvailable` is false in a bomb turn); not listed now (`bomb_turn`).
- **The merged engine's new waits** (star slice, 300 games): the chainsaw re-roll offer at
  BlockChainsaw fell to the catch-all (3 decisions with ends, moves and players): now the re-roll
  answers only; the catcher's own single-die re-roll (Halfling Luck) at CatchScatterThrowIn was
  not tried, the catcher not being acting, defender or thrower (7 misses): `rerolls` adds the
  step's CATCHER; StepDauntless's Indomitable question (status WAITING) listed re-rolls only
  (19 misses, older than the merge): now USE_SKILL 0/1 Indomitable there.

### Numbers (live, `--no-cache`, `D:/ffb_fast/runs_legal/q1_*`)

| run | decisions | differences | misses | refused | notes |
|---|---|---|---|---|---|
| `--legal` skill_dir (q1_a) | 655,604 | 0 | 0 (m31: 1) | 0 | decider 5 (MoveDodge Arm Bar, other lane) |
| `--legal` forced (q1_a) | 497,443 | 0 | 0 (m31: 1) | 0 | decider 0, block dice 10,535 / 0 |
| `--legal` forced2 (q1_a) | 534,282 | 0 | 0 (m31: 4) | 0 | DwarfenWisdom 640/640 listed (m31: 38 Unsupported); MVP 0 Unsupported (102) |
| `--legal` full matrix (q1_b) | 10,310,090 | 0 | 1 (m31: 32) | 0 | the one: HAND_OFF at InitMoving, a Blood Lust vampire's HandOverMove (flags 0xa04, the trial arm), not traced; decider 98 of 10.3 M (unaddressed 0), block dice 206,225 / 0 |
| `--legal` k1_scope (q1_d) | 308,488 | 0 | 0 | 0 | decider 0 of 308,488, block dice 6,036 / 0 |
| `--legal-dialog` skill_dir (final) | 655,604 | 0 | 5 (gaze at kick-off return) | 0 | off-dialog rows left: BlockRoll defender's die, MoveDodge, RightStuff USE_SKILL |
| `--legal-dialog` star slice 300 (final) | 458,802 | 0 | 0 (n2: 1) | 0 | off-dialog rows: BlitzBlockSkill, SelectBlitzTarget, Swoop, Dauntless, BlockChainsaw gone |
| `--legal-dialog` k1_scope (q1_d) | 308,488 | 0 | 0 | 0 | off-dialog rows: BlockRoll defender's die only |
| `--legal-oracle` skill_dir (final) | 655,604 | 0 | 5 (as above) | 0 | oracle 655,153 of 655,160 equal, 0 missing, 7 extra unported (m31: the same) |

Engine self-play (`--legal-engine-selfplay`, agent random; 0 differences, 0 out of sync in every
set): set a 720 games, 714 over, 4 class B (all the intercepted bomb), 1 "no listed code"
(JD-002 shape); set b 720, 719 over, 1 class B (the same, through SelectBlitzTarget); set c
(q1_b) 709 → 714 over, class B 8 → 3, capped 2 (BlockRoll); scope 200 of 200 over.

List cost (self-play on k1_scope, `--kinds 1`, 5 threads, back to back, machine shared with
the full run): ns/decision end to end 30,832 (base) → 28,631; legal_ns 24,641 → 23,890; codes
per decision 568.9 → 568.7; SelectBlitzTarget 18,631 → 13,255 ns (12.9 → 7.0 codes);
InitSelecting (declared) 124,169 → 115,575 ns. `--speed --verify-fastpath`: 9,360 checked,
0 mismatches.

### Left, with the reason

- **The agent's gaze at a kick-off return** (skill_dir: 5 misses, all one star with Hypnotic
  Gaze and Mesmerising Dance, ACTIVATE Gaze in the KICKOFF_RETURN turn). The engine and its
  scripted agent take it; the client cannot send it (`KickoffReturnLogicModule`: MOVE and
  END_MOVE only). Misses by the dialog rule, kept so (listing it would bring back the class B
  stalls above).
- **Self-play capped games** (set c: goblin v snotling 63098, black_orc v dark_elf 63556): both
  engines circle at BlockRoll on the attacker's re-roll / the defender's die union (a fast
  DECLINE changes nothing): the BlockRoll defender's-die bit of the other lane closes it.
- **"No listed code played"** (63082 set c, 61086 set a): the fast core waits at StepReferee
  with an empty list and the engine has no prompt, after a foul declaration. That is the shape
  of JD-002 (`steps/referee.rs`: a foul with the armour dice looked at and none rolled; Java's
  step waits after a NullPointerException): both engines stalled, not a list or driver gap.
  (61087 of m31 does not recur.) Confirmed in the follow-up for 63082 and 61119 (the stop of
  the q1_g self-play): the foul victim is the goblin Ball & Chain player, the Referee facts word
  is 19 (armour broken, no armour roll), and Java's hook `bb2025/SneakyGitBehaviour.java`
  lines 93-97 reads the null `armorRoll` (COVERAGE_STATUS, "Suspected engine defects").
- **61100** (set a): the agent's own ArgueTheCall { the fouler } after a foul; both engines
  stall after it (fast Empty, the engine without a prompt). Probably the same foul wait; not
  traced further.
- **Class B (q1_b: set a 4, b 1, c 3) closed in the follow-up**: the bomb catcher's
  END_PLAYER_ACTION at StepInitPassing in a bomb turn. Java and the Rust engine take it, then
  skip StepEndBomb, and the BOMB_* turn mode outlives the bomb (COVERAGE_STATUS, "Suspected
  engine defects", has the Java sequence). The client never sends it, so the list no longer
  holds the ends at StepInitPassing in a bomb turn. Self-play with that build: class B 0 / 0 / 0
  on sets a / b / c.

### Follow-up (12-27)

- **Weather Mage**: `weather_mage.rs` keeps the rolled sum in payload word 0 (`SUM`). That is
  a free word of the step's entry, so no Position byte. The differential's step comparison
  masks the word (`runner.rs`: the engine step has no fields). The list holds what the dialog
  offers: the acknowledgement for a single option, otherwise the weathers of the sum and its
  ±2 neighbours. With the sum not known (a stack converted from the engine at that wait) it
  still lists every answer. Sets that reach the step: forced (320 decisions) and forced2
  (1,519).
- **The last full-matrix miss** (HAND_OFF at InitMoving, a Blood Lust vampire): the receiver
  stood ten squares away; the step takes any slot, the client (`canPlayerGetHandOver`) only an
  adjacent team-mate with tackle zones while the thrower holds the ball. It is an agent command
  outside the dialog. The list now uses the client's rule in both forms (`hand_off_target`), so
  that miss stays, by the dialog rule. The same rule turns the scripted agent's hand-offs to a
  prone team-mate into misses: forced2 (`q1_legal_forced2b`) 68 misses, all HAND_OFF to a
  prone receiver. 0 differences and 0 refused there. WeatherMage on forced2: 1.9 codes per
  decision, down from 7.0. Plain differential with this build: forced 497,443 decisions,
  forced2 534,282, 0 differences on both.
- **The agent's off-dialog answers, counted apart** (q1_i): the probe now counts an agent
  command the list leaves out on purpose under `AGENT_OFF_DIALOG` (summary lines after TOTAL,
  samples "off-dialog agent ..."), not under `agent_miss`. The rule is
  `legal::client_never_sends`: a HAND_OVER_MOVE player's hand-off to anybody but an adjacent
  team-mate with tackle zones while he holds the ball, and a declaration other than MOVE (or
  any block declaration) in a kick-off return or pass block turn; since 12-30 also a BLOCK at
  StepInitBlocking that names a team-mate (`BlockLogicExtension.isValidBlitzTarget` needs an
  opponent), and since 12-29 an MVP nomination of another size. So the 68 forced2 hand-offs,
  the vampire's distant hand-off and the five kick-off-return gazes are off-dialog, and
  `agent_miss` counts list gaps only.
- **Final numbers.** `--legal` full matrix with q1_h (`q1_legal_full2`): 10,310,090 decisions,
  0 differences, sound_refused 0, decider 98 (unaddressed 0; MoveDodge Arm Bar 95, Pushback 2,
  BlockRoll opponent's die 1, the other lanes' bits). 391 misses, all at InitMoving, all
  HAND_OFF (samples: receivers prone, PState 3 / 259). InitMoving had 1 miss with q1_b and the
  only list change there since is `hand_off_target`, so all 391 are the agent's hand-offs the
  client never sends: with q1_i they count as AGENT_OFF_DIALOG, not as misses. `--legal`
  forced2 with q1_i (`q1_legal_forced2c`): 579,031 decisions, 0 differences, 0 misses, 20
  AGENT_OFF_DIALOG (InitMoving); the decision count differs from forced2b (534,282, 3
  threads) because the random agent's games depend on the thread count, so 20 and 68 are not
  comparable. ffb-fast-bridge tests 101 passed (6 ignored); ffb-fast `legal::` 75 passed.

## Known gaps

- **Fast-core gaps, not list gaps**: the list holds a code only when the fast core plays it,
  so a command the fast core leaves unported is missing from the list (counted as
  `sound_unported` / `extra_unported`, not as a miss). Seen: composite PASS / HAND_OVER / GAZE
  declarations of some carriers, END_TURN under some game options, a kick-off square whose
  scatter needs `KickoffScatterRollAskAfter`, MVP nominations under some options. A search
  agent sees these branches as absent until the fast core ports them.
- **Skill declarations** (RAIDING_PARTY, AUTO_GAZE_ZOAT, BALEFUL_HEX, THEN_I_STARTED_BLASTIN,
  WISDOM_OF_THE_WHITE_DWARF, TREACHEROUS, ALL_YOU_CAN_EAT) are listed for players with the
  skill only, as Java's client offers them; the fast step takes some from anybody.
- **The keg** composite is listed only while the Beer Barrel Bash skill is unused (with it
  used the step does nothing and the declaration ends where it began).
- **Charge / Solid Defence player sets**: a Solid Defence choice lists the sets of at most
  `allowed` (D3+3) players in the Solid Defence mode only, a Charge choice every set in the
  Charge mode only (the other mode and larger sets are unported by the step, so they are
  not tried; 12-26). The list overflows only past 1,024 sets: a Charge with more than 10
  eligible players, a Solid Defence with more than 10 (6 allowed), 11 (5) or 12 (4). Since
  12-27 a player past the 20th slot has a code (high and sparse forms); a set of five or more
  players spread over slot 0-11 and slot 20-31 has none, and the list is `Unsupported`
  (forced2: 14 of 2,206 ApplyKickoffResult lists; see round q1 for the format proposal).
  Since 12-29 such a set gets the indexed form (bits 21 and 22 both set, an index into the
  list's side table `LegalBuf::sets`; `docs/fast/SEARCH_API.md`, "One order for player
  sets"), and the list is complete.
- **MVP nomination** (12-29): the sets of exactly k = min(mvpNominations, eligible) players,
  the dialog's answers (StepMvp.java builds `DialogPlayerChoiceParameter(..., maxSelects,
  maxSelects)`). The step takes any non-empty list; another size is `client_never_sends`.
  Before: every set of 1 to k players, which overflowed at 17 eligible. With k = 6, 18 or
  more eligible players still overflow (C(18,6) = 18,564 > CAP).
- **Routes**: the pick-up roll is part of a route's probability when the route ends on or
  crosses a loose ball in play (`through_ball`; Secure the Ball, Pouring Rain, tackle
  zones, Extra Arms, the skills that ignore weather or zones; 12-26). The policy form
  (`find_routes`, compared by the probe) has no pick-up.
- **Kick-off return and pass block** declarations and routes are tried (no direct rule); since
  12-27 only the MOVE declaration is listed there (the client's states offer nothing else).
- **A fast-core finding**: CONFIRM_SETUP tried on a bare-stack first setup (unit test only,
  not a real position) ran the machine without end; the test now builds the second setup.
- **Cost**: about 17 µs average per list on the fielded skill set, 23.8 µs per self-play
  decision end to end, against the 100-500 ns target; a realistic floor with full code lists
  is 5-8 µs (see "Cost after the step-3 work").
- **BuyInducements** stays unsupported: the purchase is one command carrying a whole list
  of items (in the path); its legal set is every affordable multiset, which is no flat list
  (the design's iterator, L10). Self-play answers BUY_NOTHING.
- **MVP** three nominations of many eligible players overflow (`CAP` 16,384); the largest
  listed is 14,892 codes. A search should treat MVP as a chance-like node, not branch on it.
- **Weather mage**: narrowed to the dialog's weathers since the q1 follow-up, but only where
  the fast step rolled the sum itself. A stack converted from the engine at that wait lists
  every weather.
- **Trickster** answers can circle (see self-play).

## Tests

- `ffb-fast` unit tests (`legal::tests`, `legal::routes::tests`): code round trips for every
  form (player sets in slot order, the empty set, two teams refused), the allocation source
  check, and one test per prompt kind family that builds a position, lists, applies every
  code on a copy (all accepted) and, where both paths exist, checks direct == trial: the
  selection and the declared mover, the mover at StepInitMoving (route lengths and rushes),
  the kick-off squares, the coin and receive choices, the setup squares of a reserve, the
  pass squares in range, the MVP sets of 1..k, the Pick-Me-Up subsets; the open-pitch route
  table and a marked start. 12-26: the merged kinds round trip (FOUL, WIZARD_SPELL,
  BUY_INDUCEMENTS, PRAYER_CHOICE, USE_INDUCEMENT, SELECT_WEATHER), the weather mage, the
  inducement window, the kick question, the foul at StepInitMoving, the placement back to the
  reserve, the jump squares, a pass end already flagged, `Game::legal` / `apply_code_own`.
  Step 3/4 (12-26): the dodge table equals the per-square scan over all square pairs
  (`the_dodge_table_is_the_per_square_scan`), a route over the ball carries the pick-up
  (`a_route_over_the_ball_carries_the_pick_up`), the Juggernaut and Saboteur questions, and
  the kick-off choice of the result's mode and size (direct == trial in each).
  Round 5: the new kinds round trip, the overtime choices, the multiple blocker's target
  pairs, the Wisdom holder's declarations, Savage Blow's seven dice sets
  (`a_savage_blow_lists_every_set_of_the_dice`), the thrown player's re-roll skills at
  StepRightStuff (`a_failed_landing_lists_the_thrown_players_re_roll_skills`).
- `ffb-fast-bridge` `legal_selfplay::tests`: whole games (lineman, both picks; eight
  team-file games; the two self-play regressions) never meet a refused code.
- The differential probe (`legal_probe.rs`, `fast-bench --legal`): `legal.txt` per prompt
  kind (decisions, completeness, soundness, list sizes, trials, ns, route checks, oracle
  columns, SAMPLE / ROUTES / ORACLE / ORACLE_HIST lines, the DECL census of the bare
  declarations at a selection by the facts a rule can read).
- The bridge (`legal_bridge.rs`, `fast-bench --diff --legal-bridge N`): `bridge.txt`.

## Run commands

```
cargo build --manifest-path <wt>/ffb-rust/Cargo.toml --target-dir D:/ffb_fast/target_legal -j 3 --profile fast -p ffb-fast-bridge --bin fast-bench
# completeness, soundness, route differential (live engine)
fast-bench.exe --diff --legal --no-cache --matchups <set> --agent both --threads 3 --out <dir>
# direct == trial on every decision (cache is enough)
fast-bench.exe --diff --legal-oracle --cache D:/ffb_fast/cache_legal --cache-only --matchups <set> --agent both --threads 3 --out <dir>
# cost per list, one thread
fast-bench.exe --diff --legal-timing --cache D:/ffb_fast/cache_legal --cache-only --matchups <set> --agent both --threads 1 --out <dir>
# listed codes the engine's dialog does not offer (live engine only)
fast-bench.exe --diff --legal-dialog --no-cache --matchups <set> --agent both --threads 5 --out <dir>
# every 25th decision, 8 codes applied on the existing engine
fast-bench.exe --diff --legal-bridge 25 --no-cache --matchups <set> --agent both --threads 3 --out <dir>
```
