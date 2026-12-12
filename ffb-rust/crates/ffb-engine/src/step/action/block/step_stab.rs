/// 1:1 translation of `com.fumbbl.ffb.server.step.action.block.StepStab` (COMMON rules).
///
/// The Stab special action: the attacker rolls armour against the defender instead of blocking.
/// Java's step only holds the state (GOTO_LABEL_ON_SUCCESS, USING_STAB) and calls the hooks; the
/// action is the edition's StabBehaviour (`skill_behaviour::{bb2016,bb2020,bb2025}::stab_behaviour`).
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::skill_behaviour::dispatch;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};

/// Java `StepStab.StepState` as the hooks see it, and the outcome they decide.
#[derive(Debug, Default)]
pub struct StepStabHookState {
    pub goto_label_on_success: String,
    pub using_stab: Option<bool>,
    pub outcome: Option<StepOutcome>,
}

pub struct StepStab {
    /// Java: state.goToLabelOnSuccess — GOTO_LABEL_ON_SUCCESS init parameter.
    pub goto_label_on_success: String,
    /// Java: state.usingStab — set by USING_STAB parameter from a preceding step.
    pub using_stab: Option<bool>,
}

impl StepStab {
    pub fn new() -> Self {
        Self {
            goto_label_on_success: String::new(),
            using_stab: None,
        }
    }
}

impl Default for StepStab {
    fn default() -> Self { Self::new() }
}

impl Step for StepStab {
    fn id(&self) -> StepId { StepId::Stab }

    /// Java `toJsonValue` (:100-105): GOTO_LABEL_ON_SUCCESS, USING_STAB (Boolean, absent while
    /// null).
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        obj.insert("gotoLabelOnSuccess".into(), crate::step::step_json::label(&self.goto_label_on_success));
        if let Some(using) = self.using_stab {
            obj.insert("usingStab".into(), using.into());
        }
    }

    /// Java `initFrom` (:107-113): GOTO_LABEL_ON_SUCCESS, USING_STAB.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.goto_label_on_success = j.label("gotoLabelOnSuccess");
        self.using_stab = j.opt_bool("usingStab");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, _action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::GotoLabelOnSuccess(v) => { self.goto_label_on_success = v.clone(); true }
            StepParameter::UsingStab(v)          => { self.using_stab = Some(*v); true }
            _ => false,
        }
    }
}

impl StepStab {
    /// Java: `getGameState().executeStepHooks(this, state)`; the edition's StabBehaviour.
    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let mut hs = StepStabHookState {
            goto_label_on_success: self.goto_label_on_success.clone(),
            using_stab: self.using_stab,
            outcome: None,
        };
        dispatch::execute_step_hooks(game, rng, StepId::Stab, &mut hs);
        hs.outcome.unwrap_or_else(StepOutcome::next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::StepAction;
    use ffb_model::enums::{ApothecaryMode, Rules, SkillId, PS_STANDING, PS_PRONE};
    use ffb_model::model::skill_def::SkillWithValue;
    use ffb_model::types::FieldCoordinate;
    use ffb_model::enums::PlayerState;

    fn add_player(
        team: &mut ffb_model::model::team::Team,
        id: &str,
        nr: i32,
        skills: Vec<SkillId>,
        armour: i32,
    ) {
        team.players.push(ffb_model::model::player::Player {
            id: id.into(),
            name: id.into(),
            nr,
            position_id: "pos".into(),
            player_type: ffb_model::enums::PlayerType::Regular,
            gender: ffb_model::enums::PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4,
            armour,
            starting_skills: skills
                .into_iter()
                .map(|s| SkillWithValue { skill_id: s, value: None })
                .collect(),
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
        });
    }

    fn make_stab_game(rules: Rules, attacker_skills: Vec<SkillId>, defender_armour: i32) -> Game {
        let mut home = test_team("home", 0);
        let mut away = test_team("away", 0);
        add_player(&mut home, "att", 1, attacker_skills, 8);
        add_player(&mut away, "def", 2, vec![], defender_armour);
        let mut game = Game::new(home, away, rules);
        game.home_playing = true;
        game.acting_player.player_id = Some("att".into());
        game.defender_id = Some("def".into());
        game.field_model.set_player_coordinate("att", FieldCoordinate::new(5, 5));
        game.field_model.set_player_coordinate("def", FieldCoordinate::new(6, 5));
        game.field_model.set_player_state("att", PlayerState::new(PS_STANDING).change_active(true));
        game.field_model.set_player_state("def", PlayerState::new(PS_STANDING));
        game
    }

    fn seed_for_2d6(target_sum: i32) -> u64 {
        for s in 0u64..100_000 {
            let mut rng = GameRng::new(s);
            if rng.d6() + rng.d6() == target_sum { return s; }
        }
        panic!("no seed for 2d6={}", target_sum);
    }

    // ── shared gate checks (using_stab / no acting player) ──────────────────

    #[test]
    fn not_using_stab_returns_next() {
        let mut game = make_stab_game(Rules::Bb2016, vec![SkillId::Stab], 8);
        let mut step = StepStab::new();
        step.goto_label_on_success = "STAB".into();
        // using_stab = None (not set) → NEXT_STEP
        let outcome = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(outcome.action, StepAction::NextStep);
    }

    #[test]
    fn using_stab_false_returns_next() {
        let mut game = make_stab_game(Rules::Bb2016, vec![SkillId::Stab], 8);
        let mut step = StepStab::new();
        step.goto_label_on_success = "STAB".into();
        step.using_stab = Some(false);
        let outcome = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(outcome.action, StepAction::NextStep);
    }

    #[test]
    fn no_acting_player_returns_next() {
        let mut game = make_stab_game(Rules::Bb2016, vec![SkillId::Stab], 8);
        game.acting_player.player_id = None;
        let mut step = StepStab::new();
        step.using_stab = Some(true);
        let outcome = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(outcome.action, StepAction::NextStep);
    }

    #[test]
    fn no_defender_returns_next() {
        let mut game = make_stab_game(Rules::Bb2016, vec![SkillId::Stab], 8);
        game.defender_id = None;
        let mut step = StepStab::new();
        step.using_stab = Some(true);
        let outcome = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(outcome.action, StepAction::NextStep);
    }

    // ── bb2016: hasSkill gate, InjuryTypeStab(false), raw InjuryResult, separate dropPlayer ──

    #[test]
    fn bb2016_no_stab_skill_returns_next() {
        let mut game = make_stab_game(Rules::Bb2016, vec![], 8);
        let mut step = StepStab::new();
        step.goto_label_on_success = "STAB".into();
        step.using_stab = Some(true);
        let outcome = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(outcome.action, StepAction::NextStep);
    }

    #[test]
    fn bb2016_armor_not_broken_goes_to_label_without_defender_prone() {
        let seed = seed_for_2d6(8); // 8 <= 10 → not broken
        let mut game = make_stab_game(Rules::Bb2016, vec![SkillId::Stab], 10);
        let mut step = StepStab::new();
        step.goto_label_on_success = "STAB_OK".into();
        step.using_stab = Some(true);
        let outcome = step.start(&mut game, &mut GameRng::new(seed));
        assert_eq!(outcome.action, StepAction::GotoLabel);
        assert_eq!(outcome.goto_label.as_deref(), Some("STAB_OK"));
        assert_ne!(game.field_model.player_state("def").unwrap().base(), PS_PRONE);
        // Raw InjuryResult published (not a DropPlayerContext) with armor not broken.
        let has_injury_result = outcome.published.iter().any(|p| {
            if let StepParameter::InjuryResult(r) = p {
                !r.injury_context().is_armor_broken() && r.injury_context().get_injury_roll().is_none()
            } else { false }
        });
        assert!(has_injury_result);
        assert!(!outcome.published.iter().any(|p| matches!(p, StepParameter::DropPlayerContext(_))));
    }

    #[test]
    fn bb2016_armor_broken_drops_defender_and_rolls_injury() {
        let seed = seed_for_2d6(12); // 12 > 2 → breaks
        let mut game = make_stab_game(Rules::Bb2016, vec![SkillId::Stab], 2);
        let mut step = StepStab::new();
        step.goto_label_on_success = "STAB_HURT".into();
        step.using_stab = Some(true);
        let outcome = step.start(&mut game, &mut GameRng::new(seed));
        assert_eq!(outcome.action, StepAction::GotoLabel);
        // Java: separate UtilServerInjury.dropPlayer call places the defender PRONE.
        assert_eq!(game.field_model.player_state("def").unwrap().base(), PS_PRONE);
        let injury_ok = outcome.published.iter().any(|p| {
            if let StepParameter::InjuryResult(r) = p {
                r.injury_context().is_armor_broken() && r.injury_context().get_injury_roll().is_some()
            } else { false }
        });
        assert!(injury_ok);
    }

    /// Java bb2016 `StabBehaviour.handleExecuteStepHook` drops a stabbed defender whose armour
    /// broke with `UtilServerInjury.dropPlayer(step, defender, ApothecaryMode.DEFENDER)`, and
    /// `dropPlayer` (UtilServerInjury.java:316/341) rolls an `InjuryTypeBallAndChain` injury
    /// for a victim with placedProneCausesInjuryRoll: two more dice. With the same seed, a Ball
    /// and Chain victim therefore draws at least two dice more than a plain one.
    #[test]
    fn bb2016_a_stabbed_ball_and_chain_player_gets_the_drop_injury_roll() {
        let seed = seed_for_2d6(12);
        let count = |skills: Vec<SkillId>| {
            let mut home = test_team("home", 0);
            let mut away = test_team("away", 0);
            add_player(&mut home, "att", 1, vec![SkillId::Stab], 8);
            add_player(&mut away, "def", 2, skills, 2);
            let mut game = Game::new(home, away, Rules::Bb2016);
            game.home_playing = true;
            game.acting_player.player_id = Some("att".into());
            game.defender_id = Some("def".into());
            game.field_model.set_player_coordinate("att", FieldCoordinate::new(5, 5));
            game.field_model.set_player_coordinate("def", FieldCoordinate::new(6, 5));
            game.field_model.set_player_state("att", PlayerState::new(PS_STANDING).change_active(true));
            game.field_model.set_player_state("def", PlayerState::new(PS_STANDING));
            let mut step = StepStab::new();
            step.goto_label_on_success = "STAB_HURT".into();
            step.using_stab = Some(true);
            let mut rng = GameRng::new(seed);
            let out = step.start(&mut game, &mut rng);
            assert!(out.published.iter().any(|p| matches!(p,
                StepParameter::InjuryResult(r) if r.injury_context().is_armor_broken())));
            rng.call_count
        };
        let plain = count(vec![]);
        let chained = count(vec![SkillId::BallAndChain]);
        assert!(chained >= plain + 2, "plain {plain}, ball and chain {chained}");
    }

    #[test]
    fn bb2016_use_injury_modifiers_false_skips_niggling_modifier() {
        // Java: bb2016 constructs `new InjuryTypeStab(false)` — niggling/skill injury modifiers
        // never apply, unlike bb2020/bb2025's `new InjuryTypeStab(true)`.
        let seed = seed_for_2d6(12);
        let mut game = make_stab_game(Rules::Bb2016, vec![SkillId::Stab], 2);
        game.team_away.players.iter_mut().find(|p| p.id == "def").unwrap().lasting_injuries = vec![Some(ffb_model::enums::SeriousInjuryKind::SeriousInjuryNi)];
        let mut step = StepStab::new();
        step.goto_label_on_success = "STAB_HURT".into();
        step.using_stab = Some(true);
        let outcome = step.start(&mut game, &mut GameRng::new(seed));
        let injury_result = outcome.published.iter().find_map(|p| {
            if let StepParameter::InjuryResult(r) = p { Some(r) } else { None }
        }).expect("InjuryResult should be published");
        assert!(injury_result.injury_context().injury_modifiers.is_empty(),
            "bb2016 must not apply injury modifiers, got {:?}", injury_result.injury_context().injury_modifiers);
    }

    // ── bb2020/bb2025: property gate, DropPlayerContext publish, unconditional NEXT_STEP ────

    #[test]
    fn bb2020_missing_property_returns_next_and_publishes_nothing() {
        let mut game = make_stab_game(Rules::Bb2020, vec![], 8);
        let mut step = StepStab::new();
        step.goto_label_on_success = "STAB".into();
        step.using_stab = Some(true);
        let outcome = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(outcome.action, StepAction::NextStep);
        assert!(outcome.published.is_empty());
    }

    #[test]
    fn bb2020_has_property_publishes_drop_player_context_and_always_next_step() {
        // Even on a "successful" stab, bb2020/bb2025 always NEXT_STEP — the goto label is
        // embedded in the DropPlayerContext and consumed later by StepHandleDropPlayerContext.
        let seed = seed_for_2d6(12); // armor breaks
        let mut game = make_stab_game(Rules::Bb2020, vec![SkillId::Stab], 2);
        let mut step = StepStab::new();
        step.goto_label_on_success = "STAB_HURT".into();
        step.using_stab = Some(true);
        let outcome = step.start(&mut game, &mut GameRng::new(seed));
        assert_eq!(outcome.action, StepAction::NextStep);
        let dpc = outcome.published.iter().find_map(|p| {
            if let StepParameter::DropPlayerContext(c) = p { Some(c) } else { None }
        }).expect("DropPlayerContext should be published");
        assert_eq!(dpc.label.as_deref(), Some("STAB_HURT"));
        assert!(dpc.requires_armour_break);
        assert_eq!(dpc.player_id.as_deref(), Some("def"));
        assert_eq!(dpc.apothecary_mode, Some(ApothecaryMode::Defender));
        assert!(dpc.eligible_for_safe_pair_of_hands);
        // No raw InjuryResult published directly (only wrapped inside the context).
        assert!(!outcome.published.iter().any(|p| matches!(p, StepParameter::InjuryResult(_))));
    }

    #[test]
    fn bb2020_armor_not_broken_still_publishes_context_and_next_step() {
        let seed = seed_for_2d6(8);
        let mut game = make_stab_game(Rules::Bb2020, vec![SkillId::Stab], 10);
        let mut step = StepStab::new();
        step.goto_label_on_success = "STAB_OK".into();
        step.using_stab = Some(true);
        let outcome = step.start(&mut game, &mut GameRng::new(seed));
        assert_eq!(outcome.action, StepAction::NextStep);
        assert!(outcome.published.iter().any(|p| matches!(p, StepParameter::DropPlayerContext(_))));
    }

    // ── bb2025: grantsSppFromSpecialActionsCas picks InjuryTypeStabForSpp ────────────────────

    #[test]
    fn bb2025_without_violent_innovator_uses_plain_injury_type_stab() {
        // Java: `Stab` is constructed with `worthSpps=false` — plain InjuryTypeStab never
        // awards a casualty SPP, unlike InjuryTypeStabForSpp (`worthSpps=true`).
        let seed = seed_for_2d6(12);
        let mut game = make_stab_game(Rules::Bb2025, vec![SkillId::Stab], 2);
        let mut step = StepStab::new();
        step.goto_label_on_success = "STAB_HURT".into();
        step.using_stab = Some(true);
        let outcome = step.start(&mut game, &mut GameRng::new(seed));
        let dpc = outcome.published.iter().find_map(|p| {
            if let StepParameter::DropPlayerContext(c) = p { Some(c) } else { None }
        }).expect("DropPlayerContext should be published");
        let injury_result = dpc.injury_result.as_ref().expect("injury result present");
        assert!(!injury_result.injury_context().is_worth_spps);
        assert!(injury_result.injury_context().is_caused_by_opponent);
    }

    #[test]
    fn bb2025_with_violent_innovator_uses_injury_type_stab_for_spp() {
        let seed = seed_for_2d6(12);
        let mut game = make_stab_game(Rules::Bb2025, vec![SkillId::Stab, SkillId::ViolentInnovator], 2);
        let mut step = StepStab::new();
        step.goto_label_on_success = "STAB_HURT".into();
        step.using_stab = Some(true);
        let outcome = step.start(&mut game, &mut GameRng::new(seed));
        let dpc = outcome.published.iter().find_map(|p| {
            if let StepParameter::DropPlayerContext(c) = p { Some(c) } else { None }
        }).expect("DropPlayerContext should be published");
        let injury_result = dpc.injury_result.as_ref().expect("injury result present");
        assert!(injury_result.injury_context().is_worth_spps);
        assert!(injury_result.injury_context().is_caused_by_opponent);
    }

    #[test]
    fn set_parameter_stores_fields() {
        let mut step = StepStab::new();
        assert!(step.set_parameter(&StepParameter::GotoLabelOnSuccess("G".into())));
        assert!(step.set_parameter(&StepParameter::UsingStab(true)));
        assert_eq!(step.goto_label_on_success, "G");
        assert_eq!(step.using_stab, Some(true));
        assert!(!step.set_parameter(&StepParameter::EndPlayerAction(true)));
    }
}
