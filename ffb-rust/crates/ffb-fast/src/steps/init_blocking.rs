//! bb2025 `StepInitBlocking`: `ffb-engine/src/step/bb2025/block/step_init_blocking.rs`, the
//! first step of the Block sequence.
//!
//! Ported: the whole step. The return from the block-kind choice (turn mode SELECT_BLOCK_KIND
//! restores the last mode); the end of the turn or of the action; a failed Blood Lust on a move;
//! a block without a defender (a blitz ends the turn, any other action ends when nobody can be
//! blocked, else the step waits for the block command); the block-kind question (the turn mode
//! SELECT_BLOCK_KIND, the step waits); Kick 'em and Putrid Regurgitation mark their skill used;
//! and the block itself: the defender becomes the game's defender and is shown BLOCKED, the
//! acting player's strength is set, a BLITZ_MOVE becomes a BLITZ, and the old defender state,
//! the defender's square and the five block kinds are published. The commands: the block, the
//! end of the turn, the deselect, and any other command (`execute_step` again).
//!
//! Unported: a skill property held by several skills or through a temporary property
//! (`unused_skill_with`).
//!
//! Payload: the label, the defender (slot + 1, 0 = none) and one word of flags. The multiple
//! block defender has no word; MULTI_BLOCK_DEFENDER_ID with a player is `Recv::Unknown`.

use crate::board::{Slot, NO_SLOT, SLOTS};
use crate::dice::Dice;
use crate::enums::{Label, ParamKey, PlayerAction, TurnMode};
use crate::geom::Coord;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::prop;
use crate::pstate::{PState, BLOCKED, STANDING};
use crate::reroll::mark_skill_used;
use crate::rules::{act, Action, Ctx};
use crate::select::change_player_action;
use crate::stack::Entry;
use crate::state::{ap, stat, Position};
use crate::steps::block_chainsaw::unused_skill_with;
use crate::steps::end_turn::set_turn_mode;
use crate::steps::{Field, FieldKind, NO_PLAYER};

pub const GOTO_ON_END: usize = 0;
/// `block_defender_id`: slot + 1, 0 = none.
pub const DEFENDER: usize = 1;
pub const FLAGS: usize = 2;

pub const F_USING_STAB: i16 = 1 << 0;
pub const F_USING_CHAINSAW: i16 = 1 << 1;
pub const F_USING_VOMIT: i16 = 1 << 2;
pub const F_USING_BREATHE_FIRE: i16 = 1 << 3;
pub const F_USING_CHOMP: i16 = 1 << 4;
pub const F_END_TURN: i16 = 1 << 5;
pub const F_END_PLAYER_ACTION: i16 = 1 << 6;
pub const F_ASK_FOR_BLOCK_KIND: i16 = 1 << 7;
pub const F_PUBLISH_DEFENDER: i16 = 1 << 8;

pub const FIELDS: &[Field] = &[
    Field::label("gotoLabelOnEnd", GOTO_ON_END),
    Field::new("blockDefenderId", DEFENDER, FieldKind::Player, 0).plus_one(),
    Field::bit("usingStab", FLAGS, 0),
    Field::bit("usingChainsaw", FLAGS, 1),
    Field::bit("usingVomit", FLAGS, 2),
    Field::bit("usingBreatheFire", FLAGS, 3),
    Field::bit("usingChomp", FLAGS, 4),
    Field::bit("endTurn", FLAGS, 5),
    Field::bit("endPlayerAction", FLAGS, 6),
    Field::bit("askForBlockKind", FLAGS, 7),
    Field::bit("publishDefender", FLAGS, 8),
];
pub const UNSET: &[&str] = &["multiBlockDefenderId"];

fn flag(e: &Entry, bit: i16) -> bool {
    e.p[FLAGS] & bit != 0
}

fn set_flag(e: &mut Entry, bit: i16, v: bool) {
    if v {
        e.p[FLAGS] |= bit;
    } else {
        e.p[FLAGS] &= !bit;
    }
}

/// `legal_actions::legal_block_targets(..).is_empty()` negated: a player of the other team next
/// to `slot`, on the pitch, standing or moving.
pub fn has_block_target(pos: &Position, slot: Slot) -> bool {
    let coord = pos.board.coord(slot);
    if coord.is_none() {
        return false;
    }
    let mut s = 0;
    while s < SLOTS {
        let o = s as Slot;
        s += 1;
        // The engine takes the team that is not playing, whoever the acting player is.
        if pos.is_active_team(o) {
            continue;
        }
        let c = pos.board.coord(o);
        if c.is_some() && c.is_on_pitch() && c.is_adjacent(coord) && pos.board.state(o).is_some_and(|ps| ps.can_be_blocked()) {
            return true;
        }
    }
    false
}

/// `start`.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    execute_step(&mut ctx.pos, e, fx)
}

/// `handle_command`: a block names the defender (the five block kinds cleared), the end of the
/// turn or of the action is noted; every other command runs `execute_step` again as it is.
/// (`Action::BlockKind`, `Action::Stab` and `Action::ChangePlayerAction` have no fast action.)
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    let pos = &mut ctx.pos;
    match a.kind {
        act::BLOCK => {
            // `BlockCommandValidator::refuses`: a block that names the acting player.
            if pos.acting.slot != NO_SLOT && a.a == pos.acting.slot as i16 {
                return Flow::Continue;
            }
            if a.a < 0 || a.a >= SLOTS as i16 {
                return Flow::Unported;
            }
            // (MULTI_BLOCK_DEFENDER_ID is never held: the payload refuses one.)
            e.p[DEFENDER] = a.a + 1;
            for bit in [F_USING_STAB, F_USING_CHAINSAW, F_USING_VOMIT, F_USING_BREATHE_FIRE, F_USING_CHOMP] {
                set_flag(e, bit, false);
            }
        }
        act::END_TURN => set_flag(e, F_END_TURN, true),
        act::END_PLAYER_ACTION => set_flag(e, F_END_PLAYER_ACTION, true),
        _ => {}
    }
    execute_step(pos, e, fx)
}

/// `execute_step`.
fn execute_step(pos: &mut Position, e: &mut Entry, fx: &mut Fx) -> Flow {
    let label = Label::from_u8(e.p[GOTO_ON_END] as u8);
    // The return from the block-kind choice restores the turn mode; the setter records
    // SELECT_BLOCK_KIND as the last mode.
    if pos.g.turn_mode == TurnMode::SelectBlockKind {
        let restored = pos.g.last_turn_mode.unwrap_or(TurnMode::Regular);
        if restored != TurnMode::SelectBlockKind {
            set_turn_mode(pos, restored);
            pos.g.last_turn_mode = Some(TurnMode::SelectBlockKind);
        }
    }
    if flag(e, F_END_TURN) {
        fx.publish(ParamKey::EndTurn, 1);
        fx.publish(ParamKey::CheckForgo, 1);
        return Flow::Goto(label);
    }
    if flag(e, F_END_PLAYER_ACTION) {
        fx.publish(ParamKey::EndPlayerAction, 1);
        return Flow::Goto(label);
    }
    let action = pos.acting.action;
    if pos.acting.flag(ap::SUFFERING_BLOOD_LUST) && matches!(action, Some(PlayerAction::Move) | Some(PlayerAction::BlitzMove)) {
        return Flow::Goto(label);
    }
    if e.p[DEFENDER] == 0 {
        // `PlayerAction::is_blitzing`: a blitz without a defender ends the turn.
        if matches!(
            action,
            Some(PlayerAction::Blitz)
                | Some(PlayerAction::BlitzSelect)
                | Some(PlayerAction::BlitzMove)
                | Some(PlayerAction::PutridRegurgitationMove)
                | Some(PlayerAction::KickEmBlitz)
        ) {
            fx.publish(ParamKey::EndTurn, 1);
            fx.publish(ParamKey::CheckForgo, 1);
            return Flow::Goto(label);
        }
        let slot = pos.acting.slot;
        if slot == NO_SLOT || !has_block_target(pos, slot) {
            fx.publish(ParamKey::EndPlayerAction, 1);
            return Flow::Goto(label);
        }
        // A target exists but none is named: the step waits for the block command (a re-block
        // with the ReBlockTarget prompt, which is no state).
        return Flow::Continue;
    }
    let defender = (e.p[DEFENDER] - 1) as Slot;
    if flag(e, F_ASK_FOR_BLOCK_KIND) {
        // The question: the turn mode SELECT_BLOCK_KIND (the setter records the mode it
        // replaces), the flag is spent, the step waits for CLIENT_BLOCK.
        if pos.g.turn_mode != TurnMode::SelectBlockKind {
            pos.g.last_turn_mode = Some(pos.g.turn_mode);
        }
        set_turn_mode(pos, TurnMode::SelectBlockKind);
        set_flag(e, F_ASK_FOR_BLOCK_KIND, false);
        return Flow::Continue;
    }
    // Kick 'em marks its chainsaw skill used, Putrid Regurgitation its vomit skill (the first
    // unused skill with the property; nothing when there is none).
    let slot = pos.acting.slot;
    if slot != NO_SLOT {
        let mark = match action {
            Some(PlayerAction::KickEmBlitz) | Some(PlayerAction::KickEmBlock) => Some(prop::CAN_USE_CHAINSAW_ON_DOWNED_OPPONENTS),
            Some(PlayerAction::PutridRegurgitationBlitz)
            | Some(PlayerAction::PutridRegurgitationBlock)
            | Some(PlayerAction::PutridRegurgitationMove) => Some(prop::CAN_USE_VOMIT_AFTER_BLOCK),
            _ => None,
        };
        if let Some(property) = mark {
            match unused_skill_with(pos, slot, property) {
                Ok(Some(skill)) => mark_skill_used(pos, slot, skill),
                Ok(None) => {}
                Err(()) => return Flow::Unported,
            }
        }
    }
    pos.g.defender = defender;
    if slot != NO_SLOT {
        pos.acting.strength = pos.players[slot as usize].stats[stat::ST] as i16;
    }
    let old_state = pos.board.state(defender).unwrap_or(PState(STANDING));
    pos.board.set_state(defender, old_state.change_base(BLOCKED));
    if action == Some(PlayerAction::BlitzMove) && slot != NO_SLOT {
        let jumping = pos.acting.flag(ap::JUMPING);
        if change_player_action(pos, slot, PlayerAction::Blitz, jumping).is_err() {
            return Flow::Unported;
        }
    }
    let square = pos.board.coord(defender);
    let square = if square.is_none() { Coord::new(0, 0) } else { square };
    fx.publish(ParamKey::OldDefenderState, old_state.0 as i32);
    fx.publish(ParamKey::DefenderPosition, square.pack() as i32);
    fx.publish(ParamKey::UsingStab, flag(e, F_USING_STAB) as i32);
    fx.publish(ParamKey::UsingChainsaw, flag(e, F_USING_CHAINSAW) as i32);
    fx.publish(ParamKey::UsingVomit, flag(e, F_USING_VOMIT) as i32);
    fx.publish(ParamKey::UsingBreatheFire, flag(e, F_USING_BREATHE_FIRE) as i32);
    fx.publish(ParamKey::UsingChomp, flag(e, F_USING_CHOMP) as i32);
    if flag(e, F_PUBLISH_DEFENDER) {
        fx.publish(ParamKey::BlockDefenderId, defender as i32);
    }
    Flow::Next
}

/// `set_parameter`; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    let on = p.v != 0;
    match p.key {
        ParamKey::GotoLabelOnEnd => e.p[GOTO_ON_END] = p.v as i16,
        ParamKey::BlockDefenderId => {
            if p.v < 0 || p.v >= SLOTS as i32 {
                return Recv::Unknown;
            }
            e.p[DEFENDER] = p.v as i16 + 1;
        }
        ParamKey::UsingStab => set_flag(e, F_USING_STAB, on),
        ParamKey::UsingChainsaw => set_flag(e, F_USING_CHAINSAW, on),
        ParamKey::UsingVomit => set_flag(e, F_USING_VOMIT, on),
        ParamKey::UsingBreatheFire => set_flag(e, F_USING_BREATHE_FIRE, on),
        ParamKey::UsingChomp => set_flag(e, F_USING_CHOMP, on),
        // (m37 round 4, class a) No bb2025 step or sequence sends a player here: the one
        // publisher of MULTI_BLOCK_DEFENDER_ID is the bb2016 Block generator
        // (`generator/bb2016/block.rs`); bb2025's multiple block names its targets in BLOCK_TARGETS.
        // A debug assertion (off in the unit tests); the player is ignored.
        ParamKey::MultiBlockDefenderId => {
            #[cfg(not(test))]
            debug_assert!(p.v == NO_PLAYER as i32, "InitBlocking: MULTI_BLOCK_DEFENDER_ID {}", p.v);
        }
        ParamKey::AskForBlockKind => set_flag(e, F_ASK_FOR_BLOCK_KIND, on),
        ParamKey::PublishDefender => set_flag(e, F_PUBLISH_DEFENDER, on),
        ParamKey::EndPlayerAction => set_flag(e, F_END_PLAYER_ACTION, on),
        ParamKey::EndTurn => set_flag(e, F_END_TURN, on),
        _ => {}
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::StepId;
    use crate::geom::Path;
    use crate::pstate::{BIT_ACTIVE, MOVING, PRONE};

    const ATT: Slot = 1;
    const DEF: Slot = 40;

    /// The attacker on (5, 5) with a BLOCK declared, an opponent on (6, 5).
    fn game() -> Ctx<SeededDice> {
        let mut pos = Position::blank();
        pos.g.home_playing = true;
        pos.acting.slot = ATT;
        pos.acting.action = Some(PlayerAction::Block);
        pos.players[ATT as usize].stats[stat::ST] = 4;
        pos.board.set_coord(ATT, Coord::new(5, 5));
        pos.board.set_state(ATT, PState(MOVING | BIT_ACTIVE));
        pos.board.set_coord(DEF, Coord::new(6, 5));
        pos.board.set_state(DEF, PState(STANDING | BIT_ACTIVE));
        Ctx { pos, dice: SeededDice::new(1), path: Path::EMPTY }
    }

    fn step() -> Entry {
        let mut e = Entry::new(StepId::InitBlocking);
        set_param(&mut e, &Param { key: ParamKey::GotoLabelOnEnd, v: Label::END_BLOCKING as i32 });
        e
    }

    fn with_defender() -> Entry {
        let mut e = step();
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::BlockDefenderId, v: DEF as i32 }), Recv::Pass);
        e
    }

    fn run(c: &mut Ctx<SeededDice>, e: &mut Entry) -> (Flow, Vec<Param>) {
        let mut fx = Box::new(Fx::new());
        let flow = start(c, e, &mut fx);
        assert_eq!(c.dice.calls, 0);
        let mut out = Vec::new();
        while let Some(p) = fx.published(out.len()) {
            out.push(p);
        }
        (flow, out)
    }

    fn keys(p: &[Param]) -> Vec<(ParamKey, i32)> {
        p.iter().map(|p| (p.key, p.v)).collect()
    }

    /// `defender_set_publishes_old_defender_state_and_goes_next`: the defender is the game's
    /// defender and BLOCKED, the strength is the acting player's, the parameters in order.
    #[test]
    fn a_block_with_a_defender_marks_him_blocked_and_publishes() {
        let mut c = game();
        let (flow, out) = run(&mut c, &mut with_defender());
        assert_eq!(flow, Flow::Next);
        assert_eq!(c.pos.g.defender, DEF);
        assert_eq!(c.pos.board.state(DEF), Some(PState(BLOCKED | BIT_ACTIVE)));
        assert_eq!(c.pos.acting.strength, 4);
        assert_eq!(
            keys(&out),
            vec![
                (ParamKey::OldDefenderState, (STANDING | BIT_ACTIVE) as i32),
                (ParamKey::DefenderPosition, Coord::new(6, 5).pack() as i32),
                (ParamKey::UsingStab, 0),
                (ParamKey::UsingChainsaw, 0),
                (ParamKey::UsingVomit, 0),
                (ParamKey::UsingBreatheFire, 0),
                (ParamKey::UsingChomp, 0),
            ]
        );
        // PUBLISH_DEFENDER adds the defender; a block kind rides along.
        let mut c = game();
        let mut e = with_defender();
        set_param(&mut e, &Param { key: ParamKey::PublishDefender, v: 1 });
        set_param(&mut e, &Param { key: ParamKey::UsingStab, v: 1 });
        let (_, out) = run(&mut c, &mut e);
        assert_eq!(out[2].v, 1);
        assert_eq!(keys(&out)[7], (ParamKey::BlockDefenderId, DEF as i32));
    }

    /// A plain BLOCK by a Putrid Regurgitation player does not mark the skill used.
    /// engine: step_init_blocking.rs::vomit_skill_not_marked_used_for_plain_block_action
    #[test]
    fn a_plain_block_does_not_mark_putrid_regurgitation_used() {
        let mut c = game();
        let mut skills = *c.pos.players[ATT as usize].skills();
        skills.insert(crate::enums::SkillId::PutridRegurgitation);
        c.pos.players[ATT as usize].set_skills(skills);
        assert_eq!(run(&mut c, &mut with_defender()).0, Flow::Next);
        assert!(!c.pos.acting.used_skills.has(crate::enums::SkillId::PutridRegurgitation));
        assert!(!c.pos.used[ATT as usize].has(crate::enums::SkillId::PutridRegurgitation));
    }

    /// `end_turn_goes_to_label`, `end_player_action_goes_to_label`.
    #[test]
    fn the_end_of_the_turn_or_the_action_goes_to_the_label() {
        let mut c = game();
        let mut e = with_defender();
        set_param(&mut e, &Param { key: ParamKey::EndTurn, v: 1 });
        let (flow, out) = run(&mut c, &mut e);
        assert_eq!(flow, Flow::Goto(Label::END_BLOCKING));
        assert_eq!(keys(&out), vec![(ParamKey::EndTurn, 1), (ParamKey::CheckForgo, 1)]);
        let mut e = with_defender();
        set_param(&mut e, &Param { key: ParamKey::EndPlayerAction, v: 1 });
        let (flow, out) = run(&mut c, &mut e);
        assert_eq!(flow, Flow::Goto(Label::END_BLOCKING));
        assert_eq!(keys(&out), vec![(ParamKey::EndPlayerAction, 1)]);
        assert_eq!(c.pos.g.defender, NO_SLOT);
        assert_eq!(c.pos.board.state(DEF), Some(PState(STANDING | BIT_ACTIVE)));
    }

    /// A failed Blood Lust on a move skips the block.
    #[test]
    fn a_blood_lust_move_goes_to_the_label() {
        for a in [PlayerAction::Move, PlayerAction::BlitzMove] {
            let mut c = game();
            c.pos.acting.action = Some(a);
            c.pos.acting.set_flag(ap::SUFFERING_BLOOD_LUST, true);
            let (flow, out) = run(&mut c, &mut with_defender());
            assert_eq!(flow, Flow::Goto(Label::END_BLOCKING));
            assert!(out.is_empty());
        }
    }

    /// `no_defender_id_without_target_deselects` and `no_defender_id_with_adjacent_target_
    /// stays_cont`.
    #[test]
    fn a_block_without_a_defender_ends_the_action_when_nobody_can_be_blocked() {
        let mut c = game();
        assert_eq!(run(&mut c, &mut step()), (Flow::Continue, vec![]));
        for state in [PState(PRONE), PState(BLOCKED)] {
            let mut c = game();
            c.pos.board.set_state(DEF, state);
            let (flow, out) = run(&mut c, &mut step());
            assert_eq!(flow, Flow::Goto(Label::END_BLOCKING));
            assert_eq!(keys(&out), vec![(ParamKey::EndPlayerAction, 1)]);
        }
        // Not adjacent, or a team-mate.
        let mut c = game();
        c.pos.board.set_coord(DEF, Coord::new(7, 5));
        assert_eq!(run(&mut c, &mut step()).0, Flow::Goto(Label::END_BLOCKING));
        let mut c = game();
        c.pos.board.remove(DEF);
        c.pos.board.set_coord(2, Coord::new(6, 5));
        c.pos.board.set_state(2, PState(STANDING));
        assert_eq!(run(&mut c, &mut step()).0, Flow::Goto(Label::END_BLOCKING));
        // A blitz without a defender ends the turn.
        let mut c = game();
        c.pos.board.set_state(DEF, PState(PRONE));
        c.pos.acting.action = Some(PlayerAction::Blitz);
        let (flow, out) = run(&mut c, &mut step());
        assert_eq!(flow, Flow::Goto(Label::END_BLOCKING));
        assert_eq!(keys(&out), vec![(ParamKey::EndTurn, 1), (ParamKey::CheckForgo, 1)]);
    }

    /// A BLITZ_MOVE becomes a BLITZ.
    #[test]
    fn a_blitz_move_becomes_a_blitz() {
        let mut c = game();
        c.pos.acting.action = Some(PlayerAction::BlitzMove);
        let (flow, _) = run(&mut c, &mut with_defender());
        assert_eq!(flow, Flow::Next);
        assert_eq!(c.pos.acting.action, Some(PlayerAction::Blitz));
    }

    /// The block-kind question: SELECT_BLOCK_KIND with the replaced mode as the last one, the
    /// flag spent, the wait; the next command restores the mode and blocks.
    /// engine: StepInitBlocking `ask_for_block_kind` and the SELECT_BLOCK_KIND restore of
    /// `execute_step` (Java :173-182, :270-288); `ask_for_block_kind_sets_turn_mode_and_cont`,
    /// `ask_for_block_kind_prompts_and_a_plain_block_restores_the_turn_mode`,
    /// `select_block_kind_turn_mode_restored_before_execution`.
    #[test]
    fn the_block_kind_question_waits_and_the_answer_restores_the_turn_mode() {
        let mut c = game();
        let mut e = with_defender();
        set_param(&mut e, &Param { key: ParamKey::AskForBlockKind, v: 1 });
        assert_eq!(run(&mut c, &mut e), (Flow::Continue, vec![]));
        assert_eq!((c.pos.g.turn_mode, c.pos.g.last_turn_mode), (TurnMode::SelectBlockKind, Some(TurnMode::Regular)));
        assert!(!flag(&e, F_ASK_FOR_BLOCK_KIND));
        assert_eq!(c.pos.g.defender, NO_SLOT);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::BLOCK, DEF as i16, 0), &mut fx), Flow::Next);
        assert_eq!((c.pos.g.turn_mode, c.pos.g.last_turn_mode), (TurnMode::Regular, Some(TurnMode::SelectBlockKind)));
        assert_eq!(c.pos.g.defender, DEF);
    }

    /// `a_putrid_re_block_waits_and_the_deselect_ends_the_action`,
    /// `a_deselect_ends_the_player_action`, `block_command_validator_refuses_a_self_block` (the
    /// newest revision); the block command names the
    /// defender and clears the block kinds; a self-block is refused.
    #[test]
    fn the_wait_takes_the_block_the_deselect_and_the_end_of_the_turn() {
        for action in [PlayerAction::PutridRegurgitationBlock, PlayerAction::Stab, PlayerAction::ProjectileVomit] {
            let mut c = game();
            c.pos.acting.action = Some(action);
            let mut e = step();
            assert_eq!(run(&mut c, &mut e), (Flow::Continue, vec![]));
            let mut fx = Box::new(Fx::new());
            assert_eq!(command(&mut c, &mut e, &Action::new(act::END_PLAYER_ACTION, 0, 0), &mut fx), Flow::Goto(Label::END_BLOCKING));
            assert_eq!(fx.published(0).map(|p| (p.key, p.v)), Some((ParamKey::EndPlayerAction, 1)));
            assert_eq!(fx.published(1), None);
        }
        let mut c = game();
        let mut e = step();
        set_param(&mut e, &Param { key: ParamKey::UsingVomit, v: 1 });
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::BLOCK, ATT as i16, 0), &mut fx), Flow::Continue);
        assert_eq!(e.p[DEFENDER], 0);
        assert_eq!(command(&mut c, &mut e, &Action::new(act::BLOCK, DEF as i16, 0), &mut fx), Flow::Next);
        assert_eq!(e.p[DEFENDER], DEF as i16 + 1);
        assert!(!flag(&e, F_USING_VOMIT));
        let mut c = game();
        let mut e = step();
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::END_TURN, 0, 0), &mut fx), Flow::Goto(Label::END_BLOCKING));
        assert_eq!(fx.published(0).map(|p| (p.key, p.v)), Some((ParamKey::EndTurn, 1)));
    }

    /// Kick 'em marks its chainsaw skill used, Putrid Regurgitation its vomit skill; a
    /// CHAINSAW block marks nothing.
    /// engine: step_init_blocking.rs `execute_step` (Java :290-314),
    /// `vomit_skill_marked_used_for_putrid_block_action`
    #[test]
    fn kick_em_and_putrid_regurgitation_mark_their_skill_used() {
        use crate::enums::SkillId;
        for (action, skill) in [
            (PlayerAction::KickEmBlock, SkillId::KickEmWhileTheyReDown),
            (PlayerAction::PutridRegurgitationBlock, SkillId::PutridRegurgitation),
            (PlayerAction::Chainsaw, SkillId::Chainsaw),
        ] {
            let mut c = game();
            let mut skills = *c.pos.players[ATT as usize].skills();
            skills.insert(skill);
            c.pos.players[ATT as usize].set_skills(skills);
            c.pos.acting.action = Some(action);
            assert_eq!(run(&mut c, &mut with_defender()).0, Flow::Next);
            assert_eq!(c.pos.acting.used_skills.has(skill), action != PlayerAction::Chainsaw);
            assert_eq!(c.pos.g.defender, DEF);
        }
    }

    /// `set_parameter`: every key is stored, none consumed; a fresh entry is the engine's
    /// default.
    #[test]
    fn the_parameters_are_stored() {
        let mut e = Entry::new(StepId::InitBlocking);
        assert_eq!(e.p, [0; 6]);
        for (key, bit) in [
            (ParamKey::UsingStab, F_USING_STAB),
            (ParamKey::UsingChainsaw, F_USING_CHAINSAW),
            (ParamKey::UsingVomit, F_USING_VOMIT),
            (ParamKey::UsingBreatheFire, F_USING_BREATHE_FIRE),
            (ParamKey::UsingChomp, F_USING_CHOMP),
            (ParamKey::EndTurn, F_END_TURN),
            (ParamKey::EndPlayerAction, F_END_PLAYER_ACTION),
            (ParamKey::AskForBlockKind, F_ASK_FOR_BLOCK_KIND),
            (ParamKey::PublishDefender, F_PUBLISH_DEFENDER),
        ] {
            assert_eq!(set_param(&mut e, &Param { key, v: 1 }), Recv::Pass);
            assert!(flag(&e, bit));
            assert_eq!(set_param(&mut e, &Param { key, v: 0 }), Recv::Pass);
            assert_eq!(e.p[FLAGS], 0);
        }
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::BlockDefenderId, v: 0 }), Recv::Pass);
        assert_eq!(e.p[DEFENDER], 1);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::MultiBlockDefenderId, v: NO_PLAYER as i32 }), Recv::Pass);
        // (class a) A player, which cannot come in bb2025, is ignored.
        let before = e;
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::MultiBlockDefenderId, v: 3 }), Recv::Pass);
        assert_eq!(e, before);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::BlockDefenderId, v: NO_PLAYER as i32 }), Recv::Unknown);
        // The bits of the table are the bits of the flags.
        for f in FIELDS.iter().filter(|f| f.at == FLAGS) {
            assert_eq!(f.bits, 1);
        }
    }
}
