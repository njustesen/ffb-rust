/// 1:1 translation of com.fumbbl.ffb.server.handler.talk.TalkHandlerInjuryTest.
/// Test variant of TalkHandlerInjury — applies injury to player's lasting injury list.
use ffb_model::model::game::Game;
use ffb_model::model::team::Team;
use ffb_model::enums::InjuryAttribute;
use crate::handler::talk::identity_command_adapter::IdentityCommandAdapter;
use crate::handler::talk::talk_handler::TalkHandler;
use crate::handler::talk::talk_handler_injury::TalkHandlerInjury;
use crate::handler::talk::talk_requirements::{Client, Environment};

pub struct TalkHandlerInjuryTest {
    base: TalkHandlerInjury,
}

impl TalkHandlerInjuryTest {
    /// Java: `TalkHandlerInjuryTest()`.
    pub fn new() -> Self {
        let adapter = IdentityCommandAdapter::new();
        Self {
            base: TalkHandlerInjury::new(&adapter, Client::Player, Environment::TestGame, Default::default()),
        }
    }

    pub fn base(&self) -> &TalkHandler { self.base.base() }

    /// Java: `handle` — delegates to TalkHandlerInjury with test game settings.
    pub fn handle(&self, team: &Team, commands: &[String]) -> Vec<(String, Option<InjuryAttribute>)> {
        self.base.handle(team, commands)
    }

    /// Java: `applyInjury(FantasyFootballServer, GameState, RosterPlayer, SeriousInjury)` —
    /// adds the injury to the player's lasting-injury list and recalculates stats, then
    /// returns the info message Java would have sent via `communication.sendPlayerTalk`.
    ///
    /// Java calls `lastingInjury.getName()` unconditionally (no null-check), so a `None`
    /// attribute here mirrors that latent NPE via `.expect(...)`.
    /// Java `applyInjury` (TalkHandlerInjuryTest.java): `player.addLastingInjury(lastingInjury)`,
    /// `player.updatePosition(player.getPosition(), true, rules, gameId)` (stats from the position
    /// with the lasting injuries applied), then `sendAddPlayer` + `sendPlayerTalk` (the dispatch's).
    ///
    /// The null injury (an unknown token, or an attribute the edition lacks): Java's
    /// `addLastingInjury(null)` adds nothing (RosterPlayer.java:182-186), `updatePosition` and
    /// `sendAddPlayer` still run, then `lastingInjury.getName()` throws -- the talk becomes chat.
    /// The error says whether the AddPlayer went out before the failure.
    pub fn apply_injury(&self, game: &mut Game, player_id: &str, attribute: Option<InjuryAttribute>) -> Result<Vec<String>, (bool, String)> {
        let resolved = attribute.and_then(|attr| TalkHandlerInjury::resolve_lasting_injury(game, attr));
        let rules = game.rules;
        let team = if game.team_home.player(player_id).is_some() { &mut game.team_home } else { &mut game.team_away };
        let Team { players, roster, .. } = team;
        let player = players.iter_mut().find(|p| p.id == player_id).ok_or((false, "no such player".to_string()))?;
        if let Some((kind, _)) = &resolved {
            player.lasting_injuries.push(Some(*kind));
            player.stat_injuries.push(*kind);
        }
        let position_id = player.position_id.clone();
        let position = roster.as_deref_mut().and_then(|r| r.position_mut(&position_id));
        player.update_position_with_stats(rules, position).map_err(|e| (false, e))?;
        match resolved {
            Some((_, name)) => Ok(vec![format!("Player {} suffers injury {name}.", player.name)]),
            None => Err((true, "lastingInjury is null (NullPointerException in Java)".to_string())),
        }
    }
}

impl Default for TalkHandlerInjuryTest {
    fn default() -> Self { Self::new() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffb_model::enums::{PlayerType, PlayerGender, Rules};
    use std::collections::HashSet as Set;

    fn make_player(id: &str, nr: i32) -> ffb_model::model::player::Player {
        ffb_model::model::player::Player {
            id: id.into(), name: format!("Player{nr}"), nr, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Set::new(), niggling_injuries: 0, stat_injuries: vec![],
            current_spps: 0, career_spps: 0, race: None, is_big_guy: false,
            ..Default::default()
        }
    }

    fn make_team(id: &str, players: Vec<ffb_model::model::player::Player>) -> Team {
        Team {
            id: id.into(), name: "Team".into(), race: "Human".into(), roster_id: "human".into(),
            coach: "Coach".into(), rerolls: 0, apothecaries: 0, bribes: 0, master_chefs: 0,
            prayers_to_nuffle: 0, bloodweiser_kegs: 0, riotous_rookies: 0, cheerleaders: 0,
            assistant_coaches: 0, fan_factor: 0, dedicated_fans: 0, team_value: 0, treasury: 0,
            special_rules: vec![], players, vampire_lord: false, roster: None, base_icon_path: None, logo_url: None, necromancer: false,
        }
    }

    /// Java TalkHandlerInjuryTest.applyInjury with the null injury: nothing added
    /// (addLastingInjury skips null), the stats recomputed and the AddPlayer sent, then
    /// `getName()` throws -- an error that says the AddPlayer went out. BB2016 has no PA injury
    /// (forAttribute null): the same, not a panic.
    #[test]
    fn apply_injury_without_an_injury_fails_after_the_add_player() {
        let h = TalkHandlerInjuryTest::new();
        for (rules, attribute) in [(Rules::Bb2025, None), (Rules::Bb2016, Some(InjuryAttribute::PA))] {
            let home = make_team("home", vec![make_player("p1", 1)]);
            let mut game = Game::new(home, make_team("away", vec![]), rules);
            let err = h.apply_injury(&mut game, "p1", attribute).unwrap_err();
            assert!(err.0, "the AddPlayer was sent before the throw");
            assert!(game.team_home.player("p1").unwrap().lasting_injuries.is_empty());
        }
    }

    /// TalkHandlerInjuryTest.applyInjury: the lasting injury is added and `updatePosition`
    /// recomputes the stats from the position (MA 6 -> 5 for a -MA injury).
    #[test]
    fn apply_injury_adds_the_injury_and_recomputes_the_stats() {
        let h = TalkHandlerInjuryTest::new();
        let mut home = make_team("home", vec![make_player("p1", 1)]);
        home.roster = Some(Box::new(ffb_model::model::roster::Roster {
            positions: vec![ffb_model::model::roster_position::RosterPosition {
                id: "lineman".into(), movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
                ..Default::default()
            }],
            ..Default::default()
        }));
        let mut game = Game::new(home, make_team("away", vec![]), Rules::Bb2025);
        let info = h.apply_injury(&mut game, "p1", Some(InjuryAttribute::MA)).unwrap();
        let p = game.team_home.player("p1").unwrap();
        assert_eq!(p.movement, 5);
        assert_eq!(p.lasting_injuries.len(), 1);
        assert!(info[0].starts_with("Player Player1 suffers injury"));
    }

    #[test]
    fn resolve_lasting_injury_is_wired_up_before_the_stats_recalculation_stub() {
        // Confirms the injury-factory lookup itself (this task's blocker) now succeeds
        // and produces the expected kind/name, independent of the still-unported
        // stats-recalculation step exercised by the should_panic test above.
        let home = make_team("home", vec![make_player("p1", 1)]);
        let game = Game::new(home, make_team("away", vec![]), Rules::Bb2025);
        let (kind, name) = TalkHandlerInjury::resolve_lasting_injury(&game, InjuryAttribute::NI).unwrap();
        assert_eq!(kind, ffb_model::enums::SeriousInjuryKind::SeriousInjuryNi);
        assert_eq!(name, "Serious Injury (NI)");
    }
}
