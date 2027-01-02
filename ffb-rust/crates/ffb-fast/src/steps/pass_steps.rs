//! The steps of the bb2025 Pass sequence between INIT_PASSING and END_PASSING
//! (`generator/bb2025/pass.rs`), one module a step:
//!
//! - [`bombardier`]: `step/action/pass/step_bombardier.rs` with the bb2025 Bombardier hook;
//! - [`animosity`]: `step/action/pass/step_animosity.rs` with the bb2025 Animosity hook;
//! - [`pass_block`]: `step/mixed/pass/step_pass_block.rs`;
//! - [`dispatch_passing`]: `step/action/pass/step_dispatch_passing.rs`;
//! - [`pass`]: `step/bb2025/pass/step_pass.rs`;
//! - [`hail_mary_pass`]: `step/bb2025/pass/step_hail_mary_pass.rs` with the bb2025 Pass hook;
//! - [`missed_pass`]: `step/bb2025/pass/step_missed_pass.rs`;
//! - [`intercept`]: `step/bb2025/pass/step_intercept.rs`;
//! - [`resolve_pass`]: `step/bb2025/pass/step_resolve_pass.rs`;
//! - [`hand_over`]: `step/bb2025/pass/step_hand_over.rs`.
//!
//! The pass state the engine keeps on the game (`pass_result`, `pass_catcher_id`, the
//! interception fields) is not in `Position`: here the result travels as PASS_ACCURATE and the
//! catcher as CATCHER_ID, which every pass sequence sets anew. Reports, events, statistics and
//! the range ruler are not held.

use crate::board::{Slot, NO_SLOT, SLOTS};
use crate::stack::Entry;
use crate::steps::NO_PLAYER;

/// The slot of a payload word that holds slot + 1 (0 = none).
fn slot_of(word: i16) -> Slot {
    if word == 0 {
        NO_SLOT
    } else {
        (word - 1) as Slot
    }
}

/// Stores a player parameter as slot + 1; `false` for a value that is no slot.
fn put_slot(e: &mut Entry, at: usize, v: i32) -> bool {
    e.p[at] = if v == NO_PLAYER as i32 {
        0
    } else if v >= 0 && v < SLOTS as i32 {
        v as i16 + 1
    } else {
        return false;
    };
    true
}

/// `StepBombardier`: nothing but the Bombardier hook, which makes a bomb throw a bomb turn.
pub mod bombardier {
    use crate::board::{is_home_slot, NO_SLOT};
    use crate::dice::Dice;
    use crate::enums::{PlayerAction, SkillId, TurnMode};
    use crate::injury::is_bomb_turn;
    use crate::reroll::mark_skill_used;
    use crate::steps::end_turn::set_turn_mode;
    use crate::machine::{Flow, Fx, Param, Recv};
    use crate::rules::Ctx;
    use crate::stack::Entry;
    use crate::steps::Field;

    pub const FIELDS: &[Field] = &[];
    pub const UNSET: &[&str] = &[];

    /// The hook (`BombardierStepModifier`, run for whoever acts): a bomb action outside a bomb
    /// turn marks Bombardier used on the acting player and makes the turn a bomb turn of his
    /// team (the blitz kind in a blitz turn).
    pub fn start<D: Dice>(ctx: &mut Ctx<D>, _e: &mut Entry, _fx: &mut Fx) -> Flow {
        let pos = &mut ctx.pos;
        let bomb = matches!(pos.acting.action, Some(PlayerAction::ThrowBomb) | Some(PlayerAction::HailMaryBomb));
        if bomb && !is_bomb_turn(pos.g.turn_mode) {
            let slot = pos.acting.slot;
            if slot != NO_SLOT {
                mark_skill_used(pos, slot, SkillId::Bombardier);
            }
            let home = slot != NO_SLOT && is_home_slot(slot);
            let blitz = pos.g.turn_mode == TurnMode::Blitz;
            let mode = match (home, blitz) {
                (true, true) => TurnMode::BombHomeBlitz,
                (true, false) => TurnMode::BombHome,
                (false, true) => TurnMode::BombAwayBlitz,
                (false, false) => TurnMode::BombAway,
            };
            set_turn_mode(pos, mode);
        }
        Flow::Next
    }

    /// `set_parameter`: nothing is taken.
    pub fn set_param(_e: &mut Entry, _p: &Param) -> Recv {
        Recv::Pass
    }
}

/// `StepAnimosity` with `AnimosityBehaviour` (bb2025).
pub mod animosity {
    use super::{put_slot, slot_of};
    use crate::board::NO_SLOT;
    use crate::dice::{Dice, RollKind};
    use crate::enums::{Label, ParamKey, SkillId};
    use crate::injury::is_bomb_turn;
    use crate::machine::{Flow, Fx, Param, Recv};
    use crate::reroll::{self, action, source, Offer};
    use crate::rules::{Action, Ctx};
    use crate::stack::Entry;
    use crate::state::{ap, keyword, Position};
    use crate::steps::{Field, FieldKind};

    pub const GOTO_ON_FAILURE: usize = 0;
    /// `catcher_id`: slot + 1, 0 = none.
    pub const CATCHER: usize = 1;
    /// The re-roll state (`reroll` payload convention, shift 0).
    pub const RR: usize = 2;

    pub const FIELDS: &[Field] = &[
        Field::label("gotoLabelOnFailure", GOTO_ON_FAILURE),
        Field::new("catcherId", CATCHER, FieldKind::Player, 0).plus_one(),
        reroll::action_field(RR, 0),
        reroll::source_field(RR, 0),
    ];
    pub const UNSET: &[&str] = &["playerIdSingleUseReRoll"];

    /// `minimum_roll_animosity`.
    const MINIMUM_ROLL: i32 = 2;

    /// bb2025 `SkillMechanic::animosity_exists` of the thrower and the step's catcher: one of
    /// the values of the thrower's skill is "all" or a keyword of the catcher. `None`: keywords
    /// that are not held on both sides.
    pub fn animosity_exists(pos: &Position, catcher: i16) -> Option<bool> {
        let (thrower, catcher) = (pos.g.thrower, slot_of(catcher));
        if thrower == NO_SLOT || catcher == NO_SLOT {
            return Some(false);
        }
        let (t, c) = (&pos.players[thrower as usize], &pos.players[catcher as usize]);
        if t.animosity_all {
            return Some(true);
        }
        if t.animosity & c.keywords & !keyword::UNHELD != 0 {
            return Some(true);
        }
        if t.animosity & c.keywords & keyword::UNHELD != 0 {
            return None;
        }
        Some(false)
    }

    /// `StepAnimosity::execute_step` with the bb2025 `AnimosityBehaviour`.
    ///
    /// A bomb turn goes on. The first run rolls when `animosity_exists`; after an answered
    /// offer the roll is made again when the team re-roll works (`reroll::use_team`, with its
    /// Loner roll), else the acting player suffers animosity. The roll: one **D6**, the skill
    /// marked used for the acting player, 2 or more (a 1 never) clears the flag. A failed first
    /// roll: the offer of `ask_for_reroll_if_available_for` for the thrower; a team re-roll:
    /// the step records the action and the source "TRR" and waits; no offer, or a failed second
    /// roll: the flag. At the end the flag decides: the failure label, or the next step.
    ///
    /// Unported: keywords that are not held (before any die); after the die of a failed first
    /// roll a thrower with an unused skill that re-rolls a single die, with Pro, of a team with
    /// the Team Mascot and an offer, or a turn mode `reroll` does not decide; a recorded source
    /// that is not the team re-roll, a use `reroll::use_team` does not decide.
    pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, _fx: &mut Fx) -> Flow {
        let pos = &mut ctx.pos;
        if is_bomb_turn(pos.g.turn_mode) {
            return Flow::Next;
        }
        let thrower = pos.g.thrower;
        let re_rolled = reroll::action_of(e.p[RR], 0) == action::ANIMOSITY;
        let mut do_roll = false;
        if re_rolled {
            match reroll::source_of(e.p[RR], 0) {
                source::NONE => pos.acting.set_flag(ap::SUFFERING_ANIMOSITY, true),
                // (`use_reroll` for a thrower that is none uses nothing: not met, the offer
                // is made for a thrower.)
                source::TEAM if thrower != NO_SLOT => {
                    if reroll::use_team_held(pos, &mut ctx.dice, thrower) {
                        do_roll = true
                    } else {
                        pos.acting.set_flag(ap::SUFFERING_ANIMOSITY, true)
                    }
                }
                // (a) The offer is made for a thrower and records "TRR" only.
                _ => {
                    debug_assert!(false, "animosity: a re-roll source the step never records");
                    return Flow::Unported;
                }
            }
        } else {
            match animosity_exists(pos, e.p[CATCHER]) {
                Some(v) => do_roll = v,
                None => {
                    debug_assert!(false, "a keyword that is not held is refused at entry (entry::class_c)");
                    return Flow::Unported;
                }
            }
        }
        if do_roll {
            let roll = ctx.dice.d6(RollKind::Other);
            let acting = pos.acting.slot;
            if acting != NO_SLOT {
                reroll::mark_skill_used(pos, acting, SkillId::Animosity);
            }
            // `ReportAnimosityRoll(acting, successful, roll, 2, reRolled, [])`: re-rolled is the
            // recorded action with its source (a roll after the answer has the team's).
            if D::RECORDS {
                use crate::report::{Rep, SkillRollId};
                let ok = roll == 6 || (roll != 1 && roll >= MINIMUM_ROLL);
                ctx.dice.report(Rep::SkillRoll { id: SkillRollId::Animosity, slot: acting, ok, roll: roll as i8, minimum: MINIMUM_ROLL as i8, re_rolled, other: NO_SLOT });
            }
            if roll == 6 || (roll != 1 && roll >= MINIMUM_ROLL) {
                pos.acting.set_flag(ap::SUFFERING_ANIMOSITY, false);
            } else if !re_rolled {
                // (a) A roll is made for a thrower only (`animosity_exists` is false without
                // one).
                if thrower == NO_SLOT {
                    debug_assert!(false, "animosity: a failed roll without a thrower");
                    return Flow::Unported;
                }
                // The offer for the thrower (`ask_for_reroll_if_available_for`, as StepTrapDoor
                // asks it): his unused single-die skill, the team re-roll or the Team Mascot,
                // Pro of the acting player. The step records "TRR"; an accept that names the
                // skill, the mascot or Pro spends it in `reroll::use_team`.
                match reroll::other_offer(pos, thrower) {
                    // (a): Unknown is never produced since m37 (every offer is decided).
                    o @ (Offer::None | Offer::Unknown) => {
                        debug_assert!(o != Offer::Unknown, "an undecided offer");
                        pos.acting.set_flag(ap::SUFFERING_ANIMOSITY, true)
                    }
                    Offer::Asked => {
                        reroll::set_action(&mut e.p[RR], 0, action::ANIMOSITY);
                        reroll::set_source(&mut e.p[RR], 0, source::TEAM);
                        if D::RECORDS {
                            crate::report::show_re_roll_dialog(&mut ctx.dice, &ctx.pos, thrower);
                        }
                        return Flow::Continue;
                    }
                }
            } else {
                pos.acting.set_flag(ap::SUFFERING_ANIMOSITY, true);
            }
        }
        if pos.acting.flag(ap::SUFFERING_ANIMOSITY) {
            Flow::Goto(Label::from_u8(e.p[GOTO_ON_FAILURE] as u8))
        } else {
            Flow::Next
        }
    }

    /// `handle_command`: `UseReRoll { false }` clears the source; the step runs again. Only
    /// the step that waits for the answer to its own offer is held.
    pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
        if reroll::action_of(e.p[RR], 0) != action::ANIMOSITY || !reroll::answer(&mut e.p[RR], 0, a.kind) {
            return Flow::Unported;
        }
        start(ctx, e, fx)
    }

    /// `set_parameter`; nothing is consumed.
    pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
        match p.key {
            ParamKey::GotoLabelOnFailure => e.p[GOTO_ON_FAILURE] = p.v as i16,
            ParamKey::CatcherId => {
                if !put_slot(e, CATCHER, p.v) {
                    // (a) CATCHER_ID is published by the fast core only: a slot or none.
                    debug_assert!(false, "CATCHER_ID that is no slot");
                    return Recv::Unknown;
                }
            }
            _ => {}
        }
        Recv::Pass
    }
}

/// `StepPassBlock` (bb2020 + bb2025) with the mixed On the Ball mechanic.
pub mod pass_block {
    //! `StepPassBlock`: `ffb-engine/src/step/mixed/pass/step_pass_block.rs` (the step the
    //! engine builds for BB2025), in full; DUMP_OFF_PASS_BLOCK, PASS_BLOCK_KEEPS_OLD_PLAYER_STATE
    //! and PASS_BLOCK_TEAM_RE_ROLL are on.
    //!
    //! No thrower, a bomb turn, a hand-over: the next step. The pass blockers: the players of
    //! the team that does not throw with a skill that lets them move when the opponent passes
    //! and with tackle zones; during a dump-off without the player whose action it interrupted
    //! (the saved acting player once the window runs, else the acting player). None, and no
    //! window: the next step.
    //!
    //! The window opens (turn mode not a pass block): the old turn mode, the acting player's
    //! current move and rush are kept in the payload; during a dump-off the turn mode becomes
    //! DUMP_OFF_PASS_BLOCK and the acting player, the defender and the target selection are
    //! saved and cleared from the game (`PassBlockSave`), else the turn mode becomes PASS_BLOCK
    //! and the other team is playing; the acting player's old state is saved and the acting
    //! player cleared; every player of the blocking team on the pitch with a state has it
    //! saved and is made active exactly when he is a pass blocker (the interrupted player keeps
    //! his state); a Hail Mary pass puts the ball, moving and out of play, on the pass square, a
    //! Hail Mary bomb the bomb. The Select sequence follows over this step (`push_self`).
    //!
    //! Back in the window: an acting player without tackle zones loses his action and ends the
    //! window; an ended action: the action goes to none and, unless it was acted and no pass
    //! blocker is active any more (which ends the window), the next Select sequence follows over
    //! this step. The end of the window: every saved player on the pitch with tackle zones gets
    //! his saved state back; after a dump-off the saved acting player, defender and target
    //! selection come back, else the thrower acts again (his PASS action, passed, his old
    //! state, his current move and rush as kept); the old turn mode comes back (and the
    //! thrower's team plays again unless it was a dump-off), the move squares are cleared (and
    //! worked out again after a dump-off), the Hail Mary ball goes back to the thrower, the
    //! Hail Mary bomb away. The step is then done (the save is emptied).
    //!
    //! Payload: the label, the flags (`endTurn`, `endPlayerAction`, `goingForIt`, the saved
    //! states written), the current move, the old turn mode (discriminant + 1, 0 = no window:
    //! the engine's `resume`). The saved states and what has no JSON key: `Position::pass_block`.

    use crate::acting::{acted, set_player};
    use crate::board::{is_home_slot, Slot, NO_SLOT, TEAM_SLOTS};
    use crate::dice::Dice;
    use crate::enums::{ParamKey, PlayerAction, TurnMode};
    use crate::injury::is_bomb_turn;
    use crate::machine::{Flow, Fx, Param, Recv};
    use crate::moves::is_pass_block;
    use crate::props::prop;
    use crate::pstate::PState;
    use crate::rules::Ctx;
    use crate::stack::Entry;
    use crate::state::{ap, stat, Acting, PassBlockSave, Position};
    use crate::steps::block_ball_and_chain::word_state;
    use crate::steps::end_feeding::change_player_action_to_none;
    use crate::steps::end_turn::set_turn_mode;
    use crate::steps::hit_and_run::TURN_MODE_NAMES;
    use crate::steps::{Field, FieldKind};

    pub const GOTO_ON_END: usize = 0;
    pub const FLAGS: usize = 1;
    pub const F_END_TURN: i16 = 1 << 0;
    pub const F_END_PLAYER_ACTION: i16 = 1 << 1;
    pub const F_GOING_FOR_IT: i16 = 1 << 2;
    /// `oldPlayerStates` is written (the window has opened).
    pub const F_SAVED: i16 = 1 << 3;
    pub const CURRENT_MOVE: usize = 2;
    /// The old turn mode: discriminant + 1, 0 = no window.
    pub const OLD_TURN_MODE: usize = 3;

    pub const FIELDS: &[Field] = &[
        Field::label("gotoLabelOnEnd", GOTO_ON_END),
        Field::bit("endTurn", FLAGS, 0),
        Field::bit("endPlayerAction", FLAGS, 1),
        Field::bit("goingForIt", FLAGS, 2),
        Field::new("oldPlayerStates", FLAGS, FieldKind::NonEmpty, 0).packed(3, 1),
        Field::new("currentMove", CURRENT_MOVE, FieldKind::Int, 0),
        Field::new("oldTurnMode", OLD_TURN_MODE, FieldKind::Names(TURN_MODE_NAMES), 0).plus_one(),
    ];
    pub const UNSET: &[&str] = &[];

    /// The first slot of a team and its number of slots (a slot without a player has no state,
    /// and every rule here reads the state first).
    fn team(_pos: &Position, home: bool) -> (usize, usize) {
        (if home { 0 } else { TEAM_SLOTS }, TEAM_SLOTS)
    }

    /// `find_pass_blockers_excluding_interrupted`: a bit per team slot.
    fn blockers(pos: &Position, home: bool) -> u32 {
        let (base, n) = team(pos, home);
        let mut bits = 0u32;
        for i in 0..n {
            let s = (base + i) as Slot;
            if pos.players[s as usize].has_prop(prop::CAN_MOVE_WHEN_OPPONENT_PASSES)
                && pos.board.state(s).unwrap_or(PState(0)).has_tacklezones()
            {
                bits |= 1 << i;
            }
        }
        if pos.g.thrower_action == Some(PlayerAction::DumpOff) {
            let interrupted = match pos.pass_block.old_acting {
                Some(a) => a.slot,
                None => pos.acting.slot,
            };
            if interrupted != NO_SLOT && is_home_slot(interrupted) == home {
                bits &= !(1 << (interrupted as usize % TEAM_SLOTS));
            }
        }
        bits
    }

    /// `check_no_player_active`.
    fn no_player_active(pos: &Position, home: bool, blockers: u32) -> bool {
        let (base, n) = team(pos, home);
        (0..n).all(|i| blockers & 1 << i == 0 || !pos.board.state((base + i) as Slot).is_some_and(|st| st.is_active()))
    }

    fn on_pitch(pos: &Position, s: Slot) -> bool {
        let c = pos.board.coord(s);
        c.is_some() && !c.is_box()
    }

    /// `execute_step` (`start` and every command).
    pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
        let pos = &ctx.pos;
        let thrower = pos.g.thrower;
        if thrower == NO_SLOT || is_bomb_turn(pos.g.turn_mode) {
            return Flow::Next;
        }
        if matches!(pos.g.thrower_action, Some(PlayerAction::HandOver) | Some(PlayerAction::HandOverMove)) {
            return Flow::Next;
        }
        let home = !is_home_slot(thrower);
        let blockers = blockers(pos, home);
        if blockers == 0 && e.p[OLD_TURN_MODE] == 0 {
            return Flow::Next;
        }
        let (mut pos, mut en) = (ctx.pos, *e);
        let opening = !is_pass_block(pos.g.turn_mode);
        let flow = if !opening {
            window(&mut pos, &mut en, home, blockers)
        } else {
            open(&mut pos, &mut en, home, blockers)
        };
        match flow {
            Some(f) => {
                (ctx.pos, *e) = (pos, en);
                if f == Flow::Continue {
                    // The window opens: `DialogPassBlockParameter`, no timer stop.
                    if D::RECORDS && opening {
                        crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::PASS_BLOCK, false);
                    }
                    // The Select sequence over this step.
                    crate::seqs::select(fx, &crate::seqs::SelectParams { update_persistence: false, is_blitz_move: false });
                    fx.push_self();
                    return Flow::Next;
                }
                f
            }
            // (a) `window` / `open` / `restore` refuse only what the fast core never makes: a
            // Squig Rage retirement (`change_player_action_to_none`, refused at entry), a window
            // that ends without the old turn mode this step stored when it opened it (only
            // this step sets PASS_BLOCK / DUMP_OFF_PASS_BLOCK), a state word of a player on the
            // pitch that does not pack (every held state packs).
            None => {
                debug_assert!(false, "a pass block window the fast core never makes");
                Flow::Unported
            }
        }
    }

    /// The window runs. `Some(Flow::Continue)`: the next Select sequence (the caller pushes it);
    /// `None`: unported.
    fn window(pos: &mut Position, e: &mut Entry, home: bool, blockers: u32) -> Option<Flow> {
        let slot = pos.acting.slot;
        if slot != NO_SLOT && pos.board.state(slot).is_some_and(|st| !st.has_tacklezones()) {
            change_player_action_to_none(pos).ok()?;
            e.p[FLAGS] = (e.p[FLAGS] | F_END_TURN) & !F_END_PLAYER_ACTION;
        }
        if e.p[FLAGS] & F_END_PLAYER_ACTION != 0 {
            let has_acted = acted(pos);
            change_player_action_to_none(pos).ok()?;
            if has_acted && no_player_active(pos, home, blockers) {
                e.p[FLAGS] |= F_END_TURN;
            } else {
                e.p[FLAGS] &= !F_END_PLAYER_ACTION;
                return Some(Flow::Continue);
            }
        }
        if e.p[FLAGS] & F_END_TURN != 0 {
            if e.p[OLD_TURN_MODE] == 0 {
                // The engine expects the resume state here.
                return None;
            }
            restore(pos, e)?;
        }
        pos.pass_block = PassBlockSave::EMPTY;
        Some(Flow::Next)
    }

    /// The end of the window.
    fn restore(pos: &mut Position, e: &Entry) -> Option<()> {
        let save = pos.pass_block;
        let base = if save.home { 0 } else { TEAM_SLOTS };
        for (i, &w) in save.states.iter().enumerate() {
            let s = (base + i) as Slot;
            if w != 0 && on_pitch(pos, s) && pos.board.state(s).is_some_and(|st| st.has_tacklezones()) {
                pos.board.set_state(s, word_state(w));
            }
        }
        let old_mode = TurnMode::from_u8(e.p[OLD_TURN_MODE] as u8 - 1);
        let dump_off = old_mode == TurnMode::DumpOff;
        if dump_off {
            if let Some(a) = save.old_acting {
                pos.acting = a;
            }
            pos.g.defender = save.old_defender;
            pos.target = save.old_target;
        } else {
            let thrower = pos.g.thrower;
            set_player(pos, thrower, pos.g.thrower_action.unwrap_or(PlayerAction::Pass));
            pos.acting.strength = pos.players[thrower as usize].stats[stat::ST] as i16;
            pos.acting.old_state = save.old_acting_state;
            pos.acting.action = pos.g.thrower_action;
            pos.acting.set_flag(ap::HAS_PASSED, true);
            if e.p[CURRENT_MOVE] >= 0 {
                pos.acting.current_move = e.p[CURRENT_MOVE];
                pos.acting.set_flag(ap::GOES_FOR_IT, e.p[FLAGS] & F_GOING_FOR_IT != 0);
            }
        }
        set_turn_mode(pos, old_mode);
        if !dump_off {
            pos.g.home_playing = !pos.g.home_playing;
        }
        pos.move_squares.clear();
        if dump_off {
            let jumping = pos.acting.flag(ap::JUMPING);
            crate::moves::update_move_squares(pos, jumping).ok()?;
        }
        match pos.g.thrower_action {
            Some(PlayerAction::HailMaryPass) => {
                pos.g.ball_in_play = true;
                pos.g.ball = pos.board.coord(pos.g.thrower);
                pos.g.ball_moving = false;
            }
            Some(PlayerAction::HailMaryBomb) => pos.g.bomb = crate::geom::Coord::NONE,
            _ => {}
        }
        Some(())
    }

    /// The window opens. `Some(Flow::Continue)`: the Select sequence (the caller pushes it).
    fn open(pos: &mut Position, e: &mut Entry, home: bool, available: u32) -> Option<Flow> {
        if available == 0 {
            // (The report that nobody blocks the pass.)
            return Some(Flow::Next);
        }
        let old_mode = pos.g.turn_mode;
        e.p[OLD_TURN_MODE] = old_mode as i16 + 1;
        e.p[CURRENT_MOVE] = pos.acting.current_move;
        e.p[FLAGS] = if pos.acting.flag(ap::GOES_FOR_IT) { e.p[FLAGS] | F_GOING_FOR_IT } else { e.p[FLAGS] & !F_GOING_FOR_IT };
        let mut save = PassBlockSave::EMPTY;
        save.home = home;
        if old_mode == TurnMode::DumpOff {
            set_turn_mode(pos, TurnMode::DumpOffPassBlock);
            save.old_acting = Some(pos.acting);
            save.old_defender = core::mem::replace(&mut pos.g.defender, NO_SLOT);
            save.old_target = pos.target.take();
        } else {
            set_turn_mode(pos, TurnMode::PassBlock);
            pos.g.home_playing = !pos.g.home_playing;
        }
        save.old_acting_state = pos.acting.old_state;
        if pos.acting.slot != NO_SLOT {
            pos.acting = Acting::NONE;
        }
        let interrupted = save.old_acting.map_or(NO_SLOT, |a| a.slot);
        let (base, n) = team(pos, home);
        for i in 0..n {
            let s = (base + i) as Slot;
            if !on_pitch(pos, s) {
                continue;
            }
            let Some(st) = pos.board.state(s) else { continue };
            // A saved state of id 0 would read as "none saved" (no player on the pitch has it).
            match PState::to_word(st.0 as i32) {
                Some(w) if w != 0 => save.states[i] = w,
                _ => return None,
            }
            if s == interrupted {
                continue;
            }
            pos.board.set_state(s, st.change_active(available & 1 << i != 0));
        }
        e.p[FLAGS] |= F_SAVED;
        match pos.g.thrower_action {
            Some(PlayerAction::HailMaryPass) => {
                pos.g.ball_in_play = false;
                pos.g.ball = pos.g.pass_coordinate;
                pos.g.ball_moving = true;
            }
            Some(PlayerAction::HailMaryBomb) => pos.g.bomb = pos.g.pass_coordinate,
            _ => {}
        }
        pos.pass_block = save;
        Some(Flow::Continue)
    }

    /// `set_parameter` with `consumes_parameter`: END_TURN and END_PLAYER_ACTION are consumed
    /// by the step whose window runs. (The step never waits: no `handle_command`.)
    pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
        let bit = match p.key {
            ParamKey::GotoLabelOnEnd => {
                e.p[GOTO_ON_END] = p.v as i16;
                return Recv::Pass;
            }
            ParamKey::EndTurn => F_END_TURN,
            ParamKey::EndPlayerAction => F_END_PLAYER_ACTION,
            // (a) No fast step publishes PASS_BLOCK_RESUME.
            ParamKey::PassBlockResume => {
                debug_assert!(false, "PASS_BLOCK_RESUME is never published");
                return Recv::Unknown;
            }
            _ => return Recv::Pass,
        };
        e.p[FLAGS] = if p.v != 0 { e.p[FLAGS] | bit } else { e.p[FLAGS] & !bit };
        if e.p[OLD_TURN_MODE] != 0 {
            Recv::Consumed
        } else {
            Recv::Pass
        }
    }
}

/// `StepDispatchPassing`.
pub mod dispatch_passing {
    use super::put_slot;
    use crate::board::NO_SLOT;
    use crate::dice::Dice;
    use crate::enums::{Label, ParamKey, PlayerAction};
    use crate::machine::{Flow, Fx, Param, Recv};
    use crate::rules::Ctx;
    use crate::stack::Entry;
    use crate::steps::{Field, FieldKind};

    pub const GOTO_ON_END: usize = 0;
    pub const GOTO_ON_HAIL_MARY_PASS: usize = 1;
    pub const GOTO_ON_HAND_OVER: usize = 2;
    /// `catcher_id`: slot + 1, 0 = none.
    pub const CATCHER: usize = 3;

    pub const FIELDS: &[Field] = &[
        Field::label("gotoLabelOnEnd", GOTO_ON_END),
        Field::label("gotoLabelOnHailMaryPass", GOTO_ON_HAIL_MARY_PASS),
        Field::label("gotoLabelOnHandOver", GOTO_ON_HAND_OVER),
        Field::new("catcherId", CATCHER, FieldKind::Player, 0).plus_one(),
    ];
    pub const UNSET: &[&str] = &[];

    /// (a) No thrower or no thrower action (the engine step waits): StepInitPassing sets both
    /// before the step runs.
    pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, _fx: &mut Fx) -> Flow {
        let pos = &ctx.pos;
        let Some(action) = pos.g.thrower_action else {
            debug_assert!(false, "a pass dispatched without a thrower action");
            return Flow::Unported;
        };
        if pos.g.thrower == NO_SLOT {
            debug_assert!(false, "a pass dispatched without a thrower");
            return Flow::Unported;
        }
        let label = |at: usize| Flow::Goto(Label::from_u8(e.p[at] as u8));
        match action {
            PlayerAction::Pass | PlayerAction::ThrowBomb | PlayerAction::DumpOff => Flow::Next,
            PlayerAction::HailMaryPass | PlayerAction::HailMaryBomb => label(GOTO_ON_HAIL_MARY_PASS),
            PlayerAction::HandOver => label(GOTO_ON_HAND_OVER),
            _ => label(GOTO_ON_END),
        }
    }

    /// `set_parameter`; nothing is consumed.
    pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
        match p.key {
            ParamKey::GotoLabelOnEnd => e.p[GOTO_ON_END] = p.v as i16,
            ParamKey::GotoLabelOnHailMaryPass => e.p[GOTO_ON_HAIL_MARY_PASS] = p.v as i16,
            ParamKey::GotoLabelOnHandOver => e.p[GOTO_ON_HAND_OVER] = p.v as i16,
            ParamKey::CatcherId => {
                if !put_slot(e, CATCHER, p.v) {
                    // (a) CATCHER_ID is published by the fast core only: a slot or none.
                    debug_assert!(false, "CATCHER_ID that is no slot");
                    return Recv::Unknown;
                }
            }
            _ => {}
        }
        Recv::Pass
    }
}

/// `StepPass` (bb2025): the pass roll of the acting player's PASS.
///
/// Ported: the range and the modifiers (`crate::passing`), the roll (none without a passing
/// ability or out of range), accurate, inaccurate and fumble, the pass out of range (the ball
/// stays with the thrower), and what a failed pass is offered, in the engine's order
/// (`failed_pass_offers`): the thrower's Pass skill, once a pass (`Scalars::pass_skill_used`),
/// as a skill-use question; else the re-roll dialog (`crate::reroll`; the thrower's unused
/// Pass or The Ballista is its skill), whose bare accept is the team re-roll; then, for a
/// natural 1 of a thrower who does not drop fumbles, the Safe Pass question. The answers:
/// a skill-use answer acts by the skill it names (`command`), a declined or unusable re-roll
/// lets the first result stand.
///
/// The dump-off: the blocked defender throws (not the acting player, not on the playing team);
/// a failed dump-off is offered nothing when he has neither Pass nor an unused single-die skill
/// (the team re-roll, the mascot and Pro are not his).
///
/// Unported, each at its branch: no thrower or thrower action (the step waits); a thrower who
/// neither PASSes or bombs as the acting player nor dumps off; a failed dump-off of a thrower
/// with Pass or an unused single-die skill (the question would be spent on him), a dump-off
/// step loaded with a re-roll state; an offer `reroll::offer_with` does not decide;
/// USING_MODIFYING_SKILL; a dump-off with the modifying skill answered.
///
/// The pass of the Working in Tandem "pass" twin to the "block" twin is PASS_TO_PARTNER
/// (`find_passing_distance`): no range modifier, neither Accurate nor Cannoneer.
///
/// Strong Passing Game (`getModifyingSkill`, the acting thrower's skill that adds his ST to
/// the pass, asked about when it would change the result): it rides on the re-roll dialog,
/// raises the dialog (PASS / TRR) when nothing else is offered, is asked about alone after a
/// re-roll or when the accepted source did not work (`reroll_unspent`); used, the same die is
/// evaluated with the ST while the skill is unused, and the skill is marked used.
pub mod pass {
    use crate::board::NO_SLOT;
    use crate::dice::{Dice, RollKind};
    use crate::enums::{Label, ParamKey, PlayerAction, SkillId};
    use crate::geom::Coord;
    use crate::machine::{Flow, Fx, Param, Recv};
    use crate::passing::{evaluate_pass, find_passing_distance, pass_minimum_roll, pass_modifiers, PassOutcome};
    use crate::props::prop;
    use crate::reroll::{self, action, source, Answered, Offer};
    use crate::rules::{act, Action, Ctx};
    use crate::stack::Entry;
    use crate::state::{pass_result, stat};
    use crate::steps::catch_scatter_throw_in::mode;
    use crate::steps::{Field, FieldKind, NO_PLAYER};

    pub const GOTO_ON_END: usize = 0;
    pub const GOTO_ON_MISSED_PASS: usize = 1;
    pub const GOTO_ON_SAVED_FUMBLE: usize = 2;
    pub const ROLL: usize = 3;
    pub const MINIMUM_ROLL: usize = 4;
    /// The re-roll state (`crate::reroll`) from bit 0, and `using_safe_pass` in the two bits
    /// from [`SAFE_SHIFT`].
    pub const RR: usize = 5;
    pub const SAFE_SHIFT: u8 = reroll::BITS;
    /// `using_safe_pass`: not answered, declined, used (the JSON boolean + 1).
    pub const SAFE_NONE: i16 = 0;
    pub const SAFE_DECLINED: i16 = 1;
    pub const SAFE_USED: i16 = 2;
    /// `using_modifying_skill` (Strong Passing Game) in the two bits from here, as
    /// `using_safe_pass`: not answered, declined, used.
    pub const MOD_SHIFT: u8 = SAFE_SHIFT + 2;

    /// `PassOutcome` as PASS_RESULT carries it.
    pub const RESULT_COMPLETE: i32 = 0;
    pub const RESULT_INACCURATE: i32 = 1;
    pub const RESULT_FUMBLE: i32 = 2;

    pub const FIELDS: &[Field] = &[
        Field::label("gotoLabelOnEnd", GOTO_ON_END),
        Field::label("gotoLabelOnMissedPass", GOTO_ON_MISSED_PASS),
        Field::label("gotoLabelOnSavedFumble", GOTO_ON_SAVED_FUMBLE),
        Field::new("roll", ROLL, FieldKind::Int, 0),
        Field::new("minimumRoll", MINIMUM_ROLL, FieldKind::Int, 0),
        reroll::action_field(RR, 0),
        reroll::source_field(RR, 0),
        // Absent while not answered.
        Field::flag("usingSafePass", RR).plus_one().packed(SAFE_SHIFT, 2),
        // Absent while not answered.
        Field::flag("usingModifyingSkill", RR).plus_one().packed(MOD_SHIFT, 2),
    ];
    pub const UNSET: &[&str] = &["playerIdSingleUseReRoll"];

    #[inline]
    fn safe_pass(e: &Entry) -> i16 {
        (e.p[RR] >> SAFE_SHIFT) & 3
    }

    #[inline]
    fn modifying(e: &Entry) -> i16 {
        (e.p[RR] >> MOD_SHIFT) & 3
    }

    /// The result held in the pass state (`Scalars::pass_result`): `Some(None)` none, `None` a
    /// result the step does not take (WILDLY_INACCURATE).
    fn stored_result(v: u8) -> Option<Option<PassOutcome>> {
        match v {
            pass_result::NONE => Some(None),
            pass_result::ACCURATE => Some(Some(PassOutcome::Accurate)),
            pass_result::INACCURATE => Some(Some(PassOutcome::Inaccurate)),
            pass_result::FUMBLE => Some(Some(PassOutcome::Fumble)),
            pass_result::SAVED_FUMBLE => Some(Some(PassOutcome::SavedFumble)),
            _ => None,
        }
    }

    /// `statBasedModifier(canAddStrengthToPass)`: the thrower's ST while his Strong Passing
    /// Game is unused (in the activation's set and his own), else none (0).
    fn unused_strength(pos: &crate::state::Position, thrower: crate::board::Slot) -> i32 {
        let s = SkillId::StrongPassingGame;
        let p = &pos.players[thrower as usize];
        if p.has_skill(s) && !pos.used[thrower as usize].has(s) && !pos.acting.used_skills.has(s) {
            p.stats[stat::ST] as i32
        } else {
            0
        }
    }

    /// `getModifyingSkill`: the thrower is the acting player, has a skill that adds strength to
    /// the pass (`skill_id_with_property`, used or not), and the result with the unused skill's
    /// ST added differs from `current`.
    fn modifying_skill(pos: &crate::state::Position, thrower: crate::board::Slot, roll: i32, d: i32, modifiers: i32, current: PassOutcome) -> bool {
        let p = &pos.players[thrower as usize];
        if thrower != pos.acting.slot || !p.has_prop(prop::CAN_ADD_STRENGTH_TO_PASS) {
            return false;
        }
        let pa = p.stats[stat::PA] as i32;
        evaluate_pass(pa, p.has_prop(prop::DONT_DROP_FUMBLES), roll, d, modifiers - unused_strength(pos, thrower)) != current
    }

    /// (F17.1) The report side of `getModifyingSkill`: `ReportModifiedPassResult(skill,
    /// modified)` when the thrower is the acting player and the result with the unused Strong
    /// Passing Game ST (none when used or not had) differs from `current` (`None`: no result
    /// held, which always differs). `skill`: the thrower's skill that adds strength to the pass,
    /// used or not (`skill_id_with_property`), none for a thrower without one.
    #[allow(clippy::too_many_arguments)]
    fn report_modified<D: Dice>(pos: &crate::state::Position, dice: &mut D, thrower: crate::board::Slot, roll: i32, d: i32, modifiers: i32, current: Option<PassOutcome>) {
        if thrower != pos.acting.slot {
            return;
        }
        let p = &pos.players[thrower as usize];
        let modified = evaluate_pass(p.stats[stat::PA] as i32, p.has_prop(prop::DONT_DROP_FUMBLES), roll, d, modifiers - unused_strength(pos, thrower));
        if Some(modified) == current {
            return;
        }
        let skill = reroll::only_skill_with(pos, thrower, prop::CAN_ADD_STRENGTH_TO_PASS).flatten();
        dice.report(crate::report::Rep::ModifiedPassResult { skill, result: outcome_code(modified) as u8 });
    }

    /// The `report::pass_mod` result code of a pass result.
    pub(crate) fn outcome_code(r: PassOutcome) -> u64 {
        use crate::report::pass_mod::result as c;
        match r {
            PassOutcome::Accurate => c::ACCURATE,
            PassOutcome::Inaccurate => c::INACCURATE,
            PassOutcome::Fumble => c::FUMBLE,
            PassOutcome::SavedFumble => c::SAVED_FUMBLE,
        }
    }

    /// `ReportPassRoll` (bb2025 `StepPass::execute_step`): the thrower, the roll and minimum
    /// roll the step holds, re-rolled while a re-rolled action and its source are set, the
    /// modifiers over the distance (none out of range), the result code, the bomb, the Strong
    /// Passing Game ST added (0 for none).
    #[allow(clippy::too_many_arguments)]
    fn report_roll<D: Dice>(pos: &crate::state::Position, dice: &mut D, e: &Entry, thrower: crate::board::Slot, distance: Option<i32>, result: u64, bomb: bool, stat: i32) {
        use crate::report::pass_mod as m;
        let mut mods = match distance {
            Some(d) => crate::passing::pass_modifier_bits(pos, thrower, d) | (d as u64 + 1) << m::DIST_SHIFT,
            None => 0,
        };
        mods |= result << m::RESULT_SHIFT;
        if bomb {
            mods |= m::BOMB;
        }
        mods |= (stat.clamp(0, 15) as u64) << m::STAT_SHIFT;
        let re_rolled = reroll::action_of(e.p[RR], 0) != action::NONE && reroll::source_of(e.p[RR], 0) != source::NONE;
        dice.report(crate::report::Rep::Roll {
            id: crate::report::RollId::Pass,
            slot: thrower,
            ok: result == m::result::ACCURATE,
            roll: e.p[ROLL] as i8,
            minimum: e.p[MINIMUM_ROLL] as i8,
            re_rolled,
            mods,
        });
    }

    /// `start`: the interception state of the pass is new (Java builds the pass state with the
    /// step), then the step runs.
    pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
        let g = &mut ctx.pos.g;
        g.interceptor_chosen = false;
        g.interceptor = NO_SLOT;
        g.pass_old_turn_mode = None;
        run(ctx, e, fx)
    }

    /// `execute_step` with `with_passing_distance`. The result is kept in the pass state
    /// (`Scalars::pass_result`) whenever one is made.
    fn run<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
        let pos = &mut ctx.pos;
        let thrower = pos.g.thrower;
        // (a) StepInitPassing sets the thrower and his action before the step.
        let Some(thrower_action) = pos.g.thrower_action else {
            debug_assert!(false, "a pass without a thrower action");
            return Flow::Unported;
        };
        // The acting player's PASS or bomb, or the dump-off of the blocked defender (who is not
        // on the playing team). (a) The fast core starts a Pass sequence only so: the acting
        // player's PASS / THROW_BOMB (InitPassing), the defender's DUMP_OFF (StepDumpOff, the
        // opposing team's player during the block); the Hail Mary kinds go to StepHailMaryPass.
        let dump_off = thrower_action == PlayerAction::DumpOff;
        if thrower == NO_SLOT
            || !(dump_off || matches!(thrower_action, PlayerAction::Pass | PlayerAction::ThrowBomb) && thrower == pos.acting.slot)
            || dump_off && (thrower == pos.acting.slot || pos.is_active_team(thrower))
        {
            debug_assert!(false, "a pass the fast core never starts");
            return Flow::Unported;
        }
        let bomb = thrower_action == PlayerAction::ThrowBomb;
        // A dump-off is offered the thrower's Pass skill only (m37 round 9, below): another
        // recorded re-roll is not held.
        if dump_off && !matches!(reroll::action_of(e.p[RR], 0), action::NONE | action::PASS) {
            return Flow::Unported;
        }
        // Strong Passing Game answered: the thrower is the acting player (no dump-off).
        let mod_state = modifying(e);
        if dump_off && mod_state != SAFE_NONE {
            return Flow::Unported;
        }
        // The answer to the re-roll offer; skipped while the modifying skill is used (its
        // answer re-enters with the source still set). `unspent`: a source that did not work,
        // the modifying skill not answered (the Strong Passing Game question comes first).
        let mut unspent = false;
        let stands = if mod_state == SAFE_USED && reroll::action_of(e.p[RR], 0) == action::PASS {
            false
        } else {
            let had_source = reroll::source_of(e.p[RR], 0) != source::NONE;
            // `use_reroll(.., thrower)`: the thrower's (the acting player but for a dump-off).
            match reroll::answered_of(pos, &mut ctx.dice, thrower, e.p[RR], 0, action::PASS) {
                Answered::First => false,
                Answered::ReRoll => {
                    e.p[ROLL] = 0;
                    reroll::set_source(&mut e.p[RR], 0, source::NONE);
                    pos.g.pass_result = pass_result::NONE;
                    false
                }
                // (a): Unknown is never produced since m37 (`use_source_of` is total).
                r @ (Answered::Failed | Answered::Unknown) => {
                    debug_assert!(r != Answered::Unknown, "an undecided re-roll");
                    unspent = had_source && mod_state == SAFE_NONE;
                    true
                }
            }
        };
        // A bomb: the bomb moves, and its thrower is the original bombardier unless one is
        // recorded.
        if bomb {
            pos.g.bomb_moving = true;
            if pos.g.original_bombardier == NO_SLOT {
                pos.g.original_bombardier = thrower;
            }
        } else {
            pos.g.ball_moving = true;
        }
        let p = &pos.players[thrower as usize];
        let from = pos.board.coord(thrower);
        // The pass from the Working in Tandem "pass" twin to the "block" twin is
        // PASS_TO_PARTNER: no range modifier, and neither Accurate nor Cannoneer.
        let distance = find_passing_distance(pos, thrower, pos.g.pass_coordinate);
        let modifiers = match distance {
            Some(d) => pass_modifiers(pos, thrower, d),
            None => 0,
        };
        let pa = p.stats[stat::PA] as i32;
        // `reroll_unspent`: the Strong Passing Game question for the die that lies, when the
        // skill would change its result (`showUseModifyingSkillDialog`).
        if unspent {
            if let Some(d) = distance {
                // `getModifyingSkill` compares with the result loaded from the pass state (the
                // one this step stored when it offered the re-roll).
                let current = match stored_result(pos.g.pass_result) {
                    Some(Some(r)) => r,
                    Some(None) => {
                        let r = evaluate_pass(pa, p.has_prop(prop::DONT_DROP_FUMBLES), e.p[ROLL] as i32, d, modifiers);
                        if r == PassOutcome::SavedFumble && safe_pass(e) == SAFE_DECLINED { PassOutcome::Fumble } else { r }
                    }
                    // (a) bb2025 never makes WILDLY_INACCURATE (the engine's PassMechanic
                    // returns FUMBLE instead; nothing of the fast core writes it).
                    None => {
                        debug_assert!(false, "a WILDLY_INACCURATE pass result");
                        return Flow::Unported;
                    }
                };
                // The call's report, against the result the pass state holds (none: always).
                if D::RECORDS {
                    let held = stored_result(pos.g.pass_result).flatten();
                    report_modified(pos, &mut ctx.dice, thrower, e.p[ROLL] as i32, d, modifiers, held);
                }
                if modifying_skill(pos, thrower, e.p[ROLL] as i32, d, modifiers, current) {
                    fx.publish(ParamKey::PassingDistance, d);
                    // `showUseModifyingSkillDialog`, no timer stop.
                    if D::RECORDS {
                        crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::SKILL_USE, false);
                    }
                    return Flow::Continue;
                }
            }
        }
        if e.p[ROLL] == 0 {
            let minimum = match distance {
                Some(d) => pass_minimum_roll(pa, d, modifiers),
                None => 0,
            };
            e.p[MINIMUM_ROLL] = minimum as i16;
            e.p[ROLL] = if minimum > 0 { ctx.dice.d6(RollKind::Pass) as i16 } else { 0 };
        }
        // `ReportSkillUse(thrower, Strong Passing Game, true, ADD_STRENGTH_TO_ROLL)` on every run
        // while the answer stands, before the roll's report (out of range too).
        if D::RECORDS && mod_state == SAFE_USED && pos.players[thrower as usize].has_prop(prop::CAN_ADD_STRENGTH_TO_PASS) {
            ctx.dice.report(crate::report::Rep::SkillUse {
                slot: thrower,
                skill: SkillId::StrongPassingGame,
                used: true,
                use_: crate::report::su::ADD_STRENGTH_TO_ROLL,
                null_skill: false,
            });
        }
        let Some(d) = distance else {
            // `ReportPassRoll` of the pass out of range: no distance, no modifiers, the result
            // the pass state holds or FUMBLE.
            if D::RECORDS && !stands {
                let code = match stored_result(pos.g.pass_result) {
                    Some(Some(r)) if mod_state != SAFE_USED => outcome_code(r),
                    _ => crate::report::pass_mod::result::FUMBLE,
                };
                let stat = if mod_state == SAFE_USED { unused_strength(pos, thrower) } else { 0 };
                report_roll(pos, &mut ctx.dice, e, thrower, None, code, bomb, stat);
            }
            // Out of range: never thrown. The ball (the bomb) stays with the thrower, the drive
            // turns over.
            if from.is_some() {
                if bomb {
                    pos.g.bomb = from;
                    pos.g.bomb_moving = false;
                } else {
                    pos.g.ball = from;
                    pos.g.ball_moving = false;
                }
            }
            pos.g.pass_result = pass_result::FUMBLE;
            fx.publish(ParamKey::PassFumble, 1);
            fx.publish(ParamKey::DontDropFumble, 0);
            fx.publish(ParamKey::CatcherId, NO_PLAYER as i32);
            fx.publish(ParamKey::PassResultParam, RESULT_FUMBLE);
            return Flow::Next;
        };
        // Strong Passing Game used: on every run while the answer stands, the result with the
        // skill's ST while it is unused, then the skill is marked used (a later run evaluates
        // without it, as the engine step does). Otherwise the engine's `execute_step` loads the
        // result from the game's pass state and evaluates the roll only when none is held: a
        // result an earlier pass left there stands, though the die is rolled (a second StepPass
        // after a pass blocker's own pass).
        // The report's Strong Passing Game ST (`statBasedRollModifier`), before it is marked used.
        let stat_added = if D::RECORDS && mod_state == SAFE_USED { unused_strength(pos, thrower) } else { 0 };
        let mut result = if mod_state == SAFE_USED {
            let strength = unused_strength(pos, thrower);
            let r = evaluate_pass(pa, p.has_prop(prop::DONT_DROP_FUMBLES), e.p[ROLL] as i32, d, modifiers - strength);
            if p.has_prop(prop::CAN_ADD_STRENGTH_TO_PASS) {
                reroll::mark_skill_used(pos, thrower, SkillId::StrongPassingGame);
            }
            r
        } else {
            match stored_result(pos.g.pass_result) {
                Some(None) => evaluate_pass(pa, p.has_prop(prop::DONT_DROP_FUMBLES), e.p[ROLL] as i32, d, modifiers),
                Some(Some(r)) => r,
                // (a) bb2025 never makes WILDLY_INACCURATE (as above).
                None => {
                    debug_assert!(false, "a WILDLY_INACCURATE pass result");
                    return Flow::Unported;
                }
            }
        };
        let p = &pos.players[thrower as usize];
        // `handleSafePass`: a declined Safe Pass makes the saved fumble a fumble.
        if result == PassOutcome::SavedFumble && safe_pass(e) == SAFE_DECLINED {
            result = PassOutcome::Fumble;
        }
        pos.g.pass_result = match result {
            PassOutcome::Accurate => pass_result::ACCURATE,
            PassOutcome::Inaccurate => pass_result::INACCURATE,
            PassOutcome::Fumble => pass_result::FUMBLE,
            PassOutcome::SavedFumble => pass_result::SAVED_FUMBLE,
        };
        // `ReportPassRoll`: on every run but one the engine's `executeStep` returns from before it
        // (a declined or unspendable re-roll: `stands`).
        if D::RECORDS && !stands {
            report_roll(pos, &mut ctx.dice, e, thrower, Some(d), outcome_code(result), bomb, stat_added);
        }
        let flow = match result {
            PassOutcome::Accurate => {
                if pos.g.pass_coordinate.is_some() {
                    if bomb {
                        pos.g.bomb = pos.g.pass_coordinate;
                    } else {
                        pos.g.ball = pos.g.pass_coordinate;
                    }
                }
                fx.publish(ParamKey::PassResultParam, RESULT_COMPLETE);
                fx.publish(ParamKey::PassAccurate, 1);
                Flow::Goto(Label::from_u8(e.p[GOTO_ON_END] as u8))
            }
            PassOutcome::SavedFumble | PassOutcome::Fumble | PassOutcome::Inaccurate => {
                // The modifying skill (Strong Passing Game, the acting thrower's only): it rides
                // on the re-roll dialog, raises it on its own, or is asked about after a re-roll.
                let modifying = !dump_off && modifying_skill(pos, thrower, e.p[ROLL] as i32, d, modifiers, result);
                // `failed_pass_offers`' call's report (never after a declined or unusable
                // re-roll): the first failure of a thrower with a passing ability, else while the
                // modifying skill is not answered. (A dump-off's thrower is not the acting player.)
                if D::RECORDS && !stands && (reroll::action_of(e.p[RR], 0) == action::NONE && pa > 0 || mod_state == SAFE_NONE) {
                    report_modified(pos, &mut ctx.dice, thrower, e.p[ROLL] as i32, d, modifiers, Some(result));
                }
                // `failed_pass_offers`: not after a declined or unusable re-roll, not twice,
                // not for a thrower without a passing ability.
                if !stands && (reroll::action_of(e.p[RR], 0) != action::NONE || pa <= 0) {
                    // The question of the modifying skill alone, while not answered.
                    if mod_state == SAFE_NONE && modifying {
                        fx.publish(ParamKey::PassingDistance, d);
                        // `showUseModifyingSkillDialog`: DialogSkillUseParameter(thrower,
                        // modifying skill, 0), no timer stop.
                        if D::RECORDS {
                            crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::SKILL_USE, false);
                        }
                        return Flow::Continue;
                    }
                } else if !stands && reroll::action_of(e.p[RR], 0) == action::NONE && pa > 0 && dump_off {
                    // The thrower is not the acting player and not on the playing team (m37 round
                    // 9, the engine traced): `pass_skill_offer` asks him about his Pass skill
                    // (`find_player_reroll_source` of the thrower, REGULAR usage: Pass) once a
                    // pass, in a DialogSkillUseParameter of his id, which his coach answers (the
                    // legal list's decider: the thrower's owner); a use re-rolls for him
                    // (`use_reroll(.., thrower)`, `answered_of` above). The team re-roll, the
                    // mascot and Pro are not his (`re_roll_offer`), and DUMP_OFF prohibits the
                    // team re-roll anyway. (m37 round 10) Then an unused single-die skill of his (a
                    // star's): `ask_for_reroll_if_available_for(thrower, PASS)`, the re-roll
                    // offer for him (`reroll::other_offer`: his skill, recorded "TRR"; the team
                    // re-roll and Pro are not his). An accept naming the skill spends it for him
                    // (`use_reroll(.., thrower)`, `answered_of` above); a bare accept finds no
                    // team re-roll of his and the pass stands.
                    if !pos.g.pass_skill_used && p.has_skill(SkillId::Pass) {
                        pos.g.pass_skill_used = true;
                        fx.publish(ParamKey::PassingDistance, d);
                        // `showDialog(DialogSkillUseParameter(thrower, Pass, ..), actingTeam.hasPlayer(thrower))`.
                        if D::RECORDS {
                            let stop = crate::board::is_home_slot(thrower) == ctx.pos.g.home_playing;
                            crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::SKILL_USE, stop);
                        }
                        return Flow::Continue;
                    }
                    if reroll::other_offer(pos, thrower) == Offer::Asked {
                        reroll::set_action(&mut e.p[RR], 0, action::PASS);
                        reroll::set_source(&mut e.p[RR], 0, source::TEAM);
                        fx.publish(ParamKey::PassingDistance, d);
                        if D::RECORDS {
                            crate::report::show_re_roll_dialog(&mut ctx.dice, &ctx.pos, thrower);
                        }
                        return Flow::Continue;
                    }
                } else if !stands && reroll::action_of(e.p[RR], 0) == action::NONE && pa > 0 {
                    // `pass_skill_offer`: the thrower's skill of regular usage that re-rolls
                    // a pass (Pass alone), once a pass. The re-rolled action is not set yet.
                    if !pos.g.pass_skill_used && p.has_skill(SkillId::Pass) {
                        pos.g.pass_skill_used = true;
                        fx.publish(ParamKey::PassingDistance, d);
                        if D::RECORDS {
                            let stop = crate::board::is_home_slot(thrower) == ctx.pos.g.home_playing;
                            crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::SKILL_USE, stop);
                        }
                        return Flow::Continue;
                    }
                    match reroll::offer_with(pos, reroll::unused_pass_skill(pos)) {
                        // No offer: the modifying skill shows the dialog all the same.
                        // (a): Unknown is never produced since m37 (every offer is decided).
                        o @ (Offer::None | Offer::Unknown) if !modifying => {
                            debug_assert!(o != Offer::Unknown, "an undecided offer")
                        }
                        o => {
                            reroll::set_action(&mut e.p[RR], 0, action::PASS);
                            reroll::set_source(&mut e.p[RR], 0, source::TEAM);
                            fx.publish(ParamKey::PassingDistance, d);
                            if D::RECORDS {
                                crate::report::show_re_roll_dialog(&mut ctx.dice, &ctx.pos, thrower);
                                // A real offer with the modifying skill: the engine's
                                // `ask_for_reroll_if_available_for` showed the dialog, then the
                                // skill shows it again (step_pass.rs :460-466).
                                if o == Offer::Asked && modifying {
                                    crate::report::show_re_roll_dialog(&mut ctx.dice, &ctx.pos, thrower);
                                }
                            }
                            return Flow::Continue;
                        }
                    }
                }
                if result == PassOutcome::SavedFumble {
                    if safe_pass(e) == SAFE_NONE {
                        // The Safe Pass question: `showDialog(.., teamHome.hasPlayer(thrower))`.
                        fx.publish(ParamKey::PassingDistance, d);
                        if D::RECORDS {
                            crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::SKILL_USE, crate::board::is_home_slot(thrower));
                        }
                        return Flow::Continue;
                    }
                    reroll::mark_skill_used(pos, thrower, SkillId::SafePass);
                    // `ReportSkillUse(thrower, Safe Pass, true, SAVED_FUMBLE_BOMB | _BALL)`.
                    if D::RECORDS {
                        use crate::report::su;
                        let use_ = if matches!(thrower_action, PlayerAction::ThrowBomb | PlayerAction::HailMaryBomb) { su::SAVED_FUMBLE_BOMB } else { su::SAVED_FUMBLE_BALL };
                        ctx.dice.report(crate::report::Rep::SkillUse { slot: thrower, skill: SkillId::SafePass, used: true, use_, null_skill: false });
                    }
                    if bomb {
                        // The saved bomb is gone: nobody catches it.
                        pos.g.bomb = Coord::NONE;
                        pos.g.bomb_moving = false;
                    } else {
                        if from.is_some() {
                            pos.g.ball = from;
                        }
                        pos.g.ball_moving = false;
                    }
                    fx.publish(ParamKey::PassFumble, 0);
                    fx.publish(ParamKey::DontDropFumble, 1);
                    fx.publish(ParamKey::PassResultParam, RESULT_FUMBLE);
                    if bomb {
                        fx.publish(ParamKey::CatcherId, NO_PLAYER as i32);
                    }
                    Flow::Goto(Label::from_u8(e.p[GOTO_ON_SAVED_FUMBLE] as u8))
                } else if result == PassOutcome::Fumble {
                    // A fumbled bomb lies on the thrower's square, still moving; only a ball
                    // scatters here.
                    if from.is_some() {
                        if bomb {
                            pos.g.bomb = from;
                        } else {
                            pos.g.ball = from;
                            pos.g.ball_moving = false;
                        }
                    }
                    fx.publish(ParamKey::PassFumble, 1);
                    fx.publish(ParamKey::DontDropFumble, 0);
                    fx.publish(ParamKey::CatcherId, NO_PLAYER as i32);
                    fx.publish(ParamKey::PassResultParam, RESULT_FUMBLE);
                    if !bomb {
                        fx.publish(ParamKey::CatchScatterThrowInMode, (mode::SCATTER_BALL - 1) as i32);
                    }
                    Flow::Next
                } else {
                    if pos.g.pass_coordinate.is_some() {
                        if bomb {
                            pos.g.bomb = pos.g.pass_coordinate;
                        } else {
                            pos.g.ball = pos.g.pass_coordinate;
                        }
                    }
                    fx.publish(ParamKey::CatcherId, NO_PLAYER as i32);
                    fx.publish(ParamKey::PassResultParam, RESULT_INACCURATE);
                    Flow::Goto(Label::from_u8(e.p[GOTO_ON_MISSED_PASS] as u8))
                }
            }
        };
        fx.publish(ParamKey::PassingDistance, d);
        flow
    }

    /// `handle_command`, then `execute_step`. A declined re-roll clears the source; an accepted
    /// one keeps the recorded one. A skill-use answer acts by the skill it names
    /// (`SkillId::properties` and the StepPass command hooks of the skill registry): a skill
    /// that does not drop fumbles (Safe Pass, Safe Throw) answers the Safe Pass question; Pass
    /// and The Ballista set the re-rolled action and, when used, themselves as the source; any
    /// other skill (the agents' placeholder) changes nothing, and the step runs again; so does
    /// any other command (the engine's `_ => {}`). The skill that adds strength to the pass sets
    /// `using_modifying_skill`.
    pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
        match a.kind {
            act::DECLINE_RE_ROLL => reroll::set_source(&mut e.p[RR], 0, source::NONE),
            act::USE_RE_ROLL => {}
            act::USE_SKILL => {
                let used = a.a != 0;
                const STRONG_PASSING_GAME: i16 = SkillId::StrongPassingGame as i16;
                const SAFE_PASS: i16 = SkillId::SafePass as i16;
                const SAFE_THROW: i16 = SkillId::SafeThrow as i16;
                const PASS: i16 = SkillId::Pass as i16;
                const THE_BALLISTA: i16 = SkillId::TheBallista as i16;
                match a.b {
                    STRONG_PASSING_GAME => {
                        let v = if used { SAFE_USED } else { SAFE_DECLINED };
                        e.p[RR] = e.p[RR] & !(3 << MOD_SHIFT) | v << MOD_SHIFT;
                    }
                    SAFE_PASS | SAFE_THROW => {
                        let v = if used { SAFE_USED } else { SAFE_DECLINED };
                        e.p[RR] = e.p[RR] & !(3 << SAFE_SHIFT) | v << SAFE_SHIFT;
                    }
                    PASS | THE_BALLISTA => {
                        let src = if a.b == PASS { source::PASS } else { source::THE_BALLISTA };
                        reroll::set_action(&mut e.p[RR], 0, action::PASS);
                        reroll::set_source(&mut e.p[RR], 0, if used { src } else { source::NONE });
                    }
                    _ => {}
                }
            }
            // Any other command (a throw, a declaration sent again): the engine's last arm
            // changes nothing, and the step runs again as on a bare accept.
            _ => {}
        }
        run(ctx, e, fx)
    }

    /// `set_parameter`; nothing is consumed. CATCHER_ID goes to the game's pass state, which is
    /// not held.
    pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
        match p.key {
            ParamKey::GotoLabelOnEnd => e.p[GOTO_ON_END] = p.v as i16,
            ParamKey::GotoLabelOnFailure | ParamKey::GotoLabelOnMissedPass => e.p[GOTO_ON_MISSED_PASS] = p.v as i16,
            ParamKey::GotoLabelOnSuccess | ParamKey::GotoLabelOnSavedFumble => e.p[GOTO_ON_SAVED_FUMBLE] = p.v as i16,
            // (a) No fast step publishes USING_MODIFYING_SKILL to a pass step.
            ParamKey::UsingModifyingSkill => {
                debug_assert!(false, "USING_MODIFYING_SKILL is never published to StepPass");
                return Recv::Unknown;
            }
            _ => {}
        }
        Recv::Pass
    }
}

/// `StepHailMaryPass` (bb2025) with its PassBehaviour hook (`skill_behaviour/bb2025/
/// pass_behaviour.rs` `execute_hook`): a Long Bomb Passing Ability test whose ACCURATE result
/// deviates anyway; a fumble is offered the Pass skill (or The Ballista) once a pass, else the
/// team re-roll, then the Safe Pass question for a natural 1 of a thrower who does not drop
/// fumbles. A fumble bounces from the thrower (the failure label), a saved one stays with him
/// (the failure label), anything else lands on the target for MissedPass.
///
/// The minimum roll is `max(2, 1 + 3 + modifiers)` (PASS_MODIFIED_ONE_INACCURATE on). The step's
/// `passResult` is whatever PASS_RESULT set (the hook writes its own result only when the step
/// is done): FUMBLE reads as SAVED_FUMBLE while the step waits on a saved fumble.
///
/// The re-roll is used for the thrower, the skill re-roll and the offer go by the acting player
/// (as the engine's `use_reroll(.., thrower)` and `find_skill_reroll_source` do).
///
/// Unported: no thrower or a thrower who does not throw a HAIL_MARY_PASS, a
/// thrower with a skill that adds strength to the pass (its dialogs and reports), the
/// USING_MODIFYING_SKILL parameter, an answer that names such a skill, any command but a
/// re-roll or skill answer, a Safe Pass skill the player's skills do not name alone.
pub mod hail_mary_pass {
    use crate::board::NO_SLOT;
    use crate::dice::{Dice, RollKind};
    use crate::enums::{Label, ParamKey, PlayerAction, SkillId, TurnMode};
    use crate::machine::{Flow, Fx, Param, Recv};
    use crate::passing::{evaluate_pass, pass_modifiers, PassOutcome, LONG_BOMB};
    use crate::props::{prop, skill_props};
    use crate::reroll::{self, action, source, Answered, Offer};
    use crate::rules::{act, Action, Ctx};
    use crate::stack::Entry;
    use crate::state::{pass_result, stat};
    use crate::steps::catch_scatter_throw_in::mode;
    use crate::steps::{Field, FieldKind};

    pub const GOTO_ON_FAILURE: usize = 0;
    pub const ROLL: usize = 1;
    pub const MINIMUM_ROLL: usize = 2;
    /// The re-roll state (`crate::reroll`) from bit 0, and `using_safe_pass` in the two bits
    /// from [`SAFE_SHIFT`] (as StepPass holds them).
    pub const RR: usize = 3;
    pub const SAFE_SHIFT: u8 = reroll::BITS;
    pub const SAFE_NONE: i16 = 0;
    pub const SAFE_DECLINED: i16 = 1;
    pub const SAFE_USED: i16 = 2;
    /// `passResult`: 0 for none, else the place in [`RESULT_NAMES`] + 1. A PASS_RESULT value
    /// (`PassOutcome` discriminant) `v` is stored as `v + 1`.
    pub const RESULT: usize = 4;
    pub const PASS_SKILL_USED: usize = 5;

    pub const RESULT_NAMES: &[&str] = &["ACCURATE", "INACCURATE", "FUMBLE", "WILDLY_INACCURATE", "SAVED_FUMBLE"];
    pub const RESULT_FUMBLE: i16 = 3;
    pub const RESULT_SAVED_FUMBLE: i16 = 5;

    pub const FIELDS: &[Field] = &[
        Field::label("gotoLabelOnFailure", GOTO_ON_FAILURE),
        Field::new("roll", ROLL, FieldKind::Int, 0),
        Field::new("minimumRoll", MINIMUM_ROLL, FieldKind::Int, 0),
        reroll::action_field(RR, 0),
        reroll::source_field(RR, 0),
        // Absent while not answered.
        Field::flag("usingSafePass", RR).plus_one().packed(SAFE_SHIFT, 2),
        Field::new("passResult", RESULT, FieldKind::Names(RESULT_NAMES), 0).plus_one(),
        Field::flag("passSkillUsed", PASS_SKILL_USED),
    ];
    pub const UNSET: &[&str] = &["playerIdSingleUseReRoll", "usingModifyingSkill"];

    #[inline]
    fn safe_pass(e: &Entry) -> i16 {
        (e.p[RR] >> SAFE_SHIFT) & 3
    }

    /// The step waits: `passResult` as the engine writes it with the saved-fumble flag of this
    /// execution.
    fn wait(e: &mut Entry, saved: bool) -> Flow {
        if e.p[RESULT] == RESULT_FUMBLE || e.p[RESULT] == RESULT_SAVED_FUMBLE {
            e.p[RESULT] = if saved { RESULT_SAVED_FUMBLE } else { RESULT_FUMBLE };
        }
        Flow::Continue
    }

    /// `start` = `execute_step`.
    pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
        run(ctx, e, fx)
    }

    fn run<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
        let pos = &mut ctx.pos;
        let thrower = pos.g.thrower;
        // The thrower need not be the acting player: a Hail Mary thrower the pass block left
        // in the pass state throws again when the pass blocker's own throw is out of range.
        if thrower == NO_SLOT {
            // (a) StepInitPassing sets the thrower before the sequence.
            debug_assert!(false, "a Hail Mary pass without a thrower");
            return Flow::Unported;
        }
        if pos.g.thrower_action != Some(PlayerAction::HailMaryPass) {
            // (m37 round 7, class a) StepDispatchPassing sends HAIL_MARY_PASS and HAIL_MARY_BOMB
            // here only, and a HAIL_MARY_BOMB is declared only by the GUI (end_selecting).
            debug_assert!(false, "a HAIL_MARY_BOMB is declared only by the GUI (no legal code)");
            return Flow::Unported;
        }
        // The modifying skill (Strong Passing Game): its report, its dialogs, its roll. (m37 round
        // 7, class c) The Hail Mary thrower has Hail Mary Pass (canPassToAnySquare, the
        // declaration's skill); Strong Passing Game is Skrull Halfheight's Trait and he has no Hail
        // Mary Pass and never advances: refused at entry.
        if pos.players[thrower as usize].has_prop(prop::CAN_ADD_STRENGTH_TO_PASS) {
            debug_assert!(false, "Strong Passing Game with Hail Mary Pass is refused at entry (entry::class_c)");
            return Flow::Unported;
        }
        // PassBehaviour (bb2025) :80, at the top of the hook: `UtilServerDialog.hideDialog`.
        if D::RECORDS {
            crate::report::hide_dialog(&mut ctx.dice);
        }
        pos.g.ball_moving = true;
        // The re-roll block: a spent re-roll rolls afresh and forgets its source; a declined or
        // failed one stands on the roll.
        let do_roll = match reroll::answered_of(pos, &mut ctx.dice, thrower, e.p[RR], 0, action::PASS) {
            Answered::First => true,
            Answered::ReRoll => {
                e.p[ROLL] = 0;
                reroll::set_source(&mut e.p[RR], 0, source::NONE);
                true
            }
            // (a): Unknown is never produced since m37 (`use_source_of` is total).
            r @ (Answered::Failed | Answered::Unknown) => {
                debug_assert!(r != Answered::Unknown, "an undecided re-roll");
                false
            }
        };
        if e.p[ROLL] == 0 {
            e.p[ROLL] = ctx.dice.d6(RollKind::Pass) as i16;
        }
        let p = &pos.players[thrower as usize];
        let modifiers = pass_modifiers(pos, thrower, LONG_BOMB);
        let raw = evaluate_pass(p.stats[stat::PA] as i32, p.has_prop(prop::DONT_DROP_FUMBLES), e.p[ROLL] as i32, LONG_BOMB, modifiers);
        e.p[MINIMUM_ROLL] = (1 + LONG_BOMB + modifiers).max(2) as i16;
        let is_fumble = matches!(raw, PassOutcome::Fumble | PassOutcome::SavedFumble);
        let raw_saved = raw == PassOutcome::SavedFumble;
        let mut saved = raw_saved || (is_fumble && safe_pass(e) == SAFE_USED);
        if do_roll {
            pos.g.pass_result = match raw {
                PassOutcome::Accurate | PassOutcome::Inaccurate => pass_result::INACCURATE,
                PassOutcome::Fumble => pass_result::FUMBLE,
                PassOutcome::SavedFumble => pass_result::SAVED_FUMBLE,
            };
            // `ReportPassRoll` of the Hail Mary pass (PassBehaviour: under `doRoll`, before the
            // re-roll cascade): a long bomb, the result with ACCURATE made INACCURATE, successful
            // unless a fumble.
            if D::RECORDS {
                use crate::report::pass_mod as m;
                let code = match raw {
                    PassOutcome::Accurate | PassOutcome::Inaccurate => m::result::INACCURATE,
                    PassOutcome::Fumble => m::result::FUMBLE,
                    PassOutcome::SavedFumble => m::result::SAVED_FUMBLE,
                };
                let mods = crate::passing::pass_modifier_bits(pos, thrower, LONG_BOMB)
                    | (LONG_BOMB as u64 + 1) << m::DIST_SHIFT
                    | code << m::RESULT_SHIFT
                    | m::HAIL_MARY;
                ctx.dice.report(crate::report::Rep::Roll {
                    id: crate::report::RollId::Pass,
                    slot: thrower,
                    ok: code == m::result::INACCURATE,
                    roll: e.p[ROLL] as i8,
                    minimum: e.p[MINIMUM_ROLL] as i8,
                    re_rolled: reroll::action_of(e.p[RR], 0) != action::NONE && reroll::source_of(e.p[RR], 0) != source::NONE,
                    mods,
                });
            }
        }
        // The fumble re-roll cascade, once: the re-rolled action is PASS from here on.
        if is_fumble && reroll::action_of(e.p[RR], 0) == action::NONE {
            reroll::set_action(&mut e.p[RR], 0, action::PASS);
            // `find_skill_reroll_source` (REGULAR turns only): the Pass skill or The Ballista.
            if e.p[PASS_SKILL_USED] == 0 && pos.g.turn_mode == TurnMode::Regular && reroll::unused_pass_skill(pos) {
                e.p[PASS_SKILL_USED] = 1;
                pos.g.pass_skill_used = true;
                if D::RECORDS {
                    let stop = crate::board::is_home_slot(thrower) == ctx.pos.g.home_playing;
                    crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::SKILL_USE, stop);
                }
                return wait(e, saved);
            }
            match reroll::offer_with(pos, reroll::unused_pass_skill(pos)) {
                Offer::Asked => {
                    reroll::set_source(&mut e.p[RR], 0, source::TEAM);
                    if D::RECORDS {
                        crate::report::show_re_roll_dialog(&mut ctx.dice, &ctx.pos, thrower);
                    }
                    return wait(e, saved);
                }
                // (a): Unknown is never produced since m37 (every offer is decided).
                o @ (Offer::None | Offer::Unknown) => debug_assert!(o != Offer::Unknown, "an undecided offer"),
            }
        }
        // `handleSafePass`.
        let mut dont_drop = None;
        if is_fumble {
            if raw_saved {
                match safe_pass(e) {
                    SAFE_NONE => return wait(e, saved),
                    SAFE_DECLINED => {
                        saved = false;
                        pos.g.pass_result = pass_result::FUMBLE;
                    }
                    _ => {
                        // (a): `only_skill_with` is always Some since m37.
                        let found = reroll::only_skill_with(pos, thrower, prop::DONT_DROP_FUMBLES);
                        debug_assert!(found.is_some(), "only_skill_with undecided");
                        let skill = found.flatten().unwrap_or(SkillId::SafePass);
                        reroll::mark_skill_used(pos, thrower, skill);
                        // `ReportSkillUse(thrower, skill, true, SAVED_FUMBLE_BALL)` (a
                        // HAIL_MARY_BOMB, the other use, is refused above).
                        if D::RECORDS {
                            ctx.dice.report(crate::report::Rep::SkillUse { slot: thrower, skill, used: true, use_: crate::report::su::SAVED_FUMBLE_BALL, null_skill: false });
                        }
                        saved = true;
                        dont_drop = Some(true);
                    }
                }
            }
            if !saved {
                dont_drop = Some(false);
            }
        }
        let from = pos.board.coord(thrower);
        let flow = if is_fumble && saved {
            pos.g.ball = from;
            pos.g.ball_moving = false;
            fx.publish(ParamKey::PassFumble, 0);
            Flow::Goto(Label::from_u8(e.p[GOTO_ON_FAILURE] as u8))
        } else if is_fumble {
            pos.g.ball = from;
            fx.publish(ParamKey::PassFumble, 1);
            fx.publish(ParamKey::CatchScatterThrowInMode, (mode::SCATTER_BALL - 1) as i32);
            Flow::Goto(Label::from_u8(e.p[GOTO_ON_FAILURE] as u8))
        } else {
            pos.g.ball = pos.g.pass_coordinate;
            fx.publish(ParamKey::PassFumble, 0);
            Flow::Next
        };
        if let Some(d) = dont_drop {
            fx.publish(ParamKey::DontDropFumble, d as i32);
        }
        flow
    }

    /// `handle_command`, then `execute_step`: a declined re-roll clears the source, an accepted
    /// one keeps it; a skill answer acts by the skill it names (a skill that does not drop
    /// fumbles answers the Safe Pass question; Pass and The Ballista set the re-rolled action
    /// and, when used, themselves as the source; any other skill changes nothing).
    pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
        match a.kind {
            act::DECLINE_RE_ROLL => reroll::set_source(&mut e.p[RR], 0, source::NONE),
            act::USE_RE_ROLL => {}
            act::USE_SKILL => {
                if a.b < 0 || a.b as usize >= SkillId::COUNT {
                    return Flow::Unported;
                }
                let skill = SkillId::from_u8(a.b as u8);
                let used = a.a != 0;
                if skill_props(skill).has(prop::CAN_ADD_STRENGTH_TO_PASS) {
                    return Flow::Unported;
                } else if skill_props(skill).has(prop::DONT_DROP_FUMBLES) {
                    let v = if used { SAFE_USED } else { SAFE_DECLINED };
                    e.p[RR] = e.p[RR] & !(3 << SAFE_SHIFT) | v << SAFE_SHIFT;
                } else if matches!(skill, SkillId::Pass | SkillId::TheBallista) {
                    let src = if skill == SkillId::Pass { source::PASS } else { source::THE_BALLISTA };
                    reroll::set_action(&mut e.p[RR], 0, action::PASS);
                    reroll::set_source(&mut e.p[RR], 0, if used { src } else { source::NONE });
                }
            }
            _ => return Flow::Unported,
        }
        run(ctx, e, fx)
    }

    /// `set_parameter`; nothing is consumed.
    pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
        match p.key {
            ParamKey::GotoLabelOnFailure => e.p[GOTO_ON_FAILURE] = p.v as i16,
            ParamKey::PassResultParam => {
                if !(0..=3).contains(&p.v) {
                    // (a) PASS_RESULT is published by the fast core only: a RESULT_* value.
                    debug_assert!(false, "a PASS_RESULT out of range");
                    return Recv::Unknown;
                }
                e.p[RESULT] = p.v as i16 + 1;
            }
            // (a) No fast step publishes USING_MODIFYING_SKILL to a pass step.
            ParamKey::UsingModifyingSkill => {
                debug_assert!(false, "USING_MODIFYING_SKILL is never published to StepHailMaryPass");
                return Recv::Unknown;
            }
            _ => {}
        }
        Recv::Pass
    }
}

/// `StepMissedPass` (bb2025): the inaccurate pass scatters up to three squares from the target.
pub mod missed_pass {
    use crate::dice::Dice;
    use crate::enums::PlayerAction;
    use crate::machine::{Flow, Fx, Param, Recv};
    use crate::rules::Ctx;
    use crate::stack::Entry;
    use crate::enums::SkillId;
    use crate::rules::{act, Action};
    use crate::steps::catch_scatter_throw_in::DIRECTIONS;
    use crate::steps::pushback::DIR_NAMES;
    use crate::steps::{sq9_word, word_sq9, Field, FieldKind};

    /// Word 0: `rolls` (their number; the values are only reported), `doRoll`, `reRolling`,
    /// `directionArray` (its length, the same as `rolls`), `roll` (1 to 8, 0 = none).
    pub const FLAGS: usize = 0;
    const ROLLS_MASK: i16 = 3;
    const DO_ROLL: i16 = 1 << 2;
    const RE_ROLLING: i16 = 1 << 3;
    const DIRECTIONS_SHIFT: u8 = 4;
    const ROLL_SHIFT: u8 = 6;
    /// `coordinateFrom`, `coordinateTo`, `coordinate` as [`sq9_word`]s (0 = none).
    pub const FROM: usize = 1;
    pub const TO: usize = 2;
    pub const LAST_VALID: usize = 3;
    /// `direction`: its index in `DIR_NAMES` + 1, 0 = none (the roll's direction).
    pub const DIRECTION: usize = 4;

    /// The step waits only at the Blast It dialog (12-26); what it holds then is loaded.
    pub const FIELDS: &[Field] = &[
        Field::new("rolls", FLAGS, FieldKind::Count, 0).packed(0, 2),
        Field::bit("doRoll", FLAGS, 2),
        Field::bit("reRolling", FLAGS, 3),
        Field::new("directionArray", FLAGS, FieldKind::Count, 0).packed(DIRECTIONS_SHIFT, 2),
        Field::new("roll", FLAGS, FieldKind::Int, 0).packed(ROLL_SHIFT, 4),
        Field::new("coordinateFrom", FROM, FieldKind::Square9, 0),
        Field::new("coordinateTo", TO, FieldKind::Square9, 0),
        Field::new("coordinate", LAST_VALID, FieldKind::Square9, 0),
        Field::new("direction", DIRECTION, FieldKind::Names(&DIR_NAMES), 0).plus_one(),
    ];
    pub const UNSET: &[&str] = &[];

    /// `execute_step`: a bomb scatters as a ball does and lands as the bomb. The Blast It
    /// dialog (12-26): after each roll of a Hail Mary pass whose acting player has the skill
    /// that re-rolls its scatter, unused and not answered yet (`Scalars::using_blast_it` false),
    /// or used on this pass, the step waits for the answer ([`command`]); the answer's square
    /// (the roll again, or the one rolled) then stands. Unported: no pass coordinate, a player
    /// with several skills that re-roll the scatter or one through a temporary property, a
    /// thrower who is not the acting player at the dialog, a square further than one step off
    /// the pitch to hold.
    pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, _fx: &mut Fx) -> Flow {
        let pos = &mut ctx.pos;
        let bomb = matches!(pos.g.thrower_action, Some(PlayerAction::ThrowBomb) | Some(PlayerAction::HailMaryBomb));
        let acting = pos.acting.slot;
        let blast_it = if pos.acting.action == Some(PlayerAction::HailMaryPass) && acting != crate::board::NO_SLOT {
            // (a): `only_skill_with` is always Some since m37.
            let found = crate::reroll::only_skill_with(pos, acting, crate::props::prop::CAN_RE_ROLL_HMP_SCATTER);
            debug_assert!(found.is_some(), "only_skill_with undecided");
            found.flatten()
        } else {
            None
        };
        if e.p[FROM] == 0 {
            // (a) A missed pass has its target square on the pitch (the declared target, kept
            // by StepPass / StepHailMaryPass).
            let Some(w) = sq9_word(pos.g.pass_coordinate).filter(|_| pos.g.pass_coordinate.is_some()) else {
                debug_assert!(false, "a missed pass without a target on the pitch");
                return Flow::Unported;
            };
            e.p[FLAGS] |= DO_ROLL;
            e.p[FROM] = w;
        }
        let mut start = word_sq9(e.p[FROM]);
        let mut end = word_sq9(e.p[TO]);
        let mut last_valid = word_sq9(e.p[LAST_VALID]);
        while start.is_on_pitch() && e.p[FLAGS] & ROLLS_MASK < 3 {
            if e.p[FLAGS] & DO_ROLL != 0 {
                let roll = ctx.dice.scatter_direction();
                e.p[FLAGS] = e.p[FLAGS] & !(15 << ROLL_SHIFT) | (roll as i16) << ROLL_SHIFT;
                e.p[DIRECTION] = roll as i16;
                end = start.step(DIRECTIONS[(roll - 1) as usize], 1);
                last_valid = if end.is_on_pitch() { end } else { start };
            }
            let re_rolling = e.p[FLAGS] & RE_ROLLING != 0;
            if re_rolling {
                pos.move_squares.clear();
                if bomb {
                    pos.g.bomb = end;
                    pos.g.bomb_moving = true;
                } else {
                    pos.g.ball = end;
                    pos.g.ball_moving = true;
                }
            }
            if let Some(skill) = blast_it {
                let unused = !pos.acting.used_skills.has(skill) && !pos.used[acting as usize].has(skill);
                if ((unused && !pos.g.using_blast_it) || pos.g.using_blast_it) && !re_rolling {
                    // The dialog names the thrower's skill; the answer marks the acting player's.
                    if pos.g.thrower != acting {
                        // (a) With a Hail Mary Pass as the acting player's action he is the
                        // thrower (only a dump-off throws for another player, in a block).
                        debug_assert!(false, "a Hail Mary pass thrown by another player");
                        return Flow::Unported;
                    }
                    // (a) `end` is one step from a square on the pitch, `last_valid` on it.
                    let (Some(to), Some(at)) = (sq9_word(end), sq9_word(last_valid)) else {
                        debug_assert!(false, "a scatter square further than one step off the pitch");
                        return Flow::Unported;
                    };
                    e.p[TO] = to;
                    e.p[LAST_VALID] = at;
                    e.p[FLAGS] |= RE_ROLLING;
                    pos.move_squares.clear();
                    // `reportDirectionRoll`: the square rolled, before the dialog.
                    if D::RECORDS {
                        let roll = (e.p[FLAGS] >> ROLL_SHIFT & 15) as i8;
                        ctx.dice.report(crate::report::Rep::ScatterBall { rolls: [roll, 0, 0], n: 1, gust: false, carried: false });
                        // "The ball would land out of bounds!" for a square off the pitch.
                        if !end.is_on_pitch() {
                            ctx.dice.report(crate::report::Rep::Event { code: crate::report::event::BALL_WOULD_LAND_OUT });
                        }
                        // `DialogSkillUseParameter(thrower, Blast It, 0, usingBlastIt == null)`,
                        // no timer stop.
                        crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::SKILL_USE, false);
                    }
                    return Flow::Continue;
                }
            }
            if D::RECORDS {
                let roll = (e.p[FLAGS] >> ROLL_SHIFT & 15) as i8;
                // `reportDirectionRoll` of the square rolled again after the dialog.
                if re_rolling && e.p[FLAGS] & DO_ROLL != 0 {
                    ctx.dice.report(crate::report::Rep::ScatterBall { rolls: [roll, 0, 0], n: 1, gust: false, carried: false });
                    if !end.is_on_pitch() {
                        ctx.dice.report(crate::report::Rep::Event { code: crate::report::event::BALL_WOULD_LAND_OUT });
                    }
                }
                // The roll joins `rollList` (the recorder carries it to the report).
                ctx.dice.report(crate::report::Rep::ScatterRoll { roll });
            }
            let n = (e.p[FLAGS] & ROLLS_MASK) + 1;
            e.p[FLAGS] = e.p[FLAGS] & !(ROLLS_MASK | 3 << DIRECTIONS_SHIFT | RE_ROLLING) | n | n << DIRECTIONS_SHIFT | DO_ROLL;
            start = end;
            // (The payload keeps its squares only while the step waits.)
            e.p[FROM] = sq9_word(start).unwrap_or(-1);
        }
        if last_valid.is_none() {
            // (a) The loop rolls at least once from the target on the pitch.
            debug_assert!(false, "a missed pass that never scattered");
            return Flow::Unported;
        }
        // `ReportScatterBall` of `rollList`, which the recorder carries.
        if D::RECORDS {
            ctx.dice.report(crate::report::Rep::ScatterBall { rolls: [0; 3], n: 0, gust: false, carried: true });
        }
        pos.g.pass_coordinate = last_valid;
        pos.g.out_of_bounds = last_valid != end;
        if bomb {
            pos.g.bomb = last_valid;
            pos.g.bomb_moving = true;
        } else {
            pos.g.ball = last_valid;
            pos.g.ball_moving = true;
        }
        pos.move_squares.clear();
        Flow::Next
    }

    /// `handle_command`: a `UseSkill` naming a skill that re-rolls the Hail Mary scatter is the
    /// answer to the Blast It dialog: with fewer than three rolls, used rolls the direction
    /// again (the acting player's skill marked used), declined keeps it; used, the pass state
    /// holds Blast It (`Scalars::using_blast_it`). Then `execute_step`, also after any other
    /// command. (The "never use" answer has no command here.)
    pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
        let skill = if a.kind == act::USE_SKILL && a.b >= 0 && (a.b as usize) < SkillId::COUNT { Some(SkillId::ALL[a.b as usize]) } else { None };
        if let Some(skill) = skill.filter(|s| crate::props::skill_props(*s).has(crate::props::prop::CAN_RE_ROLL_HMP_SCATTER)) {
            let used = a.a != 0;
            if e.p[FLAGS] & ROLLS_MASK < 3 {
                e.p[FLAGS] = if used { e.p[FLAGS] | DO_ROLL } else { e.p[FLAGS] & !DO_ROLL };
                if used {
                    let acting = ctx.pos.acting.slot;
                    if acting != crate::board::NO_SLOT {
                        crate::reroll::mark_skill_used(&mut ctx.pos, acting, skill);
                    }
                }
            }
            // `ReportSkillUse(thrower, skill, doRoll, RE_ROLL_DIRECTION)`.
            if D::RECORDS {
                let do_roll = e.p[FLAGS] & DO_ROLL != 0;
                ctx.dice.report(crate::report::Rep::SkillUse { slot: ctx.pos.g.thrower, skill, used: do_roll, use_: crate::report::su::RE_ROLL_DIRECTION, null_skill: false });
            }
            if used {
                ctx.pos.g.using_blast_it = true;
            }
        }
        start(ctx, e, fx)
    }

    /// `set_parameter`: PASS_RESULT (the game's pass state says the same), not consumed.
    pub fn set_param(_e: &mut Entry, _p: &Param) -> Recv {
        Recv::Pass
    }
}

/// `StepIntercept` (bb2025, the 1121 flow: `intercept_1121`).
///
/// Ported: the pass nobody can intercept; the interception question (the turn mode becomes
/// INTERCEPTION, the mode before it goes to the pass state) and its answers (nobody, the first
/// player who can, a named player who can); the interception roll (one D6 against the agility
/// plus [`modifiers`](intercept::modifiers)) when it fails and nothing is offered: the turn
/// mode is restored, INTERCEPTOR_ID none, the failure label; a successful roll: the ball stops,
/// the turn mode is restored, INTERCEPTOR_ID and INTERCEPTION_SUCCESSFUL go to RESOLVE_PASS
/// (the ball to the interceptor) and END_PASSING (the turnover), the next step. The interceptor
/// and the fact that the question was answered live in the pass state (`Scalars::interceptor`,
/// `Scalars::interceptor_chosen`), as in the engine.
///
/// The dump-off (the thrower is the blocked defender, the interceptors the blocker's team), a
/// thrower whose passes are not intercepted (only players with a skill that cancels it may
/// try), and a candidate who intercepts easily (his skill rides on the question; the answer
/// that names it, `act::INTERCEPT_WITH_SKILL`, rolls the flat 2+ when he has the skill unused,
/// and the skill goes into his used set at the end of the step) are ported. A failed roll of an
/// interceptor with an unused skill that re-rolls a single die (Thinking Man's Troll, Halfling
/// Luck) raises the re-roll dialog with that skill; the bare accept uses it when no team
/// re-roll is listed.
///
/// Unported, each at its branch: a failed roll of an interceptor with Consummate Professional
/// (the optional modifier, not on an easy interception), Pro, or two single-die skills (after
/// the die); a thrower who neither PASSes or bombs as the acting
/// player nor dumps off; a pass state without a result; a step that holds anything
/// but its label (a skill, the kept die, a re-roll state: not loaded or turned away); a named
/// player who cannot intercept; any other command.
pub mod intercept {
    use crate::board::{is_home_slot, Slot, NO_SLOT, SLOTS};
    use crate::dice::{Dice, RollKind};
    use crate::enums::{Label, ParamKey, PlayerAction, SkillId, TurnMode, Weather};
    use crate::machine::{Flow, Fx, Param, Recv};
    use crate::moves::find_tacklezones;
    use crate::passing::{can_intercept, disturbing_presences};
    use crate::props::prop;
    use crate::reroll::{self, Offer};
    use crate::rules::{act, Action, Ctx};
    use crate::stack::Entry;
    use crate::state::{pass_result, stat, Position};
    use crate::steps::end_turn::set_turn_mode;
    use crate::steps::{Field, FieldKind, NO_PLAYER};

    pub const GOTO_ON_FAILURE: usize = 0;
    /// The kept interception die (0 = none).
    pub const ROLL: usize = 2;
    /// Bit 0 `reRollUsed`, bit 1 `awaitingRescue`, the re-roll state from [`RR_SHIFT`].
    pub const STATE: usize = 3;
    const USED: i16 = 1 << 0;
    const AWAITING: i16 = 1 << 1;
    pub const RR_SHIFT: u8 = 2;

    /// The interception skill of the answer that names it (`interceptionSkill`, `SkillId` + 1,
    /// 0 = none).
    pub const SKILL: usize = 1;
    pub const FIELDS: &[Field] = &[
        Field::label("gotoLabelOnFailure", GOTO_ON_FAILURE),
        Field::new("skill", SKILL, FieldKind::Skill, 0).plus_one(),
        Field::new("interceptionRoll", ROLL, FieldKind::Int, 0),
        Field::bit("reRollUsed", STATE, 0),
        Field::bit("awaitingRescue", STATE, 1),
        reroll::action_field(STATE, RR_SHIFT),
        reroll::source_field(STATE, RR_SHIFT),
    ];
    pub const UNSET: &[&str] = &["playerIdSingleUseReRoll", "selectedAgilityModifierSkills"];

    /// `find_interceptors`: `s` is a player of the thrower's opponents (on a dump-off the
    /// blocker's team) with a skill that cancels the thrower's "passes are not intercepted" if
    /// he has it, on a square, with tackle zones, who may catch, under the ruler.
    fn can_try(pos: &Position, thrower: Slot, s: Slot) -> bool {
        let from = pos.board.coord(thrower);
        let to = pos.g.pass_coordinate;
        let c = pos.board.coord(s);
        from.is_some()
            && to.is_some()
            && is_home_slot(s) != is_home_slot(thrower)
            && (!pos.players[thrower as usize].has_prop(prop::PASSES_ARE_NOT_INTERCEPTED)
                || pos.players[s as usize].has_prop(prop::CANCELS_PASSES_ARE_NOT_INTERCEPTED))
            && c.is_some()
            && pos.board.state(s).is_some_and(|st| st.has_tacklezones())
            && !pos.players[s as usize].has_prop(prop::PREVENT_CATCH)
            && can_intercept(from, to, c)
    }

    /// The first of them in the order of the team list (the engine's first candidate),
    /// `NO_SLOT` when there is none.
    fn first_interceptor(pos: &Position, thrower: Slot) -> Slot {
        let mut s = 0;
        while s < SLOTS {
            if can_try(pos, thrower, s as Slot) {
                return s as Slot;
            }
            s += 1;
        }
        NO_SLOT
    }

    /// (m37 r10) The skill the interception dialog carries (`foundSkill`): the first candidate's
    /// (team-list order) unused skill with `canInterceptEasily`, `None` without one. The client
    /// names it with the interceptor it picks (`act::INTERCEPT_WITH_SKILL`); read by the legal
    /// list (star oracle: 4 agent misses, Yoink not listed).
    pub fn dialog_skill(pos: &Position, thrower: Slot) -> Option<SkillId> {
        let mut s = 0;
        while s < SLOTS {
            if can_try(pos, thrower, s as Slot) && pos.players[s].has_prop(prop::CAN_INTERCEPT_EASILY) {
                let mut i = 0;
                while i < SkillId::COUNT {
                    let k = SkillId::ALL[i];
                    i += 1;
                    if pos.players[s].has_skill(k)
                        && crate::props::skill_props(k).has(prop::CAN_INTERCEPT_EASILY)
                        && !pos.used[s].has(k)
                    {
                        return Some(k);
                    }
                }
            }
            s += 1;
        }
        None
    }

    /// The sum of the interception modifiers (`interception_modifier_selection_service::
    /// find_modifiers`, no skill selected, no bomb, no card; "Thrower has Stunty" is gone on
    /// this revision): the opposing Disturbing Presences, pouring rain +1, an accurate pass +3,
    /// an inaccurate one +2, one per opposing tackle zone (unless the interceptor ignores them
    /// when catching), Extra Arms -1, Very Long Legs -2.
    pub fn modifiers(pos: &Position, interceptor: Slot) -> i32 {
        let p = &pos.players[interceptor as usize];
        let mut sum = disturbing_presences(pos, interceptor);
        if pos.g.weather == Weather::PouringRain {
            sum += 1;
        }
        sum += match pos.g.pass_result {
            pass_result::ACCURATE => 3,
            pass_result::INACCURATE => 2,
            _ => 0,
        };
        if !p.has_prop(prop::IGNORE_TACKLEZONES_WHEN_CATCHING) {
            sum += find_tacklezones(pos, interceptor) as i32;
        }
        if p.has_skill(SkillId::ExtraArms) {
            sum -= 1;
        }
        if p.has_skill(SkillId::VeryLongLegs) {
            sum -= 2;
        }
        sum
    }

    /// The modifiers of [`modifiers`] as the bits of an interception report
    /// (`report::intercept_mod`), with the Nerves of Steel marker (a 0 the sum leaves out).
    pub fn modifier_bits(pos: &Position, interceptor: Slot) -> u64 {
        use crate::report::intercept_mod as m;
        let p = &pos.players[interceptor as usize];
        let mut bits = (disturbing_presences(pos, interceptor) as u64) << m::DP_SHIFT;
        if pos.g.weather == Weather::PouringRain {
            bits |= m::RAIN;
        }
        bits |= match pos.g.pass_result {
            pass_result::ACCURATE => m::ACCURATE_PASS,
            pass_result::INACCURATE => m::INACCURATE_PASS,
            _ => 0,
        };
        if !p.has_prop(prop::IGNORE_TACKLEZONES_WHEN_CATCHING) {
            let n = find_tacklezones(pos, interceptor) as u64;
            if n <= 8 {
                bits |= n << m::TZ_SHIFT;
            }
        }
        if p.has_skill(SkillId::ExtraArms) {
            bits |= m::EXTRA_ARMS;
        }
        if p.has_skill(SkillId::VeryLongLegs) {
            bits |= m::VERY_LONG_LEGS;
        }
        if p.has_skill(SkillId::NervesOfSteel) {
            bits |= m::NERVES_OF_STEEL;
        }
        bits
    }

    /// `restore_turn_mode`: the turn mode the interception question replaced, if it was asked.
    fn restore_turn_mode(pos: &mut Position) {
        if let Some(m) = pos.g.pass_old_turn_mode {
            set_turn_mode(pos, m);
        }
    }

    /// `execute_step`.
    pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
        let pos = &mut ctx.pos;
        let label = Flow::Goto(Label::from_u8(e.p[GOTO_ON_FAILURE] as u8));
        let thrower = pos.g.thrower;
        if thrower == NO_SLOT {
            return label;
        }
        if matches!(pos.g.thrower_action, Some(PlayerAction::HailMaryBomb) | Some(PlayerAction::HailMaryPass)) {
            return label;
        }
        let first = first_interceptor(pos, thrower);
        if first == NO_SLOT {
            restore_turn_mode(pos);
            fx.publish(ParamKey::InterceptorId, NO_PLAYER as i32);
            return label;
        }
        // 1121 :218-226, the answer to the rescue dialog: the recorded source re-rolls (the
        // die is dropped), else nobody intercepts.
        // A pass that is neither the acting player's PASS or bomb nor a dump-off is not held;
        // the modifiers read the pass state's result.
        let dump_off = pos.g.thrower_action == Some(PlayerAction::DumpOff);
        // (a) StepPass ran before (the same Pass sequence) and held the same thrower and action
        // (its own class-a check), and it stores a result whenever the pass is thrown.
        if !(dump_off || matches!(pos.g.thrower_action, Some(PlayerAction::Pass) | Some(PlayerAction::ThrowBomb)) && thrower == pos.acting.slot)
            || pos.g.pass_result == pass_result::NONE
        {
            debug_assert!(false, "an interception of a pass StepPass did not hold");
            return Flow::Unported;
        }
        // 1121 :218-226, the answer to the rescue dialog: the recorded source re-rolls (the
        // die is dropped), else nobody intercepts.
        let mut rerolled_away = false;
        if e.p[STATE] & AWAITING != 0 {
            e.p[STATE] &= !AWAITING;
            let interceptor = pos.g.interceptor;
            let spent = e.p[STATE] & USED == 0
                && match reroll::source_of(e.p[STATE], RR_SHIFT) {
                    reroll::source::NONE => false,
                    // (a): `use_team` is total since m37.
                    reroll::source::TEAM if interceptor != NO_SLOT => {
                        let spent = reroll::use_team(pos, &mut ctx.dice, interceptor);
                        debug_assert!(spent.is_some(), "use_team undecided");
                        spent.unwrap_or(false)
                    }
                    // (a) `intercept_1121` records "TRR" only, with the interceptor chosen.
                    _ => {
                        debug_assert!(false, "intercept: a re-roll source the step never records");
                        return Flow::Unported;
                    }
                };
            if spent {
                e.p[STATE] |= USED;
                e.p[ROLL] = 0;
            } else {
                rerolled_away = true;
            }
        }
        let pos = &mut ctx.pos;
        if !rerolled_away && !pos.g.interceptor_chosen {
            // A candidate who intercepts easily only puts his skill on the dialog: the roll is a
            // flat 2+ only for the answer that names it (`act::INTERCEPT_WITH_SKILL`).
            // The interception question (`enter_interception_mode`).
            pos.g.pass_old_turn_mode = Some(pos.g.turn_mode);
            set_turn_mode(pos, TurnMode::Interception);
            // `showDialog(DialogInterceptionParameter(thrower[, skill]), true)`.
            if D::RECORDS {
                crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::INTERCEPTION, true);
            }
            return Flow::Continue;
        }
        let interceptor = if rerolled_away { NO_SLOT } else { pos.g.interceptor };
        if interceptor != NO_SLOT {
            match intercept_1121(ctx, e, interceptor) {
                Some(true) => {
                    // A success stops the ball (a pass, not a bomb: see above); the ball goes to
                    // the interceptor in StepResolvePass, the turn over in StepEndPassing.
                    let pos = &mut ctx.pos;
                    if pos.g.thrower_action == Some(PlayerAction::ThrowBomb) {
                        pos.g.bomb_moving = false;
                    } else {
                        pos.g.ball_moving = false;
                    }
                    mark_interception_skill(pos, e);
                    restore_turn_mode(pos);
                    fx.publish(ParamKey::InterceptorId, interceptor as i32);
                    fx.publish(ParamKey::InterceptionSuccessful, 1);
                    return Flow::Next;
                }
                Some(false) => {}
                // Only Consummate Professional's optional modifier (`intercept_1121`).
                None => {
                    debug_assert!(false, "Consummate Professional is refused at entry (entry::class_c)");
                    return Flow::Unported;
                }
            }
            if e.p[STATE] & AWAITING != 0 {
                return Flow::Continue;
            }
        }
        let pos = &mut ctx.pos;
        mark_interception_skill(pos, e);
        restore_turn_mode(pos);
        fx.publish(ParamKey::InterceptorId, NO_PLAYER as i32);
        label
    }

    /// 1121 `intercept` with `offerRescue` for `interceptor`: the kept die (**D6** when none),
    /// AG + [`modifiers`], 2 at least. A failure records the re-rolled action and offers the
    /// re-roll dialog of `ask_for_re_roll_modifier_choice_for` once (`re_roll_allowed` is "no
    /// re-roll used yet"): no skill re-rolls INTERCEPTION; Pro is listed only for the acting
    /// player, which an interceptor never is; the team re-roll (or the mascot) only for a
    /// player of the playing team (a dump-off's interceptor). Asked: AWAITING with the source
    /// "TRR". `Some(success)`; `None`: unported (Consummate Professional's optional modifier,
    /// an unused single-die skill or Pro on the dialog, an offer not decided here).
    fn intercept_1121<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, interceptor: Slot) -> Option<bool> {
        let pos = &ctx.pos;
        let p = &pos.players[interceptor as usize];
        // `easy_intercept`: the answer named a skill he has and has not used: a flat 2+, no
        // modifiers and no modifier options.
        let easy = easy_skill(pos, e, interceptor).is_some();
        let minimum = if easy { 2 } else { (p.stats[stat::AG] as i32 + modifiers(pos, interceptor)).max(2) };
        let do_roll = e.p[ROLL] == 0;
        if do_roll {
            e.p[ROLL] = ctx.dice.d6(RollKind::Interception) as i16;
        }
        // `ReportInterceptionRoll` (`intercept_1121`: only for a die rolled here; an easy
        // interception lists no modifiers).
        if D::RECORDS && do_roll {
            use crate::report::intercept_mod as m;
            // `ReportSkillUse(interceptor, skill, true, EASY_INTERCEPT)` before the roll, on an
            // easy interception's first die.
            if e.p[STATE] & USED == 0 {
                if let Some(s) = easy_skill(&ctx.pos, e, interceptor) {
                    ctx.dice.report(crate::report::Rep::SkillUse { slot: interceptor, skill: s, used: true, use_: crate::report::su::EASY_INTERCEPT, null_skill: false });
                }
            }
            let mut mods = if easy { m::EASY } else { modifier_bits(&ctx.pos, interceptor) };
            if ctx.pos.g.thrower_action == Some(PlayerAction::ThrowBomb) {
                mods |= m::BOMB;
            }
            ctx.dice.report(crate::report::Rep::Roll {
                id: crate::report::RollId::Interception,
                slot: interceptor,
                ok: reroll::skill_roll_successful(e.p[ROLL] as i32, minimum),
                roll: e.p[ROLL] as i8,
                minimum: minimum as i8,
                re_rolled: e.p[STATE] & USED != 0,
                mods,
            });
        }
        if reroll::skill_roll_successful(e.p[ROLL] as i32, minimum) {
            return Some(true);
        }
        let pos = &ctx.pos;
        reroll::set_action(&mut e.p[STATE], RR_SHIFT, reroll::action::INTERCEPTION);
        if !easy && pos.players[interceptor as usize].has_skill(SkillId::ConsummateProfessional) {
            return None;
        }
        if e.p[STATE] & USED != 0 {
            return Some(false);
        }
        // (a) Pro is never available in the INTERCEPTION turn mode (`pro_available`: REGULAR,
        // BLITZ and the bomb turns only), and the interceptor is never the acting player.
        debug_assert_eq!(reroll::pro_available(pos, interceptor), Some(false), "Pro on the interception dialog");
        // No skill re-rolls INTERCEPTION; the dialog names his unused single-die skill
        // (`unused_single_die_skill` is total since m37).
        let skill = reroll::unused_single_die_skill(pos, interceptor).unwrap_or(None);
        match reroll::team_offer_any(pos, interceptor) {
            // (a): Unknown is never produced since m37 (every offer is decided).
            o @ (Offer::None | Offer::Unknown) if skill.is_none() => {
                debug_assert!(o != Offer::Unknown, "an undecided offer");
                Some(false)
            }
            _ => {
                e.p[STATE] |= AWAITING;
                reroll::set_source(&mut e.p[STATE], RR_SHIFT, reroll::source::TEAM);
                // `DialogReRollModifierChoiceParameter` for the interceptor.
                if D::RECORDS {
                    crate::report::show_modifier_choice_dialog(&mut ctx.dice, &ctx.pos, interceptor);
                }
                Some(false)
            }
        }
    }

    /// The skill of the answer that named one (`interception_skill`) when the interceptor has it
    /// and has not used it (`easy_intercept`).
    fn easy_skill(pos: &Position, e: &Entry, interceptor: Slot) -> Option<SkillId> {
        let w = e.p[SKILL];
        if w <= 0 || w as usize > SkillId::COUNT {
            return None;
        }
        let s = SkillId::from_u8((w - 1) as u8);
        let p = &pos.players[interceptor as usize];
        (p.has_skill(s) && !pos.used[interceptor as usize].has(s)).then_some(s)
    }

    /// The tail of `execute_step`: the named interception skill goes into the interceptor's
    /// own used set (`game.mark_skill_used`), whatever the roll.
    fn mark_interception_skill(pos: &mut Position, e: &Entry) {
        let w = e.p[SKILL];
        let interceptor = pos.g.interceptor;
        if w > 0 && w as usize <= SkillId::COUNT && interceptor != NO_SLOT {
            pos.used[interceptor as usize].insert(SkillId::from_u8((w - 1) as u8));
        }
    }

    /// `handle_command`: the answer to the interception question, then `execute_step`. Nobody
    /// (the empty player choice or a refused attempt), the first player who can (an accepted
    /// attempt), or the named player. Unported: a named player who cannot intercept, an answer
    /// to a question that was not asked here, any other command.
    pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
        let pos = &mut ctx.pos;
        let thrower = pos.g.thrower;
        // The answer to the rescue dialog (1121 CLIENT_USE_RE_ROLL): a bare accept is the
        // offered team re-roll (a named source rides on `named_re_roll`), a decline no source.
        if e.p[STATE] & AWAITING != 0 && reroll::action_of(e.p[STATE], RR_SHIFT) == reroll::action::INTERCEPTION {
            let src = match a.kind {
                act::DECLINE_RE_ROLL => reroll::source::NONE,
                // A named source: `use_reroll` spends it first (`reroll::named`).
                act::USE_RE_ROLL if pos.g.interceptor != NO_SLOT && pos.g.named_re_roll != reroll::named::NONE => reroll::source::TEAM,
                // The bare accept: the offered team re-roll (the dialog lists a team re-roll
                // or the mascot), else the offered re-roll skill (`offered_re_roll_skill`),
                // spent as the command naming it would be.
                act::USE_RE_ROLL if pos.g.interceptor != NO_SLOT => match reroll::team_offer_any(pos, pos.g.interceptor) {
                    Offer::Asked => reroll::source::TEAM,
                    // (a): Unknown is never produced since m37 (every offer is decided).
                    Offer::None | Offer::Unknown => match reroll::unused_single_die_skill(pos, pos.g.interceptor) {
                        Ok(Some(s)) => {
                            pos.g.named_re_roll = reroll::named::skill(s);
                            reroll::source::TEAM
                        }
                        _ => return Flow::Unported,
                    },
                },
                _ => return Flow::Unported,
            };
            reroll::set_source(&mut e.p[STATE], RR_SHIFT, src);
            let flow = start(ctx, e, fx);
            // A source set for the bare accept that no use took goes with the command.
            ctx.pos.g.named_re_roll = reroll::named::NONE;
            return flow;
        }
        if thrower == NO_SLOT || pos.g.interceptor_chosen || pos.g.turn_mode != TurnMode::Interception || e.p[1..] != [0; 5] {
            return Flow::Unported;
        }
        let chosen = match a.kind {
            act::SELECT_NONE => NO_SLOT,
            act::INTERCEPT if a.a == 0 => NO_SLOT,
            act::INTERCEPT => first_interceptor(pos, thrower),
            act::SELECT_PLAYER if a.a >= 0 && (a.a as usize) < SLOTS && can_try(pos, thrower, a.a as Slot) => a.a as Slot,
            // The answer naming the interceptor and his skill (`interceptionSkill`).
            act::INTERCEPT_WITH_SKILL
                if a.a >= 0
                    && (a.a as usize) < SLOTS
                    && can_try(pos, thrower, a.a as Slot)
                    && a.b >= 0
                    && (a.b as usize) < SkillId::COUNT =>
            {
                e.p[SKILL] = a.b + 1;
                a.a as Slot
            }
            _ => return Flow::Unported,
        };
        pos.g.interceptor = chosen;
        pos.g.interceptor_chosen = true;
        start(ctx, e, fx)
    }

    /// `set_parameter`; nothing is consumed. The step's own interceptor is not held: on this
    /// edition the step reads the pass state's (`Scalars::interceptor`).
    pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
        if p.key == ParamKey::GotoLabelOnFailure {
            e.p[GOTO_ON_FAILURE] = p.v as i16;
        }
        Recv::Pass
    }
}

/// `StepResolvePass` (bb2025): where the ball comes down and how it is caught.
///
/// The engine step has no JSON field; what it receives (PASS_ACCURATE, CATCHER_ID) is kept in
/// `Entry::phase`: bit 7 the accurate pass, the bits below the catcher as slot + 1.
///
/// An inaccurate pass that left the pitch: the throw-in (THROW_IN from the pass coordinate,
/// the ball moving). Nothing is unported.
pub mod resolve_pass {
    use crate::board::{Slot, NO_SLOT, SLOTS};
    use crate::dice::Dice;
    use crate::enums::{ParamKey, PlayerAction};
    use crate::geom::Coord;
    use crate::machine::{Flow, Fx, Param, Recv};
    use crate::rules::Ctx;
    use crate::stack::Entry;
    use crate::steps::catch_scatter_throw_in::mode;
    use crate::steps::{Field, NO_PLAYER};

    pub const PH_ACCURATE: u8 = 1 << 7;
    pub const PH_CATCHER: u8 = 0x7f;
    /// INTERCEPTOR_ID (slot + 1, 0 = none) and INTERCEPTION_SUCCESSFUL (1), received from
    /// StepIntercept in the same run of steps (no decision lies between: never loaded).
    pub const INTERCEPTOR: usize = 0;
    pub const INTERCEPTED: usize = 1;

    pub const FIELDS: &[Field] = &[];
    pub const UNSET: &[&str] = &[];

    pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
        let pos = &mut ctx.pos;
        if matches!(pos.g.thrower_action, Some(PlayerAction::ThrowBomb) | Some(PlayerAction::HailMaryBomb)) {
            resolve_bomb(pos, e, fx);
            fx.publish(ParamKey::PassAccurate, 0);
            return Flow::Next;
        }
        // `interception_successful`: the ball goes to the interceptor's square; a successful
        // interception is a catch (no catch mode).
        if e.p[INTERCEPTED] != 0 {
            let interceptor = e.p[INTERCEPTOR];
            if interceptor != 0 {
                let c = pos.board.coord((interceptor - 1) as Slot);
                if c.is_some() {
                    pos.g.ball = c;
                }
            }
            fx.publish(ParamKey::PassAccurate, 0);
            return Flow::Next;
        }
        let target = pos.g.pass_coordinate;
        // `state.getResult() == ACCURATE`: the game's pass result; the published PASS_ACCURATE
        // stands in where none was set. (The engine step's own copy is not in its JSON, so a
        // step loaded below a waiting Intercept step has only the game's.)
        let accurate = match pos.g.pass_result {
            crate::state::pass_result::NONE => e.phase & PH_ACCURATE != 0,
            r => r == crate::state::pass_result::ACCURATE,
        };
        if accurate {
            let held = e.phase & PH_CATCHER;
            let catcher = if held != 0 {
                (held - 1) as Slot
            } else if target.is_some() {
                pos.board.player_at(target)
            } else {
                NO_SLOT
            };
            if catcher == NO_SLOT {
                if target.is_some() {
                    pos.g.ball = target;
                }
                fx.publish(ParamKey::CatchScatterThrowInMode, (mode::CATCH_ACCURATE_PASS_EMPTY_SQUARE - 1) as i32);
            } else if !pos.board.state(catcher).is_some_and(|s| s.can_be_blocked()) {
                if target.is_some() {
                    pos.g.ball = target;
                }
                fx.publish(ParamKey::CatchScatterThrowInMode, (mode::CATCH_MISSED_PASS - 1) as i32);
            } else {
                fx.publish(ParamKey::PassAccurate, 1);
                fx.publish(ParamKey::CatchScatterThrowInMode, (mode::CATCH_ACCURATE_PASS - 1) as i32);
                return Flow::Next;
            }
        } else {
            if pos.g.out_of_bounds {
                // The throw-in from the pass coordinate (the ball stays where the scatter left
                // it).
                pos.g.ball_moving = true;
                fx.publish(ParamKey::CatchScatterThrowInMode, (mode::THROW_IN - 1) as i32);
                if target.is_some() {
                    fx.publish(ParamKey::ThrowInCoordinate, target.pack() as i32);
                }
                fx.publish(ParamKey::PassAccurate, 0);
                return Flow::Next;
            }
            if target.is_some() {
                pos.g.ball = target;
                pos.g.ball_moving = true;
            }
            fx.publish(ParamKey::CatchScatterThrowInMode, (mode::CATCH_MISSED_PASS - 1) as i32);
        }
        // Every way out but the accurate pass to a catcher with tackle zones takes it back.
        fx.publish(ParamKey::PassAccurate, 0);
        Flow::Next
    }

    /// The bomb branches of `execute_step` (the bomb lands where the ball would; an accurate
    /// bomb is never PASS_ACCURATE, which the caller takes back on every way out): the
    /// interceptor's square; an accurate bomb to a catcher with tackle zones (CATCH_ACCURATE_BOMB),
    /// to one without or an inaccurate bomb (CATCH_MISSED_BOMB on this revision), to an empty
    /// square (CATCH_ACCURATE_BOMB_EMPTY_SQUARE); an inaccurate bomb off the pitch is gone
    /// (BOMB_OUT_OF_BOUNDS).
    fn resolve_bomb(pos: &mut crate::state::Position, e: &Entry, fx: &mut Fx) {
        if e.p[INTERCEPTED] != 0 {
            let interceptor = e.p[INTERCEPTOR];
            if interceptor != 0 {
                let c = pos.board.coord((interceptor - 1) as Slot);
                if c.is_some() {
                    pos.g.bomb = c;
                }
            }
            return;
        }
        let target = pos.g.pass_coordinate;
        let accurate = match pos.g.pass_result {
            crate::state::pass_result::NONE => e.phase & PH_ACCURATE != 0,
            r => r == crate::state::pass_result::ACCURATE,
        };
        if accurate {
            let held = e.phase & PH_CATCHER;
            let catcher = if held != 0 {
                (held - 1) as Slot
            } else if target.is_some() {
                pos.board.player_at(target)
            } else {
                NO_SLOT
            };
            if catcher == NO_SLOT {
                if target.is_some() {
                    pos.g.bomb = target;
                }
                fx.publish(ParamKey::CatchScatterThrowInMode, (mode::CATCH_ACCURATE_BOMB_EMPTY_SQUARE - 1) as i32);
            } else if !pos.board.state(catcher).is_some_and(|s| s.can_be_blocked()) {
                if target.is_some() {
                    pos.g.bomb = target;
                }
                fx.publish(ParamKey::CatchScatterThrowInMode, (mode::CATCH_MISSED_BOMB - 1) as i32);
            } else {
                fx.publish(ParamKey::CatchScatterThrowInMode, (mode::CATCH_ACCURATE_BOMB - 1) as i32);
            }
            return;
        }
        if pos.g.out_of_bounds {
            pos.g.bomb = Coord::NONE;
            fx.publish(ParamKey::BombOutOfBounds, 1);
            return;
        }
        if target.is_some() {
            pos.g.bomb = target;
            pos.g.bomb_moving = true;
        }
        fx.publish(ParamKey::CatchScatterThrowInMode, (mode::CATCH_MISSED_BOMB - 1) as i32);
    }

    /// `set_parameter`; nothing is consumed.
    pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
        match p.key {
            ParamKey::PassAccurate => e.phase = e.phase & !PH_ACCURATE | if p.v != 0 { PH_ACCURATE } else { 0 },
            ParamKey::CatcherId => {
                let w = if p.v == NO_PLAYER as i32 {
                    0
                } else if p.v >= 0 && p.v < SLOTS as i32 {
                    p.v as u8 + 1
                } else {
                    // (a) CATCHER_ID is published by the fast core only: a slot or none.
                    debug_assert!(false, "CATCHER_ID that is no slot");
                    return Recv::Unknown;
                };
                e.phase = e.phase & !PH_CATCHER | w;
            }
            ParamKey::InterceptorId => {
                e.p[INTERCEPTOR] = if p.v == NO_PLAYER as i32 {
                    0
                } else if p.v >= 0 && p.v < SLOTS as i32 {
                    p.v as i16 + 1
                } else {
                    // (a) INTERCEPTOR_ID is published by the fast core only: a slot or none.
                    debug_assert!(false, "INTERCEPTOR_ID that is no slot");
                    return Recv::Unknown;
                };
            }
            ParamKey::InterceptionSuccessful => e.p[INTERCEPTED] = (p.v != 0) as i16,
            _ => {}
        }
        Recv::Pass
    }
}

/// `StepHandOver` (bb2025).
pub mod hand_over {
    use super::{put_slot, slot_of};
    use crate::board::NO_SLOT;
    use crate::dice::Dice;
    use crate::enums::ParamKey;
    use crate::geom::Coord;
    use crate::machine::{Flow, Fx, Param, Recv};
    use crate::props::prop;
    use crate::rules::Ctx;
    use crate::stack::Entry;
    use crate::steps::catch_scatter_throw_in::mode;
    use crate::steps::{Field, FieldKind};

    /// `catcher_id`: slot + 1, 0 = none.
    pub const CATCHER: usize = 0;

    /// The step never re-rolls: a step that holds a re-roll state is not loaded.
    pub const FIELDS: &[Field] = &[
        Field::new("catcherId", CATCHER, FieldKind::Player, 0).plus_one(),
        Field::new("reRolledAction", 1, FieldKind::Names(&[]), 0),
        Field::new("reRollSource", 2, FieldKind::Names(&[]), 0),
    ];
    pub const UNSET: &[&str] = &["playerIdSingleUseReRoll"];

    /// The ball moves; the pass coordinate goes. A catcher next to the thrower gets the ball
    /// on his square and catches it as a hand-off. The action ends unless the acting player
    /// may move after a hand-off.
    pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
        let pos = &mut ctx.pos;
        pos.g.ball_moving = true;
        pos.g.pass_coordinate = Coord::NONE;
        let thrower = pos.g.thrower;
        let catcher = slot_of(e.p[CATCHER]);
        if thrower != NO_SLOT && catcher != NO_SLOT {
            let (from, to) = (pos.board.coord(thrower), pos.board.coord(catcher));
            if from.is_some() && to.is_some() && from.is_adjacent(to) {
                pos.g.ball = to;
                if D::RECORDS {
                    ctx.dice.report(crate::report::Rep::HandOver { catcher });
                }
                fx.publish(ParamKey::CatchScatterThrowInMode, (mode::CATCH_HAND_OFF - 1) as i32);
            }
        }
        let acting = pos.acting.slot;
        if acting == NO_SLOT || !pos.players[acting as usize].has_prop(prop::CAN_MOVE_AFTER_HAND_OFF) {
            fx.publish(ParamKey::EndPlayerAction, 1);
        }
        Flow::Next
    }

    /// `set_parameter`; nothing is consumed.
    pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
        if p.key == ParamKey::CatcherId && !put_slot(e, CATCHER, p.v) {
            // (a) CATCHER_ID is published by the fast core only: a slot or none.
            debug_assert!(false, "CATCHER_ID that is no slot");
            return Recv::Unknown;
        }
        Recv::Pass
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::{Dice, RollKind, SeededDice};
    use crate::enums::{Label, ParamKey, PlayerAction, SkillId, StepId, TurnMode};
    use crate::geom::{Coord, Path};
    use crate::machine::{Flow, Fx, Param, Recv};
    use crate::props::prop;
    use crate::pstate::{PState, BIT_ACTIVE, MOVING, PRONE, STANDING};
    use crate::reroll::{self, action, source};
    use crate::rules::{act, Action, Ctx};
    use crate::board::TEAM_SLOTS;
    use crate::state::{ap, stat, Acting, Position, SkillSet};
    use crate::steps::catch_scatter_throw_in::mode;

    const THROWER: Slot = 1;
    const MATE: Slot = 2;
    const OPP: Slot = 40;

    /// The dice a test names, in order.
    #[derive(Clone)]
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

    fn position(a: PlayerAction) -> Position {
        let mut pos = Position::blank();
        pos.board.set_coord(THROWER, Coord::new(10, 7));
        pos.board.set_state(THROWER, PState(MOVING | BIT_ACTIVE));
        pos.board.set_coord(MATE, Coord::new(11, 7));
        pos.board.set_state(MATE, PState(STANDING | BIT_ACTIVE));
        pos.players[THROWER as usize].stats[stat::PA] = 3;
        pos.acting.slot = THROWER;
        pos.acting.action = Some(a);
        pos.g.thrower = THROWER;
        pos.g.thrower_action = Some(a);
        pos.g.pass_coordinate = Coord::new(11, 7);
        pos.g.ball = Coord::new(10, 7);
        pos.g.ball_in_play = true;
        pos
    }

    fn game(a: PlayerAction) -> Ctx<SeededDice> {
        Ctx { pos: position(a), dice: SeededDice::new(1), path: Path::EMPTY }
    }

    fn fixed(a: PlayerAction, dice: &'static [i32]) -> Ctx<Fixed> {
        Ctx { pos: position(a), dice: Fixed(dice, 0), path: Path::EMPTY }
    }

    fn published(fx: &Fx) -> Vec<(ParamKey, i32)> {
        let mut out = Vec::new();
        while let Some(p) = fx.published(out.len()) {
            out.push((p.key, p.v));
        }
        out
    }

    fn skills(of: &[SkillId]) -> SkillSet {
        let mut set = SkillSet::EMPTY;
        for s in of {
            set.insert(*s);
        }
        set
    }

    /// step_bombardier.rs `throw_bomb_action_sets_bomb_home_turn_mode`,
    /// `bomb_turn_mode_is_not_changed`, and every other action: the next step. The hook marks
    /// Bombardier used on the acting player; a blitz turn becomes the blitz kind, an away
    /// thrower's the away kind.
    #[test]
    fn the_bombardier_step_makes_a_new_bomb_a_bomb_turn() {
        let mut e = Entry::new(StepId::Bombardier);
        let mut fx = Box::new(Fx::new());
        let mut c = game(PlayerAction::Pass);
        assert_eq!(bombardier::start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!(c.pos.g.turn_mode, TurnMode::Regular);
        let mut c = game(PlayerAction::ThrowBomb);
        assert_eq!(bombardier::start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!((c.pos.g.turn_mode, c.pos.g.last_turn_mode), (TurnMode::BombHome, Some(TurnMode::Regular)));
        assert!(c.pos.acting.used_skills.has(SkillId::Bombardier));
        let mut c = game(PlayerAction::ThrowBomb);
        c.pos.g.turn_mode = TurnMode::Blitz;
        bombardier::start(&mut c, &mut e, &mut fx);
        assert_eq!(c.pos.g.turn_mode, TurnMode::BombHomeBlitz);
        let mut c = game(PlayerAction::ThrowBomb);
        c.pos.acting.slot = OPP;
        bombardier::start(&mut c, &mut e, &mut fx);
        assert_eq!(c.pos.g.turn_mode, TurnMode::BombAway);
        let mut c = game(PlayerAction::ThrowBomb);
        c.pos.g.turn_mode = TurnMode::BombHome;
        assert_eq!(bombardier::start(&mut c, &mut e, &mut fx), Flow::Next);
        assert!(!c.pos.acting.used_skills.has(SkillId::Bombardier));
        assert_eq!(bombardier::set_param(&mut e, &Param { key: ParamKey::CatcherId, v: 2 }), Recv::Pass);
        assert_eq!(e, Entry::new(StepId::Bombardier));
    }

    /// step_animosity.rs `already_suffering_animosity_goes_to_failure_label_bb2020_2025`, the
    /// bomb turn, and the thrower whose keywords would be read.
    #[test]
    fn animosity_follows_the_flag_and_leaves_the_roll() {
        let mut e = Entry::new(StepId::Animosity);
        assert_eq!(animosity::set_param(&mut e, &Param { key: ParamKey::GotoLabelOnFailure, v: Label::END_PASSING as i32 }), Recv::Pass);
        assert_eq!(animosity::set_param(&mut e, &Param { key: ParamKey::CatcherId, v: MATE as i32 }), Recv::Pass);
        assert_eq!(e.p, [Label::END_PASSING as i16, MATE as i16 + 1, 0, 0, 0, 0]);
        let mut fx = Box::new(Fx::new());
        let mut c = game(PlayerAction::Pass);
        assert_eq!(animosity::start(&mut c, &mut e, &mut fx), Flow::Next);
        c.pos.acting.set_flag(ap::SUFFERING_ANIMOSITY, true);
        assert_eq!(animosity::start(&mut c, &mut e, &mut fx), Flow::Goto(Label::END_PASSING));
        c.pos.g.turn_mode = TurnMode::BombHome;
        assert_eq!(animosity::start(&mut c, &mut e, &mut fx), Flow::Next);

        // Without a catcher no roll is made.
        let mut c = game(PlayerAction::Pass);
        c.pos.players[THROWER as usize].animosity_all = true;
        assert_eq!(animosity::start(&mut c, &mut Entry::new(StepId::Animosity), &mut fx), Flow::Next);
        assert_eq!(c.dice.calls, 0);
    }

    /// skill_mechanic.rs (bb2025) `animosity_exists_*`: "all", a keyword of the catcher, no
    /// keyword of his; keywords that are not held on both sides are not decided.
    #[test]
    fn animosity_exists_for_all_or_a_keyword_of_the_catcher() {
        use crate::state::keyword::UNHELD;
        let mut pos = position(PlayerAction::Pass);
        let catcher = MATE as i16 + 1;
        assert_eq!(animosity::animosity_exists(&pos, catcher), Some(false));
        pos.players[MATE as usize].keywords = 1 << 15 | 1 << 18;
        pos.players[THROWER as usize].animosity = 1 << 20;
        assert_eq!(animosity::animosity_exists(&pos, catcher), Some(false));
        pos.players[THROWER as usize].animosity = 1 << 15;
        assert_eq!(animosity::animosity_exists(&pos, catcher), Some(true));
        assert_eq!(animosity::animosity_exists(&pos, 0), Some(false));
        pos.players[THROWER as usize].animosity = UNHELD;
        assert_eq!(animosity::animosity_exists(&pos, catcher), Some(false));
        pos.players[MATE as usize].keywords |= UNHELD;
        assert_eq!(animosity::animosity_exists(&pos, catcher), None);
        pos.players[THROWER as usize].animosity_all = true;
        assert_eq!(animosity::animosity_exists(&pos, catcher), Some(true));
        pos.g.thrower = crate::board::NO_SLOT;
        assert_eq!(animosity::animosity_exists(&pos, catcher), Some(false));
    }

    fn animosity_entry() -> Entry {
        Entry::new(StepId::Animosity).with(animosity::GOTO_ON_FAILURE, Label::END_PASSING as i16).with(animosity::CATCHER, MATE as i16 + 1)
    }

    /// animosity_behaviour.rs `execute`: a 2 or more goes on and the skill is marked used; a 1
    /// without a re-roll is the failure label with the flag.
    #[test]
    fn the_animosity_roll_passes_on_two_and_fails_on_one() {
        let mut fx = Box::new(Fx::new());
        let mut c = fixed(PlayerAction::Pass, &[2]);
        c.pos.players[THROWER as usize].animosity_all = true;
        c.pos.acting.set_flag(ap::SUFFERING_ANIMOSITY, true);
        let mut e = animosity_entry();
        assert_eq!(animosity::start(&mut c, &mut e, &mut fx), Flow::Next);
        assert!(!c.pos.acting.flag(ap::SUFFERING_ANIMOSITY));
        assert!(c.pos.acting.used_skills.has(SkillId::Animosity));
        assert_eq!(e, animosity_entry());

        let mut c = fixed(PlayerAction::Pass, &[1]);
        c.pos.players[THROWER as usize].animosity_all = true;
        let mut e = animosity_entry();
        assert_eq!(animosity::start(&mut c, &mut e, &mut fx), Flow::Goto(Label::END_PASSING));
        assert!(c.pos.acting.flag(ap::SUFFERING_ANIMOSITY));
        assert_eq!(c.dice.1, 1);
    }

    /// The offer after a failed first roll, and its three answers: declined, used and passed,
    /// used and failed again.
    #[test]
    fn the_failed_animosity_roll_offers_the_team_re_roll() {
        let offered = |dice: &'static [i32]| {
            let mut c = fixed(PlayerAction::Pass, dice);
            c.pos.g.home_playing = true;
            c.pos.g.turn_mode = TurnMode::Regular;
            c.pos.turn[0].rerolls = 1;
            c.pos.players[THROWER as usize].animosity_all = true;
            let mut e = animosity_entry();
            assert_eq!(animosity::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
            assert_eq!(reroll::action_of(e.p[animosity::RR], 0), action::ANIMOSITY);
            assert_eq!(reroll::source_of(e.p[animosity::RR], 0), source::TEAM);
            assert!(!c.pos.acting.flag(ap::SUFFERING_ANIMOSITY));
            (c, e)
        };
        let answer = |kind: u8| Action::new(kind, 0, 0);
        let mut fx = Box::new(Fx::new());
        let (mut c, mut e) = offered(&[1]);
        assert_eq!(animosity::command(&mut c, &mut e, &answer(act::DECLINE_RE_ROLL), &mut fx), Flow::Goto(Label::END_PASSING));
        assert!(c.pos.acting.flag(ap::SUFFERING_ANIMOSITY));
        assert_eq!((c.dice.1, c.pos.turn[0].rerolls), (1, 1));

        let (mut c, mut e) = offered(&[1, 3]);
        assert_eq!(animosity::command(&mut c, &mut e, &answer(act::USE_RE_ROLL), &mut fx), Flow::Next);
        assert!(!c.pos.acting.flag(ap::SUFFERING_ANIMOSITY));
        assert_eq!((c.dice.1, c.pos.turn[0].rerolls), (2, 0));

        let (mut c, mut e) = offered(&[1, 1]);
        assert_eq!(animosity::command(&mut c, &mut e, &answer(act::USE_RE_ROLL), &mut fx), Flow::Goto(Label::END_PASSING));
        assert!(c.pos.acting.flag(ap::SUFFERING_ANIMOSITY));
        assert_eq!(c.dice.1, 2);
        // Another command, or a step that made no offer, is not held.
        assert_eq!(animosity::command(&mut c, &mut e, &answer(act::END_TURN), &mut fx), Flow::Unported);
        assert_eq!(animosity::command(&mut c, &mut animosity_entry(), &answer(act::USE_RE_ROLL), &mut fx), Flow::Unported);
    }

    /// animosity_behaviour.rs :123-131 (m37 round 4): the offer after a failed first roll is
    /// `ask_for_reroll_if_available_for` for the thrower, as StepTrapDoor asks it
    /// (`reroll::other_offer`): the Team Mascot with no team re-roll left, his unused Halfling
    /// Luck, Pro of the acting thrower each raise it, recorded "TRR"; an accept that names the
    /// source spends it (`reroll::use_team`) and the roll is made again. No source: no offer.
    #[test]
    fn the_failed_animosity_roll_offers_the_mascot_a_single_die_skill_and_pro() {
        use crate::reroll::named;
        use crate::state::ind;
        let rig = |dice: &'static [i32], set: &dyn Fn(&mut Ctx<Fixed>)| {
            let mut c = fixed(PlayerAction::Pass, dice);
            c.pos.g.home_playing = true;
            c.pos.g.turn_mode = TurnMode::Regular;
            c.pos.turn[0].rerolls = 0;
            c.pos.players[THROWER as usize].animosity_all = true;
            set(&mut c);
            let mut e = animosity_entry();
            let flow = animosity::start(&mut c, &mut e, &mut Fx::new());
            (c, e, flow)
        };
        let accept = Action::new(act::USE_RE_ROLL, 0, 0);
        // Nothing to offer: the flag, the failure label.
        let (c, _, flow) = rig(&[1], &|_| {});
        assert_eq!((flow, c.pos.acting.flag(ap::SUFFERING_ANIMOSITY)), (Flow::Goto(Label::END_PASSING), true));
        // The mascot: 4 or more, then the roll again (3 passes).
        let (mut c, mut e, flow) = rig(&[1, 4, 3], &|c| c.pos.turn[0].inducements = ind::MASCOT);
        assert_eq!((flow, reroll::source_of(e.p[animosity::RR], 0)), (Flow::Continue, source::TEAM));
        c.pos.g.named_re_roll = named::TEAM_MASCOT;
        assert_eq!(animosity::command(&mut c, &mut e, &accept, &mut Fx::new()), Flow::Next);
        assert_eq!((c.dice.1, c.pos.turn[0].inducements & ind::MASCOT), (3, 0));
        assert!(!c.pos.acting.flag(ap::SUFFERING_ANIMOSITY));
        // Halfling Luck: spent, the roll again.
        let (mut c, mut e, flow) = rig(&[1, 3], &|c| c.pos.players[THROWER as usize].set_skills(skills(&[SkillId::HalflingLuck])));
        assert_eq!(flow, Flow::Continue);
        c.pos.g.named_re_roll = named::skill(SkillId::HalflingLuck);
        assert_eq!(animosity::command(&mut c, &mut e, &accept, &mut Fx::new()), Flow::Next);
        assert!(c.pos.used[THROWER as usize].has(SkillId::HalflingLuck));
        assert_eq!(c.dice.1, 2);
        // Pro of the acting thrower: raised; declined, the flag.
        let (mut c, mut e, flow) = rig(&[1], &|c| c.pos.players[THROWER as usize].set_skills(skills(&[SkillId::Pro])));
        assert_eq!(flow, Flow::Continue);
        assert_eq!(animosity::command(&mut c, &mut e, &Action::new(act::DECLINE_RE_ROLL, 0, 0), &mut Fx::new()), Flow::Goto(Label::END_PASSING));
        assert!(c.pos.acting.flag(ap::SUFFERING_ANIMOSITY));
    }

    /// step_pass_block.rs `no_thrower_returns_next`, `bomb_turn_mode_skips_pass_block`, the
    /// hand-over, and a pass with and without a player who is on the ball.
    #[test]
    fn the_pass_block_step_passes_when_nobody_is_on_the_ball() {
        let mut e = Entry::new(StepId::PassBlock);
        let mut fx = Box::new(Fx::new());
        let mut c = game(PlayerAction::Pass);
        c.pos.board.set_coord(OPP, Coord::new(15, 7));
        c.pos.board.set_state(OPP, PState(STANDING));
        assert_eq!(pass_block::start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!(fx.ops_len(), 0);
        c.pos.players[OPP as usize].set_skills(skills(&[SkillId::OnTheBall]));
        assert!(c.pos.players[OPP as usize].has_prop(prop::CAN_MOVE_WHEN_OPPONENT_PASSES));
        // Prone, he has no tackle zones.
        c.pos.board.set_state(OPP, PState(PRONE));
        assert_eq!(pass_block::start(&mut c, &mut e, &mut fx), Flow::Next);
        c.pos.board.set_state(OPP, PState(STANDING));
        c.pos.g.thrower_action = Some(PlayerAction::HandOver);
        assert_eq!(pass_block::start(&mut c, &mut e, &mut fx), Flow::Next);
        c.pos.g.thrower_action = Some(PlayerAction::Pass);
        c.pos.g.turn_mode = TurnMode::BombHome;
        assert_eq!(pass_block::start(&mut c, &mut e, &mut fx), Flow::Next);
        c.pos.g.turn_mode = TurnMode::Regular;
        c.pos.g.thrower = NO_SLOT;
        assert_eq!(pass_block::start(&mut c, &mut e, &mut fx), Flow::Next);
        // A player of the thrower's own team does not count.
        let mut c = game(PlayerAction::Pass);
        c.pos.players[MATE as usize].set_skills(skills(&[SkillId::OnTheBall]));
        assert_eq!(pass_block::start(&mut c, &mut e, &mut fx), Flow::Next);

        assert_eq!(pass_block::set_param(&mut e, &Param { key: ParamKey::EndTurn, v: 1 }), Recv::Pass);
        assert_eq!(pass_block::set_param(&mut e, &Param { key: ParamKey::EndPlayerAction, v: 1 }), Recv::Pass);
        assert_eq!(pass_block::set_param(&mut e, &Param { key: ParamKey::GotoLabelOnEnd, v: Label::END_PASSING as i32 }), Recv::Pass);
        assert_eq!(e.p, [Label::END_PASSING as i16, 3, 0, 0, 0, 0]);
        crate::entry::assert_impossible(Recv::Unknown, || pass_block::set_param(&mut e, &Param { key: ParamKey::PassBlockResume, v: 1 }));
        // `fresh_instance_does_not_consume_end_turn`; the instance whose window runs does.
        e.p[pass_block::OLD_TURN_MODE] = TurnMode::Regular as i16 + 1;
        assert_eq!(pass_block::set_param(&mut e, &Param { key: ParamKey::EndTurn, v: 1 }), Recv::Consumed);
        assert_eq!(pass_block::set_param(&mut e, &Param { key: ParamKey::EndPlayerAction, v: 0 }), Recv::Consumed);
    }

    /// The thrower (home) passing, an away player On the Ball on (15, 7), another away player
    /// on (16, 7) without the skill, the thrower's old state PRONE, current move 2.
    fn on_the_ball() -> Ctx<SeededDice> {
        let mut c = game(PlayerAction::Pass);
        c.pos.board.set_coord(OPP, Coord::new(15, 7));
        c.pos.board.set_state(OPP, PState(STANDING));
        c.pos.players[OPP as usize].set_skills(skills(&[SkillId::OnTheBall]));
        c.pos.board.set_coord(OPP + 1, Coord::new(16, 7));
        c.pos.board.set_state(OPP + 1, PState(PRONE));
        c.pos.g.home_playing = true;
        c.pos.g.turn_mode = TurnMode::Regular;
        c.pos.acting.old_state = Some(PState(PRONE));
        c.pos.acting.current_move = 2;
        c
    }

    /// `available_blocker_opens_pass_block_window`: turn mode PASS_BLOCK, the other team
    /// playing, no acting player, the blocker active, every state saved, the Select sequence
    /// over the step.
    #[test]
    fn an_available_blocker_opens_the_window() {
        let mut c = on_the_ball();
        let mut e = Entry::new(StepId::PassBlock);
        let mut fx = Box::new(Fx::new());
        assert_eq!(pass_block::start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!((c.pos.g.turn_mode, c.pos.g.home_playing), (TurnMode::PassBlock, false));
        assert_eq!(c.pos.acting, Acting::NONE);
        assert!(c.pos.board.state(OPP).unwrap().is_active());
        assert!(!c.pos.board.state(OPP + 1).unwrap().is_active());
        let save = c.pos.pass_block;
        assert!(!save.home);
        assert_eq!(save.states[(OPP as usize) % TEAM_SLOTS], PState::to_word(STANDING as i32).unwrap());
        assert_eq!(save.states[(OPP as usize + 1) % TEAM_SLOTS], PState::to_word(PRONE as i32).unwrap());
        assert_eq!(save.old_acting_state, Some(PState(PRONE)));
        assert_eq!(e.p[pass_block::OLD_TURN_MODE], TurnMode::Regular as i16 + 1);
        assert_eq!(e.p[pass_block::CURRENT_MOVE], 2);
        assert_ne!(e.p[pass_block::FLAGS] & pass_block::F_SAVED, 0);
        assert_eq!(fx.pushed().first().map(|e| e.step), Some(StepId::InitSelecting));
    }

    /// `end_turn_restores_state_and_returns_control_to_thrower`,
    /// `the_thrower_s_old_state_survives_the_window_only_from_the_switch_on`,
    /// `the_last_pass_blocker_s_move_squares_go_from_the_switch_on`: the window's end.
    #[test]
    fn the_end_of_the_window_restores_the_states_and_the_thrower() {
        let mut c = on_the_ball();
        let mut e = Entry::new(StepId::PassBlock);
        let mut fx = Box::new(Fx::new());
        pass_block::start(&mut c, &mut e, &mut fx);
        // The blocker moved and is done.
        c.pos.board.set_coord(OPP, Coord::new(14, 7));
        c.pos.board.set_state(OPP, PState(STANDING));
        c.pos.move_squares.replace(&[crate::state::MoveSq { c: Coord::new(13, 7), dodge: 0, gfi: 0 }]);
        assert_eq!(pass_block::set_param(&mut e, &Param { key: ParamKey::EndTurn, v: 1 }), Recv::Consumed);
        let mut fx = Box::new(Fx::new());
        assert_eq!(pass_block::start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!(fx.ops_len(), 0);
        assert_eq!((c.pos.g.turn_mode, c.pos.g.home_playing), (TurnMode::Regular, true));
        assert_eq!(c.pos.acting.slot, THROWER);
        assert_eq!(c.pos.acting.action, Some(PlayerAction::Pass));
        assert!(c.pos.acting.flag(ap::HAS_PASSED));
        assert_eq!((c.pos.acting.old_state, c.pos.acting.current_move), (Some(PState(PRONE)), 2));
        assert_eq!(c.pos.board.state(OPP), Some(PState(STANDING)));
        assert!(c.pos.move_squares.as_slice().is_empty());
        assert_eq!(c.pos.pass_block, crate::state::PassBlockSave::EMPTY);
    }

    /// An ended action of a blocker who acted while another blocker is still active: the next
    /// Select sequence; once nobody is active, the end of the window.
    #[test]
    fn an_ended_action_selects_the_next_blocker() {
        let mut c = on_the_ball();
        c.pos.players[(OPP + 1) as usize].set_skills(skills(&[SkillId::OnTheBall]));
        c.pos.board.set_state(OPP + 1, PState(STANDING));
        let mut e = Entry::new(StepId::PassBlock);
        let mut fx = Box::new(Fx::new());
        pass_block::start(&mut c, &mut e, &mut fx);
        assert!(c.pos.board.state(OPP + 1).unwrap().is_active());
        // OPP moved (MOVING, acted) and ended his action.
        c.pos.acting.slot = OPP;
        c.pos.acting.action = Some(PlayerAction::Move);
        c.pos.acting.set_flag(ap::HAS_MOVED, true);
        c.pos.board.set_state(OPP, PState(crate::pstate::MOVING | crate::pstate::BIT_ACTIVE));
        pass_block::set_param(&mut e, &Param { key: ParamKey::EndPlayerAction, v: 1 });
        let mut fx = Box::new(Fx::new());
        assert_eq!(pass_block::start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!(fx.pushed().first().map(|e| e.step), Some(StepId::InitSelecting));
        assert_eq!(c.pos.acting.slot, NO_SLOT);
        assert!(!c.pos.board.state(OPP).unwrap().is_active());
        assert_eq!(c.pos.g.turn_mode, TurnMode::PassBlock);
        // The second one acts and ends: nobody is active, the window ends.
        c.pos.acting.slot = OPP + 1;
        c.pos.acting.action = Some(PlayerAction::Move);
        c.pos.acting.set_flag(ap::HAS_MOVED, true);
        c.pos.board.set_state(OPP + 1, PState(crate::pstate::MOVING | crate::pstate::BIT_ACTIVE));
        pass_block::set_param(&mut e, &Param { key: ParamKey::EndPlayerAction, v: 1 });
        let mut fx = Box::new(Fx::new());
        assert_eq!(pass_block::start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!(fx.ops_len(), 0);
        assert_eq!((c.pos.g.turn_mode, c.pos.acting.slot), (TurnMode::Regular, THROWER));
    }

    /// `a_dump_off_opens_the_pass_block_of_the_active_team_from_the_switch_on`: turn mode
    /// DUMP_OFF_PASS_BLOCK, the team keeps playing, the acting player, defender and target
    /// selection saved and cleared; all of them back at the end.
    #[test]
    fn a_dump_off_opens_the_window_of_the_active_team() {
        let mut c = on_the_ball();
        c.pos.g.thrower_action = Some(PlayerAction::DumpOff);
        c.pos.g.turn_mode = TurnMode::DumpOff;
        let blitzer = OPP + 2;
        c.pos.board.set_coord(blitzer, Coord::new(12, 7));
        c.pos.board.set_state(blitzer, PState(crate::pstate::MOVING | crate::pstate::BIT_ACTIVE));
        c.pos.players[blitzer as usize].set_skills(skills(&[SkillId::OnTheBall]));
        c.pos.acting.slot = blitzer;
        c.pos.acting.action = Some(PlayerAction::Blitz);
        c.pos.g.defender = THROWER;
        let acting = c.pos.acting;
        let mut e = Entry::new(StepId::PassBlock);
        let mut fx = Box::new(Fx::new());
        assert_eq!(pass_block::start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!((c.pos.g.turn_mode, c.pos.g.home_playing), (TurnMode::DumpOffPassBlock, true));
        assert_eq!((c.pos.acting, c.pos.g.defender), (Acting::NONE, NO_SLOT));
        assert_eq!(c.pos.pass_block.old_acting, Some(acting));
        // The interrupted player is no blocker and keeps his state.
        assert_eq!(c.pos.board.state(blitzer), Some(PState(crate::pstate::MOVING | crate::pstate::BIT_ACTIVE)));
        assert!(c.pos.board.state(OPP).unwrap().is_active());
        pass_block::set_param(&mut e, &Param { key: ParamKey::EndTurn, v: 1 });
        let mut fx = Box::new(Fx::new());
        assert_eq!(pass_block::start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!((c.pos.g.turn_mode, c.pos.g.home_playing), (TurnMode::DumpOff, true));
        assert_eq!((c.pos.acting, c.pos.g.defender), (acting, THROWER));
    }

    /// step_dispatch_passing.rs: PASS goes on, HAND_OVER and the Hail Mary go to their labels,
    /// anything else to the end; no thrower waits.
    #[test]
    fn the_dispatch_follows_the_thrower_action() {
        let mut e = Entry::new(StepId::DispatchPassing);
        for (key, label) in [
            (ParamKey::GotoLabelOnEnd, Label::END_PASSING),
            (ParamKey::GotoLabelOnHailMaryPass, Label::HAIL_MARY_PASS),
            (ParamKey::GotoLabelOnHandOver, Label::HAND_OVER),
        ] {
            assert_eq!(dispatch_passing::set_param(&mut e, &Param { key, v: label as i32 }), Recv::Pass);
        }
        assert_eq!(dispatch_passing::set_param(&mut e, &Param { key: ParamKey::CatcherId, v: MATE as i32 }), Recv::Pass);
        assert_eq!(e.p[dispatch_passing::CATCHER], MATE as i16 + 1);
        let mut fx = Box::new(Fx::new());
        for (a, flow) in [
            (PlayerAction::Pass, Flow::Next),
            (PlayerAction::ThrowBomb, Flow::Next),
            (PlayerAction::DumpOff, Flow::Next),
            (PlayerAction::HailMaryPass, Flow::Goto(Label::HAIL_MARY_PASS)),
            (PlayerAction::HailMaryBomb, Flow::Goto(Label::HAIL_MARY_PASS)),
            (PlayerAction::HandOver, Flow::Goto(Label::HAND_OVER)),
            (PlayerAction::Move, Flow::Goto(Label::END_PASSING)),
        ] {
            assert_eq!(dispatch_passing::start(&mut game(a), &mut e, &mut fx), flow, "{a:?}");
        }
        // (a) No thrower or no thrower action.
        let mut c = game(PlayerAction::Pass);
        c.pos.g.thrower = NO_SLOT;
        crate::entry::assert_impossible(Flow::Unported, || dispatch_passing::start(&mut c, &mut e, &mut fx));
        let mut c = game(PlayerAction::Pass);
        c.pos.g.thrower_action = None;
        let mut e = Entry::new(StepId::DispatchPassing);
        crate::entry::assert_impossible(Flow::Unported, || dispatch_passing::start(&mut c, &mut e, &mut Fx::new()));
    }

    /// step_hand_over.rs `no_catcher_still_returns_next_step` and the adjacent catcher: the
    /// ball on his square, CATCH_HAND_OFF, END_PLAYER_ACTION.
    #[test]
    fn a_hand_over_puts_the_ball_on_the_adjacent_catcher() {
        let mut c = game(PlayerAction::HandOver);
        let mut e = Entry::new(StepId::HandOver);
        assert_eq!(hand_over::set_param(&mut e, &Param { key: ParamKey::CatcherId, v: MATE as i32 }), Recv::Pass);
        let mut fx = Box::new(Fx::new());
        assert_eq!(hand_over::start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!(
            published(&fx),
            vec![(ParamKey::CatchScatterThrowInMode, (mode::CATCH_HAND_OFF - 1) as i32), (ParamKey::EndPlayerAction, 1)]
        );
        assert_eq!((c.pos.g.ball, c.pos.g.ball_moving, c.pos.g.pass_coordinate), (Coord::new(11, 7), true, Coord::NONE));

        // No catcher, or one who is not adjacent: the ball stays, the action ends.
        for far in [false, true] {
            let mut c = game(PlayerAction::HandOver);
            let mut e = Entry::new(StepId::HandOver);
            if far {
                c.pos.board.set_coord(MATE, Coord::new(13, 7));
                hand_over::set_param(&mut e, &Param { key: ParamKey::CatcherId, v: MATE as i32 });
            }
            let mut fx = Box::new(Fx::new());
            assert_eq!(hand_over::start(&mut c, &mut e, &mut fx), Flow::Next);
            assert_eq!(published(&fx), vec![(ParamKey::EndPlayerAction, 1)]);
            assert_eq!((c.pos.g.ball, c.pos.g.ball_moving), (Coord::new(10, 7), true));
        }
        assert_eq!(c.dice.calls, 0);
    }

    fn pass_step() -> Entry {
        let mut e = Entry::new(StepId::Pass);
        for (key, label) in [
            (ParamKey::GotoLabelOnEnd, Label::INTERCEPT),
            (ParamKey::GotoLabelOnMissedPass, Label::MISSED_PASS),
            (ParamKey::GotoLabelOnSavedFumble, Label::END_PASSING),
        ] {
            assert_eq!(pass::set_param(&mut e, &Param { key, v: label as i32 }), Recv::Pass);
        }
        e
    }

    /// step_pass.rs: an accurate pass puts the ball on the target and goes to the end label
    /// with PASS_RESULT, PASS_ACCURATE and the distance.
    #[test]
    fn an_accurate_pass_goes_to_the_interception() {
        let mut c = fixed(PlayerAction::Pass, &[3]);
        let mut e = pass_step();
        let mut fx = Box::new(Fx::new());
        assert_eq!(pass::start(&mut c, &mut e, &mut fx), Flow::Goto(Label::INTERCEPT));
        assert_eq!(
            published(&fx),
            vec![(ParamKey::PassResultParam, pass::RESULT_COMPLETE), (ParamKey::PassAccurate, 1), (ParamKey::PassingDistance, 0)]
        );
        assert_eq!((c.pos.g.ball, c.pos.g.ball_moving), (Coord::new(11, 7), true));
        assert_eq!((e.p[pass::ROLL], e.p[pass::MINIMUM_ROLL], c.dice.1), (3, 3, 1));
    }

    /// An inaccurate pass with no re-roll to offer: the ball over the target, CATCHER_ID none,
    /// the missed-pass label. A fumble: the ball back on the thrower, at rest, SCATTER_BALL.
    #[test]
    fn a_failed_pass_without_a_re_roll_stands() {
        let mut c = fixed(PlayerAction::Pass, &[2]);
        let mut e = pass_step();
        let mut fx = Box::new(Fx::new());
        assert_eq!(pass::start(&mut c, &mut e, &mut fx), Flow::Goto(Label::MISSED_PASS));
        assert_eq!(
            published(&fx),
            vec![
                (ParamKey::CatcherId, NO_PLAYER as i32),
                (ParamKey::PassResultParam, pass::RESULT_INACCURATE),
                (ParamKey::PassingDistance, 0)
            ]
        );
        assert_eq!((c.pos.g.ball, c.pos.g.ball_moving), (Coord::new(11, 7), true));

        let mut c = fixed(PlayerAction::Pass, &[1]);
        let mut fx = Box::new(Fx::new());
        assert_eq!(pass::start(&mut c, &mut pass_step(), &mut fx), Flow::Next);
        assert_eq!(
            published(&fx),
            vec![
                (ParamKey::PassFumble, 1),
                (ParamKey::DontDropFumble, 0),
                (ParamKey::CatcherId, NO_PLAYER as i32),
                (ParamKey::PassResultParam, pass::RESULT_FUMBLE),
                (ParamKey::CatchScatterThrowInMode, (mode::SCATTER_BALL - 1) as i32),
                (ParamKey::PassingDistance, 0)
            ]
        );
        assert_eq!((c.pos.g.ball, c.pos.g.ball_moving), (Coord::new(10, 7), false));
    }

    /// A failed pass is offered the team re-roll once: declined, the first result stands with
    /// no other die; accepted, the second roll stands and the re-roll is spent.
    #[test]
    fn a_failed_pass_is_offered_the_team_re_roll_once() {
        let mut c = fixed(PlayerAction::Pass, &[2]);
        c.pos.turn[0].rerolls = 1;
        let mut e = pass_step();
        let mut fx = Box::new(Fx::new());
        assert_eq!(pass::start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert_eq!(published(&fx), vec![(ParamKey::PassingDistance, 0)]);
        assert_eq!((reroll::action_of(e.p[pass::RR], 0), reroll::source_of(e.p[pass::RR], 0)), (action::PASS, source::TEAM));
        let mut fx = Box::new(Fx::new());
        assert_eq!(pass::command(&mut c, &mut e, &Action::new(act::DECLINE_RE_ROLL, 0, 0), &mut fx), Flow::Goto(Label::MISSED_PASS));
        assert_eq!((c.dice.1, c.pos.turn[0].rerolls), (1, 1));
        assert_eq!(published(&fx).len(), 3);

        let mut c = fixed(PlayerAction::Pass, &[2, 1]);
        c.pos.turn[0].rerolls = 1;
        let mut e = pass_step();
        let mut fx = Box::new(Fx::new());
        assert_eq!(pass::start(&mut c, &mut e, &mut fx), Flow::Continue);
        let mut fx = Box::new(Fx::new());
        assert_eq!(pass::command(&mut c, &mut e, &Action::new(act::USE_RE_ROLL, 0, 0), &mut fx), Flow::Next);
        assert_eq!((c.dice.1, c.pos.turn[0].rerolls), (2, 0));
        assert_eq!(published(&fx)[0], (ParamKey::PassFumble, 1));
        // Another command (the engine's `_ => {}`) runs the step again as it stands: the offer
        // stays recorded, the bare accept is spent on it.
        let mut c = fixed(PlayerAction::Pass, &[2, 6]);
        c.pos.turn[0].rerolls = 1;
        let mut e = pass_step();
        assert_eq!(pass::start(&mut c, &mut e, &mut Box::new(Fx::new())), Flow::Continue);
        let flow = pass::command(&mut c, &mut e, &Action::new(act::END_TURN, 0, 0), &mut Box::new(Fx::new()));
        assert_eq!((flow, c.dice.1, c.pos.turn[0].rerolls), (Flow::Goto(Label::INTERCEPT), 2, 0));
    }

    /// bb2025 pass_mechanic.rs `pass_twin_to_block_twin_is_pass_to_partner` in the step: the
    /// Working in Tandem "pass" twin throwing to the "block" twin eleven squares away is
    /// PASS_TO_PARTNER (no range modifier; Cannoneer, a long-pass skill, does not apply): PA 3
    /// makes a 3 accurate, and the distance published is PASS_TO_PARTNER. The reverse roles, or a
    /// bomb, or another value, keep the ruler's long bomb (+3, Cannoneer -1): the same 3 misses.
    #[test]
    fn the_pass_twin_passes_to_the_block_twin_without_the_range() {
        use crate::state::tandem;
        let twins = |a: PlayerAction, thrower: u8, target: u8| {
            let mut c = fixed(a, &[3]);
            c.pos.board.set_coord(MATE, Coord::new(21, 7));
            c.pos.g.pass_coordinate = Coord::new(21, 7);
            c.pos.players[THROWER as usize].set_skills(skills(&[SkillId::WorkingInTandem, SkillId::Cannoneer]));
            c.pos.players[MATE as usize].set_skills(skills(&[SkillId::WorkingInTandem]));
            c.pos.players[THROWER as usize].tandem = thrower;
            c.pos.players[MATE as usize].tandem = target;
            c
        };
        let mut c = twins(PlayerAction::Pass, tandem::PASS, tandem::BLOCK);
        let mut e = pass_step();
        let mut fx = Box::new(Fx::new());
        assert_eq!(pass::start(&mut c, &mut e, &mut fx), Flow::Goto(Label::INTERCEPT));
        assert_eq!(published(&fx)[2], (ParamKey::PassingDistance, crate::passing::PASS_TO_PARTNER));
        assert_eq!((e.p[pass::ROLL], e.p[pass::MINIMUM_ROLL]), (3, 3));
        for (a, thrower, target) in
            [(PlayerAction::Pass, tandem::BLOCK, tandem::PASS), (PlayerAction::ThrowBomb, tandem::PASS, tandem::BLOCK), (PlayerAction::Pass, tandem::PASS, tandem::OTHER)]
        {
            let mut c = twins(a, thrower, target);
            let mut e = pass_step();
            let mut fx = Box::new(Fx::new());
            assert_eq!(pass::start(&mut c, &mut e, &mut fx), Flow::Goto(Label::MISSED_PASS));
            // Long bomb: PA 3 + 3 - 1 (Cannoneer).
            assert_eq!(e.p[pass::MINIMUM_ROLL], 5);
            assert_eq!(published(&fx).last(), Some(&(ParamKey::PassingDistance, crate::passing::LONG_BOMB)));
        }
    }

    /// The pass out of range is never thrown; a thrower without a passing ability fumbles
    /// without a die; the skills that are asked about are unported after the die.
    #[test]
    fn the_pass_without_a_roll_and_the_unported_throwers() {
        let mut c = fixed(PlayerAction::Pass, &[]);
        c.pos.g.pass_coordinate = Coord::new(25, 0);
        let mut fx = Box::new(Fx::new());
        assert_eq!(pass::start(&mut c, &mut pass_step(), &mut fx), Flow::Next);
        assert_eq!(
            published(&fx),
            vec![
                (ParamKey::PassFumble, 1),
                (ParamKey::DontDropFumble, 0),
                (ParamKey::CatcherId, NO_PLAYER as i32),
                (ParamKey::PassResultParam, pass::RESULT_FUMBLE)
            ]
        );
        assert_eq!((c.pos.g.ball, c.pos.g.ball_moving, c.dice.1), (Coord::new(10, 7), false, 0));

        let mut c = fixed(PlayerAction::Pass, &[]);
        c.pos.players[THROWER as usize].stats[stat::PA] = 0;
        c.pos.turn[0].rerolls = 1;
        let mut fx = Box::new(Fx::new());
        assert_eq!(pass::start(&mut c, &mut pass_step(), &mut fx), Flow::Next);
        assert_eq!(published(&fx)[4], (ParamKey::CatchScatterThrowInMode, (mode::SCATTER_BALL - 1) as i32));
        assert_eq!(c.dice.1, 0);

        // (a) A pass the fast core never starts here; USING_MODIFYING_SKILL is never published.
        crate::entry::assert_impossible(Flow::Unported, || pass::start(&mut fixed(PlayerAction::HailMaryBomb, &[]), &mut pass_step(), &mut Fx::new()));
        crate::entry::assert_impossible(Recv::Unknown, || pass::set_param(&mut pass_step(), &Param { key: ParamKey::UsingModifyingSkill, v: 1 }));
    }

    /// step_pass.rs `bomb_action_sets_bomb_moving`, `original_bombardier_is_recorded_except_in_bb2016`
    /// and `fumbled_bomb_does_not_publish_scatter_ball`: a bomb moves the bomb, not the ball, and
    /// records its thrower as the original bombardier; an accurate bomb lands on the target, an
    /// inaccurate one there too (MISSED_PASS), a fumbled one on the thrower without SCATTER_BALL.
    #[test]
    fn a_bomb_moves_the_bomb() {
        // Accurate (PA 3, quick pass: 6 is accurate).
        let mut c = fixed(PlayerAction::ThrowBomb, &[6]);
        let mut fx = Box::new(Fx::new());
        assert_eq!(pass::start(&mut c, &mut pass_step(), &mut fx), Flow::Goto(Label::INTERCEPT));
        assert_eq!((c.pos.g.bomb, c.pos.g.bomb_moving, c.pos.g.ball_moving), (Coord::new(11, 7), true, false));
        assert_eq!(c.pos.g.ball, Coord::new(10, 7));
        assert_eq!(c.pos.g.original_bombardier, THROWER);
        assert_eq!(published(&fx)[..2], [(ParamKey::PassResultParam, pass::RESULT_COMPLETE), (ParamKey::PassAccurate, 1)]);
        // A recorded bombardier stays.
        let mut c = fixed(PlayerAction::ThrowBomb, &[6]);
        c.pos.g.original_bombardier = MATE;
        pass::start(&mut c, &mut pass_step(), &mut Box::new(Fx::new()));
        assert_eq!(c.pos.g.original_bombardier, MATE);
        // Fumble (a 1), no re-roll on offer: the bomb lies on the thrower, still moving.
        let mut c = fixed(PlayerAction::ThrowBomb, &[1]);
        let mut fx = Box::new(Fx::new());
        assert_eq!(pass::start(&mut c, &mut pass_step(), &mut fx), Flow::Next);
        assert_eq!((c.pos.g.bomb, c.pos.g.bomb_moving), (Coord::new(10, 7), true));
        assert!(!published(&fx).iter().any(|p| p.0 == ParamKey::CatchScatterThrowInMode));
        // Inaccurate (a 2 from PA 3 at a quick pass with no modifier is inaccurate).
        let mut c = fixed(PlayerAction::ThrowBomb, &[2]);
        let mut fx = Box::new(Fx::new());
        assert_eq!(pass::start(&mut c, &mut pass_step(), &mut fx), Flow::Goto(Label::MISSED_PASS));
        assert_eq!(c.pos.g.bomb, Coord::new(11, 7));
        // Out of range: the bomb stays with the thrower and stops.
        let mut c = fixed(PlayerAction::ThrowBomb, &[]);
        c.pos.g.pass_coordinate = Coord::new(25, 0);
        let mut fx = Box::new(Fx::new());
        assert_eq!(pass::start(&mut c, &mut pass_step(), &mut fx), Flow::Next);
        assert_eq!((c.pos.g.bomb, c.pos.g.bomb_moving), (Coord::new(10, 7), false));
    }

    /// The engine's `execute_step` loads the result from the game's pass state and evaluates
    /// the roll only when none is held (amazon v undead seed 60004 decision 148: a pass
    /// blocker's own pass, then the interrupted StepPass under it): the die is rolled, the
    /// stored result stands.
    #[test]
    fn a_result_left_in_the_pass_state_stands() {
        use crate::state::pass_result;
        // A 2 from PA 3 at a quick pass is inaccurate; the stored ACCURATE stands.
        let mut c = fixed(PlayerAction::Pass, &[2]);
        c.pos.g.pass_result = pass_result::ACCURATE;
        let mut fx = Box::new(Fx::new());
        assert_eq!(pass::start(&mut c, &mut pass_step(), &mut fx), Flow::Goto(Label::INTERCEPT));
        assert_eq!((c.pos.g.ball, c.dice.1, c.pos.g.pass_result), (Coord::new(11, 7), 1, pass_result::ACCURATE));
        // No result held: the roll decides.
        let mut c = fixed(PlayerAction::Pass, &[2]);
        assert_eq!(pass::start(&mut c, &mut pass_step(), &mut Box::new(Fx::new())), Flow::Goto(Label::MISSED_PASS));
        assert_eq!(c.pos.g.pass_result, pass_result::INACCURATE);
    }

    fn use_skill(skill: SkillId, used: bool) -> Action {
        Action::new(act::USE_SKILL, used as i16, skill as i16)
    }

    fn thrower_with(of: &[SkillId], dice: &'static [i32]) -> Ctx<Fixed> {
        let mut c = fixed(PlayerAction::Pass, dice);
        c.pos.players[THROWER as usize].set_skills(skills(of));
        c
    }

    /// step_pass.rs `saved_fumble_asks_the_thrower_about_safe_pass`,
    /// `declining_safe_pass_is_a_real_fumble`,
    /// `using_safe_pass_saves_the_fumble_and_marks_the_acting_players_skill`.
    #[test]
    fn a_saved_fumble_asks_about_safe_pass() {
        for used in [false, true] {
            let mut c = thrower_with(&[SkillId::SafePass], &[1]);
            let mut e = pass_step();
            let mut fx = Box::new(Fx::new());
            assert_eq!(pass::start(&mut c, &mut e, &mut fx), Flow::Continue);
            assert_eq!(published(&fx), vec![(ParamKey::PassingDistance, 0)]);
            // Nothing but the roll is held, as the engine's JSON has it.
            assert_eq!((e.p[pass::ROLL], e.p[pass::RR], c.pos.g.pass_skill_used), (1, 0, false));
            let mut fx = Box::new(Fx::new());
            let flow = pass::command(&mut c, &mut e, &use_skill(SkillId::SafePass, used), &mut fx);
            assert_eq!(c.dice.1, 1);
            if used {
                assert_eq!(flow, Flow::Goto(Label::END_PASSING));
                assert_eq!(
                    published(&fx),
                    vec![
                        (ParamKey::PassFumble, 0),
                        (ParamKey::DontDropFumble, 1),
                        (ParamKey::PassResultParam, pass::RESULT_FUMBLE),
                        (ParamKey::PassingDistance, 0)
                    ]
                );
                assert!(c.pos.acting.used_skills.has(SkillId::SafePass));
                assert_eq!((c.pos.g.ball, c.pos.g.ball_moving), (Coord::new(10, 7), false));
                assert_eq!(e.p[pass::RR], pass::SAFE_USED << pass::SAFE_SHIFT);
            } else {
                assert_eq!(flow, Flow::Next);
                assert_eq!(published(&fx)[..2], [(ParamKey::PassFumble, 1), (ParamKey::DontDropFumble, 0)]);
                assert!(c.pos.acting.used_skills.is_empty());
                assert_eq!(e.p[pass::RR], pass::SAFE_DECLINED << pass::SAFE_SHIFT);
            }
        }
        // The placeholder answer answers nothing: the question is put again.
        let mut c = thrower_with(&[SkillId::SafePass], &[1]);
        let mut e = pass_step();
        assert_eq!(pass::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert_eq!(pass::command(&mut c, &mut e, &use_skill(SkillId::Block, true), &mut Fx::new()), Flow::Continue);
        assert_eq!((e.p[pass::RR], c.dice.1), (0, 1));
    }

    /// step_pass.rs `fumble_offers_the_pass_skill_rather_than_spending_it`,
    /// `accepting_the_pass_skill_spends_it_and_declining_does_not`,
    /// `the_pass_skill_is_offered_only_once_per_step`.
    #[test]
    fn a_failed_pass_offers_the_pass_skill_once() {
        // Accepted: the pass is rolled again, the source is spent; the second failure stands
        // (no team re-roll is offered after a re-roll).
        let mut c = thrower_with(&[SkillId::Pass], &[1, 2]);
        c.pos.turn[0].rerolls = 1;
        let mut e = pass_step();
        assert_eq!(pass::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert!(c.pos.g.pass_skill_used);
        assert_eq!((e.p[pass::ROLL], e.p[pass::RR]), (1, 0));
        let mut fx = Box::new(Fx::new());
        assert_eq!(pass::command(&mut c, &mut e, &use_skill(SkillId::Pass, true), &mut fx), Flow::Goto(Label::MISSED_PASS));
        assert_eq!((c.dice.1, e.p[pass::ROLL], c.pos.turn[0].rerolls), (2, 2, 1));
        assert_eq!((reroll::action_of(e.p[pass::RR], 0), reroll::source_of(e.p[pass::RR], 0)), (action::PASS, source::NONE));
        assert!(!c.pos.used[THROWER as usize].has(SkillId::Pass) && !c.pos.acting.used_skills.has(SkillId::Pass));

        // Declined: the first result stands, with no fall-back on the team re-roll.
        let mut c = thrower_with(&[SkillId::Pass], &[1]);
        c.pos.turn[0].rerolls = 1;
        let mut e = pass_step();
        assert_eq!(pass::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert_eq!(pass::command(&mut c, &mut e, &use_skill(SkillId::Pass, false), &mut Fx::new()), Flow::Next);
        assert_eq!((c.dice.1, c.pos.turn[0].rerolls), (1, 1));
        assert_eq!((reroll::action_of(e.p[pass::RR], 0), reroll::source_of(e.p[pass::RR], 0)), (action::PASS, source::NONE));

        // The placeholder answer: the skill is not offered again, the re-roll dialog is raised
        // (the unused Pass skill is its skill, with an empty bank too); its bare accept is the
        // team re-roll, which an empty bank does not give.
        for bank in [0, 1] {
            let mut c = thrower_with(&[SkillId::Pass], &[2, 3]);
            c.pos.turn[0].rerolls = bank;
            let mut e = pass_step();
            assert_eq!(pass::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
            assert_eq!(pass::command(&mut c, &mut e, &use_skill(SkillId::Block, true), &mut Fx::new()), Flow::Continue);
            assert_eq!((reroll::action_of(e.p[pass::RR], 0), reroll::source_of(e.p[pass::RR], 0)), (action::PASS, source::TEAM));
            let flow = pass::command(&mut c, &mut e, &Action::new(act::USE_RE_ROLL, 0, 0), &mut Fx::new());
            if bank == 1 {
                assert_eq!((flow, c.dice.1, c.pos.turn[0].rerolls), (Flow::Goto(Label::INTERCEPT), 2, 0));
            } else {
                assert_eq!((flow, c.dice.1), (Flow::Goto(Label::MISSED_PASS), 1));
            }
        }

        // A pass that already offered the skill goes to the team re-roll at once.
        let mut c = thrower_with(&[], &[2]);
        c.pos.players[THROWER as usize].set_skills(skills(&[SkillId::Pass]));
        c.pos.g.pass_skill_used = true;
        c.pos.used[THROWER as usize].insert(SkillId::Pass);
        let mut e = pass_step();
        assert_eq!(pass::start(&mut c, &mut e, &mut Fx::new()), Flow::Goto(Label::MISSED_PASS));
        // An answer that names The Ballista makes it the source; a thrower without it fails.
        let mut c = thrower_with(&[SkillId::Pass], &[2]);
        let mut e = pass_step();
        assert_eq!(pass::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert_eq!(pass::command(&mut c, &mut e, &use_skill(SkillId::TheBallista, true), &mut Fx::new()), Flow::Goto(Label::MISSED_PASS));
        assert_eq!((c.dice.1, reroll::source_of(e.p[pass::RR], 0)), (1, source::THE_BALLISTA));
    }

    /// step_pass.rs `strong_passing_game_is_offered_and_adds_strength_to_the_same_roll` (and
    /// `failed_pass_offers`, `reroll_unspent`): with no re-roll to offer, the skill that would
    /// turn the result raises the re-roll dialog on its own (PASS / TRR); the skill answered
    /// adds the thrower's ST to the same die, no die rolled, and is marked used. An accept that
    /// finds no re-roll asks about the skill; declined, the first result stands. After a used
    /// re-roll the skill is asked about alone.
    #[test]
    fn strong_passing_game_adds_strength_to_the_same_roll() {
        let spg = |dice: &'static [i32], rerolls: i8| {
            let mut c = thrower_with(&[SkillId::StrongPassingGame], dice);
            c.pos.players[THROWER as usize].stats[stat::ST] = 3;
            c.pos.turn[0].rerolls = rerolls;
            let mut e = pass_step();
            assert_eq!(pass::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
            (c, e)
        };
        let answer = |c: &mut Ctx<Fixed>, e: &mut Entry, a: Action| pass::command(c, e, &a, &mut Fx::new());
        // The dialog the skill alone raised, answered with the skill.
        let (mut c, mut e) = spg(&[2], 0);
        assert_eq!((reroll::action_of(e.p[pass::RR], 0), reroll::source_of(e.p[pass::RR], 0)), (action::PASS, source::TEAM));
        assert_eq!(answer(&mut c, &mut e, use_skill(SkillId::StrongPassingGame, true)), Flow::Goto(Label::INTERCEPT));
        assert_eq!((c.dice.1, c.pos.g.pass_result), (1, crate::state::pass_result::ACCURATE));
        assert!(c.pos.acting.used_skills.has(SkillId::StrongPassingGame));
        // The accept finds no re-roll: the skill question, no die; declined, the pass stands.
        let (mut c, mut e) = spg(&[2], 0);
        assert_eq!(answer(&mut c, &mut e, Action::new(act::USE_RE_ROLL, 0, 0)), Flow::Continue);
        assert_eq!(answer(&mut c, &mut e, use_skill(SkillId::StrongPassingGame, false)), Flow::Goto(Label::MISSED_PASS));
        assert_eq!(c.dice.1, 1);
        assert!(c.pos.acting.used_skills.is_empty());
        // Declined re-roll: the first result stands, nothing more is asked.
        let (mut c, mut e) = spg(&[2], 0);
        assert_eq!(answer(&mut c, &mut e, Action::new(act::DECLINE_RE_ROLL, 0, 0)), Flow::Goto(Label::MISSED_PASS));
        // A used team re-roll that fails again: the skill alone is asked about.
        let (mut c, mut e) = spg(&[2, 2], 1);
        assert_eq!(answer(&mut c, &mut e, Action::new(act::USE_RE_ROLL, 0, 0)), Flow::Continue);
        assert_eq!((c.dice.1, c.pos.turn[0].rerolls), (2, 0));
        assert_eq!(answer(&mut c, &mut e, use_skill(SkillId::StrongPassingGame, true)), Flow::Goto(Label::INTERCEPT));
        assert_eq!(c.dice.1, 2);
        // A result the skill does not change asks nothing (a natural 1 stays a fumble).
        let mut c = thrower_with(&[SkillId::StrongPassingGame], &[1]);
        c.pos.players[THROWER as usize].stats[stat::ST] = 3;
        assert_eq!(pass::start(&mut c, &mut pass_step(), &mut Fx::new()), Flow::Next);
    }

    /// step_pass.rs `execute_step` with a result left in the pass state and Strong Passing
    /// Game (the merge of the stored result and the skill): the stored INACCURATE stands over a
    /// 5 (accurate on its own), the skill would turn it, so the dialog is raised; the accept that
    /// finds no re-roll asks about the skill against the stored result (`getModifyingSkill`
    /// compares with `self.pass_result`, loaded from the pass state); the skill used evaluates
    /// the same die with ST whatever is stored (`using_modifying`).
    #[test]
    fn strong_passing_game_over_a_stored_result() {
        use crate::state::pass_result;
        let mut c = thrower_with(&[SkillId::StrongPassingGame], &[5]);
        c.pos.players[THROWER as usize].stats[stat::ST] = 3;
        c.pos.turn[0].rerolls = 0;
        c.pos.g.pass_result = pass_result::INACCURATE;
        let mut e = pass_step();
        assert_eq!(pass::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert_eq!((c.dice.1, c.pos.g.pass_result), (1, pass_result::INACCURATE));
        assert_eq!(pass::command(&mut c, &mut e, &Action::new(act::USE_RE_ROLL, 0, 0), &mut Fx::new()), Flow::Continue);
        assert_eq!(c.dice.1, 1);
        assert_eq!(pass::command(&mut c, &mut e, &use_skill(SkillId::StrongPassingGame, true), &mut Fx::new()), Flow::Goto(Label::INTERCEPT));
        assert_eq!((c.dice.1, c.pos.g.pass_result), (1, pass_result::ACCURATE));
        assert!(c.pos.acting.used_skills.has(SkillId::StrongPassingGame));
    }

    /// The named dice, every report record kept (F17.1).
    #[derive(Clone)]
    struct Recorded(Fixed, Vec<crate::report::Rep>);
    impl Dice for Recorded {
        const RECORDS: bool = true;
        fn die(&mut self, sides: u32, kind: RollKind) -> i32 {
            self.0.die(sides, kind)
        }
        fn collections_next_int(&mut self, _bound: i32) -> i32 {
            unreachable!()
        }
        fn main_calls(&self) -> u64 {
            self.0.main_calls()
        }
        fn report(&mut self, r: crate::report::Rep) {
            self.1.push(r);
        }
    }

    /// (F17.1) `getModifyingSkill`'s `ReportModifiedPassResult`, a side effect of each call:
    /// the failed pass of a Strong Passing Game thrower whose ST would make it accurate reports
    /// it after the roll's report (`failed_pass_offers`, the first failure); the accept that
    /// finds no re-roll calls it again against the result held (`reroll_unspent`) before the
    /// skill question; the skill used calls it no more. A thrower without the skill: no report
    /// while the result is the one the die makes; with a result held that the die does not make
    /// (a stored INACCURATE over an accurate 5), the call reports the die's result with no skill.
    #[test]
    fn the_modifying_skill_calls_report_the_modified_result() {
        use crate::report::{pass_mod::result, Rep};
        let modified = |c: &Ctx<Recorded>| -> Vec<Rep> { c.dice.1.iter().copied().filter(|r| matches!(r, Rep::ModifiedPassResult { .. })).collect() };
        let thrower = |of: &[SkillId], dice: &'static [i32]| {
            let mut c = Ctx { pos: position(PlayerAction::Pass), dice: Recorded(Fixed(dice, 0), Vec::new()), path: Path::EMPTY };
            c.pos.players[THROWER as usize].set_skills(skills(of));
            c.pos.players[THROWER as usize].stats[stat::ST] = 3;
            c.pos.turn[0].rerolls = 0;
            c
        };
        let spg = Rep::ModifiedPassResult { skill: Some(SkillId::StrongPassingGame), result: result::ACCURATE as u8 };
        let mut c = thrower(&[SkillId::StrongPassingGame], &[2]);
        let mut e = pass_step();
        assert_eq!(pass::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        // (The dialog carry's records aside.)
        let reports: Vec<Rep> = c.dice.1.iter().copied().filter(|r| !matches!(r, Rep::Res(crate::report::Res::Dialog { .. }))).collect();
        assert!(matches!(reports[..], [Rep::Roll { id: crate::report::RollId::Pass, .. }, r] if r == spg));
        assert_eq!(pass::command(&mut c, &mut e, &Action::new(act::USE_RE_ROLL, 0, 0), &mut Fx::new()), Flow::Continue);
        assert_eq!(modified(&c), [spg, spg]);
        assert_eq!(pass::command(&mut c, &mut e, &use_skill(SkillId::StrongPassingGame, true), &mut Fx::new()), Flow::Goto(Label::INTERCEPT));
        assert_eq!(modified(&c), [spg, spg]);
        // No skill: nothing while the result is the die's.
        let mut c = thrower(&[], &[2]);
        pass::start(&mut c, &mut pass_step(), &mut Fx::new());
        assert!(modified(&c).is_empty());
        // No skill, a stored INACCURATE over a 5: the die's result, no skill.
        let mut c = thrower(&[], &[5]);
        c.pos.g.pass_result = crate::state::pass_result::INACCURATE;
        pass::start(&mut c, &mut pass_step(), &mut Fx::new());
        assert_eq!(modified(&c), [Rep::ModifiedPassResult { skill: None, result: result::ACCURATE as u8 }]);
    }

    /// step_pass.rs `a_used_pass_reroll_is_spent_and_a_later_reentry_does_not_roll_again`: the
    /// Pass skill re-rolls a natural 1 into another, and the Safe Pass answer does not roll.
    #[test]
    fn a_used_pass_re_roll_is_spent() {
        let mut c = thrower_with(&[SkillId::Pass, SkillId::SafePass], &[1, 1]);
        let mut e = pass_step();
        assert_eq!(pass::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert_eq!(pass::command(&mut c, &mut e, &use_skill(SkillId::Pass, true), &mut Fx::new()), Flow::Continue);
        assert_eq!((c.dice.1, reroll::source_of(e.p[pass::RR], 0)), (2, source::NONE));
        assert_eq!(pass::command(&mut c, &mut e, &use_skill(SkillId::SafePass, false), &mut Fx::new()), Flow::Next);
        assert_eq!(c.dice.1, 2);
    }

    fn hmp_step() -> Entry {
        let mut e = Entry::new(StepId::HailMaryPass);
        hail_mary_pass::set_param(&mut e, &Param { key: ParamKey::GotoLabelOnFailure, v: Label::SCATTER_BALL as i32 });
        e
    }

    fn hmp(of: &[SkillId], dice: &'static [i32]) -> Ctx<Fixed> {
        let mut c = fixed(PlayerAction::HailMaryPass, dice);
        c.pos.g.pass_coordinate = Coord::new(20, 3);
        c.pos.players[THROWER as usize].set_skills(skills(of));
        c
    }

    /// step_hail_mary_pass.rs `roll_5_or_higher_routes_to_next_step_for_pa2_thrower`,
    /// `accurate_roll_result_stored_as_inaccurate`, `pass_fumble_false_for_inaccurate_roll`,
    /// `minimum_roll_is_computed_from_thrower_passing_stat_as_a_long_bomb`: anything but a
    /// fumble lands on the target, INACCURATE, for MissedPass; the minimum is
    /// `max(2, 1 + 3 + modifiers)`.
    #[test]
    fn a_hail_mary_lands_on_the_target() {
        for roll in [4, 5, 6] {
            let dice: &'static [i32] = match roll {
                4 => &[4],
                5 => &[5],
                _ => &[6],
            };
            let mut c = hmp(&[], dice);
            let mut e = hmp_step();
            let mut fx = Box::new(Fx::new());
            assert_eq!(hail_mary_pass::start(&mut c, &mut e, &mut fx), Flow::Next);
            assert_eq!(published(&fx), vec![(ParamKey::PassFumble, 0)]);
            assert_eq!((c.pos.g.ball, c.pos.g.ball_moving), (Coord::new(20, 3), true));
            assert_eq!(c.pos.g.pass_result, crate::state::pass_result::INACCURATE);
            assert_eq!((e.p[hail_mary_pass::ROLL], e.p[hail_mary_pass::MINIMUM_ROLL]), (roll as i16, 4));
        }
        // A tackle zone on the thrower: the minimum goes up.
        let mut c = hmp(&[], &[6]);
        c.pos.board.set_coord(OPP, Coord::new(9, 7));
        c.pos.board.set_state(OPP, PState(STANDING | BIT_ACTIVE));
        let mut e = hmp_step();
        assert_eq!(hail_mary_pass::start(&mut c, &mut e, &mut Fx::new()), Flow::Next);
        assert_eq!(e.p[hail_mary_pass::MINIMUM_ROLL], 5);
    }

    /// The engine's StepInitPassing lets a HAIL_MARY_PASS thrower through without asking
    /// whether he is the acting player (lizardman v skaven seed 11 of the self-play: the pass
    /// block left the Hail Mary thrower in the pass state, the blocker's own throw was out of
    /// range). The thrower throws; a team re-roll is the thrower's (`use_reroll(.., thrower)`).
    #[test]
    fn a_hail_mary_thrower_who_is_not_the_acting_player_throws() {
        let mut c = hmp(&[], &[5]);
        c.pos.acting.slot = MATE;
        let mut e = hmp_step();
        assert_eq!(hail_mary_pass::start(&mut c, &mut e, &mut Fx::new()), Flow::Next);
        assert_eq!((c.pos.g.ball, c.pos.g.pass_result), (Coord::new(20, 3), crate::state::pass_result::INACCURATE));
        // An accepted team re-roll: the thrower's (a Loner thrower rolls a 4 for it, then the
        // fresh 5; for the acting player the 4 would be the Hail Mary die).
        let mut c = hmp(&[SkillId::Loner], &[4, 5]);
        c.pos.players[THROWER as usize].loner = 4;
        c.pos.active_turn().rerolls = 1;
        c.pos.acting.slot = MATE;
        let mut e = hmp_step();
        reroll::set_action(&mut e.p[hail_mary_pass::RR], 0, action::PASS);
        reroll::set_source(&mut e.p[hail_mary_pass::RR], 0, source::TEAM);
        e.p[hail_mary_pass::ROLL] = 1;
        assert!(c.pos.players[THROWER as usize].has_prop(prop::HAS_TO_ROLL_TO_USE_TEAM_REROLL));
        assert_eq!(hail_mary_pass::start(&mut c, &mut e, &mut Fx::new()), Flow::Next);
        assert_eq!((c.dice.1, e.p[hail_mary_pass::ROLL]), (2, 5));
    }

    /// `modified_result_of_one_or_less_is_a_fumble`,
    /// `roll_1_fumble_goto_failure_publishes_pass_fumble_true`,
    /// `no_reroll_available_falls_through_to_goto_failure_unchanged`: the fumble bounces from
    /// the thrower's square.
    #[test]
    fn a_fumbled_hail_mary_bounces_from_the_thrower() {
        for (roll, very_sunny) in [(1, false), (4, true)] {
            let mut c = hmp(&[], if roll == 1 { &[1] } else { &[4] });
            if very_sunny {
                c.pos.g.weather = crate::enums::Weather::VerySunny;
            }
            let mut e = hmp_step();
            let mut fx = Box::new(Fx::new());
            assert_eq!(hail_mary_pass::start(&mut c, &mut e, &mut fx), Flow::Goto(Label::SCATTER_BALL));
            assert_eq!(
                published(&fx),
                vec![
                    (ParamKey::PassFumble, 1),
                    (ParamKey::CatchScatterThrowInMode, (mode::SCATTER_BALL - 1) as i32),
                    (ParamKey::DontDropFumble, 0)
                ]
            );
            assert_eq!((c.pos.g.ball, c.pos.g.ball_moving), (Coord::new(10, 7), true));
            assert_eq!(c.pos.g.pass_result, crate::state::pass_result::FUMBLE);
            assert_eq!(reroll::action_of(e.p[hail_mary_pass::RR], 0), action::PASS);
        }
    }

    /// `fumbled_hmp_prompts_for_the_pass_skill_reroll`, `accepted_pass_skill_reroll_rolls_again`,
    /// `declined_pass_skill_reroll_stands_on_the_fumble`,
    /// `the_ballista_use_skill_true_sets_pass_rerolled_action_and_source`,
    /// `the_ballista_use_skill_false_clears_source`.
    #[test]
    fn a_fumbled_hail_mary_offers_the_pass_skill() {
        for used in [true, false] {
            let mut c = hmp(&[SkillId::Pass], &[1, 4]);
            let mut e = hmp_step();
            assert_eq!(hail_mary_pass::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
            assert!(c.pos.g.pass_skill_used && e.p[hail_mary_pass::PASS_SKILL_USED] == 1);
            assert_eq!((reroll::action_of(e.p[hail_mary_pass::RR], 0), reroll::source_of(e.p[hail_mary_pass::RR], 0)), (action::PASS, source::NONE));
            let flow = hail_mary_pass::command(&mut c, &mut e, &use_skill(SkillId::Pass, used), &mut Fx::new());
            if used {
                assert_eq!((flow, c.dice.1), (Flow::Next, 2));
                assert_eq!(reroll::source_of(e.p[hail_mary_pass::RR], 0), source::NONE);
            } else {
                assert_eq!((flow, c.dice.1), (Flow::Goto(Label::SCATTER_BALL), 1));
            }
        }
        // The Ballista when Pass is gone; outside a REGULAR turn no skill is offered.
        let mut c = hmp(&[SkillId::TheBallista], &[1, 4]);
        let mut e = hmp_step();
        assert_eq!(hail_mary_pass::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert_eq!(hail_mary_pass::command(&mut c, &mut e, &use_skill(SkillId::TheBallista, true), &mut Fx::new()), Flow::Next);
        assert_eq!(c.dice.1, 2);
        // (The re-roll dialog is raised instead: the unused skill is its skill.)
        let mut c = hmp(&[SkillId::Pass], &[1]);
        c.pos.g.turn_mode = crate::enums::TurnMode::Blitz;
        let mut e = hmp_step();
        assert_eq!(hail_mary_pass::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert_eq!((c.pos.g.pass_skill_used, reroll::source_of(e.p[hail_mary_pass::RR], 0)), (false, source::TEAM));
    }

    /// `fumbled_roll_offers_a_team_reroll_when_available`,
    /// `accepting_the_offered_reroll_consumes_it_and_forces_a_second_roll`,
    /// `declined_reroll_spends_nothing_and_keeps_the_roll`.
    #[test]
    fn a_fumbled_hail_mary_offers_the_team_re_roll() {
        let mut c = hmp(&[], &[1, 5]);
        c.pos.turn[0].rerolls = 1;
        let mut e = hmp_step();
        assert_eq!(hail_mary_pass::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert_eq!((reroll::action_of(e.p[hail_mary_pass::RR], 0), reroll::source_of(e.p[hail_mary_pass::RR], 0)), (action::PASS, source::TEAM));
        assert_eq!(hail_mary_pass::command(&mut c, &mut e, &Action::new(act::USE_RE_ROLL, 0, 0), &mut Fx::new()), Flow::Next);
        assert_eq!((c.dice.1, c.pos.turn[0].rerolls, e.p[hail_mary_pass::ROLL]), (2, 0, 5));

        let mut c = hmp(&[], &[1]);
        c.pos.turn[0].rerolls = 1;
        let mut e = hmp_step();
        assert_eq!(hail_mary_pass::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert_eq!(hail_mary_pass::command(&mut c, &mut e, &Action::new(act::DECLINE_RE_ROLL, 0, 0), &mut Fx::new()), Flow::Goto(Label::SCATTER_BALL));
        assert_eq!((c.dice.1, c.pos.turn[0].rerolls), (1, 1));
        // Any other command, and a skill that adds strength to the pass, are not played.
        assert_eq!(hail_mary_pass::command(&mut c, &mut hmp_step(), &Action::new(act::END_TURN, 0, 0), &mut Fx::new()), Flow::Unported);
        assert_eq!(hail_mary_pass::command(&mut c, &mut hmp_step(), &use_skill(SkillId::StrongPassingGame, true), &mut Fx::new()), Flow::Unported);
    }

    /// `roll_1_with_safe_pass_is_saved_fumble_goto_label`,
    /// `saved_fumble_offers_the_pass_reroll_then_asks_safe_pass`: the Pass skill first, then
    /// the Safe Pass question; used, the ball stays with the thrower; declined, it bounces.
    #[test]
    fn a_saved_hail_mary_fumble_asks_about_safe_pass() {
        for used in [true, false] {
            let mut c = hmp(&[SkillId::Pass, SkillId::SafePass], &[1, 1]);
            let mut e = hmp_step();
            // PASS_RESULT from the Pass step of the same sequence shows as SAVED_FUMBLE.
            hail_mary_pass::set_param(&mut e, &Param { key: ParamKey::PassResultParam, v: 2 });
            assert_eq!(hail_mary_pass::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
            assert_eq!(e.p[hail_mary_pass::RESULT], hail_mary_pass::RESULT_SAVED_FUMBLE);
            assert_eq!(hail_mary_pass::command(&mut c, &mut e, &use_skill(SkillId::Pass, true), &mut Fx::new()), Flow::Continue);
            assert_eq!(c.dice.1, 2);
            let mut fx = Box::new(Fx::new());
            let flow = hail_mary_pass::command(&mut c, &mut e, &use_skill(SkillId::SafePass, used), &mut fx);
            assert_eq!((flow, c.dice.1), (Flow::Goto(Label::SCATTER_BALL), 2));
            if used {
                assert_eq!(published(&fx), vec![(ParamKey::PassFumble, 0), (ParamKey::DontDropFumble, 1)]);
                assert_eq!((c.pos.g.ball, c.pos.g.ball_moving), (Coord::new(10, 7), false));
                assert!(c.pos.acting.used_skills.has(SkillId::SafePass));
                assert_eq!(c.pos.g.pass_result, crate::state::pass_result::SAVED_FUMBLE);
            } else {
                assert_eq!(published(&fx)[0], (ParamKey::PassFumble, 1));
                assert_eq!(c.pos.g.pass_result, crate::state::pass_result::FUMBLE);
            }
        }
    }

    /// `set_parameter_goto_label_accepted`, and the thrower the step does not play.
    #[test]
    fn the_hail_mary_parameters_and_the_unported_throwers() {
        let e = hmp_step();
        assert_eq!(e.p[hail_mary_pass::GOTO_ON_FAILURE], Label::SCATTER_BALL as i16);
        let mut e = hmp_step();
        crate::entry::assert_impossible(Recv::Unknown, || hail_mary_pass::set_param(&mut e, &Param { key: ParamKey::UsingModifyingSkill, v: 1 }));
        let mut e = hmp_step();
        assert_eq!(hail_mary_pass::set_param(&mut e, &Param { key: ParamKey::PassResultParam, v: 1 }), Recv::Pass);
        assert_eq!(e.p[hail_mary_pass::RESULT], 2);
        let mut c = hmp(&[SkillId::StrongPassingGame], &[4]);
        crate::entry::assert_refused_at_entry(Flow::Unported, || hail_mary_pass::start(&mut c, &mut hmp_step(), &mut Fx::new()));
        // A Hail Mary bomb: declared only by the GUI (class a, m37 round 7).
        let mut c = hmp(&[], &[4]);
        c.pos.g.thrower_action = Some(PlayerAction::HailMaryBomb);
        crate::entry::assert_impossible(Flow::Unported, || hail_mary_pass::start(&mut c, &mut hmp_step(), &mut Fx::new()));
        assert_eq!(c.dice.1, 0);
    }

    /// step_missed_pass.rs: the Blast It dialog only for a Hail Mary thrower with the skill;
    /// what the step holds at the dialog is what the engine's JSON has
    /// (`json_round_trip`: rolls, the three squares, the direction, the roll, doRoll,
    /// reRolling, directionArray).
    #[test]
    fn a_missed_hail_mary_scatters_unless_blast_it_is_asked() {
        let mut c = game(PlayerAction::HailMaryPass);
        assert_eq!(missed_pass::start(&mut c, &mut Entry::new(StepId::MissedPass), &mut Fx::new()), Flow::Next);
        let mut c = game(PlayerAction::Pass);
        c.pos.players[THROWER as usize].set_skills(skills(&[SkillId::BlastIt]));
        assert_eq!(missed_pass::start(&mut c, &mut Entry::new(StepId::MissedPass), &mut Fx::new()), Flow::Next);
        // 2 = northeast: the dialog after the first roll, nothing else changed yet.
        let mut c = fixed(PlayerAction::HailMaryPass, &[2]);
        c.pos.players[THROWER as usize].set_skills(skills(&[SkillId::BlastIt]));
        let mut e = Entry::new(StepId::MissedPass);
        assert_eq!(missed_pass::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        let sq = |x, y| crate::steps::sq9_word(Coord::new(x, y)).unwrap();
        // doRoll (bit 2), reRolling (bit 3), the roll 2 (bits 6 to 9); no rolls kept yet.
        assert_eq!(e.p, [1 << 2 | 1 << 3 | 2 << 6, sq(11, 7), sq(12, 6), sq(12, 6), 2, 0]);
        assert_eq!((c.pos.g.ball, c.pos.g.pass_coordinate, c.pos.g.using_blast_it, c.dice.1), (Coord::new(10, 7), Coord::new(11, 7), false, 1));
        // A thrower who is not the acting player: the dialog would name another player's skill.
        let mut c = fixed(PlayerAction::HailMaryPass, &[2]);
        c.pos.players[THROWER as usize].set_skills(skills(&[SkillId::BlastIt]));
        c.pos.g.thrower = MATE;
        crate::entry::assert_impossible(Flow::Unported, || missed_pass::start(&mut c, &mut Entry::new(StepId::MissedPass), &mut Fx::new()));
    }

    /// step_missed_pass.rs `handle_command_use_skill_true_sets_do_roll_and_re_rolling` and
    /// `handle_command_use_skill_false_keeps_direction`: used, the direction is rolled again,
    /// the acting player's skill is marked used and the pass state holds Blast It, so the
    /// dialog comes again after every later roll (declined there, each square stands); declined,
    /// the square rolled stands and the pass state is left as it was (the dialog of the next
    /// square follows, the skill still unused).
    #[test]
    fn blast_it_rolls_the_scatter_again() {
        // North (1), used: east (3); then north-east (2) declined; then south (5) declined.
        let mut c = fixed(PlayerAction::HailMaryPass, &[1, 3, 2, 5]);
        c.pos.players[THROWER as usize].set_skills(skills(&[SkillId::BlastIt]));
        let mut e = Entry::new(StepId::MissedPass);
        assert_eq!(missed_pass::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert_eq!(missed_pass::command(&mut c, &mut e, &use_skill(SkillId::BlastIt, true), &mut Fx::new()), Flow::Continue);
        assert!(c.pos.g.using_blast_it && c.pos.acting.used_skills.has(SkillId::BlastIt));
        // The re-rolled square (12, 7) holds the ball while the step asks about the second roll.
        assert_eq!((c.pos.g.ball, c.dice.1), (Coord::new(12, 7), 3));
        assert_eq!(missed_pass::command(&mut c, &mut e, &use_skill(SkillId::BlastIt, false), &mut Fx::new()), Flow::Continue);
        assert_eq!((c.pos.g.ball, c.dice.1), (Coord::new(13, 6), 4));
        assert_eq!(missed_pass::command(&mut c, &mut e, &use_skill(SkillId::BlastIt, false), &mut Fx::new()), Flow::Next);
        assert_eq!((c.pos.g.pass_coordinate, c.pos.g.ball, c.pos.g.ball_moving, c.dice.1), (Coord::new(13, 7), Coord::new(13, 7), true, 4));
        assert!(c.pos.g.using_blast_it);

        // Declined at once: the skill stays unused, the pass state unset, so the next square
        // asks again.
        let mut c = fixed(PlayerAction::HailMaryPass, &[1, 5, 3]);
        c.pos.players[THROWER as usize].set_skills(skills(&[SkillId::BlastIt]));
        let mut e = Entry::new(StepId::MissedPass);
        assert_eq!(missed_pass::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert_eq!(missed_pass::command(&mut c, &mut e, &use_skill(SkillId::BlastIt, false), &mut Fx::new()), Flow::Continue);
        assert!(!c.pos.g.using_blast_it && !c.pos.acting.used_skills.has(SkillId::BlastIt));
        assert_eq!((c.pos.g.ball, c.dice.1), (Coord::new(11, 6), 2));
        assert_eq!(missed_pass::command(&mut c, &mut e, &use_skill(SkillId::BlastIt, false), &mut Fx::new()), Flow::Continue);
        assert_eq!(missed_pass::command(&mut c, &mut e, &use_skill(SkillId::BlastIt, false), &mut Fx::new()), Flow::Next);
        assert_eq!((c.pos.g.ball, c.dice.1), (Coord::new(12, 7), 3));

        // The pass state is new with the pass sequence.
        let mut e = Entry::new(StepId::InitPassing);
        c.pos.g.using_blast_it = true;
        let _ = crate::steps::init_passing::start(&mut c, &mut e, &mut Fx::new());
        assert!(!c.pos.g.using_blast_it);
    }

    /// The pass state is new with every pass sequence: `StepInitPassing` clears the flag.
    #[test]
    fn the_first_step_of_a_pass_sequence_clears_the_pass_skill_flag() {
        let mut c = game(PlayerAction::Pass);
        c.pos.g.pass_skill_used = true;
        let mut e = Entry::new(StepId::InitPassing);
        let _ = crate::steps::init_passing::start(&mut c, &mut e, &mut Fx::new());
        assert!(!c.pos.g.pass_skill_used);
    }

    /// step_missed_pass.rs: three scatter rolls from the target; a roll that leaves the pitch
    /// ends the scatter on the last square and marks the ball out of bounds.
    #[test]
    fn a_missed_pass_scatters_three_squares() {
        // 3 = east, three times.
        let mut c = fixed(PlayerAction::Pass, &[3, 3, 3]);
        let mut e = Entry::new(StepId::MissedPass);
        assert_eq!(missed_pass::start(&mut c, &mut e, &mut Fx::new()), Flow::Next);
        assert_eq!((c.pos.g.pass_coordinate, c.pos.g.ball, c.pos.g.ball_moving), (Coord::new(14, 7), Coord::new(14, 7), true));
        assert!(!c.pos.g.out_of_bounds);
        assert_eq!(c.dice.1, 3);

        let mut c = fixed(PlayerAction::Pass, &[3, 3]);
        c.pos.g.pass_coordinate = Coord::new(24, 7);
        assert_eq!(missed_pass::start(&mut c, &mut Entry::new(StepId::MissedPass), &mut Fx::new()), Flow::Next);
        assert_eq!((c.pos.g.pass_coordinate, c.pos.g.ball), (Coord::new(25, 7), Coord::new(25, 7)));
        assert!(c.pos.g.out_of_bounds);
        assert_eq!(c.dice.1, 2);
    }

    /// step_missed_pass.rs `bomb_sets_bomb_coordinate_not_ball`, `hail_mary_bomb_sets_bomb_coordinate`.
    #[test]
    fn a_missed_bomb_scatters_the_bomb() {
        for a in [PlayerAction::ThrowBomb, PlayerAction::HailMaryBomb] {
            let mut c = fixed(a, &[3, 3, 3]);
            assert_eq!(missed_pass::start(&mut c, &mut Entry::new(StepId::MissedPass), &mut Fx::new()), Flow::Next);
            assert_eq!((c.pos.g.bomb, c.pos.g.bomb_moving), (Coord::new(14, 7), true));
            assert_eq!((c.pos.g.ball, c.pos.g.ball_moving), (Coord::new(10, 7), false));
        }
    }

    /// step_intercept.rs: no thrower and no interceptor go to the failure label (the second
    /// with INTERCEPTOR_ID none); a player under the ruler is unported.
    #[test]
    fn a_pass_nobody_can_intercept_goes_to_the_failure_label() {
        let mut e = Entry::new(StepId::Intercept);
        assert_eq!(intercept::set_param(&mut e, &Param { key: ParamKey::GotoLabelOnFailure, v: Label::RESOLVE_PASS as i32 }), Recv::Pass);
        let mut c = game(PlayerAction::Pass);
        c.pos.g.pass_coordinate = Coord::new(16, 7);
        c.pos.board.set_coord(OPP, Coord::new(13, 12));
        c.pos.board.set_state(OPP, PState(STANDING));
        let mut fx = Box::new(Fx::new());
        assert_eq!(intercept::start(&mut c, &mut e, &mut fx), Flow::Goto(Label::RESOLVE_PASS));
        assert_eq!(published(&fx), vec![(ParamKey::InterceptorId, NO_PLAYER as i32)]);

        c.pos.board.set_coord(OPP, Coord::new(13, 7));
        // (a) A pass state without a result (StepPass always stores one).
        crate::entry::assert_impossible(Flow::Unported, || intercept::start(&mut c, &mut e, &mut Fx::new()));
        // Prone, he cannot intercept; nor behind the thrower.
        c.pos.board.set_state(OPP, PState(PRONE));
        assert_eq!(intercept::start(&mut c, &mut e, &mut Fx::new()), Flow::Goto(Label::RESOLVE_PASS));
        c.pos.board.set_state(OPP, PState(STANDING));
        c.pos.board.set_coord(OPP, Coord::new(8, 7));
        assert_eq!(intercept::start(&mut c, &mut e, &mut Fx::new()), Flow::Goto(Label::RESOLVE_PASS));

        c.pos.g.thrower = NO_SLOT;
        let mut fx = Box::new(Fx::new());
        assert_eq!(intercept::start(&mut c, &mut e, &mut fx), Flow::Goto(Label::RESOLVE_PASS));
        assert!(published(&fx).is_empty());
        assert_eq!(intercept::set_param(&mut e, &Param { key: ParamKey::InterceptorId, v: 4 }), Recv::Pass);
        assert_eq!(intercept::set_param(&mut e, &Param { key: ParamKey::InterceptorId, v: NO_PLAYER as i32 }), Recv::Pass);
        assert_eq!(e.p[1..], [0; 5]);
        assert_eq!(c.dice.calls, 0);
    }

    /// A pass along row 7 with one opponent (AG 3+) under the ruler, the pass state holding
    /// `result`.
    fn intercept_rig(dice: &'static [i32], result: u8) -> (Ctx<Fixed>, Entry) {
        let mut c = fixed(PlayerAction::Pass, dice);
        c.pos.g.pass_coordinate = Coord::new(16, 7);
        c.pos.board.set_coord(OPP, Coord::new(13, 7));
        c.pos.board.set_state(OPP, PState(STANDING));
        c.pos.players[OPP as usize].stats[stat::AG] = 3;
        c.pos.g.pass_result = result;
        c.pos.g.turn_mode = TurnMode::Regular;
        let mut e = Entry::new(StepId::Intercept);
        assert_eq!(intercept::set_param(&mut e, &Param { key: ParamKey::GotoLabelOnFailure, v: Label::RESOLVE_PASS as i32 }), Recv::Pass);
        (c, e)
    }

    /// step_intercept.rs `interception_dialog_switches_to_interception_mode`,
    /// `decline_interception_goes_to_failure`, `a_re_pushed_step_re_asks_for_the_interceptor_
    /// only_in_bb2016` (the answer lives in the pass state), `intercept_failure_emits_
    /// interception_roll_report` (a failed roll goes to the failure label).
    #[test]
    fn the_interception_question_its_answers_and_a_failed_roll() {
        use crate::state::pass_result;
        let none = vec![(ParamKey::InterceptorId, NO_PLAYER as i32)];
        // Nobody: no die, the turn mode is back.
        for refuse in [Action::new(act::INTERCEPT, 0, 0), Action::new(act::SELECT_NONE, 0, 0)] {
            let (mut c, mut e) = intercept_rig(&[], pass_result::INACCURATE);
            assert_eq!(intercept::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
            assert_eq!((c.pos.g.turn_mode, c.pos.g.pass_old_turn_mode), (TurnMode::Interception, Some(TurnMode::Regular)));
            assert_eq!((c.pos.g.last_turn_mode, c.pos.g.interceptor_chosen, e.p[1..] == [0; 5]), (Some(TurnMode::Regular), false, true));
            let mut fx = Box::new(Fx::new());
            assert_eq!(intercept::command(&mut c, &mut e, &refuse, &mut fx), Flow::Goto(Label::RESOLVE_PASS));
            assert_eq!(published(&fx), none);
            assert_eq!((c.pos.g.turn_mode, c.pos.g.interceptor, c.pos.g.interceptor_chosen, c.dice.1), (TurnMode::Regular, NO_SLOT, true, 0));
            // The question is not asked twice a pass.
            assert_eq!(intercept::command(&mut c, &mut e, &refuse, &mut Fx::new()), Flow::Unported);
            assert_eq!(intercept::start(&mut c, &mut e, &mut Fx::new()), Flow::Goto(Label::RESOLVE_PASS));
        }
        // The first player who can, or the named one: AG 3 + 2 for the inaccurate pass, a 4
        // fails.
        for accept in [Action::new(act::INTERCEPT, 1, 0), Action::new(act::SELECT_PLAYER, OPP as i16, 0)] {
            let (mut c, mut e) = intercept_rig(&[4], pass_result::INACCURATE);
            assert_eq!(intercept::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
            let mut fx = Box::new(Fx::new());
            assert_eq!(intercept::command(&mut c, &mut e, &accept, &mut fx), Flow::Goto(Label::RESOLVE_PASS));
            assert_eq!(published(&fx), none);
            assert_eq!((c.pos.g.turn_mode, c.pos.g.interceptor, c.pos.g.ball_moving, c.dice.1), (TurnMode::Regular, OPP, false, 1));
        }
        // `successful_interception_publishes_interceptor_id`: a 5 succeeds; the ball stops, the
        // turn mode is back, INTERCEPTOR_ID and INTERCEPTION_SUCCESSFUL, the next step.
        let (mut c, mut e) = intercept_rig(&[5], pass_result::INACCURATE);
        c.pos.g.ball_moving = true;
        assert_eq!(intercept::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        let mut fx = Box::new(Fx::new());
        assert_eq!(intercept::command(&mut c, &mut e, &Action::new(act::INTERCEPT, 1, 0), &mut fx), Flow::Next);
        assert_eq!(published(&fx), vec![(ParamKey::InterceptorId, OPP as i32), (ParamKey::InterceptionSuccessful, 1)]);
        assert_eq!((c.pos.g.turn_mode, c.pos.g.interceptor, c.pos.g.ball_moving, c.dice.1), (TurnMode::Regular, OPP, false, 1));
        // `yoink_is_offered_used_once_and_marked_used`, the half without the skill named: a
        // candidate who intercepts easily is asked as anyone; a bare accept rolls as usual (the 4
        // fails, no flat 2+) and leaves his skill unused.
        let (mut c, mut e) = intercept_rig(&[4], pass_result::INACCURATE);
        c.pos.players[OPP as usize].set_skills(skills(&[SkillId::Yoink]));
        assert!(c.pos.players[OPP as usize].has_prop(prop::CAN_INTERCEPT_EASILY));
        assert_eq!(intercept::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert_eq!(c.pos.g.turn_mode, TurnMode::Interception);
        assert_eq!(intercept::command(&mut c, &mut e, &Action::new(act::INTERCEPT, 1, 0), &mut Fx::new()), Flow::Goto(Label::RESOLVE_PASS));
        assert!(!c.pos.used[OPP as usize].has(SkillId::Yoink));
        // The accurate pass is +3: the 5 fails. A fumbled one has no modifier: a 2 fails.
        for (result, die) in [(pass_result::ACCURATE, &[5][..]), (pass_result::FUMBLE, &[2][..])] {
            let die: &'static [i32] = if die[0] == 5 { &[5] } else { &[2] };
            let (mut c, mut e) = intercept_rig(die, result);
            assert_eq!(intercept::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
            assert_eq!(intercept::command(&mut c, &mut e, &Action::new(act::INTERCEPT, 1, 0), &mut Fx::new()), Flow::Goto(Label::RESOLVE_PASS));
        }
        // A failure with something to offer, a player who is not under the ruler, another
        // command, a pass state without a result, a step that holds a kept die.
        let (mut c, mut e) = intercept_rig(&[1], pass_result::INACCURATE);
        c.pos.players[OPP as usize].set_skills(skills(&[SkillId::ConsummateProfessional]));
        assert_eq!(intercept::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert_eq!(intercept::command(&mut c, &mut e, &Action::new(act::SELECT_PLAYER, MATE as i16, 0), &mut Fx::new()), Flow::Unported);
        assert_eq!(intercept::command(&mut c, &mut e, &Action::new(act::END_TURN, 0, 0), &mut Fx::new()), Flow::Unported);
        assert_eq!((c.pos.g.interceptor_chosen, c.dice.1), (false, 0));
        // Consummate Professional is refused at entry.
        crate::entry::assert_refused_at_entry(Flow::Unported, || {
            intercept::command(&mut c, &mut e, &Action::new(act::INTERCEPT, 1, 0), &mut Fx::new())
        });
        assert_eq!(c.dice.1, 1);
        // `offerRescue` with Pro (util_server_re_roll.rs `re_roll_properties`: listed only when
        // `is_pro_re_roll_available`, never for a player who is not the acting one): the
        // opponent's failed roll stands.
        let (mut c, mut e) = intercept_rig(&[1], pass_result::INACCURATE);
        c.pos.players[OPP as usize].set_skills(skills(&[SkillId::Pro]));
        assert_eq!(intercept::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        let mut fx = Box::new(Fx::new());
        assert_eq!(intercept::command(&mut c, &mut e, &Action::new(act::INTERCEPT, 1, 0), &mut fx), Flow::Goto(Label::RESOLVE_PASS));
        assert_eq!(published(&fx), none);
        assert_eq!(c.dice.1, 1);
        let (mut c, mut e) = intercept_rig(&[], pass_result::NONE);
        crate::entry::assert_impossible(Flow::Unported, || intercept::start(&mut c, &mut e, &mut Fx::new()));
    }

    /// step_intercept.rs `yoink_is_offered_used_once_and_marked_used` (the half with the skill
    /// named): CLIENT_INTERCEPTOR_CHOICE with Yoink! rolls the flat 2+ (a 2 intercepts the
    /// accurate pass whose +3 would fail it) and marks Yoink! used in his own set; a second
    /// answer with the used skill rolls as usual (a 2 fails) and marks it again. An answer naming
    /// a player who cannot intercept is not held.
    #[test]
    fn an_answer_naming_yoink_intercepts_on_a_two() {
        use crate::state::pass_result;
        let yoink = Action::new(act::INTERCEPT_WITH_SKILL, OPP as i16, SkillId::Yoink as i16);
        let (mut c, mut e) = intercept_rig(&[2], pass_result::ACCURATE);
        // (m37 r10) Without the skill the dialog names none (the legal list offers no named
        // answer).
        assert_eq!(intercept::dialog_skill(&c.pos, c.pos.g.thrower), None);
        c.pos.players[OPP as usize].set_skills(skills(&[SkillId::Yoink]));
        c.pos.g.ball_moving = true;
        assert_eq!(intercept::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        // (m37 r10) The dialog names his unused Yoink! (step_intercept.rs :700-712
        // `foundSkill`), so the legal list offers the answer naming it (star oracle: four agent
        // misses).
        assert_eq!(intercept::dialog_skill(&c.pos, c.pos.g.thrower), Some(SkillId::Yoink));
        let mut fx = Box::new(Fx::new());
        assert_eq!(intercept::command(&mut c, &mut e, &yoink, &mut fx), Flow::Next);
        assert_eq!(published(&fx), vec![(ParamKey::InterceptorId, OPP as i32), (ParamKey::InterceptionSuccessful, 1)]);
        assert_eq!(e.p[intercept::SKILL], SkillId::Yoink as i16 + 1);
        assert!(c.pos.used[OPP as usize].has(SkillId::Yoink));
        assert_eq!((c.pos.g.ball_moving, c.dice.1), (false, 1));
        // Used: AG 3 + 3 for the accurate pass, the 2 fails; the skill stays marked.
        let (mut c, mut e) = intercept_rig(&[2], pass_result::ACCURATE);
        c.pos.players[OPP as usize].set_skills(skills(&[SkillId::Yoink]));
        c.pos.used[OPP as usize].insert(SkillId::Yoink);
        assert_eq!(intercept::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        let mut fx = Box::new(Fx::new());
        assert_eq!(intercept::command(&mut c, &mut e, &yoink, &mut fx), Flow::Goto(Label::RESOLVE_PASS));
        assert_eq!(published(&fx), vec![(ParamKey::InterceptorId, NO_PLAYER as i32)]);
        assert!(c.pos.used[OPP as usize].has(SkillId::Yoink));
        let (mut c, mut e) = intercept_rig(&[], pass_result::ACCURATE);
        assert_eq!(intercept::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        let named = Action::new(act::INTERCEPT_WITH_SKILL, MATE as i16, SkillId::Yoink as i16);
        assert_eq!(intercept::command(&mut c, &mut e, &named, &mut Fx::new()), Flow::Unported);
    }

    /// step_intercept.rs `failed_interception_offers_the_interceptors_single_die_reroll`: an
    /// opponent's failed roll with Thinking Man's Troll unused raises the dialog with the skill
    /// (no team re-roll for him); the bare accept uses the skill (`offered_re_roll_skill`):
    /// marked used, the die is rolled again (a 5 intercepts). Without the skill nothing is
    /// offered.
    #[test]
    fn a_thinking_mans_troll_interceptor_is_offered_his_skill() {
        use crate::state::pass_result;
        let (mut c, mut e) = intercept_rig(&[1, 5], pass_result::INACCURATE);
        c.pos.players[OPP as usize].set_skills(skills(&[SkillId::ThinkingMansTroll]));
        c.pos.g.ball_moving = true;
        assert_eq!(intercept::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert_eq!(intercept::command(&mut c, &mut e, &Action::new(act::INTERCEPT, 1, 0), &mut Fx::new()), Flow::Continue);
        assert_eq!(e.p[intercept::STATE] & 3, 2);
        let mut fx = Box::new(Fx::new());
        assert_eq!(intercept::command(&mut c, &mut e, &Action::new(act::USE_RE_ROLL, 0, 0), &mut fx), Flow::Next);
        assert_eq!(published(&fx), vec![(ParamKey::InterceptorId, OPP as i32), (ParamKey::InterceptionSuccessful, 1)]);
        assert!(c.pos.used[OPP as usize].has(SkillId::ThinkingMansTroll));
        assert_eq!((c.dice.1, c.pos.g.named_re_roll), (2, reroll::named::NONE));
        // Used already: no offer, the failure stands.
        let (mut c, mut e) = intercept_rig(&[1], pass_result::INACCURATE);
        c.pos.players[OPP as usize].set_skills(skills(&[SkillId::ThinkingMansTroll]));
        c.pos.used[OPP as usize].insert(SkillId::ThinkingMansTroll);
        assert_eq!(intercept::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert_eq!(intercept::command(&mut c, &mut e, &Action::new(act::INTERCEPT, 1, 0), &mut Fx::new()), Flow::Goto(Label::RESOLVE_PASS));
    }

    /// step_intercept.rs `intercept_1121` / `offerRescue`, `handle_command` (1121
    /// CLIENT_USE_RE_ROLL) and `execute_step` :218-226 (no engine test of its own;
    /// `failed_interception_offers_the_interceptors_single_die_reroll` checks only "no skill,
    /// no offer" for an opponent) and util_server_re_roll.rs `re_roll_properties` (the team
    /// re-roll only for a player of the playing team): the interceptor of a dump-off is on the
    /// playing team and is offered the team re-roll once; a decline is no interception, an
    /// accept spends the re-roll and rolls again; the second failure is not offered again.
    #[test]
    fn a_dump_off_interceptor_is_offered_the_team_re_roll() {
        use crate::state::pass_result;
        let rig = |dice: &'static [i32]| {
            let (mut c, mut e) = intercept_rig(dice, pass_result::INACCURATE);
            c.pos.board.set_coord(THROWER, Coord::new(3, 3));
            c.pos.board.set_coord(OPP, Coord::new(10, 7));
            c.pos.board.set_coord(MATE, Coord::new(13, 7));
            c.pos.board.set_state(MATE, PState(STANDING));
            c.pos.players[MATE as usize].stats[stat::AG] = 3;
            c.pos.g.thrower = OPP;
            c.pos.g.thrower_action = Some(PlayerAction::DumpOff);
            c.pos.g.turn_mode = TurnMode::DumpOff;
            c.pos.turn[!c.pos.g.home_playing as usize].rerolls = 1;
            assert_eq!(intercept::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
            // AG 3 + 2: a 4 fails, the dialog waits in the interception turn mode.
            assert_eq!(intercept::command(&mut c, &mut e, &Action::new(act::INTERCEPT, 1, 0), &mut Fx::new()), Flow::Continue);
            assert_eq!(c.pos.g.interceptor, MATE);
            assert_eq!(e.p[intercept::ROLL], 4);
            assert_eq!(reroll::action_of(e.p[intercept::STATE], intercept::RR_SHIFT), reroll::action::INTERCEPTION);
            assert_eq!(reroll::source_of(e.p[intercept::STATE], intercept::RR_SHIFT), reroll::source::TEAM);
            assert_eq!((e.p[intercept::STATE] & 3, c.pos.g.turn_mode), (2, TurnMode::Interception));
            (c, e)
        };
        let none = vec![(ParamKey::InterceptorId, NO_PLAYER as i32)];
        // Declined: nobody intercepts, nothing spent, no die.
        let (mut c, mut e) = rig(&[4]);
        let mut fx = Box::new(Fx::new());
        assert_eq!(intercept::command(&mut c, &mut e, &Action::new(act::DECLINE_RE_ROLL, 0, 0), &mut fx), Flow::Goto(Label::RESOLVE_PASS));
        assert_eq!(published(&fx), none);
        assert_eq!((c.pos.turn[!c.pos.g.home_playing as usize].rerolls, c.dice.1, c.pos.g.turn_mode), (1, 1, TurnMode::DumpOff));
        // Accepted: the re-roll is spent and a 5 intercepts.
        let (mut c, mut e) = rig(&[4, 5]);
        let mut fx = Box::new(Fx::new());
        assert_eq!(intercept::command(&mut c, &mut e, &Action::new(act::USE_RE_ROLL, 0, 0), &mut fx), Flow::Next);
        assert_eq!(published(&fx), vec![(ParamKey::InterceptorId, MATE as i32), (ParamKey::InterceptionSuccessful, 1)]);
        assert_eq!((c.pos.turn[!c.pos.g.home_playing as usize].rerolls, c.dice.1, e.p[intercept::STATE] & 3), (0, 2, 1));
        // Accepted, a second 4: the failure stands.
        let (mut c, mut e) = rig(&[4, 4]);
        assert_eq!(intercept::command(&mut c, &mut e, &Action::new(act::USE_RE_ROLL, 0, 0), &mut Fx::new()), Flow::Goto(Label::RESOLVE_PASS));
        // Another command is not an answer.
        let (mut c, mut e) = rig(&[4]);
        assert_eq!(intercept::command(&mut c, &mut e, &Action::new(act::END_TURN, 0, 0), &mut Fx::new()), Flow::Unported);
    }

    /// engine: step_intercept.rs::a_player_who_cannot_catch_is_not_an_interceptor: a No Hands
    /// opponent under the ruler is no interceptor (nobody: the failure label); an ordinary
    /// opponent beside him still is one (the question is asked).
    #[test]
    fn a_player_who_cannot_catch_is_not_an_interceptor() {
        use crate::state::pass_result;
        let (mut c, mut e) = intercept_rig(&[], pass_result::INACCURATE);
        c.pos.players[OPP as usize].set_skills(skills(&[SkillId::NoHands]));
        assert!(c.pos.players[OPP as usize].has_prop(prop::PREVENT_CATCH));
        let mut fx = Box::new(Fx::new());
        assert_eq!(intercept::start(&mut c, &mut e, &mut fx), Flow::Goto(Label::RESOLVE_PASS));
        assert_eq!(published(&fx), vec![(ParamKey::InterceptorId, NO_PLAYER as i32)]);
        c.pos.board.set_coord(OPP + 1, Coord::new(14, 7));
        c.pos.board.set_state(OPP + 1, PState(STANDING));
        assert_eq!(intercept::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert_eq!(intercept::command(&mut c, &mut e, &Action::new(act::SELECT_PLAYER, OPP as i16, 0), &mut Fx::new()), Flow::Unported);
    }

    /// step_intercept.rs `a_bb2025_cloud_burster_thrower_has_no_interceptors_but_a_bb2020_one_does`
    /// (the bb2025 half): nobody may intercept a Cloud Burster's pass but a player with a skill
    /// that cancels it (Very Long Legs); `dump_off_interceptors_are_the_throwers_opponents`:
    /// the blocked defender's dump-off is intercepted by the blocker's team.
    #[test]
    fn who_may_intercept_cloud_burster_and_a_dump_off() {
        use crate::state::pass_result;
        let (mut c, mut e) = intercept_rig(&[], pass_result::INACCURATE);
        c.pos.players[THROWER as usize].set_skills(skills(&[SkillId::CloudBurster]));
        assert!(c.pos.players[THROWER as usize].has_prop(prop::PASSES_ARE_NOT_INTERCEPTED));
        assert_eq!(intercept::start(&mut c, &mut e, &mut Fx::new()), Flow::Goto(Label::RESOLVE_PASS));
        c.pos.players[OPP as usize].set_skills(skills(&[SkillId::VeryLongLegs]));
        assert!(c.pos.players[OPP as usize].has_prop(prop::CANCELS_PASSES_ARE_NOT_INTERCEPTED));
        assert_eq!(intercept::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        // The dump-off: the thrower (away) is not the acting player (home).
        let (mut c, mut e) = intercept_rig(&[], pass_result::INACCURATE);
        c.pos.board.set_coord(THROWER, Coord::new(3, 3));
        c.pos.board.set_coord(OPP, Coord::new(10, 7));
        c.pos.board.set_coord(MATE, Coord::new(13, 7));
        c.pos.g.thrower = OPP;
        c.pos.g.thrower_action = Some(PlayerAction::DumpOff);
        c.pos.g.turn_mode = TurnMode::DumpOff;
        assert_eq!(intercept::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert_eq!((c.pos.g.turn_mode, c.pos.g.pass_old_turn_mode), (TurnMode::Interception, Some(TurnMode::DumpOff)));
        assert_eq!(intercept::command(&mut c, &mut e, &Action::new(act::INTERCEPT, 0, 0), &mut Fx::new()), Flow::Goto(Label::RESOLVE_PASS));
        assert_eq!(c.pos.g.turn_mode, TurnMode::DumpOff);
    }

    /// `InterceptionModifierFactory` (bb2025 collection, skill modifiers).
    #[test]
    fn the_interception_modifiers() {
        use crate::state::pass_result;
        let (mut c, _) = intercept_rig(&[], pass_result::FUMBLE);
        assert_eq!(intercept::modifiers(&c.pos, OPP), 0);
        c.pos.g.pass_result = pass_result::ACCURATE;
        assert_eq!(intercept::modifiers(&c.pos, OPP), 3);
        c.pos.g.pass_result = pass_result::INACCURATE;
        assert_eq!(intercept::modifiers(&c.pos, OPP), 2);
        c.pos.g.weather = crate::enums::Weather::PouringRain;
        assert_eq!(intercept::modifiers(&c.pos, OPP), 3);
        // A tackle zone of the thrower's side on the interceptor.
        c.pos.board.set_coord(MATE, Coord::new(12, 7));
        assert_eq!(intercept::modifiers(&c.pos, OPP), 4);
        c.pos.players[OPP as usize].set_skills(skills(&[SkillId::ExtraArms, SkillId::VeryLongLegs]));
        assert_eq!(intercept::modifiers(&c.pos, OPP), 1);
        c.pos.players[OPP as usize].set_skills(skills(&[SkillId::NervesOfSteel]));
        assert_eq!(
            intercept::modifiers(&c.pos, OPP),
            if c.pos.players[OPP as usize].has_prop(prop::IGNORE_TACKLEZONES_WHEN_CATCHING) { 3 } else { 4 }
        );
    }

    /// The pass step makes the pass state's result and a new interception state.
    #[test]
    fn the_pass_step_keeps_its_result_in_the_pass_state() {
        use crate::state::pass_result;
        for (die, want) in [(&[6][..], pass_result::ACCURATE), (&[2][..], pass_result::INACCURATE), (&[1][..], pass_result::FUMBLE)] {
            let die: &'static [i32] = match die[0] {
                6 => &[6],
                2 => &[2],
                _ => &[1],
            };
            let mut c = fixed(PlayerAction::Pass, die);
            c.pos.g.interceptor = OPP;
            c.pos.g.interceptor_chosen = true;
            c.pos.g.pass_old_turn_mode = Some(TurnMode::Regular);
            let _ = pass::start(&mut c, &mut pass_step(), &mut Fx::new());
            assert_eq!(c.pos.g.pass_result, want);
            assert_eq!((c.pos.g.interceptor, c.pos.g.interceptor_chosen, c.pos.g.pass_old_turn_mode), (NO_SLOT, false, None));
        }
        let mut c = thrower_with(&[SkillId::SafePass], &[1]);
        let mut e = pass_step();
        let _ = pass::start(&mut c, &mut e, &mut Fx::new());
        assert_eq!(c.pos.g.pass_result, pass_result::SAVED_FUMBLE);
        c.pos.g.interceptor_chosen = true;
        let _ = pass::command(&mut c, &mut e, &use_skill(SkillId::SafePass, false), &mut Fx::new());
        assert_eq!((c.pos.g.pass_result, c.pos.g.interceptor_chosen), (pass_result::FUMBLE, true));
        // Out of range: a fumble.
        let mut c = fixed(PlayerAction::Pass, &[]);
        c.pos.g.pass_coordinate = Coord::new(25, 0);
        let _ = pass::start(&mut c, &mut pass_step(), &mut Fx::new());
        assert_eq!(c.pos.g.pass_result, pass_result::FUMBLE);
        // The first step of the sequence clears the pass state.
        let mut c = game(PlayerAction::Pass);
        c.pos.g.pass_result = pass_result::FUMBLE;
        c.pos.g.interceptor_chosen = true;
        let _ = crate::steps::init_passing::start(&mut c, &mut Entry::new(StepId::InitPassing), &mut Fx::new());
        assert_eq!((c.pos.g.pass_result, c.pos.g.interceptor_chosen), (pass_result::NONE, false));
    }

    fn resolve(c: &mut Ctx<SeededDice>, accurate: bool, catcher: Slot) -> (Flow, Vec<(ParamKey, i32)>) {
        let mut e = Entry::new(StepId::ResolvePass);
        assert_eq!(resolve_pass::set_param(&mut e, &Param { key: ParamKey::PassAccurate, v: accurate as i32 }), Recv::Pass);
        let v = if catcher == NO_SLOT { NO_PLAYER as i32 } else { catcher as i32 };
        assert_eq!(resolve_pass::set_param(&mut e, &Param { key: ParamKey::CatcherId, v }), Recv::Pass);
        assert_eq!(e.p, [0; 6]);
        let mut fx = Box::new(Fx::new());
        let flow = resolve_pass::start(c, &mut e, &mut fx);
        assert_eq!(c.dice.calls, 0);
        (flow, published(&fx))
    }

    /// step_resolve_pass.rs: the accurate pass to a catcher with tackle zones, to one without,
    /// to an empty square; the missed pass in bounds; the pass out of bounds.
    #[test]
    fn the_pass_is_resolved_into_a_catch_mode() {
        let accurate = (ParamKey::CatchScatterThrowInMode, (mode::CATCH_ACCURATE_PASS - 1) as i32);
        let missed = (ParamKey::CatchScatterThrowInMode, (mode::CATCH_MISSED_PASS - 1) as i32);
        let empty = (ParamKey::CatchScatterThrowInMode, (mode::CATCH_ACCURATE_PASS_EMPTY_SQUARE - 1) as i32);
        // The catcher the step was given, and the player on the target when it was given none.
        for held in [MATE, NO_SLOT] {
            let mut c = game(PlayerAction::Pass);
            assert_eq!(resolve(&mut c, true, held), (Flow::Next, vec![(ParamKey::PassAccurate, 1), accurate]));
        }
        let mut c = game(PlayerAction::Pass);
        c.pos.board.set_state(MATE, PState(PRONE));
        assert_eq!(resolve(&mut c, true, MATE), (Flow::Next, vec![missed, (ParamKey::PassAccurate, 0)]));
        assert_eq!(c.pos.g.ball, Coord::new(11, 7));

        let mut c = game(PlayerAction::Pass);
        c.pos.g.pass_coordinate = Coord::new(12, 9);
        assert_eq!(resolve(&mut c, true, NO_SLOT), (Flow::Next, vec![empty, (ParamKey::PassAccurate, 0)]));
        assert_eq!(c.pos.g.ball, Coord::new(12, 9));

        let mut c = game(PlayerAction::Pass);
        c.pos.g.pass_coordinate = Coord::new(12, 9);
        assert_eq!(resolve(&mut c, false, NO_SLOT), (Flow::Next, vec![missed, (ParamKey::PassAccurate, 0)]));
        assert_eq!((c.pos.g.ball, c.pos.g.ball_moving), (Coord::new(12, 9), true));

        // `missed_pass_out_of_bounds_publishes_throw_in_not_catch_missed_pass`: the throw-in
        // from the pass coordinate; the ball stays where it is, moving.
        let mut c = game(PlayerAction::Pass);
        c.pos.g.out_of_bounds = true;
        c.pos.g.pass_coordinate = Coord::new(12, 0);
        let ball = c.pos.g.ball;
        let throw_in = (ParamKey::CatchScatterThrowInMode, (mode::THROW_IN - 1) as i32);
        assert_eq!(
            resolve(&mut c, false, NO_SLOT),
            (Flow::Next, vec![throw_in, (ParamKey::ThrowInCoordinate, Coord::new(12, 0).pack() as i32), (ParamKey::PassAccurate, 0)])
        );
        assert_eq!((c.pos.g.ball, c.pos.g.ball_moving), (ball, true));

        // `accurate_bomb_with_catcher_publishes_catch_accurate_bomb` (no PASS_ACCURATE),
        // `an_inaccurate_bomb_lands_as_a_missed_bomb_from_the_switch_on`,
        // `missed_bomb_out_of_bounds_clears_bomb_coordinate_and_publishes_bomb_out_of_bounds`.
        let mode_of = |m: i16| (ParamKey::CatchScatterThrowInMode, (m - 1) as i32);
        let taken_back = (ParamKey::PassAccurate, 0);
        let mut c = game(PlayerAction::ThrowBomb);
        assert_eq!(resolve(&mut c, true, MATE), (Flow::Next, vec![mode_of(mode::CATCH_ACCURATE_BOMB), taken_back]));
        let mut c = game(PlayerAction::ThrowBomb);
        c.pos.board.set_state(MATE, PState(PRONE));
        assert_eq!(resolve(&mut c, true, MATE), (Flow::Next, vec![mode_of(mode::CATCH_MISSED_BOMB), taken_back]));
        assert_eq!(c.pos.g.bomb, Coord::new(11, 7));
        let mut c = game(PlayerAction::ThrowBomb);
        c.pos.g.pass_coordinate = Coord::new(12, 9);
        assert_eq!(resolve(&mut c, true, NO_SLOT), (Flow::Next, vec![mode_of(mode::CATCH_ACCURATE_BOMB_EMPTY_SQUARE), taken_back]));
        assert_eq!(c.pos.g.bomb, Coord::new(12, 9));
        let mut c = game(PlayerAction::ThrowBomb);
        c.pos.g.pass_coordinate = Coord::new(12, 9);
        assert_eq!(resolve(&mut c, false, NO_SLOT), (Flow::Next, vec![mode_of(mode::CATCH_MISSED_BOMB), taken_back]));
        assert_eq!((c.pos.g.bomb, c.pos.g.bomb_moving, c.pos.g.ball), (Coord::new(12, 9), true, Coord::new(10, 7)));
        let mut c = game(PlayerAction::ThrowBomb);
        c.pos.g.out_of_bounds = true;
        c.pos.g.bomb = Coord::new(12, 9);
        assert_eq!(resolve(&mut c, false, NO_SLOT), (Flow::Next, vec![(ParamKey::BombOutOfBounds, 1), taken_back]));
        assert_eq!(c.pos.g.bomb, Coord::NONE);
        // `intercepted_pass_moves_ball_to_interceptor`: the ball to the interceptor's square, no
        // catch mode, PASS_ACCURATE taken back.
        let mut c = game(PlayerAction::Pass);
        c.pos.board.set_coord(OPP, Coord::new(13, 7));
        let mut e = Entry::new(StepId::ResolvePass);
        assert_eq!(resolve_pass::set_param(&mut e, &Param { key: ParamKey::InterceptorId, v: OPP as i32 }), Recv::Pass);
        assert_eq!(resolve_pass::set_param(&mut e, &Param { key: ParamKey::InterceptionSuccessful, v: 1 }), Recv::Pass);
        let mut fx = Box::new(Fx::new());
        assert_eq!(resolve_pass::start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!(published(&fx), vec![(ParamKey::PassAccurate, 0)]);
        assert_eq!(c.pos.g.ball, Coord::new(13, 7));
        // `a_stale_interceptor_id_without_a_success_flag_does_not_move_the_ball`.
        let mut c = game(PlayerAction::Pass);
        c.pos.board.set_coord(OPP, Coord::new(13, 7));
        let mut e = Entry::new(StepId::ResolvePass);
        assert_eq!(resolve_pass::set_param(&mut e, &Param { key: ParamKey::InterceptorId, v: OPP as i32 }), Recv::Pass);
        assert_eq!(resolve_pass::set_param(&mut e, &Param { key: ParamKey::InterceptionSuccessful, v: 0 }), Recv::Pass);
        let mut fx = Box::new(Fx::new());
        assert_eq!(resolve_pass::start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_ne!(c.pos.g.ball, c.pos.board.coord(OPP));
        crate::entry::assert_impossible(Recv::Unknown, || resolve_pass::set_param(&mut e, &Param { key: ParamKey::InterceptorId, v: 999 }));
    }

    /// step_pass.rs `a_dump_off_re_roll_never_resolves_the_blockers_pass_skill_at_head`: the
    /// blocked defender's failed dump-off asks nothing (the blocker's Pass is not his, the team
    /// re-roll is not his and DUMP_OFF prohibits it). m37 round 9: his own Pass raises the
    /// question (`pass_skill_offer` of the thrower), and a use re-rolls for him
    /// (`use_reroll(.., thrower)`); declined, the roll stands and nothing more is asked.
    #[test]
    fn a_failed_dump_off_is_offered_nothing() {
        for (own_pass, use_it) in [(false, false), (true, true), (true, false)] {
            let mut c = fixed(PlayerAction::Block, &[2, 6]);
            c.pos.players[THROWER as usize].set_skills(skills(&[SkillId::Pass]));
            c.pos.board.set_coord(OPP, Coord::new(14, 7));
            c.pos.board.set_state(OPP, PState(STANDING));
            c.pos.players[OPP as usize].stats[stat::PA] = 3;
            if own_pass {
                c.pos.players[OPP as usize].set_skills(skills(&[SkillId::Pass]));
            }
            c.pos.g.home_playing = true;
            c.pos.g.thrower = OPP;
            c.pos.g.thrower_action = Some(PlayerAction::DumpOff);
            c.pos.g.turn_mode = TurnMode::DumpOff;
            c.pos.g.pass_coordinate = Coord::new(16, 7);
            let mut e = pass_step();
            let flow = pass::start(&mut c, &mut e, &mut Fx::new());
            assert_eq!(c.dice.1, 1);
            if own_pass {
                assert_eq!(flow, Flow::Continue);
                assert!(c.pos.g.pass_skill_used);
                let answer = Action::new(act::USE_SKILL, use_it as i16, SkillId::Pass as i16);
                let flow = pass::command(&mut c, &mut e, &answer, &mut Fx::new());
                if use_it {
                    // The second die, a 6: accurate.
                    assert_eq!(c.dice.1, 2);
                    assert_eq!(c.pos.g.pass_result, crate::state::pass_result::ACCURATE, "{flow:?}");
                } else {
                    assert_eq!(c.dice.1, 1);
                    assert!(matches!(flow, Flow::Next | Flow::Goto(Label::MISSED_PASS)), "{flow:?}");
                    assert_ne!(c.pos.g.pass_result, crate::state::pass_result::ACCURATE);
                }
            } else {
                assert!(matches!(flow, Flow::Next | Flow::Goto(Label::MISSED_PASS)), "{flow:?}");
                assert_ne!(c.pos.g.pass_result, crate::state::pass_result::ACCURATE);
            }
        }
    }

    /// (m37 r13) The legal list at that offer: the thrower's coach decides, and the accept
    /// naming his single-die skill is listed (and accepted), as are the bare accept and the
    /// decline.
    #[test]
    fn a_failed_dump_off_lists_the_throwers_single_die_skill() {
        use crate::legal::{decode, legal, prompt, trial, LegalBuf, Scratch, Status, Trial};
        let mut c = fixed(PlayerAction::Block, &[2, 6]);
        c.pos.board.set_coord(OPP, Coord::new(14, 7));
        c.pos.board.set_state(OPP, PState(STANDING));
        c.pos.players[OPP as usize].stats[stat::PA] = 3;
        c.pos.players[OPP as usize].set_skills(skills(&[SkillId::HalflingLuck]));
        c.pos.players[OPP as usize].star = true;
        c.pos.g.home_playing = true;
        c.pos.g.thrower = OPP;
        c.pos.g.thrower_action = Some(PlayerAction::DumpOff);
        c.pos.g.turn_mode = TurnMode::DumpOff;
        c.pos.g.pass_coordinate = Coord::new(16, 7);
        let mut e = pass_step();
        assert_eq!(pass::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        let m = crate::machine::Machine::at_decision(crate::stack::Stack::new(), e);
        assert!(!prompt::decider(&m, &c.pos), "the thrower's coach (away) decides");
        let mut buf = Box::new(LegalBuf::new());
        let mut s = Box::new(Scratch::new());
        assert_eq!(legal(&m, &c, &mut buf, &mut s), Status::Listed);
        let list: Vec<Action> = buf.as_slice().iter().map(|&k| decode(k, &buf)).collect();
        let named = Action::new(act::USE_RE_ROLL, reroll::named::skill(SkillId::HalflingLuck) as i16, 0);
        for a in [named, Action::new(act::USE_RE_ROLL, 0, 0), Action::new(act::DECLINE_RE_ROLL, 0, 0)] {
            assert!(list.contains(&a), "{a:?} in {list:?}");
        }
        assert_eq!(trial(&m, &c, named, &mut Scratch::new()), Trial::Accepted);
    }

    /// m37 round 10: the dump-off thrower's unused single-die skill (a star's Halfling Luck) is
    /// offered for him (`ask_for_reroll_if_available_for(thrower, PASS)`, recorded "TRR"): an
    /// accept naming the skill re-rolls for him and marks it used; a bare accept finds no team
    /// re-roll of his and the pass stands; a decline stands.
    #[test]
    fn a_failed_dump_off_offers_the_throwers_single_die_skill() {
        for answer in [0u8, 1, 2] {
            let mut c = fixed(PlayerAction::Block, &[2, 6]);
            c.pos.board.set_coord(OPP, Coord::new(14, 7));
            c.pos.board.set_state(OPP, PState(STANDING));
            c.pos.players[OPP as usize].stats[stat::PA] = 3;
            c.pos.players[OPP as usize].set_skills(skills(&[SkillId::HalflingLuck]));
            c.pos.players[OPP as usize].star = true;
            c.pos.g.home_playing = true;
            c.pos.g.thrower = OPP;
            c.pos.g.thrower_action = Some(PlayerAction::DumpOff);
            c.pos.g.turn_mode = TurnMode::DumpOff;
            c.pos.g.pass_coordinate = Coord::new(16, 7);
            let mut e = pass_step();
            assert_eq!(pass::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
            assert_eq!(c.dice.1, 1);
            assert!(!c.pos.g.pass_skill_used);
            let a = match answer {
                0 => {
                    c.pos.g.named_re_roll = reroll::named::skill(SkillId::HalflingLuck);
                    Action::new(act::USE_RE_ROLL, 0, 0)
                }
                1 => Action::new(act::USE_RE_ROLL, 0, 0),
                _ => Action::new(act::DECLINE_RE_ROLL, 0, 0),
            };
            let flow = pass::command(&mut c, &mut e, &a, &mut Fx::new());
            if answer == 0 {
                assert_eq!(c.dice.1, 2);
                assert_eq!(c.pos.g.pass_result, crate::state::pass_result::ACCURATE, "{flow:?}");
                assert!(c.pos.used[OPP as usize].has(SkillId::HalflingLuck));
            } else {
                assert_eq!(c.dice.1, 1);
                assert!(matches!(flow, Flow::Next | Flow::Goto(Label::MISSED_PASS)), "{flow:?}");
                assert!(!c.pos.used[OPP as usize].has(SkillId::HalflingLuck));
            }
        }
    }
}
