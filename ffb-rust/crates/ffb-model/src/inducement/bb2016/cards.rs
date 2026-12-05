use crate::enums::{InducementDuration, InducementPhase};
use crate::inducement::card::Card;
use crate::inducement::card_target::CardTarget;
use crate::inducement::cards::Cards as ICards;

/// 1:1 translation of `com.fumbbl.ffb.inducement.bb2016.Cards`.
///
/// The full set of BB2016 cards (12 Magic Items + 12 Dirty Tricks), in the declaration order of
/// `bb2016/Cards.java` (the order the deck is built over, JD-003). Each card carries Java's
/// constructor arguments: name, short name, type, target, remainsInPlay, phases, duration,
/// description and handler key. The per-card overrides live where Java's callers read them:
/// `activationEnhancement` / `deactivationEnhancement` in `model_change_processor::
/// java_card_enhancements`, `rollModifiers` in `ffb-mechanics card_roll_modifiers`,
/// `globalProperties` and `cardReport` with their users.
pub struct Cards {
    cards: Vec<Card>,
}

impl Default for Cards {
    fn default() -> Self {
        Self::new()
    }
}

const MAGIC_ITEM: &str = "magicItem";
const DIRTY_TRICK: &str = "dirtyTrick";

impl Cards {
    pub fn new() -> Self {
        use InducementPhase::*;
        let cards = vec![
            // Magic Items (12)
            Card::new("Beguiling Bracers", None::<&str>)
                .with_target(CardTarget::OWN_PLAYER)
                .with_duration(InducementDuration::UntilEndOfGame)
                .with_java("Beguiling Bracers", MAGIC_ITEM, &[StartOfOwnTurn],
                    "Player gets Hypnotic Gaze, Side Step & Bone-Head"),
            Card::new("Belt of Invulnerability", None::<&str>)
                .with_target(CardTarget::OWN_PLAYER)
                .with_duration(InducementDuration::UntilEndOfGame)
                .with_java("Invulnerability Belt", MAGIC_ITEM, &[EndOfOwnTurn, AfterKickoffToOpponent],
                    "No modifiers or re-rolls on armour rolls"),
            Card::new("Fawndough's Headband", None::<&str>)
                .with_target(CardTarget::OWN_PLAYER)
                .with_duration(InducementDuration::UntilEndOfTurn)
                .with_java("Fawndough's Headband", MAGIC_ITEM, &[StartOfOwnTurn],
                    "Player gets Pass & Accurate, opponents get +1 to intercept"),
            Card::new("Force Shield", Some("FORCE_SHIELD"))
                .with_target(CardTarget::OWN_PLAYER)
                .with_duration(InducementDuration::WhileHoldingTheBall)
                .with_java("Force Shield", MAGIC_ITEM, &[EndOfOwnTurn, AfterKickoffToOpponent],
                    "Player gets Sure Hands & Fend"),
            Card::new("Gikta's Strength of da Bear", None::<&str>)
                .with_target(CardTarget::OWN_PLAYER)
                .with_remains_in_play(true)
                .with_duration(InducementDuration::UntilEndOfDrive)
                .with_java("Gikta's Strength", MAGIC_ITEM, &[StartOfOwnTurn],
                    "Player gets +1 ST for this drive, then -1 ST for the remainder of the game"),
            Card::new("Gloves of Holding", None::<&str>)
                .with_target(CardTarget::OWN_PLAYER)
                .with_duration(InducementDuration::UntilEndOfGame)
                .with_java("Gloves of Holding", MAGIC_ITEM, &[BeforeKickoffScatter],
                    "Player gets Catch & Sure Hands, but may not Pass or Hand-off"),
            Card::new("Inertia Damper", None::<&str>)
                .with_target(CardTarget::OWN_PLAYER)
                .with_duration(InducementDuration::UntilEndOfDrive)
                .with_java("Inertia Damper", MAGIC_ITEM, &[EndOfOwnTurn, AfterKickoffToOpponent],
                    "Opponents get -1 ST to Blitzing from 1 or more squares away"),
            Card::new("Lucky Charm", None::<&str>)
                .with_target(CardTarget::OWN_PLAYER)
                .with_duration(InducementDuration::UntilUsed)
                .with_java("Lucky Charm", MAGIC_ITEM, &[AfterInducementsPurchased],
                    "Ignore first armour break roll"),
            Card::new("Magic Gloves of Jark Longarm", None::<&str>)
                .with_target(CardTarget::OWN_PLAYER)
                .with_duration(InducementDuration::UntilEndOfDrive)
                .with_java("Magic Gloves", MAGIC_ITEM, &[EndOfOwnTurn, AfterKickoffToOpponent],
                    "Player gets Pass Block & +1 to interception"),
            Card::new("Good Old Magic Codpiece", None::<&str>)
                .with_target(CardTarget::OWN_PLAYER)
                .with_duration(InducementDuration::UntilEndOfGame)
                .with_java("Magic Codpiece", MAGIC_ITEM, &[AfterInducementsPurchased],
                    "Player cannot be fouled and no modifiers to injury rolls"),
            Card::new("Rabbit's Foot", Some("RABBITS_FOOT"))
                .with_target(CardTarget::OWN_PLAYER)
                .with_duration(InducementDuration::UntilEndOfGame)
                .with_java("Rabbit's Foot", MAGIC_ITEM, &[StartOfOwnTurn],
                    "Player gets Pro (not playable on a Loner)"),
            Card::new("Wand of Smashing", None::<&str>)
                .with_target(CardTarget::OWN_PLAYER)
                .with_duration(InducementDuration::UntilEndOfTurn)
                .with_java("Wand of Smashing", MAGIC_ITEM, &[StartOfOwnTurn],
                    "Player gets +1 ST & Mighty Blow"),
            // Dirty Tricks (12)
            Card::new("Blatant Foul", None::<&str>)
                .with_target(CardTarget::TURN)
                .with_duration(InducementDuration::UntilEndOfTurn)
                .with_java("Blatant Foul", DIRTY_TRICK, &[StartOfOwnTurn],
                    "Next foul breaks armour automatically"),
            Card::new("Chop Block", Some("CHOP_BLOCK"))
                .with_target(CardTarget::OWN_PLAYER)
                .with_duration(InducementDuration::UntilEndOfTurn)
                .with_requires_blockable_player_selection(true)
                .with_java("Chop Block", DIRTY_TRICK, &[EndOfOwnTurn],
                    "Unmoved player drops prone and stuns an adjacent player"),
            Card::new("Custard Pie", Some("CUSTARD_PIE"))
                .with_target(CardTarget::OPPOSING_PLAYER)
                .with_duration(InducementDuration::UntilEndOfTurn)
                .with_java("Custard Pie", DIRTY_TRICK, &[StartOfOwnTurn],
                    "Opponent distracted as per Hypnotic Gaze"),
            Card::new("Distract", Some("DISTRACT"))
                .with_target(CardTarget::OWN_PLAYER)
                .with_duration(InducementDuration::UntilEndOfOpponentsTurn)
                .with_java("Distract", DIRTY_TRICK, &[EndOfOwnTurn, AfterKickoffToOpponent],
                    "Player gets Disturbing Presence & opponents in 3 squares get Bone-head"),
            Card::new("Greased Shoes", None::<&str>)
                .with_target(CardTarget::TURN)
                .with_duration(InducementDuration::UntilEndOfOpponentsTurn)
                .with_java("Greased Shoes", DIRTY_TRICK, &[EndOfOwnTurn, AfterKickoffToOpponent],
                    "Opposing players need to roll 5+ to Go For It"),
            Card::new("Gromskull's Exploding Runes", None::<&str>)
                .with_target(CardTarget::OWN_PLAYER)
                .with_duration(InducementDuration::UntilEndOfGame)
                .with_java("Exploding Runes", DIRTY_TRICK, &[BeforeSetup],
                    "Player gets Bombardier, No Hands, Secret Weapon & -1 to pass"),
            Card::new("Illegal Substitution", Some("ILLEGAL_SUBSTITUTION"))
                .with_target(CardTarget::TURN)
                .with_duration(InducementDuration::UntilEndOfTurn)
                .with_java("Illegal Substitution", DIRTY_TRICK, &[StartOfOwnTurn],
                    "Place an extra player in your end zone"),
            Card::new("Kicking Boots", None::<&str>)
                .with_target(CardTarget::OWN_PLAYER)
                .with_duration(InducementDuration::UntilEndOfGame)
                .with_java("Kicking Boots", DIRTY_TRICK, &[BeforeKickoffScatter],
                    "Player gets Kick, Dirty Player & -1 MA"),
            Card::new("Pit Trap", Some("PIT_TRAP"))
                .with_target(CardTarget::ANY_PLAYER)
                .with_duration(InducementDuration::UntilEndOfTurn)
                .with_java("Pit Trap", DIRTY_TRICK, &[EndOfOwnTurn],
                    "Player is placed prone, no armour roll"),
            Card::new("Spiked Ball", None::<&str>)
                .with_target(CardTarget::TURN)
                .with_duration(InducementDuration::UntilEndOfDrive)
                .with_java("Spiked Ball", DIRTY_TRICK, &[BeforeKickoffScatter],
                    "Any failed pick up or catch roll results in being stabbed"),
            Card::new("Stolen Playbook", None::<&str>)
                .with_target(CardTarget::OWN_PLAYER)
                .with_duration(InducementDuration::UntilEndOfDrive)
                .with_java("Stolen Playbook", DIRTY_TRICK, &[EndOfOwnTurn],
                    "Player gets Pass Block and Shadowing"),
            Card::new("Witch's Brew", Some("WITCH_BREW"))
                .with_target(CardTarget::OPPOSING_PLAYER)
                .with_duration(InducementDuration::UntilEndOfDrive)
                .with_java("Witch Brew", DIRTY_TRICK, &[BeforeKickoffScatter],
                    "Poison an opponent (random effect)"),
        ];
        Self { cards }
    }
}

impl ICards for Cards {
    fn get_key(&self) -> &str {
        "Cards"
    }

    fn all_cards(&self) -> &[Card] {
        &self.cards
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inducement::cards::Cards as ICards;

    #[test]
    fn has_24_cards() {
        let c = Cards::new();
        assert_eq!(c.all_cards().len(), 24);
    }

    fn find<'a>(cards: &'a Cards, name: &str) -> &'a Card {
        cards.all_cards().iter().find(|card| card.get_name() == name).unwrap()
    }

    #[test]
    fn all_cards_have_a_duration() {
        // Java: every Cards.java entry passes an explicit InducementDuration to its constructor.
        let c = Cards::new();
        for card in c.all_cards() {
            assert!(card.get_duration().is_some(), "{} is missing a duration", card.get_name());
        }
    }

    #[test]
    fn chop_block_requires_blockable_player_selection() {
        // Java: Chop Block overrides requiresBlockablePlayerSelection() to return true —
        // the only BB2016 card that does.
        let c = Cards::new();
        assert!(find(&c, "Chop Block").requires_blockable_player_selection());
        for card in c.all_cards() {
            if card.get_name() != "Chop Block" {
                assert!(
                    !card.requires_blockable_player_selection(),
                    "{} should not require blockable player selection",
                    card.get_name()
                );
            }
        }
    }

    #[test]
    fn duration_counts_match_java_source() {
        // Sanity check against the Java source's exact duration distribution:
        // 7x UntilEndOfGame, 6x UntilEndOfDrive, 7x UntilEndOfTurn, 1x WhileHoldingTheBall,
        // 1x UntilUsed, 2x UntilEndOfOpponentsTurn.
        let c = Cards::new();
        let count = |d: InducementDuration| {
            c.all_cards().iter().filter(|card| card.get_duration() == Some(d)).count()
        };
        assert_eq!(count(InducementDuration::UntilEndOfGame), 7);
        assert_eq!(count(InducementDuration::UntilEndOfDrive), 6);
        assert_eq!(count(InducementDuration::UntilEndOfTurn), 7);
        assert_eq!(count(InducementDuration::WhileHoldingTheBall), 1);
        assert_eq!(count(InducementDuration::UntilUsed), 1);
        assert_eq!(count(InducementDuration::UntilEndOfOpponentsTurn), 2);
    }

    /// `bb2016/Cards.java`: Gikta's Strength of da Bear is the only card constructed with
    /// `remainsInPlay = true` (:175-177; its deactivation leaves -1 ST for the game).
    #[test]
    fn only_gikta_remains_in_play() {
        let c = Cards::new();
        for card in c.all_cards() {
            assert_eq!(card.is_remains_in_play(), card.get_name() == "Gikta's Strength of da Bear",
                "{}", card.get_name());
        }
    }

    /// `bb2016/Cards.java` constructor arguments: 12 MAGIC_ITEM then 12 DIRTY_TRICK, each with
    /// at least one InducementPhase, a short name and a description.
    #[test]
    fn types_phases_short_names_and_descriptions_match_java() {
        let c = Cards::new();
        let all = c.all_cards();
        assert!(all[..12].iter().all(|card| card.get_type_name() == "magicItem"));
        assert!(all[12..].iter().all(|card| card.get_type_name() == "dirtyTrick"));
        for card in all {
            assert!(!card.get_phases().is_empty(), "{}", card.get_name());
            assert!(!card.get_short_name().is_empty() && !card.get_description().is_empty());
        }
        // Spot checks against the Java constructors.
        assert_eq!(find(&c, "Belt of Invulnerability").get_short_name(), "Invulnerability Belt");
        assert_eq!(find(&c, "Witch's Brew").get_short_name(), "Witch Brew");
        assert_eq!(find(&c, "Lucky Charm").get_phases(), &[InducementPhase::AfterInducementsPurchased]);
        assert_eq!(find(&c, "Distract").get_phases(),
            &[InducementPhase::EndOfOwnTurn, InducementPhase::AfterKickoffToOpponent]);
        assert_eq!(find(&c, "Gromskull's Exploding Runes").get_phases(), &[InducementPhase::BeforeSetup]);
        assert_eq!(find(&c, "Spiked Ball").get_phases(), &[InducementPhase::BeforeKickoffScatter]);
        // Phase census: START_OF_OWN_TURN 8, END_OF_OWN_TURN 9, AFTER_KICKOFF_TO_OPPONENT 6,
        // BEFORE_KICKOFF_SCATTER 4, AFTER_INDUCEMENTS_PURCHASED 2, BEFORE_SETUP 1.
        let n = |p: InducementPhase| all.iter().filter(|card| card.get_phases().contains(&p)).count();
        assert_eq!(n(InducementPhase::StartOfOwnTurn), 8);
        assert_eq!(n(InducementPhase::EndOfOwnTurn), 9);
        assert_eq!(n(InducementPhase::AfterKickoffToOpponent), 6);
        assert_eq!(n(InducementPhase::BeforeKickoffScatter), 4);
        assert_eq!(n(InducementPhase::AfterInducementsPurchased), 2);
        assert_eq!(n(InducementPhase::BeforeSetup), 1);
    }
}
