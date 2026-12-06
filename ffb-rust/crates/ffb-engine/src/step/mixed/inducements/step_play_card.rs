/// 1:1 translation of `com.fumbbl.ffb.server.step.mixed.inducements.StepPlayCard`.
///
/// Step to play a card.
///
/// Needs to be initialized with stepParameter CARD (the full `Card` object).
/// Needs to be initialized with stepParameter HOME_TEAM.
///
/// Handles CLIENT_PLAYER_CHOICE (card target selection) and CLIENT_SETUP_PLAYER
/// (illegal substitution flow) and CLIENT_END_TURN (end of illegal substitution).
///
/// Client-only concerns skipped (headless engine): `UtilServerDialog.hideDialog`.
use ffb_model::inducement::card::Card;
use ffb_model::model::game::Game;
use ffb_model::prompts::agent_prompt::AgentPrompt;
use ffb_model::util::rng::GameRng;
use ffb_model::util::util_player::UtilPlayer;
use crate::action::Action;
use crate::step::framework::{Step, StepAction, StepOutcome, StepId, StepParameter};
use crate::util::util_server_cards::UtilServerCards;

/// Java: `StepPlayCard` (mixed/inducements, BB2016 + BB2020).
#[derive(Debug, Default)]
pub struct StepPlayCard {
    /// Java: `fCard` — init parameter (mandatory).
    card: Option<Card>,
    /// Java: `fHomeTeam` — init parameter (mandatory).
    home_team: bool,
    /// Java: `fIllegalSubstitution`
    illegal_substitution: bool,
    /// Java: `fSetupPlayerId`
    setup_player_id: Option<String>,
    /// Java: `fSetupPlayerCoordinate` (the coach's view, as CLIENT_SETUP_PLAYER carries it)
    setup_player_coordinate: Option<ffb_model::types::FieldCoordinate>,

    // Transient fields (not serialized in Java)
    /// Java: `fPlayerId` (transient)
    player_id: Option<String>,
    /// Java: `fOpponentId` (transient)
    opponent_id: Option<String>,
    /// Java: `fEndCardPlaying` (transient)
    end_card_playing: bool,
}

impl StepPlayCard {
    pub fn new() -> Self { Self::default() }

    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: UtilServerDialog.hideDialog(getGameState())
        crate::util::util_server_dialog::UtilServerDialog::hide_dialog(game);
        if self.end_card_playing {
            // Java: getResult().setNextAction(StepAction.NEXT_STEP)
            return StepOutcome::next();
        }

        if self.player_id.is_some() {
            // Java: playCardOnPlayer()
            return self.play_card_on_player(game, rng);
        }

        let Some(card) = self.card.clone() else { return StepOutcome::next() };

        if card.get_target().is_played_on_player() {
            // Java: step initInducement has already checked if this card can be played.
            let allowed_players = UtilServerCards::find_allowed_players_for_card(game, &card);
            // Java: game.setDialogParameter(new DialogPlayerChoiceParameter(ownTeam.getId(),
            //   PlayerChoiceMode.CARD, allowedPlayers, null, 1)) -- show_dialog(.., false) is the same.
            let own_team_id = if self.home_team { game.team_home.id.clone() } else { game.team_away.id.clone() };
            crate::util::util_server_dialog::UtilServerDialog::show_dialog(
                game,
                ffb_model::dialog::dialog_parameter_factory::DialogParameter::PlayerChoice(
                    ffb_model::dialog::dialog_player_choice_parameter::DialogPlayerChoiceParameter {
                        team_id: Some(own_team_id),
                        player_choice_mode: Some(ffb_model::model::player_choice_mode::PlayerChoiceMode::CARD.get_name().to_string()),
                        player_ids: allowed_players.clone(),
                        descriptions: vec![],
                        max_selects: 1,
                        min_selects: 0,
                    },
                ),
                false,
            );
            return StepOutcome::cont().with_prompt(AgentPrompt::PlayerChoice {
                eligible_players: allowed_players,
                reason: "card".to_string(),
                descriptions: vec![],
            });
        }

        self.play_card_on_turn(game, rng)
    }

    fn play_card_on_turn(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let Some(card) = self.card.clone() else { return StepOutcome::next() };
        let (do_next_step, params) =
            UtilServerCards::activate_card(game, rng, &card, self.home_team, None);
        self.illegal_substitution = !do_next_step;
        let mut outcome = StepOutcome::next();
        for p in params {
            outcome = outcome.publish(p);
        }
        if do_next_step {
            outcome
        } else {
            // Java: doNextStep == false leaves next_action unset (CONTINUE by default) —
            // the illegal-substitution flow drives the rest via CLIENT_SETUP_PLAYER/CLIENT_END_TURN.
            self.illegal_substitution_prompt(game)
        }
    }

    /// The coach's ILLEGAL_SUBSTITUTION turn (the Java client's setup mode for this card).
    fn illegal_substitution_prompt(&self, game: &Game) -> StepOutcome {
        let team_id = if self.home_team { game.team_home.id.clone() } else { game.team_away.id.clone() };
        StepOutcome::cont().with_prompt(AgentPrompt::IllegalSubstitution {
            team_id,
            placed: self.setup_player_id.is_some(),
        })
    }

    fn play_card_on_player(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let Some(player_id) = self.player_id.clone() else { return StepOutcome::next() };
        if game.player(&player_id).is_none() {
            return StepOutcome::next();
        }
        let Some(card) = self.card.clone() else { return StepOutcome::next() };

        if card.requires_blockable_player_selection() {
            return self.play_card_with_blockable_player_selection(game, rng, &card, &player_id);
        }

        let (_, params) =
            UtilServerCards::activate_card(game, rng, &card, self.home_team, Some(&player_id));
        let mut outcome = StepOutcome::next();
        for p in params {
            outcome = outcome.publish(p);
        }
        outcome
    }

    /// Java: `playCardWithBlockablePlayerSelection()` — cards like Custard Pie that stun/drop an
    /// adjacent opponent chosen by the coach (or auto-selected if exactly one is eligible).
    fn play_card_with_blockable_player_selection(
        &mut self, game: &mut Game, rng: &mut GameRng, card: &Card, player_id: &str,
    ) -> StepOutcome {
        let mut outcome = StepOutcome::next();

        if self.opponent_id.is_none() {
            let player_coord = game.field_model.player_coordinate(player_id);
            let other_team = if self.home_team { &game.team_away } else { &game.team_home };
            if let Some(coord) = player_coord {
                let blockable: Vec<String> =
                    UtilPlayer::find_adjacent_blockable_players(game, other_team, coord)
                        .into_iter().cloned().collect();
                if blockable.len() == 1 {
                    self.opponent_id = Some(blockable[0].clone());
                } else {
                    let (_, params) =
                        UtilServerCards::activate_card(game, rng, card, self.home_team, Some(player_id));
                    for p in params {
                        outcome = outcome.publish(p);
                    }
                    outcome.action = StepAction::Continue;
                    return outcome.with_prompt(AgentPrompt::PlayerChoice {
                        eligible_players: blockable,
                        reason: "cardBlockablePlayer".to_string(),
                        descriptions: vec![],
                    });
                }
            }
            let (_, params) =
                UtilServerCards::activate_card(game, rng, card, self.home_team, Some(player_id));
            for p in params {
                outcome = outcome.publish(p);
            }
        }

        if let Some(opponent_id) = self.opponent_id.clone() {
            // Java :212: stunPlayer(this, opponent, ApothecaryMode.DEFENDER)
            for p in crate::step::util_server_injury::stun_player_rng(game, rng, &opponent_id, ffb_model::enums::ApothecaryMode::Defender) {
                outcome = outcome.publish(p);
            }
            // Java :213: dropPlayer(this, player, ApothecaryMode.ATTACKER)
            for p in crate::step::util_server_injury::drop_player_rng(game, rng, player_id, false, ffb_model::enums::ApothecaryMode::Attacker) {
                outcome = outcome.publish(p);
            }
            outcome
        } else {
            // Java: doNextStep stays false — wait for the CLIENT_PLAYER_CHOICE(BLOCK) reply.
            StepOutcome::cont()
        }
    }
}

impl Step for StepPlayCard {
    fn id(&self) -> StepId { StepId::PlayCard }

    /// Java `toJsonValue` (StepPlayCard.java:221-229): HOME_TEAM, CARD (`getName()`),
    /// ILLEGAL_SUBSTITUTION, SETUP_PLAYER_ID, SETUP_PLAYER_COORDINATE. The transient fields
    /// (`fPlayerId`, `fOpponentId`, `fEndCardPlaying`) are not saved.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        obj.insert("homeTeam".into(), self.home_team.into());
        obj.insert("card".into(), self.card.as_ref().map(|c| c.get_name()).into());
        obj.insert("illegalSubstitution".into(), self.illegal_substitution.into());
        obj.insert("setupPlayerId".into(), self.setup_player_id.as_deref().into());
        obj.insert("setupPlayerCoordinate".into(), step_json::coordinate(self.setup_player_coordinate));
    }

    /// Java `initFrom` (StepPlayCard.java:232-241): HOME_TEAM, CARD (the edition's
    /// `CardFactory.forName`), ILLEGAL_SUBSTITUTION, SETUP_PLAYER_ID, SETUP_PLAYER_COORDINATE.
    fn init_json_fields(&mut self, rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.home_team = j.bool("homeTeam");
        self.card = j.opt_str("card")
            .and_then(|name| ffb_model::factory::card_factory::card_in(rules, &name).ok().flatten());
        self.illegal_substitution = j.bool("illegalSubstitution");
        self.setup_player_id = j.opt_str("setupPlayerId");
        self.setup_player_coordinate = j.coordinate("setupPlayerCoordinate");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        match action {
            // Java: case CLIENT_PLAYER_CHOICE:
            //   if (PlayerChoiceMode.BLOCK == mode) fOpponentId = playerId
            //   else { fPlayerId = playerId; if (!provided(playerId)) fEndCardPlaying = true }
            Action::SelectPlayer { player_id } => {
                if player_id.is_empty() {
                    self.end_card_playing = true;
                } else {
                    self.player_id = Some(player_id.clone());
                }
            }
            // Java: case CLIENT_PLAYER_CHOICE with PlayerChoiceMode.BLOCK — opponent selection
            Action::Block { defender_id } => {
                self.opponent_id = Some(defender_id.clone());
            }
            // Java :116-123: case CLIENT_SETUP_PLAYER with illegal substitution: remember the
            // player and the square, SKIP_STEP (nothing executes until the end of the turn).
            Action::PlacePlayer { player_id, coord } => {
                if self.illegal_substitution {
                    self.setup_player_id = Some(player_id.clone());
                    self.setup_player_coordinate = Some(*coord);
                    return self.illegal_substitution_prompt(game);
                }
            }
            // Java :124-137: case CLIENT_END_TURN with illegal substitution: fEndCardPlaying; the
            // set-up player (when both id and square are given) gets ILLEGALLY_SUBSTITUTED and is
            // placed by `UtilServerSetup.setupPlayer`; the turn mode goes back to REGULAR.
            Action::EndTurn => {
                if self.illegal_substitution {
                    self.end_card_playing = true;
                    if let (Some(pid), Some(coord)) = (self.setup_player_id.clone(), self.setup_player_coordinate) {
                        if game.player(&pid).is_some() {
                            let _ = ffb_model::model::change::model_change_processor::java_add_card_effect(
                                game, Some(pid.as_str()), Some(ffb_model::enums::CardEffect::IllegallySubstituted));
                            crate::util::util_server_setup::UtilServerSetup::setup_player(game, &pid, coord);
                        }
                    }
                    self.setup_player_id = None;
                    self.setup_player_coordinate = None;
                    self.illegal_substitution = false;
                    game.set_turn_mode(ffb_model::enums::TurnMode::Regular);
                }
            }
            _ => {}
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::CardId(v) => { self.card = v.clone(); true }
            StepParameter::HomeTeam(v) => { self.home_team = *v; true }
            _ => false,
        }
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{StepAction, test_team};
    use ffb_model::enums::{PlayerGender, PlayerState, PlayerType, Rules, PS_PRONE, PS_STANDING, PS_STUNNED};
    use crate::step::framework::CatchScatterThrowInMode;
    use ffb_model::inducement::card_target::CardTarget;
    use ffb_model::model::player::Player;
    use ffb_model::report::report_id::ReportId;
    use ffb_model::types::FieldCoordinate;
    use ffb_model::util::rng::GameRng;

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025)
    }

    fn add_player(game: &mut Game, home: bool, id: &str, coord: FieldCoordinate) {
        let player = Player {
            id: id.into(), name: id.into(), nr: 1, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        };
        if home { game.team_home.players.push(player); } else { game.team_away.players.push(player); }
        game.field_model.set_player_coordinate(id, coord);
        game.field_model.set_player_state(id, PlayerState::new(PS_STANDING));
    }

    #[test]
    fn start_returns_next_by_default() {
        let mut step = StepPlayCard::new();
        let mut game = make_game();
        let mut rng = GameRng::new(0);
        let out = step.start(&mut game, &mut rng);
        assert_eq!(out.action, StepAction::NextStep);
    }

    /// Java StepPlayCard :116-137 with Illegal Substitution: the card waits in TurnMode
    /// ILLEGAL_SUBSTITUTION; CLIENT_SETUP_PLAYER only remembers the player and square
    /// (SKIP_STEP); CLIENT_END_TURN gives the player ILLEGALLY_SUBSTITUTED, sets him up
    /// (`UtilServerSetup.setupPlayer`), restores REGULAR and ends the card.
    #[test]
    fn illegal_substitution_sets_up_the_reserve_at_the_end_of_the_turn() {
        use ffb_model::enums::{CardEffect, PS_RESERVE, TurnMode};
        let mut game = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2016);
        add_player(&mut game, true, "sub", FieldCoordinate::new(-1, 0));
        game.field_model.set_player_state("sub", PlayerState::new(PS_RESERVE));
        game.home_playing = true;
        game.turn_data_home.inducement_set.add_available_card("Illegal Substitution");
        let card = ffb_model::factory::card_factory::card_in(game.rules, "Illegal Substitution").unwrap().unwrap();
        let mut step = StepPlayCard::new();
        step.set_parameter(&StepParameter::CardId(Some(card)));
        step.set_parameter(&StepParameter::HomeTeam(true));
        let mut rng = GameRng::new(0);
        let out = step.start(&mut game, &mut rng);
        assert_eq!(out.action, StepAction::Continue);
        assert_eq!(game.turn_mode, TurnMode::IllegalSubstitution);
        assert!(matches!(out.prompt, Some(AgentPrompt::IllegalSubstitution { placed: false, .. })));
        let square = FieldCoordinate::new(0, 3);
        let out = step.handle_command(&Action::PlacePlayer { player_id: "sub".into(), coord: square }, &mut game, &mut rng);
        assert!(matches!(out.prompt, Some(AgentPrompt::IllegalSubstitution { placed: true, .. })));
        assert_ne!(game.field_model.player_coordinate("sub"), Some(square), "nothing happens before the end of the turn");
        let out = step.handle_command(&Action::EndTurn, &mut game, &mut rng);
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(game.turn_mode, TurnMode::Regular);
        assert_eq!(game.field_model.player_coordinate("sub"), Some(square));
        assert!(game.field_model.has_card_effect("sub", CardEffect::IllegallySubstituted));
    }

    #[test]
    fn end_card_playing_flag_causes_next_step() {
        let mut step = StepPlayCard::new();
        step.end_card_playing = true;
        let mut game = make_game();
        let mut rng = GameRng::new(0);
        let out = step.start(&mut game, &mut rng);
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn set_parameter_card_id() {
        let mut step = StepPlayCard::new();
        let card = Card::new("Pit Trap", Some("PIT_TRAP"));
        step.set_parameter(&StepParameter::CardId(Some(card.clone())));
        assert_eq!(step.card.as_ref().map(|c| c.get_name()), Some(card.get_name()));
    }

    #[test]
    fn set_parameter_home_team() {
        let mut step = StepPlayCard::new();
        step.set_parameter(&StepParameter::HomeTeam(true));
        assert!(step.home_team);
    }

    #[test]
    fn handle_select_player_empty_id_ends_card_playing() {
        let mut step = StepPlayCard::new();
        let mut game = make_game();
        let mut rng = GameRng::new(0);
        step.handle_command(
            &Action::SelectPlayer { player_id: "".into() },
            &mut game, &mut rng,
        );
        assert!(step.end_card_playing);
    }

    #[test]
    fn handle_select_player_stores_id() {
        let mut step = StepPlayCard::new();
        let mut game = make_game();
        let mut rng = GameRng::new(0);
        step.handle_command(
            &Action::SelectPlayer { player_id: "p1".into() },
            &mut game, &mut rng,
        );
        assert_eq!(step.player_id.as_deref(), Some("p1"));
    }

    #[test]
    fn handle_end_turn_with_illegal_substitution_ends_card_playing() {
        let mut step = StepPlayCard::new();
        step.illegal_substitution = true;
        let mut game = make_game();
        let mut rng = GameRng::new(0);
        step.handle_command(&Action::EndTurn, &mut game, &mut rng);
        assert!(step.end_card_playing);
        assert!(!step.illegal_substitution);
    }

    /// Regression test: Java's `CLIENT_END_TURN` illegal-substitution branch calls
    /// `game.setTurnMode(TurnMode.REGULAR)` — the only place in `StepPlayCard` that reverts
    /// the `TurnMode::IllegalSubstitution` mode set when the Illegal Substitution card was
    /// played. A prior translation never reset it, so the engine's turn mode got stuck at
    /// `IllegalSubstitution` for the rest of the game after playing this card.
    #[test]
    fn handle_end_turn_with_illegal_substitution_resets_turn_mode_to_regular() {
        let mut step = StepPlayCard::new();
        step.illegal_substitution = true;
        let mut game = make_game();
        game.set_turn_mode(ffb_model::enums::TurnMode::IllegalSubstitution);
        let mut rng = GameRng::new(0);
        step.handle_command(&Action::EndTurn, &mut game, &mut rng);
        assert_eq!(game.turn_mode, ffb_model::enums::TurnMode::Regular);
    }

    /// Without an active illegal substitution, CLIENT_END_TURN must not touch turn_mode.
    #[test]
    fn handle_end_turn_without_illegal_substitution_leaves_turn_mode_untouched() {
        let mut step = StepPlayCard::new();
        step.illegal_substitution = false;
        let mut game = make_game();
        game.set_turn_mode(ffb_model::enums::TurnMode::Setup);
        let mut rng = GameRng::new(0);
        step.handle_command(&Action::EndTurn, &mut game, &mut rng);
        assert_eq!(game.turn_mode, ffb_model::enums::TurnMode::Setup);
    }

    // ── Card activation / target routing (Phase AAU) ────────────────────────────

    #[test]
    fn turn_targeted_card_activates_immediately_and_reports() {
        let mut game = make_game();
        let mut step = StepPlayCard::new();
        step.card = Some(Card::new("Blackmail", Some("UNKNOWN_KEY")).with_target(CardTarget::TURN));
        step.home_team = true;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(game.report_list.has_report(ReportId::PLAY_CARD));
        assert!(game.turn_data_home.inducement_set.is_active("Blackmail"));
    }

    #[test]
    fn player_targeted_card_prompts_for_a_player_choice() {
        let mut game = make_game();
        add_player(&mut game, true, "p1", FieldCoordinate::new(5, 5));
        game.turn_data_home.inducement_set.add_available_card("Pit Trap");
        let mut step = StepPlayCard::new();
        step.card = Some(Card::new("Pit Trap", Some("PIT_TRAP")).with_target(CardTarget::OWN_PLAYER));
        step.home_team = true;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
        match out.prompt {
            Some(AgentPrompt::PlayerChoice { eligible_players, .. }) => {
                assert!(eligible_players.contains(&"p1".to_string()));
            }
            other => panic!("expected PlayerChoice prompt, got {other:?}"),
        }
    }

    #[test]
    fn blockable_player_selection_stun_publishes_ball_scatter() {
        // Java: playCardWithBlockablePlayerSelection publishes stunPlayer's returned
        // StepParameters (line: publishParameters(UtilServerInjury.stunPlayer(...))) — a
        // stunned ball carrier scatters the ball, previously silently dropped since
        // stun_player returned nothing.
        let mut game = make_game();
        add_player(&mut game, true, "p1", FieldCoordinate::new(5, 5));
        add_player(&mut game, false, "p2", FieldCoordinate::new(6, 5));
        game.field_model.ball_coordinate = Some(FieldCoordinate::new(6, 5));
        game.field_model.ball_in_play = true;
        let mut step = StepPlayCard::new();
        step.card = Some(
            Card::new("Custard Pie", Some("CUSTARD_PIE"))
                .with_target(CardTarget::OPPOSING_PLAYER)
                .with_requires_blockable_player_selection(true),
        );
        step.home_team = true;
        step.player_id = Some("p1".into());
        step.opponent_id = Some("p2".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(out.published.iter().any(|p| matches!(
            p,
            StepParameter::CatchScatterThrowInMode(CatchScatterThrowInMode::ScatterBall)
        )));
        assert_eq!(game.field_model.player_state("p2").unwrap().base(), PS_STUNNED);
    }

    #[test]
    fn blockable_player_selection_with_multiple_candidates_keeps_activation_params() {
        // Java: playCardWithBlockablePlayerSelection() calls UtilServerCards.activateCard(...)
        // *before* checking whether fOpponentId is provided — its side effects (report,
        // publishParameters from the card handler's activate()) always land on the shared
        // step Result, dialog-or-not. The Rust translation previously discarded the locally
        // accumulated `outcome` (built from activate_card's returned params) by returning a
        // brand-new `StepOutcome::cont().with_prompt(...)` instead of `outcome.with_prompt(...)`
        // when more than one blockable player is found — silently dropping activate_card's
        // published params in exactly that branch.
        let mut game = make_game();
        add_player(&mut game, true, "p1", FieldCoordinate::new(5, 5));
        add_player(&mut game, false, "p2", FieldCoordinate::new(6, 5));
        add_player(&mut game, false, "p3", FieldCoordinate::new(4, 5));
        game.field_model.ball_coordinate = Some(FieldCoordinate::new(5, 5));
        game.field_model.ball_in_play = true;
        let mut step = StepPlayCard::new();
        // Pit Trap's handler is the one with real activation_parameters (dropPlayer, which
        // scatters the ball off a carrier) — reused here purely to exercise the plumbing;
        // `requires_blockable_player_selection` is attached artificially since the real Pit
        // Trap card doesn't normally carry it.
        step.card = Some(
            Card::new("Pit Trap", Some("PIT_TRAP"))
                .with_target(CardTarget::OPPOSING_PLAYER)
                .with_requires_blockable_player_selection(true),
        );
        step.home_team = true;
        step.player_id = Some("p1".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
        assert!(matches!(out.prompt, Some(AgentPrompt::PlayerChoice { .. })));
        assert!(out.published.iter().any(|p| matches!(
            p,
            StepParameter::CatchScatterThrowInMode(CatchScatterThrowInMode::ScatterBall)
        )));
        assert!(game.report_list.has_report(ReportId::PLAY_CARD));
    }

    #[test]
    fn selecting_a_player_activates_pit_trap_and_drops_them() {
        let mut game = make_game();
        add_player(&mut game, true, "p1", FieldCoordinate::new(5, 5));
        let mut step = StepPlayCard::new();
        step.card = Some(Card::new("Pit Trap", Some("PIT_TRAP")).with_target(CardTarget::OWN_PLAYER));
        step.home_team = true;
        step.start(&mut game, &mut GameRng::new(0));
        let out = step.handle_command(
            &Action::SelectPlayer { player_id: "p1".into() },
            &mut game, &mut GameRng::new(0),
        );
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(game.field_model.player_state("p1").unwrap().base(), PS_PRONE);
        assert!(game.turn_data_home.inducement_set.is_active("Pit Trap"));
    }

    #[test]
    fn play_card_on_turn_publishes_handler_activation_parameters() {
        let mut game = make_game();
        add_player(&mut game, true, "p1", FieldCoordinate::new(5, 5));
        // A turn-targeted card with the PIT_TRAP handler key is unusual in practice (Pit Trap is
        // normally player-targeted) but exercises play_card_on_turn -> activate_card ->
        // activation_parameters plumbing directly, with an empty player_id (no target selected).
        let mut step = StepPlayCard::new();
        step.card = Some(Card::new("Pit Trap", Some("PIT_TRAP")));
        step.home_team = true;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        // drop_player with an empty/unknown player id is a no-op (no such player), so no params —
        // this test only asserts the plumbing doesn't panic and the card still activates.
        assert!(game.turn_data_home.inducement_set.is_active("Pit Trap"));
    }

    #[test]
    fn json_round_trip_card_and_setup_player() {
        // Java StepPlayCard.toJsonValue :223-227.
        let card = ffb_model::factory::card_factory::card_in(Rules::Bb2016, "Illegal Substitution").unwrap().unwrap();
        let mut step = StepPlayCard::new();
        step.home_team = true;
        step.card = Some(card);
        step.illegal_substitution = true;
        step.setup_player_id = Some("sub".into());
        step.setup_player_coordinate = Some(FieldCoordinate::new(0, 3));
        step.player_id = Some("transient".into());
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2016, &mut obj);
        assert_eq!(obj.len(), 5);
        assert_eq!(obj["homeTeam"], serde_json::Value::from(true));
        assert_eq!(obj["card"], serde_json::Value::from("Illegal Substitution"));
        assert_eq!(obj["illegalSubstitution"], serde_json::Value::from(true));
        assert_eq!(obj["setupPlayerId"], serde_json::Value::from("sub"));
        assert_eq!(obj["setupPlayerCoordinate"], serde_json::json!([0, 3]));
        // Java initFrom :235-239.
        let mut back = StepPlayCard::new();
        back.init_json_fields(Rules::Bb2016, &obj);
        assert!(back.home_team);
        assert_eq!(back.card.as_ref().map(|c| c.get_name()), Some("Illegal Substitution"));
        assert!(back.illegal_substitution);
        assert_eq!(back.setup_player_id.as_deref(), Some("sub"));
        assert_eq!(back.setup_player_coordinate, Some(FieldCoordinate::new(0, 3)));
        assert_eq!(back.player_id, None);
    }
}
