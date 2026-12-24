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
//! A fresh step (never waited) that ends a turn in turn mode REGULAR or hands over in turn mode
//! KICKOFF: 2, 3.1, 3.2, 3.4 (the secret weapon mark), 3.5, 3.6.1 to 3.6.5, 3.6.7 (the
//! Inducement sequence), 6.6 and 6.7, in that order.
//!
//! The end of a drive, by a touchdown before overtime or by the end of the first half: also
//! 3.6.3 (the score, the scorer's team plays, SETUP mode), 3.6.6, 3.6.7 (the Kickoff sequence,
//! `seqs::kickoff`), 6.3 (knock-out recovery, sweltering heat, everybody into the box), 6.4
//! (the one-drive re-rolls, `prepare_for_setup`, the leader state at half time) and 6.7
//! (`start_half`).
//!
//! Unported, where it is met (see `start` and `drive_end_is_held`): the Star of the Show
//! prompt; a drive end with a used secret weapon (4, 5, 6.1), a zapped player or a Dodgy
//! Snack; the end of the second half and of overtime (the end of the game, the overtime
//! kick-off) and a touchdown in overtime; a new half with a CONDITIONAL_REROLL inducement.
//!
//! Payload: the half and the turn number the engine step keeps from its first pass. All other
//! fields of the engine step are set only while it waits on a prompt, which is not entered.

use crate::acting::Unported;
use crate::board::{is_home_slot, Slot, NO_SLOT, SLOTS};
use crate::dice::Dice;
use crate::enums::{ParamKey, SkillId, TurnMode};
use crate::state::{ind, opt};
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
pub(crate) fn start_turn(pos: &mut Position) {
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

/// `UtilServerGame::mark_played_and_secret_weapons`: in REGULAR and KICKOFF mode every player
/// whose state can be set up next drive and is not RESERVE, with `getsSentOffAtEndOfDrive`,
/// is marked as having used a secret weapon. (Turns played: a statistic, not held.)
pub(crate) fn mark_played_and_secret_weapons(pos: &mut Position) {
    if !matches!(pos.g.turn_mode, TurnMode::Regular | TurnMode::Kickoff) {
        return;
    }
    // The slots with a state, in slot order.
    let mut left = pos.board.state_slots();
    while left != 0 {
        let s = left.trailing_zeros() as usize;
        left &= left - 1;
        if let Some(ps) = pos.board.state(s as Slot) {
            if ps.can_be_set_up_next_drive()
                && ps.base() != RESERVE
                && pos.players[s].has_prop(prop::GETS_SENT_OFF_AT_END_OF_DRIVE)
            {
                pos.g.secret_weapon_used[s / crate::board::TEAM_SLOTS] |= 1 << (s % crate::board::TEAM_SLOTS);
            }
        }
    }
}

/// `UtilPlayer::refresh_players_for_turn_start` with the BB2025 enhancement lists (Wisdom of
/// the White Dwarf for everybody, Baleful Hex for a player that is not set active).
pub(crate) fn refresh_players_for_turn_start(pos: &mut Position) -> Result<(), Unported> {
    let home_playing = pos.g.home_playing;
    let mut s = 0;
    while s < SLOTS {
        let mut w = 0;
        while w < 4 {
            pos.used[s].0[w] &= !PER_TURN_SKILLS.0[w];
            w += 1;
        }
        // Enhancement sources are not held: the grant cannot be taken back here.
        if pos.players[s].wisdom_granted {
            return Err(Unported("wisdom of the white dwarf removal"));
        }
        s += 1;
    }
    // The slots with a state, in slot order (a pass sets states and takes none away).
    let mut left = pos.board.state_slots();
    while left != 0 {
        let slot = left.trailing_zeros() as Slot;
        left &= left - 1;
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
        // (A state that stays as it is needs no write: `Board::set_state` with the state a
        // player has changes nothing, the derived sets are functions of the states.)
        if let Some(n) = new {
            if n != ps {
                pos.board.set_state(slot, n);
            }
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
    let touchdown = check_touchdown(pos, false);
    let scorer = if touchdown { pos.board.player_at(pos.g.ball) } else { NO_SLOT };
    // Star of the Show: the skill-use prompt.
    if touchdown && pos.has_unused_prop(scorer, prop::CAN_GRANT_RE_ROLL_AFTER_TOUCHDOWN) {
        return Flow::Unported;
    }
    mark_played_and_secret_weapons(pos);
    let mut new_half = pos.turn[0].turn_nr >= 8 && pos.turn[1].turn_nr >= 8;
    let scorer_home = touchdown && is_home_slot(scorer);
    let off_turn_touchdown = touchdown && scorer_home != pos.g.home_playing;
    if off_turn_touchdown {
        // The scorer's team gets a turn more, and the half is asked again.
        let (own, other) = (!scorer_home as usize, scorer_home as usize);
        new_half = pos.turn[own].turn_nr + 1 >= 8 && pos.turn[other].turn_nr >= 8;
    }
    let drive_end = touchdown || new_half;
    if drive_end && !drive_end_is_held(pos, touchdown, new_half) {
        return Flow::Unported;
    }
    // (The skipped modes took BLITZ.)
    if pos.g.turn_mode == TurnMode::Regular {
        pos.g.stalling = false;
        let home = pos.g.home_playing;
        if pos.turn[!home as usize].turn_nr >= 1 {
            if home {
                pos.g.home_additional_assists = 0;
            } else {
                pos.g.away_additional_assists = 0;
            }
        }
        pos.turn[!home as usize].cheering_fans_block_assist =
            if home { pos.g.home_additional_assists } else { pos.g.away_additional_assists };
    }
    // `active_shadowers.clear()`: at every end of a turn the skipped modes do not take.
    pos.clear_shadowers();
    if touchdown {
        // (The scorer's touchdown count is a statistic, not held.)
        pos.g.score[!scorer_home as usize] += 1;
        pos.g.home_playing = scorer_home;
        if off_turn_touchdown {
            pos.active_turn().turn_nr += 1;
        }
        set_turn_mode(pos, TurnMode::Setup);
        pos.g.setup_offense = false;
    } else {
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
                if new_half {
                    set_turn_mode(pos, TurnMode::Setup);
                    pos.g.setup_offense = false;
                } else {
                    pos.g.home_playing = !pos.g.home_playing;
                    pos.active_turn().turn_nr += 1;
                }
                let t = pos.active_turn();
                t.set_flag(td::TURN_STARTED, false);
                t.set_flag(td::FIRST_TURN_AFTER_KICKOFF, false);
            }
            // Any other mode keeps the play and goes on to the Kickoff sequence: not met in a
            // ported flow.
            _ => return Flow::Unported,
        }
    }
    if refresh_players_for_turn_start(pos).is_err() {
        return Flow::Unported;
    }
    pos.move_squares.clear();
    if !new_half && touchdown {
        pos.g.ball = Coord::NONE;
        pos.g.ball_in_play = false;
        reset_used(pos, &ONCE_PER_DRIVE_SKILLS);
    }
    // `push_next_sequence`.
    // The end of the second half (`drive_end_is_held`: not drawn with overtime): `end_game`,
    // the EndGame sequence is pushed at the end and no half starts.
    let end_game = new_half && pos.g.half == 2;
    if end_game {
        crate::seqs::end_game(fx);
    } else if drive_end {
        // Half 1 ends, or a touchdown before overtime: the kick-off (`drive_end_is_held`).
        crate::seqs::kickoff(fx, false, pos.g.options & opt::ASK_FOR_KICK_AFTER_ROLL != 0);
    } else {
        super::init_inducement::inducement(fx, super::init_inducement::phase::START_OF_OWN_TURN, pos.g.home_playing, false);
    }
    // No secret weapon was used (`drive_end_is_held`): nothing is rolled or asked for one. The
    // weather stays (WEATHER_MAGE_STAYS); BB2025 prayers all last until the end of the game;
    // cards are not held.
    if drive_end {
        recover_knockouts_and_fainting(ctx);
        let pos = &mut ctx.pos;
        // The Dodgy Snack lasts to the end of the drive.
        if pos.g.overlay.any() {
            pos.g.overlay.remove_kind(crate::state::ov::SNACK);
        }
        remove_rerolls_lasting_for_drive(pos, true, new_half);
        remove_rerolls_lasting_for_drive(pos, false, new_half);
        prepare_for_setup(pos, true);
        prepare_for_setup(pos, false);
        if new_half && pos.g.half <= 1 && !super::kickoff::update_player_state_dependent_properties(pos) {
            return Flow::Unported;
        }
    }
    let pos = &mut ctx.pos;
    start_turn(pos);
    if new_half && !end_game {
        start_half(pos, pos.g.half + 1);
    }
    Flow::Next
}

/// The usage type ONCE_PER_DRIVE of BB2025 (`SkillFactory::usage_type_in`).
pub const ONCE_PER_DRIVE_SKILLS: [SkillId; 2] = [SkillId::BeerBarrelBash, SkillId::RaidingParty];

/// The usage type ONCE_PER_HALF of BB2025 in the generated table (`SkillFactory::usage_type_in`).
pub const ONCE_PER_HALF_SKILLS: [SkillId; 11] = [
    SkillId::BlastinSolvesEverything,
    SkillId::CatchOfTheDay,
    SkillId::FrenziedRush,
    SkillId::FuriousOutburst,
    SkillId::Leader,
    SkillId::MesmerisingDance,
    SkillId::PutridRegurgitation,
    SkillId::SlashingNails,
    SkillId::ThinkingMansTroll,
    SkillId::ViciousVines,
    SkillId::WatchOut,
];

/// Skills whose ONCE_PER_HALF comes from the hand-kept `SkillId::usage_type` only when the
/// generated BB2025 table has no row for them; a used one makes the new half unported.
const ONCE_PER_HALF_BY_FALLBACK: [SkillId; 3] = [SkillId::GhostlyFlames, SkillId::ThenIStartedBlastin, SkillId::IllCarryYou];

/// `Player::reset_used_skills_in` for every player.
fn reset_used(pos: &mut Position, skills: &[SkillId]) {
    let mut s = 0;
    while s < SLOTS {
        for k in skills {
            pos.used[s].remove(*k);
        }
        s += 1;
    }
}

/// Whether the end of this drive is made of state `Position` holds. Not held, and so unported:
/// a zapped player, a used secret weapon (its ban roll, the argue
/// and bribe prompts, the send-off); the end of the second half or of overtime (the end of the
/// game, or the overtime kick-off with its coin toss); a touchdown in overtime (golden goal);
/// at a new half the uses of a CONDITIONAL_REROLL inducement, a used skill whose usage type
/// the generated table may not list, and the partner enhancement
/// (`reducesLonerRollIfPartnerIsHurt`); a half that ends outside REGULAR mode without a
/// touchdown.
fn drive_end_is_held(pos: &Position, touchdown: bool, new_half: bool) -> bool {
    if pos.g.drive_end_unheld || pos.g.secret_weapon_used != [0; 2] {
        return false;
    }
    if new_half {
        // The second half ends the game, unless it is drawn with overtime (the overtime
        // kick-off with its coin toss).
        let ends_game = pos.g.half == 2
            && !pos.g.end_unheld
            && !(pos.g.options & opt::OVERTIME != 0 && pos.g.score[0] == pos.g.score[1]);
        if pos.g.half != 1 && !ends_game {
            return false;
        }
        if !touchdown && pos.g.turn_mode != TurnMode::Regular {
            return false;
        }
        if (pos.turn[0].inducements | pos.turn[1].inducements) & ind::CONDITIONAL_REROLL != 0 {
            return false;
        }
        let mut s = 0;
        while s < SLOTS {
            let p = &pos.players[s];
            if p.has_prop(prop::REDUCES_LONER_ROLL_IF_PARTNER_IS_HURT) {
                return false;
            }
            for k in ONCE_PER_HALF_BY_FALLBACK {
                if pos.used[s].has(k) {
                    return false;
                }
            }
            s += 1;
        }
        true
    } else {
        pos.g.half < 3
    }
}

/// `UtilBox::put_player_into_box`: the first free row of the box column of the player's state.
pub(crate) fn put_player_into_box(pos: &mut Position, slot: Slot) {
    use crate::geom::*;
    use crate::pstate::{BADLY_HURT, BANNED, EXHAUSTED, KNOCKED_OUT, MISSING, RIP, SERIOUS_INJURY, SETUP_PREVENTED};
    let home = is_home_slot(slot);
    let Some(state) = pos.board.state(slot) else { return };
    let base = state.base();
    let (h, a) = if base == RESERVE || base == EXHAUSTED || base == SETUP_PREVENTED {
        (RSV_HOME_X, RSV_AWAY_X)
    } else if base == KNOCKED_OUT {
        (KO_HOME_X, KO_AWAY_X)
    } else if base == BADLY_HURT {
        (BH_HOME_X, BH_AWAY_X)
    } else if base == SERIOUS_INJURY {
        (SI_HOME_X, SI_AWAY_X)
    } else if base == RIP {
        (RIP_HOME_X, RIP_AWAY_X)
    } else if base == BANNED {
        (BAN_HOME_X, BAN_AWAY_X)
    } else if base == MISSING {
        (MNG_HOME_X, MNG_AWAY_X)
    } else {
        return;
    };
    let x = if home { h } else { a };
    pos.board.remove_coord(slot);
    let y = first_free_box_row(pos, x);
    debug_assert_eq!(y, first_free_box_row_walk(pos, x));
    pos.board.set_coord(slot, Coord::new(x, y));
}

/// The first row of box column `x` nobody is in: the rows taken, in one pass over the players
/// (a box square holds a player exactly when one has its coordinate; at most `SLOTS` rows are
/// taken, so a free one is among the first 64). The same row as the walk below
/// (`tests::the_first_free_box_row_is_the_walks`).
#[inline]
fn first_free_box_row(pos: &Position, x: i8) -> i8 {
    let mut taken = 0u64;
    let mut s = 0;
    while s < SLOTS {
        let c = pos.board.coord(s as Slot);
        if c.x == x && c.y >= 0 && c.y < 64 {
            taken |= 1 << c.y;
        }
        s += 1;
    }
    (!taken).trailing_zeros() as i8
}

/// [`first_free_box_row`] as `put_player_into_box` walked first: row by row, asking who is there.
#[allow(dead_code)]
fn first_free_box_row_walk(pos: &Position, x: i8) -> i8 {
    let mut y = 0;
    while pos.board.player_at(Coord::new(x, y)) != NO_SLOT {
        y += 1;
    }
    y
}

/// `recover_knockouts_and_fainting` at a drive end, without zapped players: per knocked-out
/// player (home team first) a d6, recovering on more than 1 and, with the team's bonus, more
/// than 3: RESERVE and boxed; EXHAUSTED and SETUP_PREVENTED players RESERVE; in sweltering
/// heat a d3, and per team that many random players on the pitch EXHAUSTED and boxed; then
/// `UtilBox::put_all_players_into_box`.
fn recover_knockouts_and_fainting<D: Dice>(ctx: &mut Ctx<D>) {
    use crate::dice::RollKind;
    use crate::pstate::{EXHAUSTED, KNOCKED_OUT, SETUP_PREVENTED};
    let sweltering = ctx.pos.g.weather == crate::enums::Weather::SwelteringHeat;
    let mut s = 0;
    while s < SLOTS {
        let slot = s as Slot;
        s += 1;
        let Some(state) = ctx.pos.board.state(slot) else { continue };
        let base = state.base();
        if base == KNOCKED_OUT {
            let bonus = ctx.pos.turn[!is_home_slot(slot) as usize].ko_recovery_bonus as i32;
            let roll = ctx.dice.d6(RollKind::Other);
            if roll > 1 && roll + bonus > 3 {
                ctx.pos.board.set_state(slot, state.change_base(RESERVE));
                put_player_into_box(&mut ctx.pos, slot);
            }
        }
        if base == EXHAUSTED || base == SETUP_PREVENTED {
            ctx.pos.board.set_state(slot, state.change_base(RESERVE));
        }
    }
    if sweltering {
        let fainting = ctx.dice.d3(RollKind::Other);
        for home in [true, false] {
            // The team's players on the pitch, in team order; a pick leaves the list.
            let mut on_pitch = [NO_SLOT; crate::board::TEAM_SLOTS];
            let mut n = 0;
            for t in super::kickoff::team_slots(home) {
                let c = ctx.pos.board.coord(t as Slot);
                if c.is_some() && !c.is_box() {
                    on_pitch[n] = t as Slot;
                    n += 1;
                }
            }
            let mut i = 0;
            while i < fainting && n > 0 {
                let at = ctx.dice.range(n as u32, RollKind::Other) as usize;
                let slot = on_pitch[at];
                on_pitch.copy_within(at + 1..n, at);
                n -= 1;
                if let Some(cur) = ctx.pos.board.state(slot) {
                    ctx.pos.board.set_state(slot, cur.change_base(EXHAUSTED));
                }
                put_player_into_box(&mut ctx.pos, slot);
                i += 1;
            }
        }
    }
    // `UtilBox::put_all_players_into_box`.
    let pos = &mut ctx.pos;
    pos.board.refresh_boxes();
    let mut s = 0;
    while s < SLOTS {
        let slot = s as Slot;
        s += 1;
        if let Some(state) = pos.board.state(slot) {
            if state.can_be_set_up_next_drive() {
                pos.board.set_state(slot, state.change_base(RESERVE));
                put_player_into_box(pos, slot);
            }
        }
    }
}

/// `StepEndTurn::remove_rerolls_lasting_for_drive`.
fn remove_rerolls_lasting_for_drive(pos: &mut Position, home: bool, new_half: bool) {
    let half = pos.g.half;
    let t = &mut pos.turn[!home as usize];
    let sum = t.rerolls_brilliant_coaching_one_drive + t.rerolls_pump_up_the_crowd_one_drive + t.reroll_show_star_one_drive;
    if sum <= 0 {
        return;
    }
    t.rerolls_brilliant_coaching_one_drive = 0;
    t.rerolls_pump_up_the_crowd_one_drive = 0;
    t.reroll_show_star_one_drive = 0;
    if !new_half || half > 1 {
        t.rerolls = if t.rerolls > sum { t.rerolls - sum } else { 0 };
    }
}

/// `UtilServerGame::prepare_for_setup_team`: with eleven or more RESERVE players who are not
/// keen (`canJoinTeamIfLessThanEleven`), the keen RESERVE players are SETUP_PREVENTED.
pub fn prepare_for_setup(pos: &mut Position, home: bool) {
    let mut non_keen = 0;
    let mut keen = 0;
    for s in super::kickoff::team_slots(home) {
        if pos.board.state(s as Slot).is_some_and(|st| st.base() == RESERVE) {
            if pos.players[s].has_prop(prop::CAN_JOIN_TEAM_IF_LESS_THAN_ELEVEN) {
                keen += 1;
            } else {
                non_keen += 1;
            }
        }
    }
    if keen == 0 || non_keen < 11 {
        return;
    }
    for s in super::kickoff::team_slots(home) {
        if let Some(st) = pos.board.state(s as Slot) {
            if st.base() == RESERVE && pos.players[s].has_prop(prop::CAN_JOIN_TEAM_IF_LESS_THAN_ELEVEN) {
                pos.board.set_state(s as Slot, st.change_base(crate::pstate::SETUP_PREVENTED));
            }
        }
    }
}

/// bb2025 `StateMechanic::start_half` for half 2 and later (the apothecaries are set only for
/// half 1): the half, the turn counters, who plays, the ball off the pitch; up to half 2 the
/// re-rolls from the team sheet and the REROLL inducement, the leaders forgotten, the
/// ONCE_PER_HALF skills unused; the ONCE_PER_DRIVE skills unused. (The CONDITIONAL_REROLL uses
/// are not held: `drive_end_is_held`.)
fn start_half(pos: &mut Position, half: i8) {
    pos.g.half = half;
    pos.turn[0].turn_nr = 0;
    pos.turn[1].turn_nr = 0;
    pos.g.home_playing = if pos.g.home_first_offense { half % 2 == 0 } else { half % 2 != 0 };
    pos.g.ball = Coord::NONE;
    pos.g.ball_in_play = false;
    if half <= 2 {
        for t in 0..2 {
            pos.turn[t].rerolls = pos.g.team_rerolls[t] + pos.g.extra_rerolls[t];
            pos.turn[t].leader_state = crate::enums::LeaderState::None;
        }
        pos.g.leaders = [0; 2];
        reset_used(pos, &ONCE_PER_HALF_SKILLS);
    }
    reset_used(pos, &ONCE_PER_DRIVE_SKILLS);
}

/// The START_GAME branch of bb2025 `StepInitKickoff`: `StateMechanic::start_half(1)` (with
/// `add_apothecaries` of the first half), no chef rolls (`roll_for_chef_at_start_of_half` is
/// false for BB2025), SETUP mode, `Game::start_turn`, `prepare_for_setup` for both teams.
/// False, with nothing changed, when the start of a half reaches state that is not held: the
/// uses of a CONDITIONAL_REROLL inducement, a used skill whose usage type the generated table
/// may not list, the partner enhancement (as `drive_end_is_held` at a new half).
pub fn start_game(pos: &mut Position) -> bool {
    if (pos.turn[0].inducements | pos.turn[1].inducements) & ind::CONDITIONAL_REROLL != 0 {
        return false;
    }
    let mut s = 0;
    while s < SLOTS {
        let p = &pos.players[s];
        if p.has_prop(prop::REDUCES_LONER_ROLL_IF_PARTNER_IS_HURT) {
            return false;
        }
        for k in ONCE_PER_HALF_BY_FALLBACK {
            if pos.used[s].has(k) {
                return false;
            }
        }
        s += 1;
    }
    // `add_apothecaries` (home, away) comes before the re-rolls; they touch different fields.
    for t in 0..2 {
        pos.turn[t].apothecaries = pos.g.team_apothecaries[t];
        let wandering = pos.g.extra_apothecaries[t];
        if wandering > 0 {
            pos.turn[t].apothecaries += wandering;
            pos.turn[t].wandering_apothecaries = wandering;
        }
        let doctors = pos.g.extra_plague_doctors[t];
        if doctors > 0 {
            pos.turn[t].plague_doctors = doctors;
        }
    }
    start_half(pos, 1);
    set_turn_mode(pos, TurnMode::Setup);
    start_turn(pos);
    prepare_for_setup(pos, true);
    prepare_for_setup(pos, false);
    true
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

    /// `first_free_box_row` against the walk it replaced, for every box column of random
    /// positions: players in the boxes (few columns and low rows, so that rows fill up and
    /// leave gaps), on the pitch and nowhere; and `put_player_into_box` puts the same player
    /// on the same square either way.
    #[test]
    fn the_first_free_box_row_is_the_walks() {
        use crate::geom::*;
        use crate::pstate::{BADLY_HURT, RESERVE};
        const COLUMNS: [i8; 14] = [
            RSV_HOME_X, RSV_AWAY_X, KO_HOME_X, KO_AWAY_X, BH_HOME_X, BH_AWAY_X, SI_HOME_X, SI_AWAY_X, RIP_HOME_X, RIP_AWAY_X, BAN_HOME_X, BAN_AWAY_X,
            MNG_HOME_X, MNG_AWAY_X,
        ];
        let mut r = crate::moves::tests::Rng(0xB0C5_0F7E_D06E_0075);
        let (mut asked, mut gaps, mut deep, mut put) = (0u32, 0u32, 0u32, 0u32);
        for i in 0..20_000u32 {
            let mut pos = Position::blank();
            let columns = 1 + r.below(4) as usize;
            let rows = 1 + r.below(34);
            for slot in 0..SLOTS as Slot {
                match r.below(8) {
                    0 => {}
                    1 => pos.board.set_coord(slot, Coord::new(r.below(26) as i8, r.below(15) as i8)),
                    _ => pos.board.set_coord(slot, Coord::new(COLUMNS[r.below(columns as u64) as usize], r.below(rows) as i8)),
                }
                pos.board.set_state(slot, PState([RESERVE, KNOCKED_OUT, BADLY_HURT, STANDING][r.below(4) as usize]));
            }
            for x in COLUMNS {
                let y = first_free_box_row(&pos, x);
                assert_eq!(y, first_free_box_row_walk(&pos, x), "case {i} column {x}");
                asked += 1;
                gaps += (0..SLOTS as Slot).any(|s| pos.board.coord(s).x == x && pos.board.coord(s).y > y) as u32;
                deep += (y > 8) as u32;
            }
            // The whole helper, on a copy, against its walk written out.
            let slot = r.below(SLOTS as u64) as Slot;
            let mut boxed = pos;
            put_player_into_box(&mut boxed, slot);
            let at = boxed.board.coord(slot);
            // (A standing player has no box and stays where he is.)
            if pos.board.state(slot).is_some_and(|s| s.base() != STANDING) {
                let mut walked = pos;
                walked.board.remove_coord(slot);
                assert!(COLUMNS.contains(&at.x), "case {i}: not boxed");
                assert_eq!(at.y, first_free_box_row_walk(&walked, at.x), "case {i}: the player's row");
                put += 1;
            } else {
                assert_eq!(at, pos.board.coord(slot), "case {i}: moved");
            }
        }
        println!("BOXROW columns asked {asked}, with a gap below a player {gaps}, first free row past 8: {deep}; players boxed {put}");
        assert!(asked > 200_000 && gaps > 20_000 && deep > 1_000 && put > 10_000, "{asked} {gaps} {deep} {put}");
    }

    /// `start_game_mode_transitions_to_setup_and_calls_start_half`,
    /// `start_half_apothecaries_set_at_half_1`, `add_apothecaries_adds_wandering_from_inducement_set`,
    /// `add_apothecaries_adds_plague_doctors`.
    #[test]
    fn the_start_of_the_game_starts_the_first_half() {
        let mut pos = Position::blank();
        pos.g.turn_mode = TurnMode::StartGame;
        pos.g.team_rerolls = [2, 1];
        pos.g.team_apothecaries = [1, 0];
        pos.g.extra_apothecaries = [1, 0];
        pos.g.extra_plague_doctors = [0, 2];
        pos.g.home_first_offense = true;
        assert!(start_game(&mut pos));
        assert_eq!(pos.g.half, 1);
        assert_eq!(pos.g.turn_mode, TurnMode::Setup);
        assert!(!pos.g.home_playing);
        assert_eq!((pos.turn[0].rerolls, pos.turn[1].rerolls), (2, 1));
        assert_eq!((pos.turn[0].apothecaries, pos.turn[0].wandering_apothecaries), (2, 1));
        assert_eq!((pos.turn[1].apothecaries, pos.turn[1].plague_doctors), (0, 2));
        // Not held: the uses of a conditional re-roll.
        let mut pos = Position::blank();
        pos.turn[1].inducements |= ind::CONDITIONAL_REROLL;
        assert!(!start_game(&mut pos));
        assert_eq!(pos.g.half, Position::blank().g.half);
    }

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
        pos.used[33] = used;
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
        assert_eq!(c.pos.used[33], left);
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

    /// step_end_turn.rs `touchdown_increments_home_score`, `touchdown_sets_turn_mode_setup`,
    /// `touchdown_clears_the_ball`, `once_per_drive_marks_reset_at_a_touchdown_drive_end`,
    /// `knocked_out_players_roll_for_recovery`, `players_go_back_to_the_reserves`,
    /// `one_drive_rerolls_are_removed`, and the kick-off pushed by `push_next_sequence`.
    #[test]
    fn a_touchdown_ends_the_drive() {
        for seed in 0..12 {
            let mut c = ctx();
            c.dice = SeededDice::new(seed);
            touchdown(&mut c);
            let pos = &mut c.pos;
            place(pos, 6, 10, 7, PRONE);
            place(pos, 40, 12, 7, STANDING | BIT_ACTIVE);
            place(pos, 41, crate::geom::KO_AWAY_X, 0, KNOCKED_OUT);
            place(pos, 42, crate::geom::RSV_AWAY_X, 0, RESERVE | BIT_ACTIVE);
            place(pos, 43, crate::geom::BH_AWAY_X, 0, crate::pstate::BADLY_HURT);
            pos.used[6].insert(SkillId::BeerBarrelBash);
            pos.used[6].insert(SkillId::Leader);
            pos.turn[0].rerolls = 3;
            pos.turn[0].rerolls_brilliant_coaching_one_drive = 1;
            pos.turn[1].rerolls = 2;
            let roll = SeededDice::new(seed).d6(crate::dice::RollKind::Other);
            let (flow, _, fx) = run(&mut c);
            assert_eq!(flow, Flow::Next);
            let pos = &c.pos;
            assert_eq!(pos.g.score, [1, 0]);
            assert!(pos.g.home_playing && !pos.g.setup_offense);
            assert_eq!((pos.g.turn_mode, pos.g.half), (TurnMode::Setup, 1));
            assert_eq!((pos.turn[0].turn_nr, pos.turn[1].turn_nr), (3, 2));
            assert!(pos.g.ball.is_none() && !pos.g.ball_in_play);
            assert_eq!((pos.turn[0].rerolls, pos.turn[0].rerolls_brilliant_coaching_one_drive, pos.turn[1].rerolls), (2, 0, 2));
            assert!(!pos.used[6].has(SkillId::BeerBarrelBash) && pos.used[6].has(SkillId::Leader));
            assert_eq!(c.dice.calls, 1);
            for s in [5, 6, 40, 42] {
                let home = s < 32;
                assert_eq!(pos.board.state(s).unwrap().base(), RESERVE, "{s}");
                assert_eq!(pos.board.coord(s).x, if home { crate::geom::RSV_HOME_X } else { crate::geom::RSV_AWAY_X });
            }
            let recovered = roll > 3;
            assert_eq!(pos.board.state(41).unwrap().base(), if recovered { RESERVE } else { KNOCKED_OUT });
            assert_eq!(pos.board.coord(41).x, if recovered { crate::geom::RSV_AWAY_X } else { crate::geom::KO_AWAY_X });
            assert_eq!(pos.board.state(43).unwrap().base(), crate::pstate::BADLY_HURT);
            // The reserve box has one player a row.
            let mut rows: Vec<i8> = [40, 41, 42].iter().filter(|s| pos.board.coord(**s).x == crate::geom::RSV_AWAY_X).map(|s| pos.board.coord(*s).y).collect();
            rows.sort();
            assert_eq!(rows, (0..rows.len() as i8).collect::<Vec<_>>());
            let ids: Vec<StepId> = fx.pushed().iter().map(|e| e.step).collect();
            assert_eq!((ids[0], ids[1], ids.len()), (StepId::InitKickoff, StepId::Setup, 20));
        }
    }

    /// step_end_turn.rs: an off-turn touchdown gives the scorer's team the play and a turn;
    /// the bonus of the keg lets a 2 recover.
    #[test]
    fn an_off_turn_touchdown_counts_a_turn_for_the_scorer() {
        let mut c = ctx();
        place(&mut c.pos, 40, 0, 7, STANDING);
        c.pos.g.ball = Coord::new(0, 7);
        c.pos.g.ball_in_play = true;
        let (flow, _, _) = run(&mut c);
        assert_eq!(flow, Flow::Next);
        assert_eq!(c.pos.g.score, [0, 1]);
        assert!(!c.pos.g.home_playing);
        assert_eq!((c.pos.turn[0].turn_nr, c.pos.turn[1].turn_nr), (3, 3));
    }

    /// step_end_turn.rs `new_half_starts_the_second_half`, state_mechanic.rs
    /// `start_half_sets_half_counter`, `start_half_resets_turn_numbers`, `start_half_resets_
    /// rerolls_from_the_team`, `start_half_clears_leader_state`, the ONCE_PER_HALF reset.
    #[test]
    fn the_end_of_the_first_half_starts_the_second() {
        let mut c = ctx();
        let pos = &mut c.pos;
        pos.turn[0].turn_nr = 8;
        pos.turn[1].turn_nr = 8;
        pos.g.home_first_offense = true;
        pos.g.home_playing = false;
        pos.g.team_rerolls = [3, 2];
        pos.g.extra_rerolls = [0, 1];
        pos.turn[0].rerolls = 0;
        pos.turn[0].leader_state = crate::enums::LeaderState::Used;
        pos.g.leaders = [1, 0];
        pos.g.ball = Coord::new(5, 5);
        pos.g.ball_in_play = true;
        place(pos, 3, 5, 5, STANDING | BIT_ACTIVE);
        pos.used[3].insert(SkillId::Leader);
        pos.used[3].insert(SkillId::RaidingParty);
        let (flow, _, fx) = run(&mut c);
        assert_eq!(flow, Flow::Next);
        let pos = &c.pos;
        assert_eq!((pos.g.half, pos.turn[0].turn_nr, pos.turn[1].turn_nr), (2, 0, 0));
        assert!(pos.g.home_playing, "the team that kicked first receives");
        assert_eq!(pos.g.turn_mode, TurnMode::Setup);
        assert_eq!((pos.turn[0].rerolls, pos.turn[1].rerolls), (3, 3));
        assert_eq!(pos.turn[0].leader_state, crate::enums::LeaderState::None);
        assert_eq!(pos.g.leaders, [0, 0]);
        assert!(pos.g.ball.is_none() && !pos.g.ball_in_play);
        assert!(pos.used[3].is_empty());
        assert_eq!(pos.board.state(3).unwrap().base(), RESERVE);
        assert_eq!(fx.pushed()[0].step, StepId::InitKickoff);
        assert_eq!(c.dice.calls, 0);
    }

    #[test]
    fn the_unported_branches_report_themselves() {
        // A touchdown by a player with an unused Star of the Show; in overtime; with state
        // of the drive end that is not held.
        let mut c = ctx();
        touchdown(&mut c);
        c.pos.g.half = 3;
        assert_eq!(run(&mut c).0, Flow::Unported);
        let mut c = ctx();
        touchdown(&mut c);
        c.pos.g.drive_end_unheld = true;
        assert_eq!(run(&mut c).0, Flow::Unported);
        // The end of the second half: drawn with overtime (the overtime kick-off), or with a
        // concession.
        let mut c = ctx();
        c.pos.g.half = 2;
        c.pos.turn[0].turn_nr = 8;
        c.pos.turn[1].turn_nr = 8;
        c.pos.g.options |= opt::OVERTIME;
        assert_eq!(run(&mut c).0, Flow::Unported);
        c.pos.g.options &= !opt::OVERTIME;
        c.pos.g.end_unheld = true;
        assert_eq!(run(&mut c).0, Flow::Unported);
        // `the_end_of_the_game_pushes_end_game_in_the_tail`: else the game ends, no half
        // starts.
        let mut c = ctx();
        c.pos.g.half = 2;
        c.pos.turn[0].turn_nr = 8;
        c.pos.turn[1].turn_nr = 8;
        c.pos.g.options |= opt::OVERTIME;
        c.pos.g.score = [1, 0];
        assert_eq!(run(&mut c).0, Flow::Next);
        assert_eq!((c.pos.g.half, c.pos.turn[0].turn_nr, c.pos.g.turn_mode), (2, 8, TurnMode::Setup));
        // The end of the first half with a mascot (its uses are not held).
        let mut c = ctx();
        c.pos.turn[0].turn_nr = 8;
        c.pos.turn[1].turn_nr = 8;
        c.pos.turn[1].inducements = ind::CONDITIONAL_REROLL;
        assert_eq!(run(&mut c).0, Flow::Unported);
        // A turn mode that goes on to the Kickoff sequence.
        let mut c = ctx();
        c.pos.g.turn_mode = TurnMode::Setup;
        assert_eq!(run(&mut c).0, Flow::Unported);
        // A secret weapon on the pitch; one in the reserve box is not marked.
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::SecretWeapon);
        let weapon = PlayerData::new([0; 5], skills, PropSet::EMPTY);
        // (util_server_game.rs `mark_played_and_secret_weapons`: the mark; a drive that ends
        // with a mark is unported.)
        let mut c = ctx();
        c.pos.players[6] = weapon;
        place(&mut c.pos, 6, 5, 5, STANDING);
        assert_eq!(run(&mut c).0, Flow::Next);
        assert_eq!(c.pos.g.secret_weapon_used, [1 << 6, 0]);
        let mut c = ctx();
        c.pos.players[6] = weapon;
        place(&mut c.pos, 6, crate::geom::RSV_HOME_X, 0, RESERVE);
        assert_eq!(run(&mut c).0, Flow::Next);
        assert_eq!(c.pos.g.secret_weapon_used, [0, 0]);
        let mut c = ctx();
        touchdown(&mut c);
        c.pos.players[46] = weapon;
        place(&mut c.pos, 46, 5, 5, PRONE);
        assert_eq!(run(&mut c).0, Flow::Unported);
        assert_eq!(c.pos.g.secret_weapon_used, [0, 1 << 14]);
        // A Wisdom of the White Dwarf grant.
        let mut c = ctx();
        c.pos.players[6].wisdom_granted = true;
        assert_eq!(run(&mut c).0, Flow::Unported);
        // A player that has to miss the turn (Baleful Hex): home while away starts.
        let mut hexed = PropSet::EMPTY;
        hexed.0[(prop::HAS_TO_MISS_TURN.0 >> 6) as usize] |= 1 << (prop::HAS_TO_MISS_TURN.0 & 63);
        let mut c = ctx();
        c.pos.players[6] = PlayerData::new([0; 5], SkillSet::EMPTY, hexed);
        place(&mut c.pos, 6, 5, 5, STANDING | BIT_ACTIVE);
        assert_eq!(run(&mut c).0, Flow::Unported);
        // The same player on the away team while home starts is set active.
        let mut c = ctx();
        c.pos.g.home_playing = false;
        c.pos.players[40] = PlayerData::new([0; 5], SkillSet::EMPTY, hexed);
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
