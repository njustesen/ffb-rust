/// 1:1 translation of com.fumbbl.ffb.server.step.bb2020.StepEndFuriousOutburst (BB2020): the
/// bb2025 class without CHECK_FORGO (`new EndPlayerAction.SequenceParams(gs, true, true, endTurn)`).
/// Rebuilt from the bb2025 port plus that Java diff (FINISH_BACKLOG §R4.2).
///
/// Cleans up after a Furious Outburst / Teleportation-blitz sequence. Clears the target
/// selection state, marks blitz used if the acting player has acted, then pushes the
/// EndPlayerAction sequence.
///
/// Runtime params: END_TURN, CHECK_FORGO.
use ffb_model::model::game::Game;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::util::rng::GameRng;
use ffb_model::util::util_cards::UtilCards;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};
use crate::step::generator::bb2025::EndPlayerAction;
use crate::step::generator::bb2025::end_player_action::EndPlayerActionParams;

pub struct StepEndFuriousOutburst {
    /// Java: endTurn — set by END_TURN parameter.
    pub end_turn: bool,
    /// Java: checkForgo — set by CHECK_FORGO parameter.
    pub check_forgo: bool,
}

impl StepEndFuriousOutburst {
    pub fn new() -> Self {
        Self { end_turn: false, check_forgo: false }
    }
}

impl Default for StepEndFuriousOutburst {
    fn default() -> Self { Self::new() }
}

impl Step for StepEndFuriousOutburst {
    fn id(&self) -> StepId { StepId::EndFuriousOutburst }

    /// Java bb2020 `StepEndFuriousOutburst.toJsonValue` (:91-96): END_TURN. The bb2020 class has
    /// no checkForgo, so `check_forgo` is not written.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        obj.insert("endTurn".into(), self.end_turn.into());
    }

    /// Java bb2020 `StepEndFuriousOutburst.initFrom` (:99-104): END_TURN.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        self.end_turn = crate::step::step_json::JsonIn(obj).bool("endTurn");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, _action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    // Java bb2020: END_TURN only. The class has no `checkForgo` field and neither reads nor
    // consumes CHECK_FORGO (bb2025 added both); `check_forgo` below therefore stays false.
    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::EndTurn(v)    => { self.end_turn = *v; true }
            _ => false,
        }
    }
}

impl StepEndFuriousOutburst {
    fn execute_step(&self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        // JD-006 (docs/JAVA_DEFECTS.md): Java dereferences `getTargetSelectionState()` with no null
        // check, and StepInitFuriousOutburst reaches here without one when the coach ends the turn
        // at the target prompt (also: prone/stunned player, no eligible target) -- a
        // NullPointerException that stops the game. Default: stop the same way (touch nothing,
        // `Continue`; the driver's no-progress guard ends the game, as JD-002). With
        // `defect_fixes.furious_outburst_survives_missing_target`: no selection = no target.
        if game.field_model.target_selection_state.is_none()
            && !game.defect_fixes.furious_outburst_survives_missing_target
        {
            return StepOutcome::cont();
        }
        // Java: selectedPlayerId = fieldModel.getTargetSelectionState().getSelectedPlayerId()
        // Java: if (StringTool.isProvided(selectedPlayerId)) {
        //         target = game.getPlayerById(selectedPlayerId)
        //         fieldModel.setPlayerState(target, state.changeSelectedStabTarget(false))
        //       }
        // Java: fieldModel.setTargetSelectionState(null)
        let selected_player_id: Option<String> = game.field_model.target_selection_state
            .as_ref()
            .and_then(|ts| ts.selected_player_id.clone());
        if let Some(ref pid) = selected_player_id {
            if let Some(state) = game.field_model.player_state(pid) {
                game.field_model.set_player_state(pid, state.change_selected_stab_target(false));
            }
        }
        game.field_model.target_selection_state = None;

        // Java: if (actingPlayer.hasActed()) {
        //         actingPlayer.markSkillUsed(canTeleportBeforeAndAfterAvRollAttack)
        //         game.getTurnData().setBlitzUsed(true)
        //       }
        // Java: `actingPlayer.hasActed()` — a COMPUTED predicate
        // (hasMoved||hasFouled||hasBlocked||hasPassed||hasTriggeredEffect||!usedSkills.isEmpty()
        // ||isForgone), not a stored flag. The Furious Outburst stab sets has_blocked, never the
        // bare `has_acted` field, so reading the field skipped `setBlitzUsed(true)` entirely —
        // Java `f0000,1100` vs Rust `f0000,0100` (wood_elf bb2025 seed 1 i=24). `acted()` is the
        // documented mirror; the bare field alone is always wrong here.
        if game.acting_player.acted() {
            // Java: actingPlayer.markSkillUsed(canTeleportBeforeAndAfterAvRollAttack)
            if let Some(pid) = game.acting_player.player_id.as_deref() {
                let pid = pid.to_owned();
                let sid = game.player(&pid).and_then(|p| UtilCards::get_unused_skill_with_property(
                    p, NamedProperties::CAN_TELEPORT_BEFORE_AND_AFTER_AV_ROLL_ATTACK));
                if let Some(sid) = sid {
                    // Java: actingPlayer.markSkillUsed(canTeleportBeforeAndAfterAvRollAttack)
                    crate::step::util_server_steps::mark_skill_used(game, &pid, sid);
                }
            }
            game.turn_data_mut().blitz_used = true;
        }

        // Java: endPlayerAction.pushSequence(new EndPlayerAction.SequenceParams(gs, true, true, endTurn, checkForgo))
        let seq = EndPlayerAction::build_sequence(&EndPlayerActionParams {
            feeding_allowed: true,
            end_player_action: true,
            end_turn: self.end_turn,
            check_forgo: self.check_forgo,
                    rules: game.rules,
        });
        StepOutcome::next().push_seq(seq)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::{StepAction, StepId};
    use ffb_model::enums::Rules;

    /// Java bb2020 `StepEndFuriousOutburst.toJsonValue` (:91-96) and `initFrom` (:99-104).
    #[test]
    fn json_round_trip_uses_the_java_keys() {
        let mut step = StepEndFuriousOutburst::new();
        step.end_turn = true;
        step.check_forgo = true;
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2020, &mut obj);
        assert_eq!(obj["endTurn"], true);
        assert_eq!(obj.len(), 1);
        let mut back = StepEndFuriousOutburst::new();
        back.init_json_fields(Rules::Bb2020, &obj);
        assert!(back.end_turn);
    }

    /// Every path that reaches the end step in Java WITHOUT crashing carries a target selection
    /// (the target branch's `new TargetSelectionState(id)` or the end-action branch's `.cancel()`).
    fn make_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        let mut game = Game::new(home, away, Rules::Bb2020);
        game.field_model.target_selection_state = Some(ffb_model::model::TargetSelectionState::default());
        game
    }

    /// Java bb2020 `setParameter`: END_TURN only. CHECK_FORGO is neither read nor consumed, and
    /// the EndPlayerAction sequence is built without it.
    #[test]
    fn check_forgo_is_not_a_parameter_of_the_bb2020_class() {
        let mut step = StepEndFuriousOutburst::new();
        assert!(!step.set_parameter(&StepParameter::CheckForgo(true)));
        assert!(!step.consumes_parameter(&StepParameter::CheckForgo(true)));
        assert!(!step.check_forgo);
    }

    /// The Java-defect test of this step lives in `src/java_defects/` (docs/JAVA_DEFECTS.md).
    mod java_defect {
        use super::*;
        include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/java_defects/jd006_end_furious_outburst.rs"));
    }

    #[test]
    fn default_pushes_end_player_action_sequence() {
        let mut game = make_game();
        let mut step = StepEndFuriousOutburst::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(out.pushes.len(), 1);
        assert_eq!(out.pushes[0][0].step_id, StepId::RemoveTargetSelectionState);
    }

    #[test]
    fn clears_target_selection_state() {
        use ffb_model::model::TargetSelectionState;
        let mut game = make_game();
        game.field_model.target_selection_state = Some(TargetSelectionState::default());
        let mut step = StepEndFuriousOutburst::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.field_model.target_selection_state.is_none());
    }

    #[test]
    fn clears_selected_stab_target_flag() {
        use ffb_model::enums::PlayerState;
        use ffb_model::model::{player::Player, TargetSelectionState};
        use ffb_model::types::FieldCoordinate;
        const SELECTED_STAB: PlayerState = PlayerState(0x1 | 0x400); // PS_STANDING | BIT_SELECTED_STAB_TARGET

        let mut game = make_game();
        let mut p = Player::default();
        p.id = "p1".into();
        game.team_home.players.push(p);
        game.field_model.set_player_coordinate("p1", FieldCoordinate::new(5, 5));
        game.field_model.set_player_state("p1", SELECTED_STAB);

        let mut ts = TargetSelectionState::new("p1");
        game.field_model.target_selection_state = Some(ts);

        let mut step = StepEndFuriousOutburst::new();
        step.start(&mut game, &mut GameRng::new(0));

        let state = game.field_model.player_state("p1").unwrap();
        assert!(!state.is_selected_stab_target());
    }

    #[test]
    fn marks_blitz_used_when_has_acted() {
        let mut game = make_game();
        game.acting_player.has_acted = true;
        let mut step = StepEndFuriousOutburst::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.turn_data().blitz_used);
    }

    /// Java's `actingPlayer.hasActed()` is COMPUTED
    /// (hasMoved||hasFouled||hasBlocked||hasPassed||hasTriggeredEffect||!usedSkills.isEmpty()
    /// ||isForgone), not a stored flag. The Furious Outburst stab sets `has_blocked` and NEVER the
    /// bare `has_acted` field, so reading the field skipped `setBlitzUsed(true)` on the real path
    /// and the star could outburst every turn (wood_elf bb2025 seed 1 i=24: Java `f0000,1100` vs
    /// Rust `f0000,0100`). The sibling test above sets `has_acted` directly and so never
    /// exercised this — which is exactly why the bug survived with tests passing.
    #[test]
    fn marks_blitz_used_from_the_computed_acted_predicate_not_the_bare_flag() {
        let mut game = make_game();
        game.acting_player.has_acted = false;
        game.acting_player.has_blocked = true;
        assert!(game.acting_player.acted(), "the stab makes the COMPUTED predicate true");
        let mut step = StepEndFuriousOutburst::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.turn_data().blitz_used,
            "Furious Outburst counts as the team's Blitz Action");
    }

    #[test]
    fn does_not_mark_blitz_used_when_not_acted() {
        let mut game = make_game();
        game.acting_player.has_acted = false;
        assert!(!game.acting_player.acted(), "no sub-flag may be set either");
        let mut step = StepEndFuriousOutburst::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert!(!game.turn_data().blitz_used);
    }

    #[test]
    fn set_parameter_end_turn() {
        let mut step = StepEndFuriousOutburst::new();
        assert!(step.set_parameter(&StepParameter::EndTurn(true)));
        assert!(step.end_turn);
    }
}
