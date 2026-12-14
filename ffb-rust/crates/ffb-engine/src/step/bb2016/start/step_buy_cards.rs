/// 1:1 translation of `com.fumbbl.ffb.server.step.bb2016.start.StepBuyCards`.
///
/// Step in start game sequence to buy cards (BB2016).
/// - If MAX_NR_OF_CARDS == 0 or USE_PREDEFINED_INDUCEMENTS: skip, publish gold + NEXT_STEP.
/// - Otherwise: manage two-team card-buying loop.
///   - Builds decks per CardType; computes per-type prices from game options.
///   - Shows dialog when a team still has unspent gold ≥ minimum card price.
///   - On CLIENT_BUY_CARD: deduct gold, draw card from deck for the buying team.
///   - When both teams done: cap gold at max, publish INDUCEMENT_GOLD_HOME/AWAY + NEXT_STEP.
///
/// Publishes: INDUCEMENT_GOLD_HOME, INDUCEMENT_GOLD_AWAY.
///
/// The dialog loop and the purchase are ported (R3.5e): CLIENT_BUY_CARD with a type deducts its
/// price and draws `die(deckSize) - 1` from the deck built over the declaration order; which card
/// that is cannot match Java (identity-hash deck order, docs/JAVA_DEFECTS.md JD-003).
use ffb_model::model::game::Game;
use ffb_model::option::game_option_id::{CARDS_DIRTY_TRICK_COST, CARDS_MAGIC_ITEM_COST, FREE_CARD_CASH, FREE_INDUCEMENT_CASH, MAX_NR_OF_CARDS, USE_PREDEFINED_INDUCEMENTS};
use ffb_model::prompts::AgentPrompt;
use ffb_model::option::util_game_option::{get_int_option, is_option_enabled};
use ffb_model::report::bb2016::report_cards_bought::ReportCardsBought;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome, StepId, StepParameter};
use crate::step::game::start::util_inducement_sequence::UtilInducementSequence;

/// Java: `StepBuyCards` (bb2016/start).
pub struct StepBuyCards {
    /// Java: `fInducementGoldHome`
    inducement_gold_home: i32,
    /// Java: `fInducementGoldAway`
    inducement_gold_away: i32,
    /// Java: `fCardsSelectedHome`
    cards_selected_home: bool,
    /// Java: `fCardsSelectedAway`
    cards_selected_away: bool,
    /// Java: `fReportedHome`
    reported_home: bool,
    /// Java: `fReportedAway`
    reported_away: bool,
    /// Java: `fBuyCardHome` / `fBuyCardAway` (transient): the card type a CLIENT_BUY_CARD named.
    buy_card_home: Option<String>,
    buy_card_away: Option<String>,
    /// Java: `minimumCardPrice` (transient field, starts at Integer.MAX_VALUE and only shrinks).
    minimum_card_price: i32,
    /// The open DialogBuyCardsParameter (home?, gold): a purchase leaves it as it was (Java sets
    /// no new dialog after a draw), so it is raised again.
    open_dialog: Option<(bool, i32)>,
}

impl StepBuyCards {
    pub fn new() -> Self {
        Self {
            inducement_gold_home: 0,
            inducement_gold_away: 0,
            cards_selected_home: false,
            cards_selected_away: false,
            reported_home: false,
            reported_away: false,
            buy_card_home: None,
            buy_card_away: None,
            minimum_card_price: i32::MAX,
            open_dialog: None,
        }
    }

    /// Java `cardPrices.get(type)`: the type's cost option.
    fn card_price(game: &Game, card_type: &str) -> i32 {
        match card_type {
            "magicItem" => get_int_option(game, CARDS_MAGIC_ITEM_COST),
            "dirtyTrick" => get_int_option(game, CARDS_DIRTY_TRICK_COST),
            _ => 0,
        }
    }

    /// Java `buildDecks()` + `getDiceRoller().drawCard(deck)` = `deck.draw(rollDice(deckSize) - 1)`:
    /// the bought card, added to the team's available cards (JD-003: Java's deck order is its
    /// identity-hash order, Rust's the declaration order).
    fn draw_card(game: &mut Game, rng: &mut GameRng, home: bool, card_type: &str) {
        let mut deck = crate::card_deck::CardDeck::new(card_type);
        deck.build(game);
        if deck.size() == 0 {
            return;
        }
        let index = (rng.die(deck.size() as u32) - 1) as usize;
        if let Some(card) = deck.draw(index) {
            let set = if home { &mut game.turn_data_home.inducement_set } else { &mut game.turn_data_away.inducement_set };
            set.add_available_card(card.as_str());
        }
    }

    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: if (MAX_NR_OF_CARDS == 0 || USE_PREDEFINED_INDUCEMENTS) → skip card buying
        if get_int_option(game, MAX_NR_OF_CARDS) == 0 || is_option_enabled(game, USE_PREDEFINED_INDUCEMENTS) {
            // Java: freeCash = FREE_INDUCEMENT_CASH; fInducementGoldHome/Away =
            // calculateInducementGold(...) + freeCash — must actually compute the gold here,
            // not just republish the (always-zero-at-this-point) field.
            let free_cash = get_int_option(game, FREE_INDUCEMENT_CASH);
            self.inducement_gold_home = UtilInducementSequence::calculate_inducement_gold(Some(game), true) + free_cash;
            self.inducement_gold_away = UtilInducementSequence::calculate_inducement_gold(Some(game), false) + free_cash;
            return StepOutcome::next()
                .publish(StepParameter::InducementGoldHome(self.inducement_gold_home))
                .publish(StepParameter::InducementGoldAway(self.inducement_gold_away));
        }
        // Java `buildDecks()` + the price scan (:121-131): each bb2016 CardType's deck is the
        // factory's cards of that type minus the cards a team holds available; the minimum price
        // takes the types whose deck is not empty, and the field only ever shrinks. Building
        // decks draws no dice.
        for card_type in ["magicItem", "dirtyTrick"] {
            let mut deck = crate::card_deck::CardDeck::new(card_type);
            deck.build(game);
            if deck.size() > 0 {
                self.minimum_card_price = self.minimum_card_price.min(Self::card_price(game, card_type));
            }
        }
        let minimum_card_price = self.minimum_card_price;

        // Java :133-145: a purchase deducts the type's price from the team's gold and draws the
        // card (`drawCard`); nothing else happens and the open dialog stays as it was.
        if let Some(card_type) = self.buy_card_home.take() {
            self.inducement_gold_home -= Self::card_price(game, &card_type);
            Self::draw_card(game, rng, true, &card_type);
            return self.reopen_dialog(game);
        }
        if let Some(card_type) = self.buy_card_away.take() {
            self.inducement_gold_away -= Self::card_price(game, &card_type);
            Self::draw_card(game, rng, false, &card_type);
            return self.reopen_dialog(game);
        }
        if !self.cards_selected_home && !self.cards_selected_away {
            let free_cash = get_int_option(game, FREE_INDUCEMENT_CASH) + get_int_option(game, FREE_CARD_CASH);
            self.inducement_gold_home = UtilInducementSequence::calculate_inducement_gold(Some(game), true) + free_cash;
            self.inducement_gold_away = UtilInducementSequence::calculate_inducement_gold(Some(game), false) + free_cash;
        }
        if self.inducement_gold_home < minimum_card_price {
            self.cards_selected_home = true;
        }
        if self.inducement_gold_away < minimum_card_price {
            self.cards_selected_away = true;
        }
        // Java: `ReportCardsBought(team, cards.length, totalCost)` once per team when it is done,
        // over `inducementSet.getAllCards()` (a parity hand from FFB_CARDS counts, R3.5d).
        if self.cards_selected_home && !self.reported_home {
            self.reported_home = true;
            let (n, cost) = Self::cards_and_total_cost(game, true);
            game.report_list.add(ReportCardsBought::new(game.team_home.id.clone(), n, cost));
        }
        if self.cards_selected_away && !self.reported_away {
            self.reported_away = true;
            let (n, cost) = Self::cards_and_total_cost(game, false);
            game.report_list.add(ReportCardsBought::new(game.team_away.id.clone(), n, cost));
        }
        if !self.cards_selected_home && !self.cards_selected_away {
            // Java: the HIGHER team value is asked first (strict >, a tie asks away).
            let home_tv = game.game_result.home.team_value;
            let away_tv = game.game_result.away.team_value;
            return if home_tv > away_tv { self.dialog(game, true) } else { self.dialog(game, false) };
        } else if !self.cards_selected_home {
            return self.dialog(game, true);
        } else if !self.cards_selected_away {
            return self.dialog(game, false);
        }

        // Java: cap at max inducement gold (freeInducementCash only, no card cash) once both
        // teams are done selecting.
        let free_cash_only = get_int_option(game, FREE_INDUCEMENT_CASH);
        let max_gold_home = UtilInducementSequence::calculate_inducement_gold(Some(game), true) + free_cash_only;
        let max_gold_away = UtilInducementSequence::calculate_inducement_gold(Some(game), false) + free_cash_only;
        StepOutcome::next()
            .publish(StepParameter::InducementGoldHome(self.inducement_gold_home.min(max_gold_home)))
            .publish(StepParameter::InducementGoldAway(self.inducement_gold_away.min(max_gold_away)))
    }

    /// Java `getAllCards().length` and `calculateTotalCost(cards)` (:199-207): each card costs
    /// its type's price option (`cardPrices`, CARDS_MAGIC_ITEM_COST / CARDS_DIRTY_TRICK_COST).
    fn cards_and_total_cost(game: &Game, home: bool) -> (i32, i32) {
        let set = if home { &game.turn_data_home.inducement_set } else { &game.turn_data_away.inducement_set };
        let names: Vec<&str> = set.get_all_cards();
        let cost: i32 = names.iter()
            .filter_map(|name| ffb_model::factory::card_factory::card_in(game.rules, name).ok().flatten())
            .map(|card| match card.get_type_name() {
                "magicItem" => get_int_option(game, CARDS_MAGIC_ITEM_COST),
                "dirtyTrick" => get_int_option(game, CARDS_DIRTY_TRICK_COST),
                _ => 0,
            })
            .sum();
        (names.len() as i32, cost)
    }

    /// Java: `UtilServerDialog.showDialog(createDialogParameter(teamId, availableGold), false)`
    /// (:174-185): the dialog goes on the game (U6.2 compares it with Java's).
    fn dialog(&mut self, game: &mut Game, home: bool) -> StepOutcome {
        let (team_id, gold) = if home {
            (game.team_home.id.clone(), self.inducement_gold_home)
        } else {
            (game.team_away.id.clone(), self.inducement_gold_away)
        };
        self.open_dialog = Some((home, gold));
        let parameter = Self::create_dialog_parameter(game, team_id.clone(), gold);
        crate::util::util_server_dialog::UtilServerDialog::show_dialog(game, parameter, false);
        StepOutcome::cont().with_prompt(AgentPrompt::BuyCards { team_id, available_gold: gold })
    }

    /// Java `createDialogParameter(teamId, availableGold)` (:219-227): `availableCards` is the
    /// MAX_NR_OF_CARDS option, and every card type of `buildDecks()` (:209-217) is put with its
    /// deck's size (the factory's cards of that type minus the cards a team holds).
    fn create_dialog_parameter(game: &Game, team_id: String, available_gold: i32)
        -> ffb_model::dialog::dialog_parameter_factory::DialogParameter {
        let nr_of_cards_per_type = ["magicItem", "dirtyTrick"].into_iter().map(|card_type| {
            let mut deck = crate::card_deck::CardDeck::new(card_type);
            deck.build(game);
            (Some(card_type.to_string()), deck.size() as i32)
        }).collect();
        ffb_model::dialog::dialog_parameter_factory::DialogParameter::BuyCards(
            ffb_model::dialog::dialog_buy_cards_parameter::DialogBuyCardsParameter {
                team_id: Some(team_id),
                available_gold,
                available_cards: get_int_option(game, MAX_NR_OF_CARDS),
                nr_of_cards_per_type,
            })
    }

    /// After a purchase Java sets no new dialog: the open DialogBuyCardsParameter (with the gold
    /// it was shown with) is still the one the coach answers.
    fn reopen_dialog(&self, game: &Game) -> StepOutcome {
        let Some((home, gold)) = self.open_dialog else { return StepOutcome::cont() };
        let team_id = if home { game.team_home.id.clone() } else { game.team_away.id.clone() };
        StepOutcome::cont().with_prompt(AgentPrompt::BuyCards { team_id, available_gold: gold })
    }
}

impl Default for StepBuyCards {
    fn default() -> Self { Self::new() }
}

impl Step for StepBuyCards {
    fn id(&self) -> StepId { StepId::BuyCards }

    /// Java `bb2016.start.StepBuyCards.toJsonValue` (:232-241): INDUCEMENT_GOLD_AWAY,
    /// INDUCEMENT_GOLD_HOME, CARDS_SELECTED_AWAY, CARDS_SELECTED_HOME, REPORTED_AWAY, REPORTED_HOME
    /// (the transient deck / buy-card / price fields are not written).
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        obj.insert("inducementGoldAway".into(), self.inducement_gold_away.into());
        obj.insert("inducementGoldHome".into(), self.inducement_gold_home.into());
        obj.insert("cardsSelectedAway".into(), self.cards_selected_away.into());
        obj.insert("cardsSelectedHome".into(), self.cards_selected_home.into());
        obj.insert("reportedAway".into(), self.reported_away.into());
        obj.insert("reportedHome".into(), self.reported_home.into());
    }

    /// Java `initFrom` (:244-254), the same keys.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.inducement_gold_away = j.i32("inducementGoldAway");
        self.inducement_gold_home = j.i32("inducementGoldHome");
        self.cards_selected_away = j.bool("cardsSelectedAway");
        self.cards_selected_home = j.bool("cardsSelectedHome");
        self.reported_away = j.bool("reportedAway");
        self.reported_home = j.bool("reportedHome");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: CLIENT_BUY_CARD -- the team is keyed on the sending session; a null card type
        // marks it done. Anything else is not this step's command (Java: UNHANDLED_COMMAND).
        match action {
            // Java :86-99: the type the coach buys (null = done buying).
            Action::BuyCard { home, card_type } => {
                match (card_type, *home) {
                    (None, true) => self.cards_selected_home = true,
                    (None, false) => self.cards_selected_away = true,
                    (Some(t), true) => self.buy_card_home = Some(t.clone()),
                    (Some(t), false) => self.buy_card_away = Some(t.clone()),
                }
                self.execute_step(game, rng)
            }
            _ => StepOutcome::cont(),
        }
    }

    fn set_parameter(&mut self, _param: &StepParameter) -> bool { false }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{StepAction, test_team};
    use ffb_model::prompts::AgentPrompt;
    use ffb_model::enums::Rules;
    use ffb_model::dialog::dialog_parameter_factory::DialogParameter;

    /// Java bb2016 StepBuyCards.toJsonValue :232-241, initFrom :244-254.
    #[test]
    fn json_round_trip() {
        let mut step = StepBuyCards::new();
        step.inducement_gold_away = 30000;
        step.inducement_gold_home = 50000;
        step.cards_selected_away = true;
        step.cards_selected_home = true;
        step.reported_away = true;
        step.reported_home = true;
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2016, &mut obj);
        assert_eq!(obj["inducementGoldAway"], serde_json::json!(30000));
        assert_eq!(obj["inducementGoldHome"], serde_json::json!(50000));
        assert_eq!(obj["cardsSelectedAway"], serde_json::json!(true));
        assert_eq!(obj["cardsSelectedHome"], serde_json::json!(true));
        assert_eq!(obj["reportedAway"], serde_json::json!(true));
        assert_eq!(obj["reportedHome"], serde_json::json!(true));
        let mut back = StepBuyCards::new();
        back.init_json_fields(Rules::Bb2016, &obj);
        assert_eq!((back.inducement_gold_away, back.inducement_gold_home), (30000, 50000));
        assert!(back.cards_selected_away && back.cards_selected_home);
        assert!(back.reported_away && back.reported_home);
    }

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2016)
    }

    #[test]
    fn start_returns_next_step() {
        let mut game = make_game();
        let mut step = StepBuyCards::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(matches!(out.action, StepAction::NextStep));
    }

    fn gold(out: &StepOutcome) -> (Option<i32>, Option<i32>) {
        let h = out.published.iter().find_map(|p| match p { StepParameter::InducementGoldHome(v) => Some(*v), _ => None });
        let a = out.published.iter().find_map(|p| match p { StepParameter::InducementGoldAway(v) => Some(*v), _ => None });
        (h, a)
    }

    /// A gap below the cheapest card (50k): Java marks both teams done in the first pass, reports
    /// 0 cards for each, and publishes the gold with no dialog.
    #[test]
    fn gap_below_cheapest_card_skips_the_dialog() {
        let mut game = make_game();
        game.game_result.home.team_value = 1_040_000;
        game.game_result.away.team_value = 1_000_000;
        let mut step = StepBuyCards::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(matches!(out.action, StepAction::NextStep));
        assert!(out.prompt.is_none());
        assert_eq!(gold(&out), (Some(0), Some(40_000)));
    }

    /// A gap of at least one card (the star tier: a hired star's cost is in Java's TV): the
    /// overdog is reported done at once, the underdog gets DialogBuyCardsParameter, and only its
    /// CLIENT_BUY_CARD(null) lets the step publish -- Java StepBuyCards.executeStep.
    #[test]
    fn underdog_with_card_gold_gets_the_dialog_then_declines() {
        let mut game = make_game();
        game.game_result.home.team_value = 1_000_000;
        game.game_result.away.team_value = 1_200_000;
        let mut step = StepBuyCards::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        match &out.prompt {
            Some(AgentPrompt::BuyCards { team_id, available_gold }) => {
                assert_eq!(team_id, &game.team_home.id);
                assert_eq!(*available_gold, 200_000);
            }
            other => panic!("expected BuyCards for home, got {other:?}"),
        }
        assert_eq!(gold(&out), (None, None), "nothing published while a team still chooses");
        assert!(step.reported_away && !step.reported_home, "overdog reported first");
        // Java :181-182 + createDialogParameter :219-227: the dialog is on the game, with
        // MAX_NR_OF_CARDS as availableCards and every card type's deck size.
        match &game.dialog_parameter {
            Some(DialogParameter::BuyCards(p)) => {
                assert_eq!(p.team_id.as_deref(), Some(game.team_home.id.as_str()));
                assert_eq!(p.available_gold, 200_000);
                assert_eq!(p.available_cards, get_int_option(&game, MAX_NR_OF_CARDS));
                let types: Vec<_> = p.nr_of_cards_per_type.iter().map(|(t, _)| t.clone().unwrap()).collect();
                assert_eq!(types, vec!["magicItem".to_string(), "dirtyTrick".to_string()]);
                assert!(p.nr_of_cards_per_type.iter().all(|(_, n)| *n > 0), "{:?}", p.nr_of_cards_per_type);
            }
            other => panic!("expected the BuyCards dialog on the game, got {other:?}"),
        }
        let out = step.handle_command(&Action::BuyCard { home: true, card_type: None }, &mut game, &mut GameRng::new(0));
        assert!(matches!(out.action, StepAction::NextStep));
        assert_eq!(gold(&out), (Some(200_000), Some(0)));
        assert!(step.reported_home);
    }

    /// Java :158-163 / :199-207: ReportCardsBought counts `getAllCards()` and prices each card by
    /// its type's cost option (a Magic Item and a Dirty Trick here).
    #[test]
    fn cards_bought_report_counts_the_hand_and_its_cost() {
        let mut game = make_game();
        game.turn_data_home.inducement_set.add_available_card("Lucky Charm");
        game.turn_data_home.inducement_set.add_available_card("Blatant Foul");
        let expected = get_int_option(&game, CARDS_MAGIC_ITEM_COST) + get_int_option(&game, CARDS_DIRTY_TRICK_COST);
        assert_eq!(StepBuyCards::cards_and_total_cost(&game, true), (2, expected));
        assert_eq!(StepBuyCards::cards_and_total_cost(&game, false), (0, 0));
        assert!(expected > 0, "the cost options have Java defaults");
    }

    /// Java :133-138 + `DiceRoller.drawCard`: CLIENT_BUY_CARD(MAGIC_ITEM) deducts the type's price
    /// and draws one die of the deck's size (one RNG call); the card joins the team's available
    /// cards and the same dialog is open again. The team's decline then publishes the gold left.
    #[test]
    fn buying_a_card_deducts_its_price_and_draws_from_the_deck() {
        let mut game = make_game();
        game.game_result.home.team_value = 1_000_000;
        game.game_result.away.team_value = 1_200_000;
        let mut step = StepBuyCards::new();
        let mut rng = GameRng::new(0);
        step.start(&mut game, &mut rng);
        let calls = rng.call_count;
        let out = step.handle_command(&Action::BuyCard { home: true, card_type: Some("magicItem".into()) }, &mut game, &mut rng);
        assert_eq!(rng.call_count, calls + 1, "one die for the draw");
        let cards = game.turn_data_home.inducement_set.get_available_cards();
        assert_eq!(cards.len(), 1);
        let card = ffb_model::factory::card_factory::card_in(game.rules, cards[0]).unwrap().unwrap();
        assert_eq!(card.get_type_name(), "magicItem");
        assert!(matches!(out.prompt, Some(AgentPrompt::BuyCards { available_gold: 200_000, .. })),
            "the dialog stays as it was shown");
        let out = step.handle_command(&Action::BuyCard { home: true, card_type: None }, &mut game, &mut rng);
        let price = get_int_option(&game, CARDS_MAGIC_ITEM_COST);
        assert_eq!(gold(&out).0, Some(200_000 - price));
    }

    /// The away underdog: the decline must come from the away coach.
    #[test]
    fn away_underdog_dialog_and_wrong_command_is_ignored() {
        let mut game = make_game();
        game.game_result.home.team_value = 1_300_000;
        game.game_result.away.team_value = 1_000_000;
        let mut step = StepBuyCards::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(matches!(out.prompt, Some(AgentPrompt::BuyCards { ref team_id, available_gold: 300_000 }) if *team_id == game.team_away.id));
        let out = step.handle_command(&Action::EndTurn, &mut game, &mut GameRng::new(0));
        assert!(out.prompt.is_none() && !matches!(out.action, StepAction::NextStep));
        let out = step.handle_command(&Action::BuyCard { home: false, card_type: None }, &mut game, &mut GameRng::new(0));
        assert_eq!(gold(&out), (Some(0), Some(300_000)));
    }
}
