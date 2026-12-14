use ffb_model::enums::SkillId;
use ffb_model::model::game::Game;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};

/// Initializes the foul sequence: validates target, sets defender, increments foul counter.
/// Handles CLIENT_END_TURN and CLIENT_ACTING_PLAYER before a foul target is selected.
/// Mirrors Java `com.fumbbl.ffb.server.step.bb2025.foul.StepInitFouling`.
pub struct StepInitFouling {
    pub goto_label_on_end: String,
    pub foul_defender_id: Option<String>,
    pub end_turn: bool,
    pub end_player_action: bool,
    pub using_chainsaw: bool,
}

impl StepInitFouling {
    pub fn new(goto_label_on_end: String) -> Self {
        Self {
            goto_label_on_end,
            foul_defender_id: None,
            end_turn: false,
            end_player_action: false,
            using_chainsaw: false,
        }
    }

    pub fn with_defender(mut self, defender_id: String) -> Self {
        self.foul_defender_id = Some(defender_id);
        self
    }
}

impl Step for StepInitFouling {
    fn id(&self) -> StepId { StepId::InitFouling }

    /// Java `toJsonValue` (bb2025/foul/StepInitFouling.java:160-168): the flags are primitive
    /// booleans, FOUL_DEFENDER_ID a String (null when unset).
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        obj.insert("gotoLabelOnEnd".into(), step_json::label(&self.goto_label_on_end));
        obj.insert("foulDefenderId".into(), self.foul_defender_id.as_deref().into());
        obj.insert("endTurn".into(), self.end_turn.into());
        obj.insert("endPlayerAction".into(), self.end_player_action.into());
        obj.insert("usingChainsaw".into(), self.using_chainsaw.into());
    }

    /// Java `initFrom` (bb2025/foul/StepInitFouling.java:171-180).
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.goto_label_on_end = j.label("gotoLabelOnEnd");
        self.foul_defender_id = j.opt_str("foulDefenderId");
        self.end_turn = j.bool("endTurn");
        self.end_player_action = j.bool("endPlayerAction");
        self.using_chainsaw = j.bool("usingChainsaw");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        match action {
            Action::EndTurn => {
                self.end_turn = true;
            }
            Action::Foul { target_id } => {
                self.foul_defender_id = Some(target_id.clone());
            }
            // Java :93-99 with the GUI's usingChainsaw.
            Action::FoulWithChainsaw { target_id } => {
                self.foul_defender_id = Some(target_id.clone());
                self.using_chainsaw = true;
            }
            // Java CLIENT_ACTING_PLAYER :101-110: with a player id `changePlayerAction(id,
            // action, isJumping())`, without one `fEndPlayerAction = true`; EXECUTE_STEP.
            Action::ChangePlayerAction { player_id, player_action, jumping } => {
                // Upstream 49b73d029 (§U1.5 TURN_ACTION_LIMIT): SKIP_STEP when the action is not
                // available this turn.
                if !crate::util::turn_action_limit_service::TurnActionLimitService::allows(game, Some(player_id), Some(*player_action)) {
                    return StepOutcome::cont();
                }
                crate::step::util_server_steps::change_player_action(game, player_id, *player_action, *jumping);
            }
            Action::EndPlayerAction => {
                self.end_player_action = true;
            }
            _ => {}
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        // Java init(): GOTO_LABEL_ON_END (mandatory), FOUL_DEFENDER_ID, USING_CHAINSAW
        match param {
            StepParameter::GotoLabelOnEnd(v) => { self.goto_label_on_end = v.clone(); true }
            StepParameter::FoulDefenderId(v) => { self.foul_defender_id = Some(v.clone()); true }
            StepParameter::UsingChainsaw(v) => { self.using_chainsaw = *v; true }
            _ => false,
        }
    }
}

impl StepInitFouling {
    fn execute_step(&mut self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        if self.end_turn {
            let label = self.goto_label_on_end.clone();
            return StepOutcome::goto(&label)
                .publish(StepParameter::EndTurn(true))
                .publish(StepParameter::CheckForgo(true));
        }
        if self.end_player_action {
            let label = self.goto_label_on_end.clone();
            return StepOutcome::goto(&label)
                .publish(StepParameter::EndPlayerAction(true));
        }

        let fouler_id = match game.acting_player.player_id.clone() {
            Some(id) => id,
            None => return StepOutcome::cont(),
        };
        let foul_defender_id = match self.foul_defender_id.clone() {
            Some(id) => id,
            None => return StepOutcome::cont(),
        };

        let fouler_player = game.team_home.players.iter()
            .chain(game.team_away.players.iter())
            .find(|p| p.id == fouler_id)
            .cloned();

        let defender_exists = game.team_home.players.iter()
            .chain(game.team_away.players.iter())
            .any(|p| p.id == foul_defender_id);

        // Java: !foulDefender.hasSkillProperty(NamedProperties.preventBeingFouled)
        let defender_prevents_fouling = game.team_home.players.iter()
            .chain(game.team_away.players.iter())
            .find(|p| p.id == foul_defender_id)
            .map(|p| p.has_skill_property(NamedProperties::PREVENT_BEING_FOULED))
            .unwrap_or(false);

        // Java :139-140: any miss sets no next action, so the step waits (CONTINUE).
        if game.acting_player.has_fouled || !defender_exists || defender_prevents_fouling {
            return StepOutcome::cont();
        }

        // Java :141 `game.setDefenderId(fFoulDefenderId)` (StepFoul reads `game.getDefender()`).
        game.defender_id = Some(foul_defender_id.clone());
        game.acting_player.has_fouled = true;
        game.turn_data_mut().turn_started = true;
        game.concession_possible = false;

        // Increment foul count in game result.
        let home_has_fouler = game.team_home.players.iter().any(|p| p.id == fouler_id);
        let results = if home_has_fouler {
            &mut game.game_result.home.player_results
        } else {
            &mut game.game_result.away.player_results
        };
        results.entry(fouler_id.clone()).or_default().fouls += 1;

        // SneakiestOfTheLot (NamedProperties.allowsAdditionalFoul) exempts from foul_used.
        let has_additional_foul = fouler_player
            .as_ref()
            .map(|p| p.has_skill(SkillId::SneakiestOfTheLot))
            .unwrap_or(false);
        if !has_additional_foul {
            game.turn_data_mut().foul_used = true;
        }

        StepOutcome::next()
            .publish(StepParameter::UsingChainsaw(self.using_chainsaw))
            .publish(StepParameter::BlockDefenderId(foul_defender_id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::StepAction;
    use ffb_model::enums::{Rules, PlayerType, PlayerGender};
    use ffb_model::model::player::Player;

    fn make_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        Game::new(home, away, Rules::Bb2025)
    }

    fn bare_player(id: &str) -> Player {
        Player {
            id: id.into(),
            name: id.into(),
            nr: 0,
            position_id: "lineman".into(),
            player_type: PlayerType::Regular,
            gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 3, armour: 8,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![],
            current_spps: 0, career_spps: 0,
            race: None,
            is_big_guy: false,
            ..Default::default()
        }
    }

    // 1. EndTurn path → GotoLabel with EndTurn + CheckForgo published
    #[test]
    fn end_turn_goto_label() {
        let mut game = make_game();
        let mut step = StepInitFouling::new("endLabel".into());
        let out = step.handle_command(&Action::EndTurn, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("endLabel"));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::EndTurn(true))));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::CheckForgo(true))));
    }

    // Java :106-109: CLIENT_ACTING_PLAYER without a player id -> fEndPlayerAction, EXECUTE_STEP.
    #[test]
    fn a_deselect_ends_the_player_action() {
        let mut game = make_game();
        let mut step = StepInitFouling::new("endLabel".into());
        let out = step.handle_command(&Action::EndPlayerAction, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("endLabel"));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::EndPlayerAction(true))));
    }

    // 2. Java :137-154: without an acting player or a foul defender no next action is set, so
    //    the step waits (CONTINUE) for CLIENT_FOUL / CLIENT_ACTING_PLAYER. Rust went on with
    //    NEXT_STEP and ran the foul sequence with no victim when the GUI moved a FOUL-declared
    //    player next to his target (FUMBBL 1963638 tape command 242-243).
    #[test]
    fn no_acting_player_waits() {
        let mut game = make_game();
        let mut step = StepInitFouling::new("end".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
    }

    #[test]
    fn no_foul_defender_waits_for_the_foul_command() {
        let mut game = make_game();
        game.team_home.players.push(bare_player("fouler1"));
        game.acting_player.player_id = Some("fouler1".into());
        let mut step = StepInitFouling::new("end".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
        assert!(out.published.is_empty());
    }

    // 3. Valid foul: acting player + defender present → NextStep, publishes BlockDefenderId
    #[test]
    fn valid_foul_publishes_defender_id() {
        let mut game = make_game();
        game.team_home.players.push(bare_player("fouler1"));
        game.team_away.players.push(bare_player("defender1"));
        game.acting_player.player_id = Some("fouler1".into());

        let mut step = StepInitFouling::new("end".into()).with_defender("defender1".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::BlockDefenderId(id) if id == "defender1")));
    }

    // 4. Valid foul increments foul counter in game_result
    #[test]
    fn valid_foul_increments_foul_count() {
        let mut game = make_game();
        game.team_home.players.push(bare_player("fouler2"));
        game.team_away.players.push(bare_player("defender2"));
        game.acting_player.player_id = Some("fouler2".into());

        let mut step = StepInitFouling::new("end".into()).with_defender("defender2".into());
        step.start(&mut game, &mut GameRng::new(0));
        let fouls = game.game_result.home.player_results
            .get("fouler2").map(|r| r.fouls).unwrap_or(0);
        assert_eq!(fouls, 1);
    }

    // No Java addReport calls in StepInitFouling — verify the step produces no spurious reports.
    #[test]
    fn no_reports_emitted_on_valid_foul() {
        let mut game = make_game();
        game.team_home.players.push(bare_player("f1"));
        game.team_away.players.push(bare_player("d1"));
        game.acting_player.player_id = Some("f1".into());
        let mut step = StepInitFouling::new("end".into()).with_defender("d1".into());
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(game.report_list.size(), 0, "StepInitFouling must not emit any reports");
    }

    #[test]
    fn no_reports_emitted_on_end_turn() {
        let mut game = make_game();
        let mut step = StepInitFouling::new("end".into());
        step.handle_command(&Action::EndTurn, &mut game, &mut GameRng::new(0));
        assert_eq!(game.report_list.size(), 0, "StepInitFouling end_turn path must not emit any reports");
    }

    // 5. Foul command sets defender then resolves
    #[test]
    fn foul_command_sets_defender_and_resolves() {
        let mut game = make_game();
        game.team_home.players.push(bare_player("fouler3"));
        game.team_away.players.push(bare_player("defender3"));
        game.acting_player.player_id = Some("fouler3".into());

        let mut step = StepInitFouling::new("end".into());
        let action = Action::Foul { target_id: "defender3".into() };
        let out = step.handle_command(&action, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::BlockDefenderId(id) if id == "defender3")));
    }

    /// Java `bb2025/foul/StepInitFouling.java` :141: `game.setDefenderId(fFoulDefenderId)` -- the
    /// GAME's defender, which StepFoul reads (`game.getDefender()`). The port set a Rust-only
    /// `ActingPlayer.defender_id` instead (U6.3), so a GUI foul (CLIENT_FOUL, which declares no
    /// defender beforehand) reached StepFoul with whatever defender an earlier step had left.
    #[test]
    fn the_foul_sets_the_games_defender() {
        let mut game = make_game();
        game.team_home.players.push(bare_player("fouler4"));
        game.team_away.players.push(bare_player("defender4"));
        game.acting_player.player_id = Some("fouler4".into());
        game.defender_id = Some("stale".into());
        let mut step = StepInitFouling::new("end".into());
        step.handle_command(&Action::Foul { target_id: "defender4".into() }, &mut game, &mut GameRng::new(0));
        assert_eq!(game.defender_id.as_deref(), Some("defender4"));
    }

    /// Java StepInitFouling.toJsonValue (:160-168) / initFrom (:171-180).
    #[test]
    fn json_round_trip_matches_java_keys() {
        let mut step = StepInitFouling::new("END_SELECTING".into()).with_defender("d1".into());
        step.end_turn = true;
        step.end_player_action = true;
        step.using_chainsaw = true;
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2025, &mut obj);
        assert_eq!(obj["gotoLabelOnEnd"], "endSelecting");
        assert_eq!(obj["foulDefenderId"], "d1");
        assert_eq!(obj["endTurn"], true);
        assert_eq!(obj["endPlayerAction"], true);
        assert_eq!(obj["usingChainsaw"], true);
        let mut back = StepInitFouling::new(String::new());
        back.init_json_fields(Rules::Bb2025, &obj);
        assert_eq!(back.goto_label_on_end, "END_SELECTING");
        assert_eq!(back.foul_defender_id.as_deref(), Some("d1"));
        assert!(back.end_turn && back.end_player_action && back.using_chainsaw);
    }
}
