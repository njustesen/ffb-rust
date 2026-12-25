# Legal actions of the fast core (F13)

Design: `docs/fast/LEGAL_ACTIONS_DESIGN.md`. Code: `crates/ffb-fast/src/legal.rs`,
`crates/ffb-fast/src/legal/routes.rs`. Differential: `crates/ffb-fast-bridge/src/legal_probe.rs`
(with the reference route search `legal_routes_ref.rs`), run by `fast-bench --diff --legal`.

## API

```rust
use ffb_fast::legal::{self, LegalBuf, Scratch, Status};

let mut buf = Box::new(LegalBuf::new());   // ~150 KB, keep and reuse
let mut scratch = Box::new(Scratch::new()); // the apply scratch of the verified lists
match legal::legal(&machine, &ctx, &mut buf, &mut scratch) {
    Status::Listed => {
        for &code in buf.as_slice() {
            let action = legal::decode(code, &buf);   // the `Action` to apply
            let p = buf.prob(code);                   // a move's route success probability, else 1.0
            // machine.apply::<Bb25<_>>(&mut ctx, action, &mut fx) ...
        }
    }
    Status::Unsupported(step) => { /* this prompt kind is not enumerated (list below) */ }
    Status::NoDecision | Status::Overflow => {}
}
```

- `legal<D: Dice + Clone>(m: &Machine<Action>, ctx: &Ctx<D>, buf: &mut LegalBuf, s: &mut Scratch) -> Status`
- `decode(c: Code, buf: &LegalBuf) -> Action`, `encode(a: &Action) -> Option<Code>` (not for moves)
- `trial(m, ctx, a, s) -> Trial` (`Accepted` / `Refused` / `Unported`): one apply on copies.
- `LegalBuf { codes: [Code; CAP], n, routes: Routes, unported, trials }`, `LegalBuf::prob(code)`.
- `Routes::search(&Position)`, `first(sq)`, `cell(i) -> (steps, next)`, `prob(sq, steps)`,
  `path(sq, steps) -> Path`.

Nothing in `legal.rs` / `legal/routes.rs` allocates (source check
`legal::tests::the_lists_do_not_allocate`: no String, Vec, Box, HashMap, format!, collect
outside the tests).

## Code format

`Code = u32`, the action kind (`rules::act`) in the top byte. Below it, by kind:

| form | kinds | bits 23..0 |
|---|---|---|
| route | MOVE, BLITZ_MOVE | player 6, target square 9 (pitch index x*15+y), route length 9 |
| square | PUSH_TO, KICK_BALL, PASS, PUNT, PLACE_BALL_SQUARE, HIT_AND_RUN, TRICKSTER_MOVE, SWOOP, RAIDING_PARTY_TARGET | 0, square 9, `b` 9 |
| player+square | PLACE_PLAYER, THROW_TEAM_MATE | player 6, square 9, 0 |
| player+arg | ACTIVATE, ACTIVATE_BLOCK (0x1ff = no defender), SELECT_PLAYER, BLOCK, TOUCHBACK, HAND_OFF, SAVAGERY_TARGET, USE_APOTHECARY, KEYWORD_SELECTION | player 6, 0, `b` 9 |
| player+target | ACTIVATE_WITH_TARGET, ACTIVATE_SKILL_MOVE | player 6, target player 9, low byte of `b` 8 + FIRED 1 |
| players | MVP_NOMINATION, PICK_ME_UP, KICKOFF_CHOICE, ARGUE_PLAYERS, BRIBE_PLAYERS | the one player 6, `b` 9, count 9 (0 or 1) |
| small | every other kind | `a` 12, `b` 12 |

A move code names a square and a route length; `decode` rebuilds the route's squares from the
buffer's route table, so a move code is valid with the buffer of its list only. Order:
generation order, which is canonical for a position (players by slot, squares by pitch index,
route lengths increasing).

## How a list is made

- **Moves (direct)**: the route search of the full-game policy (`ffb-parity/src/replay/mde.rs`
  `find_routes`) over fixed arrays: layers by step count, frontier in (x, y) order, the eight
  directions in the policy's order, dodge probability `max(1/6, (7-min)/6)` with the policy's
  dodge minimum (tackle zones on the target, Prehensile Tail markers, Two Heads, Titchy; no
  Diving Tackle and no Break Tackle, an optional modifier the coach selects at the dodge), rush
  probability for steps past MA, a route kept when it beats every shorter one by more than
  1e-12, first parent wins ties, a loose ball ends a route. One code per square and route
  length (shortest first; each longer one strictly safer). The first steps are found before
  the search: at StepInitMoving in a regular or blitz turn the move squares the step computes
  (`moves::update_move_squares`; a rooted or held player has none); for a declared player at
  StepInitSelecting one trial per one-square path. The search then starts with those steps
  only (`Routes::search_with`; `routes.masked` says a direction was left out). In other turn
  modes (pass block, kick-off return) every route is tried on a copy.
- **Setup (direct)**: every player of the setting-up team in the reserve or on the pitch to every
  free square of the team's half (home frame), plus CONFIRM_SETUP when the formation is legal
  (tried).
- **Everything else (verified)**: a candidate set per waiting step (the kinds its command reads,
  over their argument domain: no-argument answers, yes/no, the named re-roll sources, the
  skill-use answers for the skills of the players the prompt can be about, players on the pitch,
  squares near the acting player or the whole pitch), each applied to a copy of the machine; a
  candidate the step turns away (same position, stack, dice calls and path after the apply) or
  that reaches an unported branch is not listed. The declarations of a player (ACTIVATE,
  ACTIVATE_BLOCK, the skill moves) and, where the bare declaration is not taken, the composite
  declaration with its target (ACTIVATE_WITH_TARGET) are tried the same way.

## Status per prompt kind

Measured with `fast-bench --diff --legal` on the skill set (`D:/ffb_fast/runs/matchups/skill.txt`,
862 games, both agents, live engine, 641,730 decisions; runs `D:/ffb_fast/runs_legal/skill_live4`
and `skill_live5`). Columns: decisions seen; completeness = the agent's action is in the list
(exact, or for moves the same kind and last square; the composite declarations counted through
their bare form); n = average / largest list; cost = average µs per `legal()` call in the
`fast` profile, three threads, a busy machine (other agents building); soundness = every
listed code applied to a copy of the fast machine was accepted (223 million trials, 0 refused,
0 unported, 0 bad codes, in every kind).

| Prompt kind | Status | Decisions | Complete | n avg / max | µs |
|---|---|---:|---:|---:|---:|
| InitSelecting, no player (select) | done (verified) | 189,888 | 100.000 % | 83 / 253 | 590 |
| InitMoving | done (direct moves + verified rest) | 171,441 | 99.997 % (6 miss) | 133 / 778 | 30 |
| InitSelecting, declared player | done (direct moves + verified rest) | 163,776 | 99.992 % (13 miss) | 561 / 1496 | 340 |
| Setup | done (direct) | 43,366 | 100 % | 2096 / 3315 | 12 |
| BlockRoll | done | 23,751 | 100 % | 8 / 8 | 21 |
| Pushback | done | 8,387 | 100 % | 42 / 69 | 33 |
| Followup | done | 7,794 | 100 % | 2 / 28 | 22 |
| SelectBlitzTarget | done | 6,901 | 100 % | 21 / 23 | 27 |
| Juggernaut | done | 5,312 | 100 % | 2 / 2 | 290 |
| MoveDodge | done | 3,693 | 100 % | 29 / 39 | 82 |
| Apothecary | done | 3,189 | 100 % | 4 / 10 | 91 |
| GoForIt | done | 2,674 | 100 % | 8 / 19 | 36 |
| Kickoff | done | 1,871 | 100 % | 390 / 390 | 840 |
| Mvp | partial (single nominations) | 1,714 | 100 % | 23 / 33 | 9 |
| CoinChoice, ReceiveChoice | done | 862 each | 100 % | 2 / 2 | 3-9 |
| Pass | done | 737 | 100 % | 12 / 31 | 49 |
| Bribes | done | 537 | 100 % | 25 / 68 | 95 |
| PickUp | done | 509 | 100 % | 10 / 17 | 28 |
| Touchback | done | 434 | 100 % | 21 / 22 | 38 |
| InitPassing | done | 52 | 100 % | 301 / 365 | 1,046 |
| Trickster, Swoop, PlaceBall | done | 133 / 20 / 4 | 100 % | 67 / 81 / 7 | 195 / 86 / 2,320 |
| The other 30 prompt kinds seen (skill re-rolls, Wrestle, Bone Head, Take Root, Steady Footing, Intercept, catch / throw-in, Right Stuff, Animal Savagery, punt, Hypnotic Gaze, ...) | done | 1 to 452 each | 100 % | 2 / 58 | 15-210 |
| ApplyKickoffResult | **unsupported** | 677 | - | - | 0.2 |
| BuyInducements | **unsupported** | 444 | - | - | 0.2 |
| InitThrowTeamMate | **unsupported** | 201 | - | - | 0.1 |
| Shadowing | **unsupported** | 127 | - | - | 0.2 |
| EndTurn | **unsupported** | 98 | - | - | 0.1 |
| GettingEven | **unsupported** | 17 | - | - | 0.1 |
| PickMeUp, Tentacles, WisdomOfTheWhiteDwarf | **unsupported** (not seen) | 0 | - | - | - |

Total: 99.997 % of the 623,890 agent actions the probe could judge are in the list (19
misses); 1,564 decisions (0.24 %) were unsupported prompts; 16,250 agent actions were no-ops
the step turns away (DECLINE at a block roll with nothing to decline, Juggernaut `b = 0`), not
counted; 6 agent actions reach an unported branch. Average 349 codes per list, 277 µs per
call over all decisions.

**Route differential**: on every live decision with moves listed, the fast search is compared
with the policy search (`ffb-fast-bridge/src/legal_routes_ref.rs`, a copy of `mde::find_routes`
over the engine game) square by square, route length, probability bits and decoded path. Run 4
(unrestricted search): 335,171 of 335,171 lists identical. Run 5 (first steps restricted, see
above): 150,529 of 150,529 unrestricted lists identical; 184,642 restricted lists not compared
(`routes.masked` is also set when a left-out direction is off the pitch or occupied, which the
policy search drops anyway; a tighter flag would compare those too).

**Cost against spec §12.1 (100-500 ns)**: not met. The direct arms (setup 12 µs for ~2,100
codes, about 6 ns a code) are close to the design; every verified list costs one machine
apply per candidate (about 0.2-0.5 µs each), so a selection (167 trials) costs about 0.6 ms
and a kick-off (390 squares) 0.8 ms. Getting to the spec needs the direct arms of L4-L8
(activation predicates, block / foul / pass targets, kick-off squares) instead of trials.

## Capacities

| Buffer | Capacity | Largest seen |
|---|---:|---:|
| `LegalBuf::codes` (`CAP`) | 4096 | 3315 (Setup), 1496 (declared player) |
| Route cells (`routes::CELLS`) | 4096 | 612 |
| Route layers (`routes::LAYERS`) | 24 | 12 |

A list that would pass a capacity returns `Status::Overflow` (never a cut list); 0 overflows
in the runs above.

## Known gaps

- Unsupported prompt kinds above (purchases, kick-off result choices, throw-team-mate
  initiation, Shadowing, end-of-turn prompts, Getting Even, Pick-Me-Up, Tentacles, Wisdom).
- 19 move misses: the agent's last square is not in the route table (6 at InitMoving, 12
  at a declared player, mostly 5-8 step paths) and one USE_SKILL `b = 35` at a declared
  player. Not yet diagnosed.
- Multi-player answers (MVP and Pick-Me-Up selections of more than one player) list single
  players only.
- Soundness is checked on the fast engine only (every code accepted by a copy of the fast
  machine); the bridge check on the existing engine (apply the decoded action to the slow
  game) is not done.
- Composite declarations (ACTIVATE_WITH_TARGET) are tried only where the bare declaration is
  refused and the target is plausible; the 5,721 composite agent actions were all found
  through their bare form.
- Cost: see above.

## Tests

- `ffb-fast` unit tests (`legal::tests`, `legal::routes::tests`): code round trips for every
  form, a source check that the list code (before `#[cfg(test)]`) names no allocating type or
  macro, a selection that lists declarations and END_TURN all accepted, the open-pitch route
  table (probabilities 1, 5/6, 25/36) and a marked start (dodge 4/6, detour 3/6).
- The differential probe (`ffb-fast-bridge/src/legal_probe.rs`): `fast-bench --legal` writes
  `legal.txt` (per prompt kind: decisions, completeness, soundness, list sizes, trials, ns,
  route checks, and SAMPLE / ROUTES lines for misses and route differences).

## Run commands

```
cargo build --manifest-path <wt>/ffb-rust/Cargo.toml --target-dir D:/ffb_fast/target_legal -j 3 --profile fast -p ffb-fast-bridge --bin fast-bench
D:/ffb_fast/target_legal/fast/fast-bench.exe --diff --legal --no-cache --matchups D:/ffb_fast/runs/matchups/skill.txt --agent both --threads 3 --out D:/ffb_fast/runs_legal/<run>
```

The route differential needs the live engine (`--no-cache`); with a cache the completeness and
soundness columns still fill.
