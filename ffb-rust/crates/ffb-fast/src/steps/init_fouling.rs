//! bb2025 `StepInitFouling`: `ffb-engine/src/step/bb2025/foul/step_init_fouling.rs`, the first
//! step of the Foul sequence.
//!
//! Ported: `execute_step` whole (the end of the turn or of the action; without an acting
//! player or a defender the step waits; a player that has fouled or a defender that cannot be
//! fouled waits; else the game's defender is set and the foul is booked), and the commands
//! `Action::EndTurn`, `Action::EndPlayerAction` and (m37 r11) `Action::Foul` (`act::FOUL`).
//!
//! The fouls count of the player's result is a record for the host carry (F17.2 W2).
//!
//! Unported: every other command (`FoulWithChainsaw`, `ChangePlayerAction`, and the
//! commands the engine step ignores and then runs `execute_step` for).
//!
//! Payload: the label to go to at the end, the defender (slot + 1, 0 = none), the flags.

use crate::board::{Slot, NO_SLOT, SLOTS};
use crate::dice::Dice;
use crate::enums::{Label, ParamKey, SkillId};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::prop;
use crate::rules::{act, Action, Ctx};
use crate::stack::Entry;
use crate::state::{ap, td};
use crate::steps::{Field, FieldKind, NO_PLAYER};

pub const GOTO_ON_END: usize = 0;
/// `foul_defender_id`: slot + 1, 0 = none.
pub const DEFENDER: usize = 1;
pub const FLAGS: usize = 2;

pub const F_END_TURN: i16 = 1 << 0;
pub const F_END_PLAYER_ACTION: i16 = 1 << 1;
pub const F_USING_CHAINSAW: i16 = 1 << 2;

pub const FIELDS: &[Field] = &[
    Field::label("gotoLabelOnEnd", GOTO_ON_END),
    Field::new("foulDefenderId", DEFENDER, FieldKind::Player, 0).plus_one(),
    Field::bit("endTurn", FLAGS, 0),
    Field::bit("endPlayerAction", FLAGS, 1),
    Field::bit("usingChainsaw", FLAGS, 2),
];
pub const UNSET: &[&str] = &[];

/// `start`.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    execute(ctx, e, fx)
}

/// `handle_command`.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    match a.kind {
        act::END_TURN => e.p[FLAGS] |= F_END_TURN,
        act::END_PLAYER_ACTION => e.p[FLAGS] |= F_END_PLAYER_ACTION,
        // (m37 r11) `Action::Foul { target_id }`: the player to foul (a foul dispatched without
        // one, `init_selecting`, waits here for it).
        act::FOUL => {
            if a.a < 0 || a.a >= SLOTS as i16 {
                return Flow::Unported;
            }
            e.p[DEFENDER] = a.a + 1;
        }
        _ => return Flow::Unported,
    }
    execute(ctx, e, fx)
}

/// `execute_step`.
fn execute<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let label = Label::from_u8(e.p[GOTO_ON_END] as u8);
    if e.p[FLAGS] & F_END_TURN != 0 {
        fx.publish(ParamKey::EndTurn, 1);
        fx.publish(ParamKey::CheckForgo, 1);
        return Flow::Goto(label);
    }
    if e.p[FLAGS] & F_END_PLAYER_ACTION != 0 {
        fx.publish(ParamKey::EndPlayerAction, 1);
        return Flow::Goto(label);
    }
    let pos = &mut ctx.pos;
    let fouler = pos.acting.slot;
    if fouler == NO_SLOT || e.p[DEFENDER] == 0 {
        return Flow::Continue;
    }
    let defender = (e.p[DEFENDER] - 1) as Slot;
    if pos.acting.flag(ap::HAS_FOULED) || pos.players[defender as usize].has_prop(prop::PREVENT_BEING_FOULED) {
        return Flow::Continue;
    }
    pos.g.defender = defender;
    pos.acting.set_flag(ap::HAS_FOULED, true);
    pos.active_turn().set_flag(td::TURN_STARTED, true);
    pos.g.concession_possible = false;
    // (F17.2 W2) The fouler's `playerResult.fouls += 1`, for the host carry.
    if D::RECORDS {
        use crate::report::{stat, Rep, Res};
        ctx.dice.report(Rep::Res(Res::Add { slot: fouler, stat: stat::FOULS, n: 1 }));
    }
    if !pos.players[fouler as usize].has_skill(SkillId::SneakiestOfTheLot) {
        pos.active_turn().set_flag(td::FOUL_USED, true);
    }
    fx.publish(ParamKey::UsingChainsaw, (e.p[FLAGS] & F_USING_CHAINSAW != 0) as i32);
    fx.publish(ParamKey::BlockDefenderId, defender as i32);
    Flow::Next
}

/// `set_parameter`; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::GotoLabelOnEnd => e.p[GOTO_ON_END] = p.v as i16,
        ParamKey::FoulDefenderId => {
            e.p[DEFENDER] = if p.v == NO_PLAYER as i32 {
                0
            } else if p.v >= 0 && p.v < SLOTS as i32 {
                p.v as i16 + 1
            } else {
                // (a) The fast core publishes a slot or none.
                debug_assert!(false, "a FOUL_DEFENDER_ID that is no slot");
                return Recv::Unknown;
            }
        }
        ParamKey::UsingChainsaw => e.p[FLAGS] = e.p[FLAGS] & !F_USING_CHAINSAW | if p.v != 0 { F_USING_CHAINSAW } else { 0 },
        _ => {}
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::StepId;
    use crate::geom::{Coord, Path};
    use crate::pstate::{PState, PRONE, STANDING};
    use crate::state::Position;

    const FOULER: Slot = 2;
    const VICTIM: Slot = crate::board::TEAM_SLOTS as Slot + 1;

    fn ctx() -> Ctx<SeededDice> {
        let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(1), path: Path::EMPTY };
        c.pos.g.home_playing = true;
        c.pos.g.concession_possible = true;
        c.pos.board.set_coord(FOULER, Coord::new(5, 5));
        c.pos.board.set_state(FOULER, PState(STANDING));
        c.pos.board.set_coord(VICTIM, Coord::new(6, 5));
        c.pos.board.set_state(VICTIM, PState(PRONE));
        c.pos.acting.slot = FOULER;
        c
    }

    fn entry(defender: Option<Slot>) -> Entry {
        let mut e = Entry::new(StepId::InitFouling);
        set_param(&mut e, &Param { key: ParamKey::GotoLabelOnEnd, v: Label::END_FOULING as i32 });
        if let Some(d) = defender {
            assert_eq!(set_param(&mut e, &Param { key: ParamKey::FoulDefenderId, v: d as i32 }), Recv::Pass);
        }
        e
    }

    /// `end_turn_goto_label`, `a_deselect_ends_the_player_action`.
    #[test]
    fn the_end_commands_go_to_the_label() {
        let mut c = ctx();
        let mut e = entry(None);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::END_TURN, 0, 0), &mut fx), Flow::Goto(Label::END_FOULING));
        assert_eq!(keys(&fx), [Some((ParamKey::EndTurn, 1)), Some((ParamKey::CheckForgo, 1)), None]);
        let mut e = entry(None);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::END_PLAYER_ACTION, 0, 0), &mut fx), Flow::Goto(Label::END_FOULING));
        assert_eq!(keys(&fx), [Some((ParamKey::EndPlayerAction, 1)), None, None]);
    }

    fn keys(fx: &Fx) -> [Option<(ParamKey, i32)>; 3] {
        [0, 1, 2].map(|n| fx.published(n).map(|p| (p.key, p.v)))
    }

    /// `no_acting_player_waits`, `no_foul_defender_waits_for_the_foul_command`.
    #[test]
    fn without_a_fouler_or_a_defender_the_step_waits() {
        let mut c = ctx();
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut entry(None), &mut fx), Flow::Continue);
        c.pos.acting.slot = NO_SLOT;
        assert_eq!(start(&mut c, &mut entry(Some(VICTIM)), &mut fx), Flow::Continue);
        assert!(fx.published(0).is_none());
        assert_eq!(c.pos.g.defender, NO_SLOT);
    }

    /// `foul_command_sets_defender_then_resolves`, `the_foul_sets_the_games_defender` (m37 r11):
    /// waiting without a defender, `Action::Foul` names him and the foul is booked; a value that
    /// is no slot is not held.
    #[test]
    fn the_foul_command_names_the_defender() {
        let mut c = ctx();
        let mut e = entry(None);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert_eq!(command(&mut c, &mut e, &Action::new(act::FOUL, VICTIM as i16, 0), &mut fx), Flow::Next);
        assert_eq!(c.pos.g.defender, VICTIM);
        assert!(c.pos.acting.flag(ap::HAS_FOULED));
        assert_eq!(keys(&fx), [Some((ParamKey::UsingChainsaw, 0)), Some((ParamKey::BlockDefenderId, VICTIM as i32)), None]);
        let mut e = entry(None);
        assert_eq!(command(&mut ctx(), &mut e, &Action::new(act::FOUL, SLOTS as i16, 0), &mut Fx::new()), Flow::Unported);
    }

    /// `valid_foul_publishes_defender_id`, `the_foul_sets_the_games_defender`.
    #[test]
    fn a_foul_is_booked() {
        let mut c = ctx();
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut entry(Some(VICTIM)), &mut fx), Flow::Next);
        assert_eq!(keys(&fx), [Some((ParamKey::UsingChainsaw, 0)), Some((ParamKey::BlockDefenderId, VICTIM as i32)), None]);
        assert_eq!(c.pos.g.defender, VICTIM);
        assert!(c.pos.acting.flag(ap::HAS_FOULED));
        assert!(c.pos.turn[0].flag(td::TURN_STARTED) && c.pos.turn[0].flag(td::FOUL_USED));
        assert!(!c.pos.g.concession_possible);
        // A player that has fouled waits.
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut entry(Some(VICTIM)), &mut fx), Flow::Continue);
    }

    /// Sneakiest of the Lot leaves the turn's foul unused.
    #[test]
    fn sneakiest_of_the_lot_keeps_the_foul() {
        let mut c = ctx();
        let mut skills = crate::state::SkillSet::EMPTY;
        skills.insert(SkillId::SneakiestOfTheLot);
        c.pos.players[FOULER as usize].set_skills(skills);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut entry(Some(VICTIM)), &mut fx), Flow::Next);
        assert!(!c.pos.turn[0].flag(td::FOUL_USED));
    }
}
