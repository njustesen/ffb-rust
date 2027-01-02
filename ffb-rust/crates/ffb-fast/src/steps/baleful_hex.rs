//! bb2025 `StepBalefulHex`: `ffb-engine/src/step/bb2025/step_baleful_hex.rs`, in full. The
//! sequence is `seqs::baleful_hex` (the activation, then this step labelled END).
//!
//! 1. No acting player, or one without Baleful Hex (the skill itself, `has_skill`) or with it
//!    used (his own set): the next step.
//! 2. `mark_action_used` (the turn's blitz, KTM, pass, TTM, hand-over, foul or punt flag of the
//!    acting player's action; a foul only without `allowsAdditionalFoul`).
//! 3. The end of the turn or of the action: the skill marked used, GOTO_LABEL_ON_FAILURE.
//! 4. Without a chosen player: the players of the other team with a square within five steps
//!    (`distance_in_steps`, box squares included, as the engine counts them); none, the next
//!    step; one, he is chosen; more, the step waits (the BALEFUL_HEX player choice).
//! 5. With a chosen player: the re-roll answer (`reRolledAction` BALEFUL_HEX): a declined offer
//!    or a source that does not work marks the skill used, the next step. Then the target
//!    selection is committed and one d6 is rolled, 2 or more. A success confuses the target and
//!    takes his activation, gives him the enhancement "Baleful Hex" (`hasToMissTurn`, held as
//!    the overlay entry [`ov::HEX`]), works out the move squares and marks the skill used. A
//!    failed first roll asks for a re-roll (no skill re-rolls the hex: the team re-roll, the
//!    mascot, Pro; the step waits with the team re-roll as source); else the skill is marked
//!    used. Then the next step. (The reports, the sound and the dialog are not carried.)
//!
//! Commands: the player (`act::SELECT_PLAYER`), the empty choice (`act::SELECT_NONE`: the next
//! step), the two re-roll answers; every other command reruns the step.
//!
//! Unported: an offer `reroll::offer_with` does not decide, a source `reroll::use_source` does
//! not decide, the move squares `moves::update_move_squares` does not hold, a full overlay, a
//! failure label of none.
//!
//! Payload: the two flags ([`FLAGS`]), the failure label ([`FAILURE`]), the chosen player
//! ([`PLAYER`], slot + 1), the roll ([`ROLL`]), the re-roll state ([`RR`], the `reroll`
//! convention with the step's own action list [`ACTION_NAMES`]).

use crate::board::{is_home_slot, Slot, NO_SLOT, SLOTS};
use crate::dice::{Dice, RollKind};
use crate::enums::{Label, ParamKey as K, PlayerAction, SkillId};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::prop;
use crate::reroll::{self, mark_skill_used, Answered, Offer};
use crate::rules::{act, Action, Ctx};
use crate::stack::Entry;
use crate::state::{ap, ov, td, Position};
use crate::steps::{Field, FieldKind};

pub const FLAGS: usize = 0;
pub const F_END_TURN: i16 = 1 << 0;
pub const F_END_PLAYER_ACTION: i16 = 1 << 1;
pub const FAILURE: usize = 1;
/// `player_id`: slot + 1, 0 = none.
pub const PLAYER: usize = 2;
pub const ROLL: usize = 3;
/// The re-roll state (`reroll` convention, shift 0, the actions of [`ACTION_NAMES`]).
pub const RR: usize = 4;

/// The step's re-rolled actions (`re_rolled_actions::java_name`): BALEFUL_HEX = 1.
pub const ACTION_NAMES: &[&str] = &["Baleful Hex"];
const BALEFUL_HEX: i16 = 1;

pub const FIELDS: &[Field] = &[
    Field::new("reRolledAction", RR, FieldKind::Names(ACTION_NAMES), 0).plus_one().packed(0, 5),
    reroll::source_field(RR, 0),
    Field::bit("endTurn", FLAGS, 0),
    Field::bit("endPlayerAction", FLAGS, 1),
    Field::label("gotoLabelOnFailure", FAILURE),
    Field::new("playerId", PLAYER, FieldKind::Player, 0).plus_one(),
    Field::new("roll", ROLL, FieldKind::Int, 0),
];
/// `AbstractStepWithReRoll`'s key that no bb2025 step sets.
pub const UNSET: &[&str] = &["playerIdSingleUseReRoll"];

/// `MINIMUM_ROLL` of the hex: 2 or more (`roll > 1`).
const MINIMUM_ROLL: i32 = 2;
/// `find_eligible_targets`: within five steps.
const RANGE: i8 = 5;

/// `find_eligible_targets`: the players of the other team (`inactive_team`) with a square within
/// five steps of the acting player's, in slot order. `(count, first)`.
fn eligible(pos: &Position, acting: Slot) -> (u32, Slot) {
    let at = pos.board.coord(acting);
    if !at.is_some() {
        return (0, NO_SLOT);
    }
    let other_home = !pos.g.home_playing;
    let (mut n, mut first) = (0, NO_SLOT);
    let mut s = 0;
    while s < SLOTS {
        let o = s as Slot;
        s += 1;
        if is_home_slot(o) != other_home {
            continue;
        }
        let c = pos.board.coord(o);
        if c.is_some() && (c.x - at.x).abs() <= RANGE && (c.y - at.y).abs() <= RANGE {
            if n == 0 {
                first = o;
            }
            n += 1;
        }
    }
    (n, first)
}

/// The players of the BALEFUL_HEX player choice ([`eligible`]'s players), a bit a slot: the
/// legal list's dialog rule.
pub fn targets(pos: &Position, acting: Slot) -> u64 {
    let at = pos.board.coord(acting);
    if acting == NO_SLOT || !at.is_some() {
        return 0;
    }
    let other_home = !pos.g.home_playing;
    let mut out = 0u64;
    for s in 0..SLOTS {
        let o = s as Slot;
        let c = pos.board.coord(o);
        if is_home_slot(o) == other_home && c.is_some() && (c.x - at.x).abs() <= RANGE && (c.y - at.y).abs() <= RANGE {
            out |= 1 << o;
        }
    }
    out
}

/// bb2025 `StepBalefulHex.markActionUsed`.
pub fn mark_action_used(pos: &mut Position, acting: Slot) {
    let flag = match pos.acting.action {
        Some(PlayerAction::Blitz | PlayerAction::BlitzMove | PlayerAction::KickEmBlitz) => {
            pos.set_blitz_used(true);
            return;
        }
        Some(PlayerAction::KickTeamMate | PlayerAction::KickTeamMateMove) => td::KTM_USED,
        Some(PlayerAction::Pass | PlayerAction::PassMove) => td::PASS_USED,
        Some(PlayerAction::ThrowTeamMate | PlayerAction::ThrowTeamMateMove) => td::TTM_USED,
        Some(PlayerAction::HandOver | PlayerAction::HandOverMove) => td::HAND_OVER_USED,
        Some(PlayerAction::Foul | PlayerAction::FoulMove) => {
            if pos.players[acting as usize].has_prop(prop::ALLOWS_ADDITIONAL_FOUL) {
                return;
            }
            td::FOUL_USED
        }
        Some(PlayerAction::Punt | PlayerAction::PuntMove) => td::PUNT_USED,
        _ => return,
    };
    pos.active_turn().set_flag(flag, true);
}

/// The chosen player the step holds.
pub fn chosen(e: &Entry) -> Slot {
    if e.p[PLAYER] == 0 {
        NO_SLOT
    } else {
        (e.p[PLAYER] - 1) as Slot
    }
}

/// `start` (`execute_step`), on copies: nothing changes when it is unported.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, _fx: &mut Fx) -> Flow {
    let (mut pos, mut entry) = (ctx.pos, *e);
    let flow = execute(&mut pos, &mut entry, &mut ctx.dice);
    if flow != Flow::Unported {
        (ctx.pos, *e) = (pos, entry);
    }
    flow
}

fn execute<D: Dice>(pos: &mut Position, e: &mut Entry, dice: &mut D) -> Flow {
    let acting = pos.acting.slot;
    if acting == NO_SLOT {
        return Flow::Next;
    }
    let skill = SkillId::BalefulHex;
    if !pos.players[acting as usize].has_skill(skill) || pos.used[acting as usize].has(skill) {
        return Flow::Next;
    }
    mark_action_used(pos, acting);
    if e.p[FLAGS] & (F_END_TURN | F_END_PLAYER_ACTION) != 0 {
        let failure = Label::from_u8(e.p[FAILURE] as u8);
        if failure == Label::None {
            // (a) `seqs::baleful_hex` pushes the step with the failure label END_SELECTING.
            debug_assert!(false, "a star-skill step without its failure label");
            return Flow::Unported;
        }
        mark_skill_used(pos, acting, skill);
        return Flow::Goto(failure);
    }
    if e.p[PLAYER] == 0 {
        let (n, t) = eligible(pos, acting);
        if n == 0 {
            return Flow::Next;
        }
        // `ReportSkillUse(acting, Baleful Hex, true, MAKE_OPPONENT_MISS_TURN)`.
        if D::RECORDS {
            dice.report(crate::report::Rep::SkillUse { slot: acting, skill, used: true, use_: crate::report::su::MAKE_OPPONENT_MISS_TURN, null_skill: false });
        }
        if n == 1 {
            e.p[PLAYER] = t as i16 + 1;
        } else {
            // `DialogPlayerChoiceParameter(acting team, BALEFUL_HEX, ..)`, no timer stop.
            if D::RECORDS {
                crate::report::show_dialog(dice, crate::report::dialog_id::PLAYER_CHOICE, false);
            }
            return Flow::Continue;
        }
    }
    let re_rolling = reroll::action_of(e.p[RR], 0) == BALEFUL_HEX;
    if re_rolling {
        match reroll::answered(pos, dice, e.p[RR], 0, BALEFUL_HEX) {
            // (a): Unknown is never produced since m37 (`use_source_of` is total).
            r @ (Answered::Failed | Answered::Unknown) => {
                debug_assert!(r != Answered::Unknown, "an undecided re-roll");
                mark_skill_used(pos, acting, skill);
                return Flow::Next;
            }
            Answered::ReRoll | Answered::First => {}
        }
    }
    pos.commit_target();
    let roll = dice.d6(RollKind::Other);
    e.p[ROLL] = roll as i16;
    // `ReportBalefulHexRoll(acting, successful, roll, 2, re_rolled, target)`.
    if D::RECORDS {
        use crate::report::{Rep, SkillRollId};
        dice.report(Rep::SkillRoll { id: SkillRollId::BalefulHex, slot: acting, ok: roll >= MINIMUM_ROLL, roll: roll as i8, minimum: MINIMUM_ROLL as i8, re_rolled: re_rolling, other: chosen(e) });
    }
    if roll >= MINIMUM_ROLL {
        let target = chosen(e);
        if let Some(state) = pos.board.state(target) {
            pos.board.set_state(target, state.change_confused(true).change_active(false));
        }
        if !pos.g.overlay.has(target, ov::HEX) && !pos.g.overlay.add(target, ov::HEX, 0) {
            return Flow::Unported;
        }
        let jumping = pos.acting.flag(ap::JUMPING);
        if crate::moves::update_move_squares(pos, jumping).is_err() {
            return Flow::Unported;
        }
        mark_skill_used(pos, acting, skill);
        return Flow::Next;
    }
    if !re_rolling {
        match reroll::offer_with(pos, false) {
            Offer::Asked => {
                reroll::set_action(&mut e.p[RR], 0, BALEFUL_HEX);
                reroll::set_source(&mut e.p[RR], 0, reroll::source::TEAM);
                if D::RECORDS {
                    crate::report::show_re_roll_dialog(dice, pos, pos.acting.slot);
                }
                return Flow::Continue;
            }
            // (a): Unknown is never produced since m37 (every offer is decided).
            o @ (Offer::None | Offer::Unknown) => debug_assert!(o != Offer::Unknown, "an undecided offer"),
        }
    }
    mark_skill_used(pos, acting, skill);
    Flow::Next
}

/// `handle_command`: the player, the empty choice (the next step), a declined offer (the source
/// cleared), an accepted one; then `execute_step`.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    let before = *e;
    match a.kind {
        act::SELECT_NONE => {
            // `ReportSkillUse(acting, Baleful Hex, false, MAKE_OPPONENT_MISS_TURN)`.
            if D::RECORDS {
                ctx.dice.report(crate::report::Rep::SkillUse { slot: ctx.pos.acting.slot, skill: SkillId::BalefulHex, used: false, use_: crate::report::su::MAKE_OPPONENT_MISS_TURN, null_skill: false });
            }
            return Flow::Next;
        }
        act::SELECT_PLAYER => {
            if a.a < 0 || a.a as usize >= SLOTS {
                return Flow::Unported;
            }
            e.p[PLAYER] = a.a + 1;
        }
        act::DECLINE_RE_ROLL | act::USE_RE_ROLL => {
            reroll::answer(&mut e.p[RR], 0, a.kind);
        }
        _ => {}
    }
    let flow = start(ctx, e, fx);
    if flow == Flow::Unported {
        *e = before;
    }
    flow
}

/// `set_parameter`: END_TURN, END_PLAYER_ACTION, GOTO_LABEL_ON_FAILURE; nothing consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        K::EndTurn | K::EndPlayerAction => {
            let bit = if p.key == K::EndTurn { F_END_TURN } else { F_END_PLAYER_ACTION };
            e.p[FLAGS] = if p.v != 0 { e.p[FLAGS] | bit } else { e.p[FLAGS] & !bit };
        }
        K::GotoLabelOnFailure => e.p[FAILURE] = p.v as i16,
        _ => {}
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enums::StepId;
    use crate::geom::{Coord, Path};
    use crate::props::PropSet;
    use crate::pstate::{PState, BIT_ACTIVE, STANDING};
    use crate::state::{PlayerData, SkillSet};

    const ACTOR: Slot = 0;
    const OPP: Slot = 40;
    const OPP2: Slot = 41;

    /// Dice in the order they are asked for.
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

    /// `make_game_bh`: the actor with Baleful Hex at (10,7), acting with MOVE; the engine tests'
    /// victim at (12,7) when `victim`.
    fn game(rolls: &'static [i32], victim: bool) -> Ctx<Fixed> {
        let mut pos = Position::blank();
        pos.g.home_playing = true;
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::BalefulHex);
        pos.players[ACTOR as usize] = PlayerData::new([6, 3, 3, 4, 8], skills, PropSet::EMPTY);
        pos.board.set_coord(ACTOR, Coord::new(10, 7));
        pos.board.set_state(ACTOR, PState(STANDING | BIT_ACTIVE));
        pos.acting.slot = ACTOR;
        pos.acting.action = Some(PlayerAction::Move);
        if victim {
            pos.board.set_coord(OPP, Coord::new(12, 7));
            pos.board.set_state(OPP, PState(STANDING | BIT_ACTIVE));
        }
        Ctx { pos, dice: Fixed(rolls, 0), path: Path::EMPTY }
    }

    fn entry() -> Entry {
        let mut e = Entry::new(StepId::BalefulHex);
        set_param(&mut e, &Param { key: K::GotoLabelOnFailure, v: Label::END_SELECTING as i32 });
        e
    }

    fn run(c: &mut Ctx<Fixed>, e: &mut Entry, a: Option<Action>) -> Flow {
        let mut fx = Box::new(Fx::new());
        let flow = match a {
            None => start(c, e, &mut fx),
            Some(a) => command(c, e, &a, &mut fx),
        };
        assert!(fx.pushed().is_empty() && fx.published(0).is_none());
        flow
    }

    fn hexed(c: &Ctx<Fixed>, s: Slot) -> bool {
        let ps = c.pos.board.state(s).unwrap();
        ps.is_confused() && !ps.is_active() && c.pos.g.overlay.has(s, ov::HEX)
    }

    /// engine: step_baleful_hex.rs::no_skill_returns_next_step
    /// engine: step_baleful_hex.rs::no_eligible_targets_returns_next_step
    #[test]
    fn without_the_skill_or_a_target_it_goes_on() {
        let mut c = game(&[], true);
        c.pos.players[ACTOR as usize].set_skills(SkillSet::EMPTY);
        assert_eq!(run(&mut c, &mut entry(), None), Flow::Next);
        let mut c = game(&[], true);
        c.pos.used[ACTOR as usize].insert(SkillId::BalefulHex);
        assert_eq!(run(&mut c, &mut entry(), None), Flow::Next);
        let mut c = game(&[], false);
        assert_eq!(run(&mut c, &mut entry(), None), Flow::Next);
        // Six steps away is out of range.
        c.pos.board.set_coord(OPP, Coord::new(16, 7));
        assert_eq!(run(&mut c, &mut entry(), None), Flow::Next);
        assert_eq!(c.dice.1, 0);
        // A box square within five steps counts, as the engine's coordinates do.
        let mut c = game(&[6], false);
        c.pos.board.set_coord(ACTOR, Coord::new(25, 7));
        c.pos.board.set_coord(OPP, Coord::new(crate::geom::RSV_AWAY_X, 3));
        let mut e = entry();
        assert_eq!(run(&mut c, &mut e, None), Flow::Next);
        assert_eq!((chosen(&e), c.dice.1), (OPP, 1));
        assert!(c.pos.g.overlay.has(OPP, ov::HEX));
    }

    /// engine: step_baleful_hex.rs::end_turn_goes_to_label
    #[test]
    fn the_end_goes_to_the_failure_label_and_spends_the_skill() {
        for key in [K::EndTurn, K::EndPlayerAction] {
            let mut c = game(&[], true);
            let mut e = entry();
            set_param(&mut e, &Param { key, v: 1 });
            assert_eq!(run(&mut c, &mut e, None), Flow::Goto(Label::END_SELECTING));
            assert!(c.pos.used[ACTOR as usize].has(SkillId::BalefulHex));
            assert_eq!(c.dice.1, 0);
        }
    }

    /// engine: step_baleful_hex.rs::success_confuses_and_deactivates_target
    /// engine: step_baleful_hex.rs::successful_hex_grants_has_to_miss_turn_property
    #[test]
    fn a_success_hexes_the_only_target() {
        let mut c = game(&[4], true);
        let mut e = entry();
        assert_eq!(run(&mut c, &mut e, None), Flow::Next);
        assert!(hexed(&c, OPP));
        assert!(c.pos.has_to_miss_turn(OPP));
        assert!(c.pos.used[ACTOR as usize].has(SkillId::BalefulHex));
        assert_eq!((chosen(&e), e.p[ROLL]), (OPP, 4));
    }

    /// engine: step_baleful_hex.rs::failure_does_not_confuse
    #[test]
    fn a_failure_without_a_re_roll_spends_the_skill() {
        let mut c = game(&[1], true);
        assert_eq!(run(&mut c, &mut entry(), None), Flow::Next);
        assert!(!c.pos.board.state(OPP).unwrap().is_confused());
        assert!(!c.pos.g.overlay.has(OPP, ov::HEX));
        assert!(c.pos.used[ACTOR as usize].has(SkillId::BalefulHex));
    }

    /// engine: step_baleful_hex.rs::failed_roll_with_team_reroll_available_offers_reroll_and_does_not_mark_skill_used
    /// engine: step_baleful_hex.rs::declining_reroll_marks_skill_used_and_returns_next_step
    #[test]
    fn a_failure_offers_the_team_re_roll() {
        let mut c = game(&[1], true);
        c.pos.turn[0].rerolls = 1;
        let mut e = entry();
        assert_eq!(run(&mut c, &mut e, None), Flow::Continue);
        assert_eq!(reroll::action_of(e.p[RR], 0), BALEFUL_HEX);
        assert_eq!(reroll::source_of(e.p[RR], 0), reroll::source::TEAM);
        assert!(!c.pos.used[ACTOR as usize].has(SkillId::BalefulHex));
        assert_eq!(run(&mut c, &mut e, Some(Action::new(act::DECLINE_RE_ROLL, 0, 0))), Flow::Next);
        assert!(c.pos.used[ACTOR as usize].has(SkillId::BalefulHex));
        assert_eq!(c.dice.1, 1);
        // Accepted: the team re-roll is spent and the hex rolled again.
        let mut c = game(&[1, 5], true);
        c.pos.turn[0].rerolls = 1;
        let mut e = entry();
        assert_eq!(run(&mut c, &mut e, None), Flow::Continue);
        assert_eq!(run(&mut c, &mut e, Some(Action::new(act::USE_RE_ROLL, 0, 0))), Flow::Next);
        assert!(hexed(&c, OPP));
        assert_eq!(c.pos.turn[0].rerolls, 0);
    }

    /// The BALEFUL_HEX player choice with two targets: the step waits; the empty choice goes on;
    /// the chosen player is hexed.
    #[test]
    fn two_targets_ask_for_the_choice() {
        let two = |rolls: &'static [i32]| {
            let mut c = game(rolls, true);
            c.pos.board.set_coord(OPP2, Coord::new(8, 8));
            c.pos.board.set_state(OPP2, PState(STANDING | BIT_ACTIVE));
            c
        };
        let mut c = two(&[]);
        let mut e = entry();
        assert_eq!(run(&mut c, &mut e, None), Flow::Continue);
        assert_eq!(run(&mut c, &mut e, Some(Action::new(act::SELECT_NONE, 0, 0))), Flow::Next);
        assert!(!c.pos.used[ACTOR as usize].has(SkillId::BalefulHex));
        let mut c = two(&[6]);
        let mut e = entry();
        assert_eq!(run(&mut c, &mut e, None), Flow::Continue);
        assert_eq!(run(&mut c, &mut e, Some(Action::new(act::SELECT_PLAYER, OPP2 as i16, 0))), Flow::Next);
        assert!(hexed(&c, OPP2) && !c.pos.board.state(OPP).unwrap().is_confused());
    }

    /// engine: step_baleful_hex.rs::the_roll_commits_the_target_selection
    #[test]
    fn the_roll_commits_the_target_selection() {
        let rolls: [&'static [i32]; 2] = [&[1], &[4]];
        for r in rolls {
            let mut c = game(r, true);
            c.pos.target = Some(crate::state::TargetSel::NEW);
            run(&mut c, &mut entry(), None);
            assert!(c.pos.target.unwrap().committed);
        }
        let mut c = game(&[], false);
        c.pos.target = Some(crate::state::TargetSel::NEW);
        run(&mut c, &mut entry(), None);
        assert!(!c.pos.target.unwrap().committed);
    }

    /// engine: step_baleful_hex.rs::hex_confuses_and_a_ttm_sets_ttm_used
    #[test]
    fn the_action_is_marked_used() {
        for (action, flag) in [
            (PlayerAction::ThrowTeamMate, td::TTM_USED),
            (PlayerAction::PassMove, td::PASS_USED),
            (PlayerAction::FoulMove, td::FOUL_USED),
            (PlayerAction::KickTeamMate, td::KTM_USED),
            (PlayerAction::HandOver, td::HAND_OVER_USED),
            (PlayerAction::Punt, td::PUNT_USED),
            (PlayerAction::BlitzMove, td::BLITZ_USED),
        ] {
            let mut c = game(&[6], true);
            c.pos.acting.action = Some(action);
            assert_eq!(run(&mut c, &mut entry(), None), Flow::Next);
            assert!(c.pos.turn[0].flag(flag), "{action:?}");
            assert!(hexed(&c, OPP));
        }
        let mut c = game(&[6], true);
        c.pos.acting.action = Some(PlayerAction::Foul);
        let mut props = PropSet::EMPTY;
        props.0[(prop::ALLOWS_ADDITIONAL_FOUL.0 >> 6) as usize] |= 1 << (prop::ALLOWS_ADDITIONAL_FOUL.0 & 63);
        c.pos.players[ACTOR as usize].set_temp_props(props);
        run(&mut c, &mut entry(), None);
        assert!(!c.pos.turn[0].flag(td::FOUL_USED));
    }

    /// engine: step_baleful_hex.rs::set_parameter_wiring
    #[test]
    fn the_parameters_are_stored() {
        let mut e = Entry::new(StepId::BalefulHex);
        for (key, v) in [(K::EndTurn, 1), (K::EndPlayerAction, 1), (K::GotoLabelOnFailure, Label::END_SELECTING as i32)] {
            assert_eq!(set_param(&mut e, &Param { key, v }), Recv::Pass);
        }
        assert_eq!((e.p[FLAGS], e.p[FAILURE]), (F_END_TURN | F_END_PLAYER_ACTION, Label::END_SELECTING as i16));
        set_param(&mut e, &Param { key: K::EndTurn, v: 0 });
        assert_eq!(e.p[FLAGS], F_END_PLAYER_ACTION);
    }
}
