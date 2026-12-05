/// 1:1 translation of com.fumbbl.ffb.server.skillbehaviour.bb2016.DodgeBehaviour, its
/// StepBlockDodge modifier: whether a pushed defender with Dodge stays standing (asked only when a
/// chain push, a sideline / endzone push or a push into the attacker's half on the first turn
/// after a kick-off is possible).
use crate::model::skill_behaviour::SkillBehaviour as SbContainer;
use crate::model::step_modifier::StepModifierTrait;
use crate::skill_behaviour::registry::SkillRegistry;
use crate::step::bb2016::block::step_block_dodge::{StepBlockDodgeHookState, StepState};
use crate::step::framework::StepCommandStatus;
use ffb_model::enums::{PlayerState, SkillId, PS_FALLING};
use ffb_model::model::game::Game;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::prompts::agent_prompt::AgentPrompt;
use ffb_model::types::{FieldCoordinate, FieldCoordinateBounds};
use ffb_model::util::rng::GameRng;
use crate::step::action::block::util_block_sequence::init_pushback;
use crate::step::framework::{StepOutcome, StepId};
use crate::util::util_server_pushback::UtilServerPushback;

pub struct DodgeBehaviour;

impl DodgeBehaviour {
    pub fn new() -> Self { Self }

    pub fn register_into(registry: &mut SkillRegistry) {
        let mut sb = SbContainer::new();
        sb.register_step_modifier(Box::new(DodgeStepModifier));
        registry.register(SkillId::Dodge, sb);
    }
}

impl Default for DodgeBehaviour {
    fn default() -> Self { Self::new() }
}

pub struct DodgeStepModifier;

impl StepModifierTrait for DodgeStepModifier {
    fn applies_to(&self, step_id: StepId) -> bool { step_id == StepId::BlockDodge }

    fn priority(&self) -> i32 { 0 }

    /// Java: handleCommandHook -- state.usingDodge = useSkillCommand.isSkillUsed().
    fn handle_command(&self, _game: &mut Game, step_state: &mut dyn std::any::Any, _skill_id: SkillId, skill_used: bool) -> StepCommandStatus {
        if let Some(hs) = step_state.downcast_mut::<StepBlockDodgeHookState>() {
            hs.state.using_dodge = Some(skill_used);
        }
        StepCommandStatus::ExecuteStep
    }

    /// Java: handleExecuteStepHook(StepBlockDodge step, StepState state).
    fn handle_execute_step(&self, game: &mut Game, _rng: &mut GameRng, step_state: &mut dyn std::any::Any) -> bool {
        let hs = step_state.downcast_mut::<StepBlockDodgeHookState>().expect("StepBlockDodgeHookState");
        hs.outcome = Some(hs.state.execute_hook(game));
        false
    }
}

impl StepState {
    /// Java: `DodgeBehaviour.findDodgeChoice()` — decides `state.usingDodge` when it is still null.
    ///
    /// Returns the tri-state that Java assigns to `usingDodge`:
    /// * `Some(false)` when the starting pushback square cannot be computed
    ///   (Java: `startingSquare == null` → `usingDodge = false`, "should not happen").
    /// * `Some(true)` when there is no chain-push / sideline / attacker-half risk
    ///   (Java: `usingDodge = true` — auto-use dodge, defender stays standing).
    /// * `None` when a risk exists → Java leaves `usingDodge` null and shows the
    ///   `DialogSkillUseParameter` dialog (headless: emit `AgentPrompt::SkillUse`).
    pub(crate) fn find_dodge_choice(game: &Game) -> Option<bool> {
        let attacker_id = match &game.acting_player.player_id {
            Some(id) => id.clone(),
            None => return Some(false),
        };
        let defender_id = match &game.defender_id {
            Some(id) => id.clone(),
            None => return Some(false),
        };
        let attacker_coord = match game.field_model.player_coordinate(&attacker_id) {
            Some(c) => c,
            None => return Some(false),
        };
        let defender_coord = match game.field_model.player_coordinate(&defender_id) {
            Some(c) => c,
            None => return Some(false),
        };

        let starting_square = match UtilServerPushback::find_starting_square(attacker_coord, defender_coord, game.home_playing) {
            Some(sq) => sq,
            None => return Some(false),
        };

        let home_choice = game.home_playing;
        // Java `findDodgeChoice` reads `findPushbackSquares(game, startingSquare, REGULAR)`, which
        // FILTERS: in-bounds only, and then, when any candidate is free, only the FREE ones (the
        // crowd-push branch keeps all three). Rust called a raw-candidates helper whose doc claimed
        // Java "returns all 3 candidates (including occupied ones)" -- it does not, and the whole
        // chain-push test below is scanning that list for occupants. With the raw list an occupied
        // neighbour is always found, so Rust declared a chain-push risk and asked the coach to use
        // Dodge where Java had already decided.
        //
        // Measured on amazon bb2016 seed 1: same block, same starting square (14,9) SOUTHEAST --
        // Java's list is [(15,10),(14,10)] with chain=false, Rust's was [(15,9),(15,10),(14,10)]
        // with chain=true. Rust spent two sampler draws on a prompt Java never showed, and the two
        // RNG streams parted at activation 33.
        let regular_squares = UtilServerPushback::find_pushback_squares_standard(
            starting_square,
            &|c| game.field_model.player_at(c).is_some(),
            home_choice,
        );

        let chain_push = regular_squares.iter().any(|sq| game.field_model.player_at(sq.coordinate).is_some());

        // Java: grabPushbackSquares defaults to regularPushbackSquares, overridden with GRAB mode if:
        // block action + attacker has canPushBackToAnySquare + defender lacks SideStep.
        // Java: `actingPlayer.getPlayerAction() == PlayerAction.BLOCK` -- the literal action.
        let action_is_block = game.acting_player.player_action == Some(ffb_model::enums::PlayerAction::Block);
        let attacker_can_grab = game.player(&attacker_id)
            .map(|p| p.has_skill_property(NamedProperties::CAN_PUSH_BACK_TO_ANY_SQUARE))
            .unwrap_or(false);
        let defender_has_side_step = game.player(&defender_id)
            .map(|p| p.has_skill_property(NamedProperties::CAN_CHOOSE_OWN_PUSHED_BACK_SQUARE))
            .unwrap_or(false);
        let use_grab = action_is_block && attacker_can_grab && !defender_has_side_step;

        let grab_squares_owned: Vec<_>;
        let grab_squares: &Vec<_>;
        if use_grab {
            grab_squares_owned = UtilServerPushback::find_pushback_squares_grab(
                starting_square,
                &|c| game.field_model.player_at(c).is_some(),
                &|c| !game.field_model.was_multi_block_target_square(c),
                home_choice,
            );
            grab_squares = &grab_squares_owned;
        } else {
            grab_squares = &regular_squares;
        }

        // Java: `if (ArrayTool.isProvided(regularPushbackSquares)) { for (grab squares) ... }`.
        let regular_provided = !regular_squares.is_empty();
        let sideline_push = regular_provided && grab_squares.iter().any(|sq| {
            let c = sq.coordinate;
            FieldCoordinateBounds::SIDELINE_LOWER.is_in_bounds(c)
                || FieldCoordinateBounds::SIDELINE_UPPER.is_in_bounds(c)
                || FieldCoordinateBounds::ENDZONE_HOME.is_in_bounds(c)
                || FieldCoordinateBounds::ENDZONE_AWAY.is_in_bounds(c)
        });

        let attacker_home = game.team_home.players.iter().any(|p| p.id == attacker_id);
        let attacker_half_push = regular_provided && grab_squares.iter().any(|sq| {
            let c = sq.coordinate;
            if attacker_home {
                FieldCoordinateBounds::HALF_HOME.is_in_bounds(c) && game.turn_data_home.first_turn_after_kickoff
            } else {
                FieldCoordinateBounds::HALF_AWAY.is_in_bounds(c) && game.turn_data_away.first_turn_after_kickoff
            }
        });

        if std::env::var_os("FFB_DODGE_TRACE").is_some() {
            eprintln!(
                "RDODGE att={attacker_id} def={defender_id} start=({},{}) dir={:?} chain={chain_push} side={sideline_push} half={attacker_half_push} sq={:?}",
                starting_square.coordinate.x, starting_square.coordinate.y,
                starting_square.direction,
                grab_squares.iter().map(|q| (q.coordinate.x, q.coordinate.y)).collect::<Vec<_>>()
            );
        }
        // Java: `usingDodge = true` when no risk; otherwise leave null → dialog.
        if !chain_push && !sideline_push && !attacker_half_push {
            Some(true)
        } else {
            None
        }
    }

    pub(crate) fn execute_hook(&mut self, game: &mut Game) -> StepOutcome {
        // Java: DodgeBehaviour.handleExecuteStepHook → findDodgeChoice(step, state).
        // Only decides when usingDodge is still null (a command may already have set it).
        if self.using_dodge.is_none() {
            self.using_dodge = Self::find_dodge_choice(game);
        }
        // Java: UtilServerDialog.hideDialog(step.getGameState())
        crate::util::util_server_dialog::UtilServerDialog::hide_dialog(game);

        // Java: if usingDodge == null → UtilServerDialog.showDialog(DialogSkillUseParameter(defenderId, Dodge)).
        // Headless: emit AgentPrompt::SkillUse so the agent answers (ParityRunner always USES Dodge;
        // random_agent's SkillUse default is use_skill:true) → matches Java's dialog answer.
        let using_dodge = match self.using_dodge {
            Some(v) => v,
            None => {
                let defender_id = match game.defender_id.clone() {
                    Some(id) => id,
                    None => return StepOutcome::next(),
                };
                // Java: showDialog(new DialogSkillUseParameter(game.getDefenderId(), skill, 0), true)
                crate::util::util_server_dialog::UtilServerDialog::show_dialog(
                    game,
                    ffb_model::dialog::dialog_parameter_factory::DialogParameter::SkillUse(
                        ffb_model::dialog::dialog_skill_use_parameter::DialogSkillUseParameter {
                            player_id: Some(defender_id.clone()),
                            skill: Some(SkillId::Dodge),
                            minimum_roll: 0,
                            ..Default::default()
                        },
                    ),
                    true,
                );
                return StepOutcome::cont().with_prompt(AgentPrompt::SkillUse {
                    player_id: defender_id,
                    skill_id: SkillId::Dodge as u16,
                    skill_name: format!("{:?}", SkillId::Dodge),
                });
            }
        };

        // Java: addReport(ReportSkillUse(defenderId, Dodge, usingDodge, AVOID_FALLING))
        if let Some(ref defender_id) = game.defender_id {
            use ffb_model::model::skill_use::SkillUse;
            use ffb_model::report::report_skill_use::ReportSkillUse;
            game.report_list.add(ReportSkillUse::new(
                Some(defender_id.clone()), SkillId::Dodge, using_dodge, SkillUse::AVOID_FALLING,
            ));
        }

        if let Some(defender_id) = game.defender_id.clone() {
            if using_dodge {
                // Java: fieldModel.setPlayerState(defender, oldDefenderState)
                if let Some(old) = self.old_defender_state {
                    game.field_model.set_player_state(&defender_id, old);
                }
            } else {
                // Java: fieldModel.setPlayerState(defender, defenderState.changeBase(FALLING))
                if let Some(state) = game.field_model.player_state(&defender_id) {
                    game.field_model.set_player_state(&defender_id, state.change_base(PS_FALLING));
                }
            }
        }

        // Java: publishParameters(UtilBlockSequence.initPushback(this))
        let pushback_params = init_pushback(game);
        let mut outcome = StepOutcome::next();
        for p in pushback_params {
            outcome = outcome.publish(p);
        }
        outcome
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use ffb_model::enums::{PlayerAction, Rules, PS_STANDING};

    #[test]
    fn bb2016_registers_this_class() {
        let reg = crate::skill_behaviour::registry::registry_for(Rules::Bb2016);
        let name = reg.get(SkillId::Dodge).expect("registered").get_step_modifiers()[0].type_name();
        assert!(name.contains("::bb2016::dodge_behaviour::"), "{name}");
    }

    fn place(game: &mut Game, home: bool, id: &str, c: FieldCoordinate, skills: Vec<SkillId>) {
        use ffb_model::model::player::Player;
        use ffb_model::model::skill_def::SkillWithValue;
        let team = if home { &mut game.team_home } else { &mut game.team_away };
        team.players.push(Player {
            id: id.into(), nr: team.players.len() as i32 + 1, movement: 6, strength: 3, agility: 3, armour: 8,
            starting_skills: skills.into_iter().map(|s| SkillWithValue { skill_id: s, value: None }).collect(),
            ..Default::default()
        });
        game.field_model.set_player_coordinate(id, c);
        game.field_model.set_player_state(id, PlayerState::new(PS_STANDING));
    }

    /// Java bb2016 DodgeBehaviour:109-113: the GRAB squares replace the regular ones only for a
    /// literal BLOCK. A blitzing Grab attacker pushing a defender off the open middle of the
    /// pitch leaves the regular squares, none of them risky: Dodge is used without asking.
    #[test]
    fn a_blitzing_grab_attacker_uses_the_regular_squares() {
        let mut game = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2016);
        game.home_playing = true;
        place(&mut game, true, "att", FieldCoordinate::new(10, 7), vec![SkillId::Grab]);
        place(&mut game, false, "def", FieldCoordinate::new(11, 7), vec![SkillId::Dodge]);
        game.defender_id = Some("def".into());
        for (action, expect) in [(PlayerAction::Blitz, Some(true)), (PlayerAction::Block, Some(true))] {
            game.acting_player.set_player("att".into(), action);
            assert_eq!(StepState::find_dodge_choice(&game), expect, "{action:?}");
        }
        // Pushed away from the sideline (attacker on row 0, defender on row 1): the regular squares
        // are on row 2, but Grab may push sideways along row 0. The literal BLOCK asks, the Blitz
        // does not.
        game.field_model.set_player_coordinate("att", FieldCoordinate::new(11, 0));
        game.field_model.set_player_coordinate("def", FieldCoordinate::new(11, 1));
        game.acting_player.set_player("att".into(), PlayerAction::Block);
        let block = StepState::find_dodge_choice(&game);
        game.acting_player.set_player("att".into(), PlayerAction::Blitz);
        let blitz = StepState::find_dodge_choice(&game);
        assert_eq!(blitz, Some(true), "the regular squares on row 2 are not on the sideline");
        assert_eq!(block, None, "a Grab BLOCK can push along the sideline row: ask");
    }
}
