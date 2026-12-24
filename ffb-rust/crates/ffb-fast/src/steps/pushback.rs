//! bb2025 `StepPushback`: `ffb-engine/src/step/bb2025/block/step_pushback.rs`, with
//! `UtilServerPushback` (`util/util_server_pushback.rs`) and the conditions of its six hooks
//! (`skill_behaviour/bb2025/{take_root,stand_firm,grab,sidestep,monstrous_mouth,eye_gouge}_
//! behaviour.rs`).
//!
//! Ported: the first push of the block's defender to a free square. `start` finds the three
//! squares behind the defender and waits for the coach when one of them is free and no hook
//! acts; the push command moves the defender (a ball at rest on his square goes along) and
//! publishes DEFENDER_PUSHED, STARTING_PUSHBACK_SQUARE (none), for a push onto a moving ball
//! CATCH_SCATTER_THROW_IN_MODE (scatter) and PUSHED_ON_BALL, then PLAYER_ENTERING_SQUARE and
//! PLAYER_WAS_PUSHED.
//!
//! The chain push of one more player: with the three squares on the pitch and occupied the step
//! waits; the push command onto one of them makes it the starting square (selected, locked),
//! and the step waits for the square of the player standing there; his push to a free square
//! moves him and then the defender, with the parameters of both pushes. The engine holds that
//! chain in a stack of pushes outside its JSON, so only a chain this machine started itself is
//! continued ([`PH_CHAIN`]; the stack is then the game's defender and the locked square).
//!
//! Unported:
//! - `start` without a starting square (the engine waits without a question), or with a locked
//!   one (a position entered inside a chain push);
//! - a player on the starting square who is not the game's defender (two players on one
//!   square);
//! - a push into the crowd of a chain-pushed player, or with an injury that is not held
//!   (`injury::handle_crowd_push`);
//! - a third push of a chain; a chain after a side step; a chain-pushed player who is rooted or
//!   chomped or has Stand Firm or Side Step;
//! - a defender who is both rooted and chomped; an attacker who has Grab or Eye Gouge without
//!   the skill's properties (or the properties without the skill); Grab under Vicious Vines;
//!   a Grab that applies to a chain-pushed player.
//!
//! Eye Gouge (priority 3) sets the eye-gouged bit of the game's defender whenever the hooks
//! reach it. Grab (priority 5; [`grab_applies`]) cancels the defender's Side Step and gives
//! the attacker the free squares around the defender: at once when the regular squares are
//! all free, else after the Grab question (`act::USE_SKILL`); declined, the answer is kept
//! and the regular push (or the crowd) follows.
//!
//! The push into the crowd of the game's defender (no square behind him, after the hooks): see
//! [`crowd_push`].
//!
//! A rooted defender (the Take Root hook) or a chomped one (the Monstrous Mouth hook) is not
//! pushed: the hook publishes FOLLOWUP_CHOICE (no), BALL_KNOCKED_LOOSE (no) and the cleared
//! catch mode, and the other hooks do not run.
//!
//! Not carried: the pushback squares of the field model. The engine marks the chosen one and
//! clears them all when the push is made; nothing else reads them on the ported path. The
//! command needs none of the hook conditions: with a push on the stack and a free square the
//! engine pushes at once.
//!
//! Payload: the old defender state (`PlayerState` id) and the starting square as one word
//! ([`square_word`], 0 = none), the two answer maps ([`answer_word`]) and `grabbing`.

use crate::board::{is_home_slot, Slot, NO_SLOT};
use crate::dice::Dice;
use crate::enums::{ParamKey, PlayerAction, SkillId};
use crate::steps::init_feeding::SCATTER_BALL;
use crate::geom::{Coord, Dir};
use crate::injury::handle_crowd_push;
use crate::steps::catch_scatter_throw_in::mode as catch_mode;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::moves::update_move_squares;
use crate::props::prop;
use crate::rules::{act, Action, Ctx};
use crate::stack::Entry;
use crate::state::{opt, Position};
use crate::steps::block_ball_and_chain::state_word;
use crate::steps::{Field, FieldKind};

pub const OLD_DEFENDER_STATE: usize = 0;
/// [`square_word`], 0 = none.
pub const STARTING_SQUARE: usize = 1;

/// `side_stepping`: [`answer_word`].
pub const SIDE_STEP: usize = 2;
/// `standing_firm`: [`answer_word`].
pub const STAND_FIRM: usize = 3;

/// `grabbing`: unset 0, false 1, true 2 (true only between the answer and the hooks, which
/// take it back).
pub const GRAB: usize = 4;

/// `Entry::phase`: the step waits for a square without a starting square (after a side step
/// or a Grab) and the engine's stack of pushes is empty: this machine came to the wait itself,
/// or the bridge loaded a waiting step while the field held no locked pushback square (each
/// push of a chain locks the square it chose until the pushes are made).
pub const PH_OPEN: u8 = 1 << 0;
/// `Entry::phase`: this machine took the first push of a chain itself: the engine's stack of
/// pushes (not in its JSON) holds the game's defender and the locked starting square.
pub const PH_CHAIN: u8 = 1 << 1;

pub const FIELDS: &[Field] = &[
    Field::new("oldDefenderState", OLD_DEFENDER_STATE, FieldKind::State, 0),
    Field::new("startingPushbackSquare", STARTING_SQUARE, FieldKind::PushbackSquare, 0),
    Field::new("usingSideStep", SIDE_STEP, FieldKind::PlayerAnswer, 0),
    Field::new("usingStandFirm", STAND_FIRM, FieldKind::PlayerAnswer, 0),
    Field::flag("usingGrab", GRAB).plus_one(),
];
pub const UNSET: &[&str] = &[];

/// `Direction::name`, in the engine's order.
pub const DIR_NAMES: [&str; 8] = ["North", "Northeast", "East", "Southeast", "South", "Southwest", "West", "Northwest"];

/// `Direction`, in the engine's order.
pub const DIRS: [Dir; 8] = [Dir::North, Dir::Northeast, Dir::East, Dir::Southeast, Dir::South, Dir::Southwest, Dir::West, Dir::Northwest];

const SQ_HOME_CHOICE: i16 = 1 << 12;
const SQ_SELECTED: i16 = 1 << 13;
const SQ_LOCKED: i16 = 1 << 14;

/// A `PushbackSquare` as a payload word and parameter value: x (bits 0-4), y (5-8), the
/// direction (9-11), `home_choice`, `selected`, `locked`, all plus one; 0 is "no square". The
/// square is on the pitch.
pub const fn square_word(c: Coord, dir: Dir, home_choice: bool, selected: bool, locked: bool) -> i16 {
    let mut w = c.x as i16 | (c.y as i16) << 5 | (dir as i16) << 9;
    if home_choice {
        w |= SQ_HOME_CHOICE;
    }
    if selected {
        w |= SQ_SELECTED;
    }
    if locked {
        w |= SQ_LOCKED;
    }
    w + 1
}

/// The square and direction of a [`square_word`] that is not 0.
pub const fn square_of(word: i16) -> (Coord, Dir) {
    let w = word - 1;
    (Coord::new((w & 31) as i8, ((w >> 5) & 15) as i8), DIRS[((w >> 9) & 7) as usize])
}

/// `find_pushback_squares_standard`: is one of the three squares behind `from` (seen along
/// `dir`) on the pitch and free?
pub fn has_free_square(pos: &Position, from: Coord, dir: Dir) -> bool {
    let d = dir as usize;
    [DIRS[(d + 7) % 8], dir, DIRS[(d + 1) % 8]].iter().any(|side| {
        let c = from.step(*side, 1);
        c.is_on_pitch() && pos.board.player_at(c) == NO_SLOT
    })
}

/// The player the step pushes (`state.defender`): the one on the starting square, else the
/// game's defender.
fn pushed(pos: &Position, square: Coord) -> Slot {
    let on_square = pos.board.player_at(square);
    if on_square == NO_SLOT {
        pos.g.defender
    } else {
        on_square
    }
}

/// An answer map of the step (`usingStandFirm`, `usingSideStep`) as a payload word: 0 = empty,
/// else the one player it holds as slot + 1 with his answer in bit 7.
pub const fn answer_word(player: Slot, answer: bool) -> i16 {
    (player as i16 + 1) | (answer as i16) << 7
}

/// The answer an [`answer_word`] holds for `player`. `Err`: the map holds another player.
fn answer_of(word: i16, player: Slot) -> Result<Option<bool>, ()> {
    if word == 0 {
        Ok(None)
    } else if word & 0x7f == player as i16 + 1 {
        Ok(Some(word & 0x80 != 0))
    } else {
        Err(())
    }
}

/// `PlayerAction::is_blitzing`.
fn is_blitzing(a: Option<PlayerAction>) -> bool {
    matches!(
        a,
        Some(
            PlayerAction::Blitz
                | PlayerAction::BlitzSelect
                | PlayerAction::BlitzMove
                | PlayerAction::PutridRegurgitationMove
                | PlayerAction::KickEmBlitz
        )
    )
}

/// What `execute_step` comes to with an empty stack of pushes and a starting square.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Outcome {
    Unported,
    /// The Stand Firm question is open.
    AskStandFirm,
    /// The Side Step question is open.
    AskSideStep,
    /// The defender stands firm or is rooted: no push.
    StandsFirm,
    /// The defender is chomped: no push.
    Chomped,
    /// The defender side-steps: the step waits for his square without a starting square.
    SideSteps,
    /// The step waits for the coach's square behind the defender.
    Regular,
    /// No square behind the defender: he goes into the crowd.
    Crowd,
    /// The Grab question is open.
    AskGrab,
    /// The attacker grabs: the step waits for one of the free squares around the defender,
    /// without a starting square.
    Grabs,
}

/// The hooks of `execute_step` (Stand Firm, priority 2; Side Step, priority 4) for the first
/// push of the game's defender. The answer maps are updated as the hooks update them.
fn hooks(pos: &Position, e: &mut Entry) -> Outcome {
    let word = e.p[STARTING_SQUARE];
    if word == 0 || (word - 1) & (SQ_LOCKED | SQ_SELECTED) != 0 {
        return Outcome::Unported;
    }
    let (square, dir) = square_of(word);
    let defender = pushed(pos, square);
    let attacker = pos.acting.slot;
    if defender == NO_SLOT || defender != pos.g.defender || attacker == NO_SLOT {
        return Outcome::Unported;
    }
    let d = &pos.players[defender as usize];
    let a = &pos.players[attacker as usize];
    let state = pos.board.state(defender);
    // Take Root and Monstrous Mouth (both priority 1) end the push and stop the other hooks; a
    // defender who is both is not held (their order).
    match state.map_or((false, false), |s| (s.is_rooted(), s.is_chomped())) {
        (true, false) => return Outcome::StandsFirm,
        (false, true) => return Outcome::Chomped,
        (false, false) => {}
        (true, true) => return Outcome::Unported,
    }
    // Grab is found by the skill and cancels Side Step by its two properties; Eye Gouge is
    // found by its property. An attacker with one and not the other is not held.
    let grab = a.has_skill(SkillId::Grab);
    if grab != a.has_prop(prop::CAN_PUSH_BACK_TO_ANY_SQUARE)
        || grab != a.has_prop(prop::CANCELS_CAN_CHOOSE_OWN_PUSHED_BACK_SQUARE)
        || a.has_skill(SkillId::EyeGouge) != a.has_prop(prop::CAN_REMOVE_OPPONENT_ASSISTS)
        || (grab && pos.acting.action == Some(PlayerAction::ViciousVines))
    {
        return Outcome::Unported;
    }
    // Stand Firm asks for the skill, Side Step for the property; a player with one and not
    // the other is not held.
    let stand_firm = d.has_skill(SkillId::StandFirm);
    let side_step = d.has_prop(prop::CAN_CHOOSE_OWN_PUSHED_BACK_SQUARE);
    if stand_firm != d.has_prop(prop::CAN_REFUSE_TO_BE_PUSHED)
        || side_step != (d.has_skill(SkillId::Sidestep) || d.has_skill(SkillId::SideStep))
    {
        return Outcome::Unported;
    }
    let (Ok(mut firm), Ok(side)) = (answer_of(e.p[STAND_FIRM], defender), answer_of(e.p[SIDE_STEP], defender)) else {
        return Outcome::Unported;
    };
    // `old_defender_state.has_tacklezones()` (the stack of pushes is empty); a step without
    // the old state counts as "has tackle zones" in the engine, and the word 0 cannot tell.
    if (stand_firm || side_step) && e.p[OLD_DEFENDER_STATE] == 0 {
        return Outcome::Unported;
    }
    let old_tacklezones = crate::steps::block_ball_and_chain::word_state(e.p[OLD_DEFENDER_STATE]).has_tacklezones();
    if stand_firm {
        if !old_tacklezones
            || (a.has_prop(prop::CANCELS_CAN_REFUSE_TO_BE_PUSHED)
                && is_blitzing(pos.acting.action)
                && is_home_slot(attacker) != is_home_slot(defender))
        {
            firm = Some(false);
            e.p[STAND_FIRM] = answer_word(defender, false);
        }
        match firm {
            None => return Outcome::AskStandFirm,
            Some(true) => return Outcome::StandsFirm,
            Some(false) => {}
        }
    }
    // `free_square_around_defender`.
    let free = square.neighbours().iter().any(|c| c.is_on_pitch() && pos.board.player_at(*c) == NO_SLOT);
    // Grab cancels the Side Step of the game's defender, unless the attacker blitzes without
    // the option or has a property Grab conflicts with.
    let blitz_grab = !is_blitzing(pos.acting.action) || pos.g.options & opt::GRAB_CANCELS_SIDESTEP_DURING_BLITZ != 0;
    let grab_void = a.has_prop(prop::FORCE_SECOND_BLOCK) || a.has_prop(prop::MOVES_RANDOMLY);
    let grab_cancels = grab && blitz_grab && !grab_void;
    if side_step && side.unwrap_or(true) && old_tacklezones && free && !grab_cancels {
        return match side {
            None => Outcome::AskSideStep,
            _ => Outcome::SideSteps,
        };
    }
    // Grab (priority 5), unless it was declined: with a free square around the defender, in a
    // block action of an attacker next to him. With the regular squares all free it is used
    // without a question; with an occupied one, or with none, the attacker is asked.
    if grab_applies(pos, e, square) {
        if e.p[GRAB] == 0 && squares(pos, square, dir) != Squares::Free {
            return Outcome::AskGrab;
        }
        return Outcome::Grabs;
    }
    // The step waits with free squares and with three occupied ones (a chain push must start);
    // without squares the defender goes into the crowd.
    if squares(pos, square, dir) == Squares::Crowd {
        return Outcome::Crowd;
    }
    Outcome::Regular
}

/// The condition of the Grab hook for the player on `square` (the game's defender or a
/// chain-pushed player): the acting player has Grab and has not declined it, a square around
/// the pushed player is free, the action is a block action (a blitz is none) or a Multiple
/// Block, the attacker stands next to the square and has no property Grab conflicts with
/// (Frenzy's, Ball and Chain's). No bb2025 skill of the pushed player cancels Grab.
fn grab_applies(pos: &Position, e: &Entry, square: Coord) -> bool {
    let attacker = pos.acting.slot;
    if attacker == NO_SLOT {
        return false;
    }
    let a = &pos.players[attacker as usize];
    let action = pos.acting.action;
    a.has_skill(SkillId::Grab)
        && e.p[GRAB] != 1
        && square.neighbours().iter().any(|c| c.is_on_pitch() && pos.board.player_at(*c) == NO_SLOT)
        && (!is_blitzing(action) || pos.g.options & opt::GRAB_CANCELS_SIDESTEP_DURING_BLITZ != 0)
        && pos.board.coord(attacker).is_some()
        && pos.board.coord(attacker).is_adjacent(square)
        && !(a.has_prop(prop::FORCE_SECOND_BLOCK) || a.has_prop(prop::MOVES_RANDOMLY))
        && matches!(
            action,
            Some(
                PlayerAction::Block
                    | PlayerAction::ViciousVines
                    | PlayerAction::BreatheFire
                    | PlayerAction::Chainsaw
                    | PlayerAction::Stab
                    | PlayerAction::ProjectileVomit
                    | PlayerAction::Chomp
                    | PlayerAction::MultipleBlock
            )
        )
}

/// The push into the crowd of the game's defender, who stands on `square`: the crowd injury
/// (`InjuryTypeCrowdPush`, or `InjuryTypeCrowdPushForSpp` with the acting player as its
/// attacker when the playing team has the Fan Interaction prayer and pushes an opponent), the
/// player off the pitch, his ball thrown in from his square, a turnover for a player of the
/// playing team, and the step's two parameters. `false`: an injury that is not held.
fn crowd_push<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx, square: Coord) -> bool {
    let defender = ctx.pos.g.defender;
    let same_team = ctx.pos.is_active_team(defender);
    let for_spp = ctx.pos.g.fan_interaction[!ctx.pos.g.home_playing as usize] && !same_team;
    let attacker = if for_spp { ctx.pos.acting.slot } else { NO_SLOT };
    let Some(injury) = handle_crowd_push(ctx, attacker, defender) else { return false };
    let pos = &mut ctx.pos;
    fx.publish(ParamKey::InjuryResult, injury.pack());
    pos.board.remove_coord(defender);
    if pos.g.ball == square {
        pos.g.ball = Coord::NONE;
        fx.publish(ParamKey::CatchScatterThrowInMode, catch_mode::THROW_IN as i32 - 1);
        fx.publish(ParamKey::ThrowInCoordinate, square.pack() as i32);
    }
    // `CROWD_TURNOVER_BB2025`: with or without the ball.
    if same_team {
        fx.publish(ParamKey::EndTurn, 1);
    }
    e.p[STARTING_SQUARE] = 0;
    fx.publish(ParamKey::DefenderPushed, 1);
    fx.publish(ParamKey::StartingPushbackSquare, 0);
    true
}

/// What `find_pushback_squares_standard` offers.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Squares {
    /// The free ones of the three squares.
    Free,
    /// All three are on the pitch and occupied: the push goes on with the player on the one
    /// the coach picks.
    Chain,
    /// None: a push into the crowd.
    Crowd,
}

/// The three squares behind `from` seen along `dir`, in the engine's order.
fn behind(from: Coord, dir: Dir) -> [(Coord, Dir); 3] {
    let d = dir as usize;
    [DIRS[(d + 7) % 8], dir, DIRS[(d + 1) % 8]].map(|side| (from.step(side, 1), side))
}

/// `find_pushback_squares_standard`.
fn squares(pos: &Position, from: Coord, dir: Dir) -> Squares {
    let three = behind(from, dir);
    let on_pitch = three.iter().filter(|(c, _)| c.is_on_pitch()).count();
    if three.iter().any(|(c, _)| c.is_on_pitch() && pos.board.player_at(*c) == NO_SLOT) {
        Squares::Free
    } else if on_pitch == 3 {
        Squares::Chain
    } else {
        Squares::Crowd
    }
}

/// `execute_step` after the first push went onto an occupied square (the step's stack holds
/// that one push; the starting square is the chosen one, selected and locked): does the step
/// wait for the square of the player standing there, with no hook acting? The six hooks run for
/// him as they run for the defender; any that could act is not held.
fn chain_waits(pos: &Position, e: &Entry) -> bool {
    let (square, dir) = square_of(e.p[STARTING_SQUARE]);
    let pushed = pos.board.player_at(square);
    let attacker = pos.acting.slot;
    if pushed == NO_SLOT || pushed == pos.g.defender || attacker == NO_SLOT || pushed == attacker {
        return false;
    }
    let d = &pos.players[pushed as usize];
    // Eye Gouge marks the game's defender only. A Grab that applies to this player is not
    // held (the attacker stands next to him too).
    if pos.board.state(pushed).map_or(true, |s| s.is_rooted() || s.is_chomped())
        || grab_applies(pos, e, square)
        || d.has_skill(SkillId::StandFirm)
        || d.has_prop(prop::CAN_REFUSE_TO_BE_PUSHED)
        || d.has_prop(prop::CAN_CHOOSE_OWN_PUSHED_BACK_SQUARE)
        || d.has_skill(SkillId::Sidestep)
        || d.has_skill(SkillId::SideStep)
    {
        return false;
    }
    squares(pos, square, dir) != Squares::Crowd
}

/// `push_player` without its parameters: the player moves (a ball at rest on his square goes
/// along) and the move squares are updated. `Ok(true)`: he was pushed onto a moving ball.
fn push_player(pos: &mut Position, player: Slot, to: Coord) -> Result<bool, ()> {
    let old = pos.board.coord(player);
    if !pos.g.ball_moving && old.is_some() && old == pos.g.ball {
        pos.g.ball = to;
    }
    pos.board.set_coord(player, to);
    if update_move_squares(pos, false).is_err() {
        return Err(());
    }
    Ok(pos.g.ball_moving && pos.g.ball == to)
}

/// The parameters of one `push_player`.
fn publish_push(fx: &mut Fx, player: Slot, on_ball: bool) {
    if on_ball {
        fx.publish(ParamKey::CatchScatterThrowInMode, SCATTER_BALL);
        fx.publish(ParamKey::PushedOnBall, 1);
    }
    fx.publish(ParamKey::PlayerEnteringSquare, player as i32);
    fx.publish(ParamKey::PlayerWasPushed, 1);
}

/// `execute_step` with an empty stack of pushes.
fn execute<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    let before = *e;
    let outcome = hooks(&ctx.pos, e);
    // Eye Gouge (priority 3: after a Stand Firm that did not end the hooks, before Side Step
    // and Grab) marks the game's defender, each time the hooks run.
    let defender = ctx.pos.g.defender;
    let old_state = if defender == NO_SLOT { None } else { ctx.pos.board.state(defender) };
    if !matches!(outcome, Outcome::Unported | Outcome::AskStandFirm | Outcome::StandsFirm | Outcome::Chomped)
        && ctx.pos.players[ctx.pos.acting.slot as usize].has_skill(SkillId::EyeGouge)
    {
        if let Some(s) = old_state {
            ctx.pos.board.set_state(defender, s.change_eye_gouged(true));
        }
    }
    match outcome {
        Outcome::Unported => {
            *e = before;
            Flow::Unported
        }
        Outcome::AskStandFirm | Outcome::AskSideStep | Outcome::AskGrab | Outcome::Regular => Flow::Continue,
        Outcome::Crowd => {
            let (square, _) = square_of(e.p[STARTING_SQUARE]);
            if crowd_push(ctx, e, fx, square) {
                Flow::Next
            } else {
                *e = before;
                if let Some(s) = old_state {
                    ctx.pos.board.set_state(defender, s);
                }
                Flow::Unported
            }
        }
        Outcome::Grabs => {
            // The free squares around the defender are the attacker's choice; the starting
            // square goes, and so does the answer (the engine keeps `grabbing` only while it
            // is "no").
            e.p[STARTING_SQUARE] = 0;
            e.p[GRAB] = 0;
            e.phase |= PH_OPEN;
            Flow::Continue
        }
        Outcome::StandsFirm => {
            // No push: the squares go, the hook's parameters, then the step's two.
            e.p[STARTING_SQUARE] = 0;
            fx.publish(ParamKey::FollowupChoice, 0);
            fx.publish(ParamKey::BallKnockedLoose, 0);
            fx.publish(ParamKey::CatchScatterThrowInModeCleared, 0);
            fx.publish(ParamKey::DefenderPushed, 1);
            fx.publish(ParamKey::StartingPushbackSquare, 0);
            Flow::Next
        }
        Outcome::Chomped => {
            // The Monstrous Mouth hook publishes the cleared square itself, first.
            e.p[STARTING_SQUARE] = 0;
            fx.publish(ParamKey::StartingPushbackSquare, 0);
            fx.publish(ParamKey::FollowupChoice, 0);
            fx.publish(ParamKey::BallKnockedLoose, 0);
            fx.publish(ParamKey::CatchScatterThrowInModeCleared, 0);
            fx.publish(ParamKey::DefenderPushed, 1);
            fx.publish(ParamKey::StartingPushbackSquare, 0);
            Flow::Next
        }
        Outcome::SideSteps => {
            // The squares around the defender are his team's choice; the starting square goes.
            e.p[STARTING_SQUARE] = 0;
            e.phase |= PH_OPEN;
            Flow::Continue
        }
    }
}

/// `start`.
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
    execute(ctx, e, fx)
}

/// `handle_command`: the answer to the open skill question, or CLIENT_PUSHBACK; then
/// `execute_step`.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    if a.kind == act::USE_SKILL {
        // The answer is filed against the player the open question named (the engine keeps
        // that question outside its JSON; the hooks, run again on the same state, name it).
        let mut probe = *e;
        let defender = ctx.pos.g.defender;
        match hooks(&ctx.pos, &mut probe) {
            Outcome::AskStandFirm => e.p[STAND_FIRM] = answer_word(defender, a.a != 0),
            Outcome::AskSideStep => e.p[SIDE_STEP] = answer_word(defender, a.a != 0),
            Outcome::AskGrab => e.p[GRAB] = (a.a != 0) as i16 + 1,
            // No question is open: the engine runs the step again on an answer it does not
            // file. Not held.
            _ => return Flow::Unported,
        }
        return execute(ctx, e, fx);
    }
    if a.kind != act::PUSH_TO {
        return Flow::Unported;
    }
    let pos = &mut ctx.pos;
    let word = e.p[STARTING_SQUARE];
    let to = Coord::unpack(a.a);
    // The second push of a chain this machine started: the player on the chosen square goes to
    // `to`, then the defender onto the chosen square (the engine pops its stack of pushes).
    if word != 0 && (word - 1) & (SQ_LOCKED | SQ_SELECTED) == SQ_LOCKED | SQ_SELECTED && e.phase & PH_CHAIN != 0 {
        let (chosen, _) = square_of(word);
        let first = pos.g.defender;
        let second = pos.board.player_at(chosen);
        // An occupied square: a third push, which the payload cannot hold.
        if first == NO_SLOT
            || second == NO_SLOT
            || second == first
            || !pos.board.coord(first).is_some()
            || !to.is_on_pitch()
            || pos.board.player_at(to) != NO_SLOT
        {
            return Flow::Unported;
        }
        let Ok(second_on_ball) = push_player(pos, second, to) else { return Flow::Unported };
        let Ok(first_on_ball) = push_player(pos, first, chosen) else { return Flow::Unported };
        e.p[STARTING_SQUARE] = 0;
        e.phase &= !PH_CHAIN;
        fx.publish(ParamKey::DefenderPushed, 1);
        fx.publish(ParamKey::StartingPushbackSquare, 0);
        publish_push(fx, second, second_on_ball);
        publish_push(fx, first, first_on_ball);
        return Flow::Next;
    }
    // After a side step or a Grab the step holds no starting square; the pushed player is the
    // game's defender, alone on his square. Only a wait with an empty stack of pushes is taken
    // ([`PH_OPEN`]: that stack, which a chain push fills, is not in the engine's JSON).
    let side_stepped = word == 0
        && e.phase & PH_OPEN != 0
        && pos.g.defender != NO_SLOT
        && pos.board.coord(pos.g.defender).is_on_pitch()
        && pos.board.player_at(pos.board.coord(pos.g.defender)) == pos.g.defender;
    if !side_stepped && (word == 0 || (word - 1) & (SQ_LOCKED | SQ_SELECTED) != 0) {
        return Flow::Unported;
    }
    let player = if side_stepped { pos.g.defender } else { pushed(pos, square_of(word).0) };
    if player == NO_SLOT || player != pos.g.defender || !to.is_on_pitch() {
        return Flow::Unported;
    }
    if pos.board.player_at(to) != NO_SLOT {
        // The chain push starts: the engine keeps the push on its stack, makes the chosen
        // square (one of those it offered) the starting square, selected and locked, and runs
        // again for the player standing there. Only from the regular squares of a first push.
        if side_stepped || pos.board.coord(player) != square_of(word).0 {
            return Flow::Unported;
        }
        let (square, dir) = square_of(word);
        if squares(pos, square, dir) != Squares::Chain {
            return Flow::Unported;
        }
        let Some((_, side)) = behind(square, dir).into_iter().find(|(c, _)| *c == to) else { return Flow::Unported };
        let before = *e;
        e.p[STARTING_SQUARE] = square_word(to, side, pos.g.home_playing, true, true);
        e.phase |= PH_CHAIN;
        if !chain_waits(pos, e) {
            *e = before;
            return Flow::Unported;
        }
        return Flow::Continue;
    }
    let Ok(on_ball) = push_player(pos, player, to) else { return Flow::Unported };
    e.p[STARTING_SQUARE] = 0;
    fx.publish(ParamKey::DefenderPushed, 1);
    fx.publish(ParamKey::StartingPushbackSquare, 0);
    publish_push(fx, player, on_ball);
    Flow::Next
}

/// `set_parameter`; nothing is consumed.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::OldDefenderState => match state_word(p.v) {
            Some(w) => e.p[OLD_DEFENDER_STATE] = w,
            None => return Recv::Unknown,
        },
        ParamKey::StartingPushbackSquare => {
            if p.v < 0 || p.v > i16::MAX as i32 {
                return Recv::Unknown;
            }
            e.p[STARTING_SQUARE] = p.v as i16;
        }
        _ => {}
    }
    Recv::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::{PlayerAction, StepId};
    use crate::geom::Path;
    use crate::pstate::{PState, BIT_ACTIVE, BIT_ROOTED, MOVING, STANDING};
    use crate::state::SkillSet;

    const ATT: Slot = 1;
    const DEF: Slot = 40;

    /// The attacker on (5, 5) pushes the defender on (6, 5) east.
    fn game() -> Ctx<SeededDice> {
        let mut pos = Position::blank();
        pos.g.home_playing = true;
        pos.acting.slot = ATT;
        pos.acting.action = Some(PlayerAction::Block);
        pos.g.defender = DEF;
        pos.board.set_coord(ATT, Coord::new(5, 5));
        pos.board.set_state(ATT, PState(MOVING | BIT_ACTIVE));
        pos.board.set_coord(DEF, Coord::new(6, 5));
        pos.board.set_state(DEF, PState(STANDING | BIT_ACTIVE));
        Ctx { pos, dice: SeededDice::new(1), path: Path::EMPTY }
    }

    fn step() -> Entry {
        let mut e = Entry::new(StepId::Pushback);
        let square = square_word(Coord::new(6, 5), Dir::East, true, false, false);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::StartingPushbackSquare, v: square as i32 }), Recv::Pass);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::OldDefenderState, v: (STANDING | BIT_ACTIVE) as i32 }), Recv::Pass);
        e
    }

    fn place(c: &mut Ctx<SeededDice>, s: Slot, x: i8, y: i8) {
        c.pos.board.set_coord(s, Coord::new(x, y));
        c.pos.board.set_state(s, PState(STANDING | BIT_ACTIVE));
    }

    fn wait(c: &mut Ctx<SeededDice>, e: &mut Entry) -> Flow {
        let flow = start(c, e, &mut Box::new(Fx::new()));
        assert_eq!(c.dice.calls, 0);
        flow
    }

    fn push(c: &mut Ctx<SeededDice>, e: &mut Entry, to: Coord) -> (Flow, Vec<(ParamKey, i32)>) {
        let mut fx = Box::new(Fx::new());
        let flow = command(c, e, &Action::new(act::PUSH_TO, to.pack(), 0), &mut fx);
        let mut out = Vec::new();
        while let Some(p) = fx.published(out.len()) {
            out.push((p.key, p.v));
        }
        (flow, out)
    }

    /// util_server_pushback.rs tests: `pushback_east_produces_three_squares`,
    /// `pushback_on_sideline_filters_out_of_bounds`, `pushback_prefers_free_squares_over_
    /// occupied`, `pushback_all_occupied_returns_all_three_for_crowd_push`.
    #[test]
    fn the_three_squares_lie_behind_the_defender() {
        let mut c = game();
        assert!(has_free_square(&c.pos, Coord::new(6, 5), Dir::East));
        place(&mut c, 41, 7, 4);
        place(&mut c, 42, 7, 5);
        assert!(has_free_square(&c.pos, Coord::new(6, 5), Dir::East));
        place(&mut c, 43, 7, 6);
        assert!(!has_free_square(&c.pos, Coord::new(6, 5), Dir::East));
        // Towards the sideline nothing is on the pitch.
        assert!(!has_free_square(&c.pos, Coord::new(6, 0), Dir::North));
        assert!(has_free_square(&c.pos, Coord::new(6, 0), Dir::Northeast));
        // The word keeps the square.
        for (i, dir) in DIRS.iter().enumerate() {
            assert_eq!(*dir as usize, i);
            let w = square_word(Coord::new(25, 14), *dir, true, true, true);
            assert!(w > 0);
            assert_eq!(square_of(w), (Coord::new(25, 14), *dir));
        }
        assert_eq!(square_word(Coord::new(0, 0), Dir::North, false, false, false), 1);
    }

    /// `starting_square_with_free_adjacent_stays_cont`, `no_starting_square_stays_cont` (that
    /// wait is unported).
    #[test]
    fn a_free_square_waits_for_the_coach() {
        let mut c = game();
        let mut e = step();
        let before = e;
        assert_eq!(wait(&mut c, &mut e), Flow::Continue);
        assert_eq!(e, before);
        assert_eq!(wait(&mut c, &mut Entry::new(StepId::Pushback)), Flow::Unported);
    }

    /// `push_to_command_with_empty_target_square_publishes_defender_pushed`,
    /// `starting_pushback_square_cleared_after_do_push`.
    #[test]
    fn the_push_moves_the_defender_and_publishes() {
        let mut c = game();
        let mut e = step();
        let (flow, out) = push(&mut c, &mut e, Coord::new(7, 4));
        assert_eq!(flow, Flow::Next);
        assert_eq!(c.pos.board.coord(DEF), Coord::new(7, 4));
        assert_eq!(e.p[STARTING_SQUARE], 0);
        assert_eq!(
            out,
            vec![
                (ParamKey::DefenderPushed, 1),
                (ParamKey::StartingPushbackSquare, 0),
                (ParamKey::PlayerEnteringSquare, DEF as i32),
                (ParamKey::PlayerWasPushed, 1),
            ]
        );
    }

    /// `push_onto_a_moving_ball_publishes_scatter_ball_and_pushed_on_ball`; a carried ball goes
    /// along.
    #[test]
    fn the_ball_is_pushed_along_or_scattered() {
        let mut c = game();
        c.pos.g.ball = Coord::new(7, 5);
        c.pos.g.ball_moving = true;
        let (flow, out) = push(&mut c, &mut step(), Coord::new(7, 5));
        assert_eq!(flow, Flow::Next);
        assert_eq!(out[2], (ParamKey::CatchScatterThrowInMode, SCATTER_BALL));
        assert_eq!(out[3], (ParamKey::PushedOnBall, 1));
        assert_eq!(out.len(), 6);
        let mut c = game();
        c.pos.g.ball = Coord::new(6, 5);
        let (_, out) = push(&mut c, &mut step(), Coord::new(7, 5));
        assert_eq!(c.pos.g.ball, Coord::new(7, 5));
        assert_eq!(out.len(), 4);
    }

    /// `push_to_occupied_square_starts_chain_and_stays_cont` and the chain's end: three occupied
    /// squares wait; the push onto one makes it the locked starting square; the push of the
    /// player there moves him first, then the defender.
    #[test]
    fn a_chain_push_of_one_more_player() {
        let rig = || {
            let mut c = game();
            place(&mut c, 41, 7, 4);
            place(&mut c, 42, 7, 5);
            place(&mut c, 43, 7, 6);
            let mut e = step();
            assert_eq!(wait(&mut c, &mut e), Flow::Continue);
            assert_eq!(e, step());
            (c, e)
        };
        let (mut c, mut e) = rig();
        assert_eq!(push(&mut c, &mut e, Coord::new(7, 4)), (Flow::Continue, vec![]));
        assert_eq!(e.p[STARTING_SQUARE], square_word(Coord::new(7, 4), Dir::Northeast, true, true, true));
        assert_eq!(e.phase & PH_CHAIN, PH_CHAIN);
        assert_eq!((c.pos.board.coord(DEF), c.pos.board.coord(41)), (Coord::new(6, 5), Coord::new(7, 4)));
        // A ball at rest under the chain-pushed player goes along; a moving ball on the freed
        // square is hit by the defender.
        let (flow, out) = push(&mut c, &mut e, Coord::new(8, 3));
        assert_eq!(flow, Flow::Next);
        assert_eq!((c.pos.board.coord(DEF), c.pos.board.coord(41)), (Coord::new(7, 4), Coord::new(8, 3)));
        assert_eq!((e.p[STARTING_SQUARE], e.phase & PH_CHAIN), (0, 0));
        assert_eq!(
            out,
            vec![
                (ParamKey::DefenderPushed, 1),
                (ParamKey::StartingPushbackSquare, 0),
                (ParamKey::PlayerEnteringSquare, 41),
                (ParamKey::PlayerWasPushed, 1),
                (ParamKey::PlayerEnteringSquare, DEF as i32),
                (ParamKey::PlayerWasPushed, 1),
            ]
        );
        // The ball under the chain-pushed player goes with him.
        let (mut c, mut e) = rig();
        c.pos.g.ball = Coord::new(7, 5);
        assert_eq!(push(&mut c, &mut e, Coord::new(7, 5)).0, Flow::Continue);
        let (flow, out) = push(&mut c, &mut e, Coord::new(8, 5));
        assert_eq!((flow, out.len(), c.pos.g.ball), (Flow::Next, 6, Coord::new(8, 5)));
        // A third push is not held, and changes nothing.
        let (mut c, mut e) = rig();
        place(&mut c, 44, 8, 5);
        assert_eq!(push(&mut c, &mut e, Coord::new(7, 5)).0, Flow::Continue);
        let waiting = e;
        assert_eq!(push(&mut c, &mut e, Coord::new(8, 5)), (Flow::Unported, vec![]));
        assert_eq!((e, c.pos.board.coord(42)), (waiting, Coord::new(7, 5)));
        // A chain-pushed player with Stand Firm, or one who goes into the crowd: not held.
        let (mut c, mut e) = rig();
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::StandFirm);
        c.pos.players[42].set_skills(skills);
        assert_eq!(push(&mut c, &mut e, Coord::new(7, 5)), (Flow::Unported, vec![]));
        assert_eq!(e, step());
        // A square that was not offered (one of the three is free).
        let mut c = game();
        place(&mut c, 41, 7, 4);
        let mut e = step();
        assert_eq!(push(&mut c, &mut e, Coord::new(7, 4)), (Flow::Unported, vec![]));
        assert_eq!(e, step());
        // A chain entered from outside (no phase bit) is not continued.
        let (mut c, mut e) = rig();
        assert_eq!(push(&mut c, &mut e, Coord::new(7, 5)).0, Flow::Continue);
        e.phase = 0;
        assert_eq!(push(&mut c, &mut e, Coord::new(8, 5)).0, Flow::Unported);
    }

    /// take_root_behaviour.rs and monstrous_mouth_behaviour.rs, the Pushback hooks: a rooted
    /// or chomped defender is not pushed, whatever the attacker's skills; the other hooks do
    /// not run.
    /// engine: monstrous_mouth_behaviour.rs::chomped_defender_forces_push
    #[test]
    fn a_rooted_or_chomped_defender_is_not_pushed() {
        for (bit, first) in [(BIT_ROOTED, ParamKey::FollowupChoice), (crate::pstate::BIT_CHOMPED, ParamKey::StartingPushbackSquare)] {
            let mut c = game();
            c.pos.board.set_state(DEF, PState(STANDING | bit));
            with_skill(&mut c, ATT, SkillId::Grab);
            with_skill(&mut c, DEF, SkillId::StandFirm);
            let mut e = step();
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
            assert_eq!((e.p[STARTING_SQUARE], e.p[STAND_FIRM]), (0, 0));
            assert_eq!(c.pos.board.coord(DEF), Coord::new(6, 5));
            let mut out = Vec::new();
            while let Some(p) = fx.published(out.len()) {
                out.push((p.key, p.v));
            }
            assert_eq!(out[0], (first, 0));
            let tail = vec![
                (ParamKey::FollowupChoice, 0),
                (ParamKey::BallKnockedLoose, 0),
                (ParamKey::CatchScatterThrowInModeCleared, 0),
                (ParamKey::DefenderPushed, 1),
                (ParamKey::StartingPushbackSquare, 0),
            ];
            assert_eq!(out[out.len() - 5..], tail[..]);
            assert_eq!(out.len(), if bit == BIT_ROOTED { 5 } else { 6 });
        }
    }

    /// `crowd_push_removes_defender_and_publishes_injury_result`,
    /// `crowd_push_with_ball_at_defender_publishes_throw_in`,
    /// `an_own_player_pushed_into_the_crowd_ends_the_turn_with_or_without_the_ball`, and the
    /// Fan Interaction variant.
    #[test]
    fn a_push_into_the_crowd() {
        use crate::injury::{kind, Injury};
        use crate::enums::ApothecaryMode;
        // (the defender's slot, the ball under him, fan interaction of the playing team)
        for (def, ball, fans) in [(DEF, false, false), (DEF, true, false), (DEF, false, true), (2, false, true), (2, true, false)] {
            let mut c = game();
            c.pos.g.defender = def;
            c.pos.board.remove_coord(DEF);
            c.pos.board.set_coord(def, Coord::new(6, 0));
            c.pos.board.set_state(def, PState(STANDING | BIT_ACTIVE));
            c.pos.g.fan_interaction = [fans, false];
            if ball {
                c.pos.g.ball = Coord::new(6, 0);
            }
            let mut e = step();
            e.p[STARTING_SQUARE] = square_word(Coord::new(6, 0), Dir::North, true, false, false);
            let mut fx = Box::new(Fx::new());
            assert_eq!(start(&mut c, &mut e, &mut fx), Flow::Next);
            let mut out = Vec::new();
            while let Some(p) = fx.published(out.len()) {
                out.push((p.key, p.v));
            }
            // Two injury dice at least; no armour roll.
            assert!(c.dice.calls >= 2);
            let injury = Injury::unpack(out[0].1).unwrap();
            assert_eq!(out[0].0, ParamKey::InjuryResult);
            assert_eq!((injury.defender, injury.mode, injury.kind, injury.armor_broken), (def, ApothecaryMode::CrowdPush, kind::CROWD_PUSH, true));
            assert_eq!(injury.attacker, if fans && def == DEF { ATT } else { NO_SLOT });
            assert!(injury.base != crate::pstate::STUNNED && injury.base != crate::pstate::PRONE);
            let mut want = Vec::new();
            if ball {
                want.push((ParamKey::CatchScatterThrowInMode, catch_mode::THROW_IN as i32 - 1));
                want.push((ParamKey::ThrowInCoordinate, Coord::new(6, 0).pack() as i32));
            }
            if def != DEF {
                want.push((ParamKey::EndTurn, 1));
            }
            want.push((ParamKey::DefenderPushed, 1));
            want.push((ParamKey::StartingPushbackSquare, 0));
            assert_eq!(out[1..], want[..]);
            assert_eq!((c.pos.board.coord(def), e.p[STARTING_SQUARE]), (Coord::NONE, 0));
            assert_eq!(c.pos.g.ball.is_some(), false);
            c.pos.board.check().unwrap();
        }
        // An injury that is not held: nothing changes.
        let mut c = game();
        c.pos.board.set_coord(DEF, Coord::new(6, 0));
        with_skill(&mut c, DEF, SkillId::DwarfenGrit);
        let mut e = step();
        e.p[STARTING_SQUARE] = square_word(Coord::new(6, 0), Dir::North, true, false, false);
        let before = e;
        assert_eq!(wait(&mut c, &mut e), Flow::Unported);
        assert_eq!((e, c.pos.board.coord(DEF)), (before, Coord::new(6, 0)));
    }

    /// eye_gouge_behaviour.rs: `main_defender_with_gouge_property_gets_gouged_and_reports`,
    /// `no_eye_gouge_property_returns_false`; the hook runs after a Stand Firm that did not end
    /// the hooks.
    #[test]
    fn eye_gouge_marks_the_defender() {
        let gouged = |c: &Ctx<SeededDice>| c.pos.board.state(DEF).unwrap().is_eye_gouged();
        let mut c = game();
        let mut e = step();
        assert_eq!(wait(&mut c, &mut e), Flow::Continue);
        assert!(!gouged(&c));
        with_skill(&mut c, ATT, SkillId::EyeGouge);
        assert_eq!(wait(&mut c, &mut e), Flow::Continue);
        assert!(gouged(&c));
        assert_eq!(e, step());
        assert_eq!(push(&mut c, &mut e, Coord::new(7, 5)).0, Flow::Next);
        // Stand Firm: asked first; used, the hooks end before Eye Gouge; declined, it marks.
        let mut c = game();
        with_skill(&mut c, ATT, SkillId::EyeGouge);
        with_skill(&mut c, DEF, SkillId::StandFirm);
        let mut e = step();
        assert_eq!(wait(&mut c, &mut e), Flow::Continue);
        assert!(!gouged(&c));
        assert_eq!(answer(&mut c, &mut e.clone(), true).0, Flow::Next);
        assert!(!gouged(&c));
        assert_eq!(answer(&mut c, &mut e, false).0, Flow::Continue);
        assert!(gouged(&c));
    }

    /// grab_behaviour.rs: `grab_with_free_pushback_squares_auto_grabs`,
    /// `grab_clears_starting_square_when_applied`,
    /// `grab_with_occupied_pushback_square_parks_the_offer`,
    /// `a_blitz_never_grabs_at_either_revision`; the declined answer, the conflicting
    /// property and the crowd from the hook's conditions; sidestep_behaviour.rs: Grab cancels
    /// Side Step.
    #[test]
    fn grab_gives_the_attacker_the_squares_around_the_defender() {
        let grabber = || {
            let mut c = game();
            with_skill(&mut c, ATT, SkillId::Grab);
            c
        };
        // The regular squares are free: used without a question; any free square around the
        // defender takes the push.
        let mut c = grabber();
        let mut e = step();
        assert_eq!(wait(&mut c, &mut e), Flow::Continue);
        assert_eq!((e.p[STARTING_SQUARE], e.p[GRAB], e.phase), (0, 0, PH_OPEN));
        let (flow, out) = push(&mut c, &mut e, Coord::new(6, 4));
        assert_eq!((flow, c.pos.board.coord(DEF)), (Flow::Next, Coord::new(6, 4)));
        assert_eq!(out[0], (ParamKey::DefenderPushed, 1));
        // An occupied square is not offered.
        let mut c = grabber();
        place(&mut c, 41, 6, 4);
        let mut e = step();
        assert_eq!(wait(&mut c, &mut e), Flow::Continue);
        assert_eq!(push(&mut c, &mut e, Coord::new(6, 4)).0, Flow::Unported);
        // A blitz is no block action (and without the option Grab does not cancel Side Step).
        let mut c = grabber();
        c.pos.acting.action = Some(PlayerAction::Blitz);
        let mut e = step();
        assert_eq!(wait(&mut c, &mut e), Flow::Continue);
        assert_eq!(e, step());
        with_skill(&mut c, DEF, SkillId::Sidestep);
        assert_eq!(answer(&mut c, &mut e, true).0, Flow::Continue);
        assert_eq!(e.p[SIDE_STEP], answer_word(DEF, true));
        // In a block Grab cancels Side Step.
        let mut c = grabber();
        with_skill(&mut c, DEF, SkillId::Sidestep);
        let mut e = step();
        assert_eq!(wait(&mut c, &mut e), Flow::Continue);
        assert_eq!((e.p[STARTING_SQUARE], e.p[SIDE_STEP], e.phase), (0, 0, PH_OPEN));
        // A Frenzy attacker cannot grab: the regular wait, and Side Step is asked.
        let mut c = game();
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::Grab);
        skills.insert(SkillId::Frenzy);
        c.pos.players[ATT as usize].set_skills(skills);
        let mut e = step();
        assert_eq!(wait(&mut c, &mut e), Flow::Continue);
        assert_eq!(e, step());
        // Three occupied squares: the attacker is asked.
        let chain = || {
            let mut c = grabber();
            place(&mut c, 41, 7, 4);
            place(&mut c, 42, 7, 5);
            place(&mut c, 43, 7, 6);
            c
        };
        let mut c = chain();
        let mut e = step();
        assert_eq!(wait(&mut c, &mut e), Flow::Continue);
        assert_eq!(e, step());
        assert_eq!(answer(&mut c, &mut e, true), (Flow::Continue, vec![]));
        assert_eq!((e.p[STARTING_SQUARE], e.p[GRAB], e.phase), (0, 0, PH_OPEN));
        assert_eq!(push(&mut c, &mut e, Coord::new(6, 6)).0, Flow::Next);
        assert_eq!(c.pos.board.coord(DEF), Coord::new(6, 6));
        // Declined: the answer stays, and the chain push follows.
        let mut c = chain();
        let mut e = step();
        assert_eq!(answer(&mut c, &mut e, false), (Flow::Continue, vec![]));
        assert_eq!((e.p[STARTING_SQUARE], e.p[GRAB], e.phase), (step().p[STARTING_SQUARE], 1, 0));
        assert_eq!(push(&mut c, &mut e, Coord::new(7, 5)).0, Flow::Continue);
        assert_eq!(push(&mut c, &mut e, Coord::new(8, 5)).0, Flow::Next);
        // No square behind the defender: asked; declined, he goes into the crowd.
        let crowd = || {
            let mut c = grabber();
            c.pos.board.set_coord(ATT, Coord::new(6, 1));
            c.pos.board.set_coord(DEF, Coord::new(6, 0));
            let mut e = step();
            e.p[STARTING_SQUARE] = square_word(Coord::new(6, 0), Dir::North, true, false, false);
            (c, e)
        };
        let (mut c, mut e) = crowd();
        let before = e;
        assert_eq!(wait(&mut c, &mut e), Flow::Continue);
        assert_eq!(e, before);
        let (flow, out) = answer(&mut c, &mut e, false);
        assert_eq!((flow, out[0].0, c.pos.board.coord(DEF)), (Flow::Next, ParamKey::InjuryResult, Coord::NONE));
        let (mut c, mut e) = crowd();
        assert_eq!(answer(&mut c, &mut e, true), (Flow::Continue, vec![]));
        assert_eq!(push(&mut c, &mut e, Coord::new(5, 0)).0, Flow::Next);
        assert_eq!(c.pos.board.coord(DEF), Coord::new(5, 0));
    }

    /// The hooks and the chain branches that are unported change nothing.
    #[test]
    fn the_unported_branches_change_nothing() {
        // A push onto an occupied square.
        let mut c = game();
        place(&mut c, 41, 7, 5);
        let mut e = step();
        assert_eq!(push(&mut c, &mut e, Coord::new(7, 5)), (Flow::Unported, vec![]));
        assert_eq!((c.pos.board.coord(DEF), e), (Coord::new(6, 5), step()));
        // A locked starting square: a chain push under way.
        let mut c = game();
        let mut e = step();
        e.p[STARTING_SQUARE] = square_word(Coord::new(6, 5), Dir::East, true, true, true);
        assert_eq!(wait(&mut c, &mut e), Flow::Unported);
        assert_eq!(push(&mut c, &mut e, Coord::new(7, 5)).0, Flow::Unported);
        // Another player on the starting square.
        let mut c = game();
        c.pos.g.defender = 41;
        assert_eq!(wait(&mut c, &mut step()), Flow::Unported);
        assert_eq!(push(&mut c, &mut step(), Coord::new(7, 5)).0, Flow::Unported);
        // The hooks.
        let mut c = game();
        c.pos.board.set_state(DEF, PState(STANDING | BIT_ROOTED | crate::pstate::BIT_CHOMPED));
        assert_eq!(wait(&mut c, &mut step()), Flow::Unported);
        // The property of Grab or Eye Gouge without the skill.
        for p in [prop::CAN_PUSH_BACK_TO_ANY_SQUARE, prop::CAN_REMOVE_OPPONENT_ASSISTS] {
            let mut c = game();
            crate::steps::catch_scatter_throw_in::tests::grant(&mut c.pos, ATT, p);
            assert_eq!(wait(&mut c, &mut step()), Flow::Unported);
        }
        // A skill answer with no question open; a push after a side step this machine did
        // not make itself.
        let mut c = game();
        let mut fx = Box::new(Fx::new());
        assert_eq!(command(&mut c, &mut step(), &Action::new(act::USE_SKILL, 1, 0), &mut fx), Flow::Unported);
        let mut e = step();
        e.p[STARTING_SQUARE] = 0;
        e.p[SIDE_STEP] = answer_word(DEF, true);
        assert_eq!(push(&mut c, &mut e, Coord::new(7, 5)).0, Flow::Unported);
        // A defender with a skill question and no old state.
        let mut c = game();
        with_skill(&mut c, DEF, SkillId::StandFirm);
        let mut e = step();
        e.p[OLD_DEFENDER_STATE] = 0;
        assert_eq!(wait(&mut c, &mut e), Flow::Unported);
    }

    fn with_skill(c: &mut Ctx<SeededDice>, slot: Slot, id: SkillId) {
        let mut skills = SkillSet::EMPTY;
        skills.insert(id);
        c.pos.players[slot as usize].set_skills(skills);
    }

    fn answer(c: &mut Ctx<SeededDice>, e: &mut Entry, yes: bool) -> (Flow, Vec<(ParamKey, i32)>) {
        let mut fx = Box::new(Fx::new());
        let flow = command(c, e, &Action::new(act::USE_SKILL, yes as i16, 0), &mut fx);
        let mut out = Vec::new();
        while let Some(p) = fx.published(out.len()) {
            out.push((p.key, p.v));
        }
        (flow, out)
    }

    /// stand_firm_behaviour.rs: `stand_firm_not_decided_parks_the_offer`,
    /// `stand_firm_accepted_cancels_push`, `stand_firm_declined_returns_false`,
    /// `stand_firm_with_no_tacklezone_auto_declines`; the Juggernaut blitz.
    #[test]
    fn stand_firm_is_asked_and_answered() {
        let mut c = game();
        with_skill(&mut c, DEF, SkillId::StandFirm);
        let mut e = step();
        let before = e;
        assert_eq!(wait(&mut c, &mut e), Flow::Continue);
        assert_eq!(e, before);
        // Accepted: no push, the follow-up is called off, the defender stays.
        let (flow, out) = answer(&mut c, &mut e, true);
        assert_eq!(flow, Flow::Next);
        assert_eq!(
            out,
            vec![
                (ParamKey::FollowupChoice, 0),
                (ParamKey::BallKnockedLoose, 0),
                (ParamKey::CatchScatterThrowInModeCleared, 0),
                (ParamKey::DefenderPushed, 1),
                (ParamKey::StartingPushbackSquare, 0),
            ]
        );
        assert_eq!((e.p[STAND_FIRM], e.p[STARTING_SQUARE]), (answer_word(DEF, true), 0));
        assert_eq!(c.pos.board.coord(DEF), Coord::new(6, 5));
        // Declined: the regular wait, then the push.
        let mut e = step();
        let (flow, out) = answer(&mut c, &mut e, false);
        assert_eq!((flow, out), (Flow::Continue, vec![]));
        assert_eq!(e.p[STAND_FIRM], answer_word(DEF, false));
        assert_eq!(wait(&mut c, &mut e), Flow::Continue);
        assert_eq!(push(&mut c, &mut e, Coord::new(7, 5)).0, Flow::Next);
        // No tackle zones before the block: declined without a question.
        let mut c = game();
        with_skill(&mut c, DEF, SkillId::StandFirm);
        let mut e = step();
        e.p[OLD_DEFENDER_STATE] = crate::pstate::PRONE as i16;
        assert_eq!(wait(&mut c, &mut e), Flow::Continue);
        assert_eq!(e.p[STAND_FIRM], answer_word(DEF, false));
        // A blitzing Juggernaut cancels it; a blocking one does not.
        let mut c = game();
        with_skill(&mut c, DEF, SkillId::StandFirm);
        with_skill(&mut c, ATT, SkillId::Juggernaut);
        let mut e = step();
        assert_eq!(wait(&mut c, &mut e), Flow::Continue);
        assert_eq!(e.p[STAND_FIRM], 0);
        c.pos.acting.action = Some(PlayerAction::Blitz);
        assert_eq!(wait(&mut c, &mut e), Flow::Continue);
        assert_eq!(e.p[STAND_FIRM], answer_word(DEF, false));
    }

    /// sidestep_behaviour.rs: `an_undecided_sidestep_asks_instead_of_deciding`,
    /// `side_step_accepted_clears_starting_square`, `side_step_declined_in_map_returns_false`,
    /// `side_step_with_no_free_square_returns_false`.
    #[test]
    fn side_step_is_asked_and_answered() {
        let mut c = game();
        with_skill(&mut c, DEF, SkillId::Sidestep);
        let mut e = step();
        let before = e;
        assert_eq!(wait(&mut c, &mut e), Flow::Continue);
        assert_eq!(e, before);
        // Accepted: the step waits without a starting square; any free square takes the push.
        let (flow, out) = answer(&mut c, &mut e, true);
        assert_eq!((flow, out), (Flow::Continue, vec![]));
        assert_eq!((e.p[SIDE_STEP], e.p[STARTING_SQUARE]), (answer_word(DEF, true), 0));
        let (flow, out) = push(&mut c, &mut e, Coord::new(6, 4));
        assert_eq!(flow, Flow::Next);
        assert_eq!(c.pos.board.coord(DEF), Coord::new(6, 4));
        assert_eq!(out[0], (ParamKey::DefenderPushed, 1));
        // Declined: the regular wait.
        let mut c = game();
        with_skill(&mut c, DEF, SkillId::Sidestep);
        let mut e = step();
        let (flow, _) = answer(&mut c, &mut e, false);
        assert_eq!(flow, Flow::Continue);
        assert_eq!((e.p[SIDE_STEP], e.p[STARTING_SQUARE]), (answer_word(DEF, false), step().p[STARTING_SQUARE]));
        assert_eq!(push(&mut c, &mut e, Coord::new(7, 5)).0, Flow::Next);
        // No tackle zones before the block: no question.
        let mut c = game();
        with_skill(&mut c, DEF, SkillId::Sidestep);
        let mut e = step();
        e.p[OLD_DEFENDER_STATE] = crate::pstate::PRONE as i16;
        assert_eq!(wait(&mut c, &mut e), Flow::Continue);
        assert_eq!(answer(&mut c, &mut e, true).0, Flow::Unported);
    }

    /// `set_parameter_old_defender_state_accepted`, `set_parameter_starting_pushback_square_
    /// accepted`, `set_parameter_unrecognised_returns_false`.
    #[test]
    fn the_parameters_are_stored() {
        let e = step();
        assert_eq!(e.p[..2], [state_word((STANDING | BIT_ACTIVE) as i32).unwrap(), square_word(Coord::new(6, 5), Dir::East, true, false, false)]);
        let mut e = e;
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::EndTurn, v: 1 }), Recv::Pass);
        assert_eq!(e, step());
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::StartingPushbackSquare, v: 0 }), Recv::Pass);
        assert_eq!(e.p[STARTING_SQUARE], 0);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::StartingPushbackSquare, v: -1 }), Recv::Unknown);
    }
}
