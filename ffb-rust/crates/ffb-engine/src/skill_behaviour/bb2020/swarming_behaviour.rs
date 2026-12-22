/// 1:1 translation of com.fumbbl.ffb.server.skillbehaviour.bb2020.SwarmingBehaviour, the hook of
/// the mixed StepSwarming: the swarm roll, the placement wait and its check, leave(). The bb2016
/// class runs the same body with `is_bb2020 = false` (no limit by the swarmers on the pitch, its
/// report, no early leave on an allowance of 0).
use crate::model::skill_behaviour::SkillBehaviour as SbContainer;
use crate::model::step_modifier::StepModifierTrait;
use crate::skill_behaviour::registry::SkillRegistry;
use crate::step::mixed::kickoff::step_swarming::{StepSwarmingHookState, StepSwarmingState};
use ffb_model::enums::{TurnMode, SkillId, PS_PRONE, PS_RESERVE};
use ffb_model::types::FieldCoordinateBounds;
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use ffb_model::util::util_player::UtilPlayer;
use crate::step::framework::StepOutcome;
use crate::step::framework::StepId;

pub struct SwarmingBehaviour;

impl SwarmingBehaviour {
    pub fn new() -> Self { Self }

    pub fn register_into(registry: &mut SkillRegistry) {
        let mut sb = SbContainer::new();
        sb.register_step_modifier(Box::new(SwarmingStepModifier));
        registry.register(SkillId::Swarming, sb);
    }
}

impl Default for SwarmingBehaviour {
    fn default() -> Self { Self::new() }
}

pub struct SwarmingStepModifier;

impl StepModifierTrait for SwarmingStepModifier {
    fn applies_to(&self, step_id: StepId) -> bool { step_id == StepId::Swarming }

    fn priority(&self) -> i32 { 0 }

    /// Java: SwarmingBehaviour.handleExecuteStepHook(StepSwarming step, StepState state).
    fn handle_execute_step(&self, game: &mut Game, rng: &mut GameRng, step_state: &mut dyn std::any::Any) -> bool {
        let hs = step_state.downcast_mut::<StepSwarmingHookState>().expect("StepSwarmingHookState");
        hs.outcome = Some(hs.state.execute_hook(game, rng, true));
        false
    }
}

impl StepSwarmingState {
    pub(crate) fn execute_hook(&mut self, game: &mut Game, rng: &mut GameRng, is_bb2020: bool) -> StepOutcome {
        if game.turn_mode == TurnMode::Swarming {
            // Second entry: coach has submitted their swarming placement.
            if self.end_turn {
                self.end_turn = false;
                // Java bb2020 :52 / bb2016 :52 `step.getResult().setSound(SoundId.DING)`.
                game.step_sound = Some(ffb_model::model::SoundId::DING);
                // Count active on-pitch swarming players (those not in box).
                let placed = if let Some(ref team_id) = self.team_id {
                    let team = if game.team_home.id == *team_id { &game.team_home } else { &game.team_away };
                    team.players.iter().filter(|p| {
                        game.field_model.player_coordinate(&p.id)
                            .map(|c| FieldCoordinateBounds::FIELD.is_in_bounds(c))
                            .unwrap_or(false)
                            && game.field_model.player_state(&p.id)
                                   .map(|s| s.is_active())
                                   .unwrap_or(false)
                    }).count() as i32
                } else {
                    0
                };

                let allowed = self.allowance(game);
                if placed > allowed {
                    // Java: showDialog(new DialogSwarmingErrorParameter(allowed, placedSwarmingPlayers), false)
                    // -- `state.rolledAmount` (bb2025), `state.allowedAmount` (bb2016/bb2020).
                    crate::util::util_server_dialog::UtilServerDialog::show_dialog(
                        game,
                        ffb_model::dialog::dialog_parameter_factory::DialogParameter::SwarmingError(
                            ffb_model::dialog::dialog_swarming_error_parameter::DialogSwarmingErrorParameter {
                                allowed,
                                actual: placed,
                            },
                        ),
                        false,
                    );
                    return StepOutcome::cont().with_prompt(self.placement_prompt(game));
                }

                // Java bb2025: `mechanic.checkSetup(gameState, isHomePlaying, rolledAmount)` with the
                // EDITION's SetupMechanic (§Q2.5b: this called the mixed one without the swarmers,
                // which rejects a team over eleven). bb2016/bb2020 SwarmingBehaviour run no setup
                // check: within the allowance they leave.
                // Java leave(): pop the step, NEXT_STEP.
                self.leave(game, placed);
                return StepOutcome::next();
            }
            return StepOutcome::cont().with_prompt(self.placement_prompt(game));
        }

        // First entry.

        // Java: if !handleReceivingTeam → gameState.setKickingSwarmers(0)
        if !self.handle_receiving_team {
            game.kicking_swarmers = 0;
        }

        // Determine the swarming team.
        let team_id = self.swarming_team_id(game);
        self.team_id = Some(team_id.clone());

        // EDITION TWINS DIFFER on how a swarming team is RECOGNISED, and this file is live for
        // every edition:
        //   bb2025 `StepSwarming`      -> team.getSpecialRules().contains(SWARMING), reserves by
        //                                 the LINEMAN keyword;
        //   bb2020/bb2016 `SwarmingBehaviour` -> a SKILL behaviour: UtilCards.hasSkill(player, skill).
        // bb2020 rosters carry NO `special_rules` field at all, so the bb2025 gate below was always
        // false there and bb2020 never swarmed -- snotling bb2020 diverged at the KICKOFF of every
        // seed (0/100), because Java spent two d3s on `rollSwarmingPlayers` that Rust never spent,
        // and the kickoff-result roll then read the next pair of dice (4+2=6 Cheering Fans in Rust
        // against 5+2=7 Brilliant Coaching in Java).
        let team = if game.team_home.id == team_id { &game.team_home } else { &game.team_away };
        let is_swarming_team = team.players.iter().any(|p| p.has_skill(SkillId::Swarming));
        if !is_swarming_team {
            return StepOutcome::next();
        }
        // Java: partitions the team's players into playersOnPitch (FIELD bounds) and,
        // for players in the RESERVE box, playersReserveNoSwarming (non-LINEMAN
        // reserves) vs. hasSwarmingReserves (any LINEMAN reserve).
        let mut has_swarming_reserves = false;
        let mut players_on_pitch: Vec<String> = Vec::new();
        let mut players_reserve_no_swarming: Vec<String> = Vec::new();
        // Java bb2020 SwarmingBehaviour: `limitingAmount = swarmersOnPitch` (Swarming players
        // already on the field cap how many may swarm on).
        let mut swarmers_on_pitch = 0;
        for p in &team.players {
            let coord = game.field_model.player_coordinate(&p.id);
            if coord.map(|c| FieldCoordinateBounds::FIELD.is_in_bounds(c)).unwrap_or(false) {
                if p.has_skill(SkillId::Swarming) {
                    swarmers_on_pitch += 1;
                }
                players_on_pitch.push(p.id.clone());
            } else if game.field_model.player_state(&p.id).map(|s| s.base() == PS_RESERVE).unwrap_or(false) {
                // bb2025 keys the reserve on the LINEMAN keyword; the bb2016/bb2020 behaviour
                // keys it on the Swarming SKILL itself.
                let counts_as_swarmer = p.has_skill(SkillId::Swarming);
                if counts_as_swarmer {
                    has_swarming_reserves = true;
                } else {
                    players_reserve_no_swarming.push(p.id.clone());
                }
            }
        }

        if !has_swarming_reserves {
            return StepOutcome::next();
        }

        // Java: deactivate all on-pitch players, and set non-lineman reserves to PRONE.
        for pid in &players_on_pitch {
            if let Some(state) = game.field_model.player_state(pid) {
                game.field_model.set_player_state(pid, state.change_active(false));
            }
        }
        for pid in &players_reserve_no_swarming {
            if let Some(state) = game.field_model.player_state(pid) {
                game.field_model.set_player_state(pid, state.change_base(PS_PRONE));
            }
        }

        // Flip home_playing if we are handling the receiving team.
        if self.handle_receiving_team {
            game.home_playing = !game.home_playing;
        }

        game.set_turn_mode(TurnMode::Swarming);

        // Java `DiceRoller.rollSwarmingPlayers()` is `rollDice(3)` -- a d3 in EVERY edition. This
        // read d6, so even where the step did fire it consumed the wrong die.
        // Java bb2020 SwarmingBehaviour :93: `state.limitingAmount = swarmersOnPitch` (bb2016 keeps
        // the -1 default).
        if is_bb2020 {
            self.limiting_amount = swarmers_on_pitch;
        }
        self.rolled_amount = rng.d3();
        // Java bb2016 `allowedAmount = roll`; bb2020 `allowedAmount = min(limitingAmount, roll)`.
        self.allowed_amount = if is_bb2020 {
            swarmers_on_pitch.min(self.rolled_amount)
        } else {
            self.rolled_amount
        };

        // The report differs per edition, and BB2016/BB2020 run this shared step:
        //   bb2025 StepSwarming:     new ReportSwarmingRoll(teamId, rolledAmount)
        //   bb2020 SwarmingBehaviour: new ReportSwarmingRoll(teamId, allowedAmount = min(limit, rolled),
        //                                                    rolledAmount, limitingAmount)
        //   bb2016 SwarmingBehaviour: new ReportSwarmingRoll(teamId, allowedAmount = rolled, -1, -1)
        if is_bb2020 {
            game.report_list.add(
                ffb_model::report::mixed::report_swarming_roll::ReportSwarmingRoll::new(
                    Some(team_id.clone()), swarmers_on_pitch.min(self.rolled_amount), self.rolled_amount, swarmers_on_pitch));
        } else {
            // bb2016 SwarmingBehaviour
            game.report_list.add(
                ffb_model::report::mixed::report_swarming_roll::ReportSwarmingRoll::new(
                    Some(team_id.clone()), self.rolled_amount, -1, -1));
        }

        self.end_turn = false;
        // Java bb2020 SwarmingBehaviour: `if (allowedAmount == 0) { leave(.., 0); NEXT_STEP }` --
        // no dialog, no wait.
        if is_bb2020 && self.allowed_amount == 0 {
            self.leave(game, 0);
            return StepOutcome::next();
        }

        // Java bb2025: showDialog(new DialogSwarmingPlayersParameter(rolledAmount, false), false);
        // bb2016/bb2020: showDialog(new DialogSwarmingPlayersParameter(allowedAmount), false) --
        // the one-argument constructor restricts placement.
        crate::util::util_server_dialog::UtilServerDialog::show_dialog(
            game,
            ffb_model::dialog::dialog_parameter_factory::DialogParameter::SwarmingPlayers(
                ffb_model::dialog::dialog_swarming_players_parameter::DialogSwarmingPlayersParameter {
                    amount: self.allowance(game),
                    restrict_placement: true,
                },
            ),
            false,
        );

        // Java pushes itself back on the stack and waits for the coach to place swarmers
        // (CLIENT_SETUP_PLAYER) and end the turn (CLIENT_END_TURN). §Q2.5b: every edition now
        // waits the same way, asking the agent (`AgentPrompt::SwarmingPlacement`);
        // ParityRunner.placeSwarmers answers with the same rule. The `pushCurrentStepOnStack()`
        // (bb2020 SwarmingBehaviour.java:111, bb2016 :122) leaves the waiting step on the stack as
        // well (`push_self` on a wait); `leave()` pops it (bb2020 :147, bb2016 :82), which the
        // driver does when the step stops being current.
        StepOutcome::cont().with_prompt(self.placement_prompt(game)).push_self()
    }

    /// How many swarmers may be placed: Java bb2025 `rolledAmount`, bb2016/bb2020 `allowedAmount`.
    pub(crate) fn allowance(&self, _game: &Game) -> i32 {
        self.allowed_amount
    }

    pub(crate) fn placement_prompt(&self, game: &Game) -> ffb_model::prompts::AgentPrompt {
        ffb_model::prompts::AgentPrompt::SwarmingPlacement {
            team_id: self.team_id.clone().unwrap_or_default(),
            amount: self.allowance(game),
        }
    }

    pub(crate) fn leave(&mut self, game: &mut Game, placed_swarming_players: i32) {
        // Java: restore PRONE → RESERVE for all swarming-team players, then kickoff housekeeping.
        if let Some(ref team_id) = self.team_id.clone() {
            let team = if game.team_home.id == *team_id { &game.team_home } else { &game.team_away };
            let prone_ids: Vec<String> = team.players.iter()
                .filter(|p| game.field_model.player_state(&p.id).map(|s| s.base() == PS_PRONE).unwrap_or(false))
                .map(|p| p.id.clone())
                .collect();
            for pid in prone_ids {
                if let Some(state) = game.field_model.player_state(&pid) {
                    game.field_model.set_player_state(&pid, state.change_base(PS_RESERVE));
                }
            }
        }
        // Java leave (bb2020 :138-147): KICKOFF, refreshPlayersForTurnStart, clearTrackNumbers,
        // the side switch or the kicking swarmers. No hideDialog in Java's leave.
        game.set_turn_mode(TurnMode::Kickoff);
        let mechanic = crate::mechanic::game_mechanic_for(game.rules);
        UtilPlayer::refresh_players_for_turn_start(game, &mechanic.enhancements_to_remove_at_end_of_turn(), &mechanic.enhancements_to_remove_at_end_of_turn_when_not_setting_active());
        game.field_model.clear_track_numbers();

        if self.handle_receiving_team {
            game.home_playing = !game.home_playing;
        } else {
            // Java: gameState.setKickingSwarmers(placedSwarmingPlayers)
            game.kicking_swarmers = placed_swarming_players;
        }
    }

    pub(crate) fn swarming_team_id(&self, game: &Game) -> String {
        // Java: if handleReceivingTeam → receiving team; else → kicking team.
        if self.handle_receiving_team {
            if game.home_playing {
                game.team_away.id.clone()
            } else {
                game.team_home.id.clone()
            }
        } else {
            if game.home_playing {
                game.team_home.id.clone()
            } else {
                game.team_away.id.clone()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Java bb2020 SwarmingBehaviour :49-66 + leave :131-149: the submitted placement plays the
    /// DING; leaving (placement within the allowance) sets KICKOFF and does not hide the
    /// dialog (only bb2025 StepSwarming :194 does).
    #[test]
    fn the_end_of_the_placement_dings_and_leaves_the_dialog() {
        use ffb_model::enums::{Rules, TurnMode};
        let mut game = Game::new(ffb_model::model::team::Team::default(), ffb_model::model::team::Team::default(), Rules::Bb2020);
        game.turn_mode = TurnMode::Swarming;
        game.dialog_parameter = Some(ffb_model::dialog::dialog_parameter_factory::DialogParameter::SwarmingError(
            Default::default()));
        let mut state = crate::step::mixed::kickoff::step_swarming::StepSwarmingState::new();
        state.end_turn = true;
        state.allowed_amount = 3;
        state.team_id = Some(game.team_home.id.clone());
        let _ = state.execute_hook(&mut game, &mut GameRng::new(0), true);
        assert_eq!(game.step_sound, Some(ffb_model::model::SoundId::DING));
        assert_eq!(game.turn_mode, TurnMode::Kickoff);
        assert!(game.dialog_parameter.is_some());
    }

    /// NEVER_REACHED bb2020 dialog swarmingError. Java skillbehaviour/bb2020/SwarmingBehaviour.java
    /// :49-69: on the END_TURN of the swarming placement the active players of the team on the
    /// pitch are counted (:53-60); more than `state.allowedAmount` shows
    /// `DialogSwarmingErrorParameter(allowedAmount, placed)` (:62-64) and the step stays in
    /// TurnMode SWARMING, endTurn cleared (:51), no leave. After the coach takes a player back
    /// the next END_TURN is within the allowance and leaves (:67, :131-148): KICKOFF, the kicking
    /// swarmers recorded (:145).
    #[test]
    fn more_swarmers_than_allowed_show_the_swarming_error_dialog() {
        use ffb_model::dialog::dialog_id::DialogId;
        use ffb_model::dialog::dialog_parameter_factory::DialogParameter;
        use ffb_model::enums::{PlayerState, Rules, PS_STANDING};
        use ffb_model::model::player::Player;
        use ffb_model::model::team::Team;
        use ffb_model::prompts::AgentPrompt;
        use ffb_model::types::FieldCoordinate;
        use crate::step::framework::StepAction;
        let mut home = Team { id: "home".into(), ..Default::default() };
        for id in ["s1", "s2", "old"] {
            home.players.push(Player { id: id.into(), name: id.into(), ..Default::default() });
        }
        let away = Team { id: "away".into(), ..Default::default() };
        let mut game = Game::new(home, away, Rules::Bb2020);
        game.home_playing = true;
        game.turn_mode = TurnMode::Swarming;
        // Two swarmers placed (active); a player fielded before the swarm was deactivated (:96-99).
        for (id, y, active) in [("s1", 5, true), ("s2", 6, true), ("old", 7, false)] {
            game.field_model.set_player_coordinate(id, FieldCoordinate::new(8, y));
            game.field_model.set_player_state(id, PlayerState::new(PS_STANDING).change_active(active));
        }
        let mut state = crate::step::mixed::kickoff::step_swarming::StepSwarmingState::new();
        state.team_id = Some("home".into());
        state.allowed_amount = 1;
        state.end_turn = true;

        let out = state.execute_hook(&mut game, &mut GameRng::new(0), true);
        match &game.dialog_parameter {
            Some(DialogParameter::SwarmingError(p)) => assert_eq!((p.allowed, p.actual), (1, 2)),
            other => panic!("no swarmingError dialog: {other:?}"),
        }
        assert_eq!(game.dialog_id, Some(DialogId::SWARMING_ERROR));
        assert_eq!(out.action, StepAction::Continue);
        assert_eq!(out.prompt, Some(AgentPrompt::SwarmingPlacement { team_id: "home".into(), amount: 1 }));
        assert_eq!(game.turn_mode, TurnMode::Swarming);
        assert!(!state.end_turn);
        assert_eq!(game.kicking_swarmers, 0);

        // The coach takes s2 back to the reserve box and ends the placement again.
        game.field_model.set_player_coordinate("s2", FieldCoordinate::new(-1, 0));
        game.field_model.set_player_state("s2", PlayerState::new(PS_RESERVE));
        state.end_turn = true;
        let out = state.execute_hook(&mut game, &mut GameRng::new(0), true);
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(game.turn_mode, TurnMode::Kickoff);
        assert_eq!(game.kicking_swarmers, 1);
    }

    #[test]
    fn the_edition_registers_this_class() {
        let reg = crate::skill_behaviour::registry::registry_for(ffb_model::enums::Rules::Bb2020);
        let name = reg.get(SkillId::Swarming).expect("registered").get_step_modifiers()[0].type_name();
        assert!(name.contains("::bb2020::swarming_behaviour::"), "{name}");
    }
}
