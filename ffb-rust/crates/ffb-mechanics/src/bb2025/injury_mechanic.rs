use ffb_model::enums::{Keyword, PlayerState, PlayerType, Rules, SendToBoxReason};
use ffb_model::model::{Game, Player, RosterPosition, SpecialRule, Team, TeamResult};
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::util::raise_type::RaiseType;
use ffb_model::util::util_cards::UtilCards;
use crate::mechanic::{Mechanic, MechanicType};
use crate::injury_mechanic::InjuryMechanic as InjuryMechanicTrait;

/// 1:1 translation of com.fumbbl.ffb.mechanics.bb2025.InjuryMechanic.
pub struct InjuryMechanic;

impl Default for InjuryMechanic {
    fn default() -> Self { InjuryMechanic }
}

impl Mechanic for InjuryMechanic {
    fn get_type(&self) -> MechanicType { MechanicType::INJURY }
}

impl InjuryMechanicTrait for InjuryMechanic {
    fn raised_by_nurgle_reason(&self) -> SendToBoxReason {
        SendToBoxReason::PlagueRidden
    }

    fn raised_by_nurgle_message(&self) -> String {
        " is now Plague Ridden and will join team ".into()
    }

    fn can_raise_infected_players(
        &self,
        _team: &Team,
        team_result: &TeamResult,
        attacker: Option<&Player>,
        dead_player: &Player,
    ) -> bool {
        // Java: teamResult.getRaisedDead() == 0 && attacker.hasSkillProperty(allowsRaisingLineman)
        //   && !dead_player.getPosition().getKeywords().contains(Keyword.BIG_GUY)
        //   && !dead_player.hasSkillProperty(preventRaiseFromDead)
        //   && !UtilCards.hasSkillToCancelProperty(dead_player, allowsRaisingLineman)
        // `getPosition().getKeywords()` only: a position whose type is Big Guy but that carries
        // no BIG_GUY keyword (the FUMBBL slann Kroxigor) is raised -- `is_big_guy` also counts
        // the type (nurgle vs slann_fumbbl bb2025 seed 1116352).
        team_result.raised_dead == 0
            && attacker.is_some()
            && attacker.unwrap().has_skill_property(NamedProperties::ALLOWS_RAISING_LINEMAN)
            && !dead_player.keywords.iter().any(|k| ffb_model::enums::Keyword::for_name(k) == ffb_model::enums::Keyword::BIG_GUY)
            && !dead_player.has_skill_property(NamedProperties::PREVENT_RAISE_FROM_DEAD)
            && !UtilCards::has_skill_to_cancel_property(dead_player, NamedProperties::ALLOWS_RAISING_LINEMAN)
    }

    /// §U1.5 PLAGUE_RIDDEN_BLOCK_ONLY (2ef664d8c, master 07-19): 0909
    /// `mechanics/bb2025/InjuryMechanic.java:37-41` reads `teamResult.getGame().getActingPlayer()
    /// .getPlayerAction()` and raises only when it is `isBlock()` (BLOCK, VICIOUS_VINES, BLITZ;
    /// 0909 `PlayerAction.java:167-169`). 3.2.0 `InjuryMechanic.java:36-42` has no action check (a
    /// foul casualty raised a Rotter, tape 1963722).
    fn can_raise_infected_players_in(&self, game: &Game, team: &Team, team_result: &TeamResult,
                                     attacker: Option<&Player>, dead_player: &Player) -> bool {
        if game.server_revision.is_on(ffb_model::model::server_revision::sw::PLAGUE_RIDDEN_BLOCK_ONLY) {
            use ffb_model::enums::PlayerAction;
            let is_block = matches!(game.acting_player.player_action,
                Some(PlayerAction::Block | PlayerAction::ViciousVines | PlayerAction::Blitz));
            if !is_block {
                return false;
            }
        }
        self.can_raise_infected_players(team, team_result, attacker, dead_player)
    }

    fn infected_goes_to_reserves(&self) -> bool { true }

    fn can_raise_dead(
        &self,
        team: &Team,
        team_result: &TeamResult,
        dead_player: &Player,
    ) -> bool {
        team.special_rules.iter().any(|r| r == SpecialRule::MASTERS_OF_UNDEATH.get_rule_name())
            && team_result.raised_dead == 0
            // Java :53 `deadPlayer.getStrengthWithModifiers() <= 4`
            && dead_player.strength_with_modifiers() <= 4
            && !dead_player.has_skill_property(NamedProperties::PREVENT_RAISE_FROM_DEAD)
    }

    fn raised_nurgle_type(&self) -> PlayerType { PlayerType::PlagueRidden }

    fn can_use_apo(&self, game: &Game, defender: &Player, player_state: PlayerState) -> bool {
        use crate::apothecary_mechanic::ApothecaryMechanic as ApoTrait;
        !super::apothecary_mechanic::ApothecaryMechanic::new()
            .apothecary_types(game, defender, player_state)
            .is_empty()
    }

    /// 1:1 translation of Java bb2025 `InjuryMechanic.raisePositions`:
    ///
    /// ```java
    /// return Arrays.stream(team.getRoster().getPositions())
    ///     .filter(pos -> pos.getKeywords().contains(Keyword.LINEMAN) && pos.getType() != PlayerType.STAR &&
    ///         pos.getType() != PlayerType.IRREGULAR && pos.getType() != PlayerType.INFAMOUS_STAFF)
    ///     .collect(Collectors.toList());
    /// ```
    ///
    /// This LIST is BB2025's replacement for BB2016/BB2020's single `raisedPositionId`, and it is
    /// why a roster that declares no raise position (khemri: `undead: true`, no `raisedPositionId`)
    /// still raises in BB2025 -- its one Lineman-keyword position is the one entry.
    ///
    /// Order is Java's `HashMap` iteration order of the roster's position ids (declaration order
    /// within a bucket) -- see `java_hash_map_order`.
    fn raise_positions(&self, team: &Team, rules: Rules) -> Vec<RosterPosition> {
        // Java `team.getRoster()`: the roster the team carries (a team decoded from a game's JSON,
        // whose roster id no data file has), else the data file by id (an engine-built team).
        let roster = match team.roster.as_deref().cloned()
            .or_else(|| ffb_model::data::loader::find_roster(&team.roster_id, rules)) {
            Some(r) => r,
            None => return vec![],
        };
        // Java `team.getRoster().getPositions()` is `fRosterPositionById.values()`, a HashMap keyed
        // by position id: its iteration order is the one the RAISE_DEAD dialog lists (and the
        // parity harness answers with the first entry). undead bb2025 lists Zombie before Skeleton.
        let positions = ffb_model::util::java_hash_map::java_hash_map_order(
            roster.positions.iter().collect(), |pos| pos.id.as_str());
        positions
            .into_iter()
            .filter(|pos| {
                pos.has_keyword(Keyword::LINEMAN)
                    && pos.player_type != PlayerType::Star
                    && pos.player_type != PlayerType::Irregular
                    && pos.player_type != PlayerType::InfamousStaff
            })
            .cloned()
            .collect()
    }

    fn raise_type(&self, team: &Team) -> RaiseType {
        if team.special_rules.iter().any(|r| r == SpecialRule::MASTERS_OF_UNDEATH.get_rule_name()) {
            return RaiseType::ZOMBIE;
        }
        if team.vampire_lord {
            return RaiseType::THRALL;
        }
        RaiseType::ROTTER
    }
}

impl InjuryMechanic {
    pub fn new() -> Self { InjuryMechanic }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::injury_mechanic::InjuryMechanic as InjuryMechanicTrait;

    fn empty_team(special_rules: Vec<String>) -> Team {
        empty_team_with(special_rules, false)
    }

    fn empty_team_with(special_rules: Vec<String>, vampire_lord: bool) -> Team {
        Team {
            id: "t".into(), name: "T".into(), race: "human".into(),
            roster_id: "human".into(), coach: "Coach".into(),
            rerolls: 0, apothecaries: 0, bribes: 0, master_chefs: 0,
            prayers_to_nuffle: 0, bloodweiser_kegs: 0, riotous_rookies: 0,
            cheerleaders: 0, assistant_coaches: 0, fan_factor: 0, dedicated_fans: 0,
            team_value: 0, treasury: 0, special_rules, players: vec![],
            vampire_lord, roster: None, base_icon_path: None, logo_url: None,
            necromancer: false,
        }
    }

    fn empty_team_result() -> TeamResult {
        TeamResult::default()
    }

    fn bare_player() -> Player {
        Player::default()
    }

    /// Java bb2025 InjuryMechanic.canRaiseDead :51-55 compares `getStrengthWithModifiers()` (base
    /// strength plus the temporary stat modifiers), where bb2020 :45-49 compares `getStrength()`.
    #[test]
    fn can_raise_dead_compares_the_strength_with_modifiers() {
        let m = InjuryMechanic::new();
        let team = empty_team(vec![SpecialRule::MASTERS_OF_UNDEATH.get_rule_name().to_string()]);
        let mut dead = bare_player();
        dead.strength = 5;
        assert!(!m.can_raise_dead(&team, &empty_team_result(), &dead));
        dead.add_temporary_stat_mod_limited("test", ffb_model::model::player::STAT_ST, -1, (1, 8));
        assert_eq!(dead.strength_with_modifiers(), 4);
        assert!(m.can_raise_dead(&team, &empty_team_result(), &dead));
    }

    /// Java bb2025 InjuryMechanic.raisePositions :68-73 reads `team.getRoster().getPositions()`:
    /// the roster the team carries. A team decoded from a game's JSON (a FUMBBL replay) carries a
    /// roster whose id no data file has (FUMBBL replay 1965906: an undead team raising a dead
    /// player asked SELECT_POSITION in Java and raised nothing in Rust).
    #[test]
    fn raise_positions_come_from_the_roster_the_team_carries() {
        let m = InjuryMechanic::new();
        let mut team = empty_team(vec![]);
        team.roster_id = "fumbbl_roster_not_in_the_data_files".into();
        let position = |id: &str, keywords: &[&str]| RosterPosition {
            id: id.into(),
            keywords: keywords.iter().map(|k| k.to_string()).collect(),
            player_type: PlayerType::Regular,
            ..RosterPosition::default()
        };
        team.roster = Some(Box::new(ffb_model::model::Roster {
            id: team.roster_id.clone(),
            positions: vec![
                position("zombie", &["Human", "Lineman", "Undead", "Zombie"]),
                position("wight", &["Blitzer", "Undead"]),
                position("skeleton", &["Human", "Lineman", "Skeleton", "Undead"]),
            ],
            ..ffb_model::model::Roster::default()
        }));
        let mut ids: Vec<String> = m.raise_positions(&team, Rules::Bb2025).into_iter().map(|p| p.id).collect();
        ids.sort();
        assert_eq!(ids, vec!["skeleton".to_string(), "zombie".to_string()]);
    }

    #[test]
    fn can_raise_infected_blocked_if_raised_dead_nonzero() {
        let m = InjuryMechanic::new();
        let team = empty_team(vec![]);
        let mut tr = empty_team_result();
        tr.raised_dead = 1;
        let dead = bare_player();
        assert!(!m.can_raise_infected_players(&team, &tr, None, &dead));
    }

    #[test]
    fn can_raise_infected_false_without_attacker() {
        let m = InjuryMechanic::new();
        let team = empty_team(vec![]);
        let tr = empty_team_result();
        let dead = bare_player();
        assert!(!m.can_raise_infected_players(&team, &tr, None, &dead));
    }

    /// Java bb2025 InjuryMechanic.canRaiseInfectedPlayers (:36-43): the dead player's POSITION
    /// KEYWORDS decide Big Guy. A Big Guy type without the keyword (FUMBBL slann Kroxigor) is
    /// raised by a Nurgle's Rot attacker; the keyword blocks it.
    #[test]
    fn can_raise_infected_reads_the_big_guy_keyword_not_the_type() {
        use ffb_model::enums::SkillId;
        use ffb_model::model::skill_def::SkillWithValue;
        let m = InjuryMechanic::new();
        let team = empty_team(vec![]);
        let tr = empty_team_result();
        let mut attacker = bare_player();
        attacker.starting_skills = vec![SkillWithValue::new(SkillId::NurglesRot)];
        let mut kroxigor = bare_player();
        kroxigor.is_big_guy = true;
        kroxigor.player_type = ffb_model::enums::PlayerType::BigGuy;
        assert!(m.can_raise_infected_players(&team, &tr, Some(&attacker), &kroxigor), "type only: raised");
        kroxigor.keywords = vec!["Big Guy".into()];
        assert!(!m.can_raise_infected_players(&team, &tr, Some(&attacker), &kroxigor), "keyword: not raised");
    }

    /// §U1.5 PLAGUE_RIDDEN_BLOCK_ONLY (upstream 2ef664d8c, master 07-19; tape 1963722, a foul
    /// casualty). 3.2.0 `mechanics/bb2025/InjuryMechanic.java:36-42` raises whatever the acting
    /// player's action; 0909 `InjuryMechanic.java:37-41` only when `playerAction.isBlock()`
    /// (`PlayerAction.java:167-169`: BLOCK, VICIOUS_VINES, BLITZ).
    #[test]
    fn plague_ridden_raises_only_during_a_block_from_the_switch_on() {
        use ffb_model::enums::{PlayerAction, SkillId};
        use ffb_model::model::server_revision::ServerRevision;
        use ffb_model::model::skill_def::SkillWithValue;
        let m = InjuryMechanic::new();
        let team = empty_team(vec![]);
        let tr = empty_team_result();
        let mut attacker = bare_player();
        attacker.starting_skills = vec![SkillWithValue::new(SkillId::NurglesRot)];
        let dead = bare_player();
        let mut game = ffb_model::model::Game::new(empty_team(vec![]), empty_team(vec![]), Rules::Bb2025);
        for (action, at_0909) in [(Some(PlayerAction::Foul), false), (None, false),
                                  (Some(PlayerAction::Block), true), (Some(PlayerAction::Blitz), true),
                                  (Some(PlayerAction::ViciousVines), true), (Some(PlayerAction::Stab), false)] {
            game.acting_player.player_action = action;
            game.server_revision = ServerRevision::base();
            assert!(m.can_raise_infected_players_in(&game, &team, &tr, Some(&attacker), &dead), "3.2.0 {action:?}");
            game.server_revision = ServerRevision::at("0909").unwrap();
            assert_eq!(m.can_raise_infected_players_in(&game, &team, &tr, Some(&attacker), &dead), at_0909,
                "0909 {action:?}");
        }
    }

    #[test]
    fn infected_goes_to_reserves_true() {
        assert!(InjuryMechanic::new().infected_goes_to_reserves());
    }

    #[test]
    fn raise_type_zombie_for_masters_of_undeath() {
        let m = InjuryMechanic::new();
        let team = empty_team(vec![SpecialRule::MASTERS_OF_UNDEATH.get_rule_name().into()]);
        assert_eq!(m.raise_type(&team), RaiseType::ZOMBIE);
    }

    #[test]
    fn raise_type_rotter_without_special_rule() {
        let m = InjuryMechanic::new();
        let team = empty_team(vec![]);
        assert_eq!(m.raise_type(&team), RaiseType::ROTTER);
    }

    #[test]
    fn raise_type_thrall_for_vampire_lord() {
        let m = InjuryMechanic::new();
        let team = empty_team_with(vec![], true);
        assert_eq!(m.raise_type(&team), RaiseType::THRALL);
    }

    #[test]
    fn raise_type_zombie_takes_priority_over_vampire_lord() {
        let m = InjuryMechanic::new();
        let team = empty_team_with(
            vec![SpecialRule::MASTERS_OF_UNDEATH.get_rule_name().into()],
            true,
        );
        assert_eq!(m.raise_type(&team), RaiseType::ZOMBIE);
    }

    #[test]
    fn can_use_apo_false_when_no_apothecaries() {
        use ffb_model::enums::{PS_SERIOUS_INJURY, Rules};
        let mut home = empty_team(vec![]);
        let p = bare_player();
        home.players.push(p.clone());
        let game = ffb_model::model::Game::new(home, empty_team(vec![]), Rules::Bb2025);
        assert!(!InjuryMechanic::new().can_use_apo(&game, &p, PlayerState(PS_SERIOUS_INJURY)));
    }

    #[test]
    fn can_use_apo_true_when_team_has_apo() {
        use ffb_model::enums::{PS_SERIOUS_INJURY, Rules};
        let mut home = empty_team(vec![]);
        let p = bare_player();
        home.players.push(p.clone());
        let mut game = ffb_model::model::Game::new(home, empty_team(vec![]), Rules::Bb2025);
        game.turn_data_home.apothecaries = 1;
        assert!(InjuryMechanic::new().can_use_apo(&game, &p, PlayerState(PS_SERIOUS_INJURY)));
    }
}
