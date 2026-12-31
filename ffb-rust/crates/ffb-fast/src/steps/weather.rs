//! `StepWeather`: `ffb-engine/src/step/game/start/step_weather.rs`.
//!
//! Ported whole: the weather roll (`GameRng::roll_weather`, two d6 on the main stream) read by
//! `DiceInterpreter::interpret_roll_weather` (the sum: 2 Sweltering Heat, 3 Very Sunny, 11
//! Pouring Rain, 12 Blizzard, else Nice) becomes the field's weather. Next step.
//!
//! Reported (F17.1): `weather`.
//!
//! Payload: none.

use crate::dice::{Dice, RollKind};
use crate::enums::Weather;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::steps::Field;

pub const FIELDS: &[Field] = &[];
pub const UNSET: &[&str] = &[];

/// `Weather::for_roll` of the sum of two d6.
pub const fn for_roll(total: i32) -> Weather {
    match total {
        2 => Weather::SwelteringHeat,
        3 => Weather::VerySunny,
        11 => Weather::PouringRain,
        12 => Weather::Blizzard,
        _ => Weather::Nice,
    }
}

/// `start`: roll, set the weather, next step.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, _e: &mut Entry, _fx: &mut Fx) -> Flow {
    let a = ctx.dice.d6(RollKind::Weather);
    let b = ctx.dice.d6(RollKind::Weather);
    ctx.pos.g.weather = for_roll(a + b);
    // `ReportWeather(weather, weatherRoll)`.
    if D::RECORDS {
        ctx.dice.report(crate::report::Rep::Weather { d1: a as i8, d2: b as i8 });
    }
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

    struct Rolls([i32; 2], u64);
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

    /// `start_sets_weather_on_field_model`, `start_returns_next_step`,
    /// `weather_changes_from_default` (and `interpret_roll_weather`): two d6, the sum names the
    /// weather.
    #[test]
    fn two_d6_name_the_weather() {
        for (rolls, want) in [
            ([1, 1], Weather::SwelteringHeat),
            ([1, 2], Weather::VerySunny),
            ([2, 2], Weather::Nice),
            ([4, 6], Weather::Nice),
            ([5, 6], Weather::PouringRain),
            ([6, 6], Weather::Blizzard),
        ] {
            let mut c = Ctx { pos: Position::blank(), dice: Rolls(rolls, 0), path: Path::EMPTY };
            let mut e = Entry::new(StepId::Weather);
            assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Next);
            assert_eq!(c.pos.g.weather, want, "{rolls:?}");
            assert_eq!(c.dice.main_calls(), 2);
        }
    }
}
