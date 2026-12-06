use ffb_model::enums::InducementPhase;
use ffb_model::inducement::usage::Usage;
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};

/// Initializes the inducement sequence: checks which inducements can be used at the given
/// phase, shows the use-inducement dialog, then routes the chosen type to the Wizard sequence,
/// the Weather Mage step or the Throw a Rock sequence (§Q3.2).
/// Mirrors Java `com.fumbbl.ffb.server.step.bb2016.StepInitInducement`.
/// (R4.2: this file was rebuilt from the port of `com.fumbbl.ffb.server.step.bb2025.inducements.StepInitInducement` with its
/// edition gates resolved for BB2016; docs/FINISH_BACKLOG.md says which twins were then read against Java.)
pub struct StepInitInducement {
    /// Java: fInducementPhase (init param)
    pub inducement_phase: Option<InducementPhase>,
    /// Java: fHomeTeam (init param)
    pub home_team: bool,
    /// Java: fInducementType (InducementType) — stored as name until InducementType is ported
    pub inducement_type: Option<String>,
    /// Java: fCard -- the card named by CLIENT_USE_INDUCEMENT.
    pub card: Option<ffb_model::inducement::card::Card>,
    /// Java: fEndInducementPhase (transient)
    pub end_inducement_phase: bool,
    /// Java: fTouchdownOrEndOfHalf (transient)
    pub touchdown_or_end_of_half: bool,
}

impl StepInitInducement {
    pub fn new(inducement_phase: InducementPhase, home_team: bool) -> Self {
        Self {
            inducement_phase: Some(inducement_phase),
            home_team,
            inducement_type: None,
            card: None,
            end_inducement_phase: false,
            touchdown_or_end_of_half: false,
        }
    }
}

impl Default for StepInitInducement {
    fn default() -> Self {
        Self {
            inducement_phase: None,
            home_team: false,
            inducement_type: None,
            card: None,
            end_inducement_phase: false,
            touchdown_or_end_of_half: false,
        }
    }
}

impl Step for StepInitInducement {
    fn id(&self) -> StepId { StepId::InitInducement }

    /// Java `bb2016.StepInitInducement.toJsonValue` (:192-199): INDUCEMENT_PHASE, HOME_TEAM,
    /// INDUCEMENT_TYPE and CARD (both `JsonEnumWithNameOption`: the name). The transient
    /// fEndInducementPhase / fTouchdownOrEndOfHalf are not written.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        obj.insert("inducementPhase".into(), self.inducement_phase.map(|p| p.name()).into());
        obj.insert("homeTeam".into(), self.home_team.into());
        obj.insert("inducementType".into(), self.inducement_type.as_deref().into());
        obj.insert("card".into(), self.card.as_ref().map(|c| c.get_name()).into());
    }

    /// Java `initFrom` (:202-210), the same keys; CARD resolves through the edition's CardFactory.
    fn init_json_fields(&mut self, rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.inducement_phase = j.opt_str("inducementPhase").and_then(|p| InducementPhase::from_name(&p));
        self.home_team = j.bool("homeTeam");
        self.inducement_type = j.opt_str("inducementType");
        self.card = j.opt_str("card")
            .and_then(|name| ffb_model::factory::card_factory::card_in(rules, &name).ok().flatten());
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: CLIENT_USE_INDUCEMENT — `fInducementType = command.getInducementType(); fCard =
        // command.getCard(); fEndInducementPhase = fInducementType == null && fCard == null`. The
        // agents' decline (Acknowledge) is Java's null type and null card.
        if let Action::UseInducement { inducement_type, card_id, .. } = action {
            self.inducement_type = inducement_type.clone();
            self.card = card_id.as_deref()
                .and_then(|name| ffb_model::factory::card_factory::card_in(game.rules, name).ok().flatten());
        } else {
            self.inducement_type = None;
            self.card = None;
        }
        self.end_inducement_phase = self.inducement_type.is_none() && self.card.is_none();
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::InducementPhase(v) => { self.inducement_phase = Some(*v); true }
            StepParameter::HomeTeam(v) => { self.home_team = *v; true }
            _ => false,
        }
    }
}

impl StepInitInducement {
    fn execute_step(&mut self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        let phase = match self.inducement_phase {
            Some(p) => p,
            None => return StepOutcome::next(),
        };
        if self.end_inducement_phase {
            return self.leave_step(phase, true);
        }
        if self.card.is_none() && self.inducement_type.is_none() {
            // Java: fTouchdownOrEndOfHalf = UtilServerSteps.checkTouchdown(getGameState())
            self.touchdown_or_end_of_half = crate::step::util_server_steps::check_touchdown(game);
            // Java :130-131: findPlayableCards() before findUseableInducements().
            let playable = self.find_playable_cards(game, phase);
            let useable = self.find_useable_inducements(game, phase);
            if useable.is_empty() && playable.is_empty() {
                return self.leave_step(phase, true);
            }
            // Java: game.setDialogParameter(new DialogUseInducementParameter(teamId, useable,
            // playableCards)).
            let team_id = if self.home_team { game.team_home.id.clone() } else { game.team_away.id.clone() };
            crate::util::util_server_dialog::UtilServerDialog::show_dialog(
                game,
                ffb_model::dialog::dialog_parameter_factory::DialogParameter::UseInducement(
                    ffb_model::dialog::dialog_use_inducement_parameter::DialogUseInducementParameter {
                        team_id: Some(team_id.clone()),
                        inducement_types: useable.iter().cloned().map(Some).collect(),
                        cards: playable.iter().cloned().map(Some).collect(),
                        player_id: None,
                    },
                ),
                false,
            );
            return StepOutcome::cont().with_prompt(ffb_model::prompts::AgentPrompt::UseInducement {
                team_id,
                inducement_types: useable,
                cards: playable,
            });
        }
        let usages = self.inducement_type.as_deref()
            .and_then(|t| ffb_model::factory::inducement_type_factory::for_name_in(game.rules, t))
            .map(|t| t.usages)
            .unwrap_or_default();
        if usages.contains(&Usage::SPELL) {
            // Java: Wizard.pushSequence(...); leaveStep(false)
            let seq = crate::step::generator::common::wizard::Wizard::build_sequence();
            self.leave_step(phase, false).push_seq(seq)
        } else if let Some(card) = self.card.clone() {
            // Java :142-145: Card.pushSequence(new SequenceParams(gameState, fCard, fHomeTeam));
            // leaveStep(false).
            let seq = crate::step::generator::mixed::card::Card::build_sequence(
                &crate::step::generator::mixed::card::CardParams { card_id: Some(card), home_team: self.home_team });
            self.leave_step(phase, false).push_seq(seq)
        } else {
            self.leave_step(phase, true)
        }
    }

    /// Java `findPlayableCards()` (:171-187): each available card of the team that is played on
    /// the turn or has an allowed player, offered when one of its phases is this window (and an
    /// END_OF_OWN_TURN card not after a touchdown or at the end of a half). Java collects into a
    /// HashSet; the names are sorted here, as `find_useable_inducements` sorts its types.
    fn find_playable_cards(&self, game: &Game, phase: InducementPhase) -> Vec<String> {
        let names: Vec<String> = {
            let set = if self.home_team { &game.turn_data_home.inducement_set } else { &game.turn_data_away.inducement_set };
            set.get_available_cards().into_iter().map(str::to_string).collect()
        };
        let mut playable: Vec<String> = names.into_iter()
            .filter_map(|name| ffb_model::factory::card_factory::card_in(game.rules, &name).ok().flatten())
            .filter(|card| {
                let on_player_ok = !card.get_target().is_played_on_player()
                    || !crate::util::util_server_cards::UtilServerCards::find_allowed_players_for_card(game, card).is_empty();
                on_player_ok && card.get_phases().iter().any(|p| *p == phase
                    && (!self.touchdown_or_end_of_half || *p != InducementPhase::EndOfOwnTurn))
            })
            .map(|card| card.name)
            .collect();
        playable.sort();
        playable.dedup();
        playable
    }

    /// Java `leaveStep(boolean pEndInducementPhase)`.
    fn leave_step(&self, phase: InducementPhase, end_inducement_phase: bool) -> StepOutcome {
        StepOutcome::next()
            .publish(StepParameter::EndInducementPhase(end_inducement_phase))
            .publish(StepParameter::HomeTeam(self.home_team))
            .publish(StepParameter::InducementPhase(phase))
    }

    /// Java `findUseableInducements()`, sorted by name (Java collects into a HashSet). Its side
    /// effects are load-bearing: the END_OF_OWN/OPPONENT_TURN windows set BETWEEN_TURNS, and the
    /// END_OF_OPPONENT_TURN window hands home_playing to the window's own team (dropping them
    /// collapsed the three-flip turn-handover chain into a double flip).
    fn find_useable_inducements(&self, game: &mut Game, phase: InducementPhase) -> Vec<String> {
        // Java: availableTypes = the SPELL inducements with uses left.
        let spells: Vec<String> = {
            let turn_data = if self.home_team { &game.turn_data_home } else { &game.turn_data_away };
            let set = &turn_data.inducement_set;
            set.get_inducements().into_iter()
                .filter(|i| i.has_usage(Usage::SPELL) && set.has_uses_left(&i.type_id))
                .map(|i| i.type_id)
                .collect()
        };
        // Not in Java's step: the END_OF_OPPONENT_TURN window hands `home_playing` to the window's
        // own team. This is Rust's turn-handover chain (Java flips the side in StepEndTurn);
        // dropping it collapses the three-flip chain into a double flip.
        if phase == InducementPhase::EndOfOpponentTurn
            && !self.touchdown_or_end_of_half
            && self.home_team != game.home_playing
        {
            game.home_playing = !game.home_playing;
        }
        // Java bb2016 findUseableInducements: the SPELL types at END_OF_OWN_TURN (no touchdown)
        // and at START_OF_OWN_TURN -- never at END_OF_OPPONENT_TURN; no Weather Mage, no Throw a
        // Rock (later editions).
        let mut useable = if (phase == InducementPhase::EndOfOwnTurn && !self.touchdown_or_end_of_half)
            || phase == InducementPhase::StartOfOwnTurn
        {
            spells
        } else {
            Vec::new()
        };
        useable.sort();
        if std::env::var_os("FFB_TRACE").is_some() {
            eprintln!("RUST_INDUCEMENT_WINDOW phase={phase:?} home={} td={} mode={:?} useable={useable:?}",
                self.home_team, self.touchdown_or_end_of_half, game.turn_mode);
        }
        useable
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::StepAction;
    use ffb_model::enums::{Rules, InducementPhase};

    /// Java bb2016 StepInitInducement.toJsonValue :192-199, initFrom :202-210.
    #[test]
    fn json_round_trip() {
        let mut step = StepInitInducement::new(InducementPhase::StartOfOwnTurn, true);
        step.inducement_type = Some("wizard".into());
        step.card = ffb_model::factory::card_factory::card_in(Rules::Bb2016, "Beguiling Bracers").unwrap();
        assert!(step.card.is_some());
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2016, &mut obj);
        assert_eq!(obj["inducementPhase"], serde_json::json!(InducementPhase::StartOfOwnTurn.name()));
        assert_eq!(obj["homeTeam"], serde_json::json!(true));
        assert_eq!(obj["inducementType"], serde_json::json!("wizard"));
        assert_eq!(obj["card"], serde_json::json!("Beguiling Bracers"));
        let mut back = StepInitInducement::default();
        back.init_json_fields(Rules::Bb2016, &obj);
        assert_eq!(back.inducement_phase, Some(InducementPhase::StartOfOwnTurn));
        assert!(back.home_team);
        assert_eq!(back.inducement_type.as_deref(), Some("wizard"));
        assert_eq!(back.card.as_ref().map(|c| c.get_name()), Some("Beguiling Bracers"));
    }

    fn make_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        Game::new(home, away, Rules::Bb2025)
    }

    #[test]
    fn start_returns_next_and_publishes_phase() {
        let mut game = make_game();
        let mut step = StepInitInducement::new(InducementPhase::EndOfOwnTurn, true);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::InducementPhase(_))));
    }

    #[test]
    fn publishes_home_team_flag() {
        let mut game = make_game();
        let mut step = StepInitInducement::new(InducementPhase::StartOfOwnTurn, false);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::HomeTeam(false))));
    }

    /// Java: a spell is offered only at END_OF_OWN/OPPONENT_TURN, not at the start of the turn; a
    /// used-up inducement is not offered at all.
    #[test]
    fn a_used_up_wizard_is_not_offered() {
        use ffb_model::inducement::inducement::Inducement;
        let mut game = make_game();
        let mut wizard = Inducement::new("wizard", 1, vec![Usage::SPELL]);
        wizard.set_uses(1);
        game.turn_data_home.inducement_set.add_inducement(wizard);
        let mut step = StepInitInducement::new(InducementPhase::EndOfOwnTurn, true);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::EndInducementPhase(true))));
    }

    #[test]
    fn handle_command_sets_end_inducement_phase() {
        let mut game = make_game();
        let mut step = StepInitInducement::new(InducementPhase::EndOfOwnTurn, true);
        let out = step.handle_command(&Action::Acknowledge, &mut game, &mut GameRng::new(0));
        assert!(step.end_inducement_phase);
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn publishes_end_inducement_phase_true() {
        let mut game = make_game();
        let mut step = StepInitInducement::new(InducementPhase::BeforeSetup, true);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::EndInducementPhase(true))));
    }

    /// Java `findPlayableCards` (:171-187): an available TURN card is playable in its own phase
    /// window only, and the dialog lists it (`DialogUseInducementParameter(teamId, useable,
    /// playableCards)`, :134).
    #[test]
    fn an_available_card_is_offered_in_its_phase_only() {
        let mut game = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2016);
        game.turn_data_home.inducement_set.add_available_card("Blatant Foul");
        // Blatant Foul: START_OF_OWN_TURN.
        let mut step = StepInitInducement::new(InducementPhase::StartOfOwnTurn, true);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
        assert!(matches!(&out.prompt,
            Some(ffb_model::prompts::AgentPrompt::UseInducement { cards, inducement_types, .. })
                if cards == &vec!["Blatant Foul".to_string()] && inducement_types.is_empty()));
        // ...not at the end of the turn.
        let mut step = StepInitInducement::new(InducementPhase::EndOfOwnTurn, true);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        // ...and not to the other team.
        let mut step = StepInitInducement::new(InducementPhase::StartOfOwnTurn, false);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    /// Java :142-145: CLIENT_USE_INDUCEMENT with a card pushes the Card sequence (PLAY_CARD with
    /// CARD and HOME_TEAM) and leaves with END_INDUCEMENT_PHASE false.
    #[test]
    fn a_chosen_card_pushes_the_card_sequence() {
        let mut game = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2016);
        game.turn_data_home.inducement_set.add_available_card("Blatant Foul");
        let mut step = StepInitInducement::new(InducementPhase::StartOfOwnTurn, true);
        step.start(&mut game, &mut GameRng::new(0));
        let out = step.handle_command(&Action::UseInducement {
            inducement_type: None, card_id: Some("Blatant Foul".into()), player_ids: vec![] },
            &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::EndInducementPhase(false))));
        assert_eq!(out.pushes.len(), 1, "Card sequence pushed");
        let pushed = &out.pushes[0];
        assert_eq!(pushed.len(), 1);
        assert_eq!(pushed[0].step_id, StepId::PlayCard);
        assert!(pushed[0].params.iter().any(|p|
            matches!(p, StepParameter::CardId(Some(c)) if c.name == "Blatant Foul")));
    }

    #[test]
    fn set_parameter_inducement_phase_accepted() {
        let mut step = StepInitInducement::default();
        assert!(step.set_parameter(&StepParameter::InducementPhase(InducementPhase::StartOfOwnTurn)));
        assert_eq!(step.inducement_phase, Some(InducementPhase::StartOfOwnTurn));
    }

    #[test]
    fn set_parameter_home_team_accepted() {
        let mut step = StepInitInducement::default();
        assert!(step.set_parameter(&StepParameter::HomeTeam(true)));
        assert!(step.home_team);
    }

    #[test]
    fn default_with_set_parameter_publishes_correctly() {
        let mut game = make_game();
        let mut step = StepInitInducement::default();
        step.set_parameter(&StepParameter::InducementPhase(InducementPhase::StartOfOwnTurn));
        step.set_parameter(&StepParameter::HomeTeam(false));
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::EndInducementPhase(true))));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::InducementPhase(InducementPhase::StartOfOwnTurn))));
    }
}
