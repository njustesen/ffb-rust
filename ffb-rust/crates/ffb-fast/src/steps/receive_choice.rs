//! `StepReceiveChoice`: `ffb-engine/src/step/phase/kickoff/step_receive_choice.rs`.
//!
//! Ported whole: without a choice the step waits (`act::RECEIVE_CHOICE`); with one the team
//! that plays (kicks) is set: the choosing team's opponent when it receives, else the choosing
//! team itself; `home_first_offense` is the other side, and the setup starts with the kicking
//! team.
//!
//! Not carried: the dialog. Reported (F17.1): `receiveChoice`.
//!
//! Payload: the choosing team (0 = none, 1 = the away team, 2 = the home team) and the choice
//! as value + 1 (0 = none yet).

use crate::dice::Dice;
use crate::enums::ParamKey;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::rules::{act, Action, Ctx};
use crate::stack::Entry;
use crate::steps::{Field, FieldKind, NONE};

pub const CHOOSING_TEAM: usize = 0;
pub const CHOICE: usize = 1;

pub const FIELDS: &[Field] = &[
    Field::new("choosingTeamId", CHOOSING_TEAM, FieldKind::HomeTeam, 0).plus_one(),
    Field::new("receiveChoice", CHOICE, FieldKind::Bool, 0).plus_one(),
];
pub const UNSET: &[&str] = &[];

/// `start`.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    execute(ctx, e, fx)
}

/// `handle_command`: a receive choice is stored; any command runs `execute_step`.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    if a.kind != act::RECEIVE_CHOICE {
        return Flow::Unported;
    }
    e.p[CHOICE] = (a.a != 0) as i16 + 1;
    execute(ctx, e, fx)
}

fn execute<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, _fx: &mut Fx) -> Flow {
    if e.p[CHOICE] == 0 {
        return Flow::Continue;
    }
    let receive = e.p[CHOICE] == 2;
    // `ReportReceiveChoice(the choosing team, receiveChoice)`: the home team's id when it
    // chooses, else the away team's (also for no choosing team).
    if D::RECORDS {
        crate::report::hide_dialog(&mut ctx.dice);
        ctx.dice.report(crate::report::Rep::ReceiveChoice { team: (e.p[CHOOSING_TEAM] != 2) as u8, receive });
    }
    let g = &mut ctx.pos.g;
    // Only the home team's id equals the choosing team's: no team is the away team's case.
    g.home_playing = if e.p[CHOOSING_TEAM] == 2 { !receive } else { receive };
    g.home_first_offense = !g.home_playing;
    g.setup_offense = false;
    Flow::Next
}

/// `set_parameter`: CHOOSING_TEAM_ID, not consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    if p.key == ParamKey::ChoosingTeamId {
        e.p[CHOOSING_TEAM] = match p.v {
            v if v == NONE as i32 => 0,
            0 => 1,
            1 => 2,
            // (a) The coin toss publishes home, away or none.
            _ => {
                debug_assert!(false, "a CHOOSING_TEAM_ID that is no team");
                return Recv::Unknown;
            }
        };
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::StepId;
    use crate::geom::Path;
    use crate::state::Position;

    fn ctx() -> Ctx<SeededDice> {
        let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(1), path: Path::EMPTY };
        c.pos.g.setup_offense = true;
        c
    }

    fn entry(home_chooses: Option<bool>) -> Entry {
        let mut e = Entry::new(StepId::ReceiveChoice);
        let v = home_chooses.map_or(NONE as i32, |h| h as i32);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::ChoosingTeamId, v }), Recv::Pass);
        e
    }

    /// `start_without_choice_returns_cont`, `set_parameter_accepts_choosing_team_id`.
    #[test]
    fn without_a_choice_the_step_waits() {
        let mut c = ctx();
        let mut e = entry(Some(true));
        assert_eq!(e.p[CHOOSING_TEAM], 2);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert!(c.pos.g.home_playing && c.pos.g.home_first_offense && c.pos.g.setup_offense);
        assert_eq!(entry(Some(false)).p[CHOOSING_TEAM], 1);
        assert_eq!(entry(None), Entry::new(StepId::ReceiveChoice));
    }

    /// `home_choosing_receive_sets_home_playing_false`,
    /// `away_choosing_receive_sets_home_playing_true`, and the kick choices.
    #[test]
    fn the_choice_names_the_kicking_team() {
        for (home_chooses, receive, home_playing) in [
            (Some(true), true, false),
            (Some(true), false, true),
            (Some(false), true, true),
            (Some(false), false, false),
            (None, true, true),
        ] {
            let mut c = ctx();
            let mut e = entry(home_chooses);
            let mut fx = Box::new(Fx::new());
            let a = Action::new(act::RECEIVE_CHOICE, receive as i16, 0);
            assert_eq!(command(&mut c, &mut e, &a, &mut fx), Flow::Next);
            assert_eq!(c.pos.g.home_playing, home_playing, "{home_chooses:?} {receive}");
            assert_eq!(c.pos.g.home_first_offense, !home_playing);
            assert!(!c.pos.g.setup_offense);
            assert_eq!(c.dice.calls, 0);
        }
    }
}
