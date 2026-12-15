use crate::enums::{PlayerState, TurnMode, PS_RESERVE};
use crate::model::skill_def::SkillId;
use crate::model::field_model::FieldModel;
use crate::model::game::Game;
use crate::model::player::{Player, PlayerId};
use crate::model::property::named_properties::NamedProperties;
use crate::model::team::Team;
use crate::types::FieldCoordinate;
use crate::util::util_cards::UtilCards;

/// 1:1 translation of com.fumbbl.ffb.util.UtilPlayer.
pub struct UtilPlayer;

impl UtilPlayer {
    pub fn new() -> Self { Self }

    /// 1:1 translation of findAdjacentPlayersWithTacklezones.
    pub fn find_adjacent_players_with_tacklezones<'a>(
        game: &'a Game,
        team: &'a Team,
        coord: FieldCoordinate,
        with_start_coord: bool,
    ) -> Vec<&'a PlayerId> {
        let field_model = &game.field_model;
        let mut adjacent = field_model.adjacent_on_pitch(coord);
        if with_start_coord {
            adjacent.push(coord);
        }
        let mut result = Vec::new();
        for adj_coord in adjacent {
            if let Some(id) = field_model.player_at(adj_coord) {
                if team.has_player(id) {
                    if let Some(state) = field_model.player_state(id) {
                        if state.has_tacklezones() {
                            result.push(id);
                        }
                    }
                }
            }
        }
        result
    }

    /// 1:1 translation of findAdjacentPlayers.
    pub fn find_adjacent_players<'a>(
        game: &'a Game,
        team: &'a Team,
        coord: FieldCoordinate,
    ) -> Vec<&'a PlayerId> {
        let field_model = &game.field_model;
        let mut result = Vec::new();
        for adj_coord in field_model.adjacent_on_pitch(coord) {
            if let Some(id) = field_model.player_at(adj_coord) {
                if team.has_player(id) {
                    result.push(id);
                }
            }
        }
        result
    }

    /// 1:1 translation of findAdjacentPlayersToFeedOn.
    /// Returns team-owned thrall players adjacent to `coord`.
    pub fn find_adjacent_players_to_feed_on<'a>(
        game: &'a Game,
        team: &'a Team,
        coord: FieldCoordinate,
    ) -> Vec<&'a PlayerId> {
        let field_model = &game.field_model;
        let mut result = Vec::new();
        for adj_coord in field_model.adjacent_on_pitch(coord) {
            if let Some(id) = field_model.player_at(adj_coord) {
                if !team.has_player(id) { continue; }
                if let Some(player) = game.player(id) {
                    if player.is_thrall {
                        result.push(id);
                    }
                }
            }
        }
        result
    }

    /// 1:1 translation of findAdjacentPronePlayers, in Java's ORDER: `findAdjacentCoordinates(coord,
    /// FIELD, 1, false)` walks rows (y outer, x inner). The harness's MoveDecisionEngine fouls
    /// `proneTargets[0]`, so the compass order of `adjacent_on_pitch` picked another target (replay
    /// 1965895 record 52: FOUL scores 1.098175 Java vs 1.01134).
    pub fn find_adjacent_prone_players<'a>(
        game: &'a Game,
        team: &'a Team,
        coord: FieldCoordinate,
    ) -> Vec<&'a PlayerId> {
        let field_model = &game.field_model;
        let mut result = Vec::new();
        for adj_coord in Self::java_adjacent_coordinates(coord, 1) {
            if let Some(id) = field_model.player_at(adj_coord) {
                if team.has_player(id) {
                    if let Some(state) = field_model.player_state(id) {
                        if state.is_prone() || state.is_stunned() {
                            result.push(id);
                        }
                    }
                }
            }
        }
        result
    }

    /// 1:1 translation of findPlayersWithTackleZones.
    pub fn find_players_with_tackle_zones<'a>(
        game: &'a Game,
        team: &'a Team,
        coord: FieldCoordinate,
        distance: i32,
    ) -> Vec<&'a PlayerId> {
        let field_model = &game.field_model;
        let mut result = Vec::new();
        for adj_coord in Self::find_adjacent_coordinates(field_model, coord, distance) {
            if let Some(id) = field_model.player_at(adj_coord) {
                if team.has_player(id) {
                    if let Some(state) = field_model.player_state(id) {
                        if state.is_standing() && !state.is_distracted() {
                            result.push(id);
                        }
                    }
                }
            }
        }
        result
    }

    /// 1:1 translation of findBlockablePlayers.
    pub fn find_blockable_players<'a>(
        game: &'a Game,
        team: &'a Team,
        coord: FieldCoordinate,
        distance: i32,
    ) -> Vec<&'a PlayerId> {
        let field_model = &game.field_model;
        let mut result = Vec::new();
        for adj_coord in Self::find_adjacent_coordinates(field_model, coord, distance) {
            if let Some(id) = field_model.player_at(adj_coord) {
                if team.has_player(id) {
                    if let Some(state) = field_model.player_state(id) {
                        if state.can_be_blocked() {
                            result.push(id);
                        }
                    }
                }
            }
        }
        result
    }

    /// 1:1 translation of findAdjacentBlockablePlayers.
    pub fn find_adjacent_blockable_players<'a>(
        game: &'a Game,
        team: &'a Team,
        coord: FieldCoordinate,
    ) -> Vec<&'a PlayerId> {
        Self::find_blockable_players(game, team, coord, 1)
    }

    /// 1:1 translation of findBlockablePlayersTwoSquaresAway.
    /// Returns players at Chebyshev distance 2 from coord that can be blocked,
    /// excluding those adjacent (distance 1).
    pub fn find_blockable_players_two_squares_away<'a>(
        game: &'a Game,
        team: &'a Team,
        coord: FieldCoordinate,
    ) -> Vec<&'a PlayerId> {
        let at_two = Self::find_blockable_players(game, team, coord, 2);
        let at_one: std::collections::HashSet<&PlayerId> =
            Self::find_adjacent_blockable_players(game, team, coord).into_iter().collect();
        at_two.into_iter().filter(|id| !at_one.contains(id)).collect()
    }

    /// 1:1 translation of findPlayersOnPitchWithProperty.
    pub fn find_players_on_pitch_with_property<'a>(
        game: &'a Game,
        team: &'a Team,
        property: &str,
    ) -> Vec<&'a Player> {
        let field_model = &game.field_model;
        team.players
            .iter()
            .filter(|p| {
                p.has_skill_property(property)
                    && field_model
                        .player_coordinate(&p.id)
                        .map(|c| c.is_on_pitch())
                        .unwrap_or(false)
            })
            .collect()
    }

    /// 1:1 translation of findOtherTeam.
    pub fn find_other_team<'a>(game: &'a Game, player_id: &str) -> &'a Team {
        if game.team_home.has_player(player_id) {
            &game.team_away
        } else {
            &game.team_home
        }
    }

    /// Upstream `findPickUpPartners(Game, Player)` (0909 UtilPlayer.java:727-738; §U1.5
    /// ILL_CARRY_YOU): the adjacent "carried" partners of an unused "carrier" I'll Carry You.
    pub fn find_pick_up_partners(game: &Game, selected_player_id: &str) -> Vec<PlayerId> {
        let Some(selected) = game.player(selected_player_id) else { return Vec::new() };
        let Some(ill_carry_you) = selected.skill_id_with_property_in(game.rules, NamedProperties::CAN_CARRY_PARTNER) else {
            return Vec::new();
        };
        // IllCarryYou.VARIANT_CARRIER = "carrier" (equalsIgnoreCase)
        let carrier = selected.skill_value_excluding_temporary_ones(ill_carry_you)
            .is_some_and(|v| v.eq_ignore_ascii_case("carrier"));
        if selected.used_skills.contains(&ill_carry_you) || !carrier {
            return Vec::new();
        }
        Self::find_adjacent_carried_partners(game, selected_player_id)
    }

    /// Upstream `findAdjacentCarriedPartners(Game, Player)` (0909 UtilPlayer.java:740-748): the
    /// team-mates adjacent to the player whose I'll Carry You is the "carried" variant.
    pub fn find_adjacent_carried_partners(game: &Game, player_id: &str) -> Vec<PlayerId> {
        let team = if game.team_home.has_player(player_id) { &game.team_home } else { &game.team_away };
        let Some(coord) = game.field_model.player_coordinate(player_id) else { return Vec::new() };
        Self::find_adjacent_players(game, team, coord)
            .into_iter()
            .filter(|id| {
                game.player(id).is_some_and(|team_mate| {
                    team_mate.skill_id_with_property_in(game.rules, NamedProperties::CAN_CARRY_PARTNER)
                        .and_then(|s| team_mate.skill_value_excluding_temporary_ones(s))
                        .is_some_and(|v| v.eq_ignore_ascii_case("carried"))
                })
            })
            .cloned()
            .collect()
    }

    /// 1:1 translation of findTacklezones.
    pub fn find_tacklezones(game: &Game, player_id: &str) -> usize {
        Self::find_tacklezone_players(game, player_id).len()
    }

    /// 1:1 translation of findStandUpAssists.
    ///
    /// Returns number of friendly standing players adjacent to `player_id` who are not
    /// themselves adjacent to any opposing player with tacklezones.
    pub fn find_stand_up_assists(game: &Game, player_id: &str) -> i32 {
        let own_team = if game.team_home.has_player(player_id) {
            &game.team_home
        } else {
            &game.team_away
        };
        let opposing_team = Self::find_other_team(game, player_id);
        let coord = match game.field_model.player_coordinate(player_id) {
            Some(c) => c,
            None => return 0,
        };
        let mut assists = 0i32;
        for assist_id in Self::find_adjacent_players_with_tacklezones(game, own_team, coord, false) {
            if let Some(assist_coord) = game.field_model.player_coordinate(assist_id) {
                let opponents = Self::find_adjacent_players_with_tacklezones(game, opposing_team, assist_coord, false);
                if opponents.is_empty() {
                    assists += 1;
                }
            }
        }
        assists
    }

    /// 1:1 translation of findOffensiveFoulAssists(Game, Player, Player, SkillMechanic).
    ///
    /// Counts attacker-team players adjacent to the defender (with tacklezones, excluding attacker)
    /// that are not marked by opposing players — or have canAlwaysAssistFouls (SneakyGit/PutTheBootIn)
    /// and that property isn't cancelled by an adjacent opponent with cancelsCanAlwaysAssistFouls.
    pub fn find_offensive_foul_assists(game: &Game, attacker_id: &str, defender_id: &str) -> i32 {
        let attacker_team = if game.team_home.has_player(attacker_id) { &game.team_home } else { &game.team_away };
        let defender_team = if game.team_home.has_player(defender_id) { &game.team_home } else { &game.team_away };
        let def_coord = match game.field_model.player_coordinate(defender_id) {
            Some(c) => c,
            None => return 0,
        };
        let mut assists = 0i32;
        for assist_id in Self::find_adjacent_players_with_tacklezones(game, attacker_team, def_coord, false) {
            if assist_id == attacker_id {
                continue;
            }
            if let Some(assist_coord) = game.field_model.player_coordinate(assist_id) {
                let adjacent_defenders = Self::find_adjacent_players_with_tacklezones(game, defender_team, assist_coord, false);
                // Java: `mechanic.canAlwaysAssistFoul(game, assist)` — bb2016/bb2020 SkillMechanic
                // also require the SNEAKY_GIT_AS_FOUL_GUARD option; only bb2025 is property-only.
                // Rust skipped the option, so a marked Sneaky Git (The Black Gobbo) assisted a
                // bb2020 foul (star tier: halfling vs underworld_underworldtroll bb2020 seed 2).
                let option_ok = game.rules == crate::enums::Rules::Bb2025
                    || game.options.is_enabled("sneakyGitAsFoulGuard");
                // Edition-aware (`has_skill_property_in`): Java asks the PER-EDITION skill class.
                // bb2025/SneakyGit registers NO property (only bb2016/bb2020 SneakyGit and bb2025
                // PutTheBootIn register canAlwaysAssistFouls), so a marked bb2025 Sneaky Git is no
                // foul assist; the edition-blind union counted it (§M 2b(q): goblin_sk bb2025 seed
                // 9 report #386, Rust "1 Offensive Assist", Java none).
                let can_always_assist = option_ok && game.player(assist_id)
                    .map(|p| p.has_skill_property_in(game.rules, NamedProperties::CAN_ALWAYS_ASSIST_FOULS))
                    .unwrap_or(false);
                let cancelled = adjacent_defenders.iter().any(|def_id| {
                    game.player(def_id)
                        .map(|p| p.has_skill_property_in(game.rules, NamedProperties::CANCELS_CAN_ALWAYS_ASSIST_FOULS))
                        .unwrap_or(false)
                });
                if adjacent_defenders.is_empty() || (can_always_assist && !cancelled) {
                    assists += 1;
                }
            }
        }
        assists
    }

    /// 1:1 translation of findDefensiveFoulAssists(Game, Player, Player).
    ///
    /// Counts defender-team players adjacent to the attacker (with tacklezones, excluding defender)
    /// where the attacker-side count of adjacent TZ players next to that assist player is < 2.
    pub fn find_defensive_foul_assists(game: &Game, attacker_id: &str, defender_id: &str) -> i32 {
        let attacker_team = if game.team_home.has_player(attacker_id) { &game.team_home } else { &game.team_away };
        let defender_team = if game.team_home.has_player(defender_id) { &game.team_home } else { &game.team_away };
        let att_coord = match game.field_model.player_coordinate(attacker_id) {
            Some(c) => c,
            None => return 0,
        };
        let mut assists = 0i32;
        for assist_id in Self::find_adjacent_players_with_tacklezones(game, defender_team, att_coord, false) {
            if assist_id == defender_id {
                continue;
            }
            if let Some(assist_coord) = game.field_model.player_coordinate(assist_id) {
                let adjacent_attackers = Self::find_adjacent_players_with_tacklezones(game, attacker_team, assist_coord, false);
                if std::env::var_os("FFB_TRACE").is_some() {
                    eprintln!("RDEFASSIST att={attacker_id}@{att_coord:?} cand={assist_id}@{assist_coord:?} adj_att={adjacent_attackers:?}");
                }
                if adjacent_attackers.len() < 2 {
                    assists += 1;
                }
            }
        }
        assists
    }

    /// 1:1 translation of findTacklezonePlayers.
    pub fn find_tacklezone_players<'a>(game: &'a Game, player_id: &str) -> Vec<&'a PlayerId> {
        let other_team = Self::find_other_team(game, player_id);
        if let Some(coord) = game.field_model.player_coordinate(player_id) {
            Self::find_adjacent_players_with_tacklezones(game, other_team, coord, false)
        } else {
            Vec::new()
        }
    }

    /// 1:1 translation of findAdjacentOpposingPlayersWithProperty (4-arg overload).
    pub fn find_adjacent_opposing_players_with_property<'a>(
        game: &'a Game,
        acting_player_id: &str,
        coord: FieldCoordinate,
        property: &str,
        check_able_to_move: bool,
    ) -> Vec<&'a PlayerId> {
        Self::find_adjacent_opposing_players_with_property_ext(
            game,
            acting_player_id,
            coord,
            property,
            check_able_to_move,
            false,
        )
    }

    /// 1:1 translation of findAdjacentOpposingPlayersWithProperty (6-arg overload, requireUnusedSkill).
    pub fn find_adjacent_opposing_players_with_property_ext<'a>(
        game: &'a Game,
        acting_player_id: &str,
        coord: FieldCoordinate,
        property: &str,
        check_able_to_move: bool,
        require_unused_skill: bool,
    ) -> Vec<&'a PlayerId> {
        let other_team = Self::find_other_team(game, acting_player_id);
        let opponents =
            Self::find_adjacent_players_with_tacklezones(game, other_team, coord, false);
        let field_model = &game.field_model;
        opponents
            .into_iter()
            .filter(|id| {
                let state = field_model.player_state(id);
                let has_tz = state.map(|s| s.has_tacklezones()).unwrap_or(false);
                let able = !check_able_to_move
                    || state.map(|s| s.is_able_to_move()).unwrap_or(false);
                let player = game.team_home.player(id).or_else(|| game.team_away.player(id));
                let skill_ok = player.map(|p| {
                    if require_unused_skill {
                        UtilCards::has_unused_skill_with_property(p, property)
                    } else {
                        p.has_skill_property(property)
                    }
                }).unwrap_or(false);
                has_tz && skill_ok && able
            })
            .collect()
    }

    /// 1:1 translation of findAdjacentOpposingPlayersWithSkill (4-arg overload, using the
    /// game's acting player as `player`). Unlike `find_adjacent_opposing_players_with_property`,
    /// this checks for a specific skill (`UtilCards.hasSkill`) rather than a skill property.
    pub fn find_adjacent_opposing_players_with_skill<'a>(
        game: &'a Game,
        acting_player_id: &str,
        coord: FieldCoordinate,
        skill_id: SkillId,
        check_able_to_move: bool,
    ) -> Vec<&'a PlayerId> {
        let other_team = Self::find_other_team(game, acting_player_id);
        let opponents =
            Self::find_adjacent_players_with_tacklezones(game, other_team, coord, false);
        let field_model = &game.field_model;
        opponents
            .into_iter()
            .filter(|id| {
                let state = field_model.player_state(id);
                let has_tz = state.map(|s| s.has_tacklezones()).unwrap_or(false);
                let able = !check_able_to_move
                    || state.map(|s| s.is_able_to_move()).unwrap_or(false);
                let player = game.team_home.player(id).or_else(|| game.team_away.player(id));
                let skill_ok = player.map(|p| p.has_skill(skill_id)).unwrap_or(false);
                has_tz && skill_ok && able
            })
            .collect()
    }

    /// 1:1 translation of filterThrower.
    pub fn filter_thrower<'a>(game: &Game, players: Vec<&'a PlayerId>) -> Vec<&'a PlayerId> {
        let thrower_id = game.thrower_id.as_deref();
        players.into_iter().filter(|id| Some(id.as_str()) != thrower_id).collect()
    }

    /// 1:1 translation of filterAttackerAndDefender.
    pub fn filter_attacker_and_defender<'a>(game: &Game, players: Vec<&'a PlayerId>) -> Vec<&'a PlayerId> {
        let acting_id = game.acting_player.player_id.as_deref();
        let defender_id = game.defender_id.as_deref();
        players
            .into_iter()
            .filter(|id| Some(id.as_str()) != acting_id && Some(id.as_str()) != defender_id)
            .collect()
    }

    /// 1:1 translation of the shared body of `DivingTackleBehaviour.handleExecuteStepHook`
    /// (bb2016/bb2020 editions): findAdjacentOpposingPlayersWithProperty + filterThrower +
    /// (DUMP_OFF turn mode ? filterAttackerAndDefender : identity).
    /// bb2016 passes `check_able_to_move = true`; bb2020 passes `false`.
    pub fn find_diving_tacklers<'a>(
        game: &'a Game,
        from: FieldCoordinate,
        check_able_to_move: bool,
    ) -> Vec<&'a PlayerId> {
        let Some(acting_id) = game.acting_player.player_id.clone() else { return Vec::new(); };
        let found = Self::find_adjacent_opposing_players_with_property(
            game,
            &acting_id,
            from,
            NamedProperties::CAN_ATTEMPT_TO_TACKLE_DODGING_PLAYER,
            check_able_to_move,
        );
        let found = Self::filter_thrower(game, found);
        if game.turn_mode == TurnMode::DumpOff {
            Self::filter_attacker_and_defender(game, found)
        } else {
            found
        }
    }

    /// 1:1 translation of findEligibleDivingTacklers (BB2025). Reuses `find_diving_tacklers`
    /// with `check_able_to_move = false` (matching bb2020), then applies BB2025's additional
    /// destination-adjacency exclusion when `GameOptionId.DIVING_TACKLE_LEAVING_TZ_ONLY` is enabled:
    /// tacklers still adjacent to the square being moved *into* don't trigger Diving Tackle,
    /// only ones being left behind.
    pub fn find_eligible_diving_tacklers<'a>(
        game: &'a Game,
        from: FieldCoordinate,
        to: FieldCoordinate,
        leaving_tz_only: bool,
    ) -> Vec<&'a PlayerId> {
        let diving_tacklers = Self::filter_pinned_diving_tacklers(game, Self::find_diving_tacklers(game, from, false));
        if diving_tacklers.is_empty() || !leaving_tz_only {
            return diving_tacklers;
        }
        diving_tacklers
            .into_iter()
            .filter(|id| {
                game.field_model
                    .player_coordinate(id)
                    .map(|c| !c.is_adjacent(to))
                    .unwrap_or(true)
            })
            .collect()
    }

    /// §U1.5 DIVING_TACKLE_NOT_PINNED (upstream 7cea3b6aa, master 12-12): head
    /// `UtilPlayer.findEligibleDivingTacklers` :680-686 drops chomped or rooted (pinned) tacklers
    /// after filterThrower. 3.2.0 `UtilPlayer.java:655-664` has no such filter (identity here).
    fn filter_pinned_diving_tacklers<'a, T: AsRef<str>>(game: &Game, tacklers: Vec<T>) -> Vec<T> {
        if !game.server_revision.is_on(crate::model::server_revision::sw::DIVING_TACKLE_NOT_PINNED) {
            return tacklers;
        }
        tacklers.into_iter()
            .filter(|id| game.field_model.player_state(id.as_ref()).map_or(true, |s| !s.is_pinned()))
            .collect()
    }

    /// Java `findEligibleDivingTacklers(game, from, to, canAttemptToTackleJumpingPlayer)` (StepJump):
    /// the opponents next to `from` that can tackle a LEAPING player -- edition-aware, since
    /// bb2016's Diving Tackle registers only the dodging property -- minus the thrower (and the
    /// block pair during a Dump-off), minus those next to `to` under DIVING_TACKLE_LEAVING_TZ_ONLY.
    pub fn find_eligible_jump_tacklers(game: &Game, from: FieldCoordinate, to: FieldCoordinate) -> Vec<PlayerId> {
        let Some(acting_id) = game.acting_player.player_id.clone() else { return Vec::new() };
        let found: Vec<&PlayerId> = Self::find_adjacent_opposing_players_with_property(
            game, &acting_id, from, NamedProperties::CAN_ATTEMPT_TO_TACKLE_JUMPING_PLAYER, false)
            .into_iter()
            .filter(|id| game.player(id).is_some_and(|p| p.has_skill_property_in(
                game.rules, NamedProperties::CAN_ATTEMPT_TO_TACKLE_JUMPING_PLAYER)))
            .collect();
        let found = Self::filter_pinned_diving_tacklers(game, Self::filter_thrower(game, found));
        let found = if game.turn_mode == TurnMode::DumpOff { Self::filter_attacker_and_defender(game, found) } else { found };
        let leaving_tz_only = crate::option::util_game_option::is_option_enabled(
            game, crate::option::game_option_id::DIVING_TACKLE_LEAVING_TZ_ONLY);
        found.into_iter()
            .filter(|id| !leaving_tz_only
                || game.field_model.player_coordinate(id).map(|c| !c.is_adjacent(to)).unwrap_or(true))
            .cloned()
            .collect()
    }

    /// 1:1 translation of canFoul.
    pub fn can_foul(game: &Game, player_id: &str) -> bool {
        if let Some(coord) = game.field_model.player_coordinate(player_id) {
            let other_team = Self::find_other_team(game, player_id);
            !Self::find_adjacent_prone_players(game, other_team, coord).is_empty()
        } else {
            false
        }
    }

    /// 1:1 translation of hasBall.
    pub fn has_ball(game: &Game, player_id: &str) -> bool {
        let fm = &game.field_model;
        fm.ball_in_play
            && !fm.ball_moving
            && fm.ball_coordinate
                .zip(fm.player_coordinate(player_id))
                .map(|(b, p)| b == p)
                .unwrap_or(false)
    }

    /// 1:1 translation of isBallAvailable.
    pub fn is_ball_available(game: &Game, player_id: &str) -> bool {
        let fm = &game.field_model;
        fm.ball_in_play
            && (fm.ball_moving
                || fm.ball_coordinate
                    .zip(fm.player_coordinate(player_id))
                    .map(|(b, p)| b == p)
                    .unwrap_or(false))
    }

    /// 1:1 translation of isNextMovePossible.
    pub fn is_next_move_possible(game: &Game, jumping: bool) -> bool {
        if game.acting_player.held_in_place {
            return false;
        }
        Self::has_move_left(game, jumping)
    }

    /// 1:1 translation of hasMoveLeft.
    pub fn has_move_left(game: &Game, jumping: bool) -> bool {
        let ap = &game.acting_player;
        let player_id = match &ap.player_id {
            Some(id) => id,
            None => return false,
        };
        let state = game.field_model.player_state(player_id);
        if !state.map(|s| s.is_able_to_move()).unwrap_or(false) {
            return false;
        }
        let player = game.team_home.player(player_id).or_else(|| game.team_away.player(player_id));
        let player = match player {
            Some(p) => p,
            None => return false,
        };
        // 1121 UtilPlayer.java:616 (n281): `|| isPassBlock()`; DUMP_OFF_PASS_BLOCK is never set at base.
        match game.turn_mode {
            TurnMode::KickoffReturn | TurnMode::PassBlock | TurnMode::DumpOffPassBlock => {
                if jumping { ap.current_move < 2 } else { ap.current_move < 3 }
            }
            _ => {
                let mut extra_move = 0;
                if ap.goes_for_it {
                    extra_move = 2;
                    if player.has_skill_property(NamedProperties::CAN_MAKE_AN_EXTRA_GFI) {
                        extra_move += 1;
                    }
                    if UtilCards::has_unused_skill_with_property(player, NamedProperties::CAN_MAKE_AN_EXTRA_GFI_ONCE) {
                        extra_move += 1;
                    }
                    if jumping {
                        extra_move -= 1;
                    }
                }
                ap.current_move < player.movement_with_modifiers() + extra_move
            }
        }
    }

    /// 1:1 translation of isNextMoveGoingForIt.
    pub fn is_next_move_going_for_it(game: &Game) -> bool {
        let ap = &game.acting_player;
        let player_id = match &ap.player_id {
            Some(id) => id,
            None => return false,
        };
        // 1121 UtilPlayer.java:586 (n281): `|| isPassBlock()`.
        if game.turn_mode == TurnMode::KickoffReturn || game.turn_mode.is_pass_block() {
            return false;
        }
        let player = game.team_home.player(player_id).or_else(|| game.team_away.player(player_id));
        let player = match player {
            Some(p) => p,
            None => return false,
        };
        // Java: `actingPlayer.isStandingUp() && !actingPlayer.hasActed() && ...`.
        //
        // `hasActed()` is COMPUTED in Java (`hasMoved || hasFouled || hasBlocked || hasPassed ||
        // hasTriggeredEffect || !usedSkills.isEmpty() || isForgone`), which is what `acted()`
        // mirrors. Reading the bare stored `has_acted` field here was the bug: a player who stands
        // up FOR FREE (MA >= 4, no roll) gets `has_moved = true` and keeps `standing_up = true` --
        // Java's StepStandUp only clears `standingUp` on the ROLLED path -- so Java falls to the
        // else branch and rushes normally, while Rust stayed in this branch forever and evaluated
        // `3 >= MA`, which is false for any MA > 3. A stood-up player could therefore NEVER rush:
        // `goes_for_it` stayed false, `StepGoForIt` returned early, and Java rolled a Rush die that
        // Rust did not. Invisible until an agent moved more than one square per activation.
        if ap.standing_up && !ap.acted() && !player.has_skill_property(NamedProperties::CAN_STAND_UP_FOR_FREE) {
            3 >= player.movement_with_modifiers()
        } else if ap.jumping {
            (ap.current_move + 1) >= player.movement_with_modifiers()
        } else {
            ap.current_move >= player.movement_with_modifiers()
        }
    }

    /// 1:1 translation of testPlayersAbleToAct.
    pub fn test_players_able_to_act(game: &Game, team: &Team) -> bool {
        let fm = &game.field_model;
        team.players.iter().any(|p| {
            fm.player_coordinate(&p.id)
                .map(|c| c.is_on_pitch())
                .unwrap_or(false)
                && fm.player_state(&p.id)
                    .map(|s| s.is_active())
                    .unwrap_or(false)
        })
    }

    /// 1:1 translation of findPlayersInReserveOrField.
    pub fn find_players_in_reserve_or_field<'a>(game: &'a Game, team: &'a Team) -> Vec<&'a Player> {
        let fm = &game.field_model;
        team.players
            .iter()
            .filter(|p| {
                fm.player_coordinate(&p.id)
                    .map(|c| c.is_on_pitch())
                    .unwrap_or(false)
                    || fm.player_state(&p.id)
                        .map(|s| s.base() == PS_RESERVE)
                        .unwrap_or(false)
            })
            .collect()
    }

    /// 1:1 translation of isNextToGazeTarget (bb2020 `StepEndMoving`): an adjacent opponent
    /// with tacklezones that `is_adjacent_gaze_target`.
    pub fn is_next_to_gaze_target(game: &Game, player_id: &str) -> bool {
        let Some(coord) = game.field_model.player_coordinate(player_id) else { return false };
        let other_team = Self::find_other_team(game, player_id);
        Self::find_adjacent_players_with_tacklezones(game, other_team, coord, false)
            .iter()
            .any(|adjacent| Self::is_adjacent_gaze_target(game, adjacent.as_str()))
    }

    /// 1:1 translation of isAdjacentGazeTarget: the SELECTED target of the target selection
    /// state, standing next to the acting player.
    pub fn is_adjacent_gaze_target(game: &Game, player_id: &str) -> bool {
        let fm = &game.field_model;
        match fm.target_selection_state.as_ref() {
            Some(tss) if tss.is_selected() => {
                let is_targeted_player = tss.get_selected_player_id()
                    .is_some_and(|id| id.eq_ignore_ascii_case(player_id));
                let is_adjacent = game.acting_player.player_id.as_deref()
                    .and_then(|id| fm.player_coordinate(id))
                    .zip(fm.player_coordinate(player_id))
                    .is_some_and(|(a, b)| a.is_adjacent(b));
                is_targeted_player && is_adjacent
            }
            _ => false,
        }
    }

    /// 1:1 translation of hasAdjacentGazeTarget.
    pub fn has_adjacent_gaze_target(game: &Game, player_id: &str) -> bool {
        if let Some(coord) = game.field_model.player_coordinate(player_id) {
            let other_team = Self::find_other_team(game, player_id);
            !Self::find_adjacent_players_with_tacklezones(game, other_team, coord, false).is_empty()
        } else {
            false
        }
    }

    /// 1:1 translation of canGaze(Game, Player, NamedProperties.inflictsConfusion).
    /// Returns true if the player can declare a Gaze (Hypnotic Gaze) action:
    ///   - has an unused skill with the "inflictsConfusion" property
    ///   - is in an active player state
    ///   - either the mechanic allows gaze at start OR has an adjacent opponent with a tacklezone
    ///
    /// `GameMechanic.declareGazeActionAtStart()` is false in bb2016 and true in bb2020 / bb2025
    /// (mechanics/bb20xx/GameMechanic), so outside bb2016 the adjacency test is never reached.
    pub fn can_gaze(game: &Game, player_id: &str) -> bool {
        use crate::model::property::named_properties::NamedProperties;
        let player = match game.player(player_id) {
            Some(p) => p,
            None => return false,
        };
        // Java: player.getSkillWithProperty(inflictsConfusion) == null || player.isUsed(skill)
        let Some(skill) = player.skill_id_with_property(NamedProperties::INFLICTS_CONFUSION) else {
            return false;
        };
        if player.used_skills.contains(&skill) {
            return false;
        }
        // Java: !playerState.isActive()
        let is_active = game.field_model.player_state(player_id)
            .map(|s| s.is_active())
            .unwrap_or(false);
        if !is_active {
            return false;
        }
        // Java: mechanic.declareGazeActionAtStart() || hasAdjacentEnemyWithTacklezone
        game.rules != crate::enums::Rules::Bb2016 || Self::has_adjacent_gaze_target(game, player_id)
    }

    /// Java: UtilPlayer.canHandOver(Game, Player) — BB2020+.
    ///
    /// Returns true if the thrower is carrying the ball, the ball is not moving,
    /// and at least one team-mate with tackle zones is adjacent.
    pub fn can_hand_over(game: &Game, player_id: &str) -> bool {
        let coord = match game.field_model.player_coordinate(player_id) {
            Some(c) => c,
            None => return false,
        };
        // Thrower must be on the ball.
        if game.field_model.ball_coordinate != Some(coord) || game.field_model.ball_moving {
            return false;
        }
        // Java: !pGame.getTurnData().isHandOverUsed() — deferred; no turnData field.
        // At least one same-team adjacent player with tackle zones.
        let is_home = game.team_home.has_player(player_id);
        let team = if is_home { &game.team_home } else { &game.team_away };
        !Self::find_adjacent_players_with_tacklezones(game, team, coord, false).is_empty()
    }

    /// 1:1 translation of findStandingOrPronePlayers(Game, Team, FieldCoordinate, distance).
    ///
    /// Returns team players within `distance` Chebyshev squares of `coord` that are not stunned.
    pub fn find_standing_or_prone_players<'a>(
        game: &'a Game,
        team: &'a Team,
        coord: FieldCoordinate,
        distance: i32,
    ) -> Vec<&'a Player> {
        let field_model = &game.field_model;
        let mut result = Vec::new();
        for adj in Self::find_adjacent_coordinates(field_model, coord, distance) {
            if let Some(id) = field_model.player_at(adj) {
                if team.has_player(id) {
                    if let Some(state) = field_model.player_state(id) {
                        if !state.is_stunned() {
                            if let Some(player) = game.player(id) {
                                result.push(player);
                            }
                        }
                    }
                }
            }
        }
        result
    }

    /// Java: UtilPlayer.refreshPlayersForTurnStart(Game) — resets transient player states at the
    /// start of each team's turn. Called after flipping `home_playing` to the new active team.
    ///
    /// Transitions (1:1 with Java switch):
    ///   BLOCKED / MOVING / FALLING / HIT_ON_GROUND → STANDING + active
    ///   PRONE / STANDING → setActive only
    ///   STUNNED (new active team) → PRONE + active=false
    ///
    /// `enhancements_to_remove`: skill-source names removed from every player at end-of-turn
    ///   (e.g. "Wisdom of the White Dwarf"). Pass an empty set when the mechanic is unavailable.
    /// `enhancements_to_remove_when_not_active`: same, but only for players that are NOT being
    ///   set active this turn (e.g. extra skills granted only while active).
    pub fn refresh_players_for_turn_start(
        game: &mut Game,
        enhancements_to_remove: &std::collections::HashSet<String>,
        enhancements_to_remove_when_not_active: &std::collections::HashSet<String>,
    ) {
        use crate::enums::{PS_BLOCKED, PS_FALLING, PS_HIT_ON_GROUND, PS_MOVING, PS_PRONE, PS_STANDING, PS_STUNNED};
        use crate::enums::SkillUsageType;
        use crate::model::property::NamedProperties;
        let home_playing = game.home_playing;

        // First pass: collect per-player data (avoids holding borrows across mutable ops).
        struct PlayerEntry { id: String, is_home: bool, has_to_miss_turn: bool }
        let entries: Vec<PlayerEntry> = game.team_home.players.iter()
            .map(|p| PlayerEntry {
                id: p.id.clone(),
                is_home: true,
                has_to_miss_turn: p.has_skill_property(NamedProperties::HAS_TO_MISS_TURN),
            })
            .chain(game.team_away.players.iter().map(|p| PlayerEntry {
                id: p.id.clone(),
                is_home: false,
                has_to_miss_turn: p.has_skill_property(NamedProperties::HAS_TO_MISS_TURN),
            }))
            .collect();

        // Remove per-turn enhancements from all players.
        let rules = game.rules;
        for p in game.team_home.players.iter_mut().chain(game.team_away.players.iter_mut()) {
            p.reset_used_skills_in(SkillUsageType::OncePerTurn, rules);
            p.reset_used_skills_in(SkillUsageType::OncePerTurnByTeamMate, rules);
            for name in enhancements_to_remove.iter() {
                p.remove_enhancements(name);
            }
        }

        // Second pass: update player states.
        for entry in &entries {
            let Some(ps) = game.field_model.player_state(&entry.id) else { continue };
            let base = ps.base();
            // Java (1:1): `player.getTeam() != pGame.getTeamHome() && pGame.isHomePlaying()`
            // — ASYMMETRIC: it only shields AWAY players during a HOME turn start. A symmetric
            // `is_home != home_playing` skipped the when-not-active enhancement removal for a
            // hexed HOME player at the half boundary, leaving hasToMissTurn stuck and the player
            // inactive at half-2 turn 1 (amazon bb2025 seed 70 i=158).
            let player_on_team_from_last_turn = !entry.is_home && home_playing;
            let set_active = player_on_team_from_last_turn || !entry.has_to_miss_turn;
            let new_ps = if base == PS_BLOCKED || base == PS_MOVING || base == PS_FALLING || base == PS_HIT_ON_GROUND {
                Some(ps.change_base(PS_STANDING).change_active(set_active))
            } else if base == PS_STANDING || base == PS_PRONE {
                Some(ps.change_active(set_active))
            } else if base == PS_STUNNED && entry.is_home == home_playing {
                Some(ps.change_base(PS_PRONE).change_active(false))
            } else {
                None
            };
            // Java UtilPlayer.refreshPlayersForTurnStart :420-425 — the transient usedPro BIT is
            // cleared for EVERY player at each turn start (even when no state change applies).
            // Without this, a Pro roll in one activation left the bit set for the rest of the
            // game and Old Pro's hasPrerequisite (isProReRollAvailable → !hasUsedPro) never
            // fired again (dark_elf bb2020 seed 97 i=34: Helmut's second foul skipped the
            // modification Java made).
            let new_ps = match new_ps {
                Some(nps) if nps.has_used_pro() => Some(nps.change_used_pro(false)),
                Some(nps) => Some(nps),
                None if ps.has_used_pro() => Some(ps.change_used_pro(false)),
                None => None,
            };
            if let Some(new_ps) = new_ps {
                game.field_model.set_player_state(&entry.id, new_ps);
            }
            // Java: enhancementsToRemoveWhenNotSettingActive — only strip when not becoming active.
            if !set_active {
                if let Some(p) = game.team_home.players.iter_mut().chain(game.team_away.players.iter_mut())
                    .find(|p| p.id == entry.id)
                {
                    for name in enhancements_to_remove_when_not_active.iter() {
                        p.remove_enhancements(name);
                    }
                }
            }
        }
    }

    /// Returns all coordinates within `distance` from `coord` that are on the pitch
    /// (Chebyshev distance — matches Java FieldModel.findAdjacentCoordinates).
    /// Java `FieldModel.findAdjacentCoordinates(coord, FieldCoordinateBounds.FIELD, steps, false)`
    /// in Java's order: `for y in -steps..=steps { for x in -steps..=steps { .. } }`, start
    /// excluded, on-field only.
    pub fn java_adjacent_coordinates(coord: FieldCoordinate, steps: i32) -> Vec<FieldCoordinate> {
        let mut result = Vec::new();
        for y in -steps..=steps {
            for x in -steps..=steps {
                if x != 0 || y != 0 {
                    let c = FieldCoordinate::new(coord.x + x, coord.y + y);
                    if c.is_on_pitch() {
                        result.push(c);
                    }
                }
            }
        }
        result
    }

    pub fn find_adjacent_coordinates(
        field_model: &FieldModel,
        coord: FieldCoordinate,
        distance: i32,
    ) -> Vec<FieldCoordinate> {
        if distance == 1 {
            return field_model.adjacent_on_pitch(coord);
        }
        let mut result = Vec::new();
        for dx in -distance..=distance {
            for dy in -distance..=distance {
                if dx == 0 && dy == 0 {
                    continue;
                }
                let nx = coord.x + dx;
                let ny = coord.y + dy;
                let c = FieldCoordinate::new(nx, ny);
                if c.is_on_pitch() {
                    result.push(c);
                }
            }
        }
        result
    }

    /// 1:1 translation of partnerMarksDefender(Game, Player, Skill).
    ///
    /// Returns true if MORE THAN ONE player from the opposing team (relative to `defender_id`)
    /// is adjacent to the defender's coordinate AND has the given skill. "More than one" because
    /// the main attacker counts as one; a second (partner) adjacent to the defender makes it true.
    ///
    /// Java: `ArrayTool.isProvided(players) && players.length > 1`
    pub fn partner_marks_defender(game: &Game, defender_id: &str, skill_id: SkillId) -> bool {
        let defender_coord = match game.field_model.player_coordinate(defender_id) {
            Some(c) => c,
            None => return false,
        };
        let other_team = Self::find_other_team(game, defender_id);
        let adjacent = Self::find_adjacent_players_with_tacklezones(game, other_team, defender_coord, false);
        let count = adjacent
            .into_iter()
            .filter_map(|id| game.team_home.player(id).or_else(|| game.team_away.player(id)))
            .filter(|p| p.has_skill(skill_id))
            .count();
        count > 1
    }
}

impl Default for UtilPlayer {
    fn default() -> Self { Self::new() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn java_adjacent_coordinates_walk_rows_like_field_model() {
        let c = |x, y| FieldCoordinate::new(x, y);
        assert_eq!(
            UtilPlayer::java_adjacent_coordinates(c(5, 5), 1),
            vec![c(4, 4), c(5, 4), c(6, 4), c(4, 5), c(6, 5), c(4, 6), c(5, 6), c(6, 6)]
        );
        // corner: only the on-field squares, same order
        assert_eq!(UtilPlayer::java_adjacent_coordinates(c(0, 0), 1), vec![c(1, 0), c(0, 1), c(1, 1)]);
    }
    use crate::enums::{PlayerAction, PlayerType, PlayerGender, Rules};
    use crate::model::game::Game;
    use crate::model::player::Player;
    use crate::model::team::Team;

    // PS_STANDING(0x1) | BIT_ACTIVE(0x100) = 0x101
    const ACTIVE_STANDING: PlayerState = PlayerState(0x101);
    // PS_PRONE(0x3) | BIT_ACTIVE(0x100) = 0x103
    const ACTIVE_PRONE: PlayerState = PlayerState(0x103);

    fn empty_team(id: &str) -> Team {
        Team {
            id: id.into(),
            name: id.into(),
            race: "Human".into(),
            roster_id: "human".into(),
            coach: "coach".into(),
            rerolls: 0, apothecaries: 0, bribes: 0, master_chefs: 0,
            prayers_to_nuffle: 0, bloodweiser_kegs: 0, riotous_rookies: 0,
            cheerleaders: 0, assistant_coaches: 0, fan_factor: 0,
            dedicated_fans: 0, team_value: 0, treasury: 0,
            special_rules: vec![],
            players: vec![],
            vampire_lord: false, roster: None, base_icon_path: None, logo_url: None,
            necromancer: false,
        }
    }

    fn minimal_player(id: &str) -> Player {
        Player {
            id: id.into(),
            name: id.into(),
            nr: 1,
            position_id: "lineman".into(),
            player_type: PlayerType::Regular,
            gender: PlayerGender::Male,
            movement: 6,
            strength: 3,
            agility: 3,
            passing: 4,
            armour: 8,
            starting_skills: vec![],
            extra_skills: vec![],
            temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0,
            stat_injuries: vec![],
            current_spps: 0,
            career_spps: 0,
            race: None,
            is_big_guy: false,
            ..Default::default()
        }
    }

    fn minimal_game() -> Game {
        Game::new(empty_team("home"), empty_team("away"), Rules::Bb2025)
    }

    /// Java UtilPlayer.findAdjacentPlayersToFeedOn (UtilPlayer.java:247-261) keeps a same-team
    /// adjacent player whose `getPosition().isThrall()`, and RosterPosition.isThrall()
    /// (RosterPosition.java:360-362) is `fThrall || keywords.contains(Keyword.THRALL)`: the
    /// bb2020/bb2025 Thrall Lineman has only the keyword (no `<thrall>` tag) and is a victim.
    #[test]
    fn a_thrall_keyword_position_is_fed_on() {
        use crate::model::roster_position::RosterPosition;
        let mut game = minimal_game();
        add_player(&mut game, true, "vamp", FieldCoordinate::new(10, 7), ACTIVE_STANDING);
        let pos = RosterPosition {
            id: "vampire.thrall".into(),
            keywords: vec!["Thrall".into(), "Human".into(), "Lineman".into()],
            ..Default::default()
        };
        assert!(!pos.is_thrall, "no <thrall> tag");
        let thrall = Player::from_position("thrall", "t", 2, &pos);
        game.team_home.players.push(thrall);
        game.field_model.set_player_coordinate("thrall", FieldCoordinate::new(11, 7));
        game.field_model.set_player_state("thrall", ACTIVE_STANDING);
        let team = game.team_home.clone();
        let victims: Vec<String> = UtilPlayer::find_adjacent_players_to_feed_on(&game, &team, FieldCoordinate::new(10, 7))
            .into_iter().cloned().collect();
        assert_eq!(victims, vec!["thrall".to_string()]);
    }

    fn add_player(game: &mut Game, home: bool, id: &str, coord: FieldCoordinate, state: PlayerState) {
        let p = minimal_player(id);
        if home { game.team_home.players.push(p); } else { game.team_away.players.push(p); }
        game.field_model.set_player_coordinate(id, coord);
        game.field_model.set_player_state(id, state);
    }

    /// Java's `isNextMoveGoingForIt` calls `hasActed()`, which is COMPUTED from the sub-flags.
    /// Reading Rust's bare stored `has_acted` field instead meant a player who stood up FOR FREE
    /// (MA >= 4, no roll) stayed in the stand-up branch for the rest of his activation and
    /// evaluated `3 >= MA` -- false for any MA > 3 -- so `goes_for_it` never became true and
    /// `StepGoForIt` never rolled. A stood-up player could NEVER rush.
    ///
    /// Invisible while both agents moved at most one square per activation; found the moment the
    /// `--multimove` spike let the random agent walk four (lineman bb2025 seed 1, i=29: Java rolled
    /// a Rush d6 that Rust did not).
    #[test]
    fn a_freely_stood_up_player_can_still_rush() {
        let mut game = minimal_game();
        add_player(&mut game, true, "home_01", FieldCoordinate::new(10, 7), ACTIVE_STANDING);
        game.acting_player.set_player("home_01".into(), PlayerAction::Move);
        // StepStandUp's FREE path (MA 6 >= 4): it sets has_moved and, unlike the rolled path,
        // deliberately leaves `standing_up` set -- mirroring Java's StepStandUp.
        game.acting_player.standing_up = true;
        game.acting_player.has_moved = true;

        // Below MA: no rush yet.
        game.acting_player.current_move = 5;
        assert!(!UtilPlayer::is_next_move_going_for_it(&game));
        // At MA: the NEXT square is a rush. Before the fix this returned false forever, because
        // `3 >= 6` is false.
        game.acting_player.current_move = 6;
        assert!(
            UtilPlayer::is_next_move_going_for_it(&game),
            "a player who stood up for free must rush once he reaches MA"
        );

        // The stand-up branch itself must still work for a player who has genuinely not acted.
        game.acting_player.has_moved = false;
        game.acting_player.current_move = 0;
        assert!(
            !UtilPlayer::is_next_move_going_for_it(&game),
            "MA 6 > 3, so standing up alone does not put the next move into a rush"
        );
    }

    #[test]
    fn find_other_team_home_player_returns_away() {
        let mut game = minimal_game();
        add_player(&mut game, true, "h1", FieldCoordinate::new(5, 5), ACTIVE_STANDING);
        let other = UtilPlayer::find_other_team(&game, "h1");
        assert_eq!(other.id, "away");
    }

    #[test]
    fn find_other_team_away_player_returns_home() {
        let mut game = minimal_game();
        add_player(&mut game, false, "a1", FieldCoordinate::new(5, 5), ACTIVE_STANDING);
        let other = UtilPlayer::find_other_team(&game, "a1");
        assert_eq!(other.id, "home");
    }

    #[test]
    fn find_adjacent_players_with_tacklezones_returns_standing_adjacent() {
        let mut game = minimal_game();
        add_player(&mut game, true, "h1", FieldCoordinate::new(6, 5), ACTIVE_STANDING);
        add_player(&mut game, true, "h2", FieldCoordinate::new(10, 10), ACTIVE_STANDING);
        let center = FieldCoordinate::new(5, 5);
        let team = game.team_home.clone();
        let results = UtilPlayer::find_adjacent_players_with_tacklezones(
            &game, &team, center, false,
        );
        assert_eq!(results.len(), 1);
        assert_eq!(results[0], "h1");
    }

    #[test]
    fn find_tacklezones_counts_opposing_adjacent_standing() {
        let mut game = minimal_game();
        add_player(&mut game, true, "h1", FieldCoordinate::new(5, 5), ACTIVE_STANDING);
        add_player(&mut game, false, "a1", FieldCoordinate::new(6, 5), ACTIVE_STANDING);
        add_player(&mut game, false, "a2", FieldCoordinate::new(5, 6), ACTIVE_STANDING);
        assert_eq!(UtilPlayer::find_tacklezones(&game, "h1"), 2);
    }

    #[test]
    fn find_tacklezones_zero_when_no_adjacent_opponents() {
        let mut game = minimal_game();
        add_player(&mut game, true, "h1", FieldCoordinate::new(5, 5), ACTIVE_STANDING);
        add_player(&mut game, false, "a1", FieldCoordinate::new(10, 10), ACTIVE_STANDING);
        assert_eq!(UtilPlayer::find_tacklezones(&game, "h1"), 0);
    }

    #[test]
    fn can_foul_true_when_adjacent_prone_opponent() {
        let mut game = minimal_game();
        add_player(&mut game, true, "h1", FieldCoordinate::new(5, 5), ACTIVE_STANDING);
        add_player(&mut game, false, "a1", FieldCoordinate::new(6, 5), ACTIVE_PRONE);
        assert!(UtilPlayer::can_foul(&game, "h1"));
    }

    #[test]
    fn can_foul_false_when_no_prone_adjacent() {
        let mut game = minimal_game();
        add_player(&mut game, true, "h1", FieldCoordinate::new(5, 5), ACTIVE_STANDING);
        add_player(&mut game, false, "a1", FieldCoordinate::new(6, 5), ACTIVE_STANDING);
        assert!(!UtilPlayer::can_foul(&game, "h1"));
    }

    #[test]
    fn is_next_move_possible_false_when_held_in_place() {
        let mut game = minimal_game();
        add_player(&mut game, true, "h1", FieldCoordinate::new(5, 5), ACTIVE_STANDING);
        game.acting_player.player_id = Some("h1".into());
        game.acting_player.held_in_place = true;
        assert!(!UtilPlayer::is_next_move_possible(&game, false));
    }

    #[test]
    fn has_move_left_true_when_moves_remaining() {
        let mut game = minimal_game();
        add_player(&mut game, true, "h1", FieldCoordinate::new(5, 5), ACTIVE_STANDING);
        game.acting_player.player_id = Some("h1".into());
        game.acting_player.current_move = 5;
        assert!(UtilPlayer::has_move_left(&game, false));
    }

    #[test]
    fn has_move_left_false_when_all_moves_used() {
        let mut game = minimal_game();
        add_player(&mut game, true, "h1", FieldCoordinate::new(5, 5), ACTIVE_STANDING);
        game.acting_player.player_id = Some("h1".into());
        game.acting_player.current_move = 6;
        assert!(!UtilPlayer::has_move_left(&game, false));
    }

    #[test]
    fn has_move_left_goes_for_it_allows_two_extra() {
        let mut game = minimal_game();
        add_player(&mut game, true, "h1", FieldCoordinate::new(5, 5), ACTIVE_STANDING);
        game.acting_player.player_id = Some("h1".into());
        game.acting_player.current_move = 7;
        game.acting_player.goes_for_it = true;
        assert!(UtilPlayer::has_move_left(&game, false));
    }

    #[test]
    fn has_ball_false_when_ball_not_at_player() {
        let mut game = minimal_game();
        add_player(&mut game, true, "h1", FieldCoordinate::new(5, 5), ACTIVE_STANDING);
        game.field_model.ball_in_play = true;
        game.field_model.ball_coordinate = Some(FieldCoordinate::new(10, 10));
        assert!(!UtilPlayer::has_ball(&game, "h1"));
    }

    #[test]
    fn has_ball_true_when_ball_at_player() {
        let mut game = minimal_game();
        let coord = FieldCoordinate::new(5, 5);
        add_player(&mut game, true, "h1", coord, ACTIVE_STANDING);
        game.field_model.ball_in_play = true;
        game.field_model.ball_coordinate = Some(coord);
        assert!(UtilPlayer::has_ball(&game, "h1"));
    }

    // ── can_gaze ──────────────────────────────────────────────────────────────

    fn add_hypnotic_gaze_player(game: &mut Game, home: bool, id: &str, coord: FieldCoordinate, state: PlayerState) {
        use crate::model::skill_def::SkillWithValue;
        use crate::enums::SkillId;
        let mut p = minimal_player(id);
        p.starting_skills.push(SkillWithValue::new(SkillId::HypnoticGaze));
        if home { game.team_home.players.push(p); } else { game.team_away.players.push(p); }
        game.field_model.set_player_coordinate(id, coord);
        game.field_model.set_player_state(id, state);
    }

    #[test]
    fn can_gaze_false_when_no_hypnotic_gaze_skill() {
        let mut game = minimal_game();
        add_player(&mut game, true, "h1", FieldCoordinate::new(5, 5), ACTIVE_STANDING);
        // away opponent adjacent
        add_player(&mut game, false, "a1", FieldCoordinate::new(5, 6), ACTIVE_STANDING);
        assert!(!UtilPlayer::can_gaze(&game, "h1"));
    }

    /// Java UtilPlayer.canGaze (:447-466): `declareGazeActionAtStart() || adjacent enemy`. The
    /// mechanic answers false in bb2016 and true in bb2020 / bb2025, so without an adjacent
    /// opponent only bb2016 says no; a used gaze skill says no everywhere.
    #[test]
    fn can_gaze_without_adjacent_opponent_depends_on_the_edition() {
        use crate::enums::SkillId;
        let mut game = minimal_game();
        add_hypnotic_gaze_player(&mut game, true, "h1", FieldCoordinate::new(5, 5), ACTIVE_STANDING);
        assert!(UtilPlayer::can_gaze(&game, "h1"), "bb2025 declares the gaze at the start");
        game.rules = Rules::Bb2016;
        assert!(!UtilPlayer::can_gaze(&game, "h1"), "bb2016 needs an adjacent opponent");
        game.rules = Rules::Bb2025;
        game.team_home.players[0].used_skills.insert(SkillId::HypnoticGaze);
        assert!(!UtilPlayer::can_gaze(&game, "h1"), "a used gaze skill");
    }

    #[test]
    fn can_gaze_true_when_active_with_skill_and_adjacent_opponent() {
        let mut game = minimal_game();
        add_hypnotic_gaze_player(&mut game, true, "h1", FieldCoordinate::new(5, 5), ACTIVE_STANDING);
        add_player(&mut game, false, "a1", FieldCoordinate::new(5, 6), ACTIVE_STANDING);
        assert!(UtilPlayer::can_gaze(&game, "h1"));
    }

    #[test]
    fn can_gaze_false_when_player_not_active() {
        use crate::enums::PS_PRONE;
        let mut game = minimal_game();
        let prone = PlayerState::new(PS_PRONE);
        add_hypnotic_gaze_player(&mut game, true, "h1", FieldCoordinate::new(5, 5), prone);
        add_player(&mut game, false, "a1", FieldCoordinate::new(5, 6), ACTIVE_STANDING);
        assert!(!UtilPlayer::can_gaze(&game, "h1"));
    }

    #[test]
    fn find_stand_up_assists_no_friendly_adjacent_returns_zero() {
        let mut game = minimal_game();
        add_player(&mut game, true, "h1", FieldCoordinate::new(5, 5), ACTIVE_STANDING);
        assert_eq!(UtilPlayer::find_stand_up_assists(&game, "h1"), 0);
    }

    #[test]
    fn find_stand_up_assists_friendly_not_pressured_counts() {
        let mut game = minimal_game();
        add_player(&mut game, true, "h1", FieldCoordinate::new(5, 5), ACTIVE_STANDING);
        // h2 is adjacent to h1 and has no opposing tacklezones adjacent to h2
        add_player(&mut game, true, "h2", FieldCoordinate::new(6, 5), ACTIVE_STANDING);
        assert_eq!(UtilPlayer::find_stand_up_assists(&game, "h1"), 1);
    }

    #[test]
    fn find_stand_up_assists_friendly_under_pressure_does_not_count() {
        let mut game = minimal_game();
        add_player(&mut game, true, "h1", FieldCoordinate::new(5, 5), ACTIVE_STANDING);
        add_player(&mut game, true, "h2", FieldCoordinate::new(6, 5), ACTIVE_STANDING);
        // Opposing player adjacent to h2 — h2 is pressured, should not count
        add_player(&mut game, false, "a1", FieldCoordinate::new(7, 5), ACTIVE_STANDING);
        assert_eq!(UtilPlayer::find_stand_up_assists(&game, "h1"), 0);
    }

    #[test]
    fn find_stand_up_assists_two_unpressured_friendlies() {
        let mut game = minimal_game();
        add_player(&mut game, true, "h1", FieldCoordinate::new(5, 5), ACTIVE_STANDING);
        add_player(&mut game, true, "h2", FieldCoordinate::new(6, 5), ACTIVE_STANDING);
        add_player(&mut game, true, "h3", FieldCoordinate::new(5, 6), ACTIVE_STANDING);
        assert_eq!(UtilPlayer::find_stand_up_assists(&game, "h1"), 2);
    }

    #[test]
    fn find_standing_or_prone_players_returns_non_stunned_team_mates() {
        use crate::enums::PS_STUNNED;
        let mut game = minimal_game();
        add_player(&mut game, true, "h1", FieldCoordinate::new(5, 5), ACTIVE_STANDING);
        add_player(&mut game, true, "h2", FieldCoordinate::new(5, 6), ACTIVE_STANDING);
        let stunned = PlayerState::new(PS_STUNNED);
        add_player(&mut game, true, "h3", FieldCoordinate::new(5, 7), stunned);
        let team = game.team_home.clone();
        let result = UtilPlayer::find_standing_or_prone_players(
            &game, &team, FieldCoordinate::new(5, 5), 1
        );
        // h2 is adjacent and not stunned; h3 is stunned (excluded); h1 is origin (excluded)
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].id, "h2");
    }

    #[test]
    fn find_standing_or_prone_players_distance_2_includes_two_squares_away() {
        let mut game = minimal_game();
        add_player(&mut game, true, "h1", FieldCoordinate::new(5, 5), ACTIVE_STANDING);
        add_player(&mut game, true, "h2", FieldCoordinate::new(5, 7), ACTIVE_STANDING);
        let team = game.team_home.clone();
        let result = UtilPlayer::find_standing_or_prone_players(
            &game, &team, FieldCoordinate::new(5, 5), 2
        );
        assert!(result.iter().any(|p| p.id == "h2"), "should find player 2 squares away");
    }

    #[test]
    fn find_standing_or_prone_players_excludes_opposing_team() {
        let mut game = minimal_game();
        add_player(&mut game, false, "a1", FieldCoordinate::new(5, 6), ACTIVE_STANDING);
        let team = game.team_home.clone();
        let result = UtilPlayer::find_standing_or_prone_players(
            &game, &team, FieldCoordinate::new(5, 5), 1
        );
        assert!(result.is_empty(), "should not include opposing team players");
    }

    // PS_STUNNED base = 0x4; PS_PRONE base = 0x3 (see enums/player.rs constants)
    const STUNNED: PlayerState = PlayerState(crate::enums::PS_STUNNED);

    #[test]
    fn refresh_players_stunned_on_active_team_becomes_prone() {
        let mut game = minimal_game();
        game.home_playing = true;
        // home player is STUNNED; home_playing=true so home team is the "new active team"
        add_player(&mut game, true, "h1", FieldCoordinate::new(5, 5), STUNNED);
        UtilPlayer::refresh_players_for_turn_start(&mut game, &Default::default(), &Default::default());
        let ps = game.field_model.player_state("h1").unwrap();
        assert_eq!(ps.base(), crate::enums::PS_PRONE, "STUNNED on active team → PRONE");
    }

    #[test]
    fn refresh_players_blocked_becomes_standing() {
        use crate::enums::PS_BLOCKED;
        let mut game = minimal_game();
        game.home_playing = true;
        let blocked = PlayerState(PS_BLOCKED);
        add_player(&mut game, true, "h1", FieldCoordinate::new(5, 5), blocked);
        UtilPlayer::refresh_players_for_turn_start(&mut game, &Default::default(), &Default::default());
        let ps = game.field_model.player_state("h1").unwrap();
        assert_eq!(ps.base(), crate::enums::PS_STANDING, "BLOCKED → STANDING");
    }

    #[test]
    fn refresh_players_stunned_on_opponent_team_unchanged() {
        let mut game = minimal_game();
        game.home_playing = true;
        // away player is STUNNED; away team is NOT the active team → should not recover
        add_player(&mut game, false, "a1", FieldCoordinate::new(5, 5), STUNNED);
        UtilPlayer::refresh_players_for_turn_start(&mut game, &Default::default(), &Default::default());
        let ps = game.field_model.player_state("a1").unwrap();
        assert_eq!(ps.base(), crate::enums::PS_STUNNED, "STUNNED on opponent stays STUNNED");
    }

    #[test]
    fn field_model_clear_track_numbers_is_no_op() {
        let mut fm = crate::model::field_model::FieldModel::new();
        fm.clear_track_numbers(); // should not panic
    }

    // PS_PRONE(0x3) = prone, no tacklezones
    const PRONE: PlayerState = PlayerState(0x3);

    #[test]
    fn find_offensive_foul_assists_no_assistants() {
        let mut game = minimal_game();
        add_player(&mut game, true, "att", FieldCoordinate::new(5, 5), ACTIVE_STANDING);
        // def is prone (typical for foul victim) — no tacklezones
        add_player(&mut game, false, "def", FieldCoordinate::new(5, 6), PRONE);
        // No other attacker-team player adjacent to def
        assert_eq!(UtilPlayer::find_offensive_foul_assists(&game, "att", "def"), 0);
    }

    #[test]
    fn find_offensive_foul_assists_one_free_assistant() {
        let mut game = minimal_game();
        add_player(&mut game, true, "att", FieldCoordinate::new(5, 5), ACTIVE_STANDING);
        // def is prone — no tacklezones (cannot mark assist1)
        add_player(&mut game, false, "def", FieldCoordinate::new(7, 7), PRONE);
        // assist1 adjacent to def, no standing defender adjacent to assist1
        add_player(&mut game, true, "assist1", FieldCoordinate::new(7, 6), ACTIVE_STANDING);
        assert_eq!(UtilPlayer::find_offensive_foul_assists(&game, "att", "def"), 1);
    }

    /// Java bb2020 SkillMechanic.canAlwaysAssistFoul needs SNEAKY_GIT_AS_FOUL_GUARD as well as
    /// the property: a marked Sneaky Git gives no foul assist unless the option is on.
    #[test]
    fn bb2020_marked_sneaky_git_assists_only_with_the_option() {
        let mut game = minimal_game();
        game.rules = Rules::Bb2020;
        add_player(&mut game, true, "att", FieldCoordinate::new(5, 5), ACTIVE_STANDING);
        add_player(&mut game, false, "def", FieldCoordinate::new(7, 7), PRONE);
        add_skilled_player(&mut game, true, "git", FieldCoordinate::new(7, 6), ACTIVE_STANDING, SkillId::SneakyGit);
        add_player(&mut game, false, "def2", FieldCoordinate::new(7, 5), ACTIVE_STANDING);
        assert_eq!(UtilPlayer::find_offensive_foul_assists(&game, "att", "def"), 0);
        game.options.set("sneakyGitAsFoulGuard", "true");
        assert_eq!(UtilPlayer::find_offensive_foul_assists(&game, "att", "def"), 1);
    }

    /// Java bb2025/SneakyGit registers NO property (its canAlwaysAssistFouls moved to
    /// PutTheBootIn): a marked bb2025 Sneaky Git gives no foul assist, a marked Put the Boot In
    /// does (§M 2b(q), goblin_sk bb2025 seed 9).
    #[test]
    fn bb2025_marked_sneaky_git_is_no_foul_assist_but_put_the_boot_in_is() {
        let mut game = minimal_game();
        game.rules = Rules::Bb2025;
        add_player(&mut game, true, "att", FieldCoordinate::new(5, 5), ACTIVE_STANDING);
        add_player(&mut game, false, "def", FieldCoordinate::new(7, 7), PRONE);
        add_skilled_player(&mut game, true, "git", FieldCoordinate::new(7, 6), ACTIVE_STANDING, SkillId::SneakyGit);
        add_player(&mut game, false, "def2", FieldCoordinate::new(7, 5), ACTIVE_STANDING);
        assert_eq!(UtilPlayer::find_offensive_foul_assists(&game, "att", "def"), 0);
        add_skilled_player(&mut game, true, "boot", FieldCoordinate::new(8, 6), ACTIVE_STANDING, SkillId::PutTheBootIn);
        assert_eq!(UtilPlayer::find_offensive_foul_assists(&game, "att", "def"), 1);
    }

    #[test]
    fn find_offensive_foul_assists_assistant_marked_by_standing_defender() {
        let mut game = minimal_game();
        add_player(&mut game, true, "att", FieldCoordinate::new(5, 5), ACTIVE_STANDING);
        add_player(&mut game, false, "def", FieldCoordinate::new(7, 7), PRONE);
        add_player(&mut game, true, "assist1", FieldCoordinate::new(7, 6), ACTIVE_STANDING);
        // A standing defender adjacent to assist1 marks it
        add_player(&mut game, false, "def2", FieldCoordinate::new(7, 5), ACTIVE_STANDING);
        assert_eq!(UtilPlayer::find_offensive_foul_assists(&game, "att", "def"), 0);
    }

    #[test]
    fn find_defensive_foul_assists_no_assistants() {
        let mut game = minimal_game();
        add_player(&mut game, true, "att", FieldCoordinate::new(5, 5), ACTIVE_STANDING);
        add_player(&mut game, false, "def", FieldCoordinate::new(5, 6), PRONE);
        assert_eq!(UtilPlayer::find_defensive_foul_assists(&game, "att", "def"), 0);
    }

    #[test]
    fn find_defensive_foul_assists_one_free_assistant() {
        let mut game = minimal_game();
        // att at (5,5); def2 (defender) at (5,6) adjacent to att; att is the only attacker adjacent
        // to def2 (< 2), so def2 counts as a defensive assist
        add_player(&mut game, true, "att", FieldCoordinate::new(5, 5), ACTIVE_STANDING);
        add_player(&mut game, false, "def", FieldCoordinate::new(10, 10), PRONE);
        add_player(&mut game, false, "def2", FieldCoordinate::new(5, 6), ACTIVE_STANDING);
        assert_eq!(UtilPlayer::find_defensive_foul_assists(&game, "att", "def"), 1);
    }

    #[test]
    fn refresh_removes_enhancements_for_all_players() {
        use std::collections::HashSet;
        use crate::enums::{SkillId, PS_STANDING};
        let mut game = minimal_game();
        let ps = PlayerState(PS_STANDING);
        add_player(&mut game, true, "h1", FieldCoordinate::new(5, 5), ps);
        add_player(&mut game, false, "a1", FieldCoordinate::new(10, 5), ps);
        // Give each player a "Wisdom of the White Dwarf" enhancement
        game.team_home.players.iter_mut().find(|p| p.id == "h1").unwrap()
            .add_prayer_skill("Wisdom of the White Dwarf", SkillId::Dodge, None);
        game.team_away.players.iter_mut().find(|p| p.id == "a1").unwrap()
            .add_prayer_skill("Wisdom of the White Dwarf", SkillId::Sprint, None);
        let mut to_remove = HashSet::new();
        to_remove.insert("Wisdom of the White Dwarf".to_string());
        UtilPlayer::refresh_players_for_turn_start(&mut game, &to_remove, &Default::default());
        let h1 = game.team_home.players.iter().find(|p| p.id == "h1").unwrap();
        let a1 = game.team_away.players.iter().find(|p| p.id == "a1").unwrap();
        assert!(h1.temporary_skills.is_empty(), "wisdom enhancement removed from home");
        assert!(a1.temporary_skills.is_empty(), "wisdom enhancement removed from away");
    }

    #[test]
    fn refresh_removes_conditional_enhancements_only_when_not_setting_active() {
        use std::collections::HashSet;
        use crate::enums::{SkillId, PS_STANDING};
        let mut game = minimal_game();
        let ps = PlayerState(PS_STANDING);
        game.home_playing = true;
        // h1 (home) sets active=false if has_to_miss_turn; use a player without that skill
        add_player(&mut game, true, "h1", FieldCoordinate::new(5, 5), ps);
        add_player(&mut game, false, "a1", FieldCoordinate::new(10, 5), ps);
        game.team_home.players.iter_mut().find(|p| p.id == "h1").unwrap()
            .add_prayer_skill("ConditionalSkill", SkillId::Dodge, None);
        game.team_away.players.iter_mut().find(|p| p.id == "a1").unwrap()
            .add_prayer_skill("ConditionalSkill", SkillId::Sprint, None);
        // conditional set for "ConditionalSkill" — only removes when NOT setting active
        let mut cond_remove = HashSet::new();
        cond_remove.insert("ConditionalSkill".to_string());
        UtilPlayer::refresh_players_for_turn_start(&mut game, &Default::default(), &cond_remove);
        // h1 is home, home_playing=true → player_on_team_from_last_turn=false → set_active = !has_to_miss_turn
        // a1 is away, home_playing=true → player_on_team_from_last_turn=true → set_active=true
        // Both h1 and a1 should keep the skill (both set active)
        let h1 = game.team_home.players.iter().find(|p| p.id == "h1").unwrap();
        let a1 = game.team_away.players.iter().find(|p| p.id == "a1").unwrap();
        assert!(!h1.temporary_skills.is_empty(), "active player keeps conditional skill");
        assert!(!a1.temporary_skills.is_empty(), "active player keeps conditional skill");
    }

    // ── partner_marks_defender ────────────────────────────────────────────────

    fn add_skilled_player(game: &mut Game, home: bool, id: &str, coord: FieldCoordinate, state: PlayerState, skill: crate::enums::SkillId) {
        use crate::model::skill_def::SkillWithValue;
        let mut p = minimal_player(id);
        p.starting_skills.push(SkillWithValue::new(skill));
        if home { game.team_home.players.push(p); } else { game.team_away.players.push(p); }
        game.field_model.set_player_coordinate(id, coord);
        game.field_model.set_player_state(id, state);
    }

    #[test]
    fn partner_marks_defender_returns_false_when_defender_not_on_field() {
        use crate::enums::SkillId;
        let mut game = minimal_game();
        // defender added to team list but no coordinate → not on field
        game.team_home.players.push(minimal_player("def"));
        assert!(!UtilPlayer::partner_marks_defender(&game, "def", SkillId::ASneakyPair));
    }

    #[test]
    fn partner_marks_defender_returns_false_with_one_adjacent_partner() {
        use crate::enums::SkillId;
        let mut game = minimal_game();
        add_player(&mut game, true, "def", FieldCoordinate::new(5, 5), ACTIVE_STANDING);
        add_skilled_player(&mut game, false, "a1", FieldCoordinate::new(6, 5), ACTIVE_STANDING, SkillId::ASneakyPair);
        // Only 1 adjacent attacker with the skill — need more than 1
        assert!(!UtilPlayer::partner_marks_defender(&game, "def", SkillId::ASneakyPair));
    }

    #[test]
    fn partner_marks_defender_returns_true_with_two_adjacent_partners() {
        use crate::enums::SkillId;
        let mut game = minimal_game();
        add_player(&mut game, true, "def", FieldCoordinate::new(5, 5), ACTIVE_STANDING);
        add_skilled_player(&mut game, false, "a1", FieldCoordinate::new(6, 5), ACTIVE_STANDING, SkillId::ASneakyPair);
        add_skilled_player(&mut game, false, "a2", FieldCoordinate::new(5, 6), ACTIVE_STANDING, SkillId::ASneakyPair);
        // 2 adjacent attackers with the skill → true
        assert!(UtilPlayer::partner_marks_defender(&game, "def", SkillId::ASneakyPair));
    }

    #[test]
    fn partner_marks_defender_returns_false_when_only_one_has_skill() {
        use crate::enums::SkillId;
        let mut game = minimal_game();
        add_player(&mut game, true, "def", FieldCoordinate::new(5, 5), ACTIVE_STANDING);
        add_skilled_player(&mut game, false, "a1", FieldCoordinate::new(6, 5), ACTIVE_STANDING, SkillId::ASneakyPair);
        // a2 is adjacent but has no skill
        add_player(&mut game, false, "a2", FieldCoordinate::new(5, 6), ACTIVE_STANDING);
        assert!(!UtilPlayer::partner_marks_defender(&game, "def", SkillId::ASneakyPair));
    }

    /// §U1.5 DIVING_TACKLE_NOT_PINNED, the Java test `UtilPlayerFindEligibleDivingTacklersTest`
    /// (upstream 7cea3b6aa): a chomped or a rooted Diving Tackler is not eligible at the head
    /// (`UtilPlayer.java:680-686`); 3.2.0 `UtilPlayer.java:655-664` keeps all three.
    #[test]
    fn pinned_diving_tacklers_are_not_eligible_from_the_switch_on() {
        use crate::model::server_revision::ServerRevision;
        for (rev, want) in [(ServerRevision::base(), vec!["chomped", "rooted", "tackler"]),
                            (ServerRevision::at("1121").unwrap(), vec!["chomped", "rooted", "tackler"]),
                            (ServerRevision::at("u14head").unwrap(), vec!["tackler"])] {
            let mut game = minimal_game();
            game.server_revision = rev;
            add_player(&mut game, true, "dodger", FieldCoordinate::new(5, 5), ACTIVE_STANDING);
            game.acting_player.player_id = Some("dodger".into());
            add_skilled_player(&mut game, false, "tackler", FieldCoordinate::new(4, 6), ACTIVE_STANDING, SkillId::DivingTackle);
            add_skilled_player(&mut game, false, "chomped", FieldCoordinate::new(5, 6),
                ACTIVE_STANDING.change_chomped(true), SkillId::DivingTackle);
            add_skilled_player(&mut game, false, "rooted", FieldCoordinate::new(4, 4),
                ACTIVE_STANDING.change_rooted(true), SkillId::DivingTackle);
            let mut got: Vec<String> = UtilPlayer::find_eligible_diving_tacklers(
                &game, FieldCoordinate::new(5, 5), FieldCoordinate::new(6, 5), false).into_iter().cloned().collect();
            got.sort();
            assert_eq!(got, want, "{rev:?}");
            let mut jump = UtilPlayer::find_eligible_jump_tacklers(&game, FieldCoordinate::new(5, 5), FieldCoordinate::new(7, 5));
            jump.sort();
            assert_eq!(jump, want, "{rev:?} (jump)");
        }
    }
}
