use ffb_model::model::game::Game;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::enums::PlayerAction;
use ffb_model::enums::ReRollSource;
use ffb_model::util::rng::GameRng;
use ffb_model::report::report_go_for_it_roll::ReportGoForItRoll;
use ffb_model::report::report_id::ReportId;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};
use crate::step::abstract_step_with_re_roll::{ReRollState, get_unused_reroll_source};
use crate::step::util_server_re_roll::{ask_for_reroll_if_available, use_reroll};
use ffb_mechanics::modifiers::go_for_it_modifier_factory::GoForItModifierFactory;
use ffb_mechanics::modifiers::go_for_it_context::GoForItContext;

/// 1:1 translation of com.fumbbl.ffb.server.step.bb2016.move.StepGoForIt.
///
/// Resolves a Go-For-It (rush) roll in BB2016.
///
/// Init params: GOTO_LABEL_ON_FAILURE (mandatory), BALL_AND_CHAIN_GFI (optional).
///
/// BB2016 differences from BB2025:
/// - On BLITZ action + first call: sets blitzUsed=true, increments currentMove,
///   recomputes goesForIt via isNextMoveGoingForIt.
/// - On success: if jumping and currentMove > MA+1 and !secondGoForIt →
///   pushCurrentStepOnStack (Repeat) for a second GFI.
/// - Publishes INJURY_TYPE(InjuryTypeDropGFI) instead of STEADY_FOOTING_CONTEXT.
///
pub struct StepGoForIt {
    /// Java: fGotoLabelOnFailure
    pub goto_label_on_failure: String,
    /// Java: fBallandChainGfi
    pub ball_and_chain_gfi: bool,
    /// Java: fSecondGoForIt
    pub second_go_for_it: bool,
    /// Java: roll (internal)
    pub roll: i32,
    /// Java: AbstractStepWithReRoll fields
    pub re_roll_state: ReRollState,
}

impl StepGoForIt {
    pub fn new(goto_label_on_failure: String) -> Self {
        Self {
            goto_label_on_failure,
            ball_and_chain_gfi: false,
            second_go_for_it: false,
            roll: 0,
            re_roll_state: ReRollState::new(),
        }
    }
}

impl Default for StepGoForIt {
    fn default() -> Self { Self::new(String::new()) }
}

impl Step for StepGoForIt {
    fn id(&self) -> StepId { StepId::GoForIt }

    /// Java bb2016 `StepGoForIt.toJsonValue` (:196-201) after AbstractStepWithReRoll's keys. The
    /// bb2016 re-rolled action is ReRolledActions.GO_FOR_IT ("Go For It"), not bb2020+'s RUSH,
    /// which `re_rolled_actions::java_name("GFI")` returns.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        let action = self.re_roll_state.re_rolled_action.as_ref()
            .map(|a| if a.name == "GFI" { "GO_FOR_IT" } else { a.name.as_str() });
        crate::step::abstract_step_with_re_roll::re_roll_json(obj, action,
            self.re_roll_state.re_roll_source.as_ref().map(|s| s.name.as_str()),
            self.re_roll_state.player_id_single_use_re_roll.as_deref());
        obj.insert("secondGoForIt".into(), self.second_go_for_it.into());
        obj.insert("gotoLabelOnFailure".into(), crate::step::step_json::label(&self.goto_label_on_failure));
    }

    /// Java bb2016 `StepGoForIt.initFrom` (:204-...): AbstractStepWithReRoll's keys ("Go For It"
    /// reads back as the engine's "GFI", which `json_fields` writes as "Go For It" again),
    /// SECOND_GO_FOR_IT, GOTO_LABEL_ON_FAILURE.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.re_roll_state.init_json(obj);
        self.second_go_for_it = j.bool("secondGoForIt");
        self.goto_label_on_failure = j.label("gotoLabelOnFailure");
    }

    /// Java `fBallandChainGfi` (`bb2016/move/StepGoForIt.java:52`, setParameter :73) is not in
    /// its `toJsonValue` (:196-200). Carried across a reload (R5.4e).
    fn unsaved_json(&self, obj: &mut serde_json::Map<String, serde_json::Value>) {
        obj.insert("ballAndChainGfi".into(), self.ball_and_chain_gfi.into());
    }

    fn init_unsaved_json(&mut self, obj: &serde_json::Map<String, serde_json::Value>) {
        self.ball_and_chain_gfi = obj.get("ballAndChainGfi").and_then(|v| v.as_bool()).unwrap_or(false);
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        match action {
            Action::UseReRoll { use_reroll: true } => {
                self.execute_step(game, rng)
            }
            Action::UseReRoll { use_reroll: false } => {
                self.re_roll_state.re_roll_source = None;
                self.execute_step(game, rng)
            }
            _ => self.execute_step(game, rng),
        }
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::GotoLabelOnFailure(v) => { self.goto_label_on_failure = v.clone(); true }
            StepParameter::BallAndChainGfi(v) => { self.ball_and_chain_gfi = *v; true }
            _ => false,
        }
    }
}

impl StepGoForIt {
    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let player_id = game.acting_player.player_id.clone();
        let go_for_it_after_block = player_id.as_deref()
            .and_then(|id| game.player(id))
            .map(|p| p.has_skill_property(NamedProperties::GO_FOR_IT_AFTER_BLOCK))
            .unwrap_or(false);
        let run_gfi = go_for_it_after_block == self.ball_and_chain_gfi;

        if !run_gfi {
            return StepOutcome::next();
        }

        // Java: if (BLITZ == actingPlayer.getPlayerAction()) && (getReRolledAction() == null)
        //         → setBlitzUsed(true), increment currentMove, recompute goingForIt
        let is_blitz = game.acting_player.player_action == Some(PlayerAction::Blitz);
        let not_rerolled = self.re_roll_state.re_rolled_action.is_none();
        if is_blitz && not_rerolled {
            game.turn_data_mut().blitz_used = true;
            game.acting_player.current_move += 1;
            // Java: actingPlayer.setGoingForIt(UtilPlayer.isNextMoveGoingForIt(game))
            let ma = player_id.as_deref()
                .and_then(|id| game.player(id))
                .map(|p| p.movement_with_modifiers())
                .unwrap_or(4);
            use crate::util::movement_calc::MovementCalc;
            game.acting_player.goes_for_it =
                MovementCalc::is_next_move_going_for_it(game.acting_player.current_move, ma);
        }

        let going_for_it = game.acting_player.goes_for_it;
        let current_move = game.acting_player.current_move;
        let ma = player_id.as_deref()
            .and_then(|id| game.player(id))
            .map(|p| p.movement_with_modifiers())
            .unwrap_or(4);

        if !going_for_it || current_move <= ma {
            return StepOutcome::next();
        }

        // Java: if (GO_FOR_IT == reRolledAction)
        //         if (source==null || !useReRoll) → failGfi
        let already_rerolled = self.re_roll_state.re_rolled_action
            .as_ref().map(|a| a.name == "GFI").unwrap_or(false);

        if already_rerolled {
            let pid = player_id.as_deref().unwrap_or("").to_owned();
            let source_opt = self.re_roll_state.re_roll_source.clone();
            let consumed = source_opt
                .as_ref()
                .map(|s| use_reroll(game, s, &pid, rng))
                .unwrap_or(false);
            if !consumed {
                return self.fail_gfi(game);
            }
        }

        self.do_go_for_it(game, rng)
    }

    fn do_go_for_it(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        if self.roll == 0 {
            self.roll = rng.d6();
        }

        let player_id = game.acting_player.player_id.clone();
        let mut modifier_names: Vec<String> = Vec::new();
        let minimum_roll = {
            let factory = GoForItModifierFactory::for_rules(game.rules);
            if let Some(pid) = player_id.as_deref() {
                if let Some(player) = game.player(pid) {
                    // Java: `new GoForItContext(game, actingPlayer.getPlayer(),
                    // getGameState().getPrayerState().getMolesUnderThePitch())`
                    // (`bb2016/StepGoForIt.java:161`). See the note in bb2025 `step_go_for_it.rs`.
                    let moles = game.prayer_state.get_moles_under_the_pitch().clone();
                    let ctx = GoForItContext::new_with_moles(game, player, moles);
                    let mods = factory.find_applicable(&ctx);
                    let card_mods = factory.find_card_modifiers(&ctx);
                    let skill_mods = factory.find_skill_modifiers(&ctx);
                    let all: Vec<&ffb_mechanics::modifiers::go_for_it_modifier::GoForItModifier> = mods.iter().copied().chain(card_mods.iter()).chain(skill_mods.iter()).collect();
                    modifier_names = all.iter().map(|m| m.get_name().to_string()).collect();
                    GoForItModifierFactory::minimum_roll_going_for_it(&all)
                } else { 2 }
            } else { 2 }
        };

        // Java `StepGoForIt` uses DiceInterpreter.isSkillRollSuccessful: a natural 6 always succeeds and a
        // natural 1 always fails, whatever the target. Only differs from a bare `>=` when the target
        // leaves 2..6, which is exactly when it matters.
        let successful = crate::dice_interpreter::DiceInterpreter::is_skill_roll_successful(self.roll, minimum_roll);

        // Java: getResult().addReport(new ReportGoForItRoll(actingPlayer.getPlayerId(), successful, roll,
        //         minimumRoll, reRolled, goForItModifiers.toArray(...)))
        let re_rolled = self.re_roll_state.re_rolled_action.as_ref().map(|a| a.name == "GFI").unwrap_or(false)
            && self.re_roll_state.re_roll_source.is_some();
        game.report_list.add(ReportGoForItRoll::new(
            player_id.clone(),
            successful,
            self.roll,
            minimum_roll,
            re_rolled,
            // Java: goForItModifiers.toArray(...) — names the Blizzard (nurgle_vs_chaos_dwarf
            // bb2016 seed 2); the set was computed for the minimum but reported empty.
            modifier_names,
        ));

        // Coverage event, mirroring `bb2025/move_/step_go_for_it.rs`: one per RESOLVED roll, so an
        // initial roll and its re-rolled resolution each raise their own.
        //
        // This step added the REPORT but never the EVENT, so `cov.go_for_it_rolls` read 0 for
        // BB2016 while the dice were being rolled and matched all along: the 2026-09-12 sweep shows
        // `GFI rolls = 0` on all 87 BB2016 gates against 145-6784 on every BB2020/BB2025 gate,
        // while a 3-seed amazon BB2016 trace rolls 170 `rollGoingForIt` dice (BB2020: 141). The
        // mechanic is exercised and parity-matched; only the counter was blind.
        //
        // Same failure shape as E6b (the skillUse grep that under-reported every closed race) and
        // §H.41's D2/E5 (PassMove counted as Move): a coverage number reading zero because nothing
        // reports it, which is indistinguishable from a dead mechanic.
        let roll_event = ffb_model::events::GameEvent::GoForItRoll {
            player_id: player_id.clone().unwrap_or_default(),
            target: minimum_roll,
            roll: self.roll,
            success: successful,
            rerolled: re_rolled,
        };

        if successful {
            // Java: if (actingPlayer.isJumping() && currentMove > MA+1 && !fSecondGoForIt)
            //         → fSecondGoForIt=true, setReRolledAction(null), pushCurrentStepOnStack (Repeat)
            let jumping = game.acting_player.jumping;
            let current_move = game.acting_player.current_move;
            let ma = player_id.as_deref()
                .and_then(|id| game.player(id))
                .map(|p| p.movement_with_modifiers())
                .unwrap_or(4);
            if jumping && current_move > ma + 1 && !self.second_go_for_it {
                self.second_go_for_it = true;
                self.re_roll_state.re_rolled_action = None;
                return StepOutcome::repeat().with_event(roll_event);
            }
            return StepOutcome::next().with_event(roll_event);
        }

        // First failure: try re-roll
        let already_rerolled = self.re_roll_state.re_rolled_action
            .as_ref().map(|a| a.name == "GFI").unwrap_or(false);

        if !already_rerolled {
            use ffb_model::model::re_rolled_action::ReRolledAction;
            self.re_roll_state.re_rolled_action = Some(ReRolledAction::new("GFI"));

            // Skill re-roll (e.g. Sprint)
            // Java bb2016 StepGoForIt :173 `UtilCards.getUnusedRerollSource(actingPlayer, ...)`: no
            // turn-mode guard (a Blitz kick-off turn too).
            let skill_source = get_unused_reroll_source(game, "GFI");
            if let Some(source) = skill_source {
                let pid = player_id.as_deref().unwrap_or("").to_owned();
                use_reroll(game, &source, &pid, rng);
                self.re_roll_state.re_roll_source = Some(source);
                self.roll = 0;
                // The re-rolled resolution raises its own event; this failed one still counts.
                return self.do_go_for_it(game, rng).with_event(roll_event);
            }

            // TRR offer
            if let Some(prompt) = ask_for_reroll_if_available(game, "GFI", minimum_roll, false) {
                self.re_roll_state.re_roll_source = Some(ReRollSource::new("TRR"));
                self.roll = 0;
                return StepOutcome::cont().with_prompt(prompt).with_event(roll_event);
            }
        }

        self.fail_gfi(game).with_event(roll_event)
    }

    fn fail_gfi(&self, _game: &mut Game) -> StepOutcome {
        // Java (bb2016 StepGoForIt.failGfi()) does NOT set fellFromRush — that only
        // happens in the bb2020/bb2025 StepGoForIt.failGfi(). bb2016's failGfi() is:
        //   publishParameter(END_TURN, true);
        //   publishParameter(INJURY_TYPE, new InjuryTypeDropGFI());
        //   getResult().setNextAction(GOTO_LABEL, fGotoLabelOnFailure);
        // Java: publishParameter(INJURY_TYPE, new InjuryTypeDropGFI())
        let label = self.goto_label_on_failure.clone();
        StepOutcome::goto(&label)
            .publish(StepParameter::EndTurn(true))
            .publish(StepParameter::InjuryTypeName("InjuryTypeDropGFI".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::{StepAction, StepParameter};
    use ffb_model::enums::{Rules, TurnMode};
    use ffb_model::model::player::Player;
    use ffb_model::model::skill_def::SkillWithValue;
    use ffb_model::util::rng::GameRng;
    use ffb_model::types::FieldCoordinate;
    use std::collections::HashSet;

    fn make_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        Game::new(home, away, Rules::Bb2016)
    }

    fn make_gfi_game() -> Game {
        let mut game = make_game();
        game.acting_player.goes_for_it = true;
        game.acting_player.current_move = 10;
        game
    }

    fn add_player(game: &mut Game, id: &str) {
        use ffb_model::enums::{PlayerType, PlayerGender};
        game.team_home.players.push(Player {
            id: id.into(), name: id.into(), nr: 1, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 4, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
                    ..Default::default()
});
        game.field_model.set_player_coordinate(id, FieldCoordinate::new(5, 5));
    }

    #[test]
    fn success_on_roll_two_or_above_returns_next_step() {
        let mut game = make_gfi_game();
        let mut step = StepGoForIt::new("fail".into());
        step.roll = 2;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn failure_on_roll_one_goes_to_failure_label() {
        let mut game = make_gfi_game();
        let mut step = StepGoForIt::new("fail".into());
        step.roll = 1;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("fail"));
    }

    #[test]
    fn failure_publishes_end_turn() {
        let mut game = make_gfi_game();
        let mut step = StepGoForIt::new("fail".into());
        step.roll = 1;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::EndTurn(true))));
    }

    #[test]
    fn ball_and_chain_gfi_skips_gfi_check_when_flag_mismatch() {
        // goForItAfterBlock==false, ball_and_chain_gfi==true → runGfi=false → NEXT_STEP
        let mut game = make_game();
        let mut step = StepGoForIt::new("fail".into());
        step.ball_and_chain_gfi = true;
        step.roll = 1;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn set_parameter_goto_label_accepted() {
        let mut step = StepGoForIt::new("old".into());
        assert!(step.set_parameter(&StepParameter::GotoLabelOnFailure("new".into())));
        assert_eq!(step.goto_label_on_failure, "new");
    }

    #[test]
    fn set_parameter_ball_and_chain_gfi_accepted() {
        let mut step = StepGoForIt::new("fail".into());
        assert!(step.set_parameter(&StepParameter::BallAndChainGfi(true)));
        assert!(step.ball_and_chain_gfi);
    }

    #[test]
    fn failure_with_trr_offers_reroll_prompt() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::Regular);
        game.home_playing = true;
        game.turn_data_home.rerolls = 1;
        add_player(&mut game, "p1");
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.goes_for_it = true;
        game.acting_player.current_move = 5;
        let mut step = StepGoForIt::new("fail".into());
        step.roll = 1;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
        assert!(out.prompt.is_some());
    }

    /// Java bb2016 StepGoForIt :173 takes the skill source from `UtilCards.getUnusedRerollSource`
    /// (UtilCards :160-168), no turn-mode guard: Sure Feet re-rolls in a Blitz kick-off turn,
    /// where a team re-roll offer would otherwise go out.
    #[test]
    fn sure_feet_re_rolls_in_the_blitz_kickoff_turn() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::Blitz);
        game.home_playing = true;
        game.turn_data_home.rerolls = 1;
        add_player(&mut game, "p1");
        game.team_home.players[0].add_skill(ffb_model::enums::SkillId::SureFeet);
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.goes_for_it = true;
        game.acting_player.current_move = 5;
        let mut step = StepGoForIt::new("fail".into());
        step.roll = 1;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(!matches!(out.prompt, Some(ffb_model::prompts::AgentPrompt::ReRollOffer { .. })), "{:?}", out.prompt);
        assert_eq!(game.turn_data_home.rerolls, 1, "no team re-roll spent");
    }

    #[test]
    fn decline_reroll_goes_to_failure_label() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::Regular);
        game.home_playing = true;
        game.turn_data_home.rerolls = 1;
        add_player(&mut game, "p1");
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.goes_for_it = true;
        game.acting_player.current_move = 5;
        let mut step = StepGoForIt::new("fail".into());
        step.roll = 1;
        let _offer = step.start(&mut game, &mut GameRng::new(0));
        let out = step.handle_command(&Action::UseReRoll { use_reroll: false }, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
    }

    #[test]
    fn accept_reroll_then_success_returns_next_step() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::Regular);
        game.home_playing = true;
        game.turn_data_home.rerolls = 1;
        add_player(&mut game, "p1");
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.goes_for_it = true;
        game.acting_player.current_move = 5;
        let mut step = StepGoForIt::new("fail".into());
        step.roll = 1;
        let _offer = step.start(&mut game, &mut GameRng::new(0));
        step.roll = 4;
        let out = step.handle_command(&Action::UseReRoll { use_reroll: true }, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn not_going_for_it_returns_next_step() {
        let mut game = make_game();
        game.acting_player.goes_for_it = false;
        let mut step = StepGoForIt::new("fail".into());
        step.roll = 1;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn uses_movement_with_modifiers_not_raw_movement() {
        // Java: actingPlayer.getCurrentMove() > actingPlayer.getPlayer().getMovementWithModifiers()
        // (UtilPlayer.isNextMoveGoingForIt also uses getMovementWithModifiers()). A player with a
        // temporary MA penalty (e.g. Greasy Cleats: -1) must be evaluated against the *modified*
        // movement, not the raw base movement stat.
        use ffb_model::model::player::STAT_MA;
        let mut game = make_game();
        add_player(&mut game, "p1");
        // base MA is 4 (see add_player); apply a -1 temporary modifier → effective MA = 3
        if let Some(p) = game.team_home.players.iter_mut().find(|p| p.id == "p1") {
            p.add_temporary_stat_mod("GREASY_CLEATS", STAT_MA, -1);
        }
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.goes_for_it = true;
        // current_move = 4 (equal to raw MA, but 1 above effective MA of 3) → must be GFI
        game.acting_player.current_move = 4;
        let mut step = StepGoForIt::new("fail".into());
        step.roll = 1;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel,
            "with movement_with_modifiers()==3, current_move=4 must trigger a GFI roll (and fail on roll=1)");
    }

    #[test]
    fn current_move_at_ma_returns_next_step() {
        // current_move <= ma → not actually going for it
        let mut game = make_game();
        game.acting_player.goes_for_it = true;
        game.acting_player.current_move = 4; // = default MA
        let mut step = StepGoForIt::new("fail".into());
        step.roll = 1;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn unrecognised_parameter_returns_false() {
        let mut step = StepGoForIt::new("fail".into());
        assert!(!step.set_parameter(&StepParameter::EndTurn(true)));
    }

    #[test]
    fn blitz_action_sets_blitz_used_and_increments_current_move() {
        let mut game = make_game();
        add_player(&mut game, "p1");
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.player_action = Some(PlayerAction::Blitz);
        game.acting_player.goes_for_it = true;
        game.acting_player.current_move = 10; // well past MA(4)+1 → GFI
        let mut step = StepGoForIt::new("fail".into());
        step.roll = 4; // success
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.turn_data().blitz_used, "blitz_used should be set on BLITZ action");
    }

    #[test]
    fn blitz_action_does_not_set_blitz_used_when_already_rerolled() {
        // Java: only sets blitzUsed if reRolledAction == null
        let mut game = make_game();
        add_player(&mut game, "p1");
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.player_action = Some(PlayerAction::Blitz);
        game.acting_player.goes_for_it = true;
        game.acting_player.current_move = 10;
        let mut step = StepGoForIt::new("fail".into());
        step.roll = 4;
        use ffb_model::model::re_rolled_action::ReRolledAction;
        step.re_roll_state.re_rolled_action = Some(ReRolledAction::new("GFI"));
        step.start(&mut game, &mut GameRng::new(0));
        assert!(!game.turn_data().blitz_used, "blitz_used should NOT be set when already rerolled");
    }

    #[test]
    fn second_go_for_it_repeat_on_jumping_player() {
        // Java: if jumping && currentMove > MA+1 && !secondGoForIt → Repeat
        let mut game = make_game();
        add_player(&mut game, "p1");
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.goes_for_it = true;
        game.acting_player.jumping = true;
        game.acting_player.current_move = 6; // MA=4, so 6 > 4+1=5 → second GFI
        let mut step = StepGoForIt::new("fail".into());
        step.roll = 4; // success
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Repeat, "jumping player should trigger second GFI on first success");
        assert!(step.second_go_for_it, "second_go_for_it flag should be set");
    }

    #[test]
    fn second_go_for_it_not_triggered_if_already_set() {
        // Once secondGoForIt is set, the next success returns NEXT_STEP
        let mut game = make_game();
        add_player(&mut game, "p1");
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.goes_for_it = true;
        game.acting_player.jumping = true;
        game.acting_player.current_move = 6;
        let mut step = StepGoForIt::new("fail".into());
        step.roll = 4;
        step.second_go_for_it = true; // already done first repeat
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn success_adds_go_for_it_roll_report() {
        // Java: getResult().addReport(new ReportGoForItRoll(...)) on success
        let mut game = make_gfi_game();
        let mut step = StepGoForIt::new("fail".into());
        step.roll = 4; // success
        step.start(&mut game, &mut GameRng::new(0));
        assert!(
            game.report_list.has_report(ReportId::GO_FOR_IT_ROLL),
            "GO_FOR_IT_ROLL report should be added on a successful roll"
        );
    }

    #[test]
    fn ball_and_chain_gfi_failure_does_not_set_fell_from_rush() {
        // Java bb2016 StepGoForIt.failGfi() never touches fellFromRush — that behavior
        // is bb2020/bb2025-only (see StepGoForIt.failGfi() in those packages). The
        // bb2016 translation must not invent that assignment.
        let mut game = make_game();
        add_player(&mut game, "p1");
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.goes_for_it = true;
        game.acting_player.current_move = 10;
        let mut step = StepGoForIt::new("fail".into());
        // ball_and_chain_gfi left false to match goForItAfterBlock==false (default
        // player has no GO_FOR_IT_AFTER_BLOCK skill) so runGfi remains true.
        step.roll = 1; // failure, no rerolls available → fail_gfi
        step.start(&mut game, &mut GameRng::new(0));
        assert!(!game.acting_player.fell_from_rush,
            "bb2016 StepGoForIt must not set fell_from_rush on GFI failure");
    }

    #[test]
    fn failure_adds_go_for_it_roll_report() {
        // Java: addReport is added regardless of success/failure before the reroll branch
        let mut game = make_gfi_game();
        let mut step = StepGoForIt::new("fail".into());
        step.roll = 1; // failure, no rerolls → goes directly to fail_gfi
        step.start(&mut game, &mut GameRng::new(0));
        assert!(
            game.report_list.has_report(ReportId::GO_FOR_IT_ROLL),
            "GO_FOR_IT_ROLL report should be added on a failed roll"
        );
    }
}
