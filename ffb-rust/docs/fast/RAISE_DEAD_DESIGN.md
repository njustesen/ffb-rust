# Raising a dead player in ffb-fast (BB2025): design

Status 2026-12-24 (evening): plan steps 1-7 implemented (see "As built" at the end; it supersedes the
fast-side, bridge and cache sections where they differ). Before: about 400 decisions of the 13,612-game
matrix handed back here (Apothecary on a RIP 358, PositionSelection at Apothecary 38).

## Engine truth

- Only path during play: the single-target apothecary, `ffb-engine/src/step/bb2025/shared/step_apothecary.rs`
  `handle_rip_raise` (:473-496, called from `finish_tail` :544). RIP base state, not (SI with an attacker).
  Raising team = the dead player's opponent (`raise_dead_positions` :823-838). One position: raised at once
  (`raise_dead_player` :844-857). Several: `SelectPosition` mode RAISE_DEAD to the raising team (:871-888),
  answered by `Action::PositionSelection` (:1160-1169), then `raise_dead_player_as` (:859-869).
- Multi-block apothecary (`mutliblock/step_apothecary_multiple.rs:696-734`) also raises; not ported in
  ffb-fast yet, out of scope.
- Gates (`ffb-mechanics/src/bb2025/injury_mechanic.rs`): `can_raise_dead` (:71-82: Masters of Undeath,
  `raised_dead == 0`, ST with modifiers <= 4, no `preventRaiseFromDead`); `can_raise_infected_players`
  (:29-67: `raised_dead == 0`, attacker has `allowsRaisingLineman`, victim not BIG_GUY, no prevent, no
  `CANCELS_ALLOWS_RAISING_LINEMAN`, acting action Block / ViciousVines / Blitz). So at most one raise per team
  per game.
- Positions: `raise_positions` (:108-131), Lineman-keyword roster positions minus Star / Irregular /
  InfamousStaff, engine order (take it from the engine function). Type: `raise_type` (:133-141) ZOMBIE /
  THRALL / ROTTER by raising team.
- `raise_player` (`step/util_server_injury.rs:806-874`): `raised_dead += 1`; id `{deadId}R1`; nr = max + 1;
  `Player::from_position`; appended at the END of the team list; state RESERVE (ZOMBIE, ROTTER) or MISSING
  (THRALL); `put_player_into_box` (fresh arrival stamp); report + sound (not in Position).
- Pre-game additions (Riotous Rookies, bought stars / staff / mercenaries) use the same append; out of scope
  (already refused).

## Fast-side design

- Slots: appended player gets slot `team base + team_players[t]`; slot order = engine list order, no
  remapping. 32 slots per team leave room; unported if a team already has 32.
- `id_rank` needs no update: a raised player always has a fresh unique box stamp, so his rank never breaks a
  tie; `diff` does not compare it. Document this invariant in board.rs.
- `Scalars::raised: [bool; 2]` (= `raised_dead != 0`); `team_players` becomes mutable (fix its doc).
- Player table stays static and shared: per match a `Raise { n: [u8; 2], kind: [u8; 2], grid: [[&'static
  Table; R+1]; R+1] }` with R = 3 candidates; cell [h][a] is the table with the home / away spare filled by
  candidate h-1 / a-1 (0 = none). `Players` keeps 8 bytes by pointing at `TableX { t: Table, raise:
  &'static Raise }` (Deref to t at offset 0; hot path unchanged). `Players::add(slot, team, choice)` switches
  cells (test build: write the PlayerData into the by-value table). Static `NO_RAISE` for games without a
  raising team.
- `injury.rs::put_into_box` gets a MISSING arm for a Thrall.
- Apothecary (`steps/apothecary.rs`): replace the coarse `tail` Unheld checks (:447-454) with the exact gates;
  `Tail::Raise(team)` after `apply`: n == 1 raise now; n > 1 set `PH_RAISE_ASKED`, prompt SelectPosition for
  the raising team, `Flow::Continue`; `act::POSITION_SELECTION` (next free code) raises the chosen candidate,
  `Flow::Next`. Raise = `raised[t] = true`, slot = base + team_players[t], team_players += 1,
  `players.add`, state RESERVE / MISSING, `put_into_box`.
- Fast-alone games (no bridge): `Raise::build` must also run when ffb-fast starts a game from team specs
  (F12 pregame), from the same roster data.

## Bridge

- Slot map already handles an appended player (`SlotMap::covers`, runner rebuilds; cache records several
  maps per game). Risk: a rebuilt map recomputes `customs`; refuse entry if a candidate's position has a
  custom keyword not already present.
- `convert.rs`: `raised` from `game_result.{home,away}.raised_dead`; `raise_cands_of(game, map)` builds every
  candidate with the engine's own `Player::from_position` + `player_data` (never by hand); refuse if more than
  3 candidates or 32 players. Carry as `View.raise`.
- `runner.rs`: `enter_view` builds the `Raise` (interned by content like `shared_table`); `action_of` maps
  `PositionSelection { positions: [id] }` to `act::POSITION_SELECTION` (a = candidate index, b = team).
  Entering at a RAISE_DEAD prompt is refused at first (later: set the phase bit from the engine's prompt).
- `codec.rs`: add `raised` to the Scalars field list. `cache.rs`: record `View.raise` per view
  (`GameRec.raises` + index, like tables / maps); replay rebuilds through the same `Raise::build`.

## Risks

Speed: Position +2 bytes; Players 0 bytes with TableX (+8 fallback); checks only at a RIP; at most 9 tables
of ~9.7 KB per entered game with raising teams. Parity: candidates from the engine constructor only; customs
drift; THRALL box; infected action gate; engine order of positions; multi-block raise and pre-game additions
stay unported; team at 32 players.

## Plan

1. players.rs Raise / TableX / NO_RAISE / build / add + tests. 2. state.rs `raised`; board.rs invariant doc +
test; injury.rs MISSING arm + test. 3. apothecary.rs gates, Tail::Raise, PH_RAISE_ASKED, POSITION_SELECTION;
port engine tests `a_bb2025_rip_raises_a_lineman_onto_the_other_team_but_bb2020_does_not` (:1658),
`a_bb2025_raise_with_two_positions_asks_once_and_raises_once` (:2308) and the gate cases. 4. convert.rs
`raised`, `raise_cands_of`, customs refusal + test against the engine's raise. 5. runner.rs enter_view +
action_of + seed tests (Khemri bb2025 seed 57, undead_sk seed 10). 6. codec / cache + round-trip and
live-vs-replay tests. 7. Full matrix: ~400 fewer OUTs, 0 differences, lineman speed unchanged. 8. Later:
entry at the RAISE_DEAD prompt, multi-block raise, Riotous Rookies (same append mechanism).

## As built (deviations from the design above, and why)

- **The raise rides on the table, not on a separate `Raise` grid.** `players.rs`: `TableX { t: Table, raise:
  Raise, cell: [u8; 2], next: [[Option<&'static TableX>; 3]; 2] }` (`repr(C)`, table first, so `Players`
  stays one pointer and `pos.players[s]` reads at offset 0). `TableX::build(t, raise, keep)` makes the match
  table and every table a raise leads to, bottom-up (a DAG of at most (3+1)^2 = 16 tables, no cycles);
  `Players::add(team, choice)` follows `next`. One struct instead of `TableX` + `&Raise` + grid: no second
  pointer chase, and the cache records the candidates inside the table bytes. `Raise { held, n, missing,
  slot, cands }` is plain data. `build` takes a `keep` closure: the bridge leaks; a fast-alone game would keep
  the tables in its own arena.
- **`held[t]` decides, not an entry refusal.** A team's candidates are held only when it can raise at all
  (Masters of Undeath, or a match player with `allowsRaisingLineman`), has not raised, has at most 3 raise
  positions and a free slot, and every candidate's custom keywords are the slot map's. Otherwise the raise is
  unported at the raise (an OUT, never a wrong state), and tables stay one per match for every other roster.
- **Infected raise: block-only gate.** The fast gate is the newest one (acting Block / Vicious Vines / Blitz). `convert::raise_of` refuses entry (`Err`) in a game whose server revision lacks
  PLAGUE_RIDDEN_BLOCK_ONLY when a player has `allowsRaisingLineman` (new entry refusal; no matrix game has
  such a revision).
- **SlotMap carries `raise: [Vec<String>; 2]`**, the raise position ids per team in the engine's order
  (`InjuryMechanic::raise_positions`, bb2025 mechanic, called directly since `injury_mechanic_for` is
  crate-private); `action_of` maps `PositionSelection { team_id, [id] }` to `POSITION_SELECTION` (a = index,
  b = 1 home / 0 away). Recorded in the cache's map bytes and compared by `==`.
- **Entry at the RAISE_DEAD prompt is not refused**: `enter_view` sets `PH_RAISE_ASKED` when the current
  Apothecary step has passed its rolls (ST_PASSED), waits in none of its other statuses, holds a RIP result and
  the raising team's candidates are held with n > 1. `PH_RAISE_ASKED` is a hidden field (phase bit, not in the
  engine's JSON; the runner does not compare phases).
- **New state**: `Scalars::raised: [bool; 2]`; `Scalars::options` widened u16 -> u32 with two carried, not yet
  read bits (`ALLOW_SPECIAL_BLOCKS_WITH_BALL_AND_CHAIN`, `ALLOW_SPECIAL_ACTIONS_FROM_PRONE`), batched so the
  cache re-records once. `keyword::BIG_GUY`. `act::POSITION_SELECTION = 46`.
- **Fast-alone games**: ffb-fast has no game-start path of its own today (only `end_turn::start_game(pos)` on a
  given position; positions come from the bridge or tests). So the Raise tables are built from the bridge
  only (`convert::raise_of` + `keep_table`); a future F12 pregame builds the same `Raise` from roster data and
  calls `TableX::build` with its own `keep`.
- **Payload words**: the Apothecary step's words are unchanged; the raise needs only the phase bit.
