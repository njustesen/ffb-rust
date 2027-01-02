//! The BB2025 multiple block: the steps of `generator/bb2025/multi_block.rs` and of
//! `StepMultipleBlockFork`'s sequence that the single block does not have.
//!
//! - `StepFoulAppearanceMultiple` and `StepDauntlessMultiple` (`mixed/multiblock`) with the
//!   `AbstractStepModifierMultipleBlock` hook (`skill_behaviour/mixed/
//!   abstract_step_modifier_multiple_block.rs`) and the two skills' rules
//!   (`bb2025/foul_appearance_behaviour.rs`, `mixed/dauntless_behaviour.rs`);
//! - `StepDispatchDumpOff`, `StepDoubleStrength` (`mixed/multiblock`);
//! - `StepMultipleBlockFork`, `StepBlockRollMultiple`, `StepApothecaryMultiple`
//!   (`bb2025/mutliblock`).
//!
//! The block targets (`List<BlockTarget>`, at most two in a multiple block) travel as one
//! parameter value and one payload word, the *pair*: the first target's slot + 1 in bits 0 to 6,
//! the second's in bits 7 to 13 (0: none), and bit 14 ([`STAB`]) when the first target's block
//! kind is STAB. A STAB kind of the second target, a VOMIT or a CHAINSAW kind, or more than two
//! targets are not carried (the bridge does not map such a command). The targets' original
//! states go apart: `seqs::multi_block` gives them to the fork as OLD_DEFENDER_STATE
//! init parameters ([`state_param`]), and the fork to StepBlockRollMultiple the same way.
//!
//! The re-roll dialog of the hook (a target left with a team, Pro, Blind Rage or single-use
//! re-roll to offer) is ported for its decline (`act::RE_ROLL_FOR_TARGET`, no source).
//!
//! Unported (the step hands back): a re-roll used in the hook's dialog, the Indomitable dialog of
//! StepDoubleStrength, the re-roll commands of StepBlockRollMultiple (Hatred is listed there by
//! `PlayerData::hatred_of` against the game's defender; a keyword that is not held leaves it
//! undecided), and of StepApothecaryMultiple a failed Regeneration roll a re-roll or an
//! inducement could be offered for, a Bretonnian Pastries offer, two Getting Even pushes, one
//! player with two Getting Even results, a raise with a choice. (Its Regeneration roll, the
//! apothecaries dialog, the apothecary's roll and the choice between two casualty results are
//! ported, 12-26; the keyword question of Getting Even, 12-27.)

use crate::board::{is_home_slot, Slot, NO_SLOT, SLOTS};
use crate::dice::{Dice, RollKind};
use crate::enums::{Label, ParamKey, SkillId, StepId};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::prop;
use crate::pstate::PState;
use crate::reroll;
use crate::rules::{act, Action, Ctx};
use crate::stack::Entry;
use crate::state::{ap, stat, Position};
use crate::steps::{Field, FieldKind, NO_PLAYER};

/// The pair bit: the first target's block kind is STAB.
pub const STAB: i16 = 1 << 14;
/// The PARAMETERS_TO_CONSUME value of the eight block keys (`consume_parameter::BLOCK_KEYS`), the
/// one set the fork passes on.
pub const BLOCK_KEY_SET: i32 = 1;

/// The slot of target `i` (0 or 1) of a pair; `NO_SLOT` for none.
pub const fn pair_slot(w: i16, i: usize) -> Slot {
    let v = (w >> (7 * i)) & 0x7f;
    if i > 1 || v == 0 {
        NO_SLOT
    } else {
        (v - 1) as Slot
    }
}

/// The number of targets of a pair.
pub const fn pair_len(w: i16) -> usize {
    (pair_slot(w, 0) != NO_SLOT) as usize + (pair_slot(w, 1) != NO_SLOT) as usize
}

/// A pair value as a parameter carries it is one: at most 15 bits, slots of the board, the
/// second target only after a first, two different players.
pub const fn pair_valid(v: i32) -> bool {
    if v < 0 || v > 0x7fff {
        return false;
    }
    let w = v as i16;
    let (a, b) = ((w & 0x7f) as usize, ((w >> 7) & 0x7f) as usize);
    if a > SLOTS || b > SLOTS {
        return false;
    }
    if a == 0 {
        return b == 0 && w & STAB == 0;
    }
    a != b
}

/// The pair of the slots `a` and `b` (`NO_SLOT` for none; `b` only with `a`).
pub const fn pair_of(a: Slot, b: Slot) -> i16 {
    let x = if a == NO_SLOT { 0 } else { a as i16 + 1 };
    let y = if b == NO_SLOT { 0 } else { b as i16 + 1 };
    x | y << 7
}

/// Whether the pair holds the player.
pub const fn pair_has(w: i16, s: Slot) -> bool {
    s != NO_SLOT && (pair_slot(w, 0) == s || pair_slot(w, 1) == s)
}

/// `targets.extend(added)`: the targets of `added` after those of `w`. With `keep_stab` the
/// STAB bit of `added` is kept when its first target is the pair's first. `None`: more than two
/// targets, a target twice, a STAB kind that would not be the first target's.
pub const fn pair_extend(w: i16, added: i16, keep_stab: bool) -> Option<i16> {
    let n = pair_len(w);
    let m = pair_len(added);
    if n + m > 2 {
        return None;
    }
    if m == 0 {
        return Some(w);
    }
    if n == 0 {
        return Some(if keep_stab { added } else { added & !STAB });
    }
    // One target each.
    let b = pair_slot(added, 0);
    if b == pair_slot(w, 0) || (keep_stab && added & STAB != 0) {
        return None;
    }
    Some(w | (b as i16 + 1) << 7)
}

/// The pair without the player (`retain` / `remove` of the first match): the second target
/// moves down; the STAB bit goes with the first target.
pub const fn pair_remove(w: i16, s: Slot) -> i16 {
    if s == NO_SLOT {
        return w;
    }
    if pair_slot(w, 0) == s {
        let b = pair_slot(w, 1);
        return pair_of(b, NO_SLOT);
    }
    if pair_slot(w, 1) == s {
        return w & !(0x7f << 7);
    }
    w
}

/// The OLD_DEFENDER_STATE init parameter of target `i` that `seqs::multi_block` gives the fork
/// and the fork gives StepBlockRollMultiple: the state word (`PState::to_word`, 0 for none) in
/// the low 16 bits, the target's index above.
pub const fn state_param(word: i16, i: usize) -> i32 {
    word as u16 as i32 | (i as i32) << 16
}

/// The state word and the index of a [`state_param`] value.
const fn state_param_parts(v: i32) -> (i16, usize) {
    (v as u16 as i16, (v >> 16) as usize)
}

/// Deselects the players of the pair as stab and block targets.
fn deselect(pos: &mut Position, w: i16) {
    let mut i = 0;
    while i < 2 {
        let s = pair_slot(w, i);
        i += 1;
        if s == NO_SLOT {
            continue;
        }
        if let Some(st) = pos.board.state(s) {
            pos.board.set_state(s, st.change_selected_stab_target(false).change_selected_block_target(false));
        }
    }
}

/// The skill whose rules the hook runs.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Modifier {
    FoulAppearance,
    Dauntless,
}

/// `max(1, ST - 2)`: the attacker's strength in a multiple block, with modifiers.
fn multi_block_strength(pos: &Position, s: Slot) -> i32 {
    (pos.players[s as usize].stats[stat::ST] as i32 - 2).max(1)
}

/// `requires_roll(acting, opponent)`.
fn requires_roll(pos: &Position, m: Modifier, actor: Slot, target: Slot) -> bool {
    match m {
        Modifier::FoulAppearance => {
            crate::steps::foul_appearance::has_skill_with_prop(&pos.players[target as usize], prop::FORCE_ROLL_BEFORE_BEING_BLOCKED)
        }
        Modifier::Dauntless => {
            let eff = multi_block_strength(pos, actor);
            let opp = pos.players[target as usize].stats[stat::ST] as i32;
            eff < opp && eff + 6 > opp
        }
    }
}

/// `can_be_skipped(acting)`.
fn can_be_skipped(pos: &Position, m: Modifier, actor: Slot) -> bool {
    let p = &pos.players[actor as usize];
    match m {
        Modifier::FoulAppearance => {
            crate::steps::foul_appearance::has_skill_with_prop(p, prop::CANCELS_FORCE_ROLL_BEFORE_BEING_BLOCKED)
        }
        Modifier::Dauntless => !p.has_prop(prop::CAN_ROLL_TO_MATCH_OPPONENTS_STRENGTH),
    }
}

/// `minimum_roll(acting, opponent)`: Foul Appearance 2; Dauntless
/// `minimum_roll_dauntless(max(1, ST - 2), opponent's base strength)`.
fn minimum_roll(pos: &Position, m: Modifier, actor: Slot, target: Slot) -> i32 {
    match m {
        Modifier::FoulAppearance => 2,
        Modifier::Dauntless => {
            let eff = multi_block_strength(pos, actor);
            (pos.players[target as usize].base_strength as i32 - eff + 1).min(6)
        }
    }
}

/// Blind Rage for DAUNTLESS (`unused_re_roll_source`): found, never marked used.
fn blind_rage(pos: &Position, m: Modifier, actor: Slot) -> bool {
    m == Modifier::Dauntless && pos.players[actor as usize].has_skill(SkillId::BlindRage) && !pos.used[actor as usize].has(SkillId::BlindRage)
}

/// The hook's state (`MultipleRollsHookState`) in the payload of StepFoulAppearanceMultiple
/// and StepDauntlessMultiple: the failure label (Foul Appearance only), the targets (on the
/// first run all of them, then those whose roll failed), the targets a re-roll is still
/// offered against (`reRollAvailableFor`), `STATE` and the players of `minimumRolls` (a pair,
/// the lower slot first).
pub mod hook {
    pub const LABEL: usize = 0;
    pub const TARGETS: usize = 1;
    pub const AGAINST: usize = 2;
    /// Bits 0-1: the number of targets before the first run (`number`); bit 2: the first run is
    /// done; bits 3-5 and 6-8: the minimum roll of the first and the second player of
    /// [`MIN_KEYS`] (the lower slot first).
    pub const STATE: usize = 3;
    pub const MIN_KEYS: usize = 4;
    pub const INITIAL: i16 = 0b11;
    pub const FIRST_DONE: i16 = 1 << 2;
    pub const MIN_SHIFT: u8 = 3;
}

/// `minimum_rolls.insert(target, min)`; `false`: not held (a third player, a minimum outside
/// 1 to 7).
pub fn set_minimum(e: &mut Entry, t: Slot, min: i32) -> bool {
    if !(1..=7).contains(&min) {
        return false;
    }
    let keys = e.p[hook::MIN_KEYS];
    let i = if pair_slot(keys, 0) == t {
        0
    } else if pair_slot(keys, 1) == t {
        1
    } else {
        match pair_extend(keys, pair_of(t, NO_SLOT), false) {
            Some(w) => {
                e.p[hook::MIN_KEYS] = w;
                pair_len(w) - 1
            }
            None => return false,
        }
    };
    let sh = hook::MIN_SHIFT + 3 * i as u8;
    e.p[hook::STATE] = (e.p[hook::STATE] & !(7 << sh)) | (min as i16) << sh;
    // The engine's map has no order: the lower slot first.
    let keys = e.p[hook::MIN_KEYS];
    if pair_len(keys) == 2 && pair_slot(keys, 0) > pair_slot(keys, 1) {
        let (a, b) = (minimum_of(e, 0), minimum_of(e, 1));
        e.p[hook::MIN_KEYS] = pair_of(pair_slot(keys, 1), pair_slot(keys, 0));
        let mask = 0x3f << hook::MIN_SHIFT;
        e.p[hook::STATE] = (e.p[hook::STATE] & !mask) | ((b | a << 3) as i16) << hook::MIN_SHIFT;
    }
    true
}

/// The minimum roll of player `i` of `minimumRolls`.
pub const fn minimum_of(e: &Entry, i: usize) -> i32 {
    ((e.p[hook::STATE] >> (hook::MIN_SHIFT + 3 * i as u8)) & 7) as i32
}

/// The codes of `act::RE_ROLL_FOR_TARGET` (the `reRolledAction` of the dialog).
pub mod re_rolled {
    pub const DAUNTLESS: i16 = 0;
    pub const FOUL_APPEARANCE: i16 = 1;
}

/// The hook's `add_report` of one target's roll (the first run: not a re-roll): Dauntless's
/// `ReportDauntlessRoll` with the target and his strength, Foul Appearance's
/// `ReportFoulAppearanceRoll` with the target.
fn report_hook_roll<D: Dice>(ctx: &mut Ctx<D>, m: Modifier, actor: Slot, target: Slot, ok: bool, roll: i32, min: i32) {
    if D::RECORDS {
        use crate::report::{dauntless_mod, Rep, RollId};
        let (id, strength) = match m {
            Modifier::Dauntless => (RollId::Dauntless, ctx.pos.players[target as usize].stats[crate::state::stat::ST] as i32),
            _ => (RollId::FoulAppearance, 0),
        };
        let mods = dauntless_mod::of(strength, target);
        ctx.dice.report(Rep::Roll { id, slot: actor, ok, roll: roll as i8, minimum: min as i8, re_rolled: false, mods });
    }
}

/// `execute_multiple` (`handleExecuteStepHook`). After the first run only the declined dialog
/// comes here (the re-roll answers are not ported): `next_step`.
fn run_hook<D: Dice>(ctx: &mut Ctx<D>, m: Modifier, e: &mut Entry, fx: &mut Fx) -> Flow {
    let actor = ctx.pos.acting.slot;
    if actor == NO_SLOT || can_be_skipped(&ctx.pos, m, actor) {
        return Flow::Next;
    }
    if e.p[hook::STATE] & hook::FIRST_DONE != 0 {
        return hook_next_step(ctx, m, e, fx);
    }
    let targets = e.p[hook::TARGETS];
    e.p[hook::STATE] = (e.p[hook::STATE] & !hook::INITIAL) | hook::FIRST_DONE | pair_len(targets) as i16;
    // The targets that need a roll, in order.
    let mut left = 0i16;
    let mut i = 0;
    while i < 2 {
        let t = pair_slot(targets, i);
        i += 1;
        if t != NO_SLOT && requires_roll(&ctx.pos, m, actor, t) {
            left = match pair_extend(left, pair_of(t, NO_SLOT), false) {
                Some(w) => w,
                None => {
                    // (m37 r8, class a) `left` gathers the distinct players of one pair.
                    debug_assert!(false, "multiple block hook: a third or repeated target");
                    return Flow::Unported;
                }
            };
        }
    }
    if left != 0 {
        ctx.pos.acting.set_flag(ap::HAS_BLOCKED, true);
    }
    let rolled = left;
    let mut i = 0;
    while i < 2 {
        let t = pair_slot(rolled, i);
        i += 1;
        if t == NO_SLOT {
            continue;
        }
        let min = minimum_roll(&ctx.pos, m, actor, t);
        let mut roll = ctx.dice.d6(RollKind::Other);
        let mut ok = reroll::skill_roll_successful(roll, min);
        if !set_minimum(e, t, min) {
            // (m37 r9, class a) Dauntless's minimum is the target's base strength less the
            // attacker's (multiple block) strength, plus 1. bb2025 has no temporary strength
            // modifier (its temporary stat modifiers are the prayers' MA -1 / AV +1 and Dodgy
            // Snack's MA -1 / AV -1), so `stats[ST]` is the base strength, and the roll is
            // required only for eff < ST < eff + 6: the minimum is 2 to 6. Foul Appearance's
            // is 2. The two targets of one pair take the two keys.
            debug_assert!(false, "multiple block hook: a minimum roll off 1..=7, or a third key");
            return Flow::Unported;
        }
        if !ok && blind_rage(&ctx.pos, m, actor) {
            report_hook_roll(ctx, m, actor, t, false, roll, min);
            roll = ctx.dice.d6(RollKind::Other);
            ok = roll >= min;
            left = pair_remove(left, t);
            // `ReportReRoll(actor, "Blind Rage", successful, minimumRoll)`.
            if D::RECORDS {
                ctx.dice.report(crate::report::Rep::ReRoll { slot: actor, source: crate::report::rr_src::BLIND_RAGE, ok, roll: min as i8 });
            }
        }
        report_hook_roll(ctx, m, actor, t, ok, roll, min);
        if ok {
            left = pair_remove(left, t);
            if m == Modifier::Dauntless {
                fx.publish(ParamKey::PlayerIdDauntlessSuccess, t as i32);
            }
        }
    }
    e.p[hook::TARGETS] = left;
    match pair_extend(e.p[hook::AGAINST], left, false) {
        Some(w) => e.p[hook::AGAINST] = w,
        None => {
            // (m37 r8, class a) The first run is the only one that gets here, with AGAINST
            // still empty.
            debug_assert!(false, "multiple block hook: re-roll targets already held at the first run");
            return Flow::Unported;
        }
    }
    // `decide_next_step`
    if left == 0 {
        return Flow::Next;
    }
    if e.p[hook::AGAINST] == 0 {
        return hook_next_step(ctx, m, e, fx);
    }
    let pos = &ctx.pos;
    let (Some(team), Some(pro), Some(single)) =
        (reroll::team_available(pos, actor), reroll::pro_available(pos, actor), reroll::single_use_available(pos, actor))
    else {
        // (m37 r8, class a) The three are total since m37.
        debug_assert!(false, "multiple block hook: a re-roll availability undecided");
        return Flow::Unported;
    };
    if team || pro || single || blind_rage(pos, m, actor) {
        // The re-roll dialog for the targets left (`build_reroll_prompt`):
        // DialogReRollForTargetsParameter with its re-roll properties, no timer stop.
        if D::RECORDS {
            crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::RE_ROLL_FOR_TARGETS_PROPERTIES, false);
        }
        return Flow::Continue;
    }
    hook_next_step(ctx, m, e, fx)
}

/// `next_step`: every target failed and a failure label → the label, the targets deselected;
/// else the unhandled targets (Foul Appearance: deselected and published as
/// PLAYER_ID_TO_REMOVE) and the next step.
fn hook_next_step<D: Dice>(ctx: &mut Ctx<D>, m: Modifier, e: &Entry, fx: &mut Fx) -> Flow {
    let left = e.p[hook::TARGETS];
    let label = if m == Modifier::FoulAppearance { Label::from_u8(e.p[hook::LABEL] as u8) } else { Label::None };
    if label != Label::None && pair_len(left) as i16 == e.p[hook::STATE] & hook::INITIAL {
        deselect(&mut ctx.pos, left);
        return Flow::Goto(label);
    }
    if m == Modifier::FoulAppearance {
        deselect(&mut ctx.pos, left);
        let mut i = 0;
        while i < 2 {
            let t = pair_slot(left, i);
            i += 1;
            if t != NO_SLOT {
                fx.publish(ParamKey::PlayerIdToRemove, t as i32);
            }
        }
    }
    Flow::Next
}

/// `handle_command` of the two steps: the dialog declined (`act::RE_ROLL_FOR_TARGET` with this
/// step's re-rolled action, no source, no target) runs the step again; ACKNOWLEDGE and that
/// command with another action go on (`_ => next`). A re-roll used is not ported.
fn hook_command<D: Dice>(ctx: &mut Ctx<D>, m: Modifier, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    let own = match m {
        Modifier::Dauntless => re_rolled::DAUNTLESS,
        Modifier::FoulAppearance => re_rolled::FOUL_APPEARANCE,
    };
    match a.kind {
        act::RE_ROLL_FOR_TARGET if a.a == own => {
            if e.p[hook::STATE] & hook::FIRST_DONE == 0 {
                return Flow::Unported;
            }
            run_hook(ctx, m, e, fx)
        }
        act::RE_ROLL_FOR_TARGET | act::ACKNOWLEDGE => Flow::Next,
        _ => Flow::Unported,
    }
}

/// BLOCK_TARGETS and PLAYER_ID_TO_REMOVE of a step that holds the targets in word `at` without
/// the STAB bit; nothing is consumed.
fn targets_param(e: &mut Entry, at: usize, p: &Param) -> Recv {
    match p.key {
        // (m37 r8, class a) BLOCK_TARGETS reaches these steps once, as the init parameter of
        // `seqs::multi_block` (the pair of the listed MULTI_BLOCK command; InitSelecting's
        // publication is consumed by EndSelecting); PLAYER_ID_TO_REMOVE is a target's slot
        // (the Foul Appearance hook).
        ParamKey::BlockTargets => {
            if !pair_valid(p.v) {
                debug_assert!(false, "multiple block: a block target pair that is not one");
                return Recv::Unknown;
            }
            match pair_extend(e.p[at], p.v as i16, false) {
                Some(w) => e.p[at] = w,
                None => {
                    debug_assert!(false, "multiple block: block targets given twice");
                    return Recv::Unknown;
                }
            }
        }
        ParamKey::PlayerIdToRemove => {
            if p.v != NO_PLAYER as i32 && !(0..SLOTS as i32).contains(&p.v) {
                debug_assert!(false, "multiple block: a player to remove off the slots");
                return Recv::Unknown;
            }
            e.p[at] = pair_remove(e.p[at], p.v as Slot);
        }
        _ => {}
    }
    Recv::Pass
}

/// `StepFoulAppearanceMultiple`.
///
/// Payload: the hook's state ([`hook`]); the targets are a pair without [`STAB`]. The step
/// waits in the re-roll dialog.
pub mod foul_appearance_multiple {
    use super::*;

    pub const LABEL: usize = hook::LABEL;
    pub const TARGETS: usize = hook::TARGETS;

    /// The step state is loaded by the bridge.
    pub const FIELDS: &[Field] = &[];
    pub const UNSET: &[&str] = &[];

    pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
        run_hook(ctx, Modifier::FoulAppearance, e, fx)
    }

    pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
        hook_command(ctx, Modifier::FoulAppearance, e, a, fx)
    }

    /// `set_parameter`: the failure label, BLOCK_TARGETS, PLAYER_ID_TO_REMOVE; nothing consumed.
    pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
        if p.key == ParamKey::GotoLabelOnFailure {
            e.p[LABEL] = p.v as i16;
            return Recv::Pass;
        }
        targets_param(e, TARGETS, p)
    }
}

/// `StepDauntlessMultiple`. Its `set_parameter` ignores GOTO_LABEL_ON_FAILURE: no label.
///
/// Payload: the hook's state ([`hook`], word 0 unused); the targets are a pair without
/// [`STAB`]. The step waits in the re-roll dialog.
pub mod dauntless_multiple {
    use super::*;

    pub const TARGETS: usize = hook::TARGETS;

    /// The step state is loaded by the bridge.
    pub const FIELDS: &[Field] = &[];
    pub const UNSET: &[&str] = &[];

    pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
        run_hook(ctx, Modifier::Dauntless, e, fx)
    }

    pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
        hook_command(ctx, Modifier::Dauntless, e, a, fx)
    }

    /// `set_parameter`: BLOCK_TARGETS, PLAYER_ID_TO_REMOVE; nothing consumed.
    pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
        targets_param(e, TARGETS, p)
    }
}

/// `StepDispatchDumpOff`: the first target that holds the ball becomes the defender, a DumpOff
/// step is pushed and the defender's square published to it.
///
/// Payload: the targets (a pair without [`STAB`]).
pub mod dispatch_dump_off {
    use super::*;

    pub const TARGETS: usize = 0;

    pub const FIELDS: &[Field] = &[Field::new("playerIds", TARGETS, FieldKind::PlayerPair, 0)];
    pub const UNSET: &[&str] = &[];

    pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
        let pos = &mut ctx.pos;
        if !pos.g.ball_in_play || pos.g.ball_moving || pos.g.ball.is_none() {
            return Flow::Next;
        }
        let carrier = pos.board.player_at(pos.g.ball);
        if carrier == NO_SLOT || !pair_has(e.p[TARGETS], carrier) {
            return Flow::Next;
        }
        let c = pos.board.coord(carrier);
        pos.g.defender = carrier;
        fx.push(&[Entry::new(StepId::DumpOff)]);
        if c.is_some() {
            fx.publish(ParamKey::DefenderPosition, c.pack() as i32);
        }
        Flow::Next
    }

    /// `set_parameter`: BLOCK_TARGETS, PLAYER_ID_TO_REMOVE; nothing consumed.
    pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
        targets_param(e, TARGETS, p)
    }
}

/// `StepDoubleStrength`: with a Dauntless success and an unused skill with
/// `canDoubleStrengthAfterDauntless` (Indomitable alone) the coach is asked; else the next step.
/// One player: the skill-use dialog (m37 r8). Its answer, any USE_SKILL naming Indomitable (the
/// engine does not read the "used" flag), marks the skill used and publishes
/// DOUBLE_TARGET_STRENGTH_FOR_PLAYER for the player; any other command goes on without it. Two
/// players (m37 r12): the INDOMITABLE player choice. The step waits as the engine does, which
/// raises no agent prompt there. The engine's commands are the same as for one player: USE_SKILL
/// doubles the first player. The engine's `IndomitableChoice` has no fast kind; the list offers
/// nothing at that wait (the dialog rule: no prompt, no answers).
///
/// Payload: the players whose Dauntless roll succeeded (a pair).
pub mod double_strength {
    use super::*;

    pub const PLAYERS: usize = 0;

    pub const FIELDS: &[Field] = &[Field::new("playerIds", PLAYERS, FieldKind::PlayerPair, 0)];
    pub const UNSET: &[&str] = &[];

    pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, _fx: &mut Fx) -> Flow {
        let actor = ctx.pos.acting.slot;
        if e.p[PLAYERS] == 0 || actor == NO_SLOT || !reroll::has_unused_skill_with(&ctx.pos, actor, prop::CAN_DOUBLE_STRENGTH_AFTER_DAUNTLESS) {
            return Flow::Next;
        }
        // One player: DialogSkillUseParameter(acting player, Indomitable). Two (m37 r12):
        // DialogPlayerChoiceParameter(INDOMITABLE). The engine waits in both without an agent
        // prompt (`cont()` with no `with_prompt`; COVERAGE_STATUS "Suspected engine defects").
        // The step waits the same way. Its commands are the engine's: `command`.
        Flow::Continue
    }

    /// `handle_command`: USE_SKILL naming Indomitable doubles the first player's strength; any
    /// other command goes on without it. The players are cleared either way.
    pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
        let target = pair_slot(e.p[PLAYERS], 0);
        e.p[PLAYERS] = 0;
        if a.kind == act::USE_SKILL && a.b == SkillId::Indomitable as i16 && target != NO_SLOT {
            let actor = ctx.pos.acting.slot;
            if actor != NO_SLOT && ctx.pos.players[actor as usize].has_skill(SkillId::Indomitable) {
                reroll::mark_skill_used(&mut ctx.pos, actor, SkillId::Indomitable);
            }
            // `ReportIndomitable(acting, the first player)`.
            if D::RECORDS {
                ctx.dice.report(crate::report::Rep::Indomitable { slot: actor, defender: target });
            }
            fx.publish(ParamKey::DoubleTargetStrengthForPlayer, target as i32);
        }
        Flow::Next
    }

    /// `set_parameter`: PLAYER_ID_DAUNTLESS_SUCCESS is added (not consumed).
    pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
        if p.key == ParamKey::PlayerIdDauntlessSuccess {
            // (m37 r8, class a) Published by the Dauntless hook only, a target's slot, once per
            // target of the pair (the first run only).
            if !(0..SLOTS as i32).contains(&p.v) {
                debug_assert!(false, "DoubleStrength: a Dauntless success off the slots");
                return Recv::Unknown;
            }
            match pair_extend(e.p[PLAYERS], pair_of(p.v as Slot, NO_SLOT), false) {
                Some(w) => e.p[PLAYERS] = w,
                None => {
                    debug_assert!(false, "DoubleStrength: a third or repeated Dauntless success");
                    return Recv::Unknown;
                }
            }
        }
        Recv::Pass
    }
}

/// `StepMultipleBlockFork` (bb2025): pushes DAUNTLESS_MULTIPLE, DOUBLE_STRENGTH, the four steps
/// of each target (SET_DEFENDER, TRICKSTER, PICK_UP, CATCH_SCATTER_THROW_IN) and
/// BLOCK_ROLL_MULTIPLE with the targets and the block keys to consume.
///
/// Payload: the targets (a pair, with [`STAB`]); the original state words of the two targets
/// (`PState::to_word`, 0 for none), given at the build ([`init_param`]).
pub mod multiple_block_fork {
    use super::*;

    pub const TARGETS: usize = 0;
    pub const STATE: usize = 1;

    pub const FIELDS: &[Field] = &[];
    /// `selectedBlockTargets` is loaded by the bridge.
    pub const UNSET: &[&str] = &[];

    pub fn start<D: Dice>(_ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
        crate::seqs::multiple_block_fork(fx, e.p[TARGETS], [e.p[STATE], e.p[STATE + 1]]);
        Flow::Next
    }

    /// `handle_command` = `execute_step`.
    pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, _a: &Action, fx: &mut Fx) -> Flow {
        start(ctx, e, fx)
    }

    /// The init parameters: `set_parameter`, and the targets' original states
    /// ([`state_param`]).
    pub fn init_param(e: &mut Entry, p: &Param) {
        if p.key == ParamKey::OldDefenderState {
            let (w, i) = state_param_parts(p.v);
            if i < 2 {
                e.p[STATE + i] = w;
            }
            return;
        }
        let _ = set_param(e, p);
    }

    /// `set_parameter`: BLOCK_TARGETS; PLAYER_ID_TO_REMOVE removes the target (and its state)
    /// and is consumed.
    pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
        match p.key {
            // (m37 r8, class a) As `targets_param`: the pair once, as the init parameter; a
            // target's slot to remove.
            ParamKey::BlockTargets => {
                if !pair_valid(p.v) {
                    debug_assert!(false, "MultipleBlockFork: a block target pair that is not one");
                    return Recv::Unknown;
                }
                match pair_extend(e.p[TARGETS], p.v as i16, true) {
                    Some(w) => e.p[TARGETS] = w,
                    None => {
                        debug_assert!(false, "MultipleBlockFork: block targets given twice");
                        return Recv::Unknown;
                    }
                }
                Recv::Pass
            }
            ParamKey::PlayerIdToRemove => {
                if p.v != NO_PLAYER as i32 && !(0..SLOTS as i32).contains(&p.v) {
                    debug_assert!(false, "MultipleBlockFork: a player to remove off the slots");
                    return Recv::Unknown;
                }
                let s = p.v as Slot;
                if pair_slot(e.p[TARGETS], 0) == s {
                    e.p[STATE] = e.p[STATE + 1];
                    e.p[STATE + 1] = 0;
                } else if pair_slot(e.p[TARGETS], 1) == s {
                    e.p[STATE + 1] = 0;
                }
                e.p[TARGETS] = pair_remove(e.p[TARGETS], s);
                Recv::Consumed
            }
            _ => Recv::Pass,
        }
    }
}

/// `StepBlockRollMultiple` (bb2025): the block dice of each target, the dice choices (the
/// attacker's, then the defending coach's), and for each roll, last target first, its evaluation
/// sequence with the roll's parameters published to it.
///
/// Payload, per roll `r` (0 or 1, in the step's order): word `OLD + r` the target's original
/// state (`PState::to_word`, 0 for none); word `TARGET + r` the target's slot + 1 (bits 0 to 6,
/// 0: no roll) and the dice (three bits each from bit 7); word `ROLL + r`: the number of dice,
/// own choice, the selected index + 1, the Pro index -1 ([`PRO_NEG`]; else 0), the Dauntless
/// success, the doubled target strength, the re-roll sources ([`src`]), the roll's id. Bit 15 of
/// `ROLL`: the first run is done; of `ROLL + 1`: the attacker's team no longer selects.
/// `Entry::phase` [`PH_CONSUME`]: the block keys are consumed after each evaluation.
pub mod block_roll_multiple {
    use super::*;
    use crate::steps::block_roll::{block_dice_count, block_strength, result_for_roll};
    use crate::steps::{pack_dice, packed_die};

    pub const OLD: usize = 0;
    pub const TARGET: usize = 2;
    pub const ROLL: usize = 4;

    pub const NR_MASK: i16 = 0b11;
    pub const OWN: i16 = 1 << 2;
    pub const SEL_SHIFT: u8 = 3;
    pub const SEL_MASK: i16 = 0b11 << SEL_SHIFT;
    pub const PRO_NEG: i16 = 1 << 5;
    pub const DAUNTLESS: i16 = 1 << 6;
    pub const DOUBLE: i16 = 1 << 7;
    pub const SRC_SHIFT: u8 = 8;
    pub const ID: i16 = 1 << 14;
    /// Bit 15 of word `ROLL`.
    pub const FIRST_DONE: i16 = i16::MIN;
    /// Bit 15 of word `ROLL + 1`.
    pub const DEFENDER_SELECTS: i16 = i16::MIN;
    /// `Entry::phase`: PARAMETERS_TO_CONSUME holds the block keys.
    pub const PH_CONSUME: u8 = 1;
    /// The bits of a roll word that belong to the roll.
    pub const ROLL_BITS: i16 = 0x7fff;

    /// The re-roll sources of a roll, bits from [`SRC_SHIFT`] (the engine's names: Team ReRoll,
    /// Lord of Chaos, Pro, Brawler, Hatred, Consummate Professional).
    pub mod src {
        pub const TRR: i16 = 1 << 8;
        pub const LORD_OF_CHAOS: i16 = 1 << 9;
        pub const PRO: i16 = 1 << 10;
        pub const BRAWLER: i16 = 1 << 11;
        pub const HATRED: i16 = 1 << 12;
        pub const CONSUMMATE: i16 = 1 << 13;
        pub const ALL: i16 = 0x3f << 8;
    }

    pub const FIELDS: &[Field] = &[];
    /// The step state and `stepParameterKeys` are loaded by the bridge.
    pub const UNSET: &[&str] = &[];

    /// The number of rolls.
    pub fn rolls(e: &Entry) -> usize {
        (e.p[TARGET] & 0x7f != 0) as usize + (e.p[TARGET + 1] & 0x7f != 0) as usize
    }

    fn target(e: &Entry, r: usize) -> Slot {
        match e.p[TARGET + r] & 0x7f {
            0 => NO_SLOT,
            v => (v - 1) as Slot,
        }
    }

    fn nr(e: &Entry, r: usize) -> usize {
        (e.p[ROLL + r] & NR_MASK) as usize
    }

    fn dice_word(e: &Entry, r: usize) -> i16 {
        ((e.p[TARGET + r] as u16) >> 7) as i16
    }

    /// The selected index; -1 for none.
    fn selected(e: &Entry, r: usize) -> i32 {
        ((e.p[ROLL + r] & SEL_MASK) >> SEL_SHIFT) as i32 - 1
    }

    fn needs_selection(e: &Entry, r: usize) -> bool {
        selected(e, r) < 0
    }

    fn own(e: &Entry, r: usize) -> bool {
        e.p[ROLL + r] & OWN != 0
    }

    /// A new roll for the target (`BlockRoll::new_with`): no state, the id.
    fn add_roll(e: &mut Entry, t: Slot, id: usize) -> bool {
        let r = rolls(e);
        if r >= 2 || id > 1 {
            return false;
        }
        e.p[TARGET + r] = t as i16 + 1;
        e.p[OLD + r] = 0;
        let keep = e.p[ROLL + r] & i16::MIN;
        e.p[ROLL + r] = keep | if id == 1 { ID } else { 0 };
        true
    }

    /// Removes roll `r`; the other moves down (bit 15 of each roll word stays where it is).
    fn remove_roll(e: &mut Entry, r: usize) {
        if r == 0 {
            e.p[OLD] = e.p[OLD + 1];
            e.p[TARGET] = e.p[TARGET + 1];
            e.p[ROLL] = (e.p[ROLL] & i16::MIN) | (e.p[ROLL + 1] & ROLL_BITS);
        }
        e.p[OLD + 1] = 0;
        e.p[TARGET + 1] = 0;
        e.p[ROLL + 1] &= i16::MIN;
    }

    fn roll_of(e: &Entry, s: Slot) -> Option<usize> {
        (0..rolls(e)).find(|&r| target(e, r) == s)
    }

    /// The init parameters: `set_parameter`, and the targets' original states
    /// ([`state_param`]).
    pub fn init_param(e: &mut Entry, p: &Param) {
        if p.key == ParamKey::OldDefenderState {
            let (w, i) = state_param_parts(p.v);
            if i < rolls(e) {
                e.p[OLD + i] = w;
            }
            return;
        }
        let _ = set_param(e, p);
    }

    /// `set_parameter` with `consumes_parameter`.
    ///
    /// (m37 r8, class a) Every value comes from the fast core: the pair once (the fork's init
    /// parameter, at most two different players, so two rolls with ids 0 and 1), the slots of
    /// targets (the Foul Appearance hook, the Dauntless hook, StepDoubleStrength) and
    /// `BLOCK_KEY_SET` (the fork).
    pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
        let slot = (0..SLOTS as i32).contains(&p.v);
        match p.key {
            ParamKey::BlockTargets => {
                if !pair_valid(p.v) {
                    debug_assert!(false, "BlockRollMultiple: a block target pair that is not one");
                    return Recv::Unknown;
                }
                let w = p.v as i16;
                let mut i = 0;
                while i < pair_len(w) {
                    let t = pair_slot(w, i);
                    if roll_of(e, t).is_some() || !add_roll(e, t, i) {
                        debug_assert!(false, "BlockRollMultiple: block targets given twice");
                        return Recv::Unknown;
                    }
                    i += 1;
                }
                Recv::Pass
            }
            ParamKey::PlayerIdToRemove => {
                if p.v != NO_PLAYER as i32 && !slot {
                    debug_assert!(false, "BlockRollMultiple: a player to remove off the slots");
                    return Recv::Unknown;
                }
                if let Some(r) = roll_of(e, p.v as Slot) {
                    remove_roll(e, r);
                }
                Recv::Pass
            }
            ParamKey::PlayerIdDauntlessSuccess => {
                if !slot {
                    debug_assert!(false, "BlockRollMultiple: a Dauntless success off the slots");
                    return Recv::Unknown;
                }
                if let Some(r) = roll_of(e, p.v as Slot) {
                    e.p[ROLL + r] |= DAUNTLESS;
                }
                Recv::Consumed
            }
            ParamKey::DoubleTargetStrengthForPlayer => {
                if !slot {
                    debug_assert!(false, "BlockRollMultiple: a doubled strength off the slots");
                    return Recv::Unknown;
                }
                if let Some(r) = roll_of(e, p.v as Slot) {
                    e.p[ROLL + r] |= DOUBLE;
                }
                Recv::Pass
            }
            ParamKey::ParametersToConsume => {
                match p.v {
                    0 => {}
                    BLOCK_KEY_SET => e.phase |= PH_CONSUME,
                    _ => {
                        debug_assert!(false, "BlockRollMultiple: a parameter set other than the block keys");
                        return Recv::Unknown;
                    }
                }
                Recv::Pass
            }
            _ => Recv::Pass,
        }
    }

    pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
        if e.p[ROLL] & FIRST_DONE == 0 {
            e.p[ROLL] |= FIRST_DONE;
            return first_run(ctx, e, fx);
        }
        decide(ctx, e, fx)
    }

    /// The availability of the team re-roll, the single-use re-roll and Pro for the acting
    /// player; `None`: not decided here.
    fn availability(pos: &Position, actor: Slot) -> Option<(bool, bool, bool)> {
        Some((reroll::team_available(pos, actor)?, reroll::single_use_available(pos, actor)?, reroll::pro_available(pos, actor)?))
    }

    fn first_run<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
        let n = rolls(e);
        // A target without an original state takes his state now.
        for r in 0..n {
            if e.p[OLD + r] == 0 {
                if let Some(st) = ctx.pos.board.state(target(e, r)) {
                    let Some(w) = PState::to_word(st.0 as i32) else {
                        // (m37 r8, class a) A board state holds the bits of a state word only.
                        debug_assert!(false, "BlockRollMultiple: a board state that is no state word");
                        return Flow::Unported;
                    };
                    e.p[OLD + r] = w;
                }
            }
        }
        let actor = ctx.pos.acting.slot;
        if actor == NO_SLOT {
            // (m37 r8, class a) A multiple block is an acting player's action.
            debug_assert!(false, "BlockRollMultiple: no acting player");
            return Flow::Unported;
        }
        let Some((team, single, pro)) = availability(&ctx.pos, actor) else {
            // (m37 r8, class a) The three availabilities are total since m37.
            debug_assert!(false, "BlockRollMultiple: a re-roll availability undecided");
            return Flow::Unported;
        };
        let p = &ctx.pos.players[actor as usize];
        let brawler = p.has_prop(prop::CAN_REROLL_SINGLE_BOTH_DOWN);
        // `evaluateHatredAvailability`: the value of the actor's Hatred holds a keyword of the
        // game's defender (`PlayerData::hatred_of`); undecided with a keyword that is not held.
        let defender = ctx.pos.g.defender;
        let hatred = if defender == NO_SLOT {
            false
        } else {
            match p.hatred_of(&ctx.pos.players[defender as usize]) {
                Some(h) => h,
                None => {
                    // (m37 r8, class c) `hatred_of` is undecided only for a keyword that is not
                    // held (`keyword::UNHELD`), refused at entry.
                    debug_assert!(false, "BlockRollMultiple: a keyword that is not held is refused at entry (entry::class_c)");
                    return Flow::Unported;
                }
            }
        };
        let consummate = p.has_prop(prop::CAN_REROLL_SINGLE_DIE_ONCE_PER_PERIOD);
        let mut sources = 0;
        if team {
            sources |= src::TRR;
        }
        if single {
            sources |= src::LORD_OF_CHAOS;
        }
        if pro {
            sources |= src::PRO;
        }
        if brawler {
            sources |= src::BRAWLER;
        }
        if hatred {
            sources |= src::HATRED;
        }
        if consummate {
            sources |= src::CONSUMMATE;
        }
        for r in 0..n {
            let pos = &mut ctx.pos;
            let t = target(e, r);
            let def = pos.players[t as usize].stats[stat::ST] as i32;
            let mut att = multi_block_strength(pos, actor);
            if e.p[ROLL + r] & DAUNTLESS != 0 {
                let goal = if e.p[ROLL + r] & DOUBLE != 0 { 2 * def } else { def };
                att = att.max(goal);
            }
            let both_placed = pos.board.coord(actor).is_some() && pos.board.coord(t).is_some();
            let (a, d) = if both_placed { (block_strength(pos, actor, att, t), block_strength(pos, t, def, actor)) } else { (att, def) };
            let count = block_dice_count(a, d);
            let k = count.unsigned_abs() as usize;
            let mut dice = [0i32; 3];
            for die in dice.iter_mut().take(k) {
                *die = ctx.dice.block_die();
            }
            e.p[TARGET + r] = (e.p[TARGET + r] & 0x7f) | pack_dice(&dice[..k]) << 7;
            let w = &mut e.p[ROLL + r];
            *w = (*w & !(NR_MASK | OWN | src::ALL)) | k as i16 | if count > 0 { OWN } else { 0 } | sources;
            let pos = &mut ctx.pos;
            if pos.g.home_playing {
                pos.g.home_additional_assists = 0;
            } else {
                pos.g.away_additional_assists = 0;
            }
            pos.turn[!pos.g.home_playing as usize].cheering_fans_block_assist = 0;
        }
        decide(ctx, e, fx)
    }

    /// `decide_next_step`.
    fn decide<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
        let n = rolls(e);
        if !(0..n).any(|r| needs_selection(e, r)) {
            return next_step(ctx, e, fx);
        }
        let actor = ctx.pos.acting.slot;
        if actor == NO_SLOT {
            // (m37 r8, class a) As in the first run.
            debug_assert!(false, "BlockRollMultiple: no acting player");
            return Flow::Unported;
        }
        let Some((team, single, pro)) = availability(&ctx.pos, actor) else {
            // (m37 r8, class a) As in the first run.
            debug_assert!(false, "BlockRollMultiple: a re-roll availability undecided");
            return Flow::Unported;
        };
        for r in 0..n {
            let mut drop = 0;
            if !team {
                drop |= src::TRR;
            }
            if !single {
                drop |= src::LORD_OF_CHAOS;
            }
            if !pro {
                drop |= src::PRO;
            }
            let faces = |want: i32| (0..nr(e, r)).any(|i| result_for_roll(packed_die(dice_word(e, r), i)) == want);
            if !faces(crate::steps::block_roll::result::BOTH_DOWN) {
                drop |= src::BRAWLER;
            }
            if !faces(crate::steps::block_roll::result::SKULL) {
                drop |= src::HATRED;
            }
            e.p[ROLL + r] &= !drop;
        }
        let re_roll_left = (0..n).any(|r| e.p[ROLL + r] & src::ALL != 0);
        if e.p[ROLL + 1] & DEFENDER_SELECTS == 0 {
            if (0..n).any(|r| needs_selection(e, r) && own(e, r)) || re_roll_left {
                // `ask_for_block_dice(attacker)`: the attacker's dialog, no timer stop.
                if D::RECORDS {
                    crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::RE_ROLL_BLOCK_FOR_TARGETS_PROPERTIES, false);
                }
                return Flow::Continue;
            }
            e.p[ROLL + 1] |= DEFENDER_SELECTS;
        }
        if (0..n).any(|r| needs_selection(e, r) && !own(e, r)) {
            // `ask_for_block_dice(defender)`: the defending coach's dialog, the timer stopped.
            if D::RECORDS {
                crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::OPPONENT_BLOCK_SELECTION_PROPERTIES, true);
            }
            return Flow::Continue;
        }
        next_step(ctx, e, fx)
    }

    /// `next_step`: for each roll, the last first, its evaluation sequence and then its
    /// parameters.
    fn next_step<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
        let consume = e.phase & PH_CONSUME != 0;
        // (F17.1) The dice of each roll's `ReportBlockChoice`, in the order the choices run
        // (the first roll first): item records. A choice that runs in a later apply finds
        // none (the `blockChoiceDice` state gap).
        if D::RECORDS {
            for r in 0..rolls(e) {
                if (selected(e, r).max(0) as usize) < nr(e, r) as usize {
                    ctx.dice.report(crate::report::Rep::BlockChoiceDice { dice: dice_word(e, r) });
                }
            }
        }
        let mut r = rolls(e);
        while r > 0 {
            r -= 1;
            let t = target(e, r);
            let id = (e.p[ROLL + r] & ID != 0) as i32;
            crate::seqs::block_evaluation(fx, t, id, consume);
            let k = nr(e, r);
            let sel = selected(e, r).max(0) as usize;
            fx.then_publish(ParamKey::TargetPlayerId, t as i32);
            fx.then_publish(ParamKey::NrOfDice, k as i32);
            fx.then_publish(ParamKey::BlockRoll, dice_word(e, r) as i32);
            fx.then_publish(ParamKey::DiceIndex, sel as i32);
            if e.p[OLD + r] != 0 {
                let mut old = PState::from_word(e.p[OLD + r]);
                // TRICKSTER_RELEASES_CHOMPS: a chomp released since is not restored.
                if old.is_chomped() && !ctx.pos.board.state(t).is_some_and(|s| s.is_chomped()) {
                    old = old.change_chomped(false);
                }
                fx.then_publish(ParamKey::OldDefenderState, old.0 as i32);
            }
            if sel < k {
                fx.then_publish(ParamKey::BlockResult, result_for_roll(packed_die(dice_word(e, r), sel)));
            }
        }
        Flow::Next
    }

    /// `handle_command`: a die for a target (`act::BLOCK_CHOICE_FOR_TARGET`: the die, the
    /// target's slot) or for the first roll that needs one (`act::BLOCK_CHOICE`); a command the
    /// step does not read (`act::RE_ROLL_FOR_TARGET`, ACKNOWLEDGE) runs it again with no target
    /// selected. The re-roll commands are not ported.
    pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
        let n = rolls(e);
        let r = match a.kind {
            act::BLOCK_CHOICE_FOR_TARGET => {
                if !(0..SLOTS as i16).contains(&a.b) {
                    return Flow::Unported;
                }
                roll_of(e, a.b as Slot).or_else(|| (0..n).find(|&r| needs_selection(e, r)))
            }
            act::BLOCK_CHOICE => (0..n).find(|&r| needs_selection(e, r)),
            // Another command (`_ => {}`): `execute_step` with no target selected.
            act::RE_ROLL_FOR_TARGET | act::ACKNOWLEDGE => None,
            _ => return Flow::Unported,
        };
        if e.p[ROLL] & FIRST_DONE == 0 {
            return Flow::Unported;
        }
        if let Some(r) = r {
            if !(0..=2).contains(&a.a) {
                return Flow::Unported;
            }
            if a.a >= e.p[ROLL + r] & NR_MASK {
                // (m37 r18, class d) A die index past the roll's dice: the engine takes it and
                // publishes no BLOCK_RESULT (`block_roll().get(index)` is None), so StepBlockChoice
                // waits with no prompt; no list offers it (m37s_r17g_debug_scenes: the oracle's
                // trial reached block_choice.rs's class-a assert).
                return Flow::Unported;
            }
            let w = &mut e.p[ROLL + r];
            // The die, Pro index -1, and no re-roll source chosen: the roll's sources go.
            *w = (*w & !(SEL_MASK | src::ALL)) | (a.a + 1) << SEL_SHIFT | PRO_NEG;
        }
        decide(ctx, e, fx)
    }
}

/// `StepApothecaryMultiple` (bb2025): the injuries of one team (the acting team's or the other's)
/// that the multiple block's blocks published, applied together.
///
/// Payload: up to three results (`Injury::words` in words 0 and 1, 2 and 3, 4 and 5; 0 for
/// none), with the result's apothecary status in bits 11 to 13 of its high word
/// ([`apothecary_multiple::status`]); bit 15 of word 1: ACTING_TEAM. The engine step's JSON has
/// no ACTING_TEAM: the bridge loads it from the step's unsaved fields (m34). `Entry::phase`
/// [`apothecary_multiple::PH_REGEN_DONE`]: the regeneration pass ran (the step holds its own
/// team's results only, in the engine's order).
pub mod apothecary_multiple {
    use super::*;
    use crate::enums::ApothecaryMode;
    use crate::injury::{apply, kind, knockout_reserve_on_offer, Injury};
    use crate::pstate::{RIP, SERIOUS_INJURY};
    use crate::state::{keyword, opt};
    use crate::steps::apothecary::{can_raise_dead, can_raise_infected, raise_player, record_rolled};

    pub const RESULTS: usize = 0;
    /// (m37 r15) The results the step holds: three in its entry, three more in its
    /// continuation entry (`stack::F_CONT`, the same layout, [`W`]).
    pub const MAX: usize = 6;
    /// The results the entry itself holds.
    pub const IN_ENTRY: usize = 3;
    /// Bit 15 of word 1.
    pub const ACTING: i16 = i16::MIN;
    const HIGH_MASK: i16 = 0x7ff;

    /// (m37 r15) What holds the step's results: its entry (results 0 to 2) and, for [`W`], its
    /// continuation entry (3 to 5: the same words, the same status bits and offer bits; bit 15
    /// of each high word is the result's regeneration mark, as for results 1 and 2). An entry
    /// alone holds no result past the third.
    pub trait Res {
        fn ent(&self) -> &Entry;
        fn ent_mut(&mut self) -> &mut Entry;
        #[inline]
        fn cont(&self) -> Option<&Entry> {
            None
        }
        #[inline]
        fn cont_mut(&mut self) -> Option<&mut Entry> {
            None
        }
    }

    impl Res for Entry {
        #[inline]
        fn ent(&self) -> &Entry {
            self
        }
        #[inline]
        fn ent_mut(&mut self) -> &mut Entry {
            self
        }
    }

    /// (m37 r15) The step's entry with its continuation entry (empty when it has none): what
    /// the step runs on. Derefs to the entry.
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub struct W {
        pub e: Entry,
        pub c: Entry,
    }

    impl W {
        /// The entry with the continuation the machine took off the stack for it (`conts`,
        /// the first of its kind), or an empty one.
        pub fn of(e: &Entry, conts: &[Entry]) -> W {
            let c = conts.iter().find(|c| c.step == StepId::ApothecaryMultiple).copied().unwrap_or(Entry::new(StepId::ApothecaryMultiple));
            W { e: *e, c }
        }

        /// The current step `e` with its continuation on top of the stack (where the machine
        /// keeps it while the step waits), or an empty one.
        pub fn of_stack(e: &Entry, stack: &crate::stack::Stack) -> W {
            let top = stack.peek().filter(|t| t.flags & crate::stack::F_CONT != 0 && t.step == StepId::ApothecaryMultiple);
            W { e: *e, c: top.copied().unwrap_or(Entry::new(StepId::ApothecaryMultiple)) }
        }

        /// Whether the continuation holds anything.
        pub fn cont_used(&self) -> bool {
            self.c.p != [0; crate::stack::PAYLOAD] || self.c.phase != 0
        }

        /// Writes the entry back and hands the continuation to the machine (none when empty).
        fn put_back(&self, e: &mut Entry, fx: &mut Fx) {
            *e = self.e;
            if self.cont_used() {
                let mut c = self.c;
                c.label = crate::enums::Label::None;
                fx.set_conts(&[c]);
            } else {
                fx.set_conts(&[]);
            }
        }
    }

    impl core::ops::Deref for W {
        type Target = Entry;
        #[inline]
        fn deref(&self) -> &Entry {
            &self.e
        }
    }

    impl core::ops::DerefMut for W {
        #[inline]
        fn deref_mut(&mut self) -> &mut Entry {
            &mut self.e
        }
    }

    impl Res for W {
        #[inline]
        fn ent(&self) -> &Entry {
            &self.e
        }
        #[inline]
        fn ent_mut(&mut self) -> &mut Entry {
            &mut self.e
        }
        #[inline]
        fn cont(&self) -> Option<&Entry> {
            Some(&self.c)
        }
        #[inline]
        fn cont_mut(&mut self) -> Option<&mut Entry> {
            Some(&mut self.c)
        }
    }

    /// The holder of result `i` and its index there.
    #[inline]
    fn at<R: Res + ?Sized>(e: &R, i: usize) -> Option<(&Entry, usize)> {
        if i < IN_ENTRY {
            Some((e.ent(), i))
        } else {
            e.cont().map(|c| (c, i - IN_ENTRY))
        }
    }

    #[inline]
    fn at_mut<R: Res + ?Sized>(e: &mut R, i: usize) -> Option<(&mut Entry, usize)> {
        if i < IN_ENTRY {
            Some((e.ent_mut(), i))
        } else {
            e.cont_mut().map(|c| (c, i - IN_ENTRY))
        }
    }

    /// Whether the open apothecaries dialog offers the pastries for result `i` ([`PH_OFFER`]).
    pub fn offered<R: Res + ?Sized>(e: &R, i: usize) -> bool {
        at(e, i).is_some_and(|(x, j)| x.phase & PH_OFFER << j != 0)
    }

    /// Marks the pastries offer of result `i`.
    pub fn set_offered<R: Res + ?Sized>(e: &mut R, i: usize) {
        if let Some((x, j)) = at_mut(e, i) {
            x.phase |= PH_OFFER << j;
        }
    }

    /// Clears every pastries offer mark.
    fn clear_offers<R: Res + ?Sized>(e: &mut R) {
        e.ent_mut().phase &= !PH_OFFERS;
        if let Some(c) = e.cont_mut() {
            c.phase &= !PH_OFFERS;
        }
    }

    pub const FIELDS: &[Field] = &[];
    /// The results are loaded by the bridge; the other lists are empty until the step runs.
    pub const UNSET: &[&str] = &[
        "injuryResultsRegenerationFailed",
        "injuryResultsDead",
        "injuryResultsGettingEven",
        "availableKeywordsMap",
    ];

    /// Result `i`; `None` for none.
    pub fn result<R: Res + ?Sized>(e: &R, i: usize) -> Option<Injury> {
        let (x, j) = at(e, i)?;
        let (low, high) = (x.p[RESULTS + 2 * j], x.p[RESULTS + 2 * j + 1] & HIGH_MASK);
        if low == 0 {
            return None;
        }
        Injury::of_words(low, high)
    }

    /// Stores a result after the others; `false`: there is no room left.
    pub fn add<R: Res + ?Sized>(e: &mut R, injury: Injury) -> bool {
        let Some(i) = (0..MAX).find(|&i| at(e, i).is_some_and(|(x, j)| x.p[RESULTS + 2 * j] == 0)) else { return false };
        let [low, high] = injury.words();
        let Some((x, j)) = at_mut(e, i) else { return false };
        x.p[RESULTS + 2 * j] = low;
        x.p[RESULTS + 2 * j + 1] = (x.p[RESULTS + 2 * j + 1] & ACTING) | high;
        true
    }

    /// For a step that holds all the results it can when `incoming` comes: drops the results
    /// of the other team, which the step never reads (the start's `retain`), keeping the order
    /// of the rest. The step's team comes from the results themselves: a result in the mode
    /// Attacker is the acting player's (the multiple blocker), one in the mode Defender a block
    /// target's (his opponent). `Some(keep)`: whether `incoming` is of the step's team; `None`:
    /// no such result, or a target of the acting team (never: the targets are opponents).
    fn keep_own<R: Res + ?Sized>(e: &mut R, incoming: Injury) -> Option<bool> {
        let mut acting_home = None;
        for r in (0..MAX).filter_map(|i| result(e, i)).chain(core::iter::once(incoming)) {
            let side = match r.mode {
                ApothecaryMode::Attacker => is_home_slot(r.defender),
                ApothecaryMode::Defender => !is_home_slot(r.defender),
                _ => continue,
            };
            if acting_home.is_some_and(|h| h != side) {
                debug_assert!(false, "ApothecaryMultiple: an attacker and a target of one team");
                return None;
            }
            acting_home = Some(side);
        }
        let home = (e.ent().p[RESULTS + 1] & ACTING != 0) == acting_home?;
        let mut kept = [(Injury::FALL, 0i16); MAX];
        let mut k = 0;
        for i in 0..MAX {
            if let Some(r) = result(e, i) {
                if is_home_slot(r.defender) == home {
                    kept[k] = (r, status_of(e, i));
                    k += 1;
                }
            }
        }
        for i in 0..MAX {
            clear(e, i);
        }
        for (i, &(r, st)) in kept[..k].iter().enumerate() {
            put(e, i, r, st);
        }
        Some(is_home_slot(incoming.defender) == home)
    }

    /// `set_parameter`: ACTING_TEAM, INJURY_RESULT (added; nothing consumed).
    pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
        match p.key {
            ParamKey::ActingTeam => {
                e.p[RESULTS + 1] = (e.p[RESULTS + 1] & !ACTING) | if p.v != 0 { ACTING } else { 0 };
                Recv::Pass
            }
            ParamKey::InjuryResult => {
                let Some(injury) = Injury::unpack(p.v) else {
                    // (m37 r8, class a) INJURY_RESULT is published by the fast core only, packed.
                    debug_assert!(false, "ApothecaryMultiple: an injury result that is not packed");
                    return Recv::Unknown;
                };
                if add(e, injury) {
                    return Recv::Pass;
                }
                // (m37 r12) With no room left the other team's results go first (never read).
                match keep_own(e, injury) {
                    Some(true) if add(e, injury) => Recv::Pass,
                    Some(false) => Recv::Pass,
                    // (m37 r15) A fourth result of the step's team (or one whose team cannot be
                    // told yet: a chain push into the crowd, a trap door): the continuation
                    // takes it ([`set_param_cont`]).
                    _ => Recv::Spill,
                }
            }
            // A full entry whose own results are not the player's: the continuation may hold
            // his ([`set_param_cont`]).
            ParamKey::InjuryResultShared => {
                let full = (0..IN_ENTRY).all(|i| result(e, i).is_some());
                let player = Injury::unpack(p.v & ((1 << 27) - 1)).map(|r| r.defender);
                if full && !(0..IN_ENTRY).any(|i| result(e, i).is_some_and(|r| Some(r.defender) == player)) {
                    return Recv::Spill;
                }
                shared(e, p.v)
            }
            _ => Recv::Pass,
        }
    }

    /// (m37 r15) `set_parameter` of the INJURY_RESULT (or the shared result) the entry could not
    /// hold, with its continuation entry: added after the others; with no room left the other
    /// team's results go first (the step reads only its own team's: `retain` at the start,
    /// `read_view` before it), the order of the rest kept. `Unknown`: a seventh result of the
    /// step's team, or a team that cannot be told (never: see `keep_own`).
    pub fn set_param_cont(e: &mut Entry, cont: &mut Entry, p: &Param) -> Recv {
        let mut w = W { e: *e, c: *cont };
        let r = match p.key {
            ParamKey::InjuryResult => {
                let Some(injury) = Injury::unpack(p.v) else {
                    debug_assert!(false, "ApothecaryMultiple: an injury result that is not packed");
                    return Recv::Unknown;
                };
                if add(&mut w, injury) {
                    Recv::Pass
                } else {
                    match keep_own(&mut w, injury) {
                        Some(true) if add(&mut w, injury) => Recv::Pass,
                        Some(false) => Recv::Pass,
                        _ => {
                            // (class a) A multiple block makes at most six results: each of
                            // the two targets knocked down and one player of each push in the
                            // crowd (the target or the end of its chain), the attacker falling
                            // twice.
                            debug_assert!(false, "ApothecaryMultiple: a seventh result");
                            Recv::Unknown
                        }
                    }
                }
            }
            ParamKey::InjuryResultShared => shared(&mut w, p.v),
            _ => Recv::Pass,
        };
        *e = w.e;
        *cont = w.c;
        r
    }

    /// (m37 r15) The engine syncs a result object it shares with the running step
    /// (`DriverStepStack::sync_injury_result`, by uid; the fast core's `apothecary::share`:
    /// the single Apothecary step's result with its status and regeneration bits) into every
    /// stack step that holds it. This step holds it when one of its results is of the same
    /// player and mode (each INJURY_RESULT the single step took reached this step too, and
    /// nothing but StepEndBlocking consumes it): the injury is replaced, and the status the
    /// single step gave it is held as this step's (its codes are the engine's ApothecaryStatus
    /// in the order this step keeps them: [`status`]). The regeneration mark is not this step's
    /// before its own pass, which sets it. With no result of the player, nothing changes.
    fn shared<R: Res + ?Sized>(e: &mut R, v: i32) -> Recv {
        use crate::steps::apothecary as ap;
        let Some(incoming) = Injury::unpack(v & ((1 << 27) - 1)) else {
            // (m37 r8, class a) Published by the fast core only (apothecary::share), packed.
            debug_assert!(false, "ApothecaryMultiple: a shared injury result that is not packed");
            return Recv::Unknown;
        };
        let Some(i) = (0..MAX).find(|&i| result(e, i).is_some_and(|r| r.defender == incoming.defender && r.mode == incoming.mode)) else {
            return Recv::Pass;
        };
        let Some(st) = status_of_single((v >> 27) as i16 & ap::ST_STATUS, incoming.request) else {
            // (class a) `apothecary::share` publishes the single step's own statuses only.
            debug_assert!(false, "ApothecaryMultiple: a shared status the single step does not hold");
            return Recv::Unknown;
        };
        put(e, i, incoming, st);
        Recv::Pass
    }

    /// (m37 r15) This step's status of a result whose status the single Apothecary step set
    /// (`single`, one of `apothecary::status`, with the result's request bit: the single step
    /// holds the pastries' answers as RESULT_CHOICE and DO_NOT_USE_APOTHECARY with the bit
    /// clear). `None`: not a status of the single step.
    pub fn status_of_single(single: i16, request: bool) -> Option<i16> {
        use crate::steps::apothecary::status as ap;
        Some(match single {
            ap::FRESH => status::FRESH,
            ap::WAIT_FOR_APOTHECARY_USE => status::WAIT_FOR_APOTHECARY_USE,
            ap::USE_APOTHECARY => status::USE_APOTHECARY,
            ap::DO_NOT_USE_APOTHECARY if request => status::DO_NOT_USE_APOTHECARY,
            ap::DO_NOT_USE_APOTHECARY => status::DO_NOT_USE_PASTRIES,
            ap::RESULT_CHOICE if request => status::RESULT_CHOICE,
            ap::RESULT_CHOICE => status::USE_PASTRIES,
            ap::WAIT_FOR_GETTING_EVEN => status::WAIT_FOR_GETTING_EVEN,
            ap::WAIT_FOR_IGOR_USE => status::WAIT_FOR_IGOR_USE,
            ap::WAIT_FOR_PASTRIES_USE => status::WAIT_FOR_PASTRIES_USE,
            _ => return None,
        })
    }

    /// Bits 11 to 14 of a result's high word: what the step made of its apothecary status (one
    /// of [`status`]).
    pub const ST_SHIFT: u8 = 11;
    /// Four bits (11 to 14) since m37 r12 (the pastries statuses); bit 15 of word 1 is
    /// [`ACTING`].
    pub const ST_MASK: i16 = 15 << ST_SHIFT;
    /// `Entry::phase` bit `PH_OFFER << i` (m37 r12): the open apothecaries dialog offers the
    /// Bretonnian Pastries for result `i` (the engine's `InjuryDescription.inducementType`,
    /// set when `knockoutReserveInducement` gave one). Set only while that dialog is open.
    pub const PH_OFFER: u8 = 8;
    const PH_OFFERS: u8 = 7 * PH_OFFER;
    /// `Entry::phase`: `regenerationFailedResults != null`, the regeneration pass has run (the
    /// JSON key `injuryResultsRegenerationFailed` is present).
    pub const PH_REGEN_DONE: u8 = 1;
    /// `Entry::phase`: the results are applied and the step waits in the keyword question of
    /// Getting Even (the engine's `injuryResults` is then empty, its getting-even list written
    /// as the entries of that empty list, its keyword map under index -1: the JSON shows no
    /// result, so the bridge compares none).
    pub const PH_KEYWORD_ASKED: u8 = 2;
    /// `Entry::phase` (m37 r12): the results are applied and the step waits in the RAISE_DEAD
    /// position question (`checkRaiseDead`) of its one dead player (all the step's results are
    /// of one team, so at most one team raises, the step's opponents: `deadResults` holds at
    /// most one player). The engine's JSON shows no result there (its `injuryResults` is empty
    /// and `injuryResultsDead` writes only the entries still in it); the step holds the
    /// keyword questions that come after it as [`PH_KEYWORD_ASKED`] would, or no result.
    pub const PH_RAISE_ASKED: u8 = 4;

    /// The team that raises in the position question: the step team's opponents (0 home).
    pub fn raising_team(pos: &Position, e: &Entry) -> usize {
        team_home(pos, e) as usize
    }

    /// The apothecary status of a result as the step changes it.
    pub mod status {
        /// As `handle_injury` left it: DO_REQUEST (`Injury::request`) or NO_APOTHECARY.
        pub const FRESH: i16 = 0;
        pub const WAIT_FOR_APOTHECARY_USE: i16 = 1;
        pub const USE_APOTHECARY: i16 = 2;
        pub const DO_NOT_USE_APOTHECARY: i16 = 3;
        pub const RESULT_CHOICE: i16 = 4;
        pub const WAIT_FOR_APOTHECARY_CHOICE: i16 = 5;
        /// The casualty regenerated (NO_APOTHECARY, the player a RESERVE): the engine keeps it
        /// in `regenerated_results`, written after the others.
        pub const REGENERATED: i16 = 6;
        /// After the results are applied: the serious injury whose player is asked which of
        /// several keywords to get even with (the engine's `gettingEvenResults`, whose step
        /// JSON shows none of it: [`PH_KEYWORD_ASKED`](super::PH_KEYWORD_ASKED)).
        pub const WAIT_FOR_GETTING_EVEN: i16 = 7;
        /// (m37 r12) The Bretonnian Pastries offered on their own in the apothecaries dialog
        /// (held with `Injury::request` set, as the engine's JSON reads back).
        pub const WAIT_FOR_PASTRIES_USE: i16 = 8;
        /// The pastries used and successful: the player a RESERVE (`request` clear).
        pub const USE_PASTRIES: i16 = 9;
        /// The pastries declined (`request` clear).
        pub const DO_NOT_USE_PASTRIES: i16 = 10;
        /// (m37 r15) Before the step starts only: the single Apothecary step above waits for
        /// the Igor of the shared result (`status_of_single`); it ends, sharing its last
        /// status, before this step runs.
        pub const WAIT_FOR_IGOR_USE: i16 = 11;
    }

    /// The status of result `i`.
    pub fn status_of<R: Res + ?Sized>(e: &R, i: usize) -> i16 {
        at(e, i).map_or(0, |(x, j)| (x.p[RESULTS + 2 * j + 1] & ST_MASK) >> ST_SHIFT)
    }

    /// Sets the status of result `i` (the loader's: the result as it is, the status bits
    /// or-ed in).
    pub fn or_status<R: Res + ?Sized>(e: &mut R, i: usize, st: i16) {
        if let Some((x, j)) = at_mut(e, i) {
            x.p[RESULTS + 2 * j + 1] |= st << ST_SHIFT;
        }
    }

    /// Writes result `i` with its status (the ACTING bit, or the regeneration mark, stays).
    fn put<R: Res + ?Sized>(e: &mut R, i: usize, injury: Injury, st: i16) {
        let [low, high] = injury.words();
        let Some((x, j)) = at_mut(e, i) else {
            debug_assert!(false, "ApothecaryMultiple: a result past the entry without a continuation");
            return;
        };
        x.p[RESULTS + 2 * j] = low;
        x.p[RESULTS + 2 * j + 1] = (x.p[RESULTS + 2 * j + 1] & ACTING) | high | st << ST_SHIFT;
    }

    /// Clears result `i` (its regeneration mark too).
    fn clear<R: Res + ?Sized>(e: &mut R, i: usize) {
        if i == 0 {
            let x = e.ent_mut();
            x.p[RESULTS] = 0;
            x.p[RESULTS + 1] &= ACTING;
            x.phase &= !PH_PRE0;
        } else if let Some((x, j)) = at_mut(e, i) {
            x.p[RESULTS + 2 * j] = 0;
            x.p[RESULTS + 2 * j + 1] = 0;
        }
    }

    /// `Entry::phase` (m37 r13): result 0 is still before regeneration (the engine's
    /// `InjuryResult::pre_regeneration`, after the pass: a failed Regeneration that a re-roll
    /// could still be offered for). Results 1 and 2 keep theirs in bit 15 of their high word
    /// ([`PRE_BIT`]; result 0's bit 15 is [`ACTING`]).
    pub const PH_PRE0: u8 = 64;
    /// Bit 15 of words 3 and 5: results 1 and 2 are before regeneration.
    pub const PRE_BIT: i16 = i16::MIN;

    /// Whether result `i` is still before regeneration (the pass has run; the mark is unset
    /// before it).
    pub fn pre<R: Res + ?Sized>(e: &R, i: usize) -> bool {
        if i == 0 {
            e.ent().phase & PH_PRE0 != 0
        } else {
            at(e, i).is_some_and(|(x, j)| x.p[RESULTS + 2 * j + 1] & PRE_BIT != 0)
        }
    }

    /// Sets the regeneration mark of result `i` (`passed_regeneration` clears it).
    pub fn set_pre<R: Res + ?Sized>(e: &mut R, i: usize, on: bool) {
        if i == 0 {
            let x = e.ent_mut();
            x.phase = if on { x.phase | PH_PRE0 } else { x.phase & !PH_PRE0 };
        } else if let Some((x, j)) = at_mut(e, i) {
            let w = &mut x.p[RESULTS + 2 * j + 1];
            *w = if on { *w | PRE_BIT } else { *w & !PRE_BIT };
        }
    }

    /// `injuryResults.remove(i)`: the results after it move up with their status and mark.
    fn remove<R: Res + ?Sized>(e: &mut R, i: usize) {
        for j in i..MAX - 1 {
            match result(e, j + 1) {
                Some(r) => {
                    let (st, p) = (status_of(e, j + 1), pre(e, j + 1));
                    clear(e, j);
                    put(e, j, r, st);
                    set_pre(e, j, p);
                }
                None => clear(e, j),
            }
        }
        clear(e, MAX - 1);
    }

    /// `regenerationReRollsAvailable(player)`: a Regeneration inducement with a use left
    /// (`apothecary::regeneration_inducement`), or a re-roll `find_re_roll_options(..,
    /// REGENERATION)` can actually use (the single step's terms: not
    /// `apothecary::failed_regeneration_passes`).
    fn re_rolls_available(pos: &Position, home: bool, player: Slot) -> bool {
        crate::steps::apothecary::regeneration_inducement(pos, home) != 0 || !crate::steps::apothecary::failed_regeneration_passes(pos, player)
    }

    /// The question a failed Regeneration puts to the coach (`ask_for_regeneration_re_rolls`).
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub enum RegenAsk {
        /// One player, with the team's Regeneration inducement (DialogUseInducement): the type
        /// (`init_inducement::ty`) and the result.
        Inducement(i16, usize),
        /// One player without one: the re-roll offer (`askForReRollIfAvailable(player,
        /// REGENERATION, 4)`), result `usize`.
        Offer(usize),
        /// Several (DialogReRollRegenerationMultiple): the inducement type, `ty::NONE` for none;
        /// the results asked about as bits.
        Several(i16, u8),
    }

    /// The results before regeneration whose player can still re-roll, as bits.
    fn regen_fails<R: Res + ?Sized>(pos: &Position, e: &R) -> u8 {
        if e.ent().phase & PH_REGEN_DONE == 0 {
            return 0;
        }
        let home = team_home(pos, e.ent());
        let mut bits = 0u8;
        for i in 0..MAX {
            if pre(e, i) && result(e, i).is_some_and(|r| re_rolls_available(pos, home, r.defender)) {
                bits |= 1 << i;
            }
        }
        bits
    }

    /// The open regeneration question, if the step waits in one (the regeneration pass has run
    /// and a failed Regeneration can still be re-rolled). Also read by the legal list.
    pub fn regen_question<R: Res + ?Sized>(pos: &Position, e: &R) -> Option<RegenAsk> {
        let bits = regen_fails(pos, e);
        let home = team_home(pos, e.ent());
        let ty = crate::steps::apothecary::regeneration_inducement(pos, home);
        match bits.count_ones() {
            0 => None,
            1 => {
                let i = bits.trailing_zeros() as usize;
                if ty != 0 {
                    return Some(RegenAsk::Inducement(ty, i));
                }
                let player = result(e, i)?.defender;
                crate::steps::apothecary::failed_regeneration_asks(pos, player).then_some(RegenAsk::Offer(i))
            }
            _ => Some(RegenAsk::Several(ty, bits)),
        }
    }

    /// `re_roll_regeneration(player, do_roll)`: the player's first result; rolled again (one
    /// **D6** when it is a casualty of a player who can roll to save from an injury, 4 or more:
    /// a RESERVE in his box, and the result leaves the list), else it has passed regeneration.
    fn re_roll<D: Dice>(ctx: &mut Ctx<D>, e: &mut W, player: Slot, do_roll: bool) -> Result<(), ()> {
        let Some(i) = (0..MAX).find(|&i| status_of(e, i) != status::REGENERATED && result(e, i).is_some_and(|r| r.defender == player)) else {
            return Ok(());
        };
        let casualty = result(e, i).is_some_and(|r| r.is_casualty());
        if do_roll
            && casualty
            && ctx.pos.players[player as usize].has_prop(prop::CAN_ROLL_TO_SAVE_FROM_INJURY)
            && crate::steps::apothecary::regeneration_roll(ctx, player, true)
        {
            if crate::injury::regenerate(&mut ctx.pos, &mut ctx.dice, player).is_err() {
                return Err(());
            }
            remove(e, i);
            return Ok(());
        }
        set_pre(e, i, false);
        Ok(())
    }

    /// Every result has passed regeneration (the decline).
    fn pass_all(e: &mut W) {
        for i in 0..MAX {
            set_pre(e, i, false);
        }
    }

    /// `use_one_of(t)` for a Regeneration inducement of the team (index `t`): a use spent when
    /// one is left (a Plague Doctor also spends a PLAGUE apothecary, `use_apothecary`); the
    /// REGENERATION bit goes with the last. Whether it was spent.
    fn use_regeneration_inducement(pos: &mut Position, t: usize, named: i16) -> bool {
        use crate::steps::init_inducement::ty;
        let td = &mut pos.turn[t];
        let left = if named == ty::MORTUARY_ASSISTANT { &mut td.mortuary_left } else { &mut td.plague_regen_left };
        if *left <= 0 {
            return false;
        }
        *left -= 1;
        if named == ty::PLAGUE_DOCTOR && td.plague_doctors > 0 {
            td.plague_doctors -= 1;
        }
        if td.mortuary_left <= 0 && td.plague_regen_left <= 0 {
            td.inducements &= !crate::state::ind::REGENERATION;
        }
        true
    }

    /// (m37 r13) CLIENT_USE_INDUCEMENT with no type or a REGENERATION type (the answer to the
    /// regeneration questions, :1195-1229): `a.b` = the player's slot + 1 re-rolls his
    /// Regeneration with the inducement (no type: the team re-roll, `use_reroll(TRR)`); no
    /// player, or one without a result here, declines every open re-roll. Then `execute_step`.
    /// Another type is not handled (the lists do not offer it).
    fn regen_inducement_answer<D: Dice>(ctx: &mut Ctx<D>, e: &mut W, a: &Action, fx: &mut Fx) -> Flow {
        use crate::steps::init_inducement::ty;
        if !matches!(a.a, ty::NONE | ty::MORTUARY_ASSISTANT | ty::PLAGUE_DOCTOR) {
            return Flow::Unported;
        }
        let player = if a.b >= 1 && (a.b as usize) <= SLOTS { (a.b - 1) as Slot } else { NO_SLOT };
        let held = player != NO_SLOT && (0..MAX).any(|i| status_of(e, i) != status::REGENERATED && result(e, i).is_some_and(|r| r.defender == player));
        if !held {
            pass_all(e);
            return execute(ctx, e, fx);
        }
        let do_roll = if a.a == ty::NONE {
            crate::reroll::use_team_held(&mut ctx.pos, &mut ctx.dice, player)
        } else {
            let t = !is_home_slot(player) as usize;
            let used = use_regeneration_inducement(&mut ctx.pos, t, a.a);
            if D::RECORDS && used {
                // `ReportInducement(the player's team, type, 1)`.
                use crate::state::ity;
                let kind = if a.a == ty::MORTUARY_ASSISTANT { ity::MORTUARY_ASSISTANT } else { ity::PLAGUE_DOCTOR };
                ctx.dice.report(crate::report::Rep::Inducement { team: t as u8, kind: kind as u8, value: 1 });
                // (F17.2 W2) The use in the team's set.
                crate::report::inducement(&mut ctx.dice, t == 0, kind, crate::report::ind_op::USE, 1, 0);
            }
            used
        };
        if re_roll(ctx, e, player, do_roll).is_err() {
            debug_assert!(false, "Two for One is refused at entry (entry::class_c)");
            return Flow::Unported;
        }
        execute(ctx, e, fx)
    }

    /// (m37 r13) The answers to the re-roll offer of one failed Regeneration
    /// (`regen_reroll_pending`, :1118-1170): CLIENT_USE_RE_ROLL accepted (the source the command
    /// names, else the team re-roll) or declined, CLIENT_USE_SKILL with a single-die re-roll
    /// skill (used: that skill is the source). With no offer open the re-roll answer changes
    /// nothing; the skill answer is not handled. Then `execute_step`.
    fn regen_offer_answer<D: Dice>(ctx: &mut Ctx<D>, e: &mut W, a: &Action, fx: &mut Fx) -> Flow {
        let pending = match regen_question(&ctx.pos, e) {
            Some(RegenAsk::Offer(i)) => result(e, i).map(|r| r.defender),
            _ => None,
        };
        let use_it = match a.kind {
            act::USE_RE_ROLL => true,
            act::DECLINE_RE_ROLL => false,
            _ => {
                let single = a.b >= 0
                    && (a.b as usize) < crate::enums::SkillId::COUNT
                    && crate::props::skill_props(crate::enums::SkillId::from_u8(a.b as u8)).has(prop::CAN_REROLL_SINGLE_DIE_ONCE_PER_PERIOD);
                if pending.is_none() || !single {
                    return Flow::Unported;
                }
                if a.a != 0 {
                    ctx.pos.g.named_re_roll = crate::reroll::named::skill(crate::enums::SkillId::from_u8(a.b as u8));
                }
                a.a != 0
            }
        };
        if let Some(player) = pending {
            let do_roll = use_it && crate::reroll::use_team_held(&mut ctx.pos, &mut ctx.dice, player);
            ctx.pos.g.named_re_roll = crate::reroll::named::NONE;
            if re_roll(ctx, e, player, do_roll).is_err() {
                debug_assert!(false, "Two for One is refused at entry (entry::class_c)");
                return Flow::Unported;
            }
        }
        execute(ctx, e, fx)
    }

    /// What of a step's results the engine reads: all of them once the step has started; before,
    /// only its own team's (`retain` at the start drops the others unread). The engine's
    /// holders of one result share it (`DriverStepStack::sync_injury_result`, by uid), so a
    /// step that has not started shows what the running step of the other team made of that
    /// team's results; the fast copy keeps them as they were published. The bridge compares
    /// this view.
    pub fn read_view<R: Res + Copy>(pos: &Position, e: &R) -> R {
        let mut v = *e;
        if e.ent().phase & PH_REGEN_DONE == 0 {
            let home = team_home(pos, e.ent());
            for i in 0..MAX {
                if result(e, i).is_some_and(|r| crate::board::is_home_slot(r.defender) != home) {
                    clear(&mut v, i);
                }
            }
        }
        v
    }

    /// Whether the step's team (the acting team's or the other's) is the home team (its coach
    /// answers the apothecaries dialog).
    pub fn team_home(pos: &Position, e: &Entry) -> bool {
        (e.p[RESULTS + 1] & ACTING != 0) == pos.g.home_playing
    }

    /// `remainingApos()`: the team's apothecaries and plague doctors.
    fn remaining(pos: &Position, home: bool) -> i32 {
        let t = &pos.turn[!home as usize];
        t.apothecaries as i32 + t.plague_doctors as i32
    }

    /// The first pass (`regenerationHandled`): the other team's results go (`retain`), each
    /// casualty of a player who can roll to save from an injury rolls Regeneration (one **D6**, 4
    /// or more: a RESERVE in his box), and the results are put in the engine's order: those that
    /// pass regeneration untouched, then those of the players who can roll, then the regenerated
    /// ones. (m37 r13) A failed roll that a re-roll or an inducement could be offered for
    /// (`regenerationReRollsAvailable`) stays before regeneration ([`pre`]): the question
    /// comes next ([`regen_question`]).
    fn regeneration<D: Dice>(ctx: &mut Ctx<D>, e: &mut W) -> bool {
        let home = team_home(&ctx.pos, e);
        // The team's results reported before their regeneration (skip CAS), `already_reported`
        // reset.
        if D::RECORDS {
            for i in 0..MAX {
                if let Some(r) = result(e, i).filter(|r| is_home_slot(r.defender) == home) {
                    ctx.dice.report(crate::report::Rep::Injury { injury: r, pre_regen: true, reset: true, skip: 0 });
                }
            }
        }
        let mut keep = [(Injury::FALL, 0i16); MAX];
        let mut groups = [[(Injury::FALL, 0i16); MAX]; 2];
        let mut pre_of = [[false; MAX]; 2];
        let mut counts = [0usize; 3];
        for i in 0..MAX {
            let Some(mut r) = result(e, i) else { continue };
            if is_home_slot(r.defender) != home {
                continue;
            }
            let pos = &ctx.pos;
            let can_regen = pos.players[r.defender as usize].has_prop(prop::CAN_ROLL_TO_SAVE_FROM_INJURY)
                && r.kind != kind::EAT_PLAYER
                && r.kind != kind::SABOTEUR;
            let g = can_regen as usize;
            if can_regen && r.is_casualty() {
                if crate::steps::apothecary::regeneration_roll(ctx, r.defender, false) {
                    if crate::injury::regenerate(&mut ctx.pos, &mut ctx.dice, r.defender).is_err() {
                        return false;
                    }
                    record_rolled(&mut ctx.dice, r);
                    r.base = crate::pstate::RESERVE;
                    r.request = false;
                    keep[counts[2]] = (r, status::REGENERATED);
                    counts[2] += 1;
                    continue;
                }
                pre_of[g][counts[g]] = re_rolls_available(&ctx.pos, home, r.defender);
            }
            groups[g][counts[g]] = (r, status_of(e, i));
            counts[g] += 1;
        }
        for i in 0..MAX {
            clear(e, i);
        }
        let mut at = 0;
        for (g, list) in [&groups[0][..counts[0]], &groups[1][..counts[1]], &keep[..counts[2]]].into_iter().enumerate() {
            for (k, &(r, st)) in list.iter().enumerate() {
                put(e, at, r, st);
                set_pre(e, at, g < 2 && pre_of[g.min(1)][k]);
                at += 1;
            }
        }
        e.phase |= PH_REGEN_DONE;
        true
    }

    /// `knocked_out_into_reserves(i)`: the pastries put result `i`'s player in the reserves
    /// (the engine's `knockout_reserve_players`: a successful roll makes the result a RESERVE
    /// with the status USE_PASTRIES, which no later command changes).
    pub(crate) fn reserved<R: Res + ?Sized>(e: &R, i: usize) -> bool {
        let Some(d) = result(e, i).map(|r| r.defender) else { return false };
        (0..MAX).any(|j| status_of(e, j) == status::USE_PASTRIES && result(e, j).is_some_and(|r| r.defender == d && r.base == crate::pstate::RESERVE))
    }

    /// `can_be_moved_to_reserves(i)` (:252-267): none of the player's results is in a
    /// pastries status or was treated by the apothecary, and no other of his results (not
    /// taken out by the pastries) is a casualty. The regenerated results are not in the
    /// engine's list.
    fn can_be_moved<R: Res + ?Sized>(e: &R, i: usize) -> bool {
        let Some(d) = result(e, i).map(|r| r.defender) else { return false };
        !(0..MAX).any(|j| {
            let st = status_of(e, j);
            st != status::REGENERATED
                && result(e, j).is_some_and(|r| {
                    r.defender == d
                        && (matches!(
                            st,
                            status::WAIT_FOR_PASTRIES_USE
                                | status::DO_NOT_USE_PASTRIES
                                | status::USE_PASTRIES
                                | status::USE_APOTHECARY
                                | status::WAIT_FOR_APOTHECARY_CHOICE
                                | status::RESULT_CHOICE
                        ) || (j != i && !reserved(e, j) && r.is_casualty()))
                })
        })
    }

    /// `knockout_reserve_inducement(i, defenders)` (:229-236): the pastries are offered for
    /// result `i` when it is a knock-out, the team has a use left, the player can be moved to
    /// the reserves and was not offered them in this dialog yet (`offered`, filled here).
    fn offer_pastries(pos: &Position, e: &W, i: usize, offered: &mut [Slot; MAX]) -> bool {
        let Some(r) = result(e, i) else { return false };
        if !knockout_reserve_on_offer(pos, r) || !can_be_moved(e, i) || offered.contains(&r.defender) {
            return false;
        }
        if let Some(s) = offered.iter_mut().find(|s| **s == NO_SLOT) {
            *s = r.defender;
        }
        true
    }

    /// `add_knockout_reserve_offers(no_apothecary)` (:238-250): the pastries on their own for
    /// each knocked-out player of the NO_APOTHECARY group. Whether one was offered.
    fn offer_alone(pos: &Position, e: &mut W, no_apothecary: &[bool; MAX], offered: &mut [Slot; MAX]) -> bool {
        let mut any = false;
        for i in 0..MAX {
            if no_apothecary[i] && offer_pastries(pos, e, i, offered) {
                let Some(r) = result(e, i) else { continue };
                put(e, i, Injury { request: true, ..r }, status::WAIT_FOR_PASTRIES_USE);
                set_offered(e, i);
                any = true;
            }
        }
        any
    }

    /// `resetOffer` of every result but `answered`: WAIT_FOR_APOTHECARY_USE back to DO_REQUEST,
    /// WAIT_FOR_PASTRIES_USE to NO_APOTHECARY.
    fn reset_offers(e: &mut W, answered: Option<usize>) {
        for i in 0..MAX {
            if Some(i) == answered {
                continue;
            }
            let Some(r) = result(e, i) else { continue };
            match status_of(e, i) {
                status::WAIT_FOR_APOTHECARY_USE => put(e, i, Injury { request: true, ..r }, status::FRESH),
                status::WAIT_FOR_PASTRIES_USE => put(e, i, Injury { request: false, ..r }, status::FRESH),
                _ => {}
            }
        }
    }

    /// (m37 r12) CLIENT_USE_INDUCEMENT with the pastries in the apothecaries dialog (:1171-1186,
    /// `knockout_reserve_service::use_inducement`), `a.b` the player's slot + 1: the result the
    /// dialog offered them for (the player's first knock-out waiting there, not in the
    /// reserves) is answered; the other offers are put back, its own too; a use is spent and a
    /// **D6** rolled: 2 or more makes it a RESERVE (USE_PASTRIES). Then `execute_step`. Another
    /// answer (another player, no offer) leaves the dialog up, unchanged.
    fn pastries_answer<D: Dice>(ctx: &mut Ctx<D>, e: &mut W, a: &Action, fx: &mut Fx) -> Flow {
        use crate::steps::init_inducement::ty;
        if a.a != ty::BRETONNIAN_PASTRIES || a.b < 1 || e.phase & PH_REGEN_DONE == 0 {
            return Flow::Continue;
        }
        let player = (a.b - 1) as Slot;
        let offered = (0..MAX).any(|i| offered(e, i) && result(e, i).is_some_and(|r| r.defender == player));
        let answered = (0..MAX).find(|&i| {
            result(e, i).is_some_and(|r| r.defender == player && r.base == crate::pstate::KNOCKED_OUT)
                && !reserved(e, i)
                && matches!(status_of(e, i), status::WAIT_FOR_PASTRIES_USE | status::WAIT_FOR_APOTHECARY_USE)
        });
        let (true, Some(i)) = (offered, answered) else { return Flow::Continue };
        reset_offers(e, None);
        // (`answered` found a result there.)
        let Some(mut r) = result(e, i) else { return gap() };
        let team = !is_home_slot(player) as usize;
        let td = &mut ctx.pos.turn[team];
        if td.inducements & crate::state::ind::KNOCKOUT_RESERVE != 0 {
            td.pastries_left = (td.pastries_left - 1).max(0);
            if td.pastries_left == 0 {
                td.inducements &= !crate::state::ind::KNOCKOUT_RESERVE;
            }
            if D::RECORDS {
                ctx.dice.report(crate::report::Rep::Inducement { team: team as u8, kind: crate::state::ity::BRETONNIAN_PASTRIES as u8, value: 1 });
                // (F17.2 W2) The use in the team's set.
                crate::report::inducement(&mut ctx.dice, team == 0, crate::state::ity::BRETONNIAN_PASTRIES, crate::report::ind_op::USE, 1, 0);
            }
            let roll = ctx.dice.d6(RollKind::Other);
            if D::RECORDS {
                ctx.dice.report(crate::report::Rep::BretonnianPastriesRoll { slot: player, roll: roll as i8 });
            }
            if roll >= 2 {
                record_rolled(&mut ctx.dice, r);
                r.base = crate::pstate::RESERVE;
                r.request = false;
                put(e, i, r, status::USE_PASTRIES);
            }
        }
        execute(ctx, e, fx)
    }

    /// (F17.2 W2) `InjuryResult::apply_to_with_stats` of the result `r` (stats on:
    /// APOTHECARY_MULTIPLE_UPDATES_STATS at the newest revision) for the host carry, before
    /// `apply`; `choice` the status RESULT_CHOICE. The send-to-box turn is the acting team's, as
    /// StepApothecary's.
    fn record_apply<D: Dice>(pos: &Position, dice: &mut D, r: Injury, choice: bool) {
        if D::RECORDS {
            let team = if crate::injury::is_bomb_turn(pos.g.turn_mode) && pos.g.original_bombardier != NO_SLOT {
                !is_home_slot(pos.g.original_bombardier)
            } else {
                !pos.g.home_playing
            };
            let (turn, half) = (pos.turn[team as usize].turn_nr, pos.g.half);
            dice.report(crate::report::Rep::Res(crate::report::Res::Injury { injury: r, rolled: r.base, choice, turn, half, multi: true }));
        }
    }

    /// (F17.2 W2) The results are applied: the host carry drops the rolled states left.
    fn record_done<D: Dice>(dice: &mut D) {
        if D::RECORDS {
            dice.report(crate::report::Rep::Res(crate::report::Res::RolledDone));
        }
    }

    /// `TurnData::use_apothecary(TEAM)`.
    fn use_team_apothecary(pos: &mut Position, home: bool) {
        let t = &mut pos.turn[!home as usize];
        if t.apothecaries <= t.wandering_apothecaries && t.wandering_apothecaries > 0 {
            t.wandering_apothecaries -= 1;
        }
        if t.apothecaries > 0 {
            t.apothecaries -= 1;
        }
    }

    pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
        let mut w = W::of(e, fx.conts());
        let flow = execute(ctx, &mut w, fx);
        w.put_back(e, fx);
        flow
    }

    /// (m37 r15) [`command`] on the entry with its continuation ([`W`]).
    pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
        let mut w = W::of(e, fx.conts());
        let flow = command_w(ctx, &mut w, a, fx);
        w.put_back(e, fx);
        flow
    }

    /// `handle_command`: CLIENT_USE_APOTHECARY (the named player's casualty waiting in the
    /// dialog uses the team's apothecary when one is left, or not; the others waiting are asked
    /// again; at the choice between two casualty results a decline keeps the first), the
    /// dialog's decline (`Action::Acknowledge`: every casualty waiting goes without). Any other
    /// command is not ported (the regeneration re-roll answers and the inducements: no such
    /// offer is made here; the position answer: the step hands back before). The keyword
    /// answer: [`keyword_answer`].
    fn command_w<D: Dice>(ctx: &mut Ctx<D>, e: &mut W, a: &Action, fx: &mut Fx) -> Flow {
        // In the keyword question only its answer is ported (any other command runs the
        // engine's step again on its emptied list).
        if e.phase & PH_RAISE_ASKED != 0 {
            return position_answer(ctx, e, a);
        }
        if e.phase & PH_KEYWORD_ASKED != 0 {
            return if a.kind == act::KEYWORD_SELECTION { keyword_answer(ctx, e, a, fx) } else { Flow::Unported };
        }
        let home = team_home(&ctx.pos, e);
        match a.kind {
            act::USE_APOTHECARY => {
                let player = a.a;
                let use_it = a.b & 1 != 0;
                let choice = (0..MAX).filter(|&i| status_of(e, i) == status::WAIT_FOR_APOTHECARY_CHOICE).find(|&i| result(e, i).is_some_and(|r| r.defender as i16 == player));
                if let (Some(i), false) = (choice, use_it) {
                    let r = result(e, i).unwrap_or(Injury::FALL);
                    put(e, i, r, status::RESULT_CHOICE);
                } else {
                    let left = remaining(&ctx.pos, home);
                    let mut used = false;
                    for i in 0..MAX {
                        let Some(r) = result(e, i) else { continue };
                        if status_of(e, i) == status::WAIT_FOR_APOTHECARY_USE && r.defender as i16 == player && !used {
                            let st = if use_it && left > 0 {
                                used = true;
                                status::USE_APOTHECARY
                            } else {
                                status::DO_NOT_USE_APOTHECARY
                            };
                            put(e, i, r, st);
                        }
                    }
                    if used {
                        use_team_apothecary(&mut ctx.pos, home);
                    }
                    // `resetUnansweredOffers(null)` (BRETONNIAN_PASTRIES): the others waiting
                    // are asked again, a pastries offer on its own goes back too.
                    reset_offers(e, None);
                }
            }
            act::ACKNOWLEDGE => {
                for i in 0..MAX {
                    if let Some(r) = result(e, i) {
                        match status_of(e, i) {
                            status::WAIT_FOR_APOTHECARY_USE => put(e, i, r, status::DO_NOT_USE_APOTHECARY),
                            // (m37 r12) The pastries offered on their own are declined too.
                            status::WAIT_FOR_PASTRIES_USE => put(e, i, Injury { request: false, ..r }, status::DO_NOT_USE_PASTRIES),
                            _ => {}
                        }
                    }
                }
            }
            // (m37 r12) The pastries for a knock-out offered in the dialog; another inducement
            // (the regeneration re-roll's, never offered here) is not ported.
            act::USE_INDUCEMENT if a.a == crate::steps::init_inducement::ty::BRETONNIAN_PASTRIES => {
                return pastries_answer(ctx, e, a, fx);
            }
            // (m37 r13) The regeneration questions' answers.
            act::USE_INDUCEMENT => return regen_inducement_answer(ctx, e, a, fx),
            act::USE_RE_ROLL | act::DECLINE_RE_ROLL | act::USE_SKILL => return regen_offer_answer(ctx, e, a, fx),
            _ => return Flow::Unported,
        }
        execute(ctx, e, fx)
    }

    /// (m37 r8, class a) A gap among the first n results (see `execute`): never.
    #[cold]
    fn gap() -> Flow {
        debug_assert!(false, "ApothecaryMultiple: a gap among the results");
        Flow::Unported
    }

    /// `execute_step`.
    fn execute<D: Dice>(ctx: &mut Ctx<D>, e: &mut W, fx: &mut Fx) -> Flow {
        // (m37 r13) Run again after the pass, the step goes on at once when its working list is
        // empty (`injury_results.is_empty()` comes first; the regenerated results are kept
        // apart and are then not applied): a re-rolled Regeneration took the last one out.
        if e.phase & PH_REGEN_DONE != 0
            && !(0..MAX).any(|i| result(e, i).is_some() && status_of(e, i) != status::REGENERATED)
        {
            record_done(&mut ctx.dice);
            return Flow::Next;
        }
        // `UtilServerDialog.hideDialog` once the working list is known not to be empty (the
        // first run: any result; a later run: the check above).
        if D::RECORDS && (0..MAX).any(|i| result(e, i).is_some()) {
            crate::report::hide_dialog(&mut ctx.dice);
        }
        if e.phase & PH_REGEN_DONE == 0 && !regeneration(ctx, e) {
            // (m37 r13, class c) Only `injury::regenerate`'s partner refusal is left.
            debug_assert!(false, "Two for One is refused at entry (entry::class_c)");
            return Flow::Unported;
        }
        let home = team_home(&ctx.pos, e);
        let n = (0..MAX).filter(|&i| result(e, i).is_some()).count();
        if n == 0 {
            return Flow::Next;
        }
        // (m37 r8, class a) The results lie in words 0 to n-1 without a gap from here on: the
        // regeneration pass puts them so (`put` from 0), and nothing after it clears one but
        // `keep_keyword_questions`, which puts the rest from 0 again; each was put from an
        // `Injury`, so `result` reads it back. Debug-asserted at each read below.
        if (0..n).any(|i| result(e, i).is_none()) {
            return gap();
        }
        // (m37 r13) `regenerationHandled()`: a failed Regeneration that can still be re-rolled
        // is put to the coach first. One player without an inducement whose re-roll offer is
        // not raised has passed regeneration (each of his results).
        let fails = regen_fails(&ctx.pos, e);
        if fails.count_ones() == 1 && crate::steps::apothecary::regeneration_inducement(&ctx.pos, home) == 0 {
            let i = fails.trailing_zeros() as usize;
            let Some(player) = result(e, i).map(|r| r.defender) else { return gap() };
            if !crate::steps::apothecary::failed_regeneration_asks(&ctx.pos, player) {
                for k in 0..n {
                    if result(e, k).is_some_and(|r| r.defender == player) {
                        set_pre(e, k, false);
                    }
                }
            }
        }
        if let Some(q) = regen_question(&ctx.pos, e) {
            // `ask_for_regeneration_re_rolls`' dialogs: the timer stops when the coach asked is
            // the opponent's; the single re-roll offer is the player's re-roll dialog.
            if D::RECORDS {
                let opponent_asked = home != ctx.pos.g.home_playing;
                match q {
                    RegenAsk::Inducement(..) => {
                        crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::USE_INDUCEMENT, opponent_asked);
                    }
                    RegenAsk::Offer(i) => {
                        let player = result(e, i).map_or(NO_SLOT, |r| r.defender);
                        crate::report::show_re_roll_dialog(&mut ctx.dice, &ctx.pos, player);
                    }
                    RegenAsk::Several(..) => {
                        crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::RE_ROLL_REGENERATION_MULTIPLE, opponent_asked);
                    }
                }
            }
            return Flow::Continue;
        }
        // The results that went on reported after their regeneration (the cas part; the
        // recorder keeps `already_reported`, so a later run of this step adds none).
        if D::RECORDS {
            for i in 0..n {
                if let Some(r) = result(e, i).filter(|_| status_of(e, i) != status::REGENERATED) {
                    ctx.dice.report(crate::report::Rep::Injury { injury: r, pre_regen: false, reset: false, skip: 0 });
                }
            }
        }
        // (m37 r12) The Bretonnian Pastries (BRETONNIAN_PASTRIES, step_apothecary_multiple.rs
        // :470-528): the groups leave out the players the pastries put in the reserves; a
        // knocked-out player of the DO_REQUEST group is offered them in the dialog (with the
        // apothecary, or on their own); the NO_APOTHECARY group (taken now, before the statuses
        // change) on their own whenever the dialog is shown, and after the apothecaries are
        // rolled. Each player once per dialog. The offers are marked while the dialog is open.
        clear_offers(e);
        let mut no_apothecary = [false; MAX];
        for (i, slot) in no_apothecary.iter_mut().enumerate().take(n) {
            *slot = status_of(e, i) == status::FRESH && result(e, i).is_some_and(|r| !r.request) && !reserved(e, i);
        }
        let mut offered = [NO_SLOT; MAX];
        // The DO_REQUEST group: every casualty the team can still patch up waits in one dialog.
        let left = remaining(&ctx.pos, home);
        let mut asked = false;
        for i in 0..n {
            let Some(r) = result(e, i) else { return gap() };
            if status_of(e, i) != status::FRESH || !r.request || reserved(e, i) {
                continue;
            }
            let pastries = offer_pastries(&ctx.pos, e, i, &mut offered);
            if left > 0 && !crate::injury::is_zapped(&ctx.pos, r.defender) {
                put(e, i, r, status::WAIT_FOR_APOTHECARY_USE);
                asked = true;
            } else if pastries {
                put(e, i, Injury { request: true, ..r }, status::WAIT_FOR_PASTRIES_USE);
                asked = true;
            } else {
                put(e, i, r, status::DO_NOT_USE_APOTHECARY);
            }
            if pastries {
                set_offered(e, i);
            }
        }
        if asked {
            offer_alone(&ctx.pos, e, &no_apothecary, &mut offered);
            // `show_apothecaries_dialog`: DialogUseApothecariesParameter, the timer stopped.
            if D::RECORDS {
                crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::USE_APOTHECARIES, true);
            }
            return Flow::Continue;
        }
        // The USE_APOTHECARY group: `roll_apothecary` each; a new casualty result the coach may
        // prefer waits for his choice.
        for i in 0..n {
            let Some(mut r) = result(e, i) else { return gap() };
            if status_of(e, i) != status::USE_APOTHECARY || reserved(e, i) {
                continue;
            }
            let first = r.base;
            if first != crate::pstate::BADLY_HURT && first != crate::pstate::KNOCKED_OUT {
                let d16 = ctx.dice.die(16, RollKind::Casualty);
                let lasting = ctx.dice.d6(RollKind::Casualty);
                crate::steps::apothecary::report_apothecary_roll(ctx, r.defender, d16, lasting);
                if d16 + crate::injury::casualty_modifier(&ctx.pos.players[r.defender as usize]) >= 9 {
                    put(e, i, r, status::WAIT_FOR_APOTHECARY_CHOICE);
                    // DialogApothecaryChoiceParameter, the timer stopped.
                    if D::RECORDS {
                        crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::APOTHECARY_CHOICE, true);
                    }
                    return Flow::Continue;
                }
            }
            let ko_into_stun = !matches!(r.kind, kind::CROWD_PUSH | kind::TRAP_DOOR_FALL);
            record_rolled(&mut ctx.dice, r);
            r.base = if first == crate::pstate::KNOCKED_OUT && ko_into_stun { crate::pstate::STUNNED } else { crate::pstate::RESERVE };
            if D::RECORDS {
                ctx.dice.report(crate::report::Rep::ApothecaryChoice { slot: r.defender, state: r.base });
            }
            put(e, i, r, status::RESULT_CHOICE);
        }
        if (0..n).any(|i| status_of(e, i) == status::WAIT_FOR_APOTHECARY_CHOICE) {
            return Flow::Continue;
        }
        // (m37 r12) Once the chosen apothecaries are rolled, the knocked-out players left are
        // offered the pastries on their own (:546-553).
        if offer_alone(&ctx.pos, e, &no_apothecary, &mut offered) {
            // `show_apothecaries_dialog` with the pastries alone, the timer stopped.
            if D::RECORDS {
                crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::USE_APOTHECARIES, true);
            }
            return Flow::Continue;
        }
        // (m37 r12) In a double attacker down with every result treated by the apothecary or
        // taken out by successful pastries, the successful pastries decide: only that result
        // is applied, and nothing is left for Getting Even or Raise Dead (:555-573).
        // (Two results with the regenerated ones; those are neither checked nor applied.)
        if n == 2 && e.p[RESULTS + 1] & ACTING != 0 {
            let settled = (0..n)
                .filter(|&i| status_of(e, i) != status::REGENERATED)
                .all(|i| reserved(e, i) || status_of(e, i) == status::RESULT_CHOICE);
            let successful = (0..n).find(|&i| status_of(e, i) == status::USE_PASTRIES && result(e, i).is_some_and(|r| r.base == crate::pstate::RESERVE));
            if let (true, Some(k)) = (settled, successful) {
                let Some(r) = result(e, k) else { return gap() };
                record_apply(&ctx.pos, &mut ctx.dice, r, false);
                if apply(&mut ctx.pos, &mut ctx.dice, r).is_err() {
                    debug_assert!(false, "ApothecaryMultiple: Two for One is refused at entry (entry::class_c)");
                    return Flow::Unported;
                }
                record_done(&mut ctx.dice);
                for i in 0..MAX {
                    clear(e, i);
                }
                return Flow::Next;
            }
        }
        let pos = &mut ctx.pos;
        let mut list = [Injury::FALL; MAX];
        let mut applied = [false; MAX];
        let mut choice = [false; MAX];
        let mut regenerated = [Injury::FALL; MAX];
        let (mut nl, mut nr) = (0, 0);
        for i in 0..n {
            let Some(r) = result(e, i) else { return gap() };
            if status_of(e, i) == status::REGENERATED {
                regenerated[nr] = r;
                nr += 1;
            } else {
                // The final statuses are applied (:579-583): NO_APOTHECARY, DO_NOT_USE,
                // RESULT_CHOICE and the two pastries answers; a DO_REQUEST result of a player
                // the pastries put in the reserves (left out of the groups) is not.
                applied[nl] = match status_of(e, i) {
                    status::FRESH => !r.request,
                    s => matches!(s, status::DO_NOT_USE_APOTHECARY | status::RESULT_CHOICE | status::USE_PASTRIES | status::DO_NOT_USE_PASTRIES),
                };
                // (F17.2 W2) For the host carry only (optimised away when not recording).
                choice[nl] = D::RECORDS && status_of(e, i) == status::RESULT_CHOICE;
                list[nl] = r;
                nl += 1;
            }
        }
        let list = &list[..nl];
        // The regenerated results first: all of them, but in a double attacker down (two
        // results of the acting team) only the first, and only when nothing else is left and
        // both are reserves.
        let double = nl + nr == 2 && (e.p[RESULTS + 1] & ACTING != 0);
        // `injury::apply` refuses only the partner of Two for One (a bb2020 star skill).
        let regenerated_applied = if !double { &regenerated[..nr] } else if nl == 0 && nr > 0 { &regenerated[..1] } else { &[] };
        for r in regenerated_applied {
            record_apply(pos, &mut ctx.dice, *r, false);
            if apply(pos, &mut ctx.dice, *r).is_err() {
                debug_assert!(false, "ApothecaryMultiple: Two for One is refused at entry (entry::class_c)");
                return Flow::Unported;
            }
        }
        for ((r, _), c) in list.iter().zip(applied).zip(choice).filter(|((_, a), _)| *a) {
            record_apply(pos, &mut ctx.dice, *r, c);
            if apply(pos, &mut ctx.dice, *r).is_err() {
                debug_assert!(false, "ApothecaryMultiple: Two for One is refused at entry (entry::class_c)");
                return Flow::Unported;
            }
        }
        record_done(&mut ctx.dice);
        // The engine's double-attacker branch (step_apothecary_multiple.rs:623-657: PRONE, the
        // serious injury reset, the failed regenerations applied again) runs when exactly two
        // results are left unapplied, both of one player, AND `regenerationFailedResults` is not
        // empty. The live engine step empties that list on its first call (:402 drains the
        // results, :446 fills the list, :451-452 swaps it with the empty results; no other
        // write but `init_json_fields` :999), and the entry refuses a step JSON that holds one
        // (`ApothecaryMultiple.injuryResultsRegenerationFailed is set`): the branch cannot run
        // here (`docs/fast/F17_2_MODEL_VIEW.md` 8.1). Its first two conditions are counted.
        if D::RECORDS {
            let mut left = [NO_SLOT; MAX];
            let mut nleft = 0;
            for (r, _) in list.iter().zip(applied).filter(|(_, a)| !*a) {
                left[nleft] = r.defender;
                nleft += 1;
            }
            let pair_left = nleft == 2 && left[0] == left[1];
            let regen = list.iter().chain(&regenerated[..nr]).any(|r| pos.players[r.defender as usize].has_prop(prop::CAN_ROLL_TO_SAVE_FROM_INJURY));
            ctx.dice.report(crate::report::Rep::Res(crate::report::Res::MultipleEnd { double, regen, pair_left }));
        }
        // Getting Even: a serious injury by an attacker whose position carries keywords the
        // defender can get even with.
        let mut even = [(NO_SLOT, 0u64, NO_SLOT); MAX];
        let mut ne = 0;
        if pos.g.options & opt::ENABLE_GETTING_EVEN != 0 {
            for r in list {
                if r.base != SERIOUS_INJURY || r.attacker == NO_SLOT {
                    continue;
                }
                let offered = pos.players[r.attacker as usize].get_even;
                if offered & keyword::UNHELD != 0 {
                    debug_assert!(false, "ApothecaryMultiple: a keyword that is not held is refused at entry (entry::class_c)");
                    return Flow::Unported;
                }
                let left = offered & !pos.players[r.defender as usize].hates & !pos.g.overlay.hated(r.defender);
                if left != 0 {
                    even[ne] = (r.defender, left, r.attacker);
                    ne += 1;
                }
            }
        }
        // A dead player gets no Getting Even; the first one per raising team that team can raise
        // is raised.
        let mut dead = [(NO_SLOT, 0usize); 2];
        let mut nd = 0;
        for r in list {
            if r.base != RIP {
                continue;
            }
            for g in even[..ne].iter_mut() {
                if g.0 == r.defender {
                    g.1 = 0;
                }
            }
            let raising = is_home_slot(r.defender) as usize;
            if (can_raise_dead(pos, raising, r.defender) || can_raise_infected(pos, raising, r.attacker, r.defender))
                && !dead[..nd].iter().any(|d| d.1 == raising)
            {
                dead[nd] = (r.defender, raising);
                nd += 1;
            }
        }
        // (m37 r12) The engine keeps `gettingEvenResults` as a list of players (one entry per
        // serious injury, so a player hurt twice, the attacker of two Both Downs, is in it
        // twice) and `availableKeywordsMap` keyed by player (the last of his results decides
        // the keywords of every entry of his). Each entry with one keyword pushes its own
        // GettingEven sequence (the loop walks a copy of the list), in the list's order; each
        // entry with several waits in the keyword question.
        let mut asked = 0usize;
        for k in 0..ne {
            let defender = even[k].0;
            let last = (k..ne).rev().find(|&j| even[j].0 == defender).unwrap_or(k);
            let (_, keywords, attacker) = even[last];
            match keywords.count_ones() {
                0 => {}
                1 => {
                    fx.push(&[crate::steps::getting_even::entry(defender, keywords.trailing_zeros() as u8)]);
                }
                // The keyword question (`checkGettingEven`), after the raise below: the result
                // waits as WAIT_FOR_GETTING_EVEN, with the attacker whose keywords the map
                // holds.
                _ => {
                    let nth = even[..k].iter().filter(|g| g.0 == defender).count();
                    let Some(i) = (0..n)
                        .filter(|&i| status_of(e, i) != status::REGENERATED && result(e, i).is_some_and(|r| r.defender == defender && r.base == SERIOUS_INJURY))
                        .nth(nth)
                    else {
                        // (m37 r8, class a) `even` is made from those very results (`list`: the
                        // ones not regenerated, a serious injury each), in their order.
                        debug_assert!(false, "ApothecaryMultiple: a Getting Even player without his serious injury");
                        return Flow::Unported;
                    };
                    let r = result(e, i).unwrap_or(Injury::FALL);
                    put(e, i, Injury { attacker, ..r }, status::WAIT_FOR_GETTING_EVEN);
                    asked += 1;
                }
            }
        }
        let mut raise_asked = false;
        for &(_, raising) in &dead[..nd] {
            let r = pos.players.raise();
            if !r.held[raising] {
                // A raise whose candidates the table does not hold. (m37 r14) Since
                // RAISE_CANDIDATES 5 every roster's positions fit; left: a candidate's custom
                // keyword no player of the match carries (the slot map holds the match's only;
                // `runner::tests::some_raise_candidates_have_custom_keywords`), or a full team.
                debug_assert!(false, "a team that can raise without held candidates is refused at entry (entry::class_c)");
                return Flow::Unported;
            }
            match r.n[raising] {
                0 => {}
                1 => {
                    if !raise_player(pos, &mut ctx.dice, raising, 0) {
                        // (m37 r12, class a) The table's candidate goes into the slot after the
                        // team's players, which stays free (as apothecary.rs).
                        debug_assert!(false, "ApothecaryMultiple: the raise slot is taken");
                        return Flow::Unported;
                    }
                }
                // (m37 r12) The position question (`checkRaiseDead`): asked before the keyword
                // questions; the coach of the raising team answers.
                _ => {
                    raise_asked = true;
                }
            }
        }
        if raise_asked && asked == 0 {
            for i in 0..MAX {
                clear(e, i);
            }
        }
        if raise_asked {
            e.phase |= PH_RAISE_ASKED;
            // `checkRaiseDead`'s DialogSelectPositionParameter (`show_raise_dead_dialog`, the
            // timer stopped), asked before the keyword questions.
            if D::RECORDS {
                crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::SELECT_POSITION, true);
            }
        }
        if asked > 0 {
            keep_keyword_questions(e);
            // The attacker as the question reads him: the first player of his team who offers
            // the same keywords (`offered_attacker`).
            for i in 0..MAX {
                if let Some(r) = result(e, i) {
                    let keywords = offered_to(pos, r.attacker, r.defender);
                    let Some(a) = offered_attacker(pos, r.defender, keywords) else {
                        // (m37 r8, class a) The result's own attacker, an opponent of the
                        // defender (a block's two sides) with held keywords (UNHELD turned away
                        // above), offers these keywords: the search finds him or one before him.
                        debug_assert!(false, "ApothecaryMultiple: nobody offers the keywords of the question");
                        return Flow::Unported;
                    };
                    put(e, i, keyword_result(r.defender, a), status::WAIT_FOR_GETTING_EVEN);
                }
            }
            e.phase |= PH_KEYWORD_ASKED;
            if !raise_asked {
                show_keyword_question(pos, &mut ctx.dice, e);
            }
            return Flow::Continue;
        }
        if raise_asked {
            return Flow::Continue;
        }
        Flow::Next
    }

    /// (m37 r12) CLIENT_POSITION_SELECTION in the position question (`a` the candidate, `b`
    /// 1 for the home team, as the single step's): the dead player raised as that position
    /// by the raising team, then the keyword questions (`checkRaiseDead` → `checkGettingEven`)
    /// or the next step. Any other answer there (the engine runs the step again on its
    /// emptied lists, or takes a position of another team) is not ported.
    fn position_answer<D: Dice>(ctx: &mut Ctx<D>, e: &mut W, a: &Action) -> Flow {
        let t = raising_team(&ctx.pos, e);
        let n = ctx.pos.players.raise().n[t] as i16;
        // CLIENT_POSITION_SELECTION hides the dialog first.
        if D::RECORDS && a.kind == act::POSITION_SELECTION {
            crate::report::hide_dialog(&mut ctx.dice);
        }
        if a.kind != act::POSITION_SELECTION || a.b != (t == 0) as i16 || !(0..n).contains(&a.a) || !raise_player(&mut ctx.pos, &mut ctx.dice, t, a.a as usize) {
            return Flow::Unported;
        }
        e.phase &= !PH_RAISE_ASKED;
        if e.phase & PH_KEYWORD_ASKED != 0 {
            // `checkRaiseDead` → `checkGettingEven`.
            show_keyword_question(&ctx.pos, &mut ctx.dice, e);
            Flow::Continue
        } else {
            Flow::Next
        }
    }

    /// The results as the engine holds them in the keyword question (`injuryResults` emptied,
    /// `gettingEvenResults` the waiting players): only the results waiting as
    /// WAIT_FOR_GETTING_EVEN, in their order, each as [`keyword_result`] of its player and
    /// attacker (the rest of the result is read no more).
    fn keep_keyword_questions(e: &mut W) {
        let mut waiting = [(NO_SLOT, NO_SLOT); MAX];
        let mut n = 0;
        for i in 0..MAX {
            if status_of(e, i) == status::WAIT_FOR_GETTING_EVEN {
                if let Some(r) = result(e, i) {
                    waiting[n] = (r.defender, r.attacker);
                    n += 1;
                }
            }
        }
        for i in 0..MAX {
            clear(e, i);
        }
        for (i, &(defender, attacker)) in waiting[..n].iter().enumerate() {
            put(e, i, keyword_result(defender, attacker), status::WAIT_FOR_GETTING_EVEN);
        }
    }

    /// (F17.2 W2) `checkGettingEven`'s DialogSelectKeywordParameter for the first result waiting
    /// as WAIT_FOR_GETTING_EVEN (`show_getting_even_dialog`): the timer stops when the player is
    /// not of the acting team. Nothing when no result waits. Records only.
    fn show_keyword_question<R: Res + ?Sized, D: Dice>(pos: &Position, dice: &mut D, e: &R) {
        if !D::RECORDS {
            return;
        }
        let Some(r) = (0..MAX).find(|&i| status_of(e, i) == status::WAIT_FOR_GETTING_EVEN).and_then(|i| result(e, i)) else { return };
        let stop = is_home_slot(r.defender) != pos.g.home_playing;
        crate::report::show_dialog(dice, crate::report::dialog_id::SELECT_KEYWORD, stop);
    }

    /// A result waiting in the keyword question: the player's serious injury by the attacker,
    /// the other fields at their defaults.
    pub fn keyword_result(defender: Slot, attacker: Slot) -> Injury {
        Injury { defender, attacker, base: SERIOUS_INJURY, request: false, ..Injury::FALL }
    }

    /// The keywords `attacker` offers `defender` in the keyword question: his keywords less the
    /// ones the defender hates already (as the step computes them when it applies the results).
    fn offered_to(pos: &Position, attacker: Slot, defender: Slot) -> u64 {
        if attacker as usize >= SLOTS || defender as usize >= SLOTS {
            return 0;
        }
        pos.players[attacker as usize].get_even & !pos.players[defender as usize].hates & !pos.g.overlay.hated(defender)
    }

    /// The attacker a waiting result of the keyword question holds: the first player of the
    /// defender's opponents who offers him exactly `keywords`. The engine keeps no attacker in
    /// the question (`availableKeywordsMap` holds the keywords only, `gettingEvenResults` is not
    /// in its JSON), and nothing after the question reads more than the keywords, so the step
    /// and the loader both hold this one. `None`: nobody offers them (or a keyword not held).
    pub fn offered_attacker(pos: &Position, defender: Slot, keywords: u64) -> Option<Slot> {
        if defender as usize >= SLOTS || keywords == 0 {
            return None;
        }
        let first = if is_home_slot(defender) { crate::board::TEAM_SLOTS } else { 0 };
        (first..first + crate::board::TEAM_SLOTS)
            .find(|&a| pos.players[a].get_even & keyword::UNHELD == 0 && offered_to(pos, a as Slot, defender) == keywords)
            .map(|a| a as Slot)
    }

    /// Loads the keyword question a step loaded from JSON waits in (the bridge, from the
    /// engine's open DialogSelectKeywordParameter: its player and its keywords): the step's
    /// results are applied (none loaded), and the attacker is [`offered_attacker`]. `false`:
    /// nobody offers the keywords, or results loaded. (Further players waiting behind the
    /// dialog's are not in the engine's JSON: the loaded step holds the dialog's player only.)
    pub fn load_keyword_question<R: Res + ?Sized>(pos: &Position, e: &mut R, player: Slot, keywords: u64) -> bool {
        if (0..MAX).any(|i| result(e, i).is_some()) || e.ent().phase & PH_REGEN_DONE == 0 {
            return false;
        }
        let Some(attacker) = offered_attacker(pos, player, keywords) else { return false };
        put(e, 0, keyword_result(player, attacker), status::WAIT_FOR_GETTING_EVEN);
        e.ent_mut().phase |= PH_KEYWORD_ASKED;
        true
    }

    /// (m37 r12) Loads the pastries offer of the open apothecaries dialog (the bridge, from a
    /// description of `player` that names an `inducementType`): the player's first knock-out
    /// waiting in the dialog and not in the reserves is marked, as the step marks the result
    /// it offered them for. `false`: no such result.
    pub fn load_pastries_offer<R: Res + ?Sized>(e: &mut R, player: Slot) -> bool {
        let Some(i) = (0..MAX).find(|&i| {
            result(e, i).is_some_and(|r| r.defender == player && r.base == crate::pstate::KNOCKED_OUT)
                && !reserved(e, i)
                && matches!(status_of(e, i), status::WAIT_FOR_PASTRIES_USE | status::WAIT_FOR_APOTHECARY_USE)
        }) else {
            return false;
        };
        set_offered(e, i);
        true
    }

    /// (m37 r12) Loads the position question a step loaded from JSON waits in (the bridge, from
    /// the engine's open DialogSelectPositionParameter of the raising team, `home` for the
    /// home team): its results applied (none loaded), the raising team the step team's
    /// opponents. `false`: before the regeneration pass, results loaded, or another team.
    pub fn load_raise_question<R: Res + ?Sized>(pos: &Position, e: &mut R, home: bool) -> bool {
        if (0..MAX).any(|i| result(e, i).is_some()) || e.ent().phase & PH_REGEN_DONE == 0 || (raising_team(pos, e.ent()) == 0) != home {
            return false;
        }
        e.ent_mut().phase |= PH_RAISE_ASKED;
        true
    }

    /// (m37 r12) The keyword questions waiting behind the position question (the engine's
    /// whole `gettingEvenResults`, from the step's unsaved fields), each player with the
    /// keywords offered to him, after [`load_raise_question`]. `false`: more than the step
    /// holds, or nobody offers a player's keywords.
    pub fn load_waiting_behind_raise<R: Res + ?Sized>(pos: &Position, e: &mut R, list: &[(Slot, u64)]) -> bool {
        let room = if e.cont().is_some() { MAX } else { IN_ENTRY };
        if e.ent().phase & PH_RAISE_ASKED == 0 || list.len() > room {
            return false;
        }
        for (k, &(player, keywords)) in list.iter().enumerate() {
            let Some(attacker) = offered_attacker(pos, player, keywords) else { return false };
            put(e, k, keyword_result(player, attacker), status::WAIT_FOR_GETTING_EVEN);
        }
        if !list.is_empty() {
            e.ent_mut().phase |= PH_KEYWORD_ASKED;
        }
        true
    }

    /// m34: the players waiting behind the dialog's in the keyword question (the engine's
    /// `gettingEvenResults` after the first, as the bridge reads them from the step's unsaved
    /// fields), each with the keywords offered to him, after [`load_keyword_question`] loaded
    /// the first. `false`: more than the step holds, or nobody offers a player's keywords.
    pub fn load_waiting_behind<R: Res + ?Sized>(pos: &Position, e: &mut R, behind: &[(Slot, u64)]) -> bool {
        let room = if e.cont().is_some() { MAX } else { IN_ENTRY };
        if e.ent().phase & PH_KEYWORD_ASKED == 0 || e.ent().phase & PH_RAISE_ASKED != 0 || behind.len() + 1 > room {
            return false;
        }
        for (k, &(player, keywords)) in behind.iter().enumerate() {
            let Some(attacker) = offered_attacker(pos, player, keywords) else { return false };
            put(e, k + 1, keyword_result(player, attacker), status::WAIT_FOR_GETTING_EVEN);
        }
        true
    }

    /// CLIENT_KEYWORD_SELECTION (`a` the player, `b` the keyword): the answer to the keyword
    /// question of the first result waiting as WAIT_FOR_GETTING_EVEN, from that player. One
    /// GETTING_EVEN step for the keyword (the engine takes it from the command unchecked), then
    /// the next question (`checkGettingEven`) or the next step. Another player's answer (the
    /// engine then runs the step again) is not ported.
    fn keyword_answer<D: Dice>(ctx: &mut Ctx<D>, e: &mut W, a: &Action, fx: &mut Fx) -> Flow {
        let Some(i) = (0..MAX).find(|&i| status_of(e, i) == status::WAIT_FOR_GETTING_EVEN) else { return Flow::Unported };
        let Some(r) = result(e, i) else { return Flow::Unported };
        if e.phase & PH_KEYWORD_ASKED == 0 || a.a != r.defender as i16 || a.b < 0 || a.b as usize >= keyword::COUNT {
            return Flow::Unported;
        }
        // CLIENT_KEYWORD_SELECTION hides the dialog first.
        if D::RECORDS {
            crate::report::hide_dialog(&mut ctx.dice);
        }
        fx.push(&[crate::steps::getting_even::entry(r.defender, a.b as u8)]);
        // The answered player leaves the list (`gettingEvenResults.remove(0)`).
        put(e, i, r, status::DO_NOT_USE_APOTHECARY);
        keep_keyword_questions(e);
        if (0..MAX).any(|i| status_of(e, i) == status::WAIT_FOR_GETTING_EVEN) {
            show_keyword_question(&ctx.pos, &mut ctx.dice, e);
            return Flow::Continue;
        }
        e.phase &= !PH_KEYWORD_ASKED;
        Flow::Next
    }

    /// The open keyword question (`checkGettingEven`'s DialogSelectKeywordParameter): the
    /// player it names (the first result waiting as WAIT_FOR_GETTING_EVEN; his coach answers)
    /// and the keywords it offers (the engine's `availableKeywordsMap`, computed as the step
    /// does when it applies the results: the attacker's keywords less the ones the player hates
    /// already). `None`: no keyword question. Read by the legal list and the decider.
    pub fn keyword_question<R: Res + ?Sized>(pos: &Position, e: &R) -> Option<(Slot, u64)> {
        // (The position question comes first.)
        if e.ent().phase & PH_KEYWORD_ASKED == 0 || e.ent().phase & PH_RAISE_ASKED != 0 {
            return None;
        }
        let i = (0..MAX).find(|&i| status_of(e, i) == status::WAIT_FOR_GETTING_EVEN)?;
        let r = result(e, i)?;
        if r.defender as usize >= SLOTS || r.attacker as usize >= SLOTS {
            return None;
        }
        let offered = pos.players[r.attacker as usize].get_even & !keyword::UNHELD;
        Some((r.defender, offered & !pos.players[r.defender as usize].hates & !pos.g.overlay.hated(r.defender)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::ApothecaryMode;
    use crate::geom::{Coord, Path};
    use crate::props::PropSet;
    use crate::pstate::{BIT_ACTIVE, BIT_SELECTED_BLOCK_TARGET, STANDING};
    use crate::state::{PlayerData, SkillSet};

    const ATT: Slot = 1;
    const MATE: Slot = 2;
    const D1: Slot = 40;
    const D2: Slot = 41;

    fn player(st: i8, skills: &[SkillId]) -> PlayerData {
        let mut set = SkillSet::EMPTY;
        for s in skills {
            set.insert(*s);
        }
        PlayerData::new([6, st, 3, 4, 8], set, PropSet::EMPTY)
    }

    /// The dice of a test: the listed rolls, in order.
    struct Fixed {
        rolls: &'static [i32],
        n: usize,
    }

    impl Dice for Fixed {
        fn die(&mut self, sides: u32, _kind: RollKind) -> i32 {
            assert_eq!(sides, 6);
            let r = self.rolls[self.n];
            self.n += 1;
            r
        }
        fn collections_next_int(&mut self, _bound: i32) -> i32 {
            unreachable!()
        }
        fn main_calls(&self) -> u64 {
            self.n as u64
        }
    }

    /// An attacker at (5, 5) next to two opponents at (6, 5) and (6, 6), all standing, the
    /// attacker acting with MULTIPLE_BLOCK.
    fn game(rolls: &'static [i32]) -> Ctx<Fixed> {
        let mut pos = Position::blank();
        for (s, c) in [(ATT, Coord::new(5, 5)), (D1, Coord::new(6, 5)), (D2, Coord::new(6, 6))] {
            pos.players[s as usize] = player(3, &[]);
            pos.board.set_coord(s, c);
            pos.board.set_state(s, PState(STANDING | BIT_ACTIVE));
        }
        pos.acting.slot = ATT;
        pos.acting.action = Some(crate::enums::PlayerAction::MultipleBlock);
        Ctx { pos, dice: Fixed { rolls, n: 0 }, path: Path::EMPTY }
    }

    fn published(fx: &Fx) -> [Option<Param>; 16] {
        let mut out = [None; 16];
        for (i, o) in out.iter_mut().enumerate() {
            *o = fx.published(i);
        }
        out
    }

    #[test]
    fn a_pair_holds_two_targets_and_the_stab_of_the_first() {
        let w = pair_of(D1, D2);
        assert_eq!((pair_len(w), pair_slot(w, 0), pair_slot(w, 1)), (2, D1, D2));
        assert!(pair_valid(w as i32) && pair_valid((w | STAB) as i32));
        assert!(!pair_valid(pair_of(D1, D1) as i32));
        assert!(!pair_valid(STAB as i32) && !pair_valid(1 << 7) && !pair_valid(0x8000));
        assert_eq!(pair_remove(w | STAB, D1), pair_of(D2, NO_SLOT));
        assert_eq!(pair_remove(w | STAB, D2), pair_of(D1, NO_SLOT) | STAB);
        assert_eq!(pair_extend(pair_of(D1, NO_SLOT), pair_of(D2, NO_SLOT), false), Some(w));
        assert_eq!(pair_extend(0, w | STAB, false), Some(w));
        assert_eq!(pair_extend(0, w | STAB, true), Some(w | STAB));
        assert_eq!(pair_extend(w, pair_of(MATE, NO_SLOT), false), None);
        assert_eq!(pair_extend(pair_of(D1, NO_SLOT), pair_of(D1, NO_SLOT), false), None);
        assert_eq!(state_param_parts(state_param(-5, 1)), (-5, 1));
    }

    /// (m37 r9) The proof of the hook's minimum being held: with no temporary strength modifier
    /// (base strength = strength), a required Dauntless roll needs 2 to 6.
    #[test]
    fn a_required_dauntless_minimum_is_2_to_6() {
        let mut c = game(&[]);
        let actor = D1;
        for a in 1..=8i8 {
            for t in 1..=8i8 {
                c.pos.players[actor as usize].stats[stat::ST] = a;
                c.pos.players[actor as usize].base_strength = a;
                c.pos.players[D2 as usize].stats[stat::ST] = t;
                c.pos.players[D2 as usize].base_strength = t;
                if requires_roll(&c.pos, Modifier::Dauntless, actor, D2) {
                    let min = minimum_roll(&c.pos, Modifier::Dauntless, actor, D2);
                    assert!((2..=6).contains(&min), "{a} {t} {min}");
                }
            }
        }
        assert_eq!(minimum_roll(&c.pos, Modifier::FoulAppearance, actor, D2), 2);
    }

    /// step_multiple_block_fork.rs `start_with_targets_pushes_sequence`,
    /// `start_no_targets_returns_next_step`: DAUNTLESS_MULTIPLE, DOUBLE_STRENGTH, four steps per
    /// target and BLOCK_ROLL_MULTIPLE (11 steps for two); PLAYER_ID_TO_REMOVE is consumed.
    #[test]
    fn the_fork_pushes_four_steps_per_target() {
        let mut c = game(&[]);
        let mut e = Entry::new(StepId::MultipleBlockFork);
        multiple_block_fork::init_param(&mut e, &Param { key: ParamKey::BlockTargets, v: (pair_of(D1, D2) | STAB) as i32 });
        multiple_block_fork::init_param(&mut e, &Param { key: ParamKey::OldDefenderState, v: state_param(7, 0) });
        multiple_block_fork::init_param(&mut e, &Param { key: ParamKey::OldDefenderState, v: state_param(9, 1) });
        let mut fx = Fx::new();
        assert_eq!(multiple_block_fork::start(&mut c, &mut e, &mut fx), Flow::Next);
        let pushed = fx.pushed();
        assert_eq!(pushed.len(), 11);
        assert_eq!(pushed[0].step, StepId::DauntlessMultiple);
        let brm = pushed[10];
        assert_eq!(brm.step, StepId::BlockRollMultiple);
        assert_eq!(brm.p[block_roll_multiple::OLD..block_roll_multiple::OLD + 2], [7, 9]);
        assert_eq!(brm.phase, block_roll_multiple::PH_CONSUME);
        let remove = Param { key: ParamKey::PlayerIdToRemove, v: D1 as i32 };
        assert_eq!(multiple_block_fork::set_param(&mut e, &remove), Recv::Consumed);
        assert_eq!((e.p[multiple_block_fork::TARGETS], e.p[multiple_block_fork::STATE]), (pair_of(D2, NO_SLOT), 9));
        let mut fx = Fx::new();
        let mut empty = Entry::new(StepId::MultipleBlockFork);
        assert_eq!(multiple_block_fork::start(&mut c, &mut empty, &mut fx), Flow::Next);
        assert_eq!(fx.pushed().len(), 3);
    }

    /// step_block_roll_multiple.rs `set_block_targets_creates_block_rolls`,
    /// `player_id_to_remove_removes_roll`, `player_id_dauntless_success_sets_flag`,
    /// `double_target_strength_returns_false`.
    #[test]
    fn the_block_roll_takes_its_parameters() {
        use block_roll_multiple::*;
        let mut e = Entry::new(StepId::BlockRollMultiple);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::BlockTargets, v: pair_of(D1, D2) as i32 }), Recv::Pass);
        assert_eq!(rolls(&e), 2);
        assert_eq!(e.p[ROLL + 1] & ID, ID);
        let dauntless = Param { key: ParamKey::PlayerIdDauntlessSuccess, v: D2 as i32 };
        assert_eq!(set_param(&mut e, &dauntless), Recv::Consumed);
        let double = Param { key: ParamKey::DoubleTargetStrengthForPlayer, v: D2 as i32 };
        assert_eq!(set_param(&mut e, &double), Recv::Pass);
        assert_eq!(e.p[ROLL + 1] & (DAUNTLESS | DOUBLE), DAUNTLESS | DOUBLE);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::PlayerIdToRemove, v: D1 as i32 }), Recv::Pass);
        assert_eq!(rolls(&e), 1);
        assert_eq!(e.p[TARGET] & 0x7f, D2 as i16 + 1);
        assert_eq!(e.p[ROLL] & (ID | DAUNTLESS | DOUBLE), ID | DAUNTLESS | DOUBLE);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::ParametersToConsume, v: BLOCK_KEY_SET }), Recv::Pass);
        assert_eq!(e.phase, PH_CONSUME);
    }

    /// step_block_roll_multiple.rs `multi_block_dice_count_folds_assists`: the attacker blocks at
    /// ST - 2, the assists count on both sides.
    #[test]
    fn the_dice_count_folds_the_assists() {
        use block_roll_multiple::*;
        // ST 4 attacker (2 in the multiple block) with a team-mate next to D1 (D2 away): 3 v 3,
        // one die, the attacker's choice (2 v 3 without the assist: two dice, the defender's).
        let mut c = game(&[3]);
        c.pos.players[ATT as usize] = player(4, &[]);
        c.pos.players[MATE as usize] = player(3, &[]);
        c.pos.board.set_coord(MATE, Coord::new(7, 4));
        c.pos.board.set_state(MATE, PState(STANDING | BIT_ACTIVE));
        c.pos.board.set_coord(D2, Coord::new(20, 10));
        c.pos.turn[0].rerolls = 0;
        let mut e = Entry::new(StepId::BlockRollMultiple);
        set_param(&mut e, &Param { key: ParamKey::BlockTargets, v: pair_of(D1, NO_SLOT) as i32 });
        let mut fx = Fx::new();
        let flow = start(&mut c, &mut e, &mut fx);
        if reroll::team_available(&c.pos, ATT).is_none() {
            assert_eq!(flow, Flow::Unported);
            return;
        }
        assert_eq!(flow, Flow::Continue);
        assert_eq!(e.p[ROLL] & (NR_MASK | OWN), 1 | OWN);
        assert_eq!(c.dice.n, 1);
        // The attacker picks his die (`a_die_pick_sets_the_selected_index_and_no_pro_die`).
        let mut fx = Fx::new();
        assert_eq!(command(&mut c, &mut e, &Action::new(act::BLOCK_CHOICE_FOR_TARGET, 0, D1 as i16), &mut fx), Flow::Next);
        assert_eq!(e.p[ROLL] & (SEL_MASK | PRO_NEG), 1 << SEL_SHIFT | PRO_NEG);
        let p = published(&fx);
        assert_eq!(p[0], Some(Param { key: ParamKey::TargetPlayerId, v: D1 as i32 }));
        assert_eq!(p[1], Some(Param { key: ParamKey::NrOfDice, v: 1 }));
        assert_eq!(p[2], Some(Param { key: ParamKey::BlockRoll, v: pack_dice_of(&[3]) }));
        assert_eq!(p[3], Some(Param { key: ParamKey::DiceIndex, v: 0 }));
        assert_eq!(p[4].map(|x| x.key), Some(ParamKey::OldDefenderState));
        assert_eq!(p[5], Some(Param { key: ParamKey::BlockResult, v: crate::steps::block_roll::result::PUSHBACK }));
        assert_eq!(fx.pushed().first().map(|x| x.step), Some(StepId::SetDefender));
    }

    /// Two targets who assist each other against a weaker attacker: the defending coach picks
    /// both dice; the evaluations go last target first.
    #[test]
    fn the_defending_coach_picks_the_dice_he_owns() {
        use block_roll_multiple::*;
        // ST 4 (2) against ST 3 + 1: two dice each, the defender's choice.
        let mut c = game(&[3, 4, 6, 2]);
        c.pos.players[ATT as usize] = player(4, &[]);
        c.pos.turn[0].rerolls = 0;
        let mut e = Entry::new(StepId::BlockRollMultiple);
        set_param(&mut e, &Param { key: ParamKey::BlockTargets, v: pair_of(D1, D2) as i32 });
        let mut fx = Fx::new();
        let flow = start(&mut c, &mut e, &mut fx);
        if reroll::team_available(&c.pos, ATT).is_none() {
            assert_eq!(flow, Flow::Unported);
            return;
        }
        assert_eq!(flow, Flow::Continue);
        assert_eq!((e.p[ROLL] & (NR_MASK | OWN), e.p[ROLL + 1] & (NR_MASK | OWN)), (2, 2));
        assert_ne!(e.p[ROLL + 1] & DEFENDER_SELECTS, 0);
        assert_eq!(command(&mut c, &mut e, &Action::new(act::BLOCK_CHOICE_FOR_TARGET, 1, D2 as i16), &mut fx), Flow::Continue);
        let mut fx = Fx::new();
        assert_eq!(command(&mut c, &mut e, &Action::new(act::BLOCK_CHOICE, 0, 0), &mut fx), Flow::Next);
        let p = published(&fx);
        assert_eq!(p[0], Some(Param { key: ParamKey::TargetPlayerId, v: D2 as i32 }));
        assert_eq!(p[2], Some(Param { key: ParamKey::BlockRoll, v: pack_dice_of(&[6, 2]) }));
        assert_eq!(p[3], Some(Param { key: ParamKey::DiceIndex, v: 1 }));
        assert_eq!(p[5], Some(Param { key: ParamKey::BlockResult, v: crate::steps::block_roll::result::BOTH_DOWN }));
        assert_eq!(p[6], Some(Param { key: ParamKey::TargetPlayerId, v: D1 as i32 }));
        assert_eq!(fx.pushed().len(), 24);
    }

    fn pack_dice_of(d: &[i32]) -> i32 {
        crate::steps::pack_dice(d) as i32
    }

    /// The re-roll sources of the attacker's team keep the attacker's dialog open; a die pick
    /// clears the picked roll's sources.
    #[test]
    fn a_team_re_roll_keeps_the_attackers_dialog_open() {
        use block_roll_multiple::*;
        // ST 5 (3) against two ST 2 who assist each other: 3 v 3 twice, one die each.
        let mut c = game(&[3, 3]);
        c.pos.players[ATT as usize] = player(5, &[]);
        c.pos.players[D1 as usize] = player(2, &[]);
        c.pos.players[D2 as usize] = player(2, &[]);
        c.pos.turn[0].rerolls = 1;
        c.pos.g.home_playing = true;
        let mut e = Entry::new(StepId::BlockRollMultiple);
        set_param(&mut e, &Param { key: ParamKey::BlockTargets, v: pair_of(D1, D2) as i32 });
        let mut fx = Fx::new();
        let flow = start(&mut c, &mut e, &mut fx);
        if reroll::team_available(&c.pos, ATT).is_none() {
            assert_eq!(flow, Flow::Unported);
            return;
        }
        assert_eq!(flow, Flow::Continue);
        if e.p[ROLL] & src::TRR == 0 {
            return;
        }
        // A command the step does not read (`_ => {}`, the re-roll dialog's decline): the step
        // runs again with nothing selected and changes nothing.
        let before = e;
        let other = Action::new(act::RE_ROLL_FOR_TARGET, re_rolled::DAUNTLESS, 0);
        assert_eq!(command(&mut c, &mut e, &other, &mut Fx::new()), Flow::Continue);
        assert_eq!(e, before);
        assert_eq!(command(&mut c, &mut e, &Action::new(act::BLOCK_CHOICE, 0, 0), &mut fx), Flow::Continue);
        assert_eq!(e.p[ROLL] & src::ALL, 0);
        assert_ne!(e.p[ROLL + 1] & src::TRR, 0);
        assert_eq!(command(&mut c, &mut e, &Action::new(act::BLOCK_CHOICE, 0, 0), &mut Fx::new()), Flow::Next);
    }

    /// (m37 r18) A die index past the roll's dice would publish no block result (the engine's
    /// `block_roll().get(index)` is None and StepBlockChoice waits without a prompt): refused.
    #[test]
    fn a_die_index_past_the_dice_is_refused() {
        use block_roll_multiple::*;
        // ST 5 (3) against two ST 2 who assist each other: one die each.
        let mut c = game(&[3, 3]);
        c.pos.players[ATT as usize] = player(5, &[]);
        c.pos.players[D1 as usize] = player(2, &[]);
        c.pos.players[D2 as usize] = player(2, &[]);
        c.pos.turn[0].rerolls = 0;
        c.pos.g.home_playing = true;
        let mut e = Entry::new(StepId::BlockRollMultiple);
        set_param(&mut e, &Param { key: ParamKey::BlockTargets, v: pair_of(D1, D2) as i32 });
        assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert_eq!(e.p[ROLL] & NR_MASK, 1);
        let before = e;
        for die in [1, 2] {
            assert_eq!(command(&mut c, &mut e, &Action::new(act::BLOCK_CHOICE, die, 0), &mut Fx::new()), Flow::Unported);
            assert_eq!(command(&mut c, &mut e, &Action::new(act::BLOCK_CHOICE_FOR_TARGET, die, D1 as i16), &mut Fx::new()), Flow::Unported);
            assert_eq!(e, before);
        }
        assert_eq!(command(&mut c, &mut e, &Action::new(act::BLOCK_CHOICE, 0, 0), &mut Fx::new()), Flow::Continue);
    }

    /// step_block_roll_multiple.rs `hatred_is_listed_only_against_a_hated_keyword`: Hatred
    /// ("Undead") joins the rolls' sources only when the game's defender has the keyword, and it
    /// stays with a skull; a defender keyword that is not held leaves it undecided.
    #[test]
    fn hatred_is_listed_only_against_a_hated_keyword() {
        use block_roll_multiple::*;
        use crate::state::keyword;
        const UNDEAD: u64 = 1 << 36;
        const LINEMAN: u64 = 1 << 18;
        assert_eq!((keyword::NAMES[36], keyword::NAMES[18]), ("Undead", "Lineman"));
        for (kw, listed) in [(LINEMAN, Some(false)), (UNDEAD, Some(true)), (keyword::UNHELD, None)] {
            // ST 5 (3) against two ST 2 who assist each other: one die each, two skulls.
            let mut c = game(&[1, 1]);
            c.pos.players[ATT as usize] = player(5, &[SkillId::Hatred]);
            c.pos.players[ATT as usize].hatred = keyword::UNHELD | UNDEAD;
            for d in [D1, D2] {
                c.pos.players[d as usize] = player(2, &[]);
                c.pos.players[d as usize].keywords = kw;
            }
            c.pos.turn[0].rerolls = 0;
            c.pos.g.home_playing = true;
            c.pos.g.defender = D1;
            let mut e = Entry::new(StepId::BlockRollMultiple);
            set_param(&mut e, &Param { key: ParamKey::BlockTargets, v: pair_of(D1, D2) as i32 });
            if listed.is_none() {
                // (m37 r8) A keyword that is not held is refused at entry: debug-asserted.
                crate::entry::assert_impossible(Flow::Unported, || start(&mut c, &mut e, &mut Fx::new()));
                continue;
            }
            let flow = start(&mut c, &mut e, &mut Fx::new());
            match listed {
                None => unreachable!(),
                Some(l) => {
                    assert_eq!(flow, Flow::Continue);
                    assert_eq!((e.p[ROLL] & src::HATRED != 0, e.p[ROLL + 1] & src::HATRED != 0), (l, l), "{kw:#x}");
                }
            }
        }
    }

    /// `execute_multiple` with Foul Appearance: every target failed and the label set → the
    /// label, the targets deselected; one passed → the failed target published as
    /// PLAYER_ID_TO_REMOVE.
    #[test]
    fn failed_foul_appearance_rolls_drop_the_targets() {
        let fa = |c: &mut Ctx<Fixed>| {
            for s in [D1, D2] {
                c.pos.players[s as usize] = player(3, &[SkillId::FoulAppearance]);
                c.pos.board.set_state(s, PState(STANDING | BIT_ACTIVE | BIT_SELECTED_BLOCK_TARGET));
            }
        };
        let mut fresh = Entry::new(StepId::FoulAppearanceMultiple);
        fresh.p[foul_appearance_multiple::LABEL] = Label::END_BLOCKING as i16;
        fresh.p[foul_appearance_multiple::TARGETS] = pair_of(D1, D2);
        let mut e = fresh;
        let mut c = game(&[1, 1]);
        fa(&mut c);
        let mut fx = Fx::new();
        assert_eq!(foul_appearance_multiple::start(&mut c, &mut e, &mut fx), Flow::Goto(Label::END_BLOCKING));
        assert!(c.pos.acting.flag(ap::HAS_BLOCKED));
        assert!(!c.pos.board.state(D1).is_some_and(|s| s.is_selected_block_target()));
        assert_eq!(fx.published(0), None);
        let mut e = fresh;
        let mut c = game(&[4, 1]);
        fa(&mut c);
        let mut fx = Fx::new();
        assert_eq!(foul_appearance_multiple::start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::PlayerIdToRemove, v: D2 as i32 }));
        assert!(c.pos.board.state(D1).is_some_and(|s| s.is_selected_block_target()));
        assert!(!c.pos.board.state(D2).is_some_and(|s| s.is_selected_block_target()));
        // No skill against him: no roll.
        let mut e = fresh;
        let mut c = game(&[]);
        assert_eq!(foul_appearance_multiple::start(&mut c, &mut e, &mut Fx::new()), Flow::Next);
        assert!(!c.pos.acting.flag(ap::HAS_BLOCKED));
    }

    /// step_foul_appearance_multiple.rs `failed_roll_with_team_reroll_available_offers_dialog`,
    /// `declined_reroll_dialog_...`, `handle_command_acknowledge_returns_next`: with a team
    /// re-roll the step waits in the dialog; declined, every target failed → the label;
    /// ACKNOWLEDGE goes on.
    #[test]
    fn a_declined_re_roll_dialog_ends_as_the_failed_rolls_do() {
        let setup = |rolls: &'static [i32]| {
            let mut c = game(rolls);
            for s in [D1, D2] {
                c.pos.players[s as usize] = player(3, &[SkillId::FoulAppearance]);
            }
            c.pos.g.home_playing = true;
            c.pos.turn[0].rerolls = 2;
            c
        };
        let mut c = setup(&[1, 1]);
        if reroll::team_available(&c.pos, ATT) != Some(true) {
            return;
        }
        let mut e = Entry::new(StepId::FoulAppearanceMultiple);
        e.p[hook::LABEL] = Label::END_BLOCKING as i16;
        e.p[hook::TARGETS] = pair_of(D2, D1);
        assert_eq!(foul_appearance_multiple::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert_eq!((e.p[hook::TARGETS], e.p[hook::AGAINST]), (pair_of(D2, D1), pair_of(D2, D1)));
        assert_eq!(e.p[hook::STATE] & (hook::INITIAL | hook::FIRST_DONE), 2 | hook::FIRST_DONE);
        // The minimum rolls, the lower slot first.
        assert_eq!((e.p[hook::MIN_KEYS], minimum_of(&e, 0), minimum_of(&e, 1)), (pair_of(D1, D2), 2, 2));
        let waiting = e;
        let decline = Action::new(act::RE_ROLL_FOR_TARGET, re_rolled::FOUL_APPEARANCE, 0);
        assert_eq!(foul_appearance_multiple::command(&mut c, &mut e, &decline, &mut Fx::new()), Flow::Goto(Label::END_BLOCKING));
        let mut e = waiting;
        assert_eq!(foul_appearance_multiple::command(&mut c, &mut e, &Action::new(act::ACKNOWLEDGE, 0, 0), &mut Fx::new()), Flow::Next);
        let other = Action::new(act::RE_ROLL_FOR_TARGET, re_rolled::DAUNTLESS, 0);
        assert_eq!(foul_appearance_multiple::command(&mut c, &mut e, &other, &mut Fx::new()), Flow::Next);
        // One passed: declined, the other is removed.
        let mut c = setup(&[5, 1]);
        let mut e = Entry::new(StepId::FoulAppearanceMultiple);
        e.p[hook::LABEL] = Label::END_BLOCKING as i16;
        e.p[hook::TARGETS] = pair_of(D1, D2);
        assert_eq!(foul_appearance_multiple::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        let mut fx = Fx::new();
        assert_eq!(foul_appearance_multiple::command(&mut c, &mut e, &decline, &mut fx), Flow::Next);
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::PlayerIdToRemove, v: D2 as i32 }));
    }

    /// Dauntless: a roll against each stronger target in reach; a success is published as
    /// PLAYER_ID_DAUNTLESS_SUCCESS; a failure without a re-roll goes on.
    #[test]
    fn a_dauntless_success_is_published() {
        let mut c = game(&[5, 2]);
        c.pos.players[ATT as usize] = player(4, &[SkillId::Dauntless]);
        c.pos.players[D1 as usize] = player(5, &[]);
        c.pos.players[D2 as usize] = player(5, &[]);
        let mut e = Entry::new(StepId::DauntlessMultiple);
        e.p[dauntless_multiple::TARGETS] = pair_of(D1, D2);
        let mut fx = Fx::new();
        let flow = dauntless_multiple::start(&mut c, &mut e, &mut fx);
        // ST 4 → 2; minimum 5 - 2 + 1 = 4: 5 passes, 2 fails.
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::PlayerIdDauntlessSuccess, v: D1 as i32 }));
        match reroll::team_available(&c.pos, ATT) {
            Some(false) if reroll::pro_available(&c.pos, ATT) == Some(false) => assert_eq!(flow, Flow::Next),
            _ => {}
        }
        // Without the skill: nothing.
        let mut c = game(&[]);
        assert_eq!(dauntless_multiple::start(&mut c, &mut e, &mut Fx::new()), Flow::Next);
    }

    /// step_dispatch_dump_off.rs: the target that holds the ball is the defender, a DumpOff
    /// step is pushed, his square published.
    #[test]
    fn the_ball_carrier_among_the_targets_may_dump_off() {
        let mut c = game(&[]);
        let mut e = Entry::new(StepId::DispatchDumpOff);
        e.p[dispatch_dump_off::TARGETS] = pair_of(D1, D2);
        let mut fx = Fx::new();
        assert_eq!(dispatch_dump_off::start(&mut c, &mut e, &mut fx), Flow::Next);
        assert!(fx.pushed().is_empty());
        c.pos.g.ball_in_play = true;
        c.pos.g.ball = Coord::new(6, 6);
        let mut fx = Fx::new();
        assert_eq!(dispatch_dump_off::start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!(fx.pushed(), &[Entry::new(StepId::DumpOff)]);
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::DefenderPosition, v: Coord::new(6, 6).pack() as i32 }));
        assert_eq!(c.pos.g.defender, D2);
    }

    /// step_apothecary_multiple.rs `team_id_resolved_from_acting_team_*`: the step applies the
    /// results of its team only.
    #[test]
    fn the_apothecary_step_applies_its_teams_results() {
        use crate::injury::{kind, Injury};
        use crate::pstate::PRONE;
        let mut c = Ctx { pos: game(&[]).pos, dice: SeededDice::new(1), path: Path::EMPTY };
        c.pos.g.home_playing = true;
        let down = |s: Slot| Injury { defender: s, mode: ApothecaryMode::Defender, base: PRONE, attacker: ATT, kind: kind::BLOCK, ..Injury::FALL };
        let mut e = Entry::new(StepId::ApothecaryMultiple);
        apothecary_multiple::set_param(&mut e, &Param { key: ParamKey::InjuryResult, v: down(D1).pack() });
        apothecary_multiple::set_param(&mut e, &Param { key: ParamKey::InjuryResult, v: down(ATT).pack() });
        let mut acting = e;
        apothecary_multiple::set_param(&mut acting, &Param { key: ParamKey::ActingTeam, v: 1 });
        assert_eq!(apothecary_multiple::result(&acting, 1), Some(down(ATT)));
        // The other team's step: D1 goes down, the attacker stays up.
        assert_eq!(apothecary_multiple::start(&mut c, &mut e, &mut Fx::new()), Flow::Next);
        assert_eq!(c.pos.board.state(D1).map(|s| s.base()), Some(PRONE));
        assert_eq!(c.pos.board.state(ATT).map(|s| s.base()), Some(STANDING));
        assert_eq!(apothecary_multiple::start(&mut c, &mut acting, &mut Fx::new()), Flow::Next);
        assert_eq!(c.pos.board.state(ATT).map(|s| s.base()), Some(PRONE));
        // The started step holds its team's results only, in the engine's order.
        assert_eq!((apothecary_multiple::result(&acting, 0), apothecary_multiple::result(&acting, 1)), (Some(down(ATT)), None));
        // (m37 r12) A fourth result: the two targets and the attacker twice (two Both Downs).
        // The step keeps its own team's results (the other team's are never read: `retain`
        // at the start), in their order.
        let fell = Injury { mode: ApothecaryMode::Attacker, attacker: D1, ..down(ATT) };
        let fell2 = Injury { attacker: D2, ..fell };
        let four = [down(D1), fell, down(D2), fell2];
        for (acting, own) in [(1, [fell, fell2]), (0, [down(D1), down(D2)])] {
            let mut e = Entry::new(StepId::ApothecaryMultiple);
            apothecary_multiple::set_param(&mut e, &Param { key: ParamKey::ActingTeam, v: acting });
            for r in four {
                assert_eq!(apothecary_multiple::set_param(&mut e, &Param { key: ParamKey::InjuryResult, v: r.pack() }), Recv::Pass);
            }
            let held: Vec<_> = (0..apothecary_multiple::MAX).map(|i| apothecary_multiple::result(&e, i)).collect();
            assert_eq!(held, vec![Some(own[0]), Some(own[1]), None, None, None, None]);
            // The started step reads the same as the engine's after `retain`.
            let mut c2 = Ctx { pos: game(&[]).pos, dice: SeededDice::new(1), path: Path::EMPTY };
            c2.pos.g.home_playing = true;
            assert_eq!(apothecary_multiple::read_view(&c2.pos, &e), e);
        }
        // (m37 r15) A fourth result whose team cannot be told (no block result): the entry
        // asks for its continuation (`Spill`), which holds it as the fourth.
        let mut e = Entry::new(StepId::ApothecaryMultiple);
        apothecary_multiple::set_param(&mut e, &Param { key: ParamKey::ActingTeam, v: 0 });
        let crowd = |s: Slot| Injury { mode: ApothecaryMode::CrowdPush, kind: kind::CROWD_PUSH, ..down(s) };
        for s in [D1, D2, MATE] {
            apothecary_multiple::set_param(&mut e, &Param { key: ParamKey::InjuryResult, v: crowd(s).pack() });
        }
        let fourth = Param { key: ParamKey::InjuryResult, v: crowd(ATT).pack() };
        assert_eq!(apothecary_multiple::set_param(&mut e, &fourth), Recv::Spill);
        let mut cont = Entry::new(StepId::ApothecaryMultiple);
        assert_eq!(apothecary_multiple::set_param_cont(&mut e, &mut cont, &fourth), Recv::Pass);
        let w = apothecary_multiple::W { e, c: cont };
        let held: Vec<_> = (0..4).map(|i| apothecary_multiple::result(&w, i)).collect();
        assert_eq!(held, vec![Some(crowd(D1)), Some(crowd(D2)), Some(crowd(MATE)), Some(crowd(ATT))]);
        assert!(w.cont_used());
        // Six of the step's team are held; a seventh is refused.
        let mut w = apothecary_multiple::W { e: Entry::new(StepId::ApothecaryMultiple), c: Entry::new(StepId::ApothecaryMultiple) };
        for i in 0..apothecary_multiple::MAX {
            assert!(apothecary_multiple::add(&mut w, crowd(D1 + i as Slot)));
        }
        assert!(!apothecary_multiple::add(&mut w, crowd(ATT)));
    }

    /// (m37 r15) The machine's spill: an INJURY_RESULT that a waiting-to-start
    /// ApothecaryMultiple cannot hold puts a continuation entry right below it, which holds the
    /// result; the step started reads all four (its team's, in order) and applies them.
    #[test]
    fn a_fourth_result_goes_to_the_continuation_below_the_step() {
        use crate::injury::{kind, Injury};
        use crate::machine::{Machine, Steps};
        use crate::rules::Bb25;
        use crate::stack::F_CONT;
        let crowd = |s: Slot| Injury { defender: s, mode: ApothecaryMode::CrowdPush, base: crate::pstate::PRONE, attacker: ATT, kind: kind::CROWD_PUSH, ..Injury::FALL };
        let mut e = Entry::new(StepId::ApothecaryMultiple);
        for s in [D1, D2, MATE] {
            assert_eq!(apothecary_multiple::set_param(&mut e, &Param { key: ParamKey::InjuryResult, v: crowd(s).pack() }), Recv::Pass);
        }
        let mut m: Machine<<Bb25<SeededDice> as Steps>::Action> = Machine::new();
        assert!(m.stack.push(Entry::new(StepId::EndBlocking)));
        assert!(m.stack.push(e));
        let mut c = Ctx { pos: game(&[]).pos, dice: SeededDice::new(1), path: Path::EMPTY };
        let p = Param { key: ParamKey::InjuryResult, v: crowd(ATT).pack() };
        let mut publisher = Entry::new(StepId::GotoLabel);
        assert!(m.publish_for_test::<Bb25<SeededDice>>(&mut c, &mut publisher, &p).is_ok());
        let es = m.stack.entries();
        assert_eq!(es.len(), 3);
        assert_eq!((es[1].step, es[1].flags & F_CONT != 0), (StepId::ApothecaryMultiple, true));
        let w = apothecary_multiple::W { e: es[2], c: es[1] };
        assert_eq!(apothecary_multiple::result(&w, 0), Some(crowd(D1)));
        assert_eq!(apothecary_multiple::result(&w, 3), Some(crowd(ATT)));
        // A fifth goes to the same continuation.
        let p5 = Param { key: ParamKey::InjuryResult, v: crowd(D1 + 3).pack() };
        assert!(m.publish_for_test::<Bb25<SeededDice>>(&mut c, &mut publisher, &p5).is_ok());
        let es = m.stack.entries();
        assert_eq!(es.len(), 3);
        let w = apothecary_multiple::W { e: es[2], c: es[1] };
        assert_eq!(apothecary_multiple::result(&w, 4), Some(crowd(D1 + 3)));
        // Started: the continuation is taken with it (`take_conts`, the owner's `W::of`) and
        // the five are read, the step's team's kept in order (`retain`), here the team the
        // home team does not play (the ACTING bit clear): the result in the continuation too.
        let read = apothecary_multiple::read_view(&c.pos, &w);
        let want: Vec<_> = [D1, D2, MATE, ATT, D1 + 3].into_iter().map(crowd).collect();
        let held: Vec<_> = (0..apothecary_multiple::MAX).filter_map(|i| apothecary_multiple::result(&read, i)).collect();
        let side = held.first().map(|r| crate::board::is_home_slot(r.defender));
        let expect: Vec<_> = want.into_iter().filter(|r| Some(crate::board::is_home_slot(r.defender)) == side).collect();
        assert_eq!(held, expect);
        assert!(held.iter().any(|r| r.defender == D1 + 3 || r.defender == ATT));
    }

    /// (m37 r15) The started step with four results of its team (the fourth in its
    /// continuation, which the machine hands it: `Fx::conts`) applies all four, in order.
    #[test]
    fn the_step_applies_four_results_with_its_continuation() {
        use crate::injury::{kind, Injury};
        use crate::pstate::PRONE;
        let mut c = Ctx { pos: game(&[]).pos, dice: SeededDice::new(1), path: Path::EMPTY };
        c.pos.g.home_playing = true;
        let more = [D2 + 1, D2 + 2];
        for (s, x) in more.into_iter().zip([7, 8]) {
            c.pos.players[s as usize] = player(3, &[]);
            c.pos.board.set_coord(s, Coord::new(x, 5));
            c.pos.board.set_state(s, PState(STANDING | BIT_ACTIVE));
        }
        let down = |s: Slot| Injury { defender: s, mode: ApothecaryMode::Defender, base: PRONE, attacker: ATT, kind: kind::BLOCK, ..Injury::FALL };
        let mut e = Entry::new(StepId::ApothecaryMultiple);
        let mut cont = Entry::new(StepId::ApothecaryMultiple);
        for s in [D1, D2, more[0], more[1]] {
            let p = Param { key: ParamKey::InjuryResult, v: down(s).pack() };
            if apothecary_multiple::set_param(&mut e, &p) == Recv::Spill {
                assert_eq!(apothecary_multiple::set_param_cont(&mut e, &mut cont, &p), Recv::Pass);
            }
        }
        cont.flags |= crate::stack::F_CONT;
        let mut fx = Fx::new();
        fx.set_conts(&[cont]);
        assert_eq!(apothecary_multiple::start(&mut c, &mut e, &mut fx), Flow::Next);
        for s in [D1, D2, more[0], more[1]] {
            assert_eq!(c.pos.board.state(s).map(|s| s.base()), Some(PRONE), "slot {s}");
        }
    }

    /// (m37 r15) The shared result reaches the result of the same player and mode wherever it
    /// is held (here the fourth, in the continuation) with the single step's status mapped.
    #[test]
    fn the_shared_result_reaches_the_continuation() {
        use crate::injury::{kind, Injury};
        use crate::steps::apothecary as ap;
        let crowd = |s: Slot| Injury { defender: s, mode: ApothecaryMode::CrowdPush, base: crate::pstate::KNOCKED_OUT, attacker: ATT, kind: kind::CROWD_PUSH, request: true, ..Injury::FALL };
        let mut e = Entry::new(StepId::ApothecaryMultiple);
        for s in [D1, D2, MATE] {
            apothecary_multiple::set_param(&mut e, &Param { key: ParamKey::InjuryResult, v: crowd(s).pack() });
        }
        let mut cont = Entry::new(StepId::ApothecaryMultiple);
        apothecary_multiple::set_param_cont(&mut e, &mut cont, &Param { key: ParamKey::InjuryResult, v: crowd(ATT).pack() });
        let shared = |st: i16, request: bool| Param { key: ParamKey::InjuryResultShared, v: Injury { request, ..crowd(ATT) }.pack() | (i32::from(st) << 27) };
        // The entry does not hold the player: the continuation is asked for.
        assert_eq!(apothecary_multiple::set_param(&mut e, &shared(ap::status::USE_APOTHECARY, true)), Recv::Spill);
        assert_eq!(apothecary_multiple::set_param_cont(&mut e, &mut cont, &shared(ap::status::USE_APOTHECARY, true)), Recv::Pass);
        let w = apothecary_multiple::W { e, c: cont };
        assert_eq!(apothecary_multiple::status_of(&w, 3), apothecary_multiple::status::USE_APOTHECARY);
        // Without the request, DO_NOT_USE_APOTHECARY is the pastries' refusal.
        assert_eq!(apothecary_multiple::set_param_cont(&mut e, &mut cont, &shared(ap::status::DO_NOT_USE_APOTHECARY, false)), Recv::Pass);
        let w = apothecary_multiple::W { e, c: cont };
        assert_eq!(apothecary_multiple::status_of(&w, 3), apothecary_multiple::status::DO_NOT_USE_PASTRIES);
        // A player the entry holds: no continuation needed.
        assert_eq!(apothecary_multiple::set_param(&mut e, &shared(ap::status::USE_APOTHECARY, true)), Recv::Spill);
        let d1 = Param { key: ParamKey::InjuryResultShared, v: crowd(D1).pack() | (i32::from(ap::status::USE_APOTHECARY) << 27) };
        assert_eq!(apothecary_multiple::set_param(&mut e, &d1), Recv::Pass);
        assert_eq!(apothecary_multiple::status_of(&e, 0), apothecary_multiple::status::USE_APOTHECARY);
    }

    /// The dice of the apothecary tests: the listed rolls of any die, in order.
    struct Rolls(&'static [i32], usize);
    impl Dice for Rolls {
        fn die(&mut self, _sides: u32, _kind: RollKind) -> i32 {
            let r = self.0[self.1];
            self.1 += 1;
            r
        }
        fn collections_next_int(&mut self, _bound: i32) -> i32 {
            unreachable!()
        }
        fn main_calls(&self) -> u64 {
            self.1 as u64
        }
    }

    /// The away team's step (the home team plays) holding the casualties of D1 and D2, blocked
    /// by ATT; `apos` apothecaries for the away team.
    fn casualties(rolls: &'static [i32], results: &[(Slot, u32, bool)], apos: i8) -> (Ctx<Rolls>, Entry) {
        use crate::injury::{kind, Injury};
        let mut c = Ctx { pos: game(&[]).pos, dice: Rolls(rolls, 0), path: Path::EMPTY };
        c.pos.g.home_playing = true;
        c.pos.turn[1].apothecaries = apos;
        let mut e = Entry::new(StepId::ApothecaryMultiple);
        for &(s, base, request) in results {
            let r = Injury { defender: s, mode: ApothecaryMode::Defender, base, attacker: ATT, kind: kind::BLOCK, request, armor_broken: true };
            apothecary_multiple::set_param(&mut e, &Param { key: ParamKey::InjuryResult, v: r.pack() });
        }
        (c, e)
    }

    /// step_apothecary_multiple.rs `a_regenerated_casualty_is_still_applied`: a casualty of a
    /// player with Regeneration rolls one D6 first; 4 or more makes him a reserve (in his box),
    /// written after the other results and applied first; 3 or less (no re-roll to offer: the
    /// away team does not play) leaves the casualty, applied after the results of the players
    /// without the skill.
    #[test]
    fn a_regenerated_casualty_is_applied_first() {
        use crate::pstate::{RESERVE, SERIOUS_INJURY};
        use apothecary_multiple::{result, status, status_of, PH_REGEN_DONE};
        for (roll, base) in [(4, RESERVE), (3, SERIOUS_INJURY)] {
            let rolls: &'static [i32] = if roll == 4 { &[4] } else { &[3] };
            let (mut c, mut e) = casualties(rolls, &[(D1, SERIOUS_INJURY, false), (D2, crate::pstate::KNOCKED_OUT, false)], 0);
            let mut skills = SkillSet::EMPTY;
            skills.insert(SkillId::Regeneration);
            c.pos.players[D1 as usize].set_skills(skills);
            let mut fx = Fx::new();
            assert_eq!(apothecary_multiple::start(&mut c, &mut e, &mut fx), Flow::Next);
            assert_eq!(c.dice.main_calls(), 1);
            assert_eq!(c.pos.board.state(D1).map(|s| s.base()), Some(base));
            assert_eq!(c.pos.board.state(D2).map(|s| s.base()), Some(crate::pstate::KNOCKED_OUT));
            assert_ne!(e.phase & PH_REGEN_DONE, 0);
            // D2 (no Regeneration) first, then D1.
            assert_eq!((result(&e, 0).map(|r| r.defender), result(&e, 1).map(|r| r.defender)), (Some(D2), Some(D1)));
            let st = if roll == 4 { status::REGENERATED } else { status::FRESH };
            assert_eq!(status_of(&e, 1), st);
        }
        // A knock-out rolls nothing.
        let (mut c, mut e) = casualties(&[], &[(D1, crate::pstate::KNOCKED_OUT, false)], 0);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::Regeneration);
        c.pos.players[D1 as usize].set_skills(skills);
        assert_eq!(apothecary_multiple::start(&mut c, &mut e, &mut Fx::new()), Flow::Next);
        assert_eq!(c.dice.main_calls(), 0);
    }

    /// D1 and D2 (the away team, the step's) with Regeneration; the away team with `mortuary`
    /// Mortuary Assistant uses.
    fn regenerating_pair<D: Dice>(c: &mut Ctx<D>, mortuary: i8) {
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::Regeneration);
        for s in [D1, D2] {
            c.pos.players[s as usize].set_skills(skills);
        }
        c.pos.turn[1].mortuary_left = mortuary;
        if mortuary > 0 {
            c.pos.turn[1].inducements |= crate::state::ind::REGENERATION;
        }
    }

    fn regen_answer(t: i16, s: Option<Slot>) -> Action {
        Action::new(act::USE_INDUCEMENT, t, s.map_or(0, |s| s as i16 + 1))
    }

    /// step_apothecary_multiple.rs `several_failed_regenerations_are_asked_together`: two failed
    /// Regenerations a Regeneration inducement could re-roll are asked about in one dialog (the
    /// results stay before regeneration); declined (no player), both stand and nothing is rolled.
    #[test]
    fn several_failed_regenerations_are_asked_together() {
        use crate::pstate::SERIOUS_INJURY;
        use crate::steps::init_inducement::ty;
        use apothecary_multiple::{pre, regen_question, RegenAsk};
        let (mut c, mut e) = casualties(&[3, 3], &[(D1, SERIOUS_INJURY, false), (D2, SERIOUS_INJURY, false)], 0);
        regenerating_pair(&mut c, 1);
        assert_eq!(apothecary_multiple::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert_eq!(regen_question(&c.pos, &e), Some(RegenAsk::Several(ty::MORTUARY_ASSISTANT, 0b11)));
        assert!(pre(&e, 0) && pre(&e, 1));
        assert_eq!(apothecary_multiple::command(&mut c, &mut e, &regen_answer(ty::MORTUARY_ASSISTANT, None), &mut Fx::new()), Flow::Next);
        assert_eq!((c.dice.main_calls(), c.pos.turn[1].mortuary_left), (2, 1));
        assert_eq!(c.pos.board.state(D1).map(|s| s.base()), Some(SERIOUS_INJURY));
        assert_eq!(c.pos.board.state(D2).map(|s| s.base()), Some(SERIOUS_INJURY));
    }

    /// step_apothecary_multiple.rs `a_chosen_regeneration_is_re_rolled_with_the_inducement`: the
    /// chosen player's Regeneration is rolled again with the inducement (a use spent); a success
    /// takes his result out of the list; the other failure, with no re-roll left, stands.
    #[test]
    fn a_chosen_regeneration_is_re_rolled_with_the_inducement() {
        use crate::pstate::{RESERVE, SERIOUS_INJURY};
        use crate::steps::init_inducement::ty;
        use apothecary_multiple::{pre, result};
        let (mut c, mut e) = casualties(&[3, 3, 5], &[(D1, SERIOUS_INJURY, false), (D2, SERIOUS_INJURY, false)], 0);
        regenerating_pair(&mut c, 1);
        assert_eq!(apothecary_multiple::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert_eq!(apothecary_multiple::command(&mut c, &mut e, &regen_answer(ty::MORTUARY_ASSISTANT, Some(D1)), &mut Fx::new()), Flow::Next);
        assert_eq!((c.dice.main_calls(), c.pos.turn[1].mortuary_left), (3, 0));
        assert_eq!(c.pos.turn[1].inducements & crate::state::ind::REGENERATION, 0);
        assert_eq!(c.pos.board.state(D1).map(|s| s.base()), Some(RESERVE));
        assert_eq!(c.pos.board.state(D2).map(|s| s.base()), Some(SERIOUS_INJURY));
        assert_eq!((result(&e, 0).map(|r| r.defender), result(&e, 1)), (Some(D2), None));
        // D2 has no re-roll left: it stayed before regeneration (no question).
        assert!(pre(&e, 0));
    }

    /// One failed Regeneration with the inducement (DialogUseInducement): the result after the
    /// one without the skill keeps its mark in its high word; a failed re-roll leaves the
    /// casualty, passed.
    #[test]
    fn one_failed_regeneration_is_offered_the_inducement() {
        use crate::pstate::{KNOCKED_OUT, SERIOUS_INJURY};
        use crate::steps::init_inducement::ty;
        use apothecary_multiple::{pre, regen_question, RegenAsk};
        // D2's knock-out rolls nothing and comes first (both players have the skill).
        let (mut c, mut e) = casualties(&[3, 2], &[(D2, KNOCKED_OUT, false), (D1, SERIOUS_INJURY, false)], 0);
        regenerating_pair(&mut c, 2);
        assert_eq!(apothecary_multiple::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert_eq!(regen_question(&c.pos, &e), Some(RegenAsk::Inducement(ty::MORTUARY_ASSISTANT, 1)));
        assert!(!pre(&e, 0) && pre(&e, 1));
        // A player without a result here declines.
        let mut declined = (Ctx { pos: c.pos.clone(), dice: Rolls(c.dice.0, c.dice.1), path: c.path }, e);
        assert_eq!(apothecary_multiple::command(&mut declined.0, &mut declined.1, &regen_answer(ty::MORTUARY_ASSISTANT, Some(MATE)), &mut Fx::new()), Flow::Next);
        assert_eq!(declined.0.pos.turn[1].mortuary_left, 2);
        assert_eq!(apothecary_multiple::command(&mut c, &mut e, &regen_answer(ty::MORTUARY_ASSISTANT, Some(D1)), &mut Fx::new()), Flow::Next);
        assert_eq!((c.dice.main_calls(), c.pos.turn[1].mortuary_left), (2, 1));
        assert_eq!(c.pos.board.state(D1).map(|s| s.base()), Some(SERIOUS_INJURY));
    }

    /// One failed Regeneration of the playing team without an inducement: the team re-roll is
    /// offered (`regen_reroll_pending`); declined, the casualty stands; used, the re-roll is
    /// spent and a fresh die of 4 takes the only result out: the step goes on at once.
    #[test]
    fn one_failed_regeneration_of_the_playing_team_is_offered_the_team_re_roll() {
        use crate::pstate::{RESERVE, SERIOUS_INJURY};
        use apothecary_multiple::{regen_question, result, RegenAsk};
        for (rolls, answer, base) in [
            (&[3][..], act::DECLINE_RE_ROLL, SERIOUS_INJURY),
            (&[3, 4][..], act::USE_RE_ROLL, RESERVE),
        ] {
            let rolls: &'static [i32] = if rolls.len() == 1 { &[3] } else { &[3, 4] };
            let (mut c, mut e) = casualties(rolls, &[(D1, SERIOUS_INJURY, false)], 0);
            regenerating_pair(&mut c, 0);
            // The away team plays: the step is the acting team's.
            c.pos.g.home_playing = false;
            apothecary_multiple::set_param(&mut e, &Param { key: ParamKey::ActingTeam, v: 1 });
            c.pos.turn[1].rerolls = 1;
            assert_eq!(apothecary_multiple::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue, "{answer}");
            assert_eq!(regen_question(&c.pos, &e), Some(RegenAsk::Offer(0)));
            assert_eq!(apothecary_multiple::command(&mut c, &mut e, &Action::new(answer, 0, 0), &mut Fx::new()), Flow::Next);
            assert_eq!(c.pos.board.state(D1).map(|s| s.base()), Some(base));
            if answer == act::USE_RE_ROLL {
                assert_eq!((c.pos.turn[1].rerolls, result(&e, 0)), (0, None));
            }
        }
    }

    /// The away team (the step's) with `n` Bretonnian Pastries.
    fn with_pastries<D: Dice>(c: &mut Ctx<D>, n: i8) {
        c.pos.turn[1].inducements |= crate::state::ind::KNOCKOUT_RESERVE;
        c.pos.turn[1].pastries_left = n;
    }

    fn pastries_for(s: Slot) -> Action {
        Action::new(act::USE_INDUCEMENT, crate::steps::init_inducement::ty::BRETONNIAN_PASTRIES, s as i16 + 1)
    }

    /// step_apothecary_multiple.rs
    /// `knock_outs_without_apothecary_are_offered_the_pastries_from_the_switch_on` and
    /// `the_apothecary_offer_carries_the_pastries_for_a_knock_out`: knocked-out players without
    /// an apothecary offer get the pastries on their own in the dialog (WAIT_FOR_PASTRIES_USE);
    /// a knock-out the coach is asked an apothecary for gets them in the same description, a
    /// NO_APOTHECARY knock-out is added on its own. Without pastries the knock-outs apply.
    #[test]
    fn knock_outs_are_offered_the_pastries() {
        use crate::pstate::KNOCKED_OUT;
        use apothecary_multiple::{status, status_of, PH_OFFER};
        let (mut c, mut e) = casualties(&[], &[(D1, KNOCKED_OUT, false), (D2, KNOCKED_OUT, false)], 0);
        assert_eq!(apothecary_multiple::start(&mut c, &mut e, &mut Fx::new()), Flow::Next);
        assert_eq!(c.pos.board.state(D1).map(|s| s.base()), Some(KNOCKED_OUT));
        let (mut c, mut e) = casualties(&[], &[(D1, KNOCKED_OUT, false), (D2, KNOCKED_OUT, false)], 0);
        with_pastries(&mut c, 1);
        assert_eq!(apothecary_multiple::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert_eq!((status_of(&e, 0), status_of(&e, 1)), (status::WAIT_FOR_PASTRIES_USE, status::WAIT_FOR_PASTRIES_USE));
        assert_eq!(e.phase & 7 * PH_OFFER, 3 * PH_OFFER);
        // With an apothecary for D1.
        let (mut c, mut e) = casualties(&[], &[(D1, KNOCKED_OUT, true), (D2, KNOCKED_OUT, false)], 1);
        with_pastries(&mut c, 1);
        assert_eq!(apothecary_multiple::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert_eq!((status_of(&e, 0), status_of(&e, 1)), (status::WAIT_FOR_APOTHECARY_USE, status::WAIT_FOR_PASTRIES_USE));
        assert_eq!(e.phase & 7 * PH_OFFER, 3 * PH_OFFER);
    }

    /// step_apothecary_multiple.rs `used_pastries_put_one_player_in_reserves_and_the_other_is_asked_again`
    /// and `a_failed_pastries_roll_asks_again_while_any_are_left`: the pastries for one player
    /// roll a D6 (2 or more: the reserves), the other offer is put back and made again while
    /// pastries are left; the decline then applies the knock-out. A failed roll asks again while
    /// any are left; with none left the knock-out applies.
    #[test]
    fn used_pastries_put_one_player_in_the_reserves() {
        use crate::pstate::{KNOCKED_OUT, RESERVE};
        use apothecary_multiple::{status, status_of, PH_OFFER};
        let (mut c, mut e) = casualties(&[2], &[(D1, KNOCKED_OUT, false), (D2, KNOCKED_OUT, false)], 0);
        with_pastries(&mut c, 2);
        apothecary_multiple::start(&mut c, &mut e, &mut Fx::new());
        assert_eq!(apothecary_multiple::command(&mut c, &mut e, &pastries_for(D1), &mut Fx::new()), Flow::Continue);
        assert_eq!((status_of(&e, 0), status_of(&e, 1)), (status::USE_PASTRIES, status::WAIT_FOR_PASTRIES_USE));
        assert_eq!(e.phase & 7 * PH_OFFER, 2 * PH_OFFER, "only D2 is asked again");
        assert_eq!(c.pos.turn[1].pastries_left, 1);
        let ack = Action::new(act::ACKNOWLEDGE, 0, 0);
        assert_eq!(apothecary_multiple::command(&mut c, &mut e, &ack, &mut Fx::new()), Flow::Next);
        assert_eq!(c.pos.board.state(D1).map(|s| s.base()), Some(RESERVE));
        assert_eq!(c.pos.board.state(D2).map(|s| s.base()), Some(KNOCKED_OUT));
        // A failed roll.
        let (mut c, mut e) = casualties(&[1, 1], &[(D1, KNOCKED_OUT, false)], 0);
        with_pastries(&mut c, 2);
        apothecary_multiple::start(&mut c, &mut e, &mut Fx::new());
        assert_eq!(apothecary_multiple::command(&mut c, &mut e, &pastries_for(D1), &mut Fx::new()), Flow::Continue);
        assert_eq!(status_of(&e, 0), status::WAIT_FOR_PASTRIES_USE);
        assert_eq!(apothecary_multiple::command(&mut c, &mut e, &pastries_for(D1), &mut Fx::new()), Flow::Next);
        assert_eq!(c.pos.board.state(D1).map(|s| s.base()), Some(KNOCKED_OUT));
        assert_eq!(c.pos.turn[1].inducements & crate::state::ind::KNOCKOUT_RESERVE, 0);
    }

    /// step_apothecary_multiple.rs `pastries_for_a_player_not_offered_them_are_unhandled`: the
    /// dialog stays, nothing is rolled.
    #[test]
    fn pastries_for_a_player_not_offered_them_change_nothing() {
        use crate::pstate::KNOCKED_OUT;
        let (mut c, mut e) = casualties(&[], &[(D1, KNOCKED_OUT, false)], 0);
        with_pastries(&mut c, 1);
        apothecary_multiple::start(&mut c, &mut e, &mut Fx::new());
        let before = e;
        assert_eq!(apothecary_multiple::command(&mut c, &mut e, &pastries_for(D2), &mut Fx::new()), Flow::Continue);
        assert_eq!((e, c.dice.main_calls(), c.pos.turn[1].pastries_left), (before, 0, 1));
    }

    /// step_apothecary_multiple.rs `a_double_attacker_down_gets_the_pastries_once_and_they_decide_the_outcome`:
    /// a player with two knock-outs (the acting team's) is offered the pastries once;
    /// successful pastries decide his outcome.
    #[test]
    fn a_double_attacker_down_gets_the_pastries_once() {
        use crate::pstate::{KNOCKED_OUT, RESERVE};
        use apothecary_multiple::{status, status_of, ACTING, RESULTS};
        let (mut c, mut e) = casualties(&[4], &[(D1, KNOCKED_OUT, false), (D1, KNOCKED_OUT, false)], 0);
        c.pos.g.home_playing = false;
        e.p[RESULTS + 1] |= ACTING;
        with_pastries(&mut c, 1);
        assert_eq!(apothecary_multiple::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert_eq!((status_of(&e, 0), status_of(&e, 1)), (status::WAIT_FOR_PASTRIES_USE, status::FRESH));
        assert_eq!(apothecary_multiple::command(&mut c, &mut e, &pastries_for(D1), &mut Fx::new()), Flow::Next);
        assert_eq!(c.pos.board.state(D1).map(|s| s.base()), Some(RESERVE));
    }

    /// `retain` at the start drops the other team's results unread (step_apothecary_multiple.rs
    /// `start` keeps its own team's): before the start the read view holds only the step's own
    /// team's results, in their places; after it, all the step holds.
    #[test]
    fn a_step_that_has_not_started_reads_only_its_own_teams_results() {
        use apothecary_multiple::{read_view, result, PH_REGEN_DONE};
        let (c, mut e) = casualties(&[], &[(ATT, crate::pstate::BADLY_HURT, false), (D1, crate::pstate::BADLY_HURT, false)], 0);
        let v = read_view(&c.pos, &e);
        assert_eq!((result(&v, 0), result(&v, 1).map(|r| r.defender)), (None, Some(D1)));
        e.phase |= PH_REGEN_DONE;
        assert_eq!(read_view(&c.pos, &e), e);
    }

    /// step_apothecary_multiple.rs `multi_block_casualties_ask_for_the_apothecary` and
    /// `acknowledge_clears_wait_for_apo_use`: the casualties the team can patch up wait in one
    /// dialog; the decline applies them and spends nothing. Without an apothecary nobody is
    /// asked.
    #[test]
    fn multi_block_casualties_ask_for_the_apothecary() {
        use crate::pstate::{BADLY_HURT, SERIOUS_INJURY};
        use apothecary_multiple::{status, status_of};
        let (mut c, mut e) = casualties(&[], &[(D1, SERIOUS_INJURY, true), (D2, BADLY_HURT, true)], 1);
        assert_eq!(apothecary_multiple::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert_eq!((status_of(&e, 0), status_of(&e, 1)), (status::WAIT_FOR_APOTHECARY_USE, status::WAIT_FOR_APOTHECARY_USE));
        let ack = Action::new(act::ACKNOWLEDGE, 0, 0);
        assert_eq!(apothecary_multiple::command(&mut c, &mut e, &ack, &mut Fx::new()), Flow::Next);
        assert_eq!(c.pos.turn[1].apothecaries, 1, "declined: none used");
        assert_eq!(c.pos.board.state(D1).map(|s| s.base()), Some(SERIOUS_INJURY));
        assert_eq!(c.pos.board.state(D2).map(|s| s.base()), Some(BADLY_HURT));
        let (mut c, mut e) = casualties(&[], &[(D1, SERIOUS_INJURY, true)], 0);
        assert_eq!(apothecary_multiple::start(&mut c, &mut e, &mut Fx::new()), Flow::Next);
        assert_eq!(c.pos.board.state(D1).map(|s| s.base()), Some(SERIOUS_INJURY));
    }

    /// step_apothecary_multiple.rs `a_multi_block_serious_injury_asks_which_keyword_to_get_even_with`
    /// (engine self-play options2 goblin v undead seed 47048: the declined apothecaries, then
    /// the question): a serious injury by an attacker with several keywords the player can get
    /// even with waits in the keyword question (the results applied first); the answer of that
    /// player pushes the GETTING_EVEN step of the keyword and ends the step. Another player's
    /// answer, or another command in the question, is not ported; one keyword needs no question.
    #[test]
    fn a_serious_injury_asks_which_keyword_to_get_even_with() {
        use crate::pstate::{BADLY_HURT, SERIOUS_INJURY};
        use crate::state::{keyword, opt};
        use apothecary_multiple::{status, status_of, PH_KEYWORD_ASKED};
        let asked = |keywords: u64| {
            let (mut c, mut e) = casualties(&[], &[(D1, SERIOUS_INJURY, true), (D2, BADLY_HURT, true)], 1);
            c.pos.g.options |= opt::ENABLE_GETTING_EVEN;
            c.pos.players[ATT as usize].get_even = keywords;
            assert_eq!(apothecary_multiple::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
            let mut fx = Fx::new();
            let flow = apothecary_multiple::command(&mut c, &mut e, &Action::new(act::ACKNOWLEDGE, 0, 0), &mut fx);
            (c, e, fx, flow)
        };
        let (human, undead) = (17u8, 40u8);
        let (mut c, mut e, fx, flow) = asked(1 << human | 1 << undead);
        assert_eq!(flow, Flow::Continue);
        assert!(fx.pushed().is_empty());
        assert_ne!(e.phase & PH_KEYWORD_ASKED, 0);
        assert_eq!(status_of(&e, 0), status::WAIT_FOR_GETTING_EVEN);
        // In the question the step holds the waiting result alone, as the engine does.
        assert_eq!(apothecary_multiple::result(&e, 0), Some(apothecary_multiple::keyword_result(D1, ATT)));
        assert_eq!(apothecary_multiple::result(&e, 1), None);
        // The loader: the same entry from the dialog's player and keywords (the step loaded with
        // its results applied, none held).
        {
            use apothecary_multiple::{load_keyword_question, PH_REGEN_DONE, RESULTS};
            let mut loaded = Entry::new(StepId::ApothecaryMultiple);
            loaded.p[RESULTS + 1] = e.p[RESULTS + 1] & apothecary_multiple::ACTING;
            assert!(!load_keyword_question(&c.pos, &mut loaded.clone(), D1, 1 << human | 1 << undead), "before the regeneration pass");
            loaded.phase |= PH_REGEN_DONE;
            assert!(!load_keyword_question(&c.pos, &mut loaded.clone(), D1, 1 << human), "no attacker offers that");
            assert!(load_keyword_question(&c.pos, &mut loaded, D1, 1 << human | 1 << undead));
            assert_eq!((loaded.p, loaded.phase), (e.p, e.phase));
            // A team-mate before the attacker offering the same keywords (seed 47048: several
            // undead players alike): the step and the loader both hold the first of them.
            let (mut c2, mut e2) = casualties(&[], &[(D1, SERIOUS_INJURY, true), (D2, BADLY_HURT, true)], 1);
            c2.pos.g.options |= opt::ENABLE_GETTING_EVEN;
            c2.pos.players[ATT as usize].get_even = 1 << human | 1 << undead;
            c2.pos.players[0].get_even = 1 << human | 1 << undead;
            assert_eq!(apothecary_multiple::start(&mut c2, &mut e2, &mut Fx::new()), Flow::Continue);
            assert_eq!(apothecary_multiple::command(&mut c2, &mut e2, &Action::new(act::ACKNOWLEDGE, 0, 0), &mut Fx::new()), Flow::Continue);
            assert_eq!(apothecary_multiple::result(&e2, 0), Some(apothecary_multiple::keyword_result(D1, 0)));
            let mut loaded2 = Entry::new(StepId::ApothecaryMultiple);
            loaded2.p[RESULTS + 1] = e2.p[RESULTS + 1] & apothecary_multiple::ACTING;
            loaded2.phase |= PH_REGEN_DONE;
            assert!(load_keyword_question(&c2.pos, &mut loaded2, D1, 1 << human | 1 << undead));
            assert_eq!((loaded2.p, loaded2.phase), (e2.p, e2.phase));
        }
        assert_eq!(c.pos.board.state(D1).map(|s| s.base()), Some(SERIOUS_INJURY));
        assert_eq!(c.pos.board.state(D2).map(|s| s.base()), Some(BADLY_HURT));
        let answer = |s: Slot, k: u8| Action::new(act::KEYWORD_SELECTION, s as i16, k as i16);
        for wrong in [answer(D2, human), Action::new(act::ACKNOWLEDGE, 0, 0), Action::new(act::KEYWORD_SELECTION, D1 as i16, keyword::COUNT as i16)] {
            assert_eq!(apothecary_multiple::command(&mut c, &mut e.clone(), &wrong, &mut Fx::new()), Flow::Unported, "{wrong:?}");
        }
        let mut fx = Fx::new();
        assert_eq!(apothecary_multiple::command(&mut c, &mut e, &answer(D1, undead), &mut fx), Flow::Next);
        assert_eq!(fx.pushed(), &[crate::steps::getting_even::entry(D1, undead)]);
        // One keyword: its step at once.
        let (_, e, fx, flow) = asked(1 << human);
        assert_eq!((flow, e.phase & PH_KEYWORD_ASKED), (Flow::Next, 0));
        assert_eq!(fx.pushed(), &[crate::steps::getting_even::entry(D1, human)]);
    }

    /// (m37 r12) step_apothecary_multiple.rs :674-722: `gettingEvenResults` holds one entry per
    /// serious injury and `availableKeywordsMap` one per player (the last result's keywords);
    /// the single-keyword loop walks a copy of the list, so every entry with one keyword pushes
    /// its own GETTING_EVEN sequence, in the list's order. Two targets hurt seriously: two
    /// pushes. One player hurt twice (the attacker of two Both Downs): two pushes with the
    /// keywords of his last result, or two questions that both offer them.
    #[test]
    fn several_getting_even_results_push_or_ask_each() {
        use crate::injury::{kind, Injury};
        use crate::pstate::SERIOUS_INJURY;
        use crate::state::opt;
        use apothecary_multiple::{status, status_of, PH_KEYWORD_ASKED};
        let (human, undead, orc) = (17u8, 40u8, 30u8);
        // Two targets.
        let (mut c, mut e) = casualties(&[], &[(D1, SERIOUS_INJURY, false), (D2, SERIOUS_INJURY, false)], 0);
        c.pos.g.options |= opt::ENABLE_GETTING_EVEN;
        c.pos.players[ATT as usize].get_even = 1 << human;
        let mut fx = Fx::new();
        assert_eq!(apothecary_multiple::start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!(fx.pushed(), &[crate::steps::getting_even::entry(D1, human), crate::steps::getting_even::entry(D2, human)]);
        // The attacker hurt twice, by D1 (orc) and by D2 (human then undead).
        let twice = |d1: u64, d2: u64| {
            let mut c = Ctx { pos: game(&[]).pos, dice: Rolls(&[], 0), path: Path::EMPTY };
            c.pos.g.home_playing = true;
            c.pos.g.options |= opt::ENABLE_GETTING_EVEN;
            c.pos.players[D1 as usize].get_even = d1;
            c.pos.players[D2 as usize].get_even = d2;
            let mut e = Entry::new(StepId::ApothecaryMultiple);
            apothecary_multiple::set_param(&mut e, &Param { key: ParamKey::ActingTeam, v: 1 });
            for by in [D1, D2] {
                let r = Injury { defender: ATT, mode: ApothecaryMode::Attacker, base: SERIOUS_INJURY, attacker: by, kind: kind::BLOCK, request: false, armor_broken: true };
                apothecary_multiple::set_param(&mut e, &Param { key: ParamKey::InjuryResult, v: r.pack() });
            }
            let mut fx = Fx::new();
            let flow = apothecary_multiple::start(&mut c, &mut e, &mut fx);
            (e, fx, flow)
        };
        let (_, fx, flow) = twice(1 << orc, 1 << human);
        assert_eq!(flow, Flow::Next);
        assert_eq!(fx.pushed(), &[crate::steps::getting_even::entry(ATT, human), crate::steps::getting_even::entry(ATT, human)]);
        let (e, fx, flow) = twice(1 << orc, 1 << human | 1 << undead);
        assert_eq!((flow, fx.pushed().len()), (Flow::Continue, 0));
        assert_ne!(e.phase & PH_KEYWORD_ASKED, 0);
        for i in 0..2 {
            assert_eq!(status_of(&e, i), status::WAIT_FOR_GETTING_EVEN);
            assert_eq!(apothecary_multiple::result(&e, i).map(|r| (r.defender, r.attacker)), Some((ATT, D2)));
        }
        // The last result with one keyword decides for both: two pushes.
        let (_, fx, _) = twice(1 << human | 1 << undead, 1 << orc);
        assert_eq!(fx.pushed(), &[crate::steps::getting_even::entry(ATT, orc), crate::steps::getting_even::entry(ATT, orc)]);
    }

    /// (m37 r12) step_apothecary_multiple.rs :696-762 and CLIENT_POSITION_SELECTION
    /// (:1243-1255): a dead player of the step's team whose opponents can raise him with two
    /// positions waits in the RAISE_DEAD question of the raising team (the results applied, none
    /// held); its answer raises him as that position and ends the step, or opens the keyword
    /// question that waited behind it. Another team's position, one off the table or another
    /// command is not ported.
    #[test]
    fn a_dead_player_with_two_raise_positions_asks_the_raising_team() {
        use crate::pstate::{RIP, SERIOUS_INJURY};
        use crate::state::opt;
        use apothecary_multiple::{keyword_question, result, PH_KEYWORD_ASKED, PH_RAISE_ASKED};
        let raise_game = |results: &[(Slot, u32, bool)]| {
            let (mut c, e) = casualties(&[], results, 0);
            c.pos.g.team_players = [11, 11];
            c.pos.g.masters_of_undeath = [true, false];
            let mut r = crate::players::Raise::NONE;
            r.held = [true, false];
            r.n = [2, 0];
            r.slot = [11, NO_SLOT];
            r.cands[0][0] = player(3, &[]);
            r.cands[0][1] = player(4, &[]);
            c.pos.players.set_raise(r);
            (c, e)
        };
        let (mut c, mut e) = raise_game(&[(D1, RIP, false)]);
        assert_eq!(apothecary_multiple::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert_eq!(e.phase & (PH_RAISE_ASKED | PH_KEYWORD_ASKED), PH_RAISE_ASKED);
        assert!((0..apothecary_multiple::MAX).all(|i| result(&e, i).is_none()));
        assert_eq!(c.pos.board.state(D1).map(|s| s.base()), Some(RIP));
        assert_eq!(apothecary_multiple::raising_team(&c.pos, &e), 0);
        // The loader holds the same.
        {
            let mut loaded = Entry::new(StepId::ApothecaryMultiple);
            loaded.phase |= apothecary_multiple::PH_REGEN_DONE;
            assert!(!apothecary_multiple::load_raise_question(&c.pos, &mut loaded.clone(), false));
            assert!(apothecary_multiple::load_raise_question(&c.pos, &mut loaded, true));
            assert!(apothecary_multiple::load_waiting_behind_raise(&c.pos, &mut loaded, &[]));
            assert_eq!((loaded.p, loaded.phase), (e.p, e.phase));
        }
        let pick = |a: i16, b: i16| Action::new(act::POSITION_SELECTION, a, b);
        for wrong in [pick(0, 0), pick(2, 1), Action::new(act::ACKNOWLEDGE, 0, 0), Action::new(act::KEYWORD_SELECTION, D1 as i16, 0)] {
            assert_eq!(apothecary_multiple::command(&mut c, &mut e.clone(), &wrong, &mut Fx::new()), Flow::Unported, "{wrong:?}");
            assert_eq!(c.pos.g.raised, [false, false]);
        }
        assert_eq!(apothecary_multiple::command(&mut c, &mut e, &pick(1, 1), &mut Fx::new()), Flow::Next);
        assert_eq!((c.pos.g.raised, c.pos.g.team_players), ([true, false], [12, 11]));
        assert!(c.pos.board.state(11).is_some());
        assert_eq!(c.pos.players[11].stats[crate::state::stat::ST], 4);
        // A serious injury with a keyword question behind the raise.
        let (mut c, mut e) = raise_game(&[(D1, RIP, false), (D2, SERIOUS_INJURY, false)]);
        c.pos.g.options |= opt::ENABLE_GETTING_EVEN;
        c.pos.players[ATT as usize].get_even = 1 << 17 | 1 << 40;
        assert_eq!(apothecary_multiple::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert_eq!(e.phase & (PH_RAISE_ASKED | PH_KEYWORD_ASKED), PH_RAISE_ASKED | PH_KEYWORD_ASKED);
        assert_eq!(keyword_question(&c.pos, &e), None, "the position question comes first");
        {
            let mut loaded = Entry::new(StepId::ApothecaryMultiple);
            loaded.phase |= apothecary_multiple::PH_REGEN_DONE;
            assert!(apothecary_multiple::load_raise_question(&c.pos, &mut loaded, true));
            assert!(apothecary_multiple::load_waiting_behind_raise(&c.pos, &mut loaded, &[(D2, 1 << 17 | 1 << 40)]));
            assert_eq!((loaded.p, loaded.phase), (e.p, e.phase));
        }
        assert_eq!(apothecary_multiple::command(&mut c, &mut e, &pick(0, 1), &mut Fx::new()), Flow::Continue);
        assert_eq!(keyword_question(&c.pos, &e), Some((D2, 1 << 17 | 1 << 40)));
    }

    /// step_apothecary_multiple.rs `a_knocked_out_or_badly_hurt_defender_is_cured_without_a_choice`
    /// and the CLIENT_USE_APOTHECARY arms of `handle_command`: the apothecary used for one
    /// player spends the team's apothecary and the others are asked again (none left: they go
    /// without); a badly hurt player is a reserve without a roll; a serious injury rolls the
    /// casualty again (a **D16** and a **D6**) and a new casualty waits for the choice, whose
    /// decline keeps the first result.
    #[test]
    fn the_apothecary_cures_and_offers_the_choice() {
        use crate::pstate::{BADLY_HURT, RESERVE, SERIOUS_INJURY};
        use apothecary_multiple::{status, status_of};
        let (mut c, mut e) = casualties(&[], &[(D1, SERIOUS_INJURY, true), (D2, BADLY_HURT, true)], 1);
        assert_eq!(apothecary_multiple::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        let use_for = |s: Slot, yes: bool| Action::new(act::USE_APOTHECARY, s as i16, yes as i16);
        assert_eq!(apothecary_multiple::command(&mut c, &mut e, &use_for(D2, true), &mut Fx::new()), Flow::Next);
        assert_eq!(c.dice.main_calls(), 0);
        assert_eq!(c.pos.turn[1].apothecaries, 0);
        assert_eq!(c.pos.board.state(D2).map(|s| s.base()), Some(RESERVE));
        assert_eq!(c.pos.board.state(D1).map(|s| s.base()), Some(SERIOUS_INJURY));
        // The serious injury rolls again: 10 on the D16 is a serious injury again, the choice.
        let (mut c, mut e) = casualties(&[10, 1], &[(D1, SERIOUS_INJURY, true)], 1);
        assert_eq!(apothecary_multiple::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert_eq!(apothecary_multiple::command(&mut c, &mut e, &use_for(D1, true), &mut Fx::new()), Flow::Continue);
        assert_eq!((c.dice.main_calls(), status_of(&e, 0)), (2, status::WAIT_FOR_APOTHECARY_CHOICE));
        // Accepting there changes nothing (the engine waits on).
        assert_eq!(apothecary_multiple::command(&mut c, &mut e, &use_for(D1, true), &mut Fx::new()), Flow::Continue);
        assert_eq!(apothecary_multiple::command(&mut c, &mut e, &use_for(D1, false), &mut Fx::new()), Flow::Next);
        assert_eq!(c.pos.board.state(D1).map(|s| s.base()), Some(SERIOUS_INJURY));
        // A badly hurt on the D16 (8 or less): cured, a reserve.
        let (mut c, mut e) = casualties(&[8, 1], &[(D1, SERIOUS_INJURY, true)], 1);
        assert_eq!(apothecary_multiple::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert_eq!(apothecary_multiple::command(&mut c, &mut e, &use_for(D1, true), &mut Fx::new()), Flow::Next);
        assert_eq!(c.pos.board.state(D1).map(|s| s.base()), Some(RESERVE));
    }

    /// (m37 r8) step_double_strength.rs `with_indomitable_and_target_prompts`,
    /// `use_indomitable_publishes_double_target`, `use_skill_false_still_applies_double_strength_
    /// matching_java`, `no_indomitable_next_step`: one Dauntless success and an unused Indomitable
    /// wait in the skill-use dialog; either answer marks the skill and doubles the player's
    /// strength; another command goes on without it; two successes (the player choice) are not
    /// ported.
    #[test]
    fn the_indomitable_dialog_doubles_the_one_target() {
        let dauntless = |e: &mut Entry, s: Slot| double_strength::set_param(e, &Param { key: ParamKey::PlayerIdDauntlessSuccess, v: s as i32 });
        // Without Indomitable: the next step.
        let mut c = game(&[]);
        let mut e = Entry::new(StepId::DoubleStrength);
        assert_eq!(dauntless(&mut e, D2), Recv::Pass);
        assert_eq!(double_strength::start(&mut c, &mut e, &mut Fx::new()), Flow::Next);
        for answer in [0, 1] {
            let mut c = game(&[]);
            c.pos.players[ATT as usize] = player(3, &[SkillId::Indomitable]);
            let mut e = Entry::new(StepId::DoubleStrength);
            dauntless(&mut e, D2);
            assert_eq!(double_strength::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
            let mut fx = Fx::new();
            let a = Action::new(act::USE_SKILL, answer, SkillId::Indomitable as i16);
            assert_eq!(double_strength::command(&mut c, &mut e, &a, &mut fx), Flow::Next);
            assert_eq!(fx.published(0), Some(Param { key: ParamKey::DoubleTargetStrengthForPlayer, v: D2 as i32 }));
            assert!(c.pos.used[ATT as usize].has(SkillId::Indomitable));
            assert_eq!(e.p[double_strength::PLAYERS], 0);
        }
        // Another command: no doubling, the skill unused.
        let mut c = game(&[]);
        c.pos.players[ATT as usize] = player(3, &[SkillId::Indomitable]);
        let mut e = Entry::new(StepId::DoubleStrength);
        dauntless(&mut e, D2);
        let mut fx = Fx::new();
        let a = Action::new(act::USE_SKILL, 1, SkillId::Dauntless as i16);
        assert_eq!(double_strength::command(&mut c, &mut e, &a, &mut fx), Flow::Next);
        assert_eq!(fx.published(0), None);
        assert!(!c.pos.used[ATT as usize].has(SkillId::Indomitable));
        // (m37 r12) Two successes: the player choice. The step waits as the engine does
        // (step_double_strength.rs:62-81, no prompt). USE_SKILL doubles the first
        // (`player_ids.first()`, :117-120); any other command goes on without it (:148-150).
        for (a, doubled) in [(Action::new(act::USE_SKILL, 1, SkillId::Indomitable as i16), true), (Action::new(act::END_TURN, 0, 0), false)] {
            let mut c = game(&[]);
            c.pos.players[ATT as usize] = player(3, &[SkillId::Indomitable]);
            let mut e = Entry::new(StepId::DoubleStrength);
            dauntless(&mut e, D1);
            dauntless(&mut e, D2);
            assert_eq!(double_strength::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
            let mut fx = Fx::new();
            assert_eq!(double_strength::command(&mut c, &mut e, &a, &mut fx), Flow::Next);
            let want = doubled.then_some(Param { key: ParamKey::DoubleTargetStrengthForPlayer, v: D1 as i32 });
            assert_eq!(fx.published(0), want);
            assert_eq!(c.pos.used[ATT as usize].has(SkillId::Indomitable), doubled);
            assert_eq!(e.p[double_strength::PLAYERS], 0);
        }
    }
}
