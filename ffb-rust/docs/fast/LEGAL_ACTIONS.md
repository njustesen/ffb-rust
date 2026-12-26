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
| players | MVP_NOMINATION, PICK_ME_UP, KICKOFF_CHOICE, ARGUE_PLAYERS, BRIBE_PLAYERS, the End Turn prompts | team bit 23, `b` 3 (bits 22..20), the set of players as a 20-bit mask of the team's slots; the empty set is team 0 |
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
or fewer): the rush minimum the fast core reads there is not the policy pathfinder's
(0.444 against 0.694 for two rushes, i.e. a 3+ instead of a 2+), so the list follows the fast
core. The skill-set, star and options runs predate the last fixes (High Kick, Quick Snap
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
the all-trials oracle does not list either. "Unported" codes are commands the fast core does
not play yet (composite throws of some carriers, END_TURN under some options); they are not
listed as legal by the live search, only counted here.

Oracle (skill set, `oracle12`): 641,260 of 641,286 listed decisions equal; the 26 others
are composites the fast core leaves unported (extra_unported) and one decision where the
trials miss eight no-op throw declarations. Select decisions: 189,875 of 189,888 equal,
0 extra refused.

Bridge (skill set, one seed a roster, `bridge1`): 86 games, 3,342 sampled decisions, 21,151
codes; 18,936 equal states on both engines, 0 refused by the engine, 0 unported by the fast
core, 2,213 with no inverse into an engine action yet (re-rolls, apothecary, MVP, savagery,
skill uses, argue, bribes, shadowing, Brawler, Pro: the bridge does not map these kinds
back), and 2 different: TREACHEROUS declared by a player without the skill, which the fast
step takes and the engine ignores. Fixed: the list holds it for players with the skill
only. Run again after the fix (`bridge2`): 21,120 codes, 18,903 equal, 2,217 with no
inverse, 0 different, 0 refused, 0 unported, 0 replay mismatches.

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

## Capacities

| Buffer | Capacity | Largest seen |
|---|---:|---:|
| `LegalBuf::codes` (`CAP`) | 16384 | 14892 (Mvp, 3 nominations), 3315 (Setup), 1512 (declared player) |
| Route cells (`routes::CELLS`) | 4096 | 612 |
| Route layers (`routes::LAYERS`) | 24 | 12 |

A list that would pass a capacity returns `Status::Overflow` (never a cut list).

## Known gaps

- **BuyInducements** is unsupported (`Status::Unsupported`): the purchase step is being
  unified on fast-core; it is the design's iterator (L10), left for after that.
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
- **MVP** with more than about 16 eligible players and three nominations passes `CAP`
  (`Status::Overflow`, never a cut list).
- **Charge / Solid Defence player sets**: more than 10 eligible players is `Overflow`; a
  player past the 16th of his team is `Unsupported` (as MVP and Pick-Me-Up).
- **Routes**: the pick-up roll is not part of a route's probability; a route over the ball is
  listed (the command is legal).
- **Kick-off return and pass block** declarations and routes are tried (no direct rule).
- **A fast-core finding**: CONFIRM_SETUP tried on a bare-stack first setup (unit test only,
  not a real position) ran the machine without end; the test now builds the second setup.
- **Cost**: 14.6 µs average against the 100-500 ns target (see the table above).
- **Weather mage**: SELECT_WEATHER lists every weather; the weather options are not kept
  between the roll and the choice, so the list cannot narrow them.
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
# every 25th decision, 8 codes applied on the existing engine
fast-bench.exe --diff --legal-bridge 25 --no-cache --matchups <set> --agent both --threads 3 --out <dir>
```
