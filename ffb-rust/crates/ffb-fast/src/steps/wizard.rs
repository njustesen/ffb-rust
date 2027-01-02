//! `StepWizard`: `ffb-engine/src/step/mixed/step_wizard.rs` for bb2025 with
//! WIZARD_NO_LIGHTNING and WIZARD_HITS_DOWN_PLAYERS on (12-25 inducement round).
//!
//! Ported: the spell prompt (the turn mode before is kept, WIZARD set, the step waits); the
//! acknowledgement (the cancel: the old turn mode back, the next step); a spell with its
//! square in the turn mode WIZARD: without a "wizard" in the team's set, or Lightning (no type
//! carries it), the next step and nothing else (the turn mode stays WIZARD); else one use of
//! the wizard is spent, the old turn mode comes back and one SpecialEffect sequence (roll for
//! effect) is pushed for each player hit: the Fireball every player on the 3 × 3 squares around
//! the target on the pitch (the first square, rows from the top, pushed last), the Zap the
//! player on the target. Any other command runs the step again as it stands.
//!
//! Not carried: the wizard report and event, the animation, the blood spot, the dialogs.
//!
//! Payload: the spell (its index in `seqs::special_effect_key::NAMES` + 1, 0 = none), the
//! target square (`sq_word`), `endInducement`, the old turn mode (discriminant + 1, 0 = none),
//! the home team.

use crate::board::NO_SLOT;
use crate::dice::Dice;
use crate::enums::{ParamKey, StepId, TurnMode};
use crate::geom::Coord;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::rules::{act, Action, Ctx};
use crate::seqs::{self, special_effect_key};
use crate::stack::Entry;
use crate::state::{ind, Position};
use crate::steps::end_turn::set_turn_mode;
use crate::steps::hit_and_run::TURN_MODE_NAMES;
use crate::steps::{sq_word, word_sq, Field, FieldKind};

pub const SPELL: usize = 0;
pub const TARGET: usize = 1;
pub const END_INDUCEMENT: usize = 2;
pub const OLD_TURN_MODE: usize = 3;
pub const HOME_TEAM: usize = 4;

pub const FIELDS: &[Field] = &[
    Field::new("wizardSpell", SPELL, FieldKind::Names(special_effect_key::NAMES), 0).plus_one(),
    Field::square("targetCoordinate", TARGET),
    Field::flag("endInducement", END_INDUCEMENT),
    Field::new("oldTurnMode", OLD_TURN_MODE, FieldKind::Names(TURN_MODE_NAMES), 0).plus_one(),
    Field::flag("homeTeam", HOME_TEAM),
];
pub const UNSET: &[&str] = &[];

/// `generator/common/wizard.rs` `Wizard::build_sequence`: WIZARD, CATCH_SCATTER_THROW_IN.
pub fn wizard(fx: &mut Fx) {
    fx.push(&[Entry::new(StepId::Wizard), Entry::new(StepId::CatchScatterThrowIn)]);
}

/// `use_one_of("wizard")` on the team's set: one use, when one is left; `ind::SPELL_OR_ROCK`
/// stays while a wizard or a rock has a use left.
fn use_wizard(pos: &mut Position, home_team: bool) {
    let t = &mut pos.turn[!home_team as usize];
    if t.wizards > 0 {
        t.wizards -= 1;
    }
    if t.wizards > 0 || t.rocks > 0 {
        t.inducements |= ind::SPELL_OR_ROCK;
    } else {
        t.inducements &= !ind::SPELL_OR_ROCK;
    }
}

/// `execute_step`.
fn execute<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    if D::RECORDS {
        crate::report::hide_dialog(&mut ctx.dice);
    }
    let pos = &mut ctx.pos;
    if pos.g.turn_mode_null {
        // (a) Only the bridge's converter sets it; a fast game always has a turn mode.
        debug_assert!(false, "a game without a turn mode");
        return Flow::Unported;
    }
    if e.p[END_INDUCEMENT] != 0 {
        if e.p[OLD_TURN_MODE] != 0 {
            set_turn_mode(pos, TurnMode::from_u8((e.p[OLD_TURN_MODE] - 1) as u8));
        }
        return Flow::Next;
    }
    let target = word_sq(e.p[TARGET]);
    if e.p[SPELL] != 0 && !target.is_none() && pos.g.turn_mode == TurnMode::Wizard {
        let home_team = e.p[HOME_TEAM] != 0;
        let spell = (e.p[SPELL] - 1) as i32;
        if D::RECORDS {
            // `ReportWizardUse(teamId, spell)`, whatever the set holds.
            ctx.dice.report(crate::report::Rep::WizardUse { team: !home_team as u8, spell: e.p[SPELL] as u8 });
        }
        let pos = &mut ctx.pos;
        // The "wizard" casts FIREBALL and ZAP; without it in the set, or for Lightning, nothing.
        if pos.turn[!home_team as usize].wizards < 0 || !(spell == special_effect_key::FIREBALL || spell == special_effect_key::ZAP) {
            return Flow::Next;
        }
        use_wizard(pos, home_team);
        if D::RECORDS {
            // (F17.2 W2) The use in the team's set.
            crate::report::inducement(&mut ctx.dice, home_team, crate::state::ity::WIZARD, crate::report::ind_op::USE, 1, 0);
            // `BloodSpot(target, FIREBALL ? HIT_BY_FIREBALL : HIT_BY_LIGHTNING)` (a Zap too).
            let state = if spell == special_effect_key::FIREBALL { crate::pstate::HIT_BY_FIREBALL } else { crate::pstate::HIT_BY_LIGHTNING };
            ctx.dice.report(crate::report::Rep::Res(crate::report::Res::BloodSpot { at: target, state: state as u8 }));
        }
        let pos = &mut ctx.pos;
        let mut hit = [NO_SLOT; 9];
        let mut n = 0;
        if spell == special_effect_key::FIREBALL {
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let c = Coord::new(target.x + dx, target.y + dy);
                    if !c.is_on_pitch() {
                        continue;
                    }
                    let s = pos.board.player_at(c);
                    if s != NO_SLOT {
                        hit[n] = s;
                        n += 1;
                    }
                }
            }
        } else {
            let s = pos.board.player_at(target);
            if s != NO_SLOT {
                hit[0] = s;
                n = 1;
            }
        }
        if e.p[OLD_TURN_MODE] != 0 {
            set_turn_mode(pos, TurnMode::from_u8((e.p[OLD_TURN_MODE] - 1) as u8));
        }
        for i in (0..n).rev() {
            seqs::special_effect_of(fx, spell, &seqs::SpecialEffectParams { player: hit[i], roll_for_effect: true });
        }
        return Flow::Next;
    }
    if pos.g.turn_mode != TurnMode::Wizard {
        e.p[OLD_TURN_MODE] = pos.g.turn_mode as i16 + 1;
    }
    set_turn_mode(pos, TurnMode::Wizard);
    // The spell dialog: `showDialog(DialogWizardSpellParameter(team), false)`.
    if D::RECORDS {
        crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::WIZARD_SPELL, false);
    }
    Flow::Continue
}

/// `start` = `execute_step`.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    execute(ctx, e, fx)
}

/// `handle_command`: the spell and its square (mirrored for the away team), or the
/// acknowledgement (the cancel); any other command changes nothing. Then `execute_step`.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    match a.kind {
        act::WIZARD_SPELL => {
            if !(special_effect_key::LIGHTNING..=special_effect_key::ZAP).contains(&(a.a as i32)) {
                return Flow::Unported;
            }
            let c = Coord::unpack(a.b);
            e.p[SPELL] = a.a + 1;
            e.p[TARGET] = sq_word(if e.p[HOME_TEAM] != 0 { c } else { c.transform() });
        }
        act::ACKNOWLEDGE => e.p[END_INDUCEMENT] = 1,
        _ => {}
    }
    execute(ctx, e, fx)
}

/// `set_parameter`: HOME_TEAM.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    if p.key == ParamKey::HomeTeam {
        e.p[HOME_TEAM] = (p.v != 0) as i16;
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::geom::Path;
    use crate::pstate::{PState, PRONE, STANDING};

    fn game() -> Ctx<SeededDice> {
        let mut c = Ctx { pos: Position::blank(), dice: SeededDice::new(1), path: Path::EMPTY };
        c.pos.g.turn_mode = TurnMode::BetweenTurns;
        c.pos.g.turn_mode_null = false;
        c.pos.turn[0].wizards = 1;
        c.pos.turn[0].inducements = ind::SPELL_OR_ROCK;
        c
    }

    fn entry(home: bool) -> Entry {
        let mut e = Entry::new(StepId::Wizard);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::HomeTeam, v: home as i32 }), Recv::Pass);
        e
    }

    fn spell(key: i32, c: Coord) -> Action {
        Action::new(act::WIZARD_SPELL, key as i16, c.pack())
    }

    /// step_wizard.rs `start_sets_wizard_turn_mode_and_continues`, `start_saves_old_turn_mode`,
    /// `end_inducement_restores_turn_mode_and_next_steps`, `set_parameter_home_team` (the prompt
    /// keeps the turn mode before; the cancel restores it).
    #[test]
    fn the_prompt_and_the_cancel() {
        let mut c = game();
        let mut e = entry(true);
        assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert_eq!((c.pos.g.turn_mode, e.p[OLD_TURN_MODE]), (TurnMode::Wizard, TurnMode::BetweenTurns as i16 + 1));
        // Another command runs the step again: the old turn mode is kept.
        assert_eq!(command(&mut c, &mut e, &Action::new(act::END_TURN, 0, 0), &mut Fx::new()), Flow::Continue);
        assert_eq!(e.p[OLD_TURN_MODE], TurnMode::BetweenTurns as i16 + 1);
        assert_eq!(command(&mut c, &mut e, &Action::new(act::ACKNOWLEDGE, 0, 0), &mut Fx::new()), Flow::Next);
        assert_eq!(c.pos.g.turn_mode, TurnMode::BetweenTurns);
        assert_eq!(c.pos.turn[0].wizards, 1);
    }

    /// `lightning_is_no_spell_the_wizard_casts`, `lightning_does_nothing_on_either_side_of_the_switch`
    /// (no type carries Lightning: nothing is used, the turn mode stays WIZARD) and a team
    /// without a wizard.
    #[test]
    fn lightning_and_a_team_without_a_wizard_change_nothing() {
        let mut c = game();
        let mut e = entry(true);
        assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &spell(special_effect_key::LIGHTNING, Coord::new(10, 7)), &mut fx), Flow::Next);
        assert_eq!((c.pos.g.turn_mode, c.pos.turn[0].wizards, fx.pushed().len()), (TurnMode::Wizard, 1, 0));
        let mut c = game();
        c.pos.turn[0].wizards = -1;
        let mut e = entry(true);
        start(&mut c, &mut e, &mut Fx::new());
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &spell(special_effect_key::FIREBALL, Coord::new(10, 7)), &mut fx), Flow::Next);
        assert_eq!((c.pos.g.turn_mode, fx.pushed().len()), (TurnMode::Wizard, 0));
    }

    /// `a_fireball_hits_a_stunned_player_in_bb2025_from_the_switch_on`,
    /// `spell_and_target_in_wizard_mode_next_steps`, `bb2020_rules_also_pushes_sequence` and the
    /// away team's mirrored square: a use of the wizard is spent, the turn mode comes back, one
    /// sequence a player on the 3 × 3 squares, prone ones too, the first square's pushed last.
    #[test]
    fn the_fireball_hits_every_player_around_the_target() {
        let mut c = game();
        c.pos.turn[1].wizards = 2;
        c.pos.turn[1].inducements = ind::SPELL_OR_ROCK;
        c.pos.turn[0].wizards = 0;
        for (s, x, y, st) in [(1u8, 9, 6, STANDING), (2, 10, 7, PRONE), (40, 11, 8, STANDING), (41, 12, 7, STANDING)] {
            c.pos.board.set_coord(s, Coord::new(x, y));
            c.pos.board.set_state(s, PState(st));
        }
        let mut e = entry(false);
        start(&mut c, &mut e, &mut Fx::new());
        let mut fx = Box::new(Fx::new());
        // The away coach names (15, 7); mirrored, (10, 7).
        let at = Coord::new(10, 7).transform();
        assert_eq!(command(&mut c, &mut e, &spell(special_effect_key::FIREBALL, at), &mut fx), Flow::Next);
        assert_eq!(c.pos.g.turn_mode, TurnMode::BetweenTurns);
        assert_eq!((c.pos.turn[1].wizards, c.pos.turn[1].inducements & ind::SPELL_OR_ROCK), (1, ind::SPELL_OR_ROCK));
        let firsts: Vec<_> = fx.pushed().iter().filter(|x| x.step == StepId::SpecialEffect).map(|x| x.p).collect();
        let players: Vec<i16> = firsts.iter().map(|p| p[crate::steps::special_effect::PLAYER] - 1).collect();
        // Pushed last-first: (11, 8) first, then (10, 7), then (9, 6).
        assert_eq!(players, vec![40, 2, 1]);
        for p in &firsts {
            assert_eq!(p[crate::steps::special_effect::EFFECT], special_effect_key::FIREBALL as i16 + 1);
            assert_eq!(p[crate::steps::special_effect::FLAGS] & crate::steps::special_effect::F_ROLL_FOR_EFFECT, 1);
        }
    }

    /// `zap_on_prone_player_still_pushes_sequence`, `wizard_spell_action_zap_sets_zap_effect`:
    /// the zap pushes one sequence for the player on the target; the last use clears
    /// SPELL_OR_ROCK.
    #[test]
    fn the_zap_hits_the_player_on_the_target() {
        let mut c = game();
        c.pos.board.set_coord(3, Coord::new(5, 5));
        c.pos.board.set_state(3, PState(PRONE));
        let mut e = entry(true);
        start(&mut c, &mut e, &mut Fx::new());
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut e, &spell(special_effect_key::ZAP, Coord::new(5, 5)), &mut fx), Flow::Next);
        assert_eq!((c.pos.turn[0].wizards, c.pos.turn[0].inducements & ind::SPELL_OR_ROCK), (0, 0));
        let firsts: Vec<_> = fx.pushed().iter().filter(|x| x.step == StepId::SpecialEffect).map(|x| x.p).collect();
        assert_eq!(firsts.len(), 1);
        assert_eq!(firsts[0][crate::steps::special_effect::EFFECT], special_effect_key::ZAP as i16 + 1);
    }
}
