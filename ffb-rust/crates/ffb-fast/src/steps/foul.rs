//! `StepFoul`: `ffb-engine/src/step/mixed/foul/step_foul.rs` (the class `make_step_for` builds
//! for BB2025).
//!
//! Ported: no defender, the next step; else the foul's injury (`injury::handle_foul_modified`, with the
//! Fouling Frenzy prayer `InjuryTypeFoulForSpp`), END_TURN when the armour broke and the option
//! CHAINSAW_TURNOVER is "allAvBreaks", and the drop-player context of a player that is already
//! down.
//!
//! Besides the engine's parameters the step publishes `ParamKey::FoulDoubles` first: what the
//! referee reads of the dice the fast `Injury` does not keep.
//!
//! The fouler's Lone Fouler or Savage Mauling (`injury::handle_foul_modified`, 12-26): the
//! alternate result goes to `Scalars::modified` with both results' doubles
//! ([`pack_foul_alternate`]) and no doubles are published; StepHandleDropPlayerContext asks
//! and publishes the doubles of the result it plays.
//!
//! Not carried: the sound. Reported (F17.1): `foul`.
//!
//! A fouler or a victim with a chainsaw fouls as without it unless `usingChainsaw`
//! (`InjuryTypeFoulChainsaw`: the chainsaw's armour modifier, kind FOUL_CHAINSAW); a victim
//! with Iron Hard Skin as `injury::handle_foul_modified` describes.
//!
//! Unported: a foul without an acting player, and what `injury::handle_foul_modified` does not hold
//! (`Scalars::foul_unheld`: a card that breaks armour without a roll).
//!
//! Payload: the chainsaw flag.

use crate::board::NO_SLOT;
use crate::dice::Dice;
use crate::enums::ParamKey;
use crate::injury::{handle_foul_modified, DropCtx};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::steps::Field;

pub const USING_CHAINSAW: usize = 0;

pub const FIELDS: &[Field] = &[Field::flag("usingChainsaw", USING_CHAINSAW)];
pub const UNSET: &[&str] = &[];

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let defender = ctx.pos.g.defender;
    if defender == NO_SLOT {
        return Flow::Next;
    }
    let fouler = ctx.pos.acting.slot;
    if fouler == NO_SLOT {
        // (a) The Foul sequence runs for the acting player only.
        debug_assert!(false, "a foul without a fouler");
        return Flow::Unported;
    }
    // `ReportFoul(defender)`, before the injury.
    if D::RECORDS {
        ctx.dice.report(crate::report::Rep::Foul { defender });
    }
    let Some((injury, doubles, alternate)) = handle_foul_modified(ctx, fouler, defender, e.p[USING_CHAINSAW] != 0) else {
        // (m37 round 6, class c) `handle_foul_modified` refuses `foul_unheld` (a bb2016 card,
        // cleared by `game_start`), a same-team foul (the foul targets an opponent), the bb2016
        // defender properties, A Sneaky Pair with a foul modification and Dwarfen Grit: the
        // reachable ones are refused at entry.
        debug_assert!(false, "A Sneaky Pair with a foul modification, Dwarfen Grit and the bb2016 properties are refused at entry (entry::class_c)");
        return Flow::Unported;
    };
    match alternate {
        // The referee's doubles go with the result StepHandleDropPlayerContext plays.
        Some((alt, alt_doubles)) => {
            if ctx.pos.g.modified[0] != 0 {
                // (a) StepHandleDropPlayerContext of the foul before took its alternate.
                debug_assert!(false, "a foul alternate still pending");
                return Flow::Unported;
            }
            ctx.pos.g.modified[0] = pack_foul_alternate(alt, alt_doubles, doubles);
        }
        None => fx.publish(ParamKey::FoulDoubles, doubles),
    }
    // CHAINSAW_TURNOVER "allAvBreaks" (ignoring case): a broken armour ends the turn.
    if injury.armor_broken && ctx.pos.g.chainsaw_turnover == crate::state::chainsaw_turnover::ALL_AV_BREAKS {
        fx.publish(ParamKey::EndTurn, 1);
    }
    let context = DropCtx {
        injury,
        end_turn: false,
        eligible_for_safe_pair_of_hands: false,
        requires_armour_break: false,
        already_dropped: true,
        end_turn_without_knockdown: false,
    };
    fx.publish(ParamKey::DropPlayerContext, context.pack());
    Flow::Next
}

/// `Scalars::modified` for the alternate result of a foul (`injury::handle_foul_modified`):
/// `Injury::pack` (27 bits), the alternate's doubles in bits 27-28 and the original's in
/// bits 29-30. StepHandleDropPlayerContext takes it in the same run.
pub const fn pack_foul_alternate(alt: crate::injury::Injury, alt_doubles: i32, doubles: i32) -> i32 {
    alt.pack() | (alt_doubles & 3) << 27 | (doubles & 3) << 29
}

/// `set_parameter` with `consumes_parameter`: USING_CHAINSAW is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::UsingChainsaw => {
            e.p[USING_CHAINSAW] = (p.v != 0) as i16;
            Recv::Consumed
        }
        _ => Recv::Pass,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::{Slot, TEAM_SLOTS};
    use crate::dice::RollKind;
    use crate::enums::{ApothecaryMode, SkillId, StepId};
    use crate::geom::{Coord, Path};
    use crate::injury::{kind, Injury, FOUL_ARMOUR_DOUBLE};
    use crate::pstate::{PState, KNOCKED_OUT, PRONE, STANDING, STUNNED};
    use crate::state::{stat, Position, SkillSet};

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

    const FOULER: Slot = 2;
    const VICTIM: Slot = TEAM_SLOTS as Slot + 1;

    fn ctx(rolls: &'static [i32]) -> Ctx<Fixed> {
        let mut c = Ctx { pos: Position::blank(), dice: Fixed(rolls, 0), path: Path::EMPTY };
        c.pos.g.home_playing = true;
        c.pos.board.set_coord(FOULER, Coord::new(5, 5));
        c.pos.board.set_state(FOULER, PState(STANDING));
        c.pos.board.set_coord(VICTIM, Coord::new(6, 5));
        c.pos.board.set_state(VICTIM, PState(PRONE));
        c.pos.players[VICTIM as usize].stats[stat::AV] = 9;
        c.pos.acting.slot = FOULER;
        c.pos.g.defender = VICTIM;
        c
    }

    /// `set_parameter_using_chainsaw_accepted` (consumed), `unrelated_parameter_rejected`.
    #[test]
    fn the_chainsaw_flag_is_consumed() {
        let mut e = Entry::new(StepId::Foul);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::EndTurn, v: 1 }), Recv::Pass);
        assert_eq!(e, Entry::new(StepId::Foul));
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::UsingChainsaw, v: 0 }), Recv::Consumed);
        assert_eq!(e, Entry::new(StepId::Foul));
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::UsingChainsaw, v: 1 }), Recv::Consumed);
        // `chainsaw_foul_uses_foul_with_chainsaw_type`: with the flag the result is the
        // chainsaw foul's (no chainsaw skill: no armour modifier, 4 + 4 against 9 holds).
        let mut c = ctx(&[4, 4]);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        let Some(Param { key: ParamKey::DropPlayerContext, v }) = fx.published(1) else { panic!("no context") };
        assert_eq!(DropCtx::unpack(v).unwrap().injury.kind, kind::FOUL_CHAINSAW);
    }

    /// `drop_player_context_has_correct_defender_id` and the context of Java's four-argument
    /// constructor: already dropped, nothing else.
    #[test]
    fn the_foul_publishes_the_doubles_and_an_already_dropped_context() {
        let mut c = ctx(&[5, 5, 1, 2]);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut Entry::new(StepId::Foul), &mut fx), Flow::Next);
        let doubles = fx.published(0).unwrap();
        assert_eq!((doubles.key, doubles.v), (ParamKey::FoulDoubles, FOUL_ARMOUR_DOUBLE));
        let p = fx.published(1).unwrap();
        assert_eq!(p.key, ParamKey::DropPlayerContext);
        let context = DropCtx::unpack(p.v).unwrap();
        assert_eq!(
            context.injury,
            Injury {
                defender: VICTIM,
                mode: ApothecaryMode::Defender,
                base: STUNNED,
                armor_broken: true,
                attacker: FOULER,
                request: false,
                kind: kind::FOUL
            }
        );
        assert!(context.already_dropped);
        assert!(!context.end_turn && !context.eligible_for_safe_pair_of_hands && !context.requires_armour_break);
        assert!(fx.published(2).is_none());
        // The fouled player is not touched by the step.
        assert_eq!(c.pos.board.state(VICTIM), Some(PState(PRONE)));
    }

    fn give(c: &mut Ctx<Fixed>, slot: Slot, ids: &[SkillId]) {
        let mut skills = SkillSet::EMPTY;
        for id in ids {
            skills.insert(*id);
        }
        c.pos.players[slot as usize].set_skills(skills);
    }

    /// The injury of the foul, and the dice it used.
    fn foul(c: &mut Ctx<Fixed>) -> (Injury, u64) {
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(c, &mut Entry::new(StepId::Foul), &mut fx), Flow::Next);
        let p = fx.published(1).unwrap();
        assert_eq!(p.key, ParamKey::DropPlayerContext);
        (DropCtx::unpack(p.v).unwrap().injury, c.dice.main_calls())
    }

    /// injury_type_foul.rs `iron_hard_skin_ignores_foul_assist_modifiers`: two defensive assists
    /// take 2 off the armour roll of a plain victim, nothing off one with Iron Hard Skin.
    #[test]
    fn iron_hard_skin_ignores_the_foul_assists() {
        for ihs in [false, true] {
            let mut c = ctx(&[4, 5, 3, 3]);
            for (s, at) in [(VICTIM + 1, Coord::new(4, 5)), (VICTIM + 2, Coord::new(5, 4))] {
                c.pos.board.set_coord(s, at);
                c.pos.board.set_state(s, PState(STANDING));
            }
            if ihs {
                give(&mut c, VICTIM, &[SkillId::IronHardSkin]);
            }
            let (injury, dice) = foul(&mut c);
            assert_eq!(injury.armor_broken, ihs);
            assert_eq!(dice, if ihs { 4 } else { 2 });
        }
    }

    /// injury_type_foul.rs `dirty_player_adds_armor_modifier` / `dirty_player_adds_injury_modifier`
    /// against Iron Hard Skin (`find_armor_modifiers` gives only the skill's marker): Dirty Player
    /// does not break the armour, and goes on the injury roll of a broken one.
    #[test]
    fn against_iron_hard_skin_dirty_player_is_on_the_injury_roll() {
        // 4+4 against AV 9: Dirty Player breaks a plain victim's armour, not Iron Hard Skin.
        for ihs in [false, true] {
            let mut c = ctx(&[4, 4, 3, 3]);
            give(&mut c, FOULER, &[SkillId::DirtyPlayer]);
            if ihs {
                give(&mut c, VICTIM, &[SkillId::IronHardSkin]);
            }
            assert_eq!(foul(&mut c).0.armor_broken, !ihs);
        }
        // 4+5 breaks: the injury 3+4 with Dirty Player's 1 is a knock-out.
        let mut c = ctx(&[4, 5, 3, 4]);
        give(&mut c, FOULER, &[SkillId::DirtyPlayer]);
        give(&mut c, VICTIM, &[SkillId::IronHardSkin]);
        let (injury, dice) = foul(&mut c);
        assert_eq!((injury.armor_broken, injury.base, dice), (true, KNOCKED_OUT, 4));
    }

    /// injury_type_foul.rs `non_chainsaw_foul_no_chainsaw_modifier`: a foul without
    /// `usingChainsaw` adds no chainsaw, the fouler's or the victim's.
    #[test]
    fn a_chainsaw_plays_no_part_in_a_plain_foul() {
        for (fouler, victim) in [(true, false), (false, true), (true, true)] {
            let mut c = ctx(&[4, 4]);
            if fouler {
                give(&mut c, FOULER, &[SkillId::Chainsaw]);
            }
            if victim {
                give(&mut c, VICTIM, &[SkillId::Chainsaw]);
            }
            let (injury, dice) = foul(&mut c);
            assert_eq!((injury.armor_broken, dice), (false, 2), "{fouler} {victim}");
        }
    }

    /// `chainsaw_turnover_never_option_suppresses_end_turn_on_armor_break` and its
    /// "allAvBreaks" counterpart: END_TURN between the doubles and the context exactly when the
    /// armour broke under "allAvBreaks"; "kickback" and "never" publish none.
    #[test]
    fn all_av_breaks_ends_the_turn_on_a_broken_armour() {
        use crate::state::chainsaw_turnover as ct;
        for (option, rolls, want) in [
            (ct::ALL_AV_BREAKS, &[5, 5, 1, 2][..], true),
            (ct::ALL_AV_BREAKS, &[1, 2][..], false),
            (ct::NEVER, &[5, 5, 1, 2][..], false),
            (ct::KICKBACK, &[5, 5, 1, 2][..], false),
            (ct::OTHER, &[5, 5, 1, 2][..], false),
        ] {
            let rolls: &'static [i32] = Box::leak(rolls.to_vec().into_boxed_slice());
            let mut c = ctx(rolls);
            c.pos.g.chainsaw_turnover = option;
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut c, &mut Entry::new(StepId::Foul), &mut fx), Flow::Next);
            assert_eq!(fx.published(0).unwrap().key, ParamKey::FoulDoubles);
            let p = fx.published(1).unwrap();
            if want {
                assert_eq!((p.key, p.v), (ParamKey::EndTurn, 1));
                assert_eq!(fx.published(2).unwrap().key, ParamKey::DropPlayerContext);
            } else {
                assert_eq!(p.key, ParamKey::DropPlayerContext);
            }
        }
    }

    /// A fouler's Lone Fouler (`modification_aware_handle_injury`): StepFoul leaves the
    /// alternate with both results' doubles in `Scalars::modified`, publishes no doubles, and
    /// StepHandleDropPlayerContext asks the fouler (step_handle_drop_player_context.rs
    /// `modified_injury_context_offers_skill_use...`): used, the referee gets the alternate's
    /// doubles and its result; declined, the original's.
    #[test]
    fn lone_fouler_leaves_the_alternate_for_the_question() {
        use crate::rules::{act, Action};
        use crate::steps::handle_drop_player_context as hdpc;
        for used in [true, false] {
            // 4 + 4 holds against 9; the re-roll 5 + 5 breaks, its injury 1 + 2 a stun.
            let mut c = ctx(&[4, 4, 5, 5, 1, 2]);
            give(&mut c, FOULER, &[SkillId::LoneFouler]);
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut c, &mut Entry::new(StepId::Foul), &mut fx), Flow::Next);
            let p = fx.published(0).unwrap();
            assert_eq!(p.key, ParamKey::DropPlayerContext);
            assert!(fx.published(1).is_none());
            let context = DropCtx::unpack(p.v).unwrap();
            assert_eq!((context.injury.base, context.injury.armor_broken), (PRONE, false));
            let alt = Injury { base: STUNNED, armor_broken: true, ..context.injury };
            assert_eq!(c.pos.g.modified[0], pack_foul_alternate(alt, FOUL_ARMOUR_DOUBLE, FOUL_ARMOUR_DOUBLE));
            let mut e = Entry::new(StepId::HandleDropPlayerContext);
            assert_eq!(hdpc::set_param(&mut e, &p), Recv::Consumed);
            let mut fx = Box::new(Fx::new());
            assert_eq!(hdpc::start(&mut c, &mut e, &mut fx), Flow::Continue);
            assert_eq!(c.pos.g.modified, [0, 0]);
            assert_eq!(e.p[hdpc::SKILL], SkillId::LoneFouler as i16 + 1);
            let mut fx = Box::new(Fx::new());
            let flow = hdpc::command(&mut c, &mut e, &Action::new(act::USE_SKILL, used as i16, 0), &mut fx);
            assert_eq!(flow, Flow::Next);
            assert_eq!(fx.published(0), Some(Param { key: ParamKey::FoulDoubles, v: FOUL_ARMOUR_DOUBLE }));
            let played = if used { alt } else { context.injury };
            assert_eq!(fx.published(1), Some(Param { key: ParamKey::InjuryResult, v: played.pack() }));
            assert_eq!(c.pos.used[FOULER as usize].has(SkillId::LoneFouler), used);
            assert_eq!(e, Entry::new(StepId::HandleDropPlayerContext));
        }
        // Different doubles: 4 + 4 (double) held, the re-roll 2 + 3 holds too.
        let mut c = ctx(&[4, 4, 2, 3]);
        give(&mut c, FOULER, &[SkillId::LoneFouler]);
        let mut fx = Box::new(Fx::new());
        start(&mut c, &mut Entry::new(StepId::Foul), &mut fx);
        let p = fx.published(0).unwrap();
        let mut e = Entry::new(StepId::HandleDropPlayerContext);
        hdpc::set_param(&mut e, &p);
        hdpc::start(&mut c, &mut e, &mut fx);
        for (used, want) in [(true, 0), (false, FOUL_ARMOUR_DOUBLE)] {
            let mut e = e;
            let mut fx = Box::new(Fx::new());
            hdpc::command(&mut c, &mut e, &Action::new(act::USE_SKILL, used as i16, 0), &mut fx);
            assert_eq!(fx.published(0), Some(Param { key: ParamKey::FoulDoubles, v: want }), "{used}");
        }
    }

    /// `no_defender_returns_next`.
    #[test]
    fn without_a_defender_the_step_goes_on() {
        let mut c = ctx(&[]);
        c.pos.g.defender = NO_SLOT;
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut Entry::new(StepId::Foul), &mut fx), Flow::Next);
        assert!(fx.published(0).is_none());
    }
}
