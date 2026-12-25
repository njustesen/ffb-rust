//! bb2025 `StepInitFeeding`: `ffb-engine/src/step/bb2025/shared/step_init_feeding.rs`.
//!
//! Ported: the path of a player that is not hungry (no acting player, no blood lust, or fed
//! already): END_PLAYER_ACTION and END_TURN are published and the step goes to its label. Of a
//! hungry player: the turnover without a bite (feeding not allowed, or the player has no
//! tacklezones), with the ball it stands on set moving, the confusion, and `has_fed`.
//!
//! The victim offer (`FeedingVictimService::find_victims`, for a hungry player with
//! tacklezones when feeding is allowed): the defender is cleared; the victims are the thralls
//! of the playing team on the squares next to the player and, for a player with an unused
//! `canBiteOpponents` skill, the opponents next to him who are no star with a strength of 3 or
//! less (`PlayerData::star`). With one the step waits for the FEED choice; with none the turn
//! ends as above. The answer "nobody" (`SELECT_NONE`) ends the turn as above; any other command
//! asks again, as the engine does.
//!
//! Unported: a named victim (the bite: an injury of its own type); a hungry player with
//! tacklezones and no square.
//!
//! Not carried: the dialog, the sound, the "failed to bite" report.
//!
//! Payload: the label to go to, feeding allowed, end turn. `end_player_action` is in
//! `Entry::phase` ([`PH_END_PLAYER_ACTION`]): the engine step writes no JSON key for it (Java
//! does not either), so it can be neither loaded nor compared. The engine's
//! `feed_on_player_choice` lives for one execution on every ported path.

use crate::board::{is_home_slot, NO_SLOT};
use crate::dice::Dice;
use crate::enums::{Label, ParamKey};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::prop;
use crate::pstate::{KNOCKED_OUT, RESERVE};
use crate::reroll::has_unused_skill_with;
use crate::rules::{act, Action, Ctx};
use crate::stack::Entry;
use crate::state::{ap, Position};
use crate::steps::{Field, FieldKind};

pub const GOTO_ON_END: usize = 0;
/// `feeding_allowed`: 0 = `Some(false)`; anything else stands for `Some(true)` and `None`,
/// which the engine step does not tell apart.
pub const FEEDING_ALLOWED: usize = 1;
pub const END_TURN: usize = 3;
/// `end_player_action`, bit 0 of `Entry::phase`.
pub const PH_END_PLAYER_ACTION: u8 = 1;

fn end_player_action(e: &Entry) -> i32 {
    (e.phase & PH_END_PLAYER_ACTION != 0) as i32
}

/// `FeedingVictimService::find_victims`: is there a victim next to the acting player, a thrall
/// of the playing team or, when `bite_opponents` (an unused `canBiteOpponents` skill), an
/// opponent who is no star with a strength (with modifiers) of 3 or less
/// (`find_opponents_to_feed_on`). `None`: the acting player has no square.
fn victim_adjacent(pos: &Position, bite_opponents: bool) -> Option<bool> {
    let at = pos.board.coord(pos.acting.slot);
    if !at.is_some() {
        return None;
    }
    for c in at.neighbours() {
        if !c.is_on_pitch() {
            continue;
        }
        let s = pos.board.player_at(c);
        if s == NO_SLOT {
            continue;
        }
        let p = &pos.players[s as usize];
        if is_home_slot(s) == pos.g.home_playing {
            if p.thrall {
                return Some(true);
            }
        } else if bite_opponents && !p.star && p.stats[crate::state::stat::ST] <= MAX_OPPONENT_STRENGTH {
            return Some(true);
        }
    }
    Some(false)
}

/// `FeedingVictimService::MAX_OPPONENT_STRENGTH`.
const MAX_OPPONENT_STRENGTH: i8 = 3;

/// `CatchScatterThrowInMode::ScatterBall` (the engine enum's discriminant).
pub const SCATTER_BALL: i32 = 17;

/// The engine step writes no `endPlayerAction` key (Java does not either).
pub const FIELDS: &[Field] = &[
    Field::label("gotoLabelOnEnd", GOTO_ON_END),
    Field::new("feedingAllowed", FEEDING_ALLOWED, FieldKind::Bool, 1),
    Field::flag("endTurn", END_TURN),
];
/// Set only between the FEED command and the end of the same execution.
pub const UNSET: &[&str] = &["feedOnPlayerChoice"];

/// `start` → `execute_step`.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    run(ctx, e, fx, false)
}

/// `execute_step`; `nobody`: the FEED choice was answered with no victim
/// (`feed_on_player_choice = Some(false)`).
fn run<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx, nobody: bool) -> Flow {
    let pos = &mut ctx.pos;
    if e.p[GOTO_ON_END] == Label::None as i16 {
        return Flow::Next;
    }
    let label = Label::from_u8(e.p[GOTO_ON_END] as u8);
    let slot = pos.acting.slot;
    if slot == NO_SLOT || !pos.acting.flag(ap::SUFFERING_BLOOD_LUST) || pos.acting.flag(ap::HAS_FED) {
        fx.publish(ParamKey::EndPlayerAction, end_player_action(e));
        fx.publish(ParamKey::EndTurn, e.p[END_TURN] as i32);
        return Flow::Goto(label);
    }
    // `feed_on_player_choice`: `None` at the start of every execution but the answer.
    let declined = e.p[FEEDING_ALLOWED] == 0 || nobody;
    let state = pos.board.state(slot);
    if state.is_some_and(|s| s.has_tacklezones()) && !declined {
        // `game.defender_id = None`, then the victims.
        pos.g.defender = NO_SLOT;
        let bite_opponents = has_unused_skill_with(pos, slot, prop::CAN_BITE_OPPONENTS);
        match victim_adjacent(pos, bite_opponents) {
            None => return Flow::Unported,
            // The FEED choice.
            Some(true) => return Flow::Continue,
            Some(false) => {}
        }
    }
    // No bite: the turn ends.
    e.p[END_TURN] = 1;
    if let Some(s) = state {
        if !s.is_casualty() && s.base() != KNOCKED_OUT && s.base() != RESERVE {
            let at = pos.board.coord(slot);
            if at.is_some() && at == pos.g.ball {
                pos.g.ball_moving = true;
                fx.publish(ParamKey::CatchScatterThrowInMode, SCATTER_BALL);
            }
            pos.board.set_state(slot, s.change_confused(true));
        }
    }
    pos.acting.set_flag(ap::HAS_FED, true);
    fx.publish(ParamKey::EndPlayerAction, end_player_action(e));
    fx.publish(ParamKey::EndTurn, e.p[END_TURN] as i32);
    Flow::Next
}

/// `handle_command`: the FEED choice with no victim declines; a command that is not the FEED
/// choice runs `execute_step`. A named victim (the bite) is not ported.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    match a.kind {
        act::SELECT_NONE => run(ctx, e, fx, true),
        act::ACTIVATE | act::MOVE | act::END_PLAYER_ACTION | act::END_TURN => start(ctx, e, fx),
        _ => Flow::Unported,
    }
}

/// `set_parameter`: the four keys are stored; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::GotoLabelOnEnd => e.p[GOTO_ON_END] = p.v as i16,
        ParamKey::FeedingAllowed => e.p[FEEDING_ALLOWED] = p.v as i16,
        ParamKey::EndPlayerAction => e.phase = e.phase & !PH_END_PLAYER_ACTION | if p.v != 0 { PH_END_PLAYER_ACTION } else { 0 },
        ParamKey::EndTurn => e.p[END_TURN] = p.v as i16,
        _ => {}
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::Slot;
    use crate::dice::SeededDice;
    use crate::enums::{PlayerAction, StepId};
    use crate::geom::{Coord, Path};
    use crate::machine::{Halt, Machine, Steps};
    use crate::pstate::{PState, BIT_ACTIVE, BIT_CONFUSED, MOVING, PRONE};
    use crate::state::{PlayerData, Position};

    const VAMP: Slot = 2;

    /// Runs the step over one waiting step that records every parameter it is handed.
    struct Probe;
    struct PCtx {
        ctx: Ctx<SeededDice>,
        seen: Vec<Param>,
        flow: Option<Flow>,
    }

    impl Steps for Probe {
        type Ctx = PCtx;
        type Action = Action;
        fn ported(_step: StepId) -> bool {
            true
        }
        fn start(c: &mut PCtx, e: &mut Entry, fx: &mut Fx) -> Flow {
            if e.step == StepId::InitFeeding {
                let flow = super::start(&mut c.ctx, e, fx);
                c.flow = Some(flow);
                flow
            } else {
                Flow::Continue
            }
        }
        fn command(_c: &mut PCtx, _e: &mut Entry, _a: &Action, _fx: &mut Fx) -> Flow {
            Flow::Continue
        }
        fn set_param(c: &mut PCtx, e: &mut Entry, p: &Param) -> Recv {
            if e.step == StepId::InitFeeding {
                super::set_param(e, p)
            } else {
                c.seen.push(*p);
                Recv::Pass
            }
        }
        fn on_push(_c: &mut PCtx, _seq: &[Entry]) {}
        fn finished(_c: &PCtx) -> bool {
            false
        }
    }

    fn step(feeding_allowed: bool, end_player_action: bool, end_turn: bool) -> Entry {
        let mut e = Entry::new(StepId::InitFeeding);
        for (key, v) in [
            (ParamKey::GotoLabelOnEnd, Label::END_FEEDING as i32),
            (ParamKey::FeedingAllowed, feeding_allowed as i32),
            (ParamKey::EndPlayerAction, end_player_action as i32),
            (ParamKey::EndTurn, end_turn as i32),
        ] {
            assert_eq!(set_param(&mut e, &Param { key, v }), Recv::Pass);
        }
        e
    }

    fn game() -> Ctx<SeededDice> {
        Ctx { pos: Position::blank(), dice: SeededDice::new(0), path: Path::EMPTY }
    }

    /// A hungry vampire at (5,5).
    fn hungry(base: u32) -> Ctx<SeededDice> {
        let mut c = game();
        c.pos.board.set_coord(VAMP, Coord::new(5, 5));
        c.pos.board.set_state(VAMP, PState(base | BIT_ACTIVE));
        c.pos.acting.slot = VAMP;
        c.pos.acting.action = Some(PlayerAction::Move);
        c.pos.acting.set_flag(ap::SUFFERING_BLOOD_LUST, true);
        c
    }

    /// The step, then a step labelled END_FEEDING that waits: the flow, the parameters the
    /// waiting step saw, the step that waits, and the game.
    fn run(ctx: Ctx<SeededDice>, e: Entry) -> (Flow, Vec<Param>, Label, Ctx<SeededDice>) {
        let mut m: Machine<Action> = Machine::new();
        assert!(m.stack.push_sequence(&[
            e,
            Entry::new(StepId::NoOp),
            Entry::labelled(StepId::NoOp, Label::END_FEEDING),
        ]));
        let mut c = PCtx { ctx, seen: Vec::new(), flow: None };
        let mut fx = Box::new(Fx::new());
        let halt = m.run::<Probe>(&mut c, &mut fx);
        let flow = c.flow.unwrap();
        if flow == Flow::Unported {
            assert_eq!(halt, Halt::Unported(StepId::InitFeeding));
            return (flow, c.seen, Label::None, c.ctx);
        }
        assert_eq!(halt, Halt::Decision);
        let at = m.current().unwrap().label;
        // Only the top step of the stack was asked: it does not consume.
        (flow, c.seen, at, c.ctx)
    }

    fn params(end_player_action: i32, end_turn: i32) -> Vec<Param> {
        // The probe walk hands each parameter to both steps below.
        let mut v = Vec::new();
        for p in [
            Param { key: ParamKey::EndPlayerAction, v: end_player_action },
            Param { key: ParamKey::EndTurn, v: end_turn },
        ] {
            v.push(p);
            v.push(p);
        }
        v
    }

    /// `no_acting_player_goes_to_label`, with the two parameters in the engine's order.
    #[test]
    fn no_acting_player_goes_to_the_label() {
        let (flow, seen, at, _) = run(game(), step(true, true, false));
        assert_eq!(flow, Flow::Goto(Label::END_FEEDING));
        assert_eq!(seen, params(1, 0));
        assert_eq!(at, Label::END_FEEDING);
    }

    /// `not_blood_lusting_goes_to_label`: a plain player, whatever the feeding flag.
    #[test]
    fn a_player_without_blood_lust_goes_to_the_label() {
        for allowed in [true, false] {
            let mut c = hungry(MOVING);
            c.pos.acting.set_flag(ap::SUFFERING_BLOOD_LUST, false);
            c.pos.g.defender = 7;
            let (flow, seen, at, c) = run(c, step(allowed, false, true));
            assert_eq!(flow, Flow::Goto(Label::END_FEEDING));
            assert_eq!(seen, params(0, 1));
            assert_eq!(at, Label::END_FEEDING);
            assert!(!c.pos.acting.flag(ap::HAS_FED));
            assert_eq!(c.pos.g.defender, 7);
            assert_eq!(c.pos.board.state(VAMP), Some(PState(MOVING | BIT_ACTIVE)));
        }
    }

    /// `already_fed_goes_to_label`.
    #[test]
    fn a_player_that_fed_goes_to_the_label() {
        let mut c = hungry(MOVING);
        c.pos.acting.set_flag(ap::HAS_FED, true);
        let (flow, seen, _, _) = run(c, step(true, false, false));
        assert_eq!(flow, Flow::Goto(Label::END_FEEDING));
        assert_eq!(seen, params(0, 0));
    }

    /// `execute_step`: without a label the step goes on and publishes nothing.
    #[test]
    fn no_label_goes_on() {
        let mut e = step(true, true, true);
        e.p[GOTO_ON_END] = Label::None as i16;
        let (flow, seen, at, _) = run(hungry(MOVING), e);
        assert_eq!(flow, Flow::Next);
        assert!(seen.is_empty());
        assert_eq!(at, Label::None);
    }

    /// `feeding_not_allowed_bites_spectator_and_ends_turn`, `feeding_marks_has_fed_and_nothing_else`,
    /// `bite_spectator_sets_confused`.
    #[test]
    fn feeding_not_allowed_ends_the_turn_and_confuses() {
        let mut c = hungry(MOVING);
        c.pos.g.defender = 7;
        let (flow, seen, at, c) = run(c, step(false, true, false));
        assert_eq!(flow, Flow::Next);
        // Next step: the unlabelled one; it is the stack top, so only it is asked... and the
        // labelled step below it.
        assert_eq!(seen, params(1, 1));
        assert_eq!(at, Label::None);
        assert!(c.pos.acting.flag(ap::HAS_FED));
        assert!(c.pos.acting.flag(ap::SUFFERING_BLOOD_LUST));
        assert!(!crate::acting::acted(&c.pos));
        assert_eq!(c.pos.board.state(VAMP), Some(PState(MOVING | BIT_ACTIVE | BIT_CONFUSED)));
        // The defender is cleared only before the victim offer.
        assert_eq!(c.pos.g.defender, 7);
        assert!(!c.pos.g.ball_moving);
    }

    /// `execute_step`: the ball the hungry player stands on is set moving and scatters.
    #[test]
    fn the_ball_of_a_player_that_does_not_feed_scatters() {
        let mut c = hungry(MOVING);
        c.pos.g.ball = Coord::new(5, 5);
        c.pos.g.ball_in_play = true;
        let (flow, seen, _, c) = run(c, step(false, false, false));
        assert_eq!(flow, Flow::Next);
        assert!(c.pos.g.ball_moving);
        let scatter = Param { key: ParamKey::CatchScatterThrowInMode, v: SCATTER_BALL };
        assert_eq!(seen[..2], [scatter, scatter]);
        assert_eq!(seen[2..], params(0, 1)[..]);
    }

    /// `knocked_out_vampire_gets_no_failed_to_bite_event`: a player that left the pitch is not
    /// confused, the turn still ends.
    #[test]
    fn a_knocked_out_player_is_not_confused() {
        let mut c = hungry(MOVING);
        c.pos.board.set_state(VAMP, PState(KNOCKED_OUT));
        let (flow, seen, _, c) = run(c, step(true, false, false));
        assert_eq!(flow, Flow::Next);
        assert_eq!(seen, params(0, 1));
        assert_eq!(c.pos.board.state(VAMP), Some(PState(KNOCKED_OUT)));
        assert!(c.pos.acting.flag(ap::HAS_FED));
    }

    /// A hungry player without tacklezones is offered no victim, also when feeding is allowed.
    #[test]
    fn a_prone_hungry_player_ends_the_turn() {
        let (flow, seen, _, c) = run(hungry(PRONE), step(true, false, false));
        assert_eq!(flow, Flow::Next);
        assert_eq!(seen, params(0, 1));
        assert_eq!(c.pos.board.state(VAMP), Some(PState(PRONE | BIT_ACTIVE | BIT_CONFUSED)));
    }

    /// `the_feed_offer_clears_the_defender`; without a thrall next to the player there is no
    /// offer and the turn ends.
    #[test]
    fn without_a_victim_the_turn_ends() {
        let mut c = hungry(MOVING);
        c.pos.g.defender = 7;
        // A thrall two squares away, a team-mate that is no thrall and an opposing thrall
        // next to the player: no victim.
        c.pos.board.set_coord(4, Coord::new(7, 5));
        c.pos.players[4].thrall = true;
        c.pos.board.set_coord(5, Coord::new(6, 5));
        c.pos.board.set_coord(40, Coord::new(4, 5));
        c.pos.players[40].thrall = true;
        c.pos.g.home_playing = true;
        let (flow, seen, _, c) = run(c, step(true, false, false));
        assert_eq!(flow, Flow::Next);
        assert_eq!(seen, params(0, 1));
        assert_eq!(c.pos.g.defender, NO_SLOT);
        assert!(c.pos.acting.flag(ap::HAS_FED));
        assert_eq!(c.pos.board.state(VAMP), Some(PState(MOVING | BIT_ACTIVE | BIT_CONFUSED)));
    }

    /// A hungry vampire with a thrall next to it.
    fn with_thrall() -> Ctx<SeededDice> {
        let mut c = hungry(MOVING);
        c.pos.g.home_playing = true;
        c.pos.g.defender = 7;
        c.pos.board.set_coord(4, Coord::new(6, 6));
        c.pos.board.set_state(4, PState(crate::pstate::STANDING | BIT_ACTIVE));
        c.pos.players[4].thrall = true;
        c
    }

    /// `execute_step`: with a victim the step waits for the FEED choice; the answer "nobody"
    /// (`handle_command`, an empty `SelectPlayer`) ends the turn; another command asks again;
    /// a named victim is not ported.
    #[test]
    fn the_feed_choice_is_offered_and_declined() {
        let mut c = with_thrall();
        let mut e = step(true, true, false);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert_eq!(c.pos.g.defender, NO_SLOT);
        assert!(!c.pos.acting.flag(ap::HAS_FED));
        assert!(fx.published(0).is_none());
        assert_eq!(e, step(true, true, false));
        assert_eq!(command(&mut c, &mut e, &Action::new(act::END_TURN, 0, 0), &mut fx), Flow::Continue);
        assert_eq!(command(&mut c, &mut e, &Action::new(act::SELECT_PLAYER, 4, 0), &mut fx), Flow::Unported);
        assert_eq!(command(&mut c, &mut e, &Action::new(act::SELECT_NONE, 0, 0), &mut fx), Flow::Next);
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::EndPlayerAction, v: 1 }));
        assert_eq!(fx.published(1), Some(Param { key: ParamKey::EndTurn, v: 1 }));
        assert!(c.pos.acting.flag(ap::HAS_FED));
        assert!(c.pos.acting.flag(ap::SUFFERING_BLOOD_LUST));
        assert_eq!(c.pos.board.state(VAMP), Some(PState(MOVING | BIT_ACTIVE | BIT_CONFUSED)));
        assert_eq!(c.dice.calls, 0);
    }

    /// feeding_victim_service.rs `find_victims` / `find_opponents_to_feed_on` (no engine test of
    /// their own; step_init_feeding.rs `biting_an_opponent_marks_tasty_morsel_on_the_acting_player`
    /// offers such an opponent): a player with an unused `canBiteOpponents` skill is offered the
    /// opponents next to him who are no star and have a strength of 3 or less; a star, a
    /// stronger opponent, one two squares away or a used skill leave no victim.
    #[test]
    fn a_player_who_bites_opponents_is_offered_the_weak_ones() {
        let skill = crate::enums::SkillId::ALL
            .iter()
            .copied()
            .find(|s| crate::props::skill_props(*s).has(prop::CAN_BITE_OPPONENTS))
            .unwrap();
        let biter = |opp: PlayerData, at: Coord, used: bool| {
            let mut c = hungry(MOVING);
            c.pos.g.home_playing = true;
            let mut skills = crate::state::SkillSet::EMPTY;
            skills.insert(skill);
            c.pos.players[VAMP as usize].set_skills(skills);
            if used {
                c.pos.used[VAMP as usize].insert(skill);
            }
            c.pos.players[40] = opp;
            c.pos.board.set_coord(40, at);
            c.pos.board.set_state(40, PState(crate::pstate::STANDING | BIT_ACTIVE));
            c
        };
        let weak = PlayerData::new([6, 3, 3, 4, 8], crate::state::SkillSet::EMPTY, crate::props::PropSet::EMPTY);
        let strong = PlayerData::new([6, 4, 3, 4, 8], crate::state::SkillSet::EMPTY, crate::props::PropSet::EMPTY);
        let mut star = weak;
        star.star = true;
        let next = Coord::new(6, 6);
        let mut fx = Box::new(Fx::new());
        let mut c = biter(weak, next, false);
        assert_eq!(start(&mut c, &mut step(true, false, false), &mut fx), Flow::Continue);
        assert_eq!(c.pos.g.defender, NO_SLOT);
        for (opp, at, used) in [(strong, next, false), (star, next, false), (weak, Coord::new(7, 7), false), (weak, next, true)] {
            let mut c = biter(opp, at, used);
            assert_eq!(start(&mut c, &mut step(true, false, false), &mut fx), Flow::Next);
            assert!(c.pos.acting.flag(ap::HAS_FED));
        }
    }

    /// `set_parameter_feeding_allowed`, `set_parameter_end_turn`.
    #[test]
    fn the_four_parameters_are_stored() {
        let e = step(true, true, true);
        assert_eq!(e.p[GOTO_ON_END], Label::END_FEEDING as i16);
        assert_eq!((e.p[FEEDING_ALLOWED], e.phase & PH_END_PLAYER_ACTION, e.p[END_TURN]), (1, 1, 1));
        assert_eq!(step(true, false, true).phase, 0);
        let mut other = e;
        assert_eq!(set_param(&mut other, &Param { key: ParamKey::CheckForgo, v: 1 }), Recv::Pass);
        assert_eq!(other, e);
    }

    /// `handle_command`: a command that is not the FEED choice runs the step.
    #[test]
    fn another_command_runs_the_step() {
        let mut c = game();
        let mut e = step(true, false, false);
        let mut fx = Box::new(Fx::new());
        let a = Action::new(act::END_TURN, 0, 0);
        assert_eq!(command(&mut c, &mut e, &a, &mut fx), Flow::Goto(Label::END_FEEDING));
        assert_eq!(command(&mut c, &mut e, &Action::new(200, 0, 0), &mut fx), Flow::Unported);
    }
}
