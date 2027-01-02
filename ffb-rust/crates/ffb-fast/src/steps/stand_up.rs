//! bb2025 `StepStandUp`: `ffb-engine/src/step/bb2025/move_/step_stand_up.rs`.
//!
//! Ported: the pass-through (the acting player is not standing up, or has moved) and the free
//! stand-up (MA 3 or more, or a skill that stands up for free): the player is shown MOVING and
//! has moved; `standingUp` stays set, as in the engine.
//!
//! The rolled stand-up (MA below 3 without such a skill), in the engine's order:
//!
//! 1. after an answered re-roll offer: declined, or the re-roll did not work (`crate::reroll`,
//!    with its Loner roll): the failure, before any stand-up die;
//! 2. the target selection is committed;
//! 3. one d6: success on 4 or more; a player whose skill counts stand-up assists
//!    (`allowStandUpAssists`) adds one for each team-mate with tackle zones next to him that no
//!    opponent with tackle zones stands next to, and a 1 always fails;
//! 4. success: has moved, no longer standing up, shown MOVING; a pinned player goes to the
//!    failure label (nothing published), else the next step;
//! 5. a failed first roll: the re-roll offer (`reroll::ask`); with a prompt the step waits;
//! 6. the failure: PRONE and inactive (the other state bits kept), the action's used flag in
//!    the turn data (a blitz also fails the target selection), END_PLAYER_ACTION, the failure
//!    label.
//!
//! Unported: no acting player (the engine rolls), an offer `crate::reroll` does not decide, a command that is not a
//! re-roll answer.
//!
//! Payload: the label to go to on failure and the re-roll state. The engine step's kept roll
//! is not serialized; it is 0 whenever the step waits.

use crate::board::NO_SLOT;
use crate::dice::{Dice, RollKind};
use crate::enums::{Label, ParamKey, PlayerAction};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::prop;
use crate::pstate::{MOVING, PRONE};
use crate::reroll::{self, action, Answered, Offer};
use crate::rules::{Action, Ctx};
use crate::stack::Entry;
#[cfg(test)]
use crate::state::stat;
use crate::state::{ap, td, Position};
use crate::steps::Field;

pub const GOTO_ON_FAILURE: usize = 0;
/// The re-roll state (`reroll` payload convention, shift 0).
pub const RR: usize = 1;

/// Java `Constant.MINIMUM_MOVE_TO_STAND_UP`.
pub(crate) const MINIMUM_MOVE_TO_STAND_UP: i8 = 3;

pub const FIELDS: &[Field] =
    &[Field::label("gotoLabelOnFailure", GOTO_ON_FAILURE), reroll::action_field(RR, 0), reroll::source_field(RR, 0)];
/// `AbstractStepWithReRoll`'s key that no bb2025 step sets.
pub const UNSET: &[&str] = &["playerIdSingleUseReRoll"];

/// `fail_stand_up` with `handle_failed_stand_up`.
fn fail(pos: &mut Position, e: &Entry, fx: &mut Fx) -> Flow {
    let slot = pos.acting.slot;
    if let Some(ps) = pos.board.state(slot) {
        pos.board.set_state(slot, ps.change_base(PRONE).change_active(false));
    }
    let used = match pos.acting.action {
        Some(PlayerAction::Blitz | PlayerAction::BlitzMove | PlayerAction::KickEmBlitz) => td::BLITZ_USED,
        Some(PlayerAction::KickTeamMate | PlayerAction::KickTeamMateMove) => td::KTM_USED,
        Some(PlayerAction::Pass | PlayerAction::PassMove) => td::PASS_USED,
        Some(PlayerAction::ThrowTeamMate | PlayerAction::ThrowTeamMateMove) => td::TTM_USED,
        Some(PlayerAction::HandOver | PlayerAction::HandOverMove) => td::HAND_OVER_USED,
        Some(PlayerAction::Foul | PlayerAction::FoulMove) => {
            if pos.players[slot as usize].has_prop(prop::ALLOWS_ADDITIONAL_FOUL) {
                0
            } else {
                td::FOUL_USED
            }
        }
        Some(PlayerAction::SecureTheBall) => td::SECURE_THE_BALL_USED,
        Some(PlayerAction::Punt | PlayerAction::PuntMove) => td::PUNT_USED,
        _ => 0,
    };
    if used == td::BLITZ_USED {
        pos.set_blitz_used(true);
        pos.fail_target();
    } else if used != 0 {
        pos.active_turn().set_flag(used, true);
    }
    fx.publish(ParamKey::EndPlayerAction, 1);
    Flow::Goto(Label::from_u8(e.p[GOTO_ON_FAILURE] as u8))
}

/// `UtilPlayer::find_stand_up_assists`: the team-mates with tackle zones next to the player
/// that have no opponent with tackle zones next to them. A player without a square has none.
pub(crate) fn stand_up_assists(pos: &Position, slot: crate::board::Slot) -> i32 {
    let at = pos.board.coord(slot);
    if at.is_none() {
        return 0;
    }
    let home = crate::board::is_home_slot(slot);
    let mut assists = 0;
    for c in at.neighbours() {
        if !c.is_on_pitch() {
            continue;
        }
        let s = pos.board.player_at(c);
        if s == NO_SLOT || crate::board::is_home_slot(s) != home {
            continue;
        }
        if pos.board.state(s).is_some_and(|st| st.has_tacklezones()) && crate::moves::adjacent_with_tacklezones(pos, !home, c) == 0 {
            assists += 1;
        }
    }
    assists
}

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let pos = &mut ctx.pos;
    pos.active_turn().set_flag(td::TURN_STARTED, true);
    let rerolled = reroll::action_of(e.p[RR], 0) == action::STAND_UP;
    if !rerolled && (!pos.acting.flag(ap::STANDING_UP) || pos.acting.flag(ap::HAS_MOVED)) {
        return Flow::Next;
    }
    pos.g.concession_possible = false;
    let slot = pos.acting.slot;
    // Without an acting player the engine rolls. (m37 r8, class a) STANDING_UP is an acting
    // player's flag, and the step's own re-roll offer is made for the acting player only.
    if slot == NO_SLOT {
        debug_assert!(false, "StandUp: standing up without an acting player");
        return Flow::Unported;
    }
    let p = &pos.players[slot as usize];
    if pos.ma(slot) >= MINIMUM_MOVE_TO_STAND_UP || p.has_prop(prop::CAN_STAND_UP_FOR_FREE) {
        if let Some(ps) = pos.board.state(slot) {
            pos.board.set_state(slot, ps.change_base(MOVING));
        }
        pos.acting.set_flag(ap::HAS_MOVED, true);
        return Flow::Next;
    }
    let assisted = p.has_prop(prop::ALLOW_STAND_UP_ASSISTS);
    let re_rolled = match reroll::answered(pos, &mut ctx.dice, e.p[RR], 0, action::STAND_UP) {
        Answered::Unknown => {
            debug_assert!(false, "StandUp: reroll::answered never answers Unknown since m37");
            return Flow::Unported;
        }
        Answered::Failed => return fail(pos, e, fx),
        Answered::ReRoll => true,
        Answered::First => false,
    };
    pos.commit_target();
    let roll = ctx.dice.d6(RollKind::Other);
    let pos = &mut ctx.pos;
    // `DiceInterpreter::is_stand_up_successful` with the assists of a player whose skill counts
    // them (read after the roll, as the engine does; the roll changes nothing they read).
    let modifier = if assisted { stand_up_assists(pos, slot) } else { 0 };
    let ok = roll > 1 && roll + modifier > 3;
    // `ReportStandUpRoll(acting player, successful, roll, modifier, reRolled)`.
    if D::RECORDS {
        ctx.dice.report(crate::report::Rep::StandUpRoll { slot, ok, roll: roll as i8, modifier: modifier as i8, re_rolled });
    }
    let pos = &mut ctx.pos;
    if ok {
        pos.acting.set_flag(ap::HAS_MOVED, true);
        pos.acting.set_flag(ap::STANDING_UP, false);
        let mut pinned = false;
        if let Some(ps) = pos.board.state(slot) {
            let ps = ps.change_base(MOVING);
            pos.board.set_state(slot, ps);
            pinned = ps.is_pinned();
        }
        return if pinned { Flow::Goto(Label::from_u8(e.p[GOTO_ON_FAILURE] as u8)) } else { Flow::Next };
    }
    if rerolled {
        return fail(pos, e, fx);
    }
    match reroll::ask_shown(pos, &mut ctx.dice, &mut e.p[RR], 0, action::STAND_UP) {
        Offer::Unknown => {
            debug_assert!(false, "StandUp: reroll::ask never answers Unknown since m37");
            Flow::Unported
        }
        Offer::Asked => Flow::Continue,
        Offer::None => fail(pos, e, fx),
    }
}

/// `handle_command`: a declined offer clears the source; the step runs again.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    if reroll::action_of(e.p[RR], 0) != action::STAND_UP || !reroll::answer(&mut e.p[RR], 0, a.kind) {
        return Flow::Unported;
    }
    start(ctx, e, fx)
}

/// `set_parameter`: the failure label. Nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    if p.key == ParamKey::GotoLabelOnFailure {
        e.p[GOTO_ON_FAILURE] = p.v as i16;
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::{Label, PlayerAction, SkillId, StepId};
    use crate::geom::{Coord, Path};
    use crate::pstate::{PState, BIT_ACTIVE, BIT_ROOTED, PRONE};
    use crate::state::{Position, SkillSet};

    const P1: u8 = 3;

    fn ctx() -> Ctx<SeededDice> {
        Ctx { pos: Position::blank(), dice: SeededDice::new(0), path: Path::EMPTY }
    }

    /// A prone acting player of the given MA, standing up.
    fn standing_up(ma: i8) -> Ctx<SeededDice> {
        let mut c = ctx();
        c.pos.board.set_coord(P1, Coord::new(5, 5));
        c.pos.board.set_state(P1, PState(PRONE | BIT_ACTIVE | BIT_ROOTED));
        c.pos.players[P1 as usize].stats[stat::MA] = ma;
        c.pos.acting.slot = P1;
        c.pos.acting.action = Some(PlayerAction::Move);
        c.pos.acting.set_flag(ap::STANDING_UP, true);
        c
    }

    fn run(c: &mut Ctx<SeededDice>) -> Flow {
        let mut e = Entry::new(StepId::StandUp).with(GOTO_ON_FAILURE, Label::END_SELECTING as i16);
        let mut fx = Box::new(Fx::new());
        let flow = start(c, &mut e, &mut fx);
        assert!(fx.pushed().is_empty());
        flow
    }

    /// `not_standing_up_returns_next_step_immediately`: only the turn is marked started.
    #[test]
    fn a_player_that_is_not_standing_up_goes_on() {
        let mut c = standing_up(6);
        c.pos.acting.set_flag(ap::STANDING_UP, false);
        c.pos.g.concession_possible = true;
        let acting = c.pos.acting;
        assert_eq!(run(&mut c), Flow::Next);
        assert_eq!(c.pos.acting, acting);
        assert_eq!(c.pos.board.state(P1), Some(PState(PRONE | BIT_ACTIVE | BIT_ROOTED)));
        assert!(c.pos.g.concession_possible);
        assert!(c.pos.turn[0].flag(td::TURN_STARTED) && !c.pos.turn[1].flag(td::TURN_STARTED));
        assert_eq!(c.dice.calls, 0);
    }

    /// `already_moved_returns_next_step_immediately`, here for the away team's turn.
    #[test]
    fn a_player_that_has_moved_goes_on() {
        let mut c = standing_up(6);
        c.pos.g.home_playing = false;
        c.pos.acting.set_flag(ap::HAS_MOVED, true);
        c.pos.g.concession_possible = true;
        assert_eq!(run(&mut c), Flow::Next);
        assert_eq!(c.pos.board.state(P1).unwrap().base(), PRONE);
        assert!(c.pos.g.concession_possible);
        assert!(c.pos.turn[1].flag(td::TURN_STARTED) && !c.pos.turn[0].flag(td::TURN_STARTED));
    }

    /// `rolled_success_clears_standing_up_but_free_stand_up_does_not` (the free half) and
    /// `a_stood_up_player_stays_moving_for_the_rest_of_the_activation`: MOVING with the flags
    /// kept, has moved, still standing up, no die.
    #[test]
    fn a_free_stand_up_leaves_the_player_moving_and_standing_up() {
        for ma in [3, 6] {
            let mut c = standing_up(ma);
            c.pos.g.concession_possible = true;
            assert_eq!(run(&mut c), Flow::Next);
            assert_eq!(c.pos.board.state(P1), Some(PState(MOVING | BIT_ACTIVE | BIT_ROOTED)));
            assert!(c.pos.acting.flag(ap::HAS_MOVED) && c.pos.acting.flag(ap::STANDING_UP));
            assert!(!c.pos.g.concession_possible);
            assert_eq!(c.dice.calls, 0);
        }
    }

    /// A skill that stands up for free needs no roll at MA 2.
    #[test]
    fn a_free_stand_up_skill_needs_no_roll() {
        let free = SkillId::ALL.iter().copied().find(|s| crate::props::skill_props(*s).has(prop::CAN_STAND_UP_FOR_FREE));
        let free = free.expect("a skill with canStandUpForFree");
        let mut c = standing_up(2);
        let mut skills = SkillSet::EMPTY;
        skills.insert(free);
        c.pos.players[P1 as usize].set_skills(skills);
        assert_eq!(run(&mut c), Flow::Next);
        assert_eq!(c.pos.board.state(P1).unwrap().base(), MOVING);
        assert!(c.pos.acting.flag(ap::HAS_MOVED));
    }

    /// No acting player (the engine rolls): no die here.
    #[test]
    fn a_roll_without_a_player_is_unported() {
        let mut c = ctx();
        c.pos.acting.set_flag(ap::STANDING_UP, true);
        // (m37 r8) Class a: debug-asserted.
        crate::entry::assert_impossible(Flow::Unported, || run(&mut c));
        assert_eq!(c.dice.calls, 0);
    }

    /// util_player.rs `find_stand_up_assists` and `is_stand_up_successful(roll, modifier)`: a
    /// team-mate with tackle zones next to the player assists unless an opponent with tackle
    /// zones stands next to that team-mate; a 1 fails whatever the assists.
    #[test]
    fn stand_up_assists_count_for_a_player_whose_skill_allows_them() {
        use crate::pstate::STANDING;
        let assists = SkillId::ALL.iter().copied().find(|s| crate::props::skill_props(*s).has(prop::ALLOW_STAND_UP_ASSISTS));
        let assists = assists.expect("a skill with allowStandUpAssists");
        // (roll, free team-mates, marked team-mates, with the skill) → stands up.
        for (roll, free, marked, skilled, up) in [
            (&[3][..], 1, 0, true, true),
            (&[3][..], 1, 0, false, false),
            (&[2][..], 1, 0, true, false),
            (&[2][..], 2, 0, true, true),
            (&[2][..], 1, 1, true, false),
            (&[1][..], 3, 0, true, false),
            (&[4][..], 0, 0, true, true),
        ] {
            let rolls: &'static [i32] = match roll[0] {
                1 => &[1],
                2 => &[2],
                3 => &[3],
                _ => &[4],
            };
            let mut c = roller(rolls, PlayerAction::Move, 0);
            if skilled {
                let mut skills = SkillSet::EMPTY;
                skills.insert(assists);
                c.pos.players[P1 as usize].set_skills(skills);
            }
            // P1 is at (5, 5). Free helpers above, a marked one below with its marker; a prone
            // team-mate and an opponent next to P1 count for nothing.
            let mut n = 10;
            for i in 0..free {
                c.pos.board.set_coord(n, Coord::new(4 + i as i8, 4));
                c.pos.board.set_state(n, PState(STANDING));
                n += 1;
            }
            for _ in 0..marked {
                c.pos.board.set_coord(n, Coord::new(5, 6));
                c.pos.board.set_state(n, PState(STANDING));
                c.pos.board.set_coord(40, Coord::new(5, 7));
                c.pos.board.set_state(40, PState(STANDING));
                n += 1;
            }
            c.pos.board.set_coord(20, Coord::new(6, 5));
            c.pos.board.set_state(20, PState(PRONE));
            assert_eq!(stand_up_assists(&c.pos, P1), free);
            let mut fx = Box::new(Fx::new());
            let flow = start(&mut c, &mut entry(), &mut fx);
            assert_eq!(flow, if up { Flow::Next } else { FAILED }, "{roll:?} {free} {marked} {skilled}");
            assert_eq!(c.dice.main_calls(), 1);
        }
    }

    /// (m37 ledger) Timmm-ber! (`allowStandUpAssists`): a player with MA below 3 standing up
    /// adds one per free team-mate next to him to the roll (`isStandUpSuccessful`: roll > 1 and
    /// roll + assists > 3): a 2 with two helpers stands; without the skill a 2 or a 3 fails; a 1
    /// fails whatever the help.
    // Java: ffb-common/src/main/java/com/fumbbl/ffb/skill/mixed/Timmmber.java
    #[test]
    fn timmmber_counts_the_free_team_mates_on_the_stand_up_roll() {
        use crate::pstate::STANDING;
        for (rolls, skilled, up) in [
            (&[2][..], true, true),
            (&[1][..], true, false),
            (&[2][..], false, false),
            (&[3][..], false, false),
        ] {
            let rolls: &'static [i32] = match rolls[0] {
                1 => &[1],
                2 => &[2],
                _ => &[3],
            };
            let mut c = roller(rolls, PlayerAction::Move, 0);
            if skilled {
                let mut skills = SkillSet::EMPTY;
                skills.insert(SkillId::Timmmber);
                c.pos.players[P1 as usize].set_skills(skills);
                assert!(c.pos.players[P1 as usize].has_prop(prop::ALLOW_STAND_UP_ASSISTS));
            }
            // P1 is at (5, 5); two free team-mates above him.
            for (n, x) in [(10, 4), (11, 5)] {
                c.pos.board.set_coord(n, Coord::new(x, 4));
                c.pos.board.set_state(n, PState(STANDING));
            }
            assert_eq!(stand_up_assists(&c.pos, P1), 2);
            let mut fx = Box::new(Fx::new());
            let flow = start(&mut c, &mut entry(), &mut fx);
            assert_eq!(flow, if up { Flow::Next } else { FAILED }, "{rolls:?} {skilled}");
            assert_eq!(c.dice.main_calls(), 1);
        }
    }

    struct Fixed(&'static [i32], usize);
    impl Dice for Fixed {
        fn die(&mut self, sides: u32, _kind: RollKind) -> i32 {
            assert_eq!(sides, 6);
            self.1 += 1;
            self.0[self.1 - 1]
        }
        fn collections_next_int(&mut self, _bound: i32) -> i32 {
            0
        }
        fn main_calls(&self) -> u64 {
            self.1 as u64
        }
    }

    /// A prone MA 2 player standing up for `action`, with `rerolls` team re-rolls.
    fn roller(rolls: &'static [i32], action: PlayerAction, rerolls: i8) -> Box<Ctx<Fixed>> {
        let mut c = Box::new(Ctx { pos: standing_up(2).pos, dice: Fixed(rolls, 0), path: Path::EMPTY });
        c.pos.board.set_state(P1, PState(PRONE | BIT_ACTIVE));
        c.pos.acting.action = Some(action);
        c.pos.turn[0].rerolls = rerolls;
        c
    }

    fn entry() -> Entry {
        Entry::new(StepId::StandUp).with(GOTO_ON_FAILURE, Label::END_SELECTING as i16)
    }

    const FAILED: Flow = Flow::Goto(Label::END_SELECTING);

    /// `rolled_success_clears_standing_up_but_free_stand_up_does_not` (the rolled half): 4+
    /// stands up; `standingUp` is cleared; the target selection is committed.
    /// engine: step_stand_up.rs::pinned_and_successful_goes_to_label_without_end_player_action
    /// (the pinned half).
    #[test]
    fn a_rolled_stand_up_succeeds_on_four() {
        let mut c = roller(&[4], PlayerAction::Move, 0);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut entry(), &mut fx), Flow::Next);
        assert_eq!(c.pos.board.state(P1), Some(PState(MOVING | BIT_ACTIVE)));
        assert!(c.pos.acting.flag(ap::HAS_MOVED) && !c.pos.acting.flag(ap::STANDING_UP));
        assert!(fx.published(0).is_none());
        assert_eq!(c.dice.main_calls(), 1);
        // A pinned player stands up and goes to the failure label, with nothing published.
        let mut c = roller(&[6], PlayerAction::Move, 0);
        c.pos.board.set_state(P1, PState(PRONE | BIT_ACTIVE | BIT_ROOTED));
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut entry(), &mut fx), FAILED);
        assert_eq!(c.pos.board.state(P1), Some(PState(MOVING | BIT_ACTIVE | BIT_ROOTED)));
        assert!(fx.published(0).is_none());
    }

    /// engine: step_stand_up.rs::a_rolled_stand_up_commits_the_target_selection: a rolled
    /// stand-up commits the target selection whether it fails (1) or works (6); a player that
    /// is not standing up commits nothing.
    #[test]
    fn a_rolled_stand_up_commits_the_target_selection() {
        use crate::state::TargetSel;
        for roll in [&[1][..], &[6][..]] {
            let rolls: &'static [i32] = if roll[0] == 1 { &[1] } else { &[6] };
            let mut c = roller(rolls, PlayerAction::Move, 0);
            c.pos.target = Some(TargetSel::NEW);
            start(&mut c, &mut entry(), &mut Box::new(Fx::new()));
            assert!(c.pos.target.expect("state kept").committed, "roll {roll:?}");
        }
        let mut c = roller(&[6], PlayerAction::Move, 0);
        c.pos.acting.set_flag(ap::STANDING_UP, false);
        c.pos.target = Some(TargetSel::NEW);
        assert_eq!(start(&mut c, &mut entry(), &mut Box::new(Fx::new())), Flow::Next);
        assert!(!c.pos.target.unwrap().committed);
    }

    /// engine: step_stand_up.rs::pinned_and_failed_roll_still_offers_reroll: a rooted player
    /// whose roll fails is still offered the team re-roll (the step waits).
    #[test]
    fn a_pinned_player_whose_roll_fails_is_offered_the_re_roll() {
        let mut c = roller(&[1], PlayerAction::Move, 1);
        c.pos.board.set_state(P1, PState(PRONE | BIT_ACTIVE | BIT_ROOTED));
        let mut e = entry();
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert_eq!(e.p[RR], action::STAND_UP | reroll::source::TEAM << 5);
        assert!(fx.published(0).is_none());
        assert_eq!(c.pos.board.state(P1), Some(PState(PRONE | BIT_ACTIVE | BIT_ROOTED)));
    }

    /// The failure without an offer: PRONE and inactive with the other bits kept, the action's
    /// flag, END_PLAYER_ACTION, the failure label (`failed_stand_up_punt_sets_punt_used`: PUNT
    /// marks PUNT_USED).
    #[test]
    fn a_failed_stand_up_without_a_re_roll_ends_the_action() {
        for (action, flag) in [
            (PlayerAction::Move, 0),
            (PlayerAction::Blitz, td::BLITZ_USED),
            (PlayerAction::BlitzMove, td::BLITZ_USED),
            (PlayerAction::Pass, td::PASS_USED),
            (PlayerAction::HandOverMove, td::HAND_OVER_USED),
            (PlayerAction::Foul, td::FOUL_USED),
            (PlayerAction::ThrowTeamMate, td::TTM_USED),
            (PlayerAction::KickTeamMateMove, td::KTM_USED),
            (PlayerAction::SecureTheBall, td::SECURE_THE_BALL_USED),
            (PlayerAction::Punt, td::PUNT_USED),
        ] {
            let mut c = roller(&[3], action, 0);
            c.pos.board.set_state(P1, PState(PRONE | BIT_ACTIVE | BIT_ROOTED));
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut c, &mut entry(), &mut fx), FAILED, "{action:?}");
            assert_eq!(c.pos.board.state(P1), Some(PState(PRONE | BIT_ROOTED)));
            assert_eq!(fx.published(0), Some(Param { key: ParamKey::EndPlayerAction, v: 1 }));
            let t = c.pos.turn[0];
            for f in [td::BLITZ_USED, td::PASS_USED, td::HAND_OVER_USED, td::FOUL_USED, td::TTM_USED, td::KTM_USED, td::SECURE_THE_BALL_USED, td::PUNT_USED] {
                assert_eq!(t.flag(f), f == flag, "{action:?}");
            }
            assert_eq!(t.blitzing, if flag == td::BLITZ_USED { P1 } else { NO_SLOT });
            assert!(c.pos.acting.flag(ap::STANDING_UP) && !c.pos.acting.flag(ap::HAS_MOVED));
            assert_eq!(c.dice.main_calls(), 1);
        }
    }

    /// The team re-roll: offered with the source recorded; accepted, a fresh d6; declined, the
    /// failure before any die; a second failure is final.
    #[test]
    fn the_team_re_roll_is_offered_and_answered() {
        let answer = |c: &mut Ctx<Fixed>, e: &mut Entry, kind: u8| {
            let mut fx = Box::new(Fx::new());
            command(c, e, &Action::new(kind, 0, 0), &mut fx)
        };
        let mut c = roller(&[2, 5], PlayerAction::Blitz, 2);
        let mut e = entry();
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert_eq!(e.p[RR], action::STAND_UP | reroll::source::TEAM << 5);
        assert_eq!(c.pos.board.state(P1), Some(PState(PRONE | BIT_ACTIVE)));
        assert_eq!(answer(&mut c, &mut e, crate::rules::act::USE_RE_ROLL), Flow::Next);
        assert_eq!((c.dice.main_calls(), c.pos.turn[0].rerolls), (2, 1));
        assert!(!c.pos.turn[0].flag(td::BLITZ_USED) && c.pos.acting.flag(ap::HAS_MOVED));
        // Accepted, failed again.
        let mut c = roller(&[2, 3], PlayerAction::Blitz, 2);
        let mut e = entry();
        assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert_eq!(answer(&mut c, &mut e, crate::rules::act::USE_RE_ROLL), FAILED);
        assert_eq!((c.dice.main_calls(), c.pos.turn[0].rerolls), (2, 1));
        assert!(c.pos.turn[0].flag(td::BLITZ_USED));
        // Declined.
        let mut c = roller(&[2], PlayerAction::Blitz, 2);
        let mut e = entry();
        assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert_eq!(answer(&mut c, &mut e, crate::rules::act::DECLINE_RE_ROLL), FAILED);
        assert_eq!((c.dice.main_calls(), c.pos.turn[0].rerolls), (1, 2));
        assert!(c.pos.turn[0].flag(td::BLITZ_USED));
        assert_eq!(c.pos.board.state(P1), Some(PState(PRONE)));
        // Another command, and a command at a step that did not ask.
        let mut c = roller(&[2], PlayerAction::Blitz, 2);
        let mut e = entry();
        assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert_eq!(answer(&mut c, &mut e, crate::rules::act::END_TURN), Flow::Unported);
        assert_eq!(answer(&mut c, &mut entry(), crate::rules::act::USE_RE_ROLL), Flow::Unported);
    }

    /// `set_parameter_goto_label_on_failure_accepted`; other keys change nothing.
    #[test]
    fn the_failure_label_is_stored() {
        let mut e = Entry::new(StepId::StandUp);
        let p = Param { key: ParamKey::GotoLabelOnFailure, v: Label::END_SELECTING as i32 };
        assert_eq!(set_param(&mut e, &p), Recv::Pass);
        assert_eq!(e.p[GOTO_ON_FAILURE], Label::END_SELECTING as i16);
        let before = e;
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::EndPlayerAction, v: 1 }), Recv::Pass);
        assert_eq!(e, before);
    }
}
