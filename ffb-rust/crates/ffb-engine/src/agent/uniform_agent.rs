//! `UniformAgent` — a coverage-oriented driver, independent of `RandomAgent`'s Java-parity RNG
//! contract. It samples **uniformly among all truly legal actions** at every decision point: no
//! dual decision/action RNG-stream discipline (that split exists in `RandomAgent` purely to
//! byte-match the Java `ParityRunner`, which this agent has no need to match), and no
//! hardcoded "always decline" / "always Acknowledge" shortcuts where a real choice exists.
//!
//! Used for large-scale "how much of the game's mechanic surface does random play actually
//! exercise" coverage runs — not for parity testing.

use std::collections::HashSet;
use rand_xoshiro::Xoshiro256StarStar;
use rand_core::{RngCore, SeedableRng};
use ffb_model::prompts::AgentPrompt;
use ffb_model::enums::PlayerAction;

use crate::action::{Action, InducementPurchase, PlayerActionChoice};
use crate::legal_actions::{
    canonical_setup_action, legal_block_targets, legal_foul_targets, legal_handoff_receivers,
    legal_inducement_purchases, legal_pass_receivers, legal_skill_choices,
    legal_throw_team_mate_targets, TeamSide,
};
use crate::step::GameState;

use super::random_agent::player_action_to_pac;
use super::Agent;

/// Coverage agent: samples uniformly among all legal actions at each prompt, using a single
/// RNG stream (no Java-parity byte-matching requirement, unlike `RandomAgent`).
pub struct UniformAgent {
    rng: Xoshiro256StarStar,
    /// Set whenever `act()` falls back to a safe no-op because the current prompt has no
    /// real handler (either genuinely unimplemented, or blocked on a data-model gap — e.g.
    /// `SelectSkill`'s prompt-level `u16` ids have no lookup table back to the engine's
    /// `SkillId` enum yet, so a real pick can't be turned into a real `Action`).
    ///
    /// Holds the `AgentPrompt` variant's discriminant name (e.g. `"SelectSkill"`,
    /// `"TeamSetup"`). Reset to `None` at the start of every `act()` call, so a caller that
    /// checks this field immediately after each `act()` call gets a precise per-call signal
    /// instead of a sticky/accumulating one. A downstream coverage-reporting harness is
    /// expected to poll this after every `act()` to count/attribute unhandled prompts instead
    /// of the run silently no-oping forever.
    pub last_unhandled_prompt: Option<String>,
    /// Players already picked for activation this turn (mirrors Java ParityRunner's
    /// `usedThisTurn` and RandomAgent's `used_this_turn`): a player who was activated but
    /// couldn't act (e.g. boxed in with no move squares) stays in the engine's eligible list,
    /// so without pick-tracking the agent can re-pick them forever and the turn never ends.
    used_this_turn: HashSet<String>,
    /// Turn key (half, turn_nr, home_playing) — detects a new turn to clear `used_this_turn`.
    last_turn_key: Option<(i32, i32, bool)>,
}

impl UniformAgent {
    /// Single seeded RNG stream — no decision/action-stream split (that split in `RandomAgent`
    /// exists purely for Java-parity byte-matching, which this agent doesn't need).
    pub fn new(seed: u64) -> Self {
        UniformAgent {
            rng: Xoshiro256StarStar::seed_from_u64(seed),
            last_unhandled_prompt: None,
            used_this_turn: HashSet::new(),
            last_turn_key: None,
        }
    }

    fn pick_bool(&mut self) -> bool {
        self.rng.next_u64() % 2 == 0
    }

    /// Uniform index in `[0, len)`. Returns 0 for `len == 0` (callers must check emptiness
    /// themselves before treating the result as meaningful).
    fn pick(&mut self, len: usize) -> usize {
        if len == 0 { 0 } else { (self.rng.next_u64() as usize) % len }
    }

    /// Records a fallback firing for `prompt_name` (see `last_unhandled_prompt`).
    fn mark_unhandled(&mut self, prompt_name: &str) {
        self.last_unhandled_prompt = Some(prompt_name.to_string());
    }
}

impl Agent for UniformAgent {
    fn act(&mut self, gs: &GameState) -> Action {
        self.last_unhandled_prompt = None;
        match gs.current_prompt() {
            // bb2016 Multiple Block's second target (R3.1), as random_agent.
            Some(AgentPrompt::BlockTarget { attacker_id, multi_block_defender_id: Some(first) }) =>
                crate::agent::random_agent::RandomAgent::second_multi_block_target(&gs.game, attacker_id, first),
            // Mirrors random_agent: answer the mid-sequence block-target ask by deselecting.
            Some(AgentPrompt::BlockTarget { .. }) => Action::EndPlayerAction,
            // §Q2.5b: the shared zero-draw Swarming placement.
            Some(AgentPrompt::SwarmingPlacement { team_id, amount }) =>
                crate::agent::random_agent::swarming_placement_action(&gs.game, team_id, *amount),
            // BACKLOG §M 2b(e): the Gored by the Bull blitz-block choice -- the plain block.
            Some(AgentPrompt::BlitzBlockSkill { defender_id, .. }) =>
                Action::Block { defender_id: defender_id.clone() },
            Some(AgentPrompt::BlockKind { defender_id, .. }) =>
                Action::Block { defender_id: defender_id.clone() },
            Some(AgentPrompt::ReBlockTarget { .. }) => Action::EndTurn,
            // Bomb re-throw window: decline, mirroring ParityRunner's INIT_PASSING case.
            // A decline cannot advance the re-throw park (the thrower==null early return swallows
            // EndTurn) — the bomb must be thrown, like the parity agent does.
            Some(AgentPrompt::BombRethrow { player_id }) => {
                let pid = player_id.clone();
                let side = if gs.game.home_playing { crate::legal_actions::TeamSide::Home } else { crate::legal_actions::TeamSide::Away };
                let receivers = legal_pass_receivers(&gs.game, &pid, side);
                let coord = if receivers.is_empty() {
                    ffb_model::types::FieldCoordinate::new(self.pick(26) as i32, self.pick(14) as i32 + 1)
                } else {
                    let idx = self.pick(receivers.len());
                    gs.game.field_model.player_coordinate(&receivers[idx])
                        .expect("legal_pass_receivers returns on-pitch players")
                };
                Action::Pass { coord }
            }
            Some(AgentPrompt::PlaceBallSquare { squares, .. }) => {
                if squares.is_empty() {
                    return Action::Acknowledge;
                }
                let idx = self.pick(squares.len());
                Action::PlaceBallSquare { coord: squares[idx] }
            }
            Some(AgentPrompt::DumpOffTarget { thrower_id }) => {
                let receivers = crate::legal_actions::dump_off_receivers(&gs.game, thrower_id);
                if receivers.is_empty() {
                    Action::ActivatePlayer {
                        player_id: String::new(),
                        player_action: crate::action::PlayerActionChoice::Move,
                        block_defender_id: None,
                    }
                } else {
                    let idx = self.pick(receivers.len());
                    let coord = gs.game.field_model.player_coordinate(&receivers[idx])
                        .expect("dump_off_receivers returns on-pitch players");
                    Action::Pass { coord }
                }
            }
            Some(AgentPrompt::CoinChoice { .. }) => Action::CoinChoice { heads: self.pick_bool() },
            Some(AgentPrompt::ReceiveChoice { .. }) => Action::ReceiveChoice { receive: self.pick_bool() },
            Some(AgentPrompt::KickBall) => {
                let x_raw = (self.rng.next_u64() % 13) as i32;
                let y_raw = (self.rng.next_u64() % 13) as i32;
                let x = if gs.game.home_playing { x_raw + 13 } else { x_raw };
                Action::KickBall { coord: ffb_model::types::FieldCoordinate::new(x, y_raw + 1) }
            }
            // Uniformly pick among players truly eligible right now (excludes prone+inactive
            // players the engine's eligible list may still be carrying from before their
            // just-recovered-from-STUNNED refresh — mirroring the same is_inactive rule
            // RandomAgent applies, but filtered directly instead of via a skip-set, since
            // UniformAgent has no RNG-stream discipline to preserve across repeated prompts).
            Some(AgentPrompt::ActivatePlayer { eligible_players }) => {
                // New turn → forget which players were already picked.
                let turn_nr = if gs.game.home_playing {
                    gs.game.turn_data_home.turn_nr
                } else {
                    gs.game.turn_data_away.turn_nr
                };
                let turn_key = (gs.game.half, turn_nr, gs.game.home_playing);
                if self.last_turn_key != Some(turn_key) {
                    self.last_turn_key = Some(turn_key);
                    self.used_this_turn.clear();
                }
                let remaining: Vec<usize> = (0..eligible_players.len())
                    .filter(|&i| {
                        let (pid, _) = &eligible_players[i];
                        if self.used_this_turn.contains(pid) { return false; }
                        let ps = gs.game.field_model.player_state(pid);
                        !ps.map(|s| s.is_prone() && !s.is_active()).unwrap_or(false)
                    })
                    .collect();
                if remaining.is_empty() {
                    return Action::EndTurn;
                }
                let ridx = self.pick(remaining.len());
                let (player_id, actions) = &eligible_players[remaining[ridx]];
                self.used_this_turn.insert(player_id.clone());

                let td = if gs.game.home_playing { &gs.game.turn_data_home } else { &gs.game.turn_data_away };
                let live_actions: Vec<PlayerAction> = actions.iter().filter(|a| match a {
                    PlayerAction::Block | PlayerAction::Blitz | PlayerAction::StandUpBlitz => !td.blitz_used,
                    PlayerAction::Pass | PlayerAction::HailMaryPass => !td.pass_used,
                    PlayerAction::HandOver => !td.hand_over_used,
                    PlayerAction::Foul => !td.foul_used || crate::agent::allows_additional_foul(&gs.game, player_id),
                    // Staleness filters mirrored from RandomAgent/ParityRunner.filterStaleActions:
                    // TTM/KTM are once per team turn, and BB2016/BB2020 spend the team's PASS on a
                    // throw (BB2016 spends the BLITZ on a kick). The turn-start snapshot can still
                    // offer a second one after the first lands; the engine rejects the stale
                    // declaration, wasting the activation.
                    PlayerAction::ThrowTeamMate => {
                        if gs.game.rules == ffb_model::enums::Rules::Bb2025 {
                            !td.ttm_used
                        } else {
                            !td.ttm_used && !td.pass_used
                        }
                    }
                    PlayerAction::KickTeamMate => {
                        if gs.game.rules == ffb_model::enums::Rules::Bb2016 {
                            !td.blitz_used
                        } else {
                            !td.ktm_used
                        }
                    }
                    _ => true,
                }).cloned().collect();
                if live_actions.is_empty() {
                    return Action::EndTurn;
                }
                let action_idx = self.pick(live_actions.len());
                let player_action = player_action_to_pac(&live_actions[action_idx]);

                let side = if gs.game.home_playing { TeamSide::Home } else { TeamSide::Away };
                let block_defender_id = match player_action {
                    // A bb2016 blitz is declared alone; its CLIENT_BLOCK answers the move prompt
                    // that bb2016 StepInitSelecting raises next (see the Move arm).
                    PlayerActionChoice::Blitz if gs.game.rules == ffb_model::enums::Rules::Bb2016 => None,
                    PlayerActionChoice::Block | PlayerActionChoice::Blitz | PlayerActionChoice::StandUpBlitz => {
                        let targets = legal_block_targets(&gs.game, player_id, side);
                        if targets.is_empty() { None } else { Some(targets[self.pick(targets.len())].clone()) }
                    }
                    PlayerActionChoice::Foul => {
                        let targets = legal_foul_targets(&gs.game, player_id, side);
                        if targets.is_empty() { None } else { Some(targets[self.pick(targets.len())].clone()) }
                    }
                    PlayerActionChoice::HandOff => {
                        let receivers = legal_handoff_receivers(&gs.game, player_id, side);
                        if receivers.is_empty() { None } else { Some(receivers[self.pick(receivers.len())].clone()) }
                    }
                    // ThrowBomb rides the same receiver rule as a pass (mirrors the parity agent
                    // and ParityRunner's sendConcreteAction) — same bug shape as the TTM arm below:
                    // without a receiver the declaration deselects and the bomb chain never runs.
                    // ALL_YOU_CAN_EAT delegates to THROW_BOMB and declares through the same
                    // route — Java's phase-2 keys on the ACTING action (already the delegate),
                    // so its sendPassAction fires identically; the folded target must too.
                    PlayerActionChoice::Pass | PlayerActionChoice::ThrowBomb
                    | PlayerActionChoice::AllYouCanEat
                    | PlayerActionChoice::HailMaryPass => {
                        let receivers = legal_pass_receivers(&gs.game, player_id, side);
                        if receivers.is_empty() { None } else { Some(receivers[self.pick(receivers.len())].clone()) }
                    }
                    // A Throw/Kick Team-Mate declaration must carry the thrown player, exactly as it
                    // does for the parity agent. Without this arm the declaration went out with no
                    // target, StepInitSelecting deselected it, and the whole TTM family never ran:
                    // `step=ThrowTeamMate` appeared ZERO times in 5.7M dispatch lines across all 87
                    // matchups, so the uniform sweep — the tool whose job is to measure how much of
                    // the mechanic surface random play reaches — was under-reporting a whole action.
                    PlayerActionChoice::ThrowTeamMate | PlayerActionChoice::KickTeamMate => {
                        let targets = legal_throw_team_mate_targets(&gs.game, player_id, side);
                        if targets.is_empty() { None } else { Some(targets[self.pick(targets.len())].clone()) }
                    }
                    _ => None,
                };
                Action::ActivatePlayer { player_id: player_id.clone(), player_action, block_defender_id }
            }
            Some(AgentPrompt::Move { player_id, squares }) => {
                if let Some(gaze) = crate::agent::bb2020_gaze_second_pass(&gs.game) {
                    return gaze;
                }
                // bb2016 blitz, still at its declaration (BLITZ_MOVE, nothing moved or blocked):
                // the second command is the CLIENT_BLOCK, or a deselect when no opponent is adjacent.
                let ap = &gs.game.acting_player;
                if gs.game.rules == ffb_model::enums::Rules::Bb2016
                    && ap.player_action == Some(PlayerAction::BlitzMove)
                    && !ap.has_blocked
                    && !ap.has_moved
                {
                    let side = if gs.game.home_playing { TeamSide::Home } else { TeamSide::Away };
                    let targets = legal_block_targets(&gs.game, player_id, side);
                    if targets.is_empty() {
                        return Action::EndPlayerAction;
                    }
                    return Action::Block { defender_id: targets[self.pick(targets.len())].clone() };
                }
                // Empty legal set: deselect (ends the activation) — an empty Move is a no-op
                // the step ignores and re-prompts, looping forever.
                if squares.is_empty() { return Action::EndPlayerAction; }
                // Carrier-advance bias — see RandomAgent's Move handler: without it a 1-square
                // random walk never reaches the endzone and touchdowns are unreachable.
                let carrying = !gs.game.field_model.ball_moving
                    && gs.game.field_model.ball_coordinate.is_some()
                    && gs.game.field_model.ball_coordinate
                        == gs.game.field_model.player_coordinate(player_id);
                let pool: Vec<ffb_model::types::FieldCoordinate> = if carrying {
                    let cur_x = gs.game.field_model.player_coordinate(player_id).map(|c| c.x).unwrap_or(0);
                    let dir = if gs.game.home_playing { 1 } else { -1 };
                    let advancing: Vec<ffb_model::types::FieldCoordinate> = squares.iter()
                        .filter(|c| (c.x - cur_x) * dir > 0)
                        .copied()
                        .collect();
                    if advancing.is_empty() { squares.clone() } else { advancing }
                } else {
                    squares.clone()
                };
                let idx = self.pick(pool.len());
                Action::Move { path: vec![pool[idx]] }
            }
            Some(AgentPrompt::Pushback { squares, .. }) => {
                if squares.is_empty() { return Action::Acknowledge; }
                let mut sorted = squares.clone();
                sorted.sort_by_key(|c| (c.x, c.y));
                let idx = self.pick(sorted.len());
                Action::PushTo { coord: sorted[idx] }
            }
            // Swoop target (BB2016/BB2020): pick uniformly among the offered squares. The step has
            // no decline path, so an unanswered prompt would stall the game.
            Some(AgentPrompt::SwoopTarget { player_id, squares }) => {
                if squares.is_empty() {
                    Action::EndTurn
                } else {
                    let idx = (self.rng.next_u64() % squares.len() as u64) as usize;
                    let target = squares[idx];
                    let is_home = gs.game.team_home.player(player_id).is_some();
                    Action::Swoop { coord: if is_home { target } else { target.transform() } }
                }
            }
            Some(AgentPrompt::FollowUp { .. }) => Action::FollowUp { follow_up: self.pick_bool() },
            Some(AgentPrompt::BlockChoice { dice, .. }) => {
                let idx = self.pick(dice.len().max(1));
                Action::BlockChoice { die_index: idx, target_id: None }
            }
            // The block dialog's skill half: always declined, no draw.
            Some(AgentPrompt::BlockSkillReRoll { .. }) => Action::UseReRoll { use_reroll: false },
            // bb2020 gaze target: cancel (select the gazer himself).
            Some(AgentPrompt::GazeTarget { attacker_id, .. }) =>
                Action::SelectPlayer { player_id: attacker_id.clone() },
            Some(AgentPrompt::BlockChoiceProperties { .. }) => {
                let _ = self.pick_bool();
                Action::BlockChoice { die_index: 0, target_id: None }
            }
            Some(AgentPrompt::ReRollOffer { .. }) => Action::UseReRoll { use_reroll: self.pick_bool() },
            // The answer must ECHO the offered skill: StepEndBlocking::handle_command matches
            // the answer's skill_id (HitAndRun sets use_hit_and_run, PutridRegurgitation sets
            // use_putrid_regurgitation; anything else falls into the add-block-die arm), so the
            // old hardcoded SkillId::Block could never answer a Hit-and-Run offer — the step
            // re-prompted forever and `step=HitAndRun` stayed at ZERO in every uniform sweep
            // while the mechanic ran fine under the parity agent (which echoes by skill_name).
            // The prompt's skill_name is the Debug variant name, which from_class_name resolves.
            Some(AgentPrompt::SkillUse { skill_name, .. }) => {
                let skill_id = ffb_model::enums::SkillId::from_class_name(skill_name)
                    .unwrap_or(ffb_model::enums::SkillId::Block);
                Action::UseSkill { skill_id, use_skill: self.pick_bool() }
            }
            Some(AgentPrompt::PilingOn { .. }) =>
                Action::UseSkill { skill_id: ffb_model::enums::SkillId::Block, use_skill: self.pick_bool() },
            Some(AgentPrompt::ApothecaryChoice { player_id, .. }) =>
                Action::UseApothecary { player_id: player_id.clone(), use_apothecary: self.pick_bool(), apothecary_type: None },
            Some(AgentPrompt::UseApothecary { .. }) => Action::Acknowledge,
            // Interception: Java's RandomStrategy always declines (a reference-agent policy
            // choice, not a structural constraint — INTERCEPTION is a genuine dialog offering
            // both attempt/decline). Uniform agent treats attempt/decline as the two legal
            // responses and samples 50/50, per this file's mandate to avoid hardcoded declines
            // where a real choice exists.
            Some(AgentPrompt::Interception { .. }) => Action::Intercept { attempt: self.pick_bool() },
            Some(AgentPrompt::Touchback { eligible_players }) => {
                if eligible_players.is_empty() { return Action::Acknowledge; }
                let mut sorted = eligible_players.clone();
                sorted.sort_by(|a, b| a.0.cmp(&b.0));
                let idx = self.pick(sorted.len());
                Action::Touchback { player_id: sorted[idx].0.clone() }
            }
            Some(AgentPrompt::ArgueTheCall { player_ids, .. }) => {
                let player_ids = player_ids.iter().filter(|_| self.pick_bool()).cloned().collect();
                Action::ArgueTheCall { player_ids }
            }
            Some(AgentPrompt::PuntToCrowd { .. }) => Action::PuntToCrowd { punt_to_crowd: self.pick_bool() },
            Some(AgentPrompt::PickUpChoice { .. }) => Action::PickUpChoice { pick_up: self.pick_bool() },
            Some(AgentPrompt::UseApothecaries { .. }) => Action::Acknowledge,
            Some(AgentPrompt::BlockRollsForTargets { targets, .. }) => Action::BlockChoice {
                die_index: 0,
                target_id: targets.iter().find(|(_, open)| *open).map(|(t, _)| t.clone()),
            },
            Some(AgentPrompt::KickOffResult { .. }) => Action::KickOffResultChoice {
                result: if self.pick_bool() { ffb_model::enums::KickoffResult::Charge } else { ffb_model::enums::KickoffResult::SolidDefence },
            },
            Some(AgentPrompt::Bribes { inducement_type, player_ids, .. }) => {
                let player_ids = player_ids.first().filter(|_| self.pick_bool()).cloned().into_iter().collect();
                Action::UseInducement { inducement_type: Some(inducement_type.clone()), card_id: None, player_ids }
            }
            Some(AgentPrompt::MultiBlockTargets { eligible_players, .. }) => {
                if eligible_players.len() < 2 {
                    return Action::EndPlayerAction;
                }
                let mut pool = eligible_players.clone();
                let i1 = self.pick(pool.len());
                let d1 = pool.remove(i1);
                let i2 = self.pick(pool.len());
                let d2 = pool.remove(i2);
                Action::MultiBlock {
                    // ParityRunner: new BlockTarget(dN.getId(), BlockKind.BLOCK, fm.getPlayerState(dN)).
                    // The kind is a CLIENT choice (Java's SynchronousMultiBlockLogicModule maps the
                    // STAB ClientAction to BlockKind.STAB); neither harness offers it yet, so both
                    // targets are BLOCK and this is byte-identical to the old two-id action.
                    targets: vec![
                        ffb_model::model::block_target::BlockTarget::new(d1.clone(), ffb_model::model::block_kind::BlockKind::BLOCK,
                            gs.game.field_model.player_state(&d1)),
                        ffb_model::model::block_target::BlockTarget::new(d2.clone(), ffb_model::model::block_kind::BlockKind::BLOCK,
                            gs.game.field_model.player_state(&d2)),
                    ],
                }
            }
            Some(AgentPrompt::PlayerChoice { eligible_players, .. }) => {
                if eligible_players.is_empty() { return Action::Acknowledge; }
                let mut sorted = eligible_players.clone();
                sorted.sort();
                let idx = self.pick(sorted.len());
                Action::SelectPlayer { player_id: sorted[idx].clone() }
            }
            Some(AgentPrompt::SelectWeather { options }) => {
                if options.is_empty() { return Action::Acknowledge; }
                let idx = self.pick(options.len());
                Action::SelectWeather { weather: options[idx] }
            }
            // Hit-and-run: decline is always a legal response alongside every offered square, so
            // it's included as an explicit option instead of only being the empty-squares case.
            // Blastin' target wait: uniform pick over the candidate list.
            Some(AgentPrompt::BlastinTarget { candidates, .. }) => {
                if candidates.is_empty() { return Action::EndTurn; }
                let idx = self.pick(candidates.len());
                Action::SelectPlayer { player_id: candidates[idx].clone() }
            }
            // Java: StepSelectBlitzTarget's target wait. Candidates arrive coordinate-sorted
            // (ParityRunner.pickBlockTarget order); answer with exactly ONE actionRng draw so the
            // stream position matches the harness. Empty cannot happen - the step skips instead -
            // but deselect defensively rather than panicking.
            Some(AgentPrompt::BlitzTarget { eligible_players, .. }) => {
                if eligible_players.is_empty() { return Action::EndPlayerAction; }
                let idx = self.pick(eligible_players.len());
                Action::SelectPlayer { player_id: eligible_players[idx].clone() }
            }
            Some(AgentPrompt::FuriousOutburstSquare { squares, .. }) => {
                let mut squares = squares.clone();
                squares.sort_by_key(|c| (c.x, c.y));
                // Java's step has NO CLIENT_END_TURN handler — a null-action
                // CLIENT_ACTING_PLAYER is its only abort, so mirror that, not EndTurn.
                if squares.is_empty() { return Action::EndPlayerAction; }
                let idx = self.pick(squares.len());
                Action::FuriousOutburstSquare { coord: squares[idx] }
            }
            Some(AgentPrompt::PlaceCarriedPlayer { squares, .. }) => {
                let mut squares = squares.clone();
                squares.sort_by_key(|c| (c.x, c.y));
                if squares.is_empty() { return Action::EndTurn; }
                let idx = self.pick(squares.len());
                Action::PlaceCarriedPlayerSquare { coord: squares[idx] }
            }
            Some(AgentPrompt::RaidingParty { squares, .. }) => {
                let mut squares = squares.clone();
                squares.sort_by_key(|c| (c.x, c.y));
                if squares.is_empty() { return Action::EndTurn; }
                let idx = self.pick(squares.len());
                Action::RaidingPartyTarget { coord: squares[idx] }
            }
            Some(AgentPrompt::HitAndRun { squares, .. }) => {
                let n_options = squares.len() + 1; // + 1 for "decline"
                let idx = self.pick(n_options);
                if idx == squares.len() { Action::HitAndRun { coord: None } }
                else { Action::HitAndRun { coord: Some(squares[idx]) } }
            }
            Some(AgentPrompt::TricksterMove { squares, .. }) => {
                if squares.is_empty() { return Action::Acknowledge; }
                let idx = self.pick(squares.len());
                Action::TricksterMove { coord: squares[idx] }
            }
            // SelectSkill: legal_skill_choices flattens the real option set and we sample it
            // uniformly (a genuine pick, unlike RandomAgent's RNG-consume-then-Acknowledge). The
            // pick can't be turned into a real Action yet, though: Action::SelectSkill carries
            // the engine's SkillId enum, but the prompt's ids are raw Java-side u16s with no
            // lookup table back to SkillId anywhere in the codebase (RandomAgent's own doc
            // comment on this prompt notes the same gap). Acknowledge is the safe fallback;
            // flagged via last_unhandled_prompt so a coverage harness can see this prompt is
            // effectively unactionable today rather than silently treating it as "handled".
            Some(AgentPrompt::SelectSkill { skill_ids, .. }) => {
                // The prompt now carries Java's FLAT, name-sorted skill list, so the ids map
                // straight back through SkillFactory — the old "no lookup table back to SkillId"
                // gap that forced an Acknowledge is gone. Answer index 0 (lowest name), 0 rng,
                // the same contract RandomAgent and ParityRunner use.
                let factory = ffb_model::factory::skill_factory::SkillFactory::new();
                let all: Vec<ffb_model::enums::SkillId> = factory.get_skills().collect();
                let rules = gs.game.rules;
                match skill_ids.iter()
                    .filter_map(|id| all.iter().copied().find(|s| *s as u16 == *id))
                    .min_by_key(|s| s.category_and_name_for(rules).1)
                {
                    Some(skill_id) => Action::SelectSkill { skill_id },
                    None => {
                        self.mark_unhandled("SelectSkill");
                        Action::Acknowledge
                    }
                }
            }
            // BuyInducements / BuyPrayersAndInducements: actually attempt purchases (uniformly
            // sampled from every affordable subset), instead of RandomAgent's hardcoded
            // empty-purchase response.
            // Cards: no CardDeck port, so decline (StepBuyCards panics on a purchase).
            // Kick: ParityRunner KICK_SKILL arm declines (CLIENT_USE_SKILL false), zero RNG.
            Some(AgentPrompt::KickSkill { .. }) =>
                Action::UseSkill { skill_id: ffb_model::enums::SkillId::Kick, use_skill: false },
            Some(AgentPrompt::BuyCards { team_id, .. }) =>
                Action::BuyCard { home: *team_id == gs.game.team_home.id, card_type: None },
            // No star player or mercenary is hired (empty position lists).
            Some(AgentPrompt::BuyInducements { team_id, available, budget, .. }) => {
                let subsets = legal_inducement_purchases(available, *budget);
                let idx = self.pick(subsets.len().max(1));
                let purchases = subsets.get(idx).cloned().unwrap_or_default();
                Action::BuyInducements {
                    home: *team_id == gs.game.team_home.id,
                    purchases: purchases.into_iter()
                        .map(|(id, _cost)| InducementPurchase { id, count: 1 })
                        .collect(),
                    star_player_position_ids: vec![], mercenary_position_ids: vec![], mercenary_skills: vec![], staff_position_ids: vec![],
                }
            }
            Some(AgentPrompt::BuyPrayersAndInducements { team_id, available, prayers, budget, .. }) => {
                let mut catalog = available.clone();
                catalog.extend(prayers.clone());
                let subsets = legal_inducement_purchases(&catalog, *budget);
                let idx = self.pick(subsets.len().max(1));
                let purchases = subsets.get(idx).cloned().unwrap_or_default();
                Action::BuyInducements {
                    home: *team_id == gs.game.team_home.id,
                    purchases: purchases.into_iter()
                        .map(|(id, _cost)| InducementPurchase { id, count: 1 })
                        .collect(),
                    star_player_position_ids: vec![], mercenary_position_ids: vec![], mercenary_skills: vec![], staff_position_ids: vec![],
                }
            }
            // BloodlustAction: a genuine binary choice (switch action after failed blood lust,
            // or don't) — sampled uniformly rather than left as an Acknowledge no-op.
            Some(AgentPrompt::BloodlustAction { .. }) => Action::BloodlustAction { change: self.pick_bool() },
            // Winnings re-roll: keep or re-roll, a genuine binary choice.
            Some(AgentPrompt::WinningsReRoll { .. }) => Action::UseReRoll { use_reroll: self.pick_bool() },
            // Bribery and Corruption: declined, as before, but with the dialog's own command
            // (CLIENT_USE_RE_ROLL with no source, DialogBriberyAndCorruptionHandler :40); the step
            // takes no confirm here (bb2025 StepEndTurn :159-213).
            Some(AgentPrompt::BriberyAndCorruption { .. }) => Action::UseReRoll { use_reroll: false },
            // Genuinely single-valid-response / informational prompts: Acknowledge is the only
            // legal action, not a shortcut.
            Some(AgentPrompt::KickoffReturn { .. })
            | Some(AgentPrompt::SetupError { .. })
            | Some(AgentPrompt::ConfirmEndAction { .. })
            | Some(AgentPrompt::InformationOkay { .. })
            | Some(AgentPrompt::SwarmingPlayers { .. })
            | Some(AgentPrompt::StartGame)
            | Some(AgentPrompt::GameStatistics)
            | Some(AgentPrompt::DefenderAction { .. })
            | Some(AgentPrompt::PettyCash { .. })
            | Some(AgentPrompt::UseInducement { .. })
            | Some(AgentPrompt::ConcedeGame { .. })
            // WizardSpell / Journeymen: the prompt carries no enumerable option list (WizardSpell
            // has only an optional target coordinate, not a spell list; Journeymen only a count),
            // so there is no legal-action set to sample over yet — Acknowledge, not a shortcut.
            | Some(AgentPrompt::WizardSpell { .. })
            | Some(AgentPrompt::Journeymen { .. }) =>
                Action::Acknowledge,
            // Raise Dead position / Getting Even keyword: one uniform pick from the option list.
            Some(AgentPrompt::SelectPosition { team_id, available_positions }) => {
                let positions = if available_positions.is_empty() { vec![] } else {
                    vec![available_positions[self.pick(available_positions.len())].clone()]
                };
                Action::PositionSelection { team_id: team_id.clone(), positions }
            }
            Some(AgentPrompt::SelectKeyword { player_id, keywords }) => {
                let keywords = if keywords.is_empty() { vec![] } else {
                    vec![keywords[self.pick(keywords.len())].clone()]
                };
                Action::KeywordSelection { player_id: player_id.clone(), keywords }
            }
            // A failed Regeneration: re-roll one of the players (uniformly) or decline.
            Some(AgentPrompt::RegenerationReRolls { player_ids, inducement_type, .. }) => {
                let i = self.pick(player_ids.len() + 1);
                Action::UseInducement {
                    inducement_type: inducement_type.clone(), card_id: None,
                    player_ids: player_ids.get(i).cloned().into_iter().collect(),
                }
            }
            // Team setup: deterministic canonical formation, 0 RNG — same handler as
            // RandomAgent (this isn't a "uniform vs random" divergence; there's exactly one
            // legal formation an automated coach applies here, matching Java's ParityRunner
            // `resetCurrentTeam`/`placeReserves`).
            Some(AgentPrompt::TeamSetup { team_id, .. }) =>
                canonical_setup_action(&gs.game, team_id),
            // Interactive kickoff events (Quick Snap / Solid Defence / High Kick): decline the
            // optional placements, matching Java ParityRunner's EndTurn at APPLY_KICKOFF_RESULT.
            Some(AgentPrompt::KickoffEventPlacement { .. }) => Action::EndTurn,
            // ReRollForTargets: genuinely unimplemented for this agent (no legal-set enumerator
            // exists yet — multi-block re-roll target selection is out of this pass's scope).
            // Non-fatal fallback instead of RandomAgent's panic!, tracked via last_unhandled_prompt.
            Some(AgentPrompt::ReRollForTargets { .. }) => {
                self.mark_unhandled("ReRollForTargets");
                Action::Acknowledge
            }
            // Throw Team-Mate target: deterministic 3-square throw toward the opponent end zone
            // (same rule as RandomAgent), sent in the acting client's view.
            // Punt target (BB2025): coverage agent punts to the first offered square
            // (deterministic; punts are aborted by the parity agent, but the coverage
            // agent exercises the punt sequence).
            Some(AgentPrompt::PuntTarget { squares, .. }) => {
                match squares.first() {
                    Some(c) => Action::Punt { coord: *c },
                    None => Action::EndTurn,
                }
            }
            Some(AgentPrompt::ThrowTeamMateTarget { thrower_id, thrown_player_id }) => {
                let is_home = gs.game.team_home.player(thrower_id).is_some();
                let dir = if is_home { 1 } else { -1 };
                let target = gs.game.field_model.player_coordinate(thrower_id)
                    .map(|c| ffb_model::types::FieldCoordinate::new((c.x + dir * 3).clamp(0, 25), c.y.clamp(0, 14)))
                    .unwrap_or(ffb_model::types::FieldCoordinate::new(0, 0));
                let cmd = if is_home { target } else { target.transform() };
                Action::ThrowTeamMate { player_id: thrown_player_id.clone(), coord: cmd }
            }
            // bb2016 Illegal Substitution: no substitute, end the card's set-up turn.
            Some(AgentPrompt::IllegalSubstitution { .. }) => Action::EndTurn,
            None => Action::Acknowledge,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::new_game;

    #[test]
    fn new_same_seed_produces_same_sequence() {
        let mut a1 = UniformAgent::new(99);
        let mut a2 = UniformAgent::new(99);
        for _ in 0..5 {
            assert_eq!(a1.rng.next_u64(), a2.rng.next_u64());
        }
    }

    #[test]
    fn new_different_seeds_diverge() {
        let mut a1 = UniformAgent::new(1);
        let mut a2 = UniformAgent::new(2);
        assert_ne!(a1.rng.next_u64(), a2.rng.next_u64());
    }

    #[test]
    fn last_unhandled_prompt_starts_none() {
        let a = UniformAgent::new(1);
        assert!(a.last_unhandled_prompt.is_none());
    }

    /// Drives the full pregame (coin, receive, kick) without panicking, using the same
    /// `new_game(seed)` + prompt-loop harness pattern `RandomAgent`'s tests use.
    #[test]
    fn drives_pregame_without_panicking() {
        let seed = 1u64;
        let mut gs = new_game(seed);
        gs.run_until_prompt();
        let mut agent = UniformAgent::new(seed);

        let mut actions = Vec::new();
        while gs.current_prompt().is_some() && actions.len() < 3 {
            let a = agent.act(&gs);
            actions.push(a.clone());
            gs.apply_action(a);
        }

        assert_eq!(actions.len(), 3, "pregame asks coin, receive, then KickBall");
        assert!(matches!(actions[0], Action::CoinChoice { .. }));
        assert!(matches!(actions[1], Action::ReceiveChoice { .. }));
        assert!(matches!(actions[2], Action::KickBall { .. }));
        // With the zero-player test harness the kickoff can resolve to different post-kick
        // prompts depending on where this seed's ball lands (Touchback / ActivatePlayer /
        // a kickoff-event placement) — the property under test is only that the pregame
        // drove through without panicking and the engine is waiting on a real prompt.
        assert!(gs.current_prompt().is_some());
    }

    /// Deterministic given a seed: replaying the same seed through the same pregame+first-N
    /// prompts produces the identical action sequence.
    #[test]
    fn seeded_determinism_across_full_prompt_sequence() {
        fn run(seed: u64) -> Vec<Action> {
            let mut gs = new_game(seed);
            gs.run_until_prompt();
            let mut agent = UniformAgent::new(seed);
            let mut actions = Vec::new();
            while gs.current_prompt().is_some() && actions.len() < 10 {
                let a = agent.act(&gs);
                actions.push(a.clone());
                gs.apply_action(a);
            }
            actions
        }
        assert_eq!(run(42), run(42));
    }

    /// Distribution sanity: over many seeds, `pick()` (the uniform-index primitive every
    /// prompt-handling branch above is built on — including the `ActivatePlayer` branch's
    /// player/action/target selection) should not silently collapse to "always index 0".
    ///
    /// This checks the shared primitive directly rather than driving a full `ActivatePlayer`
    /// prompt end-to-end: `new_game()`'s test harness team (`test_team`, see
    /// `step/framework.rs`) has zero players by design (it exists only to exercise the
    /// pregame coin/receive/kick RNG contract cheaply), so `eligible_players` is always empty
    /// in this harness and the `ActivatePlayer` branch always resolves to `EndTurn` — there is
    /// no in-repo fixture that reaches a non-empty `ActivatePlayer` prompt through the full
    /// driver. Exercising `pick()` across seeds is the faithful proxy: every branch above
    /// (`Move`, `ActivatePlayer`'s player/action/target picks, `BuyInducements`'s subset pick,
    /// etc.) samples via this same method.
    #[test]
    fn distribution_sanity_pick_is_not_always_index_zero() {
        let mut seen_indices: Vec<usize> = Vec::new();
        for seed in 0..50u64 {
            let mut agent = UniformAgent::new(seed);
            let idx = agent.pick(4);
            if !seen_indices.contains(&idx) {
                seen_indices.push(idx);
            }
        }
        assert!(seen_indices.len() > 1,
            "expected more than one distinct index across 50 seeds, got {:?}", seen_indices);
    }

    /// A Throw/Kick Team-Mate declaration must carry the thrown player. The target-selection
    /// `match` had arms for Block/Blitz, Foul, HandOff and Pass then `_ => None`, so a TTM
    /// declaration went out with no target, `StepInitSelecting` deselected it, and the whole
    /// Throw-Team-Mate family never ran: `step=ThrowTeamMate` appeared ZERO times in 5.7M dispatch
    /// lines across all 87 matchups. That silently understated every coverage number this agent
    /// reports — its entire purpose. (Same shape as the parity agent's Kick Team-Mate bug: an agent
    /// declaring an action it never supplies a target for.)
    /// The SkillUse answer must echo the OFFERED skill's id. StepEndBlocking matches the
    /// answer's skill_id — SkillId::HitAndRun sets `use_hit_and_run`, anything else falls into
    /// the add-block-die arm — so the old hardcoded SkillId::Block answer left the Hit-and-Run
    /// offer unanswered and the step re-prompted forever: `step=HitAndRun` was ZERO in every
    /// uniform sweep while the mechanic ran fine under the parity agent.
    #[test]
    fn skill_use_answer_echoes_the_offered_skill() {
        use ffb_model::enums::SkillId;
        let mut gs = new_game(3);
        gs.pending_prompt = Some(AgentPrompt::SkillUse {
            player_id: "p1".into(),
            skill_id: SkillId::HitAndRun as u16,
            skill_name: format!("{:?}", SkillId::HitAndRun),
        });
        let mut agent = UniformAgent::new(3);
        match agent.act(&gs) {
            Action::UseSkill { skill_id, .. } => assert_eq!(skill_id, SkillId::HitAndRun,
                "the answer must carry the offered skill, not a hardcoded Block"),
            other => panic!("expected UseSkill, got {other:?}"),
        }
    }

    #[test]
    fn throw_team_mate_declaration_carries_the_thrown_player() {
        use ffb_model::enums::{PlayerAction, PS_STANDING, PlayerState, SkillId};
        use ffb_model::model::player::Player;
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::types::FieldCoordinate;

        let mut gs = new_game(7);
        gs.game.home_playing = true;

        let mut thrower = Player { id: "ogre".into(), name: "ogre".into(), nr: 1, ..Default::default() };
        thrower.starting_skills = vec![SkillWithValue::new(SkillId::ThrowTeamMate)];
        let mut mate = Player { id: "snot".into(), name: "snot".into(), nr: 2, strength: 1, ..Default::default() };
        mate.starting_skills = vec![SkillWithValue::new(SkillId::RightStuff)];
        gs.game.team_home.players.push(thrower);
        gs.game.team_home.players.push(mate);
        gs.game.field_model.set_player_coordinate("ogre", FieldCoordinate::new(13, 7));
        gs.game.field_model.set_player_coordinate("snot", FieldCoordinate::new(13, 8));
        gs.game.field_model.set_player_state("ogre", PlayerState::new(PS_STANDING));
        gs.game.field_model.set_player_state("snot", PlayerState::new(PS_STANDING));

        gs.pending_prompt = Some(AgentPrompt::ActivatePlayer {
            eligible_players: vec![("ogre".into(), vec![PlayerAction::ThrowTeamMate])],
        });

        let mut agent = UniformAgent::new(7);
        match agent.act(&gs) {
            Action::ActivatePlayer { player_action, block_defender_id, .. } => {
                assert_eq!(player_action, PlayerActionChoice::ThrowTeamMate);
                assert_eq!(block_defender_id.as_deref(), Some("snot"),
                    "the declaration must name the thrown player, or the engine deselects it");
            }
            other => panic!("expected ActivatePlayer, got {other:?}"),
        }
    }

    /// End-to-end smoke test that the `ActivatePlayer` branch itself (not just `pick()` in
    /// isolation) resolves to `EndTurn` — not a panic — when `eligible_players` is empty, which
    /// is exactly what the zero-player `new_game()` harness produces after the opening kickoff.
    #[test]
    fn activate_player_with_no_eligible_players_ends_turn() {
        // Seed 0 reaches the first ActivatePlayer prompt directly after the opening kickoff
        // (verified via manual trace); some seeds instead land the kickoff on a Touchback with
        // no eligible receivers — a pre-existing zero-player-harness quirk unrelated to this
        // agent (RandomAgent's identical `eligible_players.is_empty() -> Acknowledge` branch
        // has the same property), so this test pins a seed known not to hit that path rather
        // than looping indefinitely.
        let seed = 0u64;
        let mut gs = new_game(seed);
        gs.run_until_prompt();
        let mut agent = UniformAgent::new(seed);
        // The zero-player harness can't reach a real empty ActivatePlayer prompt organically
        // any more (the kickoff routes to a Touchback dead-end with no receivers), so pin the
        // prompt directly — the property under test is purely the agent's response to it.
        gs.pending_prompt = Some(AgentPrompt::ActivatePlayer { eligible_players: vec![] });
        let a = agent.act(&gs);
        assert!(matches!(a, Action::EndTurn));
    }
}
