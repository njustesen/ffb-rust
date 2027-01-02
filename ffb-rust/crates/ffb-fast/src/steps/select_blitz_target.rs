//! bb2025 `StepSelectBlitzTarget`: `ffb-engine/src/step/bb2025/step_select_blitz_target.rs`, the
//! first step of the SelectBlitzTarget sequence.
//!
//! Ported: the end of the turn or of the action (the stack is cleared, the EndPlayerAction
//! sequence pushed); no selection yet (nobody can be blocked: the selection is skipped; else the
//! turn mode becomes SELECT_BLITZ_TARGET and the step waits); the acting player selected (the
//! selection is cancelled, or the step waits for the confirmation of a player who has acted);
//! an opponent selected (he is marked, the target selection is made, committed when the acting
//! player has acted, and the folded blitz target is set; a used skill goes into the target
//! selection, and Frenzied Rush and Slashing Nails grant their tracked enhancement).
//!
//! Unported: the commands other than the selection, the end of the turn and a used skill that
//! is no special (a special's skill, the team mate's wisdom, the confirmation, a changed
//! declaration); a used skill with another enhancement; a Squig Rage player wherever the
//! engine asks the service; a player who can carry a partner cancelling the selection.
//!
//! Payload: the label, the selected player (slot + 1, 0 = none), end player action, end turn,
//! confirmed with the used skill (`SkillId` + 1 above bit 0), check forgo.

use crate::acting::acted;
use crate::board::{Slot, NO_SLOT, SLOTS};
use crate::dice::Dice;
use crate::enums::{Label, ParamKey, SkillId, TurnMode};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::prop;
use crate::rules::{act, Action, Ctx};
use crate::seqs;
use crate::stack::Entry;
use crate::state::{ts, Position, TargetSel};
use crate::steps::end_turn::set_turn_mode;
use crate::steps::{Field, FieldKind};

pub const GOTO_ON_END: usize = 0;
/// `selected_player_id`: slot + 1, 0 = none.
pub const SELECTED: usize = 1;
pub const END_PLAYER_ACTION: usize = 2;
pub const END_TURN: usize = 3;
/// Bit 0: `confirmed`. Bits 1 to 8: `used_skill`, `SkillId` + 1 (0 = none).
pub const CONFIRMED: usize = 4;
const F_CONFIRMED: i16 = 1;
const SKILL_SHIFT: u8 = 1;
pub const CHECK_FORGO: usize = 5;

pub const FIELDS: &[Field] = &[
    Field::label("gotoLabelOnEnd", GOTO_ON_END),
    Field::new("playerId", SELECTED, FieldKind::Player, 0).plus_one(),
    Field::flag("endPlayerAction", END_PLAYER_ACTION),
    Field::flag("endTurn", END_TURN),
    Field::bit("confirmed", CONFIRMED, 0),
    Field::new("skill", CONFIRMED, FieldKind::Skill, 0).plus_one().packed(SKILL_SHIFT, 8),
    Field::flag("checkForgo", CHECK_FORGO),
];
pub const UNSET: &[&str] = &[];

/// The used skill (`used_skill`), if any.
fn used_skill(e: &Entry) -> Option<SkillId> {
    match (e.p[CONFIRMED] >> SKILL_SHIFT) & 0xff {
        0 => None,
        n => Some(SkillId::from_u8(n as u8 - 1)),
    }
}

/// The specials whose CLIENT_USE_SKILL pushes this step back under their sequence
/// (`special_sequence`, the newest revision: I'll Carry You is on).
fn special(skill: SkillId) -> bool {
    let p = crate::props::skill_props(skill);
    p.has(prop::CAN_STAB_TEAM_MATE_FOR_BALL)
        || p.has(prop::CAN_MOVE_OPEN_TEAM_MATE)
        || p.has(prop::CAN_MAKE_OPPONENT_MISS_TURN)
        || p.has(prop::CAN_STEAL_BALL_FROM_OPPONENT)
        || p.has(prop::CAN_GAZE_AUTOMATICALLY)
        || p.has(prop::CAN_BLAST_REMOTE_PLAYER)
        || p.has(prop::CAN_GET_BALL_ON_GROUND)
        || p.has(prop::CAN_CARRY_PARTNER)
}

/// `SkillId::enhancement_skills` is not empty.
fn has_enhancements(skill: SkillId) -> bool {
    matches!(
        skill,
        SkillId::FrenziedRush | SkillId::SlashingNails | SkillId::ShotToNothing | SkillId::ExcuseMeAreYouAZoat | SkillId::IllCarryYou
    )
}

/// `has_standing_opponents`: any player of the team that is not playing, on the pitch, whose
/// state can be blocked.
fn has_standing_opponents(pos: &Position) -> bool {
    let mut s = 0;
    while s < SLOTS {
        let o = s as Slot;
        s += 1;
        if pos.is_active_team(o) {
            continue;
        }
        let c = pos.board.coord(o);
        if c.is_some() && c.is_on_pitch() && pos.board.state(o).is_some_and(|ps| ps.can_be_blocked()) {
            return true;
        }
    }
    false
}

/// `game.set_turn_mode(last_turn_mode)` when there is a last turn mode.
fn restore_turn_mode(pos: &mut Position) {
    if let Some(last) = pos.g.last_turn_mode {
        set_turn_mode(pos, last);
    }
}

/// `declared_action_change::has_acted_apart_from_roll`: `acted()` for a player without the
/// Squig Rage roll; with it the service is asked, which is not ported.
fn has_acted_apart_from_roll(pos: &Position) -> Option<bool> {
    let slot = pos.acting.slot;
    if slot != NO_SLOT && pos.players[slot as usize].has_prop(prop::REQUIRES_RAGE_ROLL_BEFORE_DECLARING_ACTION) {
        return None;
    }
    Some(acted(pos))
}

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let pos = &mut ctx.pos;
    if e.p[END_PLAYER_ACTION] != 0 || e.p[END_TURN] != 0 {
        restore_turn_mode(pos);
        fx.clear_stack();
        seqs::end_player_action(
            fx,
            &seqs::EndPlayerActionParams {
                feeding_allowed: false,
                end_player_action: true,
                end_turn: e.p[END_TURN] != 0,
                check_forgo: e.p[CHECK_FORGO] != 0,
            },
        );
        return Flow::Next;
    }
    let acting = pos.acting.slot;
    if acting == NO_SLOT {
        return Flow::Next;
    }
    if e.p[SELECTED] == 0 {
        if !has_standing_opponents(pos) {
            pos.target = Some(TargetSel { status: ts::SKIPPED, ..TargetSel::NEW });
            return Flow::Next;
        }
        if pos.g.turn_mode != TurnMode::SelectBlitzTarget {
            // The engine writes the last turn mode itself before the setter; with no turn mode
            // the two differ.
            if pos.g.turn_mode_null {
                // (a) Only the bridge's converter sets it; a fast game always has a turn mode.
                debug_assert!(false, "a game without a turn mode");
                return Flow::Unported;
            }
            set_turn_mode(pos, TurnMode::SelectBlitzTarget);
        }
        // `DialogSelectBlitzTargetParameter`, the timer running.
        if D::RECORDS {
            crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::SELECT_BLITZ_TARGET, false);
        }
        return Flow::Continue;
    }
    let selected = (e.p[SELECTED] - 1) as Slot;
    if selected == acting {
        // The withdrawal after a Squig Rage roll, and `has_acted_apart_from_roll`.
        let Some(has_acted) = has_acted_apart_from_roll(pos) else {
            debug_assert!(false, "Squig Rage is refused at entry (entry::class_c)");
            return Flow::Unported;
        };
        if has_acted && e.p[CONFIRMED] & F_CONFIRMED == 0 {
            // The confirmation dialog (`DialogConfirmEndActionParameter`, the timer running).
            if D::RECORDS {
                crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::CONFIRM_END_ACTION, false);
            }
            return Flow::Continue;
        }
        // A carried partner is put back first.
        if pos.players[acting as usize].has_prop(prop::CAN_CARRY_PARTNER) {
            debug_assert!(false, "I'll Carry You is refused at entry (entry::class_c)");
            return Flow::Unported;
        }
        restore_turn_mode(pos);
        pos.target = Some(TargetSel { status: ts::CANCELED, ..TargetSel::NEW });
        return Flow::Goto(Label::from_u8(e.p[GOTO_ON_END] as u8));
    }
    // Only a player of the other team is a target.
    if pos.is_active_team(selected) {
        return Flow::Continue;
    }
    let Some(has_acted) = has_acted_apart_from_roll(pos) else {
        debug_assert!(false, "Squig Rage is refused at entry (entry::class_c)");
        return Flow::Unported;
    };
    let mut target = TargetSel { status: ts::SELECTED, selected, committed: has_acted, ..TargetSel::NEW };
    let mut players = pos.players;
    if let Some(skill) = used_skill(e) {
        target.used_skills.insert(skill);
        // `add_skill_enhancement`: the tracked enhancements of Frenzied Rush, Slashing Nails and
        // (m37 r12) Shot to Nothing and (m37 r17) Excuse Me, Are You a Zoat?'s Hypnotic Gaze
        // (the table of the grant; a grant of the same skill the player already holds stays,
        // as the engine's second add changes nothing). Left: another grant held, or a skill
        // the player lacks (I'll Carry You is a special: refused above).
        let grant = crate::players::Grant { slot: acting, skill };
        if has_enhancements(skill) && players.grant() != Some(grant) {
            // (m37 r18, class a) I'll Carry You is refused above; a Wisdom grant is held next to
            // the tracked one (players.rs grant list); no other tracked grant is held (each is
            // the acting player's and goes when he stops acting: special_effect.rs `zap_player`);
            // the player holds the skill he used and no other tracked skill (one star special
            // rule each); every table makes the grant (`players::derive`, the bridge's keep).
            if !matches!(skill, SkillId::FrenziedRush | SkillId::SlashingNails | SkillId::ShotToNothing | SkillId::ExcuseMeAreYouAZoat)
                || !players.grant_tracked(acting)
                || players.grant() != Some(grant)
            {
                debug_assert!(false, "SelectBlitzTarget: a tracked grant the table cannot make");
                return Flow::Unported;
            }
        }
    }
    pos.players = players;
    // `ReportSelectBlitzTarget(acting, selected)`, then the skill uses of a used skill's
    // enhancement (three independent ifs on its properties).
    if D::RECORDS {
        use crate::report::{su, Rep};
        ctx.dice.report(Rep::SelectBlitzTarget { attacker: acting, defender: selected });
        if let Some(skill) = used_skill(e).filter(|&s| has_enhancements(s)) {
            let p = crate::props::skill_props(skill);
            for (property, use_) in [
                (prop::CAN_GAIN_FRENZY_FOR_BLITZ, su::GAIN_FRENZY_FOR_BLITZ),
                (prop::CAN_GAIN_CLAWS_FOR_BLITZ, su::GAIN_CLAWS_FOR_BLITZ),
                (prop::CAN_AVOID_DODGING, su::AVOID_DODGING),
            ] {
                if p.has(property) {
                    ctx.dice.report(Rep::SkillUse { slot: acting, skill, used: true, use_, null_skill: false });
                }
            }
        }
    }
    let pos = &mut ctx.pos;
    restore_turn_mode(pos);
    if let Some(state) = pos.board.state(selected) {
        pos.board.set_state(selected, state.change_selected_blitz_target(true));
    }
    pos.target = Some(target);
    pos.folded_blitz_target = selected;
    Flow::Next
}

/// `handle_command`.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    match a.kind {
        act::SELECT_PLAYER => {
            if a.a < 0 || a.a >= SLOTS as i16 {
                return Flow::Unported;
            }
            e.p[SELECTED] = a.a + 1;
        }
        act::END_TURN => {
            e.p[END_TURN] = 1;
            e.p[CHECK_FORGO] = 1;
        }
        // CLIENT_USE_SKILL: a special's skill pushes this step back under its sequence (not
        // ported); any other used skill is kept; a declined one reruns the step.
        act::USE_SKILL => {
            if a.a != 0 {
                if a.b < 0 || a.b as usize >= SkillId::COUNT {
                    return Flow::Unported;
                }
                let skill = SkillId::from_u8(a.b as u8);
                if special(skill) {
                    return Flow::Unported;
                }
                let before = *e;
                e.p[CONFIRMED] = (e.p[CONFIRMED] & F_CONFIRMED) | (skill as i16 + 1) << SKILL_SHIFT;
                let flow = start(ctx, e, fx);
                if flow == Flow::Unported {
                    *e = before;
                }
                return flow;
            }
        }
        _ => return Flow::Unported,
    }
    start(ctx, e, fx)
}

/// `set_parameter` with `consumes_parameter`: END_PLAYER_ACTION alone is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::EndTurn => e.p[END_TURN] = (p.v != 0) as i16,
        ParamKey::EndPlayerAction => {
            e.p[END_PLAYER_ACTION] = (p.v != 0) as i16;
            return Recv::Consumed;
        }
        ParamKey::CheckForgo => e.p[CHECK_FORGO] = (p.v != 0) as i16,
        ParamKey::GotoLabelOnEnd => e.p[GOTO_ON_END] = p.v as i16,
        _ => {}
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::{PlayerAction, StepId};
    use crate::geom::{Coord, Path};
    use crate::pstate::{PState, BIT_ACTIVE, BIT_SELECTED_BLITZ_TARGET, MOVING, PRONE, STANDING};
    use crate::state::ap;

    const ATT: Slot = 1;
    const DEF: Slot = 40;

    /// The blitzer on (5, 5), an opponent far away on (15, 7).
    fn game() -> Ctx<SeededDice> {
        let mut pos = Position::blank();
        pos.g.home_playing = true;
        pos.g.turn_mode = TurnMode::Regular;
        pos.g.turn_mode_null = false;
        pos.acting.slot = ATT;
        pos.acting.action = Some(PlayerAction::BlitzMove);
        pos.board.set_coord(ATT, Coord::new(5, 5));
        pos.board.set_state(ATT, PState(MOVING | BIT_ACTIVE));
        pos.board.set_coord(DEF, Coord::new(15, 7));
        pos.board.set_state(DEF, PState(STANDING | BIT_ACTIVE));
        Ctx { pos, dice: SeededDice::new(1), path: Path::EMPTY }
    }

    fn step() -> Entry {
        Entry::new(StepId::SelectBlitzTarget).with(GOTO_ON_END, Label::END_BLITZING as i16)
    }

    fn select(c: &mut Ctx<SeededDice>, e: &mut Entry, slot: Slot) -> Flow {
        let mut fx = Box::new(Fx::new());
        let flow = command(c, e, &Action::new(act::SELECT_PLAYER, slot as i16, 0), &mut fx);
        assert!(fx.pushed().is_empty());
        assert_eq!(c.dice.calls, 0);
        flow
    }

    /// `no_selection_with_a_standing_opponent_waits`: the turn mode is SELECT_BLITZ_TARGET, the
    /// mode before it the last one; a second start changes nothing.
    #[test]
    fn with_an_opponent_to_blitz_the_step_waits() {
        let mut c = game();
        let mut e = step();
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert_eq!((c.pos.g.turn_mode, c.pos.g.last_turn_mode), (TurnMode::SelectBlitzTarget, Some(TurnMode::Regular)));
        assert!(c.pos.target.is_none());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert_eq!((c.pos.g.turn_mode, c.pos.g.last_turn_mode), (TurnMode::SelectBlitzTarget, Some(TurnMode::Regular)));
        assert_eq!(e, step());
    }

    /// `no_standing_opponent_skips_the_selection`: a prone opponent, or one off the pitch.
    #[test]
    fn with_nobody_to_blitz_the_selection_is_skipped() {
        let mut c = game();
        c.pos.board.set_state(DEF, PState(PRONE));
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut step(), &mut fx), Flow::Next);
        assert_eq!(c.pos.target, Some(TargetSel { status: ts::SKIPPED, ..TargetSel::NEW }));
        assert_eq!(c.pos.g.turn_mode, TurnMode::Regular);
        assert_eq!(c.pos.folded_blitz_target, NO_SLOT);
    }

    /// `selecting_an_opponent_makes_the_target_selection`: the opponent is marked, the selection
    /// is SELECTED and not committed, the turn mode is back, the folded target is set.
    #[test]
    fn an_opponent_becomes_the_target() {
        let mut c = game();
        let mut e = step();
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert_eq!(select(&mut c, &mut e, DEF), Flow::Next);
        assert_eq!(c.pos.target, Some(TargetSel { status: ts::SELECTED, selected: DEF, ..TargetSel::NEW }));
        assert_eq!(c.pos.board.state(DEF), Some(PState(STANDING | BIT_ACTIVE | BIT_SELECTED_BLITZ_TARGET)));
        assert_eq!((c.pos.g.turn_mode, c.pos.g.last_turn_mode), (TurnMode::Regular, Some(TurnMode::SelectBlitzTarget)));
        assert_eq!(c.pos.folded_blitz_target, DEF);
        assert_eq!(e.p[SELECTED], DEF as i16 + 1);
        // A player who has acted commits the selection at once.
        let mut c = game();
        c.pos.acting.set_flag(ap::HAS_MOVED, true);
        assert_eq!(select(&mut c, &mut step(), DEF), Flow::Next);
        assert!(c.pos.target.unwrap().committed);
    }

    /// The engine's CLIENT_USE_SKILL arm (`used_skill`) and the opponent branch's
    /// `add_used_skill` / `add_skill_enhancement`: Frenzied Rush is kept while the step waits;
    /// at the selection it goes into the target selection and its Frenzy is granted (the
    /// table of the grant). A declined skill keeps nothing; a special's skill is not ported.
    #[test]
    fn a_used_skill_is_kept_and_granted_at_the_selection() {
        use crate::state::{PlayerData, SkillSet};
        let mut c = game();
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::FrenziedRush);
        c.pos.players[ATT as usize] = PlayerData::new([6, 3, 3, 4, 9], skills, crate::props::PropSet::EMPTY);
        c.pos.players = c.pos.players.with_own_grants();
        let mut e = step();
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_SKILL, 0, SkillId::FrenziedRush as i16), &mut fx), Flow::Continue);
        assert_eq!(used_skill(&e), None);
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_SKILL, 1, SkillId::FrenziedRush as i16), &mut fx), Flow::Continue);
        assert_eq!(used_skill(&e), Some(SkillId::FrenziedRush));
        assert_eq!(c.pos.players.grant(), None);
        assert_eq!(select(&mut c, &mut e, DEF), Flow::Next);
        assert!(c.pos.target.unwrap().used_skills.has(SkillId::FrenziedRush));
        assert_eq!(c.pos.players.grant(), Some(crate::players::Grant { slot: ATT, skill: SkillId::FrenziedRush }));
        assert!(c.pos.players[ATT as usize].has_skill(SkillId::Frenzy));
        // (m37 r12) Shot to Nothing: its Hail Mary Pass is granted the same way
        // (`enhancement_skills`, step_select_blitz_target.rs :358-367). When the player already
        // holds that grant (from InitSelecting), it stays.
        for granted_before in [false, true] {
            let mut c = game();
            let mut skills = SkillSet::EMPTY;
            skills.insert(SkillId::ShotToNothing);
            c.pos.players[ATT as usize] = PlayerData::new([6, 3, 3, 4, 9], skills, crate::props::PropSet::EMPTY);
            c.pos.players = c.pos.players.with_own_grants();
            if granted_before {
                assert!(c.pos.players.grant_tracked(ATT));
            }
            let mut e = step();
            let a = Action::new(act::USE_SKILL, 1, SkillId::ShotToNothing as i16);
            assert_eq!(command(&mut c, &mut e, &a, &mut fx), Flow::Continue);
            assert_eq!(select(&mut c, &mut e, DEF), Flow::Next);
            assert_eq!(c.pos.players.grant(), Some(crate::players::Grant { slot: ATT, skill: SkillId::ShotToNothing }));
            assert!(c.pos.players[ATT as usize].has_skill(SkillId::HailMaryPass));
        }
        // (m37 r17) The Zoat's skill (no special in bb2025: canGazeAutomaticallyThreeSquaresAway)
        // grants Hypnotic Gaze the same way (the engine's `enhancement_skills` is edition-blind).
        let mut c = game();
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::ExcuseMeAreYouAZoat);
        c.pos.players[ATT as usize] = PlayerData::new([5, 5, 3, 4, 10], skills, crate::props::PropSet::EMPTY);
        c.pos.players = c.pos.players.with_own_grants();
        let mut e = step();
        let a = Action::new(act::USE_SKILL, 1, SkillId::ExcuseMeAreYouAZoat as i16);
        assert_eq!(command(&mut c, &mut e, &a, &mut fx), Flow::Continue);
        assert_eq!(select(&mut c, &mut e, DEF), Flow::Next);
        assert_eq!(c.pos.players.grant(), Some(crate::players::Grant { slot: ATT, skill: SkillId::ExcuseMeAreYouAZoat }));
        assert!(c.pos.players[ATT as usize].has_skill(SkillId::HypnoticGaze));
        assert!(c.pos.players.ungrant());
        assert!(!c.pos.players[ATT as usize].has_skill(SkillId::HypnoticGaze));
        // A special's skill (Raiding Party) pushes this step back under its sequence.
        let mut c = game();
        let a = Action::new(act::USE_SKILL, 1, SkillId::RaidingParty as i16);
        assert_eq!(command(&mut c, &mut step(), &a, &mut fx), Flow::Unported);
    }

    /// (m37 ledger) Slashing Nails (Roxanna; once a half, `canGainClawsForBlitz`): used at the
    /// blitz target selection it goes into the target selection and grants its temporary
    /// enhancement, Claws (`setEnhancements(... Claws)`), until the grant is taken away at the
    /// end of the activation; declined, nothing is kept or granted. engine:
    /// step_select_blitz_target.rs `add_skill_enhancement`.
    // Java: ffb-common/src/main/java/com/fumbbl/ffb/skill/bb2025/special/SlashingNails.java
    #[test]
    fn slashing_nails_grants_claws_for_the_blitz() {
        use crate::state::{PlayerData, SkillSet};
        let nails = || {
            let mut c = game();
            let mut skills = SkillSet::EMPTY;
            skills.insert(SkillId::SlashingNails);
            c.pos.players[ATT as usize] = PlayerData::new([7, 3, 4, 4, 8], skills, crate::props::PropSet::EMPTY);
            c.pos.players = c.pos.players.with_own_grants();
            assert!(c.pos.players[ATT as usize].has_prop(prop::CAN_GAIN_CLAWS_FOR_BLITZ));
            assert!(!c.pos.players[ATT as usize].has_skill(SkillId::Claw));
            c
        };
        let mut fx = Box::new(Fx::new());
        // Declined.
        let mut c = nails();
        let mut e = step();
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_SKILL, 0, SkillId::SlashingNails as i16), &mut fx), Flow::Continue);
        assert_eq!(select(&mut c, &mut e, DEF), Flow::Next);
        assert!(!c.pos.target.unwrap().used_skills.has(SkillId::SlashingNails));
        assert_eq!(c.pos.players.grant(), None);
        assert!(!c.pos.players[ATT as usize].has_skill(SkillId::Claw));
        // Used.
        let mut c = nails();
        let mut e = step();
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_SKILL, 1, SkillId::SlashingNails as i16), &mut fx), Flow::Continue);
        assert_eq!(used_skill(&e), Some(SkillId::SlashingNails));
        assert_eq!(select(&mut c, &mut e, DEF), Flow::Next);
        assert!(c.pos.target.unwrap().used_skills.has(SkillId::SlashingNails));
        assert_eq!(c.pos.players.grant(), Some(crate::players::Grant { slot: ATT, skill: SkillId::SlashingNails }));
        assert!(c.pos.players[ATT as usize].has_skill(SkillId::Claw));
        assert!(c.pos.players[ATT as usize].has_skill(SkillId::SlashingNails));
        assert!(c.pos.players.ungrant());
        assert!(!c.pos.players[ATT as usize].has_skill(SkillId::Claw));
    }

    /// `selecting_a_team_mate_waits`: nothing changes.
    #[test]
    fn a_team_mate_is_no_target() {
        let mut c = game();
        c.pos.board.set_coord(2, Coord::new(6, 6));
        c.pos.board.set_state(2, PState(STANDING | BIT_ACTIVE));
        assert_eq!(select(&mut c, &mut step(), 2), Flow::Continue);
        assert!(c.pos.target.is_none());
        assert_eq!(c.pos.board.state(2), Some(PState(STANDING | BIT_ACTIVE)));
    }

    /// `selecting_the_acting_player_cancels`: the selection is CANCELED and the step jumps to
    /// its label; a player who has acted is asked to confirm first.
    #[test]
    fn the_acting_player_cancels_the_selection() {
        let mut c = game();
        let mut e = step();
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert_eq!(select(&mut c, &mut e, ATT), Flow::Goto(Label::END_BLITZING));
        assert_eq!(c.pos.target, Some(TargetSel { status: ts::CANCELED, ..TargetSel::NEW }));
        assert_eq!(c.pos.g.turn_mode, TurnMode::Regular);
        let mut c = game();
        c.pos.acting.set_flag(ap::HAS_MOVED, true);
        assert_eq!(select(&mut c, &mut step(), ATT), Flow::Continue);
        assert!(c.pos.target.is_none());
        assert_eq!(select(&mut c, &mut step().with(CONFIRMED, 1), ATT), Flow::Goto(Label::END_BLITZING));
    }

    /// `end_turn_command_clears_the_stack_and_ends_the_action`: the turn mode is back, the
    /// EndPlayerAction sequence (no feeding) ends the turn with the forgo check.
    #[test]
    fn the_end_of_the_turn_ends_the_action() {
        let mut c = game();
        let mut e = step();
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert_eq!(command(&mut c, &mut e, &Action::new(act::END_TURN, 0, 0), &mut fx), Flow::Next);
        assert_eq!((e.p[END_TURN], e.p[CHECK_FORGO]), (1, 1));
        assert_eq!(c.pos.g.turn_mode, TurnMode::Regular);
        let mut want = Box::new(Fx::new());
        seqs::end_player_action(
            &mut want,
            &seqs::EndPlayerActionParams { feeding_allowed: false, end_player_action: true, end_turn: true, check_forgo: true },
        );
        assert_eq!(fx.pushed(), want.pushed());
        assert!(c.pos.target.is_none());
    }

    /// `set_parameter`: END_TURN, CHECK_FORGO and the label are stored, END_PLAYER_ACTION is
    /// stored and consumed.
    #[test]
    fn the_parameters_are_stored() {
        let mut e = Entry::new(StepId::SelectBlitzTarget);
        let mut give = |key, v| set_param(&mut e, &Param { key, v });
        assert_eq!(give(ParamKey::EndTurn, 1), Recv::Pass);
        assert_eq!(give(ParamKey::CheckForgo, 1), Recv::Pass);
        assert_eq!(give(ParamKey::GotoLabelOnEnd, Label::END_BLITZING as i32), Recv::Pass);
        assert_eq!(give(ParamKey::EndPlayerAction, 1), Recv::Consumed);
        assert_eq!(give(ParamKey::BlockDefenderId, 3), Recv::Pass);
        assert_eq!(e.p, [Label::END_BLITZING as i16, 0, 1, 1, 0, 1]);
    }

    /// A command the step does not hold is unported and changes nothing.
    #[test]
    fn other_commands_are_unported() {
        let mut c = game();
        let mut e = step();
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::END_PLAYER_ACTION, 0, 0), &mut fx), Flow::Unported);
        assert_eq!(e, step());
        assert_eq!(c.pos.g.turn_mode, TurnMode::Regular);
    }
}
