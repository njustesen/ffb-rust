//! Look Into My Eyes (`canStealBallFromOpponent`): `ffb-engine/src/step/mixed/
//! step_init_look_into_my_eyes.rs` and `step/bb2025/step_look_into_my_eyes.rs`, in full. The
//! sequence is `seqs::look_into_my_eyes` (the activation, INIT_LOOK_INTO_MY_EYES,
//! FOUL_APPEARANCE, TRICKSTER with the STAR_PLAYER_RULE trigger, LOOK_INTO_MY_EYES labelled END),
//! pushed by StepEndSelecting with PUSH_SELECT (the Select sequence follows the dialog).

/// `StepInitLookIntoMyEyes`: the game's defender cleared; the ball carrier among the opponents
/// (the team that is not playing) next to the acting player who can be blocked becomes the
/// defender. Then the next step, from `start` and from every command.
pub mod init_look_into_my_eyes {
    use crate::board::{is_home_slot, NO_SLOT};
    use crate::dice::Dice;
    use crate::machine::{Flow, Fx, Param, Recv};
    use crate::rules::{Action, Ctx};
    use crate::stack::Entry;
    use crate::steps::Field;

    pub const FIELDS: &[Field] = &[];
    pub const UNSET: &[&str] = &[];

    /// `start` (`execute_step`).
    pub fn start<D: Dice>(ctx: &mut Ctx<D>, _e: &mut Entry, _fx: &mut Fx) -> Flow {
        let pos = &mut ctx.pos;
        pos.g.defender = NO_SLOT;
        let acting = pos.acting.slot;
        if acting == NO_SLOT {
            return Flow::Next;
        }
        let at = pos.board.coord(acting);
        if !at.is_some() {
            return Flow::Next;
        }
        // `adjacent_on_pitch` in order, the first whose square holds the ball: only the ball's
        // square can, so the order does not matter.
        let ball = pos.g.ball;
        if ball.is_some() && ball.is_on_pitch() && ball.is_adjacent(at) {
            let s = pos.board.player_at(ball);
            let opponent = s != NO_SLOT && is_home_slot(s) != pos.g.home_playing;
            if opponent && pos.board.state(s).is_some_and(|ps| ps.can_be_blocked()) {
                pos.g.defender = s;
            }
        }
        Flow::Next
    }

    /// `handle_command`: `execute_step`, whatever the command.
    pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, _a: &Action, fx: &mut Fx) -> Flow {
        start(ctx, e, fx)
    }

    /// `set_parameter` is `false`.
    pub fn set_param(_e: &mut Entry, _p: &Param) -> Recv {
        Recv::Pass
    }
}

/// bb2025 `StepLookIntoMyEyes`.
///
/// `execute_step`:
/// 1. No acting player: the next step. Without Look Into My Eyes unused (the skill itself, his
///    own used set): the leave without the skill and without ending the action (below).
/// 2. The end of the turn or of the action: the leave with both flags.
/// 3. Re-rolling (`reRolledAction` LOOK_INTO_MY_EYES): a declined offer or a source that does not
///    work, the plain leave.
/// 4. With a defender: one d6, 2 or more. A success puts the ball on the acting player's square,
///    then the leave ending the action. A failed first roll asks for a re-roll
///    (`askForReRollIfAvailable(.., 2, false)`: the team re-roll, the mascot, Pro; the step waits
///    with the team re-roll as source); else (and after a re-roll) the plain leave.
/// 5. Without a defender: the leave ending the action.
///
/// The leave (`leave`): the skill marked used when the player has it. Ending the action or the
/// turn: `cancelPlayerAction` (a blitz: the blitz used, the last turn mode back, the stack
/// cleared; a gaze or a keg: the turn mode back, the stack cleared; KTM, TTM, a foul without
/// `allowsAdditionalFoul`: their turn flags), the EndPlayerAction sequence (no feeding), the next
/// step. Otherwise the information dialog: the step waits ([`PH_ACK`]); any command then pushes
/// the Select sequence (update persistence) when PUSH_SELECT is set, and the next step.
///
/// Commands: in the dialog any command; else the declined re-roll clears the source; then
/// `execute_step`.
///
/// Unported: an offer `reroll::offer_with` does not decide, a source `reroll::answered` does
/// not decide.
///
/// Payload: the two flags and PUSH_SELECT ([`FLAGS`]), the end label ([`GOTO_ON_END`]), the
/// re-roll state ([`RR`], the `reroll` convention with the step's own action list
/// [`ACTION_NAMES`]); [`PH_ACK`] in `Entry::phase`. PUSH_SELECT and the dialog have no JSON key:
/// the bridge reads PUSH_SELECT off the end label ([`load_push_select`]) and the dialog off the
/// re-roll state and the used skill ([`waiting_in_dialog`]).
pub mod look_into_my_eyes {
    use crate::board::NO_SLOT;
    use crate::dice::{Dice, RollKind};
    use crate::enums::{ParamKey as K, PlayerAction, SkillId, StepId};
    use crate::machine::{Flow, Fx, Param, Recv};
    use crate::props::prop;
    use crate::reroll::{self, mark_skill_used, Answered, Offer};
    use crate::rules::{act, Action, Ctx};
    use crate::seqs;
    use crate::stack::Entry;
    use crate::state::{td, Position};
    use crate::steps::end_turn::set_turn_mode;
    use crate::steps::{Field, FieldKind};

    pub const FLAGS: usize = 0;
    pub const F_END_TURN: i16 = 1 << 0;
    pub const F_END_PLAYER_ACTION: i16 = 1 << 1;
    /// PUSH_SELECT (no JSON key).
    pub const F_PUSH_SELECT: i16 = 1 << 2;
    pub const GOTO_ON_END: usize = 1;
    /// The re-roll state (`reroll` convention, shift 0, the actions of [`ACTION_NAMES`]).
    pub const RR: usize = 2;
    /// `Entry::phase`: the information dialog waits (`awaiting_ack`, no JSON key).
    pub const PH_ACK: u8 = 1;

    /// The step's re-rolled actions (`re_rolled_actions::java_name`): LOOK_INTO_MY_EYES = 1.
    pub const ACTION_NAMES: &[&str] = &["Look Into My Eyes"];
    const LOOK_INTO_MY_EYES: i16 = 1;

    pub const FIELDS: &[Field] = &[
        Field::new("reRolledAction", RR, FieldKind::Names(ACTION_NAMES), 0).plus_one().packed(0, 5),
        reroll::source_field(RR, 0),
        Field::bit("endTurn", FLAGS, 0),
        Field::bit("endPlayerAction", FLAGS, 1),
        Field::label("gotoLabelOnEnd", GOTO_ON_END),
    ];
    /// `AbstractStepWithReRoll`'s key that no bb2025 step sets.
    pub const UNSET: &[&str] = &["playerIdSingleUseReRoll"];

    /// The roll: 2 or more (`roll > 1`).
    const MINIMUM_ROLL: i32 = 2;

    /// PUSH_SELECT of a step loaded from JSON: the two pushers differ in the end label too.
    /// StepEndSelecting pushes the sequence with PUSH_SELECT and no end label,
    /// StepSelectBlitzTarget's special without PUSH_SELECT and its own label.
    pub fn load_push_select(e: &mut Entry) {
        if e.step == StepId::LookIntoMyEyes && e.p[GOTO_ON_END] == 0 {
            e.p[FLAGS] |= F_PUSH_SELECT;
        }
    }

    /// Whether a waiting step loaded from JSON waits in the information dialog rather than for
    /// the answer to its re-roll offer. The offer is made only before the skill is marked used,
    /// with the re-rolled action and a source recorded; every leave into the dialog marks the
    /// skill used (or finds the player without it, before any offer).
    pub fn waiting_in_dialog(pos: &Position, e: &Entry) -> bool {
        let acting = pos.acting.slot;
        let used = acting != NO_SLOT
            && (pos.used[acting as usize].has(SkillId::LookIntoMyEyes) || pos.acting.used_skills.has(SkillId::LookIntoMyEyes));
        let offered = reroll::action_of(e.p[RR], 0) == LOOK_INTO_MY_EYES && reroll::source_of(e.p[RR], 0) != reroll::source::NONE;
        !offered || used
    }

    /// `start` (`execute_step`), on copies: nothing changes when it is unported.
    pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
        let (mut pos, mut entry) = (ctx.pos, *e);
        let flow = execute(&mut pos, &mut entry, &mut ctx.dice, fx);
        if flow != Flow::Unported {
            (ctx.pos, *e) = (pos, entry);
        }
        flow
    }

    fn execute<D: Dice>(pos: &mut Position, e: &mut Entry, dice: &mut D, fx: &mut Fx) -> Flow {
        let acting = pos.acting.slot;
        if acting == NO_SLOT {
            return Flow::Next;
        }
        let skill = SkillId::LookIntoMyEyes;
        let has_skill = pos.players[acting as usize].has_skill(skill) && !pos.used[acting as usize].has(skill);
        if !has_skill {
            return leave(pos, e, fx, false, false, false);
        }
        if e.p[FLAGS] & (F_END_TURN | F_END_PLAYER_ACTION) != 0 {
            let (epa, et) = (e.p[FLAGS] & F_END_PLAYER_ACTION != 0, e.p[FLAGS] & F_END_TURN != 0);
            return leave(pos, e, fx, true, epa, et);
        }
        let re_rolling = reroll::action_of(e.p[RR], 0) == LOOK_INTO_MY_EYES;
        if re_rolling {
            match reroll::answered(pos, dice, e.p[RR], 0, LOOK_INTO_MY_EYES) {
                Answered::Unknown => return Flow::Unported,
                Answered::Failed => return leave(pos, e, fx, true, false, false),
                Answered::ReRoll | Answered::First => {}
            }
        }
        if pos.g.defender == NO_SLOT {
            return leave(pos, e, fx, true, true, false);
        }
        let at = pos.board.coord(acting);
        let roll = dice.d6(RollKind::Other);
        if roll >= MINIMUM_ROLL {
            // `set_ball_coordinate(player_coord)` (a player with no square leaves the ball).
            if at.is_some() {
                pos.g.ball = at;
            }
            return leave(pos, e, fx, true, true, false);
        }
        if !re_rolling {
            match reroll::offer_with(pos, false) {
                Offer::Unknown => return Flow::Unported,
                Offer::Asked => {
                    reroll::set_action(&mut e.p[RR], 0, LOOK_INTO_MY_EYES);
                    reroll::set_source(&mut e.p[RR], 0, reroll::source::TEAM);
                    return Flow::Continue;
                }
                Offer::None => {}
            }
        }
        leave(pos, e, fx, true, false, false)
    }

    /// `leave`.
    fn leave(pos: &mut Position, e: &mut Entry, fx: &mut Fx, has_skill: bool, end_player_action: bool, end_turn: bool) -> Flow {
        let acting = pos.acting.slot;
        if has_skill {
            mark_skill_used(pos, acting, SkillId::LookIntoMyEyes);
        }
        if end_player_action || end_turn {
            if cancel_player_action(pos) {
                fx.clear_stack();
            }
            seqs::end_player_action(
                fx,
                &seqs::EndPlayerActionParams { feeding_allowed: false, end_player_action, end_turn, check_forgo: false },
            );
            return Flow::Next;
        }
        // The information dialog ("Look Into My Eyes failed, you may continue your action").
        e.phase |= PH_ACK;
        Flow::Continue
    }

    /// `cancelPlayerAction`; `true` when the step stack is cleared.
    fn cancel_player_action(pos: &mut Position) -> bool {
        let back = |pos: &mut Position| {
            let m = pos.g.last_turn_mode.unwrap_or(pos.g.turn_mode);
            set_turn_mode(pos, m);
        };
        match pos.acting.action {
            Some(PlayerAction::Blitz | PlayerAction::BlitzMove | PlayerAction::KickEmBlitz) => {
                pos.set_blitz_used(true);
                back(pos);
                true
            }
            Some(PlayerAction::Gaze | PlayerAction::GazeMove | PlayerAction::ThrowKeg) => {
                back(pos);
                true
            }
            Some(PlayerAction::KickTeamMate | PlayerAction::KickTeamMateMove) => {
                pos.active_turn().set_flag(td::KTM_USED, true);
                false
            }
            Some(PlayerAction::ThrowTeamMate | PlayerAction::ThrowTeamMateMove) => {
                pos.active_turn().set_flag(td::TTM_USED, true);
                false
            }
            Some(PlayerAction::Foul | PlayerAction::FoulMove) => {
                let acting = pos.acting.slot;
                let allows = acting != NO_SLOT && pos.players[acting as usize].has_prop(prop::ALLOWS_ADDITIONAL_FOUL);
                if !allows {
                    pos.active_turn().set_flag(td::FOUL_USED, true);
                }
                false
            }
            _ => false,
        }
    }

    /// `handle_command`: in the dialog any command goes on (the Select sequence when PUSH_SELECT
    /// is set); else the declined offer clears the source, then `execute_step`.
    pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
        if e.phase & PH_ACK != 0 {
            e.phase &= !PH_ACK;
            if e.p[FLAGS] & F_PUSH_SELECT != 0 {
                seqs::select(fx, &seqs::SelectParams { update_persistence: true, is_blitz_move: false });
            }
            return Flow::Next;
        }
        let before = *e;
        if matches!(a.kind, act::DECLINE_RE_ROLL | act::USE_RE_ROLL) {
            reroll::answer(&mut e.p[RR], 0, a.kind);
        }
        let flow = start(ctx, e, fx);
        if flow == Flow::Unported {
            *e = before;
        }
        flow
    }

    /// `set_parameter`: END_TURN, END_PLAYER_ACTION, PUSH_SELECT, GOTO_LABEL_ON_END; nothing
    /// consumed.
    pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
        let bit = match p.key {
            K::EndTurn => F_END_TURN,
            K::EndPlayerAction => F_END_PLAYER_ACTION,
            K::PushSelect => F_PUSH_SELECT,
            K::GotoLabelOnEnd => {
                e.p[GOTO_ON_END] = p.v as i16;
                return Recv::Pass;
            }
            _ => return Recv::Pass,
        };
        e.p[FLAGS] = if p.v != 0 { e.p[FLAGS] | bit } else { e.p[FLAGS] & !bit };
        Recv::Pass
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::board::Slot;
        use crate::geom::{Coord, Path};
        use crate::props::PropSet;
        use crate::pstate::{PState, BIT_ACTIVE, PRONE, STANDING};
        use crate::state::{PlayerData, SkillSet};

        use crate::enums::TurnMode;

        const ACTOR: Slot = 0;
        const DEF: Slot = 40;

        fn used(c: &Ctx<Fixed>) -> bool {
            c.pos.used[ACTOR as usize].has(SkillId::LookIntoMyEyes) || c.pos.acting.used_skills.has(SkillId::LookIntoMyEyes)
        }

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

        /// `make_game_lime`: the actor with Look Into My Eyes at (10,7), acting with MOVE; an
        /// opponent at (11,7).
        fn game(rolls: &'static [i32]) -> Ctx<Fixed> {
            let mut pos = Position::blank();
            pos.g.home_playing = true;
            let mut skills = SkillSet::EMPTY;
            skills.insert(SkillId::LookIntoMyEyes);
            pos.players[ACTOR as usize] = PlayerData::new([6, 3, 3, 4, 8], skills, PropSet::EMPTY);
            pos.players[DEF as usize] = PlayerData::new([6, 3, 3, 4, 8], SkillSet::EMPTY, PropSet::EMPTY);
            pos.board.set_coord(ACTOR, Coord::new(10, 7));
            pos.board.set_state(ACTOR, PState(STANDING | BIT_ACTIVE));
            pos.board.set_coord(DEF, Coord::new(11, 7));
            pos.board.set_state(DEF, PState(STANDING));
            pos.acting.slot = ACTOR;
            pos.acting.action = Some(PlayerAction::Move);
            Ctx { pos, dice: Fixed(rolls, 0), path: Path::EMPTY }
        }

        fn entry() -> Entry {
            let mut e = Entry::new(StepId::LookIntoMyEyes);
            set_param(&mut e, &Param { key: K::PushSelect, v: 1 });
            e
        }

        fn pushed(fx: &Fx) -> Vec<StepId> {
            fx.pushed().iter().map(|e| e.step).collect()
        }

        fn pushed_by(f: impl Fn(&mut Fx)) -> Vec<StepId> {
            let mut fx = Box::new(Fx::new());
            f(&mut fx);
            pushed(&fx)
        }

        fn end_action() -> Vec<StepId> {
            pushed_by(|fx| {
                seqs::end_player_action(
                    fx,
                    &seqs::EndPlayerActionParams { feeding_allowed: false, end_player_action: true, end_turn: false, check_forgo: false },
                )
            })
        }

        /// step_init_look_into_my_eyes.rs: `no_adjacent_ball_carrier_clears_defender`,
        /// `adjacent_ball_carrier_becomes_defender`, `prone_adjacent_ball_carrier_not_chosen`,
        /// `non_adjacent_ball_carrier_not_chosen`, `no_acting_player_is_noop`.
        #[test]
        fn the_adjacent_ball_carrier_becomes_the_defender() {
            use super::super::init_look_into_my_eyes::start as init;
            let run = |c: &mut Ctx<Fixed>| init(c, &mut Entry::new(StepId::InitLookIntoMyEyes), &mut Fx::new());
            let mut c = game(&[]);
            c.pos.g.defender = 33;
            assert_eq!(run(&mut c), Flow::Next);
            assert_eq!(c.pos.g.defender, NO_SLOT);
            let mut c = game(&[]);
            c.pos.g.ball = Coord::new(11, 7);
            run(&mut c);
            assert_eq!(c.pos.g.defender, DEF);
            let mut c = game(&[]);
            c.pos.g.ball = Coord::new(11, 7);
            c.pos.board.set_state(DEF, PState(PRONE));
            run(&mut c);
            assert_eq!(c.pos.g.defender, NO_SLOT);
            let mut c = game(&[]);
            c.pos.board.set_coord(DEF, Coord::new(15, 10));
            c.pos.g.ball = Coord::new(15, 10);
            run(&mut c);
            assert_eq!(c.pos.g.defender, NO_SLOT);
            // A team-mate with the ball is no defender.
            let mut c = game(&[]);
            c.pos.board.set_coord(3, Coord::new(11, 8));
            c.pos.board.set_state(3, PState(STANDING));
            c.pos.g.ball = Coord::new(11, 8);
            run(&mut c);
            assert_eq!(c.pos.g.defender, NO_SLOT);
            let mut c = game(&[]);
            c.pos.acting.slot = NO_SLOT;
            assert_eq!(run(&mut c), Flow::Next);
        }

        /// `no_skill_shows_failed_dialog_and_waits_for_ack`,
        /// `no_skill_ack_without_push_select_returns_next_step`,
        /// `no_skill_ack_with_push_select_pushes_select_sequence`.
        #[test]
        fn without_the_skill_the_dialog_waits() {
            for push_select in [false, true] {
                let mut c = game(&[]);
                c.pos.players[ACTOR as usize] = PlayerData::new([6, 3, 3, 4, 8], SkillSet::EMPTY, PropSet::EMPTY);
                let mut e = entry();
                set_param(&mut e, &Param { key: K::PushSelect, v: push_select as i32 });
                assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
                assert_eq!(e.phase & PH_ACK, PH_ACK);
                assert!(!used(&c));
                let mut fx = Box::new(Fx::new());
                assert_eq!(command(&mut c, &mut e, &Action::new(act::ACKNOWLEDGE, 0, 0), &mut fx), Flow::Next);
                let want = if push_select {
                    pushed_by(|fx| seqs::select(fx, &seqs::SelectParams { update_persistence: true, is_blitz_move: false }))
                } else {
                    vec![]
                };
                assert_eq!(pushed(&fx), want);
                assert_eq!(e.phase & PH_ACK, 0);
            }
        }

        /// `end_turn_returns_next_step_and_marks_used`,
        /// `end_player_action_cancel_sets_blitz_used_and_clears_stack`.
        #[test]
        fn the_end_of_the_turn_ends_the_action() {
            let mut c = game(&[]);
            let mut e = entry();
            set_param(&mut e, &Param { key: K::EndTurn, v: 1 });
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
            assert!(used(&c));
            let want = pushed_by(|fx| {
                seqs::end_player_action(
                    fx,
                    &seqs::EndPlayerActionParams { feeding_allowed: false, end_player_action: false, end_turn: true, check_forgo: false },
                )
            });
            assert_eq!(pushed(&fx), want);
            assert!(!fx.clears_stack());
            let mut c = game(&[]);
            c.pos.acting.action = Some(PlayerAction::Blitz);
            c.pos.g.turn_mode = TurnMode::Blitz;
            c.pos.g.last_turn_mode = Some(TurnMode::Regular);
            let mut e = entry();
            set_param(&mut e, &Param { key: K::EndTurn, v: 1 });
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
            assert!(c.pos.turn[0].flag(td::BLITZ_USED));
            assert_eq!(c.pos.g.turn_mode, TurnMode::Regular);
            assert!(fx.clears_stack());
        }

        /// `success_steals_ball`, `no_defender_leaves_with_end_player_action`.
        #[test]
        fn a_two_or_more_steals_the_ball() {
            let mut c = game(&[2]);
            c.pos.g.defender = DEF;
            c.pos.g.ball = Coord::new(11, 7);
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut c, &mut entry(), &mut fx), Flow::Next);
            assert_eq!(c.pos.g.ball, Coord::new(10, 7));
            assert!(used(&c));
            assert_eq!(pushed(&fx), end_action());
            let mut c = game(&[]);
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut c, &mut entry(), &mut fx), Flow::Next);
            assert_eq!((c.dice.1, pushed(&fx)), (0, end_action()));
            assert!(used(&c));
        }

        /// `failure_without_reroll_available_shows_failed_dialog`,
        /// `failure_with_reroll_available_offers_reroll`, `declining_reroll_shows_failed_dialog`,
        /// `accepting_reroll_consumes_trr_and_rerolls`.
        #[test]
        fn a_one_fails_and_offers_the_team_re_roll() {
            let mut c = game(&[1]);
            c.pos.g.defender = DEF;
            c.pos.g.ball = Coord::new(11, 7);
            let mut e = entry();
            assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
            assert_eq!((e.phase & PH_ACK, c.pos.g.ball), (PH_ACK, Coord::new(11, 7)));
            assert!(used(&c));
            for accept in [false, true] {
                let mut c = game(&[1, 5]);
                c.pos.g.defender = DEF;
                c.pos.g.ball = Coord::new(11, 7);
                c.pos.turn[0].rerolls = 1;
                let mut e = entry();
                assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
                assert_eq!((e.phase, reroll::action_of(e.p[RR], 0)), (0, LOOK_INTO_MY_EYES));
                assert!(!waiting_in_dialog(&c.pos, &e));
                assert!(!used(&c));
                let kind = if accept { act::USE_RE_ROLL } else { act::DECLINE_RE_ROLL };
                let mut fx = Box::new(Fx::new());
                let flow = command(&mut c, &mut e, &Action::new(kind, 0, 0), &mut fx);
                assert!(used(&c));
                if accept {
                    assert_eq!((flow, c.pos.turn[0].rerolls, c.pos.g.ball), (Flow::Next, 0, Coord::new(10, 7)));
                    assert_eq!(pushed(&fx), end_action());
                } else {
                    assert_eq!((flow, c.pos.turn[0].rerolls, c.dice.1), (Flow::Continue, 1, 1));
                    assert_eq!(e.phase & PH_ACK, PH_ACK);
                    assert!(waiting_in_dialog(&c.pos, &e));
                }
            }
        }

        /// A second failure after the re-roll: the dialog, with the source still recorded.
        #[test]
        fn a_failed_re_roll_shows_the_dialog() {
            let mut c = game(&[1, 1]);
            c.pos.g.defender = DEF;
            c.pos.g.ball = Coord::new(11, 7);
            c.pos.turn[0].rerolls = 1;
            let mut e = entry();
            assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
            let mut fx = Box::new(Fx::new());
            assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_RE_ROLL, 0, 0), &mut fx), Flow::Continue);
            assert_eq!((e.phase & PH_ACK, c.pos.g.ball, c.dice.1), (PH_ACK, Coord::new(11, 7), 2));
            assert_eq!(reroll::source_of(e.p[RR], 0), reroll::source::TEAM);
            assert!(waiting_in_dialog(&c.pos, &e));
            assert!(pushed(&fx).is_empty());
        }

        /// PUSH_SELECT of a loaded step: StepEndSelecting's push has no end label.
        #[test]
        fn push_select_is_read_off_the_end_label() {
            let mut e = Entry::new(StepId::LookIntoMyEyes);
            load_push_select(&mut e);
            assert_eq!(e.p[FLAGS] & F_PUSH_SELECT, F_PUSH_SELECT);
            let mut e = Entry::new(StepId::LookIntoMyEyes);
            set_param(&mut e, &Param { key: K::GotoLabelOnEnd, v: crate::enums::Label::END_SELECTING as i32 });
            load_push_select(&mut e);
            assert_eq!(e.p[FLAGS] & F_PUSH_SELECT, 0);
        }
    }
}
