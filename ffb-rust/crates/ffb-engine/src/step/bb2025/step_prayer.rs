/// 1:1 translation of `com.fumbbl.ffb.server.step.bb2025.StepPrayer` (BB2025).
///
/// Applies a single "Prayer to Nuffle" effect during play.
///
/// Init params: PRAYER_ROLL, TEAM_ID. Commands: CLIENT_PLAYER_CHOICE (the chosen player) and
/// CLIENT_PRAYER_SELECTION (player + skill, Intensive Training).
///
/// Java has one `StepPrayer` per edition (`@RulesCollection(BB2020)` and `(BB2025)`). They differ in
/// the factories the game hands out (`FactoryType.PRAYER` / `PRAYER_HANDLER` are per edition) and in
/// the report: bb2025 `ReportPrayerRoll(teamName, roll, homeTeam)`, bb2020 `ReportPrayerRoll(roll)`.
/// Until FINISH_BACKLOG §R4.2 the driver built the bb2020 twin for both editions and that file
/// branched on `game.rules`; this file was a stub that applied no prayer.
use ffb_model::model::game::Game;
use ffb_model::events::GameEvent;
use ffb_model::util::rng::GameRng;
use ffb_model::report::bb2025::report_prayer_roll::ReportPrayerRoll;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};

pub struct StepPrayer {
    /// Java: roll — from init params PRAYER_ROLL.
    pub roll: i32,
    /// Java: teamId — from init params TEAM_ID.
    pub team_id: Option<String>,
    /// Java: playerId — set from CLIENT_PLAYER_CHOICE or CLIENT_PRAYER_SELECTION.
    pub player_id: Option<String>,
    /// Java: skill — the skill chosen from a `DialogSelectSkillParameter` (Intensive Training).
    pub selected_skill: Option<ffb_model::enums::SkillId>,
    /// Java: firstRun.
    pub first_run: bool,
    /// `GameEvent::PrayerRoll` parked on the first run and attached at the step's exit.
    pending_prayer_event: Option<GameEvent>,
}

impl StepPrayer {
    pub fn new(roll: i32, team_id: impl Into<String>) -> Self {
        Self { roll, team_id: Some(team_id.into()), player_id: None, selected_skill: None, first_run: true, pending_prayer_event: None }
    }
}

impl Default for StepPrayer {
    fn default() -> Self {
        Self { roll: 0, team_id: None, player_id: None, selected_skill: None, first_run: true, pending_prayer_event: None }
    }
}

impl Step for StepPrayer {
    fn id(&self) -> StepId { StepId::Prayer }

    /// Java bb2025 `StepPrayer.toJsonValue` (:127-135): ROLL, FIRST_RUN, TEAM_ID, PLAYER_ID, SKILL
    /// (the edition's skill name, null when unset). `pending_prayer_event` is Rust-only.
    fn json_fields(&self, rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        obj.insert("roll".into(), self.roll.into());
        obj.insert("firstRun".into(), self.first_run.into());
        obj.insert("teamId".into(), self.team_id.as_deref().into());
        obj.insert("playerId".into(), self.player_id.as_deref().into());
        obj.insert("skill".into(), crate::step::step_json::skill(rules, self.selected_skill));
    }

    /// Java bb2025 `StepPrayer.initFrom` (:138-147).
    fn init_json_fields(&mut self, rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.roll = j.i32("roll");
        self.first_run = j.bool("firstRun");
        self.team_id = j.opt_str("teamId");
        self.player_id = j.opt_str("playerId");
        self.selected_skill = j.skill(rules, "skill");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let out = self.execute_step(game, rng);
        match self.pending_prayer_event.take() {
            Some(ev) => out.with_event(ev),
            None => out,
        }
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        match action {
            Action::SelectPlayer { player_id } => {
                self.player_id = Some(player_id.clone());
            }
            // Java: CLIENT_PLAYER_CHOICE → `playerId = clientCommandPlayerChoice.getPlayerId()`.
            Action::PlayerChoice { player_id, .. } => {
                self.player_id = player_id.clone();
            }
            // Java: CLIENT_PRAYER_SELECTION carries the chosen skill; the player id travels with
            // the dialog, so the step remembers it from when it showed the prompt.
            Action::SelectSkill { skill_id } => {
                self.selected_skill = Some(*skill_id);
            }
            _ => {}
        }
        let out = self.execute_step(game, rng);
        match self.pending_prayer_event.take() {
            Some(ev) => out.with_event(ev),
            None => out,
        }
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::PrayerRoll(v) => { self.roll = *v; true }
            StepParameter::TeamId(v) => { self.team_id = Some(v.clone()); true }
            _ => false,
        }
    }
}

impl StepPrayer {
    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        use ffb_model::factory::bb2025::prayer_factory::PrayerFactory;
        use ffb_model::factory::prayer_factory::PrayerFactory as PrayerFactoryTrait;
        use crate::inducements::bb2025::prayers::prayer_handler_factory;

        // Java: UtilServerDialog.hideDialog(getGameState())
        crate::util::util_server_dialog::UtilServerDialog::hide_dialog(game);
        // Java: `prayerFactory.forRoll(roll)` then `handlerFactory.forPrayer(...)`; the bb2025
        // PrayerFactory has one table (rolls 1..=16).
        let mut factory = PrayerFactory::new();
        factory.initialize_at(game.server_revision);
        let handler = factory
            .for_roll(self.roll)
            .and_then(|prayer| prayer_handler_factory::for_prayer(&format!("{prayer:?}")));

        let team_id = self.team_id.clone().unwrap_or_default();

        if self.first_run {
            self.first_run = false;
            // Java: getResult().addReport(new ReportPrayerRoll(teamName, roll, isHomeTeam))
            let team_name = game.team_by_id(&team_id).map(|t| t.name.clone()).unwrap_or_default();
            let home_team = game.team_home.id == team_id;
            game.report_list.add(ReportPrayerRoll::new(team_name, self.roll, home_team));
            self.pending_prayer_event = Some(GameEvent::PrayerRoll {
                team_id: team_id.clone(),
                roll: self.roll,
                prayer_id: handler.as_ref().map(|h| h.handled_prayer_name().to_string())
                    .unwrap_or_else(|| self.roll.to_string()),
            });

            match handler {
                // Java: `prayerHandler.get().initEffect(this, gameState, teamId)`; the handler
                // decides the next action. The trait returns "effect fully applied"; false means
                // it is waiting on a dialog.
                Some(h) => {
                    // Java's final `PrayerHandler.initEffect` does
                    // `inducementSet.addPrayer(handledPrayer())` before the concrete effect
                    // (`PrayerHandler.java:46-47`); `StepEndTurn.deactivatePrayers` reads that set.
                    // Java `PrayerHandler.java:40-41`: with a step, setAnimation(new
                    // Animation(animationType())) first.
                    game.step_animation = Some(ffb_model::model::animation::Animation::of(h.animation_type()));
                    let prayer_name = h.handled_prayer_name();
                    if game.team_home.id == team_id {
                        game.turn_data_home.inducement_set.add_prayer(prayer_name);
                    } else {
                        game.turn_data_away.inducement_set.add_prayer(prayer_name);
                    }
                    let mut prayer_state = std::mem::take(&mut game.prayer_state);
                    let applied = h.init_effect(&mut prayer_state, game, rng, &team_id);
                    game.prayer_state = prayer_state;
                    if applied {
                        // Java PrayerHandler :51-54.
                        crate::inducements::mixed::prayers::prayer_handler::update_player_markings_if_changing(game, prayer_name);
                        StepOutcome::next()
                    } else if let Some((player_id, skills)) = h.skill_dialog(game) {
                        // Java: `UtilServerDialog.showDialog(gameState, new DialogSelectSkillParameter(
                        //      player.getId(), skills, SkillChoiceMode.INTENSIVE_TRAINING), false)`.
                        self.player_id = Some(player_id.clone());
                        StepOutcome::cont().with_prompt(
                            ffb_model::prompts::AgentPrompt::SelectSkill {
                                player_id,
                                skill_ids: skills.iter().map(|s| *s as u16).collect(),
                                reason: "INTENSIVE_TRAINING".into(),
                            })
                    } else if let Some(mode) = h.dialog_choice_mode() {
                        // Java: `SelectPlayerPrayerHandler.createDialog` →
                        // `new DialogPlayerChoiceParameter(prayingTeam.getId(), choiceMode(), playerIds, …)`.
                        StepOutcome::cont().with_prompt(
                            ffb_model::prompts::AgentPrompt::PlayerChoice {
                                eligible_players: h.eligible_dialog_players(game, &team_id),
                                reason: mode.to_string(),
                                descriptions: Vec::new(),
                            })
                    } else {
                        StepOutcome::cont()
                    }
                }
                // Java: `else { getResult().setNextAction(NEXT_STEP); }`
                None => StepOutcome::next(),
            }
        } else {
            // Java: `prayerHandler.ifPresent(h -> h.applySelection(this, gameState,
            //        new PrayerDialogSelection(playerId, skill))); setNextAction(NEXT_STEP);`
            if let Some(h) = handler {
                let player_id = self.player_id.clone().unwrap_or_default();
                let mut prayer_state = std::mem::take(&mut game.prayer_state);
                match self.selected_skill {
                    Some(skill_id) => h.apply_skill_selection(&mut prayer_state, game, &player_id, skill_id),
                    None => h.apply_selection(&mut prayer_state, game, &player_id),
                }
                game.prayer_state = prayer_state;
                // Java PrayerHandler :63-66.
                crate::inducements::mixed::prayers::prayer_handler::update_player_markings_if_changing(game, h.handled_prayer_name());
            }
            StepOutcome::next()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::{StepAction, StepParameter};
    use ffb_model::enums::Rules;
    use ffb_model::report::report_id::ReportId;

    fn make_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        Game::new(home, away, Rules::Bb2025)
    }

    /// Java `init`: PRAYER_ROLL and TEAM_ID are the two keys the step reads.
    #[test]
    fn init_reads_prayer_roll_and_team_id() {
        let mut step = StepPrayer::default();
        assert!(step.set_parameter(&StepParameter::PrayerRoll(5)));
        assert!(step.set_parameter(&StepParameter::TeamId("away".into())));
        assert_eq!(step.roll, 5);
        assert_eq!(step.team_id.as_deref(), Some("away"));
    }

    /// Java `executeStep`, first run: `firstRun = false` and one bb2025
    /// `ReportPrayerRoll(teamName, roll, homeTeam)`.
    #[test]
    fn first_run_reports_the_roll_with_team_name_and_side() {
        let mut game = make_game();
        let mut step = StepPrayer::new(3, "away");
        assert!(step.first_run);
        step.start(&mut game, &mut GameRng::new(0));
        assert!(!step.first_run);
        assert!(game.report_list.has_report(ReportId::PRAYER_ROLL));
    }

    /// Java `executeStep`, no handler for the roll: NEXT_STEP at once, nothing recorded.
    #[test]
    fn a_roll_with_no_prayer_goes_to_the_next_step() {
        let mut game = make_game();
        let mut step = StepPrayer::new(99, "home");
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(game.turn_data_home.inducement_set.get_prayers().is_empty());
    }

    /// Java `PrayerHandler.initEffect`: `inducementSet.addPrayer(handledPrayer())` for the praying
    /// team before the effect. The stub this file used to be recorded nothing.
    #[test]
    fn first_run_records_the_prayer_on_the_praying_team() {
        let mut game = make_game();
        let mut step = StepPrayer::new(1, "home");
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(game.turn_data_home.inducement_set.get_prayers().len(), 1);
        assert!(game.turn_data_away.inducement_set.get_prayers().is_empty());
    }

    /// Java `handleCommand`: CLIENT_PLAYER_CHOICE stores the player id and executes the step;
    /// second run applies the selection and goes to NEXT_STEP. No second report.
    #[test]
    fn player_choice_is_stored_and_the_second_run_ends_the_step() {
        let mut game = make_game();
        let mut step = StepPrayer::new(99, "home");
        step.first_run = false;
        let out = step.handle_command(&Action::SelectPlayer { player_id: "p1".into() }, &mut game, &mut GameRng::new(0));
        assert_eq!(step.player_id.as_deref(), Some("p1"));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!game.report_list.has_report(ReportId::PRAYER_ROLL));
    }

    /// Java dispatch (`StepFactory`): a BB2025 game builds `bb2025.StepPrayer`, a BB2020 game
    /// `bb2020.StepPrayer`.
    #[test]
    fn each_edition_builds_its_own_step_prayer() {
        use crate::step::driver::make_step_for;
        assert!(make_step_for(StepId::Prayer, Rules::Bb2025).type_name().contains("::bb2025::step_prayer::"));
        assert!(make_step_for(StepId::Prayer, Rules::Bb2020).type_name().contains("::bb2020::step_prayer::"));
    }

    /// Java bb2025 StepPrayer.toJsonValue (:127-135) / initFrom (:138-147).
    #[test]
    fn json_round_trip_matches_java_keys() {
        use ffb_model::enums::SkillId;
        let mut step = StepPrayer::new(7, "home");
        step.player_id = Some("p1".into());
        step.selected_skill = Some(SkillId::Block);
        step.first_run = false;
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2025, &mut obj);
        assert_eq!(obj["roll"], 7);
        assert_eq!(obj["firstRun"], false);
        assert_eq!(obj["teamId"], "home");
        assert_eq!(obj["playerId"], "p1");
        assert_eq!(obj["skill"], "Block");
        let mut back = StepPrayer::default();
        back.init_json_fields(Rules::Bb2025, &obj);
        assert_eq!(back.roll, 7);
        assert!(!back.first_run);
        assert_eq!(back.team_id.as_deref(), Some("home"));
        assert_eq!(back.player_id.as_deref(), Some("p1"));
        assert_eq!(back.selected_skill, Some(SkillId::Block));
    }
}
