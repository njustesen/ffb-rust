//! Upstream `com.fumbbl.ffb.util.bb2025.TurnActionLimitService` (added in ffb-server by
//! `49b73d029`, master 2026-10-27; moved to ffb-common by `346b2bc39` the same day, unchanged to
//! the head). Behind the server revision switch `TURN_ACTION_LIMIT` (§U1.5 group 2).

use ffb_model::enums::PlayerAction;
use ffb_model::model::game::Game;
use ffb_model::model::property::named_properties::NamedProperties;

/// Java `TurnActionLimitService.LimitedAction`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LimitedAction { Blitz, Foul, Pass, HandOver, ThrowTeamMate, KickTeamMate, Bomb, SecureTheBall, Punt }

impl LimitedAction {
    /// Java `LimitedAction.of(playerAction)` (:58-98).
    fn of(player_action: Option<PlayerAction>) -> Option<Self> {
        use PlayerAction as A;
        Some(match player_action? {
            A::Blitz | A::BlitzMove | A::BlitzSelect | A::KickEmBlitz | A::StandUpBlitz | A::FuriousOutburst => Self::Blitz,
            A::Foul | A::FoulMove => Self::Foul,
            A::Pass | A::PassMove | A::HailMaryPass => Self::Pass,
            A::HandOver | A::HandOverMove => Self::HandOver,
            A::ThrowTeamMate | A::ThrowTeamMateMove => Self::ThrowTeamMate,
            A::KickTeamMate | A::KickTeamMateMove => Self::KickTeamMate,
            A::ThrowBomb | A::HailMaryBomb | A::AllYouCanEat => Self::Bomb,
            A::SecureTheBall => Self::SecureTheBall,
            A::Punt | A::PuntMove => Self::Punt,
            _ => return None,
        })
    }
}

/// Java `TurnActionLimitService`.
#[derive(Debug, Default, Clone, Copy)]
pub struct TurnActionLimitService;

impl TurnActionLimitService {
    pub fn new() -> Self { Self }

    /// Java `isActionAvailable(game, player, playerAction)` (:17-54): an action without a
    /// once-per-turn limit is available; so is the acting player continuing its declared limited
    /// action; otherwise the turn's flag decides (a Foul also with allowsAdditionalFoul).
    pub fn is_action_available(&self, game: &Game, player_id: Option<&str>, player_action: Option<PlayerAction>) -> bool {
        let Some(requested) = LimitedAction::of(player_action) else { return true };
        if let Some(pid) = player_id {
            if game.acting_player.player_id.as_deref() == Some(pid)
                && Some(requested) == LimitedAction::of(game.acting_player.player_action)
            {
                return true;
            }
        }
        let turn_data = game.turn_data();
        match requested {
            LimitedAction::Blitz => !turn_data.blitz_used,
            LimitedAction::Foul => !turn_data.foul_used
                || player_id.and_then(|id| game.player(id))
                    .is_some_and(|p| p.has_skill_property(NamedProperties::ALLOWS_ADDITIONAL_FOUL)),
            LimitedAction::Pass => !turn_data.pass_used,
            LimitedAction::HandOver => !turn_data.hand_over_used,
            LimitedAction::ThrowTeamMate => !turn_data.ttm_used,
            LimitedAction::KickTeamMate => !turn_data.ktm_used,
            LimitedAction::Bomb => !turn_data.bomb_used,
            LimitedAction::SecureTheBall => !turn_data.secure_the_ball_used,
            LimitedAction::Punt => !turn_data.punt_used,
        }
    }

    /// The step gate: true before the switch (3.2.0 has no such check) and for bb2016 / bb2020
    /// (the service is bb2025's), else `is_action_available`.
    pub fn allows(game: &Game, player_id: Option<&str>, player_action: Option<PlayerAction>) -> bool {
        !Self::applies(game) || Self::new().is_action_available(game, player_id, player_action)
    }

    /// Whether the bb2025 steps consult the service: bb2025 from the switch on.
    pub fn applies(game: &Game) -> bool {
        game.rules == ffb_model::enums::Rules::Bb2025
            && game.server_revision.is_on(ffb_model::model::server_revision::sw::TURN_ACTION_LIMIT)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use ffb_model::enums::Rules;

    fn game() -> Game {
        let mut g = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025);
        g.home_playing = true;
        g
    }

    /// TurnActionLimitService.java:17-21 + :31-52: unlimited actions always pass; a used turn
    /// flag refuses its actions (KTM by ktmUsed).
    #[test]
    fn a_used_once_per_turn_action_is_refused() {
        let mut g = game();
        let s = TurnActionLimitService::new();
        assert!(s.is_action_available(&g, Some("x"), Some(PlayerAction::Move)));
        assert!(s.is_action_available(&g, Some("x"), Some(PlayerAction::BlitzMove)));
        g.turn_data_mut().blitz_used = true;
        g.turn_data_mut().ktm_used = true;
        assert!(!s.is_action_available(&g, Some("x"), Some(PlayerAction::BlitzMove)));
        assert!(!s.is_action_available(&g, Some("x"), Some(PlayerAction::FuriousOutburst)));
        assert!(!s.is_action_available(&g, Some("x"), Some(PlayerAction::KickTeamMate)));
        assert!(s.is_action_available(&g, Some("x"), Some(PlayerAction::ThrowTeamMate)));
        assert!(s.is_action_available(&g, None, None));
    }

    /// :24-28: the acting player refining its declared action (PASS_MOVE -> PASS) passes even
    /// with the flag set.
    #[test]
    fn the_acting_player_may_continue_its_declared_action() {
        let mut g = game();
        g.acting_player.set_player("a".into(), PlayerAction::PassMove);
        g.turn_data_mut().pass_used = true;
        let s = TurnActionLimitService::new();
        assert!(s.is_action_available(&g, Some("a"), Some(PlayerAction::Pass)));
        assert!(!s.is_action_available(&g, Some("b"), Some(PlayerAction::Pass)));
    }

    /// The gate is open at the base and in bb2020.
    #[test]
    fn the_gate_is_open_before_the_switch() {
        let mut g = game();
        g.turn_data_mut().blitz_used = true;
        assert!(!TurnActionLimitService::allows(&g, Some("x"), Some(PlayerAction::Blitz)));
        g.server_revision = ffb_model::model::server_revision::ServerRevision::at("0909").unwrap();
        assert!(TurnActionLimitService::allows(&g, Some("x"), Some(PlayerAction::Blitz)), "0909 predates 49b73d029");
        g.server_revision = ffb_model::model::server_revision::ServerRevision::at("1121").unwrap();
        assert!(!TurnActionLimitService::allows(&g, Some("x"), Some(PlayerAction::Blitz)));
        g.rules = Rules::Bb2020;
        assert!(TurnActionLimitService::allows(&g, Some("x"), Some(PlayerAction::Blitz)));
    }
}
