/// 1:1 translation of `com.fumbbl.ffb.server.CardDeck`: the cards of one card type left to buy.
///
/// Cards are kept by name. `build` adds every card of the ruleset in the order of its `Cards`
/// declaration -- Java adds `factory.allCards()`, a `HashSet` in identity-hash order that no port
/// can reproduce (docs/JAVA_DEFECTS.md JD-003, user decision 2026-11-27) -- and then removes the
/// cards either team already holds available.
pub struct CardDeck {
    card_type: String,
    cards: Vec<String>,
}

impl CardDeck {
    pub fn new(card_type: impl Into<String>) -> Self {
        Self { card_type: card_type.into(), cards: Vec::new() }
    }

    pub fn get_type(&self) -> &str {
        &self.card_type
    }

    /// Java `add(Card)`: a card of another type is ignored.
    pub fn add_card(&mut self, card: &ffb_model::inducement::card::Card) {
        if card.get_type_name() != self.card_type {
            return;
        }
        self.cards.push(card.name.clone());
    }

    /// Adds a card by name without the type check (callers that already filtered).
    pub fn add(&mut self, card: String) {
        self.cards.push(card);
    }

    pub fn remove(&mut self, card: &str) -> bool {
        if let Some(pos) = self.cards.iter().position(|c| c == card) {
            self.cards.remove(pos);
            true
        } else {
            false
        }
    }

    pub fn draw(&mut self, index: usize) -> Option<String> {
        if index < self.cards.len() {
            Some(self.cards.remove(index))
        } else {
            None
        }
    }

    pub fn size(&self) -> usize {
        self.cards.len()
    }

    pub fn get_cards(&self) -> &[String] {
        &self.cards
    }

    /// Java `build(Game)`: every card of the ruleset's `CardFactory` (of this deck's type), minus
    /// the cards available to the home and the away team.
    pub fn build(&mut self, game: &ffb_model::model::game::Game) {
        use ffb_model::inducement::cards::Cards as _;
        if game.rules == ffb_model::enums::Rules::Bb2016 {
            for card in ffb_model::inducement::bb2016::cards::Cards::new().all_cards() {
                self.add_card(card);
            }
        }
        let held: Vec<String> = game.turn_data_home.inducement_set.get_available_cards().into_iter()
            .chain(game.turn_data_away.inducement_set.get_available_cards())
            .map(str::to_string)
            .collect();
        for card in held {
            self.remove(&card);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_new_deck_is_empty() {
        let deck = CardDeck::new("CHAOS");
        assert_eq!(deck.size(), 0);
        assert_eq!(deck.get_type(), "CHAOS");
    }

    #[test]
    fn test_add_and_draw() {
        let mut deck = CardDeck::new("CHAOS");
        deck.add("FireBall".to_string());
        deck.add("IceBolt".to_string());
        assert_eq!(deck.size(), 2);
        let drawn = deck.draw(0);
        assert_eq!(drawn, Some("FireBall".to_string()));
        assert_eq!(deck.size(), 1);
    }

    /// Java `CardDeck.build` (:58-69) with `add`'s type check (:33-36): a bb2016 deck holds the
    /// 12 cards of its type, minus the cards a team already holds available.
    #[test]
    fn build_takes_the_type_and_leaves_out_the_held_cards() {
        let mut game = ffb_model::model::game::Game::new(
            crate::step::framework::test_team("home", 0), crate::step::framework::test_team("away", 0),
            ffb_model::enums::Rules::Bb2016);
        let mut magic = CardDeck::new("magicItem");
        magic.build(&game);
        assert_eq!(magic.size(), 12);
        assert_eq!(magic.get_cards()[0], "Beguiling Bracers", "declaration order (JD-003)");
        game.turn_data_away.inducement_set.add_available_card("Lucky Charm");
        game.turn_data_home.inducement_set.add_available_card("Blatant Foul");
        let mut magic = CardDeck::new("magicItem");
        magic.build(&game);
        let mut dirty = CardDeck::new("dirtyTrick");
        dirty.build(&game);
        assert_eq!((magic.size(), dirty.size()), (11, 11));
        assert!(!magic.get_cards().iter().any(|c| c == "Lucky Charm"));
    }
}
