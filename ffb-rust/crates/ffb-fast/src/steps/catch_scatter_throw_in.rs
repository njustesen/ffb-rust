//! `StepCatchScatterThrowIn`:
//! `ffb-engine/src/step/bb2025/shared/step_catch_scatter_throw_in.rs`.
//!
//! Ported (the flow of the newest revision: `ask_for_diving_catch`, `handle_regular_catch`,
//! `catch_ball_1121`, `handle_failed_catch`):
//! - no mode: the next step, nothing changes;
//! - the catches CATCH_ACCURATE_PASS, CATCH_HAND_OFF, CATCH_KICKOFF, CATCH_SCATTER,
//!   CATCH_PUNT, CATCH_MISSED_PASS and CATCH_ACCURATE_PASS_EMPTY_SQUARE: nobody to catch, the
//!   ball bounces;
//!   a catcher under a ball that is not in play or not moving, the ball bounces; a catcher
//!   without tackle zones, FAILED_CATCH; else the catch roll (one D6 against the agility plus
//!   the modifiers of [`catch_modifiers`]). A catch: the ball rests on the catcher, and END_TURN
//!   for a hand-off, an accurate pass or a punt caught by the other team. A failed roll: the team
//!   re-roll offer for the catcher (`reroll::team_offer_any`); the step waits with the action
//!   "Catch" and awaiting set, and the answer re-rolls (the team re-roll with its Loner roll)
//!   or fails; a failure leaves the ball moving on the catcher's square in FAILED_CATCH;
//! - CATCH_THROW_IN: CATCH_SCATTER with a player under the ball, else the bounce;
//! - FAILED_CATCH, FAILED_PICK_UP: the bounce; with the spiked ball (the option) and a player
//!   under a ball in play, the stab of the ball on him (`injury::handle_spiked_ball`, mode
//!   CATCHER), his drop (`drop_player_rng`, mode CATCHER) when his armour broke, INJURY_RESULT,
//!   and the step ends pushing itself again in SCATTER_BALL with the apothecary (mode CATCHER)
//!   above it (`seqs::spiked_ball`);
//! - SCATTER_BALL: the bounce (one D8), or nothing when the ball is not in play;
//! - THREE_SQUARE_SCATTER: up to three D8 (the roll that leaves the bounds is drawn and ends
//!   the scatter), or nothing when the ball is not in play;
//! - the end of the step once the mode is gone: CATCHER_ID, and TOUCHBACK on a kick-off whose
//!   ball is outside the receiving half.
//!
//! - THROW_IN with a coordinate on the edge of the pitch (`throw_in_ball`): the direction die
//!   (a D3 in a corner, else a D6), two D6 of distance, the ball `distance - 1` squares along
//!   the direction; inside the pitch CATCH_THROW_IN, else THROW_IN again from the last square
//!   inside, the ball without a coordinate. Without a coordinate: SCATTER_BALL;
//!
//! - the bomb modes CATCH_BOMB, CATCH_MISSED_BOMB, CATCH_ACCURATE_BOMB and
//!   CATCH_ACCURATE_BOMB_EMPTY_SQUARE (`handle_bomb`): the player under the moving bomb with
//!   tackle zones catches it as a ball; otherwise, or when the catch fails, the bomb lies where
//!   it is, moving, and the step ends with the catcher of a bomb at rest (`bomb_mode`);
//!
//! - the catch choice (`ask_for_diving_catch`, DIVING_CATCH_CHOICE) in the bomb modes,
//!   CATCH_KICKOFF, CATCH_ACCURATE_PASS, CATCH_THROW_IN, CATCH_ACCURATE_PASS_EMPTY_SQUARE and
//!   CATCH_MISSED_PASS: once per step the players next to the catch square (inside the scatter
//!   bounds) with `canAttemptCatchInAdjacentSquares`, standing and not distracted, are the
//!   divers. None: the player under the ball (bomb) is the catcher. Else the acting team
//!   (ASK_ACTIVE), then the other team (ASK_PASSIVE), is asked to name one catcher among its
//!   divers and the player under the ball when he is theirs; a team with no candidate is
//!   skipped, and PROCESS follows. The step waits for the answer (`SelectPlayer`, the empty id
//!   for nobody); a named player becomes the catcher and the ball (bomb) moves to his square;
//!   then the catch as above. JD-013: in CATCH_THROW_IN (always a re-run after
//!   `pushCurrentStepOnStack()`) a choice to ask ends the step instead, nothing caught, the
//!   ball still moving where it landed. In PROCESS a failed catch leaves the ball as it is;
//! - a re-roll accept that names the Drive Bonus source or Pro (`steps::command`); a catcher
//!   without Catch is offered the team re-roll, the mascot or Pro (`re_roll_offer`, then
//!   `pro_offer`; `reroll::pro_available`).
//!
//! Unported: the deflection modes (m37 r5, class a: no bb2025 step makes them; a debug
//! assertion), a throw-in from a square that is not
//! on the edge (the engine step rolls and waits without a question); a ball in play
//! without a coordinate; a diving catcher named who is not on the pitch. (m37 r9: a held catcher
//! who is not under the ball catches as anyone does; in play the choice moves the ball to him.)
//! a failed catch roll of a catcher with Consummate Professional (the modifier options; the
//! bb2025 Monstrous Mouth is no catch re-roll source and catches as anyone), and, on the first attempt, of a catcher with
//! Catch and Pro, of one with two unused single-die re-roll skills, of one whose Pro re-roll
//! `reroll::pro_available` does not decide, or in a turn mode `crate::reroll` does not
//! decide; a re-roll command other than the bare accept and the decline; the spiked ball's
//! stab on a player who is not plain but for a chainsaw (`injury::handle_spiked_ball`).
//!
//! The Catch skill (`CatchBehaviour`'s hook on the first failed attempt: the action CATCH, the
//! source Catch): on a bomb no re-roll unless `catchWorksForBombs` (`opt::CATCH_WORKS_FOR_BOMBS`);
//! where `may_use_skill_re_roll_automatically` holds (not a
//! loose ball or a missed pass, no stalling roll at the end of the turn) the catch is rolled
//! again with the skill at once; otherwise the step waits on the dialog with Catch as its skill
//! (Catch is usable every turn, so it lists no team re-roll; a catcher with Pro is not decided)
//! and the bare accept uses the skill, the decline fails.
//!
//! At the end of the step: a player under the ball with an opposing player next to it who has
//! tackle zones and an unused Quick Bite (`canAttackOpponentForBallAfterCatch`) publishes
//! CATCHER_ID and pushes the Quick Bite sequence (`seqs::quick_bite`), without the touchback.
//!
//! State the engine step writes that `Position` does not hold: `passState.usingBlastIt = false`
//! on a bounce or failed catch (a position with it set is not converted), and
//! `deactivate_cards` (cards held "while holding the ball") at the end.
//!
//! Payload (a fresh entry is all zeros, which is the engine step's `new()`): the mode
//! (discriminant + 1, 0 = none), the kept catch roll, the diving-catch phase,
//! `usingModifyingSkill` (1 = true; "false" cannot be told from "not given" in one zero-default
//! word, so the value false is `Recv::Unknown`; it shares the phase word), the throw-in
//! coordinate (a square on the pitch, packed + 1), the re-roll state (re-roll used, awaiting
//! rescue, the re-rolled action and its source) and the catcher (slot + 1). Not held: the
//! scatter bounds, which the engine sets anew on every execution with a
//! mode. The diving catchers (`playerIds`, the engine's list, computed once per step and kept):
//! their number in bits 5 to 8 of the phase word ([`DIVERS_SHIFT`]); who they are is read from
//! the board again while the step asks (nothing has moved since the list was made; a number
//! that no longer matches hands the step back), and once the choice is made only "there were
//! some" is read. `Entry::phase`: [`PH_RUN`] the step has run with a mode (the engine then
//! writes `scatterBounds`), [`PH_IDS`] `playerIds` is written; the list has been computed when
//! both are set (an engine step that has not run writes an empty `playerIds` too).

use crate::board::{is_home_slot, Slot, NO_SLOT};
use crate::dice::{Dice, RollKind};
use crate::enums::{ApothecaryMode, ParamKey, SkillId, TurnMode, Weather};
use crate::geom::{Coord, Dir, FIELD_HEIGHT, FIELD_WIDTH};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::moves::find_tacklezones;
use crate::passing::disturbing_presences;
use crate::props::prop;
use crate::reroll::{self, action, skill_roll_successful, Offer};
use crate::rules::{act, Action, Ctx};
use crate::stack::Entry;
use crate::state::{opt, stat, Position};
use crate::steps::{Field, FieldKind, NO_PLAYER};

/// `CatchScatterThrowInMode as i16 + 1` ([`mode`]); 0 = none.
pub const MODE: usize = 0;
pub const ROLL: usize = 1;
/// Bits 0 to 2: the index into [`PHASE_NAMES`]. Bit 3 ([`UMS`]): `usingModifyingSkill` is
/// `Some(true)` (0 = `None`).
pub const PHASE: usize = 2;
pub const USING_MODIFYING_SKILL: usize = PHASE;
const PHASE_MASK: i16 = 7;
pub const UMS: i16 = 1 << 3;
/// Bit 4 of the phase word: `bomb_mode`.
pub const BOMB_MODE: i16 = 1 << 4;
/// `throw_in_coordinate`: `Coord::pack` + 1 of a square on the pitch; 0 = none.
pub const THROW_IN: usize = 3;
/// Bit 0 re-roll used, bit 1 awaiting rescue, the re-roll state from [`RR_SHIFT`].
pub const STATE: usize = 4;
/// `catcher_id`: slot + 1, 0 = none.
pub const CATCHER: usize = 5;

const USED: i16 = 1 << 0;
const AWAITING: i16 = 1 << 1;
pub const RR_SHIFT: u8 = 2;

/// Bits 5 to 8 of the phase word: the number of diving catchers (`playerIds`).
pub const DIVERS_SHIFT: u8 = 5;
const DIVERS_MASK: i16 = 15 << DIVERS_SHIFT;

/// The `stepPhase` values of the catch choice (indices into [`PHASE_NAMES`]).
pub mod phase {
    pub const ASK_HOME: i16 = 0;
    pub const PROCESS: i16 = 2;
    pub const ASK_ACTIVE: i16 = 3;
    pub const ASK_PASSIVE: i16 = 4;
}

/// `Entry::phase`: `playerIds` is written (the list of diving catchers, or an empty list).
pub const PH_IDS: u8 = 1 << 7;
/// `Entry::phase`: the step has run with a mode (`scatterBounds` is written).
pub const PH_RUN: u8 = 1 << 6;

/// The payload values of the modes this module names: the engine enum's discriminant + 1.
pub mod mode {
    pub const NONE: i16 = 0;
    pub const CATCH_ACCURATE_BOMB: i16 = 1;
    pub const CATCH_ACCURATE_BOMB_EMPTY_SQUARE: i16 = 2;
    pub const CATCH_ACCURATE_PASS: i16 = 3;
    pub const CATCH_ACCURATE_PASS_EMPTY_SQUARE: i16 = 4;
    pub const CATCH_HAND_OFF: i16 = 6;
    pub const CATCH_BOMB: i16 = 5;
    pub const CATCH_KICKOFF: i16 = 7;
    pub const CATCH_MISSED_BOMB: i16 = 8;
    pub const CATCH_MISSED_PASS: i16 = 9;
    pub const CATCH_PUNT: i16 = 10;
    pub const CATCH_SCATTER: i16 = 11;
    pub const CATCH_THROW_IN: i16 = 12;
    pub const FAILED_CATCH: i16 = 15;
    pub const FAILED_PICK_UP: i16 = 16;
    pub const SCATTER_BALL: i16 = 18;
    pub const THREE_SQUARE_SCATTER: i16 = 19;
    pub const THROW_IN: i16 = 20;
}

/// `CatchScatterThrowInMode::get_name` by discriminant + 1; the first entry stands for "none".
pub const MODE_NAMES: &[&str] = &[
    "",
    "catchAccurateBomb",
    "catchAccurateBombEmptySquare",
    "catchAccuratePass",
    "catchAccuratePassEmptySquare",
    "catchBomb",
    "catchHandOff",
    "catchKickoff",
    "catchMissedBomb",
    "catchMissedPass",
    "catchPunt",
    "catchScatter",
    "catchThrowIn",
    "deflected",
    "deflectedBomb",
    "failedCatch",
    "failedPickUp",
    "failedDeflectionConversion",
    "scatterBall",
    "threeSquareScatter",
    "throwIn",
];

/// `DivingCatchPhase`.
pub const PHASE_NAMES: &[&str] = &["ASK_HOME", "ASK_AWAY", "PROCESS", "ASK_ACTIVE", "ASK_PASSIVE"];

/// `reportList` and `scatterBounds` are known keys whose value no payload word takes: they are
/// listed first on the word the mode then overwrites (`FieldKind::NonEmpty` loads 0 or 1 for
/// them).
pub const FIELDS: &[Field] = &[
    Field::new("reportList", MODE, FieldKind::NonEmpty, 0),
    Field::new("scatterBounds", MODE, FieldKind::NonEmpty, 0).written(PH_RUN),
    Field::new("catchScatterThrowInMode", MODE, FieldKind::Names(MODE_NAMES), 0),
    Field::new("roll", ROLL, FieldKind::Int, 0),
    Field::new("stepPhase", PHASE, FieldKind::Names(PHASE_NAMES), 0).packed(0, 3),
    Field::bit("usingModifyingSkill", USING_MODIFYING_SKILL, 3),
    Field::bit("bombMode", PHASE, 4),
    Field::new("playerIds", PHASE, FieldKind::Count, 0).packed(DIVERS_SHIFT, 4).written(PH_IDS),
    Field::new("throwInCoordinate", THROW_IN, FieldKind::Coord, 0).plus_one(),
    Field::bit("reRollUsed", STATE, 0),
    Field::bit("awaitingRescue", STATE, 1),
    reroll::action_field(STATE, RR_SHIFT),
    reroll::source_field_named(STATE, RR_SHIFT, SOURCE_NAMES),
    Field::new("catcherId", CATCHER, FieldKind::Player, 0).plus_one(),
];

/// The re-roll sources of this step, by index + 1 ([`src`]).
pub const SOURCE_NAMES: &[&str] = &["Team ReRoll", "Catch"];

/// `reRollSource` values of this step.
pub mod src {
    pub const NONE: i16 = 0;
    /// The engine's "TRR"; the same value as `reroll::source::TEAM`.
    pub const TEAM: i16 = crate::reroll::source::TEAM;
    /// The Catch skill (`CatchBehaviour`'s hook, or the offered skill).
    pub const CATCH: i16 = 2;
}
/// The single-use re-roll key, the 3.2.0 diving-catch team and the 1121 modifier choice.
pub const UNSET: &[&str] = &["playerIdSingleUseReRoll", "teamId", "selectedAgilityModifierSkills", "evaluate"];

/// `Direction::for_roll`: 1..=8, north then clockwise.
pub(crate) const DIRECTIONS: [Dir; 8] = [
    Dir::North,
    Dir::Northeast,
    Dir::East,
    Dir::Southeast,
    Dir::South,
    Dir::Southwest,
    Dir::West,
    Dir::Northwest,
];

/// The scatter bounds as a column range (every bound spans all rows): on a kick-off the
/// receiving half (`HALF_AWAY` while home plays, else `HALF_HOME`), otherwise `FIELD`.
fn scatter_columns(pos: &Position) -> (i8, i8) {
    if pos.g.turn_mode == TurnMode::Kickoff {
        if pos.g.home_playing {
            (13, FIELD_WIDTH - 1)
        } else {
            (0, 12)
        }
    } else {
        (0, FIELD_WIDTH - 1)
    }
}

/// `FieldCoordinateBounds::is_in_bounds`.
fn in_bounds(columns: (i8, i8), c: Coord) -> bool {
    c.x >= columns.0 && c.x <= columns.1 && c.y >= 0 && c.y < FIELD_HEIGHT
}

/// The mode for a ball that came down on `c`, a square in bounds: a player with tackle zones
/// tries to catch it, one without fails, an empty square gives `empty`.
fn landing_mode(pos: &Position, e: &mut Entry, c: Coord, empty: i16) -> i16 {
    let under = pos.board.player_at(c);
    if under == NO_SLOT {
        empty
    } else if pos.board.state(under).is_some_and(|s| s.has_tacklezones()) {
        e.p[CATCHER] = under as i16 + 1;
        mode::CATCH_SCATTER
    } else {
        mode::FAILED_CATCH
    }
}

/// `re_roll_state = ReRollState::new()`, `catcher_id = None` and `reset_catch_attempt`.
fn reset_catch(e: &mut Entry) {
    e.p[ROLL] = 0;
    e.p[STATE] = 0;
    e.p[CATCHER] = 0;
}

/// `bounce_ball`: the new mode.
fn bounce_ball<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx, columns: (i8, i8)) -> i16 {
    reset_catch(e);
    let roll = ctx.dice.scatter_direction();
    if D::RECORDS {
        ctx.dice.report(crate::report::Rep::ScatterBall { rolls: [roll as i8, 0, 0], n: 1, gust: false, carried: false });
    }
    let pos = &mut ctx.pos;
    let start = pos.g.ball;
    let end = start.step(DIRECTIONS[(roll - 1) as usize], 1);
    pos.g.ball = end;
    pos.g.ball_moving = true;
    // A bounce ends the Blast It! catch bonus (`PassState.setUsingBlastIt(false)`).
    pos.g.using_blast_it = false;
    if in_bounds(columns, end) {
        landing_mode(pos, e, end, mode::NONE)
    } else {
        pos.g.out_of_bounds = true;
        if columns == (0, FIELD_WIDTH - 1) {
            // The ball is thrown in from the last square inside.
            e.p[THROW_IN] = start.pack() + 1;
            fx.publish(ParamKey::BallOutOfBounds, 1);
            mode::THROW_IN
        } else {
            fx.publish(ParamKey::Touchback, 1);
            mode::NONE
        }
    }
}

/// `scatter_ball`: the new mode.
fn scatter_ball<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, columns: (i8, i8)) -> i16 {
    reset_catch(e);
    let mut last_valid = ctx.pos.g.ball;
    let mut rolls = 0;
    let mut inside = true;
    // The rolls kept in bounds (the report's).
    let mut kept = [0i8; 3];
    while inside && rolls < 3 {
        let roll = ctx.dice.scatter_direction();
        let next = last_valid.step(DIRECTIONS[(roll - 1) as usize], 1);
        if in_bounds(columns, next) {
            last_valid = next;
            kept[rolls] = roll as i8;
            rolls += 1;
        } else {
            inside = false;
        }
    }
    if D::RECORDS {
        ctx.dice.report(crate::report::Rep::ScatterBall { rolls: kept, n: rolls as u8, gust: false, carried: false });
    }
    let pos = &mut ctx.pos;
    pos.g.ball = last_valid;
    pos.g.ball_moving = true;
    if inside {
        landing_mode(pos, e, last_valid, mode::SCATTER_BALL)
    } else {
        e.p[THROW_IN] = last_valid.pack() + 1;
        mode::THROW_IN
    }
}

/// `is_throw_in_edge`: a square on the outermost ring of the pitch.
const fn is_edge(c: Coord) -> bool {
    c.x < 1 || c.x > FIELD_WIDTH - 2 || c.y < 1 || c.y > FIELD_HEIGHT - 2
}

/// `ThrowInMechanic::interpret_throw_in_direction_roll` (bb2025) for a square of the edge: a
/// corner throws along one of its three inward directions (the D3), a side along the inward
/// direction or one of its two diagonals (the D6 in pairs).
fn throw_in_direction(start: Coord, roll: i32) -> Dir {
    let (west, east) = (start.x < 1, start.x > FIELD_WIDTH - 2);
    let (north, south) = (start.y < 1, start.y > FIELD_HEIGHT - 2);
    let third = ((roll - 1) / 2) as usize;
    let corner = ((roll - 1) as usize).min(2);
    if west && north {
        [Dir::East, Dir::Southeast, Dir::South][corner]
    } else if east && north {
        [Dir::South, Dir::Southwest, Dir::West][corner]
    } else if west && south {
        [Dir::North, Dir::Northeast, Dir::East][corner]
    } else if east && south {
        [Dir::West, Dir::Northwest, Dir::North][corner]
    } else if west {
        [Dir::Northeast, Dir::East, Dir::Southeast][third]
    } else if east {
        [Dir::Southwest, Dir::West, Dir::Northwest][third]
    } else if south {
        [Dir::Northwest, Dir::North, Dir::Northeast][third]
    } else {
        [Dir::Southeast, Dir::South, Dir::Southwest][third]
    }
}

/// `throw_in_ball` from the edge square `start`: the direction (**D3** in a corner, else
/// **D6**) and the distance (**D6, D6**); the ball flies `distance - 1` squares. Inside the
/// pitch it comes down (CATCH_THROW_IN); else it is thrown in again from the last square
/// inside.
fn throw_in_ball<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, start: Coord) -> i16 {
    e.p[CATCHER] = 0;
    let corner = (start.x < 1 || start.x > FIELD_WIDTH - 2) && (start.y < 1 || start.y > FIELD_HEIGHT - 2);
    let direction_roll = if corner { ctx.dice.d3(RollKind::ThrowIn) } else { ctx.dice.d6(RollKind::ThrowIn) };
    let direction = throw_in_direction(start, direction_roll);
    let (d1, d2) = (ctx.dice.d6(RollKind::ThrowIn), ctx.dice.d6(RollKind::ThrowIn));
    let distance = d1 + d2;
    // `ReportThrowIn`: the direction (its scatter number), its roll, the distance dice.
    if D::RECORDS {
        let mut number = 0;
        while number < 8 && DIRECTIONS[number] != direction {
            number += 1;
        }
        ctx.dice.report(crate::report::Rep::ThrowIn { direction: number as i8 + 1, roll: direction_roll as i8, d1: d1 as i8, d2: d2 as i8 });
    }
    let mut end = start;
    let mut last_valid = start;
    let mut i = 0;
    while i < distance {
        end = start.step(direction, i as i8);
        if end.is_on_pitch() {
            last_valid = end;
        }
        i += 1;
    }
    let pos = &mut ctx.pos;
    pos.g.ball_moving = true;
    if end == last_valid {
        pos.g.out_of_bounds = false;
        pos.g.ball = last_valid;
        e.p[THROW_IN] = 0;
        mode::CATCH_THROW_IN
    } else {
        pos.g.ball = Coord::NONE;
        e.p[THROW_IN] = last_valid.pack() + 1;
        mode::THROW_IN
    }
}

/// The sum of the catch modifiers (`catch_modifier_selection_service::find_modifiers`, no skill
/// selected): pouring rain +1, "Inaccurate Pass or Scatter" +1 in CATCH_SCATTER, "Blast It!" -1,
/// one per opposing tackle zone (unless the catcher ignores them when catching), the opposing
/// Disturbing Presences, Extra Arms -1, Diving Catch -1 on an accurate pass.
pub fn catch_modifiers(pos: &Position, catcher: Slot, m: i16) -> i32 {
    let p = &pos.players[catcher as usize];
    let mut sum = 0;
    if pos.g.weather == Weather::PouringRain {
        sum += 1;
    }
    if m == mode::CATCH_SCATTER || m == mode::CATCH_BOMB {
        sum += 1;
    }
    // "Blast It!" -1: the pass state holds Blast It, a catcher of the active team.
    if pos.g.using_blast_it && is_home_slot(catcher) == pos.g.home_playing && (m == mode::CATCH_SCATTER || m == mode::CATCH_MISSED_PASS) {
        sum -= 1;
    }
    if !p.has_prop(prop::IGNORE_TACKLEZONES_WHEN_CATCHING) {
        sum += find_tacklezones(pos, catcher) as i32;
    }
    sum += disturbing_presences(pos, catcher);
    if p.has_skill(SkillId::ExtraArms) {
        sum -= 1;
    }
    if p.has_skill(SkillId::DivingCatch) && (m == mode::CATCH_ACCURATE_PASS || m == mode::CATCH_ACCURATE_BOMB) {
        sum -= 1;
    }
    sum
}

/// The modifiers of [`catch_modifiers`] as the bits of a catch report (`report::catch_mod`): the
/// names the engine's `CatchModifierFactory` lists, with the Nerves of Steel marker (a 0 the sum
/// leaves out).
pub fn catch_modifier_bits(pos: &Position, catcher: Slot, m: i16) -> u64 {
    use crate::report::catch_mod as c;
    let p = &pos.players[catcher as usize];
    let mut bits = 0;
    if pos.g.weather == Weather::PouringRain {
        bits |= c::RAIN;
    }
    if m == mode::CATCH_SCATTER || m == mode::CATCH_BOMB {
        bits |= c::INACCURATE;
    }
    if pos.g.using_blast_it && is_home_slot(catcher) == pos.g.home_playing && (m == mode::CATCH_SCATTER || m == mode::CATCH_MISSED_PASS) {
        bits |= c::BLAST_IT;
    }
    if !p.has_prop(prop::IGNORE_TACKLEZONES_WHEN_CATCHING) {
        let n = find_tacklezones(pos, catcher) as u64;
        if n <= 8 {
            bits |= n << c::TZ_SHIFT;
        }
    }
    bits |= (disturbing_presences(pos, catcher) as u64) << c::DP_SHIFT;
    if p.has_skill(SkillId::ExtraArms) {
        bits |= c::EXTRA_ARMS;
    }
    if p.has_skill(SkillId::DivingCatch) && (m == mode::CATCH_ACCURATE_PASS || m == mode::CATCH_ACCURATE_BOMB) {
        bits |= c::DIVING_CATCH;
    }
    if p.has_skill(SkillId::NervesOfSteel) {
        bits |= c::NERVES_OF_STEEL;
    }
    if is_bomb_mode(m) {
        bits |= c::BOMB;
    }
    bits
}

/// `CatchScatterThrowInMode::is_bomb` for the bomb modes this module plays (DEFLECTED_BOMB is
/// not ported).
const fn is_bomb_mode(m: i16) -> bool {
    matches!(m, mode::CATCH_BOMB | mode::CATCH_MISSED_BOMB | mode::CATCH_ACCURATE_BOMB_EMPTY_SQUARE | mode::CATCH_ACCURATE_BOMB)
}

/// What a catch attempt leaves the step with.
enum Caught {
    /// The step goes on in this mode.
    Mode(i16),
    /// The step waits for the answer to the re-roll offer.
    Wait,
    Unported,
}

/// `catch_ball_1121` for a catcher who stands under the ball.
fn catch_ball<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx, catcher: Slot) -> Caught {
    let m = e.p[MODE];
    if ctx.pos.players[catcher as usize].has_prop(prop::PREVENT_CATCH) {
        return Caught::Mode(mode::SCATTER_BALL);
    }
    let rerolled = reroll::action_of(e.p[STATE], RR_SHIFT) == action::CATCH;
    let mut do_roll = true;
    if rerolled {
        let used = e.p[STATE] & USED == 0
            && match reroll::source_of(e.p[STATE], RR_SHIFT) {
                src::NONE => false,
                // (m37 r11, class a) `use_team` and `use_skill` are total since m37.
                src::TEAM => reroll::use_team_held(&mut ctx.pos, &mut ctx.dice, catcher),
                src::CATCH => {
                    let used = reroll::use_skill(&mut ctx.pos, &mut ctx.dice, catcher, SkillId::Catch);
                    debug_assert!(used.is_some(), "reroll::use_skill is total since m37");
                    used == Some(true)
                }
                // (class a) The source field holds the two names of [`SOURCE_NAMES`] only.
                _ => {
                    debug_assert!(false, "Catch: a re-roll source outside the step's table");
                    return Caught::Unported;
                }
            };
        if used {
            e.p[STATE] |= USED;
        } else {
            do_roll = false;
        }
    }
    if do_roll {
        e.p[STATE] &= !AWAITING;
        let pos = &mut ctx.pos;
        let minimum = (pos.players[catcher as usize].stats[stat::AG] as i32 + catch_modifiers(pos, catcher, m)).max(2);
        let roll = ctx.dice.d6(RollKind::Catch);
        e.p[ROLL] = roll as i16;
        // `ReportCatchRoll` (`catch_ball_1121`: every die rolled; re-rolled once the re-roll is
        // used).
        if D::RECORDS {
            ctx.dice.report(crate::report::Rep::Roll {
                id: crate::report::RollId::Catch,
                slot: catcher,
                ok: skill_roll_successful(roll, minimum),
                roll: roll as i8,
                minimum: minimum as i8,
                re_rolled: e.p[STATE] & USED != 0,
                mods: catch_modifier_bits(pos, catcher, m),
            });
        }
        if skill_roll_successful(roll, minimum) {
            if is_bomb_mode(m) {
                pos.g.bomb = pos.board.coord(catcher);
                pos.g.bomb_moving = false;
            } else {
                pos.g.ball = pos.board.coord(catcher);
                pos.g.ball_moving = false;
            }
            reroll::set_action(&mut e.p[STATE], RR_SHIFT, action::NONE);
            if (m == mode::CATCH_HAND_OFF || m == mode::CATCH_ACCURATE_PASS || m == mode::CATCH_PUNT)
                && pos.g.turn_mode != TurnMode::DumpOff
                && is_home_slot(catcher) != pos.g.home_playing
            {
                fx.publish(ParamKey::EndTurn, 1);
            }
            return Caught::Mode(mode::NONE);
        }
        let p = &pos.players[catcher as usize];
        // The optional modifiers. (The bb2025 Monstrous Mouth registers no CATCH re-roll source,
        // `abstract_step_with_re_roll::skill_reroll_source` by edition: its catcher is any
        // catcher without Catch, 12-26.)
        if p.has_skill(SkillId::ConsummateProfessional) {
            debug_assert!(false, "Consummate Professional is refused at entry (entry::class_c)");
            return Caught::Unported;
        }
        if p.has_skill(SkillId::Catch) {
            // `CatchBehaviour`'s hook on the first attempt: the re-rolled action CATCH with the
            // source Catch; the re-roll is available unless it is a bomb and CATCH_WORKS_FOR_BOMBS
            // is off (the hook stops the processing: no other offer either).
            if rerolled {
                return final_failure(ctx, e, catcher, m);
            }
            reroll::set_action(&mut e.p[STATE], RR_SHIFT, action::CATCH);
            reroll::set_source(&mut e.p[STATE], RR_SHIFT, src::CATCH);
            if is_bomb_mode(m) && pos.g.options & opt::CATCH_WORKS_FOR_BOMBS == 0 {
                return final_failure(ctx, e, catcher, m);
            }
            match may_use_skill_re_roll_automatically(pos, m) {
                // (m37 r7, class a) `stalling_roll_at_end_of_turn` is total.
                None => {
                    debug_assert!(false, "Catch: stalling_roll_at_end_of_turn undecided");
                    return Caught::Unported;
                }
                // The step runs the catch again with the skill.
                Some(true) => return catch_ball(ctx, e, fx, catcher),
                Some(false) => {}
            }
            if e.p[STATE] & USED != 0 {
                return final_failure(ctx, e, catcher, m);
            }
            // The re-roll dialog with Catch as its skill (`ask_for_re_roll_modifier_choice_for`
            // with `catch_skill`, `re_roll_allowed`): a skill usable every turn leaves only Pro
            // of the re-roll properties. Without Pro the dialog offers the skill alone; with Pro
            // (a catcher who is the acting player, m37h_rerolls seed 937003) it offers the skill
            // and the team re-roll option, and [`command`] reads a bare accept as "TRR".
            e.p[STATE] |= AWAITING;
            if D::RECORDS {
                crate::report::show_modifier_choice_dialog(&mut ctx.dice, &ctx.pos, catcher);
            }
            return Caught::Wait;
        }
        if !rerolled && e.p[STATE] & USED == 0 {
            // The dialog's skill: his unused single-die skill (Halfling Luck, Thinking Man's
            // Troll); with it the dialog is raised whatever else it lists.
            let Ok(skill) = reroll::unused_single_die_skill(pos, catcher) else { return Caught::Unported };
            // `re_roll_offer`: the team re-roll and the mascot (a catcher of the other team has
            // neither, and no Pro either), then Pro alone (`pro_offer`).
            let asked = match reroll::team_offer_any(pos, catcher) {
                // (Not produced since m37.)
                Offer::Unknown => {
                    debug_assert!(false, "team_offer_any: Unknown");
                    false
                }
                Offer::Asked => true,
                // (`pro_available` is always `Some` since m37.)
                Offer::None => match reroll::pro_available(pos, catcher) {
                    None => false,
                    Some(pro) => pro,
                },
            };
            if asked || skill.is_some() {
                e.p[STATE] |= AWAITING;
                reroll::set_action(&mut e.p[STATE], RR_SHIFT, action::CATCH);
                if D::RECORDS {
                    crate::report::show_modifier_choice_dialog(&mut ctx.dice, &ctx.pos, catcher);
                }
                return Caught::Wait;
            }
        }
    }
    final_failure(ctx, e, catcher, m)
}

/// The final failure of `catch_ball_1121`.
fn final_failure<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, catcher: Slot, m: i16) -> Caught {
    e.p[STATE] &= !AWAITING;
    reroll::set_action(&mut e.p[STATE], RR_SHIFT, action::NONE);
    let pos = &mut ctx.pos;
    let at = pos.board.coord(catcher);
    // After the catch choice the ball (bomb) stays as it is.
    if at.is_some() && e.p[PHASE] & PHASE_MASK != phase::PROCESS {
        if is_bomb_mode(m) {
            pos.g.bomb = at;
            pos.g.bomb_moving = true;
        } else {
            pos.g.ball = at;
            pos.g.ball_moving = true;
            pos.g.using_blast_it = false;
        }
    }
    Caught::Mode(mode::FAILED_CATCH)
}

/// `may_use_skill_re_roll_automatically`: never on a loose ball, a bomb, a missed pass or a
/// missed bomb (the switches are on); otherwise when failing would not trigger a stalling roll
/// at the end of the turn (the acting player excluded). `None`: not decided here.
fn may_use_skill_re_roll_automatically(pos: &Position, m: i16) -> Option<bool> {
    if matches!(m, mode::CATCH_SCATTER | mode::CATCH_BOMB | mode::CATCH_MISSED_PASS | mode::CATCH_MISSED_BOMB) {
        return Some(false);
    }
    Some(!crate::steps::move_dodge::stalling_roll_at_end_of_turn(pos, pos.acting.slot)?)
}

/// Whether the re-roll dialog of a failed catch with Catch as its skill is decided here: Catch
/// is usable every turn (`ask_for_re_roll_modifier_choice_for` then keeps only Pro of the
/// re-roll properties), and Pro is not listed (`re_roll_properties`: `is_pro_re_roll_available`
/// for the catcher, `reroll::pro_available`: never for a catcher who is not the acting player).
/// The dialog then lists no re-roll property: a bare accept is the skill.
fn catch_offer_decided(pos: &Position, catcher: Slot) -> bool {
    let every_turn = crate::props::SKILLS_USABLE_EVERY_TURN[SkillId::Catch as usize >> 6] >> (SkillId::Catch as usize & 63) & 1 != 0;
    every_turn && reroll::pro_available(pos, catcher) == Some(false)
}

/// The diving catchers next to `center` (`divingCatchers`: the adjacent squares inside the
/// scatter bounds, a player with `canAttemptCatchInAdjacentSquares` who stands and is not
/// distracted), counted for the home team and for the away team.
fn divers(pos: &Position, center: Coord, columns: (i8, i8)) -> [i16; 2] {
    let mut n = [0; 2];
    if center.is_none() {
        return n;
    }
    for c in center.neighbours() {
        if !in_bounds(columns, c) {
            continue;
        }
        let o = pos.board.player_at(c);
        if o != NO_SLOT
            && pos.players[o as usize].has_prop(prop::CAN_ATTEMPT_CATCH_IN_ADJACENT_SQUARES)
            && pos.board.state(o).is_some_and(|s| s.is_standing() && !s.is_distracted())
        {
            n[!is_home_slot(o) as usize] += 1;
        }
    }
    n
}

/// The players the open catch choice offers (the engine's PlayerChoice of the diving catch):
/// `Some(set of slots)` while the step waits in ASK_ACTIVE / ASK_PASSIVE: the asked team's
/// divers next to the ball (bomb) and the player under it when he is theirs; `None` at its
/// other waits. Read by the legal list.
pub(crate) fn choice_candidates(pos: &Position, e: &Entry) -> Option<u64> {
    let step_phase = e.p[PHASE] & PHASE_MASK;
    if step_phase != phase::ASK_ACTIVE && step_phase != phase::ASK_PASSIVE {
        return None;
    }
    let home = if step_phase == phase::ASK_ACTIVE { pos.g.home_playing } else { !pos.g.home_playing };
    let ball = if is_bomb_mode(e.p[MODE]) { pos.g.bomb } else { pos.g.ball };
    let mut set = 0u64;
    if ball.is_none() {
        return Some(set);
    }
    let columns = scatter_columns(pos);
    for c in ball.neighbours() {
        if !in_bounds(columns, c) {
            continue;
        }
        let o = pos.board.player_at(c);
        if o != NO_SLOT
            && is_home_slot(o) == home
            && pos.players[o as usize].has_prop(prop::CAN_ATTEMPT_CATCH_IN_ADJACENT_SQUARES)
            && pos.board.state(o).is_some_and(|s| s.is_standing() && !s.is_distracted())
        {
            set |= 1 << o;
        }
    }
    let direct = pos.board.player_at(ball);
    if direct != NO_SLOT && is_home_slot(direct) == home {
        set |= 1 << direct;
    }
    Some(set)
}

/// What `ask_for_diving_catch` leaves the step with.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Ask {
    /// No dialog: the step goes on to the catch.
    No,
    /// The catch choice is open: the step waits.
    Wait,
    /// JD-013: the choice is shown on a re-run that keeps NEXT_STEP: the step ends.
    Drop,
    Unported,
}

/// `ask_for_diving_catch` for the modes that ask. The list of divers is made once per step
/// (its number kept in the phase word). Without divers the player under the ball (bomb) is the
/// catcher; with divers the acting team, then the other team, is asked while the step is in
/// ASK_ACTIVE / ASK_PASSIVE, each when it has a candidate (its divers, and the player under
/// the ball if he is theirs).
fn ask_for_diving_catch(pos: &Position, e: &mut Entry, columns: (i8, i8)) -> Ask {
    // `catch_coordinate`: the bomb's square in a bomb mode.
    let ball = if is_bomb_mode(e.p[MODE]) { pos.g.bomb } else { pos.g.ball };
    let known = e.phase & (PH_IDS | PH_RUN) == PH_IDS | PH_RUN;
    if !known {
        let n = divers(pos, ball, columns);
        e.p[PHASE] = e.p[PHASE] & !DIVERS_MASK | (n[0] + n[1]) << DIVERS_SHIFT;
        e.phase |= PH_IDS;
    }
    let direct = if ball.is_some() { pos.board.player_at(ball) } else { NO_SLOT };
    let count = (e.p[PHASE] & DIVERS_MASK) >> DIVERS_SHIFT;
    if count == 0 {
        if direct != NO_SLOT {
            e.p[CATCHER] = direct as i16 + 1;
        }
        return Ask::No;
    }
    let mut step_phase = e.p[PHASE] & PHASE_MASK;
    if step_phase == phase::ASK_HOME {
        step_phase = phase::ASK_ACTIVE;
    }
    if step_phase != phase::ASK_ACTIVE && step_phase != phase::ASK_PASSIVE {
        // PROCESS (the choice is made), or the 3.2.0 ASK_AWAY: no dialog.
        e.p[PHASE] = e.p[PHASE] & !PHASE_MASK | step_phase;
        return Ask::No;
    }
    // Who the divers are: the board has not changed since the list was made. (m37 r5, class a:
    // the list is made in this step's first run with the mode and the step waits on it between
    // the two questions; nothing moves a player meanwhile. Another number is a debug assertion,
    // refused.)
    let n = divers(pos, ball, columns);
    if n[0] + n[1] != count {
        #[cfg(not(test))]
        debug_assert!(false, "CatchScatterThrowIn: {count} divers listed, {} now", n[0] + n[1]);
        return Ask::Unported;
    }
    while step_phase != phase::PROCESS {
        let home = if step_phase == phase::ASK_ACTIVE { pos.g.home_playing } else { !pos.g.home_playing };
        let candidates = n[!home as usize] + (direct != NO_SLOT && is_home_slot(direct) == home) as i16;
        if candidates > 0 {
            e.p[PHASE] = e.p[PHASE] & !PHASE_MASK | step_phase;
            // CATCH_THROW_IN only follows the throw-in's `pushCurrentStepOnStack()`.
            return if e.p[MODE] == mode::CATCH_THROW_IN { Ask::Drop } else { Ask::Wait };
        }
        step_phase = if step_phase == phase::ASK_ACTIVE { phase::ASK_PASSIVE } else { phase::PROCESS };
    }
    e.p[PHASE] = e.p[PHASE] & !PHASE_MASK | step_phase;
    Ask::No
}

/// `handle_regular_catch` on the newest revision.
fn regular_catch<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Caught {
    let pos = &ctx.pos;
    let ball = pos.g.ball;
    let under = if ball.is_some() { pos.board.player_at(ball) } else { NO_SLOT };
    if e.p[CATCHER] == 0 && under != NO_SLOT {
        e.p[CATCHER] = under as i16 + 1;
    }
    if e.p[CATCHER] == 0 {
        return Caught::Mode(mode::SCATTER_BALL);
    }
    let catcher = (e.p[CATCHER] - 1) as Slot;
    if !(pos.g.ball_in_play && pos.g.ball_moving) {
        return Caught::Mode(mode::SCATTER_BALL);
    }
    if !pos.board.state(catcher).is_some_and(|s| s.has_tacklezones()) {
        return Caught::Mode(mode::FAILED_CATCH);
    }
    // (m37 r9) Whoever the held catcher is, he catches (`handle_regular_catch` calls `catch_ball`
    // for the catcher): the modifiers are his own, a caught ball goes to his square, and after
    // the choice (PROCESS) a failed catch leaves the ball where it is. (In play the catcher is
    // always under the ball: the catch choice moves the ball to the chosen diver first,
    // `player_choice`, as the engine's `handle_player_choice` does. The former refusal of a
    // catcher off the ball's square was never met.)
    catch_ball(ctx, e, fx, catcher)
}

/// `handle_bomb` (no deflected bomb on this edition) on the newest revision: the player under
/// the bomb catches it if he has tackle zones and the bomb moves; else, or when the catch
/// fails, the bomb lies where it is, moving, and the mode is gone.
fn handle_bomb<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Caught {
    let pos = &ctx.pos;
    let at = pos.g.bomb;
    let under = if at.is_some() { pos.board.player_at(at) } else { NO_SLOT };
    if e.p[CATCHER] == 0 && under != NO_SLOT {
        e.p[CATCHER] = under as i16 + 1;
    }
    let next = if e.p[CATCHER] != 0 {
        let catcher = (e.p[CATCHER] - 1) as Slot;
        if pos.board.state(catcher).is_some_and(|s| s.has_tacklezones()) && pos.g.bomb_moving {
            // (m37 r9) A diving catcher of the bomb catches it as anyone does (`handle_bomb`).
            match catch_ball(ctx, e, fx, catcher) {
                Caught::Mode(m) => m,
                other => return other,
            }
        } else {
            mode::SCATTER_BALL
        }
    } else {
        mode::SCATTER_BALL
    };
    if next == mode::FAILED_CATCH || next == mode::SCATTER_BALL {
        ctx.pos.g.bomb_moving = true;
        return Caught::Mode(mode::NONE);
    }
    Caught::Mode(next)
}

/// `handle_failed_catch` with the spiked ball and the step's `pending_spiked_ball` end: the stab
/// on the player `under` the ball (`InjuryTypeStab(true)`, no attacker, mode CATCHER), his drop
/// (`drop_player_rng`, not eligible for Safe Pair of Hands, mode CATCHER) when his armour broke,
/// INJURY_RESULT; the step ends pushing itself in SCATTER_BALL (a CATCH_SCATTER_THROW_IN_MODE the
/// drop publishes replaces it in the engine: the same mode, which the pushed step takes from the
/// published parameter here) with SpikedBallApo above it.
fn spiked_ball<D: Dice>(ctx: &mut Ctx<D>, fx: &mut Fx, under: Slot) -> Flow {
    let Some(injury) = crate::injury::handle_spiked_ball(ctx, under) else {
        debug_assert!(false, "Dwarfen Grit and the bb2016 properties are refused at entry (entry::class_c)");
        return Flow::Unported;
    };
    if injury.armor_broken {
        super::drop_held(ctx, fx, under, false, ApothecaryMode::Catcher);
    }
    fx.publish(ParamKey::InjuryResult, injury.pack());
    crate::seqs::spiked_ball(fx, mode::SCATTER_BALL as i32 - 1);
    Flow::Next
}

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    if D::RECORDS {
        crate::report::hide_dialog(&mut ctx.dice);
    }
    if e.p[MODE] == mode::NONE {
        return Flow::Next;
    }
    let columns = scatter_columns(&ctx.pos);
    // `scatter_bounds_set`: from the first run with a mode the engine's list of divers is its
    // own (an `playerIds` written before is the 3.2.0 field, empty).
    if e.phase & PH_RUN == 0 {
        e.phase = e.phase & !PH_IDS | PH_RUN;
    }
    let m = e.p[MODE];
    let bomb = is_bomb_mode(m);
    if bomb
        || matches!(
            m,
            mode::CATCH_KICKOFF
                | mode::CATCH_ACCURATE_PASS
                | mode::CATCH_THROW_IN
                | mode::CATCH_ACCURATE_PASS_EMPTY_SQUARE
                | mode::CATCH_MISSED_PASS
        )
    {
        match ask_for_diving_catch(&ctx.pos, e, columns) {
            Ask::No => {}
            Ask::Wait => {
                // `DialogPlayerChoiceParameter(team, CATCH, ..)`: the passive team's question
                // stops the timer.
                if D::RECORDS {
                    let stop = e.p[PHASE] & PHASE_MASK == phase::ASK_PASSIVE;
                    crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::PLAYER_CHOICE, stop);
                }
                return Flow::Continue;
            }
            Ask::Drop => {
                // JD-013: the engine shows the catch choice, then drops the step with it open
                // (the next step's `hideDialog` clears it).
                if D::RECORDS {
                    let stop = e.p[PHASE] & PHASE_MASK == phase::ASK_PASSIVE;
                    crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::PLAYER_CHOICE, stop);
                }
                return Flow::Next;
            }
            Ask::Unported => return Flow::Unported,
        }
    }
    // `bomb_mode`: set by the bomb modes, cleared by every other mode.
    e.p[PHASE] = e.p[PHASE] & !BOMB_MODE | if bomb { BOMB_MODE } else { 0 };
    let under = if ctx.pos.g.ball.is_some() { ctx.pos.board.player_at(ctx.pos.g.ball) } else { NO_SLOT };
    e.p[MODE] = match m {
        mode::CATCH_BOMB | mode::CATCH_MISSED_BOMB | mode::CATCH_ACCURATE_BOMB_EMPTY_SQUARE | mode::CATCH_ACCURATE_BOMB => {
            match handle_bomb(ctx, e, fx) {
                Caught::Mode(next) => next,
                Caught::Wait => return Flow::Continue,
                Caught::Unported => return Flow::Unported,
            }
        }
        mode::CATCH_ACCURATE_PASS
        | mode::CATCH_HAND_OFF
        | mode::CATCH_KICKOFF
        | mode::CATCH_SCATTER
        | mode::CATCH_PUNT
        | mode::CATCH_MISSED_PASS
        | mode::CATCH_ACCURATE_PASS_EMPTY_SQUARE => match regular_catch(ctx, e, fx) {
            Caught::Mode(next) => next,
            Caught::Wait => return Flow::Continue,
            Caught::Unported => return Flow::Unported,
        },
        mode::CATCH_THROW_IN => {
            if under != NO_SLOT {
                mode::CATCH_SCATTER
            } else {
                mode::SCATTER_BALL
            }
        }
        mode::FAILED_CATCH | mode::FAILED_PICK_UP => {
            if under != NO_SLOT && ctx.pos.g.ball_in_play && ctx.pos.g.options & opt::SPIKED_BALL != 0 {
                return spiked_ball(ctx, fx, under);
            }
            mode::SCATTER_BALL
        }
        mode::SCATTER_BALL | mode::THREE_SQUARE_SCATTER => {
            if !ctx.pos.g.ball_in_play {
                mode::NONE
            } else if ctx.pos.g.ball.is_none() {
                // The engine scatters from (0,0) then; nothing sets such a ball.
                return Flow::Unported;
            } else if m == mode::THREE_SQUARE_SCATTER {
                scatter_ball(ctx, e, columns)
            } else {
                bounce_ball(ctx, e, fx, columns)
            }
        }
        mode::THROW_IN => {
            if e.p[THROW_IN] == 0 {
                mode::SCATTER_BALL
            } else {
                let from = Coord::unpack(e.p[THROW_IN] - 1);
                if !is_edge(from) || !from.is_on_pitch() {
                    // A throw-in from inside the pitch has no direction: the engine step rolls
                    // the direction (a D6: no corner) and then throws ("Unable to determine
                    // throwInDirection", ThrowInMechanic.interpretThrowInDirectionRoll), so it
                    // waits without a question. (12-29, wide self-play: dark elf mirror seed
                    // 991685) A punt into the crowd reaches it: StepPuntDirection's TOUCHBACK
                    // throws in from the ball's square, the punter's, inside the pitch. Was
                    // refused after the die (classed a); now the engine's wait: the die, then
                    // the step waits with nothing to answer (every command refused, as
                    // `command` does with no offer open), as at the referee's JD-002.
                    // `from` is on the pitch here: THROW_IN_COORDINATE holds squares on it.
                    let _ = ctx.dice.d6(RollKind::ThrowIn);
                    return Flow::Continue;
                }
                throw_in_ball(ctx, e, from)
            }
        }
        // (m37 r5, class a) The deflection modes: no bb2025 step publishes DEFLECTED or
        // DEFLECTED_BOMB (bb2025 StepResolvePass opens its branch on the interception, and its
        // StepIntercept never sets the deflection), and FAILED_DEFLECTION_CONVERSION only follows
        // a DEFLECTED catch. A debug assertion; refused (no die drawn).
        _ => {
            #[cfg(not(test))]
            debug_assert!(false, "CatchScatterThrowIn: the mode {m} on bb2025");
            return Flow::Unported;
        }
    };
    if e.p[MODE] != mode::NONE {
        // `pushCurrentStepOnStack()`: the step runs again in the new mode.
        return Flow::Repeat;
    }

    // The mode is gone: the step ends.
    let pos = &ctx.pos;
    if e.p[PHASE] & BOMB_MODE != 0 {
        // The catcher of a bomb that came to rest, no Quick Bite.
        let at = pos.g.bomb;
        let catcher = if !pos.g.bomb_moving && at.is_some() { pos.board.player_at(at) } else { NO_SLOT };
        fx.publish(ParamKey::CatcherId, if catcher == NO_SLOT { NO_PLAYER as i32 } else { catcher as i32 });
        if pos.g.turn_mode == TurnMode::Kickoff && pos.g.ball.is_some() && !in_bounds(columns, pos.g.ball) {
            fx.publish(ParamKey::Touchback, 1);
        }
        return Flow::Next;
    }
    let ball = pos.g.ball;
    let catcher = pos.board.player_at(ball);
    if catcher != NO_SLOT {
        for n in ball.neighbours() {
            if !n.is_on_pitch() {
                continue;
            }
            let o = pos.board.player_at(n);
            if o != NO_SLOT
                && is_home_slot(o) != is_home_slot(catcher)
                && pos.board.state(o).is_some_and(|s| s.has_tacklezones())
                && pos.has_unused_prop(o, prop::CAN_ATTACK_OPPONENT_FOR_BALL_AFTER_CATCH)
            {
                // The Quick Bite sequence, with the catcher; no touchback.
                fx.publish(ParamKey::CatcherId, catcher as i32);
                crate::seqs::quick_bite(fx);
                return Flow::Next;
            }
        }
    }
    fx.publish(ParamKey::CatcherId, if catcher == NO_SLOT { NO_PLAYER as i32 } else { catcher as i32 });
    if pos.g.turn_mode == TurnMode::Kickoff && ball.is_some() && !in_bounds(columns, ball) {
        fx.publish(ParamKey::Touchback, 1);
    }
    Flow::Next
}

/// `handle_command_1121`: the answer to the re-roll offer of a failed catch. A bare accept is
/// the team re-roll (the offer lists no skill).
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    let step_phase = e.p[PHASE] & PHASE_MASK;
    if step_phase == phase::ASK_ACTIVE || step_phase == phase::ASK_PASSIVE {
        return player_choice(ctx, e, a, fx, step_phase);
    }
    if e.p[STATE] & AWAITING == 0 || reroll::action_of(e.p[STATE], RR_SHIFT) != action::CATCH {
        return Flow::Unported;
    }
    let src = match a.kind {
        act::DECLINE_RE_ROLL => src::NONE,
        act::USE_RE_ROLL => {
            // The offer this module raises, and no other (a step loaded while it waits).
            if e.p[CATCHER] == 0 {
                return Flow::Unported;
            }
            let catcher = (e.p[CATCHER] - 1) as Slot;
            let pos = &ctx.pos;
            let p = &pos.players[catcher as usize];
            if p.has_skill(SkillId::ConsummateProfessional) {
                debug_assert!(false, "Consummate Professional is refused at entry (entry::class_c)");
                return Flow::Unported;
            }
            if p.has_skill(SkillId::Catch) {
                if reroll::source_of(e.p[STATE], RR_SHIFT) != src::CATCH {
                    return Flow::Unported;
                }
                if catch_offer_decided(pos, catcher) {
                    // The dialog with Catch and no re-roll property: the offered skill.
                    src::CATCH
                } else {
                    // The dialog with Catch and Pro (`team_re_roll_option`): no
                    // `offered_re_roll_skill`, so a bare accept is "TRR" and a named source is
                    // the one named (Catch, Pro among them), which `use_team` takes.
                    src::TEAM
                }
            } else {
                // The offer of the team re-roll, the mascot or Pro: the accept is "TRR", or the
                // source the command named (Pro among them), which `use_team` takes.
                let asked = match reroll::team_offer_any(pos, catcher) {
                    Offer::Asked => true,
                    Offer::None => reroll::pro_available(pos, catcher) == Some(true),
                    Offer::Unknown => false,
                };
                // With his unused single-die skill on the dialog a bare accept is that skill
                // when no team re-roll, mascot or Pro is listed (`offered_re_roll_skill`),
                // spent as the command naming it would be.
                let Ok(skill) = reroll::unused_single_die_skill(pos, catcher) else { return Flow::Unported };
                match skill {
                    Some(s) if !asked && ctx.pos.g.named_re_roll == reroll::named::NONE => {
                        ctx.pos.g.named_re_roll = reroll::named::skill(s);
                    }
                    Some(_) => {}
                    None if asked => {}
                    None => return Flow::Unported,
                }
                src::TEAM
            }
        }
        _ => return Flow::Unported,
    };
    reroll::set_source(&mut e.p[STATE], RR_SHIFT, src);
    let flow = start(ctx, e, fx);
    // A source set for the bare accept that no use took goes with the command.
    ctx.pos.g.named_re_roll = reroll::named::NONE;
    flow
}

/// `handle_player_choice` (the catch choice, `SelectPlayer`: one player or the empty id), then
/// `execute_step`. ASK_ACTIVE: nobody → ASK_PASSIVE, a player → he is the catcher, PROCESS;
/// ASK_PASSIVE: a player is the catcher, PROCESS either way. The ball (bomb) then moves to the
/// catcher's square, if the step holds one.
fn player_choice<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx, step_phase: i16) -> Flow {
    let chosen = match a.kind {
        act::SELECT_PLAYER => a.a as Slot,
        act::SELECT_NONE => NO_SLOT,
        // A re-roll answer or another command while the choice is open.
        _ => return Flow::Unported,
    };
    let catcher = if chosen != NO_SLOT { chosen as i16 + 1 } else { e.p[CATCHER] };
    let at = if catcher != 0 { ctx.pos.board.coord((catcher - 1) as Slot) } else { Coord::NONE };
    if catcher != 0 && at.is_none() {
        // A catcher who is not on the pitch: the ball would have no square.
        return Flow::Unported;
    }
    let next = if chosen == NO_SLOT && step_phase == phase::ASK_ACTIVE { phase::ASK_PASSIVE } else { phase::PROCESS };
    e.p[PHASE] = e.p[PHASE] & !PHASE_MASK | next;
    e.p[CATCHER] = catcher;
    if catcher != 0 {
        if is_bomb_mode(e.p[MODE]) {
            ctx.pos.g.bomb = at;
        } else {
            ctx.pos.g.ball = at;
        }
    }
    start(ctx, e, fx)
}

/// `set_parameter` with `consumes_parameter`.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        // Stored in the scatter bounds, which every execution with a mode sets anew.
        ParamKey::KickoffBounds => Recv::Pass,
        ParamKey::CatchScatterThrowInModeCleared => {
            e.p[MODE] = mode::NONE;
            Recv::Pass
        }
        ParamKey::CatchScatterThrowInMode => {
            e.p[MODE] = p.v as i16 + 1;
            Recv::Consumed
        }
        // Stored and consumed. Only a square on the pitch is held.
        ParamKey::ThrowInCoordinate => {
            let c = Coord::unpack(p.v as i16);
            if p.v != c.pack() as i32 || !c.is_on_pitch() {
                return Recv::Unknown;
            }
            e.p[THROW_IN] = c.pack() + 1;
            Recv::Consumed
        }
        // (m37 round 4, class a) No bb2025 step publishes USING_MODIFYING_SKILL false: its one
        // publisher, MoveDodge (`step_move_dodge.rs`), sends true, and only after the
        // modifier-skill answer. A debug assertion (off in the unit tests); false is ignored.
        ParamKey::UsingModifyingSkill => {
            if p.v == 0 {
                #[cfg(not(test))]
                debug_assert!(false, "CatchScatterThrowIn: USING_MODIFYING_SKILL false");
                return Recv::Pass;
            }
            e.p[USING_MODIFYING_SKILL] |= UMS;
            Recv::Pass
        }
        _ => Recv::Pass,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::StepId;
    use crate::geom::Path;
    use crate::machine::{Halt, Machine, Steps};
    use crate::props::{Prop, PropSet};
    use crate::pstate::{PState, BIT_ACTIVE, BIT_CONFUSED, PRONE, STANDING};

    /// One step over a waiting `NoOp`, run by the machine; what reaches the `NoOp` is what the
    /// step published.
    pub(crate) struct Rig {
        pub c: Ctx<SeededDice>,
        pub seen: [Option<Param>; 4],
        pub n: usize,
        pub start: fn(&mut Ctx<SeededDice>, &mut Entry, &mut Fx) -> Flow,
        pub set: fn(&mut Entry, &Param) -> Recv,
    }

    pub(crate) struct One;
    impl Steps for One {
        type Ctx = Rig;
        type Action = u8;
        fn ported(_: StepId) -> bool {
            true
        }
        fn start(r: &mut Rig, e: &mut Entry, fx: &mut Fx) -> Flow {
            if e.step == StepId::NoOp {
                Flow::Continue
            } else {
                (r.start)(&mut r.c, e, fx)
            }
        }
        fn command(_: &mut Rig, _: &mut Entry, _: &u8, _: &mut Fx) -> Flow {
            Flow::Next
        }
        fn set_param(r: &mut Rig, e: &mut Entry, p: &Param) -> Recv {
            if e.step == StepId::NoOp {
                r.seen[r.n] = Some(*p);
                r.n += 1;
                Recv::Pass
            } else {
                (r.set)(e, p)
            }
        }
        fn on_push(_: &mut Rig, _: &[Entry]) {}
        fn finished(_: &Rig) -> bool {
            false
        }
    }

    /// Runs `e` to the next halt: the halt, the entry the machine stopped on, the rig.
    pub(crate) fn drive(r: &mut Rig, e: Entry) -> (Halt, Entry) {
        let mut m: Machine<u8> = Machine::new();
        assert!(m.stack.push_sequence(&[e, Entry::new(StepId::NoOp)]));
        let mut fx = Box::new(Fx::new());
        let halt = m.run::<One>(r, &mut fx);
        (halt, *m.current().unwrap())
    }

    pub(crate) fn grant(pos: &mut Position, slot: u8, p: Prop) {
        let mut set = PropSet::EMPTY;
        set.0[(p.0 >> 6) as usize] |= 1u64 << (p.0 & 63);
        pos.players[slot as usize].set_temp_props(set);
    }

    const HOME: u8 = 3;
    const AWAY: u8 = 40;

    fn rig(seed: u64) -> Rig {
        let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(seed), path: Path::EMPTY };
        c.pos.g.ball_in_play = true;
        Rig { c, seen: [None; 4], n: 0, start: start::<SeededDice>, set: set_param }
    }

    fn step(m: i16) -> Entry {
        Entry::new(StepId::CatchScatterThrowIn).with(MODE, m)
    }

    /// The first scatter roll of a seed, and where it takes a ball from `from`.
    fn first(seed: u64, from: Coord) -> (i32, Coord) {
        let roll = SeededDice::new(seed).scatter_direction();
        (roll, from.step(DIRECTIONS[(roll - 1) as usize], 1))
    }

    fn param(key: ParamKey, v: i32) -> Option<Param> {
        Some(Param { key, v })
    }

    fn place(pos: &mut Position, slot: u8, c: Coord, state: u32) {
        pos.board.set_coord(slot, c);
        pos.board.set_state(slot, PState(state));
    }

    #[test]
    fn the_names_follow_the_engine_order() {
        assert_eq!(MODE_NAMES.len(), 21);
        assert_eq!(MODE_NAMES[mode::CATCH_SCATTER as usize], "catchScatter");
        assert_eq!(MODE_NAMES[mode::FAILED_CATCH as usize], "failedCatch");
        assert_eq!(MODE_NAMES[mode::SCATTER_BALL as usize], "scatterBall");
        assert_eq!(MODE_NAMES[mode::THREE_SQUARE_SCATTER as usize], "threeSquareScatter");
        assert_eq!(MODE_NAMES[mode::THROW_IN as usize], "throwIn");
        for (i, d) in DIRECTIONS.iter().enumerate() {
            assert_eq!(*d as usize, i);
        }
    }

    /// `start_without_mode_returns_next`: nothing changes, nothing is published.
    #[test]
    fn without_a_mode_the_step_goes_on() {
        let mut r = rig(0);
        r.c.pos.g.ball = Coord::new(5, 5);
        let (halt, at) = drive(&mut r, step(mode::NONE).with(ROLL, 4).with(PHASE, 2));
        assert_eq!((halt, at.step), (Halt::Decision, StepId::NoOp));
        assert_eq!((r.n, r.c.dice.calls), (0, 0));
        assert_eq!((r.c.pos.g.ball, r.c.pos.g.ball_moving), (Coord::new(5, 5), false));
    }

    /// `scatter_ball_no_ball_returns_next`: the mode goes, the step ends with CATCHER_ID none.
    #[test]
    fn a_ball_out_of_play_is_not_scattered() {
        for m in [mode::SCATTER_BALL, mode::THREE_SQUARE_SCATTER] {
            let mut r = rig(0);
            r.c.pos.g.ball_in_play = false;
            let (halt, at) = drive(&mut r, step(m));
            assert_eq!((halt, at.step), (Halt::Decision, StepId::NoOp));
            assert_eq!(r.c.dice.calls, 0);
            assert_eq!(r.seen, [param(ParamKey::CatcherId, NO_PLAYER as i32), None, None, None]);
            assert!(!r.c.pos.g.ball_moving);
        }
    }

    /// `scatter_ball_in_play_loops_until_terminal`: one D8, the ball one square on and moving,
    /// CATCHER_ID none on an empty square.
    #[test]
    fn a_bounce_onto_an_empty_square_ends_the_step() {
        for seed in 0..12 {
            let from = Coord::new(10, 7);
            let (_, to) = first(seed, from);
            let mut r = rig(seed);
            r.c.pos.g.ball = from;
            let (halt, at) = drive(&mut r, step(mode::SCATTER_BALL).with(ROLL, 3));
            assert_eq!((halt, at.step), (Halt::Decision, StepId::NoOp));
            assert_eq!(r.c.dice.calls, 1);
            assert_eq!((r.c.pos.g.ball, r.c.pos.g.ball_moving, r.c.pos.g.out_of_bounds), (to, true, false));
            assert_eq!(r.seen, [param(ParamKey::CatcherId, NO_PLAYER as i32), None, None, None]);
        }
    }

    /// A bounce onto a player: with tackle zones CATCH_SCATTER with him as the catcher, without
    /// FAILED_CATCH and no catcher. The kept roll and the re-roll state are reset.
    #[test]
    fn a_bounce_onto_a_player_goes_on_into_the_catch() {
        for (state, want, catcher) in [
            (STANDING | BIT_ACTIVE, mode::CATCH_SCATTER, HOME as i16 + 1),
            (PRONE, mode::FAILED_CATCH, 0),
            (STANDING | BIT_CONFUSED, mode::FAILED_CATCH, 0),
        ] {
            let from = Coord::new(10, 7);
            let (_, to) = first(5, from);
            let mut r = rig(5);
            r.c.pos.g.ball = from;
            place(&mut r.c.pos, HOME, to, state);
            let mut e = step(mode::SCATTER_BALL).with(ROLL, 3).with(STATE, USED | AWAITING).with(CATCHER, 9);
            let mut fx = Box::new(Fx::new());
            let columns = scatter_columns(&r.c.pos);
            assert_eq!(bounce_ball(&mut r.c, &mut e, &mut fx, columns), want);
            assert_eq!((e.p[ROLL], e.p[STATE], e.p[CATCHER]), (0, 0, catcher));
            assert_eq!(r.c.dice.calls, 1);
            assert_eq!((r.c.pos.g.ball, r.c.pos.g.ball_moving), (to, true));
        }
    }

    /// The first D6 of a seed.
    fn first_d6(seed: u64) -> i32 {
        SeededDice::new(seed).d6(RollKind::Catch)
    }

    /// A catcher of agility 3+ on (5,5) under a moving ball.
    fn catch_rig(seed: u64, catcher: u8) -> Rig {
        let mut r = rig(seed);
        r.c.pos.g.ball = Coord::new(5, 5);
        r.c.pos.g.ball_moving = true;
        place(&mut r.c.pos, catcher, Coord::new(5, 5), STANDING | BIT_ACTIVE);
        r.c.pos.players[catcher as usize].stats[stat::AG] = 3;
        r
    }

    /// `catch_ball_with_standing_player_emits_catch_roll`: one D6 against the agility; a catch
    /// leaves the ball at rest on the catcher. A hand-off, an accurate pass or a punt caught by
    /// the other team ends the turn.
    #[test]
    fn a_catch_rests_the_ball_on_the_catcher() {
        // 5+: enough for a catch with the -1 of a scattered or missed ball.
        let seed = (0..64).find(|s| first_d6(*s) >= 5).unwrap();
        for (catcher, m, end_turn) in [
            (HOME, mode::CATCH_HAND_OFF, false),
            (AWAY, mode::CATCH_HAND_OFF, true),
            (HOME, mode::CATCH_PUNT, false),
            (AWAY, mode::CATCH_PUNT, true),
            (AWAY, mode::CATCH_ACCURATE_PASS, true),
            (AWAY, mode::CATCH_SCATTER, false),
            (HOME, mode::CATCH_MISSED_PASS, false),
        ] {
            let mut r = catch_rig(seed, catcher);
            let (halt, at) = drive(&mut r, step(m));
            assert_eq!((halt, at.step), (Halt::Decision, StepId::NoOp), "{m}");
            assert_eq!(r.c.dice.calls, 1);
            assert_eq!((r.c.pos.g.ball, r.c.pos.g.ball_moving), (Coord::new(5, 5), false));
            let catcher_id = param(ParamKey::CatcherId, catcher as i32);
            if end_turn {
                assert_eq!(r.seen, [param(ParamKey::EndTurn, 1), catcher_id, None, None]);
            } else {
                assert_eq!(r.seen, [catcher_id, None, None, None]);
            }
        }
    }

    /// The modifiers: the scatter +1 only in CATCH_SCATTER, pouring rain, the tackle zones,
    /// Extra Arms, Diving Catch only on an accurate pass.
    #[test]
    fn the_catch_modifiers_follow_the_factory() {
        let mut r = catch_rig(0, HOME);
        assert_eq!(catch_modifiers(&r.c.pos, HOME, mode::CATCH_HAND_OFF), 0);
        assert_eq!(catch_modifiers(&r.c.pos, HOME, mode::CATCH_MISSED_PASS), 0);
        assert_eq!(catch_modifiers(&r.c.pos, HOME, mode::CATCH_SCATTER), 1);
        r.c.pos.g.weather = Weather::PouringRain;
        assert_eq!(catch_modifiers(&r.c.pos, HOME, mode::CATCH_SCATTER), 2);
        place(&mut r.c.pos, AWAY, Coord::new(6, 6), STANDING);
        place(&mut r.c.pos, AWAY + 1, Coord::new(4, 5), PRONE);
        assert_eq!(catch_modifiers(&r.c.pos, HOME, mode::CATCH_HAND_OFF), 2);
        grant(&mut r.c.pos, HOME, prop::IGNORE_TACKLEZONES_WHEN_CATCHING);
        assert_eq!(catch_modifiers(&r.c.pos, HOME, mode::CATCH_HAND_OFF), 1);
        let mut skills = crate::state::SkillSet::EMPTY;
        skills.insert(SkillId::ExtraArms);
        skills.insert(SkillId::DivingCatch);
        r.c.pos.players[HOME as usize].set_skills(skills);
        r.c.pos.g.weather = Weather::Nice;
        assert_eq!(catch_modifiers(&r.c.pos, HOME, mode::CATCH_HAND_OFF), -1);
        assert_eq!(catch_modifiers(&r.c.pos, HOME, mode::CATCH_ACCURATE_PASS), -2);
    }

    /// bb2025 catch_modifier_collection "Blast It!" -1: the pass state holds Blast It, the
    /// catcher is of the active team, the mode CATCH_SCATTER or CATCH_MISSED_PASS. A bounce
    /// and the final failure of a catch clear it (`bounceBall`, `catch_ball_1121` :747-761).
    #[test]
    fn blast_it_makes_the_scatter_catch_one_easier() {
        let mut r = catch_rig(0, HOME);
        place(&mut r.c.pos, AWAY, Coord::new(20, 10), STANDING);
        r.c.pos.g.home_playing = true;
        r.c.pos.g.using_blast_it = true;
        assert_eq!(catch_modifiers(&r.c.pos, HOME, mode::CATCH_MISSED_PASS), -1);
        assert_eq!(catch_modifiers(&r.c.pos, HOME, mode::CATCH_SCATTER), 0);
        assert_eq!(catch_modifiers(&r.c.pos, HOME, mode::CATCH_HAND_OFF), 0);
        assert_eq!(catch_modifiers(&r.c.pos, AWAY, mode::CATCH_MISSED_PASS), 0);
        r.c.pos.g.home_playing = false;
        assert_eq!(catch_modifiers(&r.c.pos, HOME, mode::CATCH_MISSED_PASS), 0);
        assert_eq!(catch_modifiers(&r.c.pos, AWAY, mode::CATCH_MISSED_PASS), -1);
        let mut e = Entry::new(StepId::CatchScatterThrowIn);
        let _ = bounce_ball(&mut r.c, &mut e, &mut Fx::new(), (0, FIELD_WIDTH - 1));
        assert!(!r.c.pos.g.using_blast_it);
        r.c.pos.g.using_blast_it = true;
        let _ = final_failure(&mut r.c, &mut e, HOME, mode::CATCH_MISSED_PASS);
        assert!(!r.c.pos.g.using_blast_it);
    }

    /// `failed_catch_transitions_to_scatter_ball`: a failed catch with no re-roll to offer
    /// leaves the ball moving on the catcher and bounces it (the D6, then the D8).
    #[test]
    fn a_failed_catch_bounces() {
        let seed = (0..64).find(|s| first_d6(*s) == 1).unwrap();
        let mut r = catch_rig(seed, HOME);
        let mut e = step(mode::CATCH_HAND_OFF);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut r.c, &mut e, &mut fx), Flow::Repeat);
        assert_eq!((e.p[MODE], e.p[ROLL], e.p[STATE], e.p[CATCHER]), (mode::FAILED_CATCH, 1, 0, HOME as i16 + 1));
        assert_eq!((r.c.pos.g.ball, r.c.pos.g.ball_moving, r.c.dice.calls), (Coord::new(5, 5), true, 1));
        assert_eq!(start(&mut r.c, &mut e, &mut fx), Flow::Repeat);
        assert_eq!(e.p[MODE], mode::SCATTER_BALL);
        // engine: step_catch_scatter_throw_in.rs::spiked_ball_option_disabled_no_push
        assert!(fx.pushed().is_empty());
        assert_eq!(start(&mut r.c, &mut e, &mut fx), Flow::Next);
        assert_eq!((e.p[MODE], e.p[CATCHER], r.c.dice.calls), (mode::NONE, 0, 2));
        assert!(r.c.pos.g.ball.is_adjacent(Coord::new(5, 5)) && r.c.pos.g.ball_moving);
    }

    /// engine `spiked_ball_option_enabled_with_player_pushes_sequences` and
    /// `spiked_ball_option_disabled_no_push`: with the spiked ball a failed catch or pick-up
    /// stabs the player under the ball (no attacker, mode CATCHER); the step ends pushing
    /// itself in SCATTER_BALL with the apothecary (mode CATCHER) above it and publishes
    /// INJURY_RESULT; broken armour drops the player (the ball's mode published as well).
    /// Without the option, without a player under the ball or with the ball out of play: the
    /// bounce, nothing pushed.
    #[test]
    fn the_spiked_ball_stabs_the_player_it_drops_on() {
        use crate::injury::{kind, Injury};
        use crate::pstate::UNKNOWN;
        let at = Coord::new(12, 7);
        let mut seen = [false; 2];
        for seed in 0..100 {
            for m in [mode::FAILED_CATCH, mode::FAILED_PICK_UP] {
                let mut r = rig(seed);
                r.c.pos.g.options |= opt::SPIKED_BALL;
                r.c.pos.g.ball = at;
                r.c.pos.g.ball_moving = true;
                place(&mut r.c.pos, HOME, at, STANDING);
                r.c.pos.players[HOME as usize].stats[stat::AV] = 8;
                let mut e = step(m);
                let mut fx = Box::new(Fx::new());
                assert_eq!(start(&mut r.c, &mut e, &mut fx), Flow::Next);
                let pushed = fx.pushed();
                assert_eq!(pushed.len(), 2);
                assert_eq!((pushed[0].step, pushed[0].p[MODE]), (StepId::CatchScatterThrowIn, mode::SCATTER_BALL));
                assert_eq!(pushed[1].step, StepId::Apothecary);
                let published: Vec<Param> = (0..4).filter_map(|i| fx.published(i)).collect();
                let injury = published.iter().find(|p| p.key == ParamKey::InjuryResult).and_then(|p| Injury::unpack(p.v)).unwrap();
                assert_eq!((injury.defender, injury.mode, injury.kind, injury.attacker), (HOME, ApothecaryMode::Catcher, kind::STAB, NO_SLOT));
                assert_eq!(Injury::unpack(injury.pack()), Some(injury));
                let base = r.c.pos.board.state(HOME).unwrap().base();
                let mode_published = published.iter().any(|p| p.key == ParamKey::CatchScatterThrowInMode);
                if injury.armor_broken {
                    assert_eq!((base, mode_published), (PRONE, true));
                    assert_ne!(injury.base, UNKNOWN);
                } else {
                    assert_eq!((base, mode_published, injury.base, published.len()), (STANDING, false, UNKNOWN, 1));
                    assert_eq!(r.c.dice.calls, 2);
                }
                seen[injury.armor_broken as usize] = true;
            }
        }
        assert_eq!(seen, [true; 2]);
        for (spiked, under, in_play) in [(false, true, true), (true, false, true)] {
            let mut r = rig(1);
            r.c.pos.g.options = if spiked { opt::SPIKED_BALL } else { 0 };
            r.c.pos.g.ball = at;
            r.c.pos.g.ball_in_play = in_play;
            if under {
                place(&mut r.c.pos, HOME, at, STANDING);
            }
            let mut e = step(mode::FAILED_CATCH);
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut r.c, &mut e, &mut fx), Flow::Repeat);
            assert_eq!((e.p[MODE], fx.pushed().len(), r.c.dice.calls), (mode::SCATTER_BALL, 0, 0));
        }
        // A Ball & Chain player under the ball (m37: held, `injury::handle_spiked_ball`): his
        // armour rolled as anyone's, the step goes on.
        let mut r = rig(1);
        r.c.pos.g.options = opt::SPIKED_BALL;
        r.c.pos.g.ball = at;
        place(&mut r.c.pos, HOME, at, STANDING);
        grant(&mut r.c.pos, HOME, prop::PLACED_PRONE_CAUSES_INJURY_ROLL);
        assert_ne!(start(&mut r.c, &mut step(mode::FAILED_CATCH), &mut Box::new(Fx::new())), Flow::Unported);
    }

    /// `a_loose_ball_catch_re_roll_is_asked_from_the_switch_on`: with a team re-roll the step
    /// waits with the action "Catch", awaiting set and no source; declined, the catch fails;
    /// accepted, the team re-roll is spent and the catch rolled again.
    #[test]
    fn a_failed_catch_offers_the_team_re_roll() {
        let seed = (0..64).find(|s| first_d6(*s) == 1).unwrap();
        let waiting = |r: &mut Rig| {
            let mut e = step(mode::CATCH_SCATTER);
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut r.c, &mut e, &mut fx), Flow::Continue);
            assert_eq!(e.p[STATE] & (USED | AWAITING), AWAITING);
            assert_eq!(
                (reroll::action_of(e.p[STATE], RR_SHIFT), reroll::source_of(e.p[STATE], RR_SHIFT)),
                (action::CATCH, src::NONE)
            );
            assert_eq!((e.p[MODE], e.p[ROLL], r.c.dice.calls), (mode::CATCH_SCATTER, 1, 1));
            e
        };
        // Declined.
        let mut r = catch_rig(seed, HOME);
        r.c.pos.turn[0].rerolls = 1;
        let mut e = waiting(&mut r);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut r.c, &mut e, &Action::new(act::DECLINE_RE_ROLL, 0, 0), &mut fx), Flow::Repeat);
        assert_eq!((e.p[MODE], e.p[STATE], r.c.dice.calls), (mode::FAILED_CATCH, 0, 1));
        assert_eq!((r.c.pos.turn[0].rerolls, r.c.pos.g.ball_moving), (1, true));
        // Accepted: the second die decides.
        let mut r = catch_rig(seed, HOME);
        r.c.pos.turn[0].rerolls = 1;
        let mut e = waiting(&mut r);
        let second = {
            let mut d = SeededDice::new(seed);
            d.d6(RollKind::Catch);
            d.d6(RollKind::Catch)
        };
        let flow = command(&mut r.c, &mut e, &Action::new(act::USE_RE_ROLL, 0, 0), &mut fx);
        assert_eq!((r.c.pos.turn[0].rerolls, r.c.dice.calls, e.p[ROLL]), (0, 2, second as i16));
        assert_eq!(e.p[STATE] & (USED | AWAITING), USED);
        // Agility 3, +1 for the scatter.
        if skill_roll_successful(second, 4) {
            assert_eq!((flow, e.p[MODE], r.c.pos.g.ball_moving), (Flow::Next, mode::NONE, false));
        } else {
            assert_eq!((flow, e.p[MODE], r.c.pos.g.ball_moving), (Flow::Repeat, mode::FAILED_CATCH, true));
        }
        // Another command, or a command without an offer, is not played.
        let mut r = catch_rig(seed, HOME);
        r.c.pos.turn[0].rerolls = 1;
        let mut e = waiting(&mut r);
        assert_eq!(command(&mut r.c, &mut e, &Action::new(act::END_TURN, 0, 0), &mut fx), Flow::Unported);
        assert_eq!(command(&mut r.c, &mut step(mode::CATCH_SCATTER), &Action::new(act::USE_RE_ROLL, 0, 0), &mut fx), Flow::Unported);
        // A catcher of the other team has no team re-roll: the catch fails at once.
        let mut r = catch_rig(seed, AWAY);
        r.c.pos.turn[0].rerolls = 1;
        r.c.pos.turn[1].rerolls = 1;
        let mut e = step(mode::CATCH_SCATTER);
        assert_eq!(start(&mut r.c, &mut e, &mut fx), Flow::Repeat);
        assert_eq!((e.p[MODE], e.p[STATE]), (mode::FAILED_CATCH, 0));

        // Pro without a team re-roll (`re_roll_offer` → `pro_offer`): the acting player who
        // moved is asked, and a bare accept ("TRR") finds no team re-roll; a catcher who is
        // not acting has no Pro re-roll and fails at once.
        let pro_rig = |acting: bool| {
            let mut r = catch_rig(seed, HOME);
            let mut skills = crate::state::SkillSet::EMPTY;
            skills.insert(SkillId::Pro);
            r.c.pos.players[HOME as usize].set_skills(skills);
            r.c.pos.g.turn_mode = TurnMode::Regular;
            r.c.pos.acting.slot = if acting { HOME } else { NO_SLOT };
            r.c.pos.acting.set_flag(crate::state::ap::HAS_MOVED, true);
            r
        };
        let mut r = pro_rig(true);
        let mut e = waiting(&mut r);
        assert_eq!(command(&mut r.c, &mut e, &Action::new(act::USE_RE_ROLL, 0, 0), &mut fx), Flow::Repeat);
        assert_eq!((e.p[MODE], r.c.dice.calls), (mode::FAILED_CATCH, 1));
        let mut r = pro_rig(false);
        let mut e = step(mode::CATCH_SCATTER);
        assert_eq!(start(&mut r.c, &mut e, &mut fx), Flow::Repeat);
        assert_eq!((e.p[MODE], e.p[STATE]), (mode::FAILED_CATCH, 0));
    }

    /// util_server_re_roll.rs `ask_for_re_roll_modifier_choice_for` (`find_re_roll_options`: the
    /// unused single-die skill) and the 1121 CLIENT_USE_RE_ROLL (`offered_re_roll_skill`): a
    /// catcher of the other team with Halfling Luck is offered his skill (no team re-roll for
    /// him); the bare accept spends it (marked used) and the catch is rolled again; used, no
    /// offer and the catch fails at once.
    #[test]
    fn a_failed_catch_offers_the_unused_single_die_skill() {
        let seed = (0..64).find(|s| first_d6(*s) == 1).unwrap();
        let lucky = |used: bool| {
            let mut r = catch_rig(seed, AWAY);
            let mut skills = crate::state::SkillSet::EMPTY;
            skills.insert(SkillId::HalflingLuck);
            r.c.pos.players[AWAY as usize].set_skills(skills);
            if used {
                r.c.pos.used[AWAY as usize].insert(SkillId::HalflingLuck);
            }
            r
        };
        let mut r = lucky(false);
        let mut e = step(mode::CATCH_SCATTER);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut r.c, &mut e, &mut fx), Flow::Continue);
        assert_eq!(e.p[STATE] & (USED | AWAITING), AWAITING);
        assert_eq!(reroll::action_of(e.p[STATE], RR_SHIFT), action::CATCH);
        let second = {
            let mut d = SeededDice::new(seed);
            d.d6(RollKind::Catch);
            d.d6(RollKind::Catch)
        };
        let flow = command(&mut r.c, &mut e, &Action::new(act::USE_RE_ROLL, 0, 0), &mut fx);
        assert!(r.c.pos.used[AWAY as usize].has(SkillId::HalflingLuck));
        assert_eq!((r.c.dice.calls, e.p[ROLL], r.c.pos.g.named_re_roll), (2, second as i16, reroll::named::NONE));
        if skill_roll_successful(second, 4) {
            assert_eq!((flow, e.p[MODE]), (Flow::Next, mode::NONE));
        } else {
            assert_eq!((flow, e.p[MODE]), (Flow::Repeat, mode::FAILED_CATCH));
        }
        let mut r = lucky(true);
        let mut e = step(mode::CATCH_SCATTER);
        assert_eq!(start(&mut r.c, &mut e, &mut fx), Flow::Repeat);
        assert_eq!((e.p[MODE], e.p[STATE]), (mode::FAILED_CATCH, 0));
    }

    /// What a failed catch does not decide here: Consummate Professional (its optional
    /// modifier), after the die.
    #[test]
    fn a_failed_catch_with_consummate_professional_is_unported() {
        let seed = (0..64).find(|s| first_d6(*s) == 1).unwrap();
        let mut r = catch_rig(seed, HOME);
        let mut skills = crate::state::SkillSet::EMPTY;
        skills.insert(SkillId::ConsummateProfessional);
        r.c.pos.players[HOME as usize].set_skills(skills);
        // (m37) Refused at entry (`entry::class_c`), asserted at the site.
        assert!(crate::entry::class_c(&r.c.pos).is_some());
        crate::entry::assert_refused_at_entry(Halt::Unported(StepId::CatchScatterThrowIn), || drive(&mut r, step(mode::CATCH_HAND_OFF)).0);
        // A catcher who cannot catch: the ball bounces without a catch roll.
        let mut r = catch_rig(seed, HOME);
        grant(&mut r.c.pos, HOME, prop::PREVENT_CATCH);
        let mut e = step(mode::CATCH_HAND_OFF);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut r.c, &mut e, &mut fx), Flow::Repeat);
        assert_eq!((e.p[MODE], r.c.dice.calls), (mode::SCATTER_BALL, 0));
    }

    /// catch_behaviour.rs `catcher_with_catch_grants_reroll` with `catch_ball_1121`: on a
    /// hand-off (no stalling roll) the Catch re-roll is used at once, a second die; on a loose
    /// ball the step waits with the action CATCH and the source Catch, and the bare accept uses
    /// the skill; a decline fails; a bomb is not re-rolled.
    #[test]
    fn a_failed_catch_with_the_catch_skill_re_rolls() {
        let seed = (0..64).find(|s| first_d6(*s) == 1).unwrap();
        let second = {
            let mut d = SeededDice::new(seed);
            d.d6(RollKind::Catch);
            d.d6(RollKind::Catch)
        };
        let with_catch = |r: &mut Rig| {
            let mut skills = crate::state::SkillSet::EMPTY;
            skills.insert(SkillId::Catch);
            r.c.pos.players[HOME as usize].set_skills(skills);
        };
        // At once on a hand-off.
        let mut r = catch_rig(seed, HOME);
        with_catch(&mut r);
        let mut e = step(mode::CATCH_HAND_OFF);
        let mut fx = Box::new(Fx::new());
        let flow = start(&mut r.c, &mut e, &mut fx);
        assert_eq!((r.c.dice.calls, e.p[ROLL]), (2, second as i16));
        assert_eq!(e.p[STATE] & (USED | AWAITING), USED);
        assert_eq!(reroll::source_of(e.p[STATE], RR_SHIFT), src::CATCH);
        assert_eq!(flow == Flow::Next, skill_roll_successful(second, 3));
        // Asked on a loose ball.
        let waiting = |r: &mut Rig| {
            with_catch(r);
            let mut e = step(mode::CATCH_SCATTER);
            assert_eq!(start(&mut r.c, &mut e, &mut Box::new(Fx::new())), Flow::Continue);
            assert_eq!(e.p[STATE] & (USED | AWAITING), AWAITING);
            assert_eq!((reroll::action_of(e.p[STATE], RR_SHIFT), reroll::source_of(e.p[STATE], RR_SHIFT)), (action::CATCH, src::CATCH));
            assert_eq!(r.c.dice.calls, 1);
            e
        };
        let mut r = catch_rig(seed, HOME);
        let mut e = waiting(&mut r);
        let flow = command(&mut r.c, &mut e, &Action::new(act::USE_RE_ROLL, 0, 0), &mut fx);
        assert_eq!((r.c.dice.calls, e.p[ROLL], e.p[STATE] & USED), (2, second as i16, USED));
        assert_eq!(flow == Flow::Next, skill_roll_successful(second, 4));
        let mut r = catch_rig(seed, HOME);
        let mut e = waiting(&mut r);
        assert_eq!(command(&mut r.c, &mut e, &Action::new(act::DECLINE_RE_ROLL, 0, 0), &mut fx), Flow::Repeat);
        assert_eq!((e.p[MODE], r.c.dice.calls), (mode::FAILED_CATCH, 1));
        // Pro beside Catch (util_server_re_roll.rs `re_roll_properties`: Pro is listed when
        // `is_pro_re_roll_available`): a catcher who is not the acting player has no Pro on the
        // dialog, which waits as with Catch alone; the acting player's Pro is listed beside the
        // skill (`team_re_roll_option`), so a bare accept is "TRR" (`handle_command_1121`: no
        // `offered_re_roll_skill`) and a named Catch is the skill (m37h_rerolls seed 937003).
        let mut skills = crate::state::SkillSet::EMPTY;
        skills.insert(SkillId::Catch);
        skills.insert(SkillId::Pro);
        let mut r = catch_rig(seed, HOME);
        r.c.pos.players[HOME as usize].set_skills(skills);
        r.c.pos.acting.slot = NO_SLOT;
        let mut plain = catch_rig(seed, HOME);
        plain.c.pos.acting.slot = NO_SLOT;
        let mut catch_only = crate::state::SkillSet::EMPTY;
        catch_only.insert(SkillId::Catch);
        plain.c.pos.players[HOME as usize].set_skills(catch_only);
        let with_pro = start(&mut r.c, &mut step(mode::CATCH_SCATTER), &mut fx);
        assert_eq!(with_pro, start(&mut plain.c, &mut step(mode::CATCH_SCATTER), &mut fx));
        assert_ne!(with_pro, Flow::Unported);
        let acting_pro = |r: &mut Rig| {
            r.c.pos.players[HOME as usize].set_skills(skills);
            r.c.pos.acting.slot = HOME;
            r.c.pos.board.set_state(HOME, crate::pstate::PState(crate::pstate::STANDING | crate::pstate::BIT_ACTIVE));
            assert_eq!(reroll::pro_available(&r.c.pos, HOME), Some(true));
            assert!(!catch_offer_decided(&r.c.pos, HOME));
            let mut e = step(mode::CATCH_SCATTER);
            assert_eq!(start(&mut r.c, &mut e, &mut Box::new(Fx::new())), Flow::Continue);
            assert_eq!(e.p[STATE] & (USED | AWAITING), AWAITING);
            assert_eq!((reroll::action_of(e.p[STATE], RR_SHIFT), reroll::source_of(e.p[STATE], RR_SHIFT)), (action::CATCH, src::CATCH));
            assert_eq!(r.c.dice.calls, 1);
            e
        };
        // Declined: the final failure, no die.
        let mut r = catch_rig(seed, HOME);
        let mut e = acting_pro(&mut r);
        assert_eq!(command(&mut r.c, &mut e, &Action::new(act::DECLINE_RE_ROLL, 0, 0), &mut fx), Flow::Repeat);
        assert_eq!((e.p[MODE], r.c.dice.calls), (mode::FAILED_CATCH, 1));
        // A bare accept: the source "TRR" (`use_team`), not the skill.
        let mut r = catch_rig(seed, HOME);
        let mut e = acting_pro(&mut r);
        let flow = command(&mut r.c, &mut e, &Action::new(act::USE_RE_ROLL, 0, 0), &mut fx);
        assert_ne!(flow, Flow::Unported);
        assert_eq!(reroll::source_of(e.p[STATE], RR_SHIFT), src::TEAM);
        assert!(!r.c.pos.used[HOME as usize].has(SkillId::Catch));
        // A named Catch (the dispatcher keeps the name in `named_re_roll`): the skill re-roll,
        // the second die.
        let mut r = catch_rig(seed, HOME);
        let mut e = acting_pro(&mut r);
        r.c.pos.g.named_re_roll = reroll::named::skill(SkillId::Catch);
        let flow = command(&mut r.c, &mut e, &Action::new(act::USE_RE_ROLL, reroll::named::skill(SkillId::Catch) as i16, 0), &mut fx);
        assert_eq!((r.c.dice.calls, e.p[ROLL], e.p[STATE] & USED), (2, second as i16, USED));
        assert_eq!(flow == Flow::Next, skill_roll_successful(second, 4));
    }

    /// step_catch_scatter_throw_in.rs `catch_ball_1121` with the option CATCH_WORKS_FOR_BOMBS
    /// (`catch_re_roll_available = reroll_catch && (!mode.is_bomb() || catch_works_for_bombs)`):
    /// a Catch player who fails to catch the bomb gets no re-roll with the option off (one die,
    /// the bomb moving on his square), and with it on the step waits with the action CATCH and
    /// the source Catch (a CATCH_BOMB never uses the skill by itself).
    #[test]
    fn a_failed_bomb_catch_re_rolls_only_with_catch_works_for_bombs() {
        let seed = (0..64).find(|s| first_d6(*s) == 1).unwrap();
        let at = Coord::new(10, 7);
        for works in [false, true] {
            let mut r = rig(seed);
            place(&mut r.c.pos, HOME, at, STANDING);
            let mut skills = crate::state::SkillSet::EMPTY;
            skills.insert(SkillId::Catch);
            r.c.pos.players[HOME as usize].set_skills(skills);
            r.c.pos.g.bomb = at;
            r.c.pos.g.bomb_moving = true;
            if works {
                r.c.pos.g.options |= opt::CATCH_WORKS_FOR_BOMBS;
            }
            let mut e = step(mode::CATCH_BOMB);
            let mut fx = Box::new(Fx::new());
            let flow = start(&mut r.c, &mut e, &mut fx);
            assert_eq!(r.c.dice.calls, 1);
            if works {
                assert_eq!(flow, Flow::Continue);
                assert_eq!(e.p[STATE] & AWAITING, AWAITING);
                assert_eq!((reroll::action_of(e.p[STATE], RR_SHIFT), reroll::source_of(e.p[STATE], RR_SHIFT)), (action::CATCH, src::CATCH));
            } else {
                assert_eq!(flow, Flow::Next);
                assert_eq!((r.c.pos.g.bomb, r.c.pos.g.bomb_moving), (at, true));
            }
        }
    }

    fn divers_of(e: &Entry) -> i16 {
        (e.p[PHASE] & DIVERS_MASK) >> DIVERS_SHIFT
    }

    /// `ask_for_diving_catch` (`a_diving_catch_on_the_kick_off_is_one_catcher_choice_from_the_switch_on`):
    /// a standing Diving Catch player next to the ball opens the catch choice in the modes that
    /// ask (no die, the step waits; in CATCH_THROW_IN the step ends, JD-013); the hand-off and
    /// the loose ball do not ask. A prone diver does not count: the list is empty and the
    /// player under the ball catches.
    #[test]
    fn a_diving_catcher_next_to_the_ball_opens_the_choice() {
        let seed = (0..64).find(|s| first_d6(*s) >= 3).unwrap();
        for (m, asks) in [
            (mode::CATCH_ACCURATE_PASS, true),
            (mode::CATCH_MISSED_PASS, true),
            (mode::CATCH_ACCURATE_PASS_EMPTY_SQUARE, true),
            (mode::CATCH_THROW_IN, true),
            (mode::CATCH_KICKOFF, true),
            (mode::CATCH_HAND_OFF, false),
            (mode::CATCH_SCATTER, false),
        ] {
            let mut r = catch_rig(seed, HOME);
            place(&mut r.c.pos, AWAY, Coord::new(6, 5), STANDING);
            grant(&mut r.c.pos, AWAY, prop::CAN_ATTEMPT_CATCH_IN_ADJACENT_SQUARES);
            let mut e = step(m);
            let mut fx = Box::new(Fx::new());
            let flow = start(&mut r.c, &mut e, &mut fx);
            let want = match (asks, m) {
                (false, _) => flow,
                (true, mode::CATCH_THROW_IN) => Flow::Next,
                (true, _) => Flow::Continue,
            };
            assert_eq!(flow, want, "{m}");
            assert_eq!(r.c.dice.calls, if asks { 0 } else { 1 });
            if asks {
                // The acting (home) team has the player under the ball: it is asked first.
                assert_eq!((e.p[PHASE] & PHASE_MASK, divers_of(&e), e.p[CATCHER]), (phase::ASK_ACTIVE, 1, 0));
                assert_eq!(e.phase & (PH_IDS | PH_RUN), PH_IDS | PH_RUN);
                assert_eq!((r.c.pos.g.ball, r.c.pos.g.ball_moving), (Coord::new(5, 5), true));
            }
            // Prone, he does not dive: the list is empty, the player under the ball catches.
            r.c.pos.board.set_state(AWAY, PState(PRONE));
            let mut e = step(m);
            assert_ne!(start(&mut r.c, &mut e, &mut fx), Flow::Unported);
            assert_eq!(e.phase & PH_IDS != 0, asks);
            assert_eq!((divers_of(&e), e.p[PHASE] & PHASE_MASK), (0, 0));
        }
        // (m37 r9) A held catcher who is not under the ball (the diving catcher the choice named)
        // catches as anyone does (`handle_regular_catch`): one die, and a caught ball moves to
        // his square. Off the pitch he has no tackle zones: the failed catch.
        let mut r = catch_rig(seed, HOME);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut r.c, &mut step(mode::CATCH_SCATTER).with(CATCHER, AWAY as i16 + 1), &mut fx), Flow::Repeat);
        assert_eq!(r.c.dice.calls, 0);
        place(&mut r.c.pos, AWAY, Coord::new(6, 5), STANDING);
        r.c.pos.players[AWAY as usize].stats[stat::AG] = 1;
        let flow = start(&mut r.c, &mut step(mode::CATCH_SCATTER).with(CATCHER, AWAY as i16 + 1), &mut fx);
        assert_eq!((flow, r.c.dice.calls), (Flow::Next, 1));
        assert_eq!((r.c.pos.g.ball, r.c.pos.g.ball_moving), (Coord::new(6, 5), false));
    }

    /// `a_diving_catch_on_the_kick_off_is_one_catcher_choice_from_the_switch_on`: a kick-off lands
    /// on an empty square next to a receiving Diving Catch player; the kicking team has no
    /// candidate, the receiving team is asked (ASK_PASSIVE), and the player it names becomes
    /// the catcher: the ball moves to him and the catch is rolled.
    #[test]
    fn a_kick_off_diving_catch_is_one_catcher_choice() {
        let land = Coord::new(18, 8);
        let diver_at = Coord::new(19, 7);
        for seed in 0..8 {
            let mut r = rig(seed);
            r.c.pos.g.turn_mode = TurnMode::Kickoff;
            r.c.pos.g.home_playing = true;
            r.c.pos.g.ball = land;
            r.c.pos.g.ball_moving = true;
            place(&mut r.c.pos, AWAY, diver_at, STANDING);
            r.c.pos.players[AWAY as usize].stats[stat::AG] = 3;
            grant(&mut r.c.pos, AWAY, prop::CAN_ATTEMPT_CATCH_IN_ADJACENT_SQUARES);
            let mut e = step(mode::CATCH_KICKOFF);
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut r.c, &mut e, &mut fx), Flow::Continue);
            assert_eq!((e.p[PHASE] & PHASE_MASK, divers_of(&e), r.c.dice.calls), (phase::ASK_PASSIVE, 1, 0));
            let roll = SeededDice::new(seed).d6(RollKind::Catch);
            let flow = command(&mut r.c, &mut e, &Action::new(act::SELECT_PLAYER, AWAY as i16, 0), &mut fx);
            assert_eq!((e.p[PHASE] & PHASE_MASK, e.p[CATCHER]), (phase::PROCESS, AWAY as i16 + 1));
            assert_eq!(r.c.dice.calls, 1, "the catch is rolled");
            assert_eq!(r.c.pos.g.ball, diver_at, "the ball moves to the chosen catcher");
            if skill_roll_successful(roll, 3) {
                assert_eq!((flow, r.c.pos.g.ball_moving), (Flow::Next, false));
            } else {
                // In PROCESS a failed catch leaves the ball as it is; it then bounces.
                assert_eq!((flow, e.p[MODE]), (Flow::Repeat, mode::FAILED_CATCH));
                assert!(r.c.pos.g.ball_moving);
            }
        }
        // Declined by the receiving team: PROCESS, nobody under the ball, it bounces.
        let mut r = rig(0);
        r.c.pos.g.turn_mode = TurnMode::Kickoff;
        r.c.pos.g.ball = land;
        r.c.pos.g.ball_moving = true;
        place(&mut r.c.pos, AWAY, diver_at, STANDING);
        grant(&mut r.c.pos, AWAY, prop::CAN_ATTEMPT_CATCH_IN_ADJACENT_SQUARES);
        let mut e = step(mode::CATCH_KICKOFF);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut r.c, &mut e, &mut fx), Flow::Continue);
        assert_eq!(command(&mut r.c, &mut e, &Action::new(act::SELECT_NONE, 0, 0), &mut fx), Flow::Repeat);
        assert_eq!((e.p[PHASE] & PHASE_MASK, e.p[MODE], e.p[CATCHER], r.c.dice.calls), (phase::PROCESS, mode::SCATTER_BALL, 0, 0));
        assert_eq!(r.c.pos.g.ball, land);
        // Another command while the choice is open is not played.
        let mut e = step(mode::CATCH_KICKOFF).with(PHASE, phase::ASK_PASSIVE | 1 << DIVERS_SHIFT);
        e.phase = PH_IDS | PH_RUN;
        assert_eq!(command(&mut r.c, &mut e, &Action::new(act::USE_RE_ROLL, 0, 0), &mut fx), Flow::Unported);
    }

    /// The acting team declines (ASK_ACTIVE → ASK_PASSIVE), the other team is then asked; a
    /// loaded step whose number of divers no longer matches the board is handed back.
    #[test]
    fn the_acting_team_declines_then_the_other_team_is_asked() {
        let mut r = catch_rig(0, HOME);
        r.c.pos.g.ball_moving = true;
        // A home diver and an away diver next to the home player under the ball.
        place(&mut r.c.pos, HOME + 1, Coord::new(4, 4), STANDING);
        place(&mut r.c.pos, AWAY, Coord::new(6, 6), STANDING);
        grant(&mut r.c.pos, HOME + 1, prop::CAN_ATTEMPT_CATCH_IN_ADJACENT_SQUARES);
        grant(&mut r.c.pos, AWAY, prop::CAN_ATTEMPT_CATCH_IN_ADJACENT_SQUARES);
        let mut e = step(mode::CATCH_ACCURATE_PASS);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut r.c, &mut e, &mut fx), Flow::Continue);
        assert_eq!((e.p[PHASE] & PHASE_MASK, divers_of(&e)), (phase::ASK_ACTIVE, 2));
        let loaded = e;
        assert_eq!(command(&mut r.c, &mut e, &Action::new(act::SELECT_NONE, 0, 0), &mut fx), Flow::Continue);
        assert_eq!((e.p[PHASE] & PHASE_MASK, r.c.dice.calls), (phase::ASK_PASSIVE, 0));
        // The away diver dives: the ball goes to (6, 6).
        let flow = command(&mut r.c, &mut e, &Action::new(act::SELECT_PLAYER, AWAY as i16, 0), &mut fx);
        assert_ne!(flow, Flow::Unported);
        assert_eq!((r.c.pos.g.ball, e.p[CATCHER], r.c.dice.calls), (Coord::new(6, 6), AWAY as i16 + 1, 1));
        // A diver gone from the board: the kept number does not match.
        let mut r = catch_rig(0, HOME);
        place(&mut r.c.pos, AWAY, Coord::new(6, 6), STANDING);
        grant(&mut r.c.pos, AWAY, prop::CAN_ATTEMPT_CATCH_IN_ADJACENT_SQUARES);
        let mut e = loaded;
        assert_eq!(command(&mut r.c, &mut e, &Action::new(act::SELECT_NONE, 0, 0), &mut fx), Flow::Unported);
    }

    /// The list is made once per step: a step that found none keeps none (the player under the
    /// ball catches), and an engine step that has not run (its `playerIds` written empty) makes
    /// its own at the first run.
    #[test]
    fn the_list_of_divers_is_made_once() {
        let seed = (0..64).find(|s| first_d6(*s) >= 3).unwrap();
        let mut r = catch_rig(seed, HOME);
        place(&mut r.c.pos, AWAY, Coord::new(6, 5), STANDING);
        grant(&mut r.c.pos, AWAY, prop::CAN_ATTEMPT_CATCH_IN_ADJACENT_SQUARES);
        let mut fx = Box::new(Fx::new());
        // Computed empty before: no choice.
        let mut e = step(mode::CATCH_ACCURATE_PASS);
        e.phase = PH_IDS | PH_RUN;
        assert_ne!(start(&mut r.c, &mut e, &mut fx), Flow::Continue);
        assert_eq!((e.p[CATCHER], r.c.dice.calls), (HOME as i16 + 1, 1));
        // Written by a step that has not run: computed now.
        let mut e = step(mode::CATCH_ACCURATE_PASS);
        e.phase = PH_IDS;
        assert_eq!(start(&mut r.c, &mut e, &mut fx), Flow::Continue);
        assert_eq!(divers_of(&e), 1);
    }

    /// CATCH_THROW_IN: a player under the ball catches it as a loose ball, else it bounces.
    #[test]
    fn a_thrown_in_ball_is_a_loose_ball() {
        let mut r = catch_rig(0, HOME);
        let mut e = step(mode::CATCH_THROW_IN);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut r.c, &mut e, &mut fx), Flow::Repeat);
        assert_eq!((e.p[MODE], e.p[CATCHER], r.c.dice.calls), (mode::CATCH_SCATTER, HOME as i16 + 1, 0));
        r.c.pos.g.ball = Coord::new(9, 9);
        let mut e = step(mode::CATCH_THROW_IN);
        assert_eq!(start(&mut r.c, &mut e, &mut fx), Flow::Repeat);
        assert_eq!((e.p[MODE], e.p[CATCHER]), (mode::SCATTER_BALL, 0));
    }

    /// `a_bounce_out_of_the_field_publishes_ball_out_of_bounds_from_the_switch_on`: out of
    /// bounds, BALL_OUT_OF_BOUNDS, and the THROW_IN mode (not ported).
    #[test]
    fn a_bounce_off_the_pitch_is_a_throw_in() {
        // A corner: five of the eight directions leave the pitch.
        let from = Coord::new(0, 0);
        let seed = (0..64).find(|s| !first(*s, from).1.is_on_pitch()).unwrap();
        let (_, to) = first(seed, from);
        let mut r = rig(seed);
        r.c.pos.g.ball = from;
        let mut e = step(mode::SCATTER_BALL);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut r.c, &mut e, &mut fx), Flow::Repeat);
        assert_eq!((e.p[MODE], e.p[THROW_IN]), (mode::THROW_IN, from.pack() + 1));
        assert_eq!(fx.published(0).map(|p| (p.key, p.v)), Some((ParamKey::BallOutOfBounds, 1)));
        assert_eq!((r.c.pos.g.ball, r.c.pos.g.ball_moving, r.c.pos.g.out_of_bounds), (to, true, true));
    }

    struct Fixed(&'static [i32], usize);
    impl Dice for Fixed {
        fn die(&mut self, sides: u32, _kind: RollKind) -> i32 {
            self.1 += 1;
            assert!(self.0[self.1 - 1] <= sides as i32);
            self.0[self.1 - 1]
        }
        fn collections_next_int(&mut self, _bound: i32) -> i32 {
            0
        }
        fn main_calls(&self) -> u64 {
            self.1 as u64
        }
    }

    /// `throw_in_ball`, `ThrowInMechanic` (bb2025): `sideline_south_roll_3_is_east`,
    /// `corner_northwest_roll_1_is_east`, `distance_sums_two_dice`, and the step's
    /// `throw_in_*` tests: the direction die (a D3 in a corner), two distance dice, the ball
    /// `distance - 1` squares along the direction; off the pitch it is thrown in again from the
    /// last square inside, with no ball coordinate.
    #[test]
    fn a_throw_in_rolls_direction_and_distance() {
        let throw = |from: Coord, rolls: &'static [i32]| {
            let mut c = Ctx { pos: Position::blank(), dice: Fixed(rolls, 0), path: Path::EMPTY };
            c.pos.g.ball_in_play = true;
            c.pos.g.ball = Coord::NONE;
            c.pos.g.out_of_bounds = true;
            let mut e = step(mode::THROW_IN).with(THROW_IN, from.pack() + 1).with(CATCHER, 4);
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Repeat);
            assert!(fx.published(0).is_none());
            assert_eq!((c.dice.1, e.p[CATCHER], c.pos.g.ball_moving), (rolls.len(), 0, true));
            (e.p[MODE], e.p[THROW_IN], c.pos.g.ball, c.pos.g.out_of_bounds)
        };
        // The upper sideline: 3 or 4 is straight south; 2 + 5 = 7 is six squares.
        assert_eq!(throw(Coord::new(12, 0), &[3, 2, 5]), (mode::CATCH_THROW_IN, 0, Coord::new(12, 6), false));
        assert_eq!(throw(Coord::new(12, 0), &[1, 1, 1]), (mode::CATCH_THROW_IN, 0, Coord::new(13, 1), false));
        assert_eq!(throw(Coord::new(12, 0), &[6, 1, 2]), (mode::CATCH_THROW_IN, 0, Coord::new(10, 2), false));
        // The lower sideline, the two end zones.
        assert_eq!(throw(Coord::new(12, 14), &[1, 1, 2]), (mode::CATCH_THROW_IN, 0, Coord::new(10, 12), false));
        assert_eq!(throw(Coord::new(12, 14), &[4, 1, 2]), (mode::CATCH_THROW_IN, 0, Coord::new(12, 12), false));
        assert_eq!(throw(Coord::new(0, 7), &[2, 1, 2]), (mode::CATCH_THROW_IN, 0, Coord::new(2, 5), false));
        assert_eq!(throw(Coord::new(0, 7), &[5, 1, 2]), (mode::CATCH_THROW_IN, 0, Coord::new(2, 9), false));
        assert_eq!(throw(Coord::new(25, 7), &[1, 1, 2]), (mode::CATCH_THROW_IN, 0, Coord::new(23, 9), false));
        assert_eq!(throw(Coord::new(25, 7), &[6, 1, 2]), (mode::CATCH_THROW_IN, 0, Coord::new(23, 5), false));
        // The corners roll a D3.
        assert_eq!(throw(Coord::new(0, 0), &[1, 1, 2]), (mode::CATCH_THROW_IN, 0, Coord::new(2, 0), false));
        assert_eq!(throw(Coord::new(0, 0), &[2, 1, 2]), (mode::CATCH_THROW_IN, 0, Coord::new(2, 2), false));
        assert_eq!(throw(Coord::new(25, 0), &[3, 1, 2]), (mode::CATCH_THROW_IN, 0, Coord::new(23, 0), false));
        assert_eq!(throw(Coord::new(0, 14), &[1, 1, 2]), (mode::CATCH_THROW_IN, 0, Coord::new(0, 12), false));
        assert_eq!(throw(Coord::new(25, 14), &[2, 1, 2]), (mode::CATCH_THROW_IN, 0, Coord::new(23, 12), false));
        // Out again along the diagonal: from (12, 0) south-east 12 squares leaves at row 14.
        let last = Coord::new(23, 11);
        assert_eq!(throw(Coord::new(12, 0), &[1, 6, 6]), (mode::CATCH_THROW_IN, 0, last, false));
        let (m, word, ball, out) = throw(Coord::new(20, 0), &[1, 6, 6]);
        assert_eq!((m, word, ball, out), (mode::THROW_IN, Coord::new(25, 5).pack() + 1, Coord::NONE, true));
        // Without a coordinate the ball bounces.
        let mut r = rig(0);
        r.c.pos.g.ball = Coord::new(5, 5);
        let mut e = step(mode::THROW_IN);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut r.c, &mut e, &mut fx), Flow::Repeat);
        assert_eq!((e.p[MODE], r.c.dice.calls), (mode::SCATTER_BALL, 0));
    }

    /// (12-29) ThrowInMechanic.interpretThrowInDirectionRoll throws for a square inside the
    /// pitch ("Unable to determine throwInDirection") after StepCatchScatterThrowIn rolled the
    /// direction D6: the engine step waits without a question. A punt into the crowd reaches it
    /// (StepPuntDirection's TOUCHBACK throws in from the punter's square). One die, then the
    /// wait; no command is taken (no offer is open).
    #[test]
    fn a_throw_in_from_inside_the_pitch_rolls_and_waits() {
        let mut r = rig(0);
        r.c.pos.g.ball_in_play = true;
        let mut e = step(mode::THROW_IN).with(THROW_IN, Coord::new(5, 5).pack() + 1);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut r.c, &mut e, &mut fx), Flow::Continue);
        assert_eq!(r.c.dice.calls, 1);
        let a = Action::new(act::DECLINE_RE_ROLL, 0, 0);
        assert_eq!(command(&mut r.c, &mut e, &a, &mut fx), Flow::Unported);
    }

    /// A kick-off bounce over the half-way line: TOUCHBACK from the bounce, CATCHER_ID (the
    /// player the ball came down on, if any), and TOUCHBACK again from the end of the step.
    #[test]
    fn a_kick_off_bounce_out_of_the_half_is_a_touchback() {
        // Home kicks: the receiving half is columns 13..=25.
        let from = Coord::new(13, 7);
        let seed = (0..64).find(|s| first(*s, from).1.x == 12).unwrap();
        let (_, to) = first(seed, from);
        for with_player in [false, true] {
            let mut r = rig(seed);
            r.c.pos.g.turn_mode = TurnMode::Kickoff;
            r.c.pos.g.ball = from;
            if with_player {
                place(&mut r.c.pos, HOME, to, STANDING | BIT_ACTIVE);
            }
            let (halt, at) = drive(&mut r, step(mode::SCATTER_BALL));
            assert_eq!((halt, at.step), (Halt::Decision, StepId::NoOp));
            let catcher = if with_player { HOME as i32 } else { NO_PLAYER as i32 };
            assert_eq!(
                r.seen,
                [param(ParamKey::Touchback, 1), param(ParamKey::CatcherId, catcher), param(ParamKey::Touchback, 1), None]
            );
            assert_eq!((r.c.pos.g.ball, r.c.pos.g.out_of_bounds), (to, true));
        }
        // Away kicks: the receiving half is columns 0..=12, and a bounce inside it is plain.
        let from = Coord::new(5, 7);
        let mut r = rig(seed);
        r.c.pos.g.turn_mode = TurnMode::Kickoff;
        r.c.pos.g.home_playing = false;
        r.c.pos.g.ball = from;
        let (halt, _) = drive(&mut r, step(mode::SCATTER_BALL));
        assert_eq!(halt, Halt::Decision);
        assert_eq!(r.seen, [param(ParamKey::CatcherId, NO_PLAYER as i32), None, None, None]);
        assert!(!r.c.pos.g.out_of_bounds);
    }

    /// `failed_deflection_conversion_transitions_to_three_square_scatter`'s scatter: three D8
    /// from mid-pitch, then SCATTER_BALL, whose bounce is the fourth.
    #[test]
    fn a_three_square_scatter_is_three_rolls_and_a_bounce() {
        for seed in 0..12 {
            let mut d = SeededDice::new(seed);
            let mut to = Coord::new(12, 7);
            for _ in 0..4 {
                to = to.step(DIRECTIONS[(d.scatter_direction() - 1) as usize], 1);
            }
            let mut r = rig(seed);
            r.c.pos.g.ball = Coord::new(12, 7);
            let (halt, at) = drive(&mut r, step(mode::THREE_SQUARE_SCATTER));
            assert_eq!((halt, at.step), (Halt::Decision, StepId::NoOp));
            assert_eq!(r.c.dice.calls, 4);
            assert_eq!((r.c.pos.g.ball, r.c.pos.g.ball_moving), (to, true));
            assert_eq!(r.seen, [param(ParamKey::CatcherId, NO_PLAYER as i32), None, None, None]);
        }
    }

    /// A three-square scatter that leaves the pitch: the roll that leaves is drawn, the ball
    /// stays on the last square inside, THROW_IN; nothing is published and the ball is not
    /// marked out of bounds.
    #[test]
    fn a_three_square_scatter_off_the_pitch_is_a_throw_in() {
        let from = Coord::new(0, 0);
        let seed = (0..64).find(|s| !first(*s, from).1.is_on_pitch()).unwrap();
        let mut r = rig(seed);
        r.c.pos.g.ball = from;
        let mut e = step(mode::THREE_SQUARE_SCATTER);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut r.c, &mut e, &mut fx), Flow::Repeat);
        assert_eq!((e.p[MODE], e.p[THROW_IN]), (mode::THROW_IN, from.pack() + 1));
        assert!(fx.published(0).is_none());
        assert_eq!(r.c.dice.calls, 1);
        assert_eq!((r.c.pos.g.ball, r.c.pos.g.ball_moving, r.c.pos.g.out_of_bounds), (from, true, false));
    }

    /// A three-square scatter that ends on a player.
    #[test]
    fn a_three_square_scatter_onto_a_player_repeats_into_the_catch() {
        let mut d = SeededDice::new(7);
        let mut to = Coord::new(12, 7);
        for _ in 0..3 {
            to = to.step(DIRECTIONS[(d.scatter_direction() - 1) as usize], 1);
        }
        let mut r = rig(7);
        r.c.pos.g.ball = Coord::new(12, 7);
        place(&mut r.c.pos, AWAY, to, STANDING);
        let mut e = step(mode::THREE_SQUARE_SCATTER);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut r.c, &mut e, &mut fx), Flow::Repeat);
        assert_eq!((e.p[MODE], e.p[CATCHER]), (mode::CATCH_SCATTER, AWAY as i16 + 1));
        assert_eq!(r.c.dice.calls, 3);
    }

    /// The end of the step with a player under the ball: CATCHER_ID names him; an opposing
    /// Quick Bite player with tackle zones next to him and the skill unused pushes the Quick
    /// Bite sequence (`step_catch_scatter_throw_in.rs`: `find_adjacent_opposing_players_with_
    /// property_ext(.., false, true)`, §M 2b(y)).
    #[test]
    fn the_end_names_the_player_under_the_ball() {
        let quick_bite = prop::CAN_ATTACK_OPPONENT_FOR_BALL_AFTER_CATCH;
        // (biter slot, biter state, with the property, the skill used) → the sequence
        for (biter, state, has, used, pushed) in [
            (AWAY, STANDING | BIT_ACTIVE, true, false, true),
            (AWAY, STANDING | BIT_ACTIVE, true, true, false),
            (AWAY, STANDING | BIT_ACTIVE, false, false, false),
            (AWAY, PRONE, true, false, false),
            (AWAY, STANDING | BIT_CONFUSED, true, false, false),
            (HOME + 1, STANDING | BIT_ACTIVE, true, false, false),
        ] {
            let mut r = rig(0);
            r.c.pos.g.ball_in_play = false;
            r.c.pos.g.ball = Coord::new(8, 8);
            place(&mut r.c.pos, HOME, Coord::new(8, 8), PRONE);
            place(&mut r.c.pos, biter, Coord::new(9, 9), state);
            if has {
                // The skill itself, so that marking it used takes the property away.
                let mut skills = crate::state::SkillSet::EMPTY;
                skills.insert(SkillId::QuickBite);
                r.c.pos.players[biter as usize].set_skills(skills);
                assert!(r.c.pos.players[biter as usize].has_prop(quick_bite));
            }
            if used {
                r.c.pos.used[biter as usize].insert(SkillId::QuickBite);
            }
            if pushed {
                let mut fx = Box::new(Fx::new());
                assert_eq!(start(&mut r.c, &mut step(mode::SCATTER_BALL), &mut fx), Flow::Next);
                assert_eq!(fx.published(0), Some(param(ParamKey::CatcherId, HOME as i32).unwrap()));
                assert!(fx.published(1).is_none());
                let ids: Vec<StepId> = fx.pushed().iter().map(|e| e.step).collect();
                assert_eq!(ids, [StepId::QuickBite, StepId::HandleDropPlayerContext, StepId::Apothecary]);
            } else {
                let (halt, _) = drive(&mut r, step(mode::SCATTER_BALL));
                assert_eq!(halt, Halt::Decision);
                assert_eq!(r.seen, [param(ParamKey::CatcherId, HOME as i32), None, None, None]);
            }
        }
    }

    /// `handle_regular_catch` for CATCH_KICKOFF on the newest revision: nobody under the ball,
    /// it bounces (one D8); a player with tackle zones under it catches (unported), as does a
    /// Diving Catch player next to it (the catch choice).
    #[test]
    fn a_kick_off_on_an_empty_square_bounces() {
        let mut r = rig(0);
        r.c.pos.g.ball = Coord::new(5, 5);
        r.c.pos.g.ball_in_play = true;
        r.c.pos.g.ball_moving = true;
        let (halt, _) = drive(&mut r, step(mode::CATCH_KICKOFF));
        assert_eq!(halt, Halt::Decision);
        assert_eq!(r.c.dice.calls, 1);
        assert!(r.c.pos.g.ball.is_adjacent(Coord::new(5, 5)));
        let mut r = rig(0);
        r.c.pos.g.ball = Coord::new(5, 5);
        r.c.pos.g.ball_in_play = true;
        r.c.pos.g.ball_moving = true;
        r.c.pos.board.set_coord(3, Coord::new(5, 5));
        r.c.pos.board.set_state(3, PState(STANDING | BIT_ACTIVE));
        // a player with tackle zones under the ball: the catch roll
        let mut e = step(mode::CATCH_KICKOFF);
        let mut fx = Box::new(Fx::new());
        assert_ne!(start(&mut r.c, &mut e, &mut fx), Flow::Unported);
        assert_eq!((r.c.dice.calls, e.p[CATCHER]), (1, 4));
        // a prone player under the ball: FAILED_CATCH
        r.c.pos.board.set_state(3, PState(PRONE));
        r.c.pos.g.ball_moving = true;
        let mut e = step(mode::CATCH_KICKOFF);
        assert_eq!(start(&mut r.c, &mut e, &mut fx), Flow::Repeat);
        assert_eq!((e.p[MODE], r.c.dice.calls), (mode::FAILED_CATCH, 1));
        // a ball that is not moving: the bounce, with the catcher held until then
        r.c.pos.g.ball_moving = false;
        let mut e = step(mode::CATCH_KICKOFF);
        assert_eq!(start(&mut r.c, &mut e, &mut fx), Flow::Repeat);
        assert_eq!((e.p[MODE], e.p[CATCHER], r.c.dice.calls), (mode::SCATTER_BALL, 4, 1));
    }

    /// `a_missed_bomb_is_caught_without_the_scatter_modifier` (CATCH_BOMB +1, CATCH_MISSED_BOMB
    /// none) and `handle_bomb`: the player under the moving bomb catches it (the bomb at rest,
    /// CATCHER_ID him) or fails (the bomb moving on his square, CATCHER_ID none); an empty
    /// square and a prone player roll nothing and leave the bomb moving. The ball stays.
    #[test]
    fn a_bomb_is_caught_or_left_where_it_lies() {
        let at = Coord::new(10, 7);
        for seed in 0..12 {
            for (m, extra) in [(mode::CATCH_ACCURATE_BOMB, 0), (mode::CATCH_MISSED_BOMB, 0), (mode::CATCH_BOMB, 1)] {
                let roll = SeededDice::new(seed).d6(RollKind::Catch);
                let mut r = rig(seed);
                place(&mut r.c.pos, HOME, at, STANDING);
                r.c.pos.players[HOME as usize].stats[stat::AG] = 3;
                r.c.pos.g.bomb = at;
                r.c.pos.g.bomb_moving = true;
                r.c.pos.g.ball = Coord::new(2, 2);
                let (halt, end) = drive(&mut r, step(m));
                assert_eq!((halt, end.step), (Halt::Decision, StepId::NoOp));
                assert_eq!(r.c.dice.calls, 1);
                let caught = roll >= 3 + extra;
                assert_eq!((r.c.pos.g.bomb, r.c.pos.g.bomb_moving), (at, !caught), "{seed} {m}");
                let catcher = if caught { HOME as i32 } else { NO_PLAYER as i32 };
                assert_eq!(r.seen, [param(ParamKey::CatcherId, catcher), None, None, None]);
                assert_eq!((r.c.pos.g.ball, r.c.pos.g.ball_moving), (Coord::new(2, 2), false));
            }
        }
        for state in [None, Some(PRONE)] {
            let mut r = rig(0);
            if let Some(s) = state {
                place(&mut r.c.pos, HOME, at, s);
            }
            r.c.pos.g.bomb = at;
            let (halt, _) = drive(&mut r, step(mode::CATCH_ACCURATE_BOMB_EMPTY_SQUARE));
            assert_eq!(halt, Halt::Decision);
            assert_eq!(r.c.dice.calls, 0);
            assert!(r.c.pos.g.bomb_moving);
            assert_eq!(r.seen[0], param(ParamKey::CatcherId, NO_PLAYER as i32));
        }
    }

    /// The deflection modes, the punt catch and the throw-in are unported, before anything
    /// changes.
    #[test]
    fn the_other_modes_are_unported() {
        for m in 1..MODE_NAMES.len() as i16 {
            if is_bomb_mode(m) {
                continue;
            }
            if matches!(
                m,
                mode::SCATTER_BALL
                    | mode::THREE_SQUARE_SCATTER
                    | mode::CATCH_KICKOFF
                    | mode::CATCH_ACCURATE_PASS
                    | mode::CATCH_ACCURATE_PASS_EMPTY_SQUARE
                    | mode::CATCH_HAND_OFF
                    | mode::CATCH_MISSED_PASS
                    | mode::CATCH_PUNT
                    | mode::CATCH_SCATTER
                    | mode::CATCH_THROW_IN
                    | mode::FAILED_CATCH
                    | mode::FAILED_PICK_UP
                    | mode::THROW_IN
            ) {
                continue;
            }
            let mut r = rig(0);
            r.c.pos.g.ball = Coord::new(5, 5);
            let (halt, at) = drive(&mut r, step(m));
            assert_eq!(halt, Halt::Unported(StepId::CatchScatterThrowIn), "{m}");
            // The payload is untouched (the step only noted that it has run).
            assert_eq!((at.p, at.phase), (step(m).p, PH_RUN));
            assert_eq!((r.c.dice.calls, r.n, r.c.pos.g.ball_moving), (0, 0, false));
        }
        // A ball in play that is nowhere.
        let mut r = rig(0);
        assert_eq!(drive(&mut r, step(mode::SCATTER_BALL)).0, Halt::Unported(StepId::CatchScatterThrowIn));
        assert_eq!(r.c.dice.calls, 0);
    }

    /// `mode_parameter_accepted`, `throw_in_coordinate_parameter_accepted` and the rest of
    /// `set_parameter` / `consumes_parameter`.
    #[test]
    fn the_parameters_are_stored_and_consumed_as_in_the_engine() {
        let give = |e: &mut Entry, key, v| set_param(e, &Param { key, v });
        let mut e = Entry::new(StepId::CatchScatterThrowIn);
        // The parameter carries the engine discriminant (SCATTER_BALL = 17).
        assert_eq!(give(&mut e, ParamKey::CatchScatterThrowInMode, 17), Recv::Consumed);
        assert_eq!(e.p[MODE], mode::SCATTER_BALL);
        assert_eq!(give(&mut e, ParamKey::CatchScatterThrowInModeCleared, 0), Recv::Pass);
        assert_eq!(e, Entry::new(StepId::CatchScatterThrowIn));
        assert_eq!(give(&mut e, ParamKey::KickoffBounds, 1), Recv::Pass);
        assert_eq!(give(&mut e, ParamKey::CatcherId, 3), Recv::Pass);
        assert_eq!(give(&mut e, ParamKey::Touchback, 1), Recv::Pass);
        assert_eq!(e, Entry::new(StepId::CatchScatterThrowIn));
        assert_eq!(give(&mut e, ParamKey::UsingModifyingSkill, 1), Recv::Pass);
        assert_eq!(e.p[USING_MODIFYING_SKILL], UMS);
        // (class a) False, which no bb2025 step publishes, is ignored.
        assert_eq!(give(&mut e, ParamKey::UsingModifyingSkill, 0), Recv::Pass);
        assert_eq!(e.p[USING_MODIFYING_SKILL], UMS);
        assert_eq!(give(&mut e, ParamKey::ThrowInCoordinate, Coord::new(0, 5).pack() as i32), Recv::Consumed);
        assert_eq!(e.p[THROW_IN], Coord::new(0, 5).pack() + 1);
        assert_eq!(give(&mut e, ParamKey::ThrowInCoordinate, Coord::new(-1, 5).pack() as i32), Recv::Unknown);
    }
}
