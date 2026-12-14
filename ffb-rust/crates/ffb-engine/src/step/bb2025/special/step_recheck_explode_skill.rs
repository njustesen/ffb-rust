//! 1:1 translation of upstream `com.fumbbl.ffb.server.step.bb2025.special.StepRecheckExplodeSkill`
//! (christerk/ffb `b7649000c` "Ask for kaboom after bomb bounced", 2026-04-02; unchanged at the
//! 0909, 1121 and head oracle points). §U1.5 switch `BOMB_RECHECK_EXPLODE_SKILL`: only the bb2025
//! `Bomb` sequence pushes it, and only from that switch on. The 3.2.0 Java has no such class.
//!
//! After the bomb bounced onto a player (bb2025 `StepInitBomb` publishes `SKIP = false` when the
//! thrower still holds an unused `canForceBombExplosion` skill), the thrower is asked again
//! whether to explode the bomb (Kaboom!) instead of letting that player catch it.
use ffb_model::model::game::Game;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::model::skill_use::SkillUse;
use ffb_model::option::game_option_id::GameOptionId;
use ffb_model::report::report_skill_use::ReportSkillUse;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};

/// Java: `StepRecheckExplodeSkill extends AbstractStep` (`@RulesCollection(BB2025)`).
pub struct StepRecheckExplodeSkill {
    /// Java: `catcherId`.
    pub catcher_id: Option<String>,
    /// Java: `explodeSkillUsed` (Boolean, null = not asked yet).
    pub explode_skill_used: Option<bool>,
    /// Java: `skip = true`.
    pub skip: bool,
}

impl StepRecheckExplodeSkill {
    pub fn new() -> Self {
        Self { catcher_id: None, explode_skill_used: None, skip: true }
    }
}

impl Default for StepRecheckExplodeSkill {
    fn default() -> Self { Self::new() }
}

impl Step for StepRecheckExplodeSkill {
    fn id(&self) -> StepId { StepId::RecheckExplodeSkill }

    /// Java `toJsonValue`: CATCHER_ID, SKILL_USED, SKIP.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        obj.insert("catcherId".into(), self.catcher_id.as_deref().into());
        if let Some(v) = self.explode_skill_used {
            obj.insert("skillUsed".into(), v.into());
        }
        obj.insert("skip".into(), self.skip.into());
    }

    /// Java `initFrom`.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.catcher_id = j.opt_str("catcherId");
        self.explode_skill_used = j.opt_bool("skillUsed");
        self.skip = j.bool("skip");
    }

    /// Java `start()`: `super.start(); executeStep();`
    fn start(&mut self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game)
    }

    /// Java `handleCommand`: CLIENT_USE_SKILL for a `canForceBombExplosion` skill sets
    /// `explodeSkillUsed`, reports the skill use (also a decline), marks the skill used when it
    /// is used, and executes the step; any other command is unhandled.
    fn handle_command(&mut self, action: &Action, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        if let Action::UseSkill { skill_id, use_skill } = action {
            if skill_id.properties().contains(&NamedProperties::CAN_FORCE_BOMB_EXPLOSION) {
                self.explode_skill_used = Some(*use_skill);
                let pid = game.acting_player.player_id.clone();
                game.report_list.add(ReportSkillUse::new(
                    pid.clone(), *skill_id, *use_skill, SkillUse::FORCE_BOMB_EXPLOSION));
                if *use_skill {
                    if let Some(pid) = pid {
                        // Java: getGame().getActingPlayer().markSkillUsed(skill)
                        crate::step::util_server_steps::mark_skill_used(game, &pid, *skill_id);
                    }
                }
                return self.execute_step(game);
            }
        }
        StepOutcome::cont()
    }

    /// Java `setParameter`: SKIP (`value != null && value`), CATCHER_ID.
    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::Skip(v) => { self.skip = *v; true }
            StepParameter::CatcherId(v) => { self.catcher_id = v.clone(); true }
            _ => false,
        }
    }
}

impl StepRecheckExplodeSkill {
    /// Java `executeStep()`.
    fn execute_step(&mut self, game: &mut Game) -> StepOutcome {
        // Java: game.getTurnData().setBombUsed(true)
        game.turn_data_mut().bomb_used = true;

        // Java: UtilGameOption.isOptionEnabled(game, BOMB_BOUNCES_ON_EMPTY_SQUARES) -- the
        // option's factory default (true) when unset, as StepInitBomb reads it.
        let bounce_enabled = game.options
            .get_option_with_default(GameOptionId::BOMB_BOUNCES_ON_EMPTY_SQUARES)
            .get_value_as_string() == "true";
        if !self.skip && bounce_enabled && self.catcher_id.is_some() {
            // Java: Skill explodeSkill = UtilCards.getUnusedSkillWithProperty(actingPlayer, canForceBombExplosion)
            let pid = game.acting_player.player_id.clone().unwrap_or_default();
            let explode_skill = game.player(&pid).and_then(|p|
                ffb_model::util::util_cards::UtilCards::get_unused_skill_with_property(p, NamedProperties::CAN_FORCE_BOMB_EXPLOSION));
            if let Some(sid) = explode_skill {
                if self.explode_skill_used.is_none() {
                    // Java: showDialog(new DialogSkillUseParameter(actingPlayer.getPlayerId(), explodeSkill, 0), false); return;
                    crate::util::util_server_dialog::UtilServerDialog::show_dialog(
                        game,
                        ffb_model::dialog::dialog_parameter_factory::DialogParameter::SkillUse(
                            ffb_model::dialog::dialog_skill_use_parameter::DialogSkillUseParameter {
                                player_id: game.acting_player.player_id.clone(),
                                skill: Some(sid),
                                minimum_roll: 0,
                                ..Default::default()
                            },
                        ),
                        false,
                    );
                    return StepOutcome::cont().with_prompt(ffb_model::prompts::AgentPrompt::SkillUse {
                        player_id: pid,
                        skill_id: sid as u16,
                        skill_name: format!("{:?}", sid),
                    });
                }
            } else if self.explode_skill_used.is_none() {
                self.explode_skill_used = Some(false);
            }
            if self.explode_skill_used == Some(true) {
                self.catcher_id = None;
            }
        }
        // Java leaveStep(): publishParameter(CATCHER_ID, catcherId); NEXT_STEP
        StepOutcome::next().publish(StepParameter::CatcherId(self.catcher_id.clone()))
    }
}

#[cfg(test)]
mod tests {
    //! From upstream `StepRecheckExplodeSkill.java` (b7649000c), method by method.
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::StepAction;
    use ffb_model::enums::{Rules, SkillId, PlayerAction};
    use ffb_model::model::player::Player;
    use ffb_model::model::SkillWithValue;

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025)
    }

    fn with_kaboom_thrower(game: &mut Game) {
        game.team_home.players.push(Player {
            id: "b1".into(), name: "b1".into(), nr: 1, position_id: "pos".into(),
            starting_skills: vec![SkillWithValue::new(SkillId::Kaboom)],
            ..Default::default()
        });
        game.acting_player.set_player("b1".into(), PlayerAction::ThrowBomb);
    }

    /// executeStep :101: `skip` defaults to true, the recheck is bypassed.
    #[test]
    fn skip_by_default_passes_the_catcher_through() {
        let mut game = make_game();
        with_kaboom_thrower(&mut game);
        let mut step = StepRecheckExplodeSkill::new();
        step.catcher_id = Some("p1".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::CatcherId(Some(id)) if id == "p1")));
        assert!(game.turn_data().bomb_used);
    }

    /// executeStep :101-108: not skipped, option on (default), a catcher and an unused Kaboom!
    /// -> DialogSkillUse, wait.
    #[test]
    fn not_skipped_with_kaboom_asks_the_thrower() {
        let mut game = make_game();
        with_kaboom_thrower(&mut game);
        let mut step = StepRecheckExplodeSkill::new();
        step.set_parameter(&StepParameter::Skip(false));
        step.catcher_id = Some("p1".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
        assert!(out.prompt.is_some());
    }

    /// executeStep :109-114 / handleCommand: the thrower uses Kaboom! -> catcher cleared.
    #[test]
    fn using_kaboom_clears_the_catcher_and_marks_the_skill() {
        let mut game = make_game();
        with_kaboom_thrower(&mut game);
        let mut step = StepRecheckExplodeSkill::new();
        step.skip = false;
        step.catcher_id = Some("p1".into());
        let out = step.handle_command(&Action::UseSkill { skill_id: SkillId::Kaboom, use_skill: true },
            &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::CatcherId(None))));
        assert!(game.player("b1").unwrap().used_skills.contains(&SkillId::Kaboom));
    }

    /// executeStep :109-111: no explode skill -> explodeSkillUsed = false, catcher kept.
    #[test]
    fn without_an_explode_skill_the_catcher_is_kept() {
        let mut game = make_game();
        let mut step = StepRecheckExplodeSkill::new();
        step.skip = false;
        step.catcher_id = Some("p1".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(step.explode_skill_used, Some(false));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::CatcherId(Some(_)))));
    }

    /// handleCommand :75: only a canForceBombExplosion skill is handled.
    #[test]
    fn an_unrelated_skill_command_is_unhandled() {
        let mut game = make_game();
        let mut step = StepRecheckExplodeSkill::new();
        let out = step.handle_command(&Action::UseSkill { skill_id: SkillId::Block, use_skill: true },
            &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
        assert!(step.explode_skill_used.is_none());
    }

    /// toJsonValue / initFrom: catcherId, skillUsed, skip.
    #[test]
    fn json_round_trip() {
        let mut step = StepRecheckExplodeSkill::new();
        step.catcher_id = Some("c".into());
        step.explode_skill_used = Some(true);
        step.skip = false;
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2025, &mut obj);
        let mut back = StepRecheckExplodeSkill::new();
        back.init_json_fields(Rules::Bb2025, &obj);
        assert_eq!(back.catcher_id.as_deref(), Some("c"));
        assert_eq!(back.explode_skill_used, Some(true));
        assert!(!back.skip);
    }
}
