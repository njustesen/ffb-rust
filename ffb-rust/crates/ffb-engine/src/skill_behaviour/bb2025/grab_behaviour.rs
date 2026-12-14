/// 1:1 translation of com.fumbbl.ffb.server.skillbehaviour.bb2025.GrabBehaviour.
///
/// Priority 5 modifier on StepPushback.
use crate::model::skill_behaviour::SkillBehaviour as SbContainer;
use crate::model::step_modifier::StepModifierTrait;
use crate::step::framework::StepId;
use crate::skill_behaviour::registry::SkillRegistry;
use crate::step::bb2025::block::step_pushback::StepPushbackHookState;
use crate::util::util_server_pushback::UtilServerPushback;
use ffb_model::enums::SkillId;
use ffb_model::model::game::Game;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::model::pushback_mode::PushbackMode;
use ffb_model::types::FieldCoordinate;

// ── GrabStepModifier ──────────────────────────────────────────────────────────

pub struct GrabStepModifier;

impl StepModifierTrait for GrabStepModifier {
    fn applies_to(&self, step_id: StepId) -> bool { step_id == StepId::Pushback }

    fn priority(&self) -> i32 { 5 }

    /// Java: GrabBehaviour.handleExecuteStepHook(StepPushback step, StepState state)
    ///
    /// Conditions for Grab to fire:
    ///   - (grabbing == null || grabbing == true)
    ///   - freeSquareAroundDefender
    ///   - actingPlayer has Grab
    ///   - attackerCoordinate is adjacent to defenderCoordinate (or ViciousVines)
    ///   - no cancelling skill on defender
    ///   - attacker does not have a conflicting skill (property: canPushBackToAnySquare conflicts with itself)
    ///   - action is a block action (or MultipleBlock, or grabOutsideBlock property)
    ///
    /// Returns true if Grab was handled (either used or decided); false if conditions not met.
    fn handle_execute_step(
        &self,
        game: &mut Game,
        _rng: &mut ffb_model::util::rng::GameRng,
        step_state: &mut dyn std::any::Any,
    ) -> bool {
        let state = step_state
            .downcast_mut::<StepPushbackHookState>()
            .expect("GrabStepModifier: step_state must be StepPushbackHookState");

        let attacker_id = match game.acting_player.player_id.clone() {
            Some(id) => id,
            None => return false,
        };

        // Java: UtilCards.hasSkill(actingPlayer, skill)
        let has_grab = game.player(&attacker_id)
            .map(|p| p.has_skill(SkillId::Grab))
            .unwrap_or(false);
        if !has_grab {
            return false;
        }

        // Java: FieldCoordinate attackerCoordinate = fieldModel.getPlayerCoordinate(actingPlayer.getPlayer())
        let attacker_coord = game.field_model.player_coordinate(&attacker_id);
        // Java: FieldCoordinate defenderCoordinate = state.startingPushbackSquare.getCoordinate()
        let defender_coord = state.starting_pushback_square
            .map(|sq| sq.coordinate)
            .or_else(|| game.defender_id.as_deref()
                .and_then(|id| game.field_model.player_coordinate(id)));
        let defender_coord = match defender_coord {
            Some(c) => c,
            None => return false,
        };

        // Java: Skill cancellingSkill = UtilCards.getSkillCancelling(state.defender, skill)
        let defender_id = state.defender_id.clone();
        let has_cancelling = game.player(&defender_id)
            .map(|p| p.all_skill_ids().any(|id| id.properties_for(game.rules).contains(&"cancelsCanPushBackToAnySquare")))
            .unwrap_or(false);

        // Java: boolean attackerHasConflictingSkill = skill.conflictsWithAnySkill(actingPlayer.getPlayer())
        // Grab conflicts with itself — if attacker somehow has conflicting skill
        // Java: skill.conflictsWithAnySkill(actingPlayer.getPlayer()) -- a Frenzy or Ball & Chain
        // attacker cannot Grab (mixed/Grab.java registers forceSecondBlock + movesRandomly).
        let attacker_conflicts = game.player(&attacker_id)
            .map(|p| SkillId::Grab.conflicting_properties_for(game.rules).iter()
                .any(|prop| p.has_skill_property_in(game.rules, prop)))
            .unwrap_or(false);

        // Java: boolean allowGrabOutsideBlock = actingPlayer.getPlayer().hasSkillProperty(NamedProperties.grabOutsideBlock)
        let allow_grab_outside_block = game.player(&attacker_id)
            // `grabOutsideBlock` is registered ONLY by `skill/bb2016/BallAndChain`; the BB2020 and
            // BB2025 classes do not. Ask the edition-aware property set — the union grants it in
            // every ruleset, so a BB2020/BB2025 Ball & Chain player (the goblin Fanatic) wrongly
            // answered true here.
            .map(|p| p.has_skill_property_in(game.rules, NamedProperties::GRAB_OUTSIDE_BLOCK))
            .unwrap_or(false);

        // Java: attackerCoordinate.isAdjacent(defenderCoordinate)
        let is_adjacent = attacker_coord
            .map(|ac| ac.is_adjacent(defender_coord))
            .unwrap_or(false);
        let is_vicious_vines = game.acting_player.player_action
            .map(|a| a == ffb_model::enums::PlayerAction::ViciousVines)
            .unwrap_or(false);
        let is_block_action = game.acting_player.player_action
            .map(|a| a.is_block_action())
            .unwrap_or(false);
        let is_multiple_block = game.acting_player.player_action
            .map(|a| a == ffb_model::enums::PlayerAction::MultipleBlock)
            .unwrap_or(false);

        // From GRAB_SIDESTEP_BLITZ_OPTION (upstream 53edd9e15, 0909 GrabBehaviour.java:56-57):
        // blitzGrabEnabled = isOptionEnabled(GRAB_CANCELS_SIDESTEP_DURING_BLITZ);
        // grabAllowed = !actingPlayer.getPlayerAction().isBlitzing() || blitzGrabEnabled.
        let grab_allowed = !game.server_revision.is_on(ffb_model::model::server_revision::sw::GRAB_SIDESTEP_BLITZ_OPTION)
            || !game.acting_player.player_action.is_some_and(|a| a.is_blitzing())
            || ffb_model::option::util_game_option::is_option_enabled(
                game, ffb_model::option::game_option_id::GRAB_CANCELS_SIDESTEP_DURING_BLITZ);

        // Java: main condition
        if (state.grabbing.is_none() || state.grabbing == Some(true))
            && state.free_square_around_defender
            && grab_allowed
            && (is_adjacent || is_vicious_vines)
            && !has_cancelling
            && !attacker_conflicts
            && (is_block_action || is_multiple_block || allow_grab_outside_block)
        {
            // Java: if ((state.grabbing == null) && ArrayTool.isProvided(state.pushbackSquares))
            //   state.grabbing = true;
            //   for each pushbackSquare: if fieldModel.getPlayer(sq.coordinate) != null → state.grabbing = null; break
            if state.grabbing.is_none() && !state.pushback_squares.is_empty() {
                state.grabbing = Some(true);
                for sq in &state.pushback_squares {
                    if game.field_model.player_at(sq.coordinate).is_some() {
                        state.grabbing = None;
                        break;
                    }
                }
            }

            // Java shows a `DialogSkillUseParameter(actingPlayer, Grab)` here and leaves
            // `grabbing` null until the client answers. `ParityRunner`'s SKILL_USE arm ALWAYS
            // uses the skill except DumpOff / PrimalSavagery / SafePairOfHands / Swoop, and Grab
            // is not among them -- so Java always USES Grab. Rust left `grabbing` None, which
            // silently DECLINES it. Same defect the Stand Firm and Side Step behaviours had.
            //
            // With an acting player the Grab dialog is shown below (`show_dialog(SkillUse Grab)`,
            // parked for StepPushback to prompt); only the no-acting-player case auto-accepts.
            // NOTE: no team roster in any edition currently carries Grab (it appears only in
            // `data/skills/` and `data/star_players/`), so this cannot move the parity matrix --
            // it is corrected because it is wrong against the Java, not for a score.
            // ParityRunner's SKILL_USE arm routes to `heuristic.useSkill(name)`, and Grab is not
            // in the pinned-to-decline set, so it falls to the DEFAULT wUse = 0.50 -- a coin flip
            // that SPENDS ONE SAMPLER DRAW. This auto-ACCEPTED, on the note that no roster carried
            // Grab; `black_orc` (drafted into this campaign) carries Brawler + Grab and is the ONLY
            // Grab roster in bb2020/bb2025, so the note is stale. Auto-accepting answered correctly
            // but spent NO draw, leaving Rust asking the pushback square while Java was still
            // asking about Grab -- one decision out of phase (seed 33, red in BOTH editions @1.0).
            // Park the offer like Stand Firm / Side Step; StepPushback raises it and files the
            // answer into `grabbing`.
            if state.grabbing.is_none() {
                if let Some(attacker) = game.acting_player.player_id.clone() {
                    // Java: UtilServerDialog.showDialog(step.getGameState(),
                    //   new DialogSkillUseParameter(actingPlayer.getPlayerId(), skill, 0), false)
                    crate::util::util_server_dialog::UtilServerDialog::show_dialog(
                        game,
                        ffb_model::dialog::dialog_parameter_factory::DialogParameter::SkillUse(
                            ffb_model::dialog::dialog_skill_use_parameter::DialogSkillUseParameter {
                                player_id: Some(attacker.clone()),
                                skill: Some(SkillId::Grab),
                                minimum_roll: 0,
                                ..Default::default()
                            },
                        ),
                        false,
                    );
                    state.pending_skill_use = Some((attacker, SkillId::Grab));
                    return true;
                }
                state.grabbing = Some(true);
            }

            // Java: if (state.grabbing) { GRAB mode } else { state.grabbing = false }
            if state.grabbing == Some(true) {
                state.pushback_mode = PushbackMode::GRAB;
                // Java: fieldModel.remove non-selected squares; rebuild in GRAB mode
                if let Some(starting_sq) = state.starting_pushback_square {
                    let new_squares = UtilServerPushback::find_pushback_squares_grab(
                        starting_sq,
                        &|c: FieldCoordinate| game.field_model.player_at(c).is_some(),
                        &|_c| true,
                        game.home_playing,
                    );
                    state.pushback_squares = new_squares;
                }
                state.grabbing = None;
            } else {
                // Java: state.grabbing = false (explicitly declined)
                state.grabbing = Some(false);
            }

            // Java: publishParameter(STARTING_PUSHBACK_SQUARE, null)
            state.starting_pushback_square = None;
            return true;
        }

        false
    }
}

// ── GrabBehaviour ─────────────────────────────────────────────────────────────

/// Grab: attacker may choose which of the candidate pushback squares to push into.
pub struct GrabBehaviour;

impl GrabBehaviour {
    pub fn new() -> Self { Self }

    pub fn register_into(registry: &mut SkillRegistry) {
        let mut sb = SbContainer::new();
        sb.register_step_modifier(Box::new(GrabStepModifier));
        registry.register(SkillId::Grab, sb);
    }
}

impl Default for GrabBehaviour {
    fn default() -> Self { Self::new() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skill_behaviour::registry::SkillRegistry;
    use crate::step::bb2025::block::step_pushback::StepPushbackHookState;
    use crate::step::framework::test_team;
    use ffb_model::enums::{PlayerAction, PlayerState, PS_STANDING, Rules, SkillId};
    use ffb_model::model::game::Game;
    use ffb_model::model::player::Player;
    use ffb_model::model::skill_def::SkillWithValue;
    use ffb_model::types::{FieldCoordinate, PushbackSquare};
    use ffb_model::enums::Direction;
    use ffb_model::util::rng::GameRng;
    use std::collections::HashMap;

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025)
    }

    fn player_with_skills(id: &str, skills: Vec<SkillId>) -> Player {
        Player {
            id: id.into(), name: id.into(), nr: 1, position_id: "pos".into(),
            player_type: ffb_model::enums::PlayerType::Regular,
            gender: ffb_model::enums::PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: skills.into_iter().map(|s| SkillWithValue { skill_id: s, value: None }).collect(),
            ..Default::default()
        }
    }

    fn default_hook_state_with_sq(defender_id: &str, sq: PushbackSquare) -> StepPushbackHookState {
        StepPushbackHookState::new(
            defender_id.into(),
            Some(PlayerState::new(PS_STANDING)),
            Some(sq), 0, true, vec![],
            HashMap::new(), HashMap::new(), None,
        )
    }

    /// Upstream 53edd9e15 (0909 GrabBehaviour.java:56-61): `grabAllowed = !isBlitzing() ||
    /// isOptionEnabled(GRAB_CANCELS_SIDESTEP_DURING_BLITZ)` (factory default false). The new term
    /// only narrows the condition: BLITZ is not `isBlockAction()` (PlayerAction.java:119-121) and
    /// `grabOutsideBlock` is a bb2016-only property, so a bb2025 blitz never grabs, at 3.2.0, from
    /// the switch on, or with the option set. The behaviour change of the row is on the Sidestep
    /// side (sidestep_behaviour.rs).
    #[test]
    fn a_blitz_never_grabs_at_either_revision() {
        let run = |rev: ffb_model::model::server_revision::ServerRevision, option: bool| {
            let mut game = make_game();
            game.server_revision = rev;
            if option {
                game.options.set(ffb_model::option::game_option_id::GRAB_CANCELS_SIDESTEP_DURING_BLITZ, "true");
            }
            game.team_home.players.push(player_with_skills("att", vec![SkillId::Grab]));
            game.acting_player.player_id = Some("att".into());
            game.acting_player.player_action = Some(PlayerAction::Blitz);
            let def_coord = FieldCoordinate::new(5, 6);
            game.field_model.set_player_coordinate("att", FieldCoordinate::new(5, 5));
            game.defender_id = Some("def".into());
            game.team_away.players.push(player_with_skills("def", vec![]));
            game.field_model.set_player_coordinate("def", def_coord);
            game.field_model.set_player_state("def", PlayerState::new(PS_STANDING));
            let mut hs = default_hook_state_with_sq("def", PushbackSquare::new(def_coord, Direction::North, true));
            hs.pushback_squares = vec![PushbackSquare::new(FieldCoordinate::new(4, 6), Direction::Northwest, true)];
            GrabStepModifier.handle_execute_step(&mut game, &mut GameRng::new(0), &mut hs)
        };
        use ffb_model::model::server_revision::ServerRevision;
        assert!(!run(ServerRevision::base(), false), "3.2.0: BLITZ is not a block action");
        assert!(!run(ServerRevision::at("0909").unwrap(), false), "0909: grabAllowed false as well");
        assert!(!run(ServerRevision::at("0909").unwrap(), true), "0909 + option: still not a block action");
    }

    #[test]
    fn register_into_adds_step_modifier() {
        let mut reg = SkillRegistry::empty();
        GrabBehaviour::register_into(&mut reg);
        let sb = reg.get(SkillId::Grab).expect("Grab must be registered");
        assert_eq!(sb.get_step_modifiers().len(), 1);
    }

    #[test]
    fn step_modifier_applies_to_pushback_step() {
        let m = GrabStepModifier;
        assert!(m.applies_to(StepId::Pushback));
    }

    #[test]
    fn step_modifier_does_not_apply_to_wrong_step() {
        let m = GrabStepModifier;
        assert!(!m.applies_to(StepId::BlockRoll));
    }

    #[test]
    fn step_modifier_priority_is_five() {
        let m = GrabStepModifier;
        assert_eq!(m.priority(), 5);
    }

    #[test]
    fn no_grab_skill_returns_false() {
        let mut game = make_game();
        game.team_home.players.push(player_with_skills("att", vec![]));
        game.acting_player.player_id = Some("att".into());
        game.acting_player.player_action = Some(PlayerAction::Block);
        game.field_model.set_player_coordinate("att", FieldCoordinate::new(5, 5));
        let def_coord = FieldCoordinate::new(5, 6);
        game.defender_id = Some("def".into());
        game.team_away.players.push(player_with_skills("def", vec![]));
        game.field_model.set_player_coordinate("def", def_coord);
        game.field_model.set_player_state("def", PlayerState::new(PS_STANDING));

        let sq = PushbackSquare::new(def_coord, Direction::North, true);
        let m = GrabStepModifier;
        let mut hs = default_hook_state_with_sq("def", sq);
        assert!(!m.handle_execute_step(&mut game, &mut GameRng::new(0), &mut hs));
    }


    /// Java shows a Grab skill-use dialog when a pushback square is OCCUPIED (so the optimistic
    /// auto-grab above resets `grabbing` to null), and `ParityRunner` always answers USE -- Grab is
    /// not in its decline list. Rust left `grabbing` None, silently declining, exactly as the Stand
    /// Firm behaviour did before ITER89.
    #[test]
    fn grab_with_occupied_pushback_square_parks_the_offer() {
        let mut game = make_game();
        game.team_home.players.push(player_with_skills("att", vec![SkillId::Grab]));
        game.acting_player.player_id = Some("att".into());
        game.acting_player.player_action = Some(PlayerAction::Block);
        let att_coord = FieldCoordinate::new(5, 5);
        let def_coord = FieldCoordinate::new(5, 6); // adjacent
        game.field_model.set_player_coordinate("att", att_coord);
        game.defender_id = Some("def".into());
        game.team_away.players.push(player_with_skills("def", vec![]));
        game.field_model.set_player_coordinate("def", def_coord);
        game.field_model.set_player_state("def", PlayerState::new(PS_STANDING));

        // A THIRD player standing ON a pushback square is what makes Java reset its optimistic
        // `grabbing = true` back to null and show the dialog.
        let blocked = FieldCoordinate::new(4, 6);
        game.team_away.players.push(player_with_skills("blk", vec![]));
        game.field_model.set_player_coordinate("blk", blocked);
        game.field_model.set_player_state("blk", PlayerState::new(PS_STANDING));

        let sq = PushbackSquare::new(def_coord, Direction::North, true);
        let m = GrabStepModifier;
        let mut hs = default_hook_state_with_sq("def", sq);
        hs.pushback_squares = vec![PushbackSquare::new(blocked, Direction::Northwest, true)];

        assert!(m.handle_execute_step(&mut game, &mut GameRng::new(0), &mut hs),
            "the Grab hook still handles the step");
        // Java shows `DialogSkillUseParameter(actingPlayer, Grab)` and RETURNS; the answer arrives
        // as a client command. ParityRunner routes that dialog to `heuristic.useSkill("Grab")`,
        // which falls to the default wUse = 0.50 and SPENDS A SAMPLER DRAW. So the contract is to
        // PARK the offer for StepPushback to raise -- not to auto-accept, which answered correctly
        // but spent no draw and put the two agents one decision out of phase (black_orc seed 33,
        // red in both editions at @1.0).
        assert_eq!(hs.pending_skill_use, Some(("att".to_string(), SkillId::Grab)),
            "the Grab offer must be parked for the step to raise as a prompt");
        assert_eq!(hs.grabbing, None,
            "grabbing stays undecided until the agent answers");
        assert_ne!(hs.pushback_mode, PushbackMode::GRAB,
            "GRAB mode must not be entered before the offer is answered");
    }

    #[test]
    fn grab_not_adjacent_returns_false() {
        let mut game = make_game();
        game.team_home.players.push(player_with_skills("att", vec![SkillId::Grab]));
        game.acting_player.player_id = Some("att".into());
        game.acting_player.player_action = Some(PlayerAction::Block);
        // Place attacker far from defender
        game.field_model.set_player_coordinate("att", FieldCoordinate::new(1, 1));
        let def_coord = FieldCoordinate::new(10, 10);
        game.defender_id = Some("def".into());
        game.team_away.players.push(player_with_skills("def", vec![]));
        game.field_model.set_player_coordinate("def", def_coord);
        game.field_model.set_player_state("def", PlayerState::new(PS_STANDING));

        let sq = PushbackSquare::new(def_coord, Direction::North, true);
        let m = GrabStepModifier;
        let mut hs = default_hook_state_with_sq("def", sq);
        assert!(!m.handle_execute_step(&mut game, &mut GameRng::new(0), &mut hs));
    }

    #[test]
    fn grab_with_free_pushback_squares_auto_grabs() {
        let mut game = make_game();
        game.team_home.players.push(player_with_skills("att", vec![SkillId::Grab]));
        game.acting_player.player_id = Some("att".into());
        game.acting_player.player_action = Some(PlayerAction::Block);
        let att_coord = FieldCoordinate::new(5, 5);
        let def_coord = FieldCoordinate::new(5, 6); // adjacent
        game.field_model.set_player_coordinate("att", att_coord);
        game.defender_id = Some("def".into());
        game.team_away.players.push(player_with_skills("def", vec![]));
        game.field_model.set_player_coordinate("def", def_coord);
        game.field_model.set_player_state("def", PlayerState::new(PS_STANDING));

        let sq = PushbackSquare::new(def_coord, Direction::North, true);
        let m = GrabStepModifier;
        let mut hs = default_hook_state_with_sq("def", sq);
        // Add some free pushback squares
        hs.pushback_squares = vec![
            PushbackSquare::new(FieldCoordinate::new(4, 6), Direction::Northwest, true),
        ];

        let result = m.handle_execute_step(&mut game, &mut GameRng::new(0), &mut hs);
        assert!(result, "Grab should fire when conditions met");
        // Mode should be switched to GRAB
        assert_eq!(hs.pushback_mode, PushbackMode::GRAB, "mode should switch to GRAB");
    }

    #[test]
    fn grab_clears_starting_square_when_applied() {
        let mut game = make_game();
        game.team_home.players.push(player_with_skills("att", vec![SkillId::Grab]));
        game.acting_player.player_id = Some("att".into());
        game.acting_player.player_action = Some(PlayerAction::Block);
        let att_coord = FieldCoordinate::new(5, 5);
        let def_coord = FieldCoordinate::new(5, 6);
        game.field_model.set_player_coordinate("att", att_coord);
        game.defender_id = Some("def".into());
        game.team_away.players.push(player_with_skills("def", vec![]));
        game.field_model.set_player_coordinate("def", def_coord);
        game.field_model.set_player_state("def", PlayerState::new(PS_STANDING));

        let sq = PushbackSquare::new(def_coord, Direction::North, true);
        let m = GrabStepModifier;
        let mut hs = default_hook_state_with_sq("def", sq);
        hs.pushback_squares = vec![
            PushbackSquare::new(FieldCoordinate::new(4, 6), Direction::Northwest, true),
        ];

        m.handle_execute_step(&mut game, &mut GameRng::new(0), &mut hs);
        assert!(hs.starting_pushback_square.is_none(), "starting square should be cleared when Grab applies");
    }

}
