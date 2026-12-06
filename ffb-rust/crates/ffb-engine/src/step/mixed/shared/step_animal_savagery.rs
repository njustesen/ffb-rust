/// 1:1 translation of `com.fumbbl.ffb.server.step.mixed.shared.StepAnimalSavagery`
/// and its hooks `com.fumbbl.ffb.server.skillbehaviour.bb2020.AnimalSavageryBehaviour` /
/// `com.fumbbl.ffb.server.skillbehaviour.bb2025.AnimalSavageryBehaviour`.
///
/// Handles the Animal Savagery skill (BB2020+/Mixed) — a player with this skill may
/// lash out at opponents instead of being controlled.  The step drives:
///   1. Init: records `goto_label_on_failure`, `catcher_id` (from TARGET_COORDINATE),
///      and `block_defender_id`.
///   2. On `CLIENT_PLAYER_CHOICE(ANIMAL_SAVAGERY)` → set `player_id` and execute.
///   3. On `CLIENT_USE_SKILL(canLashOutAgainstOpponents)` → set `attack_opponent` flag.
///   4. Entire execution delegated to `executeStepHooks` — inlined here directly
///      (single-modifier-per-step; follows the Dauntless/UnchannelledFury "direct-in-step"
///      precedent rather than the generic dispatch registry).
///
/// Java: `com.fumbbl.ffb.server.step.mixed.shared.StepAnimalSavagery`
///        extends `AbstractStepWithReRoll`.
///
/// BB2020 vs BB2025 differ only in: the injury `Mode` used for the lash-out (Do-Not-Use vs
/// Use-Modifiers-Against-Team-Mates for BB2020, Use-Armour-Modifiers-Only for BB2025), how the
/// "end turn" branch is realised (BB2020 mutates state inline; BB2025 defers via
/// `SteadyFootingContext`'s deferred-command list), the BB2025-only
/// `ANIMAL_SAVAGERY_LASH_OUT_ENDS_ACTIVATION` game option branch, and
/// `ThrowTeamMate`'s turn-resource flag (`pass_used` for BB2020, `ttm_used` for BB2025) inside
/// `fallback_action`. There is no BB2016 variant (confirmed: only bb2020/ and bb2025/ packages
/// exist under `server/skillbehaviour/`).
use ffb_model::enums::{ApothecaryMode, PlayerAction, Rules, SkillId, PS_PRONE, PS_STANDING};
use ffb_model::events::GameEvent;
use ffb_model::model::game::Game;
use ffb_model::model::skill_use::SkillUse;
use ffb_model::prompts::AgentPrompt;
use ffb_model::report::report_skill_use::ReportSkillUse;
use ffb_model::types::FieldCoordinate;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::injury::InjuryResult;
use crate::step::framework::{Step, StepOutcome, StepId, StepParameter};

/// Internal state — mirrors Java inner class `StepAnimalSavagery.StepState`.
#[derive(Debug, Default)]
pub struct AnimalSavageryState {
    /// Java: `goToLabelOnFailure` (mandatory init param)
    pub goto_label_on_failure: String,
    /// Java: `playerId` — player selected via ANIMAL_SAVAGERY dialog
    pub player_id: Option<String>,
    /// Java: `thrownPlayerId`
    pub thrown_player_id: Option<String>,
    /// Java: `playerIds` — set of active players (populated by hooks)
    pub player_ids: std::collections::HashSet<String>,
    /// Java: `endTurn`
    pub end_turn: bool,
    /// Java: `catcherId` — resolved from TARGET_COORDINATE init param
    pub catcher_id: Option<String>,
    /// Java: `attackOpponent` — true when the skill use dialog approved lashing out
    pub attack_opponent: Option<bool>,
    /// Java: `blockDefenderId`
    pub block_defender_id: Option<String>,
}

/// Java: `StepAnimalSavagery` (mixed/shared, BB2020 + BB2025).
pub struct StepAnimalSavagery {
    pub state: AnimalSavageryState,
    // AbstractStepWithReRoll stubs
    pub re_rolled_action: Option<String>,
    pub re_roll_source: Option<String>,
    /// Pending coordinate from TARGET_COORDINATE init param; resolved to catcher_id in start().
    pending_target_coordinate: Option<FieldCoordinate>,
}

/// What the hooks see: the step's state and re-roll fields, and the outcome they decide.
pub struct StepAnimalSavageryHookState {
    pub state: AnimalSavageryState,
    pub re_rolled_action: Option<String>,
    pub re_roll_source: Option<String>,
    pub outcome: Option<StepOutcome>,
}

impl StepAnimalSavagery {
    /// Java: `getGameState().executeStepHooks(this, state)`.
    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let mut hs = StepAnimalSavageryHookState {
            state: std::mem::take(&mut self.state),
            re_rolled_action: self.re_rolled_action.take(),
            re_roll_source: self.re_roll_source.take(),
            outcome: None,
        };
        crate::skill_behaviour::dispatch::execute_step_hooks(game, rng, StepId::AnimalSavagery, &mut hs);
        self.state = hs.state;
        self.re_rolled_action = hs.re_rolled_action;
        self.re_roll_source = hs.re_roll_source;
        hs.outcome.unwrap_or_else(StepOutcome::next)
    }

    /// Test access to the behaviour's lashOut with this step's state.
    #[cfg(test)]
    fn lash_out(&mut self, game: &mut Game, rng: &mut GameRng, target_id: String) -> StepOutcome {
        let mut hs = StepAnimalSavageryHookState {
            state: std::mem::take(&mut self.state),
            re_rolled_action: self.re_rolled_action.take(),
            re_roll_source: self.re_roll_source.take(),
            outcome: None,
        };
        let out = hs.lash_out(game, rng, target_id, game.rules == Rules::Bb2025);
        self.state = hs.state;
        self.re_rolled_action = hs.re_rolled_action;
        self.re_roll_source = hs.re_roll_source;
        out
    }

    pub fn new(goto_label_on_failure: impl Into<String>) -> Self {
        Self {
            state: AnimalSavageryState {
                goto_label_on_failure: goto_label_on_failure.into(),
                ..Default::default()
            },
            re_rolled_action: None,
            re_roll_source: None,
            pending_target_coordinate: None,
        }
    }

}

impl Default for StepAnimalSavagery {
    fn default() -> Self { Self::new("") }
}

impl Step for StepAnimalSavagery {
    fn id(&self) -> StepId { StepId::AnimalSavagery }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: init() resolves TARGET_COORDINATE → catcherId via FieldModel.getPlayer(coord)
        if let Some(coord) = self.pending_target_coordinate.take() {
            self.state.catcher_id = game.field_model.player_at(coord).cloned();
        }
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java CLIENT_PLAYER_CHOICE (ANIMAL_SAVAGERY) → state.playerId = chosen; EXECUTE_STEP
        // Java CLIENT_USE_SKILL (canLashOutAgainstOpponents) → state.attackOpponent = used; mark skill; EXECUTE_STEP
        match action {
            Action::PlayerChoice { player_id, mode, .. } if mode == "ANIMAL_SAVAGERY" => {
                self.state.player_id = player_id.clone();
                self.execute_step(game, rng)
            }
            Action::UseSkill { skill_id, use_skill } if *skill_id == SkillId::PrimalSavagery => {
                self.state.attack_opponent = Some(*use_skill);
                if *use_skill {
                    // Java: game.getPlayerById(commandUseSkill.getPlayerId()).markUsed(skill, game)
                    // — the COMMAND's player, i.e. the dialog's player: the acting (savage)
                    // player. Rust read `state.player_id`, the lash-out TARGET, which is still
                    // unset here, so the skill was never marked and the report had no player
                    // (star tier: Glotl Stop, lizardman vs dark_elf bb2025 seed 2).
                    let actor = game.acting_player.player_id.clone();
                    if let Some(ref pid) = actor {
                        let is_home = game.team_home.player(pid).is_some();
                        if is_home { game.team_home.player_mut(pid).map(|p| p.used_skills.insert(SkillId::PrimalSavagery)); }
                        else { game.team_away.player_mut(pid).map(|p| p.used_skills.insert(SkillId::PrimalSavagery)); }
                    }
                    // Java: addReport(new ReportSkillUse(commandPlayerId, skill, true, LASH_OUT_AGAINST_OPPONENT))
                    let player_id_opt = actor;
                    game.report_list.add(ReportSkillUse::new(
                        player_id_opt.clone(),
                        SkillId::PrimalSavagery,
                        true,
                        SkillUse::LASH_OUT_AGAINST_OPPONENT,
                    ));
                    // Its SkillUse event is bridged from this report (FINISH_BACKLOG R2.2b).
                    return self.execute_step(game, rng);
                }
                self.execute_step(game, rng)
            }
            Action::UseReRoll { use_reroll: false } => {
                self.re_roll_source = None;
                self.execute_step(game, rng)
            }
            // Java: EVERY answer routes back to EXECUTE_STEP — the ACCEPTED re-roll included.
            // The `_ => StepOutcome::next()` wildcard swallowed `UseReRoll {{ true }}`: the step
            // never re-executed, so no team re-roll was spent, no Loner check ran, no fresh
            // Animal Savagery die was rolled, and the FAILED roll was silently forgotten — the
            // rat ogre walked on where Java lashed out at a teammate and THEN walked
            // (chaos_pact bb2020 seed 18 i=9: Java Loner 5 → fresh 3 → FAIL → block chain;
            // Rust spent those two positions as GFI rushes).
            _ => self.execute_step(game, rng),
        }
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::GotoLabelOnFailure(v) => {
                self.state.goto_label_on_failure = v.clone();
                true
            }
            StepParameter::TargetCoordinate(coord) => {
                // Java: Player catcher = game.getFieldModel().getPlayer(coord); state.catcherId = catcher.getId()
                // set_parameter has no game reference; store and resolve in start().
                self.pending_target_coordinate = Some(*coord);
                true
            }
            StepParameter::BlockDefenderId(v) => {
                self.state.block_defender_id = Some(v.clone());
                false // Java: super.setParameter() → not consumed
            }
            StepParameter::ThrownPlayerId(v) => {
                self.state.thrown_player_id = v.clone();
                false
            }
            StepParameter::EndTurn(v) => {
                self.state.end_turn = *v;
                false
            }
            _ => false,
        }
    }

    /// Java `toJsonValue` (:164-175): AbstractStepWithReRoll's keys, then GOTO_LABEL_ON_FAILURE,
    /// PLAYER_ID, PLAYER_IDS (null until a hook fills the set; sorted here, Java's HashSet order
    /// is not reproduced), THROWN_PLAYER_ID, END_TURN, CATCHER_ID, ATTACK_OPPONENT (a Boolean:
    /// absent while null), BLOCK_DEFENDER_ID.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        crate::step::abstract_step_with_re_roll::re_roll_json(obj, self.re_rolled_action.as_deref(),
            self.re_roll_source.as_deref(), None);
        let s = &self.state;
        obj.insert("gotoLabelOnFailure".into(), step_json::label(&s.goto_label_on_failure));
        obj.insert("playerId".into(), s.player_id.as_deref().into());
        let mut ids: Vec<String> = s.player_ids.iter().cloned().collect();
        ids.sort();
        // Java `state.playerIds` is a HashSet (`Collectors.toSet()`): written in its iteration order.
        let ids = ffb_model::util::java_hash_map::java_hash_map_order(ids, |s| s.as_str());
        obj.insert("playerIds".into(), step_json::strings(if ids.is_empty() { None } else { Some(&ids) }));
        obj.insert("thrownPlayerId".into(), s.thrown_player_id.as_deref().into());
        obj.insert("endTurn".into(), s.end_turn.into());
        obj.insert("catcherId".into(), s.catcher_id.as_deref().into());
        if let Some(attack) = s.attack_opponent {
            obj.insert("attackOpponent".into(), attack.into());
        }
        obj.insert("blockDefenderId".into(), s.block_defender_id.as_deref().into());
    }

    /// Java `initFrom`: AbstractStepWithReRoll's keys, GOTO_LABEL_ON_FAILURE, PLAYER_ID,
    /// PLAYER_IDS, THROWN_PLAYER_ID, END_TURN, CATCHER_ID, ATTACK_OPPONENT (bb2020),
    /// BLOCK_DEFENDER_ID — the inverse of `json_fields`.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        let (action, source, _single) = j.re_roll();
        self.re_rolled_action = action;
        self.re_roll_source = source;
        let s = &mut self.state;
        s.goto_label_on_failure = j.label("gotoLabelOnFailure");
        s.player_id = j.opt_str("playerId");
        s.player_ids = j.strings("playerIds").unwrap_or_default().into_iter().collect();
        s.thrown_player_id = j.opt_str("thrownPlayerId");
        s.end_turn = j.bool("endTurn");
        s.catcher_id = j.opt_str("catcherId");
        s.attack_opponent = j.opt_bool("attackOpponent");
        s.block_defender_id = j.opt_str("blockDefenderId");
    }
}

#[cfg(test)]
mod tests {
    use crate::skill_behaviour::bb2025::animal_savagery_behaviour::{
        adjacent_targets, cancel_player_action_bb2020, fallback_action, good_conditions_for_savagery, mark_skill_used,
    };
    /// Java: the accepted re-roll answer routes to EXECUTE_STEP — the re-entry spends the
    /// re-roll and rolls a FRESH Animal Savagery die (chaos_pact bb2020 seed 18 i=9).
    #[test]
    fn accepted_reroll_re_executes_and_rolls_fresh() {
        let mut game = ffb_model::model::game::Game::new(
            crate::step::framework::test_team("home", 0),
            crate::step::framework::test_team("away", 0),
            ffb_model::enums::Rules::Bb2020,
        );
        use ffb_model::model::skill_def::SkillWithValue;
        game.team_home.players.push(ffb_model::model::player::Player {
            id: "p1".into(), name: "p1".into(), nr: 1, position_id: "p".into(),
            movement: 6, strength: 5, agility: 3, passing: 3, armour: 9,
            starting_skills: vec![SkillWithValue { skill_id: SkillId::AnimalSavagery, value: None }],
            ..Default::default()
        });
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.player_action = Some(ffb_model::enums::PlayerAction::Move);
        game.acting_player.used_skills.insert(SkillId::AnimalSavagery); // first roll happened
        game.turn_data_mut().rerolls = 2;
        let mut step = StepAnimalSavagery::new(String::new());
        step.re_rolled_action = Some("ANIMAL_SAVAGERY".into());
        step.re_roll_source = Some("TRR".into());
        let mut rng = ffb_model::util::rng::GameRng::new(0);
        let before = rng.call_count;
        let _ = step.handle_command(&crate::action::Action::UseReRoll { use_reroll: true }, &mut game, &mut rng);
        assert!(rng.call_count > before, "the accepted re-roll must re-execute and roll fresh");
        assert!(game.turn_data_mut().rerolls < 2, "the team re-roll is spent");
    }

    use super::*;
    use crate::step::framework::{StepAction, test_team};
    use ffb_model::enums::{PlayerGender, PlayerType, Rules};
    use ffb_model::model::player::Player;
    use ffb_model::model::skill_def::SkillWithValue;

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025)
    }

    fn add_player(game: &mut Game, home: bool, id: &str, skills: Vec<SkillId>) {
        let player = Player {
            id: id.into(),
            name: id.into(),
            nr: 1,
            position_id: "pos".into(),
            player_type: PlayerType::Regular,
            gender: PlayerGender::Male,
            movement: 6,
            strength: 3,
            agility: 3,
            passing: 4,
            armour: 8,
            starting_skills: skills.into_iter().map(|s| SkillWithValue { skill_id: s, value: None }).collect(),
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
        };
        if home {
            game.team_home.players.push(player);
        } else {
            game.team_away.players.push(player);
        }
    }

    fn seed_for_d6(target: i32) -> u64 {
        for s in 0u64..10_000 {
            if GameRng::new(s).d6() == target {
                return s;
            }
        }
        panic!("no seed for d6={}", target);
    }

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
    fn goto_label_set_from_parameter() {
        let mut step = StepAnimalSavagery::default();
        step.set_parameter(&StepParameter::GotoLabelOnFailure("skip".into()));
        assert_eq!(step.state.goto_label_on_failure, "skip");
    }

    #[test]
    fn block_defender_id_stored() {
        let mut step = StepAnimalSavagery::default();
        step.set_parameter(&StepParameter::BlockDefenderId("def1".into()));
        assert_eq!(step.state.block_defender_id.as_deref(), Some("def1"));
    }

    #[test]
    fn thrown_player_id_stored() {
        let mut step = StepAnimalSavagery::default();
        step.set_parameter(&StepParameter::ThrownPlayerId(Some("thrown1".into())));
        assert_eq!(step.state.thrown_player_id.as_deref(), Some("thrown1"));
    }

    #[test]
    fn end_turn_stored() {
        let mut step = StepAnimalSavagery::default();
        step.set_parameter(&StepParameter::EndTurn(true));
        assert!(step.state.end_turn);
    }

    #[test]
    fn player_choice_animal_savagery_sets_player_id() {
        let mut step = StepAnimalSavagery::new("fail");
        let mut game = make_game();
        let mut rng = GameRng::new(0);
        step.handle_command(
            &Action::PlayerChoice {
                player_id: Some("p1".into()),
                player_ids: vec![],
                mode: "ANIMAL_SAVAGERY".into(),
            },
            &mut game,
            &mut rng,
        );
        assert_eq!(step.state.player_id.as_deref(), Some("p1"));
    }

    #[test]
    fn target_coordinate_resolves_to_catcher_id_in_start() {
        let mut step = StepAnimalSavagery::new("fail");
        let mut game = make_game();
        let mut rng = GameRng::new(0);

        let player = Player { id: "catcher1".into(), ..Default::default() };
        game.team_home.players.push(player);
        let coord = FieldCoordinate::new(5, 5);
        game.field_model.set_player_coordinate("catcher1", coord);

        assert!(step.set_parameter(&StepParameter::TargetCoordinate(coord)));
        assert!(step.state.catcher_id.is_none());

        step.start(&mut game, &mut rng);
        assert_eq!(step.state.catcher_id.as_deref(), Some("catcher1"));
    }

    #[test]
    fn use_skill_lash_out_sets_attack_opponent() {
        let mut step = StepAnimalSavagery::new("fail");
        let mut game = make_game();
        let mut rng = GameRng::new(0);
        step.handle_command(
            &Action::UseSkill { skill_id: SkillId::PrimalSavagery, use_skill: true },
            &mut game,
            &mut rng,
        );
        assert_eq!(step.state.attack_opponent, Some(true));
    }

    #[test]
    fn use_skill_lash_out_adds_skill_use_report() {
        use ffb_model::report::report_id::ReportId;
        let mut step = StepAnimalSavagery::new("fail");
        step.state.player_id = Some("p1".into());
        let mut game = make_game();
        let mut rng = GameRng::new(0);
        step.handle_command(
            &Action::UseSkill { skill_id: SkillId::PrimalSavagery, use_skill: true },
            &mut game,
            &mut rng,
        );
        assert!(game.report_list.has_report(ReportId::SKILL_USE),
            "should add a SKILL_USE report when lashing out");
    }

    #[test]
    fn use_skill_not_used_does_not_add_report() {
        use ffb_model::report::report_id::ReportId;
        let mut step = StepAnimalSavagery::new("fail");
        step.state.player_id = Some("p1".into());
        let mut game = make_game();
        let mut rng = GameRng::new(0);
        step.handle_command(
            &Action::UseSkill { skill_id: SkillId::PrimalSavagery, use_skill: false },
            &mut game,
            &mut rng,
        );
        assert!(!game.report_list.has_report(ReportId::SKILL_USE),
            "should not add a report when skill is not used");
    }

    // ── Negatrait gate ───────────────────────────────────────────────────────

    #[test]
    fn negatrait_gate_skips_when_turn_mode_disallows() {
        use ffb_model::enums::TurnMode;
        let mut game = make_game();
        game.set_turn_mode(TurnMode::KickoffReturn);
        game.acting_player.player_id = Some("p1".into());
        add_player(&mut game, true, "p1", vec![SkillId::AnimalSavagery]);
        let out = StepAnimalSavagery::new("fail").start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn no_acting_player_returns_next() {
        let mut game = make_game();
        game.acting_player.player_id = None;
        let out = StepAnimalSavagery::new("fail").start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn no_skill_and_no_attack_opponent_returns_next() {
        let mut game = make_game();
        game.acting_player.player_id = Some("p1".into());
        add_player(&mut game, true, "p1", vec![]);
        let out = StepAnimalSavagery::new("fail").start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    // ── Roll pass/fail ───────────────────────────────────────────────────────

    #[test]
    fn successful_roll_returns_next_with_event() {
        let seed = seed_for_d6(6); // good conditions min=2, 6 succeeds
        let mut game = make_game();
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.player_action = Some(PlayerAction::Blitz);
        add_player(&mut game, true, "p1", vec![SkillId::AnimalSavagery]);
        let out = StepAnimalSavagery::new("fail").start(&mut game, &mut GameRng::new(seed));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.events.iter().any(|e| matches!(e, GameEvent::AnimalSavagery { success: true, .. })));
        assert!(game.report_list.has_report(ffb_model::report::report_id::ReportId::CONFUSION_ROLL));
    }

    #[test]
    fn failed_roll_no_reroll_no_lash_skill_goes_to_failure_label() {
        let seed = seed_for_d6(1); // bad conditions min=4, roll=1 fails
        let mut game = make_game();
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.player_action = Some(PlayerAction::Move);
        add_player(&mut game, true, "p1", vec![SkillId::AnimalSavagery]);
        game.field_model.set_player_coordinate("p1", FieldCoordinate::new(5, 5));
        let out = StepAnimalSavagery::new("FAIL_LABEL").start(&mut game, &mut GameRng::new(seed));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert!(game.report_list.has_report(ffb_model::report::report_id::ReportId::ANIMAL_SAVAGERY));
    }

    #[test]
    fn skill_already_used_skips_roll_and_returns_next() {
        let mut game = make_game();
        game.acting_player.player_id = Some("p1".into());
        add_player(&mut game, true, "p1", vec![SkillId::AnimalSavagery]);
        game.team_home.players[0].used_skills.insert(SkillId::AnimalSavagery);
        let out = StepAnimalSavagery::new("fail").start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep, "already-used skill this drive: no repeat check");
    }

    // ── Re-roll paths ────────────────────────────────────────────────────────

    #[test]
    fn failed_roll_with_trr_offers_reroll_prompt() {
        let seed = seed_for_d6(1);
        let mut game = make_game();
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.player_action = Some(PlayerAction::Move);
        add_player(&mut game, true, "p1", vec![SkillId::AnimalSavagery]);
        game.turn_data_home.rerolls = 1;
        let mut step = StepAnimalSavagery::new("fail");
        let out = step.start(&mut game, &mut GameRng::new(seed));
        assert_eq!(out.action, StepAction::Continue);
        assert!(out.prompt.is_some());
        assert_eq!(step.re_rolled_action.as_deref(), Some("ANIMAL_SAVAGERY"));
    }

    #[test]
    fn decline_reroll_then_goes_to_failure() {
        let mut game = make_game();
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.player_action = Some(PlayerAction::Move);
        add_player(&mut game, true, "p1", vec![SkillId::AnimalSavagery]);
        game.field_model.set_player_coordinate("p1", FieldCoordinate::new(5, 5));
        let mut step = StepAnimalSavagery::new("FAIL");
        step.re_rolled_action = Some("ANIMAL_SAVAGERY".into());
        step.re_roll_source = Some("TRR".into());
        let out = step.handle_command(&Action::UseReRoll { use_reroll: false }, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
    }

    #[test]
    fn reroll_success_after_decline_of_previous_offer() {
        // Second roll (post-reroll) succeeds.
        let seed = seed_for_d6(6);
        let mut game = make_game();
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.player_action = Some(PlayerAction::Blitz);
        add_player(&mut game, true, "p1", vec![SkillId::AnimalSavagery]);
        game.turn_data_home.rerolls = 1;
        let mut step = StepAnimalSavagery::new("fail");
        step.re_rolled_action = Some("ANIMAL_SAVAGERY".into());
        step.re_roll_source = Some("TRR".into());
        let out = step.start(&mut game, &mut GameRng::new(seed));
        assert_eq!(out.action, StepAction::NextStep);
        // The bank (set to 1 above) is what a team re-roll spends. `reroll_used` is latched only
        // in bb2016 -- Java sets it in `bb2016/RollMechanic` alone -- and this step runs shared.
        assert_eq!(game.turn_data_home.rerolls, 0);
    }

    // ── Single-target auto lash-out ──────────────────────────────────────────

    #[test]
    fn single_adjacent_opponent_auto_lashes_out() {
        // Java: without an unused `canLashOutAgainstOpponents` skill (e.g. PrimalSavagery),
        // `state.attackOpponent` defaults to `false` and the lash-out target pool is the
        // acting player's OWN team (`team = game.getActingTeam()`), not the opponent's.
        let seed = seed_for_d6(1); // fail roll, no reroll available
        let mut game = make_game();
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.player_action = Some(PlayerAction::Move);
        add_player(&mut game, true, "p1", vec![SkillId::AnimalSavagery]);
        add_player(&mut game, true, "mate1", vec![]);
        game.field_model.set_player_coordinate("p1", FieldCoordinate::new(5, 5));
        game.field_model.set_player_coordinate("mate1", FieldCoordinate::new(6, 5));
        game.field_model.set_player_state("mate1", ffb_model::enums::PlayerState::new(PS_STANDING));
        let out = StepAnimalSavagery::new("fail").start(&mut game, &mut GameRng::new(seed));
        assert_eq!(out.action, StepAction::NextStep, "single target -> auto lash-out -> NEXT_STEP");
        assert_eq!(game.defender_id.as_deref(), Some("mate1"));
        assert!(game.report_list.has_report(ffb_model::report::report_id::ReportId::ANIMAL_SAVAGERY));
    }

    // ── Multi-target dialog ──────────────────────────────────────────────────

    #[test]
    fn multiple_adjacent_opponents_prompts_player_choice() {
        let seed = seed_for_d6(1);
        let mut game = make_game();
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.player_action = Some(PlayerAction::Move);
        add_player(&mut game, true, "p1", vec![SkillId::AnimalSavagery]);
        add_player(&mut game, true, "mate1", vec![]);
        add_player(&mut game, true, "mate2", vec![]);
        game.field_model.set_player_coordinate("p1", FieldCoordinate::new(5, 5));
        game.field_model.set_player_coordinate("mate1", FieldCoordinate::new(6, 5));
        game.field_model.set_player_coordinate("mate2", FieldCoordinate::new(4, 5));
        game.field_model.set_player_state("mate1", ffb_model::enums::PlayerState::new(PS_STANDING));
        game.field_model.set_player_state("mate2", ffb_model::enums::PlayerState::new(PS_STANDING));
        let out = StepAnimalSavagery::new("fail").start(&mut game, &mut GameRng::new(seed));
        assert_eq!(out.action, StepAction::Continue);
        match out.prompt {
            Some(AgentPrompt::PlayerChoice { eligible_players, .. }) => {
                assert_eq!(eligible_players.len(), 2);
            }
            _ => panic!("expected PlayerChoice prompt"),
        }
    }

    #[test]
    fn player_choice_response_lashes_out_at_chosen_target() {
        let mut game = make_game();
        game.acting_player.player_id = Some("p1".into());
        add_player(&mut game, true, "p1", vec![SkillId::AnimalSavagery]);
        add_player(&mut game, false, "opp1", vec![]);
        game.field_model.set_player_coordinate("p1", FieldCoordinate::new(5, 5));
        game.field_model.set_player_coordinate("opp1", FieldCoordinate::new(6, 5));
        let mut step = StepAnimalSavagery::new("fail");
        let out = step.handle_command(
            &Action::PlayerChoice { player_id: Some("opp1".into()), player_ids: vec![], mode: "ANIMAL_SAVAGERY".into() },
            &mut game,
            &mut GameRng::new(0),
        );
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(game.defender_id.as_deref(), Some("opp1"));
    }

    // ── Empty targets: cancel + goto label ───────────────────────────────────

    #[test]
    fn no_adjacent_targets_cancels_action_bb2020() {
        let seed = seed_for_d6(1);
        let mut game = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2020);
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.player_action = Some(PlayerAction::Move);
        add_player(&mut game, true, "p1", vec![SkillId::AnimalSavagery]);
        game.field_model.set_player_coordinate("p1", FieldCoordinate::new(5, 5));
        game.field_model.set_player_state("p1", ffb_model::enums::PlayerState::new(PS_STANDING));
        let out = StepAnimalSavagery::new("FAIL_LABEL").start(&mut game, &mut GameRng::new(seed));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert!(game.turn_data_home.blitz_used == false); // Move action: no turn flag expected
        let state = game.field_model.player_state("p1").unwrap();
        assert!(state.is_confused());
    }

    #[test]
    fn no_adjacent_targets_cancels_action_bb2025() {
        let seed = seed_for_d6(1);
        let mut game = make_game(); // BB2025
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.player_action = Some(PlayerAction::Move);
        add_player(&mut game, true, "p1", vec![SkillId::AnimalSavagery]);
        game.field_model.set_player_coordinate("p1", FieldCoordinate::new(5, 5));
        game.field_model.set_player_state("p1", ffb_model::enums::PlayerState::new(PS_STANDING));
        let out = StepAnimalSavagery::new("FAIL_LABEL").start(&mut game, &mut GameRng::new(seed));
        assert_eq!(out.action, StepAction::GotoLabel);
        let state = game.field_model.player_state("p1").unwrap();
        assert!(state.is_confused());
    }

    // ── Injury application ───────────────────────────────────────────────────

    #[test]
    fn lash_out_publishes_drop_player_context_bb2020() {
        let mut game = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2020);
        game.acting_player.player_id = Some("p1".into());
        add_player(&mut game, true, "p1", vec![SkillId::AnimalSavagery]);
        add_player(&mut game, false, "opp1", vec![]);
        game.field_model.set_player_coordinate("p1", FieldCoordinate::new(5, 5));
        game.field_model.set_player_coordinate("opp1", FieldCoordinate::new(6, 5));
        let mut step = StepAnimalSavagery::new("fail");
        let out = step.handle_command(
            &Action::PlayerChoice { player_id: Some("opp1".into()), player_ids: vec![], mode: "ANIMAL_SAVAGERY".into() },
            &mut game,
            &mut GameRng::new(1),
        );
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::DropPlayerContext(_))));
    }

    #[test]
    fn lash_out_publishes_steady_footing_context_bb2025() {
        let mut game = make_game();
        game.acting_player.player_id = Some("p1".into());
        add_player(&mut game, true, "p1", vec![SkillId::AnimalSavagery]);
        add_player(&mut game, false, "opp1", vec![]);
        game.field_model.set_player_coordinate("p1", FieldCoordinate::new(5, 5));
        game.field_model.set_player_coordinate("opp1", FieldCoordinate::new(6, 5));
        let mut step = StepAnimalSavagery::new("fail");
        let out = step.handle_command(
            &Action::PlayerChoice { player_id: Some("opp1".into()), player_ids: vec![], mode: "ANIMAL_SAVAGERY".into() },
            &mut game,
            &mut GameRng::new(1),
        );
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::SteadyFootingContext(_))));
    }

    #[test]
    fn lash_out_sets_defender_and_reports() {
        let mut game = make_game();
        game.acting_player.player_id = Some("p1".into());
        add_player(&mut game, true, "p1", vec![SkillId::AnimalSavagery]);
        add_player(&mut game, false, "opp1", vec![]);
        game.field_model.set_player_coordinate("p1", FieldCoordinate::new(5, 5));
        game.field_model.set_player_coordinate("opp1", FieldCoordinate::new(6, 5));
        let mut step = StepAnimalSavagery::new("fail");
        step.lash_out(&mut game, &mut GameRng::new(1), "opp1".into());
        assert_eq!(game.defender_id.as_deref(), Some("opp1"));
        assert!(game.report_list.has_report(ffb_model::report::report_id::ReportId::ANIMAL_SAVAGERY));
    }

    #[test]
    fn lash_out_publishes_old_defender_as_gaze_victim() {
        let mut game = make_game();
        game.acting_player.player_id = Some("p1".into());
        game.defender_id = Some("old_def".into());
        add_player(&mut game, true, "p1", vec![SkillId::AnimalSavagery]);
        add_player(&mut game, false, "opp1", vec![]);
        game.field_model.set_player_coordinate("p1", FieldCoordinate::new(5, 5));
        game.field_model.set_player_coordinate("opp1", FieldCoordinate::new(6, 5));
        let mut step = StepAnimalSavagery::new("fail");
        let out = step.lash_out(&mut game, &mut GameRng::new(1), "opp1".into());
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::GazeVictimId(Some(id)) if id == "old_def")));
    }

    // ── Fallback action ──────────────────────────────────────────────────────

    #[test]
    fn fallback_action_blitz_removes_target_selections() {
        let mut game = make_game();
        add_player(&mut game, false, "def1", vec![]);
        game.defender_id = Some("def1".into());
        game.field_model.set_player_state("def1", ffb_model::enums::PlayerState::new(PS_STANDING).add_selected_blitz_target());
        let ir = InjuryResult::new(ApothecaryMode::AnimalSavagery);
        let (action, params) = fallback_action(&mut game, Some(PlayerAction::Blitz), &ir, None, false, true);
        assert!(action.is_none());
        assert!(params.is_empty());
        assert!(!game.field_model.player_state("def1").unwrap().is_selected_blitz_target());
    }

    #[test]
    fn fallback_action_block_same_defender_keeps_action() {
        let mut game = make_game();
        game.defender_id = Some("def1".into());
        let ir = InjuryResult::new(ApothecaryMode::AnimalSavagery);
        let (action, _) = fallback_action(&mut game, Some(PlayerAction::Block), &ir, Some("def1"), false, true);
        assert_eq!(action, Some(PlayerAction::Block));
    }

    #[test]
    fn fallback_action_block_different_defender_clears_action() {
        let mut game = make_game();
        game.defender_id = Some("def1".into());
        let ir = InjuryResult::new(ApothecaryMode::AnimalSavagery);
        let (action, _) = fallback_action(&mut game, Some(PlayerAction::Block), &ir, Some("other"), false, true);
        assert!(action.is_none());
    }

    #[test]
    fn fallback_action_multiple_block_publishes_player_id_to_remove() {
        let mut game = make_game();
        add_player(&mut game, false, "def1", vec![]);
        game.defender_id = Some("def1".into());
        game.field_model.set_player_state("def1", ffb_model::enums::PlayerState::new(PS_STANDING));
        let ir = InjuryResult::new(ApothecaryMode::AnimalSavagery);
        let (action, params) = fallback_action(&mut game, Some(PlayerAction::MultipleBlock), &ir, None, false, true);
        assert!(action.is_none());
        assert!(params.iter().any(|p| matches!(p, StepParameter::PlayerIdToRemove(id) if id == "def1")));
    }

    #[test]
    fn fallback_action_throw_team_mate_sets_ttm_used_bb2025_and_pass_used_bb2020() {
        let mut game_2025 = make_game();
        game_2025.defender_id = Some("def1".into());
        let mut ir = InjuryResult::new(ApothecaryMode::AnimalSavagery);
        ir.injury_context_mut().injury = Some(ffb_model::enums::PlayerState::new(ffb_model::enums::PS_KNOCKED_OUT));
        fallback_action(&mut game_2025, Some(PlayerAction::ThrowTeamMate), &ir, None, true, true);
        assert!(game_2025.turn_data_home.ttm_used);
        assert!(!game_2025.turn_data_home.pass_used);

        let mut game_2020 = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2020);
        game_2020.defender_id = Some("def1".into());
        fallback_action(&mut game_2020, Some(PlayerAction::ThrowTeamMate), &ir, None, true, false);
        assert!(game_2020.turn_data_home.pass_used);
        assert!(!game_2020.turn_data_home.ttm_used);
    }

    // ── cancel_player_action_bb2020 ──────────────────────────────────────────

    #[test]
    fn cancel_player_action_bb2020_sets_blitz_used() {
        let mut game = make_game();
        game.acting_player.player_action = Some(PlayerAction::Blitz);
        add_player(&mut game, true, "p1", vec![]);
        game.field_model.set_player_state("p1", ffb_model::enums::PlayerState::new(PS_STANDING));
        cancel_player_action_bb2020(&mut game, "p1", false);
        assert!(game.turn_data_home.blitz_used);
    }

    #[test]
    fn cancel_player_action_bb2020_lashed_out_skips_state_change() {
        let mut game = make_game();
        game.acting_player.player_action = Some(PlayerAction::Move);
        add_player(&mut game, true, "p1", vec![]);
        game.field_model.set_player_state("p1", ffb_model::enums::PlayerState::new(PS_STANDING));
        cancel_player_action_bb2020(&mut game, "p1", true);
        let state = game.field_model.player_state("p1").unwrap();
        assert!(!state.is_confused(), "lashed_out=true should skip the player-state change");
    }

    #[test]
    fn cancel_player_action_bb2020_not_lashed_out_confuses_standing_player() {
        let mut game = make_game();
        game.acting_player.player_action = Some(PlayerAction::Move);
        game.acting_player.standing_up = false;
        add_player(&mut game, true, "p1", vec![]);
        game.field_model.set_player_state("p1", ffb_model::enums::PlayerState::new(PS_STANDING));
        cancel_player_action_bb2020(&mut game, "p1", false);
        let state = game.field_model.player_state("p1").unwrap();
        assert!(state.is_confused());
        assert_eq!(state.base(), PS_STANDING);
    }

    #[test]
    fn cancel_player_action_bb2020_standing_up_goes_prone() {
        let mut game = make_game();
        game.acting_player.player_action = Some(PlayerAction::Move);
        game.acting_player.standing_up = true;
        add_player(&mut game, true, "p1", vec![]);
        game.field_model.set_player_state("p1", ffb_model::enums::PlayerState::new(PS_STANDING));
        cancel_player_action_bb2020(&mut game, "p1", false);
        let state = game.field_model.player_state("p1").unwrap();
        assert_eq!(state.base(), PS_PRONE);
    }

    #[test]
    fn cancel_player_action_bb2020_foul_with_allows_additional_does_not_set_flag() {
        // NamedProperties::ALLOWS_ADDITIONAL_FOUL — no roster skill grants it, so this exercises
        // the "false" arm; a true arm would require a skill with that property in test data.
        let mut game = make_game();
        game.acting_player.player_action = Some(PlayerAction::Foul);
        add_player(&mut game, true, "p1", vec![]);
        game.field_model.set_player_state("p1", ffb_model::enums::PlayerState::new(PS_STANDING));
        cancel_player_action_bb2020(&mut game, "p1", false);
        assert!(game.turn_data_home.foul_used);
    }

    #[test]
    fn cancel_player_action_bb2020_clears_pass_coordinate() {
        let mut game = make_game();
        game.pass_coordinate = Some(FieldCoordinate::new(1, 1));
        add_player(&mut game, true, "p1", vec![]);
        cancel_player_action_bb2020(&mut game, "p1", false);
        assert!(game.pass_coordinate.is_none());
    }

    // ── adjacent_targets ──────────────────────────────────────────────────────

    /// Java's `game.getDefender()` is null during a pass or hand-over (the receiver rides in the
    /// command), so its `adjacentTargets` defender branch contributes nothing. Rust's activation
    /// bridge parks the receiver in `game.defender_id`, which previously let a confused thrower
    /// lash out at its own receiver: chaos_dwarf vs chaos_pact seed 16 step 82.
    /// ...and the DECLARED forms are the ones that actually reach this code. A negatrait rolled at
    /// the start of an activation sees `HAND_OVER_MOVE`/`PASS_MOVE`; the bare `HandOver`/`Pass` are
    /// what the action becomes only once the give is attempted, which a failed negatrait prevents.
    /// Covering just the two bare variants therefore left the live path unguarded --
    /// renegades_37733 bb2025 seed 23 i=63, where a HAND_OVER_MOVE Rat Ogre lashed out at its own
    /// prone receiver and rolled 2 dice Java never rolled.
    #[test]
    fn adjacent_targets_ignores_the_bridged_receiver_on_a_hand_over() {
        for action in [
            PlayerAction::HandOver,
            PlayerAction::HandOverMove,
            PlayerAction::Pass,
            PlayerAction::PassMove,
        ] {
            let mut game = make_game();
            game.acting_player.player_action = Some(action);
            add_player(&mut game, true, "receiver", vec![]);
            game.defender_id = Some("receiver".into());
            game.field_model.set_player_coordinate("receiver", FieldCoordinate::new(6, 5));
            // PRONE: not blockable, so the defender branch is the only way it could be added.
            game.field_model.set_player_state("receiver", ffb_model::enums::PlayerState::new(PS_PRONE));
            let targets = adjacent_targets(&game, &game.team_home, FieldCoordinate::new(5, 5));
            assert!(!targets.contains("receiver"),
                "{action:?} must not offer its receiver as an Animal Savagery lash-out target");
        }
    }

    /// ...but a BLOCK's defender is a real defender in Java too, and must still be offered.
    #[test]
    fn adjacent_targets_still_includes_a_block_defender() {
        let mut game = make_game();
        game.acting_player.player_action = Some(PlayerAction::Block);
        add_player(&mut game, true, "teammate", vec![]);
        game.defender_id = Some("teammate".into());
        game.field_model.set_player_coordinate("teammate", FieldCoordinate::new(6, 5));
        game.field_model.set_player_state("teammate", ffb_model::enums::PlayerState::new(PS_PRONE));
        let targets = adjacent_targets(&game, &game.team_home, FieldCoordinate::new(5, 5));
        assert!(targets.contains("teammate"));
    }

    #[test]
    fn adjacent_targets_includes_defender_on_team_when_adjacent() {
        let mut game = make_game();
        add_player(&mut game, true, "teammate", vec![]);
        game.defender_id = Some("teammate".into());
        game.field_model.set_player_coordinate("teammate", FieldCoordinate::new(6, 5));
        game.field_model.set_player_state("teammate", ffb_model::enums::PlayerState::new(PS_STANDING));
        let coord = FieldCoordinate::new(5, 5);
        let targets = adjacent_targets(&game, &game.team_home, coord);
        assert!(targets.contains("teammate"));
    }

    #[test]
    fn adjacent_targets_excludes_defender_not_adjacent() {
        let mut game = make_game();
        add_player(&mut game, true, "teammate", vec![]);
        game.defender_id = Some("teammate".into());
        game.field_model.set_player_coordinate("teammate", FieldCoordinate::new(20, 20));
        let coord = FieldCoordinate::new(5, 5);
        let targets = adjacent_targets(&game, &game.team_home, coord);
        assert!(!targets.contains("teammate"));
    }

    // ── good_conditions_for_savagery ─────────────────────────────────────────

    /// Java's `actingPlayer.markSkillUsed(skill)` adds to the ACTING PLAYER's used-skill set, which
    /// feeds `ActingPlayer.hasActed()` (`!fUsedSkills.isEmpty()`). That is what makes a FAILED
    /// negatrait count as "acted", so the end-of-activation `changeActingPlayer` writes
    /// STANDING+inactive instead of taking the `isStandingUp() || wasProne()` branch back to PRONE.
    /// Rust marked only the Player, leaving `acting_player.used_skills` empty — a prone Rat Ogre
    /// whose Unchannelled Fury failed before its stand-up ended PRONE in Rust, STANDING in Java
    /// (skaven seed 30 i=29).
    #[test]
    fn marking_a_trait_used_also_marks_the_acting_player_so_it_counts_as_having_acted() {
        let mut game = make_game();
        add_player(&mut game, true, "p1", vec![SkillId::AnimalSavagery]);
        game.acting_player.set_player("p1".into(), ffb_model::enums::PlayerAction::Move);
        assert!(!game.acting_player.acted(), "nothing has happened yet");

        mark_skill_used(&mut game, "p1", SkillId::AnimalSavagery);

        assert!(game.acting_player.used_skills.contains(&SkillId::AnimalSavagery),
            "Java marks the skill on the ACTING player, not only on the Player");
        assert!(game.acting_player.acted(),
            "a used negatrait makes hasActed() true, which decides STANDING vs PRONE at activation end");
        assert!(!game.team_home.player("p1").unwrap().used_skills.contains(&SkillId::AnimalSavagery),
            "a Regular skill is not tracked outside the activation: Player.usedSkills stays empty");
    }

    /// The acting-player mark is scoped to the acting player: marking a DIFFERENT player's skill
    /// (a lash-out victim, say) must not make the acting player look like it has acted.
    #[test]
    fn marking_another_players_trait_does_not_touch_the_acting_player() {
        let mut game = make_game();
        add_player(&mut game, true, "p1", vec![SkillId::AnimalSavagery]);
        add_player(&mut game, false, "p2", vec![SkillId::AnimalSavagery]);
        game.acting_player.set_player("p1".into(), ffb_model::enums::PlayerAction::Move);

        mark_skill_used(&mut game, "p2", SkillId::AnimalSavagery);

        assert!(game.acting_player.used_skills.is_empty());
        assert!(!game.acting_player.acted());
    }

    #[test]
    fn good_conditions_true_for_blitz_and_block() {
        assert!(good_conditions_for_savagery(Some(PlayerAction::Blitz)));
        assert!(good_conditions_for_savagery(Some(PlayerAction::BlitzMove)));
        assert!(good_conditions_for_savagery(Some(PlayerAction::Block)));
        assert!(good_conditions_for_savagery(Some(PlayerAction::MultipleBlock)));
        assert!(good_conditions_for_savagery(Some(PlayerAction::StandUpBlitz)));
    }

    #[test]
    fn good_conditions_false_for_move_and_none() {
        assert!(!good_conditions_for_savagery(Some(PlayerAction::Move)));
        assert!(!good_conditions_for_savagery(None));
    }
}
