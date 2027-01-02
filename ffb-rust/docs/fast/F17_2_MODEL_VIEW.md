# F17.2 design: the model view (01-01, read-only survey)

F17.2 is the row "model view" of `docs/fast/F17_SCOPE.md`: from the fast core's state, a `Game`
equal to the existing engine's, in its fields, its `state_hash` and its JSON, at every decision of
mirror25, cross25 and star25. This page is its design. Nothing was built or run for it. It was
read from the tree of branch `fast-core-start` (head `ece79c2f8`, "F17.1 report ledger: 127 of 127
kinds"). Paths are relative to `ffb-rust/`. Sizes are working days for one lane, low-high.

Where a fact was not checked, the text says "unverified".

## 0. Terms

- **Held**: the fast core keeps the value (in `Position`, the players' table, the machine or the
  dice) and `convert::position_of` fills it from the engine's `Game`.
- **A, static table**: fixed for the match. It comes from the teams and options the game was made
  with (names, rosters, coach, positions, options). It lives outside `Position`.
- **B, recorder carry**: history that `Position` drops, kept beside the game like
  `reports::RecCarry`: written from report records, never read by a rule, not hashed.
  **B-out** is what the recorder produces per apply and hands on (the report list, sounds,
  animations). It is not carried from apply to apply.
- **C, rebuilt on demand**: derived from the position, the machine and A (for example the dialog
  parameter from the waiting step).
- **S, host-owned**: fields the server writes and no rule reads (timers, markers, game id). The
  host keeps them beside the engine and lays them over the built `Game`. The brief named A, B and
  C only. S is added because about 85 server write sites (`get_game_mut()`, 24 files under
  `crates/ffb-server/src`) do not fit A, B or C.

### `MatchStatic` does not exist

`FAST_CORE_SPEC.md:250` and F3.4 (`:1216`, unchecked) describe a `MatchStatic`. No such type is in
the code (grep over `crates/`). Today the static data of a match is split between:
- the players' table `Players` / `TableX` (`crates/ffb-fast/src/players.rs:34`, `:842`, `:1110`),
  with the raise candidates (`Raise`, `:53`) and the hire and rookie candidates (`Hires`, `:349`);
- static scalars copied into `Scalars` (`crates/ffb-fast/src/state.rs:1042-1225`): option bits,
  `max_players_*`, `swoop_distance`, `fan_factor`, `cheerleaders`, `team_rerolls`,
  `swarming_team`, `masters_of_undeath`, `mvp_ineligible`, `chainsaw_turnover`, and `Pregame`
  (`:853-875`);
- the bridge's `SlotMap` (`crates/ffb-fast-bridge/src/convert.rs:24-37`) and the start's `Slots`
  (`crates/ffb-fast-start/src/game_start.rs:35-42`): player ids by slot, custom keywords, raise
  position ids.

F17.2 adds a host-side `MatchStatic` (in the planned `ffb-fast-host`, never in `ffb-fast`, D4 of
the spec). It holds what `Position` never needs: the two `ffb_model` `Team` values as fielded at
the start, the full `GameOptions`, rules, server revision, defect fixes, and the slot map.

## 1. Inventory of missing data

### 1.1 Consumers and what they read

| consumer | entry point | what it reads |
|---|---|---|
| server, client sync | `ffb-server/src/util/server_game_sync.rs` `sync_game` :721-765, `sync_to` :953-1027 | The whole `Game` JSON, twice per sync: `model_change_diff::diff` serializes `before` and `after` (`ffb-model/src/model/change/model_change_diff.rs:685-699`). Also one `Game` copy per step that reported (`DriverGameState::report_snapshots`, `ffb-engine/src/step/driver.rs:1091`), the new reports, `step_sound`, `step_animation`, `server_sounds`, `dialog_parameter`, `game_time`, `turn_time` (`:501-519`). Added, removed and zapped players are found by comparing team lists (`:773-949`). |
| server, persistence | `ffb-server/src/game_state.rs:45-87` | `DriverGameState::to_json_value` (`driver.rs:1340-1356`): the step stack, the `Game` JSON, and the state JSON of `write_state_json` (`:1566-1626`). |
| server, writes | `get_game_mut()`, 85 uses | Timers, `timeout_possible`, `testing`, `fumbbl_mode`, markers, gameplay settings, and engine state too: setup coordinates (`handler/server_command_handler_factory.rs:1159-1180`), the block target selection (`:940`), a player added by a test command (`:4256`). |
| agents | `Agent::act(&GameState)` (`ffb-engine/src/agent/mod.rs:35-37`) | `gs.game`: the field model (about 150 reads of coordinates and states in the agents and `model_agent.rs`), teams, turn data, acting player, `turn_mode`, `rules`, `server_revision`, `dialog_parameter` (`mod.rs:166-205`). `gs.pending_prompt` / `current_prompt()`, and `current_step_id()` (`heuristic_agent.rs:4419`, `:4447`). They also pass `&Game` whole to engine helpers: `legal_block_targets`, `legal_pass_receivers`, `util_inducement_catalog::*`, `get_int_option`, `find_passing_distance` and others. So the agents need the whole `Game`, not a list of fields. |
| ffb-parity bench | `run_bench_game` (`ffb-parity/src/runner.rs:3370-3549`) | `state_hash`, `turn_nr`, `half`, `home_playing`, the scores, the whole-game `report_list` (`tally_report_strings`, `FFB_BENCH_GREP`), `rng_call_count`. |
| replay tools | `ffb-parity/src/replay/decisions.rs`, `mde.rs` | Coordinates, states, acting player, `turn_mode` and `turn_mode_null`, `defender_id`, `pass_coordinate`, `turnover`, teams, rosters, results, `dialog_parameter`. They also edit the game (F17.9). |
| `state_hash` | `ffb-model/src/util/state_hash.rs:18-153` | Every player (coordinate, state, effective stats, state id, 11 result counters, temporary skill count, the rest of `PlayerResult`, skills, used skills, lasting injuries, enhancement sources: `:196-238`, `:312-338`); both `TeamResult`s, 20 fields (`:429-435`); the cards, stars and prayers of both inducement sets (`:422-426`); every inducement `type:value:uses` (`:122-125`); move squares, pushback squares, track numbers, dice decorations (`:386-399`); chomps, multi-block targets, trap doors, cards per player (`:351-380`). |

So `state_hash` equality already needs B data: the player and team results and the full inducement
set. It is not only the GUI that needs them.

### 1.2 Model-view needs found by F17.1 (reports)

From `docs/fast/model_view_needs.tsv` and `reports::MODEL_VIEW_NEEDS`
(`crates/ffb-fast-bridge/src/reports.rs:2188`). In each case the report is equal but for this data.

| need | report kinds | data | where |
|---|---|---|---|
| unzapPlayers | turnEnd | the whole Player JSON of each unzapped player | A: the original `Player` of `MatchStatic`; the table holds the original's `PlayerData` (`convert.rs:1240`) |
| customKeywordSpelling | gettingEvenRoll | a custom keyword as the roster spells it | A: the players' keywords in `MatchStatic`; the fast core holds the key (trimmed, lower case, `SlotMap::customs`) |
| coachName | coinThrow | `Team::coach` | A |
| raisePositionName | raiseDead | the raised position's name | A: the roster positions of `Raise` (`SlotMap::raise` holds their ids) |
| teamName | prayerRoll | `Team::name` | A |
| hireName | doubleHiredStarPlayer, doubleHiredStaff | the star or staff position's name | A: the hire candidates (`Hires::name`, `players.rs:359`, holds a key, not the text) |
| dedicatedFans | dedicatedFans | the two modifiers, which read `Team::dedicated_fans` | A: the fast start keeps it only as a sequence input (`Built::dedicated_fans`, `game_start.rs:868`) |

All seven are A. None needs more than `MatchStatic` and the slot map.

### 1.3 State gaps carried by the recorder

From `docs/fast/state_gaps.tsv` and `RecCarry` (`reports.rs:44-71`). These are B and already
exist. The model view needs three of them for the `Game` itself, not only for reports:

| gap | `RecCarry` field | also needed by the model view for |
|---|---|---|
| koBonusSplit | `bugmans` | reports only |
| blockChoiceDice | `choice_dice` | reports only |
| injuryContexts | `injuries` | reports only |
| missedPassRolls | `scatter_rolls` | reports only |
| inducementsBought | `bought` | the inducement set of `TurnData` (only four sums per team today: not enough, see 1.4.4) |
| stalledTeams | `host.stalled` (W2 part 3: moved from `RecCarry::stalled` into the host carry, `Res::Stalled`) | `TeamResult::stalled` (in `state_hash`) |
| oldProDice | `old_pro` | reports only |
| chompOrder | `chomps` | `FieldModel::chomped` list order (JSON, and `state_hash` writes "chompees in list order", `state_hash.rs:348`) |

### 1.4 Field by field

Columns: **who** (Srv = client sync or persistence, Ag = agents, Par = bench or replay tools,
H = `state_hash`), **fast core** (where it is held, or "missing"), **class** (A, B, C, S).
"JSON save only" marks a field of the state JSON (`write_state_json`) that is not in
`Game::to_json_value` (`ffb-model/src/model/game.rs:801-846`).

#### 1.4.1 `Game` scalars (`ffb-model/src/model/game.rs:21-316`)

| field | who | fast core | class |
|---|---|---|---|
| `id`, `scheduled`, `started`, `finished` | Srv | missing | S |
| `rules`, `server_revision`, `defect_fixes` | all | implicit (BB2025, newest revision) | A |
| `status` | Srv, Ag | `Scalars::status` | held |
| `turn_mode`, `last_turn_mode`, `turn_mode_null` | all, H | `Scalars` | held |
| `half`, `home_playing`, `home_first_offense`, `setup_offense` | all, H | `Scalars` | held |
| `weather` (the `Game` copy) | Ag | `Scalars::weather` (the field model's) | C (copy; unverified that the two never differ) |
| `defender_id` / `_action`, `thrower_id` / `_action`, `pass_coordinate`, `last_defender_id` | all, H | `Scalars` (slots) | held |
| `original_bombardier`, `interceptor_chosen`, `pass_interceptor_id`, `pass_old_turn_mode`, `throw_two_bombs`, `allow_move_after_bomb`, `pass_skill_used`, `pass_result` | Ag, JSON save | `Scalars` | held |
| `using_blast_it` | Ag, JSON save | `Scalars::using_blast_it`, a bool: `Some(false)` reads as `None` (`convert.rs:966-967`) | held, lossy; B if the JSON save needs `Some(false)` |
| `pass_catcher_id`, `pass_thrower_coordinate`, `pass_deflection_successful` | JSON save only | missing (not in `convert.rs`) | B or C from the pass step's payload; unverified which |
| `waiting_for_opponent` | Srv | missing | C (set when a dialog is shown; unverified) |
| `timeout_possible` | Srv | missing | S |
| `timeout_enforced`, `concession_possible`, `conceded_legally` | Srv, H | `Scalars` | held |
| `testing`, `admin_mode`, `turn_time`, `turn_time_started`, `game_time` | Srv | missing (`admin_mode` refuses the end: `end_unheld`, `convert.rs:842`) | S |
| `step_sound`, `step_animation`, `server_sounds` | Srv | missing | B-out (not reports: an F17.1 extension) |
| `fumbbl_*`, `db_update_pending`, `player_markings_update_pending`, `remove_name_mapping_pending`, `debug_lines`, `fumbbl_mode` | Srv | missing | S (flags the server takes after a command) |
| `folded_blitz_target` | Ag | `Position::folded_blitz_target` | held |
| `turnover` | Par | not converted | C: false at a decision (unverified) |
| `home/away_additional_assists`, `stalling`, `kicking_swarmers` | Ag, H | `Scalars` | held |
| `old_weather`, `skip_restore_weather` | JSON save only | not converted | unverified: held on a Weather Mage step, or a gap |
| `blitz_turn_state` | JSON save only | not converted | unverified, as above |
| `prayer_state` | Ag, JSON save | five of ten sets held as bits (`friends_with_ref`, `fouling_frenzy`, `under_scrutiny`, `fan_interaction`, `moles`); `get_additional_catches_spp`, `_completion_spp`, `_cas_spp`, `should_not_stall`, `stallers` missing (`prayer_state.rs:9-19`) | held + B |
| `collections_rng` | engine | `SeededDice` collections stream | held |
| `gameplay_settings_home` / `_away` | rules (StepBlockDodge) | refused when set (`View::dodge_block`, `view.rs:54`) | S written, rules read: an input, open decision 10 |
| `active_shadowers`, `active_leaders` | Ag, JSON save | `Scalars::shadowers` / `shadow_counts`, `leaders` | held |
| `dialog_id`, `dialog_parameter` | Srv, Ag | missing | C, plus B for a stale dialog (see 1.4.9) |
| `dialog_set_count` | Srv (re-send of the same dialog) | missing | B (a counter of dialog shows) |
| `report_list` | Srv, Par | missing | B-out (F17.1 records rebuilt as engine reports) |
| `zapped_players` | Srv, H | table originals + the position's zap entries (`convert.rs:1195-1276`) | C from the table and A |
| `command_re_roll_source`, `command_from_home` | engine | `Scalars::named_re_roll` (0 at a decision) | C: none at a decision |

#### 1.4.2 `Team` (`ffb-model/src/model/team.rs:31-78`), per team

| field | who | fast core | class |
|---|---|---|---|
| `id`, `name`, `race`, `roster_id`, `coach`, `roster`, `base_icon_path`, `logo_url` | Srv, Ag, reports | missing (the fast start's `TeamSpec` has `id` and a roster index only, `ffb-fast-start/src/team.rs:34-55`) | A |
| `special_rules`, `vampire_lord`, `necromancer` | Srv, Ag | three rules as bits (`swarming_team`, `masters_of_undeath`, the Bribery and Corruption `pg` bits) | A |
| `rerolls`, `apothecaries`, `cheerleaders`, `assistant_coaches`, `fan_factor` | Srv, Ag | copies in `Scalars` | A |
| `dedicated_fans` | Srv, reports | start input only | A |
| `bribes`, `master_chefs`, `prayers_to_nuffle`, `bloodweiser_kegs`, `riotous_rookies` | Srv, Ag (`team_home.bribes` in `model_agent.rs`) | missing | A |
| `team_value`, `treasury` | Srv, Ag | `Pregame::team_value` / `treasury` | A; whether the engine writes `treasury` after a purchase is unverified |
| `players` (membership) | all | `Scalars::team_players` counts, the raise slot, the hire state of the table | C (which candidates joined) over A (the candidates' `Player` values) |

`MatchStatic` must hold a `Player` for every player the table can hold: the fielded ones and every
raise, hire and rookie candidate. `Raise::cands` and `Hires::data` hold only `PlayerData`.

#### 1.4.3 `Player` (`ffb-model/src/model/player.rs:60-243`)

| field | who | fast core | class |
|---|---|---|---|
| `id`, `name`, `nr`, `position_id`, `player_type`, `gender`, `position_*` stats, `position_cost`, `position_team_with_position_id`, `race`, `keywords`, `is_thrall` / `is_big_guy` / `is_lineman`, icons and portraits, `skill_values_map`, `skill_display_values_map`, `skill_categories_normal` | Srv, Ag, H | `PlayerData` holds what rules read (keywords as bits, `lineman`, `loner`, values) | A |
| `starting_skills`, `extra_skills` | Srv, Ag, H | `PlayerData` skill set | A |
| `niggling_injuries`, `stat_injuries`, `lasting_injuries`, `recovering_injury`, `current_spps`, `career_spps` | Srv, H | `PlayerData::niggling` only; the engine writes none of these in a game (no `add_lasting_injury` in `ffb-engine/src`) | A |
| `movement`, `strength`, `agility`, `passing`, `armour` (current) | Srv, Ag, H | `PlayerData::stats` + overlay (`Position::ma`, `av`) | C |
| `temporary_skills`, `temporary_properties`, `temporary_stat_mods`, `temporary_skill_sources`, `temporary_*_map` | Srv, Ag, H | the temporaries code per slot, the grants, the overlay (`convert.rs:1284-1400`) | C; needs a decode from code to the engine's entries, in the engine's order (unverified that the code keeps the order) |
| `used_skills` | Srv, Ag, H | `Position::used` | C |
| `zapped` | Srv, Ag, H | `Scalars::zapped` and the zap entries | C |
| `player_status` | Srv | missing | A (unverified that no bb2025 step writes it) |
| parser flags (`inside_skill_list` and the rest, `:227-243`) | none | none | not state |

#### 1.4.4 `TurnData` (`ffb-model/src/model/turn_data.rs:7-57`) and `InducementSet` (`inducement_set.rs:10-22`)

| field | who | fast core | class |
|---|---|---|---|
| `turn_nr`, re-roll counters, apothecary counters, `leader_state`, the 13 used flags, `acted_player_ids`, `blitzing_player_id`, `cheering_fans_block_assist` | all, H | `TurnData` (`state.rs:244-310`), flags `td::*` | held |
| `home_data` | Srv | implicit | A |
| `lord_of_chaos_state` | H | not converted | C: constant in BB2025 (unverified) |
| `quick_snap_bonus` | Ag | not converted | unverified |
| `turn_eligible_cache` | none | none | dead field: only cleared (`turn_data.rs:143`) |
| `inducement_set.inducements` (type, value, uses) | Srv, Ag, H (`inducement_part`) | derived sums and uses only: `chefs`, `bribes`, `bribes_used`, `wizards`, `rocks`, `mortuary_left`, `pastries_left`, `ind::*` bits (`convert.rs:168-379`) | B: the full set as bought, with uses; `RecCarry::bought` holds only four sums per team |
| `inducement_set.prayers` | Srv, H (`card_part`) | missing | B |
| `inducement_set.star_player_position_ids` | Srv, H | missing (the hire state of the table says which star joined) | B, or C from the table's hire state |
| `cards_available`, `cards_active`, `cards_deactivated` | H | missing | C: empty under BB2025 (unverified) |

#### 1.4.5 `FieldModel` (`ffb-model/src/model/field_model.rs:17-111`)

| field | who | fast core | class |
|---|---|---|---|
| `weather`, ball fields, bomb fields, `out_of_bounds` | all, H | `Scalars` | held |
| `player_coordinates`, `player_states`, `coordinate_arrival`, `arrival_counter` | all, H | `Board` | held |
| `move_squares` | Srv, Ag, H | `MoveSquares`, or the Furious Outburst form (`convert.rs:1134`, expand `:1179`) | held |
| `trap_doors` | Srv, H | `Scalars::trap_doors` (the two squares or none) | held |
| `target_selection_state` | Srv, Ag | `Position::target` | held |
| `chomped` | Srv, H | `Board::chomps` as a set | held as a set; order B (`RecCarry::chomps`) |
| `pushback_squares` | Srv, Ag (`decider_ref.rs:57`), H | the waiting Pushback step's chain (`runner.rs` `pushback_held`) | C from the step |
| `multi_block_targets` | H | not converted | unverified: C from the multiple block step, or a gap |
| `multi_block_target_coordinates`, `blocked_for_trickster_coordinates` | H | refused at entry (`convert.rs:563`); only the GUI server fills them | S written, rules read: open decision 6 |
| `dice_decorations` | Srv, H | missing | C from the waiting step (unverified derivation) |
| `track_numbers` | Srv, H | missing | C from the move path `Ctx::path`, or B (unverified) |
| `range_ruler` | Srv | missing | C from the pass step (unverified) |
| `bloodspots` | Srv | missing | B (one per injury) |
| `prayer_enhancements` | Srv | missing | B (unverified what BB2025 puts there) |
| `card_effects`, `player_cards` | H | missing | C: empty under BB2025 (unverified) |
| `player_markers`, `field_markers` | Srv | missing | S (`server_command_handler_set_marker.rs`, automated markings) |
| `carried_player` | H | refused at entry (`convert.rs:558`) | out of scope |

#### 1.4.6 `ActingPlayer` (`ffb-model/src/model/acting_player.rs:8-135`)

Held field for field (`Acting`, `state.rs:377-390`; `convert.rs:381-432`), with two limits:
`initial_adjacent_partner_ids` is refused at entry, and `skills_granted_by` is held only in its
Wisdom of the White Dwarf form. The view writes `skills_granted_by` back as
`{WisdomOfTheWhiteDwarf: [acting, target]}`.

#### 1.4.7 `GameResult` (`ffb-model/src/model/game_result.rs`)

| field | who | fast core | class |
|---|---|---|---|
| `TeamResult::score`, `penalty_score` | all, H | `Scalars` | held |
| `fan_factor` | Srv, H | `Scalars::fan_factor` | held |
| `petty_cash_from_tv_diff` | Srv, H | `Pregame` | held |
| `raised_dead` | Srv, H | a bool per team (`Scalars::raised`) | held as a bool; the count is B |
| `stalled` | Srv, H | missing | B (`HostCarry::stalled`) |
| `conceded` | Srv, H | refused at the end (`end_unheld`) | B once a concession is played |
| `winnings`, `fan_factor_modifier`, `dedicated_fans_modifier`, `fame`, `spectators`, `team_value`, `petty_cash_transferred`, `petty_cash_used`, `spiralling_expenses`, `badly_hurt_suffered`, `serious_injury_suffered`, `rip_suffered`, `treasury_spent_on_inducements` | Srv, H | missing | B |
| `PlayerResult::has_used_secret_weapon` | Ag, H | `Scalars::secret_weapon_used` | held |
| `PlayerResult` counters (`touchdowns`, `completions`, `casualties`, `interceptions`, `deflections`, `landings`, `blocks`, `fouls`, `rushing`, `passing`, `player_awards`, the `*_with_additional_spp`, `spp_gained`, `current_spps`, `turns_played`, `mvp`), `serious_injury`, `serious_injury_decay`, `send_to_box_*`, `defecting`, `gained_hatred` | Srv, H, Par | missing (`gained_hatred` is in the overlay, `ov::HATRED`) | B |

The engine writes these counters at many sites. A rough count over `crates/ffb-engine/src`, all
editions, tests included: about 100 `PlayerResult` writes and about 160 `TeamResult` writes
(`conceded` alone is 67). The bb2025 subset was not counted.

#### 1.4.8 `GameOptions`

All consumers read options by name (`get_int_option`, `is_option_enabled`). `Scalars::options` is a
lossy bit set of 30-odd options. Class A: the full `GameOptions` in `MatchStatic`.

#### 1.4.9 The dialog parameter

- There is no dialog in the fast core. The engine constructs 60 `DialogParameter` kinds across all
  editions (67 variants in `ffb-model/src/dialog/dialog_parameter_factory.rs`), at 184
  `show_dialog` call sites in 118 step files. The bb2025-live subset was not counted.
- C: at a decision whose waiting step shows a dialog, the parameter is built from the step's entry
  (its payload words), the position and A. `legal_dialog.rs` already maps the engine's dialog to
  fast action kinds; the new code is the other direction.
- B: the engine keeps a dialog until another replaces it or a step hides it. So at a decision it
  can still hold one an earlier wait showed (`view.rs:59-61`). The server also re-sends a dialog
  when `dialog_set_count` moved (`model_change_diff.rs:688-689`). Exact reproduction needs a small
  carry: the key of the last dialog shown and not hidden, and the show counter.

#### 1.4.10 Engine-level values outside `Game`

| value | consumer | fast core | class |
|---|---|---|---|
| `pending_prompt` / `current_prompt()` | Ag, Srv | `legal/prompt.rs` `PromptKind`; F13.1 open | C (F17.3) |
| `current_step_id()` | Ag | `Machine::current()` entry's `StepId` | C |
| `step_stack_digest` | Par | the fast stack names steps by `StepId` | C (F17.3: Java names and labels) |
| `rng_call_count` | Par | `SeededDice::calls` | held |
| report snapshots per step | Srv | missing | B-out: open decision 1 |
| events | Par, Srv tape | missing | F17.1 / F17.3 |

### 1.5 Counts

| class | groups | main work |
|---|---|---|
| held | about 150 fields | the inverse of `convert.rs` |
| A | teams, players, options, names, 7 report needs | `MatchStatic` |
| B | results and SPP (about 45 fields per player and team), inducement set and prayers, prayer sets, blood spots, stale dialog, chomp order | a host carry fed by new records at each write site |
| B-out | report list, sounds, animations, per-step snapshots | F17.1 output, plus sound and animation records |
| C | stats with modifiers, temporaries, used skills, zaps, team membership, pushback squares, dice decorations, track numbers, range ruler, dialog parameter, prompt, step id | rebuild functions |
| S | timers, ids, markers, flags, settings | host store, overlaid |
| unverified | `old_weather`, `blitz_turn_state`, the pass catcher, thrower square and deflection, `quick_snap_bonus`, `multi_block_targets` | a read of the bb2025 steps before W3 |

## 2. Save and resume

### 2.1 Today

`crates/ffb-fast-bridge/src/codec.rs` writes a `Position` and a players' table as versioned
bytes: the magic `FFC`, `FORMAT_VERSION` 1 (`:53-56`), every field by value, refused on another
version (`:27-38`). It is used by the cache only. It holds no machine, no dice, no path, no static
data, no carry, no engine tag.

The engine saves `DriverGameState::to_json_value` (`driver.rs:1340-1356`): the stack JSON, the
current step, the `Game` JSON, and the state JSON (`write_state_json`, `:1566-1626`). It loads with
`from_json` (`:1463-1473`). The server stores that (`game_state.rs`).

### 2.2 What a fast save must hold

F17.6 builds the container. F17.2 must fix the parts it owns: the static part and the carry.

| part | form | owner |
|---|---|---|
| header | magic, container version, engine tag `fast-bb2025`, codec `FORMAT_VERSION`, a stack-layout version (a hash of the step payload constants and `FIELDS`, like `conv_key`) | F17.6 |
| `MatchStatic` | the two teams as `Team::to_json_value_with` writes them, the `GameOptions` JSON, rules, server revision, defect fixes, the slot map. This reuses the Java-faithful JSON that exists; no new format. | F17.2 |
| position and table | `codec.rs` as it is | exists |
| machine | stack entries, the current entry, continuation entries, `Ctx::path` (fixed-size words) | F17.6 |
| dice | seed, calls, collections state (`SeededDice::resume(seed, calls, collections)`, used at `runner.rs:3502`) | F17.6 |
| recorder carry | `RecCarry` (`reports.rs:44-71`) and the new host carry (section 1.5, B) | F17.2 defines, F17.6 writes |
| host-owned | timers, markers, settings, `reports_sent` | F17.7 (server) |
| report list | open decision 8 | |

Rule: every carry type gets a codec with a test that decodes what it wrote, like `codec.rs`, and
its version goes into the header.

### 2.3 The engine's own JSON save (F17.6 option, +2-3 days)

- `Game` JSON: the model view's `to_json_value`, nothing new.
- Step stack JSON: the inverse of `runner::load_payload` (`runner.rs:930`) from each step's
  `FIELDS`. A field in `UNSET` is never set in a fast game (a stack with one set is not entered),
  so it is written as unset.
- State JSON: `gameStatus`, the zapped ids, `swarmingPlayerActual`, `passState`,
  `blitzTurnState`, `prayerState`, `activeEffects`. Four pieces are not held or unverified
  (1.4.1): the pass catcher, thrower square and deflection; `blitzTurnState`; `old_weather`; half
  of the prayer state.
- The engine's JSON has no dice position. A fast resume needs seed, calls and collections state
  in an extra key, and the carries in another. `DriverGameState::from_json` ignores extra keys
  (unverified).
- With it a game can move between engines, and the server stores one format.

## 3. Adapter: how `FastEngine` presents a `Game`

### 3.1 Option 1: build a full `ffb_model::Game` on demand

- `view.rs` (host) takes `Position`, `Players`, the machine, `MatchStatic` and the carry, and
  returns a `Game`. It is `convert::position_of` (`convert.rs:548-1127`) inverted, field by field.
- Cost: unmeasured. For scale, `position_of` costs about 75 µs per decision, the engine about 30 µs
  and the agent about 35 µs (`cache.rs:4-6`). The inverse allocates the same strings and lists, so
  50-150 µs is the guess. Cloning a prebuilt base `Game` (teams from `MatchStatic`) and patching
  the dynamic fields should keep it near the low end.
- Memoized: built at most once per apply (a lazy cell cleared by `apply`), so
  `GameEngine::game() -> &Game` (`game_engine.rs:21`) keeps its signature.
- Server, per command: the final `Game`, plus one per step that reported (open decision 1), then
  the JSON diff it already does. A server game has a few hundred decisions, so 100 µs is nothing.
- Agents, per decision: one `&Game`, the prompt and the step id. 100 µs against 35 µs of agent
  makes an arena run about 3-4 times slower than bare engine play. That is fine for F17.4 and
  F17.5, which check equality, not speed. Search and training never use the view.

### 3.2 Option 2: a view trait

- The agents would read through a trait (`game()`, `coord(id)`, `state(id)`, ...).
- It is cheaper per decision: no allocation.
- But the agents pass `&Game` to engine code (`legal_actions`, `util_inducement_catalog`,
  `find_passing_distance`, mechanics behind `Player::has_skill_property`). The server diffs `Game`
  JSON. The replay tools edit a `Game`. All of that would be rewritten against the trait, inside
  the 1:1 Java port, or copied.

### 3.3 Recommendation: option 1

- It changes no consumer. It reuses `Game::to_json_value`, the model-change diff and `state_hash`
  as they are.
- Its equality is checked directly (section 4).
- Speed matters only in the search, which does not use it. F17.15 (incremental view) remains the
  answer if a profile of the server path ever asks.

### 3.4 Writes into the `Game`

`GameEngine::game()` is read-only. The server also writes (`get_game_mut()`, 85 uses):
- S fields (timers, `testing`, markers, `fumbbl_mode`, sounds): the host keeps them and lays them
  over the built `Game`. No engine round trip.
- Engine state: setup coordinates during TeamSetup (`server_command_handler_factory.rs:1159-1180`),
  the block target selection (`:940`), test commands (`/stat`, `/skill`, add player, `:4256`),
  gameplay settings. Each becomes a fast action, or a re-entry: edit the built `Game`, convert it
  with `position_of`, keep the machine and the dice. Re-entry is what F17.9 needs for the replay
  tools anyway. Open decision 6.

## 4. Comparison

### 4.1 Three levels

| level | what | needs the engine | where |
|---|---|---|---|
| L0 | `position_of(view) == position` (`convert::diff`, `convert.rs:2087`), the fast position against the conversion of its own view, at every decision | no | every fast run, all sets, live or cached |
| L1 | `state_hash(view) == engine state_hash` | the engine's hash | differential runner |
| L2 | the canonical `Game` JSON of the view equals the engine's, section by section | the engine's JSON or its hashes | differential runner, gate sets |

L0 is cheap and catches an inverse that is not an inverse. It cannot catch A, B or C data that
`position_of` does not read (names, results, decorations). L1 and L2 can.

L1 may need no new recording: the runner's `Still` key is `(state_hash, step_stack_digest,
prompt)` (`view.rs:261-263`) and a recording keeps it (`StateRec::still`, `cache.rs:154`). Whether
it is recorded at every decision or only where the runner asked was not checked.

### 4.2 Canonical form of the JSON

- The input is `Game::to_json_value` (`game.rs:801-846`), plus, for the JSON save later, the state
  JSON.
- Arrays made from hash maps are sorted before comparing: `moveSquareArray`, `playerDataArray`,
  `playerResults`, `chomped` (by chomper; the chompee order is kept, it is state), and
  `pushbackSquareArray` (unverified whether it is insertion-ordered).
- Sections: game scalars, `teamHome`, `teamAway`, `turnDataHome`, `turnDataAway`, field model
  (players, markers, the rest), `actingPlayer`, `gameResult` home and away, `gameOptions`,
  `dialogParameter`. A mismatch names its section.

### 4.3 Masks

In the differential runner neither side has a server. So the S fields are defaults on both sides
and need no mask there; they need one only in shadow mode (F17.12).

| masked | why | until |
|---|---|---|
| `gameId`, dates, `turnTime`, `gameTime`, `testing`, `timeoutPossible`, markers | S; equal by default in the runner | always in shadow mode only |
| `dialogParameter` at a decision whose waiting step shows no dialog | the stale dialog (1.4.9) | the dialog carry exists |
| `diceDecorationArray`, `trackNumberArray`, `rangeRuler`, `bloodspotArray` | C/B not yet built | W4 and W2 done |
| the B result fields | not yet carried | W2 done |

- A masked section is counted, the way `MODEL_VIEW_NEEDS` is counted today
  (`REPORTMODELVIEW`): equal but for a listed mask. Anything else is a fault.
- The mask list lives in one file that the gate checks. The F17.2 gate is met with the temporary
  masks gone (open decision 12).

### 4.4 The cache

- Today a recording keeps, per state, the converted position, the step JSON, the dialog and prompt
  JSON, and per apply the reports (`ViewRec`, `StateRec`, `IntervalRec`, `cache.rs:126-176`). It
  keeps no `Game` JSON.
- Storing the JSON per decision is too big. The m38 table averages about 700 decisions per game
  (5,696,966 decisions in 8,183 games, `CERTIFICATION.md:155`). The star set alone is 6,560 games,
  so about 4.6 M decisions. At an unmeasured guess of 30-60 KB per `Game` JSON, that is 140-280 GB.
  For scale, `D:/ffb_fast/cache_m38_cert` is 3.1 GB on disk today.
- **Proposal: per decision, one 64-bit hash per section** of the canonical JSON, plus the engine's
  `state_hash`: about 13 × 8 bytes, about 100 bytes, before xor with the previous decision (most
  sections do not change from one decision to the next, as with the positions today). That is
  about 0.5 GB for the star set before the xor. Plus the whole canonical JSON at the first decision
  of each game, so static sections can be diffed field by field.
- On a section mismatch the game is replayed live to that decision and the field-level difference
  is printed. This is the existing rule: "a replay that ends with a difference is played live once
  more" (`cache.rs:34`).

The key: the hashes are the slow engine's side.
- `Game::to_json_value` is in `ffb-model`, already in the slow key (`build.rs:41-48`).
- The canonicalizer and the mask list must also be slow-side: a new file in `SLOW_FILES`
  (`build.rs:68`), or guarded by a version like `harness.rs` (`build.rs:62-70`). Then a fast-core
  change never touches them, as the 12-24 rule asks.
- Two ways to store them:
  1. **In the recording.** `MAGIC` goes to `FFBDIFF5` (`cache.rs:204`), so `cache_key` changes
     (`cache.rs:78`) and every set is recorded again.
  2. **A side file** beside each recording, under the recording's identity plus its own model key
     (ffb-model plus the canonicalizer). A missing side file is filled by replaying the recorded
     actions on the engine with no agent, as `Recorder::rerun` does for a conversion change
     (`cache.rs:27-30`). Existing recordings stay valid, and fast-only runs are untouched.
- Recommended: 2.
- Sets to fill once: mirror25, cross25, star25 (the F17.2 gate in `F17_SCOPE.md`), and the m38 cert
  sets only if the gate is widened (open decision 3).
- Machine time: engine replay plus JSON serialization, guessed at 0.1-0.3 ms per decision, so about
  8-25 CPU minutes for the star set, spread over the cores. Unmeasured.

## 5. GUI-only commands: work list

Source: `docs/fast/GUI_ONLY_COMMANDS.md`. No act code for rows 1-9 exists today (`rules.rs` has
only `USE_PRO_BLOCK` :170 and `RE_ROLL_MODIFIER_CHOICE` :276 of the relevant ones, and the latter
only for Jump). These rows belong to F17.3 / F17.7, but they block the GUI check (F17.10).
"Settled" means no fast-core work.

Settled 01-01 against the Java client source. The evidence for each row (client class and lines,
conditions) is in the settlement table of `GUI_ONLY_COMMANDS.md`. Rows 4a, 4b and 7 are real for
the 1121 client, whose flow the fast follows. The 3.2.0 client has no modifier-choice command and
sends the bare Pro re-roll. Rows are in roster-frequency order, most common first (bb2025 rosters
in `data/rosters/bb2025`, stars in `data/star_players/bb2025.json`). "Developed" means a player who
took the skill as an advance.

| order | # | command | state | triggered by | work | days |
|---|---|---|---|---|---|---|
| 1 | 11a | FORGO declaration | real: accepted, not listed; `SelectLogicModule` :365-368 (option `enableStallingCheck`, default on) | every roster | list it, trial | 0.25-0.5 |
| 2 | 11b | STAND_UP declaration | real: accepted, not listed; `SelectLogicModule` :359-361 (any prone player) | every roster | list it, check it plays as the engine does | 0.25-0.5 |
| 3 | 11c | REMOVE_CONFUSION ("Recover") | real: accepted, not listed; `SelectLogicModule` :350-353 | Bone Head / Really Stupid on 15 rosters; Hypnotic Gaze and Eye Gouge victims | list it, trial | 0.25-0.5 |
| 4 | 2a | Block kinds at a blitz (`BlockKind`: Stab, Chainsaw, Projectile Vomit, Breathe Fire, Chomp) | real: plain block only; `BlockLogicExtension` :179-199, :86-114 | 11 rosters (PV trolls, Stab, Breathe Fire, Chainsaw) and 10 stars | act code with kind flags, `init_moving` and `init_blocking` publish, lister | 2-3 |
| 5 | 11d | STAND_UP_BLITZ declaration | real: accepted, not listed; `SelectLogicModule` :354-358 | Unchannelled Fury, Animal Savagery, Bloodlust: 8 rosters, 4 stars | list it, trial | 0.25-0.5 |
| 6 | 9 | `ChangePlayerAction` (BLITZ to BLITZ_MOVE after a failed Take Root, Blood Lust to MOVE, Hail Mary bomb back) | real: no act code; bb2025 `BlockLogicModule` :38-41, :116-117, `BlitzLogicModule` :109-112 | Take Root treemen (4 rosters), vampire | act code, five step arms | 2-3 |
| 7 | 4a | Re-roll modifier choice at a dodge | real (1121): Unported in `move_dodge.rs`; 1121 `DialogReRollModifierChoiceHandler` :58-60 | Break Tackle (dwarf, orc; Grombrindal, H'thark; developed), Griff Oberwald, Jordell Freshbreeze | the combined re-roll and modifier dialog, its command, the three used flags | 3-5 |
| 8 | 7 | Named Pro re-roll for a block die | real (1121): `USE_PRO_BLOCK` carries no source; 1121 `DialogBlockRollPropertiesHandler` :102-105 always sends one | imperial nobility, Helmut Wulf; developed (Pro is General) | source on the act code, lister | 1-2 |
| 9 | 1 | Chainsaw foul (`FoulWithChainsaw`) | real: no act code; bb2025 `FoulLogicModule` :65-66, :127-128, :194-201 | goblin; Helmut Wulf, Max Spleenripper, Nobbla Blackwart | act code, `init_moving` / `init_fouling` arms, USING_CHAINSAW publish, lister | 1-2 |
| 10 | 5 | Ball and Chain re-roll setting on a move | real, narrow: the GUI default plays as UNSET (checked, `StepMoveBallAndChain` :196-214); NEVER / TEAM_MATE / NO_OPPONENT are one click away in the menu and the dialog | Fungus the Loon (Whirling Dervish); goblin Fanatic and Kreek only under the non-default `allowBallAndChainReRoll` | carry the four-valued setting on MOVE, the three skip branches | 0.5-1 |
| 11 | 4b | The modifier choice at PickUp, Intercept, CatchScatterThrowIn, RightStuff, JumpUp | real (1121): refused at entry (`entry::class_c`) | Griff Oberwald (Consummate Professional) only | five steps' arms | 2-4 |
| 12 | 6 | Blast It! "never use" | real: no command; `DialogSkillUse.create` :32-35, `DialogSkillUseHandler` :66-72 | Barik Farblast only | a never-use answer in `pass_steps.rs`, `using_blast_it` tri-state | 0.5-1 |
| 13 | 10 | End Turn at the Black Ink / Zoat gaze choice | real: the client sends it (non-modal dialog, timer not stopped, MOVE/BLITZ/FOUL/BLOCK `endTurn`); `accepted_unlisted.tsv` :11-12 corrected to `client_sends_to_list` (open hole) | Kiroth Krakeneye, Zolcath the Zoat | list END_TURN at both waits; drop the CLIENT_ACTING_PLAYER(null) sent just before it, as Java does | 0.5-1 |
| 14 | 11e | KICK_EM_BLITZ declaration | real: accepted, not listed; `SelectLogicModule` :338-340 | Nobbla Blackwart only | list it, trial | 0.25-0.5 |
| 15 | 3 | Hail Mary bomb declaration | real, developed teams only: `Flow::Unported` in `end_selecting.rs`; bb2025 `BombLogicModule` :57-62, :108-116 | no position or star; a goblin Bomma or snotling Fungus Flinga who took Hail Mary Pass | declaration, the pass-step arm | 1-2 |
| - | 2b | SELECT_BLOCK_KIND after Ball and Chain | settled: no bb2025 situation (option off by default, and no B&C player can have a block alternative, `StepEndMoving` :233-247) | nobody | none | 0 |
| - | 8 | Indomitable at a multiple block (StepDoubleStrength) | settled: no bb2025 situation (only Karla von Kill has Indomitable, she cannot multiple-block, and stars take no advances) | nobody | none | 0 |
| - | 12 | Folded encodings: DeclarePlayer, ThrowTeamMateCommand, ThrowKegAt / Declare, UseTeamMatesWisdom, Pushback | settled (a folded fast code exists) | | the adapter's action map (F17.3) | 0 |
| - | 13 | `client_never_sends` rows agreed: InitFeeding MOVE, Followup PUSH_TO, RightStuff USE_SKILL, RaidingParty END_TURN, dump-off by the active team | settled | | none | 0 |
| | | **total** | | | | **14.75-26.5** |

## 6. Sizes, order, open decisions

### 6.1 Work items

| # | item | depends on | days |
|---|---|---|---|
| W0 | Read the bb2025 steps for the unverified fields of 1.5, and decide held / B / C for each | none | 0.5-1 |
| W1 | `MatchStatic` in `ffb-fast-host`: teams, candidates' `Player`s, options, rules, revision, slot map. Built from an engine `Game` at entry (bridge) and from caller-given `Team`s (server join, harness `make_team`). Serves the 7 report needs (1.2). Built 01-01 in `crates/ffb-fast-bridge/src/host/match_static.rs` (not a crate yet: W7); not wired into `reports.rs` or the runner | none | 1-1.5 |
| W2 | Host carry (B): player and team results and SPP, inducement set with uses, prayers and prayer sets, raised count, blood spots, dialog key and counter; sound and animation records (B-out). New `Rep` records at each engine write site not yet recorded; codec with a self-check. | F17.1 sink | 3-5 |
| W3 | `view.rs`: the inverse of `position_of` for every held field, players from A + table + temporaries + used + zaps, team membership, move squares expanded, chomp order from the carry, memoized per apply. L0 check in every fast run. | W1, W0 | 3-4 |
| W4 | C from the machine: dialog parameter per waiting step kind, pushback squares, dice decorations, track numbers, range ruler, current step id | W3 | 2-4 |
| W5 | Canonical JSON, section hashes, mask list (slow-side file), cache side file and its fill pass, L1 and L2 in `fast-bench --diff` | W3 | 2-3 |
| W6 | Gate: L0, L1, L2 with no temporary mask on mirror25, cross25, star25; fix what it finds | W2, W4, W5 | 1-2 (plus machine time) |
| W7 | Key narrowing (at the planned key move with the ffb-fast-host split): the slow key hashes the engine crates' resolved dependency closure (their sources and the lock entries they depend on), not the whole workspace manifest and Cargo.lock, so a new workspace member or an unrelated lock entry cannot move it. Until then the host code lives in `crates/ffb-fast-bridge/src/host/` (outside `SLOW_FILES` and the conversion closure) | none | not sized |
| | **total** | | **12.5-20.5** |

This is above the scope's 8-12 days. The difference is W2: the scope counted the game log but not
the results, SPP and inducement set that `state_hash` already compares.

Order: W0 and W1 first (in parallel), then W3, then W5 (so every later item is measured), then W4
and W2 (either order; W2 touches the other lane's step code, like F17.1 did), then W6. The
save-format pieces of section 2.2 that F17.2 owns (the `MatchStatic` and carry codecs) are inside
W1 and W2.

### 6.2 Decisions taken (01-01, the coordinator)

The twelve questions below were answered. What follows is what F17.2 builds; the questions stay
under it as the record of what was asked.

1. **Model snapshots at each report-adding step end.** The server does observe the model in the
   middle of a command: `server_game_sync.rs:739-754` syncs each copy of
   `DriverGameState::take_report_snapshots` (taken after every step that added reports,
   `driver.rs:1147-1160`, started at `game_state.rs:197` and
   `server_command_handler_factory.rs:1002`), then the game as the command left it (Java
   `GameState.startNextStep` syncs after every step). So the recorder keeps, behind `RECORDS`, the
   model-relevant state at the end of each step that added reports. It adds nothing on the path
   without records. The comparison holds the fast snapshot list against the engine's, snapshot by
   snapshot, as well as the model at the decision.
2. **Side file** for the model hashes, with its own model key. No `MAGIC` bump.
3. **Gate on every cert set**, not only mirror25, cross25 and star25. Replaying from the cache
   keeps that cheap.
4. **The host loads full teams as the existing engine and server do** (roster and team files).
   `TeamSpec` stays as it is, for search.
5. **New `Rep` records at the write sites**, behind `RECORDS`, for the host carry (results, SPP,
   inducements). They are not derived from the reports.
6. **Dedicated fast actions for whatever is engine state.** Setup coordinates and the block target
   should already be actions: W0 checks it. Test commands are not supported on the fast engine.
   They route to the classic engine, and that is a stated limit.
7. **Carry the stale dialog.**
8. **A save holds what the existing engine's save holds**, reports included.
9. **Engine-JSON save later.**
10. **Unheld engine state** is settled before m39 by the survey in `docs/fast/F17_UNHELD_STATE.md`.
    For each field: either it is read across a decision (then the fast core holds an equivalent,
    which joins the comparison, or it is a state defect, which gets a scene and a fix), or it is
    report/model-only, shown with evidence.
11. **Every command a bb2025 client can send is ported before the server default can flip.** First
    settle the 11 unsettled rows by reading the client source (cheap). Then order the ports by how
    common the roster is. This is a lane of its own, started after W0-W2.
12. **No masks at the gate.**

W0 also measures the three guesses (the size of one `Game` JSON, the cost of building a `Game`,
the fill time of the side file) before the build-a-`Game`-per-apply design is committed. If the
build cost is near the existing engine's ~99 us per decision, the incremental alternative comes
back for a decision.

### 6.2b The questions as asked

1. **Per-step model syncs.** The classic server sends one model sync per step that reported
   (`report_snapshots`, `driver.rs:1091`), so the client renders each report against the game as
   it was then. The fast core runs to the decision in one call. Choose: (a) a step-boundary hook in
   the machine that yields to the host when the dice record (free when they do not); (b) one sync
   per command on the fast engine, accepting GUI differences; (c) put in each record the context
   the client message reads.
2. **Cache storage of the model hashes:** a side file (recommended, no re-recording), or in the
   recording with `MAGIC` `FFBDIFF5` (every set recorded again).
3. **Gate sets:** mirror25, cross25 and star25 only, or also the m38 cert sets (more fill time).
4. **Where teams come from on the fast path.** `TeamSpec` lacks names, coach, race and player
   names. Does `ffb-fast-start` gain a `Team` builder, or does every caller hand in `ffb_model`
   `Team`s (server join, harness `make_team`)?
5. **Host carry source:** new `Rep` records at every result write site (exact, touches the step
   code of the other lane), or derive what can be derived from the report stream (less code, risk
   of gaps).
6. **Server writes to engine state** (setup placement, block target selection, test commands,
   gameplay settings): a re-entry through `position_of`, or dedicated fast actions.
7. **Stale dialog parameter:** reproduce it with a carry (exact), or mask it where the waiting step
   shows no dialog.
8. **Report list in a save:** persist the engine report JSON list, or only `reports_sent` (the
   client does not need old reports again; the bench needs the list in process only).
9. **Engine JSON save:** now as part of F17.6 (+2-3 days), or later.
10. **Unheld engine state:** `old_weather` / `skip_restore_weather`, `blitz_turn_state`, the pass
    catcher, thrower square and deflection, `quick_snap_bonus`, the five prayer sets,
    `multi_block_targets`, the dodge-block setting (refused today). Some may be gaps in the
    canonical form, not only in the view. W0 answers which; the decision is whether closing a gap
    is F17.2's work or a fast-core item.
11. **GUI-only commands:** port all of section 5 (14.75-26.5 days, settled 01-01) before the GUI check F17.10, or
    refuse some with a client message and a documented limit.
12. **Masks at the gate:** must F17.2 close with no temporary mask, or may decorations (dice,
    track numbers, range ruler, blood spots) stay masked for GUI-only use until F17.7?

### 6.3 Not determined by this survey

- The size of one `Game` JSON, the cost of building a `Game`, and the fill time of the side file.
  All are guesses; W3 and W5 measure them first.
- The set sizes of mirror25 and cross25: not found in the docs read.
- Whether `Still` (and so the engine's `state_hash`) is recorded at every decision.
- The bb2025-live subset of dialog kinds and of result write sites.
- The fields marked "unverified" in section 1.4.

## 7. W0 measurements (sizes and snapshots, 01-01)

Probe: `fast-bench --model-probe` (`crates/ffb-fast-bridge/src/host/model_probe.rs`, plan
`F17_2_W0_PLAN.md`). It plays the existing engine's games live (no cache, one thread per run)
and measures the engine's own `Game` at every decision. It is its own mode, in neither cache key
(the keys test prints the same two hashes as at `777c0f2fb`). Release build, branch
`fast-core-model`. Logs: `D:/ffb_fast/f17_2_w0/`.

Commands (two runs side by side, one thread each, while a certification run used 4 threads):

```
fast-bench --model-probe --matchup lineman,lineman --seeds 1-20 --agent both --out D:/ffb_fast/f17_2_w0/sizes_lineman_1-20.txt
fast-bench --model-probe --matchup human+star.morg_n_thorg,orc+star.varag_ghoul_chewer --seeds 1-20 --agent both --out D:/ffb_fast/f17_2_w0/sizes_star_morg_varag_1-20.txt
```

Sets: SPEED.md's lineman mirror (seeds 1-20) and star (Morg v Varag, seeds 1-20), both agents:
40 games each, 29,490 and 30,888 decisions. k1_scope was not run (a matchups file; the probe takes
one `--matchup`).

### 7.1 Size of one `Game` JSON (bytes, `serde_json::to_vec(&game.to_json_value())`)

| measure | lineman: min / median / p99 / max | star: min / median / p99 / max |
|---|---|---|
| whole `Game` JSON | 29,441 / 29,921 / 30,426 / 30,811 | 44,122 / 44,585 / 45,085 / 45,645 |
| `gameResult` | 11,487 / 11,506 / 11,574 / 11,607 | 13,918 / 13,935 / 14,009 / 14,035 |
| `teamHome` | 6,037 (constant) | 12,088 / 12,088 / 12,245 / 12,245 |
| `teamAway` | 6,037 / 6,037 / 6,037 / 6,194 | 11,765 / 11,765 / 11,848 / 11,922 |
| `fieldModel` | 2,397 / 2,837 / 3,256 / 3,428 | 2,866 / 3,283 / 3,684 / 3,900 |
| `gameOptions` | 1,302 (constant) | 1,302 (constant) |
| `turnDataHome`, `turnDataAway` | 552-603 each | 552-603 each |
| scalars (every other key) | 505 / 514 / 525 / 536 | 505 / 514 / 525 / 535 |
| `actingPlayer` | 445 / 450 / 456 / 459 | 445 / 450 / 464 / 477 |
| `dialogParameter` (8.5 % / 10 % of decisions) | 24 / 151 / 251 / 265 | 24 / 154 / 271 / 415 |
| report list (not in the `Game` JSON, `ReportList::to_json_value`) | 303 / 19,717 / 44,893 / 52,568 | 374 / 23,226 / 53,152 / 61,009 |
| one snapshot's whole `Game` JSON | 29,440 / 30,035 / 30,464 / 30,791 | 44,120 / 44,690 / 45,134 / 45,642 |
| bytes per decision with its snapshots (mean) | 59,698 | 89,315 |

Findings:
- **The report list is not part of `Game::to_json_value`** (`game.rs:801-846` has no report
  key). So it does not dominate the `Game` JSON; the plan's question "does the report list
  dominate" has the answer no. The engine's list grows over the whole game (about 20 KB at the
  median decision, 50-60 KB at the end); F17.1 compares reports already.
- The largest section is `gameResult` (38 % lineman, 31 % star): the per-player results with
  every counter. The two teams together are 40 % lineman, 54 % star; they are nearly constant
  (they change when a player joins or is zapped), so a hash per section that is xored with the
  previous decision's leaves them zero most of the time, as section 4.4 assumed.
- Full JSON per decision is 30-45 KB, inside the section 4.4 guess of 30-60 KB. At 4.6 M
  decisions for the star set that is about 140-210 GB without snapshots, about twice with them:
  storing full JSON is out; hashes per section (about 100 B per decision) stay the plan.

### 7.2 Snapshots per apply (decision 1)

`begin_report_snapshots` before each apply, `take_report_snapshots` after it (the copies the
server syncs: a step that added reports, or left a sound or an animation).

| snapshots per apply | lineman applies (share) | star applies (share) |
|---|---|---|
| 0 | 9,888 (33.5 %) | 10,265 (33.2 %) |
| 1 | 15,886 (53.9 %) | 16,412 (53.1 %) |
| 2 | 1,521 (5.2 %) | 1,951 (6.3 %) |
| 3 | 486 (1.6 %) | 520 (1.7 %) |
| 4 | 501 (1.7 %) | 563 (1.8 %) |
| 5 | 378 (1.3 %) | 484 (1.6 %) |
| 6 | 765 (2.6 %) | 495 (1.6 %) |
| 7 | 61 | 121 |
| 8 | 4 | 72 |
| 9 | 0 | 5 |
| **mean** | **0.995** | **1.003** |

So the GUI path builds about two `Game`s per apply (the decision's and one snapshot), and the
side file holds about twice the hashes per decision if it keeps the snapshots. Two thirds of
applies have at most one snapshot; the long tail (6-9) is the turn ends and kick-offs.

### 7.3 Build-cost bracket and side-file fill: waiting for a quiet machine

The probe's `--timing` measures, at every decision: `Game::clone`, `Game::from_java_json` of
`to_json_value`, `to_json_value` alone, the part clones (both teams, the field model, both turn
data, the game result), `SlotMap::of`, `convert::position_of`, the engine's `state_hash`, the
section hashes; then it replays each game's actions with no agent, applying only
(`replay_apply`) and applying plus the section hashes (`replay_apply+hashes`), which is the fill
per decision. A one-game smoke run proved the code (`timing_SMOKE_not_a_measurement.txt`; loaded
machine, not a measurement, no number from it is a result). The real fill reads the cache's
recordings (`Recorder::rerun`): TODO for W5, the probe replays its own games.

To run on a quiet machine (W0 plan ground rules: one thread, the `fast` profile, 5 interleaved
rounds, medians):

```
env RUSTFLAGS=-Awarnings cargo build --profile fast -p ffb-fast-bridge --bin fast-bench --target-dir D:/ffb_fast/target_model
for r in 1 2 3 4 5; do
  for m in lineman,lineman nurgle_sk,nurgle_sk human+star.morg_n_thorg,orc+star.varag_ghoul_chewer; do
    D:/ffb_fast/target_model/fast/fast-bench.exe --model-probe --timing --matchup $m --seeds 1-20 --agent both \
      --out D:/ffb_fast/f17_2_w0/timing_${m%%,*}_r$r.txt
  done
done
```

(`nurgle_sk` stands in for k1_scope as in SPEED.md's `--speed` rows.) The go / no-go of the
W0 plan item 2 is read from the `TIMING_NS` medians of the five rounds.

## 8. W2: the result and inducement write sites (01-01)

The bb2025 engine's writes to `PlayerResult`, `TeamResult` and the turn `InducementSet`, on steps
the bb2025 dispatch reaches (grep over `crates/ffb-engine/src` outside `bb2016/`, `bb2020/`,
`agent/` and test modules; `pr.` is the player result, `tr.` the team result, `set` the inducement
set). **Fast** is the fast step or helper that runs the same code. **Record**: the W2 record
(`Rep::Res`, decision 5: a record at the write site, not derived from the reports), "held" when
`Position` holds the value (the view reads it there), or "todo". Sites the fast core refuses are
marked "refused".

### 8.1 Player results

| engine site | writes | fast | record |
|---|---|---|---|
| `action/block/step_block_statistics.rs:86` | `pr.blocks += increment` | `steps/block_statistics.rs` `start` | `Res::Add` BLOCKS |
| `bb2025/move_/step_move.rs:154` | `pr.rushing += dx` (carrier moving with the ball) | `steps/move_.rs` `start` | `Res::Add` RUSHING |
| `util/util_server_game.rs:249-252` `mark_played_and_secret_weapons` | `pr.has_used_secret_weapon`, `pr.turns_played += 1` | `steps/end_turn.rs` `rest` (and `fastpath.rs:1622`, off while recording) | secret weapon held; `Res::Add` TURNS_PLAYED |
| `bb2025/step_end_turn.rs:999` | `pr.touchdowns += 1` | `steps/end_turn.rs` | `Res::Add` TOUCHDOWNS |
| `bb2025/pass/step_end_passing.rs:300-307` | catcher's `catches_with_additional_spp` (`add_catch`, prayer teams) | `steps/end_passing.rs` | `Res::Catch` |
| `bb2025/pass/step_end_passing.rs:337-346` | `pr.completions`, `_with_additional_spp`, `spp_gained`, `passing += dx` | `steps/end_passing.rs` | `Res::Completion` (prayer SPP), `Res::Add` PASSING |
| `bb2025/pass/step_end_passing.rs:429` | `pr.interceptions += 1` | `steps/end_passing.rs` | `Res::Add` INTERCEPTIONS |
| `bb2025/ttm/step_right_stuff.rs:536-561` | `pr.landings`, thrower's `completions`, `spp_gained` | `steps/right_stuff.rs` | `Res::Add` LANDINGS, SPP_GAINED; `Res::Completion` (no prayer SPP) |
| `bb2025/block/step_end_blocking.rs:722`, `bb2025/foul/step_init_fouling.rs:164` | `pr.fouls += 1` | `steps/end_blocking.rs`, `steps/init_fouling.rs` | `Res::Add` FOULS |
| `injury_result.rs:113-230` `apply_to` (every injury result) | `has_used_secret_weapon`; `serious_injury` / `_decay`; `send_to_box_*`; `tr.suffer_injury`; attacker's `casualties`, `_with_additional_spp` | `steps/apothecary.rs` before `injury::apply` | secret weapon held; the rest `Res::Injury` (the applied result, its rolled state, RESULT_CHOICE, the send-to-box turn and half) + `Res::ApothecarySecond`; the bridge adds the context's injury type flags and serious injury (`RecCarry::injury_applied`) |
| `step/util_server_injury.rs:382` `handle_regeneration_with_state` | `pr.serious_injury = None`, decay | `injury.rs` `regenerate` | `Res::Regenerated` |
| `bb2025/shared/step_apothecary.rs` | SI cleared on a healed player | `steps/apothecary.rs` | in `Res::Injury` (a healed result has no SERIOUS INJURY base) |
| `bb2025/mutliblock/step_apothecary_multiple.rs:568-617` (every `apply_to_with_stats`: the pastries' double attacker down, the regenerated results, the final statuses) | all of `apply_to` | `steps/multi_block.rs` `execute` (`record_apply` before each `injury::apply`) | `Res::Injury` with `multi` (stats on: APOTHECARY_MULTIPLE_UPDATES_STATS at the newest revision); the state each result rolled from `Res::Rolled` at the regeneration, the apothecary (RESERVE or STUNNED) and the pastries |
| `bb2025/mutliblock/step_apothecary_multiple.rs:623-657` (double attacker down with two results left after the apply: PRONE, SI reset, the failed regenerations applied again) | `serious_injury`, `_decay` = None, then `apply_to` | cannot run on a step the fast core holds: the entry refuses it (an OUT); argument below (8.1.1) | none (`RESULTSITE apothecaryMultipleEnd` counts the branch's first two conditions) |
| `bb2025/shared/step_apothecary.rs:1015-1026`, `:1096-1106` (a re-rolled or induced Regeneration) | the result's state RESERVE, RESULT_CHOICE, before `apply_to` on the same call | `steps/apothecary.rs` `command`, `igor_answer` | `Res::Rolled` (the casualty rolled: `suffered_injury`, the attacker's casualty) |
| `step/util_server_injury.rs:853-855` `raise_player` | raised player's `send_to_box_*` | `steps/apothecary.rs` (raise) | `Res::SendToBox` (RAISED, RAISED_BY_NURGLE, none for a Thrall) |
| `skill_behaviour/bb2025/sneaky_git_behaviour.rs:121-133` | `send_to_box_*` (ejection) | `steps/eject_player.rs` | `Res::SendToBox` (FOUL_BAN, OFFICIOUS_REF, THREW_TWO_BOMBS) |
| `bb2025/step_end_turn.rs:797-800` `remove_used_secret_weapon` | `send_to_box_*` (secret weapon ban) | `steps/end_turn.rs` | `Res::SendToBox` (SECRET_WEAPON_BAN, by-player cleared) |
| `bb2025/end/step_mvp.rs:226-234` | `pr.mvp`, `player_awards`, `spp_gained` | `steps/end_game.rs` (Mvp) | `Res::Mvp` |
| `bb2025/end/step_player_loss.rs:124` | `pr.defecting` | `steps/end_game.rs` (PlayerLoss) | todo (only on a concession: refused) |
| `bb2025/end/step_init_end_game.rs:92,99` | `clear_spp` of the conceding team | `steps/end_game.rs` | refused (concession) |

`deflections`, `current_spps`, `gained_hatred` (in `PlayerResult`), `fame`, `spectators`,
`petty_cash_transferred`, `spiralling_expenses`: no bb2025 write site (they stay as loaded).

#### 8.1.1 The double-attacker branch of StepApothecaryMultiple (623-657): why it cannot run

All lines are `crates/ffb-engine/src/step/bb2025/mutliblock/step_apothecary_multiple.rs`. The
branch runs when, after the apply, exactly two results are left in `injury_results` for one
defender AND `!self.regeneration_failed_results.is_empty()` (:625-631). The third condition
never holds on a step the engine runs live:

1. `regeneration_failed_results` is written at three places only: :446 (assigned), :452
   (`std::mem::swap` with `injury_results`) and :999 (`init_json_fields`, a step read from a
   JSON). Nothing else pushes to it (:127, :166, :918 are the declaration and constructors).
2. The first call (`regeneration_done` false, :388-390) drains `injury_results` (:402); the
   loop :403-439 puts every result into `regenerated_results`, `results_to_keep` or
   `regeneration_group`, never back into `injury_results`; :446 assigns the list; at :451
   `injury_results` is empty, so :452 swaps: `regeneration_failed_results` is the empty vector
   from then on.
3. A later call does not pass :390; :452 swaps only when `injury_results` is empty, exchanging
   two empty vectors (by 2). So at :631 the list is empty on every call, and :633-657 (and the
   Pump Up the Crowd loop :661-671 over the same list) do nothing.
4. The step writes the list as it holds it (:951-953, an empty array after the first call), so
   only a JSON from elsewhere (a save written by another program, a hand-made scene) can give
   :999 a non-empty list. The fast core's entry refuses exactly that step:
   `runner.rs` `load_apothecary_multiple` accepts `injuryResults` (and `availableKeywordsMap`)
   only (:1641-1643 via `only`, :1597-1607), so a non-empty `injuryResultsRegenerationFailed`
   is the error `ApothecaryMultiple.injuryResultsRegenerationFailed is set`, an OUT (unit test
   `a_multiple_apothecary_holding_failed_regenerations_is_refused`).

The engine's own unit test of the branch (:1673-1690) reaches it only by setting
`regeneration_done` and pushing into `regeneration_failed_results` by hand, the state of 4.
A port was not made: it would be code behind a condition that is false for every step the
fast core can hold. The fast step instead records the branch's first two conditions
(`Res::MultipleEnd`, `RESULTSITE apothecaryMultipleEnd ... pairLeft=`), so a run shows how
often a game came that close; with the state comparison on, any PRONE the engine set there
would also be a state difference.

The constructed scenes: the `multi_full.txt` set (the m37s lane S forced multiple blocks of
the Multiple Block teams with Regeneration players, undead, khemri and nippon, with Bretonnian
Pastries, Getting Even and the Regeneration re-roll dialog; release, `--no-cache
--inducement-cash 2000000`, both agents; `D:/ffb_fast/f17_2_w2/t6_m4/`): 761,413 decisions,
0 state differences, 0 report differences, 0 OUTs, host carry all equal;
`RESULTSITE apothecaryMultipleEnd steps=1962 doubleAttackerDown=139 withRegeneration=48
pairLeft=0`: 139 double attacker downs, 48 of them with a player who can regenerate, and never
two results left unapplied for one player (the branch's first two conditions), let alone the
third. The r13 lines with `--coverage-bias 1` (`t6_r13bias/`, 223,555 decisions) reached 69
StepApothecaryMultiple applies and no double attacker down.

### 8.2 Team results

| engine site | writes | fast | record |
|---|---|---|---|
| `bb2025/step_end_turn.rs:1002-1005`, `mixed/end/step_penalty_shootout.rs:72` | `score`, `penalty_score` | | held |
| `mixed/start/step_spectators.rs:20-23`, `mixed/start/step_petty_cash.rs:26-45` | `fan_factor`, `petty_cash_from_tv_diff` | `steps/spectators.rs`, `steps/petty_cash.rs` | held |
| `mixed/start/step_petty_cash.rs:26-27` | `team_value = max(team_value, tv)` | `steps/petty_cash.rs` | `Res::TeamValue` (the fast start's pregame; checked by `--pregame-reports`) |
| `bb2025/shared/stalling_extension.rs:180-182` | `stalled = true` | `steps/stalling_player.rs` `handle_staller` | `Res::Stalled` (with each `ThrowAtStallingPlayer`); the winnings report reads the host carry's marks, seeded from the engine's at the entry (m39 t_bncrush) |
| `step/driver.rs:2198-2199` | `conceded` | none (a concession is refused at the end) | refused |
| `bb2025/end/step_winnings.rs:51-52` | `winnings` | `steps/end_game.rs` (Winnings) | `Res::Winnings` (score, attendance; the host carry adds the stalled marks) |
| `mixed/end/step_dedicated_fans.rs:84-85` | `dedicated_fans_modifier` (with a winner only) | `steps/end_game.rs` (DedicatedFans) | `Res::DedicatedFans` (the rolls, the winner; the modifiers read the teams' dedicated fans, roster data the host carry takes from the engine's game at the entry) |
| `bb2025/start/step_buy_inducements.rs:679-726` | `treasury_spent_on_inducements`, the underdog's `petty_cash_used` | `steps/buy_inducements.rs` `leave_step` | `Res::Treasury` (`treasury_records`: the underdog's treasury share is its own dialog's, the last shown) |
| `step/util_server_injury.rs:832` `raise_player` | `raised_dead += 1` | `steps/apothecary.rs` (raise; `Scalars::raised` is a bool) | `Res::RaisedDead` |
| `injury.rs:549` (`apply_to_with_stats`) | `badly_hurt_suffered`, `serious_injury_suffered`, `rip_suffered` | `steps/apothecary.rs`, `steps/multi_block.rs` | `Res::Injury` |

### 8.3 Inducement sets and prayers

| engine site | writes | fast | record |
|---|---|---|---|
| `bb2025/start/step_buy_inducements.rs:83-125` `grant_special_rule_inducements`, `replace_bugman_inducement` | adds the special-rule inducements, swaps Bugman's | `steps/buy_inducements.rs` `leave_step` | `Res::Inducement` SET (briberyAndCorruption; bugmansXXXXXX, dwarfenWisdom), REMOVE (josefBugman) (item 2) |
| `bb2025/start/step_buy_inducements.rs:403-439` `apply_purchase`, `:636` `remove_duplicate_player_inducements` | the purchase (type, value, usages), prayers removed, double hires | `steps/buy_inducements.rs` `record_purchase` | SET per type bought but the prayers (a count of 0 too), REDUCE of starPlayers / infamousStaff on both teams per double hire (item 2) |
| `util/util_server_inducement_use.rs:60` `use_inducement_in_set`, `InducementSet::use_one_of` (`step_bribes.rs:318,334`, `step_end_turn.rs:632,708`, `step_wizard.rs:111`, `step_apothecary.rs:1089` and `util_server_injury.rs:308` `use_apo`, `step_apothecary_multiple.rs:1204`, `knockout_reserve_service.rs:121`, `util_server_re_roll.rs:1422` `use_mascot`, `step_dwarfen_wisdom.rs:110`, `step_throw_a_rock.rs:92`, `step_weather_mage.rs:152`) | one use spent (StepEndTurn's secret-weapon bribes: one per player named) | `steps/bribes.rs`, `steps/end_turn.rs`, `steps/wizard.rs`, `steps/apothecary.rs`, `steps/multi_block.rs`, `reroll.rs`, `steps/kickoff.rs`, `steps/throw_a_rock.rs`, `steps/weather_mage.rs` | USE (item 2). `step_apothecary.rs:383` `use_one_for_usage` (USE_IGOR) is a status the fast core never reaches (its Igor answer is `igor_answer`) |
| `bb2025/kickoff/step_apply_kickoff_result.rs:457` `handle_get_the_ref`, `mechanic/bb2025/state_mechanic.rs:199`, `inducements/bb2025/prayers/throw_a_rock_handler.rs:39` | an inducement added or its value changed | `steps/kickoff.rs`, `steps/end_turn.rs` (the second half's start; the first half's finds nothing used), `steps/prayer.rs` | ADD_VALUE (bribes on both teams; throwARock), RESET_USES (teamMascot) (item 2) |
| `bb2025/step_prayer.rs:155` | `add_prayer` (every roll with a handler, 1 to 16; roll 8 is BLESSING_OF_NUFFLE from its revision on) | `steps/prayer.rs` | `Res::Prayer { add: true }` (item 2) |
| `inducements/bb2025/prayers/perfect_passing_handler.rs` (via `mixed/prayers/perfect_passing_handler.rs:6`), `dazzling_catching_handler.rs:25` (`prayer_state` additional SPP team sets) | `add_get_additional_completion_spp` / `_catches_spp` for the praying team; never removed in bb2025 (every bb2025 prayer is `UntilEndOfGame`, `deactivate_prayers_for_duration` is called for the other durations only, and Dazzling Catching's `remove_effect_internal` is empty); the casualty set is bb2020's Necessary Violence only | `steps/prayer.rs` | `Res::PrayerSpp { home, catches }` (item 2) |
| `bb2025/inducements/step_throw_a_rock.rs:93`, `factory/mixed/prayer_handler_factory.rs:181` | `remove_prayer` | `steps/throw_a_rock.rs` (`Res::Prayer { add: false }`, with the rock's use); the factory's is `deactivate_prayers_for_duration`, never a bb2025 prayer's duration (all `UntilEndOfGame`): no site | item 2 |
| `step/game/start/util_inducement_catalog.rs:90` | catalog purchase (agents and the start) | `ffb-fast-start` | todo (the start's path) |

Blood spots (`FieldModel::bloodspots`, item 3):

| engine site | writes | fast | record |
|---|---|---|---|
| `injury.rs:568` `InjuryResult::apply_to_with_stats` | a spot of `suffered_injury` (the state `handle_injury` evaluated: a knock-out or a casualty, before a regeneration, an apothecary or the coach's choice changed it) at `defender_coordinate`, on every apply that updates the stats (the fast revision always does) | the applies of `steps/apothecary.rs` and `steps/multi_block.rs` | none new: the square comes from `Res::InjuryTurn { at }` (the roll's), the state from the pre-regeneration `Rep::Injury` (StepApothecary's and StepApothecaryMultiple's first pass), kept per player until the next one |
| `bb2025/special/step_resolve_bomb.rs:89` | the bomb's square, HIT_BY_BOMB | `steps/bomb_steps.rs` `resolve_bomb` | `Res::BloodSpot { at, state }` |
| `mixed/step_wizard.rs:197` | the spell's target, HIT_BY_FIREBALL or HIT_BY_LIGHTNING | `steps/wizard.rs` | `Res::BloodSpot` |

### 8.4 The host carry and its check (built 01-01)

- `Rep::Res(Res)` (`crates/ffb-fast/src/report.rs`): `Add { slot, stat, n }` (a `PlayerResult`
  counter, `report::stat` codes), `Completion { slot, prayer_spp }`, `Catch { slot }`,
  `Mvp { slot }`, `Injury { injury, rolled, choice, turn, half, multi }`, `Rolled { injury }`,
  `RolledDone`, `ApothecarySecond { slot }`,
  `Regenerated { slot }`, `SendToBox { slot, reason, turn, half, clear_by }` (`box_reason`
  codes), `RaisedDead { home }`; since the team results also `Stalled`, `Winnings`,
  `DedicatedFans`, `Treasury`, `TeamValue`, `InjuryTurn`, and `MultipleEnd` (a reach count
  only, 8.1.1); since item 2 `PrayerSpp { home, catches }`, `Prayer { home, prayer, add }` and
  `Inducement { home, kind, op, n, m }` (`report::ind_op`). Emitted only inside `if D::RECORDS {}`, like the F17.1
  records; the recorder routes them into `RecCarry::host` and never into its records
  (`engine_json` skips them). `report.rs`, `injury.rs` and the step files are outside the
  conversion closure.
- The injury apply (`Res::Injury`): the fast core knows the applied result, the state it rolled
  (before this call's heal or regeneration), RESULT_CHOICE and the turn; the injury type's
  `is_caused_by_opponent` / `is_worth_spps` / send-to-box reason and the serious injury kind
  are not in `Position`, so the recorder takes them from the injury context it already carries
  for the reports (`RecCarry::injuries`: the type code and the casualty dice, or the
  apothecary's second roll when the coach took it) and the engine's injury type of that name
  (`engine_injury_type`; a unit test checks every recorded type resolves).
- The rolled state across calls (`Res::Rolled`): StepApothecaryMultiple holds several results at
  once and changes their state on calls before the one that applies them (the regeneration puts
  a regenerated casualty in the reserves, the apothecary makes a result RESERVE or STUNNED, the
  pastries make a knock-out RESERVE), and StepApothecary's re-rolled and induced Regenerations
  change it before `execute` reads it (found by set `m2` below). The fast core's `Injury` holds
  the state only, so before each change the step records the result as rolled; the recorder
  keeps it (`RecCarry::rolled`, one per defender, attacker, kind and mode, a newer one
  replacing an older) until the `Res::Injury` of the same result takes it as its rolled state.
  The Rec carry is copied across decisions with the rest of `RecCarry`, so a result applied on
  a later decision finds it. StepApothecaryMultiple ends its applies with `Res::RolledDone`,
  which drops the rolled states of the results it did not apply (a double attacker down applies
  one; regenerated results left alone are not applied), so none waits for a later result.
- `RESULTSITE apothecaryMultiple applies=N changed=M` counts the StepApothecaryMultiple
  applies the recorder saw and those whose state the step had changed, so a zero difference on
  a set is seen to have reached the step.
- `HostCarry` (`crates/ffb-fast-bridge/src/host/carry.rs`): per slot the 16 counters, the `mvp`
  bits and the injury fields (`BoxFields`: serious injury, decay, send-to-box reason, turn,
  half, by-player); per team the three suffered counters and `raised_dead`; the prayer state's
  three additional-SPP team sets. Seeded from the engine's game at every entry (`from_game`),
  empty for a game the fast core starts; since item 2 also the inducement sets' prayers and
  inducements. Codec `to_json` / `from_json` (version 5, canonical
  form checked on read) with round-trip tests.
- The check: `fast-bench --diff --reports` compares the carry with the engine's game after
  every recorded apply (live engine only: a cache replay holds no engine game) and writes
  `RESULTS` / `RESULTFIELD` / `RESULTFAIL` / `RESULTDIFF` lines to `reports.txt` and the
  summary; a difference on a field outside 8.5's open list fails the run.

First runs (release, `--no-cache`, one thread; logs `D:/ffb_fast/f17_2_w2/`):

| set | decisions | all equal | differing fields |
|---|---|---|---|
| lineman:lineman, human:orc, seeds 1-4, both agents (`b/`) | 11,881 | 9,931 | `casualties` only (1,950) |
| Morg v Varag stars, necromantic:undead, skaven:dwarf, wood_elf:amazon, seeds 1-3, both (`c/`) | 18,154 | 15,674 | `casualties` only (2,480) |

Every recorded counter agrees at every decision; `casualties` waits for the injury record.

With the injury apply, regeneration, the raise, the ejection and the secret weapon ban
recorded (30 compared fields):

| set | decisions | all equal | RESULTDIFF |
|---|---|---|---|
| lineman:lineman, human:orc, seeds 1-4, both (`d/`) | 11,881 | 11,881 | 0 |
| Morg v Varag stars, necromantic:undead, skaven:dwarf, wood_elf:amazon, seeds 1-3, both (`e/`) | 18,154 | 18,154 | 0 |
| necromantic:human, undead:dwarf, necromantic:orc, undead:necromantic, seeds 4-7, both (`f/`: 30 regeneration rolls, 12 apothecary rolls, 11 secret weapon bans) | 24,133 | 24,133 | 0 |

With StepApothecaryMultiple recorded (`Res::Injury` with `multi`, `Res::Rolled`, `Res::RolledDone`;
sets `D:/ffb_fast/f17_2_w2/multi*.txt`: the m37s lane S multiple block sets with forced
multiple blocks, Bretonnian Pastries, Getting Even and Regeneration re-rolls, release,
`--no-cache --inducement-cash 2000000`, both agents):

| set | decisions | all equal | StepApothecaryMultiple applies (state changed) | RESULTDIFF |
|---|---|---|---|---|
| `multi.txt`: r12 and r13 lines, 10 seeds each (`m1/`) | 119,383 | 119,383 | 64 | 0 |
| `multi_full.txt`: r12, r13 (all seeds), r14's multiple block lines, r15's crowd scenes (`m2/`, before the fix below) | 600,397 | 599,918 | 218 (6) | 479 (`casualties`, `badlyHurtSuffered`: `RESULTFAIL`) |
| the same, scene version fixed, with the fix (`m4/`) | 761,413 | 761,413 | 2,682 (83) | 0 |

`m2` failed on seed 79185 (undead_sk v khemri_sk, regeneration re-roll): a single StepApothecary
whose re-rolled Regeneration saved the player set the result to RESERVE before `execute`, so
`execute` took RESERVE as the rolled state and counted neither the badly hurt nor the
attacker's casualty; the re-rolled and induced Regenerations now record `Res::Rolled` too.

The team results (W2 part 3 item 1): `Res::Stalled`, `Res::Winnings`, `Res::DedicatedFans`,
`Res::Treasury`, `Res::TeamValue`; `HostCarry::team` (winnings, dedicated-fans modifier,
treasury spent, petty cash used, team value), `HostCarry::stalled` (moved from
`RecCarry::stalled`: seeded from the engine's `stalled` marks at the entry, so only what the
engine did before an entry comes from it, the m39 t_bncrush rule), and the roster's dedicated
fans (not compared). Codec version 3. `RESULTSITE team` counts the records applied. The
`--pregame-reports` window now compares the fast start's host carry with the engine's game at
its first decision (StepPettyCash's team values run there). The send-to-box turn and half are
now the injury roll's (`Res::InjuryTurn` after each context's `Rep::InjuryRolls`, the
engine's `evaluate_injury_context`), not the apply's: a wizard's fireball at the kick-off
(seed 40671, applied after the turn changed) showed the difference.

| set (release, `--no-cache --coverage-bias 1 --inducement-cash 2000000`, both agents) | decisions | all equal | RESULTSITE team | team-field differences | RESULTFAIL |
|---|---|---|---|---|---|
| `m37s_r17e_inducement.txt` with `--pregame-reports` (`t4_ind/`) | 137,167 | 101,947 | stalled=2 winnings=200 dedicatedFans=30 treasury=400 teamValue=200 | 0 | none (differences on the open prayer fields only) |
| `docs/fast/matchups/f17_stall.txt` with `--pregame-reports` (`t4_stall/`) | 225,209 | 162,156 | stalled=39 winnings=322 dedicatedFans=36 treasury=644 teamValue=322 | 0 | none (the same) |
| `multi_full.txt` (the `m4` set above, no coverage bias, no pregame window; `t5_m4/`) | 761,413 | 761,413 | stalled=8 winnings=1039 dedicatedFans=174 treasury=2080 teamValue=0 | 0 | none (StepApothecaryMultiple applies 2,682, changed 83, as in `m4`) |

The prayer sets (item 2): bb2025 StepPrayer records `Res::PrayerSpp` for Perfect Passing and
Dazzling Catching; `HostCarry::apply` puts the team into its set. Nothing removes a team (8.3),
so no clearing record exists. `RESULTSITE prayer` counts the two prayers' records, the
completions and catches of a team already in its set (the records that read the sets), and the
casualties of a team in the casualty set (none can happen in bb2025). The seven prayer fields
are closed in this commit (8.5: the list is empty).

| set (release, `--no-cache --pregame-reports --coverage-bias 1 --inducement-cash 2000000`, both agents) | decisions | all equal | RESULTSITE prayer | RESULTFAIL |
|---|---|---|---|---|
| `m37s_r17e_inducement.txt` (`t7_ind/`) | 137,167 | 137,167 | perfectPassing=30 dazzlingCatching=28 completionInSet=18 catchInSet=16 casualtyInSet=0 | none |
| `docs/fast/matchups/f17_stall.txt` (`t7_stall/`) | 225,209 | 225,209 | perfectPassing=46 dazzlingCatching=54 completionInSet=16 catchInSet=3 casualtyInSet=0 | none |
| `D:/ffb_fast/f17_2_w2/prayer_heavy.txt`: the `itpick` lines of `f17/m_cov_rare.txt` (three prayers a team; `t7_prayer/`) | 831,042 | 831,042 | perfectPassing=472 dazzlingCatching=458 completionInSet=142 catchInSet=309 casualtyInSet=0 | none |

The inducement set's prayers (item 2, second commit): `Res::Prayer { home, prayer, add }`
(`prayer` the bb2025 `Prayer::ALL` index) at StepPrayer's `add_prayer` and StepThrowARock's
`remove_prayer`; `HostCarry::prayers` (a bit per prayer and team, seeded from the engine's
inducement sets at the entry, codec version 4) and the compared field `prayers` (38 fields).
`RESULTSITE prayer` gains `prayerAdded` and `prayerRemoved`.

| set (as above) | decisions | all equal | prayerAdded | prayerRemoved | `prayers` differences |
|---|---|---|---|---|---|
| `m37s_r17e_inducement.txt` (`t8_ind/`) | 137,167 | 137,167 | 400 | 30 | 0 |
| `f17_stall.txt` (`t8_stall/`) | 225,209 | 225,209 | 644 | 36 | 0 |
| `prayer_heavy.txt` (`t8_prayer/`) | 831,042 | 831,042 | 7,200 | 448 | 0 |

The inducement sets' inducements (item 2, third commit): `Res::Inducement { home, kind, op, n,
m }` (`kind` a `state::ity` index) with the changes of `report::ind_op`: SET (`add_inducement`
and the purchase's `add`: value `n`, uses `m`), REMOVE, ADD_VALUE (a type the set lacks joins at
value 0 first), USE (`use_one_of` `n` times), RESET_USES (a held type only), REDUCE
(`remove_duplicate_player_inducements`: removed at 0 or below), at the sites of 8.3.
`HostCarry::inducements` (per team, type name to value and uses, seeded from the engine's sets at
the entry, codec version 5) and the compared field `inducements` (39 fields; a difference shows
both sets as `type:value:uses`). `RESULTSITE inducement` counts the records by change. Sets
(release, `--no-cache --coverage-bias 1 --inducement-cash 2000000`, both agents, two threads;
`--pregame-reports` but for `multi_full.txt`; every pregame window equal):

| set | decisions | all equal | set | remove | addValue | use | resetUses | reduce | `inducements` differences |
|---|---|---|---|---|---|---|---|---|---|
| `m37s_r17e_inducement.txt` (`t9_ind/`) | 137,167 | 137,167 | 5,320 | 0 | 54 | 1,902 | 400 | 0 | 0 |
| `f17_stall.txt` (`t9_stall/`) | 225,209 | 225,209 | 8,536 | 0 | 76 | 2,981 | 644 | 0 | 0 |
| `prayer_heavy.txt` (`t9_prayer/`) | 831,042 | 831,042 | 32,400 | 0 | 630 | 11,328 | 2,400 | 0 | 0 |
| `docs/fast/matchups/f17_pg_cov.txt` (double hires, Josef Bugman and Dwarfen Wisdom, the pastries; `t9_pgcov_b/`) | 230,604 | 230,604 | 8,400 | 160 | 58 | 2,776 | 560 | 160 | 0 |
| `multi_full.txt` (the `m4` set: StepApothecaryMultiple's regeneration and pastries uses; no coverage bias; `t9_m4/`) | 761,413 | 761,413 | 1,600 | 0 | 124 | 636 | 2,078 | 0 | 0 |

The blood spots (item 3, first commit): `Res::BloodSpot { at, state }` at the bomb and the spell;
`Res::InjuryTurn` gains the defender's square `at`; the recorder keeps, per result (defender,
attacker, kind and mode: a double attacker down gives one player two results), the state of its
last pre-regeneration injury report (`RecCarry::evaluated`, the engine's `suffered_injury`:
a RIP the apothecary's second roll made a serious injury keeps its RIP spot, a knock-out the
apothecary healed keeps its knock-out spot) and passes it with the square to the apply
(`Applied::evaluated`, `Applied::spot`). It is not dropped at the apply: the stalling rock's
result is applied twice, with one pre-regeneration report, and the engine pushes a spot each
time (seed 40671); keyed by the player alone, the double attacker down of seed 91884 gave the
knock-out the prone state of the other result. The square is the handler's `coordinate`, the
defender's square at the roll for every type but the thrown player in the crowd: `TtmToCrowdHandler`
passes the last square on the pitch while the player still stands where he was thrown from
(seed 91885), so `handle_ttm_crowd` takes it (`report_rolls_at`). `HostCarry::bloodspots` (x, y, state id, in the engine's order; seeded from
the field model at the entry; codec version 6) and the compared field `bloodspots` (40 fields;
a difference shows both lists from the first spot that differs). `RESULTSITE bloodspot` counts
the spots added by source.

| set (release, `--no-cache --inducement-cash 2000000`, both agents, two threads) | decisions | all equal | injury | bomb | spell | `bloodspots` differences |
|---|---|---|---|---|---|---|
| `m37s_r17e_inducement.txt` (`--coverage-bias 1 --pregame-reports`, 200/200 windows; `t10_ind/`) | 137,167 | 137,167 | 1,039 | 251 | 400 | 0 |
| `f17_stall.txt` (the same flags, 322/322 windows; `t10_stall/`) | 225,209 | 225,209 | 1,353 | 188 | 644 | 0 |
| `f17_pg_cov.txt` (the same flags, 280/280 windows; `t10_pgcov/`) | 230,604 | 230,604 | 1,174 | 0 | 560 | 0 |
| `prayer_heavy.txt` (the same flags, 1,200/1,200 windows; `t10_prayer/`) | 831,042 | 831,042 | 4,640 | 1,046 | 2,400 | 0 |
| `multi_full.txt` (the `m4` set: no coverage bias, no pregame window; StepApothecaryMultiple applies 2,682, changed 83; `t10_m4/`) | 761,413 | 761,413 | 4,280 | 150 | 0 | 0 |

### 8.5 Open fields (kept in step with `host::carry::OPEN_FIELDS`)

A difference on a field in this list is counted only (`RESULTFIELD ... open`). A difference
on any other compared field writes a `RESULTFAIL` line, and the `fast-bench` run fails and
exits non-zero, the same as a report difference. The commit that finishes a field takes it
out of both lists.

| open field | waits for |
|---|---|
| (none) | the list is empty since the fourth dialog chunk; every compared field is finished |

Until the fourth chunk the list held the dialog carry's four fields (`dialogId`,
`dialogSetCount`, `waitingForOpponent`, `dialogParameter`), open until every show and hide site
of the engine was recorded, with the engine's direct writes (op WAITING, ops CLEAR /
SET_PARAMETER) and the pregame's shows.

The dialog carry is ported site by site, most frequent first (`RESULTSITE dialog` counts the
records by op). First chunk: the re-roll and modifier-choice offers, the block chain, the pass,
the catch, the pick-up, the apothecary, the bribes, the inducement windows, the coin and receive
choice, the MVP and the end of the game (measured: on the inducement set, 200 games, `dialogId`
went from 15,323 differences to 1,648); then, in the same commit, the kick-off steps, the pass
block window, feeding, blood lust, Juggernaut, Steady Footing, Shadowing, Tentacles, Diving
Tackle, Pick-me-up, the Zoat's gaze, Wisdom of the White Dwarf, the end turn's argue, bribes and
Star of the Show questions, and the modified-injury question (measured in the next chunk).

Second chunk: the skill questions of Saboteur, Dodge at a block (with its hide first), Wrestle,
Swoop and the Blast It! scatter, the prayer step (its hide, the player and Intensive Training
choices, the hide before the second run), the re-roll offers of Getting Even, the keg, the trap
door, Then I Started Blastin', Always Hungry's escape and the swoop distance, the Bullseye and
thrown-player scatter offers, Jump Up's modifier choice, the TTM hide, the Multiple Block
choices (RE_ROLL_BLOCK_FOR_TARGETS for the attacker, OPPONENT_BLOCK_SELECTION for the
defender) and the Dwarfen Wisdom use-inducement dialog. Jump Up writes
`dialog_parameter = None` directly, with no count and the id kept (`step_jump_up.rs` 56 and
119), so the hide that follows does not count; the fast step records it as op CLEAR_PARAMETER.
`INVALID_SOLID_DEFENCE` is not ported: the fast core refuses an invalid Solid Defence move
(`kickoff.rs`), so the dialog cannot be shown. Measured (release, `--no-cache --reports
--pregame-reports --coverage-bias 1 --agent both`): the inducement set (200 games,
`--inducement-cash 2000000`) went from 5 / 13,651 / 0 / 16 differences (id / count / waiting /
parameter) to 0 on all four, and `m37s_r18_wisdom_forced` (120 games) is 0 on all four. The star
set (`m37s_r17e_star`, 6,560 games) still has differences on all four, so the fields stay open.

The same star run found a carry bug in `seriousInjuryDecay` (a finished field; seed 612, random
agent). The stalling rock applies the apothecary's context a second time. The recorder had used the
apothecary's casualty roll only once, at the first apply, and at the second it read the
context's first roll (SERIOUS_INJURY in place of the SERIOUSLY_HURT the coach took). Now the
`InjuryCarry` keeps the serious injury the apothecary's roll gave, and a second apply of the
context reuses it. The star set then had 0 `seriousInjuryDecay` differences, down from 1,123.

Third chunk, from the star set's first differing count per game: the skill questions of Animal
Savagery (the Primal question, the target choice), Trickster (its question, the pick-up choice,
the hides after the answers), Dump-Off (the hide first, the question, the defender action),
Fury of the Blood God, the bomb's explode questions, Indomitable at Dauntless, Black Ink, Baleful
Hex, Raiding Party and Furious Outburst (their player choices), the punt (the crowd question,
the direction and distance re-roll offers, the hide at the end), the Animosity re-roll, Jump's
re-roll or modifier choice, the Strong Passing Game question (both sites), the Dauntless for
targets dialog of the Multiple Block, the interception's modifier choice, and StepApothecaryMultiple
(its hide, the regeneration questions, the apothecaries dialog, the apothecary choice). Three
engine paths show a dialog with no decision: with a skill that ignores the rush modifiers the Go
For It re-roll dialog is shown twice (`step_go_for_it.rs` 362-366), and with Strong Passing Game
so is the pass re-roll dialog (`step_pass.rs` 460-466); a Diving Catch question on a re-run of
the catch step is shown and the step dropped (JD-013), and the next step's hide clears it. The
fast StepEndPassing had no hide; the engine hides first (a Blood Lust change from a Pass jumps
there with its dialog up). The Hail Mary pass hides at the top of its hook (PassBehaviour :80).
Measured (release, `--no-cache --reports --pregame-reports --coverage-bias 1 --agent both`, two
threads): the star set (6,560 games, 4,476,521 results) went from 2,148 / 523,919 / 441 / 1,118
differences (id / count / waiting / parameter) to 0 on all four; its one state difference is seed
1134 (the pick-up's THROWN_PLAYER_ID, fixed on `fast-core-start`). The inducement set stays at 0
on all four. The fields stay open until the other sets are measured and the Getting Even and
Raise Dead questions of StepApothecaryMultiple (SELECT_KEYWORD, SELECT_POSITION) are recorded.

Fourth chunk, which closes the four fields: StepApothecaryMultiple's position question
(SELECT_POSITION, timer stopped, asked first) and keyword question (SELECT_KEYWORD, the timer
stopped when the player is not of the acting team), each answer hiding first and showing the
next question (`checkRaiseDead` → `checkGettingEven`); and Dwarfen Wisdom's player choice
(PLAYER_CHOICE, the timer running) and the hide at the end of `leave`. Measured on the same flags
(two threads; the inducement-cash sets with `--inducement-cash 2000000`): `f17_multi_full` (1,040
games) went from 23 / 3,328 / 23 / 23 differences (id / count / waiting / parameter) to 0 on all
four; `f17_pg_cov` (280 games, the Dwarfen Wisdom of the pastries line) from 560 / 52,409 / 0 /
80 to 0; `f17_stall` (322 games), the prayer-heavy set (1,200 games), the inducement set and
`m37s_r18_wisdom_forced` are 0 on all four; the star set was 0 before this chunk and reaches
none of its sites (no Dwarfen Wisdom roll, no keyword or position question: each would have
differed). The one other difference of `f17_multi_full` (seed 91922, an injury report's
`skipInjuryParts`) is a report difference outside the carry; the cert tree reproduces it and it
is fixed on `fast-core-start`'s side. The
four fields leave `OPEN_FIELDS` in this commit, which is now empty: a difference on any of them
fails the run.

Finished (hard fail): every compared field (the 43 `RESULTFIELD` lines of a run): the four
dialog fields (fourth chunk above), and
the field model's `bloodspots`, the inducement
sets' `inducements` and `prayers` (each finished in the commit that records it) and the 37 of the result: the 16 counters, `mvp`, the six injury fields
(`seriousInjury`, `seriousInjuryDecay`, `sendToBoxReason`, `sendToBoxTurn`, `sendToBoxHalf`,
`sendToBoxByPlayerId`), the three prayer sets, the three suffered counters, `raisedDead`, and
the team results `winnings`, `dedicatedFans` (`dedicated_fans_modifier`),
`treasuryUsedOnInducements` (`treasury_spent_on_inducements`), `pettyCashUsed`, `teamValue`,
`stalling`. The eleven fields StepApothecaryMultiple writes were open from 69a41ac42 until
the commit that records it. The prayer sets and the four counters that read them
(`completionsWithAdditionalSpp`, `catchesWithAdditionalSpp`, `casualtiesWithAdditionalSpp`,
`sppGained`) were listed as finished until the team-results commit: no set before it reached a
prayer (the inducement and stalling sets with `--inducement-cash 2000000` do, and showed them
failing); they were open again from 4573672ad until the prayer records (item 2) closed them.
