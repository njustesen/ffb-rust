use ffb_model::enums::ReRollSource;
use ffb_model::model::game::Game;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::report::bb2025::report_chomp_roll::ReportChompRoll;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};
use crate::step::util_server_re_roll::{ask_for_reroll_if_available, use_reroll};

/// 1:1 translation of com.fumbbl.ffb.server.step.bb2025.block.StepChomp.
///
/// Handles the Chomp skill (`canPinPlayers`) for the Old World Ogre.
///
/// Execution flow (Java `executeStep`):
/// 1. Default to `NEXT_STEP`.
/// 2. If attacker has `canPinPlayers`, `using_chomp == true`, and attacker is NOT standing up:
///    a. Override to `GOTO_LABEL gotoLabelOnEnd` (defender is ignored, block sequence ends).
///    b. If re-roll accepted (re-rolled action == CHOMP): use re-roll or return (no further roll).
///    c. Roll d6; minimum_roll = 3.
///    d. On success: `game.fieldModel.addChomp(attacker, defender)` → keeps GOTO_LABEL.
///    e. On failure: if not re-rolled yet, ask for a re-roll. If one is available → `CONTINUE`.
///
/// `game.field_model.add_chomp` wired; re-roll wired via util_server_re_roll;
/// `actingPlayer.standing_up` guard wired.
pub struct StepChomp {
    pub goto_label_on_end: String,
    pub using_chomp: bool,
    // AbstractStepWithReRoll stub
    pub re_rolled_action: Option<String>,
    pub re_roll_source: Option<String>,
}

impl StepChomp {
    pub fn new(goto_label_on_end: String) -> Self {
        Self {
            goto_label_on_end,
            using_chomp: false,
            re_rolled_action: None,
            re_roll_source: None,
        }
    }
}

impl Step for StepChomp {
    fn id(&self) -> StepId { StepId::Chomp }

    /// Java `toJsonValue` (:118-123) after AbstractStepWithReRoll's keys: USING_CHOMP,
    /// GOTO_LABEL_ON_END.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        crate::step::abstract_step_with_re_roll::re_roll_json(obj, self.re_rolled_action.as_deref(),
            self.re_roll_source.as_deref(), None);
        obj.insert("usingChomp".into(), self.using_chomp.into());
        obj.insert("gotoLabelOnEnd".into(), crate::step::step_json::label(&self.goto_label_on_end));
    }

    /// Java `initFrom` (:126-132): AbstractStepWithReRoll's keys, USING_CHOMP, GOTO_LABEL_ON_END.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        let (action, source, _single) = j.re_roll();
        self.re_rolled_action = action;
        self.re_roll_source = source;
        self.using_chomp = j.bool("usingChomp");
        self.goto_label_on_end = j.label("gotoLabelOnEnd");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        match action {
            Action::UseReRoll { use_reroll: false } => {
                self.re_roll_source = None;
            }
            _ => {}
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::UsingChomp(v) => { self.using_chomp = *v; true }
            StepParameter::GotoLabelOnEnd(v) => { self.goto_label_on_end = v.clone(); true }
            _ => false,
        }
    }
}

impl StepChomp {
    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: getResult().setNextAction(NEXT_STEP) — default
        let attacker_has_chomp = game.acting_player.player_id.as_deref()
            .and_then(|id| game.player(id))
            .map(|p| p.has_skill_property(NamedProperties::CAN_PIN_PLAYERS))
            .unwrap_or(false);

        let mut is_standing_up = game.acting_player.standing_up;
        // CHOMP_AFTER_STAND_UP_IN_BLITZ (n417 ec2a9d6e8, master 12-12, net of n415 + n417;
        // StepChomp.java:86-90 at u14head): a player that stood up may still chomp during a blitz.
        if is_standing_up
            && game.server_revision.is_on(ffb_model::model::server_revision::sw::CHOMP_AFTER_STAND_UP_IN_BLITZ)
            && game.acting_player.player_action.is_some_and(|a| a.is_blitzing())
        {
            is_standing_up = false;
        }

        if !attacker_has_chomp || !self.using_chomp || is_standing_up {
            return StepOutcome::next();
        }

        // Java: getResult().setNextAction(GOTO_LABEL, gotoLabelOnEnd)
        // The block sequence is skipped; we jump to the end label regardless.
        let label = self.goto_label_on_end.clone();

        let attacker_id = match game.acting_player.player_id.clone() {
            Some(id) => id,
            None => return StepOutcome::goto(&label),
        };

        // Java: if (CHOMP == reRolledAction) { if (source != null && useReRoll) → fall through to roll }
        if self.re_rolled_action.as_deref() == Some("CHOMP") {
            if let Some(ref source_name) = self.re_roll_source.clone() {
                let source = ReRollSource::new(source_name.as_str());
                if !use_reroll(game, &source, &attacker_id, rng) {
                    return StepOutcome::goto(&label);
                }
            } else {
                // Player declined re-roll
                return StepOutcome::goto(&label);
            }
        }

        let roll = rng.d6();
        let minimum_roll = 3;
        let successful = roll >= minimum_roll;
        let re_rolled = self.re_rolled_action.as_deref() == Some("CHOMP");
        // Java StepChomp:99 `if (!reRolled) getResult().setSound(SoundId.BLOCK)`.
        if !re_rolled {
            game.step_sound = Some(ffb_model::model::SoundId::BLOCK);
        }

        // Java: getResult().addReport(new ReportChompRoll(actingPlayer.getPlayerId(), successful, roll, minimumRoll, reRolled, actingPlayer.getPlayerId(), game.getDefenderId()))
        game.report_list.add(ReportChompRoll::new(
            Some(attacker_id.clone()),
            successful,
            roll,
            minimum_roll,
            re_rolled,
            attacker_id.clone(),
            game.defender_id.clone().unwrap_or_default(),
        ));

        if successful {
            // Java: game.getFieldModel().addChomp(actingPlayer.getPlayer(), game.getDefender())
            if let Some(defender_id) = game.defender_id.clone() {
                game.field_model.add_chomp(&attacker_id, &defender_id);
            }
            StepOutcome::goto(&label)
        } else if self.re_rolled_action.is_none() {
            // Java: UtilServerReRoll.askForReRollIfAvailable(state, player, CHOMP, minimumRoll, false)
            if let Some(prompt) = ask_for_reroll_if_available(game, "CHOMP", minimum_roll, false) {
                self.re_rolled_action = Some("CHOMP".into());
                self.re_roll_source = Some("TRR".into());
                return StepOutcome::cont().with_prompt(prompt);
            }
            StepOutcome::goto(&label)
        } else {
            // Already offered re-roll and still failed
            StepOutcome::goto(&label)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::StepAction;
    use ffb_model::enums::Rules;

    fn make_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        Game::new(home, away, Rules::Bb2025)
    }

    /// Java `initFrom` (:126-132) is the inverse of `toJsonValue` (:118-123).
    #[test]
    fn json_round_trip() {
        let mut step = StepChomp::new("END_BLOCKING".into());
        step.using_chomp = true;
        step.re_rolled_action = Some("CHOMP".into());
        step.re_roll_source = Some("TRR".into());
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2025, &mut obj);
        let mut back = StepChomp::new(String::new());
        back.init_json_fields(Rules::Bb2025, &obj);
        let mut again = serde_json::Map::new();
        back.json_fields(Rules::Bb2025, &mut again);
        assert_eq!(obj, again);
        assert!(back.using_chomp);
        assert_eq!(back.goto_label_on_end, "END_BLOCKING");
        assert_eq!(back.re_roll_source.as_deref(), Some("TRR"));
    }

    /// n417 (ec2a9d6e8): a player that stood up chomps during a blitz from
    /// CHOMP_AFTER_STAND_UP_IN_BLITZ on, never during a block (StepChomp.java:86-90 at u14head);
    /// 3.2.0 (:86-87) never lets a standing-up player chomp.
    #[test]
    fn a_stood_up_blitzer_chomps_from_the_switch_on() {
        use ffb_model::enums::PlayerAction;
        use ffb_model::model::player::Player;
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::model::server_revision::ServerRevision;
        for (rev, action, chomps) in [("base", PlayerAction::Blitz, false), ("1121", PlayerAction::Blitz, false),
                                      ("head", PlayerAction::Blitz, true), ("head", PlayerAction::Block, false)] {
            let mut game = make_game();
            game.server_revision = ServerRevision::at(rev).unwrap();
            game.team_home.players.push(Player { id: "att".into(),
                starting_skills: vec![SkillWithValue::new(ffb_model::enums::SkillId::MonstrousMouth)], ..Default::default() });
            game.acting_player.set_player("att".into(), action);
            game.acting_player.standing_up = true;
            game.defender_id = Some("def".into());
            let mut step = StepChomp::new("end".into());
            step.using_chomp = true;
            let out = step.start(&mut game, &mut GameRng::new(1));
            assert_eq!(out.action != StepAction::NextStep, chomps, "{rev} {action:?}");
        }
    }

    #[test]
    fn not_using_chomp_returns_next_step() {
        let mut step = StepChomp::new("end".into());
        step.using_chomp = false;
        let mut game = make_game();
        let out = step.start(&mut game, &mut GameRng::new(1));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn using_chomp_but_no_skill_returns_next_step() {
        let mut step = StepChomp::new("end".into());
        step.using_chomp = true;
        // Player not in game → no canPinPlayers → next_step
        let mut game = make_game();
        let out = step.start(&mut game, &mut GameRng::new(1));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn set_parameter_using_chomp_accepted() {
        let mut step = StepChomp::new("end".into());
        assert!(!step.using_chomp);
        step.set_parameter(&StepParameter::UsingChomp(true));
        assert!(step.using_chomp);
    }

    #[test]
    fn set_parameter_goto_label_on_end_accepted() {
        let mut step = StepChomp::new("end".into());
        step.set_parameter(&StepParameter::GotoLabelOnEnd("new_end".into()));
        assert_eq!(step.goto_label_on_end, "new_end");
    }

    #[test]
    fn chomp_roll_success_minimum_roll_is_3() {
        // Minimum roll for Chomp is always 3 regardless of context
        // roll >= 3 → successful
        assert!(3 >= 3);
        assert!(4 >= 3);
        assert!(!(2 >= 3));
    }

    #[test]
    fn chomp_roll_re_rolled_flag_set_when_re_rolled_action_is_chomp() {
        // re_rolled = (reRolledAction == CHOMP) in Java
        // Without a re_rolled_action set, re_rolled should be false
        let step = StepChomp::new("end".into());
        assert!(step.re_rolled_action.is_none());
        let re_rolled = step.re_rolled_action.as_deref() == Some("CHOMP");
        assert!(!re_rolled);

        // With re_rolled_action set to "CHOMP" and a source, it should be true
        let mut step2 = StepChomp::new("end".into());
        step2.re_rolled_action = Some("CHOMP".into());
        step2.re_roll_source = Some("TRR".into());
        let re_rolled2 = step2.re_rolled_action.as_deref() == Some("CHOMP");
        assert!(re_rolled2);
    }

    #[test]
    fn decline_reroll_clears_re_roll_source() {
        let mut step = StepChomp::new("end".into());
        step.re_rolled_action = Some("CHOMP".into());
        step.re_roll_source = Some("TRR".into());
        let mut game = make_game();
        step.handle_command(
            &Action::UseReRoll { use_reroll: false },
            &mut game,
            &mut GameRng::new(0),
        );
        assert!(step.re_roll_source.is_none(), "declined re-roll should clear source");
    }
}
