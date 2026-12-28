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
//! A matchup line asks for scenes with the option `harnessScene` (`opts=harnessScene=chain@2`,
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
pub const VERSION: u32 = 2;

pub mod scene {
    pub const CHAIN: u32 = 1;
    pub const CROWD: u32 = 2;
    pub const CROWD_REGEN: u32 = 4;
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
    v
}

/// `forced::diff_game_spec` for a job with scenes: the live game with the job's forced actions,
/// a scene built at the first activation prompt of each home turn, and its activation declared.
pub fn diff_game_scene(seed: u64, spec: &GameSpec, agent: AgentKind, ledger: &mut Ledger) {
    let f = crate::forced::forces(spec);
    let list = scene_list(scenes(spec));
    // The activation the scene asks for, until the home coach declares it.
    let planned: RefCell<Option<EngineAction>> = RefCell::new(None);
    let straight = scenes(spec) & scene::CHAIN != 0;
    let sideline = scenes(spec) & (scene::CROWD | scene::CROWD_REGEN) != 0;
    let tweak = |g: &GameState, _: usize, a: EngineAction| {
        if matches!(g.current_prompt(), Some(AgentPrompt::ActivatePlayer { .. })) {
            if let Some(p) = planned.borrow_mut().take() {
                return p;
            }
        }
        // `chain`: the push goes on along the row (the occupied square in the pushed player's
        // row), so the chain runs through the block instead of leaving it diagonally.
        // `crowd`: the push goes into the occupied square on the sideline, so the player there
        // is pushed off the pitch (into the crowd).
        if let Some(AgentPrompt::Pushback { defender_id, squares, .. }) = g.current_prompt() {
            let fm = &g.game.field_model;
            if let Some(at) = fm.player_coordinate(defender_id) {
                let pick = if straight {
                    squares.iter().find(|c| c.y == at.y && fm.player_at(**c).is_some())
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
    };
    let mut live = live_for(seed, spec, agent, &tweak);
    let mut last_turn = (0, 0);
    let mut n = 0usize;
    let reach = std::env::var_os("FFB_FAST_REACH").is_some();
    let mut rebuild = |l: &mut crate::view::Live| -> bool {
        let g = &l.g;
        if list.is_empty() || !g.game.home_playing || g.game.turn_mode != TurnMode::Regular {
            return false;
        }
        if !matches!(g.current_prompt(), Some(AgentPrompt::ActivatePlayer { .. })) || g.game.acting_player.player_id.is_some() {
            return false;
        }
        let turn = (g.game.half, g.game.turn_data_home.turn_nr);
        if turn == last_turn {
            return false;
        }
        last_turn = turn;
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
    let attacker = offered(gs, PlayerAction::Block).into_iter().next()?;
    let g = &mut gs.game;
    let (home, away) = on_pitch(g);
    if away.len() < 8 {
        return None;
    }
    let sq = |x, y| FieldCoordinate::new(x, y);
    let spots = [sq(11, 1), sq(13, 1), sq(10, 0), sq(10, 1), sq(11, 0), sq(14, 0), sq(14, 1), sq(13, 0)];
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
            if !p.has_skill(SkillId::Stunty) {
                p.add_skill(SkillId::Stunty);
            }
            if regen && !p.has_skill(SkillId::Regeneration) {
                p.add_skill(SkillId::Regeneration);
            }
        }
    }
    Some(EngineAction::ActivatePlayer { player_id: attacker, player_action: PlayerActionChoice::MultipleBlock, block_defender_id: None })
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
        assert_eq!(scenes(&spec("chain+crowdregen@2")), scene::CHAIN | scene::CROWD_REGEN);
        assert!(std::panic::catch_unwind(|| scenes(&spec("chain"))).is_err());
        assert!(std::panic::catch_unwind(|| scenes(&spec("wall@2"))).is_err());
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
}
