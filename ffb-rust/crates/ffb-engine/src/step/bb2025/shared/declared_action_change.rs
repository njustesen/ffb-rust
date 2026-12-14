/// 1:1 translation of upstream `com.fumbbl.ffb.server.step.bb2025.shared.DeclaredActionChange`
/// (after 3.2.0; §U1.5 SQUIG_RAGE: 846e1a8c0, 55c538e13, 798d53405; head file :28-106).
/// Lets a player who declared an action after rolling for Squig Rage, but has not done anything
/// else yet, withdraw the declaration and choose a different action.
///
/// Every caller gates on [`applies`]: the class exists only from the SQUIG_RAGE switch on, and
/// only in bb2025.
use ffb_model::enums::{PlayerAction, Rules};
use ffb_model::model::game::Game;
use ffb_model::model::property::NamedProperties;
use ffb_mechanics::bb2025::squig_rage_service::SquigRageService;
use crate::step::framework::StepOutcome;
use crate::step::generator::bb2025::select::{Select, SelectParams};

/// The class is live: a bb2025 game at or after the SQUIG_RAGE switch.
pub fn applies(game: &Game) -> bool {
    game.rules == Rules::Bb2025
        && game.server_revision.is_on(ffb_model::model::server_revision::sw::SQUIG_RAGE)
}

/// Upstream `SquigRageService.hasActedApartFromRoll(actingPlayer)` where the head code replaced
/// `actingPlayer.hasActed()` with it (StepSelectBlitzTarget, StepSelectBlitzTargetEnd); 3.2.0's
/// `hasActed()` before the switch.
pub fn has_acted_apart_from_roll(game: &Game) -> bool {
    if applies(game) {
        SquigRageService::new().has_acted_apart_from_roll(game)
    } else {
        game.acting_player.acted()
    }
}

pub struct DeclaredActionChange;

impl DeclaredActionChange {
    /// Java `isRequested(Game, ClientCommandActingPlayer)` (:35-38): the command asks to withdraw
    /// the action declared by the acting player.
    pub fn is_requested(game: &Game, player_id: Option<&str>, player_action: Option<PlayerAction>) -> bool {
        player_action == Some(PlayerAction::SquigRage)
            && player_id.is_some()
            && player_id == game.acting_player.player_id.as_deref()
            && Self::can_change(game)
    }

    /// Java `canChange(Game)` (:43-45).
    pub fn can_change(game: &Game) -> bool {
        SquigRageService::new().can_change_declared_action(game)
    }

    /// Java `withdraw(GameState)` (:50-90): returns the acting player to the activation by Squig
    /// Rage, which is still waiting for an action declaration.
    pub fn withdraw(game: &mut Game) {
        let Some(player_id) = game.acting_player.player_id.clone() else { return };

        if let Some(tss) = game.field_model.target_selection_state.clone() {
            if let Some(target) = tss.get_selected_player_id().cloned() {
                if let Some(state) = game.field_model.player_state(&target) {
                    game.field_model.set_player_state(&target, state.remove_all_target_selections());
                }
            }
            // the blitz only counts as used once a target has been selected
            if game.acting_player.player_action.is_some_and(|a| a.is_blitzing()) {
                game.turn_data_mut().blitz_used = false;
            }
            let rules = game.rules;
            if let Some(p) = game.player_mut(&player_id) {
                for skill in tss.get_used_skills() {
                    p.remove_enhancements(skill.category_and_name_for(rules).1);
                }
            }
            game.field_model.target_selection_state = None;
        }

        let carry_skill = game.player(&player_id)
            .and_then(|p| p.skill_id_with_property_in(game.rules, NamedProperties::CAN_CARRY_PARTNER));
        if let (Some(skill), true) = (carry_skill, game.field_model.carried_player.is_some()) {
            crate::util::util_server_game::UtilServerGame::undo_pick_up_partner(game, skill);
        }

        // a bomb declaration remembers the bombardier
        game.reset_pass_state();

        crate::step::util_server_steps::change_acting_player(game, &player_id, PlayerAction::SquigRage, false);
        // standing up is only prepared when an action is declared
        game.acting_player.current_move = 0;
        game.acting_player.goes_for_it = false;
        game.acting_player.set_awaiting_action_declaration(true);

        game.defender_id = None;
        game.field_model.clear_move_squares();
        game.field_model.clear_track_numbers();
        game.field_model.clear_dice_decorations();
        game.stalling = false;
    }

    /// Java `returnToActionSelection(IStep)` (:96-105): withdraws the declared action from within
    /// the sequence started for it, which is dropped in favour of a new selection.
    pub fn return_to_action_selection(game: &mut Game) -> StepOutcome {
        Self::withdraw(game);
        crate::util::util_server_dialog::UtilServerDialog::hide_dialog(game);
        let seq = Select::build_sequence(&SelectParams {
            update_persistence: false,
            rules: game.rules,
            ..Default::default()
        });
        StepOutcome::next().with_clear_stack().push_seq(seq)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{test_team, StepAction};
    use ffb_model::enums::{PlayerState, SkillId, PS_MOVING, PS_STANDING};
    use ffb_model::model::player::Player;
    use ffb_model::model::server_revision::ServerRevision;
    use ffb_model::model::skill_def::SkillWithValue;
    use ffb_model::types::FieldCoordinate;

    /// A squig (h1) who rolled and then declared a MOVE.
    fn game() -> Game {
        let mut home = test_team("home", 0);
        home.players.push(Player {
            id: "h1".into(), nr: 1, movement: 6, strength: 3, agility: 3, armour: 8,
            starting_skills: vec![SkillWithValue::new(SkillId::SquigRage)],
            ..Default::default()
        });
        let mut g = Game::new(home, test_team("away", 0), Rules::Bb2025);
        g.home_playing = true;
        g.field_model.set_player_coordinate("h1", FieldCoordinate::new(5, 5));
        g.field_model.set_player_state("h1", PlayerState::new(PS_STANDING).change_active(true));
        crate::step::util_server_steps::change_acting_player(&mut g, "h1", PlayerAction::SquigRage, false);
        g.acting_player.used_skills.insert(SkillId::SquigRage);
        crate::step::util_server_steps::change_acting_player(&mut g, "h1", PlayerAction::Move, false);
        g
    }

    /// DeclaredActionChange :35-45 with SquigRageService.canChangeDeclaredAction: a rolled squig
    /// who declared MOVE and did nothing may ask (SQUIG_RAGE for himself); once he moved, not.
    #[test]
    fn a_rolled_squig_may_withdraw_until_he_acts() {
        let mut g = game();
        assert!(DeclaredActionChange::is_requested(&g, Some("h1"), Some(PlayerAction::SquigRage)));
        assert!(!DeclaredActionChange::is_requested(&g, Some("h1"), Some(PlayerAction::Move)));
        assert!(!DeclaredActionChange::is_requested(&g, Some("h2"), Some(PlayerAction::SquigRage)));
        g.acting_player.has_moved = true;
        assert!(!DeclaredActionChange::can_change(&g));
    }

    /// DeclaredActionChange :79-89 with UtilActingPlayer :97-105: withdrawing goes back to
    /// SQUIG_RAGE, restores the activation's base and awaits a declaration.
    #[test]
    fn withdraw_restores_the_activation() {
        let mut g = game();
        assert_eq!(g.field_model.player_state("h1").unwrap().base(), PS_MOVING, "declared: MOVING");
        g.defender_id = Some("a1".into());
        DeclaredActionChange::withdraw(&mut g);
        assert_eq!(g.acting_player.player_action, Some(PlayerAction::SquigRage));
        assert_eq!(g.field_model.player_state("h1").unwrap().base(), PS_STANDING);
        assert!(g.acting_player.is_awaiting_action_declaration());
        assert_eq!(g.defender_id, None);
    }

    /// DeclaredActionChange :96-105: the stack is replaced by a fresh Select sequence.
    #[test]
    fn return_to_action_selection_pushes_a_new_select() {
        let mut g = game();
        let out = DeclaredActionChange::return_to_action_selection(&mut g);
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.clear_stack);
        assert!(out.pushes[0].iter().any(|s| s.step_id == crate::step::framework::StepId::InitSelecting));
    }

    /// The head code's hasActedApartFromRoll replaces 3.2.0's hasActed(): before the switch the
    /// Squig Rage roll alone counts as acting (the used skill), at the switch it does not.
    #[test]
    fn acted_apart_from_roll_follows_the_switch() {
        let mut g = game();
        g.server_revision = ServerRevision::base();
        assert!(has_acted_apart_from_roll(&g));
        g.server_revision = ServerRevision::newest();
        assert!(!has_acted_apart_from_roll(&g));
    }
}
