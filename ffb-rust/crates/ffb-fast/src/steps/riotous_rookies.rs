//! `StepRiotousRookies`: `ffb-engine/src/step/phase/inducement/step_riotous_rookies.rs`.
//!
//! Ported: `hire_riotous_rookies` for the home team, then the away team. A team whose set holds
//! an inducement with usage ADD_LINEMEN (`pg::ADD_LINEMEN_*`) of value 1 rolls two d3 (+ 1: the
//! rookies); the rookie position is the first of its candidates after a collections shuffle
//! (`GameMechanic::riotous_rookies_position`, no draw for a single one); each rookie rolls his
//! gender (a d4) and joins the team as `riotous_player` makes him (`players::Hires::rookie`: the
//! position's player, the type RIOTOUS_ROOKIE, Loner), a RESERVE in his box
//! (`buy_inducements::add_player`); a team without rookie positions rolls and hires nobody.
//! Then the table is remade with the new players (`buy_inducements::remake_with`). NEXT_STEP.
//!
//! Unported: a value other than 1 (`pg::ADD_LINEMEN_MORE_*`), a team whose rookies are not
//! held, rookies beyond the team's slots, a table that cannot be remade.
//!
//! Not carried: the rookies' ids, names, numbers, genders and status, the report, the added
//! player commands.
//!
//! Payload: none.

use crate::dice::{collections_shuffle, Dice, RollKind};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::players::ROOKIE_CANDIDATES;
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::state::pg;
use crate::steps::buy_inducements::{add_player, remake_with};
use crate::steps::Field;

pub const FIELDS: &[Field] = &[];
pub const UNSET: &[&str] = &[];

/// `start`: `hire_riotous_rookies` for the home team, then the away team.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, _e: &mut Entry, _fx: &mut Fx) -> Flow {
    let flags = ctx.pos.g.pregame.flags;
    let teams = [(0usize, pg::ADD_LINEMEN_HOME, pg::ADD_LINEMEN_MORE_HOME), (1, pg::ADD_LINEMEN_AWAY, pg::ADD_LINEMEN_MORE_AWAY)];
    if flags & (pg::ADD_LINEMEN_HOME | pg::ADD_LINEMEN_AWAY) == 0 {
        return Flow::Next;
    }
    let hires = ctx.pos.players.raise().hires;
    for &(t, bit, more) in &teams {
        if flags & bit != 0 && (flags & more != 0 || !hires.rookies_held[t]) {
            return Flow::Unported;
        }
    }
    let mut pos = ctx.pos;
    let mut table = *pos.players;
    let mut raise = *pos.players.raise();
    // Rookies beyond the slots show only after the dice: they are put back then.
    let mut saved = ctx.dice.snapshot();
    let mut unported = |dice: &mut D| {
        if let Some(d) = saved.take() {
            *dice = d;
        }
        Flow::Unported
    };
    for &(t, bit, _) in &teams {
        if flags & bit == 0 {
            continue;
        }
        let rookies = ctx.dice.d3(RollKind::Other) + ctx.dice.d3(RollKind::Other) + 1;
        let n = hires.rookie_n[t] as usize;
        if n == 0 {
            continue;
        }
        let mut order = [0usize, 1, 2, 3];
        collections_shuffle(&mut order[..n.min(ROOKIE_CANDIDATES)], &mut ctx.dice);
        let c = order[0];
        for _ in 0..rookies {
            // `roll_gender`: not held.
            ctx.dice.die(4, RollKind::Other);
            if add_player(&mut pos, &mut table, &mut raise, t, &hires.rookie[t][c], hires.rookie_trainable[t][c]).is_none() {
                return unported(&mut ctx.dice);
            }
        }
    }
    if remake_with(&mut pos, &table, raise).is_none() {
        return unported(&mut ctx.dice);
    }
    ctx.pos = pos;
    Flow::Next
}

/// `set_parameter`: the step takes none.
pub fn set_param(_e: &mut Entry, _p: &Param) -> Recv {
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::TEAM_SLOTS;
    use crate::dice::SeededDice;
    use crate::enums::StepId;
    use crate::geom::{Coord, Path, RSV_AWAY_X};
    use crate::players::Raise;
    use crate::pstate::{PState, RESERVE};
    use crate::state::{PlayerData, Position, SkillSet};

    fn rookie(ma: i8) -> PlayerData {
        let mut s = SkillSet::EMPTY;
        s.insert(crate::enums::SkillId::Loner);
        PlayerData::new([ma, 3, 3, 4, 9], s, crate::props::PropSet::EMPTY)
    }

    fn ctx(seed: u64) -> Ctx<SeededDice> {
        let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(seed), path: Path::EMPTY };
        let mut r = Raise::NONE;
        r.hires.rookies_held = [true, true];
        r.hires.rookie_n = [2, 1];
        r.hires.rookie[0] = [rookie(6), rookie(7), PlayerData::EMPTY, PlayerData::EMPTY];
        r.hires.rookie[1][0] = rookie(5);
        r.hires.rookie_trainable[1][0] = 12;
        c.pos.players.set_raise(r);
        c
    }

    /// `start_returns_next_step`: without riotous rookies the step goes on.
    #[test]
    fn without_riotous_rookies_the_step_goes_on() {
        let mut c = ctx(0);
        let mut e = Entry::new(StepId::RiotousRookies);
        assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Next);
        assert_eq!(c.dice.calls, 0);
    }

    /// Java `hireRiotousRookies`: two d3 + 1 rookies of the position the collections shuffle
    /// puts first, each with a d4 for his gender, RESERVES in the team's box in its next slots;
    /// the home team first.
    #[test]
    fn riotous_rookies_join_the_team() {
        for seed in 0..6 {
            let mut c = ctx(seed);
            c.pos.g.pregame.flags |= pg::ADD_LINEMEN_HOME | pg::ADD_LINEMEN_AWAY;
            c.pos.g.team_players = [11, 11];
            let mut dice = c.dice;
            let home = dice.d3(RollKind::Other) + dice.d3(RollKind::Other) + 1;
            let mut order = [0usize, 1];
            collections_shuffle(&mut order, &mut dice);
            for _ in 0..home {
                dice.die(4, RollKind::Other);
            }
            let away = dice.d3(RollKind::Other) + dice.d3(RollKind::Other) + 1;
            for _ in 0..away {
                dice.die(4, RollKind::Other);
            }
            let mut e = Entry::new(StepId::RiotousRookies);
            assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Next);
            assert_eq!(c.dice, dice, "seed {seed}");
            assert_eq!(c.pos.g.team_players, [11 + home as u8, 11 + away as u8]);
            for k in 0..home as usize {
                assert_eq!(c.pos.players[11 + k], rookie(6 + order[0] as i8));
            }
            let s = TEAM_SLOTS + 11;
            assert_eq!(c.pos.players[s], rookie(5));
            assert_eq!(c.pos.board.state(s as u8), Some(PState(RESERVE)));
            assert_eq!(c.pos.board.coord(s as u8), Coord::new(RSV_AWAY_X, 0));
            assert_eq!(c.pos.players.raise().hires.trainable_slots[s], 12);
        }
    }

    /// No rookie position: the dice are rolled, nobody joins. A value other than 1, rookies not
    /// held, or no room are not played.
    #[test]
    fn what_riotous_rookies_do_not_play() {
        let mut c = ctx(1);
        let mut r = *c.pos.players.raise();
        r.hires.rookie_n[1] = 0;
        c.pos.players.set_raise(r);
        c.pos.g.pregame.flags |= pg::ADD_LINEMEN_AWAY;
        let mut e = Entry::new(StepId::RiotousRookies);
        assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Next);
        assert_eq!((c.pos.g.team_players, c.dice.calls > 0), ([0, 0], true));
        for k in 0..3 {
            let mut c = ctx(1);
            c.pos.g.pregame.flags |= pg::ADD_LINEMEN_HOME;
            match k {
                0 => c.pos.g.pregame.flags |= pg::ADD_LINEMEN_MORE_HOME,
                1 => {
                    let mut r = *c.pos.players.raise();
                    r.hires.rookies_held[0] = false;
                    c.pos.players.set_raise(r);
                }
                _ => c.pos.g.team_players[0] = TEAM_SLOTS as u8 - 2,
            }
            let (before, dice) = (c.pos.g, c.dice);
            assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Unported, "{k}");
            assert!(c.pos.g == before && c.dice == dice);
        }
    }
}
