/// 1:1 translation of `com.fumbbl.ffb.server.step.mixed.StepBlockDodge`.
///
/// Handles the Dodge skill in the block sequence.  After a pushback the defender may
/// use Dodge to avoid falling.
///
/// Java state fields (inner `StepState`):
///   `usingDodge`       — None until the skill-use dialog has been answered
///   `askForSkill`      — None until computed; true when at least one dangerous push exists
///   `oldDefenderState` — the defender's state before the block, from `OLD_DEFENDER_STATE`
///
/// Java execution logic (executeStep):
///   1. First call: compute `ask_for_skill` by scanning pushback squares.
///   2. Hide dialog, run the StepBlockDodge hooks.
///   3. If `using_dodge`: restore `old_defender_state` on the defender.
///   4. Otherwise: set defender to `FALLING`.
///   5. Publish pushback-init parameters and advance to next step.
///
/// Java: `executeStep()` calls `getGameState().executeStepHooks(this, state)` before
/// deciding `usingDodge` — dispatched to `DodgeBehaviour`/`WatchOutBehaviour`
/// (`AbstractDodgingStepModifier`, see `skill_behaviour/mixed/abstract_dodging_behaviour.rs`).
use ffb_model::enums::{PlayerState, PS_FALLING};
use ffb_model::model::game::Game;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::types::{FieldCoordinate, FieldCoordinateBounds};
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::skill_behaviour::dispatch;
use crate::step::action::block::util_block_sequence::init_pushback;
use crate::step::framework::{Step, StepOutcome, StepId, StepParameter};
use crate::util::util_server_pushback::UtilServerPushback;

/// Upstream `CommonProperty.SETTING_DODGE_BLOCK` key and its `CommonPropertyValue`s (§U1.5
/// DODGE_BLOCK_SETTING; head CommonProperty.java:19, CommonPropertyValue.java:14-17).
pub const SETTING_DODGE_BLOCK: &str = "setting.dodgeBlock";
pub const SETTING_DODGE_BLOCK_ALWAYS: &str = "dodgeBlockAlways";
pub const SETTING_DODGE_BLOCK_WIDE_ZONE: &str = "dodgeBlockWideZone";
pub const SETTING_DODGE_BLOCK_SITUATIONAL: &str = "dodgeBlockSituational";
pub const SETTING_DODGE_BLOCK_NEVER: &str = "dodgeBlockNever";

/// Java: `StepBlockDodge.StepState` — mutable state passed through `executeStepHooks`.
/// Exported so `AbstractDodgingStepModifier` can downcast to it.
#[derive(Debug, Default)]
pub struct StepBlockDodgeHookState {
    /// Java: `state.usingDodge` — None until dialog answered or defaulted by a hook.
    pub using_dodge: Option<bool>,
    /// Java: `state.askForSkill` — true = a dodge-choice dialog would be shown.
    pub ask_for_skill: bool,
    /// Java: `state.oldDefenderState`
    pub old_defender_state: Option<PlayerState>,
}

/// Java: `StepBlockDodge` (mixed, BB2020 + BB2025).
pub struct StepBlockDodge {
    /// Java: `state.usingDodge` — None until dialog answered.
    using_dodge: Option<bool>,
    /// Java: `state.askForSkill` — None until computed; true = show dodge dialog.
    ask_for_skill: Option<bool>,
    /// Java: `state.oldDefenderState`
    old_defender_state: Option<PlayerState>,
}

impl StepBlockDodge {
    pub fn new() -> Self {
        Self {
            using_dodge: None,
            ask_for_skill: None,
            old_defender_state: None,
        }
    }

    /// Java: `findDodgeChoice()` — determines if a dodge-choice dialog is needed.
    ///
    /// True when any regular pushback square is occupied (chain-push risk),
    /// any grab-mode square is near a sideline/endzone, or would cross the midfield
    /// line on the first turn after kickoff.
    fn find_dodge_choice(game: &Game) -> bool {
        Self::is_critical_push(game,
            &[FieldCoordinateBounds::SIDELINE_LOWER, FieldCoordinateBounds::SIDELINE_UPPER],
            &[FieldCoordinateBounds::ENDZONE_HOME, FieldCoordinateBounds::ENDZONE_AWAY])
    }

    /// Upstream bb2025 `DodgeBlockChoiceService.askForDodge(game, setting)` (§U1.5
    /// DODGE_BLOCK_SETTING, n326/n337/n338; head DodgeBlockChoiceService.java:33-48): the
    /// defending coach's setting.dodgeBlock decides; a missing value counts as Situational
    /// (the base `findDodgeChoice`), an unknown one as Always.
    pub fn ask_for_dodge(game: &Game, setting: Option<&str>) -> bool {
        let mode = setting.filter(|s| !s.is_empty()).unwrap_or(SETTING_DODGE_BLOCK_SITUATIONAL);
        match mode {
            SETTING_DODGE_BLOCK_NEVER => false,
            SETTING_DODGE_BLOCK_SITUATIONAL => Self::find_dodge_choice(game),
            SETTING_DODGE_BLOCK_WIDE_ZONE => Self::is_critical_push(game,
                &[FieldCoordinateBounds::UPPER_WIDE_ZONE_HOME, FieldCoordinateBounds::UPPER_WIDE_ZONE_AWAY,
                  FieldCoordinateBounds::LOWER_WIDE_ZONE_HOME, FieldCoordinateBounds::LOWER_WIDE_ZONE_AWAY],
                &[FieldCoordinateBounds::ENDZONE_HOME_WIDE_ZONE, FieldCoordinateBounds::ENDZONE_AWAY_WIDE_ZONE]),
            _ => true,
        }
    }

    /// Java `findDodgeChoice` / head `DodgeBlockChoiceService.isCriticalPush(game, sidelineRows,
    /// endzoneBounds)` (:58-105): the base rows are the sideline rows and the end-zone columns.
    fn is_critical_push(game: &Game, sideline_rows: &[FieldCoordinateBounds], endzone_bounds: &[FieldCoordinateBounds]) -> bool {
        let attacker_id = match &game.acting_player.player_id {
            Some(id) => id.clone(),
            None => return false,
        };
        let defender_id = match &game.defender_id {
            Some(id) => id.clone(),
            None => return false,
        };
        let attacker_coord = match game.field_model.player_coordinate(&attacker_id) {
            Some(c) => c,
            None => return false,
        };
        let defender_coord = match game.field_model.player_coordinate(&defender_id) {
            Some(c) => c,
            None => return false,
        };

        let starting_square = match UtilServerPushback::find_starting_square(attacker_coord, defender_coord, game.home_playing) {
            Some(sq) => sq,
            None => return false,
        };

        let home_choice = game.home_playing;
        // Java: findPushbackSquares returns all candidate squares (including occupied ones).
        // Use the candidates function (no occupancy filtering) for dodge-choice detection.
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

        // Java: grabPushbackSquares defaults to regularPushbackSquares, overridden with GRAB
        // mode if: block action + attacker has canPushBackToAnySquare + defender lacks SideStep.
        // GRAB mode not fully ported — use regular squares as conservative fallback.
        let action_is_block = game.acting_player.player_action
            .map(|a| a.is_block_action())
            .unwrap_or(false);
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
            // Java: GRAB mode — all adjacent empty, valid pushback squares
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

        // Java wraps the sideline / attacker-half loop in `if (ArrayTool.isProvided(
        // regularPushbackSquares))`: a CROWD push (every regular square off the pitch) has an
        // empty regular list, so Grab's adjacent squares are never scanned and no Dodge dialog is
        // raised. Rust scanned them anyway — a Ninja blocked off the endzone edge by Anqi Panqi
        // (Grab) was asked about Dodge, two sampler draws Java never spends (star tier: nippon vs
        // slann bb2025 seed 1).
        if regular_squares.is_empty() {
            return chain_push;
        }
        let sideline_push = grab_squares.iter().any(|sq| {
            let c = sq.coordinate;
            sideline_rows.iter().any(|b| b.is_in_bounds(c)) || endzone_bounds.iter().any(|b| b.is_in_bounds(c))
        });

        let attacker_home = game.team_home.players.iter().any(|p| p.id == attacker_id);
        let attacker_half_push = grab_squares.iter().any(|sq| {
            let c = sq.coordinate;
            if attacker_home {
                FieldCoordinateBounds::HALF_HOME.is_in_bounds(c) && game.turn_data_home.first_turn_after_kickoff
            } else {
                FieldCoordinateBounds::HALF_AWAY.is_in_bounds(c) && game.turn_data_away.first_turn_after_kickoff
            }
        });

        chain_push || sideline_push || attacker_half_push
    }

    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java step 1: lazy-compute ask_for_skill
        if self.ask_for_skill.is_none() {
            // §U1.5 DODGE_BLOCK_SETTING (head bb2025 StepBlockDodge.java:86-90): the defending
            // coach's setting decides.
            self.ask_for_skill = Some(if game.rules == ffb_model::enums::Rules::Bb2025
                && game.server_revision.is_on(ffb_model::model::server_revision::sw::DODGE_BLOCK_SETTING)
            {
                let defender_is_home = game.defender_id.as_deref()
                    .is_some_and(|id| game.team_home.players.iter().any(|p| p.id == id));
                Self::ask_for_dodge(game, game.get_gameplay_setting(defender_is_home, SETTING_DODGE_BLOCK))
            } else {
                Self::find_dodge_choice(game)
            });
        }

        // Java `AbstractDodgingBehaviour.handleExecuteStepHook`:
        //
        //   if (defender == null || !defender.has(skill)) return false;
        //   if (requireUnusedSkill && defender.isUsed(skill)) return false;
        //   if (usingDodge == null) usingDodge = oldDefenderState.hasTacklezones();
        //   if (askForSkill && oldDefenderState.hasTacklezones()) { showDialog(...); return true; }
        //
        // The dialog branch used to be skipped here, on the reasoning that "headless mode never
        // returns stop_processing=true (no dialog channel through this path)". That was true while
        // the RANDOM contract answered a SKILL_USE for free; the heuristic SCORES the class and
        // spends two sampler draws on it, so the two RNG streams part at the first block where
        // Java asks. Measured on amazon bb2025 seed 33 activation 124: identical candidate lists
        // (1182 each), Java two draws ahead, and the window contains
        // `SKILL_USE skill=Dodge pid=...Away3` on the Java side only.
        //
        // NOTE the guards are Java's, not bb2016's: bb2020 and bb2025 share
        // `AbstractDodgingBehaviour`, which has no chain-push analysis of its own -- it asks iff
        // `askForSkill` (which IS the chain/sideline/half risk, computed by the step) AND the
        // defender had tackle zones.
        // Java: UtilServerDialog.hideDialog(getGameState()) -- before executeStepHooks.
        crate::util::util_server_dialog::UtilServerDialog::hide_dialog(game);
        if self.using_dodge.is_none() {
            // The hooks run by priority: DodgeBehaviour (1), then WatchOutBehaviour (2, which
            // needs the skill UNUSED). The first one the defender qualifies for shows the dialog;
            // its answer clears askForSkill, so at most one question is put. Rust asked for Dodge
            // only and applied Watch Out! silently (star tier on 20 seeds: renegades + Withergrasp
            // Doubledrool v nippon bb2020 seed 15 -- Java's coach declined, Rust stood firm).
            let ask_skill: Option<ffb_model::enums::SkillId> = game
                .defender_id
                .as_deref()
                .and_then(|id| game.player(id))
                .and_then(|p| {
                    use ffb_model::enums::SkillId;
                    if p.has_skill(SkillId::Dodge) {
                        Some(SkillId::Dodge)
                    } else if p.has_skill(SkillId::WatchOut) && !p.used_skills.contains(&SkillId::WatchOut) {
                        Some(SkillId::WatchOut)
                    } else {
                        None
                    }
                });
            let old_has_tz = self.old_defender_state.map(|s| s.has_tacklezones()).unwrap_or(false);
            let dodge_setting = game.rules == ffb_model::enums::Rules::Bb2025
                && game.server_revision.is_on(ffb_model::model::server_revision::sw::DODGE_BLOCK_SETTING);
            if let (Some(skill), true, true) = (ask_skill, self.ask_for_skill.unwrap_or(false), old_has_tz) {
                if let Some(defender_id) = game.defender_id.clone() {
                    // Java AbstractDodgingBehaviour: UtilServerDialog.showDialog(step.getGameState(),
                    //   new DialogSkillUseParameter(game.getDefenderId(), skill, 0), true)
                    crate::util::util_server_dialog::UtilServerDialog::show_dialog(
                        game,
                        ffb_model::dialog::dialog_parameter_factory::DialogParameter::SkillUse(
                            ffb_model::dialog::dialog_skill_use_parameter::DialogSkillUseParameter {
                                player_id: Some(defender_id.clone()),
                                skill: Some(skill),
                                minimum_roll: 0,
                                // Head bb2025 AbstractDodgingBehaviour :47-48 (DODGE_BLOCK_SETTING):
                                // the dialog names the setting and its Always value.
                                menu_property: dodge_setting.then(|| SETTING_DODGE_BLOCK.to_string()),
                                default_value_key: dodge_setting.then(|| SETTING_DODGE_BLOCK_ALWAYS.to_string()),
                                ..Default::default()
                            },
                        ),
                        true,
                    );
                    return StepOutcome::cont().with_prompt(
                        ffb_model::prompts::AgentPrompt::SkillUse {
                            player_id: defender_id,
                            skill_id: skill as u16,
                            skill_name: if skill == ffb_model::enums::SkillId::Dodge { "Dodge".into() }
                                else { format!("{:?}", skill) },
                        },
                    );
                }
            }
        }

        // Java: UtilServerDialog.hideDialog(); boolean waitForDialog = executeStepHooks(this, state);
        // Dispatches to DodgeBehaviour/WatchOutBehaviour (AbstractDodgingStepModifier), which
        // default `using_dodge` from `oldDefenderState.hasTacklezones()` and add the
        // ReportSkillUse report.
        let mut hook_state = StepBlockDodgeHookState {
            using_dodge: self.using_dodge,
            ask_for_skill: self.ask_for_skill.unwrap_or(false),
            old_defender_state: self.old_defender_state,
        };
        dispatch::execute_step_hooks(game, rng, StepId::BlockDodge, &mut hook_state);
        self.using_dodge = hook_state.using_dodge;

        // Java: if toPrimitive(usingDodge) → restore defender; else set FALLING.
        let using_dodge = self.using_dodge.unwrap_or(false);

        if let Some(defender_id) = game.defender_id.clone() {
            if using_dodge {
                if let Some(old) = self.old_defender_state {
                    game.field_model.set_player_state(&defender_id, old);
                }
            } else {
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

impl Default for StepBlockDodge {
    fn default() -> Self { Self::new() }
}

impl Step for StepBlockDodge {
    fn id(&self) -> StepId { StepId::BlockDodge }

    /// Java `toJsonValue` (:168-174): USING_DODGE, OLD_DEFENDER_STATE, ASK_FOR_SKILL (the two
    /// Booleans absent while null).
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        if let Some(v) = self.using_dodge {
            obj.insert("usingDodge".into(), v.into());
        }
        obj.insert("oldDefenderState".into(), crate::step::step_json::player_state(self.old_defender_state));
        if let Some(v) = self.ask_for_skill {
            obj.insert("askForSkill".into(), v.into());
        }
    }

    /// Java `initFrom`: USING_DODGE, OLD_DEFENDER_STATE, ASK_FOR_SKILL (bb2020) — the inverse
    /// of `json_fields`.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.using_dodge = j.opt_bool("usingDodge");
        self.old_defender_state = j.player_state("oldDefenderState");
        self.ask_for_skill = j.opt_bool("askForSkill");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: CLIENT_USE_SKILL → handleSkillCommand sets state.usingDodge
        if let Action::UseSkill { use_skill, .. } = action {
            // Dodge skill use answer
            self.using_dodge = Some(*use_skill);
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::OldDefenderState(v) => { self.old_defender_state = Some(*v); true }
            _ => false,
        }
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{test_team, StepAction};
    use ffb_model::enums::{Rules, PS_STANDING, PlayerState};
    use ffb_model::model::game::Game;
    use ffb_model::model::player::Player;
    use ffb_model::enums::{PlayerType, PlayerGender};
    use ffb_model::types::FieldCoordinate;
    use ffb_model::util::rng::GameRng;

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025)
    }

    /// Java `AbstractDodgingBehaviour` (bb2020 + bb2025) asks the coach iff `askForSkill` -- the
    /// chain/sideline/half risk the step computes -- AND the defender had tackle zones. The dialog
    /// branch was not modelled here at all, on the reasoning that "headless mode never returns
    /// stop_processing=true". True while the RANDOM contract answered a SKILL_USE for free; the
    /// heuristic spends two sampler draws on it, so a prompt Rust never emits parts the two RNG
    /// streams (amazon bb2025 seed 33, activation 124).
    /// Java: WatchOutBehaviour is the same AbstractDodgingBehaviour (priority 2, the skill must be
    /// unused). A risky push asks its owner too; a declined Watch Out! lets the player fall, a
    /// used-up one is not asked about.
    #[test]
    fn a_risky_block_asks_the_defender_about_watch_out() {
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::prompts::AgentPrompt;
        use ffb_model::enums::{SkillId, PS_FALLING};
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game();
        add_defender(&mut game, "def", PS_STANDING);
        game.team_away.player_mut("def").unwrap()
            .starting_skills.push(SkillWithValue { skill_id: SkillId::WatchOut, value: None });
        game.defender_id = Some("def".into());

        let mut step = StepBlockDodge::new();
        step.old_defender_state = Some(PlayerState::new(PS_STANDING));
        step.ask_for_skill = Some(true);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(
            matches!(out.prompt, Some(AgentPrompt::SkillUse { ref skill_name, .. }) if skill_name == "WatchOut"),
            "a risky push must ask, got {:?}", out.prompt
        );
        assert!(!game.report_list.has_report(ReportId::SKILL_USE), "nothing reported before the answer");
        let out = step.handle_command(
            &Action::UseSkill { skill_id: SkillId::WatchOut, use_skill: false }, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(game.report_list.has_report(ReportId::SKILL_USE));
        assert_eq!(game.field_model.player_state("def").unwrap().base(), PS_FALLING, "declined: the player falls");

        // Already used this game: not asked, and no report (the hook returns at once).
        let mut game = make_game();
        add_defender(&mut game, "def", PS_STANDING);
        {
            let p = game.team_away.player_mut("def").unwrap();
            p.starting_skills.push(SkillWithValue { skill_id: SkillId::WatchOut, value: None });
            p.used_skills.insert(SkillId::WatchOut);
        }
        game.defender_id = Some("def".into());
        let mut step = StepBlockDodge::new();
        step.old_defender_state = Some(PlayerState::new(PS_STANDING));
        step.ask_for_skill = Some(true);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(out.prompt.is_none());
        assert!(!game.report_list.has_report(ReportId::SKILL_USE));
    }

    #[test]
    fn a_risky_block_asks_the_defender_about_dodge() {
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::prompts::AgentPrompt;
        use ffb_model::enums::{SkillId, PS_PRONE};
        let mut game = make_game();
        add_defender(&mut game, "def", PS_STANDING);
        game.team_away.player_mut("def").unwrap()
            .starting_skills.push(SkillWithValue { skill_id: SkillId::Dodge, value: None });
        game.defender_id = Some("def".into());

        let mut step = StepBlockDodge::new();
        step.old_defender_state = Some(PlayerState::new(PS_STANDING));
        step.ask_for_skill = Some(true);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(
            matches!(out.prompt, Some(AgentPrompt::SkillUse { ref skill_name, .. }) if skill_name == "Dodge"),
            "a risky push must ask, got {:?}", out.prompt
        );

        // ...and the two guards Java applies. No risk -> no question.
        let mut step = StepBlockDodge::new();
        step.old_defender_state = Some(PlayerState::new(PS_STANDING));
        step.ask_for_skill = Some(false);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(!matches!(out.prompt, Some(AgentPrompt::SkillUse { .. })), "no risk, no question");

        // A defender who had no tackle zones is not asked either, however risky the push.
        let mut step = StepBlockDodge::new();
        step.old_defender_state = Some(PlayerState::new(PS_PRONE));
        step.ask_for_skill = Some(true);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(
            !matches!(out.prompt, Some(AgentPrompt::SkillUse { .. })),
            "no tackle zones, no question"
        );
    }

    fn add_defender(game: &mut Game, id: &str, state: u32) {
        let pos = FieldCoordinate::new(5, 5);
        game.team_away.players.push(Player {
            id: id.into(), name: id.into(), nr: 1, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.field_model.set_player_coordinate(id, pos);
        game.field_model.set_player_state(id, ffb_model::enums::PlayerState::new(state));
        game.defender_id = Some(id.into());
    }

    #[test]
    fn no_dodge_sets_defender_falling() {
        let mut step = StepBlockDodge::new();
        let mut game = make_game();
        add_defender(&mut game, "def", PS_STANDING);
        // using_dodge stays None → false → defender should fall
        let mut rng = GameRng::new(0);
        step.start(&mut game, &mut rng);
        let state = game.field_model.player_state("def").unwrap();
        assert_eq!(state.base(), PS_FALLING);
    }

    #[test]
    fn using_dodge_restores_old_state() {
        let mut step = StepBlockDodge::new();
        step.using_dodge = Some(true);
        let old_state = PlayerState::new(PS_STANDING);
        step.old_defender_state = Some(old_state);

        let mut game = make_game();
        add_defender(&mut game, "def", PS_FALLING); // currently falling
        let mut rng = GameRng::new(0);
        step.start(&mut game, &mut rng);
        let state = game.field_model.player_state("def").unwrap();
        // Should be restored to old_state (standing)
        assert_eq!(state.base(), PS_STANDING);
    }

    #[test]
    fn set_parameter_old_defender_state() {
        let mut step = StepBlockDodge::new();
        let ps = PlayerState::new(PS_STANDING);
        let accepted = step.set_parameter(&StepParameter::OldDefenderState(ps));
        assert!(accepted);
        assert_eq!(step.old_defender_state, Some(ps));
    }

    #[test]
    fn start_returns_next_step() {
        let mut step = StepBlockDodge::new();
        let mut game = make_game();
        let mut rng = GameRng::new(0);
        let out = step.start(&mut game, &mut rng);
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn find_dodge_choice_returns_false_when_no_actors() {
        let game = make_game();
        assert!(!StepBlockDodge::find_dodge_choice(&game));
    }

    #[test]
    fn find_dodge_choice_chain_push_detected() {
        let mut game = make_game();
        // Attacker at (10,7), defender at (10,8) → pushed South → candidates (9,9),(10,9),(11,9)
        game.acting_player.player_id = Some("att".into());
        game.defender_id = Some("def".into());
        game.field_model.set_player_coordinate("att", FieldCoordinate::new(10, 7));
        game.field_model.set_player_coordinate("def", FieldCoordinate::new(10, 8));
        // ALL THREE candidates must be occupied for a chain push. Java's REGULAR list keeps only
        // the FREE squares whenever any is free, so one blocker among three leaves somewhere to be
        // pushed and Java decides without asking. This used to place a single blocker.
        game.field_model.set_player_coordinate("blocker", FieldCoordinate::new(10, 9));
        game.field_model.set_player_coordinate("blocker2", FieldCoordinate::new(9, 9));
        game.field_model.set_player_coordinate("blocker3", FieldCoordinate::new(11, 9));
        assert!(StepBlockDodge::find_dodge_choice(&game));
    }

    #[test]
    fn find_dodge_choice_sideline_push_detected() {
        let mut game = make_game();
        // Attacker at (10,2), defender at (10,1) → delta_y = 2-1 = 1 > 0 → direction North
        // → candidates at y=0 (SIDELINE_UPPER)
        game.acting_player.player_id = Some("att".into());
        game.defender_id = Some("def".into());
        game.field_model.set_player_coordinate("att", FieldCoordinate::new(10, 2));
        game.field_model.set_player_coordinate("def", FieldCoordinate::new(10, 1));
        // Candidates: (9,0),(10,0),(11,0) — all on SIDELINE_UPPER → sideline_push = true
        assert!(StepBlockDodge::find_dodge_choice(&game));
    }

    #[test]
    fn execute_step_publishes_starting_pushback_square() {
        // Verify that init_pushback is wired: attacker + defender both set →
        // StartingPushbackSquare is published in the outcome.
        use ffb_model::model::player::Player;
        use ffb_model::enums::{PlayerType, PlayerGender};
        let mut game = make_game();
        game.home_playing = true;
        // Attacker (home)
        game.team_home.players.push(Player {
            id: "att".into(), name: "att".into(), nr: 1, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 5, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.acting_player.player_id = Some("att".into());
        game.field_model.set_player_coordinate("att", FieldCoordinate::new(10, 6));
        // Defender (away)
        game.team_away.players.push(Player {
            id: "def".into(), name: "def".into(), nr: 2, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 5, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.field_model.set_player_coordinate("def", FieldCoordinate::new(10, 7));
        game.field_model.set_player_state("def", PlayerState::new(PS_STANDING));
        game.defender_id = Some("def".into());

        let mut step = StepBlockDodge::new();
        let mut rng = GameRng::new(0);
        let out = step.start(&mut game, &mut rng);
        assert!(
            out.published.iter().any(|p| matches!(p, StepParameter::StartingPushbackSquare(Some(_)))),
            "init_pushback should publish StartingPushbackSquare when attacker and defender are placed"
        );
    }

    #[test]
    fn find_dodge_choice_no_risk_mid_field() {
        let mut game = make_game();
        // Attacker at (12,7), defender at (13,7) → pushed East → candidates open, no sideline
        game.acting_player.player_id = Some("att".into());
        game.defender_id = Some("def".into());
        game.field_model.set_player_coordinate("att", FieldCoordinate::new(12, 7));
        game.field_model.set_player_coordinate("def", FieldCoordinate::new(13, 7));
        // No players on push squares, not near sideline, not first turn after kickoff
        assert!(!StepBlockDodge::find_dodge_choice(&game));
    }

    /// Java guards the sideline/attacker-half scan on `ArrayTool.isProvided(regularPushbackSquares)`:
    /// a crowd push off the endzone edge has no regular squares, so even a Grab attacker (whose
    /// adjacent squares touch the endzone) does not trigger the Dodge question.
    #[test]
    fn find_dodge_choice_crowd_push_never_asks_even_with_grab() {
        use ffb_model::model::player::Player;
        use ffb_model::enums::{PlayerType, PlayerGender, PlayerAction, SkillId};
        use ffb_model::model::skill_def::SkillWithValue;
        let mut game = make_game();
        game.acting_player.player_id = Some("att".into());
        game.acting_player.player_action = Some(PlayerAction::Block);
        game.defender_id = Some("def".into());
        game.field_model.set_player_coordinate("att", FieldCoordinate::new(24, 5));
        game.field_model.set_player_coordinate("def", FieldCoordinate::new(25, 5));
        game.team_home.players.push(Player {
            id: "att".into(), name: "att".into(), nr: 1, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 5, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![SkillWithValue { skill_id: SkillId::Grab, value: None }],
            ..Default::default()
        });
        game.team_away.players.push(Player {
            id: "def".into(), name: "def".into(), nr: 2, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 5, strength: 3, agility: 3, passing: 4, armour: 9,
            ..Default::default()
        });
        assert!(!StepBlockDodge::find_dodge_choice(&game));
    }

    #[test]
    fn find_dodge_choice_grab_mode_near_sideline_detected() {
        use ffb_model::model::player::Player;
        use ffb_model::enums::{PlayerType, PlayerGender, PlayerAction, SkillId};
        use ffb_model::model::skill_def::SkillWithValue;
        // Attacker has Grab (canPushBackToAnySquare), defender lacks SideStep.
        // Place defender near the upper sideline (y=1) so GRAB squares include sideline.
        let mut game = make_game();
        game.acting_player.player_id = Some("att".into());
        game.acting_player.player_action = Some(PlayerAction::Block);
        game.defender_id = Some("def".into());
        game.field_model.set_player_coordinate("att", FieldCoordinate::new(12, 2));
        game.field_model.set_player_coordinate("def", FieldCoordinate::new(12, 1));
        // Add attacker with Grab skill to team_home
        game.team_home.players.push(Player {
            id: "att".into(), name: "att".into(), nr: 1, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 5, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![SkillWithValue { skill_id: SkillId::Grab, value: None }],
            extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        // Defender with no SideStep
        game.team_away.players.push(Player {
            id: "def".into(), name: "def".into(), nr: 2, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 5, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![],
            extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        // With GRAB mode, all adjacent empty squares are considered.
        // Defender at y=1, GRAB squares include y=0 (sideline) → sideline push detected.
        assert!(StepBlockDodge::find_dodge_choice(&game));
    }

    // ── AbstractDodgingStepModifier wiring (real registry dispatch) ──────────

    fn add_defender_with_skills(game: &mut Game, id: &str, state: u32, skills: Vec<ffb_model::enums::SkillId>) {
        use ffb_model::model::skill_def::SkillWithValue;
        game.team_away.players.push(Player {
            id: id.into(), name: id.into(), nr: 1, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: skills.into_iter().map(|s| SkillWithValue { skill_id: s, value: None }).collect(),
            extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.field_model.set_player_coordinate(id, FieldCoordinate::new(5, 5));
        game.field_model.set_player_state(id, PlayerState::new(state));
        game.defender_id = Some(id.into());
    }

    #[test]
    fn dodge_skill_with_tacklezones_auto_uses_dodge_and_restores_old_state() {
        let mut step = StepBlockDodge::new();
        let old_state = PlayerState::new(PS_STANDING);
        step.old_defender_state = Some(old_state);

        let mut game = make_game();
        add_defender_with_skills(&mut game, "def", ffb_model::enums::PS_STANDING, vec![ffb_model::enums::SkillId::Dodge]);

        step.start(&mut game, &mut GameRng::new(0));
        let state = game.field_model.player_state("def").unwrap();
        assert_eq!(state.base(), PS_STANDING, "Dodge with tacklezones should auto-use dodge and restore old state");
    }

    #[test]
    fn dodge_skill_without_tacklezones_falls() {
        let mut step = StepBlockDodge::new();
        step.old_defender_state = Some(PlayerState::new(ffb_model::enums::PS_PRONE));

        let mut game = make_game();
        add_defender_with_skills(&mut game, "def", PS_STANDING, vec![ffb_model::enums::SkillId::Dodge]);

        step.start(&mut game, &mut GameRng::new(0));
        let state = game.field_model.player_state("def").unwrap();
        assert_eq!(state.base(), PS_FALLING, "Dodge with no tacklezones on old state should fall");
    }

    #[test]
    fn dodge_skill_adds_skill_use_report() {
        let mut step = StepBlockDodge::new();
        step.old_defender_state = Some(PlayerState::new(PS_STANDING));

        let mut game = make_game();
        add_defender_with_skills(&mut game, "def", PS_STANDING, vec![ffb_model::enums::SkillId::Dodge]);

        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.report_list.has_report(ffb_model::report::report_id::ReportId::SKILL_USE));
    }

    #[test]
    fn no_dodge_skill_falls_with_no_report() {
        let mut step = StepBlockDodge::new();
        step.old_defender_state = Some(PlayerState::new(PS_STANDING));

        let mut game = make_game();
        add_defender_with_skills(&mut game, "def", PS_STANDING, vec![]);

        step.start(&mut game, &mut GameRng::new(0));
        let state = game.field_model.player_state("def").unwrap();
        assert_eq!(state.base(), PS_FALLING, "No Dodge skill → defender falls (usingDodge stays null → false)");
        assert!(!game.report_list.has_report(ffb_model::report::report_id::ReportId::SKILL_USE));
    }

    #[test]
    fn explicit_use_skill_command_overrides_hook_default() {
        // Defender has Dodge and tacklezones (default would be true), but explicitly declines
        // via a prior CLIENT_USE_SKILL command — the hook must not override an already-set answer.
        let mut step = StepBlockDodge::new();
        step.old_defender_state = Some(PlayerState::new(PS_STANDING));

        let mut game = make_game();
        add_defender_with_skills(&mut game, "def", PS_STANDING, vec![ffb_model::enums::SkillId::Dodge]);

        step.handle_command(
            &Action::UseSkill { skill_id: ffb_mechanics::skills::SkillId::Dodge, use_skill: false },
            &mut game,
            &mut GameRng::new(0),
        );
        let state = game.field_model.player_state("def").unwrap();
        assert_eq!(state.base(), PS_FALLING, "explicit decline must not be overridden by the hook's default");
    }

    /// Places a home attacker next to an away defender with Dodge, the attacker acting a Block.
    fn dodge_setup(game: &mut Game, att: FieldCoordinate, def: FieldCoordinate) {
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::enums::SkillId;
        game.team_home.players.push(Player { id: "att".into(), name: "att".into(), ..Default::default() });
        game.field_model.set_player_coordinate("att", att);
        game.field_model.set_player_state("att", PlayerState::new(PS_STANDING));
        game.acting_player.set_player("att".into(), ffb_model::enums::PlayerAction::Block);
        game.home_playing = true;
        add_defender(game, "def", PS_STANDING);
        game.field_model.set_player_coordinate("def", def);
        game.team_away.player_mut("def").unwrap().starting_skills.push(SkillWithValue::new(SkillId::Dodge));
    }

    /// Upstream DodgeBlockChoiceService.askForDodge (§U1.5 DODGE_BLOCK_SETTING, n326 / n337 / n338;
    /// head DodgeBlockChoiceService.java:33-105; upstream DodgeBlockSettingTest): Never never asks,
    /// Always always does, a missing setting is Situational (the sideline row / end-zone column),
    /// Wide Zone uses the wide-zone rows and the four end-zone-near columns.
    #[test]
    fn ask_for_dodge_follows_the_setting() {
        let cases = [
            // (attacker, defender, missing/situational, wide zone)
            ((10, 7), (11, 7), false, false),  // open field
            ((10, 4), (11, 4), false, true),   // a push into the upper wide zone
            ((10, 1), (11, 1), true, true),    // a push onto the sideline row
            ((20, 7), (21, 7), false, true),   // a push into the four columns before the end zone
            ((23, 7), (24, 7), true, true),    // a push into the end zone
        ];
        for (att, def, situational, wide) in cases {
            let mut game = make_game();
            dodge_setup(&mut game, FieldCoordinate::new(att.0, att.1), FieldCoordinate::new(def.0, def.1));
            assert_eq!(StepBlockDodge::ask_for_dodge(&game, None), situational, "{def:?} missing");
            assert_eq!(StepBlockDodge::ask_for_dodge(&game, Some(SETTING_DODGE_BLOCK_SITUATIONAL)), situational, "{def:?}");
            assert_eq!(StepBlockDodge::ask_for_dodge(&game, Some(SETTING_DODGE_BLOCK_WIDE_ZONE)), wide, "{def:?} wide");
            assert!(StepBlockDodge::ask_for_dodge(&game, Some(SETTING_DODGE_BLOCK_ALWAYS)));
            assert!(!StepBlockDodge::ask_for_dodge(&game, Some(SETTING_DODGE_BLOCK_NEVER)));
        }
    }

    /// Head bb2025 StepBlockDodge.java:86-90 (§U1.5 DODGE_BLOCK_SETTING): the defending side's
    /// stored setting decides; base asks on the push risk alone.
    #[test]
    fn the_defending_coach_setting_decides_the_dodge_question_from_the_switch_on() {
        use ffb_model::prompts::AgentPrompt;
        use ffb_model::model::server_revision::ServerRevision;
        for (rev, setting, asked) in [
            ("base", Some(SETTING_DODGE_BLOCK_ALWAYS), false),
            ("a43be1b60", Some(SETTING_DODGE_BLOCK_ALWAYS), true),
            ("a43be1b60", None, false),
            ("a43be1b60", Some(SETTING_DODGE_BLOCK_NEVER), false),
        ] {
            let mut game = make_game();
            game.server_revision = ServerRevision::at(rev).unwrap();
            dodge_setup(&mut game, FieldCoordinate::new(10, 7), FieldCoordinate::new(11, 7));
            game.set_gameplay_setting(false, SETTING_DODGE_BLOCK, setting);
            let mut step = StepBlockDodge::new();
            step.old_defender_state = Some(PlayerState::new(PS_STANDING));
            let out = step.start(&mut game, &mut GameRng::new(0));
            assert_eq!(matches!(out.prompt, Some(AgentPrompt::SkillUse { .. })), asked, "{rev} {setting:?}");
        }
    }
}
