//! `StepDumpOff` (common) with the bb2025 `DumpOffBehaviour` hook:
//! `ffb-engine/src/step/action/block/step_dump_off.rs`,
//! `ffb-engine/src/skill_behaviour/bb2025/dump_off_behaviour.rs` (`execute`).
//!
//! Ported: the pass block of a dump-off (nothing happens); the check whether Dump-Off can be
//! offered (the defender has the skill, holds the ball on his square, is not distracted); the
//! offer (the step waits for the defender's coach) and its answer (`act::USE_SKILL`); a declined
//! offer (the target selection is committed); an accepted one: the turn mode is saved and
//! becomes DUMP_OFF, the selected player (else the defender) throws a DUMP_OFF, the step goes
//! back on the stack under the Pass sequence; and its return when the pass is done (the turn
//! mode restored, no thrower).
//!
//! Payload: DEFENDER_POSITION; USING (`using_dump_off`: 0 not asked, 1 no, 2 yes); OLD_TURN_MODE
//! (discriminant + 1, 0 none). `phase` bit 2: DEFENDER_POSITION was written by a parameter. A
//! new entry's payload is all zero and zero is "no position" (the engine step's default);
//! square (0, 0), whose packed word is zero too, is told apart by the bit. A stack loaded
//! through `FIELDS` has no bit: there a position of square (0, 0) reads as "none".

use crate::board::NO_SLOT;
use crate::dice::Dice;
use crate::enums::{ParamKey, PlayerAction, SkillId, TurnMode};
use crate::geom::Coord;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::rules::{act, Action, Ctx};
use crate::stack::Entry;
use crate::state::Position;
use crate::steps::end_turn::set_turn_mode;
use crate::steps::hit_and_run::TURN_MODE_NAMES;
use crate::steps::{Field, FieldKind};

pub const DEFENDER_POSITION: usize = 0;
/// `using_dump_off`: [`NOT_ASKED`], [`NOT_USING`], [`USING`] (the JSON boolean + 1).
pub const USING: usize = 1;
pub const NOT_ASKED: i16 = 0;
pub const NOT_USING: i16 = 1;
pub const USING_IT: i16 = 2;
/// `old_turn_mode`: discriminant + 1, 0 = none.
pub const OLD_TURN_MODE: usize = 2;
/// `Entry::phase` bit: DEFENDER_POSITION arrived as a parameter.
pub const PH_POSITION_WRITTEN: u8 = 1 << 2;

pub const FIELDS: &[Field] = &[
    Field::new("defenderPosition", DEFENDER_POSITION, FieldKind::Coord, 0).written(PH_POSITION_WRITTEN),
    Field::flag("usingDumpOff", USING).plus_one(),
    Field::new("oldTurnMode", OLD_TURN_MODE, FieldKind::Names(TURN_MODE_NAMES), 0).plus_one(),
];
pub const UNSET: &[&str] = &[];

/// `can_use_dump_off` for bb2025.
fn can_use_dump_off(pos: &Position, e: &Entry) -> bool {
    let defender = pos.g.defender;
    if defender == NO_SLOT || !pos.players[defender as usize].has_skill(SkillId::DumpOff) {
        return false;
    }
    // `state.defenderPosition`, else the defender's square.
    let word = e.p[DEFENDER_POSITION];
    let position = if word == Coord::NONE.pack() || (word == 0 && e.phase & PH_POSITION_WRITTEN == 0) {
        pos.board.coord(defender)
    } else {
        Coord::unpack(word)
    };
    if position.is_none() {
        return false;
    }
    if pos.g.ball != position || pos.g.ball_moving {
        return false;
    }
    !pos.board.state(defender).is_some_and(|s| s.is_confused() || s.is_hypnotized())
}

/// `start` (`execute_step` → `dump_off_behaviour::execute`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    // `UtilServerDialog.hideDialog` first.
    if D::RECORDS {
        crate::report::hide_dialog(&mut ctx.dice);
    }
    let pos = &mut ctx.pos;
    // Pass blockers moving during a dump-off trigger no second one.
    if pos.g.turn_mode == TurnMode::DumpOffPassBlock {
        return Flow::Next;
    }
    // The pass is done: the turn mode before it comes back, nobody throws.
    if pos.g.turn_mode == TurnMode::DumpOff {
        if e.p[OLD_TURN_MODE] != 0 {
            set_turn_mode(pos, TurnMode::from_u8(e.p[OLD_TURN_MODE] as u8 - 1));
        }
        pos.g.thrower = NO_SLOT;
        return Flow::Next;
    }
    match e.p[USING] {
        NOT_ASKED => {
            if can_use_dump_off(pos, e) {
                // The offer to the defender's coach (`DialogSkillUseParameter`, the timer stopped).
                if D::RECORDS {
                    crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::SKILL_USE, true);
                }
                return Flow::Continue;
            }
            e.p[USING] = NOT_USING;
            Flow::Next
        }
        // Declined: the target selection is committed (and a report).
        NOT_USING => {
            pos.commit_target();
            // `ReportSkillUse(selected player else defender, Dump-off, false, null)`.
            if D::RECORDS {
                let who = match pos.target {
                    Some(t) => t.selected,
                    None => pos.g.defender,
                };
                ctx.dice.report(crate::report::Rep::SkillUse { slot: who, skill: SkillId::DumpOff, used: false, use_: crate::report::su::NONE, null_skill: false });
            }
            Flow::Next
        }
        _ => {
            // Accepted: the selected player, else the defender, throws during DUMP_OFF; this
            // step comes back under the Pass sequence.
            pos.commit_target();
            let thrower = match pos.target {
                Some(t) => t.selected,
                None => pos.g.defender,
            };
            e.p[OLD_TURN_MODE] = pos.g.turn_mode as i16 + 1;
            set_turn_mode(pos, TurnMode::DumpOff);
            pos.g.thrower = thrower;
            pos.g.thrower_action = Some(PlayerAction::DumpOff);
            pos.g.defender_action = Some(PlayerAction::DumpOff);
            // `DialogDefenderActionParameter`, the timer stopped.
            if D::RECORDS {
                crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::DEFENDER_ACTION, true);
            }
            fx.push_self();
            crate::seqs::pass(fx, &crate::seqs::PassParams { target_coordinate: Coord::NONE });
            Flow::Next
        }
    }
}

/// `handle_command`: the answer to the offer (`record_answer`, whatever skill it names), then
/// `execute_step`. Unported: any other command.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    if a.kind != act::USE_SKILL {
        return Flow::Unported;
    }
    // (12-29, class d) A dump-off by a player of the active team (a block on a team-mate who
    // holds the ball and has Dump-Off; DumpOffBehaviour checks no team): the Pass sequence's
    // dump-off branch is ported for the defender of the opposing team only (pass_steps
    // `run`). Refused here, before any die (the eng self-play, black_orc v dark_elf 61559).
    if a.a != 0 && e.p[USING] == NOT_ASKED && ctx.pos.g.turn_mode != TurnMode::DumpOff {
        let mut p = ctx.pos;
        p.commit_target();
        let thrower = match p.target {
            Some(t) => t.selected,
            None => p.g.defender,
        };
        if thrower == NO_SLOT || thrower == p.acting.slot || p.is_active_team(thrower) {
            return Flow::Unported;
        }
    }
    e.p[USING] = if a.a != 0 { USING_IT } else { NOT_USING };
    start(ctx, e, fx)
}

/// `set_parameter`; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    if p.key == ParamKey::DefenderPosition {
        e.p[DEFENDER_POSITION] = p.v as i16;
        e.phase |= PH_POSITION_WRITTEN;
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::StepId;
    use crate::geom::Path;
    use crate::props::PropSet;
    use crate::pstate::{PState, BIT_ACTIVE, BIT_CONFUSED, BIT_HYPNOTIZED, STANDING};
    use crate::state::{PlayerData, SkillSet};

    const ATT: u8 = 1;
    const DEF: u8 = 40;

    /// step_dump_off.rs `make_game`: the attacker on (5, 5), the defender on (6, 5).
    fn game(defender_skills: &[SkillId]) -> Ctx<SeededDice> {
        let mut set = SkillSet::EMPTY;
        for s in defender_skills {
            set.insert(*s);
        }
        let mut pos = Position::blank();
        pos.players[DEF as usize] = PlayerData::new([6, 3, 3, 4, 8], set, PropSet::EMPTY);
        pos.acting.slot = ATT;
        pos.g.defender = DEF;
        pos.board.set_coord(ATT, Coord::new(5, 5));
        pos.board.set_coord(DEF, Coord::new(6, 5));
        pos.board.set_state(ATT, PState(STANDING | BIT_ACTIVE));
        pos.board.set_state(DEF, PState(STANDING));
        Ctx { pos, dice: SeededDice::new(1), path: Path::EMPTY }
    }

    /// An entry of the Move sequence: it never got a DEFENDER_POSITION.
    fn entry() -> Entry {
        Entry::new(StepId::DumpOff)
    }

    fn run(ctx: &mut Ctx<SeededDice>, e: &mut Entry) -> Flow {
        start(ctx, e, &mut Box::new(Fx::new()))
    }

    /// step_dump_off.rs `no_dump_off_skill_returns_next_no_event`. Without the skill the
    /// position is never read, so a new entry is exact too.
    #[test]
    fn without_the_skill_the_step_goes_on() {
        let mut ctx = game(&[]);
        let mut e = Entry::new(StepId::DumpOff);
        assert_eq!(run(&mut ctx, &mut e), Flow::Next);
        assert_eq!(e.p[USING], NOT_USING);
        ctx.pos.g.defender = NO_SLOT;
        assert_eq!(run(&mut ctx, &mut Entry::new(StepId::DumpOff)), Flow::Next);
    }

    /// step_dump_off.rs `defender_has_skill_but_no_ball_returns_next_with_declined_event`.
    #[test]
    fn a_defender_without_the_ball_is_not_asked() {
        let mut ctx = game(&[SkillId::DumpOff]);
        ctx.pos.g.ball = Coord::new(3, 3);
        let mut e = Entry::new(StepId::DumpOff);
        let p = Param { key: ParamKey::DefenderPosition, v: Coord::new(6, 5).pack() as i32 };
        assert_eq!(set_param(&mut e, &p), Recv::Pass);
        assert_eq!(run(&mut ctx, &mut e), Flow::Next);
        assert_eq!(e.p[USING], NOT_USING);
        // A moving ball on his square, or a distracted defender: not asked either.
        ctx.pos.g.ball = Coord::new(6, 5);
        ctx.pos.g.ball_moving = true;
        assert_eq!(run(&mut ctx, &mut entry()), Flow::Next);
        ctx.pos.g.ball_moving = false;
        for bit in [BIT_CONFUSED, BIT_HYPNOTIZED] {
            ctx.pos.board.set_state(DEF, PState(STANDING | bit));
            assert_eq!(run(&mut ctx, &mut entry()), Flow::Next);
        }
    }

    /// step_dump_off.rs `ball_at_defender_with_skill_prompts_skill_use`: the offer waits, with
    /// the held position and with the defender's own square.
    #[test]
    fn the_offer_waits() {
        let mut ctx = game(&[SkillId::DumpOff]);
        ctx.pos.g.ball = Coord::new(6, 5);
        let mut e = entry();
        assert_eq!(run(&mut ctx, &mut e), Flow::Continue);
        assert_eq!(e.p[USING], NOT_ASKED);
        let mut e = Entry::new(StepId::DumpOff);
        set_param(&mut e, &Param { key: ParamKey::DefenderPosition, v: Coord::new(6, 5).pack() as i32 });
        assert_eq!(run(&mut ctx, &mut e), Flow::Continue);
        // The held position wins over the defender's square.
        let mut e = Entry::new(StepId::DumpOff);
        set_param(&mut e, &Param { key: ParamKey::DefenderPosition, v: Coord::new(7, 5).pack() as i32 });
        assert_eq!(run(&mut ctx, &mut e), Flow::Next);
        // A new entry holds no position: the defender's square.
        assert_eq!(run(&mut ctx, &mut Entry::new(StepId::DumpOff)), Flow::Continue);
    }

    /// step_dump_off.rs `using_dump_off_true_sets_turn_mode_and_thrower`,
    /// `using_dump_off_true_sets_thrower_action_not_acting_player_action`,
    /// `using_dump_off_pushes_itself_and_the_real_pass_sequence`,
    /// `defender_has_skill_but_declines_adds_skill_use_report`: a yes saves the turn mode,
    /// makes the defender the DUMP_OFF thrower and pushes the step under the Pass sequence; a no
    /// commits the target selection and goes on; any other command is not held.
    #[test]
    fn the_answer_to_the_offer() {
        use crate::state::TargetSel;
        let mut ctx = game(&[SkillId::DumpOff]);
        ctx.pos.g.ball = Coord::new(6, 5);
        ctx.pos.g.turn_mode = TurnMode::Blitz;
        let mut e = entry();
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut ctx, &mut e, &mut fx), Flow::Continue);
        let yes = Action::new(act::USE_SKILL, 1, SkillId::DumpOff as i16);
        assert_eq!(command(&mut ctx, &mut e, &yes, &mut fx), Flow::Next);
        assert_eq!(e.p[USING], USING_IT);
        assert_eq!(e.p[OLD_TURN_MODE], TurnMode::Blitz as i16 + 1);
        assert_eq!(ctx.pos.g.turn_mode, TurnMode::DumpOff);
        assert_eq!((ctx.pos.g.thrower, ctx.pos.g.thrower_action, ctx.pos.g.defender_action), (DEF, Some(PlayerAction::DumpOff), Some(PlayerAction::DumpOff)));
        let mut want = Box::new(Fx::new());
        crate::seqs::pass(&mut want, &crate::seqs::PassParams { target_coordinate: Coord::NONE });
        assert_eq!(fx.pushed(), want.pushed());
        assert_eq!(fx.pushed()[0].step, StepId::InitPassing);
        // A target selection names the thrower and is committed. (12-29: a player of the
        // opposing team; the engine test's selection of the attacker is refused below.)
        let mut ctx = game(&[SkillId::DumpOff]);
        ctx.pos.g.ball = Coord::new(6, 5);
        let mut t = TargetSel::NEW;
        t.selected = DEF + 1;
        ctx.pos.target = Some(t);
        let mut e = entry();
        assert_eq!(command(&mut ctx, &mut e, &yes, &mut Box::new(Fx::new())), Flow::Next);
        assert_eq!(ctx.pos.g.thrower, DEF + 1);
        assert!(ctx.pos.target.is_some_and(|t| t.committed));
        // (12-29, class d) A thrower of the active team (the acting player, or a team-mate
        // defender: DumpOffBehaviour checks no team) is refused before anything changes: the
        // Pass sequence's dump-off is ported for the opposing team's defender only.
        for thrower in [ATT, ATT + 1] {
            let mut ctx = game(&[SkillId::DumpOff]);
            ctx.pos.g.ball = Coord::new(6, 5);
            let mut t = TargetSel::NEW;
            t.selected = thrower;
            ctx.pos.target = Some(t);
            let mut e = entry();
            let before = (e, ctx.pos.g);
            assert_eq!(command(&mut ctx, &mut e, &yes, &mut Box::new(Fx::new())), Flow::Unported);
            assert_eq!((e, ctx.pos.g), before);
        }
        // No.
        let mut ctx = game(&[SkillId::DumpOff]);
        ctx.pos.g.ball = Coord::new(6, 5);
        ctx.pos.target = Some(TargetSel::NEW);
        let mut e = entry();
        let no = Action::new(act::USE_SKILL, 0, SkillId::DumpOff as i16);
        assert_eq!(command(&mut ctx, &mut e, &no, &mut Box::new(Fx::new())), Flow::Next);
        assert_eq!((e.p[USING], ctx.pos.g.turn_mode, ctx.pos.g.thrower), (NOT_USING, TurnMode::Regular, NO_SLOT));
        assert!(ctx.pos.target.is_some_and(|t| t.committed));
        assert_eq!(command(&mut ctx, &mut entry(), &Action::new(act::END_TURN, 0, 0), &mut Box::new(Fx::new())), Flow::Unported);
    }

    /// dump_off_behaviour.rs `a_dump_off_pass_block_offers_no_dump_off`: turn mode and thrower
    /// stay, nothing is asked.
    #[test]
    fn a_dump_off_pass_block_offers_no_dump_off() {
        let mut ctx = game(&[SkillId::DumpOff]);
        ctx.pos.g.ball = Coord::new(6, 5);
        ctx.pos.g.turn_mode = TurnMode::DumpOffPassBlock;
        ctx.pos.g.thrower = DEF;
        let mut e = entry();
        assert_eq!(run(&mut ctx, &mut e), Flow::Next);
        assert_eq!(ctx.pos.g.turn_mode, TurnMode::DumpOffPassBlock);
        assert_eq!(ctx.pos.g.thrower, DEF);
        assert_eq!(e.p[USING], NOT_ASKED);
    }

    /// step_dump_off.rs `dump_off_turn_mode_restores_old_mode`: when the pass is done the
    /// saved turn mode comes back and nobody throws.
    #[test]
    fn the_end_of_the_dump_off_pass_restores_the_turn_mode() {
        let mut ctx = game(&[]);
        ctx.pos.g.turn_mode = TurnMode::DumpOff;
        ctx.pos.g.thrower = DEF;
        let mut e = entry();
        e.p[USING] = USING_IT;
        e.p[OLD_TURN_MODE] = TurnMode::Blitz as i16 + 1;
        assert_eq!(run(&mut ctx, &mut e), Flow::Next);
        assert_eq!((ctx.pos.g.turn_mode, ctx.pos.g.thrower), (TurnMode::Blitz, NO_SLOT));
    }
}
