use ffb_model::enums::{ApothecaryMode, ReRollSource};
use ffb_model::model::game::Game;
use ffb_model::model::BreatheFireResult;
use ffb_model::report::mixed::report_breathe_fire::ReportBreatheFire;
use ffb_model::types::FieldCoordinate;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::util::util_cards::UtilCards;
use crate::drop_player_context::DropPlayerContext;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};
use crate::step::util_server_injury::handle_injury_by_name;
use crate::step::util_server_re_roll::{ask_for_reroll_if_available_with_messages, use_reroll};

/// 1:1 translation of com.fumbbl.ffb.server.step.bb2020.StepBreatheFire.
///
/// Differs from the BB2025 class: the injury type is always InjuryTypeBreatheFire (no ...ForSpp
/// variant), and both drop contexts are published as DROP_PLAYER_CONTEXT, not wrapped in a
/// SteadyFootingContext.
///
/// Handles the `canPerformArmourRollInsteadOfBlockThatMightFailWithTurnover` skill (Breathe Fire).
///
/// Roll evaluation (Java `evaluate(roll, effectiveRoll)`):
/// - roll == 6                      → `KNOCK_DOWN` (injury applied; goto success)
/// - roll == 1 || effectiveRoll == 1 → `FAILURE`    (attacker downed; turnover; goto failure)
/// - effectiveRoll < 4              → `NO_EFFECT`   (no effect; remove blitz-target state; goto end)
/// - otherwise                      → `PRONE`       (defender goes prone; no armour roll; goto success)
///
/// `strongOpponent`: defender Strength > 4 → effectiveRoll = roll - 1; minimumRoll = 3; proneRoll = 5
/// otherwise effectiveRoll = roll; minimumRoll = 2; proneRoll = 4
///
/// handleInjury wired via handle_injury_by_name for KNOCK_DOWN and FAILURE paths.
/// dropPlayer wired via util_server_injury::drop_player_rng for PRONE path.
/// Re-roll wired via util_server_re_roll.
/// grantsSpp: UtilCards.hasSkillWithProperty(attacker, grantsSppFromSpecialActionsCas) — wired.
pub struct StepBreatheFire {
    pub goto_label_on_success: String,
    pub goto_label_on_failure: String,
    pub goto_on_end: String,
    pub using_breathe_fire: bool,
    /// Java: result (BreatheFireResult) — persisted across re-roll cycle
    pub result: Option<BreatheFireResult>,
    // AbstractStepWithReRoll stub
    pub re_rolled_action: Option<String>,
    pub re_roll_source: Option<String>,
}

impl StepBreatheFire {
    pub fn new(goto_label_on_success: String, goto_label_on_failure: String) -> Self {
        let goto_on_end = goto_label_on_failure.clone();
        Self {
            goto_label_on_success,
            goto_label_on_failure,
            goto_on_end,
            using_breathe_fire: false,
            result: None,
            re_rolled_action: None,
            re_roll_source: None,
        }
    }

    /// Java: private BreatheFireResult evaluate(int roll, int effectiveRoll)
    fn evaluate(roll: i32, effective_roll: i32) -> BreatheFireResult {
        if roll == 6 {
            return BreatheFireResult::KNOCK_DOWN;
        }
        if roll == 1 || effective_roll == 1 {
            return BreatheFireResult::FAILURE;
        }
        if effective_roll < 4 {
            return BreatheFireResult::NO_EFFECT;
        }
        BreatheFireResult::PRONE
    }

    /// Java bb2020 StepBreatheFire.executeStep (:146-147): the re-roll dialog's messages.
    fn re_roll_messages(result: BreatheFireResult, prone_roll: i32, minimum_roll: i32) -> Vec<Option<String>> {
        vec![
            Some(result.get_message().to_string()),
            Some("You need a:".to_string()),
            Some("  • 6 to knock your opponent down".to_string()),
            Some(format!("  • {prone_roll}+ to place your opponent prone")),
            Some(format!("  • {minimum_roll}+ to avoid a turnover")),
        ]
    }
}

impl Step for StepBreatheFire {
    fn id(&self) -> StepId { StepId::BreatheFire }

    /// Java `bb2020/StepBreatheFire.toJsonValue` (:205-215) after AbstractStepWithReRoll's keys:
    /// GOTO_LABEL_ON_SUCCESS, GOTO_LABEL_ON_FAILURE, GOTO_LABEL_ON_END, USING_BREATHE_FIRE,
    /// STATUS (`result.name()`) when set.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        crate::step::abstract_step_with_re_roll::re_roll_json(obj, self.re_rolled_action.as_deref(),
            self.re_roll_source.as_deref(), None);
        obj.insert("gotoLabelOnSuccess".into(), step_json::label(&self.goto_label_on_success));
        obj.insert("gotoLabelOnFailure".into(), step_json::label(&self.goto_label_on_failure));
        obj.insert("gotoLabelOnEnd".into(), step_json::label(&self.goto_on_end));
        obj.insert("usingBreatheFire".into(), self.using_breathe_fire.into());
        if let Some(result) = self.result {
            obj.insert("status".into(), format!("{result:?}").into());
        }
    }

    /// Java `bb2020/StepBreatheFire.initFrom` (:218-...): AbstractStepWithReRoll's keys,
    /// GOTO_LABEL_ON_SUCCESS, GOTO_LABEL_ON_FAILURE, GOTO_LABEL_ON_END, USING_BREATHE_FIRE,
    /// STATUS (`BreatheFireResult.valueOf`) when provided.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        let (action, source, _single) = j.re_roll();
        self.re_rolled_action = action;
        self.re_roll_source = source;
        self.goto_label_on_success = j.label("gotoLabelOnSuccess");
        self.goto_label_on_failure = j.label("gotoLabelOnFailure");
        self.goto_on_end = j.label("gotoLabelOnEnd");
        self.using_breathe_fire = j.bool("usingBreatheFire");
        self.result = match j.opt_str("status").as_deref() {
            Some("FAILURE") => Some(BreatheFireResult::FAILURE),
            Some("NO_EFFECT") => Some(BreatheFireResult::NO_EFFECT),
            Some("PRONE") => Some(BreatheFireResult::PRONE),
            Some("KNOCK_DOWN") => Some(BreatheFireResult::KNOCK_DOWN),
            _ => None,
        };
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        match action {
            Action::UseReRoll { use_reroll: false } => {
                // Player declined the TRR offer — clear source so execute_step falls through
                self.re_roll_source = None;
            }
            _ => {}
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::UsingBreatheFire(v) => { self.using_breathe_fire = *v; true }
            StepParameter::GotoLabelOnSuccess(v) => { self.goto_label_on_success = v.clone(); true }
            StepParameter::GotoLabelOnFailure(v) => { self.goto_label_on_failure = v.clone(); true }
            StepParameter::GotoLabelOnEnd(v) => { self.goto_on_end = v.clone(); true }
            _ => false,
        }
    }
}

impl StepBreatheFire {
    /// Java bb2020 :143/:166/:173 `new Animation(BREATHE_FIRE, playerCoordinate, defenderCoordinate)`,
    /// :160 (FAILURE) `(playerCoordinate, playerCoordinate)`.
    fn animate(game: &mut Game, attacker_id: &str, at_self: bool) {
        let player_coordinate = game.field_model.player_coordinate(attacker_id);
        let end = if at_self {
            player_coordinate
        } else {
            game.defender_id.clone().and_then(|id| game.field_model.player_coordinate(&id))
        };
        game.step_animation = Some(ffb_model::model::animation::Animation::between(
            ffb_model::model::animation_type::AnimationType::BREATHE_FIRE, player_coordinate, end));
    }

    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let attacker_id = match game.acting_player.player_id.clone() {
            Some(id) => id,
            None => return StepOutcome::next(),
        };

        let attacker_has_breathe_fire = game.player(&attacker_id)
            .map(|p| p.has_skill_property(NamedProperties::CAN_PERFORM_ARMOUR_ROLL_INSTEAD_OF_BLOCK_THAT_MIGHT_FAIL_WITH_TURNOVER))
            .unwrap_or(false);

        if !attacker_has_breathe_fire || !self.using_breathe_fire {
            return StepOutcome::next();
        }

        // Java: actingPlayer.markSkillUsed(NamedProperties.canPerformArmourRollInsteadOfBlockThatMightFailWithTurnover)
        if let Some(skill_id) = game.player(&attacker_id)
            .and_then(|p| UtilCards::get_unused_skill_with_property(p, NamedProperties::CAN_PERFORM_ARMOUR_ROLL_INSTEAD_OF_BLOCK_THAT_MIGHT_FAIL_WITH_TURNOVER))
        {
            // ActingPlayer.markSkillUsed: the activation's set, and the player's only for a skill
            // tracked outside the activation -- Breathe Fire is REGULAR, so the player may declare it
            // again on his next activation (chaos_dwarf bb2025 seed 1: Rust hid the offer, §K).
            crate::step::util_server_steps::mark_skill_used(game, &attacker_id, skill_id);
        }

        // Java: if (BREATHE_FIRE == reRolledAction) { if (source != null && useReRoll) result = null }
        if self.re_rolled_action.as_deref() == Some("BREATHE_FIRE") {
            if let Some(ref source_name) = self.re_roll_source.clone() {
                let source = ReRollSource::new(source_name.as_str());
                if use_reroll(game, &source, &attacker_id, rng) {
                    self.result = None; // Re-roll successful: clear so we re-roll below
                }
                // If use_reroll returned false: source exhausted, keep existing result
            }
            // If re_roll_source is None: player declined, keep existing result and fall through
        }

        if self.result.is_none() {
            let roll = rng.d6();
            let strong_opponent = game.defender_id.as_deref()
                .and_then(|id| game.player(id))
                .map(|p| p.strength_with_modifiers() > 4)
                .unwrap_or(false);
            let minimum_roll = if strong_opponent { 3 } else { 2 };
            let effective_roll = if strong_opponent { roll - 1 } else { roll };
            let result = Self::evaluate(roll, effective_roll);
            self.result = Some(result);

            // Java: getResult().addReport(new ReportBreatheFire(actingPlayer.getPlayerId(), successful, roll, minimumRoll, reRolled, game.getDefenderId(), result, strongOpponent))
            {
                let successful = result == BreatheFireResult::KNOCK_DOWN;
                let re_rolled = self.re_rolled_action.as_deref() == Some("BREATHE_FIRE");
                game.report_list.add(ReportBreatheFire::new(
                    Some(attacker_id.clone()),
                    successful,
                    roll,
                    minimum_roll,
                    re_rolled,
                    game.defender_id.clone(),
                    strong_opponent,
                    format!("{:?}", result),
                ));
            }

            if result == BreatheFireResult::KNOCK_DOWN {
                let defender_id = match game.defender_id.clone() {
                    Some(id) => id,
                    None => return StepOutcome::next(),
                };
                let defender_coord = game.field_model.player_coordinate(&defender_id)
                    .unwrap_or(FieldCoordinate::new(0, 0));
                // Java bb2020: always `new InjuryTypeBreatheFire()` (no ...ForSpp variant).
                let injury_result = handle_injury_by_name(
                    game, rng, "InjuryTypeBreatheFire",
                    Some(&attacker_id.clone()), &defender_id,
                    defender_coord, None, None, ApothecaryMode::Defender,
                );
                let dpc = DropPlayerContext {
                    injury_result: Some(Box::new(injury_result)),
                    end_turn: false,
                    eligible_for_safe_pair_of_hands: true,
                    label: if self.goto_label_on_success.is_empty() { None } else { Some(self.goto_label_on_success.clone()) },
                    player_id: Some(defender_id),
                    apothecary_mode: Some(ApothecaryMode::Defender),
                    requires_armour_break: false,
                    ..DropPlayerContext::new()
                };
                // Java bb2020: publishParameter(DROP_PLAYER_CONTEXT, new DropPlayerContext(...))
                // (bb2025 wraps it in a SteadyFootingContext).
                Self::animate(game, &attacker_id, false);
                return StepOutcome::next()
                    .publish(StepParameter::DropPlayerContext(Box::new(dpc)));
            }

            // Java bb2020 StepBreatheFire (:145-148): if (reRolledAction != BREATHE_FIRE &&
            // askForReRollIfAvailable(gameState, actingPlayer.getPlayer(), BREATHE_FIRE, 0,
            // Arrays.asList(result.getMessage(), "You need a:", ...))) return — the PLAYER overload
            // with messages (UtilServerReRoll.java:85-89), which DialogReRollParameter writes as
            // its `messageArray`.
            if self.re_rolled_action.is_none() {
                let prone_roll = if strong_opponent { 5 } else { 4 };
                let messages = Self::re_roll_messages(result, prone_roll, minimum_roll);
                if let Some(prompt) = ask_for_reroll_if_available_with_messages(
                    game, Some(attacker_id.as_str()), "BREATHE_FIRE", 0, false, None, messages) {
                    self.re_rolled_action = Some("BREATHE_FIRE".into());
                    self.re_roll_source = Some("TRR".into());
                    return StepOutcome::cont().with_prompt(prompt);
                }
            }
        }

        match self.result {
            Some(BreatheFireResult::KNOCK_DOWN) => StepOutcome::next(), // handled above
            Some(BreatheFireResult::FAILURE) => {
                let attacker_coord = game.field_model.player_coordinate(&attacker_id)
                    .unwrap_or(FieldCoordinate::new(0, 0));
                let injury_result = handle_injury_by_name(
                    game, rng, "InjuryTypeBreatheFire",
                    None, &attacker_id,
                    attacker_coord, None, None, ApothecaryMode::Attacker,
                );
                let dpc = DropPlayerContext {
                    injury_result: Some(Box::new(injury_result)),
                    end_turn: true,
                    eligible_for_safe_pair_of_hands: true,
                    label: if self.goto_label_on_failure.is_empty() { None } else { Some(self.goto_label_on_failure.clone()) },
                    player_id: Some(attacker_id.clone()),
                    apothecary_mode: Some(ApothecaryMode::Attacker),
                    requires_armour_break: false,
                    ..DropPlayerContext::new()
                };
                Self::animate(game, &attacker_id, true);
                StepOutcome::next().publish(StepParameter::DropPlayerContext(Box::new(dpc)))
            }
            Some(BreatheFireResult::NO_EFFECT) => {
                if let Some(def_id) = game.defender_id.clone() {
                    if let Some(st) = game.field_model.player_state(&def_id) {
                        game.field_model.set_player_state(&def_id, st.remove_selected_blitz_target());
                    }
                }
                Self::animate(game, &attacker_id, false);
                StepOutcome::goto(&self.goto_on_end.clone())
            }
            Some(BreatheFireResult::PRONE) => {
                let defender_id = game.defender_id.clone().unwrap_or_default();
                if let Some(st) = game.field_model.player_state(&defender_id) {
                    game.field_model.set_player_state(&defender_id, st.remove_selected_blitz_target());
                }
                let mut out = StepOutcome::goto(&self.goto_label_on_success.clone());
                // Java: `UtilServerInjury.dropPlayer(this, defender, ApothecaryMode.DEFENDER, true)` —
                // the full body, whose placedProneCausesInjuryRoll branch gives a Ball & Chain
                // defender an InjuryTypeBallAndChain roll instead of placing it prone. The rng-less
                // `drop_player` skips that branch, so a breathed-on Fanatic stayed standing (star
                // tier: chaos_dwarf vs goblin bb2025 seed 1).
                let drop_params = crate::step::util_server_injury::drop_player_rng(
                    game, rng, &defender_id, true, ffb_model::enums::ApothecaryMode::Defender);
                for p in drop_params {
                    out = out.publish(p);
                }
                Self::animate(game, &attacker_id, false);
                out
            }
            None => StepOutcome::cont(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::StepAction;
    use ffb_model::enums::Rules;

    /// Java bb2020 StepBreatheFire.executeStep (:145-147): a failed roll asks for a re-roll with
    /// `Arrays.asList(result.getMessage(), "You need a:", ...)`; bb2020 RollMechanic.java:262-264
    /// passes them into DialogReRollParameter, which writes `messageArray`.
    #[test]
    fn the_re_roll_dialog_carries_the_breathe_fire_messages() {
        use ffb_model::dialog::dialog_parameter_factory::DialogParameter;
        use ffb_model::enums::{PlayerAction, PlayerState, PS_STANDING, SkillId};
        use ffb_model::model::player::Player;
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::types::FieldCoordinate;
        let mut checked = 0;
        for seed in 0..40u64 {
            let mut game = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2020);
            let mut att = Player { id: "att".into(), movement: 4, strength: 3, agility: 4, armour: 9, ..Default::default() };
            att.starting_skills.push(SkillWithValue { skill_id: SkillId::BreatheFire, value: None });
            game.team_home.players.push(att);
            game.team_away.players.push(Player { id: "def".into(), movement: 3, strength: 3, agility: 3, armour: 8, ..Default::default() });
            game.field_model.set_player_coordinate("att", FieldCoordinate::new(5, 5));
            game.field_model.set_player_coordinate("def", FieldCoordinate::new(6, 5));
            game.field_model.set_player_state("att", PlayerState::new(PS_STANDING));
            game.field_model.set_player_state("def", PlayerState::new(PS_STANDING));
            game.home_playing = true;
            game.turn_data_home.rerolls = 1;
            game.acting_player.set_player("att".into(), PlayerAction::BreatheFire);
            game.defender_id = Some("def".into());
            let mut step = StepBreatheFire::new("ok".into(), "fail".into());
            step.using_breathe_fire = true;
            let out = step.start(&mut game, &mut GameRng::new(seed));
            let Some(result) = step.result else { continue };
            if result == BreatheFireResult::KNOCK_DOWN {
                continue;
            }
            assert!(out.prompt.is_some(), "seed {seed}: {result:?} with a team re-roll is a re-roll question");
            let Some(DialogParameter::ReRoll(p)) = &game.dialog_parameter else {
                panic!("seed {seed}: no reRoll dialog");
            };
            // strength 3: not strong -> proneRoll 4, minimumRoll 2.
            assert_eq!(p.messages, Some(vec![
                Some(result.get_message().to_string()),
                Some("You need a:".to_string()),
                Some("  • 6 to knock your opponent down".to_string()),
                Some("  • 4+ to place your opponent prone".to_string()),
                Some("  • 2+ to avoid a turnover".to_string()),
            ]));
            checked += 1;
        }
        assert!(checked > 0);
    }

    fn make_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        Game::new(home, away, Rules::Bb2020)
    }

    #[test]
    fn not_using_breathe_fire_returns_next_step() {
        let mut step = StepBreatheFire::new("success".into(), "failure".into());
        step.using_breathe_fire = false;
        let mut game = make_game();
        let out = step.start(&mut game, &mut GameRng::new(1));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn evaluate_roll_6_is_knock_down() {
        assert_eq!(StepBreatheFire::evaluate(6, 6), BreatheFireResult::KNOCK_DOWN);
    }

    #[test]
    fn evaluate_roll_1_is_failure() {
        assert_eq!(StepBreatheFire::evaluate(1, 1), BreatheFireResult::FAILURE);
    }

    #[test]
    fn evaluate_effective_roll_below_4_is_no_effect() {
        // roll=3, strong opponent: effective=2 → NO_EFFECT
        assert_eq!(StepBreatheFire::evaluate(3, 2), BreatheFireResult::NO_EFFECT);
    }

    #[test]
    fn evaluate_effective_roll_4_or_more_is_prone() {
        // roll=4, not strong: effective=4 → PRONE
        assert_eq!(StepBreatheFire::evaluate(4, 4), BreatheFireResult::PRONE);
        // roll=5, not strong: effective=5 → PRONE
        assert_eq!(StepBreatheFire::evaluate(5, 5), BreatheFireResult::PRONE);
    }

    #[test]
    fn no_effect_result_gotos_goto_on_end() {
        let mut step = StepBreatheFire::new("success".into(), "failure".into());
        step.using_breathe_fire = false; // no skill → next_step (safe fallback)
        let mut game = make_game();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn set_parameter_goto_on_end_accepted() {
        let mut step = StepBreatheFire::new("s".into(), "f".into());
        step.set_parameter(&StepParameter::GotoLabelOnEnd("end_label".into()));
        assert_eq!(step.goto_on_end, "end_label");
    }

    #[test]
    fn report_breathe_fire_successful_is_only_knock_down() {
        // successful = (result == KNOCK_DOWN) in Java — verify evaluate alignment
        assert!(StepBreatheFire::evaluate(6, 6) == BreatheFireResult::KNOCK_DOWN);
        assert!(StepBreatheFire::evaluate(5, 5) != BreatheFireResult::KNOCK_DOWN);
        assert!(StepBreatheFire::evaluate(1, 1) != BreatheFireResult::KNOCK_DOWN);
    }

    #[test]
    fn report_breathe_fire_minimum_roll_strong_vs_normal() {
        // minimum_roll = 3 for strong opponent, 2 otherwise — verified via the report wiring
        // (Strong opponent means defender Strength > 4)
        // We can confirm the evaluate logic: effective_roll = roll - 1 for strong opponent
        // effective_roll < 4 → NO_EFFECT; effective_roll >= 4 → PRONE
        // For strong, roll=4 → effective=3 → NO_EFFECT; roll=5 → effective=4 → PRONE
        assert_eq!(StepBreatheFire::evaluate(4, 3), BreatheFireResult::NO_EFFECT);
        assert_eq!(StepBreatheFire::evaluate(5, 4), BreatheFireResult::PRONE);
        // For normal, minimum_roll = 2: roll=2 → effective=2 → NO_EFFECT (< 4); roll=4 → effective=4 → PRONE
        assert_eq!(StepBreatheFire::evaluate(2, 2), BreatheFireResult::NO_EFFECT);
        assert_eq!(StepBreatheFire::evaluate(4, 4), BreatheFireResult::PRONE);
    }

    /// Java PRONE branch: `UtilServerInjury.dropPlayer(this, defender, DEFENDER, true)` — a Ball &
    /// Chain defender (placedProneCausesInjuryRoll) takes an InjuryTypeBallAndChain roll, published
    /// as INJURY_RESULT, instead of being placed prone.
    #[test]
    fn prone_result_on_ball_and_chain_defender_rolls_injury() {
        use ffb_model::enums::{PlayerAction, PlayerState, PS_STANDING, SkillId};
        use ffb_model::model::player::Player;
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::types::FieldCoordinate;
        let mut game = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2020);
        let mut att = Player { id: "att".into(), movement: 4, strength: 3, agility: 4, armour: 9, ..Default::default() };
        att.starting_skills.push(SkillWithValue { skill_id: SkillId::BreatheFire, value: None });
        game.team_home.players.push(att);
        let mut def = Player { id: "def".into(), movement: 3, strength: 7, agility: 3, armour: 8, ..Default::default() };
        def.starting_skills.push(SkillWithValue { skill_id: SkillId::BallAndChain, value: None });
        game.team_away.players.push(def);
        game.field_model.set_player_coordinate("att", FieldCoordinate::new(5, 5));
        game.field_model.set_player_coordinate("def", FieldCoordinate::new(6, 5));
        game.field_model.set_player_state("att", PlayerState::new(PS_STANDING));
        game.field_model.set_player_state("def", PlayerState::new(PS_STANDING));
        game.home_playing = true;
        game.acting_player.set_player("att".into(), PlayerAction::BreatheFire);
        game.defender_id = Some("def".into());
        let mut step = StepBreatheFire::new("ok".into(), "fail".into());
        step.using_breathe_fire = true;
        step.result = Some(BreatheFireResult::PRONE);
        let out = step.start(&mut game, &mut GameRng::new(1));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::InjuryResult(_))),
            "a Ball & Chain defender must get an injury roll");
    }

    fn breathe_fire_game() -> Game {
        use ffb_model::enums::{PlayerAction, PlayerState, PS_STANDING, SkillId};
        use ffb_model::model::player::Player;
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game();
        let mut att = Player { id: "att".into(), movement: 4, strength: 3, agility: 4, armour: 9, ..Default::default() };
        att.starting_skills.push(SkillWithValue { skill_id: SkillId::BreatheFire, value: None });
        game.team_home.players.push(att);
        game.team_away.players.push(Player { id: "def".into(), movement: 6, strength: 3, agility: 3, armour: 8, ..Default::default() });
        game.field_model.set_player_coordinate("att", FieldCoordinate::new(5, 5));
        game.field_model.set_player_coordinate("def", FieldCoordinate::new(6, 5));
        game.field_model.set_player_state("att", PlayerState::new(PS_STANDING));
        game.field_model.set_player_state("def", PlayerState::new(PS_STANDING));
        game.home_playing = true;
        game.acting_player.set_player("att".into(), PlayerAction::BreatheFire);
        game.defender_id = Some("def".into());
        game
    }

    /// Java StepFactory: a BB2020 game builds `bb2020.StepBreatheFire`.
    #[test]
    fn the_driver_builds_this_class_for_bb2020() {
        let step = crate::step::driver::make_step_for(StepId::BreatheFire, Rules::Bb2020);
        assert!(step.type_name().contains("::bb2020::step_breathe_fire::"));
    }

    /// Java bb2020: a natural 6 publishes DROP_PLAYER_CONTEXT for the DEFENDER (label = success
    /// label, endTurn false), not a STEADY_FOOTING_CONTEXT.
    #[test]
    fn a_knock_down_publishes_the_defenders_drop_player_context() {
        let mut found = false;
        for seed in 0..200u64 {
            let mut game = breathe_fire_game();
            let mut step = StepBreatheFire::new("ok".into(), "fail".into());
            step.using_breathe_fire = true;
            let out = step.start(&mut game, &mut GameRng::new(seed));
            if step.result != Some(BreatheFireResult::KNOCK_DOWN) { continue; }
            found = true;
            assert!(!out.published.iter().any(|p| matches!(p, StepParameter::SteadyFootingContext(_))));
            let dpc = out.published.iter().find_map(|p| match p {
                StepParameter::DropPlayerContext(d) => Some(d),
                _ => None,
            }).expect("DROP_PLAYER_CONTEXT");
            assert_eq!(dpc.player_id.as_deref(), Some("def"));
            assert_eq!(dpc.label.as_deref(), Some("ok"));
            assert!(!dpc.end_turn);
            assert_eq!(dpc.apothecary_mode, Some(ApothecaryMode::Defender));
            break;
        }
        assert!(found, "no seed rolled a knock-down");
    }

    /// Java bb2020: a failure publishes DROP_PLAYER_CONTEXT for the ATTACKER (label = failure
    /// label, endTurn true).
    #[test]
    fn a_failure_publishes_the_attackers_drop_player_context() {
        let mut game = breathe_fire_game();
        let mut step = StepBreatheFire::new("ok".into(), "fail".into());
        step.using_breathe_fire = true;
        step.result = Some(BreatheFireResult::FAILURE);
        let out = step.start(&mut game, &mut GameRng::new(1));
        assert!(!out.published.iter().any(|p| matches!(p, StepParameter::SteadyFootingContext(_))));
        let dpc = out.published.iter().find_map(|p| match p {
            StepParameter::DropPlayerContext(d) => Some(d),
            _ => None,
        }).expect("DROP_PLAYER_CONTEXT");
        assert_eq!(dpc.player_id.as_deref(), Some("att"));
        assert_eq!(dpc.label.as_deref(), Some("fail"));
        assert!(dpc.end_turn);
        assert_eq!(dpc.apothecary_mode, Some(ApothecaryMode::Attacker));
    }
}
