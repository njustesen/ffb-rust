//! Then I Started Blastin' (bb2025 Blastin' Solves Everything, `canBlastRemotePlayer`):
//! `ffb-engine/src/step/bb2025/step_then_i_started_blastin.rs` and
//! `step/mixed/step_end_then_i_started_blastin.rs`, in full. The sequence is
//! `seqs::then_i_started_blastin`.

/// bb2025 `StepThenIStartedBlastin`.
///
/// `execute_step`:
/// 1. No acting player: the next step. Without the acting player's unused skill with
///    `canBlastRemotePlayer` and not re-rolling: the next step. Re-rolling without a source: the
///    failure (below).
/// 2. Outside the turn mode THEN_I_STARTED_BLASTIN: the last turn mode is saved in the step
///    (`oldTurnMode`), the turn mode becomes THEN_I_STARTED_BLASTIN, the step waits for the
///    target.
/// 3. The skill is marked used (the player's own set and the activation's); one d6, 3 or more.
///    A success hits the defender (none: the next step). A failed first roll raises the re-roll
///    offer (`reroll::offer_with`, no skill re-rolls it; the step waits with the team re-roll as
///    source); else the failure.
///
/// The failure: a 1 hits the acting player; otherwise the playing team changes and the step
/// waits for the opponent's target.
///
/// `hit_player`: a player with no square restores the turn modes, the next step. Else
/// `InjuryTypeThenIStartedBlastin` ([`crate::injury::handle_blastin`]) and its drop-player
/// context (the end of the turn when the hit player holds the ball and is of the playing team,
/// eligible for Safe Pair of Hands, the armour break required), the turn modes restored,
/// DROP_PLAYER_CONTEXT and END_PLAYER_ACTION published, the next step.
///
/// The restore: the turn mode becomes the last one (REGULAR for none), the last one the saved
/// one.
///
/// Commands: a player (`act::SELECT_PLAYER`, CLIENT_TARGET_SELECTED) becomes the defender; with
/// the acting player on the playing team `execute_step`, else the playing team changes back and
/// the player is hit. CLIENT_END_TURN restores the turn modes and publishes END_PLAYER_ACTION,
/// the next step. The re-roll answers: a declined offer or a source that does not work is the
/// failure, a working source `execute_step`.
///
/// Unported (nothing changed): a thrower with several skills of the property or the property
/// through a temporary one, an offer or a source `reroll` does not decide, a hit
/// [`crate::injury::handle_blastin`] does not hold, any other command (the Squig Rage action
/// change among them).
///
/// Payload: the re-roll state ([`RR`], the `reroll` convention with the step's own action list
/// [`ACTION_NAMES`]), the roll, the end label, the saved turn mode (discriminant + 1, 0 = none).
pub mod blastin {
    use crate::board::{is_home_slot, Slot, NO_SLOT, SLOTS};
    use crate::dice::{Dice, RollKind};
    use crate::enums::{ParamKey, TurnMode};
    use crate::geom::Coord;
    use crate::injury::{handle_blastin, DropCtx};
    use crate::machine::{Flow, Fx, Param, Recv};
    use crate::props::prop;
    use crate::reroll::{self, Answered, Offer};
    use crate::rules::{act, Action, Ctx};
    use crate::stack::Entry;
    use crate::state::Position;
    use crate::steps::end_turn::set_turn_mode;
    use crate::steps::hit_and_run::TURN_MODE_NAMES;
    use crate::steps::{Field, FieldKind};

    /// The re-roll state (`reroll` convention, shift 0, the actions of [`ACTION_NAMES`]).
    pub const RR: usize = 0;
    pub const ROLL: usize = 1;
    pub const GOTO_ON_END: usize = 2;
    /// `old_turn_mode`: discriminant + 1, 0 = none.
    pub const OLD: usize = 3;

    /// The step's re-rolled actions (`re_rolled_actions::java_name` of
    /// "BlastinSolvesEverything"): BLASTIN_SOLVES_EVERYTHING = 1.
    pub const ACTION_NAMES: &[&str] = &["com.fumbbl.ffb.skill.bb2025.special.BlastinSolvesEverything"];
    const BLASTIN: i16 = 1;

    pub const FIELDS: &[Field] = &[
        Field::new("reRolledAction", RR, FieldKind::Names(ACTION_NAMES), 0).plus_one().packed(0, 5),
        reroll::source_field(RR, 0),
        Field::new("roll", ROLL, FieldKind::Int, 0),
        Field::label("gotoLabelOnEnd", GOTO_ON_END),
        Field::new("oldTurnMode", OLD, FieldKind::Names(TURN_MODE_NAMES), 0).plus_one(),
    ];
    /// `AbstractStepWithReRoll`'s key that no bb2025 step sets.
    pub const UNSET: &[&str] = &["playerIdSingleUseReRoll"];

    /// `isSkillRollSuccessful(roll, 3)`.
    const MINIMUM_ROLL: i32 = 3;

    /// `start` (`execute_step`); nothing changed when unported.
    pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
        let before = (ctx.pos, *e);
        let flow = execute(ctx, e, fx);
        if flow == Flow::Unported {
            (ctx.pos, *e) = before;
        }
        flow
    }

    fn execute<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
        let slot = ctx.pos.acting.slot;
        if slot == NO_SLOT {
            return Flow::Next;
        }
        let re_rolling = reroll::action_of(e.p[RR], 0) == BLASTIN;
        // `get_unused_skill_with_property`: unused in the player's own set.
        let skill = if reroll::has_unused_skill_with(&ctx.pos, slot, prop::CAN_BLAST_REMOTE_PLAYER) {
            match reroll::only_skill_with(&ctx.pos, slot, prop::CAN_BLAST_REMOTE_PLAYER) {
                Some(Some(s)) => Some(s),
                // (a) An unused canBlastRemotePlayer skill is there, and one skill holds it.
                _ => {
                    debug_assert!(false, "an unused canBlastRemotePlayer skill that is not found");
                    return Flow::Unported;
                }
            }
        } else {
            None
        };
        if skill.is_none() && !re_rolling {
            return Flow::Next;
        }
        if re_rolling && reroll::source_of(e.p[RR], 0) == reroll::source::NONE {
            return fail(ctx, e, fx);
        }
        let pos = &mut ctx.pos;
        if pos.g.turn_mode != TurnMode::ThenIStartedBlastin {
            e.p[OLD] = match pos.g.last_turn_mode {
                None => 0,
                Some(m) => m as i16 + 1,
            };
            set_turn_mode(pos, TurnMode::ThenIStartedBlastin);
            return Flow::Continue;
        }
        if let Some(s) = skill {
            reroll::mark_skill_used(pos, slot, s);
        }
        let roll = ctx.dice.d6(RollKind::Other);
        e.p[ROLL] = roll as i16;
        // `ReportThenIStartedBlastin(acting, defender, roll, roll >= 3, roll == 1)`.
        if D::RECORDS {
            let target = ctx.pos.g.defender;
            ctx.dice.report(crate::report::Rep::ThenIStartedBlastin { slot, target, roll: roll as i8, ok: roll >= MINIMUM_ROLL, fumble: roll == 1 });
        }
        if roll >= MINIMUM_ROLL {
            let d = ctx.pos.g.defender;
            if d == NO_SLOT {
                return Flow::Next;
            }
            return hit_player(ctx, e, fx, d);
        }
        if !re_rolling {
            match reroll::offer_with(&ctx.pos, false) {
                Offer::Asked => {
                    reroll::set_action(&mut e.p[RR], 0, BLASTIN);
                    reroll::set_source(&mut e.p[RR], 0, reroll::source::TEAM);
                    if D::RECORDS {
                        crate::report::show_re_roll_dialog(&mut ctx.dice, &ctx.pos, slot);
                    }
                    return Flow::Continue;
                }
                // (a): Unknown is never produced since m37 (every offer is decided).
                o @ (Offer::None | Offer::Unknown) => debug_assert!(o != Offer::Unknown, "an undecided offer"),
            }
        }
        fail(ctx, e, fx)
    }

    /// Whether the step waits at its re-roll offer (the re-rolled action recorded, the acting
    /// player's team playing) rather than for a target: the legal list's dialog rule.
    pub fn offer_wait(pos: &Position, e: &Entry) -> bool {
        let slot = pos.acting.slot;
        reroll::action_of(e.p[RR], 0) == BLASTIN && slot != NO_SLOT && is_home_slot(slot) == pos.g.home_playing
    }

    /// The players the target wait offers, a bit a slot: the engine's `find_target_candidates`
    /// (the client's `ThenIStartedBlastinLogicModule.isValidTarget`): standing players within
    /// three steps of the acting player while his team plays (opponents only), else of the
    /// defender (either team); never the acting player.
    pub fn target_candidates(pos: &Position) -> u64 {
        let acting = pos.acting.slot;
        if acting == NO_SLOT {
            return 0;
        }
        let first = is_home_slot(acting) == pos.g.home_playing;
        let source = if first || pos.g.defender == NO_SLOT { acting } else { pos.g.defender };
        let at = if (source as usize) < SLOTS { pos.board.coord(source) } else { Coord::NONE };
        if !at.is_some() {
            return 0;
        }
        let mut out = 0u64;
        for s in 0..SLOTS {
            let o = s as Slot;
            if o == acting {
                continue;
            }
            let c = pos.board.coord(o);
            if !c.is_some() || c.distance_in_steps(at) > 3 {
                continue;
            }
            if !pos.board.state(o).is_some_and(|st| st.base() == crate::pstate::STANDING) {
                continue;
            }
            if is_home_slot(o) != is_home_slot(acting) || !first {
                out |= 1 << o;
            }
        }
        out
    }

    /// `fail`: a 1 hits the acting player; otherwise the opponent picks another target.
    fn fail<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
        if e.p[ROLL] == 1 {
            let slot = ctx.pos.acting.slot;
            if slot == NO_SLOT {
                return Flow::Next;
            }
            return hit_player(ctx, e, fx, slot);
        }
        ctx.pos.g.home_playing = !ctx.pos.g.home_playing;
        Flow::Continue
    }

    /// `restore_turn_modes`.
    fn restore(pos: &mut Position, e: &Entry) {
        set_turn_mode(pos, pos.g.last_turn_mode.unwrap_or(TurnMode::Regular));
        pos.g.last_turn_mode = if e.p[OLD] == 0 { None } else { Some(TurnMode::from_u8(e.p[OLD] as u8 - 1)) };
    }

    /// `hit_player`.
    fn hit_player<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx, player: Slot) -> Flow {
        let at = if (player as usize) < SLOTS { ctx.pos.board.coord(player) } else { Coord::NONE };
        if !at.is_some() {
            restore(&mut ctx.pos, e);
            return Flow::Next;
        }
        let Some(injury) = handle_blastin(ctx, player) else {
            debug_assert!(false, "Dwarfen Grit and the bb2016 properties are refused at entry (entry::class_c)");
            return Flow::Unported;
        };
        let pos = &mut ctx.pos;
        let end_turn = pos.g.ball == at && is_home_slot(player) == pos.g.home_playing;
        let context = DropCtx {
            injury,
            end_turn,
            eligible_for_safe_pair_of_hands: true,
            requires_armour_break: true,
            already_dropped: false,
            end_turn_without_knockdown: false,
        };
        restore(pos, e);
        fx.publish(ParamKey::DropPlayerContext, context.pack());
        fx.publish(ParamKey::EndPlayerAction, 1);
        Flow::Next
    }

    /// `handle_command`; nothing changed when unported.
    pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
        let before = (ctx.pos, *e);
        let flow = handle(ctx, e, a, fx);
        if flow == Flow::Unported {
            (ctx.pos, *e) = before;
        }
        flow
    }

    fn handle<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
        match a.kind {
            act::SELECT_PLAYER => {
                if a.a < 0 || a.a as usize >= SLOTS {
                    return Flow::Unported;
                }
                ctx.pos.g.defender = a.a as Slot;
                let acting = ctx.pos.acting.slot;
                if acting == NO_SLOT {
                    return Flow::Next;
                }
                if is_home_slot(acting) == ctx.pos.g.home_playing {
                    return execute(ctx, e, fx);
                }
                ctx.pos.g.home_playing = !ctx.pos.g.home_playing;
                let flow = hit_player(ctx, e, fx, a.a as Slot);
                // `ReportThenIStartedBlastin(acting, the opponent's pick, 0, true, false)`, after
                // the hit.
                if D::RECORDS && flow != Flow::Unported {
                    ctx.dice.report(crate::report::Rep::ThenIStartedBlastin { slot: acting, target: a.a as Slot, roll: 0, ok: true, fumble: false });
                }
                flow
            }
            act::END_TURN => {
                restore(&mut ctx.pos, e);
                fx.publish(ParamKey::EndPlayerAction, 1);
                Flow::Next
            }
            // The engine's own arm: the failure, the recorded source stays.
            act::DECLINE_RE_ROLL => fail(ctx, e, fx),
            act::USE_RE_ROLL => match reroll::answered(&mut ctx.pos, &mut ctx.dice, e.p[RR], 0, BLASTIN) {
                Answered::ReRoll => execute(ctx, e, fx),
                Answered::Failed => fail(ctx, e, fx),
                Answered::First | Answered::Unknown => Flow::Unported,
            },
            _ => Flow::Unported,
        }
    }

    /// `set_parameter`: GOTO_LABEL_ON_END; nothing is consumed.
    pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
        if p.key == ParamKey::GotoLabelOnEnd {
            e.p[GOTO_ON_END] = p.v as i16;
        }
        Recv::Pass
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::enums::{ApothecaryMode, Label, SkillId, StepId};
        use crate::geom::Path;
        use crate::injury::kind;
        use crate::pstate::{PState, BIT_ACTIVE, STANDING, UNKNOWN};
        use crate::state::SkillSet;

        const STAR: u8 = 3;
        const TARGET: u8 = 40;
        const OTHER: u8 = 41;

        struct Fixed(&'static [i32], usize);
        impl Dice for Fixed {
            fn die(&mut self, _sides: u32, _kind: RollKind) -> i32 {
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

        fn ctx(rolls: &'static [i32], skill: bool, rerolls: i8) -> Box<Ctx<Fixed>> {
            let mut pos = Position::blank();
            pos.g.home_playing = true;
            pos.g.turn_mode = TurnMode::Regular;
            pos.g.last_turn_mode = Some(TurnMode::Kickoff);
            pos.acting.slot = STAR;
            if skill {
                let mut skills = SkillSet::EMPTY;
                skills.insert(SkillId::BlastinSolvesEverything);
                pos.players[STAR as usize].set_skills(skills);
            }
            for (s, c) in [(STAR, Coord::new(10, 7)), (TARGET, Coord::new(12, 7)), (OTHER, Coord::new(13, 7))] {
                pos.board.set_coord(s, c);
                pos.board.set_state(s, PState(STANDING | BIT_ACTIVE));
                pos.players[s as usize].stats[crate::state::stat::AV] = 9;
            }
            pos.turn[0].rerolls = rerolls;
            Box::new(Ctx { pos, dice: Fixed(rolls, 0), path: Path::EMPTY })
        }

        fn step() -> Entry {
            let mut e = Entry::new(StepId::ThenIStartedBlastin);
            assert_eq!(set_param(&mut e, &Param { key: ParamKey::GotoLabelOnEnd, v: Label::END as i32 }), Recv::Pass);
            e
        }

        fn select(p: u8) -> Action {
            Action::new(act::SELECT_PLAYER, p as i16, 0)
        }

        /// The step waiting for the target: the turn mode THEN_I_STARTED_BLASTIN.
        fn waiting(c: &mut Ctx<Fixed>) -> Entry {
            let mut e = step();
            assert_eq!(start(c, &mut e, &mut Box::new(Fx::new())), Flow::Continue);
            e
        }

        fn context(fx: &Fx) -> DropCtx {
            let Some(Param { key: ParamKey::DropPlayerContext, v }) = fx.published(0) else { panic!("no context") };
            assert_eq!(fx.published(1), Some(Param { key: ParamKey::EndPlayerAction, v: 1 }));
            DropCtx::unpack(v).unwrap()
        }

        /// engine: step_then_i_started_blastin.rs::no_skill_returns_next_step
        /// engine: step_then_i_started_blastin.rs::no_skill_does_not_add_report
        /// engine: step_then_i_started_blastin.rs::first_call_with_skill_enters_mode_and_returns_continue
        /// engine: step_then_i_started_blastin.rs::entering_mode_does_not_add_report
        /// engine: step_then_i_started_blastin.rs::set_parameter_goto_label_on_end
        #[test]
        fn the_star_enters_the_turn_mode_and_waits() {
            let mut c = ctx(&[], false, 0);
            assert_eq!(start(&mut c, &mut step(), &mut Box::new(Fx::new())), Flow::Next);
            c.pos.acting.slot = NO_SLOT;
            assert_eq!(start(&mut c, &mut step(), &mut Box::new(Fx::new())), Flow::Next);
            let mut c = ctx(&[], true, 0);
            let e = waiting(&mut c);
            assert_eq!((c.pos.g.turn_mode, c.pos.g.last_turn_mode), (TurnMode::ThenIStartedBlastin, Some(TurnMode::Regular)));
            assert_eq!((e.p[OLD], e.p[GOTO_ON_END]), (TurnMode::Kickoff as i16 + 1, Label::END as i16));
            assert_eq!(c.dice.1, 0);
            assert!(!c.pos.used[STAR as usize].has(SkillId::BlastinSolvesEverything));
        }

        /// engine: step_then_i_started_blastin.rs::select_teammate_target_rolls_and_adds_report
        /// engine: step_then_i_started_blastin.rs::restore_turn_modes_works_correctly
        /// A 3 hits the selected target: the skill marked, the blast's injury (no attacker, mode
        /// DEFENDER, armour that held no injury), the context eligible for Safe Pair of Hands with
        /// the armour break required, END_PLAYER_ACTION, the turn modes restored.
        #[test]
        fn a_successful_blast_hits_the_target() {
            let mut c = ctx(&[3, 2, 2], true, 0);
            let mut e = waiting(&mut c);
            let mut fx = Box::new(Fx::new());
            assert_eq!(command(&mut c, &mut e, &select(TARGET), &mut fx), Flow::Next);
            assert_eq!((c.pos.g.defender, e.p[ROLL], c.dice.1), (TARGET, 3, 3));
            assert!(c.pos.used[STAR as usize].has(SkillId::BlastinSolvesEverything));
            assert!(c.pos.acting.used_skills.has(SkillId::BlastinSolvesEverything));
            let d = context(&fx);
            assert_eq!((d.injury.defender, d.injury.attacker, d.injury.kind), (TARGET, NO_SLOT, kind::BLASTIN));
            assert_eq!((d.injury.mode, d.injury.base), (ApothecaryMode::Defender, UNKNOWN));
            assert!(d.eligible_for_safe_pair_of_hands && d.requires_armour_break && !d.end_turn);
            assert_eq!((c.pos.g.turn_mode, c.pos.g.last_turn_mode), (TurnMode::Regular, Some(TurnMode::Kickoff)));
        }

        /// engine: step_then_i_started_blastin.rs::select_target_when_not_playing_team_hits_directly
        /// A 2 without a re-roll: the opponent picks; his target is hit at once (the playing team
        /// changes back, no new die); a player of the playing team holding the ball ends the turn.
        #[test]
        fn a_failed_blast_lets_the_opponent_pick() {
            let mut c = ctx(&[2, 2, 2], true, 0);
            let mut e = waiting(&mut c);
            assert_eq!(command(&mut c, &mut e, &select(TARGET), &mut Box::new(Fx::new())), Flow::Continue);
            assert!(!c.pos.g.home_playing);
            // The opponent picks the star's team-mate holding the ball.
            let other = 5;
            c.pos.board.set_coord(other, Coord::new(9, 8));
            c.pos.board.set_state(other, PState(STANDING));
            c.pos.players[other as usize].stats[crate::state::stat::AV] = 9;
            c.pos.g.ball = Coord::new(9, 8);
            let mut fx = Box::new(Fx::new());
            assert_eq!(command(&mut c, &mut e, &select(other), &mut fx), Flow::Next);
            assert!(c.pos.g.home_playing);
            assert_eq!((c.pos.g.defender, c.dice.1), (other, 3));
            let d = context(&fx);
            assert_eq!((d.injury.defender, d.end_turn), (other, true));
        }

        /// A 1 hits the star himself; a failed blast with the team re-roll waits with it as the
        /// source; accepted, the die is rolled again (the skill is not marked again); declined,
        /// the failure.
        #[test]
        fn a_fumbled_blast_and_the_re_roll() {
            let mut c = ctx(&[1, 2, 2], true, 0);
            let mut e = waiting(&mut c);
            let mut fx = Box::new(Fx::new());
            assert_eq!(command(&mut c, &mut e, &select(TARGET), &mut fx), Flow::Next);
            assert_eq!(context(&fx).injury.defender, STAR);

            let mut c = ctx(&[2, 5, 2, 2], true, 1);
            let mut e = waiting(&mut c);
            assert_eq!(command(&mut c, &mut e, &select(TARGET), &mut Box::new(Fx::new())), Flow::Continue);
            assert_eq!((reroll::action_of(e.p[RR], 0), reroll::source_of(e.p[RR], 0)), (BLASTIN, reroll::source::TEAM));
            let mut fx = Box::new(Fx::new());
            assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_RE_ROLL, 0, 0), &mut fx), Flow::Next);
            assert_eq!((c.pos.turn[0].rerolls, e.p[ROLL]), (0, 5));
            assert_eq!(context(&fx).injury.defender, TARGET);

            let mut c = ctx(&[2], true, 1);
            let mut e = waiting(&mut c);
            assert_eq!(command(&mut c, &mut e, &select(TARGET), &mut Box::new(Fx::new())), Flow::Continue);
            assert_eq!(command(&mut c, &mut e, &Action::new(act::DECLINE_RE_ROLL, 0, 0), &mut Box::new(Fx::new())), Flow::Continue);
            assert!(!c.pos.g.home_playing);
            assert_eq!(c.pos.turn[0].rerolls, 1);
            // (The engine's decline arm keeps the recorded source.)
            assert_eq!(reroll::source_of(e.p[RR], 0), reroll::source::TEAM);
        }

        /// engine: step_then_i_started_blastin.rs::end_turn_restores_turn_mode_and_returns_next
        #[test]
        fn the_end_of_the_turn_restores_the_turn_modes() {
            let mut c = ctx(&[], true, 0);
            let mut e = waiting(&mut c);
            let mut fx = Box::new(Fx::new());
            assert_eq!(command(&mut c, &mut e, &Action::new(act::END_TURN, 0, 0), &mut fx), Flow::Next);
            assert_eq!(fx.published(0), Some(Param { key: ParamKey::EndPlayerAction, v: 1 }));
            assert_eq!((c.pos.g.turn_mode, c.pos.g.last_turn_mode), (TurnMode::Regular, Some(TurnMode::Kickoff)));
            // Another command: nothing changes.
            let mut c = ctx(&[], true, 0);
            let mut e = waiting(&mut c);
            let before = e;
            assert_eq!(command(&mut c, &mut e, &Action::new(act::MOVE, 0, 0), &mut Box::new(Fx::new())), Flow::Unported);
            assert_eq!(before, e);
            assert_eq!(c.pos.g.turn_mode, TurnMode::ThenIStartedBlastin);
        }
    }
}

/// `StepEndThenIStartedBlastin` (mixed). The end of the action, the end of the turn, or an acting
/// player who is down (prone, stunned, knocked out or a casualty): outside REGULAR and BLITZ the
/// turn mode becomes the last one (REGULAR for none); the stack is cleared and the
/// EndPlayerAction sequence pushed (no feeding, the two flags the step holds). Otherwise the
/// acting player's move squares are worked out again; the next step. Whatever the command.
///
/// Unported: move squares `moves::update_move_squares` does not hold (nothing changed).
pub mod end_blastin {
    use crate::board::NO_SLOT;
    use crate::dice::Dice;
    use crate::enums::{ParamKey, TurnMode};
    use crate::machine::{Flow, Fx, Param, Recv};
    use crate::pstate::KNOCKED_OUT;
    use crate::rules::{Action, Ctx};
    use crate::seqs;
    use crate::stack::Entry;
    use crate::state::ap;
    use crate::steps::end_turn::set_turn_mode;
    use crate::steps::Field;

    pub const END_PLAYER_ACTION: usize = 0;
    pub const END_TURN: usize = 1;

    pub const FIELDS: &[Field] = &[Field::flag("endPlayerAction", END_PLAYER_ACTION), Field::flag("endTurn", END_TURN)];
    pub const UNSET: &[&str] = &[];

    /// `start` (`execute_step`).
    pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
        let pos = &mut ctx.pos;
        let slot = pos.acting.slot;
        let down = slot != NO_SLOT
            && pos.board.state(slot).is_some_and(|s| s.is_prone_or_stunned() || s.is_casualty() || s.base() == KNOCKED_OUT);
        if e.p[END_TURN] != 0 || e.p[END_PLAYER_ACTION] != 0 || down {
            if !matches!(pos.g.turn_mode, TurnMode::Regular | TurnMode::Blitz) {
                set_turn_mode(pos, pos.g.last_turn_mode.unwrap_or(TurnMode::Regular));
            }
            fx.clear_stack();
            seqs::end_player_action(
                fx,
                &seqs::EndPlayerActionParams {
                    feeding_allowed: false,
                    end_player_action: e.p[END_PLAYER_ACTION] != 0,
                    end_turn: e.p[END_TURN] != 0,
                    check_forgo: false,
                },
            );
            return Flow::Next;
        }
        let mut copy = *pos;
        let jumping = copy.acting.flag(ap::JUMPING);
        if crate::moves::update_move_squares(&mut copy, jumping).is_err() {
            return Flow::Unported;
        }
        *pos = copy;
        Flow::Next
    }

    /// `handle_command`: `execute_step`, whatever the command.
    pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, _a: &Action, fx: &mut Fx) -> Flow {
        start(ctx, e, fx)
    }

    /// `set_parameter`: END_PLAYER_ACTION and END_TURN; nothing is consumed.
    pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
        match p.key {
            ParamKey::EndPlayerAction => e.p[END_PLAYER_ACTION] = (p.v != 0) as i16,
            ParamKey::EndTurn => e.p[END_TURN] = (p.v != 0) as i16,
            _ => {}
        }
        Recv::Pass
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::dice::SeededDice;
        use crate::enums::{PlayerAction, StepId};
        use crate::geom::{Coord, Path};
        use crate::pstate::{PState, BIT_ACTIVE, PRONE, STANDING, STUNNED};
        use crate::state::Position;

        const ATT: u8 = 3;

        fn ctx(state: u32) -> Box<Ctx<SeededDice>> {
            let mut pos = Position::blank();
            pos.g.home_playing = true;
            pos.g.turn_mode = TurnMode::Regular;
            pos.acting.slot = ATT;
            pos.acting.action = Some(PlayerAction::Move);
            pos.board.set_coord(ATT, Coord::new(5, 5));
            pos.board.set_state(ATT, PState(state | BIT_ACTIVE));
            pos.players[ATT as usize].stats[crate::state::stat::MA] = 6;
            Box::new(Ctx { pos, dice: SeededDice::new(1), path: Path::EMPTY })
        }

        fn run(c: &mut Ctx<SeededDice>, epa: bool, end_turn: bool) -> (Flow, Box<Fx>) {
            let mut e = Entry::new(StepId::EndThenIStartedBlastin);
            set_param(&mut e, &Param { key: ParamKey::EndPlayerAction, v: epa as i32 });
            set_param(&mut e, &Param { key: ParamKey::EndTurn, v: end_turn as i32 });
            let mut fx = Box::new(Fx::new());
            (start(c, &mut e, &mut fx), fx)
        }

        fn end_player_action(epa: bool, end_turn: bool) -> Vec<Entry> {
            let mut fx = Box::new(Fx::new());
            seqs::end_player_action(&mut fx, &seqs::EndPlayerActionParams { feeding_allowed: false, end_player_action: epa, end_turn, check_forgo: false });
            fx.pushed().to_vec()
        }

        /// engine: step_end_then_i_started_blastin.rs::standing_player_no_flags_returns_next_without_epa
        /// engine: step_end_then_i_started_blastin.rs::standing_player_gets_fresh_move_squares_after_the_shot
        /// engine: step_end_then_i_started_blastin.rs::end_turn_flag_publishes_epa_and_end_turn
        /// engine: step_end_then_i_started_blastin.rs::prone_player_triggers_end_sequence
        /// engine: step_end_then_i_started_blastin.rs::blitz_turn_mode_is_basic_mode_and_is_not_reset
        /// engine: step_end_then_i_started_blastin.rs::set_parameter_accepts_end_player_action_and_end_turn
        #[test]
        fn the_end_pushes_end_player_action_when_the_action_is_over() {
            let mut c = ctx(STANDING);
            let (flow, fx) = run(&mut c, false, false);
            assert_eq!(flow, Flow::Next);
            assert!(fx.pushed().is_empty() && !fx.clears_stack());
            assert!(!c.pos.move_squares.as_slice().is_empty());
            for (state, epa, end_turn) in [(STANDING, false, true), (STANDING, true, false), (PRONE, false, false), (STUNNED, false, false)] {
                let mut c = ctx(state);
                let (flow, fx) = run(&mut c, epa, end_turn);
                assert_eq!(flow, Flow::Next);
                assert!(fx.clears_stack());
                assert_eq!(fx.pushed().to_vec(), end_player_action(epa, end_turn));
            }
            // BLITZ stays; THEN_I_STARTED_BLASTIN goes back to the last mode (REGULAR for none).
            let mut c = ctx(STANDING);
            c.pos.g.turn_mode = TurnMode::Blitz;
            run(&mut c, false, true);
            assert_eq!(c.pos.g.turn_mode, TurnMode::Blitz);
            let mut c = ctx(STANDING);
            c.pos.g.turn_mode = TurnMode::ThenIStartedBlastin;
            run(&mut c, false, true);
            assert_eq!(c.pos.g.turn_mode, TurnMode::Regular);
        }
    }
}
