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
//! Unported: every roll that stays failed (no offer, a declined offer, a source that does not
//! work, a failed second roll). The engine then asks about lashing out at an opponent, or picks
//! a target among the adjacent players, injures it (injury, drop player context, deferred
//! commands) or cancels the action; none of that is here. The dice are drawn, the skill marked
//! and the re-roll spent before the step reports itself unported. Also unported: an offer
//! `reroll::offer` does not decide, a command other than the two answers. The chosen target,
//! the target list and the lash-out answer are not held (`UNSET`).
//!
//! Payload: the failure label, the block defender, the thrown player and the catcher (each as
//! slot + 1, 0 = none), end turn (bit 0 of its word, the re-roll state above it, [`RR_SHIFT`]),
//! and the pending target coordinate (`Coord::pack` xor the
//! packed `Coord::NONE`, so 0 = none; the engine step does not write it to its JSON). The
//! players, the label and end turn are read only on the unported paths.

use crate::board::NO_SLOT;
use crate::dice::{Dice, RollKind};
use crate::enums::{ParamKey, PlayerAction, SkillId, TurnMode};
use crate::geom::Coord;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::SKILLS_USAGE_REGULAR;
use crate::reroll::{self, action, Answered, Offer};
use crate::rules::{Action, Ctx};
use crate::stack::Entry;
use crate::state::Position;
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
];
/// `AbstractStepWithReRoll`'s key that no bb2025 step sets; the chosen target, the target list
/// and the lash-out answer: set only while the step waits on them.
pub const UNSET: &[&str] = &["playerIdSingleUseReRoll", "playerId", "playerIds", "attackOpponent"];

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
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, _fx: &mut Fx) -> Flow {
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
        // The failure branch (also after a source that did not work, which was spent).
        Answered::Unknown | Answered::Failed => return Flow::Unported,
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
        // The lash-out question, the targets, the injury.
        Offer::Unknown | Offer::None => Flow::Unported,
    }
}

/// `handle_command`, the re-roll answers: a declined offer clears the source; the step runs
/// again.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    if !reroll::answer(&mut e.p[END_TURN], RR_SHIFT, a.kind) {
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

    /// A failed roll is unported, after the die and the mark.
    #[test]
    fn a_failed_roll_is_unported() {
        for (roll, action) in [
            (&[1][..], PlayerAction::Blitz),
            (&[1], PlayerAction::Move),
            (&[2], PlayerAction::Move),
            (&[3], PlayerAction::Move),
            (&[3], PlayerAction::PassMove),
        ] {
            let mut c = ctx(roll, action);
            assert_eq!(run(&mut c), Flow::Unported, "{action:?}");
            assert_eq!(c.dice.n, 1);
            assert!(c.pos.acting.used_skills.has(SKILL));
            assert_eq!(c.pos.board.state(P), Some(PState(STANDING | BIT_ACTIVE)));
        }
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
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_RE_ROLL, 0, 0), &mut fx), Flow::Unported);
        assert_eq!((c.dice.n, c.pos.turn[0].rerolls), (2, 1));
        let (mut c, mut e, mut fx) = waiting(&[3]);
        assert_eq!(command(&mut c, &mut e, &Action::new(act::DECLINE_RE_ROLL, 0, 0), &mut fx), Flow::Unported);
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
