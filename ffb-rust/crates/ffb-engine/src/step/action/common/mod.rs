pub mod step_bone_head;
pub mod step_really_stupid;

pub use step_bone_head::StepBoneHead;
pub use step_really_stupid::StepReallyStupid;

use ffb_model::enums::{PlayerAction, PS_PRONE};
use ffb_model::model::game::Game;

/// Shared helper: cancels the acting player's current action on a negatrait failure.
///
/// Java: `bb2025.BoneHeadBehaviour.cancelPlayerAction` (identical body to
/// `bb2025.ReallyStupidBehaviour.cancelPlayerAction` and `bb2025.WildAnimalBehaviour`'s use of the
/// same pattern) — this helper is only used by the BB2025 skill-hook translations (bb2016/bb2020
/// each inline their own, slightly different, copy).
///
/// NOTE: unlike bb2016/bb2020's version, BB2025's standing-up branch ALSO sets `changeConfused(true)`:
/// `playerState.changeBase(PlayerState.PRONE).changeConfused(true).changeActive(false)` — bb2016/2020
/// only do `changeBase(PRONE).changeActive(false)` (no confused) when standing up.
/// Java: the FAILURE branch of every negatrait behaviour calls
/// `game.getFieldModel().getTargetSelectionState().failed()` right before publishing
/// END_PLAYER_ACTION (`bb2025/ReallyStupidBehaviour`, `BoneHeadBehaviour`,
/// `AnimalSavageryBehaviour`, `FoulAppearanceBehaviour`, `UnchannelledFuryBehaviour`).
///
/// It only matters while a blitz is mid-chain, which is why it was never needed before: the
/// marker is what makes `StepSelectBlitzTargetEnd` take its `is_failed()` branch and end the
/// activation. Without it SBTEnd still sees SELECTED, pushes the Select sequence, and the
/// blitzer throws a block Java never throws - measured on goblin bb2025 seed 1, where a FAILED
/// Really Stupid roll ends home_01's activation in Java but produced an immediate BlockRoll here.
pub fn mark_target_selection_failed(game: &mut Game) {
    if let Some(ref mut ts) = game.field_model.target_selection_state {
        ts.failed();
    }
}

pub fn cancel_negatrait_player_action(game: &mut Game, player_id: &str) {
    match game.acting_player.player_action {
        Some(PlayerAction::Blitz) | Some(PlayerAction::BlitzMove)
        | Some(PlayerAction::KickEmBlitz) | Some(PlayerAction::StandUpBlitz) => {
            game.turn_data_mut().blitz_used = true;
        }
        Some(PlayerAction::KickTeamMate) | Some(PlayerAction::KickTeamMateMove) => {
            game.turn_data_mut().ktm_used = true;
        }
        Some(PlayerAction::Pass) | Some(PlayerAction::PassMove) => {
            game.turn_data_mut().pass_used = true;
        }
        Some(PlayerAction::ThrowTeamMate) | Some(PlayerAction::ThrowTeamMateMove) => {
            game.turn_data_mut().ttm_used = true;
        }
        Some(PlayerAction::HandOver) | Some(PlayerAction::HandOverMove) => {
            game.turn_data_mut().hand_over_used = true;
        }
        Some(PlayerAction::Foul) | Some(PlayerAction::FoulMove) => {
            // Java (bb2020 / bb2025 BoneHead :132, ReallyStupid :149): not for a player with
            // allowsAdditionalFoul (Sneakiest of the Lot).
            let additional_foul = game.player(player_id)
                .map(|p| p.has_skill_property_in(game.rules, ffb_model::model::property::named_properties::NamedProperties::ALLOWS_ADDITIONAL_FOUL))
                .unwrap_or(false);
            if !additional_foul {
                game.turn_data_mut().foul_used = true;
            }
        }
        Some(PlayerAction::SecureTheBall) => {
            game.turn_data_mut().secure_the_ball_used = true;
        }
        Some(PlayerAction::Punt) | Some(PlayerAction::PuntMove) => {
            game.turn_data_mut().punt_used = true;
        }
        _ => {}
    }

    if let Some(state) = game.field_model.player_state(player_id) {
        let new_state = if game.acting_player.standing_up {
            // Java (bb2025 Bone Head / Really Stupid `cancelPlayerAction`):
            // `playerState.changeBase(PRONE).changeActive(false)` — NOT confused. Rust also set
            // confused, which the state hash cannot see but Black Ink / gaze eligibility can
            // (isDistracted): a stood-up-and-failed Prone Skrorg Snowpelt stopped being a Black
            // Ink target (star tier: Kiroth Krakeneye, elf vs imperial_nobility bb2025 seed 1).
            // From STAND_UP_CONFUSION (upstream 8d971ca81, 0909 BoneHeadBehaviour.java:147-149,
            // ReallyStupidBehaviour.java:164-166): `changeBase(PRONE).changeConfused(true)
            // .changeActive(false)`.
            let prone = state.change_base(PS_PRONE);
            let prone = if game.server_revision.is_on(ffb_model::model::server_revision::sw::STAND_UP_CONFUSION) {
                prone.change_confused(true)
            } else {
                prone
            };
            prone.change_active(false)
        } else {
            // Java: changeConfused(true).changeActive(false)
            state.change_confused(true).change_active(false)
        };
        game.field_model.set_player_state(player_id, new_state);
    }

    game.pass_coordinate = None;
    // Java bb2025 BoneHeadBehaviour:155 / ReallyStupidBehaviour:172: setSound(DUH).
    game.step_sound = Some(ffb_model::model::SoundId::DUH);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use ffb_model::enums::{PlayerState, Rules, PS_STANDING};
    use ffb_model::types::FieldCoordinate;

    fn make_game(standing_up: bool) -> (Game, String) {
        let pid = "p1".to_string();
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        let mut game = Game::new(home, away, Rules::Bb2025);
        game.home_playing = true;
        game.acting_player.player_id = Some(pid.clone());
        game.acting_player.standing_up = standing_up;
        game.field_model.set_player_coordinate(&pid, FieldCoordinate::new(5, 5));
        game.field_model.set_player_state(&pid, PlayerState::new(PS_STANDING).change_active(true));
        (game, pid)
    }

    #[test]
    fn standing_up_failure_is_prone_but_not_confused() {
        // Java bb2025 BoneHeadBehaviour / ReallyStupidBehaviour `cancelPlayerAction`:
        // `if (actingPlayer.isStandingUp()) changeBase(PRONE).changeActive(false)` — no
        // changeConfused anywhere on that branch (no Java site combines PRONE with confused).
        let (mut game, pid) = make_game(true);
        game.server_revision = ffb_model::model::server_revision::ServerRevision::base();
        cancel_negatrait_player_action(&mut game, &pid);
        let state = game.field_model.player_state(&pid).unwrap();
        assert_eq!(state.base(), PS_PRONE);
        assert!(!state.is_confused(), "bb2025 standing-up failure is Prone, not confused");
        assert!(!state.is_active());
    }

    /// 0909 BoneHeadBehaviour.java:147-149 / ReallyStupidBehaviour.java:164-166 (upstream
    /// 8d971ca81, switch STAND_UP_CONFUSION): the standing-up failure is Prone AND confused.
    #[test]
    fn standing_up_failure_is_prone_and_confused_from_the_switch_on() {
        let (mut game, pid) = make_game(true);
        game.server_revision = ffb_model::model::server_revision::ServerRevision::at("0909").unwrap();
        cancel_negatrait_player_action(&mut game, &pid);
        let state = game.field_model.player_state(&pid).unwrap();
        assert_eq!(state.base(), PS_PRONE);
        assert!(state.is_confused());
        assert!(!state.is_active());
    }

    /// Java bb2025 BoneHeadBehaviour:154-155: `game.setPassCoordinate(null);
    /// step.getResult().setSound(SoundId.DUH);` closes cancelPlayerAction.
    #[test]
    fn cancel_sets_the_duh_sound() {
        let (mut game, pid) = make_game(false);
        cancel_negatrait_player_action(&mut game, &pid);
        assert_eq!(game.step_sound, Some(ffb_model::model::SoundId::DUH));
    }

    #[test]
    fn not_standing_up_failure_is_confused_but_not_prone() {
        let (mut game, pid) = make_game(false);
        let before_base = game.field_model.player_state(&pid).unwrap().base();
        cancel_negatrait_player_action(&mut game, &pid);
        let state = game.field_model.player_state(&pid).unwrap();
        assert_eq!(state.base(), before_base);
        assert!(state.is_confused());
        assert!(!state.is_active());
    }

    /// Java bb2025 BoneHeadBehaviour:130-134: a failed foul does not spend the team's foul for a
    /// player with allowsAdditionalFoul (Sneakiest of the Lot); it does for anyone else.
    #[test]
    fn a_sneakiest_of_the_lot_player_keeps_the_foul() {
        use ffb_model::enums::{PlayerAction, SkillId};
        use ffb_model::model::player::Player;
        use ffb_model::model::skill_def::SkillWithValue;
        for (skills, expected) in [(vec![], true), (vec![SkillWithValue::new(SkillId::SneakiestOfTheLot)], false)] {
            let (mut game, pid) = make_game(false);
            game.team_home.players.push(Player { id: pid.clone(), starting_skills: skills, ..Default::default() });
            game.acting_player.player_action = Some(PlayerAction::Foul);
            cancel_negatrait_player_action(&mut game, &pid);
            assert_eq!(game.turn_data().foul_used, expected);
        }
    }
}
