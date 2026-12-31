//! bb2025 `StepTreacherous`: `ffb-engine/src/step/bb2025/step_treacherous.rs`, in full. The
//! sequence is `seqs::treacherous` (the activation, JUMP_UP, STAND_UP, this step labelled END,
//! HANDLE_DROP_PLAYER_CONTEXT, APOTHECARY in the mode DEFENDER).
//!
//! 1. No acting player, or one without Treacherous (the skill itself, `has_skill`) or with it
//!    used (his own set): the next step.
//! 2. `mark_action_used` (as StepBalefulHex's: the turn's flag of the acting player's action).
//! 3. The end of the turn or of the action: the skill marked used, GOTO_LABEL_ON_FAILURE.
//! 4. When he may still try (`!hasActedIgnoringNegativeTraits() || justStoodUp()`): the
//!    team-mate next to him who can be blocked and holds the ball. The ball goes to the acting
//!    player's square, the team-mate takes the stab (`InjuryTypeStab(true, true)`,
//!    `injury::handle_treacherous_stab`), and its drop-player context (no label, not eligible
//!    for Safe Pair of Hands, no armour break required) is published.
//! 5. The skill marked used; the next step. (The report and the sound are not carried.)
//!
//! Every command runs the step again.
//!
//! Unported: a failure label of none at the end (class a); a stab
//! `injury::handle_treacherous_stab` does not hold (class c, refused at entry).
//!
//! Payload: the two flags ([`FLAGS`]) and the failure label ([`FAILURE`]).

use crate::board::{Slot, NO_SLOT};
use crate::dice::Dice;
use crate::enums::{Label, ParamKey as K, PlayerAction, SkillId};
use crate::injury::{handle_treacherous_stab, DropCtx};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::prop;
use crate::reroll::{self, mark_skill_used};
use crate::rules::{Action, Ctx};
use crate::stack::Entry;
use crate::state::{ap, Position};
use crate::steps::baleful_hex::mark_action_used;
use crate::steps::stand_up::MINIMUM_MOVE_TO_STAND_UP;
use crate::steps::Field;

pub const FLAGS: usize = 0;
pub const F_END_TURN: i16 = 1 << 0;
pub const F_END_PLAYER_ACTION: i16 = 1 << 1;
pub const FAILURE: usize = 1;

pub const FIELDS: &[Field] = &[
    Field::bit("endTurn", FLAGS, 0),
    Field::bit("endPlayerAction", FLAGS, 1),
    Field::label("gotoLabelOnFailure", FAILURE),
];
pub const UNSET: &[&str] = &[];

/// `!hasActedIgnoringNegativeTraits() || justStoodUp()` (with FORGONE_COUNTS_AS_ACTED; m37
/// round 6: the negative-trait table of `reroll::has_acted_ignoring_negative_traits`, and Jump
/// Up used for a block action, `ActingPlayer::just_stood_up`).
fn can_try(pos: &Position, slot: Slot) -> bool {
    if !reroll::has_acted_ignoring_negative_traits(pos) {
        return true;
    }
    let jump_up = match reroll::only_skill_with(pos, slot, prop::CAN_STAND_UP_FOR_FREE) {
        Some(s) => s,
        None => {
            // (a) `only_skill_with` is total since m37.
            debug_assert!(false, "reroll::only_skill_with undecided");
            None
        }
    };
    let has_jump_up = jump_up.is_some();
    let jump_up_used = jump_up.is_some_and(|s| pos.acting.used_skills.has(s) || pos.used[slot as usize].has(s));
    let block_action = pos.acting.action.is_some_and(|a| {
        matches!(
            a,
            PlayerAction::Block
                | PlayerAction::ViciousVines
                | PlayerAction::BreatheFire
                | PlayerAction::Chainsaw
                | PlayerAction::Stab
                | PlayerAction::ProjectileVomit
                | PlayerAction::Chomp
        )
    });
    if has_jump_up && jump_up_used && block_action {
        return true;
    }
    let current = pos.acting.current_move;
    let stood_up = (pos.acting.flag(ap::STANDING_UP) || pos.acting.flag(ap::WAS_PRONE))
        && !has_jump_up
        && current == MINIMUM_MOVE_TO_STAND_UP.min(pos.ma(slot)) as i16;
    let for_free = pos.acting.flag(ap::STANDING_UP) && has_jump_up && current == 0;
    stood_up || for_free
}

/// `treacherousTarget`: the first player of the playing team next to `at` who can be blocked
/// and holds the ball (only one can hold it).
fn target(pos: &Position, actor: Slot) -> Slot {
    let at = pos.board.coord(actor);
    if !at.is_some() {
        return NO_SLOT;
    }
    let ball = pos.g.ball;
    if !ball.is_some() || ball == at || (ball.x - at.x).abs() > 1 || (ball.y - at.y).abs() > 1 {
        return NO_SLOT;
    }
    let s = pos.board.player_at(ball);
    if s == NO_SLOT || !pos.is_active_team(s) || !crate::select::has_ball(pos, s) {
        return NO_SLOT;
    }
    if !pos.board.state(s).is_some_and(|st| st.can_be_blocked()) {
        return NO_SLOT;
    }
    s
}

/// `start` (`execute_step`): the position and the entry are restored when it is unported.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let (pos, entry) = (ctx.pos, *e);
    let mut published = None;
    let flow = execute(ctx, e, &mut published);
    if flow == Flow::Unported {
        (ctx.pos, *e) = (pos, entry);
    } else if let Some(v) = published {
        fx.publish(K::DropPlayerContext, v);
    }
    flow
}

fn execute<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, published: &mut Option<i32>) -> Flow {
    let pos = &mut ctx.pos;
    let acting = pos.acting.slot;
    if acting == NO_SLOT {
        return Flow::Next;
    }
    let skill = SkillId::Treacherous;
    if !pos.players[acting as usize].has_skill(skill) || pos.used[acting as usize].has(skill) {
        return Flow::Next;
    }
    mark_action_used(pos, acting);
    if e.p[FLAGS] & (F_END_TURN | F_END_PLAYER_ACTION) != 0 {
        let failure = Label::from_u8(e.p[FAILURE] as u8);
        if failure == Label::None {
            // (a) `seqs::treacherous` pushes the step with the failure label END_SELECTING.
            debug_assert!(false, "a star-skill step without its failure label");
            return Flow::Unported;
        }
        mark_skill_used(pos, acting, skill);
        return Flow::Goto(failure);
    }
    if can_try(pos, acting) {
        let mate = target(pos, acting);
        if mate != NO_SLOT {
            pos.g.ball = pos.board.coord(acting);
            // `ReportSkillUse(acting, Treacherous, true, TREACHEROUS)` before the stab.
            if D::RECORDS {
                ctx.dice.report(crate::report::Rep::SkillUse { slot: acting, skill, used: true, use_: crate::report::su::TREACHEROUS, null_skill: false });
            }
            let Some(injury) = handle_treacherous_stab(ctx, acting, mate) else {
                // (m37 round 6, class c) `handle_treacherous_stab` refuses a team-mate with a
                // chainsaw (who holds the ball here), a stabber with Violent Innovator or an
                // alternate-result stab, and as `handle_stab`: all refused at entry
                // (Treacherous is Hakflem Skuttlespike's star rule; `entry::class_c`).
                debug_assert!(false, "Treacherous with a chainsaw team-mate who can hold the ball, Violent Innovator or a stab modification is refused at entry (entry::class_c)");
                return Flow::Unported;
            };
            let context = DropCtx {
                injury,
                end_turn: false,
                eligible_for_safe_pair_of_hands: false,
                requires_armour_break: false,
                already_dropped: false,
                end_turn_without_knockdown: false,
            };
            *published = Some(context.pack());
        }
    }
    mark_skill_used(&mut ctx.pos, acting, skill);
    Flow::Next
}

/// `handle_command`: every command runs the step again.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, _a: &Action, fx: &mut Fx) -> Flow {
    start(ctx, e, fx)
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
    use crate::dice::RollKind;
    use crate::enums::{ApothecaryMode, StepId};
    use crate::geom::{Coord, Path};
    use crate::injury::kind;
    use crate::props::PropSet;
    use crate::pstate::{PState, BIT_ACTIVE, STANDING};
    use crate::state::{td, PlayerData, SkillSet};

    const ACTOR: Slot = 0;
    const MATE: Slot = 1;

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

    /// `make_game_with_treacherous`: the actor with Treacherous at (10,7), acting with MOVE; with
    /// `mate`, `add_mate_with_ball` (a team-mate at (11,7) holding the ball).
    fn game(rolls: &'static [i32], mate: bool) -> Ctx<Fixed> {
        let mut pos = Position::blank();
        pos.g.home_playing = true;
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::Treacherous);
        pos.players[ACTOR as usize] = PlayerData::new([6, 3, 3, 4, 8], skills, PropSet::EMPTY);
        pos.board.set_coord(ACTOR, Coord::new(10, 7));
        pos.board.set_state(ACTOR, PState(STANDING | BIT_ACTIVE));
        pos.acting.slot = ACTOR;
        pos.acting.action = Some(PlayerAction::Move);
        if mate {
            pos.players[MATE as usize] = PlayerData::new([6, 3, 3, 4, 8], SkillSet::EMPTY, PropSet::EMPTY);
            pos.board.set_coord(MATE, Coord::new(11, 7));
            pos.board.set_state(MATE, PState(STANDING | BIT_ACTIVE));
            pos.g.ball = Coord::new(11, 7);
            pos.g.ball_in_play = true;
            pos.g.ball_moving = false;
        }
        Ctx { pos, dice: Fixed(rolls, 0), path: Path::EMPTY }
    }

    fn run(c: &mut Ctx<Fixed>, e: &mut Entry) -> (Flow, Option<DropCtx>) {
        let mut fx = Box::new(Fx::new());
        let flow = start(c, e, &mut fx);
        let context = match fx.published(0) {
            Some(Param { key: K::DropPlayerContext, v }) => DropCtx::unpack(v),
            Some(other) => panic!("{other:?}"),
            None => None,
        };
        (flow, context)
    }

    /// engine: step_treacherous.rs::no_skill_returns_next_step; a used Treacherous the same.
    #[test]
    fn without_the_skill_it_goes_on() {
        let mut c = game(&[], true);
        c.pos.players[ACTOR as usize].set_skills(SkillSet::EMPTY);
        assert_eq!(run(&mut c, &mut Entry::new(StepId::Treacherous)), (Flow::Next, None));
        let mut c = game(&[], true);
        c.pos.used[ACTOR as usize].insert(SkillId::Treacherous);
        assert_eq!(run(&mut c, &mut Entry::new(StepId::Treacherous)), (Flow::Next, None));
        assert_eq!(c.pos.g.ball, Coord::new(11, 7));
    }

    /// engine: step_treacherous.rs::end_turn_goes_to_label_and_marks_used (the skill-wasted
    /// report of `end_turn_adds_skill_wasted_report` is not carried).
    #[test]
    fn the_end_goes_to_the_failure_label_and_spends_the_skill() {
        let mut c = game(&[], true);
        let mut e = Entry::new(StepId::Treacherous);
        set_param(&mut e, &Param { key: K::GotoLabelOnFailure, v: Label::END_SELECTING as i32 });
        set_param(&mut e, &Param { key: K::EndTurn, v: 1 });
        assert_eq!(run(&mut c, &mut e), (Flow::Goto(Label::END_SELECTING), None));
        assert!(c.pos.used[ACTOR as usize].has(SkillId::Treacherous));
        assert_eq!(c.dice.1, 0);
    }

    /// engine: step_treacherous.rs::no_adjacent_target_returns_next_step_and_marks_used,
    /// `has_acted_skips_target_search`, `a_moving_ball_is_not_held`.
    #[test]
    fn without_a_team_mate_holding_the_ball_the_skill_is_spent() {
        let mut c = game(&[], false);
        assert_eq!(run(&mut c, &mut Entry::new(StepId::Treacherous)), (Flow::Next, None));
        assert!(c.pos.used[ACTOR as usize].has(SkillId::Treacherous));
        let mut c = game(&[], true);
        c.pos.acting.set_flag(ap::HAS_MOVED, true);
        assert_eq!(run(&mut c, &mut Entry::new(StepId::Treacherous)), (Flow::Next, None));
        assert!(c.pos.used[ACTOR as usize].has(SkillId::Treacherous));
        let mut c = game(&[], true);
        c.pos.g.ball_moving = true;
        assert_eq!(run(&mut c, &mut Entry::new(StepId::Treacherous)), (Flow::Next, None));
        // An opponent with the ball is no team-mate.
        let mut c = game(&[], true);
        c.pos.board.set_coord(MATE, Coord::NONE);
        c.pos.board.set_coord(40, Coord::new(11, 7));
        c.pos.board.set_state(40, PState(STANDING));
        assert_eq!(run(&mut c, &mut Entry::new(StepId::Treacherous)), (Flow::Next, None));
    }

    /// engine: step_treacherous.rs::target_with_ball_publishes_drop_player_context (the
    /// skill-use report of `target_with_ball_adds_skill_use_treacherous_report` is not carried),
    /// `a_player_who_just_stood_up_may_stab`: the ball goes to the actor, the team-mate is
    /// stabbed (the plain stab, the actor its attacker, a context without a label that does not
    /// ask for an armour break), the skill is spent.
    #[test]
    fn the_team_mate_with_the_ball_is_stabbed() {
        let mut c = game(&[6, 6, 4, 4], true);
        c.pos.players[MATE as usize].stats[crate::state::stat::AV] = 2;
        let (flow, d) = run(&mut c, &mut Entry::new(StepId::Treacherous));
        assert_eq!(flow, Flow::Next);
        let d = d.unwrap();
        assert_eq!((d.injury.defender, d.injury.attacker, d.injury.kind, d.injury.mode), (MATE, ACTOR, kind::TREACHEROUS, ApothecaryMode::Defender));
        assert_eq!((d.injury.armor_broken, d.injury.base), (true, crate::pstate::KNOCKED_OUT));
        assert!(!d.requires_armour_break && !d.eligible_for_safe_pair_of_hands && !d.end_turn);
        assert_eq!(kind::context_label(d.injury.kind, d.injury.mode), None);
        assert_eq!(c.pos.g.ball, Coord::new(10, 7));
        assert!(c.pos.used[ACTOR as usize].has(SkillId::Treacherous));
        // Armour that held: no injury, still a context.
        let mut c = game(&[1, 1], true);
        let (_, d) = run(&mut c, &mut Entry::new(StepId::Treacherous));
        assert_eq!(d.unwrap().injury.base, crate::pstate::UNKNOWN);
        // A player who has just stood up (prone, three squares spent) may still stab.
        let mut c = game(&[1, 1], true);
        c.pos.acting.set_flag(ap::WAS_PRONE, true);
        c.pos.acting.set_flag(ap::HAS_MOVED, true);
        c.pos.acting.current_move = 3;
        assert!(run(&mut c, &mut Entry::new(StepId::Treacherous)).1.is_some());
    }

    /// engine: step_treacherous.rs::kick_em_blitz_marks_blitz_used, `kick_team_mate_marks_ktm_used`,
    /// `punt_marks_punt_used`; the declared PASS_MOVE marks the pass.
    #[test]
    fn the_action_is_marked_used() {
        for (action, flag) in [
            (PlayerAction::KickTeamMate, td::KTM_USED),
            (PlayerAction::Punt, td::PUNT_USED),
            (PlayerAction::PassMove, td::PASS_USED),
        ] {
            let mut c = game(&[], false);
            c.pos.acting.action = Some(action);
            run(&mut c, &mut Entry::new(StepId::Treacherous));
            assert!(c.pos.turn[0].flag(flag), "{action:?}");
        }
        let mut c = game(&[], false);
        c.pos.acting.action = Some(PlayerAction::KickEmBlitz);
        run(&mut c, &mut Entry::new(StepId::Treacherous));
        assert!(c.pos.turn[0].flag(td::BLITZ_USED));
    }

    /// engine: step_treacherous.rs::a_used_negative_trait_does_not_count_as_acting (m37 round
    /// 6): a used Bone Head of the activation leaves him free to stab.
    /// `a_used_skill_counts_as_acting`: a used skill that is no negative trait counts as acting,
    /// no stab, the skill spent.
    #[test]
    fn a_used_negative_trait_does_not_count_as_acting() {
        let mut c = game(&[1, 1], true);
        c.pos.acting.used_skills.insert(SkillId::BoneHead);
        let (flow, d) = run(&mut c, &mut Entry::new(StepId::Treacherous));
        assert_eq!(flow, Flow::Next);
        assert_eq!(d.unwrap().injury.defender, MATE);
        assert_eq!((c.dice.1, c.pos.g.ball), (2, Coord::new(10, 7)));
        let mut c = game(&[], true);
        c.pos.acting.used_skills.insert(SkillId::Sprint);
        assert_eq!(run(&mut c, &mut Entry::new(StepId::Treacherous)), (Flow::Next, None));
        assert!(c.pos.used[ACTOR as usize].has(SkillId::Treacherous));
        assert_eq!((c.dice.1, c.pos.g.ball), (0, Coord::new(11, 7)));
    }

    /// A team-mate with a chainsaw who holds the ball: refused at entry (m37 round 6,
    /// `entry::class_c`, the team gate).
    #[test]
    fn a_chainsaw_team_mate_is_refused_at_entry() {
        let mut c = game(&[], true);
        c.pos.acting.action = Some(PlayerAction::PassMove);
        let mut s = SkillSet::EMPTY;
        s.insert(SkillId::Chainsaw);
        c.pos.players[MATE as usize].set_skills(s);
        assert!(crate::entry::class_c(&c.pos).is_some());
        crate::entry::assert_refused_at_entry((Flow::Unported, None), || run(&mut c, &mut Entry::new(StepId::Treacherous)));
    }

    /// engine: step_treacherous.rs::set_parameter_wiring.
    #[test]
    fn the_parameters_are_stored() {
        let mut e = Entry::new(StepId::Treacherous);
        assert_eq!(set_param(&mut e, &Param { key: K::GotoLabelOnFailure, v: Label::END_SELECTING as i32 }), Recv::Pass);
        assert_eq!(set_param(&mut e, &Param { key: K::EndTurn, v: 1 }), Recv::Pass);
        assert_eq!(set_param(&mut e, &Param { key: K::EndPlayerAction, v: 1 }), Recv::Pass);
        assert_eq!(e.p[..2], [F_END_TURN | F_END_PLAYER_ACTION, Label::END_SELECTING as i16]);
        set_param(&mut e, &Param { key: K::EndTurn, v: 0 });
        assert_eq!(e.p[FLAGS], F_END_PLAYER_ACTION);
    }

    /// The TREACHEROUS kind round-trips through `Injury::pack` and `DropCtx::pack`, and
    /// StepHandleDropPlayerContext publishes it as the plain stab and goes on (no label).
    #[test]
    fn the_treacherous_kind_packs_and_is_published_as_the_stab() {
        let i = crate::injury::Injury { defender: MATE, mode: ApothecaryMode::Defender, base: crate::pstate::UNKNOWN, armor_broken: false, attacker: ACTOR, request: false, kind: kind::TREACHEROUS };
        assert_eq!(crate::injury::Injury::unpack(i.pack()), Some(i));
        let d = DropCtx { injury: i, end_turn: false, eligible_for_safe_pair_of_hands: false, requires_armour_break: false, already_dropped: false, end_turn_without_knockdown: false };
        assert_eq!(DropCtx::unpack(d.pack()), Some(d));
        assert!(kind::may_have_no_injury(kind::TREACHEROUS));
        // Without an attacker or in another mode the code is no kind.
        assert_eq!(crate::injury::Injury::unpack(crate::injury::Injury { attacker: NO_SLOT, ..i }.pack()), None);
        let mut c = game(&[], true);
        let mut e = Entry::new(StepId::HandleDropPlayerContext);
        assert_eq!(crate::steps::handle_drop_player_context::set_param(&mut e, &Param { key: K::DropPlayerContext, v: d.pack() }), Recv::Consumed);
        let mut fx = Box::new(Fx::new());
        assert_eq!(crate::steps::handle_drop_player_context::start(&mut c, &mut e, &mut fx), Flow::Next);
        let mut stab = None;
        let mut k = 0;
        while let Some(p) = fx.published(k) {
            if p.key == K::InjuryResult {
                stab = crate::injury::Injury::unpack(p.v);
            }
            k += 1;
        }
        assert_eq!(stab, Some(crate::injury::Injury { kind: kind::STAB, ..i }));
        assert!(c.pos.board.state(MATE).is_some_and(|s| s.base() == crate::pstate::PRONE));
    }
}
