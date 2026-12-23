//! `StepAnimalSavagery`: `ffb-engine/src/step/mixed/shared/step_animal_savagery.rs` with the
//! hook `skill_behaviour/bb2025/animal_savagery_behaviour.rs`.
//!
//! Ported: the catcher from a pending TARGET_COORDINATE, every path without a roll (turn mode
//! without negative traits, nobody acting, no Animal Savagery, already rolled), and the roll
//! (one d6; 2+ on a blitz or block action, else 4+) when it passes.
//!
//! The re-roll (`reroll.rs`): a failed first roll with an offer waits with the re-rolled action
//! ANIMAL_SAVAGERY and the team re-roll as source; an accept uses the source (the team re-roll,
//! with the Loner roll) and, when that works, rolls again.
//!
//! A roll that stays failed (no offer, a declined offer, a source that does not work, a failed
//! second roll), for a player without a skill to lash out at opponents: the targets are the
//! blockable players of the playing team next to him, the game's defender when he is such a
//! neighbour, and the thrown player.
//! - Nobody: the action is cancelled (`AnimalSavageryCancelActionCommand`: the turn's flag of
//!   the action, no pass coordinate), the player stands (or lies, when he was standing up)
//!   confused and inactive, the target selection failed, END_PLAYER_ACTION, to the failure label.
//! - One: he is lashed out at. Several: the step waits for the choice
//!   (`act::SAVAGERY_TARGET`) with their number in its word.
//! - The lash-out at a team-mate without the ball, with the option
//!   `animalSavageryLashOutEndsActivation` on (the default): the old defender goes out as
//!   GAZE_VICTIM_ID, the target becomes the game's defender, the injury
//!   (`injury::handle_savagery`), the action is cancelled, END_PLAYER_ACTION and
//!   USE_ALTERNATE_LABEL, the player stands (or lies) inactive, the target selection failed,
//!   and the drop-player context goes out in a steady-footing context.
//!
//! Unported: a player with a skill to lash out at opponents (the skill-use question), a
//! target of the other team, a target who holds the ball (the turn ends through three deferred
//! commands), the option off (`fallback_action`, the action goes on), an injury
//! `handle_savagery` does not hold, an offer `reroll::offer` does not decide, any other
//! command, and any command but the choice while the step holds a target list. The chosen
//! target and the lash-out answer are not held (`UNSET`; the engine writes the answer `false`,
//! which the bridge takes as unset, before it looks for targets).
//!
//! Payload: the failure label, the block defender, the thrown player and the catcher (each as
//! slot + 1, 0 = none), end turn (bit 0 of its word, the re-roll state above it, [`RR_SHIFT`],
//! the number of listed targets above that, [`IDS_SHIFT`]), and the pending target coordinate
//! (`Coord::pack` xor the packed `Coord::NONE`, so 0 = none; the engine step does not write it
//! to its JSON). The block defender, the catcher and end turn are read only on unported paths.

use crate::board::{is_home_slot, Slot, NO_SLOT};
use crate::dice::{Dice, RollKind};
use crate::enums::{Label, ParamKey, PlayerAction, SkillId, TurnMode};
use crate::geom::Coord;
use crate::injury::{handle_savagery, DropCtx, Sfc};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::{prop, SKILLS_USAGE_REGULAR};
use crate::pstate::{PRONE, STANDING};
use crate::reroll::{self, action, Answered, Offer};
use crate::rules::{Action, Ctx};
use crate::select::has_ball;
use crate::stack::Entry;
use crate::state::{ap, opt, td, Position};
use crate::steps::{Field, FieldKind, NO_PLAYER};

pub const GOTO_ON_FAILURE: usize = 0;
/// Slot + 1; 0 = none.
pub const BLOCK_DEFENDER: usize = 1;
/// Slot + 1; 0 = none.
pub const THROWN_PLAYER: usize = 2;
/// Bit 0: end turn. From [`RR_SHIFT`]: the re-roll state (`reroll` payload convention).
pub const END_TURN: usize = 3;
pub const RR_SHIFT: u8 = 1;
/// Slot + 1; 0 = none.
pub const CATCHER: usize = 4;
/// `pending_target_coordinate`: `Coord::pack() ^ NO_TARGET`; 0 = none.
pub const TARGET: usize = 5;
const NO_TARGET: i16 = Coord::NONE.pack();

/// The three players are held as slot + 1, so the loader must add 1 (0 when absent).
pub const FIELDS: &[Field] = &[
    Field::label("gotoLabelOnFailure", GOTO_ON_FAILURE),
    Field::new("blockDefenderId", BLOCK_DEFENDER, FieldKind::Player, 0).plus_one(),
    Field::new("thrownPlayerId", THROWN_PLAYER, FieldKind::Player, 0).plus_one(),
    Field::bit("endTurn", END_TURN, 0),
    reroll::action_field(END_TURN, RR_SHIFT),
    reroll::source_field(END_TURN, RR_SHIFT),
    Field::new("catcherId", CATCHER, FieldKind::Player, 0).plus_one(),
    Field::new("playerIds", END_TURN, FieldKind::Count, 0).packed(IDS_SHIFT, 4),
];
/// `AbstractStepWithReRoll`'s key that no bb2025 step sets; the chosen target (the step is
/// gone once it has one) and a lash-out answer `true`.
pub const UNSET: &[&str] = &["playerIdSingleUseReRoll", "playerId", "attackOpponent"];
/// `playerIds`: the number of listed targets, four bits of the END_TURN word above the re-roll
/// state. (The engine keeps the set only for its JSON; the prompt carries the list.)
pub const IDS_SHIFT: u8 = RR_SHIFT + reroll::BITS;
const IDS_MASK: i16 = 0xf;

/// `TurnMode::check_negatraits`.
fn check_negatraits(m: TurnMode) -> bool {
    !matches!(
        m,
        TurnMode::KickoffReturn
            | TurnMode::PassBlock
            | TurnMode::DumpOffPassBlock
            | TurnMode::BombHome
            | TurnMode::BombHomeBlitz
            | TurnMode::BombAway
            | TurnMode::BombAwayBlitz
    )
}

/// `good_conditions_for_savagery`: BLITZ_MOVE, kicking a downed player, BLITZ, a block action,
/// MULTIPLE_BLOCK, STAND_UP_BLITZ.
fn good_conditions(a: Option<PlayerAction>) -> bool {
    matches!(
        a,
        Some(
            PlayerAction::BlitzMove
                | PlayerAction::KickEmBlitz
                | PlayerAction::KickEmBlock
                | PlayerAction::Blitz
                | PlayerAction::Block
                | PlayerAction::ViciousVines
                | PlayerAction::BreatheFire
                | PlayerAction::Chainsaw
                | PlayerAction::Stab
                | PlayerAction::ProjectileVomit
                | PlayerAction::Chomp
                | PlayerAction::MultipleBlock
                | PlayerAction::StandUpBlitz
        )
    )
}

/// `util_server_steps::mark_skill_used` for the acting player: the activation's set, and the
/// player's own set when the skill's usage is tracked outside the activation.
fn mark_skill_used(pos: &mut Position, skill: SkillId) {
    pos.acting.used_skills.insert(skill);
    let regular = SKILLS_USAGE_REGULAR[skill as usize >> 6] >> (skill as usize & 63) & 1 == 1;
    if !regular {
        let slot = pos.acting.slot;
        pos.players[slot as usize].used.insert(skill);
    }
}

/// A player parameter (a slot, `NO_PLAYER` = none) as a payload word.
fn player_word(v: i32) -> i16 {
    if v == NO_PLAYER as i32 {
        0
    } else {
        v as i16 + 1
    }
}

/// `start`: the catcher, then `execute_step` (the hook of `AnimalSavageryBehaviour`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let pos = &mut ctx.pos;
    // `pending_target_coordinate.take()` -> `catcher_id = player_at(coord)`.
    if e.p[TARGET] != 0 {
        let at = Coord::unpack(e.p[TARGET] ^ NO_TARGET);
        e.p[TARGET] = 0;
        let catcher = pos.board.player_at(at);
        e.p[CATCHER] = if catcher == NO_SLOT { 0 } else { catcher as i16 + 1 };
    }
    // The chosen target (`playerId`) comes first in the engine; a step with one is not entered.
    if !check_negatraits(pos.g.turn_mode) {
        return Flow::Next;
    }
    let slot = pos.acting.slot;
    if slot == NO_SLOT {
        return Flow::Next;
    }
    if !pos.players[slot as usize].has_skill(SkillId::AnimalSavagery) {
        return Flow::Next;
    }
    match reroll::answered(pos, &mut ctx.dice, e.p[END_TURN], RR_SHIFT, action::ANIMAL_SAVAGERY) {
        Answered::Unknown => return Flow::Unported,
        // The failure branch (also after a source that did not work, which was spent).
        Answered::Failed => return failure(ctx, e, fx),
        Answered::ReRoll => {}
        // `acting_skill_used`: the activation's set or the player's own.
        Answered::First => {
            let player = &pos.players[slot as usize];
            if pos.acting.used_skills.has(SkillId::AnimalSavagery) || player.used.has(SkillId::AnimalSavagery) {
                return Flow::Next;
            }
        }
    }
    // `step.commitTargetSelection()`
    pos.commit_target();
    let roll = ctx.dice.d6(RollKind::Other);
    // `minimum_roll_confusion`
    let minimum = if good_conditions(pos.acting.action) { 2 } else { 4 };
    let successful = reroll::skill_roll_successful(roll, minimum);
    mark_skill_used(pos, SkillId::AnimalSavagery);
    if successful {
        return Flow::Next;
    }
    match reroll::ask(pos, &mut e.p[END_TURN], RR_SHIFT, action::ANIMAL_SAVAGERY) {
        Offer::Asked => Flow::Continue,
        Offer::Unknown => Flow::Unported,
        Offer::None => failure(ctx, e, fx),
    }
}

/// `AnimalSavageryCancelActionCommand::execute`: the turn's flag of the cancelled action, and
/// no pass coordinate.
fn cancel_action(pos: &mut Position) {
    use PlayerAction as A;
    let flag = match pos.acting.action {
        Some(A::Blitz | A::BlitzMove | A::KickEmBlitz) => {
            pos.set_blitz_used(true);
            0
        }
        Some(A::KickTeamMate | A::KickTeamMateMove) => td::KTM_USED,
        Some(A::Pass | A::PassMove) => td::PASS_USED,
        Some(A::ThrowTeamMate | A::ThrowTeamMateMove) => td::TTM_USED,
        Some(A::HandOver | A::HandOverMove) => td::HAND_OVER_USED,
        Some(A::Foul | A::FoulMove) => {
            let slot = pos.acting.slot;
            if slot != NO_SLOT && pos.players[slot as usize].has_skill(SkillId::SneakiestOfTheLot) {
                0
            } else {
                td::FOUL_USED
            }
        }
        Some(A::SecureTheBall) => td::SECURE_THE_BALL_USED,
        Some(A::Punt | A::PuntMove) => td::PUNT_USED,
        _ => 0,
    };
    if flag != 0 {
        pos.active_turn().set_flag(flag, true);
    }
    pos.g.pass_coordinate = Coord::NONE;
}

/// The failure branch of the hook with no lash-out answer yet: the targets among the team's
/// players, then nobody (the action is cancelled), the one (he is lashed out at), or the
/// choice.
fn failure<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let pos = &mut ctx.pos;
    let slot = pos.acting.slot;
    // The lash-out at an opponent (its skill-use question) is not held.
    if pos.players[slot as usize].has_prop(prop::CAN_LASH_OUT_AGAINST_OPPONENTS) {
        return Flow::Unported;
    }
    // `adjacent_targets` of the playing team: the blockable players next to the acting player,
    // and the game's defender when he is on the team and next to him.
    let at = pos.board.coord(slot);
    if at == Coord::NONE {
        return Flow::Unported;
    }
    let home = pos.g.home_playing;
    let mut targets = 0u64;
    for c in at.neighbours() {
        if !c.is_on_pitch() {
            continue;
        }
        let s = pos.board.player_at(c);
        if s != NO_SLOT && is_home_slot(s) == home && pos.board.state(s).is_some_and(|st| st.can_be_blocked()) {
            targets |= 1 << s;
        }
    }
    let defender = pos.g.defender;
    if defender != NO_SLOT && is_home_slot(defender) == home {
        let dc = pos.board.coord(defender);
        if dc != Coord::NONE && at.is_adjacent(dc) {
            targets |= 1 << defender;
        }
    }
    if e.p[THROWN_PLAYER] != 0 {
        targets |= 1 << (e.p[THROWN_PLAYER] - 1);
    }
    if targets == 0 {
        cancel_action(pos);
        if let Some(state) = pos.board.state(slot) {
            // Standing up: PRONE, confused (STAND_UP_CONFUSION), inactive.
            let base = if pos.acting.flag(ap::STANDING_UP) { PRONE } else { STANDING };
            pos.board.set_state(slot, state.change_base(base).change_active(false).change_confused(true));
        }
        pos.fail_target();
        fx.publish(ParamKey::EndPlayerAction, 1);
        return Flow::Goto(Label::from_u8(e.p[GOTO_ON_FAILURE] as u8));
    }
    if targets.count_ones() == 1 {
        return lash_out(ctx, e, fx, targets.trailing_zeros() as Slot);
    }
    // `state.player_ids = players`, the choice prompt.
    e.p[END_TURN] = (e.p[END_TURN] & !(IDS_MASK << IDS_SHIFT)) | (targets.count_ones() as i16) << IDS_SHIFT;
    Flow::Continue
}

/// `lash_out` at a team-mate who does not hold the ball, with the option
/// `animalSavageryLashOutEndsActivation` on.
fn lash_out<D: Dice>(ctx: &mut Ctx<D>, _e: &mut Entry, fx: &mut Fx, target: Slot) -> Flow {
    let slot = ctx.pos.acting.slot;
    if slot == NO_SLOT || target as usize >= crate::board::SLOTS {
        return Flow::Unported;
    }
    // An opponent (the injury's team terms, the block action's label), a ball carrier (the
    // deferred commands of the turn's end) and the continued action (`fallback_action`) are
    // not held.
    if is_home_slot(slot) != is_home_slot(target)
        || has_ball(&ctx.pos, target)
        || ctx.pos.g.options & opt::SAVAGERY_LASH_OUT_ENDS_ACTIVATION == 0
    {
        return Flow::Unported;
    }
    if ctx.pos.g.defender != NO_SLOT {
        fx.publish(ParamKey::GazeVictimId, ctx.pos.g.defender as i32);
    }
    ctx.pos.g.defender = target;
    let Some(injury) = handle_savagery(ctx, slot, target) else { return Flow::Unported };
    let pos = &mut ctx.pos;
    cancel_action(pos);
    fx.publish(ParamKey::EndPlayerAction, 1);
    fx.publish(ParamKey::UseAlternateLabel, 1);
    if let Some(state) = pos.board.state(slot) {
        let base = if pos.acting.flag(ap::STANDING_UP) { PRONE } else { STANDING };
        pos.board.set_state(slot, state.change_base(base).change_active(false));
    }
    pos.fail_target();
    let context = DropCtx {
        injury,
        end_turn: false,
        eligible_for_safe_pair_of_hands: true,
        requires_armour_break: false,
        already_dropped: false,
        end_turn_without_knockdown: false,
    };
    fx.publish(ParamKey::SteadyFootingContext, Sfc::Drop(context).pack());
    Flow::Next
}

/// `handle_command`: the chosen target is lashed out at; a re-roll answer (a declined offer
/// clears the source) runs the step again.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    if a.kind == crate::rules::act::SAVAGERY_TARGET {
        // `pending_target_coordinate` is taken only in `start`; `state.player_id` comes first
        // in the hook.
        return lash_out(ctx, e, fx, a.a as Slot);
    }
    // With a target list the step waits for the choice; any other answer there re-enters the
    // failure branch with the lash-out answer set, which is not held.
    if (e.p[END_TURN] >> IDS_SHIFT) & IDS_MASK != 0 || !reroll::answer(&mut e.p[END_TURN], RR_SHIFT, a.kind) {
        return Flow::Unported;
    }
    start(ctx, e, fx)
}

/// `set_parameter`: GOTO_LABEL_ON_FAILURE, TARGET_COORDINATE, BLOCK_DEFENDER_ID,
/// THROWN_PLAYER_ID and END_TURN are stored; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::GotoLabelOnFailure => e.p[GOTO_ON_FAILURE] = p.v as i16,
        ParamKey::TargetCoordinate => e.p[TARGET] = p.v as i16 ^ NO_TARGET,
        ParamKey::BlockDefenderId => e.p[BLOCK_DEFENDER] = player_word(p.v),
        ParamKey::ThrownPlayerId => e.p[THROWN_PLAYER] = player_word(p.v),
        ParamKey::EndTurn => e.p[END_TURN] = (e.p[END_TURN] & !1) | (p.v != 0) as i16,
        _ => {}
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enums::{Label, StepId};
    use crate::geom::Path;
    use crate::pstate::{PState, BIT_ACTIVE, STANDING};
    use crate::state::SkillSet;

    const STEP: StepId = StepId::AnimalSavagery;
    const SKILL: SkillId = SkillId::AnimalSavagery;
    const P: u8 = 3;

    /// The dice of a test: the listed rolls, in order. A roll the test did not list panics.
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

    /// A standing, active player `P` with the skill at (5,5), acting with `action`, in a
    /// regular home turn.
    fn ctx(rolls: &'static [i32], action: PlayerAction) -> Ctx<Fixed> {
        let mut pos = Position::blank();
        pos.board.set_coord(P, Coord::new(5, 5));
        pos.board.set_state(P, PState(STANDING | BIT_ACTIVE));
        let mut skills = SkillSet::EMPTY;
        skills.insert(SKILL);
        pos.players[P as usize].set_skills(skills);
        pos.acting.slot = P;
        pos.acting.action = Some(action);
        Ctx { pos, dice: Fixed { rolls, n: 0 }, path: Path::EMPTY }
    }

    fn entry(params: &[(ParamKey, i32)]) -> Entry {
        let mut e = Entry::new(STEP);
        for &(key, v) in params {
            assert_eq!(set_param(&mut e, &Param { key, v }), Recv::Pass);
        }
        e
    }

    fn run(c: &mut Ctx<Fixed>) -> Flow {
        let mut e = entry(&[(ParamKey::GotoLabelOnFailure, Label::END_SELECTING as i32)]);
        let before = e;
        let mut fx = Fx::new();
        let flow = start(c, &mut e, &mut fx);
        assert_eq!(e, before);
        assert!(fx.pushed().is_empty());
        flow
    }

    /// The cheap paths: no die, nothing changes, next step.
    #[test]
    fn without_the_skill_or_an_acting_player_nothing_happens() {
        let mut c = ctx(&[], PlayerAction::Move);
        c.pos.players[P as usize].set_skills(SkillSet::EMPTY);
        assert_eq!(run(&mut c), Flow::Next);
        assert_eq!(c.pos.board.state(P), Some(PState(STANDING | BIT_ACTIVE)));
        assert!(c.pos.acting.used_skills.is_empty());
        let mut c = ctx(&[], PlayerAction::Move);
        c.pos.acting.slot = NO_SLOT;
        assert_eq!(run(&mut c), Flow::Next);
    }

    #[test]
    fn turn_modes_without_negative_traits_skip_the_roll() {
        for mode in [
            TurnMode::KickoffReturn,
            TurnMode::PassBlock,
            TurnMode::DumpOffPassBlock,
            TurnMode::BombHome,
            TurnMode::BombHomeBlitz,
            TurnMode::BombAway,
            TurnMode::BombAwayBlitz,
        ] {
            let mut c = ctx(&[], PlayerAction::Move);
            c.pos.g.turn_mode = mode;
            assert_eq!(run(&mut c), Flow::Next, "{mode:?}");
            assert!(c.pos.acting.used_skills.is_empty());
        }
    }

    /// `acting_skill_used`: used this activation, or marked on the player.
    #[test]
    fn a_used_skill_is_not_rolled_again() {
        let mut c = ctx(&[], PlayerAction::Move);
        c.pos.acting.used_skills.insert(SKILL);
        assert_eq!(run(&mut c), Flow::Next);
        let mut c = ctx(&[], PlayerAction::Move);
        c.pos.players[P as usize].used.insert(SKILL);
        assert_eq!(run(&mut c), Flow::Next);
        assert!(c.pos.acting.used_skills.is_empty());
    }

    /// 2+ on a blitz or block action, 4+ on anything else; a passed roll marks the skill on the
    /// acting player and goes on.
    #[test]
    fn a_passed_roll_goes_on() {
        for action in [
            PlayerAction::BlitzMove,
            PlayerAction::KickEmBlitz,
            PlayerAction::KickEmBlock,
            PlayerAction::Blitz,
            PlayerAction::Block,
            PlayerAction::ViciousVines,
            PlayerAction::BreatheFire,
            PlayerAction::Chainsaw,
            PlayerAction::Stab,
            PlayerAction::ProjectileVomit,
            PlayerAction::Chomp,
            PlayerAction::MultipleBlock,
            PlayerAction::StandUpBlitz,
        ] {
            let mut c = ctx(&[2], action);
            assert_eq!(run(&mut c), Flow::Next, "{action:?}");
            assert_eq!(c.dice.n, 1);
            assert!(c.pos.acting.used_skills.has(SKILL));
            assert!(c.pos.players[P as usize].used.is_empty());
            assert_eq!(c.pos.board.state(P), Some(PState(STANDING | BIT_ACTIVE)));
        }
        for action in [PlayerAction::Move, PlayerAction::Pass, PlayerAction::StandUp] {
            for roll in [&[4][..], &[5], &[6]] {
                assert_eq!(run(&mut ctx(roll, action)), Flow::Next, "{action:?}");
            }
        }
    }

    /// `no_adjacent_targets_cancels_action_bb2025`, `blitz_action_sets_blitz_used`,
    /// `pass_action_sets_pass_used`, `clears_pass_coordinate`: a failed roll with nobody to lash
    /// out at cancels the action and goes to the failure label with END_PLAYER_ACTION.
    #[test]
    fn a_failed_roll_with_no_target_cancels_the_action() {
        use crate::pstate::BIT_CONFUSED;
        use crate::state::{td, ts, TargetSel};
        for (roll, action, flag) in [
            (&[1][..], PlayerAction::Blitz, td::BLITZ_USED),
            (&[1], PlayerAction::Move, 0),
            (&[3], PlayerAction::Move, 0),
            (&[3], PlayerAction::PassMove, td::PASS_USED),
            (&[2], PlayerAction::HandOver, td::HAND_OVER_USED),
            (&[2], PlayerAction::Foul, td::FOUL_USED),
            (&[2], PlayerAction::ThrowTeamMate, td::TTM_USED),
        ] {
            let mut c = ctx(roll, action);
            c.pos.g.pass_coordinate = Coord::new(1, 1);
            c.pos.target = Some(TargetSel::NEW);
            // An opponent next to him and a prone team-mate are no targets.
            c.pos.board.set_coord(40, Coord::new(6, 5));
            c.pos.board.set_state(40, PState(STANDING));
            c.pos.board.set_coord(4, Coord::new(4, 5));
            c.pos.board.set_state(4, PState(PRONE));
            let mut e = entry(&[(ParamKey::GotoLabelOnFailure, Label::END_SELECTING as i32)]);
            let before = e;
            let mut fx = Fx::new();
            assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Goto(Label::END_SELECTING), "{action:?}");
            assert_eq!(e, before);
            assert_eq!(fx.published(0), Some(Param { key: ParamKey::EndPlayerAction, v: 1 }));
            assert!(fx.published(1).is_none());
            assert_eq!(c.dice.n, 1);
            assert!(c.pos.acting.used_skills.has(SKILL));
            assert_eq!(c.pos.board.state(P), Some(PState(STANDING | BIT_CONFUSED)));
            assert_eq!(c.pos.turn[0].flags, flag, "{action:?}");
            assert_eq!(c.pos.turn[0].blitzing, if flag == td::BLITZ_USED { P } else { NO_SLOT });
            assert_eq!(c.pos.g.pass_coordinate, Coord::NONE);
            assert_eq!(c.pos.target.unwrap().status, ts::FAILED);
        }
        // `a_standing_up_savage_with_no_target_is_confused_from_the_switch_on`: PRONE, confused.
        let mut c = ctx(&[1], PlayerAction::Move);
        c.pos.acting.set_flag(ap::STANDING_UP, true);
        let mut e = entry(&[(ParamKey::GotoLabelOnFailure, Label::END_MOVING as i32)]);
        assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Goto(Label::END_MOVING));
        assert_eq!(c.pos.board.state(P), Some(PState(PRONE | BIT_CONFUSED)));
        // Sneakiest of the Lot keeps the team's foul.
        let mut c = ctx(&[1], PlayerAction::FoulMove);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SKILL);
        skills.insert(SkillId::SneakiestOfTheLot);
        c.pos.players[P as usize].set_skills(skills);
        assert_eq!(start(&mut c, &mut entry(&[]), &mut Fx::new()), Flow::Goto(Label::None));
        assert_eq!(c.pos.turn[0].flags, 0);
    }

    const MATE: u8 = 4;

    /// A standing team-mate of armour 9 next to the savage.
    fn with_mate(c: &mut Ctx<Fixed>, slot: u8, at: Coord) {
        c.pos.board.set_coord(slot, at);
        c.pos.board.set_state(slot, PState(STANDING));
        c.pos.players[slot as usize].stats[crate::state::stat::AV] = 9;
    }

    /// `single_adjacent_opponent_auto_lashes_out`, `lash_out_sets_defender_and_reports`,
    /// `lash_out_publishes_steady_footing_context_bb2025`,
    /// `lash_out_publishes_old_defender_as_gaze_victim`: the one team-mate is lashed out at; the
    /// activation ends (the option's default).
    #[test]
    fn the_one_team_mate_is_lashed_out_at() {
        use crate::enums::ApothecaryMode;
        use crate::injury::{kind, Injury};
        use crate::pstate::STUNNED;
        use crate::state::td;
        // The armour holds: 4 + 4 against 9.
        let mut c = ctx(&[1, 4, 4], PlayerAction::Blitz);
        c.pos.g.options = opt::SAVAGERY_LASH_OUT_ENDS_ACTIVATION;
        c.pos.g.defender = 40;
        with_mate(&mut c, MATE, Coord::new(6, 5));
        let mut e = entry(&[(ParamKey::GotoLabelOnFailure, Label::END_MOVING as i32)]);
        let before = e;
        let mut fx = Fx::new();
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!(e, before);
        assert_eq!((c.dice.n, c.pos.g.defender), (3, MATE));
        let injury = Injury { defender: MATE, mode: ApothecaryMode::AnimalSavagery, attacker: P, kind: kind::BLOCK, ..Injury::FALL };
        let context = |injury| DropCtx {
            injury,
            end_turn: false,
            eligible_for_safe_pair_of_hands: true,
            requires_armour_break: false,
            already_dropped: false,
            end_turn_without_knockdown: false,
        };
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::GazeVictimId, v: 40 }));
        assert_eq!(fx.published(1), Some(Param { key: ParamKey::EndPlayerAction, v: 1 }));
        assert_eq!(fx.published(2), Some(Param { key: ParamKey::UseAlternateLabel, v: 1 }));
        assert_eq!(fx.published(3), Some(Param { key: ParamKey::SteadyFootingContext, v: Sfc::Drop(context(injury)).pack() }));
        assert!(fx.published(4).is_none());
        // The savage stands inactive, not confused; the blitz is spent; the mate still stands.
        assert_eq!(c.pos.board.state(P), Some(PState(STANDING)));
        assert_eq!(c.pos.board.state(MATE), Some(PState(STANDING)));
        assert_eq!((c.pos.turn[0].flags, c.pos.turn[0].blitzing), (td::BLITZ_USED, P));
        // Mighty Blow breaks the armour the dice did not (4 + 4 + 1 against 9) and stays off the
        // injury roll (3 + 4 = 7: stunned). No old defender: no GAZE_VICTIM_ID.
        let mut c = ctx(&[3, 4, 4, 3, 4], PlayerAction::Move);
        c.pos.g.options = opt::SAVAGERY_LASH_OUT_ENDS_ACTIVATION;
        let mut skills = SkillSet::EMPTY;
        skills.insert(SKILL);
        skills.insert(SkillId::MightyBlow);
        c.pos.players[P as usize].set_skills(skills);
        c.pos.acting.set_flag(ap::STANDING_UP, true);
        with_mate(&mut c, MATE, Coord::new(4, 4));
        let mut fx = Fx::new();
        assert_eq!(start(&mut c, &mut entry(&[]), &mut fx), Flow::Next);
        assert_eq!(c.dice.n, 5);
        let broken = Injury { base: STUNNED, armor_broken: true, ..injury };
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::EndPlayerAction, v: 1 }));
        assert_eq!(fx.published(2), Some(Param { key: ParamKey::SteadyFootingContext, v: Sfc::Drop(context(broken)).pack() }));
        assert_eq!(c.pos.board.state(P), Some(PState(PRONE)));
        assert_eq!(c.pos.turn[0].flags, 0);
    }

    /// `multiple_adjacent_opponents_prompts_player_choice`,
    /// `player_choice_response_lashes_out_at_chosen_target`,
    /// `adjacent_targets_includes_defender_on_team_when_adjacent`: several targets wait for the
    /// choice with their number; the choice is lashed out at.
    #[test]
    fn several_team_mates_wait_for_the_choice() {
        use crate::rules::act;
        let mut c = ctx(&[1, 6, 6, 1, 1], PlayerAction::Move);
        c.pos.g.options = opt::SAVAGERY_LASH_OUT_ENDS_ACTIVATION;
        with_mate(&mut c, MATE, Coord::new(6, 5));
        with_mate(&mut c, 5, Coord::new(4, 5));
        // A prone team-mate counts as the game's defender; a far one does not.
        with_mate(&mut c, 6, Coord::new(5, 6));
        c.pos.board.set_state(6, PState(PRONE));
        c.pos.g.defender = 6;
        with_mate(&mut c, 7, Coord::new(9, 9));
        let mut e = entry(&[(ParamKey::EndTurn, 1)]);
        let mut fx = Fx::new();
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert_eq!(e.p[END_TURN], 1 | 3 << IDS_SHIFT);
        assert!(fx.published(0).is_none());
        assert_eq!((c.dice.n, c.pos.g.defender), (1, 6));
        assert_eq!(c.pos.board.state(P), Some(PState(STANDING | BIT_ACTIVE)));
        // Another answer is not held.
        let mut other = e;
        assert_eq!(command(&mut c, &mut other, &Action::new(act::DECLINE_RE_ROLL, 0, 0), &mut fx), Flow::Unported);
        assert_eq!(command(&mut c, &mut e, &Action::new(act::SAVAGERY_TARGET, 5, 0), &mut fx), Flow::Next);
        assert_eq!((c.dice.n, c.pos.g.defender), (5, 5));
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::GazeVictimId, v: 6 }));
        assert_eq!(c.pos.board.state(P), Some(PState(STANDING)));
        // The thrown player is a target wherever he is.
        let mut c = ctx(&[1], PlayerAction::ThrowTeamMate);
        with_mate(&mut c, MATE, Coord::new(6, 5));
        with_mate(&mut c, 7, Coord::new(9, 9));
        let mut e = entry(&[(ParamKey::ThrownPlayerId, 7)]);
        assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert_eq!(e.p[END_TURN], 2 << IDS_SHIFT);
    }

    /// What the lash-out does not hold: the option off, a ball carrier, an opponent, a player
    /// who may lash out at opponents.
    #[test]
    fn the_other_lash_outs_are_unported() {
        use crate::rules::act;
        let mut c = ctx(&[1], PlayerAction::Move);
        with_mate(&mut c, MATE, Coord::new(6, 5));
        assert_eq!(start(&mut c, &mut entry(&[]), &mut Fx::new()), Flow::Unported);
        let mut c = ctx(&[1], PlayerAction::Move);
        c.pos.g.options = opt::SAVAGERY_LASH_OUT_ENDS_ACTIVATION;
        with_mate(&mut c, MATE, Coord::new(6, 5));
        c.pos.g.ball = Coord::new(6, 5);
        c.pos.g.ball_in_play = true;
        assert_eq!(start(&mut c, &mut entry(&[]), &mut Fx::new()), Flow::Unported);
        let mut c = ctx(&[], PlayerAction::Move);
        c.pos.g.options = opt::SAVAGERY_LASH_OUT_ENDS_ACTIVATION;
        with_mate(&mut c, 40, Coord::new(6, 5));
        assert_eq!(command(&mut c, &mut entry(&[]), &Action::new(act::SAVAGERY_TARGET, 40, 0), &mut Fx::new()), Flow::Unported);
        let mut c = ctx(&[1], PlayerAction::Move);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SKILL);
        skills.insert(SkillId::PrimalSavagery);
        c.pos.players[P as usize].set_skills(skills);
        assert!(c.pos.players[P as usize].has_prop(prop::CAN_LASH_OUT_AGAINST_OPPONENTS));
        assert_eq!(start(&mut c, &mut entry(&[]), &mut Fx::new()), Flow::Unported);
    }

    /// A failed roll with a team re-roll waits with the re-roll state beside the end-turn bit.
    /// An accept spends the re-roll and rolls again; a decline and a second failure go to the
    /// (unported) failure branch.
    #[test]
    fn the_re_roll_of_a_failed_roll() {
        use crate::rules::act;
        let waiting = |rolls: &'static [i32]| {
            let mut c = ctx(rolls, PlayerAction::Move);
            c.pos.turn[0].rerolls = 2;
            let mut e = entry(&[(ParamKey::EndTurn, 1)]);
            let mut fx = Fx::new();
            assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
            assert_eq!(e.p[END_TURN] & 1, 1);
            assert_eq!(reroll::action_of(e.p[END_TURN], RR_SHIFT), action::ANIMAL_SAVAGERY);
            assert_eq!(reroll::source_of(e.p[END_TURN], RR_SHIFT), reroll::source::TEAM);
            assert_eq!((c.dice.n, c.pos.turn[0].rerolls), (1, 2));
            (c, e, fx)
        };
        let (mut c, mut e, mut fx) = waiting(&[3, 4]);
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_RE_ROLL, 0, 0), &mut fx), Flow::Next);
        assert_eq!((c.dice.n, c.pos.turn[0].rerolls), (2, 1));
        let (mut c, mut e, mut fx) = waiting(&[3, 3]);
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_RE_ROLL, 0, 0), &mut fx), Flow::Goto(Label::None));
        assert_eq!((c.dice.n, c.pos.turn[0].rerolls), (2, 1));
        let (mut c, mut e, mut fx) = waiting(&[3]);
        assert_eq!(command(&mut c, &mut e, &Action::new(act::DECLINE_RE_ROLL, 0, 0), &mut fx), Flow::Goto(Label::None));
        assert_eq!((c.dice.n, c.pos.turn[0].rerolls), (1, 2));
        assert_eq!(reroll::source_of(e.p[END_TURN], RR_SHIFT), reroll::source::NONE);
        let (mut c, mut e, mut fx) = waiting(&[3]);
        assert_eq!(command(&mut c, &mut e, &Action::new(act::END_TURN, 0, 0), &mut fx), Flow::Unported);
    }

    /// `start`: a pending target coordinate becomes the catcher, whatever else the step does.
    #[test]
    fn the_target_coordinate_becomes_the_catcher() {
        // The square (0,0) is a coordinate like any other.
        for (at, slot) in [(Coord::new(8, 8), 7u8), (Coord::new(0, 0), 0u8)] {
            let mut c = ctx(&[], PlayerAction::Pass);
            c.pos.players[P as usize].set_skills(SkillSet::EMPTY);
            c.pos.board.set_coord(slot, at);
            c.pos.board.set_state(slot, PState(STANDING));
            let mut e = entry(&[(ParamKey::TargetCoordinate, at.pack() as i32)]);
            assert_ne!(e.p[TARGET], 0);
            let mut fx = Fx::new();
            assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
            assert_eq!((e.p[TARGET], e.p[CATCHER]), (0, slot as i16 + 1));
        }
        // An empty square: no catcher.
        let mut c = ctx(&[], PlayerAction::Pass);
        c.pos.g.turn_mode = TurnMode::PassBlock;
        let mut e = entry(&[(ParamKey::TargetCoordinate, Coord::new(9, 9).pack() as i32)]);
        e.p[CATCHER] = 5;
        let mut fx = Fx::new();
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!((e.p[TARGET], e.p[CATCHER]), (0, 0));
        // No pending coordinate: the catcher stays.
        let mut c = ctx(&[], PlayerAction::Pass);
        c.pos.acting.slot = NO_SLOT;
        let mut e = Entry::new(STEP).with(CATCHER, 5);
        let mut fx = Fx::new();
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!(e.p[CATCHER], 5);
    }

    /// `set_parameter`: the five keys; a new entry holds none of the players.
    #[test]
    fn the_parameters_are_stored() {
        let e = Entry::new(STEP);
        assert_eq!(e.p, [0; crate::stack::PAYLOAD]);
        let mut e = entry(&[
            (ParamKey::GotoLabelOnFailure, Label::END_MOVING as i32),
            (ParamKey::BlockDefenderId, 0),
            (ParamKey::ThrownPlayerId, 9),
            (ParamKey::EndTurn, 1),
        ]);
        assert_eq!(e.p, [Label::END_MOVING as i16, 1, 10, 1, 0, 0]);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::ThrownPlayerId, v: NO_PLAYER as i32 }), Recv::Pass);
        assert_eq!(e.p[THROWN_PLAYER], 0);
        let before = e;
        for key in [ParamKey::EndPlayerAction, ParamKey::GazeVictimId, ParamKey::GotoLabelOnEnd] {
            assert_eq!(set_param(&mut e, &Param { key, v: 1 }), Recv::Pass);
        }
        assert_eq!(e, before);
    }
}
