/// 1:1 translation of com.fumbbl.ffb.server.step.bb2020.StepWisdomOfTheWhiteDwarf (BB2020): the
/// ACTING player gains the skill from an adjacent team-mate who has canGrantSkillsToTeamMates
/// unused (see execute_step_bb2020). The numbered description below is the BB2025 class's, where
/// the direction is reversed.
///
/// Grants a skill to a teammate within 2 squares (Wisdom of the White Dwarf ability).
///
/// Commands: CLIENT_PLAYER_CHOICE (teammate selection), CLIENT_PRAYER_SELECTION (skill to grant).
///
/// Java `executeStep()`:
///   1. If `playerId` not yet chosen: find standing/prone teammates within 2 squares that are
///      active (Constant/UtilPlayer.findStandingOrPronePlayers + isActive filter).
///      - none → NEXT_STEP.
///      - exactly one → auto-select.
///      - multiple → show DialogPlayerChoiceParameter(WISDOM), wait for CLIENT_PLAYER_CHOICE.
///   2. Compute gain-able skills (Constant.getGrantAbleSkills, minus skills the target already
///      has). None → NEXT_STEP.
///   3. If `skill` not yet chosen: look up the granting skill (canGrantSkillsToTeamMates) on the
///      acting player and report its use.
///      - exactly one gain-able skill → auto-select.
///      - multiple → show DialogSelectSkillParameter(WISDOM_OF_THE_WHITE_DWARF), wait for
///        CLIENT_PRAYER_SELECTION. Note this branch is only reached when `skill` was still null
///        on this call, so the ReportSkillUse is emitted at most once even across dialog
///        round-trips.
///   4. Grant the chosen skill to the target (FieldModel.addWisdomSkill → temporary skill),
///      report it, mark the granting skill used, and record the grant on both the acting
///      player and the target (ActingPlayer.addGrantedSkill).
use ffb_model::enums::SkillId;
use ffb_model::model::game::Game;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::model::skill_use::SkillUse;
use ffb_model::prompts::AgentPrompt;
use ffb_model::report::mixed::report_player_event::ReportPlayerEvent;

use ffb_model::util::rng::GameRng;
use ffb_model::util::util_player::UtilPlayer;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};

/// Java: `Constant.getGrantAbleSkills` — the fixed set of skills Wisdom of the White Dwarf may
/// grant, with an optional configured value (Mighty Blow carries value "1").
pub(crate) fn grant_able_skills() -> Vec<(SkillId, Option<&'static str>)> {
    ffb_model::constant::grant_able_skills()
}

pub struct StepWisdomOfTheWhiteDwarf {
    /// Java: playerId — selected teammate receiving the skill.
    pub player_id: Option<String>,
    /// Java: skill — selected skill to grant (set from CLIENT_PRAYER_SELECTION).
    pub granted_skill: Option<SkillId>,
    /// Java: grantingSkill (local var, cached here since it must survive dialog round-trips) —
    /// the WisdomOfTheWhiteDwarf skill on the acting player.
    pub granting_skill: Option<SkillId>,
}

impl StepWisdomOfTheWhiteDwarf {
    pub fn new() -> Self {
        Self { player_id: None, granted_skill: None, granting_skill: None }
    }

    /// Java bb2020 `StepWisdomOfTheWhiteDwarf.executeStep()`: the ACTING player is the one who
    /// GAINS the skill, from an adjacent team-mate (with tackle zones) whose canGrantSkillsToTeamMates
    /// skill is unused -- the reverse of bb2025, where the star grants it to a team-mate within 2.
    /// The shared step ran the bb2025 logic for bb2020 (star tier: imperial_nobility+Grombrindal).
    fn execute_step_bb2020(&mut self, game: &mut Game, acting_id: String) -> StepOutcome {
        let owned: Vec<SkillId> = game.player(&acting_id).map(|p| p.all_skill_ids().collect()).unwrap_or_default();
        // Constant.getGrantAbleSkills(..).filter(!owned).sorted(by name) -- already name-sorted.
        let gain_able_skills: Vec<(SkillId, Option<&'static str>)> = grant_able_skills()
            .into_iter()
            .filter(|(id, _)| !owned.contains(id))
            .collect();

        if self.player_id.is_none() {
            let Some(coord) = game.field_model.player_coordinate(&acting_id) else {
                return StepOutcome::next();
            };
            let team = if game.team_home.has_player(&acting_id) { &game.team_home } else { &game.team_away };
            let wise_players: Vec<String> = UtilPlayer::find_adjacent_players_with_tacklezones(game, team, coord, false)
                .into_iter()
                .filter(|mate_id| game.player(mate_id).map(|m| m.all_skill_ids().any(|sk|
                    sk.properties().contains(&NamedProperties::CAN_GRANT_SKILLS_TO_TEAM_MATES)
                        && !m.used_skills.contains(&sk))).unwrap_or(false))
                .cloned()
                .collect();
            if wise_players.is_empty() {
                return StepOutcome::next();
            }
            if wise_players.len() == 1 {
                self.player_id = Some(wise_players[0].clone());
            } else {
                // Java: showDialog(new DialogPlayerChoiceParameter(game.getActingTeam().getId(),
                //   PlayerChoiceMode.WISDOM, wisePlayers, null, 1, 1), false)
                let acting_team_id = game.active_team().id.clone();
                crate::util::util_server_dialog::UtilServerDialog::show_dialog(
                    game,
                    ffb_model::dialog::dialog_parameter_factory::DialogParameter::PlayerChoice(
                        ffb_model::dialog::dialog_player_choice_parameter::DialogPlayerChoiceParameter {
                            team_id: Some(acting_team_id),
                            player_choice_mode: Some(ffb_model::model::player_choice_mode::PlayerChoiceMode::WISDOM.get_name().to_string()),
                            player_ids: wise_players.clone(),
                            descriptions: vec![],
                            max_selects: 1,
                            min_selects: 1,
                        },
                    ),
                    false,
                );
                return StepOutcome::cont().with_prompt(AgentPrompt::PlayerChoice {
                    eligible_players: wise_players,
                    reason: "WISDOM".into(),
                    descriptions: vec![],
                });
            }
        }
        let wise_id = self.player_id.clone().expect("player_id set above");
        let granting = game.player(&wise_id)
            .and_then(|p| p.skill_id_with_property(NamedProperties::CAN_GRANT_SKILLS_TO_TEAM_MATES));
        self.granting_skill = granting;

        if self.granted_skill.is_none() {
            // Java: addReport(new ReportSkillUseOtherPlayer(actingPlayerId, grantingSkill,
            //   SkillUse.GAIN_GRANTED_SKILL, playerId))
            game.report_list.add(ffb_model::report::bb2020::report_skill_use_other_player::ReportSkillUseOtherPlayer::new(
                acting_id.clone(),
                granting.map(|g| g.display_name().to_string()).unwrap_or_default(),
                SkillUse::GAIN_GRANTED_SKILL.get_name().to_string(),
                wise_id.clone(),
            ));
            if gain_able_skills.len() == 1 {
                self.granted_skill = Some(gain_able_skills[0].0);
            } else {
                // Java: showDialog(new DialogSelectSkillParameter(actingPlayer.getPlayerId(),
                //   gainAbleSkills, SkillChoiceMode.WISDOM_OF_THE_WHITE_DWARF), false)
                crate::util::util_server_dialog::UtilServerDialog::show_dialog(
                    game,
                    ffb_model::dialog::dialog_parameter_factory::DialogParameter::SelectSkill(
                        ffb_model::dialog::dialog_select_skill_parameter::DialogSelectSkillParameter {
                            skills: gain_able_skills.iter().map(|(id, _)| *id).collect(),
                            player_id: Some(acting_id.clone()),
                            skill_choice_mode: Some(
                                ffb_model::model::skill_choice_mode::SkillChoiceMode::WISDOM_OF_THE_WHITE_DWARF.name().to_string()),
                            null_skill_slots: Vec::new(),
                        },
                    ),
                    false,
                );
                return StepOutcome::cont().with_prompt(AgentPrompt::SelectSkill {
                    player_id: acting_id.clone(),
                    skill_ids: gain_able_skills.iter().map(|(id, _)| *id as u16).collect(),
                    reason: "WISDOM_OF_THE_WHITE_DWARF".into(),
                });
            }
        }

        let skill = self.granted_skill.expect("granted_skill set above");
        let value = gain_able_skills.iter()
            .find(|(id, _)| *id == skill)
            .and_then(|(_, v)| *v)
            .map(|v| v.to_string());
        // Java: game.getFieldModel().addWisdomSkill(actingPlayer.getPlayerId(), gainedSkill)
        // Java: addWisdomSkill keys on wisdomSkill.enhancementSourceName() -- per edition
        let rules = game.rules;
        if let Some(acting_mut) = game.player_mut(&acting_id) {
            acting_mut.add_prayer_skill(crate::step::util_server_steps::wisdom_enhancement_source(rules), skill, value);
        }
        game.report_list.add(ReportPlayerEvent::new(
            Some(acting_id.clone()),
            Some(format!("gains {}", skill.display_name())),
        ));
        // Java: player.markUsed(grantingSkill, game); actingPlayer.addGrantedSkill(grantingSkill, player)
        if let Some(g) = granting {
            mark_used(game, &wise_id, g);
            game.acting_player.add_granted_skill(g, Some(wise_id.clone()));
        }
        StepOutcome::next()
    }

    /// Java: `executeStep()`.
    fn execute_step(&mut self, game: &mut Game) -> StepOutcome {
        // Java: UtilServerDialog.hideDialog(getGameState())
        crate::util::util_server_dialog::UtilServerDialog::hide_dialog(game);
        let Some(acting_id) = game.acting_player.player_id.clone() else {
            return StepOutcome::next();
        };
        self.execute_step_bb2020(game, acting_id)
    }
}

/// Java: player.markUsed(grantingSkill, game).
fn mark_used(game: &mut Game, player_id: &str, skill_id: SkillId) {
    if let Some(p) = game.player_mut(player_id) {
        p.used_skills.insert(skill_id);
    }
}

impl Default for StepWisdomOfTheWhiteDwarf {
    fn default() -> Self { Self::new() }
}

impl Step for StepWisdomOfTheWhiteDwarf {
    fn id(&self) -> StepId { StepId::WisdomOfTheWhiteDwarf }

    /// Java bb2020 `StepWisdomOfTheWhiteDwarf.toJsonValue` (:156-161): PLAYER_ID, SKILL (the
    /// granted skill under the edition's name). `granting_skill` caches a Java local variable and
    /// has no Java field, so it is not written.
    fn json_fields(&self, rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        obj.insert("playerId".into(), self.player_id.as_deref().into());
        obj.insert("skill".into(), crate::step::step_json::skill(rules, self.granted_skill));
    }

    /// Java bb2020 `StepWisdomOfTheWhiteDwarf.initFrom` (:164-170): PLAYER_ID, SKILL.
    fn init_json_fields(&mut self, rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.player_id = j.opt_str("playerId");
        self.granted_skill = j.skill(rules, "skill");
    }

    fn start(&mut self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        match action {
            // Java: CLIENT_PLAYER_CHOICE
            Action::SelectPlayer { player_id } => {
                self.player_id = Some(player_id.clone());
            }
            // Java: CLIENT_PRAYER_SELECTION
            Action::SelectSkill { skill_id } => {
                self.granted_skill = Some(*skill_id);
            }
            _ => {}
        }
        self.execute_step(game)
    }

    fn set_parameter(&mut self, _param: &StepParameter) -> bool { false }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::StepAction;
    use ffb_model::enums::{PlayerAction, PlayerGender, PlayerType, Rules, PS_STANDING, PS_PRONE, PS_STUNNED};
    use ffb_model::model::player::Player;
    use ffb_model::model::skill_def::SkillWithValue;
    use ffb_model::types::FieldCoordinate;

    /// Java bb2020 `StepWisdomOfTheWhiteDwarf.toJsonValue` (:156-161) and `initFrom` (:164-170).
    #[test]
    fn json_round_trip_uses_the_java_keys() {
        let mut step = StepWisdomOfTheWhiteDwarf::new();
        step.player_id = Some("w1".into());
        step.granted_skill = Some(SkillId::MightyBlow);
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2020, &mut obj);
        assert_eq!(obj["playerId"], "w1");
        assert_eq!(obj["skill"], "Mighty Blow");
        assert_eq!(obj.len(), 2);
        let mut back = StepWisdomOfTheWhiteDwarf::new();
        back.init_json_fields(Rules::Bb2020, &obj);
        assert_eq!(back.player_id.as_deref(), Some("w1"));
        assert_eq!(back.granted_skill, Some(SkillId::MightyBlow));
    }

    fn make_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        Game::new(home, away, Rules::Bb2020)
    }

    fn add_player(game: &mut Game, id: &str, coord: FieldCoordinate, state: u32, skills: Vec<SkillId>, home: bool) {
        let player = Player {
            id: id.into(), name: id.into(), nr: 1, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: skills.into_iter().map(|s| SkillWithValue { skill_id: s, value: None }).collect(),
            extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        };
        if home {
            game.team_home.players.push(player);
        } else {
            game.team_away.players.push(player);
        }
        game.field_model.set_player_coordinate(id, coord);
        game.field_model.set_player_state(id, ffb_model::enums::PlayerState::new(state).change_active(true));
    }

    fn setup_acting_player(game: &mut Game, id: &str) {
        game.acting_player.set_player(id.into(), PlayerAction::Move);
    }

    #[test]
    fn no_acting_player_returns_next_step() {
        let mut game = make_game();
        let out = StepWisdomOfTheWhiteDwarf::new().start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn no_teammates_in_range_returns_next_step() {
        let mut game = make_game();
        add_player(&mut game, "att", FieldCoordinate::new(5, 5), PS_STANDING, vec![SkillId::WisdomOfTheWhiteDwarf], true);
        setup_acting_player(&mut game, "att");
        let out = StepWisdomOfTheWhiteDwarf::new().start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn target_already_has_all_grantable_skills_returns_next_step_without_granting() {
        let mut game = make_game();
        add_player(&mut game, "att", FieldCoordinate::new(5, 5), PS_STANDING, vec![SkillId::WisdomOfTheWhiteDwarf], true);
        add_player(
            &mut game,
            "mate",
            FieldCoordinate::new(6, 5),
            PS_STANDING,
            vec![SkillId::BreakTackle, SkillId::Dauntless, SkillId::SureFeet, SkillId::MightyBlow],
            true,
        );
        setup_acting_player(&mut game, "att");

        let out = StepWisdomOfTheWhiteDwarf::new().start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!game.report_list.has_report(ffb_model::report::report_id::ReportId::PLAYER_EVENT));
    }

    #[test]
    fn stunned_teammate_is_not_eligible() {
        let mut game = make_game();
        add_player(&mut game, "att", FieldCoordinate::new(5, 5), PS_STANDING, vec![SkillId::WisdomOfTheWhiteDwarf], true);
        add_player(&mut game, "mate", FieldCoordinate::new(6, 5), PS_STUNNED, vec![], true);
        setup_acting_player(&mut game, "att");

        let out = StepWisdomOfTheWhiteDwarf::new().start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    /// Java StepFactory: a BB2020 game builds `bb2020.StepWisdomOfTheWhiteDwarf`.
    #[test]
    fn the_driver_builds_this_class_for_bb2020() {
        let step = crate::step::driver::make_step_for(StepId::WisdomOfTheWhiteDwarf, Rules::Bb2020);
        assert!(step.type_name().contains("::bb2020::step_wisdom_of_the_white_dwarf::"));
    }

    /// Java bb2020: the ACTING player gains the skill; the adjacent team-mate with an unused
    /// canGrantSkillsToTeamMates skill is the source and has it marked used.
    #[test]
    fn the_acting_player_gains_a_skill_from_an_adjacent_wise_team_mate() {
        use ffb_model::enums::PS_STANDING;
        let mut game = make_game();
        add_player(&mut game, "att", FieldCoordinate::new(5, 5), PS_STANDING, vec![], true);
        add_player(&mut game, "wise", FieldCoordinate::new(6, 5), PS_STANDING, vec![SkillId::WisdomOfTheWhiteDwarf], true);
        setup_acting_player(&mut game, "att");
        let mut step = StepWisdomOfTheWhiteDwarf::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(step.player_id.as_deref(), Some("wise"), "the one wise team-mate is chosen without a dialog");
        let first = match out.prompt {
            Some(AgentPrompt::SelectSkill { ref player_id, ref skill_ids, .. }) => {
                assert_eq!(player_id, "att", "the acting player picks the skill he gains");
                skill_ids[0]
            }
            ref other => panic!("expected the skill choice, got {other:?}"),
        };
        let skill = grant_able_skills().into_iter().map(|(id, _)| id).find(|id| *id as u16 == first).unwrap();
        let out = step.handle_command(&Action::SelectSkill { skill_id: skill }, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, crate::step::framework::StepAction::NextStep);
        assert!(game.player("att").unwrap().has_skill(skill), "the acting player gained it");
        assert!(!game.player("wise").unwrap().has_skill(skill));
        assert!(game.player("wise").unwrap().used_skills.contains(&SkillId::WisdomOfTheWhiteDwarf));
    }

    /// Java bb2020: `findAdjacentPlayersWithTacklezones` — a wise team-mate two squares away does
    /// not count (bb2025 reaches two squares, in the other direction).
    #[test]
    fn a_wise_team_mate_two_squares_away_grants_nothing() {
        use ffb_model::enums::PS_STANDING;
        let mut game = make_game();
        add_player(&mut game, "att", FieldCoordinate::new(5, 5), PS_STANDING, vec![], true);
        add_player(&mut game, "wise", FieldCoordinate::new(7, 5), PS_STANDING, vec![SkillId::WisdomOfTheWhiteDwarf], true);
        setup_acting_player(&mut game, "att");
        let mut step = StepWisdomOfTheWhiteDwarf::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, crate::step::framework::StepAction::NextStep);
        assert!(out.prompt.is_none());
        assert!(game.player("wise").unwrap().used_skills.is_empty());
    }

    #[test]
    fn set_parameter_returns_false() {
        let mut step = StepWisdomOfTheWhiteDwarf::new();
        assert!(!step.set_parameter(&StepParameter::EndTurn(true)));
    }

}
