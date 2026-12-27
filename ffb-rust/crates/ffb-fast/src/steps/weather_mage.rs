//! `StepWeatherMage`: `ffb-engine/src/step/mixed/inducements/step_weather_mage.rs`, with
//! WEATHER_MAGE_STAYS on (the weather is set directly, nothing remembered).
//!
//! Ported (12-25 inducement round): the use of the playing team's Weather Mage (CHANGE_WEATHER
//! with a use left: the use is spent, `ind::WEATHER` cleared; the bridge refuses a mage with more
//! than one use left), the 2D6 weather roll and its options (the weather of the sum, then of the
//! sum +1, -1, +2, -2, each clamped to 2..12, the first of each weather kept): more than one
//! option waits for the weather choice; one option sets that weather (when it differs) and waits
//! for the acknowledgement. The weather choice sets the weather it names, the acknowledgement
//! goes on; any other command keeps the step waiting.
//!
//! Not carried: the roll and result reports, the dialogs.
//!
//! Payload: [`SUM`], the rolled sum (2..12), for the legal list only (the dialog offers the
//! weathers of the sum and its ±2 neighbours). The engine step has no fields: a stack converted
//! from the engine holds 0 there (sum unknown), and the differential's comparison masks the word.

use crate::dice::{Dice, RollKind};
use crate::enums::Weather;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::rules::{act, Action, Ctx};
use crate::stack::Entry;
use crate::state::{ind, Position};
use crate::steps::Field;
use crate::enums::StepId;

pub const FIELDS: &[Field] = &[];

/// The rolled sum (2..12); 0 = not known (a stack converted from the engine).
pub const SUM: usize = 0;

/// The weathers the dialog offers for the sum in `e` (bit per `Weather`), and their count;
/// `None` when the sum is not known.
pub fn offered(e: &Entry) -> Option<(u8, usize)> {
    let sum = e.p[SUM] as i32;
    if !(2..=12).contains(&sum) {
        return None;
    }
    let mut seen = 0u8;
    let mut n = 0;
    for modifier in [0, 1, -1, 2, -2] {
        let w = for_roll((sum + modifier).clamp(2, 12));
        if seen & 1 << w as u8 == 0 {
            seen |= 1 << w as u8;
            n += 1;
        }
    }
    Some((seen, n))
}
pub const UNSET: &[&str] = &[];

/// `getStepStack().push(new StepWeatherMage(gameState))` of `StepInitInducement`.
pub fn weather_mage(fx: &mut Fx) {
    fx.push(&[Entry::new(StepId::WeatherMage)]);
}

/// `Weather::for_roll`.
pub const fn for_roll(total: i32) -> Weather {
    match total {
        2 => Weather::SwelteringHeat,
        3 => Weather::VerySunny,
        11 => Weather::PouringRain,
        12 => Weather::Blizzard,
        _ => Weather::Nice,
    }
}

/// `use_mage`: the playing team's CHANGE_WEATHER inducement with a use left spends one.
fn use_mage(pos: &mut Position) {
    let t = &mut pos.turn[!pos.g.home_playing as usize];
    t.inducements &= !ind::WEATHER;
}

/// The number of distinct weathers among the options of a sum (`add_weather_option` five times),
/// and the first.
pub fn options(sum: i32) -> (usize, Weather) {
    let mut seen = 0u8;
    let mut n = 0;
    let first = for_roll(sum);
    for modifier in [0, 1, -1, 2, -2] {
        let w = for_roll((sum + modifier).clamp(2, 12));
        if seen & 1 << w as u8 == 0 {
            seen |= 1 << w as u8;
            n += 1;
        }
    }
    (n, first)
}

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, _fx: &mut Fx) -> Flow {
    use_mage(&mut ctx.pos);
    let sum = ctx.dice.d6(RollKind::Weather) + ctx.dice.d6(RollKind::Weather);
    e.p[SUM] = sum as i16;
    let (n, first) = options(sum);
    if n == 1 {
        // `replace_weather_with_report` when it differs (WEATHER_MAGE_STAYS: set directly).
        ctx.pos.g.weather = first;
    }
    // The weather dialog, or the information dialog.
    Flow::Continue
}

/// `handle_command`: SELECT_WEATHER sets its weather; the acknowledgement goes on; any other
/// command keeps the step waiting.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, _e: &mut Entry, a: &Action, _fx: &mut Fx) -> Flow {
    match a.kind {
        act::SELECT_WEATHER => {
            if a.a < 0 || a.a as usize >= Weather::COUNT {
                return Flow::Unported;
            }
            ctx.pos.g.weather = Weather::ALL[a.a as usize];
            Flow::Next
        }
        act::ACKNOWLEDGE => Flow::Next,
        _ => Flow::Continue,
    }
}

/// `set_parameter` is `false`.
pub fn set_param(_e: &mut Entry, _p: &Param) -> Recv {
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::geom::Path;

    fn game(seed: u64) -> Ctx<SeededDice> {
        let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(seed), path: Path::EMPTY };
        c.pos.g.home_playing = true;
        c.pos.g.weather = Weather::Blizzard;
        c.pos.turn[0].inducements = ind::WEATHER;
        c
    }

    /// `add_weather_option_deduplicates`, `single_option_roll_shows_info_dialog`,
    /// `add_weather_option_clamps_to_minimum`, and the three-option sum of
    /// `start_with_multiple_options_emits_select_weather_prompt`.
    #[test]
    fn the_options_are_the_distinct_weathers_around_the_sum() {
        assert_eq!(options(7), (1, Weather::Nice));
        assert_eq!(options(2), (3, Weather::SwelteringHeat));
        assert_eq!(options(12), (3, Weather::Blizzard));
        assert_eq!(options(10), (3, Weather::Nice));
        assert_eq!(options(6), (1, Weather::Nice));
        assert_eq!(options(5), (2, Weather::Nice));
    }

    /// `start_with_multiple_options_emits_select_weather_prompt`,
    /// `execute_step_adds_weather_mage_result_report_on_single_option`,
    /// `use_mage_increments_uses_on_active_team_inducement`: the mage is spent, two dice are
    /// rolled, one option sets the weather, the step waits either way.
    #[test]
    fn the_mage_rolls_and_waits() {
        let mut seen = [false; 2];
        for seed in 0..60 {
            let mut c = game(seed);
            let mut d = SeededDice::new(seed);
            let sum = d.d6(RollKind::Weather) + d.d6(RollKind::Weather);
            let mut e = Entry::new(StepId::WeatherMage);
            assert_eq!(offered(&e), None);
            assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
            assert_eq!((c.dice.calls, c.pos.turn[0].inducements & ind::WEATHER), (2, 0));
            // The sum is kept for the list: the dialog's weathers, as many as the options.
            let (set, n) = offered(&e).unwrap();
            assert_eq!((e.p[SUM] as i32, n, set.count_ones() as usize), (sum, options(sum).0, options(sum).0));
            assert_ne!(set & 1 << options(sum).1 as u8, 0);
            let single = options(sum).0 == 1;
            assert_eq!(c.pos.g.weather, if single { Weather::Nice } else { Weather::Blizzard }, "{seed}");
            seen[single as usize] = true;
        }
        assert_eq!(seen, [true, true]);
    }

    /// `handle_select_weather_sets_field_model_weather`, `handle_acknowledge_returns_next`,
    /// `another_command_keeps_the_step_waiting`, `a_bb2025_mage_remembers_no_weather_from_the_switch_on`.
    #[test]
    fn the_answers() {
        let mut c = game(1);
        let mut e = Entry::new(StepId::WeatherMage);
        let a = Action::new(act::SELECT_WEATHER, Weather::PouringRain as i16, 0);
        assert_eq!(command(&mut c, &mut e, &a, &mut Fx::new()), Flow::Next);
        assert_eq!(c.pos.g.weather, Weather::PouringRain);
        assert_eq!(command(&mut c, &mut e, &Action::new(act::ACKNOWLEDGE, 0, 0), &mut Fx::new()), Flow::Next);
        assert_eq!(command(&mut c, &mut e, &Action::new(act::END_TURN, 0, 0), &mut Fx::new()), Flow::Continue);
        assert_eq!(c.pos.g.weather, Weather::PouringRain);
    }
}
