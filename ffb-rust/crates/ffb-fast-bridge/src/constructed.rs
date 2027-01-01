//! (m37 r15) Constructed positions: the runner plays a game as usual, and at the start of each
//! turn of the home team the harness moves the players on the pitch into a position built for a
//! rule play seldom reaches (a block into a deep crowd of players, a multiple block on the
//! sideline), through the engine's public API (`FieldModel::set_player_coordinate`,
//! `set_player_state`, `Player::add_skill`). The fast game is then dropped and entered again from
//! the engine's changed state (`runner::diff_game_core`'s `rebuild`), and both engines play the
//! turn's forced activation on to the end of the game, compared at every decision as in any run.
//! No engine is edited; the engine's game is changed only between two decisions, where a client
//! could not change it, and only in ways a game could reach (players standing on free squares,
//! skills a player could have).
//!
//! A matchup line asks for scenes with the option `harnessScene` (`opts=harnessScene=chain@3`,
//! names joined by `+`, then [`VERSION`]); it may be combined with `harnessForce`
//! (`forced.rs`), whose rewrites run as well (`pushchain` with `chain`, `regenreroll` with
//! `crowdregen`). Scenes are played live only: a cached run (`--cache`) records the game
//! without them, so scene lines run with `--no-cache`.
//!
//! - `chain`: the home player who is offered a block is set at (12, 7) (home view: the engine's
//!   squares; the column runs away from him), the opposing player he blocks at (13, 7), and every
//!   other player on the pitch fills the columns behind (x 13 to 18, rows 6 to 8, front to back),
//!   so each push has three occupied squares and none free: the push goes on along the row (the
//!   occupied square in the pushed player's row; `pushchain`'s first occupied square would turn
//!   the chain diagonal, out of the block) to the back of the block (up to six players), and
//!   with `pushchain` the answer maps of Stand Firm / Side Step fill.
//!   The remaining players stand apart (rows 1 and 13). He declares the block on that player.
//! - `crowd`: the home player offered a block gets Multiple Block and is set at (12, 2); two
//!   opposing players at (11, 1) and (13, 1) are his targets, and three more opposing players
//!   fill each target's push squares on the sideline ((10, 0), (10, 1), (11, 0) and (14, 0),
//!   (14, 1), (13, 0)), so each push (into the occupied sideline square) puts one of them into
//!   the crowd: up to
//!   four results of the targets' team in one ApothecaryMultiple (a fourth result), and the
//!   targets' knock-downs. He declares MULTIPLE_BLOCK (the agent picks the two targets: the only
//!   opponents next to him).
//! - `crowdregen`: `crowd` with Regeneration for the eight opposing players, so several
//!   casualties regenerate (or fail to) in one step, and the team re-roll offer of a failed one
//!   (`regenreroll` answers it).
//! - (version 2) In `crowd` and `crowdregen` the eight opposing players' armour is set to 3
//!   (an armour a player can have) and they get Stunty, so the targets' knock-downs break it,
//!   their injuries join the crowd results in the step, and casualties come from 9. In `chain`
//!   the row's fifth and sixth players (x 17 and 18) get Side Step and Stand Firm.
//! - (m37 r16, searched scenes, still `@2`: the names are new) `fourth`, `regen2`, `raise`,
//!   `even2`, `guffle`, `root`: one scene per game whose DICE are found too. At each home turn
//!   (up to `SEARCH_TURNS`) the harness replays the whole game (`live_for` with the same tweak)
//!   to that turn, builds the scene, draws k dice of the engine's counted stream (both engines
//!   resume at the engine's call count, so the same k holds on both), and plays the activation;
//!   the first k (up to `Goal::draws`) whose window reaches the goal is used in the real game.
//!   No dice are set by hand: the burned draws only choose where in the stream the block starts.
//!   - `fourth`: the crowd on the sideline wall (the push squares (12, 0) .. (14, 0) occupied, so
//!     a push goes into the occupied square straight ahead), goal four results in one step.
//!   - `regen2`: `crowd` with Regeneration and a Mortuary Assistant inducement for the blocked
//!     team (the blocked team may not use a team re-roll in the other team's turn: the
//!     inducement is what asks), goal a RegenerationReRolls question about two players.
//!   - `raise`: the crowd without Stunty (Stunty prevents a raise from the dead) for a team with
//!     Masters of Undeath, goal the RAISE_DEAD position question.
//!   - `even2`: the crowd, goal Getting Even keyword questions about two players.
//!   - `guffle`: Plague Ridden raises from a BLOCK only (not a multiple block): the Plague
//!     Ridden player (fielded at the setup by the tweak) blocks the first target, goal the
//!     position question or a new home player.
//!   - `root`: a multiple block whose first target (ROOT_A) is pushed along ROOT_PATH, a chain
//!     of five pushes into occupied squares, its last push onto the second target's square
//!     (ROOT_B); goal the second target's push about the player now on his square. The search
//!     tries both push orders (try k: k / 2 burned draws, order k % 2; order 1 lists ROOT_A
//!     first and rolls his dice first), so it makes twice the tries (m37 r17: still not found
//!     in 6 games, 24 not found and 9 not built; `even2` found 2 of 6).
//!   The searched scenes decline Grab (its pushes leave the wall) and pick the pushes that keep
//!   the chain.
//! - (m37 lane T r14) `bncrush`: the fall from a rush (a Ball and Chain player's failed rush
//!   into a block, `StepDropFallingPlayers`' `fell_from_rush`); the harness has him move on (a
//!   square next to him) once per square where the agent would stop. `trapdoors`: a push onto a
//!   trap door while a player stands on the other one. See [`bnc_rush`] and [`trap_doors`].
//! - (F17.1) `stripball`: a block on a ball carrier who stands firm, is rooted or chomped (the
//!   pushback hooks' strip-ball events). See [`strip_ball`].
//! - (F17.1) `oldprofoul`: a foul against four or five defensive assists by the star with Old
//!   Pro (the Old Pro alternate's armour with negative assists). See [`old_pro_foul`].
//!
//! Interface (for a new scene): a [`Scene`] is a function of the engine's game at the home
//! team's activation prompt that changes the game and returns the activation the home coach then
//! declares, or `None` to leave this turn alone (the game is not changed then).

use crate::harness::AgentKind;
use crate::jobs::{live_for, GameSpec};
use crate::runner::{diff_game_core, Ledger};
use ffb_engine::action::{Action as EngineAction, PlayerActionChoice};
use ffb_engine::step::GameState;
use ffb_model::enums::{PlayerAction, SkillId, TurnMode, PS_MOVING, PS_PRONE, PS_STANDING, PS_STUNNED};
use ffb_model::model::game::Game;
use ffb_model::prompts::AgentPrompt;
use ffb_model::types::FieldCoordinate;
use std::cell::RefCell;

/// The option that names the scenes.
pub const KEY: &str = "harnessScene";

/// The version of the scenes, written after the names. A change to what a scene builds bumps it
/// and the matchup lines.
/// 3 (m37 r19): root answers the second target's block with a pushing die.
pub const VERSION: u32 = 3;

pub mod scene {
    pub const CHAIN: u32 = 1;
    pub const CROWD: u32 = 2;
    pub const CROWD_REGEN: u32 = 4;
    /// (v3) Searched scenes (`Goal`): one per game, its dice found by replaying the game.
    pub const FOURTH: u32 = 8;
    pub const REGEN2: u32 = 16;
    pub const RAISE: u32 = 32;
    pub const EVEN2: u32 = 64;
    pub const GUFFLE: u32 = 128;
    pub const ROOT: u32 = 256;
    /// (m37 lane T r14) `bncrush` (not on the sideline: its pushes are the agents').
    pub const BNC_RUSH: u32 = 1 << 16;
    /// (m37 lane T r14) `trapdoors` (not on the sideline).
    pub const TRAP_DOORS: u32 = 1 << 17;
    /// (F17.1) `trapfan`: `trapdoors` with the Fan Interaction prayer for the home team.
    pub const TRAP_FAN: u32 = 1 << 18;
    /// (F17.1) `stripball`: a block on a ball carrier who stands firm, is rooted or chomped.
    pub const STRIP_BALL: u32 = 1 << 19;
    /// (F17.1) `oldprofoul`: a foul against more defensive than offensive assists by the star
    /// with Old Pro (the Old Pro alternate's armour with negative assists).
    pub const OLD_PRO_FOUL: u32 = 1 << 20;
}

/// The scenes of a job (0: none). Panics on a name it does not know or on another version.
pub fn scenes(spec: &GameSpec) -> u32 {
    let mut f = 0;
    for (k, v) in &spec.opts {
        if k != KEY {
            continue;
        }
        let (names, version) = v.split_once('@').unwrap_or((v, ""));
        if version.parse::<u32>().ok() != Some(VERSION) {
            panic!("{KEY}={v}: the version must be @{VERSION}");
        }
        for name in names.split('+').filter(|n| !n.is_empty()) {
            f |= match name {
                "chain" => scene::CHAIN,
                "crowd" => scene::CROWD,
                "crowdregen" => scene::CROWD_REGEN,
                "fourth" => scene::FOURTH,
                "regen2" => scene::REGEN2,
                "raise" => scene::RAISE,
                "even2" => scene::EVEN2,
                "guffle" => scene::GUFFLE,
                "root" => scene::ROOT,
                "bncrush" => scene::BNC_RUSH,
                "trapdoors" => scene::TRAP_DOORS,
                "trapfan" => scene::TRAP_FAN,
                "stripball" => scene::STRIP_BALL,
                "oldprofoul" => scene::OLD_PRO_FOUL,
                other => panic!("{KEY}: unknown scene {other:?}"),
            };
        }
    }
    f
}

/// A scene: changes the game at the home team's activation prompt and returns the activation
/// the home coach declares (`None`: the game is left as it is).
pub type Scene = fn(&mut GameState) -> Option<EngineAction>;

/// The scene functions of the bits `f`, in bit order; one is tried per home turn, in turn.
fn scene_list(f: u32) -> Vec<Scene> {
    let mut v: Vec<Scene> = Vec::new();
    if f & scene::CHAIN != 0 {
        v.push(chain);
    }
    if f & scene::CROWD != 0 {
        v.push(crowd);
    }
    if f & scene::CROWD_REGEN != 0 {
        v.push(crowd_regen);
    }
    if f & scene::BNC_RUSH != 0 {
        v.push(bnc_rush);
    }
    if f & scene::TRAP_DOORS != 0 {
        v.push(trap_doors);
    }
    if f & scene::TRAP_FAN != 0 {
        v.push(trap_fan);
    }
    if f & scene::STRIP_BALL != 0 {
        v.push(strip_ball);
    }
    if f & scene::OLD_PRO_FOUL != 0 {
        v.push(old_pro_foul);
    }
    v
}

/// `forced::diff_game_spec` for a job with scenes: the live game with the job's forced actions,
/// a scene built at the first activation prompt of each home turn, and its activation declared.
pub fn diff_game_scene(seed: u64, spec: &GameSpec, agent: AgentKind, ledger: &mut Ledger) {
    let f = crate::forced::forces(spec);
    let flags = scenes(spec);
    let list = scene_list(flags);
    let goals = goal_list(flags);
    // The activation the scene asks for, until the home coach declares it.
    let planned: RefCell<Option<EngineAction>> = RefCell::new(None);
    ROOT_ORDER.with(|o| o.set(0));
    let tweak = make_tweak(f, flags, &planned);
    let mut live = live_for(seed, spec, agent, &tweak);
    let mut last_turn = (0, 0);
    let mut n = 0usize;
    let mut found = false;
    let reach = std::env::var_os("FFB_FAST_REACH").is_some();
    let mut rebuild = |l: &mut crate::view::Live| -> bool {
        let Some(turn) = new_home_turn(&l.g, &mut last_turn) else {
            return false;
        };
        // (v3) A searched scene: the first turn whose scene, with some number of the main
        // stream's dice drawn first, reaches its goal in a replay of the game (both engines
        // then read the same dice: the fast game is entered again from the engine's stream).
        // One per game.
        if !goals.is_empty() {
            if found || n >= SEARCH_TURNS {
                return false;
            }
            let goal = goals[n % goals.len()];
            n += 1;
            return match search(seed, spec, agent, f, flags, goal, turn) {
                Some(k) => {
                    let Some(a) = goal.build(&mut l.g) else {
                        unreachable!("the replay built the scene on the same game");
                    };
                    let (draws, order) = draws_and_order(goal, k);
                    ROOT_ORDER.with(|o| o.set(order));
                    burn(&mut l.g, draws);
                    *planned.borrow_mut() = Some(a);
                    found = true;
                    if reach {
                        eprintln!("FFB_FAST_REACH scene searched: {} found", goal.name());
                    }
                    true
                }
                None => {
                    // The game goes on in order 0 whatever the thread's last try was.
                    ROOT_ORDER.with(|o| o.set(0));
                    if reach {
                        eprintln!("FFB_FAST_REACH scene searched: {} not found", goal.name());
                    }
                    false
                }
            };
        }
        if list.is_empty() {
            return false;
        }
        let s = list[n % list.len()];
        n += 1;
        match s(&mut l.g) {
            Some(a) => {
                if reach {
                    eprintln!("FFB_FAST_REACH scene built");
                }
                *planned.borrow_mut() = Some(a);
                true
            }
            None => {
                if reach {
                    eprintln!("FFB_FAST_REACH scene not built");
                }
                false
            }
        }
    };
    if let Err(m) = diff_game_core(seed, &mut live, ledger, None, None, &mut rebuild) {
        unreachable!("the live engine answers every question: {m:?}");
    }
}

/// The coach's answers of a scene job: the scene's planned activation at the activation prompt,
/// the scene's push choices, then the job's forced actions (`forced::apply`). The same for the
/// game and for its replays (`search`).
fn make_tweak<'a>(f: u64, flags: u32, planned: &'a RefCell<Option<EngineAction>>) -> impl Fn(&GameState, usize, EngineAction) -> EngineAction + 'a {
    let straight = flags & scene::CHAIN != 0;
    let sideline = flags & !(scene::CHAIN | scene::BNC_RUSH | scene::TRAP_DOORS | scene::OLD_PRO_FOUL) != 0;
    let searched = !goal_list(flags).is_empty();
    let root = flags & scene::ROOT != 0;
    let guffle = flags & scene::GUFFLE != 0;
    let rush = flags & scene::BNC_RUSH != 0;
    let moved_on: RefCell<Option<(String, i32, i32)>> = RefCell::new(None);
    move |g: &GameState, _: usize, a: EngineAction| {
        if matches!(g.current_prompt(), Some(AgentPrompt::ActivatePlayer { .. })) {
            if let Some(p) = planned.borrow_mut().take() {
                return p;
            }
        }
        // (m37 lane T r14) `bncrush`: a Ball and Chain player asked for his move moves on (a
        // square next to him the prompt offers) where the agent would stop, so his rushes come.
        if rush {
            if let Some(AgentPrompt::Move { player_id, squares }) = g.current_prompt() {
                let bnc = g.game.player(player_id).is_some_and(|p| p.has_skill(SkillId::BallAndChain));
                // Once per square moved (the engine may keep asking without taking a move: the
                // agent's answer then stands).
                let key = (player_id.clone(), g.game.acting_player.current_move, g.game.turn_data_home.turn_nr);
                let fresh = moved_on.borrow().as_ref() != Some(&key);
                if bnc && fresh && !matches!(a, EngineAction::Move { .. }) {
                    *moved_on.borrow_mut() = Some(key);
                    if let Some(at) = g.game.field_model.player_coordinate(player_id) {
                        if let Some(c) = squares.iter().find(|c| (c.x - at.x).abs() <= 1 && (c.y - at.y).abs() <= 1 && **c != at) {
                            return EngineAction::Move { path: vec![*c] };
                        }
                    }
                }
            }
        }
        // (v3) `guffle`: the home setup fields the Plague Ridden player (the setups field eleven
        // and leave him in the reserves): the first player the home coach places while he is
        // still in the reserves is him instead.
        if guffle {
            if let (Some(AgentPrompt::TeamSetup { team_id, .. }), EngineAction::PlacePlayer { player_id, coord }) = (g.current_prompt(), &a) {
                if *team_id == g.game.team_home.id {
                    let fm = &g.game.field_model;
                    let plague = g.game.team_home.players.iter().find(|p| {
                        p.has_skill(SkillId::PlagueRidden) && fm.player_state(&p.id).is_some_and(|s| s.base() == ffb_model::enums::PS_RESERVE)
                    });
                    if let Some(p) = plague.filter(|p| p.id != *player_id) {
                        return EngineAction::PlacePlayer { player_id: p.id.clone(), coord: *coord };
                    }
                }
            }
        }
        // (v3) `root`: the first target (on ROOT_A) is blocked and pushed first, along ROOT_PATH.
        if root {
            if let Some(forced) = root_answer(g, &a) {
                return forced;
            }
        }
        // (v3) The searched scenes' attacker declines Grab (it would push into a free square,
        // off the wall).
        if searched {
            if let (Some(AgentPrompt::SkillUse { skill_name, .. }), EngineAction::UseSkill { skill_id, .. }) = (g.current_prompt(), &a) {
                if skill_name.contains("Grab") {
                    return EngineAction::UseSkill { skill_id: *skill_id, use_skill: false };
                }
            }
        }
        // `chain`: the push goes on along the row (the occupied square in the pushed player's
        // row), so the chain runs through the block instead of leaving it diagonally.
        // `crowd` (and every scene on the sideline): the push goes into the occupied square on
        // the sideline, so the player there is pushed off the pitch (into the crowd).
        if let Some(AgentPrompt::Pushback { defender_id, squares, .. }) = g.current_prompt() {
            let fm = &g.game.field_model;
            if let Some(at) = fm.player_coordinate(defender_id) {
                let pick = if straight {
                    squares.iter().find(|c| c.y == at.y && fm.player_at(**c).is_some())
                } else if sideline && searched {
                    // (v3) The searched scenes' wall: the sideline square straight ahead first
                    // (the player there has only squares off the pitch: the crowd).
                    let side = |c: &&FieldCoordinate| (c.y == 0 || c.y == 14) && fm.player_at(**c).is_some();
                    squares.iter().filter(side).find(|c| c.x == at.x).or_else(|| squares.iter().find(side))
                } else if sideline {
                    squares.iter().find(|c| (c.y == 0 || c.y == 14) && fm.player_at(**c).is_some())
                } else {
                    None
                };
                if let Some(c) = pick {
                    return EngineAction::PushTo { coord: *c };
                }
            }
        }
        crate::forced::apply(f, g, a)
    }
}

/// The turn (half, home turn number) when `g` is at the first activation prompt of a home turn
/// not seen before (`last` is updated), else `None`.
fn new_home_turn(g: &GameState, last: &mut (i32, i32)) -> Option<(i32, i32)> {
    if !g.game.home_playing || g.game.turn_mode != TurnMode::Regular {
        return None;
    }
    if !matches!(g.current_prompt(), Some(AgentPrompt::ActivatePlayer { .. })) || g.game.acting_player.player_id.is_some() {
        return None;
    }
    let turn = (g.game.half as i32, g.game.turn_data_home.turn_nr as i32);
    if turn == *last {
        return None;
    }
    *last = turn;
    Some(turn)
}

/// (v3) What a searched scene must reach in its activation (the home coach's turn from the
/// scene on, until his next activation prompt or the turn's end).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Goal {
    /// `fourth`: four of the opposing players on the pitch at the scene are stunned or off the
    /// pitch (a crowd push, a knock-out, a casualty): four results of their team in the
    /// multiple block's ApothecaryMultiple.
    Fourth,
    /// `regen2`: the question of several failed Regenerations (RegenerationReRolls with two
    /// players or more).
    Regen2,
    /// `raise`: the RAISE_DEAD position question (SelectPosition), a necromantic home team.
    Raise,
    /// `even2`: two Getting Even keyword questions (SelectKeyword, two players).
    Even2,
    /// `guffle`: Guffle Pusmaw's (Plague Ridden) multiple block raises a killed player: the
    /// position question, or a new player in the home team.
    Guffle,
    /// `root`: the second target's pushback starts on his square with another player on it
    /// (the first target's chain pushed him away and a chain player onto it): the pushed player
    /// is whoever stands there, and the fast step holds the root.
    Root,
}

/// (v3) The `root` scene: the attacker on ROOT_ATTACKER, the targets on ROOT_A and ROOT_B, and
/// ROOT_PATH the squares the first target's chain is pushed along (six pushes: past the four the
/// chain word keeps), ending on ROOT_B, whose player then goes to a free square.
const ROOT_ATTACKER: (i32, i32) = (5, 7);
const ROOT_A: (i32, i32) = (6, 7);
const ROOT_B: (i32, i32) = (4, 6);
const ROOT_PATH: [(i32, i32); 6] = [(7, 6), (7, 5), (6, 4), (5, 4), (4, 5), (4, 6)];
/// The squares besides the path that must be filled, so each push of the chain has no free
/// square (a push goes into an occupied square only when none is free).
const ROOT_FILL: [(i32, i32); 12] = [(7, 7), (7, 8), (8, 5), (8, 6), (7, 4), (8, 4), (5, 3), (6, 3), (4, 3), (4, 4), (3, 5), (3, 6)];

/// The `root` answers: the multiple block's targets with the one on ROOT_A first, his dice chosen
/// first, and the pushes along ROOT_PATH while one is offered.
fn root_answer(g: &GameState, a: &EngineAction) -> Option<EngineAction> {
    let fm = &g.game.field_model;
    let sq = |(x, y): (i32, i32)| FieldCoordinate::new(x, y);
    let first = fm.player_at(sq(ROOT_A));
    match (g.current_prompt(), a) {
        (Some(AgentPrompt::MultiBlockTargets { .. }), EngineAction::MultiBlock { targets }) => {
            let first = first?;
            // The engine resolves the pushes from the last target to the first: in order 0 the
            // target on ROOT_A goes last (his push first), his dice chosen last; in order 1 the
            // other way round (m37 r17: both orders are searched).
            let a_first = ROOT_ORDER.with(|o| o.get()) == 1;
            let i = targets.iter().position(|t| t.player_id.as_deref() == Some(first.as_str()))?;
            let want = if a_first { 0 } else { targets.len() - 1 };
            if i == want {
                return None;
            }
            let mut t = targets.clone();
            t.swap(want, i);
            Some(EngineAction::MultiBlock { targets: t })
        }
        (Some(AgentPrompt::BlockRollsForTargets { targets, .. }), EngineAction::BlockChoice { die_index, target_id }) => {
            let first = first?;
            let a_first = ROOT_ORDER.with(|o| o.get()) == 1;
            let pick = targets
                .iter()
                .find(|(id, needs)| *needs && ((id == first) == a_first))
                .or_else(|| targets.iter().find(|(_, needs)| *needs))
                .map(|(id, _)| id.clone())?;
            // (m37 r19) A die that pushes (push, stumble, pow; a push first), from the step's
            // rolls: with die 0 the second target's result was a skull or both down in most
            // tries (`FFB_FAST_SEARCH_REPORTS`), which ends the activation before his push.
            let die = pushing_die(g, &pick).unwrap_or(*die_index);
            (target_id.as_deref() != Some(pick.as_str()) || die != *die_index).then(|| EngineAction::BlockChoice { die_index: die, target_id: Some(pick) })
        }
        (Some(AgentPrompt::Pushback { squares, .. }), _) => {
            let c = ROOT_PATH.iter().map(|p| sq(*p)).find(|c| squares.contains(c))?;
            Some(EngineAction::PushTo { coord: c })
        }
        _ => None,
    }
}

/// (m37 r19) The index of a die of `target`'s roll at StepBlockRollMultiple that pushes him: a
/// push (3, 4) first, else a stumble or pow (5, 6); `None` without one.
fn pushing_die(g: &GameState, target: &str) -> Option<usize> {
    let (current, _, _) = g.step_stack_json();
    let current = current?;
    let rolls = current.get("stepState")?.get("blockRolls")?.as_array()?;
    let roll = rolls.iter().find(|r| r.get("playerId").and_then(|v| v.as_str()) == Some(target))?;
    let dice: Vec<i64> = roll.get("blockRoll")?.as_array()?.iter().filter_map(|d| d.as_i64()).collect();
    dice.iter().position(|d| (3..=4).contains(d)).or_else(|| dice.iter().position(|d| (5..=6).contains(d)))
}

/// The `root` scene (see ROOT_PATH); `None` without two opposing players for the targets or
/// with fewer than 19 other players on the pitch to stand on the path and around it.
fn root_scene(gs: &mut GameState) -> Option<EngineAction> {
    let attacker = offered(gs, PlayerAction::Block).into_iter().next()?;
    let g = &mut gs.game;
    let (home, away) = on_pitch(g);
    if away.len() < 2 {
        return None;
    }
    let sq = |(x, y): (i32, i32)| FieldCoordinate::new(x, y);
    let mut at = vec![(attacker.clone(), sq(ROOT_ATTACKER)), (away[0].clone(), sq(ROOT_A)), (away[1].clone(), sq(ROOT_B))];
    let fillers: Vec<String> = away[2..].iter().chain(home.iter().filter(|id| **id != attacker)).cloned().collect();
    let squares: Vec<(i32, i32)> = ROOT_PATH[..5].iter().chain(ROOT_FILL.iter()).copied().collect();
    if fillers.len() < squares.len() {
        return None;
    }
    for (id, c) in fillers.iter().zip(squares.iter()) {
        at.push((id.clone(), sq(*c)));
    }
    let rest: Vec<String> = fillers[squares.len()..].to_vec();
    let used: Vec<FieldCoordinate> = at.iter().map(|(_, c)| *c).collect();
    let spots: Vec<FieldCoordinate> = apart(rest.len() + 20, &used).into_iter().filter(|c| c.x >= 14).take(rest.len()).collect();
    if spots.len() != rest.len() {
        return None;
    }
    for (id, c) in rest.iter().zip(spots.iter()) {
        at.push((id.clone(), *c));
    }
    place(g, &at, sq((20, 7)));
    if let Some(p) = g.player_mut(&attacker) {
        if !p.has_skill(SkillId::MultipleBlock) {
            p.add_skill(SkillId::MultipleBlock);
        }
    }
    Some(EngineAction::ActivatePlayer { player_id: attacker, player_action: PlayerActionChoice::MultipleBlock, block_defender_id: None })
}

impl Goal {
    fn name(self) -> &'static str {
        match self {
            Goal::Fourth => "fourth",
            Goal::Regen2 => "regen2",
            Goal::Raise => "raise",
            Goal::Even2 => "even2",
            Goal::Guffle => "guffle",
            Goal::Root => "root",
        }
    }

    /// The scene of the goal (all on the sideline: `crowd`).
    /// The attacker's strength is raised to 7 (against the targets' strength + 2 of a multiple
    /// block: two dice, his choice), so both blocks can knock their target down.
    fn build(self, gs: &mut GameState) -> Option<EngineAction> {
        let a = match self {
            // Stunty has preventRaiseFromDead: not for the raising scenes.
            Goal::Fourth | Goal::Even2 => crowd_by(gs, false, false, true, true),
            Goal::Raise => crowd_by(gs, false, false, true, false),
            Goal::Regen2 => crowd_by(gs, true, false, true, true),
            Goal::Guffle => crowd_by(gs, false, true, true, false),
            Goal::Root => root_scene(gs),
        }?;
        if let EngineAction::ActivatePlayer { player_id, .. } = &a {
            if let Some(p) = gs.game.player_mut(player_id) {
                p.strength = p.strength.max(7);
            }
        }
        // The blocked team's failed Regenerations are asked about only with a re-roll it may
        // use in the opponent's turn: a Mortuary Assistant (two uses) when it has none.
        if self == Goal::Regen2 {
            use ffb_model::inducement::inducement::Inducement;
            use ffb_model::inducement::usage::Usage;
            let set = &mut gs.game.turn_data_away.inducement_set;
            if !set.get_inducements().iter().any(|i| i.has_usage(Usage::REGENERATION)) {
                set.add_inducement(Inducement::new("mortuaryAssistant", 2, vec![Usage::REGENERATION]));
            }
        }
        Some(a)
    }

    /// The most dice drawn before the scene's activation: the rarer the goal, the more.
    fn draws(self) -> u32 {
        match self {
            Goal::Fourth => 200,
            Goal::Regen2 | Goal::Raise | Goal::Guffle | Goal::Root => 1000,
            Goal::Even2 => 3000,
        }
    }
}

/// The goals of the bits `f`, in bit order.
fn goal_list(f: u32) -> Vec<Goal> {
    let mut v = Vec::new();
    for (bit, g) in [(scene::FOURTH, Goal::Fourth), (scene::REGEN2, Goal::Regen2), (scene::RAISE, Goal::Raise), (scene::EVEN2, Goal::Even2), (scene::GUFFLE, Goal::Guffle), (scene::ROOT, Goal::Root)] {
        if f & bit != 0 {
            v.push(g);
        }
    }
    v
}

/// The most home turns a game searches a scene at.
const SEARCH_TURNS: usize = 4;
/// The most decisions of a scene's activation in a replay.
const WINDOW: usize = 400;
/// The most decisions of a replay up to the scene's turn.
const PREFIX: usize = 4000;

/// Draws `k` dice of the engine's main stream (`GameRng::die`, counted): the scene's activation
/// then reads the stream from there, and the fast game, entered again from the engine's state,
/// resumes the same stream (`SeededDice::resume` at the engine's call count).
fn burn(g: &mut GameState, k: u32) {
    for _ in 0..k {
        g.rng.die(6);
    }
}

thread_local! {
    /// (m37 r17) The `root` push order of the game this thread plays: 0 the target on ROOT_A
    /// last in the multiple block's list (his push resolved first), 1 first.
    static ROOT_ORDER: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// The dice to draw and the `root` push order of try `k` of [`search`]: for `root` the tries
/// alternate the two orders for each number of draws, for every other goal `k` draws.
fn draws_and_order(goal: Goal, k: u32) -> (u32, u32) {
    if goal == Goal::Root {
        (k / 2, k % 2)
    } else {
        (k, 0)
    }
}

/// The number of dice to draw before the scene of `goal` at home turn `turn` so that its
/// activation reaches the goal, found by replaying the game (the same seed, agent and answers:
/// the game up to that turn is the same) for each number in turn; `None` when the scene cannot
/// be built there or no number below [`Goal::draws`] reaches it.
fn search(seed: u64, spec: &GameSpec, agent: AgentKind, f: u64, flags: u32, goal: Goal, turn: (i32, i32)) -> Option<u32> {
    use crate::view::EngineSide;
    // `root` tries both push orders for each number of draws ([`draws_and_order`]).
    let tries = if goal == Goal::Root { 2 * goal.draws() } else { goal.draws() };
    for k in 0..tries {
        let (draws, order) = draws_and_order(goal, k);
        ROOT_ORDER.with(|o| o.set(order));
        let planned: RefCell<Option<EngineAction>> = RefCell::new(None);
        let tweak = make_tweak(f, flags, &planned);
        let mut r = live_for(seed, spec, agent, &tweak);
        let mut last = (0, 0);
        let mut d = 0usize;
        // The replay up to the scene's turn (the game's first activation prompt of it).
        loop {
            if r.g.is_finished() || r.g.current_prompt().is_none() || d >= PREFIX {
                return None;
            }
            if new_home_turn(&r.g, &mut last) == Some(turn) {
                break;
            }
            let (side, a) = r.act(d).ok()?;
            if r.apply(side, a).ok()?.is_err() {
                return None;
            }
            d += 1;
        }
        let Some(a) = goal.build(&mut r.g) else {
            if std::env::var_os("FFB_FAST_REACH").is_some() {
                eprintln!("FFB_FAST_REACH search: {} scene not built", goal.name());
            }
            return None;
        };
        burn(&mut r.g, draws);
        *planned.borrow_mut() = Some(a);
        let away0: Vec<String> = on_pitch(&r.g.game).1;
        let home0 = r.g.game.team_home.players.len();
        let root_b = r.g.game.field_model.player_at(FieldCoordinate::new(ROOT_B.0, ROOT_B.1)).cloned();
        let root_x = r.g.game.field_model.player_at(FieldCoordinate::new(ROOT_PATH[4].0, ROOT_PATH[4].1)).cloned();
        let mut keyword_players: Vec<String> = Vec::new();
        let mut w = 0usize;
        // (m37 r19) `FFB_FAST_SEARCH_REPORTS`: the engine's reports of each try's window (the
        // block rolls and choices of the scene), one line each.
        let reports0 = r.g.game.report_list.get_reports().len();
        let dump_reports = |g: &GameState, k: u32| {
            if std::env::var_os("FFB_FAST_SEARCH_REPORTS").is_some() {
                for rep in &g.game.report_list.get_reports()[reports0.min(g.game.report_list.get_reports().len())..] {
                    eprintln!("SEARCH report k {k} {} {}", rep.get_id().get_name(), rep.to_json().map(|v| v.to_string()).unwrap_or_default());
                }
            }
        };
        loop {
            if r.g.is_finished() || r.g.current_prompt().is_none() || w >= WINDOW {
                break;
            }
            let p = r.g.current_prompt();
            let hit = match goal {
                Goal::Fourth => {
                    let fm = &r.g.game.field_model;
                    away0
                        .iter()
                        .filter(|id| {
                            !fm.player_coordinate(id).is_some_and(|c| c.is_on_pitch())
                                || fm.player_state(id).is_some_and(|s| s.base() == PS_STUNNED)
                        })
                        .count()
                        >= 4
                }
                Goal::Regen2 => matches!(p, Some(AgentPrompt::RegenerationReRolls { player_ids, .. }) if player_ids.len() >= 2),
                Goal::Raise => matches!(p, Some(AgentPrompt::SelectPosition { .. })),
                Goal::Even2 => {
                    if let Some(AgentPrompt::SelectKeyword { player_id, .. }) = p {
                        if !keyword_players.contains(player_id) {
                            keyword_players.push(player_id.clone());
                        }
                    }
                    keyword_players.len() >= 2
                }
                Goal::Guffle => matches!(p, Some(AgentPrompt::SelectPosition { .. })) || r.g.game.team_home.players.len() > home0,
                // The second target's pushback asks about the player now on his square, or has
                // pushed him already (one free square: no question): the second target went
                // south out of the chain, and the chain's last player, pushed onto his square,
                // has moved on from it.
                Goal::Root => {
                    let fm = &r.g.game.field_model;
                    let sq = |(x, y): (i32, i32)| FieldCoordinate::new(x, y);
                    let asked = match p {
                        Some(AgentPrompt::Pushback { defender_id, .. }) => {
                            fm.player_coordinate(defender_id) == Some(sq(ROOT_B)) && root_b.as_deref() != Some(defender_id.as_str())
                        }
                        _ => false,
                    };
                    let b_out = root_b.as_ref().and_then(|id| fm.player_coordinate(id)).is_some_and(|c| c == sq((3, 7)) || c == sq((4, 7)));
                    // (With one free square, (4, 5) again, the push needs no question.)
                    let x_on = root_x.as_ref().and_then(|id| fm.player_coordinate(id)).is_some_and(|c| c.is_on_pitch() && c != sq(ROOT_B));
                    asked || (b_out && x_on)
                }
            };
            if hit {
                dump_reports(&r.g, k);
                return Some(k);
            }
            // The activation is over: the home coach is asked for his next activation, or the
            // turn has changed.
            if w > 0 && planned.borrow().is_none() {
                let at_prompt = matches!(p, Some(AgentPrompt::ActivatePlayer { .. })) && r.g.game.acting_player.player_id.is_none();
                if at_prompt || !r.g.game.home_playing {
                    break;
                }
            }
            let (side, a) = r.act(d + w).ok()?;
            if std::env::var_os("FFB_FAST_SEARCH_ALL").is_some() {
                eprintln!("SEARCH k {k} w {w} {} -> {a:?}", crate::view::prompt_name(&r.g));
            }
            if r.apply(side, a).ok()?.is_err() {
                break;
            }
            w += 1;
        }
        dump_reports(&r.g, k);
        if std::env::var_os("FFB_FAST_SEARCH_ALL").is_some() {
            let fm = &r.g.game.field_model;
            let down = away0
                .iter()
                .filter(|id| !fm.player_coordinate(id).is_some_and(|c| c.is_on_pitch()) || fm.player_state(id).is_some_and(|s| s.base() == PS_STUNNED))
                .count();
            let cas = away0.iter().filter(|id| fm.player_state(id).is_some_and(|s| s.base() >= ffb_model::enums::PS_BADLY_HURT && s.base() <= ffb_model::enums::PS_RIP)).count();
            let rip = away0.iter().filter(|id| fm.player_state(id).is_some_and(|s| s.base() == ffb_model::enums::PS_RIP)).count();
            eprintln!(
                "FFB_FAST_REACH search: {} window {} decisions, {} down, {} cas, {} rip, ends at {} (home rules {:?}, raised {}, home grew {})",
                goal.name(),
                w.min(9),
                down,
                cas,
                rip,
                crate::view::prompt_name(&r.g),
                r.g.game.team_home.special_rules,
                r.g.game.game_result.team_result(true).raised_dead,
                r.g.game.team_home.players.len() - home0
            );
        }
    }
    None
}

/// The players on the pitch (standing, moving, prone or stunned), home first then away.
fn on_pitch(g: &Game) -> (Vec<String>, Vec<String>) {
    let on = |id: &String| {
        g.field_model.player_coordinate(id).is_some_and(|c| c.is_on_pitch())
            && g.field_model.player_state(id).is_some_and(|s| [PS_STANDING, PS_MOVING, PS_PRONE, PS_STUNNED].contains(&s.base()))
    };
    let home = g.team_home.players.iter().map(|p| p.id.clone()).filter(|id| on(id)).collect();
    let away = g.team_away.players.iter().map(|p| p.id.clone()).filter(|id| on(id)).collect();
    (home, away)
}

/// The home players the activation prompt offers `action`.
fn offered(g: &GameState, action: PlayerAction) -> Vec<String> {
    match g.current_prompt() {
        Some(AgentPrompt::ActivatePlayer { eligible_players }) => {
            eligible_players.iter().filter(|(_, acts)| acts.contains(&action)).map(|(id, _)| id.clone()).collect()
        }
        _ => Vec::new(),
    }
}

/// Moves the players to their squares (each a free square once all are lifted; a ball carrier
/// takes the ball along), standing, the rest of their state kept. A loose ball under a placed
/// player is moved to `ball_to`.
fn place(g: &mut Game, at: &[(String, FieldCoordinate)], ball_to: FieldCoordinate) {
    let fm = &mut g.field_model;
    let carrier = match (fm.ball_coordinate, fm.ball_moving) {
        (Some(b), false) => at.iter().find(|(id, _)| fm.player_coordinate(id) == Some(b)).map(|(id, _)| id.clone()),
        _ => None,
    };
    for (id, c) in at {
        fm.set_player_coordinate(id, *c);
        if let Some(s) = fm.player_state(id) {
            if s.base() != PS_STANDING {
                fm.set_player_state(id, s.change_base(PS_STANDING));
            }
        }
    }
    if let Some(id) = carrier {
        fm.ball_coordinate = at.iter().find(|(p, _)| *p == id).map(|(_, c)| *c);
    } else if let Some(b) = fm.ball_coordinate {
        if at.iter().any(|(_, c)| *c == b) {
            fm.ball_coordinate = Some(ball_to);
        }
    }
}

/// The squares apart for the players a scene does not use: rows 1 and 13, x 3 to 22, every
/// other square.
fn apart(n: usize, used: &[FieldCoordinate]) -> Vec<FieldCoordinate> {
    let mut v = Vec::new();
    for y in [13, 1, 11, 3] {
        for x in (3..=22).step_by(2) {
            let c = FieldCoordinate::new(x, y);
            if v.len() < n && !used.contains(&c) {
                v.push(c);
            }
        }
    }
    v
}

/// `chain` (see the module doc).
fn chain(gs: &mut GameState) -> Option<EngineAction> {
    let attacker = offered(gs, PlayerAction::Block).into_iter().next()?;
    let g = &mut gs.game;
    let (home, away) = on_pitch(g);
    let defender = away.first()?.clone();
    let others: Vec<String> = home.iter().chain(away.iter()).filter(|id| **id != attacker && **id != defender).cloned().collect();
    // Columns behind the defender, three squares each, as deep as the players fill them (up to
    // six columns: the back stays off the end zone).
    let deep = ((others.len() + 1) / 3).min(6);
    if deep < 2 {
        return None;
    }
    let mut block = Vec::new();
    for x in 13..13 + deep as i32 {
        for y in [7, 6, 8] {
            if (x, y) != (13, 7) {
                block.push(FieldCoordinate::new(x, y));
            }
        }
    }
    let mut at = vec![(attacker.clone(), FieldCoordinate::new(12, 7)), (defender.clone(), FieldCoordinate::new(13, 7))];
    let used: Vec<FieldCoordinate> = block.iter().copied().chain([FieldCoordinate::new(12, 7), FieldCoordinate::new(13, 7), FieldCoordinate::new(9, 7)]).collect();
    let rest = apart(others.len().saturating_sub(block.len()), &used);
    for (id, c) in others.iter().zip(block.iter().chain(rest.iter())) {
        at.push((id.clone(), *c));
    }
    if at.len() != others.len() + 2 {
        return None;
    }
    place(g, &at, FieldCoordinate::new(9, 7));
    // (v2) The fifth and sixth players of the row (x 17 and 18) get Side Step and Stand Firm, so
    // their answers are asked past the fast entry's four pushes.
    for (id, c) in &at {
        let skill = match (c.x, c.y) {
            (17, 7) => SkillId::SideStep,
            (18, 7) => SkillId::StandFirm,
            _ => continue,
        };
        if let Some(p) = g.player_mut(id) {
            if !p.has_skill(skill) {
                p.add_skill(skill);
            }
        }
    }
    Some(EngineAction::ActivatePlayer { player_id: attacker, player_action: PlayerActionChoice::Block, block_defender_id: Some(defender) })
}

/// `crowd` and `crowdregen` (see the module doc).
fn crowd_with(gs: &mut GameState, regen: bool) -> Option<EngineAction> {
    crowd_by(gs, regen, false, false, true)
}

/// `crowd_with`, the attacker the first home player offered a block (`plague`: the first with
/// Plague Ridden, Guffle Pusmaw; `None` when he is not offered one). `wall` (v3, the searched
/// scenes): the targets at (12, 1) and (13, 1), the wall (11, 0), (12, 0), (13, 0), (14, 0),
/// (14, 1) and an eighth player at (10, 0): each target's push squares are all taken, and the
/// wall player straight ahead (the tweak's choice) has only squares off the pitch, so each
/// push sends a wall player into the crowd and leaves the target on the wall's square.
fn crowd_by(gs: &mut GameState, regen: bool, plague: bool, wall: bool, stunty: bool) -> Option<EngineAction> {
    // Plague Ridden: Guffle may stand where no block is offered; he is placed next to the
    // targets all the same (any activation offered to him).
    // (A Guffle in the reserves cannot be brought on here: the engine does not take the
    // activation of a player the prompt did not offer. The tweak fields him at the setup.)
    let attacker = if plague {
        if !matches!(gs.current_prompt(), Some(AgentPrompt::ActivatePlayer { .. })) {
            return None;
        }
        let fm = &gs.game.field_model;
        gs.game
            .team_home
            .players
            .iter()
            .filter(|p| p.has_skill(SkillId::PlagueRidden))
            .find(|p| fm.player_state(&p.id).is_some_and(|s| [PS_STANDING, PS_MOVING, PS_PRONE, PS_STUNNED].contains(&s.base())))
            .map(|p| p.id.clone())?
    } else {
        offered(gs, PlayerAction::Block).into_iter().next()?
    };
    let g = &mut gs.game;
    let (home, away) = on_pitch(g);
    if away.len() < 8 {
        return None;
    }
    let sq = |x, y| FieldCoordinate::new(x, y);
    let spots = if wall {
        [sq(12, 1), sq(13, 1), sq(11, 0), sq(12, 0), sq(13, 0), sq(14, 0), sq(14, 1), sq(10, 0)]
    } else {
        [sq(11, 1), sq(13, 1), sq(10, 0), sq(10, 1), sq(11, 0), sq(14, 0), sq(14, 1), sq(13, 0)]
    };
    let mut at = vec![(attacker.clone(), sq(12, 2))];
    for (id, c) in away.iter().zip(spots.iter()) {
        at.push((id.clone(), *c));
    }
    let others: Vec<String> = home.iter().filter(|id| **id != attacker).chain(away.iter().skip(spots.len())).cloned().collect();
    let used: Vec<FieldCoordinate> = spots.iter().copied().chain([sq(12, 2), sq(12, 7)]).collect();
    // Apart: rows 13 and 11 only (away from the sideline scene).
    let rest: Vec<FieldCoordinate> = apart(others.len() + 20, &used).into_iter().filter(|c| c.y >= 11).take(others.len()).collect();
    if rest.len() != others.len() {
        return None;
    }
    for (id, c) in others.iter().zip(rest.iter()) {
        at.push((id.clone(), *c));
    }
    place(g, &at, sq(12, 7));
    if let Some(p) = g.player_mut(&attacker) {
        if !p.has_skill(SkillId::MultipleBlock) {
            p.add_skill(SkillId::MultipleBlock);
        }
    }
    // (v2) The eight opposing players' armour is set to 3, so a knock-down breaks it nearly
    // always and the targets' injuries join the crowd's in the step (several results); they get
    // Stunty, whose injury table gives casualties from 9 (several casualties, several failed
    // Regenerations).
    for id in away.iter().take(spots.len()) {
        if let Some(p) = g.player_mut(id) {
            p.armour = p.armour.min(3);
            if stunty && !p.has_skill(SkillId::Stunty) {
                p.add_skill(SkillId::Stunty);
            }
            if regen && !p.has_skill(SkillId::Regeneration) {
                p.add_skill(SkillId::Regeneration);
            }
        }
    }
    // Plague Ridden raises from a BLOCK or BLITZ only (`can_raise_infected`): a plain block on the
    // first target, pushed straight into the wall.
    if plague {
        let target = away.first()?.clone();
        return Some(EngineAction::ActivatePlayer { player_id: attacker, player_action: PlayerActionChoice::Block, block_defender_id: Some(target) });
    }
    Some(EngineAction::ActivatePlayer { player_id: attacker, player_action: PlayerActionChoice::MultipleBlock, block_defender_id: None })
}

/// `bncrush` (m37 lane T r14): a home Ball and Chain player offered a move gets MA 1 and stands
/// at (12, 7); the opposing players fill the squares a knight's move from him ((±2, ±1),
/// (±1, ±2)), then his four orthogonal neighbours. His first random square is a block (an
/// orthogonal neighbour) or a free diagonal square, from which half of the next ones, rushes
/// past MA 1, move into an opponent: a block after a rush, whose failed rush (`StepGoForIt` with
/// BALL_AND_CHAIN_GFI in the block sequence) is the fall from a rush (`StepDropFallingPlayers`'
/// `fell_from_rush`). He declares MOVE. (A prone Ball and Chain player leaves the engine without
/// a prompt: not a scene.)
fn bnc_rush(gs: &mut GameState) -> Option<EngineAction> {
    let mover = offered(gs, PlayerAction::Move).into_iter().find(|id| gs.game.player(id).is_some_and(|p| p.has_skill(SkillId::BallAndChain)))?;
    let g = &mut gs.game;
    let (home, away) = on_pitch(g);
    if away.len() < 6 {
        return None;
    }
    let sq = |x, y| FieldCoordinate::new(x, y);
    let (cx, cy) = (12, 7);
    let mut spots = Vec::new();
    for (dx, dy) in [(2, 1), (2, -1), (-2, 1), (-2, -1), (1, 2), (1, -2), (-1, 2), (-1, -2), (1, 0), (-1, 0), (0, 1), (0, -1)] {
        spots.push(sq(cx + dx, cy + dy));
    }
    let mut at = vec![(mover.clone(), sq(cx, cy))];
    for (id, c) in away.iter().zip(spots.iter()) {
        at.push((id.clone(), *c));
    }
    let others: Vec<String> = home.iter().filter(|id| **id != mover).chain(away.iter().skip(spots.len())).cloned().collect();
    let mut used: Vec<FieldCoordinate> = spots.clone();
    for dx in -3..=3 {
        for dy in -3..=3 {
            used.push(sq(cx + dx, cy + dy));
        }
    }
    let rest = apart(others.len(), &used);
    if rest.len() != others.len() {
        return None;
    }
    for (id, c) in others.iter().zip(rest.iter()) {
        at.push((id.clone(), *c));
    }
    place(g, &at, sq(3, 7));
    if let Some(p) = g.player_mut(&mover) {
        p.movement = 1;
    }
    Some(EngineAction::ActivatePlayer { player_id: mover, player_action: PlayerActionChoice::Move, block_defender_id: None })
}

/// `trapdoors` (m37 lane T r14): the two trap doors of Treacherous Trapdoor ((6, 1) and
/// (19, 13)) are on the field; the home player offered a block stands at (19, 11), the opposing
/// player he blocks at (19, 12), two more opposing players at (18, 13) and (20, 13), so a push
/// goes onto the trap door at (19, 13) (`StepTrapDoor` with an entering player), and a home
/// player stands on the other trap door at (6, 1) (on a trap door, not entering). He declares
/// the block.
fn trap_doors(gs: &mut GameState) -> Option<EngineAction> {
    let attacker = offered(gs, PlayerAction::Block).into_iter().next()?;
    let g = &mut gs.game;
    let (home, away) = on_pitch(g);
    let others_home: Vec<String> = home.iter().filter(|id| **id != attacker).cloned().collect();
    if away.len() < 3 || others_home.is_empty() {
        return None;
    }
    let sq = |x, y| FieldCoordinate::new(x, y);
    let mut at = vec![
        (attacker.clone(), sq(19, 11)),
        (away[0].clone(), sq(19, 12)),
        (away[1].clone(), sq(18, 13)),
        (away[2].clone(), sq(20, 13)),
        (others_home[0].clone(), sq(6, 1)),
    ];
    let others: Vec<String> = others_home.iter().skip(1).chain(away.iter().skip(3)).cloned().collect();
    let mut used = vec![sq(19, 11), sq(19, 12), sq(18, 13), sq(20, 13), sq(6, 1), sq(19, 13)];
    for dx in -2..=2 {
        for dy in -2..=2 {
            used.push(sq(19 + dx, 12 + dy));
            used.push(sq(6 + dx, 1 + dy));
        }
    }
    let rest = apart(others.len(), &used);
    if rest.len() != others.len() {
        return None;
    }
    for (id, c) in others.iter().zip(rest.iter()) {
        at.push((id.clone(), *c));
    }
    place(g, &at, sq(12, 7));
    g.field_model.add_trap_door(sq(6, 1));
    g.field_model.add_trap_door(sq(19, 13));
    let defender = away[0].clone();
    Some(EngineAction::ActivatePlayer { player_id: attacker, player_action: PlayerActionChoice::Block, block_defender_id: Some(defender) })
}

/// (F17.1) `trapfan`: [`trap_doors`], and the home team holds the Fan Interaction prayer (a
/// prayer the game can roll for it), so the pushed player's fall through the trap door is
/// `InjuryTypeTrapDoorFallForSpp` with the blocker as the attacker.
fn trap_fan(gs: &mut GameState) -> Option<EngineAction> {
    let a = trap_doors(gs)?;
    let home = gs.game.team_home.id.clone();
    if !gs.game.prayer_state.has_fan_interaction(&home) {
        gs.game.prayer_state.add_fan_interaction(&home);
    }
    Some(a)
}

/// (F17.1) `stripball`: the home player offered a block stands at (12, 7), the first opposing
/// player on the pitch at (13, 7) holding the ball (standing, the ball not moving), every other
/// player apart. By the home team's turn number the defender has Stand Firm (turn 3k), is rooted
/// (3k + 1) or chomped (3k + 2), so a push of him ends in one of the pushback hooks' strip-ball
/// events ("Strip ball is prevented as the player is ..."). He declares the block.
fn strip_ball(gs: &mut GameState) -> Option<EngineAction> {
    let attacker = offered(gs, PlayerAction::Block).into_iter().next()?;
    let g = &mut gs.game;
    let (home, away) = on_pitch(g);
    let defender = away.first()?.clone();
    let others: Vec<String> = home.iter().chain(away.iter()).filter(|id| **id != attacker && **id != defender).cloned().collect();
    let sq = |x, y| FieldCoordinate::new(x, y);
    let mut used = Vec::new();
    for dx in -2..=2 {
        for dy in -2..=2 {
            used.push(sq(12 + dx, 7 + dy));
            used.push(sq(13 + dx, 7 + dy));
        }
    }
    let rest = apart(others.len(), &used);
    if rest.len() != others.len() {
        return None;
    }
    let mut at = vec![(attacker.clone(), sq(12, 7)), (defender.clone(), sq(13, 7))];
    for (id, c) in others.iter().zip(rest.iter()) {
        at.push((id.clone(), *c));
    }
    place(g, &at, sq(9, 7));
    let fm = &mut g.field_model;
    fm.ball_coordinate = Some(sq(13, 7));
    fm.ball_moving = false;
    fm.ball_in_play = true;
    match g.turn_data_home.turn_nr.rem_euclid(3) {
        0 => {
            if let Some(p) = g.player_mut(&defender) {
                if !p.has_skill(SkillId::StandFirm) {
                    p.add_skill(SkillId::StandFirm);
                }
            }
        }
        k => {
            let fm = &mut g.field_model;
            if let Some(s) = fm.player_state(&defender) {
                fm.set_player_state(&defender, if k == 1 { s.change_rooted(true) } else { s.change_chomped(true) });
            }
        }
    }
    Some(EngineAction::ActivatePlayer { player_id: attacker, player_action: PlayerActionChoice::Block, block_defender_id: Some(defender) })
}

/// (F17.1) `oldprofoul`: the home player with Old Pro (a star: Helmut Wulf; the fast entry
/// refuses Old Pro on any other player) offered a foul stands at (12, 7); the first opposing
/// player on the pitch lies prone at (13, 7) (his armour 8); four or five more opposing players
/// (by the home team's turn number: five on an even turn) stand at (11, 6), (11, 8), (11, 7),
/// (12, 6) and (12, 8), next to the fouler and to no other home player, so the foul has four or
/// five defensive assists and no offensive one (more than a chainsaw's 3 and the Foul 1 make
/// up). Every other player stands apart. The armour the foul does not break is where Old Pro
/// re-rolls a die; the alternate's armour then holds the negative assists (the dice alone may
/// reach the armour while the total does not). He declares the foul on that player.
fn old_pro_foul(gs: &mut GameState) -> Option<EngineAction> {
    let fouler = offered(gs, PlayerAction::Foul).into_iter().find(|id| gs.game.player(id).is_some_and(|p| p.has_skill(SkillId::OldPro)))?;
    let g = &mut gs.game;
    let (home, away) = on_pitch(g);
    let helpers = if g.turn_data_home.turn_nr % 2 == 0 { 5 } else { 4 };
    if away.len() < 1 + helpers {
        return None;
    }
    let sq = |x, y| FieldCoordinate::new(x, y);
    let defender = away[0].clone();
    let mut at = vec![(fouler.clone(), sq(12, 7)), (defender.clone(), sq(13, 7))];
    for (id, c) in away.iter().skip(1).zip([sq(11, 6), sq(11, 8), sq(11, 7), sq(12, 6), sq(12, 8)].iter().take(helpers)) {
        at.push((id.clone(), *c));
    }
    let others: Vec<String> = home.iter().filter(|id| **id != fouler).chain(away.iter().skip(1 + helpers)).cloned().collect();
    let mut used = Vec::new();
    for dx in -3..=3 {
        for dy in -3..=3 {
            used.push(sq(12 + dx, 7 + dy));
        }
    }
    let rest = apart(others.len(), &used);
    if rest.len() != others.len() {
        return None;
    }
    for (id, c) in others.iter().zip(rest.iter()) {
        at.push((id.clone(), *c));
    }
    place(g, &at, sq(3, 7));
    let fm = &mut g.field_model;
    if let Some(s) = fm.player_state(&defender) {
        fm.set_player_state(&defender, s.change_base(PS_PRONE));
    }
    if let Some(p) = g.player_mut(&defender) {
        p.armour = 8;
    }
    Some(EngineAction::ActivatePlayer { player_id: fouler, player_action: PlayerActionChoice::Foul, block_defender_id: Some(defender) })
}

fn crowd(gs: &mut GameState) -> Option<EngineAction> {
    crowd_with(gs, false)
}

fn crowd_regen(gs: &mut GameState) -> Option<EngineAction> {
    crowd_with(gs, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(v: &str) -> GameSpec {
        GameSpec { opts: vec![(KEY.into(), v.into())], ..GameSpec::plain("human", "orc") }
    }

    #[test]
    fn the_scenes_are_read_from_the_option() {
        assert_eq!(scenes(&GameSpec::plain("human", "orc")), 0);
        assert_eq!(scenes(&spec("chain+crowdregen@3")), scene::CHAIN | scene::CROWD_REGEN);
        assert!(std::panic::catch_unwind(|| scenes(&spec("chain"))).is_err());
        assert!(std::panic::catch_unwind(|| scenes(&spec("chain@2"))).is_err());
        assert!(std::panic::catch_unwind(|| scenes(&spec("wall@3"))).is_err());
        assert!(std::panic::catch_unwind(|| scenes(&spec("crowd@1"))).is_err());
    }

    /// A `chain` game: the scene is built at least once, and the run compares the rest of the
    /// game with no difference.
    #[test]
    fn a_chain_game_runs_without_a_difference() {
        let mut spec = GameSpec::plain("human", "orc");
        spec.opts.push((KEY.into(), format!("chain@{VERSION}")));
        spec.opts.push((crate::forced::KEY.into(), format!("pushchain@{}", crate::forced::VERSION)));
        let mut l = Ledger::default();
        diff_game_scene(11, &spec, AgentKind::Random, &mut l);
        assert!(l.differences.is_empty(), "{:?}", l.differences);
        assert!(l.entered > 1, "{l:?}");
    }

    /// (F17.1 close-out) `oldprofoul`: Helmut Wulf fouls against four or five defensive
    /// assists; his Old Pro re-rolls an armour die of the held armour, and the alternate's
    /// armour is judged with the assists only (`OldProModification` clears the modifiers, then
    /// `foul_armour_roll(roll = false)` re-adds them). The seeds are the games where the fast
    /// core broke an alternate whose dice alone reached the armour 8 while the total did not
    /// (an injury roll the engine never made: "dice calls: engine 22 fast 24"); both engines now
    /// agree over the whole game.
    #[test]
    fn an_old_pro_foul_against_defensive_assists_runs_without_a_difference() {
        for (home, away, seed) in [("human+star.helmut_wulf", "orc", 50012u64), ("imperial_nobility+star.helmut_wulf", "dwarf", 50187)] {
            let spec = GameSpec {
                home: crate::jobs::Side::parse(home).unwrap(),
                away: crate::jobs::Side::parse(away).unwrap(),
                opts: vec![(KEY.into(), format!("oldprofoul@{VERSION}"))],
            };
            let mut l = Ledger::default();
            diff_game_scene(seed, &spec, AgentKind::Heuristic { temp_scale: 1.0 }, &mut l);
            assert!(l.differences.is_empty(), "{home} v {away} seed {seed}: {:?}", l.differences);
            assert!(l.entered > 1, "{l:?}");
        }
    }
}
