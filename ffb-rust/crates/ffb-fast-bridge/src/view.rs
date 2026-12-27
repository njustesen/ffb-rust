//! What the differential runner reads of the existing engine (`runner::diff_game_on`).
//!
//! The runner asks an [`EngineSide`] for every engine fact it uses: whether the game goes on,
//! the dice count, the conversion of the engine's state at a decision ([`View`]), the agent's
//! action, the result of applying it. [`Live`] answers from a running engine; `cache.rs`
//! records those answers and answers from a recording.
//!
//! The functions here that read the engine produce what a recording keeps, so their source is
//! part of the cache key (`build.rs`). What turns the step JSON into fast-core entries
//! (`runner::stack_view`: `load_payload`, the kick-off and pushback facts, the path) is not:
//! it runs on the recorded JSON whenever a view is made, with the build's own conversion.

use crate::convert::{position_of, SlotMap};
use crate::harness::{new_oracle_game, AgentKind, Player};
use crate::runner::stack_view;
use crate::stack_convert::{oracle_stack_of, raw_stack, OracleStack, OracleStep, RawStack};
use ffb_engine::action::Action as EngineAction;
use ffb_engine::game_engine::GameEngine;
use ffb_engine::legal_actions::TeamSide;
use ffb_engine::step::GameState;
use ffb_fast::enums::StepId;
use ffb_fast::geom::Path;
use ffb_fast::stack::{Entry, Stack};
use ffb_fast::state::Position;
use serde_json::Value;
use std::rc::Rc;

/// The engine's step stack as the fast core reads it.
pub(crate) struct StackView {
    pub self_on_stack: bool,
    /// `runner::stack_path`.
    pub path: Result<Path, String>,
    /// `runner::loaded`: the stack and the waiting step with the payloads of the ported kinds.
    pub loaded: Result<(Stack, Option<Entry>), String>,
    /// `runner::pass_block_states`: the saved states of a StepPassBlock whose window runs, and
    /// how many the engine saved (one per player of the opposing team's roster).
    pub pass_block: Result<Option<([i16; ffb_fast::board::TEAM_SLOTS], usize)>, String>,
    /// `runner::modified_alternates`: `Scalars::modified` (the alternate results of injury
    /// modifications the StepSteadyFooting steps' contexts carry).
    pub modified: Result<[i32; 2], String>,
    /// `runner::getting_even_of` (m34): a waiting ApothecaryMultiple's keyword-question players
    /// and the keywords offered to each, in the engine's order.
    pub getting_even: Result<Vec<(ffb_fast::board::Slot, u64)>, String>,
}

/// The engine at a decision, converted: what `runner::enter_view` and `runner::compare_view`
/// read.
pub(crate) struct View {
    pub pos: Result<Position, String>,
    pub calls: u64,
    pub collections: Result<u64, String>,
    /// `oracle_stack` and what is made of it; shared between views of one stack.
    pub stack: Rc<Result<StackView, String>>,
    /// A coach has the setting `setting.dodgeBlock`.
    pub dodge_block: bool,
    /// A team's inducement set is not empty (`runner::enter_view` refuses a waiting
    /// BuyInducements then).
    pub inducements: bool,
    /// The engine's open dialog (`Game::dialog_parameter` as its JSON), `None` without one; the
    /// error of its conversion. The engine keeps a dialog until another replaces it or a step
    /// hides it, so it may be one an earlier wait showed. `runner::dialog_loads` reads it.
    pub dialog: Result<Option<Value>, String>,
    /// The engine's prompt at the decision (`GameState::current_prompt` as its serde JSON),
    /// `None` without one; the error of its conversion (m33). Unlike the dialog it is the
    /// decision's own: the engine sets it at every wait (`runner::prompt_loads` reads it: the
    /// BlockRoll prompt halves, who chooses the die).
    pub prompt: Result<Option<Value>, String>,
}

/// The engine facts of a view before the stack is converted.
pub(crate) struct Facts {
    pub pos: Result<Position, String>,
    pub calls: u64,
    pub collections: Result<u64, String>,
    pub os: Result<OracleStack, String>,
    /// [`kickoff_check`] over the stack (`Ok` when the stack did not convert).
    pub kickoff: Result<(), String>,
    /// A pushback square on the field is locked (`runner::loaded`).
    pub pushback_locked: bool,
    pub dodge_block: bool,
    pub inducements: bool,
    /// [`View::dialog`].
    pub dialog: Result<Option<Value>, String>,
    /// [`View::prompt`].
    pub prompt: Result<Option<Value>, String>,
}

impl View {
    pub(crate) fn of_facts(f: Facts, map: &SlotMap) -> View {
        View {
            pos: f.pos,
            calls: f.calls,
            collections: f.collections,
            stack: Rc::new(stack_view(f.os, map, &f.kickoff, f.pushback_locked)),
            dodge_block: f.dodge_block,
            inducements: f.inducements,
            dialog: f.dialog,
            prompt: f.prompt,
        }
    }

    /// The view of a running engine.
    pub(crate) fn live(g: &GameState, map: &SlotMap) -> View {
        View::of_facts(facts(g, map, None), map)
    }
}

/// The facts of a running engine at a decision. `raw` gets the engine's step JSON (before it is
/// converted; a recording keeps it).
pub(crate) fn facts(g: &GameState, map: &SlotMap, raw: Option<&mut Option<RawStack>>) -> Facts {
    let stack = raw_stack(g);
    if let Some(r) = raw {
        *r = Some(stack.clone());
    }
    let os = oracle_stack_of(stack);
    let kickoff = match &os {
        Ok(os) => os.steps.iter().chain(os.current.iter()).try_for_each(|s| kickoff_coordinates(s, g.game())),
        Err(_) => Ok(()),
    };
    Facts {
        pos: position_of(g.game(), map),
        calls: g.rng_call_count(),
        collections: collections_seed(g),
        os,
        kickoff,
        pushback_locked: g.game().field_model.pushback_squares.iter().any(|sq| sq.locked),
        dodge_block: [true, false]
            .into_iter()
            .any(|home| g.game().get_gameplay_setting(home, "setting.dodgeBlock").is_some_and(|s| !s.is_empty())),
        inducements: !g.game().turn_data_home.inducement_set.get_inducements().is_empty()
            || !g.game().turn_data_away.inducement_set.get_inducements().is_empty(),
        dialog: g.game().dialog_parameter.as_ref().map(|d| d.to_json_value(g.game().rules)).transpose(),
        prompt: prompt_json(g),
    }
}

/// [`View::prompt`] of a running engine.
pub(crate) fn prompt_json(g: &GameState) -> Result<Option<Value>, String> {
    g.current_prompt().map(|p| serde_json::to_value(p).map_err(|e| format!("prompt JSON: {e}"))).transpose()
}

pub(crate) fn collections_seed(g: &GameState) -> Result<u64, String> {
    // `JavaRandom` keeps its state private and prints it.
    let d = format!("{:?}", g.game().collections_rng);
    let digits: String = d.split("seed: ").nth(1).unwrap_or("").chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse::<u64>().map_err(|_| format!("collections stream: {d}"))
}

/// `StepApplyKickoffResult::players_at_coordinates` is not held by the fast step: on every path
/// it plays, the map is the eligible players (the playing team's) on the squares they stand on.
/// (The engine fills the map together with the eligible list, from the players' squares, and
/// the fast step leaves or hands back before a player of that list moves.) A step whose map is
/// anything else is refused.
///
/// `StepDwarfenWisdom::players_at_coordinates` likewise (12-26): the eligible players on their
/// squares, in DWARFEN_WISDOM mode a chosen player anywhere, with no more players chosen than
/// allowed (then `validDwarfenWisdom` holds whatever the chosen ones did).
pub(crate) fn kickoff_coordinates(s: &OracleStep, game: &ffb_model::model::game::Game) -> Result<(), String> {
    if s.entry.step == StepId::DwarfenWisdom {
        return wisdom_coordinates(s, game);
    }
    if s.entry.step != StepId::ApplyKickoffResult {
        return Ok(());
    }
    let bad = || "ApplyKickoffResult.playersAtCoordinates is not the eligible players on their squares".to_string();
    let empty = serde_json::Map::new();
    let at = match s.json.get("playersAtCoordinates") {
        None | Some(Value::Null) => &empty,
        Some(v) => v.as_object().ok_or_else(bad)?,
    };
    let none = Vec::new();
    let eligible = s.json.get("eligiblePlayerIds").and_then(Value::as_array).unwrap_or(&none);
    if at.len() != eligible.len() {
        return Err(bad());
    }
    // In SOLID_DEFENCE mode a chosen player may stand anywhere: with every other eligible player
    // on his square and no more chosen than allowed, `validSolidDefence` holds whatever the
    // chosen ones did, which is what the fast step takes.
    let solid_defence = game.turn_mode == ffb_model::enums::TurnMode::SolidDefence;
    let selected = s.json.get("playerIdsSelected").and_then(Value::as_array).unwrap_or(&none);
    if solid_defence {
        let mut distinct: Vec<&str> = selected.iter().filter_map(Value::as_str).collect();
        distinct.sort_unstable();
        distinct.dedup();
        let allowed = s.json.get("nrOfPlayersAllowed").and_then(Value::as_i64).unwrap_or(0);
        if distinct.len() as i64 > allowed {
            return Err("ApplyKickoffResult: more players chosen for the Solid Defence than allowed".to_string());
        }
    }
    for id in eligible {
        let id = id.as_str().ok_or_else(bad)?;
        let xy = at.get(id).and_then(Value::as_array).filter(|a| a.len() == 2).ok_or_else(bad)?;
        if !game.active_team().has_player(id) {
            return Err(bad());
        }
        if solid_defence && selected.iter().any(|v| v.as_str() == Some(id)) {
            continue;
        }
        let c = game.field_model.player_coordinate(id).ok_or_else(bad)?;
        if xy[0].as_i64() != Some(c.x as i64) || xy[1].as_i64() != Some(c.y as i64) {
            return Err(bad());
        }
    }
    Ok(())
}

/// The Dwarfen Wisdom half of [`kickoff_coordinates`].
fn wisdom_coordinates(s: &OracleStep, game: &ffb_model::model::game::Game) -> Result<(), String> {
    let bad = || "DwarfenWisdom.playersAtCoordinates is not the eligible players on their squares".to_string();
    let empty = serde_json::Map::new();
    let at = match s.json.get("playersAtCoordinates") {
        None | Some(Value::Null) => &empty,
        Some(v) => v.as_object().ok_or_else(bad)?,
    };
    let none = Vec::new();
    let eligible = s.json.get("eligiblePlayerIds").and_then(Value::as_array).unwrap_or(&none);
    if at.len() != eligible.len() {
        return Err(bad());
    }
    if at.is_empty() {
        return Ok(());
    }
    let selected = s.json.get("playerIdsSelected").and_then(Value::as_array).unwrap_or(&none);
    let mut distinct: Vec<&str> = selected.iter().filter_map(Value::as_str).collect();
    distinct.sort_unstable();
    distinct.dedup();
    let allowed = s.json.get("nrOfPlayersAllowed").and_then(Value::as_i64).unwrap_or(0);
    if distinct.len() as i64 > allowed {
        return Err("DwarfenWisdom: more players chosen than allowed".to_string());
    }
    let wisdom_mode = game.turn_mode == ffb_model::enums::TurnMode::DwarfenWisdom;
    for id in eligible {
        let id = id.as_str().ok_or_else(bad)?;
        let xy = at.get(id).and_then(Value::as_array).filter(|a| a.len() == 2).ok_or_else(bad)?;
        if !game.active_team().has_player(id) {
            return Err(bad());
        }
        if wisdom_mode && distinct.contains(&id) {
            continue;
        }
        let c = game.field_model.player_coordinate(id).ok_or_else(bad)?;
        if xy[0].as_i64() != Some(c.x as i64) || xy[1].as_i64() != Some(c.y as i64) {
            return Err(bad());
        }
    }
    Ok(())
}

/// The variant name of the engine's prompt.
pub(crate) fn prompt_name(g: &GameState) -> String {
    // A skill-use question is told apart by its skill.
    if let Some(ffb_model::prompts::AgentPrompt::SkillUse { skill_name, .. }) = g.current_prompt() {
        return format!("SkillUse {skill_name}");
    }
    let d = format!("{:?}", g.current_prompt());
    let d = d.strip_prefix("Some(").unwrap_or(&d);
    d.split(|c: char| !c.is_alphanumeric()).next().unwrap_or("").to_string()
}

/// What `runner::Still` compares between decisions: state hash, step stack, prompt.
pub(crate) fn still_key(g: &GameState) -> (String, String, String) {
    (g.state_hash(), g.step_stack_digest(), format!("{:?}", g.current_prompt()))
}

/// A recording lacks what the runner asked for (or the build asks for something else): the
/// game is played live instead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Miss(pub String);

/// The engine as the runner reads it. Every answer is about the engine's current state; the
/// state advances with [`EngineSide::apply`].
pub(crate) trait EngineSide {
    /// The running engine, when there is one (the `FFB_FAST_TRACE` / `FFB_FAST_OUT_DETAIL`
    /// output reads it).
    fn game(&self) -> Option<&GameState>;
    /// Whether the game is finished, and whether the engine waits for a prompt's answer.
    fn over(&mut self) -> Result<(bool, bool), Miss>;
    fn calls(&mut self) -> Result<u64, Miss>;
    fn still_key(&mut self) -> Result<(String, String, String), Miss>;
    fn prompt_name(&mut self) -> Result<String, Miss>;
    /// `SlotMap::covers`.
    fn covers(&mut self, map: &SlotMap) -> Result<bool, Miss>;
    /// `SlotMap::of`, `None` for an error.
    fn slot_map(&mut self) -> Result<Option<SlotMap>, Miss>;
    fn view(&mut self, map: &SlotMap) -> Result<View, Miss>;
    /// The side asked and the agent's answer at decision `d`.
    fn act(&mut self, d: usize) -> Result<(TeamSide, EngineAction), Miss>;
    /// The engine applies the answer: `Err` with the engine's message and the prompt's name
    /// after the refusal.
    fn apply(&mut self, side: TeamSide, action: EngineAction) -> Result<Result<(), (String, String)>, Miss>;
}

/// The agent's answer passed through a function of the engine's game and the decision index
/// (`runner::diff_game_with`).
pub(crate) type Tweak<'t> = &'t dyn Fn(&GameState, usize, EngineAction) -> EngineAction;

/// A running engine with its agent.
pub(crate) struct Live<'t> {
    pub g: GameState,
    p: Player,
    tweak: Tweak<'t>,
}

impl<'t> Live<'t> {
    pub(crate) fn new(seed: u64, home: &str, away: &str, agent: AgentKind, tweak: Tweak<'t>) -> Live<'t> {
        let g = new_oracle_game(seed, home, away);
        let p = Player::new(agent, seed);
        Live { g, p, tweak }
    }
}

impl EngineSide for Live<'_> {
    fn game(&self) -> Option<&GameState> {
        Some(&self.g)
    }
    fn over(&mut self) -> Result<(bool, bool), Miss> {
        Ok((self.g.is_finished(), self.g.current_prompt().is_some()))
    }
    fn calls(&mut self) -> Result<u64, Miss> {
        Ok(self.g.rng_call_count())
    }
    fn still_key(&mut self) -> Result<(String, String, String), Miss> {
        Ok(still_key(&self.g))
    }
    fn prompt_name(&mut self) -> Result<String, Miss> {
        Ok(prompt_name(&self.g))
    }
    fn covers(&mut self, map: &SlotMap) -> Result<bool, Miss> {
        Ok(map.covers(self.g.game()))
    }
    fn slot_map(&mut self) -> Result<Option<SlotMap>, Miss> {
        Ok(SlotMap::of(self.g.game()).ok())
    }
    fn view(&mut self, map: &SlotMap) -> Result<View, Miss> {
        Ok(View::live(&self.g, map))
    }
    fn act(&mut self, d: usize) -> Result<(TeamSide, EngineAction), Miss> {
        let side = self.g.active_side();
        let action = (self.tweak)(&self.g, d, self.p.act(&self.g));
        Ok((side, action))
    }
    fn apply(&mut self, side: TeamSide, action: EngineAction) -> Result<Result<(), (String, String)>, Miss> {
        Ok(match self.g.apply(side, action) {
            Ok(_) => Ok(()),
            Err(e) => Err((e, prompt_name(&self.g))),
        })
    }
}
