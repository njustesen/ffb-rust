//! The EndGame sequence of bb2025 (`generator/bb2025/end_game.rs`), one sub-module a step:
//! InitEndGame, AssignTouchdowns, PenaltyShootout, Mvp, Winnings, DedicatedFans, PlayerLoss,
//! EndGame.
//!
//! What these steps write is mostly the game result (winnings, awards, fan modifiers), which
//! `Position` does not hold: they are ported for their flow and their dice. Every step is
//! unported while `Scalars::end_unheld` is set (a concession, a finished game, admin mode).

use crate::board::{Slot, TEAM_SLOTS};
use crate::dice::{Dice, RollKind};
use crate::enums::{Label, ParamKey, TurnMode};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::pstate::{MISSING, RIP};
use crate::rules::{act, Action, Ctx};
use crate::stack::Entry;
use crate::state::{opt, Position};
use crate::steps::{Field, FieldKind};

/// bb2025 `StepInitEndGame`: `ffb-engine/src/step/bb2025/end/step_init_end_game.rs`.
///
/// Ported: END_GAME mode, no concession possible. Unported: a finished game (the goto), a
/// concession (the scores, the SPP, TOUCHDOWNS and TEAM_ID), admin mode.
pub mod init_end_game {
    use super::*;

    pub const GOTO_ON_END: usize = 0;
    pub const ADMIN_MODE: usize = 1;

    pub const FIELDS: &[Field] =
        &[Field::label("gotoLabelOnEnd", GOTO_ON_END), Field::new("adminMode", ADMIN_MODE, FieldKind::Bool, 0)];
    pub const UNSET: &[&str] = &[];

    pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, _fx: &mut Fx) -> Flow {
        if ctx.pos.g.end_unheld || e.p[ADMIN_MODE] != 0 || ctx.pos.g.status == crate::enums::GameStatus::Finished {
            // ADMIN_MODE comes with a concession or admin end only; a finished game ends once.
            debug_assert!(false, "a conceded or admin-mode game is refused at entry (entry::class_c)");
            return Flow::Unported;
        }
        crate::steps::end_turn::set_turn_mode(&mut ctx.pos, TurnMode::EndGame);
        ctx.pos.g.concession_possible = false;
        Flow::Next
    }

    pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
        match p.key {
            ParamKey::GotoLabelOnEnd => e.p[GOTO_ON_END] = p.v as i16,
            ParamKey::AdminMode => e.p[ADMIN_MODE] = (p.v != 0) as i16,
            _ => return Recv::Pass,
        }
        Recv::Consumed
    }
}

/// `StepAssignTouchdowns` (bb2020 file, also BB2025's):
/// `ffb-engine/src/step/bb2020/end/step_assign_touchdowns.rs`.
///
/// Ported: without a winning team (no concession) the step does nothing. A step that was given
/// TOUCHDOWNS or TEAM_ID is not entered (`UNSET`), and nothing ported publishes them.
pub mod assign_touchdowns {
    use super::*;

    pub const FIELDS: &[Field] = &[];
    pub const UNSET: &[&str] = &["touchdowns", "teamId", "playerId"];

    pub fn start<D: Dice>(ctx: &mut Ctx<D>, _e: &mut Entry, _fx: &mut Fx) -> Flow {
        if ctx.pos.g.end_unheld {
            debug_assert!(false, "a conceded or admin-mode game is refused at entry (entry::class_c)");
            return Flow::Unported;
        }
        Flow::Next
    }

    /// TOUCHDOWNS and TEAM_ID come only from a concession, which InitEndGame does not port.
    pub fn set_param(_e: &mut Entry, p: &Param) -> Recv {
        match p.key {
            ParamKey::Touchdowns | ParamKey::TeamId => {
                debug_assert!(false, "a concession's parameters: a conceded game is refused at entry (entry::class_c)");
                Recv::Unknown
            }
            _ => Recv::Pass,
        }
    }
}

/// `StepPenaltyShootout`: `ffb-engine/src/step/mixed/end/step_penalty_shootout.rs`.
///
/// Ported whole: up to the second half, or with a winner, nothing happens. A game drawn after
/// overtime has the shoot-out: pairs of d6 (home, then away; the higher scores, a tie scores
/// nothing) until five penalties are scored, the penalty scores go to `Scalars::penalty_score`,
/// and the step waits for an `act::ACKNOWLEDGE` from each coach. Any other command keeps it
/// waiting. The headless engine names no commanding coach (`command_from_home` is `None`), so
/// the first confirmation is the home coach's and the second the away coach's.
///
/// Not carried: the dialog and its sounds. (F17.1) The reports are records
/// (`Rep::PenaltyShootout`), on recording dice only.
///
/// Payload: the home and the away confirmation.
pub mod penalty_shootout {
    use super::*;

    pub const HOME_CONFIRMED: usize = 0;
    pub const AWAY_CONFIRMED: usize = 1;

    pub const FIELDS: &[Field] = &[
        Field::new("confirmed", HOME_CONFIRMED, FieldKind::Bool, 0),
        Field::new("confirmedSeconded", AWAY_CONFIRMED, FieldKind::Bool, 0),
    ];
    pub const UNSET: &[&str] = &[];

    /// The penalties scored in all.
    const SHOOTOUT_LIMIT: i8 = 5;

    pub fn start<D: Dice>(ctx: &mut Ctx<D>, _e: &mut Entry, _fx: &mut Fx) -> Flow {
        let g = &ctx.pos.g;
        if g.end_unheld {
            debug_assert!(false, "a conceded or admin-mode game is refused at entry (entry::class_c)");
            return Flow::Unported;
        }
        if !(g.half > 2 && g.score[0] == g.score[1]) {
            return Flow::Next;
        }
        let (mut home, mut away) = (0i8, 0i8);
        while home + away < SHOOTOUT_LIMIT {
            let roll_home = ctx.dice.d6(RollKind::Other);
            let roll_away = ctx.dice.d6(RollKind::Other);
            if roll_away > roll_home {
                away += 1;
            } else if roll_away < roll_home {
                home += 1;
            }
            if D::RECORDS {
                // `ReportPenaltyShootout(rollHome, scoreHome, rollAway, scoreAway, homeWon, round,
                // winner)`, each pair.
                ctx.dice.report(crate::report::Rep::PenaltyShootout { roll_home: roll_home as u8, roll_away: roll_away as u8, home, away });
            }
        }
        ctx.pos.g.penalty_score = [home, away];
        // `showDialog(DialogPenaltyShootoutParameter(..), false)`.
        if D::RECORDS {
            crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::PENALTY_SHOOTOUT, false);
        }
        Flow::Continue
    }

    /// `handle_command`: an acknowledgement confirms for the coach whose confirmation is open
    /// (home first); with both the step ends.
    pub fn command<D: Dice>(_ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, _fx: &mut Fx) -> Flow {
        if a.kind != act::ACKNOWLEDGE {
            return Flow::Continue;
        }
        // `command_from_home.unwrap_or(!home_confirmed)`.
        if e.p[HOME_CONFIRMED] == 0 {
            e.p[HOME_CONFIRMED] = 1;
        } else {
            e.p[AWAY_CONFIRMED] = 1;
        }
        if e.p[HOME_CONFIRMED] != 0 && e.p[AWAY_CONFIRMED] != 0 {
            return Flow::Next;
        }
        Flow::Continue
    }

    pub fn set_param(_e: &mut Entry, _p: &Param) -> Recv {
        Recv::Pass
    }
}

/// bb2025 `StepMvp`: `ffb-engine/src/step/bb2025/end/step_mvp.rs`.
///
/// Ported: the number of MVPs (one a team, two with the option extraMvp); with the option
/// mvpNominations above 0 the nomination of each team (home first): the step waits for
/// `act::MVP_NOMINATION`, one die with as many sides as players were nominated picks the MVP.
///
/// Not carried: the MVP's player result (award, SPP), the report, the dialog.
///
/// (m37 round 8) mvpNominations 0 or below (the default): one die over the team's eligible
/// players for each MVP, home first, then the next step. A nominating team with one eligible
/// player (he is the MVP) or none (its MVPs zeroed): the engine step then waits without a
/// prompt ([`PH_PARKED`], nothing listed).
///
/// Unported: a third MVP of a team (the payload holds two; class a); any other command.
///
/// Payload: the four counters, and a team's MVPs as slot + 1 in seven bits each; the parked
/// wait in `Entry::phase`.
pub mod mvp {
    use super::*;

    pub const HOME_MVPS: usize = 0;
    pub const AWAY_MVPS: usize = 1;
    pub const HOME_CHOICES: usize = 2;
    pub const AWAY_CHOICES: usize = 3;
    pub const HOME_MVP: usize = 4;
    pub const AWAY_MVP: usize = 5;

    pub const FIELDS: &[Field] = &[
        Field::new("nrOfHomeMvps", HOME_MVPS, FieldKind::Int, 0),
        Field::new("nrOfAwayMvps", AWAY_MVPS, FieldKind::Int, 0),
        Field::new("nrOfHomeChoices", HOME_CHOICES, FieldKind::Int, 0),
        Field::new("nrOfAwayChoices", AWAY_CHOICES, FieldKind::Int, 0),
        Field::new("homePlayersMvp", HOME_MVP, FieldKind::PlayerPair, 0),
        Field::new("awayPlayersMvp", AWAY_MVP, FieldKind::PlayerPair, 0),
    ];
    /// Set by a command and taken by the `execute_step` of the same call.
    pub const UNSET: &[&str] = &["homePlayersNominated", "awayPlayersNominated"];

    /// Slot `i` (0 or 1) of a pair word, as slot + 1; 0 = none.
    pub const fn pair_at(w: i16, i: usize) -> i16 {
        (w >> (7 * i)) & 0x7f
    }

    /// The players an `act::MVP_NOMINATION` names, in their order, as `Action::path` carries
    /// them (`pick_me_up::selection`: the slot in `x`, any number up to `Path::CAP`; the
    /// headless game nominates up to six): slot + 1, 0 past the end.
    fn nominee(a: &Action, i: usize) -> i16 {
        if i < a.path.len() {
            a.path.as_slice()[i].x as i16 + 1
        } else {
            0
        }
    }

    /// Adds an MVP to a team's pair word; false when it holds two.
    fn push(w: &mut i16, slot_plus_one: i16) -> bool {
        if pair_at(*w, 0) == 0 {
            *w = slot_plus_one;
        } else if pair_at(*w, 1) == 0 {
            *w |= slot_plus_one << 7;
        } else {
            return false;
        }
        true
    }

    pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, _fx: &mut Fx) -> Flow {
        execute(ctx, e, None)
    }

    pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, _fx: &mut Fx) -> Flow {
        if a.kind != act::MVP_NOMINATION || nominee(a, 0) == 0 {
            return Flow::Unported;
        }
        execute(ctx, e, Some(a))
    }

    /// `find_eligible_player_ids`: the team's players that are not a star, a mercenary or
    /// infamous staff and are not dead or missing, as a mask of team slots (the team's list
    /// order).
    fn eligible_mask(pos: &Position, home: bool) -> u32 {
        let t = !home as usize;
        let mut m = 0u32;
        let mut i = 0;
        while i < (pos.g.team_players[t] as usize).min(TEAM_SLOTS) {
            let dead = pos.board.state((t * TEAM_SLOTS + i) as Slot).is_some_and(|s| matches!(s.base(), RIP | MISSING));
            if pos.g.mvp_ineligible[t] & (1 << i) == 0 && !dead {
                m |= 1 << i;
            }
            i += 1;
        }
        m
    }

    /// The `k`-th (from 0) set bit of `m`, as a team slot.
    fn nth_bit(mut m: u32, k: u32) -> u32 {
        for _ in 0..k {
            m &= m - 1;
        }
        m.trailing_zeros()
    }

    /// The step waits without a prompt (`Entry::phase`): the nominating team had one eligible
    /// player or none (the engine's `return StepOutcome::cont()` after the one is taken or the
    /// team's MVPs are zeroed). Read by the legal list: nothing is listed.
    pub const PH_PARKED: u8 = 1;

    fn execute<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, nominated: Option<&Action>) -> Flow {
        let g = &ctx.pos.g;
        if g.end_unheld {
            debug_assert!(false, "a conceded or admin-mode game is refused at entry (entry::class_c)");
            return Flow::Unported;
        }
        e.phase &= !PH_PARKED;
        // The nomination is the home team's while it has choices open (`handle_command`, asked
        // before the counts are set, as the engine does).
        let for_home = e.p[HOME_CHOICES] < e.p[HOME_MVPS];
        if e.p[HOME_MVPS] == 0 && e.p[AWAY_MVPS] == 0 {
            let n = if g.options & opt::EXTRA_MVP != 0 { 2 } else { 1 };
            e.p[HOME_MVPS] = n;
            e.p[AWAY_MVPS] = n;
        }
        if g.mvp_nominations <= 0 {
            // (m37 round 8) The else branch: one die over the team's eligible players a choice
            // left (none eligible: no die, the choice counted), home first.
            for (home, list, choices, mvps) in [(true, HOME_MVP, HOME_CHOICES, HOME_MVPS), (false, AWAY_MVP, AWAY_CHOICES, AWAY_MVPS)] {
                let m = eligible_mask(&ctx.pos, home);
                while e.p[choices] < e.p[mvps] {
                    if m != 0 {
                        let k = ctx.dice.die(m.count_ones(), RollKind::Other) - 1;
                        let slot = (!home as usize * TEAM_SLOTS) as i16 + nth_bit(m, k as u32) as i16;
                        if !push(&mut e.p[list], slot + 1) {
                            // (a) A team names at most two MVPs (EXTRA_MVP; the concession that
                            // adds one is refused at entry).
                            debug_assert!(false, "a third MVP");
                            return Flow::Unported;
                        }
                    }
                    e.p[choices] += 1;
                }
            }
            report(ctx, e);
            return Flow::Next;
        }
        if let Some(a) = nominated {
            let len = a.path.len();
            let pick = nominee(a, (ctx.dice.die(len as u32, RollKind::Other) - 1) as usize);
            let (list, choices) = if for_home { (HOME_MVP, HOME_CHOICES) } else { (AWAY_MVP, AWAY_CHOICES) };
            if !push(&mut e.p[list], pick) {
                // (a) A team names at most two MVPs (EXTRA_MVP), and each pick is pushed once.
                debug_assert!(false, "a third MVP pick");
                return Flow::Unported;
            }
            e.p[choices] += 1;
        }
        for (home, list, choices, mvps) in [(true, HOME_MVP, HOME_CHOICES, HOME_MVPS), (false, AWAY_MVP, AWAY_CHOICES, AWAY_MVPS)] {
            if e.p[choices] < e.p[mvps] {
                let m = eligible_mask(&ctx.pos, home);
                if m.count_ones() > 1 {
                    // `showDialog(DialogPlayerChoiceParameter(team, MVP, ..), false)`.
                    if D::RECORDS {
                        crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::PLAYER_CHOICE, false);
                    }
                    return Flow::Continue;
                }
                // (m37 round 8) One eligible player is the MVP, none zeroes the team's MVPs;
                // either way the engine step then waits without a prompt.
                if m != 0 {
                    let slot = (!home as usize * TEAM_SLOTS) as i16 + m.trailing_zeros() as i16;
                    if !push(&mut e.p[list], slot + 1) {
                        debug_assert!(false, "a third MVP pick");
                        return Flow::Unported;
                    }
                    e.p[choices] += 1;
                } else {
                    e.p[mvps] = 0;
                }
                e.phase |= PH_PARKED;
                return Flow::Continue;
            }
        }
        report(ctx, e);
        Flow::Next
    }

    /// `ReportMostValuablePlayers(home MVPs, away MVPs)`, the step's last act.
    fn report<D: Dice>(ctx: &mut Ctx<D>, e: &Entry) {
        if D::RECORDS {
            let slots = |w: i16| [0, 1].map(|i| match pair_at(w, i) { 0 => crate::board::NO_SLOT, s => (s - 1) as crate::board::Slot });
            // (F17.2 W2) Each MVP's result (`mvp`, an award, its SPP), for the host carry.
            for s in slots(e.p[HOME_MVP]).into_iter().chain(slots(e.p[AWAY_MVP])).filter(|&s| s != crate::board::NO_SLOT) {
                ctx.dice.report(crate::report::Rep::Res(crate::report::Res::Mvp { slot: s }));
            }
            ctx.dice.report(crate::report::Rep::MostValuablePlayers { home: slots(e.p[HOME_MVP]), away: slots(e.p[AWAY_MVP]) });
        }
    }

    pub fn set_param(_e: &mut Entry, _p: &Param) -> Recv {
        Recv::Pass
    }
}

/// bb2025 `StepWinnings`: `ffb-engine/src/step/bb2025/end/step_winnings.rs`. The winnings are
/// computed, not rolled, and are part of the game result, which is not held: nothing to do.
/// (F17.1) On recording dice the report (`Rep::Winnings`: the scores and the attendance, the
/// two teams' fan factors; whether a team stalled is the recorder's carry, `stalledTeams`).
/// (F17.2 W2) The winnings themselves: `Res::Winnings` (host carry, which holds the marks).
pub mod winnings {
    use super::*;

    pub const FIELDS: &[Field] = &[];
    pub const UNSET: &[&str] = &[];

    pub fn start<D: Dice>(ctx: &mut Ctx<D>, _e: &mut Entry, _fx: &mut Fx) -> Flow {
        if D::RECORDS {
            let g = &ctx.pos.g;
            // (A concession is refused at entry: `end_unheld`.)
            let attendance = g.fan_factor[0] as i16 + g.fan_factor[1] as i16;
            ctx.dice.report(crate::report::Rep::Winnings { score: [g.score[0], g.score[1]], attendance, stalled: 0 });
            // (F17.2 W2) `game_result.*.winnings` (host carry).
            ctx.dice.report(crate::report::Rep::Res(crate::report::Res::Winnings { score: [g.score[0], g.score[1]], attendance }));
        }
        Flow::Next
    }

    pub fn set_param(_e: &mut Entry, _p: &Param) -> Recv {
        Recv::Pass
    }
}

/// `StepDedicatedFans`: `ffb-engine/src/step/mixed/end/step_dedicated_fans.rs`.
///
/// Ported: with a winner by the score plus the penalty score a d6 for the home and a d6 for
/// the away team; a draw rolls nothing. (The modifiers are part of the game result, not held.)
/// Unported: a concession (a d3).
pub mod dedicated_fans {
    use super::*;

    pub const FIELDS: &[Field] = &[];
    pub const UNSET: &[&str] = &[];

    pub fn start<D: Dice>(ctx: &mut Ctx<D>, _e: &mut Entry, _fx: &mut Fx) -> Flow {
        let g = &ctx.pos.g;
        if g.end_unheld {
            debug_assert!(false, "a conceded or admin-mode game is refused at entry (entry::class_c)");
            return Flow::Unported;
        }
        let home_total = g.score[0] + g.penalty_score[0] as i16;
        let away_total = g.score[1] + g.penalty_score[1] as i16;
        let mut rolls = [0u8; 2];
        if home_total != away_total {
            rolls[0] = ctx.dice.die(6, RollKind::Other) as u8;
            rolls[1] = ctx.dice.die(6, RollKind::Other) as u8;
        }
        if D::RECORDS {
            // `ReportDedicatedFans(rollHome, modifierHome, rollAway, modifierAway, conceded, ..)`
            // (a draw: all 0); the modifiers read the teams' dedicated fans (`dedicatedFans` of
            // the bridge's model-view needs).
            let winner = if home_total > away_total { 1 } else if away_total > home_total { 2 } else { 0 };
            ctx.dice.report(crate::report::Rep::DedicatedFans { rolls, winner });
            // (F17.2 W2) `game_result.*.dedicated_fans_modifier` (host carry; a draw sets none).
            if winner != 0 {
                ctx.dice.report(crate::report::Rep::Res(crate::report::Res::DedicatedFans { rolls, winner }));
            }
        }
        Flow::Next
    }

    pub fn set_param(_e: &mut Entry, _p: &Param) -> Recv {
        Recv::Pass
    }
}

/// bb2025 `StepPlayerLoss`: `ffb-engine/src/step/bb2025/end/step_player_loss.rs`.
///
/// Ported: without an illegal concession nothing happens. Unported: the concession (a d6 per
/// player with three advancements: the roster positions are not held).
pub mod player_loss {
    use super::*;

    pub const FIELDS: &[Field] = &[];
    pub const UNSET: &[&str] = &[];

    pub fn start<D: Dice>(ctx: &mut Ctx<D>, _e: &mut Entry, _fx: &mut Fx) -> Flow {
        if ctx.pos.g.end_unheld {
            debug_assert!(false, "a conceded or admin-mode game is refused at entry (entry::class_c)");
            return Flow::Unported;
        }
        Flow::Next
    }

    pub fn set_param(_e: &mut Entry, _p: &Param) -> Recv {
        Recv::Pass
    }
}

/// `StepEndGame`: `ffb-engine/src/step/game/end/step_end_game.rs`: the game is FINISHED. (The
/// statistics dialog is not held.)
pub mod end_game {
    use super::*;

    pub const FIELDS: &[Field] = &[];
    pub const UNSET: &[&str] = &[];

    pub fn start<D: Dice>(ctx: &mut Ctx<D>, _e: &mut Entry, _fx: &mut Fx) -> Flow {
        if ctx.pos.g.end_unheld {
            debug_assert!(false, "a conceded or admin-mode game is refused at entry (entry::class_c)");
            return Flow::Unported;
        }
        // `showDialog(GAME_STATISTICS, false)` on the first finish.
        if D::RECORDS && ctx.pos.g.status != crate::enums::GameStatus::Finished {
            crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::GAME_STATISTICS, false);
        }
        ctx.pos.g.status = crate::enums::GameStatus::Finished;
        Flow::Next
    }

    pub fn set_param(_e: &mut Entry, _p: &Param) -> Recv {
        Recv::Pass
    }
}

/// The label of the sequence's last step.
pub const END: Label = Label::END_GAME;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::StepId;
    use crate::geom::Path;

    struct Fixed(i32, u64, u32);
    impl Dice for Fixed {
        fn die(&mut self, sides: u32, _kind: RollKind) -> i32 {
            self.1 += 1;
            self.2 = sides;
            self.0
        }
        fn collections_next_int(&mut self, _bound: i32) -> i32 {
            0
        }
        fn main_calls(&self) -> u64 {
            self.1
        }
    }

    /// The d6 in their order.
    struct Rolls(&'static [i32], u64);
    impl Dice for Rolls {
        fn die(&mut self, sides: u32, _kind: RollKind) -> i32 {
            assert_eq!(sides, 6);
            self.1 += 1;
            self.0[self.1 as usize - 1]
        }
        fn collections_next_int(&mut self, _bound: i32) -> i32 {
            0
        }
        fn main_calls(&self) -> u64 {
            self.1
        }
    }

    fn ctx(die: i32) -> Ctx<Fixed> {
        let mut c = Ctx { pos: Position::blank(), dice: Fixed(die, 0, 0), path: Path::EMPTY };
        c.pos.g.mvp_nominations = 3;
        c.pos.g.team_players = [11, 11];
        c
    }

    /// `normal_game_sets_end_game_mode`, `set_parameter_goto_label`, `set_parameter_admin_mode`.
    #[test]
    fn init_end_game_sets_the_mode() {
        let mut c = ctx(1);
        c.pos.g.concession_possible = true;
        let mut e = Entry::new(StepId::InitEndGame);
        assert_eq!(init_end_game::set_param(&mut e, &Param { key: ParamKey::GotoLabelOnEnd, v: END as i32 }), Recv::Consumed);
        assert_eq!(init_end_game::set_param(&mut e, &Param { key: ParamKey::AdminMode, v: 0 }), Recv::Consumed);
        assert_eq!(init_end_game::start(&mut c, &mut e, &mut Fx::new()), Flow::Next);
        assert_eq!(c.pos.g.turn_mode, TurnMode::EndGame);
        assert!(!c.pos.g.concession_possible);
        // A concession, a finished game, admin mode.
        let mut c = ctx(1);
        c.pos.g.end_unheld = true;
        crate::entry::assert_refused_at_entry(Flow::Unported, || init_end_game::start(&mut c, &mut e, &mut Fx::new()));
        let mut c = ctx(1);
        e.p[init_end_game::ADMIN_MODE] = 1;
        crate::entry::assert_refused_at_entry(Flow::Unported, || init_end_game::start(&mut c, &mut e, &mut Fx::new()));
    }

    /// The nomination path of `StepMvp::execute_step`: home is asked, then away; each
    /// nomination rolls one die over the nominated players.
    #[test]
    fn mvp_asks_home_then_away_and_rolls_among_the_nominated() {
        let mut c = ctx(2);
        let mut e = Entry::new(StepId::Mvp);
        let mut fx = Fx::new();
        assert_eq!(mvp::start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert_eq!((e.p[mvp::HOME_MVPS], e.p[mvp::AWAY_MVPS]), (1, 1));
        assert_eq!(c.dice.1, 0);
        // Home nominates slots 4, 7, 9: the die shows 2, slot 7.
        let a = nomination(&[4, 7, 9]);
        assert_eq!(mvp::command(&mut c, &mut e, &a, &mut fx), Flow::Continue);
        assert_eq!((c.dice.1, c.dice.2), (1, 3));
        assert_eq!((e.p[mvp::HOME_MVP], e.p[mvp::HOME_CHOICES], e.p[mvp::AWAY_CHOICES]), (8, 1, 0));
        // Away nominates slots 33 and 40: slot 40.
        let a = nomination(&[33, 40]);
        assert_eq!(mvp::command(&mut c, &mut e, &a, &mut fx), Flow::Next);
        assert_eq!((c.dice.1, c.dice.2), (2, 2));
        assert_eq!((e.p[mvp::AWAY_MVP], e.p[mvp::AWAY_CHOICES]), (41, 1));
    }

    fn nomination(slots: &[Slot]) -> Action {
        Action { path: crate::steps::pick_me_up::selection(slots).expect("fits"), ..Action::new(act::MVP_NOMINATION, 0, 0) }
    }

    /// step_mvp.rs `handle_command` takes the WHOLE list ("the dialog asks for min = max =
    /// min(MVP_NOMINATIONS, eligible)"; the headless game sets MVP_NOMINATIONS = 6): six
    /// nominees, one die with six sides, the sixth nominee on a 6.
    #[test]
    fn mvp_rolls_among_six_nominees() {
        let mut c = ctx(6);
        c.pos.g.mvp_nominations = 6;
        let mut e = Entry::new(StepId::Mvp);
        let mut fx = Fx::new();
        assert_eq!(mvp::start(&mut c, &mut e, &mut fx), Flow::Continue);
        let a = nomination(&[0, 1, 2, 3, 4, 10]);
        assert_eq!(mvp::command(&mut c, &mut e, &a, &mut fx), Flow::Continue);
        assert_eq!((c.dice.1, c.dice.2), (1, 6));
        assert_eq!((e.p[mvp::HOME_MVP], e.p[mvp::HOME_CHOICES]), (11, 1));
        // An empty nomination is no nomination.
        let a = nomination(&[]);
        assert_eq!(mvp::command(&mut c, &mut e, &a, &mut fx), Flow::Unported);
    }

    /// (m37 round 8) `normal_game_assigns_one_mvp_per_team` (mvpNominations 0, the default):
    /// one die over each team's eligible players, home first; the k-th eligible in list order.
    /// With the extra MVP two dice a team.
    #[test]
    fn mvp_without_nominations_rolls_over_the_eligible() {
        let mut c = ctx(3);
        c.pos.g.mvp_nominations = 0;
        c.pos.g.mvp_ineligible[1] = 0b101;
        let mut e = Entry::new(StepId::Mvp);
        assert_eq!(mvp::start(&mut c, &mut e, &mut Fx::new()), Flow::Next);
        assert_eq!((c.dice.1, c.dice.2), (2, 9));
        let away = (TEAM_SLOTS + 4) as i16 + 1;
        assert_eq!((e.p[mvp::HOME_MVP], e.p[mvp::AWAY_MVP]), (3, away));
        assert_eq!((e.p[mvp::HOME_CHOICES], e.p[mvp::AWAY_CHOICES]), (1, 1));
        let mut c = ctx(1);
        c.pos.g.mvp_nominations = 0;
        c.pos.g.options |= opt::EXTRA_MVP;
        c.pos.g.team_players = [11, 0];
        let mut e = Entry::new(StepId::Mvp);
        assert_eq!(mvp::start(&mut c, &mut e, &mut Fx::new()), Flow::Next);
        // Two home dice; the away team has nobody: no die, its choices counted.
        assert_eq!(c.dice.1, 2);
        assert_eq!((mvp::pair_at(e.p[mvp::HOME_MVP], 0), mvp::pair_at(e.p[mvp::HOME_MVP], 1)), (1, 1));
        assert_eq!((e.p[mvp::AWAY_MVP], e.p[mvp::AWAY_CHOICES]), (0, 2));
    }

    /// (m37 round 8) A nominating team with one eligible player: he is the MVP, the step waits
    /// without a prompt (parked); with none, the team's MVPs are zeroed and it waits as well.
    #[test]
    fn mvp_with_one_eligible_or_none_parks() {
        let mut c = ctx(1);
        c.pos.g.mvp_ineligible[0] = 0x7fe;
        let mut e = Entry::new(StepId::Mvp);
        assert_eq!(mvp::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert_eq!((e.p[mvp::HOME_MVP], e.p[mvp::HOME_CHOICES], e.phase & mvp::PH_PARKED), (1, 1, mvp::PH_PARKED));
        assert_eq!(c.dice.1, 0);
        let mut c = ctx(1);
        c.pos.g.team_players = [0, 11];
        let mut e = Entry::new(StepId::Mvp);
        assert_eq!(mvp::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert_eq!((e.p[mvp::HOME_MVPS], e.p[mvp::HOME_MVP], e.phase & mvp::PH_PARKED), (0, 0, mvp::PH_PARKED));
    }

    #[test]
    fn mvp_is_unported_outside_the_plain_nomination() {
        // Another command.
        let mut c = ctx(1);
        let mut e = Entry::new(StepId::Mvp);
        assert_eq!(mvp::command(&mut c, &mut e, &Action::new(act::END_TURN, 0, 0), &mut Fx::new()), Flow::Unported);
        // The extra MVP: two a team.
        let mut c = ctx(1);
        c.pos.g.options |= opt::EXTRA_MVP;
        let mut e = Entry::new(StepId::Mvp);
        assert_eq!(mvp::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert_eq!((e.p[mvp::HOME_MVPS], e.p[mvp::AWAY_MVPS]), (2, 2));
    }

    /// engine: step_player_loss.rs::no_concession_returns_next_immediately
    #[test]
    fn player_loss_without_a_concession_goes_on() {
        let mut c = ctx(1);
        let mut e = Entry::new(StepId::PlayerLoss);
        assert_eq!(player_loss::start(&mut c, &mut e, &mut Fx::new()), Flow::Next);
        assert_eq!(c.dice.1, 0);
    }

    /// (m37 ledger) bb2025 `StepWinnings::executeStep`: the winnings are the score, +1 unless
    /// stalled, and half the attendance each (all of it to the other team on an illegal
    /// concession), times 10,000: computed, never rolled, and kept in the game result, which the
    /// fast core does not hold. engine: step_winnings.rs `normal_game_splits_attendance_evenly`,
    /// `stalled_team_loses_score_bonus`. The step rolls no die, changes no held state, takes no
    /// parameter (`AbstractStep.setParameter`: ADMIN_MODE is not read) and goes on.
    // Java: ffb-server/src/main/java/com/fumbbl/ffb/server/step/bb2025/end/StepWinnings.java
    #[test]
    fn winnings_are_computed_not_rolled() {
        for score in [[0, 0], [2, 1], [1, 3]] {
            let mut c = ctx(6);
            c.pos.g.half = 2;
            c.pos.g.score = score;
            let (g, turn) = (c.pos.g, c.pos.turn);
            let mut e = Entry::new(StepId::Winnings);
            for key in [ParamKey::AdminMode, ParamKey::GotoLabelOnEnd] {
                assert_eq!(winnings::set_param(&mut e, &Param { key, v: 1 }), Recv::Pass);
            }
            let mut fx = Fx::new();
            assert_eq!(winnings::start(&mut c, &mut e, &mut fx), Flow::Next);
            assert_eq!(c.dice.1, 0);
            assert_eq!((c.pos.g, c.pos.turn), (g, turn));
            assert_eq!(e.p, Entry::new(StepId::Winnings).p);
            assert!(fx.published(0).is_none());
        }
    }

    /// `StepDedicatedFans::execute_step`: a winner rolls a d6 a team, a draw nothing.
    #[test]
    fn dedicated_fans_roll_only_with_a_winner() {
        let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(3), path: Path::EMPTY };
        c.pos.g.half = 2;
        let mut e = Entry::new(StepId::DedicatedFans);
        assert_eq!(dedicated_fans::start(&mut c, &mut e, &mut Fx::new()), Flow::Next);
        assert_eq!(c.dice.calls, 0);
        c.pos.g.score = [2, 1];
        assert_eq!(dedicated_fans::start(&mut c, &mut e, &mut Fx::new()), Flow::Next);
        assert_eq!(c.dice.calls, 2);
        // step_dedicated_fans.rs `home_total = score + penalty_score`: a draw won on penalties
        // has a winner.
        c.pos.g.half = 3;
        c.pos.g.score = [1, 1];
        c.pos.g.penalty_score = [2, 3];
        assert_eq!(dedicated_fans::start(&mut c, &mut e, &mut Fx::new()), Flow::Next);
        assert_eq!(c.dice.calls, 4);
        // A concession rolls a d3: not held (refused at entry, m37).
        c.pos.g.end_unheld = true;
        crate::entry::assert_refused_at_entry(Flow::Unported, || dedicated_fans::start(&mut c, &mut e, &mut Fx::new()));
    }

    /// step_penalty_shootout.rs `no_overtime_no_change`, `no_tie_no_shootout`,
    /// `overtime_tie_resolves_shootout_total_5`, `one_team_wins_penalty_shootout`,
    /// `the_shootout_waits_for_a_confirm_from_each_coach`,
    /// `the_agents_two_confirms_end_the_shootout`.
    #[test]
    fn the_penalty_shootout_scores_five_and_waits_for_both_coaches() {
        // Up to the second half, or with a winner: nothing, the penalty scores stay -1.
        for (half, score) in [(2, [1, 1]), (3, [2, 1])] {
            let mut c = ctx(1);
            c.pos.g.half = half;
            c.pos.g.score = score;
            let mut e = Entry::new(StepId::PenaltyShootout);
            assert_eq!(penalty_shootout::start(&mut c, &mut e, &mut Fx::new()), Flow::Next);
            assert_eq!((c.dice.1, c.pos.g.penalty_score), (0, [-1, -1]));
        }
        // Drawn after overtime: home rolls 5, 2, 6, 3, 4, 4, 1, away rolls 3, 2, 1, 5, 6, 4, 2.
        const ROLLS: [i32; 14] = [5, 3, 2, 2, 6, 1, 3, 5, 4, 6, 4, 4, 1, 2];
        let mut c = Ctx { pos: Position::blank(), dice: Rolls(&ROLLS, 0), path: Path::EMPTY };
        c.pos.g.half = 3;
        c.pos.g.score = [1, 1];
        let mut e = Entry::new(StepId::PenaltyShootout);
        let mut fx = Fx::new();
        assert_eq!(penalty_shootout::start(&mut c, &mut e, &mut fx), Flow::Continue);
        // Home wins the 1st and the 3rd, away the 4th and the 5th, the 2nd and the 6th are
        // ties, away wins the 7th: 2 to 3.
        assert_eq!(c.pos.g.penalty_score, [2, 3]);
        // Another command keeps the step waiting; two acknowledgements end it.
        assert_eq!(penalty_shootout::command(&mut c, &mut e, &Action::new(act::END_TURN, 0, 0), &mut fx), Flow::Continue);
        let ok = Action::new(act::ACKNOWLEDGE, 0, 0);
        assert_eq!(penalty_shootout::command(&mut c, &mut e, &ok, &mut fx), Flow::Continue);
        assert_eq!((e.p[penalty_shootout::HOME_CONFIRMED], e.p[penalty_shootout::AWAY_CONFIRMED]), (1, 0));
        assert_eq!(penalty_shootout::command(&mut c, &mut e, &ok, &mut fx), Flow::Next);
        // Any dice: five penalties, a winner.
        for seed in 0..20 {
            let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(seed), path: Path::EMPTY };
            c.pos.g.half = 3;
            let mut e = Entry::new(StepId::PenaltyShootout);
            assert_eq!(penalty_shootout::start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
            let [h, a] = c.pos.g.penalty_score;
            assert!(h + a == 5 && h != a);
        }
    }
}
