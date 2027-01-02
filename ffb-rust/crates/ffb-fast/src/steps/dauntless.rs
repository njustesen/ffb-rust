//! `StepDauntless` with its three hooks, in their priority order:
//! `ffb-engine/src/step/action/block/step_dauntless.rs`,
//! `ffb-engine/src/skill_behaviour/mixed/blind_rage_behaviour.rs` (priority 1: a command hook
//! only), `dauntless_behaviour.rs` (priority 2, `execute`) and `indomitable_behaviour.rs`
//! (priority 3).
//!
//! Ported:
//!
//! - no acting player; a step with a status; a player who does not roll (no unused Dauntless,
//!   a block kind other than the regular one, a strength that is not below the defender's or is
//!   six or more below it): the next step;
//! - the roll: one d6 against `min(6, defender ST with modifiers - attacker ST without + 1)`;
//!   a failed first roll of a player with an unused Blind Rage is rolled once more at once (the
//!   skill is not marked; the step records DAUNTLESS / Blind Rage);
//! - a success publishes SUCCESSFUL_DAUNTLESS; an unused Indomitable then raises its skill-use
//!   question (status WAITING_FOR_SKILL_USE);
//! - a failure that was not re-rolled offers the re-roll (`reroll::offer_with`): the step
//!   records DAUNTLESS / the team re-roll and waits. A decline clears the source (no roll); an
//!   accept uses the team re-roll (`reroll::use_team`, with the Loner roll) and rolls again;
//! - the skill-use answer: one that names Indomitable sets the status; with "yes" the skill is
//!   marked used and DOUBLE_TARGET_STRENGTH is published. One that names Blind Rage records
//!   DAUNTLESS with Blind Rage or no source. Any other skill changes nothing, and the step
//!   goes on (the engine leaves a waiting step with such an answer, without the doubling).
//!
//! Unported: a re-roll with Blind Rage as the recorded source (only the stray answer above
//! makes one; m37 r8: its "yes" is turned away at the command when the roll would run again,
//! so `execute` never meets that source), and a command other than the three answers. (The
//! `reroll` helpers decide every offer and use since m37: their undecided arms are
//! debug-asserted.)
//!
//! Payload: the five block kinds as bits of one word; in the next word the re-rolled action
//! (DAUNTLESS or none), the re-roll source and the status.

use crate::board::NO_SLOT;
use crate::dice::{Dice, RollKind};
use crate::enums::{ParamKey, SkillId};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::reroll::{self, Offer};
use crate::rules::{act, Action, Ctx};
use crate::stack::Entry;
use crate::state::stat;
use crate::steps::{Field, FieldKind};

pub const KINDS: usize = 0;
/// Bit 0: the re-rolled action is DAUNTLESS. Bits 1 and 2: the re-roll source ([`SRC_TEAM`],
/// [`SRC_BLIND_RAGE`]; 0 = none). Bits 3 and 4: the status ([`WAITING`], [`YES`], [`NO`]; 0 =
/// none).
pub const STATE: usize = 1;

pub const K_STAB: i16 = 1 << 0;
pub const K_CHAINSAW: i16 = 1 << 1;
pub const K_VOMIT: i16 = 1 << 2;
pub const K_BREATHE_FIRE: i16 = 1 << 3;
pub const K_CHOMP: i16 = 1 << 4;

pub const RE_ROLLED: i16 = 1;
pub const SRC_SHIFT: u8 = 1;
pub const SRC_MASK: i16 = 3 << SRC_SHIFT;
pub const SRC_TEAM: i16 = 1 << SRC_SHIFT;
pub const SRC_BLIND_RAGE: i16 = 2 << SRC_SHIFT;
pub const STATUS_SHIFT: u8 = 3;
pub const STATUS_MASK: i16 = 3 << STATUS_SHIFT;
pub const WAITING: i16 = 1 << STATUS_SHIFT;
pub const YES: i16 = 2 << STATUS_SHIFT;
pub const NO: i16 = 3 << STATUS_SHIFT;

/// The JSON name of the re-rolled action DAUNTLESS (`re_rolled_actions::java_name`).
pub const ACTION_NAMES: &[&str] = &["com.fumbbl.ffb.skill.common.Dauntless"];
/// The JSON names of the two sources the step records (`re_roll_sources::java_name`).
pub const SOURCE_NAMES: &[&str] = &["Team ReRoll", "Blind Rage"];
/// `ActionStatus` as the step's JSON writes it.
pub const STATUS_NAMES: &[&str] = &["WAITING_FOR_SKILL_USE", "SKILL_CHOICE_YES", "SKILL_CHOICE_NO"];

pub const FIELDS: &[Field] = &[
    Field::bit("usingStab", KINDS, 0),
    Field::bit("usingChainsaw", KINDS, 1),
    Field::bit("usingVomit", KINDS, 2),
    Field::bit("usingBreatheFire", KINDS, 3),
    Field::bit("usingChomp", KINDS, 4),
    Field::new("reRolledAction", STATE, FieldKind::Names(ACTION_NAMES), 0).plus_one().packed(0, 1),
    Field::new("reRollSource", STATE, FieldKind::Names(SOURCE_NAMES), 0).plus_one().packed(SRC_SHIFT, 2),
    Field::new("status", STATE, FieldKind::Names(STATUS_NAMES), 0).plus_one().packed(STATUS_SHIFT, 2),
];
pub const UNSET: &[&str] = &["playerIdSingleUseReRoll"];

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    execute(ctx, e, fx)
}

/// `handle_command`: a declined re-roll clears the source; a skill-use answer goes to the
/// command hooks of the skill it names; then `execute_step`.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    const INDOMITABLE: i16 = SkillId::Indomitable as i16;
    const BLIND_RAGE: i16 = SkillId::BlindRage as i16;
    match a.kind {
        act::DECLINE_RE_ROLL => e.p[STATE] &= !SRC_MASK,
        act::USE_RE_ROLL => {}
        act::USE_SKILL => {
            let used = a.a != 0;
            match a.b {
                // `IndomitableStepModifier::handle_command`.
                INDOMITABLE => e.p[STATE] = e.p[STATE] & !STATUS_MASK | if used { YES } else { NO },
                // `BlindRageStepModifier::handle_command`. (m37 r8) A "yes" that makes the roll
                // run again with Blind Rage as the recorded source is not held: turned away here,
                // at the decision (the fast core re-rolls with Blind Rage by itself and never
                // offers its dialog), so `execute` meets no such source.
                BLIND_RAGE => {
                    let slot = ctx.pos.acting.slot;
                    if used && slot != NO_SLOT && e.p[STATE] & STATUS_MASK == 0 && roll_needed(&ctx.pos, slot, e, true) {
                        return Flow::Unported;
                    }
                    e.p[STATE] = e.p[STATE] & !SRC_MASK | RE_ROLLED | if used { SRC_BLIND_RAGE } else { 0 }
                }
                _ => {}
            }
        }
        // The engine runs the step again on any command; the others are not held.
        _ => return Flow::Unported,
    }
    execute(ctx, e, fx)
}

/// The attacker's strength without modifiers and the defender's with them (3 without a
/// defender).
fn strengths(pos: &crate::state::Position, slot: crate::board::Slot) -> (i32, i32) {
    let attacker = pos.players[slot as usize].base_strength as i32;
    let defender = if pos.g.defender == NO_SLOT { 3 } else { pos.players[pos.g.defender as usize].stats[stat::ST] as i32 };
    (attacker, defender)
}

/// Whether the Dauntless hook rolls: a re-roll, or an unused Dauntless on a regular block
/// (`uses_special_action`: any block kind), and a strength below the defender's by less than 6.
fn roll_needed(pos: &crate::state::Position, slot: crate::board::Slot, e: &Entry, re_rolled: bool) -> bool {
    let p = &pos.players[slot as usize];
    let eligible = re_rolled || (p.has_skill(SkillId::Dauntless) && !pos.used[slot as usize].has(SkillId::Dauntless) && e.p[KINDS] == 0);
    let (attacker, defender) = strengths(pos, slot);
    eligible && attacker < defender && attacker + 6 > defender
}

/// The Dauntless hook (`dauntless_behaviour::execute`), then the Indomitable hook unless the
/// first one stopped the processing (the re-roll offer).
fn execute<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let slot = ctx.pos.acting.slot;
    if slot == NO_SLOT {
        return Flow::Next;
    }
    let mut waiting = false;
    if e.p[STATE] & STATUS_MASK == 0 {
        let re_rolled = e.p[STATE] & RE_ROLLED != 0;
        let (attacker, defender) = strengths(&ctx.pos, slot);
        if roll_needed(&ctx.pos, slot, e, re_rolled) {
            let mut do_roll = true;
            if re_rolled {
                match e.p[STATE] & SRC_MASK {
                    0 => do_roll = false,
                    // (m37 r8, class a) reroll::use_team is total.
                    SRC_TEAM => do_roll = reroll::use_team_held(&mut ctx.pos, &mut ctx.dice, slot),
                    // (m37 r8, class a) Blind Rage as the recorded source with the roll still
                    // to make comes only from the dialog's "yes", turned away in `command`; the
                    // automatic Blind Rage re-roll below records it after the roll.
                    _ => {
                        debug_assert!(false, "Dauntless: a re-roll with Blind Rage as the recorded source");
                        return Flow::Unported;
                    }
                }
            }
            if do_roll {
                // `minimum_roll_dauntless`
                let minimum = (defender - attacker + 1).min(6);
                let mut roll = ctx.dice.d6(RollKind::Other);
                let mut success = roll >= minimum;
                let pos = &mut ctx.pos;
                // Blind Rage re-rolls every failed first roll; it is never marked used here.
                if !success
                    && !re_rolled
                    && pos.players[slot as usize].has_skill(SkillId::BlindRage)
                    && !pos.used[slot as usize].has(SkillId::BlindRage)
                {
                    // The first roll's `ReportDauntlessRoll` (not a re-roll, no target).
                    report_roll(ctx, slot, false, roll, minimum, false, defender);
                    roll = ctx.dice.d6(RollKind::Other);
                    success = roll >= minimum;
                    e.p[STATE] = e.p[STATE] & !SRC_MASK | RE_ROLLED | SRC_BLIND_RAGE;
                    // `ReportReRoll(player, "Blind Rage", successful, minimumRoll)`.
                    if D::RECORDS {
                        ctx.dice.report(crate::report::Rep::ReRoll { slot, source: crate::report::rr_src::BLIND_RAGE, ok: success, roll: minimum as i8 });
                    }
                }
                let reported_re_rolled = e.p[STATE] & RE_ROLLED != 0 && e.p[STATE] & SRC_MASK != 0;
                report_roll(ctx, slot, success, roll, minimum, reported_re_rolled, defender);
                let pos = &mut ctx.pos;
                if success {
                    fx.publish(ParamKey::SuccessfulDauntless, 1);
                    // `canDoubleStrengthAfterDauntless` is Indomitable's alone.
                    if pos.players[slot as usize].has_skill(SkillId::Indomitable) && !pos.used[slot as usize].has(SkillId::Indomitable) {
                        e.p[STATE] |= WAITING;
                        waiting = true;
                        // `DialogSkillUseParameter(player, Indomitable, 0)`, the timer stopped when
                        // the player is on the active team.
                        if D::RECORDS {
                            let stop = crate::board::is_home_slot(slot) == pos.g.home_playing;
                            crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::SKILL_USE, stop);
                        }
                    }
                } else if !re_rolled && !reported_re_rolled {
                    // `ask_for_reroll_if_available`: the one skill that re-rolls the action is
                    // Blind Rage, and an unused one has just re-rolled.
                    match reroll::offer_with(pos, false) {
                        Offer::Asked => {
                            e.p[STATE] = e.p[STATE] & !SRC_MASK | RE_ROLLED | SRC_TEAM;
                            // The processing stops: the Indomitable hook does not run.
                            if D::RECORDS {
                                crate::report::show_re_roll_dialog(&mut ctx.dice, &ctx.pos, ctx.pos.acting.slot);
                            }
                            return Flow::Continue;
                        }
                        Offer::Unknown => {
                            debug_assert!(false, "Dauntless: reroll::offer_with never answers Unknown since m37");
                            return Flow::Unported;
                        }
                        Offer::None => {}
                    }
                }
            }
        }
    }
    // `IndomitableStepModifier::handle_execute_step`.
    if e.p[STATE] & STATUS_MASK == YES {
        let pos = &mut ctx.pos;
        if pos.players[slot as usize].has_skill(SkillId::Indomitable) {
            reroll::mark_skill_used(pos, slot, SkillId::Indomitable);
        }
        fx.publish(ParamKey::DoubleTargetStrength, 1);
        // `ReportIndomitable(acting, defender)`.
        if D::RECORDS {
            let defender = ctx.pos.g.defender;
            ctx.dice.report(crate::report::Rep::Indomitable { slot, defender });
        }
        return Flow::Next;
    }
    // A step that was waiting when it ran again goes on (the Dauntless hook's outcome stands).
    if waiting {
        Flow::Continue
    } else {
        Flow::Next
    }
}

/// `ReportDauntlessRoll(player, success, roll, minimum, re_rolled, defender ST with modifiers,
/// no target)` (`report::Rep::Roll` of `RollId::Dauntless`).
fn report_roll<D: Dice>(ctx: &mut Ctx<D>, slot: crate::board::Slot, ok: bool, roll: i32, minimum: i32, re_rolled: bool, strength: i32) {
    if D::RECORDS {
        let mods = crate::report::dauntless_mod::of(strength, NO_SLOT);
        ctx.dice.report(crate::report::Rep::Roll { id: crate::report::RollId::Dauntless, slot, ok, roll: roll as i8, minimum: minimum as i8, re_rolled, mods });
    }
}

/// `set_parameter`; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    let bit = match p.key {
        ParamKey::UsingStab => K_STAB,
        ParamKey::UsingChainsaw => K_CHAINSAW,
        ParamKey::UsingVomit => K_VOMIT,
        ParamKey::UsingBreatheFire => K_BREATHE_FIRE,
        ParamKey::UsingChomp => K_CHOMP,
        _ => return Recv::Pass,
    };
    if p.v != 0 {
        e.p[KINDS] |= bit;
    } else {
        e.p[KINDS] &= !bit;
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enums::StepId;
    use crate::geom::{Coord, Path};
    use crate::pstate::{PState, BIT_ACTIVE, STANDING};
    use crate::state::{Position, SkillSet};

    const ATT: u8 = 3;
    const DEF: u8 = 40;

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

    /// `make_game(attacker_st, attacker_skills, defender_st)` of step_dauntless.rs: the home
    /// team plays, no team re-roll.
    fn game(attacker_st: i8, skills: &[SkillId], defender_st: i8, dice: &'static [i32]) -> Ctx<Fixed> {
        let mut pos = Position::blank();
        pos.g.home_playing = true;
        pos.acting.slot = ATT;
        pos.g.defender = DEF;
        pos.board.set_coord(ATT, Coord::new(5, 5));
        pos.board.set_state(ATT, PState(STANDING | BIT_ACTIVE));
        pos.board.set_coord(DEF, Coord::new(6, 5));
        pos.board.set_state(DEF, PState(STANDING | BIT_ACTIVE));
        let mut set = SkillSet::EMPTY;
        for s in skills {
            set.insert(*s);
        }
        pos.players[ATT as usize].set_skills(set);
        pos.players[ATT as usize].base_strength = attacker_st;
        pos.players[ATT as usize].stats[stat::ST] = attacker_st;
        pos.players[DEF as usize].stats[stat::ST] = defender_st;
        Ctx { pos, dice: Fixed(dice, 0), path: Path::EMPTY }
    }

    fn run(c: &mut Ctx<Fixed>, e: &mut Entry) -> (Flow, Box<Fx>) {
        let mut fx = Box::new(Fx::new());
        let flow = start(c, e, &mut fx);
        (flow, fx)
    }

    fn answer(c: &mut Ctx<Fixed>, e: &mut Entry, a: Action) -> (Flow, Box<Fx>) {
        let mut fx = Box::new(Fx::new());
        let flow = command(c, e, &a, &mut fx);
        (flow, fx)
    }

    fn fresh() -> Entry {
        Entry::new(StepId::Dauntless)
    }

    /// `no_acting_player_returns_next`, `no_dauntless_skill_returns_next`,
    /// `equal_strength_skips_roll`, `attacker_stronger_skips_roll`,
    /// `strength_gap_too_large_skips_roll`: no die.
    #[test]
    fn a_player_who_does_not_roll_goes_on() {
        let mut c = game(2, &[SkillId::Dauntless], 4, &[]);
        c.pos.acting.slot = NO_SLOT;
        assert_eq!(run(&mut c, &mut fresh()).0, Flow::Next);
        for (att, skills, def) in [
            (2, &[][..], 4),
            (3, &[SkillId::Dauntless][..], 3),
            (4, &[SkillId::Dauntless][..], 3),
            (2, &[SkillId::Dauntless][..], 8),
        ] {
            let mut c = game(att, skills, def, &[]);
            let (flow, fx) = run(&mut c, &mut fresh());
            assert_eq!(flow, Flow::Next);
            assert!(fx.published(0).is_none());
        }
        // Used up.
        let mut c = game(2, &[SkillId::Dauntless], 4, &[]);
        c.pos.used[ATT as usize].insert(SkillId::Dauntless);
        assert_eq!(run(&mut c, &mut fresh()).0, Flow::Next);
    }

    /// `uses_stab_skips_roll`, `uses_chainsaw_skips_roll`: a block kind skips the roll.
    #[test]
    fn a_block_kind_skips_the_roll() {
        for key in [ParamKey::UsingStab, ParamKey::UsingChainsaw, ParamKey::UsingVomit, ParamKey::UsingBreatheFire, ParamKey::UsingChomp] {
            let mut c = game(2, &[SkillId::Dauntless], 4, &[]);
            let mut e = fresh();
            assert_eq!(set_param(&mut e, &Param { key, v: 1 }), Recv::Pass);
            assert_eq!(run(&mut c, &mut e).0, Flow::Next);
            assert_eq!(set_param(&mut e, &Param { key, v: 0 }), Recv::Pass);
            assert_eq!(e, fresh());
        }
    }

    /// `successful_roll_publishes_successful_dauntless`, `failed_roll_returns_next_without_
    /// publishing`: 2 against 4 needs a 3.
    #[test]
    fn the_roll_against_the_strength_gap() {
        for (die, success) in [(3, true), (4, true), (6, true), (2, false), (1, false)] {
            let dice: &'static [i32] = Box::leak(Box::new([die]));
            let mut c = game(2, &[SkillId::Dauntless], 4, dice);
            let mut e = fresh();
            let (flow, fx) = run(&mut c, &mut e);
            assert_eq!(flow, Flow::Next, "{die}");
            assert_eq!(fx.published(0), success.then_some(Param { key: ParamKey::SuccessfulDauntless, v: 1 }), "{die}");
            assert!(fx.published(1).is_none());
            assert_eq!(e, fresh());
            assert_eq!(c.dice.main_calls(), 1);
        }
        // Five below: a 6 is needed, and a 6 is enough.
        let mut c = game(1, &[SkillId::Dauntless], 6, &[5]);
        assert!(run(&mut c, &mut fresh()).1.published(0).is_none());
        let mut c = game(1, &[SkillId::Dauntless], 6, &[6]);
        assert!(run(&mut c, &mut fresh()).1.published(0).is_some());
    }

    /// `defender_strength_with_modifiers_used_for_range_check`, and the attacker's strength
    /// without them.
    #[test]
    fn the_attacker_counts_without_his_modifiers() {
        // With modifiers he would match the defender; without them he is below.
        let mut c = game(2, &[SkillId::Dauntless], 3, &[6]);
        c.pos.players[ATT as usize].stats[stat::ST] = 3;
        assert!(run(&mut c, &mut fresh()).1.published(0).is_some());
        assert_eq!(c.dice.main_calls(), 1);
        let mut c = game(3, &[SkillId::Dauntless], 3, &[]);
        c.pos.players[ATT as usize].stats[stat::ST] = 2;
        assert_eq!(run(&mut c, &mut fresh()).0, Flow::Next);
    }

    /// `failed_roll_with_trr_offers_reroll_prompt`, `decline_reroll_returns_next_step`, and the
    /// accepted re-roll.
    #[test]
    fn a_failed_roll_offers_the_team_re_roll() {
        let rig = |dice| {
            let mut c = game(2, &[SkillId::Dauntless], 4, dice);
            c.pos.turn[0].rerolls = 1;
            let mut e = fresh();
            let (flow, fx) = run(&mut c, &mut e);
            assert_eq!(flow, Flow::Continue);
            assert!(fx.published(0).is_none());
            assert_eq!(e.p[STATE], RE_ROLLED | SRC_TEAM);
            (c, e)
        };
        let (mut c, mut e) = rig(&[1]);
        let (flow, fx) = answer(&mut c, &mut e, Action::new(act::DECLINE_RE_ROLL, 0, 0));
        assert_eq!(flow, Flow::Next);
        assert!(fx.published(0).is_none());
        assert_eq!((e.p[STATE], c.pos.turn[0].rerolls, c.dice.main_calls()), (RE_ROLLED, 1, 1));
        let (mut c, mut e) = rig(&[1, 5]);
        let (flow, fx) = answer(&mut c, &mut e, Action::new(act::USE_RE_ROLL, 0, 0));
        assert_eq!(flow, Flow::Next);
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::SuccessfulDauntless, v: 1 }));
        assert_eq!((c.pos.turn[0].rerolls, c.dice.main_calls()), (0, 2));
        // The re-roll fails too: no second offer.
        let (mut c, mut e) = rig(&[1, 2]);
        let (flow, fx) = answer(&mut c, &mut e, Action::new(act::USE_RE_ROLL, 0, 0));
        assert_eq!(flow, Flow::Next);
        assert!(fx.published(0).is_none());
        // Another command is not held.
        let (mut c, mut e) = rig(&[1]);
        assert_eq!(answer(&mut c, &mut e, Action::new(act::END_TURN, 0, 0)).0, Flow::Unported);
    }

    /// `blind_rage_silently_rerolls_on_failure`, `blind_rage_not_used_twice`.
    #[test]
    fn blind_rage_re_rolls_a_failed_roll_at_once() {
        let mut c = game(2, &[SkillId::Dauntless, SkillId::BlindRage], 4, &[1, 4]);
        c.pos.turn[0].rerolls = 1;
        let mut e = fresh();
        let (flow, fx) = run(&mut c, &mut e);
        assert_eq!(flow, Flow::Next);
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::SuccessfulDauntless, v: 1 }));
        assert_eq!(e.p[STATE], RE_ROLLED | SRC_BLIND_RAGE);
        assert!(!c.pos.used[ATT as usize].has(SkillId::BlindRage));
        assert_eq!(c.dice.main_calls(), 2);
        // Both fail: no team re-roll offer after the skill's.
        let mut c = game(2, &[SkillId::Dauntless, SkillId::BlindRage], 4, &[1, 2]);
        c.pos.turn[0].rerolls = 1;
        let (flow, fx) = run(&mut c, &mut fresh());
        assert_eq!(flow, Flow::Next);
        assert!(fx.published(0).is_none());
        // A used Blind Rage does not re-roll.
        let mut c = game(2, &[SkillId::Dauntless, SkillId::BlindRage], 4, &[1]);
        c.pos.used[ATT as usize].insert(SkillId::BlindRage);
        let (flow, fx) = run(&mut c, &mut fresh());
        assert_eq!(flow, Flow::Next);
        assert!(fx.published(0).is_none());
        assert_eq!(c.dice.main_calls(), 1);
    }

    /// `successful_dauntless_with_indomitable_asks_the_coach`,
    /// `indomitable_accepted_via_command_publishes_double_strength_and_reports`,
    /// `indomitable_declined_via_command_does_not_publish_double_strength`.
    #[test]
    fn indomitable_is_offered_after_a_success() {
        let rig = || {
            let mut c = game(2, &[SkillId::Dauntless, SkillId::Indomitable], 4, &[5]);
            let mut e = fresh();
            let (flow, fx) = run(&mut c, &mut e);
            assert_eq!(flow, Flow::Continue);
            assert_eq!(fx.published(0), Some(Param { key: ParamKey::SuccessfulDauntless, v: 1 }));
            assert!(fx.published(1).is_none());
            assert_eq!(e.p[STATE], WAITING);
            (c, e)
        };
        let use_skill = |skill: SkillId, used: bool| Action::new(act::USE_SKILL, used as i16, skill as i16);
        let (mut c, mut e) = rig();
        let (flow, fx) = answer(&mut c, &mut e, use_skill(SkillId::Indomitable, true));
        assert_eq!(flow, Flow::Next);
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::DoubleTargetStrength, v: 1 }));
        assert_eq!(e.p[STATE], YES);
        assert!(c.pos.used[ATT as usize].has(SkillId::Indomitable));
        assert!(c.pos.acting.used_skills.has(SkillId::Indomitable));
        let (mut c, mut e) = rig();
        let (flow, fx) = answer(&mut c, &mut e, use_skill(SkillId::Indomitable, false));
        assert_eq!(flow, Flow::Next);
        assert!(fx.published(0).is_none());
        assert_eq!(e.p[STATE], NO);
        assert!(!c.pos.used[ATT as usize].has(SkillId::Indomitable));
        // An answer that names another skill: the step goes on, still waiting, nothing doubled.
        let (mut c, mut e) = rig();
        let (flow, fx) = answer(&mut c, &mut e, use_skill(SkillId::Block, true));
        assert_eq!(flow, Flow::Next);
        assert!(fx.published(0).is_none());
        assert_eq!(e.p[STATE], WAITING);
        assert_eq!(c.dice.main_calls(), 1);
        // A used Indomitable is not offered.
        let mut c = game(2, &[SkillId::Dauntless, SkillId::Indomitable], 4, &[5]);
        c.pos.used[ATT as usize].insert(SkillId::Indomitable);
        assert_eq!(run(&mut c, &mut fresh()).0, Flow::Next);
    }

    /// `the_answer_sets_the_dauntless_re_roll` (blind_rage_behaviour.rs): the stray answer
    /// records the re-roll; a re-roll from that source is not held: (m37 r8) the "yes" that would
    /// roll again with it is turned away at the command, before it records anything.
    #[test]
    fn a_blind_rage_answer_records_the_re_roll() {
        let use_skill = |used: bool| Action::new(act::USE_SKILL, used as i16, SkillId::BlindRage as i16);
        let mut c = game(2, &[SkillId::Dauntless], 4, &[]);
        let mut e = fresh();
        assert_eq!(answer(&mut c, &mut e, use_skill(false)).0, Flow::Next);
        assert_eq!(e.p[STATE], RE_ROLLED);
        let mut e = fresh();
        let before = e.p[STATE];
        assert_eq!(answer(&mut c, &mut e, use_skill(true)).0, Flow::Unported);
        assert_eq!(e.p[STATE], before);
        assert_eq!(c.dice.main_calls(), 0);
    }
}
