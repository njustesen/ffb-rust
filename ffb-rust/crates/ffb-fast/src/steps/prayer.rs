//! bb2025 `StepPrayer`: `ffb-engine/src/step/bb2025/step_prayer.rs`, with the bb2025 prayer
//! handlers (`ffb-engine/src/inducements/bb2025/prayers/`).
//!
//! The step applies the prayer of its roll (`PrayerFactory::for_roll`, the bb2025 table of
//! rolls 1 to 16) for its team. Ported, on the first run: a roll without a prayer (no handler:
//! NEXT_STEP), and the prayers whose effect is a flag of the game:
//! - 1 Treacherous Trapdoor: the two trap doors (`g.trap_doors`);
//! - 2 Friends with the Ref (`g.friends_with_ref` of the team);
//! - 9 Moles under the Pitch (`g.moles` of the team);
//! - 10 Perfect Passing and 11 Dazzling Catching: the team's additional completion / catch
//!   SPP, which no ported rule reads and `Position` does not hold (the bridge does not hold
//!   them either: entering never reads them);
//! - 12 Fan Interaction (`g.fan_interaction` of the team);
//! - 13 Fouling Frenzy (`g.fouling_frenzy` of the team);
//! - 14 Throw a Rock: the team's `throwARock` inducement one value more (`TurnData::rocks`,
//!   `ind::SPELL_OR_ROCK`);
//! - 15 Under Scrutiny (`g.under_scrutiny` of the OPPONENT).
//!
//! Unported: the prayers that change a player (3 Stiletto, 4 Iron Man, 5 Knuckle Dusters,
//! 6 Bad Habits, 7 Greasy Cleats, 8 Blessed Statue of Nuffle / Blessing of Nuffle, 16 Intensive
//! Training: a random draw, a player dialog or a skill dialog, and the player enhancements);
//! the step's second run (the dialog answer); a step without a team.
//!
//! Not carried: the prayer roll report and its event, the animation, the prayer added to the
//! team's inducement set (`add_prayer`: read at the end of the game only), the player markings
//! update.
//!
//! Payload: the roll, the team (0 none, 1 away, 2 home), and 1 while it is the first run.

use crate::dice::Dice;
use crate::enums::ParamKey;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::state::ind;
use crate::steps::{Field, FieldKind};

pub const ROLL: usize = 0;
/// 0: no team; 1: the away team; 2: the home team.
pub const TEAM: usize = 1;
/// 1 on the first run (`firstRun`).
pub const FIRST_RUN: usize = 2;

pub const FIELDS: &[Field] = &[
    Field::new("roll", ROLL, FieldKind::Int, 0),
    Field::new("teamId", TEAM, FieldKind::HomeTeam, 0).plus_one(),
    Field::new("firstRun", FIRST_RUN, FieldKind::Bool, 0),
];
/// The chosen player and skill of a dialog prayer.
pub const UNSET: &[&str] = &["playerId", "skill"];

/// The bb2025 prayer rolls.
pub mod roll {
    pub const TREACHEROUS_TRAPDOOR: i16 = 1;
    pub const FRIENDS_WITH_THE_REF: i16 = 2;
    pub const STILETTO: i16 = 3;
    pub const IRON_MAN: i16 = 4;
    pub const KNUCKLE_DUSTERS: i16 = 5;
    pub const BAD_HABITS: i16 = 6;
    pub const GREASY_CLEATS: i16 = 7;
    pub const BLESSED_STATUE_OF_NUFFLE: i16 = 8;
    pub const MOLES_UNDER_THE_PITCH: i16 = 9;
    pub const PERFECT_PASSING: i16 = 10;
    pub const DAZZLING_CATCHING: i16 = 11;
    pub const FAN_INTERACTION: i16 = 12;
    pub const FOULING_FRENZY: i16 = 13;
    pub const THROW_A_ROCK: i16 = 14;
    pub const UNDER_SCRUTINY: i16 = 15;
    pub const INTENSIVE_TRAINING: i16 = 16;
}

/// A fresh step of `StepPrayers::add_prayer_sequence_entries`: `roll` for the home team or not.
pub const fn entry(roll: i16, home: bool) -> Entry {
    let mut e = Entry::new(crate::enums::StepId::Prayer);
    e.p[ROLL] = roll;
    e.p[TEAM] = 1 + home as i16;
    e.p[FIRST_RUN] = 1;
    e
}

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, _fx: &mut Fx) -> Flow {
    // The second run applies a dialog's answer; no ported prayer shows one.
    if e.p[FIRST_RUN] == 0 || e.p[TEAM] == 0 {
        return Flow::Unported;
    }
    let t = (e.p[TEAM] == 1) as usize;
    let g = &mut ctx.pos.g;
    match e.p[ROLL] {
        roll::TREACHEROUS_TRAPDOOR => g.trap_doors = true,
        roll::FRIENDS_WITH_THE_REF => g.friends_with_ref[t] = true,
        roll::MOLES_UNDER_THE_PITCH => g.moles[t] = true,
        // The team's additional completion / catch SPP: not held (see the module doc).
        roll::PERFECT_PASSING | roll::DAZZLING_CATCHING => {}
        roll::FAN_INTERACTION => g.fan_interaction[t] = true,
        roll::FOULING_FRENZY => g.fouling_frenzy[t] = true,
        roll::THROW_A_ROCK => {
            let td = &mut ctx.pos.turn[t];
            if td.rocks == i8::MAX {
                return Flow::Unported;
            }
            td.rocks += 1;
            td.inducements |= ind::SPELL_OR_ROCK;
        }
        roll::UNDER_SCRUTINY => g.under_scrutiny[1 - t] = true,
        // A player prayer.
        roll::STILETTO..=roll::BLESSED_STATUE_OF_NUFFLE | roll::INTENSIVE_TRAINING => return Flow::Unported,
        // No prayer for the roll: no handler, the report only.
        _ => {}
    }
    e.p[FIRST_RUN] = 0;
    Flow::Next
}

/// `set_parameter`: PRAYER_ROLL is stored (the step has no `consumes_parameter`: the parameter
/// goes on); TEAM_ID (a team id the parameter value does not carry) is not known.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::PrayerRoll => match i16::try_from(p.v) {
            Ok(v) => {
                e.p[ROLL] = v;
                Recv::Pass
            }
            Err(_) => Recv::Unknown,
        },
        ParamKey::TeamId => Recv::Unknown,
        _ => Recv::Pass,
    }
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

    fn run(c: &mut Ctx<SeededDice>, roll: i16, home: bool) -> Flow {
        start(c, &mut entry(roll, home), &mut Fx::new())
    }

    /// `step_prayer.rs` `init_reads_prayer_roll_and_team_id` (the roll stored; the team id is
    /// a string the fast parameter does not carry).
    #[test]
    fn the_roll_is_stored() {
        let mut e = Entry::new(StepId::Prayer);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::PrayerRoll, v: 5 }), Recv::Pass);
        assert_eq!(e.p[ROLL], 5);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::TeamId, v: 0 }), Recv::Unknown);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::EndTurn, v: 1 }), Recv::Pass);
        let e = entry(12, true);
        assert_eq!(e.p[..FIRST_RUN + 1], [12, 2, 1]);
        assert_eq!(entry(1, false).p[TEAM], 1);
    }

    /// The flag prayers: `treacherous_trapdoor_handler.rs`, `friends_with_the_ref_handler.rs`,
    /// `moles_under_the_pitch_handler.rs` `init_effect_adds_moles`,
    /// `fan_interaction_handler.rs`, `fouling_frenzy_handler.rs`
    /// `init_effect_adds_fouling_frenzy`, `under_scrutiny_handler.rs`
    /// `init_effect_scrutinises_opponent` (the opponent, not the praying team).
    #[test]
    fn the_flag_prayers_set_their_flag() {
        for home in [true, false] {
            let (t, o) = if home { (0, 1) } else { (1, 0) };
            let mut c = ctx();
            assert_eq!(run(&mut c, roll::TREACHEROUS_TRAPDOOR, home), Flow::Next);
            assert!(c.pos.g.trap_doors);
            assert_eq!(run(&mut c, roll::FRIENDS_WITH_THE_REF, home), Flow::Next);
            assert!(c.pos.g.friends_with_ref[t] && !c.pos.g.friends_with_ref[o]);
            assert_eq!(run(&mut c, roll::MOLES_UNDER_THE_PITCH, home), Flow::Next);
            assert!(c.pos.g.moles[t] && !c.pos.g.moles[o]);
            assert_eq!(run(&mut c, roll::FAN_INTERACTION, home), Flow::Next);
            assert!(c.pos.g.fan_interaction[t] && !c.pos.g.fan_interaction[o]);
            assert_eq!(run(&mut c, roll::FOULING_FRENZY, home), Flow::Next);
            assert!(c.pos.g.fouling_frenzy[t] && !c.pos.g.fouling_frenzy[o]);
            assert_eq!(run(&mut c, roll::UNDER_SCRUTINY, home), Flow::Next);
            assert!(c.pos.g.under_scrutiny[o] && !c.pos.g.under_scrutiny[t]);
        }
    }

    /// `throw_a_rock_handler.rs` `init_effect_returns_true`: a `throwARock` of value 1, or one
    /// value more on the one the team holds.
    #[test]
    fn throw_a_rock_adds_a_rock() {
        let mut c = ctx();
        assert_eq!(run(&mut c, roll::THROW_A_ROCK, false), Flow::Next);
        assert_eq!((c.pos.turn[1].rocks, c.pos.turn[1].inducements & ind::SPELL_OR_ROCK), (1, ind::SPELL_OR_ROCK));
        assert_eq!((c.pos.turn[0].rocks, c.pos.turn[0].inducements), (0, 0));
        assert_eq!(run(&mut c, roll::THROW_A_ROCK, false), Flow::Next);
        assert_eq!(c.pos.turn[1].rocks, 2);
    }

    /// `dazzling_catching_handler.rs` `init_effect_adds_catches_spp_teams`,
    /// `perfect_passing_handler.rs` `init_effect_adds_completion_spp_teams` (not held), and
    /// `step_prayer.rs` `a_roll_with_no_prayer_goes_to_the_next_step`: nothing held changes.
    #[test]
    fn the_spp_prayers_and_a_roll_without_a_prayer_change_nothing_held() {
        for r in [roll::PERFECT_PASSING, roll::DAZZLING_CATCHING, 0, 17] {
            let mut c = ctx();
            let before = c.pos.g;
            assert_eq!(run(&mut c, r, true), Flow::Next);
            assert!(c.pos.g == before && c.pos.turn == ctx().pos.turn, "{r}");
        }
    }

    /// The player prayers, the second run and a step without a team are unported.
    #[test]
    fn the_player_prayers_are_unported() {
        for r in roll::STILETTO..=roll::BLESSED_STATUE_OF_NUFFLE {
            assert_eq!(run(&mut ctx(), r, true), Flow::Unported, "{r}");
        }
        assert_eq!(run(&mut ctx(), roll::INTENSIVE_TRAINING, true), Flow::Unported);
        let mut e = entry(roll::MOLES_UNDER_THE_PITCH, true);
        e.p[FIRST_RUN] = 0;
        assert_eq!(start(&mut ctx(), &mut e, &mut Fx::new()), Flow::Unported);
        let mut e = entry(roll::MOLES_UNDER_THE_PITCH, true);
        e.p[TEAM] = 0;
        assert_eq!(start(&mut ctx(), &mut e, &mut Fx::new()), Flow::Unported);
    }
}
