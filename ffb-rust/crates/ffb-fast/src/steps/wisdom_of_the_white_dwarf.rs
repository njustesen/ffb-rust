//! bb2025 `StepWisdomOfTheWhiteDwarf`: `ffb-engine/src/step/bb2025/step_wisdom_of_the_white_dwarf.rs`,
//! in full.
//!
//! No acting player, or one without a square: the next step. Without a chosen team-mate: the
//! team-mates within two squares (`find_standing_or_prone_players(.., 2)`: not stunned) that are
//! active; none: the next step; one: he is taken; more: the step waits (the WISDOM player
//! choice). Then the skills of `WISDOM_SKILLS` the team-mate does not have; none: the next step.
//! Without a chosen skill: one is taken, more make the step wait (the skill choice). The skill
//! is granted (the table of the grant, `Players::grant_wisdom`); when the acting player has the
//! granting skill (`canGrantSkillsToTeamMates`) it is marked used in his own set and the grant
//! is recorded (`skills_granted_by`: `Acting::wisdom_target`). The next step.
//!
//! Commands: the team-mate (`act::SELECT_PLAYER`), the skill (`act::SELECT_SKILL`); every
//! command reruns the step. The reports are not carried.
//!
//! Unported: a granting skill other than Wisdom of the White Dwarf, a grant the table cannot
//! make (another grant held, a raised candidate), a second grant while one is recorded.
//!
//! Payload: the team-mate (slot + 1, 0 = none) and the skill (`SkillId` + 1, 0 = none). The
//! engine's `granting_skill` is worked out again from the acting player.

use crate::board::{is_home_slot, Slot, NO_SLOT};
use crate::dice::Dice;
use crate::enums::SkillId;
use crate::geom::Coord;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::players::WISDOM_SKILLS;
use crate::props::prop;
use crate::rules::{act, Action, Ctx};
use crate::stack::Entry;
use crate::state::Position;
use crate::steps::{Field, FieldKind};

/// `player_id`: slot + 1, 0 = none.
pub const PLAYER: usize = 0;
/// `granted_skill`: `SkillId` + 1, 0 = none.
pub const SKILL: usize = 1;

pub const FIELDS: &[Field] =
    &[Field::new("playerId", PLAYER, FieldKind::Player, 0).plus_one(), Field::new("skill", SKILL, FieldKind::Skill, 0).plus_one()];
pub const UNSET: &[&str] = &[];

/// The team-mates the acting player can grant to (`wise_players`), in the order of
/// `find_adjacent_coordinates(.., 2)` (columns from the left, squares from the top); their
/// number.
fn wise_players(pos: &Position, acting: Slot, out: &mut [Slot; 24]) -> usize {
    let at = pos.board.coord(acting);
    let home = is_home_slot(acting);
    let mut n = 0;
    for dx in -2i8..=2 {
        for dy in -2i8..=2 {
            if dx == 0 && dy == 0 {
                continue;
            }
            let c = at.add(dx, dy);
            if !c.is_on_pitch() {
                continue;
            }
            let s = pos.board.player_at(c);
            if s == NO_SLOT || is_home_slot(s) != home {
                continue;
            }
            match pos.board.state(s) {
                Some(ps) if !ps.is_stunned() && ps.is_active() => {
                    out[n] = s;
                    n += 1;
                }
                _ => {}
            }
        }
    }
    n
}

/// The legal list's dialog rule: the players of the WISDOM player choice, a bit a slot.
pub fn choice_players(pos: &Position) -> u64 {
    let acting = pos.acting.slot;
    if acting == NO_SLOT || !pos.board.coord(acting).is_some() {
        return 0;
    }
    let mut found = [NO_SLOT; 24];
    let n = wise_players(pos, acting, &mut found);
    found[..n].iter().fold(0u64, |m, &s| m | 1 << s)
}

/// The legal list's dialog rule: the skills of the skill choice (those of `WISDOM_SKILLS`
/// the chosen team-mate does not have).
pub fn choice_skills<'a>(pos: &'a Position, e: &Entry) -> impl Iterator<Item = SkillId> + 'a {
    let target = if e.p[PLAYER] > 0 { (e.p[PLAYER] - 1) as usize } else { usize::MAX };
    WISDOM_SKILLS.iter().copied().filter(move |s| target < crate::board::SLOTS && !pos.players[target].has_skill(*s))
}

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, _fx: &mut Fx) -> Flow {
    if D::RECORDS {
        crate::report::hide_dialog(&mut ctx.dice);
    }
    let pos = &mut ctx.pos;
    let acting = pos.acting.slot;
    if acting == NO_SLOT {
        return Flow::Next;
    }
    let at: Coord = pos.board.coord(acting);
    if e.p[PLAYER] == 0 {
        if !at.is_some() {
            return Flow::Next;
        }
        let mut found = [NO_SLOT; 24];
        match wise_players(pos, acting, &mut found) {
            0 => return Flow::Next,
            1 => e.p[PLAYER] = found[0] as i16 + 1,
            _ => {
                if D::RECORDS {
                    crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::PLAYER_CHOICE, false);
                }
                return Flow::Continue;
            }
        }
    }
    let target = (e.p[PLAYER] - 1) as Slot;
    if target as usize >= crate::board::SLOTS {
        return Flow::Next;
    }
    // The gain-able skills, in their order: a bit each.
    let mut gainable = 0u8;
    let mut k = 0;
    while k < 4 {
        if !pos.players[target as usize].has_skill(WISDOM_SKILLS[k]) {
            gainable |= 1 << k;
        }
        k += 1;
    }
    if gainable == 0 {
        return Flow::Next;
    }
    if e.p[SKILL] == 0 {
        // Before the skill is taken: `ReportSkillUse(acting, his granting skill, true,
        // GRANT_SKILL_TO_TEAM_MATE)` when he has one (Wisdom of the White Dwarf alone has the
        // property; another is unported below).
        if D::RECORDS && pos.players[acting as usize].has_skill(SkillId::WisdomOfTheWhiteDwarf) {
            ctx.dice.report(crate::report::Rep::SkillUse {
                slot: acting,
                skill: SkillId::WisdomOfTheWhiteDwarf,
                used: true,
                use_: crate::report::su::GRANT_SKILL_TO_TEAM_MATE,
                null_skill: false,
            });
        }
        if gainable.count_ones() > 1 {
            if D::RECORDS {
                crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::SELECT_SKILL, false);
            }
            return Flow::Continue;
        }
        e.p[SKILL] = WISDOM_SKILLS[gainable.trailing_zeros() as usize] as i16 + 1;
    }
    let skill = SkillId::from_u8((e.p[SKILL] - 1) as u8);
    // The skill must be gain-able (`orElseThrow` in the engine).
    let Some(k) = WISDOM_SKILLS.iter().position(|s| *s == skill).filter(|k| gainable >> k & 1 != 0) else {
        return Flow::Unported;
    };
    // `skill_id_with_property(canGrantSkillsToTeamMates)` of the acting player.
    let granting = if pos.players[acting as usize].has_skill(SkillId::WisdomOfTheWhiteDwarf) {
        true
    } else if pos.players[acting as usize].has_prop(prop::CAN_GRANT_SKILLS_TO_TEAM_MATES) {
        // (a) Wisdom of the White Dwarf is the only skill with the property (props.rs).
        debug_assert!(false, "another canGrantSkillsToTeamMates skill");
        return Flow::Unported;
    } else {
        false
    };
    // (a, m37 round 9) A second grant in one activation: the fast core pushes this step only for
    // the WISDOM_OF_THE_WHITE_DWARF action (`end_selecting`), which is offered while the skill
    // is unused (the engine's `legal_actions`: not in `used_skills`), and a grant marks it used.
    // (The engine's CLIENT_USE_TEAM_MATES_WISDOM, which pushes the step again at the blitz
    // target selection, is a command the fast core does not have.)
    if granting && pos.acting.wisdom_target != NO_SLOT {
        debug_assert!(false, "a second Wisdom grant in one activation");
        return Flow::Unported;
    }
    let mut players = pos.players;
    if !players.grant_wisdom(target, k) {
        return Flow::Unported;
    }
    pos.players = players;
    // `ReportPlayerEvent(target, "gains " + the skill's display name)`.
    if D::RECORDS {
        use crate::report::{player_event, Rep};
        ctx.dice.report(Rep::PlayerEvent { slot: target, code: player_event::GAINS_SKILL, skill: skill as u8 });
    }
    let pos = &mut ctx.pos;
    if granting {
        pos.used[acting as usize].insert(SkillId::WisdomOfTheWhiteDwarf);
        pos.acting.wisdom_target = target;
    }
    Flow::Next
}

/// `handle_command`: the team-mate or the skill; then `execute_step`, whatever the command.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    let before = *e;
    match a.kind {
        act::SELECT_PLAYER => {
            if a.a < 0 || a.a as usize >= crate::board::SLOTS {
                return Flow::Unported;
            }
            e.p[PLAYER] = a.a + 1;
        }
        act::SELECT_SKILL => {
            if a.a < 0 || a.a as usize >= SkillId::COUNT {
                return Flow::Unported;
            }
            e.p[SKILL] = a.a + 1;
        }
        _ => {}
    }
    let flow = start(ctx, e, fx);
    if flow == Flow::Unported {
        *e = before;
    }
    flow
}

/// `set_parameter`: `false`, nothing taken.
pub fn set_param(_e: &mut Entry, _p: &Param) -> Recv {
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::StepId;
    use crate::geom::Path;
    use crate::props::PropSet;
    use crate::pstate::{PState, BIT_ACTIVE, PRONE, STANDING, STUNNED};
    use crate::state::{PlayerData, SkillSet};

    const ATT: Slot = 1;
    const MATE: Slot = 2;
    const MATE2: Slot = 3;

    fn skills(list: &[SkillId]) -> SkillSet {
        let mut s = SkillSet::EMPTY;
        for k in list {
            s.insert(*k);
        }
        s
    }

    /// `make_game` + `add_player` (active) + `setup_acting_player("att")`: the acting player
    /// with the skill at (5,5); the grants are made from the players given.
    fn game(mates: &[(Slot, Coord, u32, &[SkillId])]) -> Ctx<SeededDice> {
        let mut pos = Position::blank();
        pos.g.home_playing = true;
        pos.players[ATT as usize] = PlayerData::new([6, 3, 3, 4, 9], skills(&[SkillId::WisdomOfTheWhiteDwarf]), PropSet::EMPTY);
        pos.board.set_coord(ATT, Coord::new(5, 5));
        pos.board.set_state(ATT, PState(STANDING | BIT_ACTIVE));
        for (s, c, st, sk) in mates {
            pos.players[*s as usize] = PlayerData::new([6, 3, 3, 4, 9], skills(sk), PropSet::EMPTY);
            pos.board.set_coord(*s, *c);
            pos.board.set_state(*s, PState(*st | BIT_ACTIVE));
        }
        pos.players = pos.players.with_own_grants();
        pos.acting.slot = ATT;
        pos.acting.action = Some(crate::enums::PlayerAction::Move);
        Ctx { pos, dice: SeededDice::new(0), path: Path::EMPTY }
    }

    fn run(c: &mut Ctx<SeededDice>, e: &mut Entry, a: Option<Action>) -> Flow {
        let mut fx = Box::new(Fx::new());
        let flow = match a {
            None => start(c, e, &mut fx),
            Some(a) => command(c, e, &a, &mut fx),
        };
        assert!(fx.pushed().is_empty());
        assert_eq!(c.dice.calls, 0);
        flow
    }

    const THREE: &[SkillId] = &[SkillId::BreakTackle, SkillId::Dauntless, SkillId::SureFeet];

    /// `no_acting_player_returns_next_step`, `no_teammates_in_range_returns_next_step`,
    /// `stunned_teammate_is_not_eligible`, `set_parameter_returns_false`.
    #[test]
    fn nobody_to_grant_to_goes_on() {
        let mut c = game(&[]);
        c.pos.acting.slot = NO_SLOT;
        assert_eq!(run(&mut c, &mut Entry::new(StepId::WisdomOfTheWhiteDwarf), None), Flow::Next);
        assert_eq!(run(&mut game(&[]), &mut Entry::new(StepId::WisdomOfTheWhiteDwarf), None), Flow::Next);
        let mut c = game(&[(MATE, Coord::new(6, 5), STUNNED, &[])]);
        assert_eq!(run(&mut c, &mut Entry::new(StepId::WisdomOfTheWhiteDwarf), None), Flow::Next);
        assert_eq!(c.pos.players.wisdom(), None);
        let mut e = Entry::new(StepId::WisdomOfTheWhiteDwarf);
        assert_eq!(set_param(&mut e, &Param { key: crate::enums::ParamKey::EndTurn, v: 1 }), Recv::Pass);
        assert_eq!(e, Entry::new(StepId::WisdomOfTheWhiteDwarf));
    }

    /// `single_teammate_single_gainable_skill_grants_skill_immediately`,
    /// `granting_skill_is_marked_used_and_recorded_on_both_players`, `prone_teammate_is_eligible`.
    #[test]
    fn one_team_mate_and_one_skill_are_taken_at_once() {
        for state in [STANDING, PRONE] {
            let mut c = game(&[(MATE, Coord::new(6, 5), state, THREE)]);
            let mut e = Entry::new(StepId::WisdomOfTheWhiteDwarf);
            assert_eq!(run(&mut c, &mut e, None), Flow::Next);
            assert!(c.pos.players[MATE as usize].has_skill(SkillId::MightyBlow));
            assert!(c.pos.players[MATE as usize].wisdom_granted);
            assert_eq!((e.p[PLAYER], e.p[SKILL]), (MATE as i16 + 1, SkillId::MightyBlow as i16 + 1));
            assert!(c.pos.used[ATT as usize].has(SkillId::WisdomOfTheWhiteDwarf));
            assert_eq!(c.pos.acting.wisdom_target, MATE);
            // m37 round 9 (a): a second grant in the activation is impossible (the WISDOM action
            // is offered while the skill is unused; the grant marked it used).
            if state == STANDING {
                let mut c = game(&[(MATE, Coord::new(6, 5), state, THREE)]);
                c.pos.acting.wisdom_target = MATE;
                crate::entry::assert_impossible(Flow::Unported, || run(&mut c, &mut Entry::new(StepId::WisdomOfTheWhiteDwarf), None));
            }
        }
    }

    /// `target_already_has_all_grantable_skills_returns_next_step_without_granting`.
    #[test]
    fn a_team_mate_with_every_skill_gets_nothing() {
        let mut all = THREE.to_vec();
        all.push(SkillId::MightyBlow);
        let mut c = game(&[(MATE, Coord::new(6, 5), STANDING, &all)]);
        assert_eq!(run(&mut c, &mut Entry::new(StepId::WisdomOfTheWhiteDwarf), None), Flow::Next);
        assert_eq!(c.pos.players.wisdom(), None);
        assert!(!c.pos.used[ATT as usize].has(SkillId::WisdomOfTheWhiteDwarf));
    }

    /// `multiple_eligible_teammates_prompts_player_choice`,
    /// `select_player_command_resolves_and_grants_skill`,
    /// `select_skill_command_grants_chosen_skill_without_duplicate_skill_use_report`: two
    /// team-mates make the step wait, the chosen one with four skills to gain waits again, the
    /// chosen skill is granted.
    #[test]
    fn the_choices_are_waited_for() {
        let mut c = game(&[(MATE, Coord::new(6, 5), STANDING, &[]), (MATE2, Coord::new(4, 5), STANDING, &[])]);
        let mut e = Entry::new(StepId::WisdomOfTheWhiteDwarf);
        assert_eq!(run(&mut c, &mut e, None), Flow::Continue);
        assert_eq!(e.p[PLAYER], 0);
        assert_eq!(run(&mut c, &mut e, Some(Action::new(act::SELECT_PLAYER, MATE2 as i16, 0))), Flow::Continue);
        assert_eq!((e.p[PLAYER], e.p[SKILL]), (MATE2 as i16 + 1, 0));
        assert_eq!(c.pos.players.wisdom(), None);
        let pick = Action::new(act::SELECT_SKILL, SkillId::SureFeet as i16, 0);
        assert_eq!(run(&mut c, &mut e, Some(pick)), Flow::Next);
        assert!(c.pos.players[MATE2 as usize].has_skill(SkillId::SureFeet));
        assert!(!c.pos.players[MATE as usize].has_skill(SkillId::SureFeet));
        assert_eq!(c.pos.acting.wisdom_target, MATE2);
    }

    /// A team-mate two squares away is in reach, one three squares away and an opponent are not.
    #[test]
    fn the_reach_is_two_squares_of_the_own_team() {
        let mut c = game(&[(MATE, Coord::new(7, 7), STANDING, THREE), (MATE2, Coord::new(8, 5), STANDING, THREE), (40, Coord::new(4, 4), STANDING, &[])]);
        let mut e = Entry::new(StepId::WisdomOfTheWhiteDwarf);
        assert_eq!(run(&mut c, &mut e, None), Flow::Next);
        assert_eq!(e.p[PLAYER], MATE as i16 + 1);
    }
}
