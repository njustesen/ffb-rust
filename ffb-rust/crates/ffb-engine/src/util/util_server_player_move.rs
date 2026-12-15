/// 1:1 translation of com.fumbbl.ffb.server.util.UtilServerPlayerMove.
///
/// Public methods:
///   - isValidMove (two overloads: ClientCommandMove / ClientCommandBlitzMove)
///   - updateMoveSquares(GameState, boolean jumping)
///   - fetchMoveStack (two overloads)
///   - fetchFromSquare (two overloads)
///
/// updateMoveSquares/addMoveSquare are fully ported: movesRandomly (Ball & Chain),
/// PASS_BLOCK (OnTheBallMechanic.validPassBlockMove), KICKOFF_RETURN (own-half bounds),
/// jump validity (JumpMechanic.isValidJump), dodging (ignoreTacklezonesWhenMoving +
/// UtilPlayer.findTacklezones) with DodgeModifierFactory minimum roll, jump minimum
/// roll via JumpModifierFactory, and GFI minimum roll via GoForItModifierFactory.
/// no-op: actingPlayer.isJumpsWithoutModifiers() (Java) has no Rust ActingPlayer field
///        yet — jump modifiers are always applied.
use ffb_model::enums::TurnMode;
use ffb_model::model::game::Game;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::types::{FieldCoordinate, FieldCoordinateBounds, MoveSquare};
use ffb_model::util::util_player::UtilPlayer;
use ffb_mechanics::jump_mechanic::JumpMechanic as _;
use ffb_mechanics::on_the_ball_mechanic::OnTheBallMechanic as _;
use ffb_mechanics::modifiers::dodge_context::DodgeContext;
use ffb_mechanics::modifiers::dodge_modifier::DodgeModifier;
use ffb_mechanics::modifiers::dodge_modifier_factory::DodgeModifierFactory;
use ffb_mechanics::modifiers::go_for_it_context::GoForItContext;
use ffb_mechanics::modifiers::go_for_it_modifier::GoForItModifier;
use ffb_mechanics::modifiers::go_for_it_modifier_factory::GoForItModifierFactory;
use ffb_mechanics::modifiers::jump_context::JumpContext;
use ffb_mechanics::modifiers::jump_modifier_factory::JumpModifierFactory;

pub struct UtilServerPlayerMove;

impl UtilServerPlayerMove {
    /// Java: UtilServerPlayerMove.fetchMoveStack(FieldCoordinate[], boolean homeCommand)
    ///
    /// Transforms coordinates from the away perspective to the home perspective
    /// when homeCommand is false.
    pub fn fetch_move_stack(coordinates_to: &[FieldCoordinate], home_command: bool) -> Vec<FieldCoordinate> {
        if coordinates_to.is_empty() {
            return vec![];
        }
        if home_command {
            coordinates_to.to_vec()
        } else {
            coordinates_to.iter().map(|c| c.transform()).collect()
        }
    }

    /// Java: UtilServerPlayerMove.fetchFromSquare(FieldCoordinate, boolean homeCommand)
    ///
    /// Transforms the from-coordinate from the away perspective when homeCommand is false.
    pub fn fetch_from_square(from: FieldCoordinate, home_command: bool) -> FieldCoordinate {
        if home_command { from } else { from.transform() }
    }

    /// Upstream (after 3.2.0, §U1.5 TRIM_UNSAFE_MOVE_STACK) `trimUnsafeMoveStack(gameState,
    /// coordinateFrom, moveStack, jumping)` as it stands at 0909 (2986325bc + 8ae0f7c65,
    /// UtilServerPlayerMove.java:212-262): the first square must be adjacent, or with `jumping` a
    /// valid jump (`JumpMechanic.isValidJump`), else the path is emptied; every later square that
    /// would need a roll (not adjacent, a dodge, a rush) is cut together with the rest.
    pub fn trim_unsafe_move_stack(game: &Game, coordinate_from: Option<FieldCoordinate>,
                                  move_stack: &[FieldCoordinate], jumping: bool) -> Vec<FieldCoordinate> {
        let Some(from) = coordinate_from.filter(|_| !move_stack.is_empty()) else { return move_stack.to_vec() };
        let Some(player) = game.acting_player.player_id.as_deref().and_then(|id| game.player(id)) else {
            return move_stack.to_vec();
        };
        let first = move_stack[0];
        if jumping {
            if !crate::mechanic::jump_mechanic_for(game.rules).is_valid_jump(game, player, from, first) {
                return Vec::new();
            }
        } else if from.distance_in_steps(first) != 1 {
            return Vec::new();
        }
        let mut previous = first;
        let mut simulated_current_move = game.acting_player.current_move + if jumping { 2 } else { 1 };
        for (i, &coordinate) in move_stack.iter().enumerate().skip(1) {
            if Self::step_requires_roll(game, player, previous, coordinate, simulated_current_move) {
                return move_stack[..i].to_vec();
            }
            simulated_current_move += 1;
            previous = coordinate;
        }
        move_stack.to_vec()
    }

    /// Upstream 0909 `stepRequiresRoll` (UtilServerPlayerMove.java:265-277): not adjacent, or a
    /// dodge out of `from` (tackle zones at that square, unless ignoreTacklezonesWhenMoving), or a
    /// rush.
    fn step_requires_roll(game: &Game, player: &ffb_model::model::Player, from: FieldCoordinate, to: FieldCoordinate,
                          simulated_current_move: i32) -> bool {
        if from.distance_in_steps(to) != 1 {
            return true;
        }
        let other_team = UtilPlayer::find_other_team(game, &player.id);
        let dodging = !player.has_skill_property(NamedProperties::IGNORE_TACKLEZONES_WHEN_MOVING)
            && !UtilPlayer::find_adjacent_players_with_tacklezones(game, other_team, from, false).is_empty();
        dodging || Self::simulated_go_for_it(game, player, simulated_current_move)
    }

    /// Upstream 0909 `simulatedGoForIt` (:279-289); 1121 (:280, n281 43a845f6c) tests
    /// `isPassBlock()`, the same as 0909's `== PASS_BLOCK` wherever DUMP_OFF_PASS_BLOCK is unset.
    fn simulated_go_for_it(game: &Game, player: &ffb_model::model::Player, simulated_current_move: i32) -> bool {
        if game.turn_mode == TurnMode::KickoffReturn || game.turn_mode.is_pass_block() {
            return false;
        }
        let ap = &game.acting_player;
        if ap.standing_up && !ap.acted() && !player.has_skill_property(NamedProperties::CAN_STAND_UP_FOR_FREE) {
            return 3 >= player.movement_with_modifiers();
        }
        simulated_current_move >= player.movement_with_modifiers()
    }

    /// Java: UtilServerPlayerMove.isValidMove(GameState, coordinateFrom, homeCommand)
    ///
    /// Checks that the acting player is at coordinateFrom. Drops the command if not
    /// (command out-of-sync). In this headless port we simply check the field model.
    pub fn is_valid_move(game: &Game, coordinate_from: FieldCoordinate, _home_command: bool) -> bool {
        let acting_id = match &game.acting_player.player_id {
            Some(id) => id,
            None => return false,
        };
        match game.field_model.player_coordinate(acting_id) {
            Some(player_coord) => player_coord == coordinate_from,
            None => false,
        }
    }

    /// Java: UtilServerPlayerMove.updateMoveSquares(GameState, boolean jumping)
    ///
    /// Recomputes which squares the acting player can legally move to and stores
    /// them in FieldModel.move_squares — including per-square minimum dodge and
    /// GFI rolls (via addMoveSquare), which StepInitMoving reads to set
    /// actingPlayer.dodging / goesForIt.
    pub fn update_move_squares(game: &mut Game, jumping: bool) {
        // Java: if (actingPlayer.getPlayer() != null) { fieldModel.clearMoveSquares(); ... }
        let acting_id = match game.acting_player.player_id.clone() {
            Some(id) => id,
            None => return,
        };
        game.field_model.move_squares.clear();

        let player_coord = match game.field_model.player_coordinate(&acting_id) {
            Some(c) => c,
            None => return,
        };

        let action_is_moving = game.acting_player.player_action
            .map(|a| a.is_moving())
            .unwrap_or(false);

        // Java: actingPlayer.getPlayerAction().isMoving()
        //       && UtilPlayer.isNextMovePossible(game, jumping)
        //       && FieldCoordinateBounds.FIELD.isInBounds(playerCoordinate)
        if !action_is_moving
            || !UtilPlayer::is_next_move_possible(game, jumping)
            || !FieldCoordinateBounds::FIELD.is_in_bounds(player_coord)
        {
            return;
        }

        // Java: if (actingPlayer.getPlayer().hasSkillProperty(NamedProperties.movesRandomly))
        let moves_randomly = game.player(&acting_id)
            .map(|p| p.has_skill_property(NamedProperties::MOVES_RANDOMLY))
            .unwrap_or(false);
        if moves_randomly {
            for x in [-1i32, 1] {
                let move_coordinate = player_coord.add(x, 0);
                if FieldCoordinateBounds::FIELD.is_in_bounds(move_coordinate) {
                    Self::add_move_square(game, jumping, move_coordinate);
                }
            }
            for y in [-1i32, 1] {
                let move_coordinate = player_coord.add(0, y);
                if FieldCoordinateBounds::FIELD.is_in_bounds(move_coordinate) {
                    Self::add_move_square(game, jumping, move_coordinate);
                }
            }
            return;
        }

        // Java: steps=2 for jump, 1 otherwise. findAdjacentCoordinates(playerCoordinate, FIELD, steps, false)
        let adjacent: Vec<FieldCoordinate> = if jumping {
            let mut coords = Vec::new();
            for dx in -2i32..=2 {
                for dy in -2i32..=2 {
                    if dx == 0 && dy == 0 { continue; }
                    let c = player_coord.add(dx, dy);
                    if FieldCoordinateBounds::FIELD.is_in_bounds(c) { coords.push(c); }
                }
            }
            coords
        } else {
            game.field_model.adjacent_on_pitch(player_coord)
        };

        // Java: validPassBlockCoordinates / canStillJump / onTheBallMechanic (computed before the loop)
        let valid_pass_block_coordinates = ffb_model::util::passing::find_valid_pass_block_end_coordinates(game);
        let jump_mechanic = crate::mechanic::jump_mechanic_for(game.rules);
        let can_still_jump = jump_mechanic.can_still_jump(game, &game.acting_player);
        let on_the_ball_mechanic = crate::mechanic::on_the_ball_mechanic_for(game.rules);

        for coordinate in adjacent {
            if game.field_model.player_at(coordinate).is_some() { continue; }
            match game.turn_mode {
                // Java: TurnMode.PASS_BLOCK → onTheBallMechanic.validPassBlockMove(...)
                // (1121 UtilServerPlayerMove.java:109, n281: `isPassBlock()`).
                TurnMode::PassBlock | TurnMode::DumpOffPassBlock => {
                    let distance = coordinate.distance_in_steps(player_coord);
                    let acting = game.acting_player.clone();
                    if on_the_ball_mechanic.valid_pass_block_move(
                        game, &acting, player_coord, coordinate,
                        &valid_pass_block_coordinates, can_still_jump, distance,
                    ) {
                        Self::add_move_square(game, jumping, coordinate);
                    }
                }
                // Java: TurnMode.KICKOFF_RETURN → own-half bounds check
                TurnMode::KickoffReturn => {
                    let bounds = if game.home_playing {
                        FieldCoordinateBounds::HALF_HOME
                    } else {
                        FieldCoordinateBounds::HALF_AWAY
                    };
                    if bounds.is_in_bounds(coordinate) {
                        Self::add_move_square(game, jumping, coordinate);
                    }
                }
                _ => Self::add_move_square(game, jumping, coordinate),
            }
        }
    }

    /// Java: UtilServerPlayerMove.addMoveSquare(GameState, boolean jumping, FieldCoordinate)
    ///
    /// Computes the square's minimum dodge roll (0 = no dodge needed) and minimum
    /// GFI roll (0 = no GFI needed) and adds the MoveSquare to the field model.
    fn add_move_square(game: &mut Game, jumping: bool, coordinate: FieldCoordinate) {
        let Some(acting_id) = game.acting_player.player_id.clone() else { return; };
        let Some(player_coord) = game.field_model.player_coordinate(&acting_id) else { return; };

        // Java: if (jumping && !jumpMechanic.isValidJump(game, player, playerCoordinate, coordinate)) return;
        if jumping {
            let mechanic = crate::mechanic::jump_mechanic_for(game.rules);
            let valid = game.player(&acting_id)
                .map(|p| mechanic.is_valid_jump(game, p, player_coord, coordinate))
                .unwrap_or(false);
            if !valid { return; }
        }

        // Java: dodging = !actingPlayer.getPlayer().hasSkillProperty(ignoreTacklezonesWhenMoving)
        //                 && (UtilPlayer.findTacklezones(game, actingPlayer.getPlayer()) > 0)
        let dodging = game.player(&acting_id)
            .map(|p| !p.has_skill_property(NamedProperties::IGNORE_TACKLEZONES_WHEN_MOVING))
            .unwrap_or(false)
            && UtilPlayer::find_tacklezones(game, &acting_id) > 0;

        let go_for_it: bool;
        let mut minimum_roll_dodge = 0i32;
        if jumping {
            // Java: minimumRollDodge = mechanic.minimumRollJump(player, jumpModifiers)
            // Java: if (!actingPlayer.isJumpsWithoutModifiers()) jumpModifiers = findModifiers(...)
            let without_modifiers = game.acting_player.jumps_without_modifiers;
            // Java AgilityMechanic.minimumRollJump: bb2016 (mechanics/bb2016/AgilityMechanic)
            // starts from agilityRollBase(AG) = 7 - min(AG, 6); bb2020/bb2025 from AG itself
            // (FUMBBL 1964257 tape command 207: an AG3 Very Long Legs leaper is 3+, not 2+).
            let jump_base = |agility: i32| if game.rules == ffb_model::enums::Rules::Bb2016 {
                7 - agility.min(6)
            } else {
                agility
            };
            if let Some(player) = game.player(&acting_id).filter(|_| without_modifiers) {
                minimum_roll_dodge = jump_base(player.agility_with_modifiers()).max(2);
            } else if crate::util::jump_modifier_selection_service::rework_on(game) {
                // §U1.5 OPTIONAL_DODGE_MODIFIERS (n255/n256/n263; 1121 UtilServerPlayerMove.java:147-153
                // with the 4-arg JumpContext, bb2025 JumpModifierFactory.findUndeclaredModifiers
                // :134-147): every every-turn optional modifier and an undeclared Diving Tackle.
                let mods = crate::util::jump_modifier_selection_service::find_undeclared(
                    game, &acting_id, player_coord, coordinate);
                minimum_roll_dodge = crate::util::jump_modifier_selection_service::minimum_roll_jump(game, &acting_id, &mods);
            } else if let Some(player) = game.player(&acting_id) {
                let ctx = JumpContext::new(game, player, player_coord, coordinate);
                let factory = JumpModifierFactory::for_rules(game.rules);
                let mods = factory.find_applicable(&ctx);
                let accumulated: i32 = mods.iter().map(|m| m.get_modifier()).sum();
                let count = mods.len() as i32;
                let skill_mods = factory.find_skill_modifiers(&ctx, accumulated, count);
                let total: i32 = mods.iter().map(|m| m.get_modifier())
                    .chain(skill_mods.iter().map(|m| m.get_modifier()))
                    .sum();
                minimum_roll_dodge = (jump_base(player.agility_with_modifiers()) + total).max(2);
            }
            // Java: goForIt for jump — standing-up players without canStandUpForFree
            //       compare 3 + distance, others currentMove + distance, vs movement.
            let (movement, can_stand_free) = game.player(&acting_id)
                .map(|p| (p.movement_with_modifiers(), p.has_skill_property(NamedProperties::CAN_STAND_UP_FOR_FREE)))
                .unwrap_or((0, false));
            let distance = player_coord.distance_in_steps(coordinate);
            let ap = &game.acting_player;
            // Java `!actingPlayer.hasActed()` is computed (ActingPlayer :461-464): acted(), never
            // the bare stored flag, which stays false after a move (1965516 tape command 1060).
            go_for_it = if ap.standing_up && !ap.acted() && !can_stand_free {
                (3 + distance) > movement
            } else {
                (ap.current_move + distance) > movement
            };
        } else {
            // Java: goForIt = UtilPlayer.isNextMoveGoingForIt(game)
            go_for_it = UtilPlayer::is_next_move_going_for_it(game);
            if dodging && game.rules == ffb_model::enums::Rules::Bb2025
                && game.server_revision.is_on(ffb_model::model::server_revision::sw::OPTIONAL_DODGE_MODIFIERS)
            {
                // §U1.5 OPTIONAL_DODGE_MODIFIERS (1121 UtilServerPlayerMove.java:162-164 → bb2025
                // AgilityMechanic.minimumRollDodgePreview :57-82).
                let acting = game.acting_player.clone();
                minimum_roll_dodge = crate::util::dodge_modifier_selection_service::minimum_roll_dodge_preview(
                    game, &acting, player_coord, coordinate);
            } else if dodging {
                // Java: DodgeModifierFactory.findModifiers(DodgeContext) →
                //       mechanic.minimumRollDodge(game, player, dodgeModifiers)
                let acting = game.acting_player.clone();
                let ctx = DodgeContext::new(game, &acting, player_coord, coordinate);
                let factory = DodgeModifierFactory::for_rules(game.rules);
                let mods = factory.find_applicable(&ctx);
                let skill_mods = factory.find_skill_modifiers(&ctx);
                let all: Vec<&DodgeModifier> = mods.iter().copied().chain(skill_mods.iter()).collect();
                let agility = game.player(&acting_id).map(|p| p.agility as i32).unwrap_or(3);
                // Edition-aware: bb2016 uses the OLD AG scale ((7-stat)-1+total); bb2020/25 use
                // agility+total. See DodgeModifierFactory::minimum_roll_edition.
                let strength = game.player(&acting_id).map(|p| p.strength as i32).unwrap_or(3);
                minimum_roll_dodge = DodgeModifierFactory::minimum_roll_edition(strength, agility, &all, game.rules);
            }
        }

        // Java: if (goForIt) minimumRollGoForIt = DiceInterpreter.minimumRollGoingForIt(goForItModifiers)
        let mut minimum_roll_gfi = 0i32;
        if go_for_it {
            let factory = GoForItModifierFactory::for_rules(game.rules);
            minimum_roll_gfi = if let Some(player) = game.player(&acting_id) {
                // Java: `new GoForItContext(game, actingPlayer.getPlayer(),
                // pGameState.getPrayerState().getMolesUnderThePitch())`
                // (`UtilServerPlayerMove.java:173`). See the note in bb2025 `step_go_for_it.rs`.
                let moles = game.prayer_state.get_moles_under_the_pitch().clone();
                let ctx = GoForItContext::new_with_moles(game, player, moles);
                let mods = factory.find_applicable(&ctx);
                let card_mods = factory.find_card_modifiers(&ctx);
                // `factory.findModifiers` includes the skill-registered ones (Drunkard +1), as
                // StepGoForIt's roll does; the move squares showed a Drunkard rushing at 2+ where
                // Java shows 3+ (FUMBBL replay 1965652 cmd 91).
                let skill_mods = factory.find_skill_modifiers(&ctx);
                let all: Vec<&GoForItModifier> = mods.iter().copied().chain(card_mods.iter()).chain(skill_mods.iter()).collect();
                GoForItModifierFactory::minimum_roll_going_for_it(&all)
            } else {
                2
            };
        }

        game.field_model.add_move_square(MoveSquare::new(coordinate, minimum_roll_dodge, minimum_roll_gfi));
    }
}

impl Default for UtilServerPlayerMove {
    fn default() -> Self { Self }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffb_model::model::game::Game;
    use ffb_model::model::team::Team;
    use ffb_model::enums::{Rules, PlayerAction, PlayerState, PS_STANDING};
    use ffb_model::types::FieldCoordinate;

    fn empty_team(id: &str) -> Team {
        Team {
            id: id.into(), name: id.into(), race: "Human".into(),
            roster_id: "human".into(), coach: "Coach".into(),
            rerolls: 0, apothecaries: 0, bribes: 0, master_chefs: 0,
            prayers_to_nuffle: 0, bloodweiser_kegs: 0, riotous_rookies: 0,
            cheerleaders: 0, assistant_coaches: 0, fan_factor: 0,
            dedicated_fans: 0, team_value: 0, treasury: 0,
            special_rules: vec![], players: vec![],
            vampire_lord: false, roster: None, base_icon_path: None, logo_url: None,
            necromancer: false,
        }
    }

    fn make_game() -> Game {
        Game::new(empty_team("home"), empty_team("away"), Rules::Bb2020)
    }

    /// Adds a real Player to a team (required since update_move_squares now runs the
    /// Java-faithful UtilPlayer::is_next_move_possible / find_tacklezones guards).
    fn add_player(game: &mut Game, home: bool, id: &str, coord: FieldCoordinate) {
        use ffb_model::model::player::Player;
        use ffb_model::enums::{PlayerType, PlayerGender};
        let team = if home { &mut game.team_home } else { &mut game.team_away };
        team.players.push(Player {
            id: id.into(), name: id.into(), nr: 1, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![],
            current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.field_model.set_player_coordinate(id, coord);
        game.field_model.set_player_state(id, PlayerState(PS_STANDING).change_active(true));
    }

    // -- fetch_move_stack --

    #[test]
    fn fetch_move_stack_home_command_unchanged() {
        let coords = vec![FieldCoordinate::new(5, 7), FieldCoordinate::new(6, 7)];
        let result = UtilServerPlayerMove::fetch_move_stack(&coords, true);
        assert_eq!(result, coords);
    }

    #[test]
    fn fetch_move_stack_away_command_transforms() {
        let c = FieldCoordinate::new(10, 7);
        let result = UtilServerPlayerMove::fetch_move_stack(&[c], false);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0], c.transform());
    }

    #[test]
    fn fetch_move_stack_empty_input() {
        let result = UtilServerPlayerMove::fetch_move_stack(&[], true);
        assert!(result.is_empty());
    }

    // -- fetch_from_square --

    #[test]
    fn fetch_from_square_home_unchanged() {
        let c = FieldCoordinate::new(8, 5);
        assert_eq!(UtilServerPlayerMove::fetch_from_square(c, true), c);
    }

    #[test]
    fn fetch_from_square_away_transforms() {
        let c = FieldCoordinate::new(10, 7);
        assert_eq!(UtilServerPlayerMove::fetch_from_square(c, false), c.transform());
    }

    // -- is_valid_move --

    #[test]
    fn is_valid_move_true_when_player_at_coord() {
        let mut game = make_game();
        let coord = FieldCoordinate::new(5, 7);
        game.acting_player.player_id = Some("p1".to_string());
        game.field_model.set_player_coordinate("p1", coord);
        assert!(UtilServerPlayerMove::is_valid_move(&game, coord, true));
    }

    #[test]
    fn is_valid_move_false_when_player_elsewhere() {
        let mut game = make_game();
        let coord = FieldCoordinate::new(5, 7);
        let other = FieldCoordinate::new(6, 7);
        game.acting_player.player_id = Some("p1".to_string());
        game.field_model.set_player_coordinate("p1", coord);
        assert!(!UtilServerPlayerMove::is_valid_move(&game, other, true));
    }

    #[test]
    fn is_valid_move_false_when_no_acting_player() {
        let game = make_game();
        let coord = FieldCoordinate::new(5, 7);
        assert!(!UtilServerPlayerMove::is_valid_move(&game, coord, true));
    }

    // -- update_move_squares --

    #[test]
    fn update_move_squares_no_acting_player_is_noop() {
        let mut game = make_game();
        game.acting_player.player_id = None;
        UtilServerPlayerMove::update_move_squares(&mut game, false);
        assert!(game.field_model.move_squares.is_empty());
    }

    #[test]
    fn update_move_squares_not_moving_action_is_noop() {
        let mut game = make_game();
        let coord = FieldCoordinate::new(10, 7);
        game.acting_player.player_id = Some("p1".to_string());
        game.field_model.set_player_coordinate("p1", coord);
        game.field_model.set_player_state("p1", PlayerState(PS_STANDING));
        game.acting_player.player_action = Some(PlayerAction::Block);
        UtilServerPlayerMove::update_move_squares(&mut game, false);
        assert!(game.field_model.move_squares.is_empty());
    }

    #[test]
    fn update_move_squares_move_action_populates_squares() {
        let mut game = make_game();
        let coord = FieldCoordinate::new(10, 7);
        add_player(&mut game, true, "p1", coord);
        game.acting_player.player_id = Some("p1".to_string());
        game.acting_player.player_action = Some(PlayerAction::Move);
        UtilServerPlayerMove::update_move_squares(&mut game, false);
        assert!(!game.field_model.move_squares.is_empty());
    }

    #[test]
    fn update_move_squares_occupied_squares_excluded() {
        let mut game = make_game();
        let coord = FieldCoordinate::new(10, 7);
        let blocker_coord = FieldCoordinate::new(11, 7);
        add_player(&mut game, true, "p1", coord);
        game.acting_player.player_id = Some("p1".to_string());
        game.field_model.set_player_coordinate("blocker", blocker_coord);
        game.acting_player.player_action = Some(PlayerAction::Move);
        UtilServerPlayerMove::update_move_squares(&mut game, false);
        assert!(game.field_model.get_move_square(blocker_coord).is_none());
    }

    #[test]
    fn update_move_squares_clears_previous_squares() {
        let mut game = make_game();
        let coord = FieldCoordinate::new(10, 7);
        add_player(&mut game, true, "p1", coord);
        game.acting_player.player_id = Some("p1".to_string());
        game.acting_player.player_action = Some(PlayerAction::Move);
        // Add a stale square.
        game.field_model.add_move_square(MoveSquare::new(FieldCoordinate::new(0, 0), 0, 0));
        UtilServerPlayerMove::update_move_squares(&mut game, false);
        // Stale (0,0) is not adjacent to (10,7), so it should be gone.
        assert!(game.field_model.get_move_square(FieldCoordinate::new(0, 0)).is_none());
    }

    #[test]
    fn update_move_squares_no_adjacent_opponent_squares_not_dodging() {
        let mut game = make_game();
        let coord = FieldCoordinate::new(10, 7);
        add_player(&mut game, true, "p1", coord);
        game.acting_player.player_id = Some("p1".to_string());
        game.acting_player.player_action = Some(PlayerAction::Move);
        UtilServerPlayerMove::update_move_squares(&mut game, false);
        let square = game.field_model.get_move_square(FieldCoordinate::new(11, 7)).unwrap();
        assert!(!square.is_dodging(), "no tackle zones → no dodge required");
    }

    #[test]
    fn update_move_squares_leaving_tacklezone_marks_squares_dodging() {
        // Java: addMoveSquare — dodging = findTacklezones(actingPlayer) > 0, i.e. leaving a
        // square adjacent to a standing opponent requires a dodge to EVERY destination.
        let mut game = make_game();
        let coord = FieldCoordinate::new(10, 7);
        add_player(&mut game, true, "p1", coord);
        add_player(&mut game, false, "opp1", FieldCoordinate::new(11, 7));
        game.acting_player.player_id = Some("p1".to_string());
        game.acting_player.player_action = Some(PlayerAction::Move);
        UtilServerPlayerMove::update_move_squares(&mut game, false);
        let away_square = game.field_model.get_move_square(FieldCoordinate::new(9, 7)).unwrap();
        assert!(away_square.is_dodging(), "leaving a tackle zone requires a dodge");
        assert!(away_square.minimum_roll_dodge >= 2, "minimum dodge roll must be at least 2");
    }

    #[test]
    fn update_move_squares_gfi_square_has_minimum_roll() {
        // current_move == movement → next move is a GFI (minimum roll 2, no dodging)
        let mut game = make_game();
        let coord = FieldCoordinate::new(10, 7);
        add_player(&mut game, true, "p1", coord);
        game.acting_player.player_id = Some("p1".to_string());
        game.acting_player.player_action = Some(PlayerAction::Move);
        game.acting_player.current_move = 6; // movement is 6
        game.acting_player.goes_for_it = true; // grants +2 move in has_move_left
        UtilServerPlayerMove::update_move_squares(&mut game, false);
        let square = game.field_model.get_move_square(FieldCoordinate::new(11, 7)).unwrap();
        assert!(square.is_going_for_it(), "square beyond MA must be a GFI square");
        assert_eq!(square.minimum_roll_gfi, 2);
    }

    /// Java UtilServerPlayerMove :173-174: `factory.findModifiers(GoForItContext)` includes the
    /// skill-registered GoForItModifier("Drunkard", 1) (mixed/Drunkard.java), so a Drunkard's
    /// GFI squares read 3+ (FUMBBL replay 1965652 cmd 91).
    #[test]
    fn a_drunkards_gfi_squares_need_three() {
        use ffb_model::enums::SkillId;
        use ffb_model::model::SkillWithValue;
        let mut game = make_game();
        let coord = FieldCoordinate::new(10, 7);
        add_player(&mut game, true, "p1", coord);
        game.team_home.players.iter_mut().find(|p| p.id == "p1").unwrap()
            .starting_skills.push(SkillWithValue::new(SkillId::Drunkard));
        game.acting_player.player_id = Some("p1".to_string());
        game.acting_player.player_action = Some(PlayerAction::Move);
        game.acting_player.current_move = 6;
        game.acting_player.goes_for_it = true;
        UtilServerPlayerMove::update_move_squares(&mut game, false);
        let square = game.field_model.get_move_square(FieldCoordinate::new(11, 7)).unwrap();
        assert_eq!(square.minimum_roll_gfi, 3);
    }

    /// Java UtilServerPlayerMove :155-160: a jump square is a rush when `currentMove + distance`
    /// exceeds MA, unless the player is standing up and `!actingPlayer.hasActed()` -- and
    /// hasActed() is computed (ActingPlayer :461-464: moved, fouled, blocked, ...). Rust read the
    /// bare stored flag, which stays false, so a player who stood up and then moved four squares
    /// was priced as 3 + 2 and lost the rush (FUMBBL 1965516 tape command 1060: MA 5, moved 4,
    /// Leap on -- Java 2+, Rust none).
    #[test]
    fn a_jump_after_standing_up_and_moving_counts_the_squares_moved() {
        use ffb_model::enums::SkillId;
        use ffb_model::model::SkillWithValue;
        let mut game = make_game();
        let coord = FieldCoordinate::new(10, 7);
        add_player(&mut game, true, "p1", coord); // MA 6
        game.team_home.players.iter_mut().find(|p| p.id == "p1").unwrap()
            .starting_skills.push(SkillWithValue::new(SkillId::Leap));
        game.acting_player.player_id = Some("p1".to_string());
        game.acting_player.player_action = Some(PlayerAction::Move);
        game.acting_player.set_standing_up(true);
        game.acting_player.has_moved = true;
        game.acting_player.current_move = 5;
        UtilServerPlayerMove::add_move_square(&mut game, true, FieldCoordinate::new(12, 7));
        let square = game.field_model.get_move_square(FieldCoordinate::new(12, 7)).unwrap();
        assert_eq!(square.minimum_roll_gfi, 2, "5 moved + 2 > MA 6: a rush");
    }

    /// Java mechanics/bb2016/AgilityMechanic.minimumRollJump: max(2, agilityRollBase(AG) +
    /// modifiers), agilityRollBase = 7 - min(AG, 6); bb2016 Leap squares ignore tackle zones, so
    /// an AG3 leaper with no modifier needs 4+. Rust used AG as the base in every edition (3+;
    /// with Very Long Legs 2+ where Java has 3+ -- FUMBBL 1964257 tape command 207).
    #[test]
    fn a_bb2016_leap_square_starts_from_seven_minus_agility() {
        use ffb_model::enums::SkillId;
        use ffb_model::model::SkillWithValue;
        let mut game = Game::new(empty_team("home"), empty_team("away"), Rules::Bb2016);
        let coord = FieldCoordinate::new(10, 7);
        add_player(&mut game, true, "p1", coord); // AG 3
        game.team_home.players.iter_mut().find(|p| p.id == "p1").unwrap()
            .starting_skills.push(SkillWithValue::new(SkillId::Leap));
        game.acting_player.player_id = Some("p1".to_string());
        game.acting_player.player_action = Some(PlayerAction::Move);
        UtilServerPlayerMove::add_move_square(&mut game, true, FieldCoordinate::new(12, 7));
        let square = game.field_model.get_move_square(FieldCoordinate::new(12, 7)).unwrap();
        assert_eq!(square.minimum_roll_dodge, 4, "bb2016 AG3 leap: 7 - 3");
    }

    fn mover_game() -> Game {
        let mut game = make_game();
        game.rules = Rules::Bb2025;
        add_player(&mut game, true, "m", FieldCoordinate::new(5, 5));
        game.acting_player.set_player("m".into(), PlayerAction::Move);
        game
    }

    fn c(x: i32, y: i32) -> FieldCoordinate { FieldCoordinate::new(x, y) }

    /// Upstream 0909 trimUnsafeMoveStack (UtilServerPlayerMove.java:236-262): a roll-free path is
    /// kept whole; a non-adjacent first square without a flagged jump empties the path; a jump
    /// to a square that is no valid jump empties it too.
    #[test]
    fn trim_keeps_a_roll_free_path_and_empties_a_bad_first_square() {
        let game = mover_game();
        let path = vec![c(6, 5), c(7, 5), c(8, 5)];
        assert_eq!(UtilServerPlayerMove::trim_unsafe_move_stack(&game, Some(c(5, 5)), &path, false), path);
        assert!(UtilServerPlayerMove::trim_unsafe_move_stack(&game, Some(c(5, 5)), &[c(7, 5), c(8, 5)], false).is_empty());
        assert!(UtilServerPlayerMove::trim_unsafe_move_stack(&game, Some(c(5, 5)), &[c(6, 5)], true).is_empty(),
            "a distance-1 square is no jump (JumpMechanic.isValidJump)");
        assert_eq!(UtilServerPlayerMove::trim_unsafe_move_stack(&game, None, &path, false), path, "no start: unchanged");
    }

    /// stepRequiresRoll (:265-277): the path is cut before the first later square that leaves a
    /// tackle zone (a dodge) or is not adjacent; the first square itself may need a roll.
    #[test]
    fn trim_cuts_before_a_later_dodge() {
        let mut game = mover_game();
        add_player(&mut game, false, "o", c(7, 6));
        let path = vec![c(6, 5), c(7, 5), c(8, 5)];
        assert_eq!(UtilServerPlayerMove::trim_unsafe_move_stack(&game, Some(c(5, 5)), &path, false), vec![c(6, 5)]);
        assert_eq!(UtilServerPlayerMove::trim_unsafe_move_stack(&game, Some(c(5, 5)), &[c(6, 5), c(8, 5)], false), vec![c(6, 5)]);
    }

    /// simulatedGoForIt (:279-289): a later square reached with the movement used up is a rush
    /// and cut; in KICKOFF_RETURN no square is a rush.
    #[test]
    fn trim_cuts_before_a_rush() {
        let mut game = mover_game();
        game.acting_player.current_move = 4;
        let path = vec![c(6, 5), c(7, 5), c(8, 5)];
        assert_eq!(UtilServerPlayerMove::trim_unsafe_move_stack(&game, Some(c(5, 5)), &path, false), vec![c(6, 5), c(7, 5)]);
        game.turn_mode = ffb_model::enums::TurnMode::KickoffReturn;
        assert_eq!(UtilServerPlayerMove::trim_unsafe_move_stack(&game, Some(c(5, 5)), &path, false), path);
    }
}
