//! bb2025 `StepRightStuff`: `ffb-engine/src/step/bb2025/ttm/step_right_stuff.rs`, on the newest
//! revision (OPTIONAL_DODGE_MODIFIERS, DWARFEN_GRIT and TTM_OUT_OF_BOUNDS_ENDS_TURN on: the
//! `rework` flow with the kept roll and `offer_rescue`).
//!
//! Ported: a thrown player who fell or left the pitch (END_TURN, the next step); the landing:
//! THROWN_PLAYER_STATE goes out first, the player gets his state from before the throw, the
//! ball he carries comes with him; the landing roll (one d6 against his agility plus one for a
//! throw that was not accurate and one per tackle zone, at least 2), skipped for a player who
//! landed on another, was prone, stunned or distracted before the throw; a fumble by a thrower
//! whose fumbled team-mates land safely succeeds; a success goes to its label (a touchdown
//! ends the turn, a ball on the square bounces); a failure is offered the team re-roll once
//! (the answer: used with its Loner roll, or declined; an accept naming the drive bonus
//! re-roll); a swooping player's failed roll is re-rolled with his Swoop at once (no prompt,
//! once); the thrown player's unused single-die skill (Halfling Luck) is the dialog's skill
//! (`reroll::other_choice`: it raises the dialog without a team re-roll, a bare accept uses it
//! when no team re-roll is listed); a skill use while the offer waits (Swoop's makes Swoop the
//! source, any other runs the step as another command does); the failed landing
//! (`injury::handle_ttm_landing`, for a fumbled kick `injury::handle_ktm_fumble`) publishes the
//! steady-footing context with the drop-player context of the thrown player (the turn ends when
//! he had the ball).
//!
//! Not fielded (m37 class (c)): a failed roll of a player with Consummate Professional (the
//! modifier options; the skill is dropped from every bb2025 star), a landing that meets Dwarfen
//! Grit or a defender property no bb2025 player has (debug-asserted). (Any other command than
//! the two re-roll answers runs the step again with the team re-roll the offer named, as the
//! engine does; Pro is the acting player's only.)
//!
//! Not held: the selected modifier skills. The landing and completion statistics are records
//! for the host carry (F17.2 W2).
//!
//! Payload: the success label, the state before the throw (`PlayerState` id, held when
//! `PH_OLD` is set), the thrown player (slot + 1), the flags, and the roll state as
//! `pick_up`: the kept roll, re-roll used, awaiting rescue, the re-roll state.

use crate::board::{Slot, NO_SLOT};
use crate::dice::{Dice, RollKind};
use crate::enums::{Label, ParamKey, SkillId};
use crate::geom::Coord;
use crate::injury::{handle_ktm_fumble, handle_ttm_landing, DropCtx, Sfc};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::moves::find_tacklezones;
use crate::props::prop;
use crate::pstate::{PState, FALLING};
use crate::reroll::{self, action, skill_roll_successful, source, Bare, Choice, Offer};
use crate::rules::{act, Action, Ctx};
use crate::stack::Entry;
use crate::state::stat;
use crate::steps::catch_scatter_throw_in::mode as catch_mode;
use crate::steps::end_feeding::check_touchdown;
use crate::steps::throw_team_mate::{pass_result_of, player_word, state_word_of};
use crate::steps::{Field, FieldKind};

pub const GOTO_ON_SUCCESS: usize = 0;
pub const OLD_STATE: usize = 1;
/// `thrown_player_id`: slot + 1, 0 = none.
pub const THROWN: usize = 2;
/// Bits 0 and 1: `thrown_player_has_ball` (0 none, 1 false, 2 true). Bit 2:
/// `drop_thrown_player`. Bit 3: `kicked_player`. Bit 4: `using_swoop`. Bits 5 and 6: the pass
/// result ([`PASS_RESULT_NAMES`], 0 = none).
pub const FLAGS: usize = 3;
/// Bits 0-2 the kept roll (0 = none), bit 3 re-roll used, bit 4 awaiting rescue, the re-roll
/// state from [`RR_SHIFT`].
pub const STATE: usize = 4;

const HAS_BALL_MASK: i16 = 3;
const HAS_BALL_TRUE: i16 = 2;
pub const F_DROP: i16 = 1 << 2;
pub const F_KICKED: i16 = 1 << 3;
pub const F_USING_SWOOP: i16 = 1 << 4;
const RESULT_SHIFT: u8 = 5;
const RESULT_MASK: i16 = 3 << RESULT_SHIFT;
const R_ACCURATE: i16 = 1;
const R_INACCURATE: i16 = 2;
const R_FUMBLE: i16 = 3;

const ROLL_MASK: i16 = 7;
const USED: i16 = 1 << 3;
const AWAITING: i16 = 1 << 4;
pub const RR_SHIFT: u8 = 5;

pub const PH_OLD: u8 = 1 << 0;

/// `step_json::pass_result`; the first entry stands for "none".
pub const PASS_RESULT_NAMES: &[&str] = &["", "ACCURATE", "INACCURATE", "FUMBLE"];

pub const FIELDS: &[Field] = &[
    Field::label("gotoLabelOnSuccess", GOTO_ON_SUCCESS),
    Field::new("oldDefenderState", OLD_STATE, FieldKind::State, 0).written(PH_OLD),
    Field::new("thrownPlayerId", THROWN, FieldKind::Player, 0).plus_one(),
    Field::new("thrownPlayerHasBall", FLAGS, FieldKind::Bool, 0).plus_one().packed(0, 2),
    Field::bit("dropThrownPlayer", FLAGS, 2),
    Field::bit("isKickedPlayer", FLAGS, 3),
    Field::bit("usingSwoop", FLAGS, 4),
    Field::new("passResult", FLAGS, FieldKind::Names(PASS_RESULT_NAMES), 0).packed(RESULT_SHIFT, 2),
    Field::new("rightStuffRoll", STATE, FieldKind::Int, 0).packed(0, 3),
    Field::bit("reRollUsed", STATE, 3),
    Field::bit("awaitingRescue", STATE, 4),
    reroll::action_field(STATE, RR_SHIFT),
    reroll::source_field_named(STATE, RR_SHIFT, SOURCE_NAMES),
];
/// The step's re-roll sources (index + 1): the team re-roll and a swooping player's Swoop.
pub const SOURCE_NAMES: &[&str] = &["Team ReRoll", "Swoop"];
/// The [`SOURCE_NAMES`] value of Swoop.
const SWOOP: i16 = 2;
pub const UNSET: &[&str] = &["playerIdSingleUseReRoll", "selectedAgilityModifierSkills"];

fn flag(e: &mut Entry, bit: i16, on: bool) {
    e.p[FLAGS] = e.p[FLAGS] & !bit | if on { bit } else { 0 };
}

/// `RightStuffModifierFactory::find_applicable` summed with the agility
/// (`find_modifiers`, no skill selected): at least 2.
pub fn minimum_roll(pos: &crate::state::Position, thrown: Slot, result: i16) -> i32 {
    let mut sum = pos.players[thrown as usize].stats[stat::AG] as i32;
    if result == R_INACCURATE || result == R_FUMBLE {
        sum += 1;
    }
    sum += find_tacklezones(pos, thrown) as i32;
    sum.max(2)
}

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    if e.p[THROWN] == 0 {
        return Flow::Next;
    }
    let thrown = (e.p[THROWN] - 1) as Slot;
    let pos = &mut ctx.pos;
    let coord = pos.board.coord(thrown);
    let state = pos.board.state(thrown).unwrap_or(PState(0));
    if state.base() == FALLING || coord.is_box() {
        fx.publish(ParamKey::EndTurn, 1);
        fx.publish(ParamKey::ThrownPlayerCoordinate, Coord::NONE.pack() as i32);
        return Flow::Next;
    }
    let old = if e.phase & PH_OLD != 0 { crate::steps::block_ball_and_chain::word_state(e.p[OLD_STATE]) } else { PState(0) };
    fx.publish(ParamKey::ThrownPlayerState, old.0 as i32);
    pos.board.set_state(thrown, old);
    let has_ball = e.p[FLAGS] & HAS_BALL_MASK == HAS_BALL_TRUE;
    if has_ball {
        pos.g.ball = coord;
    }
    let result = (e.p[FLAGS] & RESULT_MASK) >> RESULT_SHIFT;
    let fumbled_ktm = result == R_FUMBLE && e.p[FLAGS] & F_KICKED != 0;
    let auto_fail = e.phase & PH_OLD != 0 && (old.is_prone_or_stunned() || old.is_distracted());
    let mut do_roll = e.p[FLAGS] & F_DROP == 0 && !fumbled_ktm && !auto_fail;
    if do_roll && e.p[STATE] & AWAITING != 0 {
        e.p[STATE] &= !AWAITING;
        let src = reroll::source_of(e.p[STATE], RR_SHIFT);
        let used = e.p[STATE] & USED == 0
            && match src {
                source::NONE => false,
                // (a): `use_team` is total since m37.
                source::TEAM => {
                    let used = reroll::use_team(pos, &mut ctx.dice, thrown);
                    debug_assert!(used.is_some(), "use_team undecided");
                    used.unwrap_or(false)
                }
                // `use_pro_or_skill_re_roll`, the skill branch (the source names the skill).
                // (a): `use_skill` is total since m37.
                SWOOP => {
                    let used = reroll::use_skill(pos, &mut ctx.dice, thrown, SkillId::Swoop);
                    debug_assert!(used.is_some(), "use_skill undecided");
                    used.unwrap_or(false)
                }
                // (a): the step records only the team re-roll and Swoop.
                _ => {
                    debug_assert!(false, "a Right Stuff re-roll source the step never records");
                    false
                }
            };
        if used {
            e.p[STATE] = (e.p[STATE] | USED) & !ROLL_MASK;
        } else {
            do_roll = false;
        }
    }
    if do_roll {
        let pos = &mut ctx.pos;
        let minimum = minimum_roll(pos, thrown, result);
        let roll_dice = e.p[STATE] & ROLL_MASK == 0;
        if roll_dice {
            e.p[STATE] |= ctx.dice.d6(RollKind::Other) as i16 & ROLL_MASK;
        }
        let mut successful = skill_roll_successful((e.p[STATE] & ROLL_MASK) as i32, minimum);
        let thrower = pos.g.thrower;
        if result == R_FUMBLE && thrower != NO_SLOT && pos.players[thrower as usize].has_prop(prop::FUMBLED_PLAYER_LANDS_SAFELY) {
            successful = true;
            // `ReportSkillUse(thrower, Reliable, true, FUMBLED_PLAYER_LANDS_SAFELY)`, only on a
            // fresh roll (1121).
            if D::RECORDS && roll_dice {
                ctx.dice.report(crate::report::Rep::SkillUse { slot: thrower, skill: SkillId::Reliable, used: true, use_: crate::report::su::FUMBLED_PLAYER_LANDS_SAFELY, null_skill: false });
            }
        } else if D::RECORDS && roll_dice {
            // `ReportRightStuffRoll(thrown, successful, roll, minimum, reRollUsed, modifiers)`;
            // a kept die is not reported again (1121).
            use crate::report::right_stuff_mod as m;
            let tz = (find_tacklezones(pos, thrown) as u64).min(15);
            let mods = tz << m::TZ_SHIFT
                | if result == R_INACCURATE { m::SUBPAR } else { 0 }
                | if result == R_FUMBLE { m::FUMBLED } else { 0 };
            let roll = (e.p[STATE] & ROLL_MASK) as i8;
            let re_rolled = e.p[STATE] & USED != 0;
            ctx.dice.report(crate::report::Rep::Roll { id: crate::report::RollId::RightStuff, slot: thrown, ok: successful, roll, minimum: minimum as i8, re_rolled, mods });
        }
        if successful {
            // (F17.2 W2) The landing (`addLanding`: landings and its SPP) and, after an accurate
            // throw, the thrower's completion (no prayer SPP here), for the host carry.
            if D::RECORDS {
                use crate::report::{stat as rs, Rep, Res};
                ctx.dice.report(Rep::Res(Res::Add { slot: thrown, stat: rs::LANDINGS, n: 1 }));
                ctx.dice.report(Rep::Res(Res::Add { slot: thrown, stat: rs::SPP_GAINED, n: 1 }));
                if result == R_ACCURATE && thrower != NO_SLOT {
                    ctx.dice.report(Rep::Res(Res::Completion { slot: thrower, prayer_spp: false }));
                }
            }
            fx.publish(ParamKey::ThrownPlayerCoordinate, Coord::NONE.pack() as i32);
            if has_ball {
                if check_touchdown(pos) {
                    fx.publish(ParamKey::EndTurn, 1);
                }
            } else {
                let at = pos.board.coord(thrown);
                if at.is_some() && at == pos.g.ball {
                    pos.g.ball_moving = true;
                    fx.publish(ParamKey::CatchScatterThrowInMode, catch_mode::SCATTER_BALL as i32 - 1);
                }
            }
            return Flow::Goto(Label::from_u8(e.p[GOTO_ON_SUCCESS] as u8));
        }
        // `offer_rescue`
        reroll::set_action(&mut e.p[STATE], RR_SHIFT, action::RIGHT_STUFF);
        let p = &pos.players[thrown as usize];
        // (m37, class c) Consummate Professional's modifier options: the skill is dropped from
        // every bb2025 star (`data/star_players/bb2025.json`) and in no roster.
        if p.has_skill(SkillId::ConsummateProfessional) {
            debug_assert!(false, "Consummate Professional is refused at entry (entry::class_c)");
            return Flow::Unported;
        }
        // A swooping player (no modifier option): his Swoop is the re-roll, used at once (the
        // engine's REPEAT through `execute_step`).
        if e.p[STATE] & USED == 0 && e.p[FLAGS] & F_USING_SWOOP != 0 && p.has_prop(prop::TTM_SCATTERS_IN_SINGLE_DIRECTION) {
            // (a): Swoop alone has the property, no temporary grant gives it
            // (`init_scatter_player::a_single_skill_has_each_ttm_property`).
            debug_assert!(
                reroll::only_skill_with(pos, thrown, prop::TTM_SCATTERS_IN_SINGLE_DIRECTION) == Some(Some(SkillId::Swoop)),
                "another skill scatters a thrown player in a single direction"
            );
            reroll::set_source(&mut e.p[STATE], RR_SHIFT, SWOOP);
            e.p[STATE] |= AWAITING;
            return start(ctx, e, fx);
        }
        // The dialog's skill: for a thrown player who is not acting, `find_player_reroll_source`
        // takes only skills of REGULAR usage, so Swoop (once per turn by a team-mate) is none.
        // Pro is listed only for the acting player (`is_pro_re_roll_available`,
        // `reroll::pro_available`), and Pro re-rolls no RIGHT_STUFF (its one source is
        // SINGLE_DIE_PER_ACTIVATION): for the thrown player it shapes nothing.
        // His unused single-die skill is the dialog's skill (`reroll::other_choice`).
        if e.p[STATE] & USED == 0 {
            // (a): the thrown player is the acting one only after a Swoop take-off, and then
            // he is swooping with the property: the branch above. A thrown player who is not
            // acting has no Pro to offer (`pro_available`: the acting player only).
            debug_assert!(
                thrown != pos.acting.slot && reroll::pro_available(pos, thrown) == Some(false),
                "a Right Stuff dialog of the acting player"
            );
            let asked = if reroll::has_unused_skill_with(pos, thrown, prop::CAN_REROLL_SINGLE_DIE_ONCE_PER_PERIOD) {
                // (a): `other_choice` is never `Unknown` (it reads no acting player).
                match reroll::other_choice(pos, thrown) {
                    o @ Choice::Unknown => {
                        debug_assert!(o != Choice::Unknown, "other_choice undecided");
                        false
                    }
                    Choice::Asked(_) => true,
                    Choice::None => false,
                }
            } else {
                let offer = reroll::team_offer(pos, thrown);
                debug_assert!(offer != Offer::Unknown, "an undecided offer");
                offer == Offer::Asked
            };
            if asked {
                e.p[STATE] |= AWAITING;
                reroll::set_source(&mut e.p[STATE], RR_SHIFT, source::TEAM);
                if D::RECORDS {
                    crate::report::show_modifier_choice_dialog(&mut ctx.dice, &ctx.pos, thrown);
                }
                return Flow::Continue;
            }
        }
    }
    // The failed landing: a fumbled kick is `InjuryTypeFumbledKtmApoKo`.
    let thrower = ctx.pos.acting.slot;
    let landed = if fumbled_ktm { handle_ktm_fumble(ctx, thrower, thrown) } else { handle_ttm_landing(ctx, thrower, thrown) };
    // (m37, class c) The two functions' only `None` left: a thrown player's unused Dwarfen Grit
    // or a defender property no bb2025 player has (`injury::unfielded_props`); neither is
    // fielded in bb2025. Debug-asserted; a plain fall stands in.
    debug_assert!(landed.is_some(), "a landing injury of a player not fielded in bb2025");
    let injury = landed.unwrap_or(crate::injury::Injury { defender: thrown, ..crate::injury::Injury::FALL });
    let context = DropCtx {
        injury,
        end_turn: has_ball,
        eligible_for_safe_pair_of_hands: false,
        requires_armour_break: false,
        already_dropped: false,
        end_turn_without_knockdown: false,
    };
    fx.publish(ParamKey::SteadyFootingContext, Sfc::Drop(context).pack());
    fx.publish(ParamKey::ThrownPlayerCoordinate, Coord::NONE.pack() as i32);
    Flow::Next
}

/// `handle_command`: the answer to the re-roll prompt (a bare accept is the team re-roll).
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    if e.p[STATE] & AWAITING == 0 || reroll::action_of(e.p[STATE], RR_SHIFT) != action::RIGHT_STUFF {
        return Flow::Unported;
    }
    match a.kind {
        act::DECLINE_RE_ROLL => reroll::set_source(&mut e.p[STATE], RR_SHIFT, source::NONE),
        act::USE_RE_ROLL => {
            // A bare accept of a dialog that lists no team re-roll uses the offered skill (the
            // thrown player's single-die skill), named here for `use_team`.
            let pos = &ctx.pos;
            let thrown = (e.p[THROWN] - 1) as Slot;
            if e.p[THROWN] != 0
                && pos.g.named_re_roll == reroll::named::NONE
                && reroll::has_unused_skill_with(pos, thrown, prop::CAN_REROLL_SINGLE_DIE_ONCE_PER_PERIOD)
            {
                match reroll::other_choice(pos, thrown) {
                    Choice::Asked(Bare::Team) => {}
                    Choice::Asked(Bare::Skill(s)) => ctx.pos.g.named_re_roll = reroll::named::skill(s),
                    _ => return Flow::Unported,
                }
            }
            reroll::set_source(&mut e.p[STATE], RR_SHIFT, source::TEAM)
        }
        // A skill use (`handle_command`'s CLIENT_USE_SKILL arm): a used skill that scatters a
        // thrown player in a single direction makes Swoop the source; any other runs the step as
        // any other command does.
        act::USE_SKILL => {
            if a.b < 0 || a.b as usize >= SkillId::COUNT {
                return Flow::Unported;
            }
            if a.a != 0 && crate::props::skill_props(SkillId::from_u8(a.b as u8)).has(prop::TTM_SCATTERS_IN_SINGLE_DIRECTION) {
                reroll::set_source(&mut e.p[STATE], RR_SHIFT, SWOOP);
            }
        }
        // Any other command runs `execute_step` with the source the offer set (the team
        // re-roll): the re-roll is used.
        _ => {}
    }
    start(ctx, e, fx)
}

/// `init_parameter`: the success label and the kick flag come only with the sequence.
pub fn init_param(e: &mut Entry, p: &Param) {
    match p.key {
        ParamKey::GotoLabelOnSuccess => e.p[GOTO_ON_SUCCESS] = p.v as i16,
        ParamKey::IsKickedPlayer => flag(e, F_KICKED, p.v != 0),
        _ => {
            let _ = set_param(e, p);
        }
    }
}

/// `set_parameter`; nothing is consumed. A published IS_KICKED_PLAYER is not taken.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::ThrownPlayerHasBall => e.p[FLAGS] = e.p[FLAGS] & !HAS_BALL_MASK | (1 + (p.v != 0) as i16),
        ParamKey::ThrownPlayerId => e.p[THROWN] = player_word(p.v),
        ParamKey::DropThrownPlayer => flag(e, F_DROP, p.v != 0),
        // The `PassOutcome` discriminant: 0 complete, 1 inaccurate, 2 fumble.
        ParamKey::PassResultParam => {
            e.p[FLAGS] = e.p[FLAGS] & !RESULT_MASK | (pass_result_of(p.v) as i16 + 1) << RESULT_SHIFT;
        }
        ParamKey::OldDefenderState => {
            e.p[OLD_STATE] = state_word_of(p.v);
            e.phase |= PH_OLD;
        }
        ParamKey::UsingSwoop => flag(e, F_USING_SWOOP, p.v != 0),
        _ => {}
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enums::{ApothecaryMode, StepId};
    use crate::geom::Path;
    use crate::pstate::{BIT_ACTIVE, IN_THE_AIR, MOVING, PRONE, STANDING};
    use crate::state::{Position, SkillSet};

    const THROWER: Slot = 1;
    const MATE: Slot = 2;
    const FOE: Slot = 40;
    const AT: Coord = Coord::new(10, 6);

    struct Fixed(&'static [i32], usize);
    impl Dice for Fixed {
        fn die(&mut self, _sides: u32, _kind: RollKind) -> i32 {
            self.1 += 1;
            self.0[self.1 - 1]
        }
        fn collections_next_int(&mut self, _bound: i32) -> i32 {
            unreachable!()
        }
        fn main_calls(&self) -> u64 {
            self.1 as u64
        }
    }

    fn game(dice: &'static [i32]) -> Ctx<Fixed> {
        let mut pos = Position::blank();
        pos.g.home_playing = true;
        pos.board.set_coord(THROWER, Coord::new(4, 6));
        pos.board.set_state(THROWER, PState(MOVING | BIT_ACTIVE));
        pos.board.set_coord(MATE, AT);
        pos.board.set_state(MATE, PState(IN_THE_AIR | BIT_ACTIVE));
        pos.acting.slot = THROWER;
        pos.g.thrower = THROWER;
        pos.players[MATE as usize].stats[stat::AG] = 3;
        pos.players[MATE as usize].stats[stat::AV] = 8;
        Ctx { pos, dice: Fixed(dice, 0), path: Path::EMPTY }
    }

    fn give(e: &mut Entry, key: ParamKey, v: i32) -> Recv {
        set_param(e, &Param { key, v })
    }

    fn step(result: i32) -> Entry {
        let mut e = Entry::new(StepId::RightStuff);
        init_param(&mut e, &Param { key: ParamKey::GotoLabelOnSuccess, v: Label::END_THROW_TEAM_MATE as i32 });
        init_param(&mut e, &Param { key: ParamKey::IsKickedPlayer, v: 0 });
        for (key, v) in [
            (ParamKey::ThrownPlayerId, MATE as i32),
            (ParamKey::ThrownPlayerHasBall, 0),
            (ParamKey::PassResultParam, result),
            (ParamKey::OldDefenderState, (STANDING | BIT_ACTIVE) as i32),
        ] {
            assert_eq!(give(&mut e, key, v), Recv::Pass);
        }
        e
    }

    fn published(fx: &Fx) -> Vec<(ParamKey, i32)> {
        let mut out = Vec::new();
        while let Some(p) = fx.published(out.len()) {
            out.push((p.key, p.v));
        }
        out
    }

    const NONE_AT: i32 = Coord::NONE.pack() as i32;
    const OLD: i32 = (STANDING | BIT_ACTIVE) as i32;

    /// `start_returns_next_step`, `falling_player_publishes_end_turn_and_returns_next_step`.
    #[test]
    fn no_player_or_a_fallen_one_goes_on() {
        let mut c = game(&[]);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut Entry::new(StepId::RightStuff), &mut fx), Flow::Next);
        assert!(published(&fx).is_empty());
        c.pos.board.set_state(MATE, PState(FALLING));
        assert_eq!(start(&mut c, &mut step(0), &mut fx), Flow::Next);
        assert_eq!(published(&fx), vec![(ParamKey::EndTurn, 1), (ParamKey::ThrownPlayerCoordinate, NONE_AT)]);
        assert_eq!(c.pos.board.state(MATE), Some(PState(FALLING)));
    }

    /// `successful_landing_goes_to_success_label`: the state from before the throw, the roll
    /// against the agility; an inaccurate throw and a tackle zone add one each.
    #[test]
    fn a_landing_roll_against_the_agility() {
        let mut c = game(&[3]);
        let mut e = step(0);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Goto(Label::END_THROW_TEAM_MATE));
        assert_eq!(published(&fx), vec![(ParamKey::ThrownPlayerState, OLD), (ParamKey::ThrownPlayerCoordinate, NONE_AT)]);
        assert_eq!(c.pos.board.state(MATE), Some(PState(STANDING | BIT_ACTIVE)));
        assert_eq!(c.dice.1, 1);

        assert_eq!(minimum_roll(&c.pos, MATE, 1), 3);
        assert_eq!(minimum_roll(&c.pos, MATE, R_INACCURATE), 4);
        assert_eq!(minimum_roll(&c.pos, MATE, R_FUMBLE), 4);
        c.pos.board.set_coord(FOE, Coord::new(11, 6));
        c.pos.board.set_state(FOE, PState(STANDING | BIT_ACTIVE));
        assert_eq!(minimum_roll(&c.pos, MATE, R_INACCURATE), 5);
        c.pos.players[MATE as usize].stats[stat::AG] = 1;
        c.pos.board.set_state(FOE, PState(PRONE));
        assert_eq!(minimum_roll(&c.pos, MATE, 1), 2);
    }

    /// A landing on the ball bounces it; a carrier in the end zone scores.
    #[test]
    fn the_ball_at_the_landing() {
        let mut c = game(&[6]);
        c.pos.g.ball = AT;
        c.pos.g.ball_in_play = true;
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut step(0), &mut fx), Flow::Goto(Label::END_THROW_TEAM_MATE));
        assert!(c.pos.g.ball_moving);
        assert_eq!(published(&fx)[2], (ParamKey::CatchScatterThrowInMode, catch_mode::SCATTER_BALL as i32 - 1));

        let mut c = game(&[6]);
        c.pos.g.ball_in_play = true;
        let mut e = step(0);
        give(&mut e, ParamKey::ThrownPlayerHasBall, 1);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Goto(Label::END_THROW_TEAM_MATE));
        assert_eq!(c.pos.g.ball, AT);
        assert_eq!(published(&fx).len(), 2);
    }

    /// `the_failed_landing_is_a_drop_player_context_from_the_switch_on`: no re-roll to offer,
    /// the armour roll, the context of the thrown player (THROWN_PLAYER, not eligible for Safe
    /// Pair of Hands, the turn ends with the ball).
    #[test]
    fn a_failed_landing_publishes_the_drop_context() {
        for has_ball in [false, true] {
            let mut c = game(&[2, 3, 4]);
            let mut e = step(0);
            give(&mut e, ParamKey::ThrownPlayerHasBall, has_ball as i32);
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
            let p = published(&fx);
            assert_eq!(p[0], (ParamKey::ThrownPlayerState, OLD));
            let Some(Sfc::Drop(d)) = Sfc::unpack(p[1].1) else { panic!() };
            assert_eq!(p[1].0, ParamKey::SteadyFootingContext);
            assert_eq!((d.injury.defender, d.injury.mode, d.injury.attacker), (MATE, ApothecaryMode::ThrownPlayer, THROWER));
            assert_eq!((d.injury.base, d.injury.kind), (PRONE, crate::injury::kind::TTM_LANDING));
            assert_eq!((d.end_turn, d.eligible_for_safe_pair_of_hands), (has_ball, false));
            assert_eq!(p[2], (ParamKey::ThrownPlayerCoordinate, NONE_AT));
            assert_eq!(c.dice.1, 3);
        }
    }

    /// `drop_thrown_player_skips_roll_and_goes_to_injury`, the prone-before-the-throw rule and
    /// a fumbled kick: no landing die.
    #[test]
    fn some_landings_fail_without_a_roll() {
        let mut c = game(&[3, 4]);
        let mut e = step(0);
        give(&mut e, ParamKey::DropThrownPlayer, 1);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!(c.dice.1, 2);

        let mut c = game(&[3, 4]);
        let mut e = step(0);
        give(&mut e, ParamKey::OldDefenderState, PRONE as i32);
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!((c.dice.1, c.pos.board.state(MATE)), (2, Some(PState(PRONE))));

        // A fumbled kick (step_right_stuff.rs `fumbled_kick_injury_type`, bb2025
        // InjuryTypeFumbledKtmApoKo): no landing die, no armour roll, the injury dice (3 + 3:
        // stunned, which is a knock-out), the context in the mode THROWN_PLAYER.
        let mut c = game(&[3, 3]);
        let mut e = step(2);
        init_param(&mut e, &Param { key: ParamKey::IsKickedPlayer, v: 1 });
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!(c.dice.1, 2);
        let p = published(&fx);
        let Some(Sfc::Drop(d)) = Sfc::unpack(p[1].1) else { panic!() };
        assert_eq!((d.injury.defender, d.injury.mode, d.injury.attacker), (MATE, ApothecaryMode::ThrownPlayer, THROWER));
        assert_eq!((d.injury.base, d.injury.armor_broken, d.injury.kind), (crate::pstate::KNOCKED_OUT, true, crate::injury::kind::KTM_FUMBLE));
        // A published IS_KICKED_PLAYER is not taken.
        let mut e = step(2);
        give(&mut e, ParamKey::IsKickedPlayer, 1);
        assert_eq!(e.p[FLAGS] & F_KICKED, 0);
    }

    /// The rework flow: a failed roll with a team re-roll waits with the roll kept; accepted,
    /// the re-roll is spent and the die rolled again, once; declined, the landing fails.
    #[test]
    fn a_failed_landing_is_offered_the_team_re_roll_once() {
        let mut c = game(&[2, 2, 3, 4]);
        c.pos.turn[0].rerolls = 1;
        let mut e = step(0);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert_eq!(e.p[STATE] & (ROLL_MASK | USED | AWAITING), 2 | AWAITING);
        assert_eq!((reroll::action_of(e.p[STATE], RR_SHIFT), reroll::source_of(e.p[STATE], RR_SHIFT)), (action::RIGHT_STUFF, source::TEAM));
        assert_eq!(published(&fx), vec![(ParamKey::ThrownPlayerState, OLD)]);
        let mut fx = Box::new(Fx::new());
        let accept = Action::new(act::USE_RE_ROLL, 0, 0);
        assert_eq!(command(&mut c, &mut e, &accept, &mut fx), Flow::Next);
        assert_eq!(c.pos.turn[0].rerolls, 0);
        assert_eq!(e.p[STATE] & (ROLL_MASK | USED | AWAITING), 2 | USED);
        assert_eq!(c.dice.1, 4);
        assert_eq!(published(&fx)[1].0, ParamKey::SteadyFootingContext);

        let mut c = game(&[2, 3, 4]);
        c.pos.turn[0].rerolls = 1;
        let mut e = step(0);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        let decline = Action::new(act::DECLINE_RE_ROLL, 0, 0);
        assert_eq!(command(&mut c, &mut e, &decline, &mut fx), Flow::Next);
        assert_eq!((c.pos.turn[0].rerolls, c.dice.1), (1, 3));

        // A re-rolled success.
        let mut c = game(&[2, 5]);
        c.pos.turn[0].rerolls = 1;
        let mut e = step(0);
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert_eq!(command(&mut c, &mut e, &accept, &mut fx), Flow::Goto(Label::END_THROW_TEAM_MATE));
    }

    /// engine: step_right_stuff.rs::failed_landing_ignores_the_throwers_single_die_reroll: the
    /// thrower's single-die re-roll skill (Thinking Man's Troll) is not the thrown player's, so
    /// a failed landing without a team re-roll is offered nothing.
    #[test]
    fn a_failed_landing_ignores_the_throwers_single_die_re_roll() {
        let mut c = game(&[2, 3, 4]);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::ThinkingMansTroll);
        c.pos.players[THROWER as usize].set_skills(skills);
        assert!(c.pos.players[THROWER as usize].has_prop(prop::CAN_REROLL_SINGLE_DIE_ONCE_PER_PERIOD));
        let mut e = step(0);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!(e.p[STATE] & AWAITING, 0);
        assert_eq!(published(&fx)[1].0, ParamKey::SteadyFootingContext);
    }

    /// The fumble of a thrower whose team-mates land safely; the players whose skills shape
    /// the dialog are not held.
    #[test]
    fn safe_fumbles_and_the_unported_dialogs() {
        let with = |slot: Slot, skill: SkillId, result: i32, rerolls: i8| {
            let mut c = game(&[2, 3, 4]);
            c.pos.turn[0].rerolls = rerolls;
            let mut skills = SkillSet::EMPTY;
            skills.insert(skill);
            c.pos.players[slot as usize].set_skills(skills);
            c.pos.players[MATE as usize].stats[stat::AG] = 3;
            c.pos.players[MATE as usize].stats[stat::AV] = 8;
            let mut fx = Box::new(Fx::new());
            start(&mut c, &mut step(result), &mut fx)
        };
        assert!(game(&[]).pos.players[THROWER as usize].stats[stat::AG] == 0);
        crate::entry::assert_refused_at_entry(Flow::Unported, || with(MATE, SkillId::ConsummateProfessional, 0, 0));
        // A thrown player who did not swoop: his Swoop is not REGULAR, so it shapes nothing.
        assert_eq!(with(MATE, SkillId::Swoop, 0, 0), Flow::Next);
        // util_server_re_roll.rs `re_roll_properties`: Pro is listed for the acting player only
        // (`is_pro_re_roll_available`), and Pro's one re-roll source is no RIGHT_STUFF: a thrown
        // player's Pro adds nothing, the team re-roll is offered as without it.
        assert_eq!(with(MATE, SkillId::Pro, 0, 0), Flow::Next);
        assert_eq!(with(MATE, SkillId::Pro, 0, 1), Flow::Continue);
        assert_eq!(with(MATE, SkillId::Loner, 0, 0), Flow::Next);
    }

    /// (m37 ledger) Reliable (Deeproot; `fumbledPlayerLandsSafely`): after a FUMBLE by a thrower
    /// with the skill, the landing succeeds whatever the die (still rolled first,
    /// `isSkillRollSuccessful` then overridden); an inaccurate throw lands on the die as
    /// without it, and a thrown player's own Reliable does nothing.
    // Java: ffb-common/src/main/java/com/fumbbl/ffb/skill/mixed/special/Reliable.java
    // Java: ffb-server/src/main/java/com/fumbbl/ffb/server/step/bb2025/ttm/StepRightStuff.java
    #[test]
    fn reliable_lands_a_fumbled_team_mate_safely() {
        // PASS_RESULT values (the `PassOutcome` discriminant): 1 inaccurate, 2 fumble.
        const INACCURATE: i32 = 1;
        const FUMBLE: i32 = 2;
        let throw = |slot: Option<Slot>, result: i32| {
            let mut c = game(&[2, 3, 4]);
            if let Some(slot) = slot {
                let mut skills = SkillSet::EMPTY;
                skills.insert(SkillId::Reliable);
                c.pos.players[slot as usize].set_skills(skills);
                assert!(c.pos.players[slot as usize].has_prop(prop::FUMBLED_PLAYER_LANDS_SAFELY));
            }
            let mut fx = Box::new(Fx::new());
            let flow = start(&mut c, &mut step(result), &mut fx);
            (flow, c.dice.1, published(&fx))
        };
        // A 2 against 4: landed by Reliable, the die rolled.
        let (flow, rolls, p) = throw(Some(THROWER), FUMBLE);
        assert_eq!((flow, rolls), (Flow::Goto(Label::END_THROW_TEAM_MATE), 1));
        assert_eq!(p, vec![(ParamKey::ThrownPlayerState, OLD), (ParamKey::ThrownPlayerCoordinate, NONE_AT)]);
        // Without it, an inaccurate throw, or the skill on the thrown player: the landing fails
        // (the die, then the armour dice).
        for (slot, result) in [(None, FUMBLE), (Some(THROWER), INACCURATE), (Some(MATE), FUMBLE)] {
            let (flow, rolls, _) = throw(slot, result);
            assert_eq!((flow, rolls), (Flow::Next, 3), "{slot:?} {result}");
        }
    }

    /// step_right_stuff.rs `handle_command` (1121): a command that is no re-roll answer falls
    /// through to `execute_step` with the source the offer set, the team re-roll, which is used.
    #[test]
    fn another_command_at_the_offer_uses_the_team_re_roll() {
        let mut c = game(&[2, 5]);
        c.pos.turn[0].rerolls = 1;
        let mut e = step(0);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        let other = Action::new(act::END_TURN, 0, 0);
        assert_eq!(command(&mut c, &mut e, &other, &mut fx), Flow::Goto(Label::END_THROW_TEAM_MATE));
        assert_eq!((c.pos.turn[0].rerolls, c.dice.1), (0, 2));
        // A skill use of a skill that does not scatter the thrown player: the same.
        let mut c = game(&[2, 5]);
        c.pos.turn[0].rerolls = 1;
        let mut e = step(0);
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        let block = Action::new(act::USE_SKILL, 1, SkillId::Block as i16);
        assert_eq!(command(&mut c, &mut e, &block, &mut fx), Flow::Goto(Label::END_THROW_TEAM_MATE));
        assert_eq!((c.pos.turn[0].rerolls, c.dice.1), (0, 2));
        // CLIENT_USE_SKILL with Swoop (`ttmScattersInSingleDirection`): Swoop is the source, the
        // team re-roll stays.
        let mut c = game(&[2, 5]);
        c.pos.turn[0].rerolls = 1;
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::Swoop);
        c.pos.players[MATE as usize].set_skills(skills);
        let mut e = step(0);
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        let swoop = Action::new(act::USE_SKILL, 1, SkillId::Swoop as i16);
        assert_eq!(command(&mut c, &mut e, &swoop, &mut fx), Flow::Goto(Label::END_THROW_TEAM_MATE));
        assert_eq!((c.pos.turn[0].rerolls, c.dice.1), (1, 2));
        assert!(c.pos.used[MATE as usize].has(SkillId::Swoop));
        assert_eq!(reroll::source_of(e.p[STATE], RR_SHIFT), SWOOP);
    }

    /// util_server_re_roll.rs `ask_for_re_roll_modifier_choice_for` for the thrown player (not
    /// acting): his unused single-die skill (Halfling Luck) raises the dialog without a team
    /// re-roll, and a bare accept uses it (`offered_re_roll_skill`); with a team re-roll listed a
    /// bare accept is the team re-roll.
    #[test]
    fn the_thrown_players_single_die_skill_raises_the_dialog() {
        let lucky = |dice: &'static [i32], rerolls: i8| {
            let mut c = game(dice);
            c.pos.turn[0].rerolls = rerolls;
            let mut skills = SkillSet::EMPTY;
            skills.insert(SkillId::HalflingLuck);
            c.pos.players[MATE as usize].set_skills(skills);
            c
        };
        let accept = Action::new(act::USE_RE_ROLL, 0, 0);
        let mut c = lucky(&[2, 5], 0);
        let mut e = step(0);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert_eq!(command(&mut c, &mut e, &accept, &mut fx), Flow::Goto(Label::END_THROW_TEAM_MATE));
        assert!(c.pos.used[MATE as usize].has(SkillId::HalflingLuck));
        assert_eq!(c.dice.1, 2);

        let mut c = lucky(&[2, 5], 1);
        let mut e = step(0);
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert_eq!(command(&mut c, &mut e, &accept, &mut fx), Flow::Goto(Label::END_THROW_TEAM_MATE));
        assert!(!c.pos.used[MATE as usize].has(SkillId::HalflingLuck));
        assert_eq!(c.pos.turn[0].rerolls, 0);

        // Declined: the failed landing.
        let mut c = lucky(&[2, 3, 4], 0);
        let mut e = step(0);
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::DECLINE_RE_ROLL, 0, 0), &mut fx), Flow::Next);
        assert_eq!(published(&fx)[1].0, ParamKey::SteadyFootingContext);
        // Used already: no dialog without a team re-roll.
        let mut c = lucky(&[2, 3, 4], 0);
        c.pos.used[MATE as usize].insert(SkillId::HalflingLuck);
        assert_eq!(start(&mut c, &mut step(0), &mut fx), Flow::Next);
    }

    /// engine: step_right_stuff.rs::set_using_swoop and `offer_rescue` (a lone Swoop re-roll is
    /// used at once): a swooping player's failed landing re-rolls with Swoop, once, without a
    /// prompt; Swoop is marked used; the second failure is the failed landing. A Swoop that was
    /// used already fails at once.
    #[test]
    fn a_swooping_player_re_rolls_with_swoop() {
        for spent in [false, true] {
            let mut c = game(&[2, 2, 3, 4]);
            c.pos.turn[0].rerolls = 1;
            let mut skills = SkillSet::EMPTY;
            skills.insert(SkillId::Swoop);
            c.pos.players[MATE as usize].set_skills(skills);
            if spent {
                c.pos.used[MATE as usize].insert(SkillId::Swoop);
            }
            let mut e = step(0);
            assert_eq!(give(&mut e, ParamKey::UsingSwoop, 1), Recv::Pass);
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
            let p = published(&fx);
            assert_eq!((p[0], p[1]), ((ParamKey::ThrownPlayerState, OLD), (ParamKey::ThrownPlayerState, OLD)));
            assert_eq!(p[2].0, ParamKey::SteadyFootingContext);
            assert!(c.pos.used[MATE as usize].has(SkillId::Swoop));
            assert_eq!(e.p[STATE] & (USED | AWAITING), if spent { 0 } else { USED });
            assert_eq!(reroll::source_of(e.p[STATE], RR_SHIFT), SWOOP);
            assert_eq!((c.pos.turn[0].rerolls, c.dice.1), (1, if spent { 3 } else { 4 }));
        }
    }
}
