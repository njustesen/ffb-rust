//! bb2025 `StepPrayers`: `ffb-engine/src/step/bb2025/start/step_prayers.rs`.
//!
//! Ported: the count of prayers each team gets (the bought ones, and the additional ones of
//! the team with the lower team value: one per `Pregame::prayers_cost` of the difference, at
//! most the 16 rolls less those it bought, when `pg::PRAYERS_FOR_UNDERDOG`); no prayer for
//! either team → NEXT_STEP.
//! Unported: any prayer (the PRAYER steps it pushes are drawn from the collections stream, and
//! are not ported); a team value that is no whole thousand or does not fit the payload word.
//!
//! Not carried: the prayer amount report and its event.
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
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, _fx: &mut Fx) -> Flow {
    if e.p[UNHELD] != 0 {
        return Flow::Unported;
    }
    let pg = &ctx.pos.g.pregame;
    let (tv_home, tv_away) = (e.p[TV_HOME] as i32 * 1000, e.p[TV_AWAY] as i32 * 1000);
    let (bought_home, bought_away) = (e.p[BOUGHT_HOME] as i32, e.p[BOUGHT_AWAY] as i32);
    let additional = if pg.prayers_cost > 0 { (tv_away - tv_home).abs() / pg.prayers_cost } else { 0 };
    let home_receives = tv_home < tv_away;
    let (mut total_home, mut total_away) = (bought_home, bought_away);
    if pg.flags & pg::PRAYERS_FOR_UNDERDOG != 0 && additional > 0 {
        let already = if home_receives { bought_home } else { bought_away };
        let additional = additional.min(PRAYER_ROLLS - already);
        if home_receives {
            total_home += additional;
        } else {
            total_away += additional;
        }
    }
    if total_home + total_away > 0 {
        // The PRAYER steps.
        return Flow::Unported;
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

    fn run(c: &mut Ctx<SeededDice>, mut e: Entry) -> Flow {
        start(c, &mut e, &mut Fx::new())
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
