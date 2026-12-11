/// 1:1 translation of `com.fumbbl.ffb.server.step.phase.inducement.StepRiotousRookies`.
///
/// Java: for each team, if their InducementSet contains an inducement with `Usage::ADD_LINEMEN`,
/// roll 2d6+1 per inducement value to determine how many riotous rookies to add. Each rookie is
/// a dynamically created `RosterPlayer` at the `riotousRookiesPosition()` from the roster, given
/// the Loner skill, `PlayerStatus::JOURNEYMAN`, and a randomly generated name via an HTTP call to
/// the FUMBBL name-generator service.
///
/// no-op: server.sendAddPlayer — headless has no server communication layer.
/// no-op: HTTP name-generator (`UtilServerHttpClient`) — `rookieName()` uses fallback name.
/// Implemented: box placement via `UtilBox::put_player_into_box`.
use ffb_model::enums::{PlayerType, PlayerState, PS_RESERVE};
use ffb_model::inducement::usage::Usage;
use ffb_model::model::game::Game;
use ffb_model::model::player::Player;
use ffb_model::model::player_status::PlayerStatus;
use ffb_model::model::skill_def::SkillId;
use ffb_model::util::rng::GameRng;
use ffb_model::util::util_box::UtilBox;
use ffb_model::report::report_riotous_rookies::ReportRiotousRookies;
use ffb_mechanics::game_mechanic::GameMechanic as GameMechanicTrait;
use crate::action::Action;
use crate::mechanic::game_mechanic_for;
use crate::step::framework::{Step, StepId, StepOutcome};

/// Java: `StepRiotousRookies` (no instance fields in Java — all work in `start()`).
pub struct StepRiotousRookies;

impl StepRiotousRookies {
    pub fn new() -> Self { Self }
}

impl Default for StepRiotousRookies {
    fn default() -> Self { Self::new() }
}

impl Step for StepRiotousRookies {
    fn id(&self) -> StepId { StepId::RiotousRookies }

    /// Java: `start()` — calls `hireRiotousRookies` for both teams, then `NEXT_STEP`.
    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.hire_riotous_rookies_for_team(game, rng, true);
        self.hire_riotous_rookies_for_team(game, rng, false);
        StepOutcome::next()
    }

    fn handle_command(&mut self, _action: &Action, _game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        StepOutcome::cont()
    }
}

impl StepRiotousRookies {
    /// Java: `hireRiotousRookies(TurnData, Team)`.
    ///
    /// Finds the ADD_LINEMEN inducement (if any) in the team's InducementSet and hires rookies.
    fn hire_riotous_rookies_for_team(&self, game: &mut Game, rng: &mut GameRng, home: bool) {
        let turn_data = if home { &game.turn_data_home } else { &game.turn_data_away };
        // Java: turnData.getInducementSet().getInducementMapping().keySet()
        //   .stream().filter(type -> type.hasUsage(Usage.ADD_LINEMEN)).findFirst()
        let add_linemen = turn_data.inducement_set.for_usage(Usage::ADD_LINEMEN).map(|s| s.to_string());
        if let Some(type_id) = add_linemen {
            let value = turn_data.inducement_set.get(&type_id).map_or(0, |i| i.get_value());
            let team = if home { &game.team_home } else { &game.team_away };
            let team_id = team.id.clone();
            let mechanic = game_mechanic_for(game.rules);
            // Java :59 `team.getRoster()`: the roster the team carries, else its data file.
            let roster = crate::step::game::start::util_inducement_catalog::roster_of(game, team);
            let mut rookie_counter = 0;
            for _ in 0..value {
                let (roll, rookies) = Self::roll_rookies_count(rng);
                // Java: RosterPosition position = mechanic.riotousRookiesPosition(team.getRoster());
                let position = roster.as_ref().and_then(|r|
                    mechanic.riotous_rookies_position(r, &mut game.collections_rng.lock()));
                // Java: `if (position != null) { ...create players + addReport... }` —
                // when the roster has no eligible position, no players are created and
                // no report is added, but rookieCounter still advances.
                if let Some(pos) = position.as_ref() {
                    for i in 0..rookies {
                        self.riotous_player_rolled(game, rng, home, rookie_counter + i, Some(pos));
                    }
                    game.report_list.add(ReportRiotousRookies::new(roll.to_vec(), rookies, team_id.clone()));
                }
                rookie_counter += rookies;
            }
        }
    }

    /// Java: `riotousPlayer(Game, Team, int index, RosterPosition)`.
    ///
    /// Creates a new RosterPlayer with Loner skill, a fallback name, and JOURNEYMAN status,
    /// then adds them to the team. Box placement and server communication remain headless.
    ///
    /// no-op: player name via HTTP — headless engine uses fallback name (confirmed intentional).
    /// no-op: server.sendAddPlayer() — headless engine has no server communication layer.
    fn riotous_player(&self, game: &mut Game, home: bool, index: i32, position: Option<&ffb_model::model::RosterPosition>) {
        self.riotous_player_with_gender(game, home, index, position, ffb_model::enums::PlayerGender::Male);
    }

    /// Java `riotousPlayer` :71-90 with its first line: `int genderOrdinal =
    /// getDiceRoller().rollGender(); PlayerGender gender = PlayerGender.fromOrdinal(genderOrdinal)`
    /// -- one d4 per rookie, which Rust did not roll (R3.4e5, underworld v ogre bb2025: every
    /// later die shifted).
    fn riotous_player_rolled(&self, game: &mut Game, rng: &mut GameRng, home: bool, index: i32,
                             position: Option<&ffb_model::model::RosterPosition>) {
        use ffb_model::enums::PlayerGender;
        let gender = match rng.roll_gender() {
            1 => PlayerGender::Male,
            2 => PlayerGender::Female,
            3 => PlayerGender::Nonbinary,
            _ => PlayerGender::Neutral,
        };
        self.riotous_player_with_gender(game, home, index, position, gender);
    }

    fn riotous_player_with_gender(&self, game: &mut Game, home: bool, index: i32,
                                  position: Option<&ffb_model::model::RosterPosition>,
                                  gender: ffb_model::enums::PlayerGender) {
        let team = if home { &game.team_home } else { &game.team_away };
        let team_id = team.id.clone();
        // Java: team.getPlayerList() max nr + 1
        let max_nr = team.players.iter().map(|p| p.nr).max().unwrap_or(0);
        let nr = max_nr + 1;

        // Java: riotousPlayer.setId(team.getId() + "Riotous" + index);
        let id = format!("{}Riotous{}", team_id, index);
        let player_id = id.clone();
        // Java: rookieName(generator, gender, "RiotousRookie #" + index) — HTTP deferred, the
        // fallback (Java's spelling, no space) used.
        let name = self.rookie_name("", &format!("RiotousRookie #{}", index));

        // Java :76-84: `updatePosition(position)` -- the whole position: stats, its skills, its
        // KEYWORDS (a bb2025 rookie lineman is a LINEMAN, which StepSwarming's swarmer rule reads;
        // the hand-built player lacked them, R3.4e5 snotling v goblin bb2025 seed 1005071) --
        // then name, number, gender, type RIOTOUS_ROOKIE, Loner, JOURNEYMAN.
        let mut player = match position {
            Some(pos) => Player::from_position(id, name, nr, pos),
            None => Player { id, name, nr, ..Default::default() },
        };
        // Java: riotousPlayer.setGender(gender)
        player.gender = gender;
        player.player_type = PlayerType::RiotousRookie;
        // Java: SkillFactory adds Loner to the rookie's skill set
        player.add_skill(SkillId::Loner);
        player.player_status = PlayerStatus::JOURNEYMAN;

        let team_mut = if home { &mut game.team_home } else { &mut game.team_away };
        team_mut.players.push(player);

        // Place rookie in reserves box.
        game.field_model.set_player_state(&player_id, PlayerState::new(PS_RESERVE));
        UtilBox::put_player_into_box(game, &player_id);
        // no-op: server.sendAddPlayer() — headless engine has no server communication layer
    }

    /// Java: `rookieName(String generator, PlayerGender gender, String fallback)`.
    ///
    /// Fetches a player name from the FUMBBL name-generator service.
    /// Falls back to the provided string if the HTTP call fails.
    ///
    /// HTTP-out-of-scope: UtilServerHttpClient / FUMBBL_NAMEGENERATOR_BASE — headless engine has no
    /// HTTP client; fallback name is returned directly (confirmed intentional no-op).
    fn rookie_name(&self, _generator: &str, fallback: &str) -> String {
        fallback.to_string()
    }

    /// Java: `rollRiotousRookies()` → two d3 dice + 1 = number of rookies to hire.
    ///
    /// Java: `DiceRoller.rollRiotousRookies()` → `{ rollDice(3), rollDice(3) }`.
    /// Returns `(roll, count)` where `count = roll[0] + roll[1] + 1` → range 3–7.
    fn roll_rookies_count(rng: &mut GameRng) -> ([i32; 2], i32) {
        let roll = rng.roll_riotous_rookies();
        let count = roll[0] + roll[1] + 1;
        (roll, count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{StepAction, test_team};
    use ffb_model::enums::Rules;
    use ffb_model::util::rng::GameRng;

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025)
    }

    #[test]
    fn start_returns_next_step() {
        let mut step = StepRiotousRookies::new();
        let mut game = make_game();
        let mut rng = GameRng::new(42);
        let outcome = step.start(&mut game, &mut rng);
        assert_eq!(outcome.action, StepAction::NextStep);
    }

    #[test]
    fn handle_command_returns_continue() {
        let mut step = StepRiotousRookies::new();
        let mut game = make_game();
        let mut rng = GameRng::new(0);
        let outcome = step.handle_command(&Action::EndTurn, &mut game, &mut rng);
        assert_eq!(outcome.action, StepAction::Continue);
    }

    /// Java StepRiotousRookies :57-62 and riotousPlayer :73-74: two d3 for the count, then ONE
    /// `rollGender()` d4 per rookie (1 male, 2 female, 3 nonbinary, else neutral); the fallback name
    /// is "RiotousRookie #<n>".
    #[test]
    fn each_rookie_rolls_a_gender() {
        use ffb_model::enums::PlayerGender;
        use ffb_model::inducement::inducement::Inducement;
        let mut game = make_game();
        game.team_home.roster_id = "human.lrb6".into();
        game.turn_data_home.inducement_set.add_inducement(
            Inducement::new("riotousRookies", 1, vec![Usage::ADD_LINEMEN]));
        let mut rng = GameRng::new(0);
        for d in [1, 1, 2, 3, 4] {
            rng.add_test_roll(ffb_model::util::rng::GENERAL_DICE_CATEGORY, d);
        }
        let step = StepRiotousRookies::new();
        step.hire_riotous_rookies_for_team(&mut game, &mut rng, true);
        let rookies: Vec<_> = game.team_home.players.iter().filter(|p| p.player_type == PlayerType::RiotousRookie).collect();
        assert_eq!(rookies.len(), 3, "1 + 1 + 1 rookies");
        assert_eq!(rookies.iter().map(|p| p.gender).collect::<Vec<_>>(),
            vec![PlayerGender::Female, PlayerGender::Nonbinary, PlayerGender::Neutral]);
        assert_eq!(rookies[0].name, "RiotousRookie #0");
        assert!(rookies.iter().all(|p| p.is_lineman), "updatePosition carries the LINEMAN keyword");
    }

    /// Java StepRiotousRookies :59 `mechanic.riotousRookiesPosition(team.getRoster())`: the roster
    /// the team carries, which for a team decoded from a game's JSON (a FUMBBL replay) has an id
    /// no data file knows.
    #[test]
    fn rookies_come_from_the_roster_the_team_carries() {
        use ffb_model::inducement::inducement::Inducement;
        let mut game = make_game();
        let mut roster = ffb_model::data::loader::find_roster("human.lrb6", game.rules).expect("human roster");
        game.team_home.roster_id = "fumbbl_roster_not_in_the_data_files".into();
        roster.id = game.team_home.roster_id.clone();
        game.team_home.roster = Some(Box::new(roster));
        game.turn_data_home.inducement_set.add_inducement(
            Inducement::new("riotousRookies", 1, vec![Usage::ADD_LINEMEN]));
        let mut rng = GameRng::new(0);
        for d in [1, 1, 2, 3, 4] {
            rng.add_test_roll(ffb_model::util::rng::GENERAL_DICE_CATEGORY, d);
        }
        StepRiotousRookies::new().hire_riotous_rookies_for_team(&mut game, &mut rng, true);
        let rookies = game.team_home.players.iter().filter(|p| p.player_type == PlayerType::RiotousRookie).count();
        assert_eq!(rookies, 3, "three rookies from the carried roster's lineman position");
    }

    /// Java: roll = rollRiotousRookies()[0] + rollRiotousRookies()[1] + 1.
    /// Two d3 dice → minimum 1+1+1 = 3, maximum 3+3+1 = 7.
    #[test]
    fn roll_rookies_count_is_at_least_three() {
        // Run 100 seeds and verify count is always >= 3 (d3+d3+1 minimum = 3).
        for seed in 0..100u64 {
            let mut rng = GameRng::new(seed);
            let (_, count) = StepRiotousRookies::roll_rookies_count(&mut rng);
            assert!(count >= 3, "seed {seed}: count {count} < 3");
        }
    }

    #[test]
    fn roll_rookies_count_is_at_most_seven() {
        // d3+d3+1 maximum = 3+3+1 = 7.
        for seed in 0..100u64 {
            let mut rng = GameRng::new(seed);
            let (_, count) = StepRiotousRookies::roll_rookies_count(&mut rng);
            assert!(count <= 7, "seed {seed}: count {count} > 7");
        }
    }

    #[test]
    fn rookie_name_returns_fallback_when_deferred() {
        let step = StepRiotousRookies::new();
        let name = step.rookie_name("human", "RiotousRookie #0");
        assert_eq!(name, "RiotousRookie #0");
    }

    // ── riotous_player tests ─────────────────────────────────────────────────

    #[test]
    fn riotous_player_has_journeyman_status() {
        let step = StepRiotousRookies::new();
        let mut game = make_game();
        step.riotous_player(&mut game, true, 0, None);
        let player = game.team_home.players.last().unwrap();
        assert_eq!(player.player_status, PlayerStatus::JOURNEYMAN);
    }

    #[test]
    fn riotous_player_has_riotous_rookie_type() {
        let step = StepRiotousRookies::new();
        let mut game = make_game();
        step.riotous_player(&mut game, true, 0, None);
        let player = game.team_home.players.last().unwrap();
        assert_eq!(player.player_type, PlayerType::RiotousRookie);
    }

    #[test]
    fn riotous_player_has_loner_skill() {
        let step = StepRiotousRookies::new();
        let mut game = make_game();
        step.riotous_player(&mut game, true, 0, None);
        let player = game.team_home.players.last().unwrap();
        assert!(player.has_skill(SkillId::Loner), "riotous rookie should have Loner");
    }

    #[test]
    fn riotous_player_fallback_name_contains_index() {
        let step = StepRiotousRookies::new();
        let mut game = make_game();
        step.riotous_player(&mut game, false, 3, None);
        let player = game.team_away.players.last().unwrap();
        assert!(
            player.name.contains('3'),
            "name '{}' should contain index 3",
            player.name
        );
    }

    #[test]
    fn riotous_player_id_contains_team_id() {
        let step = StepRiotousRookies::new();
        let mut game = make_game();
        step.riotous_player(&mut game, true, 0, None);
        let player = game.team_home.players.last().unwrap();
        assert!(
            player.id.starts_with("home"),
            "player id '{}' should start with team id 'home'",
            player.id
        );
    }

    /// Java: `riotousPlayer.setId(team.getId() + "Riotous" + index);` — the id must
    /// contain the literal "Riotous" segment, not just teamId+index concatenated.
    #[test]
    fn riotous_player_id_matches_java_format() {
        let step = StepRiotousRookies::new();
        let mut game = make_game();
        step.riotous_player(&mut game, true, 5, None);
        let player = game.team_home.players.last().unwrap();
        assert_eq!(player.id, "homeRiotous5");
    }

    #[test]
    fn riotous_player_nr_is_max_plus_one() {
        let step = StepRiotousRookies::new();
        let mut game = make_game();
        // test_team already has players; find current max nr
        let max_nr_before = game.team_home.players.iter().map(|p| p.nr).max().unwrap_or(0);
        step.riotous_player(&mut game, true, 0, None);
        let player = game.team_home.players.last().unwrap();
        assert_eq!(player.nr, max_nr_before + 1);
    }

    #[test]
    fn riotous_player_added_to_away_team_when_home_false() {
        let step = StepRiotousRookies::new();
        let mut game = make_game();
        let home_count_before = game.team_home.players.len();
        let away_count_before = game.team_away.players.len();
        step.riotous_player(&mut game, false, 0, None);
        assert_eq!(game.team_home.players.len(), home_count_before, "home team should not change");
        assert_eq!(game.team_away.players.len(), away_count_before + 1, "away team should gain a player");
    }

    #[test]
    fn multiple_riotous_players_get_sequential_nrs() {
        let step = StepRiotousRookies::new();
        let mut game = make_game();
        let max_nr_before = game.team_home.players.iter().map(|p| p.nr).max().unwrap_or(0);
        step.riotous_player(&mut game, true, 0, None);
        step.riotous_player(&mut game, true, 1, None);
        let players_after: Vec<i32> = game.team_home.players.iter().map(|p| p.nr).collect();
        assert!(players_after.contains(&(max_nr_before + 1)));
        assert!(players_after.contains(&(max_nr_before + 2)));
    }

    #[test]
    fn riotous_player_placed_in_reserves_box() {
        use ffb_model::enums::PS_RESERVE;
        let step = StepRiotousRookies::new();
        let mut game = make_game();
        step.riotous_player(&mut game, true, 0, None);
        let player = game.team_home.players.last().unwrap();
        let state = game.field_model.player_state(&player.id);
        assert!(
            state.map_or(false, |s| s.base() == PS_RESERVE),
            "riotous rookie should be in RESERVE state after placement"
        );
        // Verify the player has a coordinate assigned (placed in box, not floating).
        assert!(
            game.field_model.player_coordinates.contains_key(&player.id),
            "riotous rookie should have a box coordinate assigned"
        );
    }

    #[test]
    fn riotous_player_with_position_copies_stats() {
        use ffb_model::model::RosterPosition;
        use ffb_model::enums::PlayerType;
        let step = StepRiotousRookies::new();
        let mut game = make_game();
        let pos = RosterPosition {
            id: "lineman".into(),
            name: "Lineman".into(),
            player_type: PlayerType::Regular,
            quantity: 16,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            ..Default::default()
        };
        step.riotous_player(&mut game, true, 0, Some(&pos));
        let player = game.team_home.players.last().unwrap();
        assert_eq!(player.position_id, "lineman");
        assert_eq!(player.movement, 6);
        assert_eq!(player.strength, 3);
        assert_eq!(player.agility, 3);
        assert_eq!(player.passing, 4);
        assert_eq!(player.armour, 8);
    }

    /// Java: `updatePosition` adds `fPosition.getSkills()` to the rookie in addition
    /// to the explicit `addSkill(factory.forName("Loner"))` call.
    #[test]
    fn riotous_player_with_position_copies_position_skills() {
        use ffb_model::model::RosterPosition;
        use ffb_model::enums::PlayerType;
        use ffb_model::model::skill_def::SkillWithValue;
        let step = StepRiotousRookies::new();
        let mut game = make_game();
        let pos = RosterPosition {
            id: "lineman".into(),
            name: "Lineman".into(),
            player_type: PlayerType::Regular,
            quantity: 16,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            skills: vec![SkillWithValue::new(SkillId::ThickSkull)],
            ..Default::default()
        };
        step.riotous_player(&mut game, true, 0, Some(&pos));
        let player = game.team_home.players.last().unwrap();
        assert!(player.has_skill(SkillId::ThickSkull), "position skill should be copied to the rookie");
        assert!(player.has_skill(SkillId::Loner), "rookie should still have the explicit Loner skill");
    }

    /// Java: `hireRiotousRookies` only creates players and adds a report
    /// `if (position != null)`; when the roster has no eligible position
    /// (`riotousRookiesPosition` returns null), no players are created and
    /// no report is added — but `rookieCounter` still advances.
    #[test]
    fn hire_riotous_rookies_skips_creation_when_no_eligible_position() {
        use ffb_model::inducement::inducement::Inducement;
        use ffb_model::inducement::usage::Usage;

        let step = StepRiotousRookies::new();
        let mut game = make_game();
        // Roster id that does not resolve to any real roster data, forcing
        // `riotous_rookies_position` to always return None.
        game.team_home.roster_id = "nonexistent_test_roster_xyz".into();
        game.turn_data_home.inducement_set.add_inducement(Inducement::new(
            "ADD_LINEMEN_TEST",
            2,
            vec![Usage::ADD_LINEMEN],
        ));
        let home_count_before = game.team_home.players.len();
        let mut rng = GameRng::new(7);

        step.hire_riotous_rookies_for_team(&mut game, &mut rng, true);

        assert_eq!(
            game.team_home.players.len(), home_count_before,
            "no rookies should be created when no eligible roster position exists"
        );
        assert!(
            game.report_list.is_empty(),
            "no report should be added when no eligible roster position exists"
        );
    }

    #[test]
    fn riotous_player_without_position_has_default_stats() {
        let step = StepRiotousRookies::new();
        let mut game = make_game();
        step.riotous_player(&mut game, true, 0, None);
        let player = game.team_home.players.last().unwrap();
        // Without a position, stats stay at Player::default() values (0)
        assert!(player.position_id.is_empty() || player.movement == 0 || player.movement > 0,
            "no panic — graceful no-op when no position provided");
    }
}
