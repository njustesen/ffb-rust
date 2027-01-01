//! `StepReferee`: `ffb-engine/src/step/action/foul/step_referee.rs` with the bb2025 referee,
//! `skill_behaviour/bb2025/sneaky_git_behaviour.rs` `referee` (`RefereeRules::BB2025`).
//!
//! Ported: no result or no acting player, the next step; else the referee spots a double of
//! the armour dice (not looked at for a Sneaky Git whose foul did not break the armour, unless
//! the option SNEAKY_GIT_BAN_TO_KO) or, with the armour broken, of the injury dice, or a
//! broken armour of a team Under Scrutiny; not spotted, one d6 for each Biased Referee of the
//! team that does not play until one shows 5 or more (12-25 inducement round). Spotted: the
//! next step; else the end label. An armour broken without a roll (`F_NO_ARMOUR_ROLL`) whose
//! dice are looked at: the step waits without a prompt (JD-002, as the engine).
//!
//! Not carried: the Biased Referee reports, the events, the whistle. Reported (F17.1):
//! `referee`.
//!
//! Unported while `Scalars::foul_unheld`: an armour broken without a roll.
//!
//! Payload: the end label and what the referee reads of the defender's injury result
//! (`F_*`). The engine step holds the whole result; of a result of a foul the fast core made,
//! these four facts are all the step reads. The doubles come with `ParamKey::FoulDoubles`
//! (consumed here), the rest with INJURY_RESULT.

use crate::board::NO_SLOT;
use crate::dice::{Dice, RollKind};
use crate::enums::{ApothecaryMode, Label, ParamKey, SkillId};
use crate::injury::{kind, Injury, FOUL_ARMOUR_DOUBLE, FOUL_INJURY_DOUBLE, FOUL_NO_ARMOUR_ROLL};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::steps::{Field, FieldKind};

pub const GOTO_ON_END: usize = 0;
pub const FACTS: usize = 1;

/// The step holds a result (`injury_result_defender` is some).
pub const F_HELD: i16 = 1 << 0;
pub const F_ARMOUR_BROKEN: i16 = 1 << 1;
/// The two armour dice are equal.
pub const F_ARMOUR_DOUBLE: i16 = 1 << 2;
/// The two injury dice are equal.
pub const F_INJURY_DOUBLE: i16 = 1 << 3;
/// The armour broke without an armour roll (a Ball & Chain defender).
pub const F_NO_ARMOUR_ROLL: i16 = 1 << 4;

pub const FIELDS: &[Field] =
    &[Field::label("gotoLabelOnEnd", GOTO_ON_END), Field::new("injuryResultDefender", FACTS, FieldKind::FoulFacts, 0)];
pub const UNSET: &[&str] = &[];

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, _fx: &mut Fx) -> Flow {
    let facts = e.p[FACTS];
    if facts & F_HELD == 0 {
        return Flow::Next;
    }
    let pos = &ctx.pos;
    let fouler = pos.acting.slot;
    if fouler == NO_SLOT {
        return Flow::Next;
    }
    if pos.g.foul_unheld {
        // (a) Only the bridge's converter sets it (a bb2016 card); `game_start` clears it.
        debug_assert!(false, "a foul the fast core does not hold");
        return Flow::Unported;
    }
    let broken = facts & F_ARMOUR_BROKEN != 0;
    let sneaky_git = pos.players[fouler as usize].has_skill(SkillId::SneakyGit);
    let ban_to_ko = pos.g.options & crate::state::opt::SNEAKY_GIT_BAN_TO_KO != 0;
    // JD-002: the armour dice looked at and none rolled: the engine's step waits, without a
    // prompt (Java's NullPointerException).
    if (!sneaky_git || broken || ban_to_ko) && facts & F_NO_ARMOUR_ROLL != 0 {
        return Flow::Continue;
    }
    let mut spotted = (!sneaky_git || broken || ban_to_ko) && facts & F_ARMOUR_DOUBLE != 0;
    if !spotted && broken {
        spotted = facts & F_INJURY_DOUBLE != 0;
    }
    // Under Scrutiny (bb2025: with the armour broken) of the fouler's team.
    let under_scrutiny = pos.g.under_scrutiny[!crate::board::is_home_slot(fouler) as usize];
    spotted |= under_scrutiny && broken;
    // `ReportReferee(spotted, underScrutiny)`, before the Biased Referees.
    if D::RECORDS {
        ctx.dice.report(crate::report::Rep::Referee { banned: spotted, under_scrutiny });
    }
    // The Biased Referees (SPOT_FOUL) of the team that does not play: one d6 each until a 5+.
    if !spotted {
        let count = ctx.pos.turn[ctx.pos.g.home_playing as usize].biased_refs;
        for _ in 0..count {
            let roll = ctx.dice.d6(RollKind::Other);
            spotted = roll > 4;
            if D::RECORDS {
                // `ReportBiasedRef(spotted, roll)`, each referee's roll.
                ctx.dice.report(crate::report::Rep::BiasedRef { spotted, roll: roll as i8 });
            }
            if spotted {
                break;
            }
        }
    }
    if spotted {
        Flow::Next
    } else {
        Flow::Goto(Label::from_u8(e.p[GOTO_ON_END] as u8))
    }
}

/// `set_parameter`: the result of the mode DEFENDER is stored, nothing of the engine's is
/// consumed. Only the result of a foul is held.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::GotoLabelOnEnd => e.p[GOTO_ON_END] = p.v as i16,
        ParamKey::FoulDoubles => {
            e.p[FACTS] &= !(F_ARMOUR_DOUBLE | F_INJURY_DOUBLE | F_NO_ARMOUR_ROLL);
            if p.v & FOUL_ARMOUR_DOUBLE != 0 {
                e.p[FACTS] |= F_ARMOUR_DOUBLE;
            }
            if p.v & FOUL_NO_ARMOUR_ROLL != 0 {
                e.p[FACTS] |= F_NO_ARMOUR_ROLL;
            }
            if p.v & FOUL_INJURY_DOUBLE != 0 {
                e.p[FACTS] |= F_INJURY_DOUBLE;
            }
            return Recv::Consumed;
        }
        ParamKey::InjuryResult => {
            let Some(injury) = Injury::unpack(p.v) else {
                // (a) The fast core publishes packed results only.
                debug_assert!(false, "an INJURY_RESULT that does not unpack");
                return Recv::Unknown;
            };
            if injury.mode == ApothecaryMode::Defender {
                if !matches!(injury.kind, kind::FOUL | kind::FOUL_CHAINSAW | kind::FOUL_FOR_SPP) {
                    // (a, m37 round 6) The Referee step stands only in the foul and pile-driver
                    // sequences (seqs::foul_build, pile_driver_build), below FOUL_CHAINSAW and
                    // FOUL with their HANDLE_DROP_PLAYER_CONTEXT steps: the chainsaw kickback's
                    // result has the mode ATTACKER (CHAINSAW_FOUL_KICKBACK), so the only DEFENDER
                    // result that reaches it is the foul's own (FOUL, FOUL_CHAINSAW, FOUL_FOR_SPP).
                    debug_assert!(false, "a defender's injury result of no foul kind at the referee");
                    return Recv::Unknown;
                }
                e.p[FACTS] = e.p[FACTS] & !F_ARMOUR_BROKEN | F_HELD | if injury.armor_broken { F_ARMOUR_BROKEN } else { 0 };
            }
        }
        _ => {}
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::StepId;
    use crate::geom::Path;
    use crate::pstate::{PRONE, STUNNED};
    use crate::state::{Position, SkillSet};

    const FOULER: u8 = 2;

    fn ctx(sneaky_git: bool) -> Ctx<SeededDice> {
        let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(1), path: Path::EMPTY };
        c.pos.acting.slot = FOULER;
        if sneaky_git {
            let mut skills = SkillSet::EMPTY;
            skills.insert(SkillId::SneakyGit);
            c.pos.players[FOULER as usize].set_skills(skills);
        }
        c
    }

    fn entry(broken: bool, doubles: i32) -> Entry {
        let mut e = Entry::new(StepId::Referee);
        set_param(&mut e, &Param { key: ParamKey::GotoLabelOnEnd, v: Label::END_FOULING as i32 });
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::FoulDoubles, v: doubles }), Recv::Consumed);
        let injury = Injury {
            defender: 40,
            mode: ApothecaryMode::Defender,
            base: if broken { STUNNED } else { PRONE },
            armor_broken: broken,
            attacker: FOULER,
            kind: kind::FOUL,
            ..Injury::FALL
        };
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::InjuryResult, v: injury.pack() }), Recv::Pass);
        e
    }

    fn run(c: &mut Ctx<SeededDice>, e: &mut Entry) -> Flow {
        let mut fx = Box::new(Fx::new());
        let flow = start(c, e, &mut fx);
        assert!(fx.published(0).is_none());
        assert_eq!(c.dice.calls, 0);
        flow
    }

    const END: Flow = Flow::Goto(Label::END_FOULING);

    /// `no_injury_result_returns_next`, `no_acting_player_returns_next`.
    #[test]
    fn without_a_result_or_a_fouler_the_step_goes_on() {
        let mut e = Entry::new(StepId::Referee);
        set_param(&mut e, &Param { key: ParamKey::GotoLabelOnEnd, v: Label::END_FOULING as i32 });
        assert_eq!(run(&mut ctx(false), &mut e), Flow::Next);
        let mut c = ctx(false);
        c.pos.acting.slot = NO_SLOT;
        assert_eq!(run(&mut c, &mut entry(false, 0)), Flow::Next);
    }

    /// `doubles_on_armor_roll_spotted`, `no_doubles_not_spotted`,
    /// `doubles_on_injury_roll_spotted_when_armor_broken`: an injury double counts only with
    /// the armour broken (it is not rolled otherwise).
    #[test]
    fn a_double_is_spotted() {
        assert_eq!(run(&mut ctx(false), &mut entry(false, FOUL_ARMOUR_DOUBLE)), Flow::Next);
        assert_eq!(run(&mut ctx(false), &mut entry(true, FOUL_ARMOUR_DOUBLE)), Flow::Next);
        assert_eq!(run(&mut ctx(false), &mut entry(false, 0)), END);
        assert_eq!(run(&mut ctx(false), &mut entry(true, 0)), END);
        assert_eq!(run(&mut ctx(false), &mut entry(true, FOUL_INJURY_DOUBLE)), Flow::Next);
    }

    /// `sneaky_git_not_spotted_on_armor_doubles_when_armor_not_broken`; with the armour broken
    /// the bb2025 Sneaky Git is spotted on either double.
    #[test]
    fn a_sneaky_git_hides_the_double_of_an_unbroken_armour() {
        assert_eq!(run(&mut ctx(true), &mut entry(false, FOUL_ARMOUR_DOUBLE)), END);
        assert_eq!(run(&mut ctx(true), &mut entry(true, FOUL_ARMOUR_DOUBLE)), Flow::Next);
        assert_eq!(run(&mut ctx(true), &mut entry(true, FOUL_INJURY_DOUBLE)), Flow::Next);
    }

    /// sneaky_git_behaviour.rs `armour_dice_checked` ("SNEAKY_GIT_BAN_TO_KO looks at it after
    /// all") and step_referee.rs `armor_double_with_sneaky_git_but_ban_to_ko_is_spotted` style:
    /// with the option the Sneaky Git's armour double of an unbroken armour is spotted.
    #[test]
    fn ban_to_ko_looks_at_the_sneaky_gits_armour_dice() {
        let mut c = ctx(true);
        c.pos.g.options |= crate::state::opt::SNEAKY_GIT_BAN_TO_KO;
        assert_eq!(run(&mut c, &mut entry(false, FOUL_ARMOUR_DOUBLE)), Flow::Next);
        assert_eq!(run(&mut c, &mut entry(false, 0)), END);
    }

    /// step_referee.rs `bb2025_under_scrutiny_spots_a_foul_only_when_the_armour_broke`,
    /// `without_under_scrutiny_a_no_doubles_foul_is_not_spotted`: the fouler's team Under
    /// Scrutiny is spotted on a broken armour without doubles, not on a held one; the other
    /// team's prayer does nothing. A FOUL_FOR_SPP result is held as a foul's.
    #[test]
    fn under_scrutiny_spots_a_broken_armour() {
        // FOULER (slot 2) is a home player.
        let mut c = ctx(false);
        c.pos.g.under_scrutiny = [true, false];
        assert_eq!(run(&mut c, &mut entry(true, 0)), Flow::Next);
        assert_eq!(run(&mut c, &mut entry(false, 0)), END);
        c.pos.g.under_scrutiny = [false, true];
        assert_eq!(run(&mut c, &mut entry(true, 0)), END);
        let mut e = Entry::new(StepId::Referee);
        let frenzy = Injury { defender: 40, mode: ApothecaryMode::Defender, attacker: FOULER, kind: kind::FOUL_FOR_SPP, ..Injury::FALL };
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::InjuryResult, v: frenzy.pack() }), Recv::Pass);
        assert_eq!(e.p[FACTS], F_HELD);
    }

    /// jd002_referee.rs (the defect left in): a broken armour without an armour roll (a Ball &
    /// Chain defender) whose dice are looked at parks the step without a prompt, whatever the
    /// injury dice; a Sneaky Git's are looked at too, the armour being broken.
    #[test]
    fn a_broken_armour_without_a_roll_parks_the_step() {
        for sneaky_git in [false, true] {
            for doubles in [FOUL_NO_ARMOUR_ROLL, FOUL_NO_ARMOUR_ROLL | FOUL_INJURY_DOUBLE] {
                let mut e = entry(true, doubles);
                assert_ne!(e.p[FACTS] & F_NO_ARMOUR_ROLL, 0);
                assert_eq!(run(&mut ctx(sneaky_git), &mut e), Flow::Continue);
            }
        }
        // The next doubles clear it.
        let mut e = entry(true, FOUL_NO_ARMOUR_ROLL);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::FoulDoubles, v: 0 }), Recv::Consumed);
        assert_eq!(run(&mut ctx(false), &mut e), END);
    }

    /// `set_parameter`: a result of another mode is not stored; one that is no foul's is not
    /// held; what `foul_unheld` covers is not played.
    #[test]
    fn only_the_defenders_foul_result_is_held() {
        let mut e = Entry::new(StepId::Referee);
        let other = Injury { defender: 40, mode: ApothecaryMode::Attacker, ..Injury::FALL };
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::InjuryResult, v: other.pack() }), Recv::Pass);
        assert_eq!(e, Entry::new(StepId::Referee));
        let fall = Injury { defender: 40, mode: ApothecaryMode::Defender, ..Injury::FALL };
        crate::entry::assert_impossible(Recv::Unknown, || set_param(&mut e, &Param { key: ParamKey::InjuryResult, v: fall.pack() }));
        let mut c = ctx(false);
        c.pos.g.foul_unheld = true;
        let mut e = entry(true, 0);
        crate::entry::assert_impossible(Flow::Unported, || start(&mut c, &mut e, &mut Fx::new()));
    }

    /// step_referee.rs `opponent_biased_referee_rolls_for_an_unspotted_foul`: a foul the referee
    /// did not spot rolls one d6 for each Biased Referee of the team that does not play, until
    /// one shows 5 or more; a spotted foul rolls nothing, and the playing team's referees none.
    #[test]
    fn the_biased_referees_of_the_opponent_roll() {
        let mut seen = [false; 2];
        for seed in 0..40 {
            let mut c = ctx(false);
            c.dice = SeededDice::new(seed);
            c.pos.g.home_playing = true;
            c.pos.turn[0].biased_refs = 3;
            c.pos.turn[1].biased_refs = 2;
            let mut d = SeededDice::new(seed);
            let (r1, r2) = (d.d6(RollKind::Other), d.d6(RollKind::Other));
            let spotted = r1 > 4 || r2 > 4;
            let flow = start(&mut c, &mut entry(true, 0), &mut Fx::new());
            assert_eq!(flow, if spotted { Flow::Next } else { END }, "{seed}");
            assert_eq!(c.dice.calls, if r1 > 4 { 1 } else { 2 });
            seen[spotted as usize] = true;
        }
        assert_eq!(seen, [true, true]);
        let mut c = ctx(false);
        c.pos.turn[1].biased_refs = 2;
        c.pos.g.home_playing = true;
        assert_eq!(start(&mut c, &mut entry(true, FOUL_INJURY_DOUBLE), &mut Fx::new()), Flow::Next);
        assert_eq!(c.dice.calls, 0);
    }
}
