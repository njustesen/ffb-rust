//! bb2025 `StepSpecialEffect`: `ffb-engine/src/step/bb2025/special/step_special_effect.rs`, the
//! first step of the SpecialEffect sequence, for the bomb (DWARFEN_GRIT and
//! BOMB_TURNOVER_WHEN_DOWN on; the options `bombTeamMateKnockDownCausesTurnover` and
//! `bomberPlacedProneIgnoresTurnover` decide the suppression of the turnover,
//! [`suppress_end_turn`]).
//!
//! No player: the next step. Else whether the player stands (not prone or stunned) and is
//! active is read first; with `rollForEffect` one d6, the effect works on 4 or more, else the
//! failure label. The bomb: the injury (`injury::handle_bomb`, the mode SPECIAL_EFFECT, no
//! attacker; a Ball & Chain player's armour broken without dice) goes out in a steady-footing
//! context with the deferred drop
//! (`injury::Sfc::DropFromBomb`: the active flag from before and whether the drop causes the
//! turnover, `causes_turnover`); the bomb's END_TURN waits for that drop.
//!
//! A bomb that gives its bombardier SPP (`InjuryTypeBombWithModifierForSpp`: a bombardier with
//! `grantsSppFromSpecialActionsCas` hits a player of the other team) has the bombardier as the
//! injury's attacker (`injury::kind::BOMB_FOR_SPP`).
//!
//! The fireball (12-25 inducement round): the same roll; the injury (`injury::handle_fireball`,
//! the mode SPECIAL_EFFECT, no attacker) goes out in a plain steady-footing context
//! (`Sfc::Drop`, eligible for Safe Pair of Hands); no END_TURN.
//!
//! The zap (12-26): one d6 with `rollForEffect`, a 6 or above 1 and at least the player's
//! strength; the player becomes the frog ([`zapped`], a remade players' table), the ball on his
//! square scatters, a standing player of the acting team ends the turn ([`zap_player`]).
//!
//! Unported, each at its branch: lightning (dead in bb2025: no spell carries it); a zap of a
//! player whose temporaries are not known or with a gained Hatred, or whose table cannot be
//! remade (each impossible, asserted: m37 r14, r18, lane T r16); an
//! injury `injury::handle_fireball` or `injury::handle_bomb` does not hold.
//!
//! Payload: the failure label, the player (slot + 1), `rollForEffect`, the effect (its index in
//! [`seqs::special_effect_key::NAMES`] + 1, 0 = none).

use crate::board::{is_home_slot, Slot, NO_SLOT, SLOTS};
use crate::dice::{Dice, RollKind};
use crate::enums::{Label, ParamKey, TurnMode};
use crate::injury::{handle_bomb, handle_fireball, DropCtx, Sfc};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::prop;
use crate::rules::Ctx;
use crate::seqs::special_effect_key;
use crate::stack::Entry;
use crate::geom::Coord;
use crate::state::{opt, PlayerData, Position};
use crate::steps::catch_scatter_throw_in::mode as catch_mode;
use crate::steps::{Field, FieldKind, NO_PLAYER};

pub const GOTO_ON_FAILURE: usize = 0;
/// `player_id`: slot + 1, 0 = none.
pub const PLAYER: usize = 1;
pub const FLAGS: usize = 2;
pub const F_ROLL_FOR_EFFECT: i16 = 1 << 0;
/// `special_effect`: the index in `special_effect_key::NAMES` + 1, 0 = none.
pub const EFFECT: usize = 3;

pub const FIELDS: &[Field] = &[
    Field::label("gotoLabelOnFailure", GOTO_ON_FAILURE),
    Field::new("playerId", PLAYER, FieldKind::Player, 0).plus_one(),
    Field::bit("rollForEffect", FLAGS, 0),
    Field::new("specialEffect", EFFECT, FieldKind::Names(special_effect_key::NAMES), 0).plus_one(),
];
pub const UNSET: &[&str] = &[];

/// `start` = `handle_command` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    if e.p[PLAYER] == 0 {
        return Flow::Next;
    }
    let slot = (e.p[PLAYER] - 1) as Slot;
    let state = ctx.pos.board.state(slot);
    let is_standing = state.map_or(true, |s| !s.is_prone_or_stunned());
    let was_active = state.is_some_and(|s| s.is_active());
    let fireball = e.p[EFFECT] == special_effect_key::FIREBALL as i16 + 1;
    let zap = e.p[EFFECT] == special_effect_key::ZAP as i16 + 1;
    if e.p[FLAGS] & F_ROLL_FOR_EFFECT != 0 {
        let roll = ctx.dice.d6(RollKind::Other);
        // `is_special_effect_successful`: the bomb and the fireball on 4 or more; the zap on a 6,
        // or above 1 and at least the player's strength.
        let success = if zap {
            roll == 6 || (roll > 1 && roll >= ctx.pos.players[slot as usize].stats[crate::state::stat::ST] as i32)
        } else if e.p[EFFECT] == special_effect_key::BOMB as i16 + 1 || fireball {
            roll >= 4
        } else {
            // (a) The bomb and the wizard (fireball, zap: `wizard` refuses lightning before it
            // pushes the step) are the only pushers.
            debug_assert!(false, "a special effect the fast core never pushes");
            return Flow::Unported;
        };
        if !success {
            return Flow::Goto(Label::from_u8(e.p[GOTO_ON_FAILURE] as u8));
        }
    }
    match e.p[EFFECT] {
        0 => return Flow::Next,
        _ if zap => return zap_player(ctx, slot, is_standing, fx),
        v if v == special_effect_key::BOMB as i16 + 1 => {}
        _ if fireball => {
            // `InjuryTypeFireball`; the context `DropPlayerContext::with_injury(result, player,
            // SPECIAL_EFFECT, true)`. No END_TURN for the fireball.
            let Some(injury) = handle_fireball(ctx, slot) else {
                // `handle_fireball` refuses only Dwarfen Grit and the bb2016 card properties.
                debug_assert!(false, "Dwarfen Grit and the bb2016 properties are refused at entry (entry::class_c)");
                return Flow::Unported;
            };
            let d = DropCtx {
                injury,
                end_turn: false,
                eligible_for_safe_pair_of_hands: true,
                requires_armour_break: false,
                already_dropped: false,
                end_turn_without_knockdown: false,
            };
            fx.publish(ParamKey::SteadyFootingContext, Sfc::Drop(d).pack());
            return Flow::Next;
        }
        _ => {
            debug_assert!(false, "a special effect the fast core never pushes");
            return Flow::Unported;
        }
    }
    let pos = &ctx.pos;
    let bomber = pos.g.original_bombardier;
    // `bombardier_gets_spp`: the bomb of the other team's bombardier with the property is
    // `InjuryTypeBombWithModifierForSpp`, the bombardier its attacker.
    let for_spp = bomber != NO_SLOT
        && (bomber as usize) < SLOTS
        && is_home_slot(bomber) != is_home_slot(slot)
        && pos.players[bomber as usize].has_prop(prop::GRANTS_SPP_FROM_SPECIAL_ACTIONS_CAS);
    let Some(injury) = handle_bomb(ctx, slot, if for_spp { bomber } else { NO_SLOT }) else {
        // `handle_bomb` refuses only Dwarfen Grit and the bb2016 card properties.
        debug_assert!(false, "Dwarfen Grit and the bb2016 properties are refused at entry (entry::class_c)");
        return Flow::Unported;
    };
    let causes_turnover = causes_turnover(&ctx.pos, slot, is_standing);
    fx.publish(ParamKey::SteadyFootingContext, Sfc::DropFromBomb { injury, was_active, causes_turnover }.pack());
    Flow::Next
}

/// The player `p` zapped (`Game::add_zapped_player`): the bb2025 frog's stats (MA 5, ST 1,
/// AG 2, PA 0, AV 5) and skills (Dodge, No Ball, Titchy, Stunty, Very Long Legs, Leap: his own
/// starting and extra skills gone), no keywords, no lineman, no thrall; his niggling injuries,
/// his type and (none here: [`Raise::zap_plain`](crate::players::Raise::zap_plain)) his
/// temporary skills, properties and modifiers stay. The per-player values of skills he no
/// longer has go back to what a player without them reads.
pub fn zapped(p: &PlayerData) -> PlayerData {
    use crate::enums::SkillId;
    let mut skills = crate::state::SkillSet::EMPTY;
    for s in [SkillId::Dodge, SkillId::NoBall, SkillId::Titchy, SkillId::Stunty, SkillId::VeryLongLegs, SkillId::Leap] {
        skills.insert(s);
    }
    let mut d = PlayerData::new([5, 1, 2, 0, 5], skills, crate::props::PropSet::EMPTY);
    d.niggling = p.niggling;
    d.star = p.star;
    d
}

/// The ZAP branch (a player whose zap is held): the players' table with the frog in his slot
/// (`Players::remade`), the player before the zap held for the unzap at the drive end
/// (`Raise::with_zapped`, 12-26), the zapped bit; the ball on his square scatters
/// (CATCH_SCATTER_THROW_IN_MODE SCATTER_BALL); standing, a player of the acting team ends the
/// turn. The frog keeps a prayer's temporaries ([`Raise::temps`](crate::players::Raise::temps),
/// `temp::apply`). (m37 r14: a gained Hatred and a frog who cannot take the code are
/// impossible, asserted; m37 r18 a tracked grant's holder, m37 lane T r16 a player whose
/// temporaries are not known: impossible, asserted.) (m37 round 9: a frog zapped again is held; more zaps than `players::ZAP_HELD` are
/// refused at entry.)
fn zap_player<D: Dice>(ctx: &mut Ctx<D>, slot: Slot, is_standing: bool, fx: &mut Fx) -> Flow {
    let pos = &mut ctx.pos;
    let s = slot as usize;
    // The Dodgy Snack and the Baleful Hex stay on the frog as overlay entries (the engine's frog
    // keeps the temporary modifiers and properties; the overlay applies them to the frog's
    // stats, `Position::ma` / `av` / `has_to_miss_turn`). A gained Hatred is a seriously
    // injured player's, who is out of the game.
    // (m37 r14) A frog's temporaries are his original's, known by his bit (`Raise::zap_plain`,
    // set by the zap and by the conversion).
    if s >= SLOTS || pos.g.overlay.entries().iter().any(|x| x.slot == slot && x.kind == crate::state::ov::HATRED) {
        // (a) The wizard zaps a player on the pitch; a gained Hatred is a seriously injured
        // player's (`ov::HATRED`), who is out of the game.
        debug_assert!(false, "a zap of a player off the pitch");
        return Flow::Unported;
    }
    // (m37 lane T r16, class a) The temporaries a bb2025 player can hold at a zap: the six
    // player prayers (Stiletto, Iron Man, Greasy Cleats, Knuckle Dusters, Bad Habits, Blessed
    // Statue / Blessing of Nuffle: a `temp` bit each, each prayer at most once a game, so no bit
    // is set twice), Intensive Training's one skill (bits 8-15, once a game), and apart from the
    // code: the Wisdom grant (the table's `wisdom`), a tracked grant (its `grant`; its holder is
    // never zapped), the Getting Even Hatred, the Dodgy Snack and the Baleful Hex (the overlay).
    // Two for One is bb2020 (refused at entry), cards are off. So the code misses nothing, and
    // every maker keeps it known: the start (every player plain), a prayer (`Raise::with_temp`
    // with its nonzero code), a hire or rookie (plain), a player moving down a slot
    // (`buy_inducements::remove_player` moves his bit and code with him), the zap (the frog's
    // bit) and the unzap (`Raise::unzap`), and the conversion (`raise_of` refuses a temporary
    // the codes do not hold).
    if !pos.players.raise().temps_known(slot) {
        debug_assert!(false, "a zapped player whose temporaries the table does not know");
        return Flow::Unported;
    }
    // (m37 round 11) The player who holds the Wisdom grant: the frog keeps it (the engine's
    // ZappedPlayer keeps the original's temporary skills, the Wisdom enhancement among them), so
    // the zap is made in the table without it and the grant taken again on the frog
    // (`Players::keep_wisdom`; none of the four Wisdom skills is a frog's). The original kept for
    // the unzap is the one without it (the turn start takes it from the frog before the unzap).
    let mut from = pos.players;
    // (m37 r14) Any zap while a Wisdom grant is held is made in the table without it and the
    // grant taken again (`keep_wisdom`) in the zapped table: the turn start's `unwisdom` then
    // finds the frog's table, so the drive end unzaps him.
    let regrant = match from.wisdom() {
        Some(w) => {
            let removed = from.unwisdom();
            debug_assert!(removed, "a Wisdom table that does not know the table without the grant");
            if !removed {
                return Flow::Unported;
            }
            Some(w)
        }
        None => None,
    };
    let mut t: crate::players::Table = from.to_table();
    // The player before the zap, put back at the drive end with his temporaries
    // (`Raise::zap_slot`; a frog zapped again takes a second entry). Every entry taken is
    // refused at entry (m37 round 9: `players::ZAP_HELD` is the game's bound, `entry::zaps_possible`).
    let Some(raise) = from.raise().with_zapped(slot, t[s]) else {
        debug_assert!(false, "more zaps than players::ZAP_HELD are refused at entry (entry::class_c)");
        return Flow::Unported;
    };
    // The frog keeps the temporaries (`Raise::temps`, the prayers' enhancements).
    // (m37 r14) A plain player's code is 0; a frog's bit says his code is known.
    let code = raise.temps[s];
    let Some(frog) = crate::players::temp::apply(&zapped(&t[s]), code) else {
        // (a) A code is made by `temp::gain` / `prayer::learn` on the original; it fails on a
        // player only for a valued skill he has or a second Loner, and the frog has neither
        // (no valued skill, no Loner).
        debug_assert!(false, "a frog who cannot take his original's temporaries");
        return Flow::Unported;
    };
    t[s] = frog;
    // The frog carries his original's code, known (`Raise::zap_plain` of a frog).
    // (m37 r18, class a) No tracked skill enhancement is held at a zap. The zap is the wizard's
    // spell, cast only in the END_OF_OWN_TURN and END_OF_OPPONENT_TURN inducement windows
    // (init_inducement.rs: SPELL is offered there only), which StepEndFeeding pushes after
    // `mark_skills_tracked_outside_of_activation_and_remove_effects` took the acting player's
    // enhancement away (end_feeding.rs `remove_tracked_effects`). Every tracked grant is made to
    // the acting player (select_blitz_target, the Incorporeal and Hail Mary arms of
    // init_selecting) and taken away before he stops acting: at his EndFeeding, at the blitz
    // target's removal (select_blitz_target_end, remove_target_selection_state) or at the
    // deselect of an unmoved player (init_selecting `deselect`); a player who acted and is left
    // for another ends his action through EndFeeding. The one other change of the acting player
    // inside an activation is the Swoop of a thrown team-mate (swoop.rs), and its thrower holds
    // no tracked grant: the grants come with a Blitz, a Gaze selection, a Hail Mary pass or
    // Incorporeal, and the one Incorporeal player (the star Gretchen Wächter) has no Throw
    // Team-Mate and cannot learn it (a star has no skill categories: Intensive Training offers
    // him nothing). So the zapped table has no tracked grant to keep; the Wisdom grant is kept
    // above. The table maker makes every table with valid raise candidates (`with_zapped`'s).
    if from.grant().is_some() {
        debug_assert!(false, "a zap while a tracked skill enhancement is held");
        return Flow::Unported;
    }
    let Some(mut players) = from.remade_plain(&t, &raise, 1u64 << s) else {
        debug_assert!(false, "a zapped table the table maker cannot make");
        return Flow::Unported;
    };
    if let Some(w) = regrant {
        if !players.keep_wisdom(w) {
            debug_assert!(false, "a frog who cannot keep the Wisdom grant");
            return Flow::Unported;
        }
    }
    pos.players = players;
    pos.g.zapped[s / crate::board::TEAM_SLOTS] |= 1 << (s % crate::board::TEAM_SLOTS);
    let at = pos.board.coord(slot);
    let at = if at.is_none() { Coord::new(0, 0) } else { at };
    if pos.g.ball.is_some() && pos.g.ball == at {
        fx.publish(ParamKey::CatchScatterThrowInMode, catch_mode::SCATTER_BALL as i32 - 1);
    }
    if is_standing {
        let acting = match pos.g.turn_mode {
            TurnMode::BombHome | TurnMode::BombHomeBlitz => is_home_slot(slot),
            TurnMode::BombAway | TurnMode::BombAwayBlitz => !is_home_slot(slot),
            _ => is_home_slot(slot) == pos.g.home_playing,
        };
        if acting {
            fx.publish(ParamKey::EndTurn, 1);
        }
    }
    Flow::Next
}

/// `suppress_end_turn` of the bomb branch: with `bombTeamMateKnockDownCausesTurnover` off,
/// suppressed unless the player hit is of the bomb's team (BOMB_HOME / BOMB_HOME_BLITZ, the
/// away twins) and on the ball's square (the player's square, (0,0) off the pitch); then the
/// original bombardier hit is never suppressed unless `bomberPlacedProneIgnoresTurnover`.
pub fn suppress_end_turn(pos: &Position, slot: Slot) -> bool {
    let mut suppress = false;
    if pos.g.options & opt::BOMB_TEAM_MATE_KNOCK_DOWN_CAUSES_TURNOVER == 0 {
        let from_bomb_team = match pos.g.turn_mode {
            TurnMode::BombHome | TurnMode::BombHomeBlitz => is_home_slot(slot),
            TurnMode::BombAway | TurnMode::BombAwayBlitz => !is_home_slot(slot),
            _ => false,
        };
        let at = pos.board.coord(slot);
        let at = if at.is_none() { Coord::new(0, 0) } else { at };
        let has_ball = pos.g.ball.is_some() && pos.g.ball == at;
        suppress = !(from_bomb_team && has_ball);
    }
    if slot == pos.g.original_bombardier && pos.g.options & opt::BOMBER_PLACED_PRONE_IGNORES_TURNOVER == 0 {
        suppress = false;
    }
    suppress
}

/// `causes_turnover` (BOMB_TURNOVER_WHEN_DOWN): not standing or [`suppress_end_turn`], none;
/// else a player of the bomb's team in BOMB_HOME and BOMB_AWAY, else of the playing team.
pub fn causes_turnover(pos: &Position, slot: Slot, is_standing: bool) -> bool {
    if !is_standing || suppress_end_turn(pos, slot) {
        return false;
    }
    match pos.g.turn_mode {
        TurnMode::BombHome => is_home_slot(slot),
        TurnMode::BombAway => !is_home_slot(slot),
        _ => is_home_slot(slot) == pos.g.home_playing,
    }
}

/// `set_parameter`; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::PlayerId => {
            e.p[PLAYER] = if p.v == NO_PLAYER as i32 {
                0
            } else if p.v >= 0 && p.v < SLOTS as i32 {
                p.v as i16 + 1
            } else {
                // (a) The bomb and the wizard publish a player or none.
                debug_assert!(false, "a PLAYER_ID that is no slot");
                return Recv::Unknown;
            }
        }
        ParamKey::RollForEffect => e.p[FLAGS] = e.p[FLAGS] & !F_ROLL_FOR_EFFECT | if p.v != 0 { F_ROLL_FOR_EFFECT } else { 0 },
        ParamKey::GotoLabelOnFailure => e.p[GOTO_ON_FAILURE] = p.v as i16,
        ParamKey::SpecialEffectKey => {
            if p.v < 0 || p.v >= special_effect_key::NAMES.len() as i32 {
                // (a) Every pusher names a key of the table.
                debug_assert!(false, "a SPECIAL_EFFECT_KEY off the table");
                return Recv::Unknown;
            }
            e.p[EFFECT] = p.v as i16 + 1;
        }
        _ => {}
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::{ApothecaryMode, SkillId, StepId};
    use crate::geom::{Coord, Path};
    use crate::injury::kind;
    use crate::pstate::{PState, BIT_ACTIVE, PRONE, STANDING};
    use crate::state::SkillSet;

    const BOMBER: Slot = 1;
    const MATE: Slot = 2;
    const OPP: Slot = 40;

    fn game(seed: u64) -> Ctx<SeededDice> {
        let mut pos = Position::blank();
        pos.g.home_playing = true;
        pos.g.turn_mode = TurnMode::BombHome;
        pos.g.original_bombardier = BOMBER;
        for (s, x) in [(BOMBER, 5), (MATE, 6), (OPP, 7)] {
            pos.board.set_coord(s, Coord::new(x, 5));
            pos.board.set_state(s, PState(STANDING | BIT_ACTIVE));
            pos.players[s as usize].stats[crate::state::stat::AV] = 9;
        }
        Ctx { pos, dice: SeededDice::new(seed), path: Path::EMPTY }
    }

    fn step(player: Slot, roll: bool) -> Entry {
        let mut e = Entry::new(StepId::SpecialEffect);
        for (key, v) in [
            (ParamKey::SpecialEffectKey, special_effect_key::BOMB),
            (ParamKey::PlayerId, player as i32),
            (ParamKey::RollForEffect, roll as i32),
            (ParamKey::GotoLabelOnFailure, Label::END_SPECIAL_EFFECT as i32),
        ] {
            assert_eq!(set_param(&mut e, &Param { key, v }), Recv::Pass);
        }
        e
    }

    fn context(fx: &Fx) -> Option<Sfc> {
        let p = fx.published(0)?;
        assert_eq!(p.key, ParamKey::SteadyFootingContext);
        Sfc::unpack(p.v)
    }

    /// step_special_effect.rs `no_player_returns_next_step`, `unknown_player_id_returns_next_step`
    /// (an unknown id is no player).
    #[test]
    fn without_a_player_the_step_goes_on() {
        let mut c = game(1);
        let mut e = step(BOMBER, true);
        e.p[PLAYER] = 0;
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
        assert_eq!((c.dice.calls, fx.published(0)), (0, None));
    }

    /// The bomb on 4 or more of one d6: a failure goes to the label; a success, or a hit with
    /// no roll, publishes the steady-footing context with the deferred drop
    /// (`fireball_and_bomb_are_drop_player_contexts_from_the_switch_on`,
    /// `bomb_steady_footing_context_carries_drop_player_from_bomb_command`,
    /// `roll_for_effect_failure_goes_to_label`, `bomb_uses_bomb_with_modifier_injury_type`).
    #[test]
    fn the_bomb_hits_on_four_or_more() {
        let mut seen = [false; 2];
        for seed in 0..40 {
            let mut c = game(seed);
            let roll = SeededDice::new(seed).d6(RollKind::Other);
            let mut fx = Box::new(Fx::new());
            let flow = start(&mut c, &mut step(MATE, true), &mut fx);
            if roll < 4 {
                assert_eq!((flow, c.dice.calls), (Flow::Goto(Label::END_SPECIAL_EFFECT), 1));
                assert_eq!(fx.published(0), None);
                seen[0] = true;
            } else {
                assert_eq!(flow, Flow::Next);
                assert!(c.dice.calls >= 3);
                let Some(Sfc::DropFromBomb { injury, was_active, causes_turnover }) = context(&fx) else { panic!() };
                assert_eq!((injury.defender, injury.mode, injury.kind, injury.attacker), (MATE, ApothecaryMode::SpecialEffect, kind::BOMB, NO_SLOT));
                assert_eq!(injury.base == PRONE, !injury.armor_broken);
                assert!(was_active && causes_turnover);
                seen[1] = true;
            }
        }
        assert_eq!(seen, [true, true]);
        // The player on the bomb's square: no roll, the armour die first.
        let mut c = game(3);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut step(BOMBER, false), &mut fx), Flow::Next);
        assert!(matches!(context(&fx), Some(Sfc::DropFromBomb { .. })));
    }

    /// `bomb_original_bombardier_is_same_as_player_and_option_disabled_suppresses_end_turn` and
    /// the option arms of the bomb branch: with `bombTeamMateKnockDownCausesTurnover` off a hit
    /// is suppressed unless the player of the bomb's team holds the ball; the bombardier is
    /// never suppressed unless `bomberPlacedProneIgnoresTurnover`.
    #[test]
    fn the_bomb_options_suppress_the_turnover() {
        let mut c = game(1);
        assert!(!suppress_end_turn(&c.pos, MATE));
        c.pos.g.options &= !opt::BOMB_TEAM_MATE_KNOCK_DOWN_CAUSES_TURNOVER;
        assert!(suppress_end_turn(&c.pos, MATE) && !causes_turnover(&c.pos, MATE, true));
        assert!(suppress_end_turn(&c.pos, OPP));
        c.pos.g.ball = c.pos.board.coord(MATE);
        assert!(!suppress_end_turn(&c.pos, MATE) && causes_turnover(&c.pos, MATE, true));
        // The bombardier, not on the ball.
        assert!(!suppress_end_turn(&c.pos, BOMBER));
        c.pos.g.options |= opt::BOMBER_PLACED_PRONE_IGNORES_TURNOVER;
        assert!(suppress_end_turn(&c.pos, BOMBER) && !causes_turnover(&c.pos, BOMBER, true));
        // With the team-mate option on, the bomber option changes nothing.
        c.pos.g.options |= opt::BOMB_TEAM_MATE_KNOCK_DOWN_CAUSES_TURNOVER;
        assert!(!suppress_end_turn(&c.pos, BOMBER) && causes_turnover(&c.pos, BOMBER, true));
    }

    /// `causes_turnover` (BOMB_TURNOVER_WHEN_DOWN): a standing player of the bomb's team, in
    /// BOMB_HOME / BOMB_AWAY; in the blitz modes the playing team's; never a player down
    /// (`from_the_switch_the_bomb_turnover_moves_into_the_drop_command`).
    #[test]
    fn the_drop_of_a_standing_bomb_team_player_causes_the_turnover() {
        let mut c = game(1);
        assert!(causes_turnover(&c.pos, MATE, true));
        assert!(!causes_turnover(&c.pos, OPP, true));
        assert!(!causes_turnover(&c.pos, MATE, false));
        c.pos.g.turn_mode = TurnMode::BombAway;
        assert!(causes_turnover(&c.pos, OPP, true) && !causes_turnover(&c.pos, MATE, true));
        c.pos.g.turn_mode = TurnMode::BombAwayBlitz;
        assert!(causes_turnover(&c.pos, MATE, true) && !causes_turnover(&c.pos, OPP, true));
        // A prone player hit: not standing, not active.
        let mut c = game(5);
        c.pos.board.set_state(OPP, PState(PRONE));
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut step(OPP, false), &mut fx), Flow::Next);
        assert!(matches!(context(&fx), Some(Sfc::DropFromBomb { was_active: false, causes_turnover: false, .. })));
    }

    /// injury_type_bomb_with_modifier.rs `ball_and_chain_skips_the_armour_roll_from_the_switch_on`:
    /// a Ball & Chain player hit by the bomb has his armour broken without dice; the injury roll
    /// (2 dice, more for a casualty); his STUNNED is a KNOCKED_OUT without the apothecary.
    #[test]
    fn a_ball_and_chain_player_hit_skips_the_armour_roll() {
        let mut kinds = [false; 2];
        for seed in 0..60 {
            let mut c = game(seed);
            let mut set = SkillSet::EMPTY;
            set.insert(SkillId::BallAndChain);
            c.pos.players[MATE as usize].set_skills(set);
            c.pos.turn[0].apothecaries = 1;
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut c, &mut step(MATE, false), &mut fx), Flow::Next);
            let Some(Sfc::DropFromBomb { injury, .. }) = context(&fx) else { panic!() };
            assert!(injury.armor_broken);
            assert_ne!(injury.base, crate::pstate::STUNNED);
            let mut d = SeededDice::new(seed);
            let total = d.d6(RollKind::Injury) + d.d6(RollKind::Injury);
            if total <= 9 {
                // No armour dice: the injury dice are the first two; 7 or less is STUNNED, made
                // a KNOCKED_OUT.
                assert_eq!(c.dice.calls, 2, "{seed}");
                assert_eq!(injury.base, crate::pstate::KNOCKED_OUT);
                assert!(!injury.request);
                kinds[0] = true;
            } else {
                assert!(injury.is_casualty() && injury.request);
                kinds[1] = true;
            }
        }
        assert_eq!(kinds, [true, true]);
    }

    /// The bombardier who gets SPP (`bombardierGetsSpp`: the other team's player hit, the
    /// bombardier with `grantsSppFromSpecialActionsCas`): `InjuryTypeBombWithModifierForSpp`,
    /// the bombardier its attacker; his Mighty Blow adds to the injury roll
    /// (injury_type_bomb_with_modifier_for_spp.rs
    /// `attacker_mighty_blow_applies_because_bomb_for_spp_is_caused_by_opponent`,
    /// `armor_save_results_in_prone`, `armor_break_results_in_injury_roll`); a team-mate hit
    /// is the plain bomb.
    #[test]
    fn the_bombardier_who_gets_spp_is_the_attacker() {
        let violent = |c: &mut Ctx<SeededDice>, mighty_blow: bool| {
            let mut set = SkillSet::EMPTY;
            set.insert(SkillId::ViolentInnovator);
            if mighty_blow {
                set.insert(SkillId::MightyBlow);
            }
            c.pos.players[BOMBER as usize].set_skills(set);
            c.pos.players[BOMBER as usize].mighty_blow = 1i8;
            assert!(c.pos.players[BOMBER as usize].has_prop(prop::GRANTS_SPP_FROM_SPECIAL_ACTIONS_CAS));
        };
        let mut seen = [false; 3];
        for seed in 0..80 {
            let mut c = game(seed);
            violent(&mut c, false);
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut c, &mut step(OPP, false), &mut fx), Flow::Next);
            let Some(Sfc::DropFromBomb { injury, .. }) = context(&fx) else { panic!() };
            assert_eq!((injury.defender, injury.attacker, injury.kind), (OPP, BOMBER, kind::BOMB_FOR_SPP));
            assert_eq!(crate::injury::Injury::unpack(injury.pack()), Some(injury));
            // The same dice with Mighty Blow: the injury total one higher.
            let mut m = game(seed);
            violent(&mut m, true);
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut m, &mut step(OPP, false), &mut fx), Flow::Next);
            let Some(Sfc::DropFromBomb { injury: with, .. }) = context(&fx) else { panic!() };
            assert_eq!(with.armor_broken, injury.armor_broken);
            if !injury.armor_broken {
                assert_eq!((injury.base, with.base), (PRONE, PRONE));
                seen[0] = true;
            } else if with.base != injury.base {
                seen[1] = true;
            } else {
                seen[2] = true;
            }
            // A distracted bombardier's Mighty Blow adds nothing.
            let mut d = game(seed);
            violent(&mut d, true);
            d.pos.board.set_state(BOMBER, PState(STANDING | BIT_ACTIVE | crate::pstate::BIT_CONFUSED));
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut d, &mut step(OPP, false), &mut fx), Flow::Next);
            let Some(Sfc::DropFromBomb { injury: distracted, .. }) = context(&fx) else { panic!() };
            assert_eq!(distracted.base, injury.base);
        }
        assert!(seen[0] && seen[1], "{seen:?}");
        // A team-mate hit: the plain bomb.
        let mut c = game(1);
        violent(&mut c, true);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut step(MATE, false), &mut fx), Flow::Next);
        let Some(Sfc::DropFromBomb { injury, .. }) = context(&fx) else { panic!() };
        assert_eq!((injury.attacker, injury.kind), (NO_SLOT, kind::BOMB));
    }

    /// The other effects are not played; the parameters
    /// (`set_parameter_player_id`, `set_parameter_roll_for_effect`, `set_parameter_goto_label`,
    /// `set_parameter_special_effect_key`).
    #[test]
    fn the_other_effects_are_unported() {
        let mut c = game(1);
        let mut e = step(MATE, false);
        e.p[EFFECT] = special_effect_key::ZAP as i16 + 1;
        // (m37 lane T r16) A zap of a player whose temporaries the table does not know: impossible.
        crate::entry::assert_impossible(Flow::Unported, || start(&mut c, &mut e, &mut Fx::new()));
        let mut e = step(MATE, true);
        e.p[EFFECT] = special_effect_key::LIGHTNING as i16 + 1;
        crate::entry::assert_impossible(Flow::Unported, || start(&mut game(1), &mut e, &mut Fx::new()));
        assert_eq!(start(&mut game(1), &mut step(MATE, false), &mut Box::new(Fx::new())), Flow::Next);
        let e = step(OPP, true);
        assert_eq!(e.p[..4], [Label::END_SPECIAL_EFFECT as i16, OPP as i16 + 1, 1, special_effect_key::BOMB as i16 + 1]);
        let mut e = Entry::new(StepId::SpecialEffect);
        crate::entry::assert_impossible(Recv::Unknown, || set_param(&mut e, &Param { key: ParamKey::SpecialEffectKey, v: 4 }));
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::PlayerId, v: NO_PLAYER as i32 }), Recv::Pass);
        assert_eq!(e.p[PLAYER], 0);
    }

    fn zap(player: Slot, roll: bool) -> Entry {
        let mut e = step(player, roll);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::SpecialEffectKey, v: special_effect_key::ZAP }), Recv::Pass);
        e
    }

    fn plain(c: &mut Ctx<SeededDice>) {
        let mut r = *c.pos.players.raise();
        r.zap_plain = !0;
        c.pos.players.set_raise(r);
    }

    /// `is_special_effect_successful` (ZAP: a 6, or above 1 and at least the strength) and the
    /// ZAP arm of `execute_step`: `add_zapped_player` (the frog's stats and skills, no keywords,
    /// the niggling injuries kept), the ball on his square scattered, END_TURN for a standing
    /// player of the acting team.
    #[test]
    fn the_zap_makes_the_frog() {
        let mut seen = [false; 2];
        for seed in 0..40 {
            let mut c = game(seed);
            c.pos.g.turn_mode = TurnMode::Regular;
            plain(&mut c);
            c.pos.players[OPP as usize].stats[crate::state::stat::ST] = 4;
            c.pos.players[OPP as usize].niggling = 1;
            c.pos.players[OPP as usize].keywords = 3;
            let before = c.pos.players[OPP as usize];
            let roll = SeededDice::new(seed).d6(RollKind::Other);
            let mut fx = Box::new(Fx::new());
            let flow = start(&mut c, &mut zap(OPP, true), &mut fx);
            if roll == 6 || (roll > 1 && roll >= 4) {
                assert_eq!(flow, Flow::Next);
                let p = c.pos.players[OPP as usize];
                assert_eq!((p.stats, p.base_agility, p.base_strength, p.niggling, p.keywords, p.can_pass), ([5, 1, 2, 0, 5], 2, 1, 1, 0, false));
                assert!(p.has_skill(SkillId::NoBall) && p.has_skill(SkillId::Stunty) && !p.has_skill(SkillId::Block));
                assert!(crate::injury::is_zapped(&c.pos, OPP) && !c.pos.g.drive_end_unheld);
                // The player before the zap is held for the unzap.
                assert_eq!(c.pos.players.raise().zap_slot[0], OPP);
                assert_eq!(c.pos.players.raise().zap_orig[0], before);
                // An opponent of the playing team: no END_TURN; not on the ball.
                assert_eq!(fx.published(0), None);
                seen[1] = true;
            } else {
                assert_eq!(flow, Flow::Goto(Label::END_SPECIAL_EFFECT));
                assert_eq!(c.pos.players[OPP as usize], before);
                assert!(!crate::injury::is_zapped(&c.pos, OPP));
                seen[0] = true;
            }
        }
        assert_eq!(seen, [true, true]);
        // A standing player of the playing team on the ball: the scatter, then END_TURN.
        let mut c = game(1);
        c.pos.g.turn_mode = TurnMode::Regular;
        plain(&mut c);
        c.pos.g.ball = c.pos.board.coord(MATE);
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut zap(MATE, false), &mut fx), Flow::Next);
        assert_eq!(fx.published(0), Some(Param { key: ParamKey::CatchScatterThrowInMode, v: catch_mode::SCATTER_BALL as i32 - 1 }));
        assert_eq!(fx.published(1), Some(Param { key: ParamKey::EndTurn, v: 1 }));
        // (m37 r14) The frog's bit says his code (his original's, 0 here) is known, as the
        // conversion has it. Prone: no END_TURN.
        assert_eq!((c.pos.players.raise().zap_plain >> MATE & 1, c.pos.players.raise().temps[MATE as usize]), (1, 0));
        assert!(c.pos.players.raise().temps_known(MATE));
        let mut c = game(1);
        c.pos.g.turn_mode = TurnMode::Regular;
        plain(&mut c);
        c.pos.board.set_state(MATE, PState(PRONE));
        let mut fx = Box::new(Fx::new());
        assert_eq!(start(&mut c, &mut zap(MATE, false), &mut fx), Flow::Next);
        assert_eq!(fx.published(0), None);
        // A player with the Dodgy Snack: the frog keeps it (the engine's frog keeps the
        // temporary modifiers): MA 5 - 1, AV 5 - 1. A gained Hatred (a seriously injured
        // player's, off the pitch): impossible (m37 r14).
        let mut c = game(1);
        c.pos.g.turn_mode = TurnMode::Regular;
        plain(&mut c);
        assert!(c.pos.g.overlay.add(MATE, crate::state::ov::SNACK, 0));
        assert_eq!(start(&mut c, &mut zap(MATE, false), &mut Box::new(Fx::new())), Flow::Next);
        assert_eq!((c.pos.ma(MATE), c.pos.av(MATE)), (4, 4));
        assert!(c.pos.g.overlay.has(MATE, crate::state::ov::SNACK));
        let mut c = game(1);
        plain(&mut c);
        assert!(c.pos.g.overlay.add(MATE, crate::state::ov::HATRED, 1));
        crate::entry::assert_impossible(Flow::Unported, || start(&mut c, &mut zap(MATE, false), &mut Fx::new()));
        // A ninth zap (`ZAP_HELD`, 8, an option gate): refused at entry.
        let mut c = game(1);
        plain(&mut c);
        let mut r = *c.pos.players.raise();
        for s in 20..28 {
            r = r.with_zapped(s, c.pos.players[s as usize]).unwrap();
        }
        assert!(r.with_zapped(28, c.pos.players[28]).is_none());
        c.pos.players.set_raise(r);
        // Eight entries and a wizard use left: nine zaps possible, refused at entry.
        assert_eq!(crate::entry::class_c(&c.pos), None);
        c.pos.turn[0].wizards = 1;
        assert!(crate::entry::class_c(&c.pos).is_some());
        let before = c.pos.players[MATE as usize];
        crate::entry::assert_refused_at_entry((Flow::Unported, before), || {
            let flow = start(&mut c, &mut zap(MATE, false), &mut Box::new(Fx::new()));
            (flow, c.pos.players[MATE as usize])
        });
    }

    /// m37 round 11: the zap of the player who holds the Wisdom grant (engine
    /// `Game::add_zapped_player`: "the temporary skills stay", the Wisdom enhancement among
    /// them): the frog keeps the granted skill, the original kept for the unzap is without it.
    #[test]
    fn the_frog_keeps_the_wisdom_grant() {
        let mut c = game(1);
        c.pos.g.turn_mode = TurnMode::Regular;
        plain(&mut c);
        // A team-mate who can grant.
        let mut g = c.pos.players[MATE as usize + 1];
        g.set_temp_props(crate::props::PropSet::EMPTY);
        let mut s = *g.skills();
        s.insert(SkillId::WisdomOfTheWhiteDwarf);
        g.set_skills(s);
        c.pos.players[MATE as usize + 1] = g;
        c.pos.players = c.pos.players.with_own_grants();
        let before = c.pos.players[MATE as usize];
        assert!(!before.has_skill(SkillId::SureFeet));
        assert!(c.pos.players.grant_wisdom(MATE, 3));
        assert!(c.pos.players[MATE as usize].has_skill(SkillId::SureFeet));
        assert_eq!(start(&mut c, &mut zap(MATE, false), &mut Box::new(Fx::new())), Flow::Next);
        let p = c.pos.players[MATE as usize];
        assert!(p.has_skill(SkillId::SureFeet) && p.has_skill(SkillId::NoBall));
        assert_eq!(c.pos.players.wisdom().map(|w| (w.slot, w.skill)), Some((MATE, SkillId::SureFeet)));
        assert_eq!(c.pos.players.raise().zap_orig[0], before);
        // The turn start takes the grant from the frog; he stays a frog.
        assert!(c.pos.players.unwisdom());
        assert!(!c.pos.players[MATE as usize].has_skill(SkillId::SureFeet));
        assert!(c.pos.players[MATE as usize].has_skill(SkillId::NoBall));
    }

    /// m37 round 9: a frog zapped again (engine `Game::add_zapped_player` pushes a second list
    /// entry, the frog as its original) and the drive ends: `unzap_player` once per player takes
    /// the first entry, so he gets his own player back and stays zapped; the next drive end puts
    /// the frog back for good (`Game::unzap_all_players` order, `restore_original`).
    #[test]
    fn a_frog_zapped_again_keeps_his_second_entry() {
        let mut c = game(1);
        c.pos.g.turn_mode = TurnMode::Regular;
        plain(&mut c);
        c.pos.board.set_state(MATE, PState(PRONE));
        let orig = c.pos.players[MATE as usize];
        assert_eq!(start(&mut c, &mut zap(MATE, false), &mut Box::new(Fx::new())), Flow::Next);
        let frog = c.pos.players[MATE as usize];
        assert_eq!(frog, zapped(&orig));
        // Zapped again (any roll that succeeds on ST 1): a second entry, the frog its original.
        let mut fx = Box::new(Fx::new());
        let mut done = false;
        for seed in 0..20 {
            let mut d = game(seed);
            d.pos = c.pos;
            if start(&mut d, &mut zap(MATE, false), &mut fx) == Flow::Next {
                c = d;
                done = true;
                break;
            }
        }
        assert!(done);
        let r = *c.pos.players.raise();
        assert_eq!((&r.zap_slot[..2], &r.zap_orig[..2]), (&[MATE, MATE][..], &[orig, frog][..]));
        assert!(r.zap_slot[2..].iter().all(|s| *s == crate::board::NO_SLOT));
        assert_eq!(c.pos.players[MATE as usize], frog);
        // The first drive end: his own player back, not zapped (`restore_original` puts back the
        // first entry's player, whose zapped flag is his own); the frog's entry is kept.
        // (m37 r13: the zapwisdom set's drive ends; round 9 had the bits the other way round.)
        crate::steps::end_turn::unzap_players(&mut c.pos);
        assert_eq!(c.pos.players[MATE as usize], orig);
        assert!(!crate::injury::is_zapped(&c.pos, MATE));
        assert_eq!(c.pos.players.raise().zap_slot[..2], [MATE, crate::board::NO_SLOT]);
        // The second: the frog for good (the entry's player is the frog, zapped), no entry left.
        crate::steps::end_turn::unzap_players(&mut c.pos);
        assert_eq!(c.pos.players[MATE as usize], frog);
        assert!(crate::injury::is_zapped(&c.pos, MATE));
        assert_eq!(c.pos.players.raise().zap_slot, [crate::board::NO_SLOT; crate::players::ZAP_HELD]);
        // (m37 r14) The frog for good keeps the frog's jump order (`Raise::jump`): Very Long
        // Legs before Leap, with no entry left.
        assert_eq!(c.pos.players.skill_before(MATE, SkillId::VeryLongLegs, SkillId::Leap), Some(true));
    }

    /// `Game::add_zapped_player` keeps the temporaries (engine test
    /// `a_zapped_player_keeps_the_temporary_skills_of_the_original`; Java ZappedPlayer
    /// :276-324): the frog of a player with Iron Man and Bad Habits has AV 6 and Loner (2+), and
    /// the player before the zap is held with them (`restore_original` puts them back with the
    /// live player's temporaries, the same ones). A player whose temporaries are not known (the
    /// code 0 without the plain bit): unported.
    #[test]
    fn the_frog_keeps_the_prayers_temporaries() {
        use crate::players::temp;
        let mut c = game(1);
        c.pos.g.turn_mode = TurnMode::Regular;
        plain(&mut c);
        let mut p = c.pos.players[MATE as usize];
        p.stats[crate::state::stat::AV] += 1;
        let mut s = *p.skills();
        s.insert(SkillId::Loner);
        p.set_skills(s);
        p.loner = 2;
        c.pos.players[MATE as usize] = p;
        let r = c.pos.players.raise().with_temp(MATE, temp::AV_UP).with_temp(MATE, temp::LONER);
        assert_eq!((r.zap_plain >> MATE & 1, r.temps[MATE as usize]), (0, temp::AV_UP | temp::LONER));
        c.pos.players.set_raise(r);
        assert_eq!(start(&mut c, &mut zap(MATE, false), &mut Box::new(Fx::new())), Flow::Next);
        let f = c.pos.players[MATE as usize];
        assert_eq!((f.stats, f.loner), ([5, 1, 2, 0, 6], 2));
        assert!(f.has_skill(SkillId::Loner) && f.has_skill(SkillId::Stunty));
        assert_eq!(c.pos.players.raise().zap_orig[0], p);
        assert_eq!(c.pos.players.raise().temps[MATE as usize], temp::AV_UP | temp::LONER);
        // The unzap: the player before, his temporaries still known, not plain.
        let (t, r) = c.pos.players.raise().unzap(&c.pos.players);
        assert_eq!((t[MATE as usize], r.zap_plain >> MATE & 1, r.temps[MATE as usize]), (p, 0, temp::AV_UP | temp::LONER));
        // Not known: impossible (m37 lane T r16, class a), nothing changed.
        let mut c = game(1);
        plain(&mut c);
        let mut r = *c.pos.players.raise();
        r.zap_plain &= !(1u64 << MATE);
        c.pos.players.set_raise(r);
        let before = c.pos.players[MATE as usize];
        crate::entry::assert_impossible(Flow::Unported, || start(&mut c, &mut zap(MATE, false), &mut Box::new(Fx::new())));
        assert_eq!(c.pos.players[MATE as usize], before);
    }

    fn fireball(player: Slot, roll: bool) -> Entry {
        let mut e = step(player, roll);
        assert_eq!(
            set_param(&mut e, &Param { key: ParamKey::SpecialEffectKey, v: special_effect_key::FIREBALL }),
            Recv::Pass
        );
        e
    }

    /// The fireball on 4 or more of one d6 (`is_special_effect_successful`); a hit publishes a
    /// plain context of the fireball's result, eligible for Safe Pair of Hands, and no END_TURN
    /// (`fireball_and_bomb_are_drop_player_contexts_from_the_switch_on`,
    /// `no_roll_fireball_publishes_steady_footing_context`, `fireball_does_not_publish_end_turn`).
    #[test]
    fn the_fireball_hits_on_four_or_more_without_a_turnover() {
        let mut seen = [false; 2];
        for seed in 0..40 {
            let mut c = game(seed);
            c.pos.g.turn_mode = TurnMode::BetweenTurns;
            let roll = SeededDice::new(seed).d6(RollKind::Other);
            let mut fx = Box::new(Fx::new());
            let flow = start(&mut c, &mut fireball(MATE, true), &mut fx);
            if roll < 4 {
                assert_eq!((flow, c.dice.calls), (Flow::Goto(Label::END_SPECIAL_EFFECT), 1));
                seen[0] = true;
            } else {
                assert_eq!(flow, Flow::Next);
                let Some(Sfc::Drop(d)) = context(&fx) else { panic!() };
                assert_eq!((d.injury.defender, d.injury.mode, d.injury.kind, d.injury.attacker), (MATE, ApothecaryMode::SpecialEffect, kind::FIREBALL, NO_SLOT));
                assert!(d.eligible_for_safe_pair_of_hands && !d.end_turn && !d.already_dropped);
                assert_eq!(fx.published(1), None, "no END_TURN");
                seen[1] = true;
            }
        }
        assert_eq!(seen, [true, true]);
    }

    /// injury_type_fireball.rs `fireball_bonus_applies_to_armor_only_when_raw_roll_saves`,
    /// `armor_save_results_in_prone`, `iron_hard_skin_replaces_the_fireball_armour_bonus`: the
    /// +1 goes on the armour the dice did not break (not for an Iron Hard Skin defender), else
    /// on the injury roll.
    #[test]
    fn the_fireball_bonus_goes_on_the_armour_or_the_injury() {
        for iron_hard_skin in [false, true] {
            let mut kinds = [false; 3];
            for seed in 0..200 {
                let mut c = game(seed);
                if iron_hard_skin {
                    let mut set = SkillSet::EMPTY;
                    set.insert(SkillId::IronHardSkin);
                    c.pos.players[MATE as usize].set_skills(set);
                }
                let mut d = SeededDice::new(seed);
                let armour = d.d6(RollKind::Armour) + d.d6(RollKind::Armour);
                let injury = d.d6(RollKind::Injury) + d.d6(RollKind::Injury);
                let Some(i) = crate::injury::handle_fireball(&mut c, MATE) else { panic!() };
                let av = 9;
                if armour >= av {
                    assert!(i.armor_broken);
                    // The +1 on the injury roll: 7 + 1 is a knock-out.
                    if injury == 7 {
                        assert_eq!(i.base, crate::pstate::KNOCKED_OUT, "{seed}");
                    }
                    kinds[0] = true;
                } else if armour + 1 == av && !iron_hard_skin {
                    assert!(i.armor_broken);
                    // The armour took the +1: none on the injury roll.
                    if injury == 7 {
                        assert_eq!(i.base, crate::pstate::STUNNED, "{seed}");
                    }
                    kinds[1] = true;
                } else {
                    assert_eq!((i.armor_broken, i.base, c.dice.calls), (false, PRONE, 2));
                    kinds[2] = true;
                }
            }
            assert_eq!(kinds, [true, !iron_hard_skin, true]);
        }
        // A Ball & Chain player (`handle_injury`: the failed armour places prone, so his armour
        // is broken before the type): no armour dice, the injury roll with the +1 (7 + 1 a
        // knock-out, made no apothecary's), and a stun made a knock-out.
        let mut kos = 0;
        for seed in 0..100 {
            let mut c = game(seed);
            let mut set = SkillSet::EMPTY;
            set.insert(SkillId::BallAndChain);
            c.pos.players[MATE as usize].set_skills(set);
            assert!(c.pos.players[MATE as usize].has_prop(prop::PLACED_PRONE_CAUSES_INJURY_ROLL));
            let mut d = SeededDice::new(seed);
            let injury = d.d6(RollKind::Injury) + d.d6(RollKind::Injury);
            let Some(i) = crate::injury::handle_fireball(&mut c, MATE) else { panic!() };
            assert!(i.armor_broken);
            if injury + 1 <= 9 {
                assert_eq!(i.base, crate::pstate::KNOCKED_OUT, "{seed}");
                assert!(!i.request, "no apothecary for a knocked-out Ball & Chain player");
                kos += 1;
            }
        }
        assert!(kos > 0);
        // The result packs and comes back.
        let i = crate::injury::Injury { defender: MATE, mode: ApothecaryMode::SpecialEffect, kind: kind::FIREBALL, ..crate::injury::Injury::FALL };
        assert_eq!(crate::injury::Injury::unpack(i.pack()), Some(i));
        let d = DropCtx { injury: i, end_turn: false, eligible_for_safe_pair_of_hands: true, requires_armour_break: false, already_dropped: false, end_turn_without_knockdown: false };
        assert_eq!(Sfc::unpack(Sfc::Drop(d).pack()), Some(Sfc::Drop(d)));
    }
}
