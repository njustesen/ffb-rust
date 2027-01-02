//! `StepHandleDropPlayerContext`:
//! `ffb-engine/src/step/bb2025/shared/step_handle_drop_player_context.rs`.
//!
//! Ported: the step without a drop-player context, which goes on and changes nothing; and
//! with one the fast core made (`injury::DropCtx`): the player is dropped unless he already
//! was or the armour break the context requires did not happen (`injury::drop_player`),
//! END_TURN (when the context ends the turn) and INJURY_RESULT are published, the move squares
//! are redone, and the step goes to the context's label (the one its result's kind and mode
//! name, `injury::kind::context_label`: DEFENDER_DROPPED for a stab and a vomit on the
//! defender, ATTACKER_DROPPED for a vomit on the vomiter), else on.
//!
//! A Ball and Chain player is not placed prone: `drop_player` publishes his own injury
//! (`injury::handle_ball_and_chain`) ahead of everything else.
//!
//! The modified injury context (`InjuryContext::modified_injury_context`, the alternate result
//! of the attacker's injury modification, which `injury::handle_block_modified` makes and
//! `StepDropFallingPlayers` leaves in `Scalars::modified`): a context whose alternate is held
//! there (the index of its mode, the same defender and kind) takes it, and the step asks the
//! modification's attacker (INJURY_DIALOG_TO_ATTACKER: `injuryContext.attackerId`) whether to
//! use the skill (`unused_modification` of that player for the block, or for the stab of a
//! Toxin Connoisseur alternate that `StepStab` leaves there, the skill the engine's
//! modification names) and waits (`Flow::Continue`; the engine reports the original result and
//! shows the SkillUse dialog). The answer (`handle_command`): a `UseSkill` that uses it marks
//! the skill used for that player and plays the alternate result (`successful_skill_use`:
//! `swap_to_alternate_context`, `end_turn = modifiedInjuryEndsTurn`, false for the block's
//! contexts); one that declines plays the original (whose INJURY_RESULT still carries the
//! alternate in the engine, which only its reports read). The step then goes on as above.
//!
//! A foul's alternate (Lone Fouler, Savage Mauling; `steps::foul`, 12-26) comes with both
//! results' doubles, which the step keeps above the alternate in `ALT_HIGH` while it asks
//! ([`DOUBLES_SHIFT`]) and publishes for StepReferee (`ParamKey::FoulDoubles`) with its answer.
//!
//! Old Pro's alternate of a chainsaw and its kickback (`injury::handle_chainsaw_modified`,
//! 12-26), and the use of Old Pro (`requiresConditionalReRollSkill`): the step goes back on the
//! stack under a PRO sequence (`steps::pro`, PLAYER_ID the asked player) and runs again after
//! it: SUCCESSFUL_PRO true (held in [`PH_PRO_OK`]) marks Old Pro used and plays the alternate,
//! with `modifiedInjuryEndsTurn` ([`modified_injury_ends_turn`]); else the original. A foul's
//! doubles wait in `ALT_HIGH` and go out with the result played.
//!
//! Unported: a context of another kind (`Recv::Unknown`: a label of its own, a victim state
//! key), a Ball and Chain player whose injury `handle_ball_and_chain` does not hold, a command
//! other than `UseSkill` at the question.
//!
//! The context is taken (consumed) and rests in two words the engine's JSON has no field for
//! from DROP_PLAYER_CONTEXT to `start` in the same run; while the step asks, it stays there
//! with the alternate, the asked player and the skill (the engine's `dropPlayerContext`,
//! `playerId`, `skill`; `PH_ASKED`). SUCCESSFUL_PRO is consumed as in the engine; the value it
//! carries is not used here.

use crate::board::{Slot, NO_SLOT};
use crate::dice::Dice;
use crate::enums::{ParamKey, SkillId};
use crate::injury::kind::{self, context_label};
use crate::injury::{drop_player, itype, modified_index, unused_modification, DropCtx, Injury};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::moves::update_move_squares;
use crate::report::Rep;
use crate::rules::{act, Action, Ctx};
use crate::stack::Entry;
use crate::state::ap;
use crate::steps::{Field, FieldKind};

/// The step asks whether to use the modification (the engine's `dropPlayerContext` with a
/// modified injury context, reported).
pub const PH_ASKED: u8 = 1;
/// SUCCESSFUL_PRO true came while the step was under the PRO sequence of a used Old Pro.
pub const PH_PRO_OK: u8 = 2;

/// `DropPlayerContext::modified_injury_ends_turn`, which the context's step sets with the
/// alternate `alt`: for the block's kickback `causes_turn_over_chainsaw` of the alternate
/// (`block_chainsaw::kickback_ends_turn`, read back from the context: the option "kickback"
/// ends it always, else a broken alternate armour ends it when the original's broken armour
/// did); true for the foul's kickback (`StepFoulChainsaw`, m37 round 6); false for every other
/// context.
pub fn modified_injury_ends_turn(c: &DropCtx, alt: &Injury) -> bool {
    match c.injury.kind {
        kind::CHAINSAW_KICKBACK => c.end_turn_without_knockdown || (alt.armor_broken && c.injury.armor_broken && c.end_turn),
        kind::CHAINSAW_FOUL_KICKBACK => true,
        _ => false,
    }
}

pub const FIELDS: &[Field] = &[
    Field::new("dropPlayerContext", CONTEXT_LOW, FieldKind::DropPlayerContext, 0).written(PH_ASKED),
    Field::new("playerId", PLAYER, FieldKind::Player, 0).plus_one(),
    Field::new("skill", SKILL, FieldKind::Skill, 0).plus_one(),
];
/// `AbstractStepWithReRoll`'s keys.
pub const UNSET: &[&str] = &["reRolledAction", "reRollSource", "playerIdSingleUseReRoll"];

/// The context taken (`DropCtx::pack`, 31 bits): the low 16 bits and the rest. Both 0 at
/// every decision the fast core plays but the question (see `crate::injury`).
pub const CONTEXT_LOW: usize = 0;
pub const CONTEXT_HIGH: usize = 1;
/// While the step asks: the alternate result (`Injury::pack`, 27 bits), its low 16 bits and
/// the rest; the asked player (slot + 1) and the skill (`SkillId` + 1).
pub const ALT_LOW: usize = 2;
pub const ALT_HIGH: usize = 3;
pub const PLAYER: usize = 4;
pub const SKILL: usize = 5;

/// The bits of `Injury::pack`.
pub const ALT_MASK: i32 = (1 << 27) - 1;
/// The doubles of a foul's question in `ALT_HIGH` (above the result's eleven bits): the
/// alternate's (`injury::FOUL_ARMOUR_DOUBLE`, `injury::FOUL_INJURY_DOUBLE`) and, two bits higher, the
/// original's. The referee reads those of the result played (`ParamKey::FoulDoubles`).
pub const DOUBLES_SHIFT: i16 = 11;

fn context(e: &Entry) -> Option<DropCtx> {
    DropCtx::unpack(e.p[CONTEXT_LOW] as u16 as i32 | (e.p[CONTEXT_HIGH] as i32) << 16)
}

fn alternate(e: &Entry) -> Option<Injury> {
    Injury::unpack(e.p[ALT_LOW] as u16 as i32 | ((e.p[ALT_HIGH] as i32) << 16 & ALT_MASK))
}

/// The kinds of a foul's result.
const fn is_foul(k: u8) -> bool {
    k == kind::FOUL || k == kind::FOUL_CHAINSAW || k == kind::FOUL_FOR_SPP
}

/// The `ALT_HIGH` word of a foul's question with these doubles (the loader's).
pub const fn foul_doubles_word(alt_high: i16, alt_doubles: i32, doubles: i32) -> i16 {
    alt_high | (((alt_doubles & 3) | (doubles & 3) << 2) as i16) << DOUBLES_SHIFT
}

/// `start` (`execute_step`): no context, the next step. With one whose alternate result is
/// held (`Scalars::modified`): the question. Else (it never has a label or a victim state
/// key): the player is dropped, END_TURN and INJURY_RESULT go out.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let Some(mut c) = context(e) else { return Flow::Next };
    if e.phase & PH_ASKED != 0 {
        // Run again after the PRO sequence of a used Old Pro (the question was asked and
        // reported): SUCCESSFUL_PRO true marks the skill used and plays the alternate result;
        // false, or none published (a failed first Pro roll with no re-roll offered), the
        // original. (`start` finds the question asked only then: the answer comes to
        // `command`.)
        let Some(alt) = alternate(e) else { return Flow::Unported };
        if is_foul(c.injury.kind) {
            // The doubles of the result played, for StepReferee (kept in `ALT_HIGH` across the
            // PRO sequence).
            let doubles = (e.p[ALT_HIGH] >> DOUBLES_SHIFT) as i32 & 15;
            fx.publish(ParamKey::FoulDoubles, if e.phase & PH_PRO_OK != 0 { doubles & 3 } else { doubles >> 2 });
        }
        if D::RECORDS {
            // `swap_to_alternate_context`, or (Pro failed) the modified context dropped.
            let used = e.phase & PH_PRO_OK != 0;
            // `successful_skill_use`: the modified context's ReportOldPro first (the recorder
            // fills it from its carry; none when Old Pro did not make the alternate).
            if used {
                let (defender, mode) = (c.injury.defender, c.injury.mode);
                ctx.dice.report(Rep::OldPro { defender, mode, player: NO_SLOT, old: 0, new: 0, self_inflicted: false });
            }
            ctx.dice.report(Rep::InjuryAlternate { defender: c.injury.defender, mode: c.injury.mode, used });
        }
        if e.phase & PH_PRO_OK != 0 {
            if e.p[PLAYER] <= 0 || e.p[SKILL] <= 0 {
                return Flow::Unported;
            }
            let asked = (e.p[PLAYER] - 1) as Slot;
            if asked as usize >= ctx.pos.used.len() {
                return Flow::Unported;
            }
            ctx.pos.used[asked as usize].insert(SkillId::from_u8((e.p[SKILL] - 1) as u8));
            c.end_turn = modified_injury_ends_turn(&c, &alt);
            c.injury = alt;
        }
        e.p[ALT_LOW] = 0;
        e.p[ALT_HIGH] = 0;
        e.p[PLAYER] = 0;
        e.p[SKILL] = 0;
        e.phase &= !(PH_ASKED | PH_PRO_OK);
        return play(ctx, e, fx, c);
    }
    if let Some(i) = modified_index(c.injury.mode) {
        let word = ctx.pos.g.modified[i];
        if word != 0 {
            let Some(alt) = Injury::unpack(word & ALT_MASK) else { return Flow::Unported };
            if alt.defender == c.injury.defender && alt.kind == c.injury.kind {
                ctx.pos.g.modified[i] = 0;
                // INJURY_DIALOG_TO_ATTACKER: the attacker; without one (the foul's kickback, m37
                // round 6) the acting player.
                let asked: Slot = if alt.attacker != NO_SLOT { alt.attacker } else { ctx.pos.acting.slot };
                if asked == NO_SLOT {
                    return Flow::Unported;
                }
                // The injury type of the context's kind: a stab's (Toxin Connoisseur), a foul's
                // (Lone Fouler, Savage Mauling; the "for SPP" kind is the type with or without
                // the chainsaw), else the block's.
                let t = match alt.kind {
                    kind::STAB => itype::STAB,
                    kind::STAB_FOR_SPP => itype::STAB_FOR_SPP,
                    kind::BLOCK => itype::BLOCK,
                    kind::FOUL => itype::FOUL,
                    kind::FOUL_CHAINSAW => itype::FOUL_WITH_CHAINSAW,
                    kind::FOUL_FOR_SPP => itype::FOUL_FOR_SPP | itype::FOUL_FOR_SPP_WITH_CHAINSAW,
                    // Old Pro's on a chainsaw and its kickback (`handle_chainsaw_modified`).
                    kind::CHAINSAW | kind::CHAINSAW_KICKBACK | kind::CHAINSAW_FOUL_KICKBACK => itype::CHAINSAW,
                    _ => return Flow::Unported,
                };
                // (`unused_modification` is always `Some` since m37; no skill: not this branch.)
                let Some(skill) = unused_modification(&ctx.pos, asked, t).flatten() else { return Flow::Unported };
                let w = alt.pack();
                e.p[ALT_LOW] = w as u16 as i16;
                // A foul's doubles (`foul::pack_foul_alternate`) above the result.
                let doubles = if is_foul(alt.kind) { (word >> 27 & 15) as i16 } else { 0 };
                e.p[ALT_HIGH] = (w >> 16) as i16 | doubles << DOUBLES_SHIFT;
                e.p[PLAYER] = asked as i16 + 1;
                e.p[SKILL] = skill as i16 + 1;
                e.phase |= PH_ASKED;
                // The original result reported before the question (`InjuryResult::report`).
                if D::RECORDS {
                    ctx.dice.report(Rep::Injury { injury: c.injury, pre_regen: true, reset: false, skip: 0 });
                    crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::SKILL_USE, true);
                }
                return Flow::Continue;
            }
        }
    }
    play(ctx, e, fx, c)
}

/// `handle_command` at the question: `UseSkill` (the skill is the one the step holds, as the
/// engine's `skill`), used or declined; then `execute_step`, which plays the context.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    if a.kind != act::USE_SKILL || e.phase & PH_ASKED == 0 {
        return Flow::Unported;
    }
    let (Some(mut c), Some(alt)) = (context(e), alternate(e)) else { return Flow::Unported };
    if e.p[PLAYER] <= 0 || e.p[SKILL] <= 0 {
        return Flow::Unported;
    }
    let asked = (e.p[PLAYER] - 1) as Slot;
    let skill = SkillId::from_u8((e.p[SKILL] - 1) as u8);
    let doubles = (e.p[ALT_HIGH] >> DOUBLES_SHIFT) as i32 & 15;
    // `ReportSkillUse(asked, skill, useSkill, the modified context's skill use)`, before Old
    // Pro's PRO sequence.
    if D::RECORDS {
        ctx.dice.report(Rep::SkillUse { slot: asked, skill, used: a.a != 0, use_: modification_skill_use(skill, &c.injury), null_skill: false });
    }
    if a.a != 0 && skill == SkillId::OldPro {
        // `requiresConditionalReRollSkill`: this step goes back on the stack under a PRO
        // sequence (StepPro with PLAYER_ID) and runs again after it (`start`; a foul's doubles
        // wait in `ALT_HIGH`).
        fx.push_self();
        let pushed = fx.push(&[Entry::new(crate::enums::StepId::Pro)]);
        if let Some(p) = pushed.first_mut() {
            crate::steps::pro::set_player(p, asked);
        }
        return Flow::Next;
    }
    if is_foul(c.injury.kind) {
        // The doubles of the result played, for StepReferee.
        fx.publish(ParamKey::FoulDoubles, if a.a != 0 { doubles & 3 } else { doubles >> 2 });
    }
    if a.a != 0 {
        if asked as usize >= ctx.pos.used.len() {
            return Flow::Unported;
        }
        if D::RECORDS {
            ctx.dice.report(Rep::InjuryAlternate { defender: c.injury.defender, mode: c.injury.mode, used: true });
        }
        ctx.pos.used[asked as usize].insert(skill);
        c.end_turn = modified_injury_ends_turn(&c, &alt);
        c.injury = alt;
    }
    e.p[ALT_LOW] = 0;
    e.p[ALT_HIGH] = 0;
    e.p[PLAYER] = 0;
    e.p[SKILL] = 0;
    e.phase &= !PH_ASKED;
    play(ctx, e, fx, c)
}

/// The `SkillUse` ([`crate::report::su`]) of the modified injury context of the modification
/// skill `skill` on the original result `original`: the modification's `skill_use()`, except
/// that `AvOrInjModification` (Ram, the Scourges, bb2025 Slayer) switches to
/// ADD_INJURY_MODIFIER on its injury path, which runs only on a broken original armour (its
/// armour path only on a held one, `injury::block_with_modification`).
fn modification_skill_use(skill: SkillId, original: &Injury) -> u8 {
    use crate::report::su;
    match skill {
        SkillId::OldPro => su::RE_ROLL_SINGLE_ARMOUR_DIE,
        SkillId::CrushingBlow => su::ADD_ARMOUR_MODIFIER,
        SkillId::SavageMauling => su::RE_ROLL_INJURY,
        SkillId::Ram | SkillId::DwarfenScourge | SkillId::DwarvenScourge | SkillId::Slayer => {
            if original.armor_broken {
                su::ADD_INJURY_MODIFIER
            } else {
                su::ADD_ARMOUR_MODIFIER
            }
        }
        SkillId::BrutalBlock | SkillId::ToxinConnoisseur => su::ADD_INJURY_MODIFIER,
        SkillId::GhostlyFlames => su::INCREASE_CHAINSAW_DAMAGE,
        SkillId::MasterAssassin | SkillId::KrumpAndSmash | SkillId::LoneFouler | SkillId::DwarfenGrit => su::RE_ROLL_ARMOUR,
        _ => su::WOULD_NOT_HELP,
    }
}

/// The rest of `execute_step` with the context `c`: the drop, END_TURN, INJURY_RESULT, the label.
fn play<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx, c: DropCtx) -> Flow {
    e.p[CONTEXT_LOW] = 0;
    e.p[CONTEXT_HIGH] = 0;
    if !c.already_dropped && (!c.requires_armour_break || c.injury.armor_broken) {
        if drop_player(ctx, fx, c.injury.defender, c.eligible_for_safe_pair_of_hands, c.injury.mode).is_err() {
            return Flow::Unported;
        }
        if c.end_turn {
            fx.publish(ParamKey::EndTurn, 1);
        }
        // The victim state keys of a lash out at the thrown player whose action does not go on
        // (`AnimalSavageryBehaviour::lash_out`, the option off: THROWN_PLAYER_STATE, then
        // OLD_DEFENDER_STATE), each with the state of the game's defender.
        if c.savagery_thrown_keys() {
            let defender = ctx.pos.g.defender;
            if let Some(state) = ctx.pos.board.state(defender) {
                fx.publish(ParamKey::ThrownPlayerState, state.0 as i32);
                fx.publish(ParamKey::OldDefenderState, state.0 as i32);
            }
        }
    } else if !c.already_dropped && c.end_turn_without_knockdown && c.end_turn {
        fx.publish(ParamKey::EndTurn, 1);
    }
    // The Treacherous stab's result is the engine's plain stab from here on (its kind only says
    // that its context has no label).
    // So is the Furious Outburst stab's (its kind only says that its context goes to NEXT).
    let result = if c.injury.kind == crate::injury::kind::TREACHEROUS || c.injury.kind == crate::injury::kind::FO_STAB {
        Injury { kind: crate::injury::kind::STAB, ..c.injury }
    } else {
        c.injury
    };
    fx.publish(ParamKey::InjuryResult, result.pack());
    let pos = &mut ctx.pos;
    let jumping = pos.acting.flag(ap::JUMPING);
    // (m37) `update_move_squares` refuses nothing.
    let _ = update_move_squares(pos, jumping);
    // The context's label (the one its kind names).
    match context_label(c.injury.kind, c.injury.mode) {
        Some(label) => Flow::Goto(label),
        None => Flow::Next,
    }
}

/// `set_parameter` with `consumes_parameter`: both keys are consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::DropPlayerContext => {
            // Only a context the fast core made is held.
            if DropCtx::unpack(p.v).is_none() {
                return Recv::Unknown;
            }
            e.p[CONTEXT_LOW] = p.v as u16 as i16;
            e.p[CONTEXT_HIGH] = (p.v >> 16) as i16;
            Recv::Consumed
        }
        // The verdict of the PRO sequence of a used Old Pro (the engine's `pendingPro`), read
        // when the step runs again; published by StepPro just above it, in the same run.
        ParamKey::SuccessfulPro => {
            if p.v != 0 {
                e.phase |= PH_PRO_OK;
            } else {
                e.phase &= !PH_PRO_OK;
            }
            Recv::Consumed
        }
        _ => Recv::Pass,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::StepId;
    use crate::geom::{Coord, Path};
    use crate::injury::Injury;
    use crate::pstate::{PState, BIT_ACTIVE, MOVING, PRONE, STUNNED};
    use crate::state::Position;

    /// `start_without_context_returns_next`.
    #[test]
    fn without_a_context_the_step_goes_on() {
        let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(0), path: Path::EMPTY };
        let mut e = Entry::new(StepId::HandleDropPlayerContext);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!(e, Entry::new(StepId::HandleDropPlayerContext));
        assert!(fx.pushed().is_empty());
        assert_eq!(c.dice.calls, 0);
    }

    fn fallen(base: u32, armor_broken: bool) -> DropCtx {
        DropCtx {
            injury: Injury { defender: 3, base, armor_broken, ..Injury::FALL },
            end_turn: true,
            eligible_for_safe_pair_of_hands: true,
            requires_armour_break: false,
            already_dropped: false,
            end_turn_without_knockdown: false,
        }
    }

    fn on_the_pitch() -> Ctx<SeededDice> {
        let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(0), path: Path::EMPTY };
        c.pos.g.home_playing = true;
        c.pos.acting.slot = 3;
        c.pos.board.set_coord(3, Coord::new(5, 5));
        c.pos.board.set_state(3, PState(MOVING | BIT_ACTIVE));
        c
    }

    fn handle(c: &mut Ctx<SeededDice>, d: DropCtx) -> (Flow, Box<Fx>) {
        let mut e = Entry::new(StepId::HandleDropPlayerContext);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::DropPlayerContext, v: d.pack() }), Recv::Consumed);
        assert_eq!(context(&e), Some(d));
        let mut fx = Box::new(Fx::new());
        let flow = start(c, &mut e, &mut fx);
        assert_eq!(e, Entry::new(StepId::HandleDropPlayerContext));
        (flow, fx)
    }

    /// `drops_player_when_should_drop`, `end_turn_published_when_ctx_end_turn_true`,
    /// `injury_result_always_published`.
    #[test]
    fn the_player_is_dropped_and_the_turn_ends() {
        let mut c = on_the_pitch();
        let d = fallen(STUNNED, true);
        let (flow, fx) = handle(&mut c, d);
        assert_eq!(flow, Flow::Next);
        assert_eq!(c.pos.board.state(3), Some(PState(PRONE)));
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::EndTurn, v: 1 }));
        assert_eq!(fx.published(1), Some(Param { key: ParamKey::InjuryResult, v: d.injury.pack() }));
        assert!(fx.published(2).is_none());
        assert_eq!(c.dice.calls, 0);
    }

    /// The ball carrier: the drop's own parameters come first.
    #[test]
    fn a_carrier_drops_the_ball_first() {
        let mut c = on_the_pitch();
        c.pos.g.ball = Coord::new(5, 5);
        c.pos.g.ball_in_play = true;
        let (_, fx) = handle(&mut c, fallen(PRONE, false));
        let keys = [
            ParamKey::DroppedBallCarrier,
            ParamKey::CatchScatterThrowInMode,
            ParamKey::EndTurn,
            ParamKey::EndTurn,
            ParamKey::InjuryResult,
        ];
        for (i, key) in keys.into_iter().enumerate() {
            assert_eq!(fx.published(i).map(|p| p.key), Some(key));
        }
        assert!(c.pos.g.ball_moving);
    }

    /// `does_not_drop_when_requires_armour_break_and_armor_not_broken`,
    /// `already_dropped_skips_drop`, `end_turn_without_knockdown_publishes_when_not_dropping`.
    #[test]
    fn no_drop_without_the_armour_break_it_requires() {
        let mut c = on_the_pitch();
        let mut d = fallen(PRONE, false);
        d.requires_armour_break = true;
        let (flow, fx) = handle(&mut c, d);
        assert_eq!(flow, Flow::Next);
        assert_eq!(c.pos.board.state(3), Some(PState(MOVING | BIT_ACTIVE)));
        assert_eq!(fx.published(0).map(|p| p.key), Some(ParamKey::InjuryResult));
        d.end_turn_without_knockdown = true;
        let (_, fx) = handle(&mut c, d);
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::EndTurn, v: 1 }));
        assert_eq!(fx.published(1).map(|p| p.key), Some(ParamKey::InjuryResult));
        d.already_dropped = true;
        let (_, fx) = handle(&mut c, d);
        assert_eq!(fx.published(0).map(|p| p.key), Some(ParamKey::InjuryResult));
        assert_eq!(c.pos.board.state(3), Some(PState(MOVING | BIT_ACTIVE)));
    }

    /// m37 round 10, `victim_state_key_published` with the additional keys: a lash out at the
    /// thrown player (the option off) publishes THROWN_PLAYER_STATE and OLD_DEFENDER_STATE, each
    /// the game's defender's state after the drop, before INJURY_RESULT.
    #[test]
    fn a_savagery_lash_out_at_the_thrown_player_publishes_the_victim_states() {
        use crate::enums::ApothecaryMode;
        use crate::injury::kind;
        let mut c = on_the_pitch();
        c.pos.g.defender = 3;
        let mut d = fallen(PRONE, false);
        d.injury = Injury { mode: ApothecaryMode::AnimalSavagery, attacker: 5, kind: kind::BLOCK, ..d.injury };
        d.end_turn = false;
        d.end_turn_without_knockdown = true;
        assert!(d.savagery_thrown_keys());
        let (flow, fx) = handle(&mut c, d);
        assert_eq!(flow, Flow::Next);
        let prone = PState(PRONE).0 as i32;
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::ThrownPlayerState, v: prone }));
        assert_eq!(fx.published(1), Some(Param { key: ParamKey::OldDefenderState, v: prone }));
        assert_eq!(fx.published(2).map(|p| p.key), Some(ParamKey::InjuryResult));
    }

    /// The Furious Outburst stab's context (12-26): the result goes out as the plain stab, the
    /// step goes to NEXT (the label the engine's context carries).
    #[test]
    fn the_furious_outburst_stab_goes_to_next_as_a_stab() {
        use crate::enums::{ApothecaryMode, Label};
        use crate::injury::kind;
        let mut c = on_the_pitch();
        let mut d = fallen(STUNNED, true);
        d.injury = Injury { mode: ApothecaryMode::Defender, attacker: 40, kind: kind::FO_STAB, ..d.injury };
        d.end_turn = false;
        d.requires_armour_break = true;
        let (flow, fx) = handle(&mut c, d);
        assert_eq!(flow, Flow::Goto(Label::NEXT));
        assert_eq!(c.pos.board.state(3), Some(PState(PRONE)));
        let stab = Injury { kind: kind::STAB, ..d.injury };
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::InjuryResult, v: stab.pack() }));
    }

    /// A context whose alternate result is held, the attacker (slot 40) with Ram.
    fn modified(c: &mut Ctx<SeededDice>) -> (DropCtx, Injury) {
        use crate::enums::{ApothecaryMode, SkillId};
        use crate::state::SkillSet;
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::Ram);
        c.pos.players[40].set_skills(skills);
        let mut d = fallen(PRONE, false);
        d.injury.attacker = 40;
        d.injury.mode = ApothecaryMode::Defender;
        d.injury.kind = crate::injury::kind::BLOCK;
        d.end_turn = true;
        let alt = Injury { base: STUNNED, armor_broken: true, ..d.injury };
        c.pos.g.modified[0] = alt.pack();
        (d, alt)
    }

    /// `modified_injury_context_offers_skill_use_then_pushes_pro_and_swaps` (the skill-use
    /// question; here with a skill that does not need Pro: `successful_skill_use` marks it used
    /// and plays the alternate, with `end_turn = modifiedInjuryEndsTurn`) and
    /// `an_attacker_side_modification_asks_the_attacker_from_the_switch_on` (the asked player is
    /// the result's attacker).
    #[test]
    fn a_modified_injury_context_asks_and_the_used_skill_plays_the_alternate() {
        use crate::enums::SkillId;
        use crate::rules::{act, Action};
        let mut c = on_the_pitch();
        let (d, alt) = modified(&mut c);
        let mut e = Entry::new(StepId::HandleDropPlayerContext);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::DropPlayerContext, v: d.pack() }), Recv::Consumed);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert!(fx.published(0).is_none());
        assert_eq!(c.pos.g.modified, [0, 0]);
        assert_eq!((e.phase, e.p[PLAYER], e.p[SKILL]), (PH_ASKED, 41, SkillId::Ram as i16 + 1));
        assert_eq!((context(&e), alternate(&e)), (Some(d), Some(alt)));
        let mut fx = Box::new(Fx::new());
        let flow = command(&mut c, &mut e, &Action::new(act::USE_SKILL, 1, SkillId::Block as i16), &mut fx);
        assert_eq!(flow, Flow::Next);
        assert_eq!(e, Entry::new(StepId::HandleDropPlayerContext));
        assert!(c.pos.used[40].has(SkillId::Ram));
        // The alternate result, and no END_TURN (`modifiedInjuryEndsTurn` false).
        assert_eq!(c.pos.board.state(3), Some(PState(PRONE)));
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::InjuryResult, v: alt.pack() }));
        assert!(fx.published(1).is_none());
        assert_eq!(c.dice.calls, 0);
    }

    /// The declined question (`handle_command` with `use_skill` false, then `execute_step`,
    /// which finds the result reported and plays the original), the use of Old Pro (a PRO
    /// sequence: unported) and another command (unported).
    #[test]
    fn a_declined_modification_plays_the_original_result() {
        use crate::enums::SkillId;
        use crate::rules::{act, Action};
        let mut c = on_the_pitch();
        let (d, _) = modified(&mut c);
        let mut e = Entry::new(StepId::HandleDropPlayerContext);
        set_param(&mut e, &Param { key: ParamKey::DropPlayerContext, v: d.pack() });
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        let asked = e;
        let flow = command(&mut c, &mut e, &Action::new(act::USE_SKILL, 0, SkillId::Block as i16), &mut fx);
        assert_eq!(flow, Flow::Next);
        assert!(!c.pos.used[40].has(SkillId::Ram));
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::EndTurn, v: 1 }));
        assert_eq!(fx.published(1), Some(Param { key: ParamKey::InjuryResult, v: d.injury.pack() }));
        let mut e = asked;
        assert_eq!(command(&mut c, &mut e, &Action::new(act::END_TURN, 0, 0), &mut fx), Flow::Unported);
        // An alternate of another defender is not this context's.
        let mut c = on_the_pitch();
        let (d, alt) = modified(&mut c);
        c.pos.g.modified[0] = Injury { defender: 4, ..alt }.pack();
        let (flow, _) = handle(&mut c, d);
        assert_eq!(flow, Flow::Next);
    }

    #[test]
    fn an_unknown_context_stops_native_play_and_a_pro_answer_is_consumed() {
        let mut e = Entry::new(StepId::HandleDropPlayerContext);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::DropPlayerContext, v: 0 }), Recv::Unknown);
        for v in [1, 0] {
            assert_eq!(set_param(&mut e, &Param { key: ParamKey::SuccessfulPro, v }), Recv::Consumed);
        }
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::EndTurn, v: 1 }), Recv::Pass);
        assert_eq!(e, Entry::new(StepId::HandleDropPlayerContext));
    }

    /// `modified_injury_context_offers_skill_use_then_pushes_pro_and_swaps` with Old Pro on a
    /// chainsaw kickback (12-26): the used skill puts the step back under a PRO sequence
    /// (StepPro with the asked player); run again with SUCCESSFUL_PRO true, Old Pro is marked
    /// used and the alternate played, its `modifiedInjuryEndsTurn` read back from the context
    /// (the option "kickback": the turn ends); without it, the original.
    #[test]
    fn old_pro_runs_the_pro_sequence_first() {
        use crate::enums::{ApothecaryMode, SkillId};
        use crate::injury::kind;
        use crate::rules::{act, Action};
        use crate::state::SkillSet;
        for ok in [true, false] {
            let mut c = on_the_pitch();
            let mut skills = SkillSet::EMPTY;
            skills.insert(SkillId::OldPro);
            skills.insert(SkillId::Pro);
            c.pos.players[3].set_skills(skills);
            let mut d = fallen(STUNNED, true);
            d.injury = Injury { mode: ApothecaryMode::Attacker, attacker: 3, kind: kind::CHAINSAW_KICKBACK, ..d.injury };
            d.end_turn_without_knockdown = true;
            let alt = Injury { base: crate::pstate::UNKNOWN, armor_broken: false, ..d.injury };
            c.pos.g.modified[1] = alt.pack();
            let mut e = Entry::new(StepId::HandleDropPlayerContext);
            set_param(&mut e, &Param { key: ParamKey::DropPlayerContext, v: d.pack() });
            assert_eq!(start(&mut c, &mut e, &mut Box::new(Fx::new())), Flow::Continue);
            assert_eq!((e.p[PLAYER], e.p[SKILL]), (4, SkillId::OldPro as i16 + 1));
            let mut fx = Box::new(Fx::new());
            assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_SKILL, 1, 0), &mut fx), Flow::Next);
            assert!(fx.pushes_self());
            assert_eq!(fx.pushed().len(), 1);
            assert_eq!((fx.pushed()[0].step, fx.pushed()[0].p[crate::steps::pro::PLAYER]), (StepId::Pro, 4));
            assert!(!c.pos.used[3].has(SkillId::OldPro));
            if ok {
                set_param(&mut e, &Param { key: ParamKey::SuccessfulPro, v: 1 });
            }
            let mut fx = Box::new(Fx::new());
            let flow = start(&mut c, &mut e, &mut fx);
            assert_eq!(flow, Flow::Goto(crate::enums::Label::ATTACKER_DROPPED));
            assert_eq!(e, Entry::new(StepId::HandleDropPlayerContext));
            assert_eq!(c.pos.used[3].has(SkillId::OldPro), ok);
            assert_eq!(c.pos.board.state(3), Some(PState(PRONE)));
            assert_eq!(fx.published(0), Some(Param { key: ParamKey::EndTurn, v: 1 }));
            let played = if ok { alt } else { d.injury };
            assert_eq!(fx.published(1), Some(Param { key: ParamKey::InjuryResult, v: played.pack() }));
        }
    }

    /// A foul's Old Pro: the doubles wait across the PRO sequence and go out with the result
    /// played (the alternate's after SUCCESSFUL_PRO true, else the original's).
    #[test]
    fn a_fouls_doubles_wait_for_the_pro_sequence() {
        use crate::enums::{ApothecaryMode, SkillId};
        use crate::injury::{kind, FOUL_ARMOUR_DOUBLE, FOUL_INJURY_DOUBLE};
        for ok in [true, false] {
            let mut c = on_the_pitch();
            let mut d = fallen(STUNNED, true);
            d.injury = Injury { mode: ApothecaryMode::Defender, attacker: 3, kind: kind::FOUL, ..d.injury };
            let alt = Injury { base: crate::pstate::KNOCKED_OUT, ..d.injury };
            let mut e = Entry::new(StepId::HandleDropPlayerContext);
            set_param(&mut e, &Param { key: ParamKey::DropPlayerContext, v: d.pack() });
            let w = alt.pack();
            e.p[ALT_LOW] = w as u16 as i16;
            e.p[ALT_HIGH] = foul_doubles_word((w >> 16) as i16, FOUL_INJURY_DOUBLE, FOUL_ARMOUR_DOUBLE);
            e.p[PLAYER] = 4;
            e.p[SKILL] = SkillId::OldPro as i16 + 1;
            e.phase |= PH_ASKED;
            if ok {
                set_param(&mut e, &Param { key: ParamKey::SuccessfulPro, v: 1 });
            }
            let mut fx = Box::new(Fx::new());
            start(&mut c, &mut e, &mut fx);
            let want = if ok { FOUL_INJURY_DOUBLE } else { FOUL_ARMOUR_DOUBLE };
            assert_eq!(fx.published(0), Some(Param { key: ParamKey::FoulDoubles, v: want }), "{ok}");
        }
    }

    /// Seeded dice, every report record kept (F17.1).
    #[derive(Clone)]
    struct Recorded(SeededDice, Vec<Rep>);
    impl Dice for Recorded {
        const RECORDS: bool = true;
        fn die(&mut self, sides: u32, kind: crate::dice::RollKind) -> i32 {
            self.0.die(sides, kind)
        }
        fn collections_next_int(&mut self, bound: i32) -> i32 {
            self.0.collections_next_int(bound)
        }
        fn main_calls(&self) -> u64 {
            self.0.main_calls()
        }
        fn report(&mut self, r: Rep) {
            self.1.push(r);
        }
    }

    /// (F17.1) `successful_skill_use`: after a successful PRO the modified context's
    /// ReportOldPro (its key; the recorder fills it) comes before the swap; a failed PRO
    /// reports none, the alternate dropped.
    #[test]
    fn a_successful_pro_reports_old_pro_before_the_swap() {
        use crate::enums::{ApothecaryMode, SkillId};
        use crate::injury::kind;
        for ok in [true, false] {
            let pitch = on_the_pitch();
            let mut c = Ctx { pos: pitch.pos, dice: Recorded(SeededDice::new(0), Vec::new()), path: Path::EMPTY };
            let mut d = fallen(STUNNED, true);
            d.injury = Injury { mode: ApothecaryMode::Defender, attacker: 4, kind: kind::FOUL, ..d.injury };
            let alt = Injury { base: crate::pstate::KNOCKED_OUT, ..d.injury };
            let mut e = Entry::new(StepId::HandleDropPlayerContext);
            set_param(&mut e, &Param { key: ParamKey::DropPlayerContext, v: d.pack() });
            let w = alt.pack();
            e.p[ALT_LOW] = w as u16 as i16;
            e.p[ALT_HIGH] = foul_doubles_word((w >> 16) as i16, 0, 0);
            e.p[PLAYER] = 5;
            e.p[SKILL] = SkillId::OldPro as i16 + 1;
            e.phase |= PH_ASKED;
            if ok {
                set_param(&mut e, &Param { key: ParamKey::SuccessfulPro, v: 1 });
            }
            start(&mut c, &mut e, &mut Box::new(Fx::new()));
            let swap = Rep::InjuryAlternate { defender: 3, mode: ApothecaryMode::Defender, used: ok };
            let key = Rep::OldPro { defender: 3, mode: ApothecaryMode::Defender, player: NO_SLOT, old: 0, new: 0, self_inflicted: false };
            if ok {
                assert_eq!(c.dice.1[..2], [key, swap]);
            } else {
                assert_eq!(c.dice.1[0], swap);
                assert!(!c.dice.1.contains(&key));
            }
        }
    }
}
