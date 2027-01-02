//! `StepCoinChoice`: `ffb-engine/src/step/phase/kickoff/step_coin_choice.rs`.
//!
//! Ported whole: without a call the step waits (`act::COIN_CHOICE`); with one the coin is
//! thrown (one draw of a two-sided die on the main stream, heads on a 1) and CHOOSING_TEAM_ID
//! is published: the team that plays when the call was right, else the other.
//!
//! Not carried: the dialogs. Reported (F17.1): `coinThrow` (the coach's name is roster data:
//! `coachName` of the bridge's model-view needs).
//!
//! Payload: the call as value + 1 (0 = none yet, 1 = tails, 2 = heads). CHOOSING_TEAM_ID
//! carries 1 for the home team and 0 for the away team.

use crate::dice::{Dice, RollKind};
use crate::enums::ParamKey;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::rules::{act, Action, Ctx};
use crate::stack::Entry;
use crate::steps::{Field, FieldKind};

pub const CHOICE: usize = 0;

pub const FIELDS: &[Field] = &[Field::new("coinChoiceHeads", CHOICE, FieldKind::Bool, 0).plus_one()];
pub const UNSET: &[&str] = &[];

/// `start`.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    execute(ctx, e, fx)
}

/// `handle_command`: a coin call is stored; any command runs `execute_step`.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    if a.kind != act::COIN_CHOICE {
        return Flow::Unported;
    }
    e.p[CHOICE] = (a.a != 0) as i16 + 1;
    execute(ctx, e, fx)
}

fn execute<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    if e.p[CHOICE] == 0 {
        // `showDialog(DialogCoinChoiceParameter, false)`.
        if D::RECORDS {
            crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::COIN_CHOICE, false);
        }
        return Flow::Continue;
    }
    let called_heads = e.p[CHOICE] == 2;
    // `rng.bool()`: `range(2) == 0`, a two-sided die showing 1.
    let heads = ctx.dice.die(2, RollKind::Coin) == 1;
    let home_playing = ctx.pos.g.home_playing;
    // `ReportCoinThrow(coinThrowHeads, the playing team's coach, coinChoiceHeads)`.
    if D::RECORDS {
        ctx.dice.report(crate::report::Rep::CoinThrow { heads, team: !home_playing as u8, called_heads });
    }
    let away_chooses = (home_playing && heads != called_heads) || (!home_playing && heads == called_heads);
    // `showDialog(DialogReceiveChoiceParameter(choosing team), false)`.
    if D::RECORDS {
        crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::RECEIVE_CHOICE, false);
    }
    fx.publish(ParamKey::ChoosingTeamId, !away_chooses as i32);
    Flow::Next
}

/// `set_parameter`: the step takes none.
pub fn set_param(_e: &mut Entry, _p: &Param) -> Recv {
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enums::StepId;
    use crate::geom::Path;
    use crate::state::Position;

    struct Fixed(i32, u64);
    impl Dice for Fixed {
        fn die(&mut self, sides: u32, _kind: RollKind) -> i32 {
            assert_eq!(sides, 2);
            self.1 += 1;
            self.0
        }
        fn collections_next_int(&mut self, _bound: i32) -> i32 {
            0
        }
        fn main_calls(&self) -> u64 {
            self.1
        }
    }

    fn ctx(coin: i32, home_playing: bool) -> Ctx<Fixed> {
        let mut c = Ctx { pos: Position::blank(), dice: Fixed(coin, 0), path: Path::EMPTY };
        c.pos.g.home_playing = home_playing;
        c
    }

    /// `start_without_choice_returns_cont`, `set_parameter_returns_false`.
    #[test]
    fn without_a_call_the_step_waits() {
        let mut c = ctx(1, true);
        let mut e = Entry::new(StepId::CoinChoice);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        assert_eq!(c.dice.main_calls(), 0);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::ChoosingTeamId, v: 1 }), Recv::Pass);
        assert_eq!(e, Entry::new(StepId::CoinChoice));
    }

    /// `coin_choice_command_triggers_execute`, `publishes_choosing_team_id`: the team that
    /// plays chooses when the call was right, the other team when it was wrong.
    #[test]
    fn the_coin_names_the_choosing_team() {
        // (coin die, home playing, called heads) -> the home team chooses
        for (coin, home_playing, call, home_chooses) in [
            (1, true, true, true),
            (1, true, false, false),
            (2, true, true, false),
            (2, true, false, true),
            (1, false, true, false),
            (1, false, false, true),
            (2, false, true, true),
            (2, false, false, false),
        ] {
            let mut c = ctx(coin, home_playing);
            let mut e = Entry::new(StepId::CoinChoice);
            let mut fx = Box::new(Fx::new());
            let a = Action::new(act::COIN_CHOICE, call as i16, 0);
            assert_eq!(command(&mut c, &mut e, &a, &mut fx), Flow::Next);
            assert_eq!(e.p[CHOICE], call as i16 + 1);
            assert_eq!(c.dice.main_calls(), 1);
            let p = fx.published(0).unwrap();
            assert_eq!((p.key, p.v), (ParamKey::ChoosingTeamId, home_chooses as i32), "{coin} {home_playing} {call}");
            assert!(fx.published(1).is_none());
        }
    }
}
