//! The keg (Beer Barrel Bash, `canThrowKeg`): `ffb-engine/src/step/mixed/step_throw_keg.rs`
//! and `step_end_throw_keg.rs`, in full. The sequence is `seqs::throw_keg`.

/// `StepThrowKeg`.
///
/// 1. No acting player: the next step.
/// 2. The re-roll answer (`reRolledAction` THROW_KEG): a declined offer, or a source that does
///    not work, is the failed roll again without a new die. Else, on the first roll, the
///    acting player's unused skill with `canThrowKeg` is marked used (the player's own set and
///    the activation's); without one the next step.
/// 3. The roll: one d6, 3 or more. A success hits the target: `InjuryTypeKegHit` (no attacker,
///    mode DEFENDER: [`crate::injury::handle_fall`] with [`kind::KEG_HIT`]) and its drop-player
///    context (eligible for Safe Pair of Hands, no end of turn) published; without a target or
///    a target with no square, nothing.
/// 4. A failed first roll: the re-roll offer (no skill re-rolls the keg: the team re-roll, the
///    mascot, Pro; the step waits with the team re-roll as source). Else a 1 hits the thrower,
///    the context with the end of the turn. Then the next step.
///
/// Unported: an offer `reroll::offer_with` does not decide, a source `reroll::use_source`
/// does not decide, a thrower with several skills of the property or the property through a
/// temporary one, a hit [`crate::injury::handle_fall`] does not hold, a command other than the
/// two re-roll answers.
///
/// Payload: the target ([`TARGET`], slot + 1), the re-roll state ([`RR`], the `reroll`
/// convention with the step's own action list [`ACTION_NAMES`]), the roll ([`ROLL`]).
pub mod throw_keg {
    use crate::board::{Slot, NO_SLOT, SLOTS};
    use crate::dice::{Dice, RollKind};
    use crate::enums::{ApothecaryMode, ParamKey};
    use crate::geom::Coord;
    use crate::injury::{handle_fall, kind, DropCtx};
    use crate::machine::{Flow, Fx, Param, Recv};
    use crate::props::prop;
    use crate::reroll::{self, Answered, Offer};
    use crate::rules::{Action, Ctx};
    use crate::stack::Entry;
    use crate::steps::{Field, FieldKind, NO_PLAYER};

    /// `player_id` (TARGET_PLAYER_ID): slot + 1, 0 = none.
    pub const TARGET: usize = 0;
    /// The re-roll state (`reroll` convention, shift 0, the actions of [`ACTION_NAMES`]).
    pub const RR: usize = 1;
    pub const ROLL: usize = 2;

    /// The step's re-rolled actions (`re_rolled_actions::java_name`): THROW_KEG = 1.
    pub const ACTION_NAMES: &[&str] = &["Throw Keg"];
    const THROW_KEG: i16 = 1;

    pub const FIELDS: &[Field] = &[
        Field::new("targetPlayerId", TARGET, FieldKind::Player, 0).plus_one(),
        Field::new("reRolledAction", RR, FieldKind::Names(ACTION_NAMES), 0).plus_one().packed(0, 5),
        reroll::source_field(RR, 0),
        Field::new("roll", ROLL, FieldKind::Int, 0),
    ];
    /// `AbstractStepWithReRoll`'s key that no bb2025 step sets.
    pub const UNSET: &[&str] = &["playerIdSingleUseReRoll"];

    /// `MINIMUM_THROW_KEG_ROLL`.
    const MINIMUM_ROLL: i32 = 3;

    /// The target the step holds.
    pub fn target(e: &Entry) -> Slot {
        if e.p[TARGET] == 0 {
            NO_SLOT
        } else {
            (e.p[TARGET] - 1) as Slot
        }
    }

    /// `start` (`execute_step`).
    pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
        let slot = ctx.pos.acting.slot;
        if slot == NO_SLOT {
            return Flow::Next;
        }
        // `get_unused_skill_with_property`: unused in the player's own set.
        let skill = if reroll::has_unused_skill_with(&ctx.pos, slot, prop::CAN_THROW_KEG) {
            match reroll::only_skill_with(&ctx.pos, slot, prop::CAN_THROW_KEG) {
                Some(Some(s)) => Some(s),
                // (a) An unused canThrowKeg skill is there, and one skill holds the property.
                _ => {
                    debug_assert!(false, "an unused canThrowKeg skill that is not found");
                    return Flow::Unported;
                }
            }
        } else {
            None
        };
        let re_rolling = reroll::action_of(e.p[RR], 0) == THROW_KEG;
        if skill.is_none() && !re_rolling {
            return Flow::Next;
        }
        if re_rolling {
            match reroll::answered(&mut ctx.pos, &mut ctx.dice, e.p[RR], 0, THROW_KEG) {
                // (a): Unknown is never produced since m37 (`use_source_of` is total).
                r @ (Answered::Failed | Answered::Unknown) => {
                    debug_assert!(r != Answered::Unknown, "an undecided re-roll");
                    return fail(ctx, e, fx);
                }
                Answered::ReRoll | Answered::First => {}
            }
        } else if let Some(s) = skill {
            ctx.pos.used[slot as usize].insert(s);
            ctx.pos.acting.used_skills.insert(s);
        }
        let roll = ctx.dice.d6(RollKind::Other);
        e.p[ROLL] = roll as i16;
        if D::RECORDS {
            ctx.dice.report(crate::report::Rep::ThrownKeg { slot, target: target(e), roll: roll as i8, ok: roll >= MINIMUM_ROLL, fumble: roll == 1 });
        }
        if roll >= MINIMUM_ROLL {
            let t = target(e);
            if t == NO_SLOT {
                return Flow::Next;
            }
            return hit_player(ctx, fx, t, false);
        }
        if !re_rolling {
            match reroll::offer_with(&ctx.pos, false) {
                Offer::Asked => {
                    reroll::set_action(&mut e.p[RR], 0, THROW_KEG);
                    reroll::set_source(&mut e.p[RR], 0, reroll::source::TEAM);
                    if D::RECORDS {
                        crate::report::show_re_roll_dialog(&mut ctx.dice, &ctx.pos, ctx.pos.acting.slot);
                    }
                    return Flow::Continue;
                }
                // (a): Unknown is never produced since m37 (every offer is decided).
                o @ (Offer::None | Offer::Unknown) => debug_assert!(o != Offer::Unknown, "an undecided offer"),
            }
        }
        fail(ctx, e, fx)
    }

    /// `fail`: a 1 hits the thrower, with the end of the turn.
    fn fail<D: Dice>(ctx: &mut Ctx<D>, e: &Entry, fx: &mut Fx) -> Flow {
        let slot = ctx.pos.acting.slot;
        if e.p[ROLL] == 1 && slot != NO_SLOT {
            return hit_player(ctx, fx, slot, true);
        }
        Flow::Next
    }

    /// `hit_player`: the keg's injury and its drop-player context; a player with no square,
    /// nothing.
    fn hit_player<D: Dice>(ctx: &mut Ctx<D>, fx: &mut Fx, player: Slot, end_turn: bool) -> Flow {
        if player as usize >= SLOTS || ctx.pos.board.coord(player) == Coord::NONE {
            return Flow::Next;
        }
        let Some(injury) = handle_fall(ctx, player, ApothecaryMode::Defender, kind::KEG_HIT) else {
            debug_assert!(false, "Dwarfen Grit and the bb2016 properties are refused at entry (entry::class_c)");
            return Flow::Unported;
        };
        let context = DropCtx {
            injury,
            end_turn,
            eligible_for_safe_pair_of_hands: true,
            requires_armour_break: false,
            already_dropped: false,
            end_turn_without_knockdown: false,
        };
        fx.publish(ParamKey::DropPlayerContext, context.pack());
        Flow::Next
    }

    /// `handle_command`: a declined offer clears the source; the step runs again.
    pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
        if !reroll::answer(&mut e.p[RR], 0, a.kind) {
            return Flow::Unported;
        }
        start(ctx, e, fx)
    }

    /// `set_parameter`: TARGET_PLAYER_ID; nothing is consumed.
    pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
        if p.key == ParamKey::TargetPlayerId {
            if p.v == NO_PLAYER as i32 {
                e.p[TARGET] = 0;
            } else if p.v >= 0 && p.v < SLOTS as i32 {
                e.p[TARGET] = p.v as i16 + 1;
            } else {
                // (a) The fast core publishes a slot or none.
                debug_assert!(false, "a TARGET_PLAYER_ID that is no slot");
                return Recv::Unknown;
            }
        }
        Recv::Pass
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::enums::{SkillId, StepId};
        use crate::geom::Path;
        use crate::pstate::{PState, BIT_ACTIVE, PRONE, STANDING};
        use crate::rules::act;
        use crate::state::{Position, SkillSet};

        const THROWER: u8 = 3;
        const TARGET_SLOT: u8 = 40;

        /// Dice in the order they are asked for.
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

        fn ctx(rolls: &'static [i32], keg: bool, rerolls: i8) -> Ctx<Fixed> {
            let mut pos = Position::blank();
            pos.g.home_playing = true;
            pos.acting.slot = THROWER;
            if keg {
                let mut skills = SkillSet::EMPTY;
                skills.insert(SkillId::BeerBarrelBash);
                pos.players[THROWER as usize].set_skills(skills);
            }
            for (s, c) in [(THROWER, Coord::new(5, 5)), (TARGET_SLOT, Coord::new(8, 5))] {
                pos.board.set_coord(s, c);
                pos.board.set_state(s, PState(STANDING | BIT_ACTIVE));
                pos.players[s as usize].stats[crate::state::stat::AV] = 9;
            }
            pos.turn[0].rerolls = rerolls;
            Ctx { pos, dice: Fixed(rolls, 0), path: Path::EMPTY }
        }

        fn step(target: Slot) -> Entry {
            let mut e = Entry::new(StepId::ThrowKeg);
            assert_eq!(set_param(&mut e, &Param { key: ParamKey::TargetPlayerId, v: target as i32 }), Recv::Pass);
            e
        }

        fn context(fx: &Fx) -> DropCtx {
            let Some(Param { key: ParamKey::DropPlayerContext, v }) = fx.published(0) else { panic!("no context") };
            assert!(fx.published(1).is_none());
            DropCtx::unpack(v).unwrap()
        }

        /// engine: step_throw_keg.rs::no_acting_player_returns_next_step
        /// engine: step_throw_keg.rs::acting_player_without_can_throw_keg_returns_next_step
        /// engine: step_throw_keg.rs::set_parameter_target_player_id
        /// engine: step_throw_keg.rs::set_parameter_rejects_unknown
        #[test]
        fn no_thrower_or_no_keg_goes_on() {
            let mut c = ctx(&[], true, 0);
            c.pos.acting.slot = NO_SLOT;
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut c, &mut step(TARGET_SLOT), &mut fx), Flow::Next);
            let mut c = ctx(&[], false, 0);
            assert_eq!(start(&mut c, &mut step(TARGET_SLOT), &mut fx), Flow::Next);
            assert!(fx.published(0).is_none());
            assert_eq!(c.dice.1, 0);
            assert_eq!(target(&step(TARGET_SLOT)), TARGET_SLOT);
            let mut e = step(TARGET_SLOT);
            assert_eq!(set_param(&mut e, &Param { key: ParamKey::EndTurn, v: 1 }), Recv::Pass);
            assert_eq!(e, step(TARGET_SLOT));
        }

        /// engine: step_throw_keg.rs::beer_barrel_bash_marks_skill_used_and_rolls
        /// engine: step_throw_keg.rs::successful_throw_publishes_drop_player_context
        /// A 3 hits the target: the keg's injury (no attacker, mode DEFENDER), armour that held
        /// PRONE, the context eligible for Safe Pair of Hands without the end of the turn.
        #[test]
        fn a_successful_keg_hits_the_target() {
            let mut c = ctx(&[3, 2, 2], true, 0);
            let mut e = step(TARGET_SLOT);
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
            assert_eq!(c.dice.1, 3);
            assert!(c.pos.used[THROWER as usize].has(SkillId::BeerBarrelBash));
            assert!(c.pos.acting.used_skills.has(SkillId::BeerBarrelBash));
            let d = context(&fx);
            assert_eq!((d.injury.defender, d.injury.attacker, d.injury.kind), (TARGET_SLOT, NO_SLOT, kind::KEG_HIT));
            assert_eq!((d.injury.mode, d.injury.base), (ApothecaryMode::Defender, PRONE));
            assert!(d.eligible_for_safe_pair_of_hands && !d.end_turn && !d.requires_armour_break);
            // Without a target nothing is hit.
            let mut c = ctx(&[3], true, 0);
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut c, &mut step(NO_SLOT), &mut fx), Flow::Next);
            assert!(fx.published(0).is_none());
        }

        /// engine: step_throw_keg.rs::fumble_roll_1_hits_thrower_and_publishes_drop_player_context
        /// engine: step_throw_keg.rs::failed_throw_with_no_reroll_returns_next_step
        #[test]
        fn a_fumbled_keg_hits_the_thrower_and_ends_the_turn() {
            let mut c = ctx(&[1, 2, 2], true, 0);
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut c, &mut step(TARGET_SLOT), &mut fx), Flow::Next);
            let d = context(&fx);
            assert_eq!((d.injury.defender, d.injury.kind, d.end_turn), (THROWER, kind::KEG_HIT, true));
            let mut c = ctx(&[2], true, 0);
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut c, &mut step(TARGET_SLOT), &mut fx), Flow::Next);
            assert!(fx.published(0).is_none());
        }

        /// engine: step_throw_keg.rs::failed_throw_reroll_offer_stores_the_offered_source
        /// engine: step_throw_keg.rs::decline_reroll_clears_re_roll_source
        /// A failed roll with a team re-roll waits with THROW_KEG and the team re-roll; accepted,
        /// the re-roll is spent and the die rolled again (the skill is not marked again); declined,
        /// the old roll stands without a die.
        #[test]
        fn a_failed_keg_offers_the_team_re_roll() {
            let mut c = ctx(&[2, 4, 2, 2], true, 1);
            let mut e = step(TARGET_SLOT);
            assert_eq!(start(&mut c, &mut e, &mut Box::new(Fx::new())), Flow::Continue);
            assert_eq!((reroll::action_of(e.p[RR], 0), reroll::source_of(e.p[RR], 0)), (THROW_KEG, reroll::source::TEAM));
            let mut fx = Box::new(Fx::new());
            assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_RE_ROLL, 0, 0), &mut fx), Flow::Next);
            assert_eq!(c.pos.turn[0].rerolls, 0);
            assert_eq!(context(&fx).injury.defender, TARGET_SLOT);

            let mut c = ctx(&[1, 2, 2], true, 1);
            let mut e = step(TARGET_SLOT);
            assert_eq!(start(&mut c, &mut e, &mut Box::new(Fx::new())), Flow::Continue);
            let mut fx = Box::new(Fx::new());
            assert_eq!(command(&mut c, &mut e, &Action::new(act::DECLINE_RE_ROLL, 0, 0), &mut fx), Flow::Next);
            assert_eq!(reroll::source_of(e.p[RR], 0), reroll::source::NONE);
            assert_eq!(c.pos.turn[0].rerolls, 1);
            assert_eq!(context(&fx).injury.defender, THROWER);
            assert_eq!(c.dice.1, 3);
        }
    }
}

/// `StepEndThrowKeg`: the EndPlayerAction sequence without feeding, ending the action, with the
/// end of the turn the step holds; whatever the command. END_TURN is not consumed.
pub mod end_throw_keg {
    use crate::dice::Dice;
    use crate::enums::ParamKey;
    use crate::machine::{Flow, Fx, Param, Recv};
    use crate::rules::{Action, Ctx};
    use crate::seqs;
    use crate::stack::Entry;
    use crate::steps::Field;

    pub const END_TURN: usize = 0;

    pub const FIELDS: &[Field] = &[Field::flag("endTurn", END_TURN)];
    pub const UNSET: &[&str] = &[];

    /// `start` (`execute_step`).
    pub fn start<D: Dice>(_ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
        let params = seqs::EndPlayerActionParams {
            feeding_allowed: false,
            end_player_action: true,
            end_turn: e.p[END_TURN] != 0,
            check_forgo: false,
        };
        seqs::end_player_action(fx, &params);
        Flow::Next
    }

    /// `handle_command`: `execute_step`, whatever the command.
    pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, _a: &Action, fx: &mut Fx) -> Flow {
        start(ctx, e, fx)
    }

    /// `set_parameter`: END_TURN; nothing is consumed.
    pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
        if p.key == ParamKey::EndTurn {
            e.p[END_TURN] = (p.v != 0) as i16;
        }
        Recv::Pass
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::dice::SeededDice;
        use crate::enums::StepId;
        use crate::geom::Path;
        use crate::state::Position;

        fn pushed(end_turn: bool) -> Vec<Entry> {
            let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(1), path: Path::EMPTY };
            let mut e = Entry::new(StepId::EndThrowKeg);
            assert_eq!(set_param(&mut e, &Param { key: ParamKey::EndTurn, v: end_turn as i32 }), Recv::Pass);
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
            fx.pushed().to_vec()
        }

        fn end_player_action(end_turn: bool) -> Vec<Entry> {
            let mut fx = Box::new(Fx::new());
            let params = seqs::EndPlayerActionParams { feeding_allowed: false, end_player_action: true, end_turn, check_forgo: false };
            seqs::end_player_action(&mut fx, &params);
            fx.pushed().to_vec()
        }

        /// engine: step_end_throw_keg.rs::start_pushes_the_end_player_action_sequence
        /// engine: step_end_throw_keg.rs::end_turn_false_by_default
        /// engine: step_end_throw_keg.rs::set_parameter_end_turn_updates_state
        /// engine: step_end_throw_keg.rs::set_parameter_rejects_unknown
        #[test]
        fn the_end_pushes_end_player_action_with_the_end_of_the_turn() {
            assert_eq!(pushed(false), end_player_action(false));
            assert_eq!(pushed(true), end_player_action(true));
            assert_ne!(pushed(true), pushed(false));
            let mut e = Entry::new(StepId::EndThrowKeg);
            assert_eq!(set_param(&mut e, &Param { key: ParamKey::EndPlayerAction, v: 1 }), Recv::Pass);
            assert_eq!(e, Entry::new(StepId::EndThrowKeg));
        }
    }
}
