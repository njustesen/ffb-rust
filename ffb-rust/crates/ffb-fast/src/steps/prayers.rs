//! bb2025 `StepPrayers`: `ffb-engine/src/step/bb2025/start/step_prayers.rs`.
//!
//! Ported: the count of prayers each team gets (the bought ones, and the additional ones of
//! the team with the lower team value: one per `Pregame::prayers_cost` of the difference, at
//! most the 16 rolls less those it bought, when `pg::PRAYERS_FOR_UNDERDOG`); no prayer for
//! either team → NEXT_STEP; else the PRAYER steps (`steps::prayer`), home then away, each roll
//! drawn from the team's list of the 16 rolls left by `Collections.shuffle` on the collections
//! stream and its first element (roll 8 between the §U1.5 commits, `pg::PRAYER_ROLL_8`).
//! Unported: a team value that is no whole thousand or does not fit the payload word.
//!
//! Not carried: the prayer amount event. (F17.1) The prayer amount report is a record
//! (`Rep::PrayerAmount`), on recording dice only.
//!
//! Payload: the home and the away team value in thousands, the prayers bought by the home and
//! by the away team, and [`UNHELD`] set when a published team value did not fit.

use crate::dice::Dice;
use crate::enums::ParamKey;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::state::pg;
use crate::steps::{Field, FieldKind};

pub const TV_HOME: usize = 0;
pub const TV_AWAY: usize = 1;
pub const BOUGHT_HOME: usize = 2;
pub const BOUGHT_AWAY: usize = 3;
/// 1: a published team value is not held (no whole thousand, or too large).
pub const UNHELD: usize = 4;

/// The rolls of the bb2025 prayer table.
pub const PRAYER_ROLLS: i32 = 16;

pub const FIELDS: &[Field] = &[
    Field::new("teamValue", TV_HOME, FieldKind::Thousands, 0),
    Field::new("opponentTeamValue", TV_AWAY, FieldKind::Thousands, 0),
    Field::new("prayersBoughtHome", BOUGHT_HOME, FieldKind::Int, 0),
    Field::new("prayersBoughtAway", BOUGHT_AWAY, FieldKind::Int, 0),
];
pub const UNSET: &[&str] = &[];

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    if e.p[UNHELD] != 0 {
        return Flow::Unported;
    }
    let pg = ctx.pos.g.pregame;
    let (tv_home, tv_away) = (e.p[TV_HOME] as i32 * 1000, e.p[TV_AWAY] as i32 * 1000);
    let (bought_home, bought_away) = (e.p[BOUGHT_HOME] as i32, e.p[BOUGHT_AWAY] as i32);
    let additional = if pg.prayers_cost > 0 { (tv_away - tv_home).abs() / pg.prayers_cost } else { 0 };
    let home_receives = tv_home < tv_away;
    let (mut total_home, mut total_away) = (bought_home, bought_away);
    if pg.flags & pg::PRAYERS_FOR_UNDERDOG != 0 && additional > 0 {
        let already = if home_receives { bought_home } else { bought_away };
        let additional = additional.min(PRAYER_ROLLS - already);
        if D::RECORDS {
            // `ReportPrayerAmount(tvHome, tvAway, additionalPrayerAmount, homeReceives)`.
            ctx.dice.report(crate::report::Rep::PrayerAmount { tv_home, tv_away, amount: additional as i16, home: home_receives });
        }
        if home_receives {
            total_home += additional;
        } else {
            total_away += additional;
        }
    }
    if total_home + total_away > 0 {
        // `add_prayer_sequence_entries`, home then away: per prayer the team's list of the
        // rolls left is shuffled on the collections stream and its first roll taken.
        let hard_coded_roll_8 = pg.flags & pg::PRAYER_ROLL_8 != 0;
        let mut seq = [Entry::new(crate::enums::StepId::Prayer); 2 * PRAYER_ROLLS as usize];
        let mut n = 0;
        for (home, total) in [(true, total_home), (false, total_away)] {
            let mut rolls: [i16; PRAYER_ROLLS as usize] = core::array::from_fn(|i| i as i16 + 1);
            let mut left = PRAYER_ROLLS as usize;
            for _ in 0..total {
                if left == 0 {
                    break;
                }
                crate::dice::collections_shuffle(&mut rolls[..left], &mut ctx.dice);
                // §U1.5 `availablePrayerRolls.add(0, 8)` then `remove(0)`: roll 8, the list as
                // shuffled.
                let r = if hard_coded_roll_8 {
                    8
                } else {
                    let r = rolls[0];
                    rolls.copy_within(1..left, 0);
                    left -= 1;
                    r
                };
                seq[n] = super::prayer::entry(r, home);
                n += 1;
            }
        }
        fx.push(&seq[..n]);
    }
    Flow::Next
}

/// `set_parameter` / `consumes_parameter`: TV_HOME, TV_AWAY, PRAYERS_BOUGHT_HOME and
/// PRAYERS_BOUGHT_AWAY are stored and consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::TvHome | ParamKey::TvAway => {
            let at = if p.key == ParamKey::TvHome { TV_HOME } else { TV_AWAY };
            if p.v % 1000 == 0 && p.v / 1000 <= i16::MAX as i32 && p.v / 1000 >= i16::MIN as i32 {
                e.p[at] = (p.v / 1000) as i16;
            } else {
                e.p[UNHELD] = 1;
            }
        }
        ParamKey::PrayersBoughtHome | ParamKey::PrayersBoughtAway => {
            let at = if p.key == ParamKey::PrayersBoughtHome { BOUGHT_HOME } else { BOUGHT_AWAY };
            match i16::try_from(p.v) {
                Ok(v) => e.p[at] = v,
                Err(_) => e.p[UNHELD] = 1,
            }
        }
        _ => return Recv::Pass,
    }
    Recv::Consumed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::StepId;
    use crate::geom::Path;
    use crate::state::Position;

    fn ctx() -> Ctx<SeededDice> {
        Ctx { pos: Position::blank(), dice: SeededDice::new(0), path: Path::EMPTY }
    }

    fn step(tv_home: i32, tv_away: i32, bought_home: i32, bought_away: i32) -> Entry {
        let mut e = Entry::new(StepId::Prayers);
        for (key, v) in [
            (ParamKey::TvHome, tv_home),
            (ParamKey::TvAway, tv_away),
            (ParamKey::PrayersBoughtHome, bought_home),
            (ParamKey::PrayersBoughtAway, bought_away),
        ] {
            assert_eq!(set_param(&mut e, &Param { key, v }), Recv::Consumed);
        }
        e
    }

    /// The flow and the rolls of the PRAYER steps pushed, home ones as `r`, away ones as
    /// `100 + r`.
    fn draw(c: &mut Ctx<SeededDice>, mut e: Entry) -> (Flow, Vec<i16>) {
        let mut fx = Fx::new();
        let flow = start(c, &mut e, &mut fx);
        let rolls = fx
            .pushed()
            .iter()
            .map(|p| {
                assert_eq!((p.step, p.p[super::super::prayer::FIRST_RUN]), (StepId::Prayer, 1));
                p.p[super::super::prayer::ROLL] + if p.p[super::super::prayer::TEAM] == 2 { 0 } else { 100 }
            })
            .collect();
        (flow, rolls)
    }

    /// The flow, with Next as Unported when it pushes prayers (the count tests below).
    fn run(c: &mut Ctx<SeededDice>, e: Entry) -> Flow {
        match draw(c, e) {
            (Flow::Next, rolls) if !rolls.is_empty() => Flow::Unported,
            (flow, _) => flow,
        }
    }

    /// `step_prayers.rs` `tv_gap_awards_prayers_to_underdog`, `prayer_rolls_are_unique_within_sequence`
    /// (per team), `prayers_capped_by_available_rolls` (all 16 for one team), and
    /// `the_hard_coded_roll_8_lives_between_its_two_commits` (`pg::PRAYER_ROLL_8`); bought
    /// prayers of both teams, home first.
    #[test]
    fn the_prayer_steps_are_drawn_from_the_collections_stream() {
        let mut c = ctx();
        let (flow, rolls) = draw(&mut c, step(1_000_000, 1_000_000, 2, 3));
        assert_eq!((flow, rolls.len()), (Flow::Next, 5));
        assert!(rolls[..2].iter().all(|r| (1..=16).contains(r)) && rolls[2..].iter().all(|r| (101..=116).contains(r)));
        assert!(rolls[0] != rolls[1] && rolls[2] != rolls[3] && rolls[3] != rolls[4] && rolls[2] != rolls[4]);
        // The draw by hand: shuffle the rolls left, take the first.
        let mut d = SeededDice::new(0);
        let mut want = Vec::new();
        for (off, n) in [(0, 2), (100, 3)] {
            let mut list: Vec<i16> = (1..=16).collect();
            for _ in 0..n {
                crate::dice::collections_shuffle(&mut list, &mut d);
                want.push(list.remove(0) + off);
            }
        }
        assert_eq!(rolls, want);
        // All 16 for one team: every roll once.
        let (_, mut rolls) = draw(&mut ctx(), step(0, 2_000_000, 0, 0));
        assert_eq!(rolls.len(), 16);
        rolls.sort();
        assert_eq!(rolls, (1..=16).collect::<Vec<_>>());
        let mut c = ctx();
        c.pos.g.pregame.flags |= pg::PRAYER_ROLL_8;
        assert_eq!(draw(&mut c, step(1_000_000, 1_000_000, 3, 1)).1, [8, 8, 8, 108]);
    }

    /// `equal_tv_no_prayers_returns_next_step`, `tv_gap_awards_prayers_to_underdog`,
    /// `json_round_trip` (the parameters stored), `set_parameter_*_accepted`.
    #[test]
    fn prayers_are_counted_as_the_engine_counts_them() {
        let mut c = ctx();
        assert_eq!(run(&mut c, step(1_000_000, 1_000_000, 0, 0)), Flow::Next);
        // A gap below the cost: none.
        assert_eq!(run(&mut c, step(1_000_000, 1_045_000, 0, 0)), Flow::Next);
        assert_eq!(run(&mut c, step(1_050_000, 1_000_000, 0, 0)), Flow::Unported);
        assert_eq!(run(&mut c, step(800_000, 1_000_000, 0, 0)), Flow::Unported);
        // Bought prayers.
        assert_eq!(run(&mut c, step(1_000_000, 1_000_000, 0, 1)), Flow::Unported);
        // `prayer_options_are_read_under_their_real_keys`: a 10k cost and a 30k gap.
        c.pos.g.pregame.prayers_cost = 10_000;
        assert_eq!(run(&mut c, step(0, 30_000, 0, 0)), Flow::Unported);
        // `a_zero_prayer_cost_grants_nothing_from_its_switch_on`.
        c.pos.g.pregame.prayers_cost = 0;
        assert_eq!(run(&mut c, step(800_000, 1_000_000, 0, 0)), Flow::Next);
        // The option INDUCEMENT_PRAYERS_AVAILABLE_FOR_UNDERDOG off.
        c.pos.g.pregame.prayers_cost = 50_000;
        c.pos.g.pregame.flags &= !pg::PRAYERS_FOR_UNDERDOG;
        assert_eq!(run(&mut c, step(800_000, 1_000_000, 0, 0)), Flow::Next);
    }

    /// The payload words, and a team value the word cannot hold.
    #[test]
    fn the_parameters_are_stored() {
        let e = step(1_100_000, 1_250_000, 1, 2);
        assert_eq!(e.p[..UNHELD + 1], [1100, 1250, 1, 2, 0]);
        let mut e = Entry::new(StepId::Prayers);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::TvAway, v: 1_000_500 }), Recv::Consumed);
        assert_eq!(e.p[UNHELD], 1);
        assert_eq!(run(&mut ctx(), e), Flow::Unported);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::EndTurn, v: 1 }), Recv::Pass);
    }
}
