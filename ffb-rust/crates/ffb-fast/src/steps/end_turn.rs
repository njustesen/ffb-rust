//! bb2025 `StepEndTurn`: `ffb-engine/src/step/bb2025/step_end_turn.rs`.
//!
//! # Everything the engine step does, in its order (`execute_step`)
//!
//! 1. Hide the dialog, drop the step's prompt (no state).
//! 2. First pass only (`turn_nr == 0`): keep the playing team's turn number, the half and
//!    `is_home_turn_ending = home_playing` in the step.
//! 3. Only while not within the secret-weapon handling:
//!    1. Turn mode BLITZ, KICKOFF_RETURN, PASS_BLOCK, ILLEGAL_SUBSTITUTION, SWARMING or
//!       DUMP_OFF_PASS_BLOCK: publish END_TURN(true), next step. Nothing else.
//!    2. `touchdown` (once): ball in play, not moving, its carrier not prone or stunned, in the
//!       end zone the carrier attacks.
//!    3. `use_star_of_the_show` (once): on a touchdown by a player with an unused
//!       canGrantReRollAfterTouchdown skill a skill-use prompt (the step waits); else false.
//!    4. `mark_played_and_secret_weapons` (REGULAR or KICKOFF): every player on the pitch (a
//!       state that can be set up next drive, not RESERVE) with getsSentOffAtEndOfDrive gets
//!       `has_used_secret_weapon`; in REGULAR the playing team's such players count a turn played.
//!    5. `end_game = false`; `new_half` = both teams' turn number >= 8.
//!    6. Once (`next_sequence_pushed`):
//!       1. REGULAR / BLITZ: `stalling = false`; with the playing team's turn number >= 1 its
//!          additional assists = 0; the playing team's `cheering_fans_block_assist` = what is left.
//!       2. `active_shadowers` cleared.
//!       3. Touchdown: the scorer's touchdown count and the team's score + 1, `home_playing` =
//!          the scorer's team, off-turn: that team's turn number + 1 and `new_half` again; turn
//!          mode SETUP, `setup_offense = false`.
//!          No touchdown, KICKOFF: `home_playing` flipped, the new team's turn number + 1,
//!          `turn_started = false`, `first_turn_after_kickoff = true`, turn mode REGULAR.
//!          No touchdown, REGULAR: a new half → turn mode SETUP, `setup_offense = false`;
//!          else `home_playing` flipped and the new team's turn number + 1. Then (both)
//!          `turn_started = false`, `first_turn_after_kickoff = false` of the team now playing.
//!       4. `refresh_players_for_turn_start`: every player's ONCE_PER_TURN and
//!          ONCE_PER_TURN_BY_TEAM_MATE skills unused, the Wisdom of the White Dwarf grant
//!          removed; then per player with a state, home team first: BLOCKED / MOVING / FALLING /
//!          HIT_ON_GROUND → STANDING, STANDING / PRONE keep the base, both with active =
//!          (away player while home plays) or not hasToMissTurn; STUNNED of the team now playing
//!          → PRONE, not active; the used-Pro bit cleared for all; a player not set active
//!          loses the Baleful Hex enhancement.
//!       5. Move squares, track numbers, dice decorations cleared.
//!       6. Touchdown without a new half: ball off the pitch, not in play, ONCE_PER_DRIVE
//!          skills unused.
//!       7. The next sequence (`push_next_sequence`): new half → Kickoff (half 1; half 2 drawn
//!          with overtime, with coin choice) or `end_game`; touchdown → EndGame (golden goal)
//!          or Kickoff; turn mode not REGULAR → Kickoff; else Inducement(START_OF_OWN_TURN,
//!          `home_playing`). Kickoff also sets `remove_used_secret_weapons`. Sounds.
//!       8. Turn timer stopped, turn time 0 (server).
//! 4. New half or touchdown, once: `report_secret_weapons_used`: 2d6 per used secret weapon
//!    with a penalty value, home team first; the flag stays when total >= penalty.
//! 5. The gates (asked at a drive end that is not the end of the game): argue the call away,
//!    Bribery and Corruption re-roll of natural ones, argue the call home, re-roll again,
//!    bribes away, bribes home. Each is a prompt the step waits on; the answers roll a d6 per
//!    player argued or bribed for.
//! 6. With all four choices made:
//!    1. `remove_used_secret_weapons` (when asked): flagged players BANNED and boxed.
//!    2. `restore_weather` only before WEATHER_MAGE_STAYS (off the newest revision).
//!    3. `recover_knockouts_and_fainting` (once). New half or touchdown: zapped players
//!       restored; per KO player a d6 (+ keg, + Bugman's) → RESERVE and boxed; EXHAUSTED /
//!       SETUP_PREVENTED → RESERVE; in sweltering heat a d3 and that many random players per
//!       team EXHAUSTED and boxed; all players into the box. Always: the turn-end report.
//!    4. Cards and prayers UNTIL_END_OF_TURN and UNTIL_END_OF_OPPONENTS_TURN deactivated; at a
//!       drive end also UNTIL_END_OF_DRIVE and the cards UNTIL_END_OF_HALF, Dodgy Snack
//!       removed, the one-drive re-rolls taken back, `prepare_for_setup`; at a new half the
//!       leader state (half 1) and the prayers UNTIL_END_OF_HALF.
//!    5. Star of the Show re-roll (drive end, accepted), before or after the new half starts.
//!    6. `Game::start_turn`: pass coordinate, bomb pass state, acting player, thrower,
//!       defender, last defender cleared; both teams' per-turn flags and acted players
//!       cleared; `timeout_enforced = false`, `concession_possible = true`.
//!    7. Next step, with the sequence of 3.6.7. A new half that is not the last: `start_half`.
//!       `end_game`: the EndGame sequence. Turn timer, FUMBBL update (server).
//!
//! # Ported
//!
//! A fresh step (never waited) that ends a turn in turn mode REGULAR with no touchdown and no
//! new half, or hands over in turn mode KICKOFF: 2, 3.1, 3.2, 3.4, 3.5, 3.6.1 to 3.6.5, 3.6.7
//! (the Inducement sequence), 6.6 and 6.7, in that order. Every other branch is unported where
//! it is met; see `start`.
//!
//! Payload: the half and the turn number the engine step keeps from its first pass. All other
//! fields of the engine step are set only while it waits on a prompt, which is not entered.

use crate::acting::Unported;
use crate::board::{is_home_slot, Slot, NO_SLOT, SLOTS};
use crate::dice::Dice;
use crate::enums::{ParamKey, TurnMode};
use crate::geom::FIELD_WIDTH;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::props::{prop, SKILLS_REMOVE_EFFECTS_AT_END_OF_TURN, SKILLS_USABLE_EVERY_TURN, SKILLS_USAGE_REGULAR};
use crate::pstate::{BLOCKED, FALLING, HIT_ON_GROUND, MOVING, PRONE, RESERVE, STANDING, STUNNED};
use crate::rules::Ctx;
use crate::stack::Entry;
use crate::state::{td, Acting, Position, SkillSet, TurnData};
use crate::steps::{Field, FieldKind};
use crate::geom::Coord;

pub const HALF: usize = 0;
pub const TURN_NR: usize = 1;

pub const FIELDS: &[Field] = &[
    Field::new("half", HALF, FieldKind::Int, 0),
    Field::new("turnNr", TURN_NR, FieldKind::Int, 0),
];
pub const UNSET: &[&str] = &[
    "touchdown",
    "argueTheCallChoiceHome",
    "argueTheCallChoiceAway",
    "bribesChoiceHome",
    "bribesChoiceAway",
    "nextSequencePushed",
    "removeUsedSecretWeapons",
    "newHalf",
    "endGame",
    "withinSecretWeaponHandling",
    "playerIdsNaturalOnes",
    "playerIdsFailedBribe",
    "playerIdsArgued",
    "useStarOfTheShow",
    "playerIdTouchdown",
];

/// `Game::set_turn_mode`: the mode, and the mode before it as the last one.
pub fn set_turn_mode(pos: &mut Position, mode: TurnMode) {
    let g = &mut pos.g;
    let old = if g.turn_mode_null { None } else { Some(g.turn_mode) };
    if old == Some(mode) {
        return;
    }
    g.turn_mode = mode;
    g.turn_mode_null = false;
    if old.is_some() {
        g.last_turn_mode = old;
    }
}

/// `UtilServerSteps.checkTouchdown`. `StepEndTurn::check_touchdown` (`in_bounds` false) asks
/// only the end zone's column; `util_server_steps::check_touchdown` (`in_bounds` true) asks the
/// end zone's bounds. BB2025 has no movement in the end zone, so the blood lust guard of the
/// second never holds.
pub fn check_touchdown(pos: &Position, in_bounds: bool) -> bool {
    let g = &pos.g;
    if !g.ball_in_play || g.ball_moving || g.ball.is_none() {
        return false;
    }
    let carrier = pos.board.player_at(g.ball);
    if carrier == NO_SLOT {
        return false;
    }
    let Some(ps) = pos.board.state(carrier) else { return false };
    if ps.is_prone_or_stunned() {
        return false;
    }
    if in_bounds && !g.ball.is_on_pitch() {
        return false;
    }
    if is_home_slot(carrier) {
        g.ball.x == FIELD_WIDTH - 1
    } else {
        g.ball.x == 0
    }
}

/// The skills `refresh_players_for_turn_start` makes unused: usage type ONCE_PER_TURN (usable
/// every turn and not REGULAR) and ONCE_PER_TURN_BY_TEAM_MATE (BB2025 has no SPECIAL skill, so
/// these are the skills whose effects are not removed at the end of a turn).
pub const PER_TURN_SKILLS: SkillSet = {
    let mut m = [0u64; 4];
    let mut i = 0;
    while i < 4 {
        m[i] = (SKILLS_USABLE_EVERY_TURN[i] & !SKILLS_USAGE_REGULAR[i]) | !SKILLS_REMOVE_EFFECTS_AT_END_OF_TURN[i];
        i += 1;
    }
    // The last word holds the ids from 192 up.
    m[3] &= (1u64 << (crate::enums::SkillId::COUNT - 192)) - 1;
    SkillSet(m)
};

/// `TurnData::reset_for_turn` (the quick snap bonus and the eligibility cache are not held).
fn reset_for_turn(t: &mut TurnData) {
    t.blitzing = crate::board::NO_SLOT;
    t.flags &= !(td::BLITZ_USED
        | td::FOUL_USED
        | td::REROLL_USED
        | td::HAND_OVER_USED
        | td::PASS_USED
        | td::TTM_USED
        | td::KTM_USED
        | td::BOMB_USED
        | td::SECURE_THE_BALL_USED
        | td::PUNT_USED);
    t.acted = 0;
}

/// `Game::start_turn`.
fn start_turn(pos: &mut Position) {
    pos.g.pass_coordinate = Coord::NONE;
    pos.acting = Acting::NONE;
    reset_for_turn(&mut pos.turn[0]);
    reset_for_turn(&mut pos.turn[1]);
    pos.g.thrower = NO_SLOT;
    pos.g.thrower_action = None;
    pos.g.defender = NO_SLOT;
    pos.g.defender_action = None;
    pos.g.timeout_enforced = false;
    pos.g.concession_possible = true;
    pos.g.last_defender = NO_SLOT;
}

/// `UtilServerGame::mark_played_and_secret_weapons`: the secret weapon mark is not held, so a
/// player it would mark is unported. (Turns played: a statistic, not held.)
fn mark_played_and_secret_weapons(pos: &Position) -> Result<(), Unported> {
    if !matches!(pos.g.turn_mode, TurnMode::Regular | TurnMode::Kickoff) {
        return Ok(());
    }
    let mut s = 0;
    while s < SLOTS {
        if let Some(ps) = pos.board.state(s as Slot) {
            if ps.can_be_set_up_next_drive()
                && ps.base() != RESERVE
                && pos.players[s].has_prop(prop::GETS_SENT_OFF_AT_END_OF_DRIVE)
            {
                return Err(Unported("secret weapon mark"));
            }
        }
        s += 1;
    }
    Ok(())
}

/// `UtilPlayer::refresh_players_for_turn_start` with the BB2025 enhancement lists (Wisdom of
/// the White Dwarf for everybody, Baleful Hex for a player that is not set active).
fn refresh_players_for_turn_start(pos: &mut Position) -> Result<(), Unported> {
    let home_playing = pos.g.home_playing;
    let mut s = 0;
    while s < SLOTS {
        let p = &mut pos.players[s];
        let mut w = 0;
        while w < 4 {
            p.used.0[w] &= !PER_TURN_SKILLS.0[w];
            w += 1;
        }
        // Enhancement sources are not held: the grant cannot be taken back here.
        if p.wisdom_granted {
            return Err(Unported("wisdom of the white dwarf removal"));
        }
        s += 1;
    }
    let mut s = 0;
    while s < SLOTS {
        let slot = s as Slot;
        s += 1;
        let Some(ps) = pos.board.state(slot) else { continue };
        let is_home = is_home_slot(slot);
        let on_team_from_last_turn = !is_home && home_playing;
        let set_active = on_team_from_last_turn || !pos.players[slot as usize].has_prop(prop::HAS_TO_MISS_TURN);
        let base = ps.base();
        let new = if base == BLOCKED || base == MOVING || base == FALLING || base == HIT_ON_GROUND {
            Some(ps.change_base(STANDING).change_active(set_active))
        } else if base == STANDING || base == PRONE {
            Some(ps.change_active(set_active))
        } else if base == STUNNED && is_home == home_playing {
            Some(ps.change_base(PRONE).change_active(false))
        } else {
            None
        };
        let new = match new {
            Some(n) if n.has_used_pro() => Some(n.change_used_pro(false)),
            Some(n) => Some(n),
            None if ps.has_used_pro() => Some(ps.change_used_pro(false)),
            None => None,
        };
        if let Some(n) = new {
            pos.board.set_state(slot, n);
        }
        // The Baleful Hex enhancement (its source is not held) is removed here.
        if !set_active {
            return Err(Unported("baleful hex removal"));
        }
    }
    Ok(())
}

/// `start`.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let pos = &mut ctx.pos;
    // A step that ran before waited on a prompt (Star of the Show, argue the call, bribes).
    if e.p[TURN_NR] != 0 || e.p[HALF] != 0 {
        return Flow::Unported;
    }
    e.p[TURN_NR] = pos.turn[!pos.g.home_playing as usize].turn_nr;
    e.p[HALF] = pos.g.half as i16;
    if matches!(
        pos.g.turn_mode,
        TurnMode::Blitz
            | TurnMode::KickoffReturn
            | TurnMode::PassBlock
            | TurnMode::IllegalSubstitution
            | TurnMode::Swarming
            | TurnMode::DumpOffPassBlock
    ) {
        fx.publish(ParamKey::EndTurn, 1);
        return Flow::Next;
    }
    // Touchdown: the Star of the Show prompt, the score, the kick-off.
    if check_touchdown(pos, false) {
        return Flow::Unported;
    }
    if mark_played_and_secret_weapons(pos).is_err() {
        return Flow::Unported;
    }
    let new_half = pos.turn[0].turn_nr >= 8 && pos.turn[1].turn_nr >= 8;
    // (The skipped modes took BLITZ.)
    if pos.g.turn_mode == TurnMode::Regular {
        pos.g.stalling = false;
        if pos.turn[!pos.g.home_playing as usize].turn_nr >= 1 {
            if pos.g.home_playing {
                pos.g.home_additional_assists = 0;
            } else {
                pos.g.away_additional_assists = 0;
            }
        }
        // `cheering_fans_block_assist` of the turn data and `active_shadowers` are not held.
    }
    // The end of a half: set-up, KO recovery, secret weapons, the kick-off or the end of the game.
    if new_half {
        return Flow::Unported;
    }
    match pos.g.turn_mode {
        TurnMode::Kickoff => {
            pos.g.home_playing = !pos.g.home_playing;
            let t = pos.active_turn();
            t.turn_nr += 1;
            t.set_flag(td::TURN_STARTED, false);
            t.set_flag(td::FIRST_TURN_AFTER_KICKOFF, true);
            set_turn_mode(pos, TurnMode::Regular);
        }
        TurnMode::Regular => {
            pos.g.home_playing = !pos.g.home_playing;
            let t = pos.active_turn();
            t.turn_nr += 1;
            t.set_flag(td::TURN_STARTED, false);
            t.set_flag(td::FIRST_TURN_AFTER_KICKOFF, false);
        }
        // Any other mode goes on to the Kickoff sequence, which has no generator here.
        _ => return Flow::Unported,
    }
    if refresh_players_for_turn_start(pos).is_err() {
        return Flow::Unported;
    }
    pos.move_squares.clear();
    // `push_next_sequence`: no new half, no touchdown, turn mode REGULAR.
    super::init_inducement::inducement(fx, super::init_inducement::phase::START_OF_OWN_TURN, pos.g.home_playing, false);
    // Nothing is rolled or asked away from a drive end; the weather stays (WEATHER_MAGE_STAYS);
    // BB2025 prayers all last until the end of the game; cards are not held.
    start_turn(pos);
    Flow::Next
}

/// `set_parameter`: the engine step takes none.
pub fn set_param(_e: &mut Entry, _p: &Param) -> Recv {
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::{PlayerAction, SkillId, StepId};
    use crate::geom::Path;
    use crate::machine::{Halt, Machine, Steps};
    use crate::props::PropSet;
    use crate::pstate::{PState, BIT_ACTIVE, BIT_USED_PRO, KNOCKED_OUT};
    use crate::rules::Action;
    use crate::state::{MoveSq, PlayerData};
    use crate::steps::{end_inducement, forgone_stalling, init_inducement, pick_me_up};

    fn ctx() -> Ctx<SeededDice> {
        let mut pos = Position::blank();
        pos.turn[0].turn_nr = 3;
        pos.turn[1].turn_nr = 2;
        Ctx { pos, dice: SeededDice::new(0), path: Path::EMPTY }
    }

    fn place(pos: &mut Position, slot: Slot, x: i8, y: i8, state: u32) {
        pos.board.set_coord(slot, Coord::new(x, y));
        pos.board.set_state(slot, PState(state));
    }

    fn run(ctx: &mut Ctx<SeededDice>) -> (Flow, Entry, Box<Fx>) {
        let mut e = Entry::new(StepId::EndTurn);
        let mut fx = Box::new(Fx::new());
        let flow = start(ctx, &mut e, &mut fx);
        (flow, e, fx)
    }

    /// The group's steps as the machine calls them; any other kind waits.
    struct G;
    impl Steps for G {
        type Ctx = Ctx<SeededDice>;
        type Action = Action;
        fn ported(_step: StepId) -> bool {
            true
        }
        fn start(ctx: &mut Ctx<SeededDice>, e: &mut Entry, fx: &mut Fx) -> Flow {
            match e.step {
                StepId::EndTurn => start(ctx, e, fx),
                StepId::ForgoneStalling => forgone_stalling::start(ctx, e, fx),
                StepId::InitInducement => init_inducement::start(ctx, e, fx),
                StepId::EndInducement => end_inducement::start(ctx, e, fx),
                StepId::PickMeUp => pick_me_up::start(ctx, e, fx),
                _ => Flow::Continue,
            }
        }
        fn command(_ctx: &mut Ctx<SeededDice>, _e: &mut Entry, _a: &Action, _fx: &mut Fx) -> Flow {
            Flow::Unported
        }
        fn set_param(_ctx: &mut Ctx<SeededDice>, e: &mut Entry, p: &Param) -> Recv {
            match e.step {
                StepId::EndTurn => set_param(e, p),
                StepId::ForgoneStalling => forgone_stalling::set_param(e, p),
                StepId::InitInducement => init_inducement::set_param(e, p),
                StepId::EndInducement => end_inducement::set_param(e, p),
                StepId::PickMeUp => pick_me_up::set_param(e, p),
                _ => Recv::Pass,
            }
        }
        fn on_push(_ctx: &mut Ctx<SeededDice>, _seq: &[Entry]) {}
        fn finished(_ctx: &Ctx<SeededDice>) -> bool {
            false
        }
    }

    /// step_end_turn.rs `execute_step`, the REGULAR arm without a new half: the other team
    /// plays, its turn number goes up, its turn has not started; `start_turn` clears the
    /// per-turn flags of both teams, the acting player, thrower and defender; the
    /// START_OF_OWN_TURN Inducement sequence for the team now playing is pushed.
    #[test]
    fn a_regular_turn_change_hands_over_and_pushes_the_inducement_sequence() {
        let mut c = ctx();
        let pos = &mut c.pos;
        pos.g.stalling = true;
        pos.g.home_additional_assists = 1;
        pos.g.away_additional_assists = 1;
        pos.g.timeout_enforced = true;
        pos.g.defender = 40;
        pos.g.defender_action = Some(PlayerAction::Block);
        pos.g.last_defender = 40;
        pos.g.pass_coordinate = Coord::new(4, 4);
        pos.acting.slot = 2;
        pos.acting.action = Some(PlayerAction::Move);
        pos.turn[0].set_flag(td::BLITZ_USED | td::REROLL_USED | td::TURN_STARTED | td::COACH_BANNED, true);
        pos.turn[0].mark_acted(2);
        pos.turn[1].set_flag(td::TURN_STARTED | td::FIRST_TURN_AFTER_KICKOFF | td::FOUL_USED, true);
        pos.move_squares.add(MoveSq { c: Coord::new(3, 3), dodge: 0, gfi: 0 });
        let (flow, e, fx) = run(&mut c);
        assert_eq!(flow, Flow::Next);
        assert_eq!((e.p[TURN_NR], e.p[HALF]), (3, 1));
        let pos = &c.pos;
        assert!(!pos.g.home_playing);
        assert_eq!(pos.g.turn_mode, TurnMode::Regular);
        assert_eq!((pos.turn[0].turn_nr, pos.turn[1].turn_nr), (3, 3));
        // The team that played keeps `turn_started`; only the per-turn flags go.
        assert_eq!(pos.turn[0].flags, td::TURN_STARTED | td::COACH_BANNED);
        assert_eq!(pos.turn[0].acted, 0);
        assert_eq!(pos.turn[1].flags, 0);
        assert!(!pos.g.stalling && !pos.g.timeout_enforced && pos.g.concession_possible);
        assert_eq!((pos.g.home_additional_assists, pos.g.away_additional_assists), (0, 1));
        assert_eq!((pos.g.defender, pos.g.defender_action, pos.g.last_defender), (NO_SLOT, None, NO_SLOT));
        assert!(pos.g.pass_coordinate.is_none());
        assert_eq!(pos.acting, Acting::NONE);
        assert!(pos.move_squares.as_slice().is_empty());
        let ids: Vec<StepId> = fx.pushed().iter().map(|e| e.step).collect();
        assert_eq!(
            ids,
            [StepId::InitInducement, StepId::Apothecary, StepId::Apothecary, StepId::CatchScatterThrowIn, StepId::EndInducement]
        );
    }

    /// The additional assist is kept before the team's first turn (`turn_nr >= 1`).
    #[test]
    fn the_additional_assist_stays_before_the_first_turn() {
        let mut c = ctx();
        c.pos.turn[0].turn_nr = 0;
        c.pos.g.home_additional_assists = 1;
        assert_eq!(run(&mut c).0, Flow::Next);
        assert_eq!(c.pos.g.home_additional_assists, 1);
    }

    /// util_player.rs `refresh_players_for_turn_start`: the transitions per base, the stunned
    /// player of the team now playing, the used-Pro bit, the once-per-turn skills.
    #[test]
    fn players_are_refreshed_for_the_turn_start() {
        let mut c = ctx();
        let pos = &mut c.pos;
        place(pos, 0, 1, 1, MOVING);
        place(pos, 1, 2, 1, PRONE | BIT_USED_PRO);
        place(pos, 2, 3, 1, STUNNED | BIT_ACTIVE);
        place(pos, 3, 4, 1, BLOCKED | BIT_ACTIVE);
        place(pos, 4, crate::geom::RSV_HOME_X, 0, KNOCKED_OUT | BIT_USED_PRO);
        place(pos, 32, 10, 1, STUNNED | BIT_ACTIVE);
        place(pos, 33, 11, 1, STANDING);
        place(pos, 34, 12, 1, FALLING);
        place(pos, 35, 13, 1, HIT_ON_GROUND);
        let mut used = SkillSet::EMPTY;
        used.insert(SkillId::Dodge);
        used.insert(SkillId::Swoop);
        used.insert(SkillId::Leader);
        pos.players[33].used = used;
        assert_eq!(run(&mut c).0, Flow::Next);
        let st = |s: Slot| c.pos.board.state(s).unwrap().0;
        assert_eq!(st(0), STANDING | BIT_ACTIVE);
        assert_eq!(st(1), PRONE | BIT_ACTIVE);
        // Home is not the team now playing: its stunned player stays.
        assert_eq!(st(2), STUNNED | BIT_ACTIVE);
        assert_eq!(st(3), STANDING | BIT_ACTIVE);
        assert_eq!(st(4), KNOCKED_OUT);
        assert_eq!(st(32), PRONE);
        assert_eq!(st(33), STANDING | BIT_ACTIVE);
        assert_eq!(st(34), STANDING | BIT_ACTIVE);
        assert_eq!(st(35), STANDING | BIT_ACTIVE);
        let mut left = SkillSet::EMPTY;
        left.insert(SkillId::Leader);
        assert_eq!(c.pos.players[33].used, left);
    }

    /// skill_id.rs `usage_type`: ONCE_PER_TURN is Dodge, Pro, Lone Fouler, Sure Feet and
    /// Whirling Dervish, ONCE_PER_TURN_BY_TEAM_MATE is Swoop.
    #[test]
    fn the_per_turn_skills_are_the_engines() {
        let mut want = SkillSet::EMPTY;
        for s in [SkillId::Dodge, SkillId::Pro, SkillId::LoneFouler, SkillId::SureFeet, SkillId::WhirlingDervish, SkillId::Swoop] {
            want.insert(s);
        }
        assert_eq!(PER_TURN_SKILLS, want);
    }

    /// step_end_turn.rs: the skipped turn modes publish END_TURN and change nothing.
    #[test]
    fn a_skipped_turn_mode_only_publishes_end_turn() {
        for mode in [TurnMode::Blitz, TurnMode::KickoffReturn, TurnMode::PassBlock, TurnMode::IllegalSubstitution, TurnMode::Swarming, TurnMode::DumpOffPassBlock] {
            let mut c = ctx();
            c.pos.g.turn_mode = mode;
            c.pos.g.stalling = true;
            let mut m: Machine<Action> = Machine::new();
            // END_INDUCEMENT stores and consumes END_TURN.
            assert!(m.stack.push_sequence(&[Entry::new(StepId::EndTurn), Entry::new(StepId::NoOp), Entry::new(StepId::EndInducement)]));
            let mut fx = Box::new(Fx::new());
            assert_eq!(m.run::<G>(&mut c, &mut fx), Halt::Decision);
            assert_eq!(m.stack.entries()[0].p[end_inducement::END_TURN], 1);
            assert!(c.pos.g.home_playing && c.pos.g.stalling);
            assert_eq!(c.pos.turn[1].turn_nr, 2);
        }
    }

    /// step_end_turn.rs KICKOFF arm: the hand-over to the receiving team's first turn.
    #[test]
    fn a_kickoff_hand_over_starts_the_first_turn_after_the_kickoff() {
        let mut c = ctx();
        c.pos.g.turn_mode = TurnMode::Kickoff;
        c.pos.g.stalling = true;
        c.pos.turn[1].set_flag(td::TURN_STARTED, true);
        let (flow, _, fx) = run(&mut c);
        assert_eq!(flow, Flow::Next);
        let pos = &c.pos;
        assert!(!pos.g.home_playing);
        assert_eq!((pos.g.turn_mode, pos.g.last_turn_mode), (TurnMode::Regular, Some(TurnMode::Kickoff)));
        assert_eq!(pos.turn[1].turn_nr, 3);
        assert_eq!(pos.turn[1].flags, td::FIRST_TURN_AFTER_KICKOFF);
        // The stalling flag is reset in REGULAR only.
        assert!(pos.g.stalling);
        assert_eq!(fx.pushed()[0].step, StepId::InitInducement);
    }

    fn touchdown(c: &mut Ctx<SeededDice>) {
        place(&mut c.pos, 5, FIELD_WIDTH - 1, 7, STANDING | BIT_ACTIVE);
        c.pos.g.ball = Coord::new(FIELD_WIDTH - 1, 7);
        c.pos.g.ball_in_play = true;
    }

    /// step_end_turn.rs `check_touchdown` and pick-me-up's `touchdown_condition_skips_pick_me_up`.
    #[test]
    fn a_touchdown_needs_a_standing_carrier_in_the_far_end_zone() {
        let mut c = ctx();
        touchdown(&mut c);
        assert!(check_touchdown(&c.pos, false) && check_touchdown(&c.pos, true));
        c.pos.g.ball_moving = true;
        assert!(!check_touchdown(&c.pos, false));
        c.pos.g.ball_moving = false;
        c.pos.board.set_state(5, PState(PRONE));
        assert!(!check_touchdown(&c.pos, false));
        // An away carrier scores in the other end zone.
        let mut c = ctx();
        place(&mut c.pos, 40, FIELD_WIDTH - 1, 7, STANDING);
        c.pos.g.ball = Coord::new(FIELD_WIDTH - 1, 7);
        c.pos.g.ball_in_play = true;
        assert!(!check_touchdown(&c.pos, false));
        place(&mut c.pos, 40, 0, 7, STANDING);
        c.pos.g.ball = Coord::new(0, 7);
        assert!(check_touchdown(&c.pos, false));
    }

    #[test]
    fn the_unported_branches_report_themselves() {
        // A touchdown.
        let mut c = ctx();
        touchdown(&mut c);
        assert_eq!(run(&mut c).0, Flow::Unported);
        // The end of a half.
        let mut c = ctx();
        c.pos.turn[0].turn_nr = 8;
        c.pos.turn[1].turn_nr = 8;
        assert_eq!(run(&mut c).0, Flow::Unported);
        // A turn mode that goes on to the Kickoff sequence.
        let mut c = ctx();
        c.pos.g.turn_mode = TurnMode::Setup;
        assert_eq!(run(&mut c).0, Flow::Unported);
        // A secret weapon on the pitch; one in the reserve box is not marked.
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::SecretWeapon);
        let weapon = PlayerData::new([0; 5], skills, SkillSet::EMPTY, PropSet::EMPTY);
        let mut c = ctx();
        c.pos.players[6] = weapon;
        place(&mut c.pos, 6, 5, 5, STANDING);
        assert_eq!(run(&mut c).0, Flow::Unported);
        let mut c = ctx();
        c.pos.players[6] = weapon;
        place(&mut c.pos, 6, crate::geom::RSV_HOME_X, 0, RESERVE);
        assert_eq!(run(&mut c).0, Flow::Next);
        // A Wisdom of the White Dwarf grant.
        let mut c = ctx();
        c.pos.players[6].wisdom_granted = true;
        assert_eq!(run(&mut c).0, Flow::Unported);
        // A player that has to miss the turn (Baleful Hex): home while away starts.
        let mut hexed = PropSet::EMPTY;
        hexed.0[(prop::HAS_TO_MISS_TURN.0 >> 6) as usize] |= 1 << (prop::HAS_TO_MISS_TURN.0 & 63);
        let mut c = ctx();
        c.pos.players[6] = PlayerData::new([0; 5], SkillSet::EMPTY, SkillSet::EMPTY, hexed);
        place(&mut c.pos, 6, 5, 5, STANDING | BIT_ACTIVE);
        assert_eq!(run(&mut c).0, Flow::Unported);
        // The same player on the away team while home starts is set active.
        let mut c = ctx();
        c.pos.g.home_playing = false;
        c.pos.players[40] = PlayerData::new([0; 5], SkillSet::EMPTY, SkillSet::EMPTY, hexed);
        place(&mut c.pos, 40, 5, 5, STANDING);
        assert_eq!(run(&mut c).0, Flow::Next);
        assert_eq!(c.pos.board.state(40).unwrap().0, STANDING | BIT_ACTIVE);
        // A step that ran before.
        let mut c = ctx();
        let mut e = Entry::new(StepId::EndTurn).with(HALF, 1);
        assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Unported);
    }

    /// The whole turn change on the machine: END_TURN pushes the Inducement sequence over
    /// what lies below it, and INIT_INDUCEMENT stops at the window of a team with a Weather Mage.
    #[test]
    fn the_turn_change_runs_into_the_inducement_window() {
        let mut c = ctx();
        c.pos.turn[1].inducements = crate::state::ind::WEATHER;
        let mut m: Machine<Action> = Machine::new();
        assert!(m.stack.push_sequence(&[Entry::new(StepId::ForgoneStalling), Entry::new(StepId::EndTurn)]));
        let mut fx = Box::new(Fx::new());
        let halt = m.run::<G>(&mut c, &mut fx);
        // INIT_INDUCEMENT has its phase (START_OF_OWN_TURN) and stops at the use-inducement prompt.
        assert_eq!(halt, Halt::Unported(StepId::InitInducement));
        assert!(!c.pos.g.home_playing);
        let mut c = ctx();
        c.pos.turn[1].inducements = crate::state::ind::WEATHER;
        let mut e = Entry::new(StepId::InitInducement);
        init_inducement::set_param(&mut e, &Param { key: ParamKey::InducementPhase, v: init_inducement::phase::START_OF_OWN_TURN as i32 });
        assert_eq!(init_inducement::start(&mut c, &mut e, &mut Fx::new()), Flow::Unported);
    }

    #[test]
    fn set_turn_mode_keeps_the_mode_before() {
        let mut pos = Position::blank();
        set_turn_mode(&mut pos, TurnMode::Regular);
        assert_eq!(pos.g.last_turn_mode, None);
        set_turn_mode(&mut pos, TurnMode::BetweenTurns);
        assert_eq!((pos.g.turn_mode, pos.g.last_turn_mode), (TurnMode::BetweenTurns, Some(TurnMode::Regular)));
        pos.g.turn_mode_null = true;
        set_turn_mode(&mut pos, TurnMode::Setup);
        assert_eq!((pos.g.turn_mode, pos.g.turn_mode_null, pos.g.last_turn_mode), (TurnMode::Setup, false, Some(TurnMode::Regular)));
    }
}
