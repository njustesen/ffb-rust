//! `StepApothecary`: `ffb-engine/src/step/bb2025/shared/step_apothecary.rs`.
//!
//! Ported (`execute_step` and `handle_command` for `Action::UseApothecary`):
//!
//! - no injury result: the next step, nothing changes;
//! - the parameters the step stores while it waits on the stack;
//! - a result the fast core made (`injury::Injury`):
//!   - the pre-regeneration block for a player without Regeneration (it only marks the result
//!     as past regeneration);
//!   - DO_REQUEST with an apothecary or plague doctor left: the prompt (WAIT_FOR_APOTHECARY_USE);
//!     without one the request counts as declined;
//!   - the answer: not used (DO_NOT_USE_APOTHECARY) or used (USE_APOTHECARY, `roll_apothecary`):
//!     the team's apothecary is spent; a KNOCKED OUT becomes STUNNED and a BADLY HURT a
//!     RESERVE; a SERIOUS INJURY or RIP rolls the casualty again (**D16, D6**): BADLY HURT is a
//!     RESERVE, anything else is put to the coach next to the first result (the second prompt),
//!     and his answer picks one of the two;
//!   - `InjuryResult::apply_to` (`injury::apply`) and the tail of the step: Getting Even (a
//!     SERIOUS INJURY by an attacker whose position has keywords the defender can get even
//!     with and does not hate yet: one keyword pushes its GETTING_EVEN step, several are put
//!     to the defender's coach (WAIT_FOR_GETTING_EVEN) and `Action::KeywordSelection` with one
//!     keyword pushes the step); the raised player (`handle_rip_raise`: a RIP when the other
//!     team can raise, `can_raise_dead` / `can_raise_infected_players_in`): one raise position
//!     raises at once, several are put to the raising team's coach (SELECT_POSITION, RAISE_DEAD:
//!     [`PH_RAISE_ASKED`]) and `Action::PositionSelection` raises the chosen one
//!     (`raise_player`: the candidates are `Players::raise`); Pump Up the Crowd's team re-roll
//!     (`pump_up`, 12-26);
//!   - the Bretonnian Pastries for a knock-out (12-26): offered in the apothecary dialog
//!     (WAIT_FOR_APOTHECARY_USE) or on their own (WAIT_FOR_PASTRIES_USE: no apothecary left, or
//!     none asked), the pastries answer ([`pastries_answer`]), the decline of the offer alone.
//!
//! Unported (`Flow::Unported` at that branch):
//!
//! - a poisoned player (the flags belong to steps that are not ported);
//! - a failed Regeneration roll (the roll itself is ported: one **D6**, 4 or more makes the
//!   casualty a RESERVE in his box and no apothecary is asked) when a re-roll could be offered
//!   by two single-die skills, or the offer is not decided here (Pro is never listed:
//!   REGENERATION is a passive re-roll action at the newest revision). (The offer of the
//!   team re-roll and of one unused single-die skill is ported: the step waits before the
//!   regeneration mark, `failed_regeneration_asks`; declined, it goes on; used, the source is
//!   spent and a fresh die rolled; the skill answer, CLIENT_USE_SKILL, is the accept naming the
//!   skill or the decline. The offer of the
//!   team's REGENERATION inducement, which comes first, is ported: WAIT_FOR_IGOR_USE, answered
//!   by `igor_answer`, the Mortuary Assistant's and the Plague Doctor's uses held as
//!   `TurnData::mortuary_left` / `plague_regen_left`.)
//! - a result `injury::apply` does not hold (a partner property in play when a player goes
//!   to a box, a stun of the other team in a bomb turn);
//! - the tail: a keyword answer with several keywords; (m37 r17, debug-asserted, refused at
//!   entry) Getting Even with a keyword that is not held (`keyword::UNHELD`) and a raise whose
//!   candidates the table does not hold (`Raise::held`); a raise slot that is not free;
//! - any other command than `Action::UseApothecary` for the injured player while the step waits
//!   (several keywords, an acknowledge of the pastries, a skill answer naming no single-die
//!   re-roll skill), any answer but a held position at the RAISE_DEAD
//!   prompt, and a result of another kind (`Recv::Unknown`).
//!
//! The result is stored when its mode is the step's (not consumed).
//!
//! Payload (a fresh entry is all zeros, which is the engine step's `new()`): the apothecary
//! mode (discriminant + 1, 0 = none); the injury result in two words (`Injury::words`, 0 =
//! none); and the state word: what the step changes of the result's apothecary status and
//! regeneration mark, the apothecary type of the answer, and the second casualty result while
//! the coach chooses. `showReport` (default true) is kept in `Entry::phase` as a "differs from
//! the default" bit, next to the two poisoned flags the engine's JSON does not write.
//!
//! The engine keeps the two results of the choice prompt outside its JSON
//! (`apothecary_choice_pending`); its open dialog (DialogApothecaryChoiceParameter) shows the
//! second result as `playerStateNew`, from which the bridge loads [`ST_NEW`] (m33).

use crate::board::{is_home_slot, Slot, NO_SLOT, TEAM_SLOTS};
use crate::dice::{Dice, RollKind};
use crate::enums::{ApothecaryMode, ParamKey, PlayerAction};
use crate::injury::{
    apply, casualty_modifier, is_zapped, kind, knockout_reserve_on_offer, put_into_box, regenerate, team_has_apothecary, Injury,
};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::prop;
use crate::pstate::{PState, BADLY_HURT, KNOCKED_OUT, MISSING, RESERVE, RIP, SERIOUS_INJURY, STUNNED};
use crate::reroll::{has_unused_skill_with, team_offer_any, Offer};
use crate::rules::{act, Action, Ctx};
use crate::stack::Entry;
use crate::state::{ind, keyword, opt, stat, Position};
use crate::steps::steady_footing::APOTHECARY_MODE_NAMES;
use crate::steps::{Field, FieldKind};

/// `ApothecaryMode as i16 + 1`; 0 = none.
pub const APOTHECARY_MODE: usize = 0;
/// The injury result taken (`Injury::words`, two words; 0 = none).
pub const RESULT: usize = 1;
/// The state word: [`ST_STATUS`], [`ST_PASSED`], [`ST_TYPE`], [`ST_NEW`].
pub const STATE: usize = 3;

/// Bits 0 to 2: the result's apothecary status where the step changed it (one of [`status`]).
pub const ST_STATUS: i16 = 7;
/// Bit 3: `InjuryResult::pre_regeneration` is false.
pub const ST_PASSED: i16 = 1 << 3;
/// Bits 4 and 5: `apothecaryType` + 1 (one of [`apo`]); 0 = none.
pub const ST_TYPE_SHIFT: u8 = 4;
pub const ST_TYPE: i16 = 3 << ST_TYPE_SHIFT;
/// Bits 6 to 8: the second casualty result of the choice prompt (1 SERIOUS INJURY, 2 RIP);
/// 0 = no choice is open.
pub const ST_NEW_SHIFT: u8 = 6;
pub const ST_NEW: i16 = 7 << ST_NEW_SHIFT;

/// `ApothecaryStatus` as the state word holds it.
pub mod status {
    /// As `handle_injury` left it: DO_REQUEST when the result asks for the apothecary
    /// (`Injury::request`), else NO_APOTHECARY.
    pub const FRESH: i16 = 0;
    pub const WAIT_FOR_APOTHECARY_USE: i16 = 1;
    pub const USE_APOTHECARY: i16 = 2;
    pub const DO_NOT_USE_APOTHECARY: i16 = 3;
    pub const RESULT_CHOICE: i16 = 4;
    /// The coach of the injured player chooses the keyword to get even with.
    pub const WAIT_FOR_GETTING_EVEN: i16 = 5;
    /// After a failed Regeneration roll the team's REGENERATION inducement is offered
    /// (`regeneration_inducement_type`: the Mortuary Assistant, else the Plague Doctor).
    pub const WAIT_FOR_IGOR_USE: i16 = 6;
    /// The Bretonnian Pastries offered on their own for a knock-out (12-26).
    pub const WAIT_FOR_PASTRIES_USE: i16 = 7;
    /// USE_PASTRIES and DO_NOT_USE_PASTRIES are held as [`RESULT_CHOICE`] and
    /// [`DO_NOT_USE_APOTHECARY`] with `Injury::request` clear (a result whose status the step
    /// changed is otherwise held with the request bit set): the engine step treats each like its
    /// twin (the result applied), but for its report.
    pub const USE_PASTRIES: i16 = RESULT_CHOICE;
    pub const DO_NOT_USE_PASTRIES: i16 = DO_NOT_USE_APOTHECARY;
}

/// `ApothecaryType` + 1.
pub mod apo {
    pub const TEAM: i16 = 1;
    pub const WANDERING: i16 = 2;
    pub const PLAGUE: i16 = 3;
}

/// `ApothecaryType::name` in the order of [`apo`].
pub const APOTHECARY_TYPE_NAMES: &[&str] = &["TEAM", "WANDERING", "PLAGUE"];

/// `Entry::phase`: `showReport` is false.
pub const PH_HIDE_REPORT: u8 = 1 << 0;
/// `Entry::phase`: `defender_poisoned`.
pub const PH_DEFENDER_POISONED: u8 = 1 << 1;
/// `Entry::phase`: `attacker_poisoned`.
pub const PH_ATTACKER_POISONED: u8 = 1 << 2;
/// `Entry::phase`: the step waits at the RAISE_DEAD position prompt (`handle_rip_raise` with
/// several raise positions). The engine keeps no field for it (its JSON shows the result as it
/// is); the bridge does not load a step waiting there.
pub const PH_RAISE_ASKED: u8 = 1 << 3;

/// `showReport` is a known key whose value no payload word takes: it is listed first on the
/// word the next field overwrites (`FieldKind::NonEmpty` loads 0 for it). `injuryResult` fills
/// the two result words and the status and regeneration bits of the state word.
pub const FIELDS: &[Field] = &[
    Field::new("showReport", APOTHECARY_MODE, FieldKind::NonEmpty, 0),
    Field::new("apothecaryMode", APOTHECARY_MODE, FieldKind::Names(APOTHECARY_MODE_NAMES), 0),
    Field::new("injuryResult", RESULT, FieldKind::Injury, 0),
    Field::new("apothecaryType", STATE, FieldKind::Names(APOTHECARY_TYPE_NAMES), 0).plus_one().packed(ST_TYPE_SHIFT, 2),
];
pub const UNSET: &[&str] = &[];

fn mode_is(e: &Entry, mode: ApothecaryMode) -> bool {
    e.p[APOTHECARY_MODE] == mode as i16 + 1
}

fn set_bit(e: &mut Entry, bit: u8, on: bool) {
    if on {
        e.phase |= bit;
    } else {
        e.phase &= !bit;
    }
}

pub fn result(e: &Entry) -> Option<Injury> {
    Injury::of_words(e.p[RESULT], e.p[RESULT + 1])
}

fn set_result(e: &mut Entry, injury: Injury) {
    let w = injury.words();
    e.p[RESULT] = w[0];
    e.p[RESULT + 1] = w[1];
}

fn set_status(e: &mut Entry, s: i16) {
    e.p[STATE] = e.p[STATE] & !ST_STATUS | s;
}

/// The second casualty result as the state word holds it, and back.
pub const fn new_code(base: u32) -> i16 {
    match base {
        SERIOUS_INJURY => 1,
        RIP => 2,
        _ => 0,
    }
}

/// `ApothecaryMechanic::apothecary_types` (bb2025), the first type: what the answer uses when
/// it names none (`dialog_apothecary_type`); TEAM when the list is empty.
fn first_type(pos: &Position, home: bool) -> i16 {
    let t = &pos.turn[!home as usize];
    if t.apothecaries > t.wandering_apothecaries {
        apo::TEAM
    } else if t.wandering_apothecaries > 0 {
        apo::WANDERING
    } else if t.plague_doctors > 0 {
        apo::PLAGUE
    } else {
        apo::TEAM
    }
}

/// The value of `ParamKey::InjuryResultShared`: the result (`Injury::pack`, 27 bits) and above
/// it the status and regeneration bits of the state word (4 bits, up to bit 30).
const SHARED_STATE_SHIFT: u8 = 27;

/// The engine's holders of one published result hold one object: after each execution of the
/// running step the driver writes its result into every stack step that holds the same one
/// (`DriverStepStack::sync_injury_result`, by `uid`). Here: the step publishes its result as
/// it stands (the injury, the apothecary status, the regeneration mark), and the Apothecary
/// entries of the same mode that hold a result take it ([`set_param`]).
///
/// Why "same mode and holds a result, down to the first EndBlocking" is "same `uid`": a step
/// takes every INJURY_RESULT of its mode that reaches it, the newest over the older, and
/// nothing but `StepEndBlocking` consumes that parameter. The running step was on the stack
/// when its result was published, so every Apothecary entry of its mode that was on the stack
/// then, with no EndBlocking between, took the same result, and any later result of the mode
/// that reached such an entry reached the running step too. An entry pushed later holds none.
/// An entry below an EndBlocking that lies under the running step never saw the result.
fn share(e: &Entry, fx: &mut Fx) {
    if let Some(injury) = result(e) {
        let bits = (e.p[STATE] & (ST_STATUS | ST_PASSED)) as i32;
        fx.publish(ParamKey::InjuryResultShared, injury.pack() | bits << SHARED_STATE_SHIFT);
    }
}

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    execute(ctx, e, fx)
}

/// `handle_command`: the answer to the apothecary prompt, or to the choice between the two
/// casualty results (`use` picks the second).
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    let Some(mut injury) = result(e) else { return Flow::Unported };
    if e.phase & PH_RAISE_ASKED != 0 || a.kind == act::POSITION_SELECTION {
        // CLIENT_POSITION_SELECTION at the RAISE_DEAD prompt: the dead player raised as the
        // chosen position, and the next step. (The engine takes the position from the command
        // and the team from the dead player; held here: the raising team named, one of its
        // candidates.) Any other answer at this prompt is unported.
        let t = is_home_slot(injury.defender) as usize;
        let n = ctx.pos.players.raise().n[t] as i16;
        if a.kind != act::POSITION_SELECTION
            || e.phase & PH_RAISE_ASKED == 0
            || a.b != (t == 0) as i16
            || !(0..n).contains(&a.a)
            || !raise_player(&mut ctx.pos, &mut ctx.dice, t, a.a as usize)
        {
            return Flow::Unported;
        }
        e.phase &= !PH_RAISE_ASKED;
        if D::RECORDS {
            crate::report::hide_dialog(&mut ctx.dice);
        }
        share(e, fx);
        e.p[RESULT] = 0;
        e.p[RESULT + 1] = 0;
        e.p[STATE] = 0;
        return Flow::Next;
    }
    if a.kind == act::KEYWORD_SELECTION {
        // CLIENT_KEYWORD_SELECTION while WAIT_FOR_GETTING_EVEN: one GETTING_EVEN step for the
        // chosen keyword, and the next step. (The engine takes the player and any keywords
        // from the command unchecked; held here: the injured player and one keyword.)
        if e.p[STATE] & ST_STATUS != status::WAIT_FOR_GETTING_EVEN
            || a.a != injury.defender as i16
            || a.b < 0
            || a.b as usize >= keyword::COUNT
        {
            return Flow::Unported;
        }
        if D::RECORDS {
            crate::report::hide_dialog(&mut ctx.dice);
        }
        fx.push(&[super::getting_even::entry(injury.defender, a.b as u8)]);
        share(e, fx);
        e.p[RESULT] = 0;
        e.p[RESULT + 1] = 0;
        e.p[STATE] = 0;
        return Flow::Next;
    }
    if matches!(a.kind, act::USE_INDUCEMENT | act::ACKNOWLEDGE) {
        if e.p[STATE] & ST_STATUS != status::WAIT_FOR_IGOR_USE && a.kind == act::USE_INDUCEMENT && waits_for_knockout_reserve(e, injury) {
            return pastries_answer(ctx, e, a, injury, fx);
        }
        return igor_answer(ctx, e, a, injury, fx);
    }
    // CLIENT_USE_SKILL with a single-die re-roll skill at the regeneration re-roll prompt
    // (REGENERATION_RE_ROLL_SOURCES): used, the re-roll accepted with that skill as the
    // command's source; declined, the regeneration passes as on a declined re-roll.
    if a.kind == act::USE_SKILL {
        let single = a.b >= 0
            && (a.b as usize) < crate::enums::SkillId::COUNT
            && crate::props::skill_props(crate::enums::SkillId::from_u8(a.b as u8)).has(prop::CAN_REROLL_SINGLE_DIE_ONCE_PER_PERIOD);
        if !single {
            return Flow::Unported;
        }
        if a.a == 0 {
            return command(ctx, e, &Action::new(act::DECLINE_RE_ROLL, 0, 0), fx);
        }
        ctx.pos.g.named_re_roll = crate::reroll::named::skill(crate::enums::SkillId::from_u8(a.b as u8));
        let flow = command(ctx, e, &Action::new(act::USE_RE_ROLL, 0, 0), fx);
        ctx.pos.g.named_re_roll = crate::reroll::named::NONE;
        return flow;
    }
    if a.kind == act::USE_RE_ROLL {
        // The re-roll of a failed Regeneration, accepted (CLIENT_USE_RE_ROLL with
        // `regen_reroll_pending`; REGENERATION_RE_ROLL_SOURCES: any source the command names
        // is spent, else the team re-roll, `use_reroll`): a fresh Regeneration die, 4 or more
        // saves the player as the first roll does. Either way the mark is set and the step
        // runs on.
        if e.p[STATE] & (ST_PASSED | ST_STATUS) != status::FRESH
            || !injury.is_casualty()
            || !ctx.pos.players[injury.defender as usize].has_prop(prop::CAN_ROLL_TO_SAVE_FROM_INJURY)
        {
            return Flow::Unported;
        }
        let before = *e;
        match crate::reroll::use_team(&mut ctx.pos, &mut ctx.dice, injury.defender) {
            None => return Flow::Unported,
            Some(false) => {}
            Some(true) => {
                if regeneration_roll(ctx, injury.defender, true) {
                    if regenerate(&mut ctx.pos, &mut ctx.dice, injury.defender).is_err() {
                        return Flow::Unported;
                    }
                    record_rolled(&mut ctx.dice, injury);
                    injury.base = RESERVE;
                    injury.request = true;
                    set_result(e, injury);
                    set_status(e, status::RESULT_CHOICE);
                }
            }
        }
        e.p[STATE] |= ST_PASSED;
        let flow = execute(ctx, e, fx);
        if flow == Flow::Unported {
            *e = before;
        }
        return flow;
    }
    if a.kind == act::DECLINE_RE_ROLL {
        // The re-roll of a failed Regeneration, declined (`regen_reroll_pending`): the step
        // waits before the regeneration mark only there (the inducement offer has the status
        // WAIT_FOR_IGOR_USE, which is not held). The mark is set and the step runs on.
        if e.p[STATE] & (ST_PASSED | ST_STATUS) != status::FRESH
            || !injury.is_casualty()
            || !ctx.pos.players[injury.defender as usize].has_prop(prop::CAN_ROLL_TO_SAVE_FROM_INJURY)
        {
            return Flow::Unported;
        }
        let before = *e;
        e.p[STATE] |= ST_PASSED;
        let flow = execute(ctx, e, fx);
        if flow == Flow::Unported {
            *e = before;
        }
        return flow;
    }
    if a.kind != act::USE_APOTHECARY || a.a != injury.defender as i16 {
        return Flow::Unported;
    }
    if e.p[STATE] & ST_STATUS == status::WAIT_FOR_PASTRIES_USE {
        // Only the pastries were offered: the answer can only decline them (DO_NOT_USE_PASTRIES,
        // the knock-out applied); an accepting one leaves the dialog up.
        if a.b & 1 != 0 {
            return Flow::Continue;
        }
        injury.request = false;
        set_result(e, injury);
        set_status(e, status::DO_NOT_USE_PASTRIES);
        return execute(ctx, e, fx);
    }
    if e.p[STATE] & ST_STATUS != status::WAIT_FOR_APOTHECARY_USE {
        return Flow::Unported;
    }
    let use_it = a.b & 1 != 0;
    let pending = (e.p[STATE] & ST_NEW) >> ST_NEW_SHIFT;
    if pending != 0 {
        // `handle_apothecary_choice` with the second result (never BADLY HURT) or the first.
        if use_it {
            injury.base = if pending == 2 { RIP } else { SERIOUS_INJURY };
            // (F17.2 W2) The second result's serious injury is the one applied (host carry).
            if D::RECORDS {
                ctx.dice.report(crate::report::Rep::Res(crate::report::Res::ApothecarySecond { slot: injury.defender }));
            }
        }
        if injury.base == BADLY_HURT {
            injury.base = RESERVE;
        }
        set_result(e, injury);
        e.p[STATE] &= !ST_NEW;
        set_status(e, status::RESULT_CHOICE);
    } else {
        // The type the command names, else the first the dialog offered.
        let named = a.b >> 1;
        let ty = if named != 0 { named } else { first_type(&ctx.pos, is_home_slot(injury.defender)) };
        e.p[STATE] = e.p[STATE] & !ST_TYPE | ty << ST_TYPE_SHIFT;
        set_status(e, if use_it { status::USE_APOTHECARY } else { status::DO_NOT_USE_APOTHECARY });
    }
    execute(ctx, e, fx)
}

fn execute<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let Some(mut injury) = result(e) else { return Flow::Next };
    if D::RECORDS {
        crate::report::hide_dialog(&mut ctx.dice);
    }
    // (F17.2 W2) The state the injury rolled, before this call heals or regenerates it (a result
    // the coach chose on an earlier call is a casualty either way: the second roll follows an
    // apothecary used on a SERIOUS INJURY or a RIP).
    let rolled = injury.base;
    // (m37 r7, class a) The poisoned flags are never set in bb2025: the engine's bb2025
    // StepDropFallingPlayers keeps `defender_poisoned` false (it comes from PilingOn's Weeping
    // Dagger roll, and bb2025 has no Piling On), nothing else publishes them, and no fast-core
    // step publishes either.
    if e.phase & (PH_DEFENDER_POISONED | PH_ATTACKER_POISONED) != 0 {
        #[cfg(not(test))]
        debug_assert!(false, "Apothecary: a poisoned flag in bb2025");
        return Flow::Unported;
    }
    let defender = injury.defender;
    let home = is_home_slot(defender);
    // Reached only from an entry loaded at the inducement offer (or the pastries' offer) and
    // started: a waiting entry gets its answer (`command`), never a start.
    if matches!(e.p[STATE] & ST_STATUS, status::WAIT_FOR_IGOR_USE | status::WAIT_FOR_PASTRIES_USE) {
        debug_assert!(false, "a waiting Apothecary entry started");
        return Flow::Unported;
    }
    // The pre-regeneration block, for the kinds that can use the apothecary (all but the eaten
    // player and the Saboteur, `can_use_apo` false: no Regeneration roll).
    if e.p[STATE] & ST_PASSED == 0 {
        // The injury reported before its regeneration (skip CAS), `already_reported` reset so
        // the report after it is made too.
        report_injury(ctx, injury, true, true);
        if injury.is_casualty()
            && injury.kind != kind::EAT_PLAYER
            && injury.kind != kind::SABOTEUR
            && ctx.pos.players[defender as usize].has_prop(prop::CAN_ROLL_TO_SAVE_FROM_INJURY)
        {
            // `handle_regeneration_with_state`: one D6, 4 or more saves the player.
            if regeneration_roll(ctx, defender, false) {
                if regenerate(&mut ctx.pos, &mut ctx.dice, defender).is_err() {
                    debug_assert!(false, "Two for One is refused at entry (entry::class_c)");
                    return Flow::Unported;
                }
                injury.base = RESERVE;
                // RESULT_CHOICE replaces the status `Injury::request` stands for (DO_REQUEST
                // or NO_APOTHECARY); a result whose status the step changed is held with the
                // bit set, as the other statuses of the state word are.
                injury.request = true;
                set_result(e, injury);
                set_status(e, status::RESULT_CHOICE);
            } else if regeneration_inducement(&ctx.pos, home) != 0 {
                // The team's REGENERATION inducement is offered first (WAIT_FOR_IGOR_USE); the
                // answer is `igor_answer`. A result whose status the step changed is held with
                // the request bit set.
                injury.request = true;
                set_result(e, injury);
                set_status(e, status::WAIT_FOR_IGOR_USE);
                share(e, fx);
                // The engine sets the dialog parameter alone (no dialog id, no count).
                if D::RECORDS {
                    crate::report::dialog_op(&mut ctx.dice, crate::report::dlg_op::SET_PARAMETER, true);
                }
                return Flow::Continue;
            } else if !failed_regeneration_passes(&ctx.pos, defender) {
                // The re-roll prompt for the team re-roll alone: the step waits before the
                // regeneration mark. Anything else (the inducement, a skill, Pro, an offer not
                // decided here) is unported.
                if failed_regeneration_asks(&ctx.pos, defender) {
                    if D::RECORDS {
                        crate::report::show_re_roll_dialog(&mut ctx.dice, &ctx.pos, defender);
                    }
                    return Flow::Continue;
                }
                // (a, m37 r9) Not passing means the inducement (offered above), a single-die
                // skill or an `Asked` team offer, and `failed_regeneration_asks` answers true for
                // the last two: `reroll::unused_single_die_skill` is never `Err` (no player
                // holds Halfling Luck and Thinking Man's Troll) and `team_offer_any` never
                // answers `Unknown` (since m37). The REGENERATION bit is held only with a use
                // left (`igor_answer` clears it with the last; the bridge enters no other), so
                // `regeneration_inducement` above took it. (The unit test builds the bit
                // without a use: no assertion there.)
                #[cfg(not(test))]
                debug_assert!(false, "Apothecary: a failed Regeneration offer not decided");
                return Flow::Unported;
            }
        }
        e.p[STATE] |= ST_PASSED;
    }
    let held = e.p[STATE] & ST_STATUS;
    // `showReport`: the report of DO_REQUEST (with an apothecary or plague doctor left; without,
    // the request counts as declined and is not reported) and of NO_APOTHECARY.
    if D::RECORDS && held == status::FRESH && e.phase & PH_HIDE_REPORT == 0 {
        let t = &ctx.pos.turn[!home as usize];
        if !injury.request || t.apothecaries + t.plague_doctors > 0 {
            report_injury(ctx, injury, false, false);
        }
    }
    if held == status::FRESH && injury.request {
        let t = &ctx.pos.turn[!home as usize];
        if t.apothecaries + t.plague_doctors <= 0 {
            // Counts as declined (its `ReportApothecaryRoll` of no roll); a knock-out is offered
            // the Bretonnian Pastries on their own (`offer_knockout_reserve`).
            set_status(e, status::DO_NOT_USE_APOTHECARY);
            report_not_used(ctx, defender);
            if knockout_reserve_on_offer(&ctx.pos, injury) {
                set_status(e, status::WAIT_FOR_PASTRIES_USE);
                share(e, fx);
                if D::RECORDS {
                    crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::USE_APOTHECARY, true);
                }
                return Flow::Continue;
            }
        } else {
            // The dialog (with the pastries for a knock-out, `knockoutReserveInducement`).
            set_status(e, status::WAIT_FOR_APOTHECARY_USE);
            share(e, fx);
            if D::RECORDS {
                crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::USE_APOTHECARY, true);
            }
            return Flow::Continue;
        }
    } else if held == status::FRESH && knockout_reserve_on_offer(&ctx.pos, injury) {
        // NO_APOTHECARY: the pastries on their own for a knock-out.
        injury.request = true;
        set_result(e, injury);
        set_status(e, status::WAIT_FOR_PASTRIES_USE);
        share(e, fx);
        if D::RECORDS {
            crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::USE_APOTHECARY, true);
        }
        return Flow::Continue;
    } else if held == status::WAIT_FOR_APOTHECARY_USE {
        // Reached only from an entry loaded in this state and started (see above).
        debug_assert!(false, "a waiting Apothecary entry started");
        return Flow::Unported;
    } else if held == status::USE_APOTHECARY {
        // `roll_apothecary`. `use_apo`: a Plague Doctor also spends his inducement.
        let ty = (e.p[STATE] & ST_TYPE) >> ST_TYPE_SHIFT;
        // `command` sets the type with USE_APOTHECARY (the named one, else `first_type`).
        if ty == 0 {
            debug_assert!(false, "USE_APOTHECARY without a type");
            return Flow::Unported;
        }
        let t = &mut ctx.pos.turn[!home as usize];
        if ty == apo::PLAGUE {
            // `TurnData::use_apothecary(PLAGUE)` and the Plague Doctor's use
            // (`use_inducement_in_set` of the REGENERATION + APOTHECARY_JOURNEYMEN type with a
            // use left: "plagueDoctor", the only one the conversion lets in).
            if t.plague_doctors > 0 {
                t.plague_doctors -= 1;
            }
            if t.plague_regen_left > 0 {
                t.plague_regen_left -= 1;
                if t.mortuary_left <= 0 && t.plague_regen_left <= 0 {
                    t.inducements &= !ind::REGENERATION;
                }
                if D::RECORDS {
                    // (F17.2 W2) The Plague Doctor's use in the team's set.
                    crate::report::inducement(&mut ctx.dice, home, crate::state::ity::PLAGUE_DOCTOR, crate::report::ind_op::USE, 1, 0);
                }
            }
        } else {
            if (t.apothecaries <= t.wandering_apothecaries || ty == apo::WANDERING) && t.wandering_apothecaries > 0 {
                t.wandering_apothecaries -= 1;
            }
            if t.apothecaries > 0 {
                t.apothecaries -= 1;
            }
        }
        let first = injury.base;
        if first != BADLY_HURT && first != KNOCKED_OUT {
            // The casualty again, on a new context: the same modifiers of the player.
            let d16 = ctx.dice.die(16, RollKind::Casualty);
            let lasting = ctx.dice.d6(RollKind::Casualty);
            let total = d16 + casualty_modifier(&ctx.pos.players[defender as usize]);
            if D::RECORDS {
                report_apothecary_roll(ctx, defender, d16, lasting);
            }
            if total >= 9 {
                // Not BADLY HURT: the coach chooses between the two.
                let second = if total >= 15 { RIP } else { SERIOUS_INJURY };
                e.p[STATE] = e.p[STATE] & !ST_NEW | new_code(second) << ST_NEW_SHIFT;
                set_status(e, status::WAIT_FOR_APOTHECARY_USE);
                share(e, fx);
                if D::RECORDS {
                    crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::APOTHECARY_CHOICE, true);
                }
                return Flow::Continue;
            }
        }
        // Healed: a knock-out is a stun, anything else a reserve; a player in the crowd
        // or down a trap door (`can_apo_ko_into_stun` is false for the crowd and trap door types)
        // is a reserve either way.
        let ko_into_stun = !matches!(injury.kind, kind::CROWD_PUSH | kind::TRAP_DOOR_FALL);
        injury.base = if first == KNOCKED_OUT && ko_into_stun { STUNNED } else { RESERVE };
        if D::RECORDS {
            ctx.dice.report(crate::report::Rep::ApothecaryChoice { slot: defender, state: injury.base });
        }
        set_result(e, injury);
        set_status(e, status::RESULT_CHOICE);
    } else if held == status::DO_NOT_USE_APOTHECARY && injury.request {
        // DO_NOT_USE_APOTHECARY (not the pastries' twin): `ReportApothecaryRoll` of no roll.
        report_not_used(ctx, defender);
    }
    // DO_NOT_USE_APOTHECARY, RESULT_CHOICE and the statuses above that go on:
    // `InjuryResult::apply_to`.
    if D::RECORDS {
        // (F17.2 W2) The result's player and team results, for the host carry; the send-to-box
        // turn is the acting team's (`send_to_box_turn_data`: the bombardier's in a bomb turn).
        let pos = &ctx.pos;
        let team = if crate::injury::is_bomb_turn(pos.g.turn_mode) && pos.g.original_bombardier != NO_SLOT {
            !is_home_slot(pos.g.original_bombardier)
        } else {
            !pos.g.home_playing
        };
        let choice = e.p[STATE] & ST_STATUS == status::RESULT_CHOICE;
        let (turn, half) = (pos.turn[team as usize].turn_nr, pos.g.half);
        ctx.dice.report(crate::report::Rep::Res(crate::report::Res::Injury { injury, rolled, choice, turn, half, multi: false }));
    }
    if apply(&mut ctx.pos, &mut ctx.dice, injury).is_err() {
        debug_assert!(false, "Two for One is refused at entry (entry::class_c)");
        return Flow::Unported;
    }
    // `handle_pump_up` (12-26): it reads and writes nothing the tail's choices read, so it runs
    // here, before them (the engine runs it after the raise, before the step waits for any
    // choice).
    let tail_kind = tail(&ctx.pos, injury);
    let pumped = !matches!(tail_kind, Tail::Unheld) && pump_up(&mut ctx.pos, injury);
    // (F17.1) `ReportPumpUpTheCrowdReRoll(attacker)`: after the raise (`handle_rip_raise` runs
    // first; a raise of one position reports there), so here unless that raise follows.
    let raise_now = matches!(tail_kind, Tail::Raise(t) if ctx.pos.players.raise().n[t] == 1);
    if D::RECORDS && pumped && !raise_now {
        ctx.dice.report(crate::report::Rep::PumpUpTheCrowdReRoll { attacker: injury.attacker });
    }
    match tail_kind {
        Tail::Unheld => {
            // (m37 r15, class c) Both causes are refused at entry (entry::class_c): a team of 32
            // that can raise (`entry::raise_unheld`, a stated limit) and a keyword that is not
            // held (`keyword::UNHELD` in Getting Even's keywords, `player_gate`).
            debug_assert!(false, "a team of 32 that can raise and an unheld keyword are refused at entry (entry::class_c)");
            return Flow::Unported;
        }
        Tail::Nothing => {}
        // One keyword: its GETTING_EVEN step. Several: the coach of the injured player chooses.
        Tail::GetEven(keywords) if keywords.count_ones() == 1 => {
            fx.push(&[super::getting_even::entry(defender, keywords.trailing_zeros() as u8)]);
        }
        Tail::GetEven(_) => {
            // A result whose status the step changed is held with the request bit set.
            injury.request = true;
            set_result(e, injury);
            set_status(e, status::WAIT_FOR_GETTING_EVEN);
            share(e, fx);
            // `showDialog(DialogSelectKeywordParameter(..), !actingTeam.hasPlayer(defender))`.
            if D::RECORDS {
                let stop = is_home_slot(defender) != ctx.pos.g.home_playing;
                crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::SELECT_KEYWORD, stop);
            }
            return Flow::Continue;
        }
        // One raise position: the player is raised now. Several: the raising team's coach
        // chooses (SELECT_POSITION, RAISE_DEAD); the step waits with its result as it is.
        Tail::Raise(t) => {
            if ctx.pos.players.raise().n[t] == 1 {
                if !raise_player(&mut ctx.pos, &mut ctx.dice, t, 0) {
                    // (m37 r12, class a) The candidates are held (`tail`), so the table has the
                    // candidate and the slot after the team's players, which stays free: a team
                    // raises once and gains no other player during the drive.
                    debug_assert!(false, "Apothecary: a held raise whose slot is not free");
                    return Flow::Unported;
                }
                if D::RECORDS && pumped {
                    ctx.dice.report(crate::report::Rep::PumpUpTheCrowdReRoll { attacker: injury.attacker });
                }
            } else {
                e.phase |= PH_RAISE_ASKED;
                share(e, fx);
                if D::RECORDS {
                    crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::SELECT_POSITION, true);
                }
                return Flow::Continue;
            }
        }
    }
    // The engine step keeps its result when it goes on; the other holders see it as it is now.
    share(e, fx);
    e.p[RESULT] = 0;
    e.p[RESULT + 1] = 0;
    e.p[STATE] = 0;
    Flow::Next
}

/// `handle_regeneration_with_state` for a casualty who can roll to save from an injury: one
/// **D6**, 4 or more saves him; its `ReportRegenerationRoll`. Whether it saved him (the caller
/// moves him).
/// (F17.2 W2) The result `r` as rolled, before a step changes its state ahead of the code that
/// applies it (a re-rolled or induced Regeneration here, ahead of `execute`; StepApothecaryMultiple's
/// regeneration, apothecary and pastries): the host carry keeps its rolled state for the
/// apply's `Res::Injury`.
pub(crate) fn record_rolled<D: Dice>(dice: &mut D, r: Injury) {
    if D::RECORDS {
        dice.report(crate::report::Rep::Res(crate::report::Res::Rolled { injury: r }));
    }
}

pub(crate) fn regeneration_roll<D: Dice>(ctx: &mut Ctx<D>, player: Slot, re_rolled: bool) -> bool {
    let roll = ctx.dice.d6(RollKind::Other);
    let ok = roll >= 4;
    if D::RECORDS {
        ctx.dice.report(crate::report::Rep::RegenerationRoll { slot: player, ok, roll: roll as i8, re_rolled });
    }
    ok
}

/// `ReportApothecaryRoll(defender, null, null, null, null, [])`: the apothecary not used.
fn report_not_used<D: Dice>(ctx: &mut Ctx<D>, defender: Slot) {
    if D::RECORDS {
        ctx.dice.report(crate::report::Rep::ApothecaryRoll { slot: defender, d16: 0, d6: 0, cas_mods: 0, reducible: 0 });
    }
}

/// `ReportApothecaryRoll` of `roll_apothecary`'s new casualty dice (the player's casualty
/// modifiers and reducible stats; the bridge interprets the new result).
pub(crate) fn report_apothecary_roll<D: Dice>(ctx: &mut Ctx<D>, defender: Slot, d16: i32, d6: i32) {
    if D::RECORDS {
        let p = &ctx.pos.players[defender as usize];
        let (cas_mods, reducible) = (crate::injury::cas_mods(p), crate::injury::reducible_stats(p));
        ctx.dice.report(crate::report::Rep::ApothecaryRoll { slot: defender, d16: d16 as i8, d6: d6 as i8, cas_mods, reducible });
    }
}

/// `InjuryResult::report` (`report::Rep::Injury`): the recorder decides the report.
fn report_injury<D: Dice>(ctx: &mut Ctx<D>, injury: Injury, pre_regen: bool, reset: bool) {
    if D::RECORDS {
        ctx.dice.report(crate::report::Rep::Injury { injury, pre_regen, reset, skip: 0 });
    }
}

/// `regeneration_inducement_type`: of the team's inducements with usage REGENERATION and a use
/// left, the first by priority (the Mortuary Assistant 1, the Plague Doctor 2): one of
/// `init_inducement::ty`, 0 for none.
pub(crate) fn regeneration_inducement(pos: &Position, home: bool) -> i16 {
    use crate::steps::init_inducement::ty;
    let t = &pos.turn[!home as usize];
    if t.mortuary_left > 0 {
        ty::MORTUARY_ASSISTANT
    } else if t.plague_regen_left > 0 {
        ty::PLAGUE_DOCTOR
    } else {
        0
    }
}

/// `is_waiting_for_knockout_reserve` (BRETONNIAN_PASTRIES on): the pastries offered on their
/// own, or the apothecary dialog for a knock-out. Also read by the legal list.
pub(crate) fn waits_for_knockout_reserve(e: &Entry, injury: Injury) -> bool {
    match e.p[STATE] & ST_STATUS {
        status::WAIT_FOR_PASTRIES_USE => true,
        status::WAIT_FOR_APOTHECARY_USE => injury.base == KNOCKED_OUT && e.p[STATE] & ST_NEW == 0,
        _ => false,
    }
}

/// `handle_command` with CLIENT_USE_INDUCEMENT while the pastries are offered
/// (`knockout_reserve_service`): an answer for the injured player (`a.b` = his slot + 1) with
/// the pastries (the one type of usage KNOCKOUT_RESERVE) is used: the offer is reset
/// (WAIT_FOR_APOTHECARY_USE to DO_REQUEST, WAIT_FOR_PASTRIES_USE to NO_APOTHECARY), the use
/// spent, a **D6**: 2 or more makes the injury a RESERVE (USE_PASTRIES); then `execute_step`
/// (a failure asks again while a use is left). Any other answer leaves the dialog up.
fn pastries_answer<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, mut injury: Injury, fx: &mut Fx) -> Flow {
    use crate::steps::init_inducement::ty;
    let defender = injury.defender;
    if a.a != ty::BRETONNIAN_PASTRIES || a.b != defender as i16 + 1 {
        return Flow::Continue;
    }
    // `reset_offer`: the status `handle_injury` left (DO_REQUEST / NO_APOTHECARY).
    injury.request = e.p[STATE] & ST_STATUS == status::WAIT_FOR_APOTHECARY_USE;
    set_status(e, status::FRESH);
    let team = !is_home_slot(defender) as usize;
    let td = &mut ctx.pos.turn[team];
    if td.inducements & ind::KNOCKOUT_RESERVE != 0 {
        // A use spent (`TurnData::pastries_left`); the bit goes with the last.
        td.pastries_left = (td.pastries_left - 1).max(0);
        if td.pastries_left == 0 {
            td.inducements &= !ind::KNOCKOUT_RESERVE;
        }
        if D::RECORDS {
            // `ReportInducement(team, bretonnianPastries, 1)`.
            ctx.dice.report(crate::report::Rep::Inducement { team: team as u8, kind: crate::state::ity::BRETONNIAN_PASTRIES as u8, value: 1 });
            // (F17.2 W2) The use in the team's set.
            crate::report::inducement(&mut ctx.dice, team == 0, crate::state::ity::BRETONNIAN_PASTRIES, crate::report::ind_op::USE, 1, 0);
        }
        let roll = ctx.dice.d6(RollKind::Other);
        if D::RECORDS {
            // `ReportBretonnianPastriesRoll(team, player, roll, roll >= 2)`.
            ctx.dice.report(crate::report::Rep::BretonnianPastriesRoll { slot: defender, roll: roll as i8 });
        }
        if roll >= 2 {
            injury.base = RESERVE;
            injury.request = false;
            set_status(e, status::USE_PASTRIES);
        }
    }
    set_result(e, injury);
    let before_unported = *e;
    let flow = execute(ctx, e, fx);
    if flow == Flow::Unported {
        *e = before_unported;
    }
    flow
}

/// `handle_command` with CLIENT_USE_INDUCEMENT (or the decline, `Action::Acknowledge`) while
/// WAIT_FOR_IGOR_USE: a REGENERATION type with a use left is spent (`use_inducement_in_set`; a
/// Plague Doctor also spends a PLAGUE apothecary, `use_apothecary`) and Regeneration rolled
/// again (one **D6**, 4 or more: the player a RESERVE in his box, RESULT_CHOICE; else DO_REQUEST,
/// or NO_APOTHECARY when no apothecary type serves him); no type (the decline) takes the
/// failure's status. Then `passed_regeneration` and `execute_step`. Unported: a type of another
/// usage (the engine leaves the mark unset and rolls again), and one without a use left (the
/// status stays at the offer).
fn igor_answer<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, mut injury: Injury, fx: &mut Fx) -> Flow {
    use crate::steps::init_inducement::ty;
    if e.p[STATE] & (ST_STATUS | ST_PASSED) != status::WAIT_FOR_IGOR_USE {
        return Flow::Unported;
    }
    let defender = injury.defender;
    let t = !is_home_slot(defender) as usize;
    let named = if a.kind == act::USE_INDUCEMENT { a.a } else { ty::NONE };
    let before = *e;
    let failure = |pos: &Position| team_has_apothecary(pos, defender) && !is_zapped(pos, defender);
    match named {
        ty::NONE => {
            injury.request = failure(&ctx.pos);
            set_result(e, injury);
            set_status(e, status::FRESH);
        }
        ty::MORTUARY_ASSISTANT | ty::PLAGUE_DOCTOR => {
            let td = &mut ctx.pos.turn[t];
            let left = if named == ty::MORTUARY_ASSISTANT { &mut td.mortuary_left } else { &mut td.plague_regen_left };
            if *left <= 0 {
                return Flow::Unported;
            }
            *left -= 1;
            if named == ty::PLAGUE_DOCTOR && td.plague_doctors > 0 {
                td.plague_doctors -= 1;
            }
            if td.mortuary_left <= 0 && td.plague_regen_left <= 0 {
                td.inducements &= !ind::REGENERATION;
            }
            if D::RECORDS {
                // `ReportInducement(team, type, 1)`: the use, before the roll.
                use crate::state::ity;
                let kind = if named == ty::MORTUARY_ASSISTANT { ity::MORTUARY_ASSISTANT } else { ity::PLAGUE_DOCTOR };
                ctx.dice.report(crate::report::Rep::Inducement { team: t as u8, kind: kind as u8, value: 1 });
                // (F17.2 W2) The use in the team's set (the report comes after it in the engine;
                // the carry applies at once either way).
                crate::report::inducement(&mut ctx.dice, t == 0, kind, crate::report::ind_op::USE, 1, 0);
            }
            if regeneration_roll(ctx, defender, true) {
                if regenerate(&mut ctx.pos, &mut ctx.dice, defender).is_err() {
                    debug_assert!(false, "Two for One is refused at entry (entry::class_c)");
                    return Flow::Unported;
                }
                record_rolled(&mut ctx.dice, injury);
                injury.base = RESERVE;
                injury.request = true;
                set_result(e, injury);
                set_status(e, status::RESULT_CHOICE);
            } else {
                injury.request = failure(&ctx.pos);
                set_result(e, injury);
                set_status(e, status::FRESH);
            }
        }
        _ => return Flow::Unported,
    }
    e.p[STATE] |= ST_PASSED;
    let flow = execute(ctx, e, fx);
    if flow == Flow::Unported {
        *e = before;
    }
    flow
}

/// After a failed Regeneration roll nothing is put to a coach: the team has no inducement
/// with usage REGENERATION left (`regeneration_inducement_type`), and
/// `ask_for_reroll_if_available_for(player, "REGENERATION")` raises no prompt. No skill
/// re-rolls that action, so its terms are: an unused skill of the player that re-rolls a
/// single die once per period; then, for a player of the re-roll team only, the team re-roll
/// and the Team Mascot. Pro is never listed: REGENERATION is a passive re-roll action at the
/// newest revision (`is_passive_re_roll_action` with REGENERATION_RE_ROLL_SOURCES). `false`:
/// one of them could be offered, or it is not decided here (`reroll::team_offer_any`).
pub(crate) fn failed_regeneration_passes(pos: &Position, defender: Slot) -> bool {
    pos.turn[!is_home_slot(defender) as usize].inducements & ind::REGENERATION == 0
        && !has_unused_skill_with(pos, defender, prop::CAN_REROLL_SINGLE_DIE_ONCE_PER_PERIOD)
        && team_offer_any(pos, defender) == Offer::None
}

/// After a failed Regeneration roll the re-roll prompt is raised, by the team re-roll or the
/// Team Mascot (`reroll::team_offer_any` is `Asked`) or by the player's one unused single-die
/// re-roll skill (Thinking Man's Troll; REGENERATION_RE_ROLL_SOURCES keeps it on the dialog):
/// no Regeneration inducement (it is offered first), not two such skills (Pro is never listed).
pub(crate) fn failed_regeneration_asks(pos: &Position, defender: Slot) -> bool {
    let Ok(skill) = crate::reroll::unused_single_die_skill(pos, defender) else { return false };
    pos.turn[!is_home_slot(defender) as usize].inducements & ind::REGENERATION == 0
        && match team_offer_any(pos, defender) {
            Offer::Asked => true,
            Offer::None => skill.is_some(),
            Offer::Unknown => false,
        }
}

/// What `finish_tail` does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tail {
    /// Something the fast core does not hold: a raise whose candidates are not held
    /// (`Raise::held`), a keyword to get even with beyond the custom keywords a match holds.
    Unheld,
    Nothing,
    /// Getting Even: the keywords to get even with (bits of `keyword::NAMES`, not empty).
    GetEven(u64),
    /// `handle_rip_raise`: the dead player is raised by the team (index 0 home, 1 away), which
    /// has at least one raise position.
    Raise(usize),
}

/// `InjuryMechanic::can_raise_dead` (bb2025) for the raising team `t` (index 0 home, 1 away):
/// Masters of Undeath, nobody raised yet, the dead player's strength with modifiers at most 4,
/// no `preventRaiseFromDead`.
pub(crate) fn can_raise_dead(pos: &Position, t: usize, dead: Slot) -> bool {
    let d = &pos.players[dead as usize];
    pos.g.masters_of_undeath[t] && !pos.g.raised[t] && d.stats[stat::ST] <= 4 && !d.has_prop(prop::PREVENT_RAISE_FROM_DEAD)
}

/// `InjuryMechanic::can_raise_infected_players_in` (bb2025, with PLAGUE_RIDDEN_BLOCK_ONLY: the
/// bridge does not enter a game of a revision without it where a player could raise): the acting
/// player's action is a block (BLOCK, VICIOUS_VINES, BLITZ), nobody raised yet, the attacker has
/// `allowsRaisingLineman`, the dead player's position is not a Big Guy, he has no
/// `preventRaiseFromDead` and no skill that cancels `allowsRaisingLineman`.
pub(crate) fn can_raise_infected(pos: &Position, t: usize, attacker: Slot, dead: Slot) -> bool {
    let d = &pos.players[dead as usize];
    matches!(pos.acting.action, Some(PlayerAction::Block | PlayerAction::ViciousVines | PlayerAction::Blitz))
        && !pos.g.raised[t]
        && attacker != NO_SLOT
        && pos.players[attacker as usize].has_prop(prop::ALLOWS_RAISING_LINEMAN)
        && d.keywords & 1 << keyword::BIG_GUY == 0
        && !d.has_prop(prop::PREVENT_RAISE_FROM_DEAD)
        && !d.has_prop(prop::CANCELS_ALLOWS_RAISING_LINEMAN)
}

/// `UtilServerInjury::raise_player`, the part `Position` holds: the team's `raised_dead` count
/// (`Scalars::raised`), the player appended to the team's list (the team's next slot, with the
/// candidate's data: `Players::add`), his state (RESERVE, or MISSING for a Thrall) and his box
/// (`put_player_into_box`, a new arrival stamp). `false`: the candidate or the slot is not the
/// table's (nothing changed).
pub(crate) fn raise_player<D: Dice>(pos: &mut Position, dice: &mut D, team: usize, choice: usize) -> bool {
    // (m37 r18 step 7) The raise slot is the position's (a hire or a rookie moved it).
    let (slot, missing) = (pos.players.raise_slot(team), pos.players.raise().missing[team]);
    if team * TEAM_SLOTS + pos.g.team_players[team] as usize != slot as usize
        || pos.board.state(slot).is_some()
        || pos.board.coord(slot).is_some()
    {
        return false;
    }
    if !pos.players.add(team, choice) {
        return false;
    }
    pos.g.raised[team] = true;
    pos.g.team_players[team] += 1;
    pos.board.set_state(slot, PState(if missing { MISSING } else { RESERVE }));
    put_into_box(pos, slot);
    // `ReportRaiseDead(raised, position, raise type == ROTTER)`: neither Masters of Undeath
    // (ZOMBIE) nor a Vampire Lord (THRALL, the raise that goes MISSING).
    if D::RECORDS {
        // (F17.2 W2) The team's `raised_dead` and the raised player's send-to-box fields (the
        // acting team's turn), for the host carry: no reason for a Thrall, RAISED for a zombie.
        use crate::report::{box_reason as r, Res};
        let reason = if missing {
            r::NONE
        } else if pos.g.masters_of_undeath[team] {
            r::RAISED
        } else {
            r::RAISED_BY_NURGLE
        };
        let turn = pos.turn[!pos.g.home_playing as usize].turn_nr;
        dice.report(crate::report::Rep::Res(Res::RaisedDead { home: team == 0 }));
        dice.report(crate::report::Rep::Res(Res::SendToBox { slot, reason, turn, half: pos.g.half, clear_by: false }));
        dice.report(crate::report::Rep::RaiseDead { slot, nurgles_rot: !pos.g.masters_of_undeath[team] && !missing });
    }
    true
}

/// bb2025 `StateMechanic::handle_pump_up`: a casualty caused by a player of the playing team
/// who is not prone or stunned, has an unused skill that grants a team re-roll when causing a
/// block casualty, and the injury is a block's (`InjuryTypeBlock`): the playing team gains a
/// re-roll (and one of the drive's Pump Up the Crowd re-rolls) and the skill is marked used
/// (the player's set: `Game::mark_skill_used`). Whether it applied.
pub fn pump_up(pos: &mut Position, injury: Injury) -> bool {
    let attacker = injury.attacker;
    if attacker == NO_SLOT || is_home_slot(attacker) != pos.g.home_playing || !injury.is_casualty() {
        return false;
    }
    if pos.board.state(attacker).is_some_and(|s| s.is_prone_or_stunned()) {
        return false;
    }
    if !pos.has_unused_prop(attacker, prop::GRANTS_TEAM_RE_ROLL_WHEN_CAUSING_BLOCK_CAS) || injury.kind != kind::BLOCK {
        return false;
    }
    let t = &mut pos.turn[!pos.g.home_playing as usize];
    t.rerolls += 1;
    t.rerolls_pump_up_the_crowd_one_drive += 1;
    pos.used[attacker as usize].insert(crate::enums::SkillId::PumpUpTheCrowd);
    true
}

/// `finish_tail`: Getting Even (`getting_even_keywords`), the raised player
/// (`handle_rip_raise`); Pump Up the Crowd is [`pump_up`].
fn tail(pos: &Position, injury: Injury) -> Tail {
    let attacker = injury.attacker;
    let state = pos.board.state(injury.defender);
    let is_si = state.is_some_and(|s| s.base() == SERIOUS_INJURY);
    // The dead player raised by the other team (`can_raise_dead`) or because of the attacker
    // (`can_raise_infected_players`): the RIP arm of the if / else whose first arm is Getting
    // Even's `is_si && attacker`.
    let mut raise = None;
    if injury.base == RIP && !(is_si && attacker != NO_SLOT) {
        let t = is_home_slot(injury.defender) as usize;
        if can_raise_dead(pos, t, injury.defender) || can_raise_infected(pos, t, attacker, injury.defender) {
            let r = pos.players.raise();
            if !r.held[t] {
                // (m37 r15, class c: a stated limit) A team that can raise without held
                // candidates (since m37 r14 only a full team of 32, whose raise would be its 33rd
                // player) is refused at entry (`entry::raise_unheld`), and a hire that would fill
                // a raising team is refused (`buy_inducements::remake_with`).
                return Tail::Unheld;
            }
            // A roster without a raise position raises nobody.
            if r.n[t] > 0 {
                raise = Some(t);
            }
        }
    }
    if let Some(t) = raise {
        return Tail::Raise(t);
    }
    // Getting Even: the keywords of the attacker's position the defender can get even with,
    // less the ones he hates already (his Hatred values, and what he gained in this game).
    if is_si && attacker != NO_SLOT && pos.g.options & opt::ENABLE_GETTING_EVEN != 0 {
        let offered = pos.players[attacker as usize].get_even;
        if offered & keyword::UNHELD != 0 {
            return Tail::Unheld;
        }
        let left = offered & !pos.players[injury.defender as usize].hates & !pos.g.overlay.hated(injury.defender);
        if left != 0 {
            return Tail::GetEven(left);
        }
    }
    Tail::Nothing
}

/// `set_parameter`; the step consumes nothing.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::ApothecaryMode => e.p[APOTHECARY_MODE] = p.v as i16 + 1,
        // Taken when the result's mode is the step's. Only a result the fast core made is
        // held.
        ParamKey::InjuryResult => {
            let Some(injury) = Injury::unpack(p.v) else { return Recv::Unknown };
            if mode_is(e, injury.mode) {
                set_result(e, injury);
                e.p[STATE] = 0;
            }
        }
        // The running Apothecary step's result as it stands (`share`): this entry holds the
        // same one when it is of the result's mode and holds a result at all.
        ParamKey::InjuryResultShared => {
            let Some(injury) = Injury::unpack(p.v & ((1 << SHARED_STATE_SHIFT) - 1)) else { return Recv::Unknown };
            if mode_is(e, injury.mode) && result(e).is_some() {
                set_result(e, injury);
                let bits = (p.v >> SHARED_STATE_SHIFT) as i16 & (ST_STATUS | ST_PASSED);
                e.p[STATE] = e.p[STATE] & !(ST_STATUS | ST_PASSED) | bits;
            }
        }
        ParamKey::UsingPilingOn => {
            if mode_is(e, ApothecaryMode::Defender) && p.v == 0 {
                e.phase |= PH_HIDE_REPORT;
            }
        }
        ParamKey::DefenderPoisoned => set_bit(e, PH_DEFENDER_POISONED, p.v != 0),
        ParamKey::AttackerPoisoned => set_bit(e, PH_ATTACKER_POISONED, p.v != 0),
        _ => {}
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::Slot;
    use crate::dice::SeededDice;
    use crate::enums::StepId;
    use crate::geom::{Coord, Path, BH_HOME_X, KO_HOME_X, RIP_HOME_X, RSV_AWAY_X, RSV_HOME_X, SI_HOME_X};
    use crate::pstate::{PState, BIT_ACTIVE, PRONE};

    /// Dice in the order they are asked for.
    struct Fixed(&'static [i32], usize);
    impl Dice for Fixed {
        fn die(&mut self, _sides: u32, _kind: RollKind) -> i32 {
            self.1 += 1;
            self.0[self.1 - 1]
        }
        fn collections_next_int(&mut self, _bound: i32) -> i32 {
            0
        }
        fn main_calls(&self) -> u64 {
            self.1 as u64
        }
    }

    const P: Slot = 3;
    const A: Slot = 40;

    fn give(e: &mut Entry, key: ParamKey, v: i32) -> Recv {
        set_param(e, &Param { key, v })
    }

    fn with_mode(mode: ApothecaryMode) -> Entry {
        let mut e = Entry::new(StepId::Apothecary);
        assert_eq!(give(&mut e, ParamKey::ApothecaryMode, mode as i32), Recv::Pass);
        assert_eq!(e.p[APOTHECARY_MODE], mode as i16 + 1);
        e
    }

    /// `no_injury_result_returns_next`.
    #[test]
    fn without_an_injury_result_the_step_goes_on() {
        let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(0), path: Path::EMPTY };
        for mut e in [Entry::new(StepId::Apothecary), with_mode(ApothecaryMode::Defender)] {
            let before = e;
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
            assert_eq!(e, before);
            assert!(fx.pushed().is_empty());
        }
        assert_eq!(c.dice.calls, 0);
    }

    #[test]
    fn an_unknown_injury_result_stops_native_play() {
        assert_eq!(give(&mut with_mode(ApothecaryMode::Defender), ParamKey::InjuryResult, 0), Recv::Unknown);
        assert_eq!(give(&mut Entry::new(StepId::Apothecary), ParamKey::InjuryResult, 0), Recv::Unknown);
    }

    fn result_of(base: u32) -> Injury {
        Injury { defender: P, base, armor_broken: base != PRONE, ..Injury::FALL }
    }

    fn fallen(rolls: &'static [i32]) -> Ctx<Fixed> {
        let mut c = Ctx { pos: Position::blank(), dice: Fixed(rolls, 0), path: Path::EMPTY };
        c.pos.g.home_playing = true;
        c.pos.board.set_coord(P, Coord::new(5, 5));
        c.pos.board.set_state(P, PState(PRONE));
        c
    }

    fn started(c: &mut Ctx<Fixed>, injury: Injury) -> (Entry, Flow) {
        let mut e = with_mode(injury.mode);
        give(&mut e, ParamKey::InjuryResult, injury.pack());
        let mut fx = Box::new(Fx::new());
        let flow = start(c, &mut e, &mut fx);
        (e, flow)
    }

    fn answer(c: &mut Ctx<Fixed>, e: &mut Entry, use_it: bool) -> Flow {
        let mut fx = Box::new(Fx::new());
        command(c, e, &Action::new(act::USE_APOTHECARY, P as i16, use_it as i16), &mut fx)
    }

    /// `set_parameter_injury_result_wrong_mode_ignored`: only the step of the result's mode
    /// takes it, and nothing is consumed.
    #[test]
    fn a_result_is_taken_by_the_step_of_its_mode() {
        let v = result_of(STUNNED).pack();
        let mut e = with_mode(ApothecaryMode::Defender);
        let before = e;
        assert_eq!(give(&mut e, ParamKey::InjuryResult, v), Recv::Pass);
        assert_eq!(e, before);
        let mut e = with_mode(ApothecaryMode::Attacker);
        assert_eq!(give(&mut e, ParamKey::InjuryResult, v), Recv::Pass);
        assert_eq!(result(&e), Some(result_of(STUNNED)));
    }

    /// `prone_or_stunned_no_apothecary_applies_injury`: the state is the injury's, a stunned
    /// player of the playing team is inactive; a prone result leaves the prone player as he is.
    #[test]
    fn a_result_is_applied() {
        for (base, want) in [(PRONE, PState(PRONE | BIT_ACTIVE)), (STUNNED, PState(STUNNED))] {
            let mut c = fallen(&[]);
            c.pos.board.set_state(P, PState(PRONE | BIT_ACTIVE));
            let (e, flow) = started(&mut c, result_of(base));
            assert_eq!(flow, Flow::Next);
            assert_eq!(e, with_mode(ApothecaryMode::Attacker));
            assert_eq!(c.pos.board.state(P), Some(want));
            assert_eq!(c.pos.board.coord(P), Coord::new(5, 5));
            assert_eq!(c.dice.main_calls(), 0);
        }
    }

    /// `no_apothecary_status_returns_next`: a knocked-out player or a casualty nobody is asked
    /// about goes to the box of his state; a knock-out with the pastries left is offered them
    /// on their own (`a_knock_out_without_apothecary_is_offered_the_pastries_from_the_switch_on`).
    #[test]
    fn without_an_apothecary_the_player_goes_to_his_box() {
        for (base, x) in [(KNOCKED_OUT, KO_HOME_X), (BADLY_HURT, BH_HOME_X), (SERIOUS_INJURY, SI_HOME_X), (RIP, RIP_HOME_X)] {
            let mut c = fallen(&[]);
            let (_, flow) = started(&mut c, result_of(base));
            assert_eq!(flow, Flow::Next);
            assert_eq!(c.pos.board.state(P), Some(PState(base)));
            assert_eq!(c.pos.board.coord(P), Coord::new(x, 0));
        }
        let mut c = fallen(&[]);
        c.pos.turn[0].inducements = crate::state::ind::KNOCKOUT_RESERVE;
        let (e, flow) = started(&mut c, result_of(KNOCKED_OUT));
        assert_eq!(flow, Flow::Continue);
        assert_eq!(e.p[STATE] & ST_STATUS, status::WAIT_FOR_PASTRIES_USE);
        assert_eq!(c.pos.board.state(P), Some(PState(PRONE)));
        // a casualty is not offered them
        let mut c = fallen(&[]);
        c.pos.turn[0].inducements = crate::state::ind::KNOCKOUT_RESERVE;
        assert_eq!(started(&mut c, result_of(BADLY_HURT)).1, Flow::Next);
    }

    fn pastries(c: &mut Ctx<Fixed>, e: &mut Entry, player: Slot) -> Flow {
        use crate::steps::init_inducement::ty;
        let mut fx = Box::new(Fx::new());
        command(c, e, &Action::new(act::USE_INDUCEMENT, ty::BRETONNIAN_PASTRIES, player as i16 + 1), &mut fx)
    }

    /// `used_pastries_on_a_two_put_the_player_in_reserves`: a 2+ puts the player in the reserves
    /// (USE_PASTRIES, applied) and spends the pastries; an answer for another player, or of
    /// another type, leaves the dialog up (`an_answer_names_the_injured_player_and_the_pastries`).
    #[test]
    fn used_pastries_on_a_two_put_the_player_in_reserves() {
        let mut c = fallen(&[2]);
        c.pos.turn[0].inducements = crate::state::ind::KNOCKOUT_RESERVE;
        let (mut e, _) = started(&mut c, result_of(KNOCKED_OUT));
        assert_eq!(pastries(&mut c, &mut e, 4), Flow::Continue);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_INDUCEMENT, crate::steps::init_inducement::ty::WIZARD, P as i16 + 1), &mut fx), Flow::Continue);
        assert_eq!(c.dice.main_calls(), 0);
        assert_eq!(pastries(&mut c, &mut e, P), Flow::Next);
        assert_eq!(c.pos.board.state(P).map(|s| s.base()), Some(RESERVE));
        assert_eq!(c.pos.turn[0].inducements & crate::state::ind::KNOCKOUT_RESERVE, 0);
        assert_eq!(c.dice.main_calls(), 1);
    }

    /// `a_failed_pastries_roll_offers_them_again_while_any_are_left` (one use: the knock-out
    /// stands) and `declining_the_pastries_alone_applies_the_knock_out`.
    #[test]
    fn a_failed_or_declined_pastries_offer_applies_the_knock_out() {
        let mut c = fallen(&[1]);
        c.pos.turn[0].inducements = crate::state::ind::KNOCKOUT_RESERVE;
        let (mut e, _) = started(&mut c, result_of(KNOCKED_OUT));
        assert_eq!(pastries(&mut c, &mut e, P), Flow::Next);
        assert_eq!(c.pos.board.state(P), Some(PState(KNOCKED_OUT)));
        assert_eq!(c.pos.turn[0].inducements & crate::state::ind::KNOCKOUT_RESERVE, 0);
        // two uses: a failed roll offers them again with the one left, which a 2+ then uses
        let mut c = fallen(&[1, 2]);
        c.pos.turn[0].inducements = crate::state::ind::KNOCKOUT_RESERVE;
        c.pos.turn[0].pastries_left = 2;
        let (mut e, _) = started(&mut c, result_of(KNOCKED_OUT));
        assert_eq!(pastries(&mut c, &mut e, P), Flow::Continue);
        assert_eq!(e.p[STATE] & ST_STATUS, status::WAIT_FOR_PASTRIES_USE);
        assert_eq!(c.pos.turn[0].pastries_left, 1);
        assert_ne!(c.pos.turn[0].inducements & crate::state::ind::KNOCKOUT_RESERVE, 0);
        assert_eq!(pastries(&mut c, &mut e, P), Flow::Next);
        assert_eq!(c.pos.board.state(P).map(|s| s.base()), Some(RESERVE));
        assert_eq!((c.pos.turn[0].pastries_left, c.pos.turn[0].inducements & crate::state::ind::KNOCKOUT_RESERVE), (0, 0));
        // declined: an accepting UseApothecary keeps the dialog, the decline applies
        let mut c = fallen(&[]);
        c.pos.turn[0].inducements = crate::state::ind::KNOCKOUT_RESERVE;
        let (mut e, _) = started(&mut c, result_of(KNOCKED_OUT));
        assert_eq!(answer(&mut c, &mut e, true), Flow::Continue);
        assert_eq!(e.p[STATE] & ST_STATUS, status::WAIT_FOR_PASTRIES_USE);
        assert_eq!(answer(&mut c, &mut e, false), Flow::Next);
        assert_eq!(c.pos.board.state(P), Some(PState(KNOCKED_OUT)));
        assert_ne!(c.pos.turn[0].inducements & crate::state::ind::KNOCKOUT_RESERVE, 0);
    }

    /// `the_apothecary_dialog_carries_the_pastries_for_a_knock_out_from_the_switch_on`: a request
    /// with an apothecary waits (the dialog names the pastries); the pastries answer is taken
    /// there; a failed roll asks again (DO_REQUEST: the dialog). `a_request_without_apothecaries_
    /// offers_the_pastries_alone`.
    #[test]
    fn the_apothecary_dialog_takes_the_pastries_answer() {
        let mut c = fallen(&[1]);
        c.pos.turn[0].apothecaries = 1;
        c.pos.turn[0].inducements = crate::state::ind::KNOCKOUT_RESERVE;
        let (mut e, flow) = started(&mut c, Injury { request: true, ..result_of(KNOCKED_OUT) });
        assert_eq!(flow, Flow::Continue);
        assert_eq!(e.p[STATE] & ST_STATUS, status::WAIT_FOR_APOTHECARY_USE);
        assert_eq!(pastries(&mut c, &mut e, P), Flow::Continue);
        assert_eq!(e.p[STATE] & ST_STATUS, status::WAIT_FOR_APOTHECARY_USE);
        assert_eq!(c.dice.main_calls(), 1);
        // no apothecary: the pastries alone
        let mut c = fallen(&[]);
        c.pos.turn[0].inducements = crate::state::ind::KNOCKOUT_RESERVE;
        let (e, flow) = started(&mut c, Injury { request: true, ..result_of(KNOCKED_OUT) });
        assert_eq!(flow, Flow::Continue);
        assert_eq!(e.p[STATE] & ST_STATUS, status::WAIT_FOR_PASTRIES_USE);
    }

    /// `do_request_status_shows_prompt_and_continues`, `use_apothecary_command_false_sets_do_not_use`.
    #[test]
    fn a_request_waits_and_a_refusal_applies_the_result() {
        let mut c = fallen(&[]);
        c.pos.turn[0].apothecaries = 1;
        let (mut e, flow) = started(&mut c, Injury { request: true, ..result_of(SERIOUS_INJURY) });
        assert_eq!(flow, Flow::Continue);
        assert_eq!(e.p[STATE], status::WAIT_FOR_APOTHECARY_USE | ST_PASSED);
        assert_eq!(c.pos.board.state(P), Some(PState(PRONE)));
        // Another player's answer is not held.
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e.clone(), &Action::new(act::USE_APOTHECARY, 4, 0), &mut fx), Flow::Unported);
        assert_eq!(answer(&mut c, &mut e, false), Flow::Next);
        assert_eq!(c.pos.turn[0].apothecaries, 1);
        assert_eq!(c.pos.board.state(P), Some(PState(SERIOUS_INJURY)));
        assert_eq!(c.pos.board.coord(P), Coord::new(SI_HOME_X, 0));
        assert_eq!(e, with_mode(ApothecaryMode::Attacker));
        assert_eq!(c.dice.main_calls(), 0);
    }

    /// `a_request_without_apothecaries_is_declined_from_the_switch_on`.
    #[test]
    fn a_request_without_an_apothecary_left_counts_as_declined() {
        let mut c = fallen(&[]);
        let (_, flow) = started(&mut c, Injury { request: true, ..result_of(KNOCKED_OUT) });
        assert_eq!(flow, Flow::Next);
        assert_eq!(c.pos.board.state(P), Some(PState(KNOCKED_OUT)));
        assert_eq!(c.pos.board.coord(P), Coord::new(KO_HOME_X, 0));
    }

    /// `roll_apothecary`: a knock-out becomes a stun, a BADLY HURT a reserve; the apothecary is
    /// spent and no die is rolled.
    #[test]
    fn a_used_apothecary_heals_a_knock_out_and_a_badly_hurt() {
        for (base, want, at) in
            [(KNOCKED_OUT, PState(STUNNED), Coord::new(5, 5)), (BADLY_HURT, PState(RESERVE), Coord::new(RSV_HOME_X, 0))]
        {
            let mut c = fallen(&[]);
            c.pos.board.set_state(P, PState(PRONE | BIT_ACTIVE));
            c.pos.turn[0].apothecaries = 1;
            let (mut e, flow) = started(&mut c, Injury { request: true, ..result_of(base) });
            assert_eq!(flow, Flow::Continue);
            assert_eq!(answer(&mut c, &mut e, true), Flow::Next);
            assert_eq!(c.pos.turn[0].apothecaries, 0);
            assert_eq!(c.pos.board.state(P), Some(want));
            assert_eq!(c.pos.board.coord(P), at);
            assert_eq!(c.dice.main_calls(), 0);
        }
    }

    /// `roll_apothecary` with `can_apo_ko_into_stun` false (injury.rs
    /// `can_apo_ko_into_stun_false_for_crowd_and_trapdoor`): a knock-out of a player in the
    /// crowd or down a trap door heals to a reserve in his box.
    #[test]
    fn a_healed_knock_out_off_the_pitch_is_a_reserve() {
        for (mode, k) in [(ApothecaryMode::CrowdPush, kind::CROWD_PUSH), (ApothecaryMode::TrapDoor, kind::TRAP_DOOR_FALL)] {
            let mut c = fallen(&[]);
            c.pos.board.remove_coord(P);
            c.pos.turn[0].apothecaries = 1;
            let injury = Injury { request: true, mode, kind: k, armor_broken: true, ..result_of(KNOCKED_OUT) };
            let (mut e, flow) = started(&mut c, injury);
            assert_eq!(flow, Flow::Continue);
            assert_eq!(answer(&mut c, &mut e, true), Flow::Next);
            assert_eq!(c.pos.turn[0].apothecaries, 0);
            assert_eq!((c.pos.board.state(P), c.pos.board.coord(P)), (Some(PState(RESERVE)), Coord::new(RSV_HOME_X, 0)));
        }
    }

    /// `roll_apothecary` for a SERIOUS INJURY or RIP: the casualty again (D16, D6); BADLY HURT
    /// heals to a reserve, anything else is the coach's choice between the two results.
    #[test]
    fn a_used_apothecary_rolls_a_serious_injury_again() {
        let ask = |rolls: &'static [i32], first: u32| {
            let mut c = fallen(rolls);
            c.pos.turn[0].apothecaries = 1;
            let (mut e, _) = started(&mut c, Injury { request: true, ..result_of(first) });
            let flow = answer(&mut c, &mut e, true);
            (c, e, flow)
        };
        // 8 is BADLY HURT: healed.
        let (c, _, flow) = ask(&[8, 3], RIP);
        assert_eq!(flow, Flow::Next);
        assert_eq!((c.pos.board.state(P), c.pos.board.coord(P)), (Some(PState(RESERVE)), Coord::new(RSV_HOME_X, 0)));
        assert_eq!((c.dice.main_calls(), c.pos.turn[0].apothecaries), (2, 0));
        // 9 is a SERIOUS INJURY against the RIP: the choice, the second result taken.
        let (mut c, mut e, flow) = ask(&[9, 3], RIP);
        assert_eq!(flow, Flow::Continue);
        assert_eq!(e.p[STATE] & ST_STATUS, status::WAIT_FOR_APOTHECARY_USE);
        assert_eq!((e.p[STATE] & ST_NEW) >> ST_NEW_SHIFT, 1);
        assert_eq!((e.p[STATE] & ST_TYPE) >> ST_TYPE_SHIFT, apo::TEAM);
        assert_eq!(c.pos.board.state(P), Some(PState(PRONE)));
        assert_eq!(answer(&mut c, &mut e, true), Flow::Next);
        assert_eq!((c.pos.board.state(P), c.pos.board.coord(P)), (Some(PState(SERIOUS_INJURY)), Coord::new(SI_HOME_X, 0)));
        // 15 is RIP against the SERIOUS INJURY: the first result kept.
        let (mut c, mut e, flow) = ask(&[15, 3], SERIOUS_INJURY);
        assert_eq!(flow, Flow::Continue);
        assert_eq!(answer(&mut c, &mut e, false), Flow::Next);
        assert_eq!(c.pos.board.state(P), Some(PState(SERIOUS_INJURY)));
        assert_eq!(c.dice.main_calls(), 2);
        // A niggling injury moves the roll: 14 + 1 is RIP.
        let mut c = fallen(&[14, 1]);
        c.pos.turn[0].apothecaries = 1;
        c.pos.players[P as usize].niggling = 1;
        let (mut e, _) = started(&mut c, Injury { request: true, ..result_of(SERIOUS_INJURY) });
        assert_eq!(answer(&mut c, &mut e, true), Flow::Continue);
        assert_eq!((e.p[STATE] & ST_NEW) >> ST_NEW_SHIFT, 2);
    }

    /// The wandering apothecary is the one spent when the team has no other
    /// (`TurnData::use_apothecary`); a Plague Doctor (`use_apo` with PLAGUE, the engine's
    /// bb2020 `a_plague_apothecary_spends_the_plague_doctor_inducement`, the same `use_apo`) spends a plague doctor and a use of
    /// the inducement, its REGENERATION bit gone with the last use.
    #[test]
    fn the_apothecary_type_of_the_answer() {
        let mut c = fallen(&[]);
        c.pos.turn[0].apothecaries = 1;
        c.pos.turn[0].wandering_apothecaries = 1;
        let (mut e, _) = started(&mut c, Injury { request: true, ..result_of(KNOCKED_OUT) });
        assert_eq!(answer(&mut c, &mut e, true), Flow::Next);
        assert_eq!((c.pos.turn[0].apothecaries, c.pos.turn[0].wandering_apothecaries), (0, 0));
        for (mortuary, left) in [(0, 1), (0, 2), (1, 1)] {
            let mut c = fallen(&[]);
            c.pos.turn[0].apothecaries = 1;
            c.pos.turn[0].plague_doctors = 1;
            c.pos.turn[0].plague_regen_left = left;
            c.pos.turn[0].mortuary_left = mortuary;
            c.pos.turn[0].inducements = ind::REGENERATION;
            let (mut e, flow) = started(&mut c, Injury { request: true, ..result_of(KNOCKED_OUT) });
            assert_eq!(flow, Flow::Continue);
            let a = Action { kind: act::USE_APOTHECARY, a: P as i16, b: 1 | apo::PLAGUE << 1, path: Path::EMPTY };
            assert_eq!(command(&mut c, &mut e, &a, &mut Fx::new()), Flow::Next);
            let t = &c.pos.turn[0];
            assert_eq!((t.apothecaries, t.plague_doctors, t.plague_regen_left), (1, 0, left - 1));
            let gone = mortuary == 0 && left == 1;
            assert_eq!(t.inducements & ind::REGENERATION == 0, gone, "{mortuary} {left}");
            assert_eq!(c.pos.board.state(P), Some(PState(STUNNED)));
        }
    }

    /// The tail and the regeneration: what the fast core does not hold.
    #[test]
    fn regeneration_getting_even_raising_and_pump_up_are_not_held() {
        let block = |base| Injury { attacker: A, kind: kind::BLOCK, mode: ApothecaryMode::Defender, ..result_of(base) };
        // Regeneration (`handle_regeneration_with_state`; the engine's
        // `a_failed_regeneration_offers_the_regeneration_inducement`): one D6 for a casualty,
        // none for a knock-out. P is of the home team, which does not play here, so no team
        // re-roll is offered after a failure.
        let regenerating = |rolls| {
            let mut c = fallen(rolls);
            c.pos.g.home_playing = false;
            let mut skills = crate::state::SkillSet::EMPTY;
            skills.insert(crate::enums::SkillId::Regeneration);
            c.pos.players[P as usize].set_skills(skills);
            c.pos.turn[0].apothecaries = 1;
            c.pos.turn[0].rerolls = 2;
            c
        };
        // 4 or more: a RESERVE in his box, no bit of his old state, and nobody is asked.
        let mut c = regenerating(&[4]);
        c.pos.board.set_state(P, PState(PRONE | BIT_ACTIVE));
        // A reserve further down his column: the boxes are packed (`refresh_boxes`).
        c.pos.board.set_state(P + 1, PState(RESERVE));
        c.pos.board.set_coord(P + 1, Coord::new(RSV_HOME_X, 3));
        let (e, flow) = started(&mut c, Injury { request: true, ..result_of(SERIOUS_INJURY) });
        assert_eq!((flow, c.dice.main_calls()), (Flow::Next, 1));
        assert_eq!(e, with_mode(ApothecaryMode::Attacker));
        assert_eq!(c.pos.board.state(P), Some(PState(RESERVE)));
        assert_eq!(c.pos.board.coord(P), Coord::new(RSV_HOME_X, 0));
        assert_eq!(c.pos.board.coord(P + 1), Coord::new(RSV_HOME_X, 1));
        assert_eq!(c.pos.turn[0].apothecaries, 1);
        // 3 or less: the casualty stands and the apothecary is asked.
        let mut c = regenerating(&[3]);
        let (e, flow) = started(&mut c, Injury { request: true, ..result_of(RIP) });
        assert_eq!((flow, c.dice.main_calls()), (Flow::Continue, 1));
        assert_eq!(e.p[STATE], status::WAIT_FOR_APOTHECARY_USE | ST_PASSED);
        assert_eq!(c.pos.board.state(P), Some(PState(PRONE)));
        // A failure of the playing team with a team re-roll: the re-roll is offered and the
        // step waits before the regeneration mark (`execute_step`, the pre-regeneration block,
        // and `handle_command` UseReRoll); declined, the mark is set and the casualty is
        // applied.
        let mut c = regenerating(&[3]);
        c.pos.g.home_playing = true;
        let (mut e, flow) = started(&mut c, result_of(BADLY_HURT));
        assert_eq!((flow, c.dice.main_calls()), (Flow::Continue, 1));
        assert_eq!(e.p[STATE], status::FRESH);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::DECLINE_RE_ROLL, 0, 0), &mut fx), Flow::Next);
        assert_eq!(c.dice.main_calls(), 1);
        assert_eq!(c.pos.board.state(P).map(|s| s.base()), Some(BADLY_HURT));
        // The engine's `bb2025_excludes_the_passive_swoop_actions_from_the_pro_offer` (REGENERATION from
        // REGENERATION_RE_ROLL_SOURCES): the acting player with Pro, no team re-roll left: no
        // prompt, the casualty is applied at once.
        let mut c = regenerating(&[3]);
        c.pos.g.home_playing = true;
        c.pos.turn[0].rerolls = 0;
        let mut skills = crate::state::SkillSet::EMPTY;
        skills.insert(crate::enums::SkillId::Regeneration);
        skills.insert(crate::enums::SkillId::Pro);
        c.pos.players[P as usize].set_skills(skills);
        c.pos.acting.slot = P;
        c.pos.acting.flags |= crate::state::ap::HAS_MOVED;
        let (_, flow) = started(&mut c, result_of(BADLY_HURT));
        assert_eq!((flow, c.dice.main_calls()), (Flow::Next, 1));
        assert_eq!(c.pos.board.state(P).map(|s| s.base()), Some(BADLY_HURT));
        // Used (the engine's `accepted_regen_reroll_spends_trr_and_rolls_fresh`):
        // the team re-roll is spent and a fresh die of 4 or more saves the player; a failed
        // one leaves the casualty.
        for (rolls, base) in [(&[3, 4], RESERVE), (&[3, 2], BADLY_HURT)] {
            let mut c = regenerating(rolls);
            c.pos.g.home_playing = true;
            let (mut e, flow) = started(&mut c, result_of(BADLY_HURT));
            assert_eq!(flow, Flow::Continue);
            let mut fx = Box::new(Fx::new());
            assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_RE_ROLL, 0, 0), &mut fx), Flow::Next);
            assert_eq!((c.dice.main_calls(), c.pos.turn[0].rerolls), (2, 1));
            assert_eq!(c.pos.board.state(P).map(|s| s.base()), Some(base));
        }
        use crate::enums::SkillId;
        // An unused Thinking Man's Troll (REGENERATION_RE_ROLL_SOURCES, the engine's
        // `thinking_mans_troll_re_rolls_regeneration_from_the_switch_on`): the prompt is raised for the
        // player of the other team too. The skill used: spent, a fresh die; declined: the
        // casualty stands; another skill is not held. The bare accept is the team re-roll,
        // which he has none of.
        for (answer, rolls, base, used) in [
            (Action::new(act::USE_SKILL, 1, SkillId::ThinkingMansTroll as i16), &[3, 5][..], RESERVE, true),
            (Action::new(act::USE_SKILL, 0, SkillId::ThinkingMansTroll as i16), &[3][..], BADLY_HURT, false),
            (Action::new(act::USE_RE_ROLL, 0, 0), &[3][..], BADLY_HURT, false),
        ] {
            let mut c = regenerating(rolls);
            let mut skills = crate::state::SkillSet::EMPTY;
            skills.insert(SkillId::Regeneration);
            skills.insert(SkillId::ThinkingMansTroll);
            c.pos.players[P as usize].set_skills(skills);
            let (mut e, flow) = started(&mut c, result_of(BADLY_HURT));
            assert_eq!((flow, e.p[STATE]), (Flow::Continue, status::FRESH));
            let mut fx = Box::new(Fx::new());
            assert_eq!(command(&mut c, &mut e, &answer, &mut fx), Flow::Next, "{answer:?}");
            assert_eq!(c.dice.main_calls() as usize, rolls.len());
            assert_eq!(c.pos.board.state(P).map(|s| s.base()), Some(base));
            assert_eq!(c.pos.used[P as usize].has(SkillId::ThinkingMansTroll), used);
        }
        // With Pro as well (the merge of the two lanes): Pro is never listed for REGENERATION
        // (`is_passive_re_roll_action`), so the skill alone raises the prompt and is spent.
        let mut c = regenerating(&[3, 5]);
        let mut skills = crate::state::SkillSet::EMPTY;
        skills.insert(SkillId::Regeneration);
        skills.insert(SkillId::ThinkingMansTroll);
        skills.insert(SkillId::Pro);
        c.pos.players[P as usize].set_skills(skills);
        let (mut e, flow) = started(&mut c, result_of(BADLY_HURT));
        assert_eq!((flow, e.p[STATE]), (Flow::Continue, status::FRESH));
        let used = Action::new(act::USE_SKILL, 1, SkillId::ThinkingMansTroll as i16);
        assert_eq!(command(&mut c, &mut e, &used, &mut Box::new(Fx::new())), Flow::Next);
        assert_eq!((c.dice.main_calls(), c.pos.board.state(P).map(|s| s.base())), (2, Some(RESERVE)));
        assert!(c.pos.used[P as usize].has(SkillId::ThinkingMansTroll));
        let mut c = regenerating(&[3]);
        let mut skills = crate::state::SkillSet::EMPTY;
        skills.insert(SkillId::Regeneration);
        skills.insert(SkillId::ThinkingMansTroll);
        c.pos.players[P as usize].set_skills(skills);
        let (mut e, _) = started(&mut c, result_of(BADLY_HURT));
        let block_skill = Action::new(act::USE_SKILL, 1, SkillId::Block as i16);
        assert_eq!(command(&mut c, &mut e, &block_skill, &mut Box::new(Fx::new())), Flow::Unported);
        // The REGENERATION bit without a held use left: not entered by the bridge, unported.
        let mut c = regenerating(&[3]);
        c.pos.turn[0].inducements = crate::state::ind::REGENERATION;
        assert_eq!((started(&mut c, result_of(BADLY_HURT)).1, c.dice.main_calls()), (Flow::Unported, 1));
        // A knock-out rolls nothing.
        let mut c = regenerating(&[]);
        c.pos.turn[0].apothecaries = 0;
        assert_eq!(started(&mut c, result_of(KNOCKED_OUT)).1, Flow::Next);
        // Getting Even with a keyword that is not held: refused at entry (m37 r15, asserted).
        let mut c = fallen(&[]);
        c.pos.g.options |= opt::ENABLE_GETTING_EVEN;
        c.pos.players[A as usize].get_even = keyword::UNHELD | 1 << 17;
        assert!(crate::entry::class_c(&c.pos).is_some());
        crate::entry::assert_refused_at_entry(Flow::Unported, || started(&mut c, block(SERIOUS_INJURY)).1);
        // A dead player and Masters of Undeath on the other team.
        let mut c = fallen(&[]);
        c.pos.g.masters_of_undeath = [true, false];
        assert_eq!(started(&mut c, block(RIP)).1, Flow::Next);
        let mut c = fallen(&[]);
        c.pos.g.masters_of_undeath = [false, true];
        assert_eq!(started(&mut c, block(SERIOUS_INJURY)).1, Flow::Next);
        // Its candidates not held (`fallen` holds none): refused at entry (m37 r15, asserted).
        let mut c = fallen(&[]);
        c.pos.g.masters_of_undeath = [false, true];
        assert!(crate::entry::raise_unheld(&c.pos).is_some());
        crate::entry::assert_refused_at_entry(Flow::Unported, || started(&mut c, block(RIP)).1);
    }

    /// bb2025 `handle_pump_up_block_casualty_grants_reroll`, `_non_block_injury_type_returns_false`,
    /// `_no_attacker_returns_false`: a block casualty by a standing player of the playing team
    /// with an unused Pump Up the Crowd gives his team a re-roll (and a drive one) and marks the
    /// skill used in the player's set; a knock-out, another injury type, a used skill, a prone
    /// attacker or one of the other team give nothing.
    #[test]
    fn pump_up_the_crowd_grants_a_team_re_roll() {
        use crate::enums::SkillId;
        let pumping = |base, kind: u8| {
            let mut pos = Position::blank();
            pos.board.set_coord(A, Coord::new(5, 5));
            pos.board.set_state(A, PState(crate::pstate::STANDING));
            let mut skills = crate::state::SkillSet::EMPTY;
            skills.insert(SkillId::PumpUpTheCrowd);
            pos.players[A as usize].set_skills(skills);
            pos.g.home_playing = is_home_slot(A);
            (pos, Injury { attacker: A, kind, mode: ApothecaryMode::Defender, ..result_of(base) })
        };
        let team = !is_home_slot(A) as usize;
        let (mut pos, injury) = pumping(SERIOUS_INJURY, kind::BLOCK);
        let before = pos.turn[team].rerolls;
        assert!(pump_up(&mut pos, injury));
        assert_eq!((pos.turn[team].rerolls, pos.turn[team].rerolls_pump_up_the_crowd_one_drive), (before + 1, 1));
        assert!(pos.used[A as usize].has(SkillId::PumpUpTheCrowd));
        // Used now: no second re-roll.
        assert!(!pump_up(&mut pos, injury));
        let (mut pos, injury) = pumping(KNOCKED_OUT, kind::BLOCK);
        assert!(!pump_up(&mut pos, injury));
        let (mut pos, injury) = pumping(RIP, kind::FOUL);
        assert!(!pump_up(&mut pos, injury));
        let (mut pos, injury) = pumping(RIP, kind::BLOCK);
        pos.board.set_state(A, PState(PRONE));
        assert!(!pump_up(&mut pos, injury));
        let (mut pos, injury) = pumping(RIP, kind::BLOCK);
        pos.g.home_playing = !pos.g.home_playing;
        assert!(!pump_up(&mut pos, injury));
        let (mut pos, injury) = pumping(RIP, kind::BLOCK);
        assert!(!pump_up(&mut pos, Injury { attacker: NO_SLOT, ..injury }));
        // Through the step: the casualty of a block goes on with the re-roll granted.
        let mut c = fallen(&[]);
        let mut skills = crate::state::SkillSet::EMPTY;
        skills.insert(SkillId::PumpUpTheCrowd);
        c.pos.players[A as usize].set_skills(skills);
        c.pos.board.set_state(A, PState(crate::pstate::STANDING));
        c.pos.g.home_playing = is_home_slot(A);
        let before = c.pos.turn[team].rerolls;
        let block = Injury { attacker: A, kind: kind::BLOCK, mode: ApothecaryMode::Defender, ..result_of(SERIOUS_INJURY) };
        assert_eq!(started(&mut c, block).1, Flow::Next);
        assert_eq!(c.pos.turn[team].rerolls, before + 1);
    }

    /// The engine's `a_failed_regeneration_offers_the_regeneration_inducement`: a failed
    /// Regeneration with a Mortuary Assistant left offers it ahead of the team re-roll; used, it
    /// is spent and Regeneration rolled again; declined, nothing is spent and the team re-roll is
    /// not asked for. The Plague Doctor comes second and spends a PLAGUE apothecary too.
    #[test]
    fn a_failed_regeneration_offers_the_regeneration_inducement() {
        use crate::state::ind;
        use crate::steps::init_inducement::ty;
        let regenerating = |rolls, mortuary: i8, plague: i8| {
            let mut c = fallen(rolls);
            let mut skills = crate::state::SkillSet::EMPTY;
            skills.insert(crate::enums::SkillId::Regeneration);
            c.pos.players[P as usize].set_skills(skills);
            c.pos.turn[0].rerolls = 1;
            c.pos.turn[0].mortuary_left = mortuary;
            c.pos.turn[0].plague_regen_left = plague;
            c.pos.turn[0].plague_doctors = plague;
            c.pos.turn[0].inducements = ind::REGENERATION;
            c
        };
        let answer = |c: &mut Ctx<Fixed>, e: &mut Entry, a: Action| {
            let mut fx = Box::new(Fx::new());
            command(c, e, &a, &mut fx)
        };
        // Offered, used, a 6: a RESERVE in his box, the assistant spent, no re-roll asked.
        let mut c = regenerating(&[1, 6], 1, 0);
        let (mut e, flow) = started(&mut c, result_of(RIP));
        assert_eq!((flow, c.dice.main_calls()), (Flow::Continue, 1));
        assert_eq!(e.p[STATE], status::WAIT_FOR_IGOR_USE);
        assert!(result(&e).unwrap().request);
        // Another type is not held; an answer elsewhere is not either.
        assert_eq!(answer(&mut c, &mut e.clone(), Action::new(act::USE_INDUCEMENT, ty::WIZARD, 0)), Flow::Unported);
        assert_eq!(answer(&mut c, &mut e, Action::new(act::USE_INDUCEMENT, ty::MORTUARY_ASSISTANT, 0)), Flow::Next);
        assert_eq!(c.dice.main_calls(), 2);
        assert_eq!((c.pos.turn[0].mortuary_left, c.pos.turn[0].inducements, c.pos.turn[0].rerolls), (0, 0, 1));
        assert_eq!((c.pos.board.state(P), c.pos.board.coord(P)), (Some(PState(RESERVE)), Coord::new(RSV_HOME_X, 0)));
        // Used, a 3: the casualty, no apothecary to ask.
        let mut c = regenerating(&[1, 3], 2, 0);
        let (mut e, _) = started(&mut c, result_of(RIP));
        assert_eq!(answer(&mut c, &mut e, Action::new(act::USE_INDUCEMENT, ty::MORTUARY_ASSISTANT, 0)), Flow::Next);
        assert_eq!((c.pos.turn[0].mortuary_left, c.pos.turn[0].inducements), (1, ind::REGENERATION));
        assert_eq!(c.pos.board.state(P), Some(PState(RIP)));
        // Declined: nothing spent, no die, the casualty.
        let mut c = regenerating(&[1], 1, 0);
        let (mut e, _) = started(&mut c, result_of(BADLY_HURT));
        assert_eq!(answer(&mut c, &mut e, Action::new(act::ACKNOWLEDGE, 0, 0)), Flow::Next);
        assert_eq!((c.dice.main_calls(), c.pos.turn[0].mortuary_left, c.pos.turn[0].rerolls), (1, 1, 1));
        assert_eq!(c.pos.board.state(P), Some(PState(BADLY_HURT)));
        // The Plague Doctor: offered without an assistant; used and failed, the apothecary
        // (the doctor's other use) is asked for.
        let mut c = regenerating(&[1, 2], 0, 2);
        let (mut e, _) = started(&mut c, result_of(SERIOUS_INJURY));
        assert_eq!(e.p[STATE], status::WAIT_FOR_IGOR_USE);
        assert_eq!(answer(&mut c, &mut e, Action::new(act::USE_INDUCEMENT, ty::PLAGUE_DOCTOR, 0)), Flow::Continue);
        assert_eq!((c.pos.turn[0].plague_regen_left, c.pos.turn[0].plague_doctors), (1, 1));
        assert_eq!(e.p[STATE], status::WAIT_FOR_APOTHECARY_USE | ST_PASSED);
        // Any REGENERATION type with a use left answers (here the doctor, not the one offered).
        let mut c = regenerating(&[1, 6], 1, 1);
        let (mut e, _) = started(&mut c, result_of(RIP));
        assert_eq!(answer(&mut c, &mut e, Action::new(act::USE_INDUCEMENT, ty::PLAGUE_DOCTOR, 0)), Flow::Next);
        assert_eq!((c.pos.turn[0].mortuary_left, c.pos.turn[0].plague_regen_left), (1, 0));
        assert_eq!(c.pos.turn[0].inducements, ind::REGENERATION);
    }

    /// `finish_tail`, Getting Even (the engine's `getting_even_keywords` tests and
    /// `a_serious_injury_pushes_getting_even` / `several_keywords_ask_the_coach`): only with the
    /// option, an attacker, a SERIOUS INJURY and a keyword the defender does not hate yet.
    #[test]
    fn getting_even_pushes_its_step_or_asks_for_the_keyword() {
        const HUMAN: u8 = 17;
        const ORC: u8 = 22;
        let block = |base| Injury { attacker: A, kind: kind::BLOCK, mode: ApothecaryMode::Defender, ..result_of(base) };
        let game = |keywords: u64, option: bool| {
            let mut c = fallen(&[]);
            if option {
                c.pos.g.options |= opt::ENABLE_GETTING_EVEN;
            }
            c.pos.players[A as usize].get_even = keywords;
            c
        };
        let run = |c: &mut Ctx<Fixed>, injury: Injury| {
            let mut e = with_mode(injury.mode);
            give(&mut e, ParamKey::InjuryResult, injury.pack());
            let mut fx = Box::new(Fx::new());
            let flow = start(c, &mut e, &mut fx);
            (e, flow, fx)
        };
        // No keyword, no SERIOUS INJURY, no option, no attacker: nothing.
        let (_, flow, fx) = run(&mut game(0, true), block(SERIOUS_INJURY));
        assert!(flow == Flow::Next && fx.pushed().is_empty());
        let (_, flow, fx) = run(&mut game(1 << HUMAN, true), block(BADLY_HURT));
        assert!(flow == Flow::Next && fx.pushed().is_empty());
        let (_, flow, fx) = run(&mut game(1 << HUMAN, false), block(SERIOUS_INJURY));
        assert!(flow == Flow::Next && fx.pushed().is_empty());
        let (_, flow, fx) = run(&mut game(1 << HUMAN, true), result_of(SERIOUS_INJURY));
        assert!(flow == Flow::Next && fx.pushed().is_empty());
        // One keyword: its step, and the next step.
        let mut c = game(1 << HUMAN, true);
        let (e, flow, fx) = run(&mut c, block(SERIOUS_INJURY));
        assert_eq!(flow, Flow::Next);
        assert_eq!(fx.pushed(), &[super::super::getting_even::entry(P, HUMAN)]);
        assert_eq!(e, with_mode(ApothecaryMode::Defender));
        assert_eq!(c.pos.board.state(P), Some(PState(SERIOUS_INJURY)));
        // A keyword the defender hates (his skill's value, or gained in this game) is left out.
        let mut c = game(1 << HUMAN | 1 << ORC, true);
        c.pos.players[P as usize].hates = 1 << HUMAN;
        let (_, flow, fx) = run(&mut c, block(SERIOUS_INJURY));
        assert_eq!((flow, fx.pushed()), (Flow::Next, &[super::super::getting_even::entry(P, ORC)][..]));
        let mut c = game(1 << HUMAN, true);
        assert!(c.pos.g.overlay.add(P, crate::state::ov::HATRED, HUMAN));
        let (_, flow, fx) = run(&mut c, block(SERIOUS_INJURY));
        assert!(flow == Flow::Next && fx.pushed().is_empty());
        // Several: the coach chooses; his answer pushes the step of the chosen keyword.
        let mut c = game(1 << HUMAN | 1 << ORC, true);
        let (mut e, flow, fx) = run(&mut c, block(SERIOUS_INJURY));
        assert_eq!(flow, Flow::Continue);
        assert!(fx.pushed().is_empty());
        assert_eq!(e.p[STATE] & ST_STATUS, status::WAIT_FOR_GETTING_EVEN);
        assert_eq!(c.pos.board.state(P), Some(PState(SERIOUS_INJURY)));
        // The apothecary answer and another player's keyword are not this prompt's.
        assert_eq!(answer(&mut c, &mut e.clone(), false), Flow::Unported);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e.clone(), &Action::new(act::KEYWORD_SELECTION, 4, ORC as i16), &mut fx), Flow::Unported);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::KEYWORD_SELECTION, P as i16, ORC as i16), &mut fx), Flow::Next);
        assert_eq!(fx.pushed(), &[super::super::getting_even::entry(P, ORC)]);
        assert_eq!(e, with_mode(ApothecaryMode::Defender));
        assert_eq!(c.dice.main_calls(), 0);
    }

    /// `sync_injury_result_updates_holders_of_the_same_result_only` (driver.rs): what the
    /// running step did to its result shows in the other holders of the mode; a step of
    /// another mode and a step without a result are left alone, and EndBlocking ends the walk.
    #[test]
    fn the_running_steps_result_is_shared_with_the_other_holders() {
        let injury = Injury { request: true, ..result_of(KNOCKED_OUT) };
        let holder = || {
            let mut h = with_mode(injury.mode);
            give(&mut h, ParamKey::InjuryResult, injury.pack());
            h
        };
        // The step goes on (no apothecary left: declined): the result as it was applied.
        let mut c = fallen(&[]);
        let mut e = holder();
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        let p = fx.published(0).unwrap();
        assert_eq!(p.key, ParamKey::InjuryResultShared);
        assert_eq!(fx.published(1), None);
        let mut h = holder();
        assert_eq!(set_param(&mut h, &p), Recv::Pass);
        assert_eq!(result(&h), Some(injury));
        assert_eq!(h.p[STATE], status::DO_NOT_USE_APOTHECARY | ST_PASSED);
        // Not a holder: another mode, or no result.
        let mut other = with_mode(ApothecaryMode::Defender);
        give(&mut other, ParamKey::InjuryResult, Injury { mode: ApothecaryMode::Defender, ..injury }.pack());
        let before = other;
        assert_eq!(set_param(&mut other, &p), Recv::Pass);
        assert_eq!(other, before);
        let mut empty = with_mode(injury.mode);
        let before = empty;
        assert_eq!(set_param(&mut empty, &p), Recv::Pass);
        assert_eq!(empty, before);
        assert_eq!(crate::steps::end_blocking::set_param(&mut Entry::new(StepId::EndBlocking), &p), Recv::Consumed);
        // A result of the 27-bit kinds (BlockStunned, injury bit 26) keeps its kind beside the
        // state bits.
        let block = Injury {
            mode: ApothecaryMode::Defender,
            kind: crate::injury::kind::BLOCK_STUNNED,
            attacker: 1,
            ..result_of(crate::pstate::STUNNED)
        };
        assert!(block.pack() >> 26 & 1 == 1);
        let mut e = with_mode(ApothecaryMode::Defender);
        give(&mut e, ParamKey::InjuryResult, block.pack());
        e.p[STATE] = status::DO_NOT_USE_APOTHECARY | ST_PASSED;
        let mut fx = Box::new(Fx::new());
        share(&e, &mut fx);
        let mut h = with_mode(ApothecaryMode::Defender);
        give(&mut h, ParamKey::InjuryResult, Injury { base: crate::pstate::PRONE, ..block }.pack());
        assert_eq!(set_param(&mut h, &fx.published(0).unwrap()), Recv::Pass);
        assert_eq!((result(&h), h.p[STATE]), (Some(block), status::DO_NOT_USE_APOTHECARY | ST_PASSED));
        // The step waits: the holders wait with it; healed: they hold the healed result.
        let mut c = fallen(&[]);
        c.pos.turn[0].apothecaries = 1;
        let mut e = holder();
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Continue);
        let mut h = holder();
        set_param(&mut h, &fx.published(0).unwrap());
        assert_eq!(h.p[STATE], status::WAIT_FOR_APOTHECARY_USE | ST_PASSED);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::USE_APOTHECARY, P as i16, 1), &mut fx), Flow::Next);
        set_param(&mut h, &fx.published(0).unwrap());
        assert_eq!(result(&h), Some(Injury { base: STUNNED, ..injury }));
        assert_eq!(h.p[STATE], status::RESULT_CHOICE | ST_PASSED);
    }

    /// USING_PILING_ON: `if (DEFENDER && !pilingOn) fShowReport = false`.
    #[test]
    fn no_piling_on_hides_the_defender_report() {
        let mut e = with_mode(ApothecaryMode::Defender);
        assert_eq!(give(&mut e, ParamKey::UsingPilingOn, 1), Recv::Pass);
        assert_eq!(e.phase, 0);
        assert_eq!(give(&mut e, ParamKey::UsingPilingOn, 0), Recv::Pass);
        assert_eq!(e.phase, PH_HIDE_REPORT);
        // Nothing shows it again.
        assert_eq!(give(&mut e, ParamKey::UsingPilingOn, 1), Recv::Pass);
        assert_eq!(e.phase, PH_HIDE_REPORT);
        let mut e = with_mode(ApothecaryMode::Attacker);
        assert_eq!(give(&mut e, ParamKey::UsingPilingOn, 0), Recv::Pass);
        assert_eq!(e.phase, 0);
    }

    /// The poisoned flags are stored whatever the mode; foreign keys leave the entry alone.
    #[test]
    fn the_poisoned_flags_are_stored() {
        let mut e = with_mode(ApothecaryMode::HitPlayer);
        assert_eq!(give(&mut e, ParamKey::DefenderPoisoned, 1), Recv::Pass);
        assert_eq!(give(&mut e, ParamKey::AttackerPoisoned, 1), Recv::Pass);
        assert_eq!(e.phase, PH_DEFENDER_POISONED | PH_ATTACKER_POISONED);
        assert_eq!(give(&mut e, ParamKey::DefenderPoisoned, 0), Recv::Pass);
        assert_eq!(e.phase, PH_ATTACKER_POISONED);
        let before = e;
        assert_eq!(give(&mut e, ParamKey::EndTurn, 1), Recv::Pass);
        assert_eq!(e, before);
    }

    /// The raise slot of the away team in [`raising`]: its twelfth player.
    const RAISED: Slot = 43;

    fn candidate(ma: i8) -> crate::state::PlayerData {
        crate::state::PlayerData::new([ma, 3, 3, 0, 8], crate::state::SkillSet::EMPTY, crate::props::PropSet::EMPTY)
    }

    /// P (home) is blocked by A (away); the away team has Masters of Undeath, eleven players, a
    /// reserve in its box, and `n` raise positions (MA 4, 5, ..) held.
    fn raising(n: u8, missing: bool) -> Ctx<Fixed> {
        let mut c = fallen(&[]);
        c.pos.g.team_players = [11, 11];
        c.pos.g.masters_of_undeath = [false, true];
        c.pos.acting.action = Some(PlayerAction::Block);
        c.pos.board.set_state(33, PState(RESERVE));
        c.pos.board.set_coord(33, Coord::new(RSV_AWAY_X, 0));
        let mut r = crate::players::Raise::NONE;
        r.held = [false, true];
        r.n = [0, n];
        r.missing = [false, missing];
        r.slot = [NO_SLOT, RAISED];
        for i in 0..n as usize {
            r.cands[1][i] = candidate(4 + i as i8);
        }
        c.pos.players.set_raise(r);
        c
    }

    fn dead(c: &mut Ctx<Fixed>) -> (Entry, Flow, Box<Fx>) {
        let injury = Injury { attacker: A, kind: kind::BLOCK, mode: ApothecaryMode::Defender, ..result_of(RIP) };
        let mut e = with_mode(injury.mode);
        give(&mut e, ParamKey::InjuryResult, injury.pack());
        let mut fx = Box::new(Fx::new());
        let flow = start(c, &mut e, &mut fx);
        (e, flow, fx)
    }

    fn nobody_raised(c: &Ctx<Fixed>) -> bool {
        c.pos.g.raised == [false; 2] && c.pos.g.team_players == [11, 11] && c.pos.board.state(RAISED).is_none()
    }

    /// `a_bb2025_rip_raises_a_lineman_onto_the_other_team_but_bb2020_does_not` (khemri, one
    /// Lineman-keyword position): the dead player is raised onto the other team at once, as
    /// its next player (`raise_player`: `raised_dead` + 1, appended, RESERVE, in his box with a
    /// new stamp), and the step goes on. No die.
    #[test]
    fn a_rip_raises_a_lineman_onto_the_other_team() {
        let mut c = raising(1, false);
        let stamps = c.pos.board.arrival_counter();
        let (e, flow, fx) = dead(&mut c);
        assert_eq!(flow, Flow::Next);
        assert_eq!(e, with_mode(ApothecaryMode::Defender));
        assert!(fx.published(0).is_some());
        assert_eq!(c.pos.board.state(P), Some(PState(RIP)));
        assert_eq!((c.pos.g.raised, c.pos.g.team_players), ([false, true], [11, 12]));
        assert_eq!(c.pos.board.state(RAISED), Some(PState(RESERVE)));
        assert_eq!(c.pos.board.coord(RAISED), Coord::new(RSV_AWAY_X, 1));
        // The dead player's box and then the raised player's: two new stamps.
        assert_eq!(c.pos.board.arrival(RAISED), stamps + 2);
        assert_eq!(c.pos.players[RAISED as usize], candidate(4));
        assert_eq!(c.pos.players.cell(), [0, 1]);
        assert_eq!(c.dice.main_calls(), 0);
        // A Thrall (a Vampire Lord's team) is MISSING, in the missing box.
        let mut c = raising(1, true);
        assert_eq!(dead(&mut c).1, Flow::Next);
        assert_eq!(c.pos.board.state(RAISED), Some(PState(MISSING)));
        assert_eq!(c.pos.board.coord(RAISED), Coord::new(crate::geom::MNG_AWAY_X, 0));
        // A roster without a raise position raises nobody.
        let mut c = raising(0, false);
        assert_eq!(dead(&mut c).1, Flow::Next);
        assert!(nobody_raised(&c));
    }

    /// `a_bb2025_raise_with_two_positions_asks_once_and_raises_once` (undead: Zombie, Skeleton):
    /// nothing is raised before the raising coach answers; his answer raises the chosen
    /// position once, and the step goes on.
    #[test]
    fn a_raise_with_two_positions_asks_once_and_raises_once() {
        let mut c = raising(2, false);
        let (mut e, flow, fx) = dead(&mut c);
        assert_eq!(flow, Flow::Continue);
        assert_eq!(e.phase & PH_RAISE_ASKED, PH_RAISE_ASKED);
        assert!(fx.published(0).is_some());
        assert!(nobody_raised(&c));
        assert_eq!(c.pos.board.state(P), Some(PState(RIP)));
        // The result stays as it was applied (the engine's JSON shows it).
        assert_eq!(result(&e).map(|i| i.base), Some(RIP));
        // Not this prompt's answers: the other team, a third position, another command.
        let mut fx = Box::new(Fx::new());
        for a in [
            Action::new(act::POSITION_SELECTION, 0, 1),
            Action::new(act::POSITION_SELECTION, 2, 0),
            Action::new(act::USE_APOTHECARY, P as i16, 0),
        ] {
            let mut c2 = raising(2, false);
            let (mut e2, _, _) = dead(&mut c2);
            assert_eq!(command(&mut c2, &mut e2, &a, &mut fx), Flow::Unported, "{a:?}");
        }
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::POSITION_SELECTION, 1, 0), &mut fx), Flow::Next);
        assert_eq!(e, with_mode(ApothecaryMode::Defender));
        assert_eq!((c.pos.g.raised, c.pos.g.team_players), ([false, true], [11, 12]));
        assert_eq!(c.pos.players[RAISED as usize], candidate(5));
        assert_eq!(c.pos.board.coord(RAISED), Coord::new(RSV_AWAY_X, 1));
        // A position answer without the prompt is not held.
        let mut c = fallen(&[]);
        let (mut e, _) = started(&mut c, Injury { request: true, ..result_of(SERIOUS_INJURY) });
        c.pos.turn[0].apothecaries = 1;
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &Action::new(act::POSITION_SELECTION, 0, 0), &mut fx), Flow::Unported);
    }

    /// The gates (`can_raise_dead`, `can_raise_infected_players_in`): a strong dead player, one
    /// who cannot be raised, a team that raised already, no Masters of Undeath; the infected
    /// raise only from a block of an attacker with `allowsRaisingLineman`, not of a Big Guy nor
    /// of a player who cancels it. A raise whose candidates are not held is unported.
    #[test]
    fn the_raise_gates() {
        use crate::props::PropSet;
        let prop_set = |p: crate::props::Prop| {
            let mut s = PropSet::EMPTY;
            s.0[(p.0 >> 6) as usize] |= 1 << (p.0 & 63);
            s
        };
        let no_raise = |c: &mut Ctx<Fixed>| {
            assert_eq!(dead(c).1, Flow::Next);
            assert!(nobody_raised(c));
        };
        let mut c = raising(1, false);
        c.pos.players[P as usize].stats[stat::ST] = 5;
        no_raise(&mut c);
        let mut c = raising(1, false);
        c.pos.players[P as usize].set_temp_props(prop_set(prop::PREVENT_RAISE_FROM_DEAD));
        no_raise(&mut c);
        let mut c = raising(1, false);
        c.pos.g.raised = [false, true];
        assert_eq!(dead(&mut c).1, Flow::Next);
        assert_eq!(c.pos.board.state(RAISED), None);
        // The other team's Masters of Undeath raise nothing for this one.
        let mut c = raising(1, false);
        c.pos.g.masters_of_undeath = [true, false];
        no_raise(&mut c);
        // Infected: the attacker's property, a block action.
        let infected = || {
            let mut c = raising(1, false);
            c.pos.g.masters_of_undeath = [false, false];
            c.pos.players[A as usize].set_temp_props(prop_set(prop::ALLOWS_RAISING_LINEMAN));
            c.pos.players[P as usize].stats[stat::ST] = 5;
            c
        };
        let mut c = infected();
        assert_eq!(dead(&mut c).1, Flow::Next);
        assert_eq!(c.pos.g.raised, [false, true]);
        for action in [PlayerAction::Blitz, PlayerAction::ViciousVines] {
            let mut c = infected();
            c.pos.acting.action = Some(action);
            assert_eq!(dead(&mut c).1, Flow::Next);
            assert_eq!(c.pos.g.raised, [false, true]);
        }
        let mut c = infected();
        c.pos.acting.action = Some(PlayerAction::Foul);
        no_raise(&mut c);
        let mut c = infected();
        c.pos.players[P as usize].keywords = 1 << keyword::BIG_GUY;
        no_raise(&mut c);
        let mut c = infected();
        c.pos.players[P as usize].set_temp_props(prop_set(prop::CANCELS_ALLOWS_RAISING_LINEMAN));
        no_raise(&mut c);
        // Not held: refused at entry (m37 r15, entry::raise_unheld); the slot taken (impossible
        // for held candidates): class a.
        let mut c = raising(1, false);
        let mut r = *c.pos.players.raise();
        r.held = [false; 2];
        c.pos.players.set_raise(r);
        assert!(crate::entry::raise_unheld(&c.pos).is_some());
        crate::entry::assert_refused_at_entry(Flow::Unported, || dead(&mut c).1);
        let mut c = raising(1, false);
        c.pos.g.team_players = [11, 10];
        crate::entry::assert_impossible(Flow::Unported, || dead(&mut c).1);
    }

    /// (m37 ledger) Plague Ridden (`allowsRaisingLineman`): an attacker with the skill who kills
    /// a player in a block raises him onto his own team (`canRaiseInfectedPlayers`: nobody raised
    /// yet, the attacker's property, the dead player no Big Guy), with no Masters of Undeath and
    /// whatever the dead player's strength; without the skill, or from a foul (bb2025
    /// PLAGUE_RIDDEN_BLOCK_ONLY), nobody is raised. engine: injury_mechanic.rs
    /// `can_raise_infected_players_in`.
    // Java: ffb-common/src/main/java/com/fumbbl/ffb/skill/mixed/PlagueRidden.java
    // Java: ffb-common/src/main/java/com/fumbbl/ffb/mechanics/bb2025/InjuryMechanic.java
    #[test]
    fn plague_ridden_raises_the_player_it_kills_in_a_block() {
        let plague = |skill: bool, action: PlayerAction| {
            let mut c = raising(1, false);
            c.pos.g.masters_of_undeath = [false, false];
            c.pos.players[P as usize].stats[stat::ST] = 5;
            c.pos.acting.action = Some(action);
            if skill {
                let mut s = crate::state::SkillSet::EMPTY;
                s.insert(crate::enums::SkillId::PlagueRidden);
                c.pos.players[A as usize].set_skills(s);
            }
            c
        };
        let mut c = plague(true, PlayerAction::Block);
        assert!(c.pos.players[A as usize].has_prop(prop::ALLOWS_RAISING_LINEMAN));
        assert_eq!(dead(&mut c).1, Flow::Next);
        assert_eq!((c.pos.g.raised, c.pos.g.team_players), ([false, true], [11, 12]));
        assert_eq!(c.pos.board.state(RAISED), Some(PState(RESERVE)));
        assert_eq!(c.dice.main_calls(), 0);
        for (skill, action) in [(false, PlayerAction::Block), (true, PlayerAction::Foul)] {
            let mut c = plague(skill, action);
            assert_eq!(dead(&mut c).1, Flow::Next);
            assert!(nobody_raised(&c), "skill {skill} action {action:?}");
        }
    }
}
