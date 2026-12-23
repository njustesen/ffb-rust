//! Once-per-turn action limits (F6.2): `ffb-engine/src/util/turn_action_limit_service.rs`
//! `TurnActionLimitService` (server revision switch TURN_ACTION_LIMIT on).

use crate::board::{Slot, NO_SLOT};
use crate::enums::PlayerAction;
use crate::props::prop;
use crate::state::{td, Position};

/// `TurnActionLimitService.LimitedAction`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Limited {
    Blitz,
    Foul,
    Pass,
    HandOver,
    ThrowTeamMate,
    KickTeamMate,
    Bomb,
    SecureTheBall,
    Punt,
}

/// `LimitedAction::of`.
fn limited(action: Option<PlayerAction>) -> Option<Limited> {
    use PlayerAction as A;
    Some(match action? {
        A::Blitz | A::BlitzMove | A::BlitzSelect | A::KickEmBlitz | A::StandUpBlitz | A::FuriousOutburst => Limited::Blitz,
        A::Foul | A::FoulMove => Limited::Foul,
        A::Pass | A::PassMove | A::HailMaryPass => Limited::Pass,
        A::HandOver | A::HandOverMove => Limited::HandOver,
        A::ThrowTeamMate | A::ThrowTeamMateMove => Limited::ThrowTeamMate,
        A::KickTeamMate | A::KickTeamMateMove => Limited::KickTeamMate,
        A::ThrowBomb | A::HailMaryBomb | A::AllYouCanEat => Limited::Bomb,
        A::SecureTheBall => Limited::SecureTheBall,
        A::Punt | A::PuntMove => Limited::Punt,
        _ => return None,
    })
}

/// `TurnActionLimitService::allows(game, player, action)`: an action without a once-per-turn
/// limit is available; so is the acting player continuing its declared limited action;
/// otherwise the flag of the playing team's turn decides (a foul also with
/// allowsAdditionalFoul). `slot` is `NO_SLOT` for the engine's `None`.
pub fn allows(pos: &Position, slot: Slot, action: Option<PlayerAction>) -> bool {
    let Some(requested) = limited(action) else { return true };
    if slot != NO_SLOT && pos.acting.slot == slot && Some(requested) == limited(pos.acting.action) {
        return true;
    }
    let t = &pos.turn[!pos.g.home_playing as usize];
    match requested {
        Limited::Blitz => !t.flag(td::BLITZ_USED),
        Limited::Foul => {
            !t.flag(td::FOUL_USED) || (slot != NO_SLOT && pos.players[slot as usize].has_prop(prop::ALLOWS_ADDITIONAL_FOUL))
        }
        Limited::Pass => !t.flag(td::PASS_USED),
        Limited::HandOver => !t.flag(td::HAND_OVER_USED),
        Limited::ThrowTeamMate => !t.flag(td::TTM_USED),
        Limited::KickTeamMate => !t.flag(td::KTM_USED),
        Limited::Bomb => !t.flag(td::BOMB_USED),
        Limited::SecureTheBall => !t.flag(td::SECURE_THE_BALL_USED),
        Limited::Punt => !t.flag(td::PUNT_USED),
    }
}
