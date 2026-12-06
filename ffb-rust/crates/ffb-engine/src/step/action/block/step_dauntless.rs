/// 1:1 translation of com.fumbbl.ffb.server.step.action.block.StepDauntless (COMMON rules).
///
/// The step holds the state and calls the hooks: Dauntless (`mixed.DauntlessBehaviour`, priority
/// 2, bb2020 / bb2025; `bb2016.DauntlessBehaviour`), Indomitable (`mixed.IndomitableBehaviour`,
/// priority 3) and Blind Rage's command hook (`mixed.BlindRageBehaviour`, priority 1).
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};

/// The `ActionStatus` values Java's StepDauntless.StepState.status takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DauntlessStatus {
    WaitingForSkillUse,
    SkillChoiceYes,
    SkillChoiceNo,
}

/// Java `StepDauntless.StepState` plus the re-roll fields.
#[derive(Debug, Default)]
pub struct StepDauntlessState {
    /// Java: state.status
    pub status: Option<DauntlessStatus>,
    /// Java: state.usingStab
    pub using_stab: bool,
    /// Java: state.usingChainsaw
    pub using_chainsaw: bool,
    /// Java: state.usingVomit
    pub using_vomit: bool,
    /// Java: state.usingBreatheFire
    pub using_breathe_fire: bool,
    /// Java: state.usingChomp
    pub using_chomp: bool,
    // AbstractStepWithReRoll fields
    pub re_rolled_action: Option<String>,
    pub re_roll_source: Option<String>,
}

impl StepDauntlessState {
    /// Java: StepState.usesSpecialAction()
    pub fn uses_special_action(&self) -> bool {
        self.using_stab
            || self.using_chainsaw
            || self.using_vomit
            || self.using_breathe_fire
            || self.using_chomp
    }
}

/// Java `StepDauntless`: holds the state, read and written by the edition's hooks.
pub struct StepDauntless {
    pub state: StepDauntlessState,
}

impl std::ops::Deref for StepDauntless {
    type Target = StepDauntlessState;
    fn deref(&self) -> &StepDauntlessState { &self.state }
}

impl std::ops::DerefMut for StepDauntless {
    fn deref_mut(&mut self) -> &mut StepDauntlessState { &mut self.state }
}

/// What the hooks see: the step's state, and the outcome they decide.
pub struct StepDauntlessHookState {
    pub state: StepDauntlessState,
    pub outcome: Option<StepOutcome>,
}

impl StepDauntless {
    pub fn new() -> Self {
        Self { state: StepDauntlessState::default() }
    }

    /// Java: `getGameState().executeStepHooks(this, state)`.
    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let mut hs = StepDauntlessHookState { state: std::mem::take(&mut self.state), outcome: None };
        crate::skill_behaviour::dispatch::execute_step_hooks(game, rng, StepId::Dauntless, &mut hs);
        self.state = hs.state;
        hs.outcome.unwrap_or_else(StepOutcome::next)
    }
}

impl Default for StepDauntless {
    fn default() -> Self { Self::new() }
}

impl Step for StepDauntless {
    fn id(&self) -> StepId { StepId::Dauntless }

    /// Java `toJsonValue` (:89-100) after AbstractStepWithReRoll's keys: USING_STAB, STATUS
    /// when set, USING_CHAINSAW, USING_VOMIT, USING_BREATHE_FIRE, USING_CHOMP. The five are
    /// Java Booleans, absent while null; Rust keeps them as `bool`. The first four arrive with the
    /// block's parameters and are written; usingChomp, never published to this step in the
    /// sequences seen, is written only when true. The bb2016 block sequence publishes only
    /// USING_STAB, so there the other three stay null too (written only when true).
    fn json_fields(&self, rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        let s = &self.state;
        crate::step::abstract_step_with_re_roll::re_roll_json(obj, s.re_rolled_action.as_deref(),
            s.re_roll_source.as_deref(), None);
        obj.insert("usingStab".into(), s.using_stab.into());
        if let Some(status) = s.status {
            obj.insert("status".into(), match status {
                DauntlessStatus::WaitingForSkillUse => "WAITING_FOR_SKILL_USE",
                DauntlessStatus::SkillChoiceYes => "SKILL_CHOICE_YES",
                DauntlessStatus::SkillChoiceNo => "SKILL_CHOICE_NO",
            }.into());
        }
        let bb2016 = rules == ffb_model::enums::Rules::Bb2016;
        for (key, value) in [("usingChainsaw", s.using_chainsaw), ("usingVomit", s.using_vomit),
                             ("usingBreatheFire", s.using_breathe_fire)] {
            if !bb2016 || value {
                obj.insert(key.into(), value.into());
            }
        }
        if s.using_chomp {
            obj.insert("usingChomp".into(), true.into());
        }
    }

    /// Java `initFrom` (:109-122): AbstractStepWithReRoll's keys, USING_STAB, STATUS when
    /// provided (`ActionStatus.valueOf`), USING_CHAINSAW, USING_VOMIT, USING_BREATHE_FIRE,
    /// USING_CHOMP. Java's null Booleans read back as Rust's `false`.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        let (action, source, _single) = j.re_roll();
        let s = &mut self.state;
        s.re_rolled_action = action;
        s.re_roll_source = source;
        s.using_stab = j.bool("usingStab");
        match j.opt_str("status").as_deref() {
            Some("WAITING_FOR_SKILL_USE") => s.status = Some(DauntlessStatus::WaitingForSkillUse),
            Some("SKILL_CHOICE_YES") => s.status = Some(DauntlessStatus::SkillChoiceYes),
            Some("SKILL_CHOICE_NO") => s.status = Some(DauntlessStatus::SkillChoiceNo),
            _ => {}
        }
        s.using_chainsaw = j.bool("usingChainsaw");
        s.using_vomit = j.bool("usingVomit");
        s.using_breathe_fire = j.bool("usingBreatheFire");
        s.using_chomp = j.bool("usingChomp");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        match action {
            Action::UseReRoll { use_reroll: false } => { self.re_roll_source = None; }
            // Java: CLIENT_USE_SKILL -> handleSkillCommand(command, state): the used skill's
            // command hooks for this step (Indomitable's choice, Blind Rage's re-roll).
            Action::UseSkill { skill_id, use_skill } => {
                let mut hs = StepDauntlessHookState { state: std::mem::take(&mut self.state), outcome: None };
                crate::skill_behaviour::dispatch::handle_skill_command(
                    game, StepId::Dauntless, &mut hs, *skill_id, *use_skill);
                self.state = hs.state;
            }
            _ => {}
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::UsingStab(v)        => { self.using_stab = *v; true }
            StepParameter::UsingChainsaw(v)    => { self.using_chainsaw = *v; true }
            StepParameter::UsingVomit(v)       => { self.using_vomit = *v; true }
            StepParameter::UsingBreatheFire(v) => { self.using_breathe_fire = *v; true }
            StepParameter::UsingChomp(v)       => { self.using_chomp = *v; true }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::action::Action;
    use crate::step::framework::test_team;
    use crate::step::framework::StepAction;
    use ffb_model::enums::{Rules, SkillId};
    use ffb_model::events::GameEvent;
    use ffb_model::model::skill_def::SkillWithValue;
    use ffb_model::types::FieldCoordinate;

    fn add_player(
        team: &mut ffb_model::model::team::Team,
        id: &str,
        nr: i32,
        strength: i32,
        skills: Vec<SkillId>,
    ) {
        team.players.push(ffb_model::model::player::Player {
            id: id.into(),
            name: id.into(),
            nr,
            position_id: "pos".into(),
            player_type: ffb_model::enums::PlayerType::Regular,
            gender: ffb_model::enums::PlayerGender::Male,
            movement: 6,
            strength,
            agility: 3,
            passing: 4,
            armour: 8,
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

    fn make_game(attacker_st: i32, attacker_skills: Vec<SkillId>, defender_st: i32) -> Game {
        let mut home = test_team("home", 0);
        let mut away = test_team("away", 0);
        add_player(&mut home, "att", 1, attacker_st, attacker_skills);
        add_player(&mut away, "def", 2, defender_st, vec![]);
        let mut game = Game::new(home, away, Rules::Bb2025);
        game.home_playing = true;
        game.acting_player.player_id = Some("att".into());
        game.defender_id = Some("def".into());
        game.field_model.set_player_coordinate("att", FieldCoordinate::new(5, 5));
        game.field_model.set_player_coordinate("def", FieldCoordinate::new(6, 5));
        game
    }

    fn seed_for_d6(target: i32) -> u64 {
        for s in 0u64..10_000 {
            if GameRng::new(s).d6() == target {
                return s;
            }
        }
        panic!("no seed for d6={}", target);
    }

    #[test]
    fn no_acting_player_returns_next() {
        let mut game = make_game(2, vec![SkillId::Dauntless], 4);
        game.acting_player.player_id = None;
        let outcome = StepDauntless::new().start(&mut game, &mut GameRng::new(0));
        assert_eq!(outcome.action, StepAction::NextStep);
        assert!(outcome.events.is_empty());
    }

    #[test]
    fn no_dauntless_skill_returns_next() {
        let mut game = make_game(2, vec![], 4);
        let outcome = StepDauntless::new().start(&mut game, &mut GameRng::new(0));
        assert_eq!(outcome.action, StepAction::NextStep);
        assert!(outcome.events.is_empty());
    }

    #[test]
    fn equal_strength_skips_roll() {
        // attacker.ST == defender.ST → not in range (not strictly less than)
        let mut game = make_game(3, vec![SkillId::Dauntless], 3);
        let outcome = StepDauntless::new().start(&mut game, &mut GameRng::new(0));
        assert_eq!(outcome.action, StepAction::NextStep);
        assert!(outcome.events.is_empty());
    }

    #[test]
    fn attacker_stronger_skips_roll() {
        let mut game = make_game(4, vec![SkillId::Dauntless], 3);
        let outcome = StepDauntless::new().start(&mut game, &mut GameRng::new(0));
        assert_eq!(outcome.action, StepAction::NextStep);
        assert!(outcome.events.is_empty());
    }

    #[test]
    fn strength_gap_too_large_skips_roll() {
        // attacker.ST + 6 <= defender.ST → not in range
        // e.g. attacker=2, defender=8: 2+6=8 which is NOT > 8
        let mut game = make_game(2, vec![SkillId::Dauntless], 8);
        let outcome = StepDauntless::new().start(&mut game, &mut GameRng::new(0));
        assert_eq!(outcome.action, StepAction::NextStep);
        assert!(outcome.events.is_empty());
    }

    #[test]
    fn uses_stab_skips_roll() {
        let mut game = make_game(2, vec![SkillId::Dauntless], 4);
        let mut step = StepDauntless::new();
        step.using_stab = true;
        let outcome = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(outcome.action, StepAction::NextStep);
        assert!(outcome.events.is_empty());
    }

    #[test]
    fn uses_chainsaw_skips_roll() {
        let mut game = make_game(2, vec![SkillId::Dauntless], 4);
        let mut step = StepDauntless::new();
        step.using_chainsaw = true;
        let outcome = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(outcome.action, StepAction::NextStep);
        assert!(outcome.events.is_empty());
    }

    #[test]
    fn successful_roll_publishes_successful_dauntless() {
        // attacker=2, defender=4 → min_roll = min(6, 4-2+1) = 3 → roll ≥ 3 = success
        let seed = seed_for_d6(4); // 4 >= 3 → success
        let mut game = make_game(2, vec![SkillId::Dauntless], 4);
        let outcome = StepDauntless::new().start(&mut game, &mut GameRng::new(seed));
        assert_eq!(outcome.action, StepAction::NextStep);
        assert!(outcome.published.iter().any(|p| matches!(p, StepParameter::SuccessfulDauntless(true))));
    }

    #[test]
    fn successful_roll_emits_dauntless_roll_event() {
        let seed = seed_for_d6(5);
        let mut game = make_game(2, vec![SkillId::Dauntless], 4);
        let outcome = StepDauntless::new().start(&mut game, &mut GameRng::new(seed));
        assert!(outcome.events.iter().any(|e| matches!(e, GameEvent::DauntlessRoll { success: true, .. })));
    }

    #[test]
    fn failed_roll_returns_next_without_publishing() {
        // attacker=2, defender=4 → min_roll=3 → roll=1 → failure
        let seed = seed_for_d6(1);
        let mut game = make_game(2, vec![SkillId::Dauntless], 4);
        let outcome = StepDauntless::new().start(&mut game, &mut GameRng::new(seed));
        assert_eq!(outcome.action, StepAction::NextStep);
        assert!(!outcome.published.iter().any(|p| matches!(p, StepParameter::SuccessfulDauntless(_))));
        assert!(outcome.events.iter().any(|e| matches!(e, GameEvent::DauntlessRoll { success: false, .. })));
    }

    #[test]
    fn defender_strength_with_modifiers_used_for_range_check() {
        // attacker=2, defender base=3 → not in range without modifiers (2 < 3, 2+6=8>3, actually
        // in range already). Use a case that only becomes in-range once defender's temporary
        // strength modifier is applied: attacker=2, defender base=2 (equal, skip), +1 modifier
        // brings defender to 3 (in range: 2<3 && 2+6>3).
        let mut game = make_game(2, vec![SkillId::Dauntless], 2);
        game.team_away.player_mut("def").unwrap().add_temporary_stat_mod(
            "TEST_MOD", ffb_model::model::player::STAT_ST, 1,
        );
        let seed = seed_for_d6(6);
        let outcome = StepDauntless::new().start(&mut game, &mut GameRng::new(seed));
        // Without the fix (raw strength), defender_st stays 2, attacker==defender → not in range →
        // NextStep with no events. With the fix, defender_st is 3 → in range → roll happens.
        assert!(
            outcome.events.iter().any(|e| matches!(e, GameEvent::DauntlessRoll { .. })),
            "defender's temporary strength modifier must be applied to the in-range check"
        );
    }

    #[test]
    fn set_parameter_stores_flags() {
        let mut step = StepDauntless::new();
        assert!(step.set_parameter(&StepParameter::UsingStab(true)));
        assert!(step.set_parameter(&StepParameter::UsingChainsaw(true)));
        assert!(step.set_parameter(&StepParameter::UsingVomit(true)));
        assert!(step.set_parameter(&StepParameter::UsingBreatheFire(true)));
        assert!(step.set_parameter(&StepParameter::UsingChomp(true)));
        assert!(step.using_stab);
        assert!(step.using_chainsaw);
        assert!(step.using_vomit);
        assert!(step.using_breathe_fire);
        assert!(step.using_chomp);
    }

    /// Java StepDauntless.initFrom (:109-122) reads back what toJsonValue (:89-100) writes.
    #[test]
    fn json_round_trip_restores_the_state() {
        let mut step = StepDauntless::new();
        step.re_rolled_action = Some("DAUNTLESS".into());
        step.re_roll_source = Some("TRR".into());
        step.status = Some(DauntlessStatus::SkillChoiceYes);
        step.using_stab = true;
        step.using_vomit = true;
        step.using_chomp = true;
        let mut a = serde_json::Map::new();
        step.json_fields(Rules::Bb2025, &mut a);
        let mut back = StepDauntless::new();
        back.init_json_fields(Rules::Bb2025, &a);
        let mut b = serde_json::Map::new();
        back.json_fields(Rules::Bb2025, &mut b);
        assert_eq!(a, b);
        assert_eq!(back.status, Some(DauntlessStatus::SkillChoiceYes));
        assert!(back.using_stab && back.using_vomit && back.using_chomp && !back.using_chainsaw);
        assert_eq!(back.re_rolled_action.as_deref(), Some("DAUNTLESS"));
    }

    #[test]
    fn unknown_parameter_returns_false() {
        let mut step = StepDauntless::new();
        assert!(!step.set_parameter(&StepParameter::EndPlayerAction(true)));
    }

    #[test]
    fn failed_roll_with_trr_offers_reroll_prompt() {
        let seed = seed_for_d6(1); // 1 < 3 → failure
        let mut game = make_game(2, vec![SkillId::Dauntless], 4);
        game.turn_data_home.rerolls = 1;
        let mut step = StepDauntless::new();
        let out = step.start(&mut game, &mut GameRng::new(seed));
        assert_eq!(out.action, StepAction::Continue, "TRR available → offer re-roll");
        assert!(out.prompt.is_some());
        assert_eq!(step.re_rolled_action.as_deref(), Some("DAUNTLESS"));
    }

    #[test]
    fn successful_roll_adds_dauntless_roll_report() {
        let seed = seed_for_d6(5);
        let mut game = make_game(2, vec![SkillId::Dauntless], 4);
        StepDauntless::new().start(&mut game, &mut GameRng::new(seed));
        assert!(
            game.report_list.has_report(ffb_model::report::report_id::ReportId::DAUNTLESS_ROLL),
            "successful roll should add ReportDauntlessRoll"
        );
    }

    #[test]
    fn failed_roll_adds_dauntless_roll_report() {
        let seed = seed_for_d6(1);
        let mut game = make_game(2, vec![SkillId::Dauntless], 4);
        StepDauntless::new().start(&mut game, &mut GameRng::new(seed));
        assert!(
            game.report_list.has_report(ffb_model::report::report_id::ReportId::DAUNTLESS_ROLL),
            "failed roll should add ReportDauntlessRoll"
        );
    }

    #[test]
    fn decline_reroll_returns_next_step() {
        let mut game = make_game(2, vec![SkillId::Dauntless], 4);
        let mut step = StepDauntless::new();
        step.re_rolled_action = Some("DAUNTLESS".into());
        step.re_roll_source = Some("TRR".into());
        let out = step.handle_command(
            &Action::UseReRoll { use_reroll: false },
            &mut game,
            &mut GameRng::new(0),
        );
        // Declined → doRoll = false → NEXT_STEP (dauntless failed, block proceeds normally)
        assert_eq!(out.action, StepAction::NextStep);
    }

    // ── Indomitable chain ────────────────────────────────────────────────────

    #[test]
    fn successful_dauntless_without_indomitable_does_not_publish_double_strength() {
        let seed = seed_for_d6(5);
        let mut game = make_game(2, vec![SkillId::Dauntless], 4);
        let out = StepDauntless::new().start(&mut game, &mut GameRng::new(seed));
        assert!(!out.published.iter().any(|p| matches!(p, StepParameter::DoubleTargetStrength(_))));
    }

    #[test]
    fn successful_dauntless_with_indomitable_asks_the_coach() {
        // Java: successful roll + unused Indomitable -> DialogSkillUseParameter, WAITING.
        let seed = seed_for_d6(5);
        let mut game = make_game(2, vec![SkillId::Dauntless, SkillId::Indomitable], 4);
        let mut step = StepDauntless::new();
        let out = step.start(&mut game, &mut GameRng::new(seed));
        assert_eq!(out.action, StepAction::Continue);
        assert!(matches!(out.prompt, Some(ffb_model::prompts::AgentPrompt::SkillUse { .. })));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::SuccessfulDauntless(true))));
        assert!(!out.published.iter().any(|p| matches!(p, StepParameter::DoubleTargetStrength(_))));
        assert_eq!(step.status, Some(DauntlessStatus::WaitingForSkillUse));
    }

    #[test]
    fn indomitable_accepted_via_command_publishes_double_strength_and_reports() {
        let seed = seed_for_d6(5);
        let mut game = make_game(2, vec![SkillId::Dauntless, SkillId::Indomitable], 4);
        let mut step = StepDauntless::new();
        step.start(&mut game, &mut GameRng::new(seed));
        assert_eq!(step.status, Some(DauntlessStatus::WaitingForSkillUse), "precondition: dauntless roll must have succeeded");

        let out = step.handle_command(
            &Action::UseSkill { skill_id: SkillId::Indomitable, use_skill: true },
            &mut game,
            &mut GameRng::new(0),
        );
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::DoubleTargetStrength(true))));
        assert!(game.report_list.has_report(ffb_model::report::report_id::ReportId::INDOMITABLE));
        assert!(game.player("att").unwrap().used_skills.contains(&SkillId::Indomitable));
    }

    #[test]
    fn indomitable_declined_via_command_does_not_publish_double_strength() {
        let seed = seed_for_d6(5);
        let mut game = make_game(2, vec![SkillId::Dauntless, SkillId::Indomitable], 4);
        let mut step = StepDauntless::new();
        step.start(&mut game, &mut GameRng::new(seed));

        let out = step.handle_command(
            &Action::UseSkill { skill_id: SkillId::Indomitable, use_skill: false },
            &mut game,
            &mut GameRng::new(0),
        );
        assert!(!out.published.iter().any(|p| matches!(p, StepParameter::DoubleTargetStrength(_))));
        assert!(!game.report_list.has_report(ffb_model::report::report_id::ReportId::INDOMITABLE));
    }

    // ── Blind Rage silent re-roll ────────────────────────────────────────────

    fn seed_for_d6_pair(first: i32, second: i32) -> u64 {
        for s in 0u64..50_000 {
            let mut rng = GameRng::new(s);
            if rng.d6() == first && rng.d6() == second {
                return s;
            }
        }
        panic!("no seed for d6 pair=({}, {})", first, second);
    }

    #[test]
    fn blind_rage_silently_rerolls_on_failure() {
        // attacker=2, defender=4 → min_roll=3. First roll fails (1), second succeeds (4).
        let seed = seed_for_d6_pair(1, 4);
        let mut game = make_game(2, vec![SkillId::Dauntless, SkillId::BlindRage], 4);
        let mut step = StepDauntless::new();
        let out = step.start(&mut game, &mut GameRng::new(seed));
        assert_eq!(out.action, StepAction::NextStep, "Blind Rage reroll succeeds silently, no dialog");
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::SuccessfulDauntless(true))));
        assert!(!game.player("att").unwrap().used_skills.contains(&SkillId::BlindRage),
            "Java never marks Blind Rage used: it re-rolls every failed Dauntless");
        assert!(game.report_list.has_report(ffb_model::report::report_id::ReportId::RE_ROLL));
        assert_eq!(step.re_roll_source.as_deref(), Some("Blind Rage"));
    }

    #[test]
    fn blind_rage_not_used_twice() {
        let seed = seed_for_d6_pair(1, 1); // both rolls fail even with reroll
        let mut game = make_game(2, vec![SkillId::Dauntless, SkillId::BlindRage], 4);
        game.team_home.player_mut("att").unwrap().used_skills.insert(SkillId::BlindRage);
        let out = StepDauntless::new().start(&mut game, &mut GameRng::new(seed));
        // Blind Rage already used this game → no silent reroll → single failed roll → NEXT_STEP
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!out.published.iter().any(|p| matches!(p, StepParameter::SuccessfulDauntless(_))));
    }
}
