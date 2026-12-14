/// 1:1 translation of upstream `com.fumbbl.ffb.server.step.bb2025.StepIllCarryYou` (after 3.2.0;
/// §U1.5 switch ILL_CARRY_YOU, as it ships at the 0909 oracle point b53c6823).
///
/// The carrier picks up one adjacent "carried" I'll Carry You partner that was adjacent when the
/// carrier was selected (`ActingPlayer.initialAdjacentPartnerIds`): the partner leaves the pitch
/// (state PICKED_UP, ball with it) and the carrier gains the skill's enhancements (Break Tackle,
/// Dodge). StepPlaceCarriedPlayer puts the partner down at the end of the action.
///
/// Commands: CLIENT_PLAYER_CHOICE (ILL_CARRY_YOU; empty id = decline), CLIENT_END_TURN.
use ffb_model::enums::PS_PICKED_UP;
use ffb_model::model::carried_player::CarriedPlayer;
use ffb_model::model::game::Game;
use ffb_model::model::player_choice_mode::PlayerChoiceMode;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::model::skill_use::SkillUse;
use ffb_model::prompts::AgentPrompt;
use ffb_model::report::report_skill_use::ReportSkillUse;
use ffb_model::util::rng::GameRng;
use ffb_model::util::util_player::UtilPlayer;
use crate::action::Action;
use crate::step::framework::{Step, StepId, StepOutcome};

#[derive(Default)]
pub struct StepIllCarryYou {
    /// Java: playerId — the chosen partner (CLIENT_PLAYER_CHOICE).
    pub player_id: Option<String>,
    /// Java: endTurn — CLIENT_END_TURN from the current coach.
    pub end_turn: bool,
}

impl StepIllCarryYou {
    pub fn new() -> Self {
        Self::default()
    }
}

impl Step for StepIllCarryYou {
    fn id(&self) -> StepId { StepId::IllCarryYou }

    /// Java `toJsonValue` (0909 StepIllCarryYou.java:186-191): PLAYER_ID, END_TURN.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        obj.insert("playerId".into(), self.player_id.as_deref().into());
        obj.insert("endTurn".into(), self.end_turn.into());
    }

    /// Java `initFrom` (0909 StepIllCarryYou.java:194-200).
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.player_id = j.opt_str("playerId");
        self.end_turn = j.bool("endTurn");
    }

    /// Java `start` (:84-88).
    fn start(&mut self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game)
    }

    /// Java `handleCommand` (:50-82).
    fn handle_command(&mut self, action: &Action, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        match action {
            // CLIENT_PLAYER_CHOICE (mode ILL_CARRY_YOU)
            Action::SelectPlayer { player_id } => {
                if player_id.is_empty() {
                    // :60-63 reportSkillUse(false); NEXT_STEP; SKIP_STEP (no executeStep)
                    self.report_skill_use(game, false);
                    return StepOutcome::next();
                }
                self.player_id = Some(player_id.clone());
            }
            // CLIENT_END_TURN (the Rust command comes from the coach in turn)
            Action::EndTurn => { self.end_turn = true; }
            _ => return StepOutcome::cont(),
        }
        self.execute_step(game)
    }
}

impl StepIllCarryYou {
    /// Java `executeStep` (:90-126).
    fn execute_step(&mut self, game: &mut Game) -> StepOutcome {
        if self.end_turn {
            return StepOutcome::next();
        }
        let Some(acting_id) = game.acting_player.player_id.clone() else { return StepOutcome::next() };
        let skill = crate::step::util_server_steps::acting_unused_skill_with_property(
            game, &acting_id, NamedProperties::CAN_CARRY_PARTNER);
        let Some(skill) = skill else { return StepOutcome::next() };
        if game.field_model.carried_player.is_some() {
            return StepOutcome::next();
        }

        let candidates = Self::find_candidates(game, &acting_id);

        let Some(player_id) = self.player_id.clone().filter(|p| !p.is_empty()) else {
            if candidates.is_empty() {
                return StepOutcome::next();
            }
            // DialogPlayerChoiceParameter(actingPlayer.getPlayer().getTeam().getId(), ILL_CARRY_YOU,
            //   candidates, null, 1)
            let team_id = if game.team_home.has_player(&acting_id) { game.team_home.id.clone() } else { game.team_away.id.clone() };
            crate::util::util_server_dialog::UtilServerDialog::show_dialog(
                game,
                ffb_model::dialog::dialog_parameter_factory::DialogParameter::PlayerChoice(
                    ffb_model::dialog::dialog_player_choice_parameter::DialogPlayerChoiceParameter {
                        team_id: Some(team_id),
                        player_choice_mode: Some(PlayerChoiceMode::ILL_CARRY_YOU.get_name().to_string()),
                        player_ids: candidates.clone(),
                        descriptions: vec![],
                        max_selects: 1,
                        min_selects: 0,
                    },
                ),
                false,
            );
            return StepOutcome::cont().with_prompt(AgentPrompt::PlayerChoice {
                eligible_players: candidates,
                reason: "ILL_CARRY_YOU".into(),
                descriptions: vec![],
            });
        };

        let carried = candidates.into_iter().find(|c| *c == player_id);
        if Self::pick_up_partner(game, &acting_id, skill, carried.as_deref()) {
            game.report_list.add(ReportSkillUse::new(Some(acting_id), skill, true, SkillUse::ILL_CARRY_YOU));
        }
        StepOutcome::next()
    }

    /// Java `reportSkillUse(boolean)` (:128-133).
    fn report_skill_use(&self, game: &mut Game, used: bool) {
        let acting_id = game.acting_player.player_id.clone();
        let skill = acting_id.as_deref()
            .and_then(|id| game.player(id))
            .and_then(|p| p.skill_id_with_property_in(game.rules, NamedProperties::CAN_CARRY_PARTNER));
        if let Some(skill) = skill {
            game.report_list.add(ReportSkillUse::new(acting_id, skill, used, SkillUse::ILL_CARRY_YOU));
        }
    }

    /// Java `findCandidates` (:135-145): the pick-up partners that were adjacent at selection.
    pub fn find_candidates(game: &Game, acting_id: &str) -> Vec<String> {
        UtilPlayer::find_pick_up_partners(game, acting_id)
            .into_iter()
            .filter(|id| game.acting_player.is_initial_adjacent_partner(id))
            .filter(|id| game.player(id).is_some())
            .collect()
    }

    /// Java `pickUpPartner` (:147-174).
    fn pick_up_partner(game: &mut Game, carrier_id: &str, skill: ffb_model::enums::SkillId, carried_id: Option<&str>) -> bool {
        let Some(carried_id) = carried_id else { return false };
        if game.player(carrier_id).is_none() || game.field_model.carried_player.is_some() {
            return false;
        }
        let has_ball = UtilPlayer::has_ball(game, carried_id);
        let state = game.field_model.player_state(carried_id).unwrap_or_default();
        game.field_model.carried_player = Some(CarriedPlayer::new(
            carried_id.to_string(),
            state,
            game.field_model.player_coordinate(carried_id),
            has_ball,
            game.field_model.player_coordinate(carrier_id),
            carrier_id.to_string(),
        ));
        game.field_model.set_player_state(carried_id, state.change_base(PS_PICKED_UP));
        // FieldModel.remove(Player): the coordinate only
        game.field_model.remove_player_coordinate(carried_id);
        if has_ball {
            game.field_model.ball_coordinate = None;
            game.field_model.ball_moving = false;
        }
        // FieldModel.addSkillEnhancements(carrier, skill)
        if let Some(granted) = skill.enhancement_skills() {
            let name = skill.category_and_name_for(game.rules).1;
            if let Some(p) = game.player_mut(carrier_id) {
                p.add_skill_enhancement(name, granted);
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{test_team, StepAction};
    use ffb_model::enums::{PlayerState, Rules, SkillId, PS_STANDING};
    use ffb_model::model::player::Player;
    use ffb_model::model::skill_def::SkillWithValue;
    use ffb_model::types::FieldCoordinate;

    fn icy(id: &str, variant: &str) -> Player {
        let mut p = Player::default();
        p.id = id.into();
        p.starting_skills.push(SkillWithValue { skill_id: SkillId::IllCarryYou, value: Some(variant.into()) });
        p
    }

    /// Grak (carrier, 10,7) with Crumbleberry (carried, 11,7) adjacent at selection.
    fn game() -> Game {
        let mut home = test_team("home", 0);
        home.players.push(icy("grak", "carrier"));
        home.players.push(icy("crumble", "carried"));
        let mut g = Game::new(home, test_team("away", 0), Rules::Bb2025);
        g.home_playing = true;
        for (id, x) in [("grak", 10), ("crumble", 11)] {
            g.field_model.set_player_coordinate(id, FieldCoordinate::new(x, 7));
            g.field_model.set_player_state(id, PlayerState::new(PS_STANDING).change_active(true));
        }
        g.acting_player.set_player("grak".into(), ffb_model::enums::PlayerAction::Move);
        let partners = UtilPlayer::find_pick_up_partners(&g, "grak");
        g.acting_player.set_initial_adjacent_partner_ids(&partners);
        g
    }

    /// 0909 UtilPlayer.findPickUpPartners :727-738: only a "carrier" finds "carried" partners.
    #[test]
    fn carrier_finds_the_adjacent_carried_partner() {
        let g = game();
        assert_eq!(UtilPlayer::find_pick_up_partners(&g, "grak"), vec!["crumble".to_string()]);
        assert!(UtilPlayer::find_pick_up_partners(&g, "crumble").is_empty());
    }

    /// StepIllCarryYou.executeStep :110-119: no choice yet -> ILL_CARRY_YOU player choice, CONTINUE.
    #[test]
    fn start_offers_the_partner() {
        let mut g = game();
        let out = StepIllCarryYou::new().start(&mut g, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
        match out.prompt {
            Some(AgentPrompt::PlayerChoice { eligible_players, reason, .. }) => {
                assert_eq!(eligible_players, vec!["crumble".to_string()]);
                assert_eq!(reason, "ILL_CARRY_YOU");
            }
            other => panic!("{other:?}"),
        }
    }

    /// :103 a partner that was not adjacent at selection is no candidate -> NEXT_STEP.
    #[test]
    fn partner_not_adjacent_at_selection_is_not_offered() {
        let mut g = game();
        g.acting_player.set_initial_adjacent_partner_ids(&[]);
        let out = StepIllCarryYou::new().start(&mut g, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    /// pickUpPartner :147-174: the partner leaves the pitch PICKED_UP with the ball, the carrier
    /// gains Break Tackle + Dodge, and ReportSkillUse(true, ILL_CARRY_YOU) is added.
    #[test]
    fn choosing_the_partner_picks_it_up() {
        let mut g = game();
        g.field_model.ball_coordinate = Some(FieldCoordinate::new(11, 7));
        g.field_model.ball_in_play = true; // UtilPlayer.hasBall needs the ball in play
        let mut step = StepIllCarryYou::new();
        step.start(&mut g, &mut GameRng::new(0));
        let out = step.handle_command(&Action::SelectPlayer { player_id: "crumble".into() }, &mut g, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(g.field_model.player_coordinate("crumble"), None);
        assert_eq!(g.field_model.player_state("crumble").unwrap().base(), PS_PICKED_UP);
        assert_eq!(g.field_model.ball_coordinate, None);
        let carried = g.field_model.carried_player.clone().unwrap();
        assert!(carried.has_ball());
        assert_eq!(carried.get_old_coordinate(), Some(FieldCoordinate::new(11, 7)));
        assert_eq!(carried.get_carrier_coordinate(), Some(FieldCoordinate::new(10, 7)));
        let grak = g.player("grak").unwrap();
        assert!(grak.has_skill(SkillId::BreakTackle) && grak.has_skill(SkillId::Dodge));
        assert!(g.report_list.has_report(ffb_model::report::report_id::ReportId::SKILL_USE));
        // the carrier moving drags the carrier coordinate (CarriedPlayerCoordinateObserver)
        g.field_model.set_player_coordinate("grak", FieldCoordinate::new(12, 8));
        assert_eq!(g.field_model.carried_player.as_ref().unwrap().get_carrier_coordinate(), Some(FieldCoordinate::new(12, 8)));
    }

    /// handleCommand :60-63: an empty choice declines with ReportSkillUse(false).
    #[test]
    fn declining_reports_and_ends() {
        let mut g = game();
        let out = StepIllCarryYou::new().handle_command(&Action::SelectPlayer { player_id: String::new() }, &mut g, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(g.field_model.carried_player.is_none());
        assert!(g.report_list.has_report(ffb_model::report::report_id::ReportId::SKILL_USE));
    }

    /// UtilServerGame.undoPickUpPartner (0909 :237-250) restores the partner and the ball.
    #[test]
    fn undo_pick_up_restores_partner() {
        let mut g = game();
        g.field_model.ball_coordinate = Some(FieldCoordinate::new(11, 7));
        let mut step = StepIllCarryYou::new();
        step.handle_command(&Action::SelectPlayer { player_id: "crumble".into() }, &mut g, &mut GameRng::new(0));
        crate::util::util_server_game::UtilServerGame::undo_pick_up_partner(&mut g, SkillId::IllCarryYou);
        assert_eq!(g.field_model.player_coordinate("crumble"), Some(FieldCoordinate::new(11, 7)));
        assert_eq!(g.field_model.player_state("crumble").unwrap().base(), PS_STANDING);
        assert_eq!(g.field_model.ball_coordinate, Some(FieldCoordinate::new(11, 7)));
        assert!(g.field_model.carried_player.is_none());
        assert!(!g.player("grak").unwrap().has_skill(SkillId::Dodge));
    }

    /// toJsonValue / initFrom (:186-200).
    #[test]
    fn json_round_trip() {
        let mut step = StepIllCarryYou::new();
        step.player_id = Some("crumble".into());
        step.end_turn = true;
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2025, &mut obj);
        assert_eq!(obj["playerId"], "crumble");
        assert_eq!(obj["endTurn"], true);
        let mut back = StepIllCarryYou::new();
        back.init_json_fields(Rules::Bb2025, &obj);
        assert_eq!(back.player_id.as_deref(), Some("crumble"));
        assert!(back.end_turn);
    }
}
