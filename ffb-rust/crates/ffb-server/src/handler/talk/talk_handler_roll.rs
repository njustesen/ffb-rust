/// 1:1 translation of com.fumbbl.ffb.server.handler.talk.TalkHandlerRoll.
/// Handles `/roll` -- queues test rolls on the game's dice, or clears them, then tells the
/// game what is queued.
use ffb_model::model::dice_category::DiceCategory;
use ffb_model::model::game::Game;
use ffb_model::model::team::Team;
use ffb_model::util::rng::GameRng;
use super::talk_requirements::{Client, Environment};

pub struct TalkHandlerRoll {
    pub required_client: Client,
    pub required_environment: Environment,
}

impl TalkHandlerRoll {
    pub const COMMAND: &'static str = "/roll";
    pub const COMMAND_PARTS_THRESHOLD: usize = 0;

    /// Java: `super("/roll", 0, Client.PLAYER, Environment.TEST_GAME)`.
    pub fn new() -> Self {
        Self { required_client: Client::Player, required_environment: Environment::TestGame }
    }

    /// Java: `handle(...)`: "clear" empties the queues, else every further word goes to
    /// `getDiceRoller().addTestRoll(command, game, team)` (a number, a compass point, a block
    /// face). Returns the `sendPlayerTalk` lines: one per category in the map, or "random".
    pub fn handle(&self, rng: &mut GameRng, game: &Game, team: &Team, commands: &[String]) -> Vec<String> {
        if commands.len() > 1 {
            if commands[1] == "clear" {
                rng.clear_test_rolls();
            } else {
                for command in &commands[1..] {
                    rng.add_test_roll_command(command, game, team);
                }
            }
        }

        let test_rolls = rng.test_rolls();
        if test_rolls.is_empty() {
            return vec!["Next dice rolls will be random.".to_string()];
        }
        // Java iterates its HashMap<String, ...>: "General" and "Block" share bucket 9 of the
        // 16 (in insertion order there), "Direction" is bucket 13; a category whose rolls were
        // all used stays in the map with an empty list.
        let bucket = |name: &str| if name == ffb_model::model::direction_dice_category::NAME { 13 } else { 9 };
        let mut entries: Vec<&(String, Vec<i32>)> = test_rolls.iter().collect();
        entries.sort_by_key(|(name, _)| bucket(name));
        entries
            .into_iter()
            .map(|(name, rolls)| {
                let strings: Vec<String> = rolls.iter().map(|r| DiceCategory::text_for(name, *r, game)).collect();
                format!("Next {} rolls will be: {}", name, strings.join(", "))
            })
            .collect()
    }
}

impl Default for TalkHandlerRoll {
    fn default() -> Self { Self::new() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffb_model::enums::Rules;

    fn game() -> Game {
        let home = Team { id: "home".into(), ..Team::default() };
        let away = Team { id: "away".into(), ..Team::default() };
        Game::new(home, away, Rules::Bb2025)
    }

    fn cmds(words: &[&str]) -> Vec<String> {
        words.iter().map(|w| w.to_string()).collect()
    }

    /// TalkHandlerRoll.java:22-44 with DiceRoller.addTestRoll(command, game, team): numbers,
    /// faces and compass points each go to their category and are listed by name; the next
    /// rolls take them.
    #[test]
    fn queues_each_word_in_its_category() {
        let g = game();
        let mut rng = GameRng::new(1);
        let lines = TalkHandlerRoll::new().handle(&mut rng, &g, &g.team_home, &cmds(&["/roll", "3", "pow", "ne", "x"]));
        assert_eq!(lines, vec![
            "Next General rolls will be: 3".to_string(),
            "Next Block rolls will be: pow".to_string(),
            "Next Direction rolls will be: Northeast".to_string(),
        ]);
        assert_eq!(rng.roll_block_die(), 6);
        assert_eq!(rng.roll_scatter_direction(), 2);
        assert_eq!(rng.d6(), 3);
    }

    /// The away coach's compass point is mirrored (DirectionDiceCategory.findRollFromName).
    #[test]
    fn away_directions_are_mirrored() {
        let g = game();
        let mut rng = GameRng::new(1);
        let lines = TalkHandlerRoll::new().handle(&mut rng, &g, &g.team_away, &cmds(&["/roll", "e"]));
        assert_eq!(lines, vec!["Next Direction rolls will be: West".to_string()]);
    }

    #[test]
    fn clear_empties_the_queues() {
        let g = game();
        let mut rng = GameRng::new(1);
        rng.add_test_roll("General", 4);
        let lines = TalkHandlerRoll::new().handle(&mut rng, &g, &g.team_home, &cmds(&["/roll", "clear"]));
        assert_eq!(lines, vec!["Next dice rolls will be random.".to_string()]);
        assert!(rng.test_rolls().is_empty());
    }

    /// A used-up category stays in Java's map and is listed empty.
    #[test]
    fn a_used_up_category_is_listed_empty() {
        let g = game();
        let mut rng = GameRng::new(1);
        rng.add_test_roll("General", 2);
        rng.d6();
        let lines = TalkHandlerRoll::new().handle(&mut rng, &g, &g.team_home, &cmds(&["/roll"]));
        assert_eq!(lines, vec!["Next General rolls will be: ".to_string()]);
    }
}
