use ffb_model::model::game::Game;
use ffb_model::report::report_defecting_players::ReportDefectingPlayers;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::StepId;

/// 1:1 translation of `com.fumbbl.ffb.server.step.bb2025.end.StepPlayerLoss`.
///
/// After an illegal concession, every living player of the conceding team with at least three
/// advancements beyond the position's skills rolls a d6 and defects on 1-3.
/// Until 2026-12-02 this file defected on 1-2, counted `extra_skills` only (no STAT_DECREASE
/// filter, no `canSaveReRolls` offset, dead players included) and took the home team when both
/// had conceded; no suite plays a concession (FINISH_BACKLOG §R3.6), so nothing saw it.
pub struct StepPlayerLoss;

impl Step for StepPlayerLoss {
    fn id(&self) -> StepId { StepId::PlayerLoss }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, _action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }
}

impl StepPlayerLoss {
    /// Java: `countAdvancements(Skill[] skills)`: the skills that are not a STAT_DECREASE, minus 2
    /// when one of them has `canSaveReRolls` (bb2025 only; bb2020's method has no offset).
    fn count_advancements(skills: &[ffb_model::enums::SkillId], rules: ffb_model::enums::Rules) -> i32 {
        use ffb_model::model::property::named_properties::NamedProperties;
        let offset = if skills.iter().any(|s| s.properties_for(rules).contains(&NamedProperties::CAN_SAVE_RE_ROLLS)) { 2 } else { 0 };
        skills.iter()
            .filter(|s| s.category_and_name_for(rules).0 != ffb_model::enums::SkillCategory::StatDecrease)
            .count() as i32 - offset
    }

    /// From switch PLAYER_LOSS_SKILL_MECHANIC_COUNT (upstream 85d65415b, 0909
    /// `mechanics/bb2025/SkillMechanic.countAdvancements(Player)` :84-101): the player's
    /// non-temporary skills that the position does not have (SkillDisplayInfo.Category.PLAYER),
    /// as a set, without STAT_DECREASE skills and without the `doesNotCountAsAdvancement` ones
    /// (0909: bb2025 Hatred and Team Captain, upstream 3dc9070dc; the property is not in the
    /// 3.2.0 skill tables, so it is named here), minus one when one of them `canSaveReRolls`
    /// (the Pro a Team Captain grants).
    fn count_advancements_by_mechanic(gained: &[ffb_model::enums::SkillId], rules: ffb_model::enums::Rules) -> i32 {
        use ffb_model::enums::SkillId;
        use ffb_model::model::property::named_properties::NamedProperties;
        let mut set: Vec<SkillId> = Vec::new();
        for s in gained {
            if s.category_and_name_for(rules).0 != ffb_model::enums::SkillCategory::StatDecrease && !set.contains(s) {
                set.push(*s);
            }
        }
        let offset = if set.iter().any(|s| s.properties_for(rules).contains(&NamedProperties::CAN_SAVE_RE_ROLLS)) { 1 } else { 0 };
        set.iter().filter(|s| !matches!(s, SkillId::Hatred | SkillId::TeamCaptain)).count() as i32 - offset
    }

    fn execute_step(&self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: `team = null; if (home conceded && !legally) team = home; if (away conceded &&
        // !legally) team = away;` -- two independent ifs, so the away team wins when both hold.
        let conceding_home = game.game_result.home.conceded && !game.conceded_legally;
        let conceding_away = game.game_result.away.conceded && !game.conceded_legally;

        if !conceding_home && !conceding_away {
            return StepOutcome::next();
        }
        let home_team = !conceding_away;

        // Java: playerSkillCount = countAdvancements(player.getSkills());
        //       positionSkillCount = countAdvancements(player.getPosition().getSkills());
        //       if (playerSkillCount - positionSkillCount >= 3
        //           && (seriousInjury == null || !seriousInjury.isDead()))
        // `player.getSkills()` is the position's skills plus the learned ones (no temporary skills);
        // a JSON-decoded player has them all in `extra_skills`.
        let rules = game.rules;
        let by_mechanic = game.server_revision
            .is_on(ffb_model::model::server_revision::sw::PLAYER_LOSS_SKILL_MECHANIC_COUNT);
        let player_ids: Vec<String> = {
            let team = if home_team { &game.team_home } else { &game.team_away };
            let results = &game.game_result.team_result(home_team).player_results;
            team.players.iter()
                .filter(|p| {
                    // Java player.getPosition().getSkills(): the team roster's position when the
                    // team carries one (a game decoded from JSON, whose skillArray holds the
                    // position's skills too), else the engine-built player's starting skills.
                    let position: Vec<_> = team.roster.as_ref().and_then(|r| r.position(&p.position_id))
                        .map(|pos| pos.skills.iter().map(|s| s.skill_id).collect())
                        .unwrap_or_else(|| p.starting_skills.iter().map(|s| s.skill_id).collect());
                    let all: Vec<_> = p.starting_skills.iter().chain(p.extra_skills.iter()).map(|s| s.skill_id).collect();
                    let dead = results.get(&p.id)
                        .and_then(|r| r.serious_injury)
                        .map(|si| si.is_dead())
                        .unwrap_or(false);
                    if by_mechanic {
                        // 0909 StepPlayerLoss :63-64: mechanic.countAdvancements(player) >= 3.
                        let gained: Vec<_> = all.iter().copied().filter(|s| !position.contains(s)).collect();
                        return Self::count_advancements_by_mechanic(&gained, rules) >= 3 && !dead;
                    }
                    Self::count_advancements(&all, rules) - Self::count_advancements(&position, rules) >= 3 && !dead
                })
                .map(|p| p.id.clone())
                .collect()
        };

        // Java: collect defectingPlayerIds, defectingRolls, defectingFlags in parallel
        let mut defecting_rolls: Vec<i32> = Vec::new();
        let mut defecting_flags: Vec<bool> = Vec::new();

        for pid in &player_ids {
            // Java: getDiceRoller().rollPlayerLoss() (a d6);
            //       DiceInterpreter.isPlayerDefecting(roll) = roll > 0 && roll < 4.
            let roll = rng.d6();
            let defecting = crate::dice_interpreter::DiceInterpreter::is_player_defecting(roll);
            defecting_rolls.push(roll);
            defecting_flags.push(defecting);
            let results = if home_team {
                &mut game.game_result.home.player_results
            } else {
                &mut game.game_result.away.player_results
            };
            if let Some(pr) = results.get_mut(pid) {
                pr.defecting = defecting;
            }
        }

        // Java: if (!defectingPlayerIds.isEmpty()) { getResult().addReport(new ReportDefectingPlayers(...)) }
        if !player_ids.is_empty() {
            game.report_list.add(ReportDefectingPlayers::new(player_ids, defecting_rolls, defecting_flags));
        }

        StepOutcome::next()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    use crate::step::framework::test_team;
    use crate::step::framework::StepAction;
    use ffb_model::enums::{PlayerType, PlayerGender, Rules, SkillId};
    use ffb_model::model::player::Player;
    use ffb_model::model::game_result::PlayerResult;
    use ffb_model::model::skill_def::SkillWithValue;

    fn make_player_with_extra_skills(id: &str, extra_count: usize) -> Player {
        let skills = vec![
            SkillId::Block, SkillId::Dodge, SkillId::Guard,
            SkillId::Tackle, SkillId::StripBall, SkillId::Frenzy,
        ];
        let extra_skills = skills[..extra_count.min(skills.len())]
            .iter()
            .map(|&s| SkillWithValue::new(s))
            .collect();
        Player {
            id: id.into(),
            name: id.into(),
            nr: 1,
            position_id: "lineman".into(),
            player_type: PlayerType::Regular,
            gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: vec![],
            extra_skills,
            temporary_skills: vec![],
            used_skills: HashSet::new(),
            niggling_injuries: 0,
            stat_injuries: vec![],
            current_spps: 0,
            career_spps: 0,
            race: None,
            is_big_guy: false,
            ..Default::default()
        }
    }

    fn make_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        Game::new(home, away, Rules::Bb2025)
    }

    /// No concession → all players keep defecting=false, returns next.
    #[test]
    fn no_concession_returns_next_immediately() {
        let mut game = make_game();
        let mut step = StepPlayerLoss;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    /// Legal concession → no defection rolls (same as no concession path).
    #[test]
    fn legal_concession_skips_player_loss() {
        let mut game = make_game();
        game.game_result.home.conceded = true;
        game.conceded_legally = true;
        game.team_home.players.push(make_player_with_extra_skills("h1", 4));
        game.game_result.home.player_results.insert("h1".into(), PlayerResult::default());
        let mut step = StepPlayerLoss;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!game.game_result.home.player_results["h1"].defecting);
    }

    /// 3.2.0 StepPlayerLoss.countAdvancements counts a gained Hatred; 0909 (upstream 85d65415b,
    /// switch PLAYER_LOSS_SKILL_MECHANIC_COUNT) SkillMechanic.countAdvancements :84-101 skips it
    /// (doesNotCountAsAdvancement), so Block + Dodge + Hatred is three advancements only at 3.2.0.
    #[test]
    fn a_gained_hatred_counts_as_an_advancement_only_before_the_switch() {
        use ffb_model::model::server_revision::ServerRevision;
        for (rev, rolled) in [(ServerRevision::base(), true), (ServerRevision::at("0909").unwrap(), false)] {
            let mut game = make_game();
            game.server_revision = rev;
            game.game_result.home.conceded = true;
            let mut p = make_player_with_extra_skills("h1", 2);
            p.extra_skills.push(SkillWithValue::new(SkillId::Hatred));
            game.team_home.players.push(p);
            game.game_result.home.player_results.insert("h1".into(), PlayerResult::default());
            StepPlayerLoss.start(&mut game, &mut GameRng::new(0));
            assert_eq!(game.report_list.has_report(ffb_model::report::report_id::ReportId::DEFECTING_PLAYERS), rolled, "{rev:?}");
        }
    }

    /// 0909 SkillMechanic.countAdvancements :93-96: Team Captain is not an advancement and its
    /// canSaveReRolls takes one more off (the Pro it grants).
    #[test]
    fn team_captain_and_its_pro_are_not_advancements_by_the_mechanic() {
        use ffb_model::enums::SkillId as S;
        assert_eq!(StepPlayerLoss::count_advancements_by_mechanic(
            &[S::TeamCaptain, S::Pro, S::Block, S::Dodge], Rules::Bb2025), 2);
        assert_eq!(StepPlayerLoss::count_advancements_by_mechanic(
            &[S::Block, S::Dodge, S::Guard, S::Block], Rules::Bb2025), 3);
    }

    /// Players with fewer than 3 extra skills are not at risk.
    #[test]
    fn player_with_2_extra_skills_never_defects() {
        let mut game = make_game();
        game.game_result.home.conceded = true;
        game.conceded_legally = false;
        game.team_home.players.push(make_player_with_extra_skills("h1", 2));
        game.game_result.home.player_results.insert("h1".into(), PlayerResult::default());
        // Regardless of RNG outcome, player with 2 extra skills should not be checked.
        let mut step = StepPlayerLoss;
        step.start(&mut game, &mut GameRng::new(0));
        assert!(!game.game_result.home.player_results["h1"].defecting,
            "player with only 2 extra skills must not defect");
    }

    /// Player with ≥3 extra skills is rolled for defection (roll ≤ 2 → defects).
    /// GameRng::new(0) with die(6) - we just confirm defecting flag is set or not.
    #[test]
    fn player_with_3_extra_skills_gets_defection_roll() {
        let mut game = make_game();
        game.game_result.home.conceded = true;
        game.conceded_legally = false;
        game.team_home.players.push(make_player_with_extra_skills("h1", 3));
        game.game_result.home.player_results.insert("h1".into(), PlayerResult::default());
        let mut step = StepPlayerLoss;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        // The flag is set to either true or false depending on RNG; just confirm it was touched.
        // We can't assert a specific value without knowing the RNG output for seed 0,
        // but we can verify the step ran and outcome is correct.
        let _ = game.game_result.home.player_results["h1"].defecting; // accessed without panic
    }

    /// Away concession: away team's players are rolled, home is untouched.
    #[test]
    fn away_concession_rolls_away_players_only() {
        let mut game = make_game();
        game.game_result.away.conceded = true;
        game.conceded_legally = false;
        game.team_home.players.push(make_player_with_extra_skills("h1", 4));
        game.team_away.players.push(make_player_with_extra_skills("a1", 4));
        game.game_result.home.player_results.insert("h1".into(), PlayerResult::default());
        game.game_result.away.player_results.insert("a1".into(), PlayerResult::default());
        let mut step = StepPlayerLoss;
        step.start(&mut game, &mut GameRng::new(0));
        // Home player should never be flagged; away player may or may not defect.
        assert!(!game.game_result.home.player_results["h1"].defecting,
            "home player must not be affected by away concession");
    }

    /// ReportDefectingPlayers is added when an eligible player is rolled.
    #[test]
    fn defecting_players_report_added_when_eligible_player_exists() {
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game();
        game.game_result.home.conceded = true;
        game.conceded_legally = false;
        game.team_home.players.push(make_player_with_extra_skills("h1", 3));
        game.game_result.home.player_results.insert("h1".into(), PlayerResult::default());
        let mut step = StepPlayerLoss;
        step.start(&mut game, &mut GameRng::new(0));
        assert!(
            game.report_list.has_report(ReportId::DEFECTING_PLAYERS),
            "expected DEFECTING_PLAYERS report when eligible player is rolled"
        );
    }

    /// Finds a seed whose first d6 is `want`.
    fn seed_for_d6(want: i32) -> u64 {
        (0..10_000u64).find(|s| GameRng::new(*s).d6() == want).expect("seed")
    }

    /// Java `DiceInterpreter.isPlayerDefecting(roll)`: `roll > 0 && roll < 4`, so 3 defects and
    /// 4 does not.
    #[test]
    fn a_three_defects_and_a_four_stays() {
        for (roll, want) in [(1, true), (3, true), (4, false), (6, false)] {
            let mut game = make_game();
            game.game_result.home.conceded = true;
            game.team_home.players.push(make_player_with_extra_skills("h1", 3));
            game.game_result.home.player_results.insert("h1".into(), PlayerResult::default());
            StepPlayerLoss.start(&mut game, &mut GameRng::new(seed_for_d6(roll)));
            assert_eq!(game.game_result.home.player_results["h1"].defecting, want, "roll {roll}");
        }
    }

    /// Java: two independent `if`s pick the team, so when both teams conceded illegally the away
    /// team's players roll.
    #[test]
    fn when_both_conceded_the_away_team_rolls() {
        let mut game = make_game();
        game.game_result.home.conceded = true;
        game.game_result.away.conceded = true;
        game.team_home.players.push(make_player_with_extra_skills("h1", 4));
        game.team_away.players.push(make_player_with_extra_skills("a1", 4));
        game.game_result.home.player_results.insert("h1".into(), PlayerResult::default());
        game.game_result.away.player_results.insert("a1".into(), PlayerResult::default());
        StepPlayerLoss.start(&mut game, &mut GameRng::new(seed_for_d6(1)));
        assert!(game.game_result.away.player_results["a1"].defecting);
        assert!(!game.game_result.home.player_results["h1"].defecting);
    }

    /// Java: `playerResult.getSeriousInjury() == null || !getSeriousInjury().isDead()`.
    #[test]
    fn a_dead_player_does_not_roll() {
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game();
        game.game_result.home.conceded = true;
        game.team_home.players.push(make_player_with_extra_skills("h1", 4));
        let dead = ffb_model::enums::SeriousInjuryKind::Dead;
        game.game_result.home.player_results.insert("h1".into(), PlayerResult { serious_injury: Some(dead), ..Default::default() });
        StepPlayerLoss.start(&mut game, &mut GameRng::new(seed_for_d6(1)));
        assert!(!game.report_list.has_report(ReportId::DEFECTING_PLAYERS));
    }

    /// Java `countAdvancements`: the position's skills do not count, and a `canSaveReRolls` skill
    /// takes two off the count it is in.
    #[test]
    fn count_advancements_ignores_position_skills_and_discounts_can_save_re_rolls() {
        let rules = Rules::Bb2025;
        assert_eq!(StepPlayerLoss::count_advancements(&[SkillId::Block, SkillId::Dodge, SkillId::Guard], rules), 3);
        // Team Captain is the `canSaveReRolls` skill: 3 skills - 2 = 1.
        assert_eq!(StepPlayerLoss::count_advancements(&[SkillId::Block, SkillId::Dodge, SkillId::TeamCaptain], rules), 1);
        // Three learned skills on top of two position skills: 5 - 2 = 3, eligible.
        let mut game = make_game();
        game.game_result.home.conceded = true;
        let mut p = make_player_with_extra_skills("h1", 3);
        p.starting_skills = vec![SkillWithValue::new(SkillId::SureHands), SkillWithValue::new(SkillId::Pass)];
        game.team_home.players.push(p);
        game.game_result.home.player_results.insert("h1".into(), PlayerResult::default());
        StepPlayerLoss.start(&mut game, &mut GameRng::new(seed_for_d6(6)));
        assert!(game.report_list.has_report(ffb_model::report::report_id::ReportId::DEFECTING_PLAYERS));
    }

    /// Java `player.getPosition().getSkills()` (StepPlayerLoss :65) is the roster position's skills.
    /// A player decoded from a game's JSON (a FUMBBL replay) carries every skill in `skillArray`,
    /// the position's included, and the team carries the roster: a rookie with three position
    /// skills has no advancement and does not roll (1964896: nine rookies rolled after the home
    /// team conceded).
    #[test]
    fn a_json_player_s_position_skills_come_from_the_team_roster() {
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game();
        game.game_result.home.conceded = true;
        let mut p = make_player_with_extra_skills("h1", 3);
        p.position_id = "blitzer".into();
        game.team_home.players.push(p);
        let mut position = ffb_model::model::roster_position::RosterPosition::default();
        position.id = "blitzer".into();
        position.skills = vec![SkillWithValue::new(SkillId::Block), SkillWithValue::new(SkillId::Dodge),
            SkillWithValue::new(SkillId::Guard)];
        game.team_home.roster = Some(Box::new(ffb_model::model::roster::Roster { positions: vec![position], ..Default::default() }));
        game.game_result.home.player_results.insert("h1".into(), PlayerResult::default());
        StepPlayerLoss.start(&mut game, &mut GameRng::new(seed_for_d6(1)));
        assert!(!game.report_list.has_report(ReportId::DEFECTING_PLAYERS));
        assert!(!game.game_result.home.player_results["h1"].defecting);
    }

    /// No report is added when no players exceed the threshold.
    #[test]
    fn no_report_when_no_eligible_players() {
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game();
        game.game_result.home.conceded = true;
        game.conceded_legally = false;
        // Player with only 2 extra skills — below threshold.
        game.team_home.players.push(make_player_with_extra_skills("h1", 2));
        game.game_result.home.player_results.insert("h1".into(), PlayerResult::default());
        let mut step = StepPlayerLoss;
        step.start(&mut game, &mut GameRng::new(0));
        assert!(
            !game.report_list.has_report(ReportId::DEFECTING_PLAYERS),
            "must not add report when no player meets the threshold"
        );
    }
}
