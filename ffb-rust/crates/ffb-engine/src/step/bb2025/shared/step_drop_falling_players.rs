use ffb_model::enums::{ApothecaryMode, PlayerState, Rules, PS_FALLING, PS_HIT_ON_GROUND};
use ffb_model::enums::{CardEffect, ReRollSource};
use ffb_model::model::game::Game;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::option::game_option_id::{
    PILING_ON_ARMOR_ONLY, PILING_ON_INJURY_ONLY, PILING_ON_TO_KO_ON_DOUBLE,
    PILING_ON_USES_A_TEAM_REROLL,
};
use ffb_model::option::util_game_option::is_option_enabled;
use ffb_model::prompts::agent_prompt::AgentPrompt;
use ffb_model::report::report_piling_on::ReportPilingOn;
use ffb_model::report::report_weeping_dagger_roll::ReportWeepingDaggerRoll;
use ffb_model::types::FieldCoordinate;
use ffb_model::util::rng::GameRng;
use ffb_model::util::util_cards::UtilCards;
use crate::action::Action;
use crate::dice_interpreter::DiceInterpreter;
use crate::drop_player_context::{DropPlayerContext, SteadyFootingContext};
use crate::skill_behaviour::bb2025::saboteur_behaviour::StepDropFallingPlayersHookState;
use crate::skill_behaviour::dispatch;
use crate::injury::injuryType::injury_type_block::{BlockMode, InjuryTypeBlock};
use crate::injury::injuryType::injury_type_piling_on_armour::InjuryTypePilingOnArmour;
use crate::injury::injuryType::injury_type_piling_on_injury::InjuryTypePilingOnInjury;
use crate::injury::injuryType::injury_type_piling_on_knocked_out::InjuryTypePilingOnKnockedOut;
use crate::injury::InjuryResult;
use crate::step::framework::{Step, StepOutcome, StepParameter};
use crate::step::framework::StepId;
use crate::step::util_server_injury::{drop_player_rng, handle_injury, handle_injury_by_name};
use crate::step::util_server_re_roll::use_reroll;
use crate::util::util_server_re_roll::UtilServerReRoll;

/// Java: `PilingOnBehaviour.rollWeepingDagger` (bb2016/bb2020 skillbehaviour hooks).
fn roll_weeping_dagger(game: &mut Game, rng: &mut GameRng, source_id: &str, target_id: &str) -> bool {
    let minimum_roll = DiceInterpreter::minimum_roll_weeping_dagger();
    let roll = rng.d6();
    let successful = DiceInterpreter::is_skill_roll_successful(roll, minimum_roll);
    if successful {
        // Java `FieldModel.addCardEffect`: the effect plus its (empty) temporary-skill source.
        let _ = ffb_model::model::change::model_change_processor::java_add_card_effect(
            game, Some(target_id), Some(CardEffect::Poisoned));
    }
    game.report_list.add(ReportWeepingDaggerRoll::new(
        Some(source_id.to_string()), successful, roll, minimum_roll, false, vec![],
    ));
    successful
}

/// 1:1 translation of com.fumbbl.ffb.server.step.bb2025.shared.StepDropFallingPlayers.
///
/// Drops players in FALLING state after a block, performing an injury roll for each:
///
/// Defender path:
///   - If `HIT_ON_GROUND` → upgrade to `FALLING`.
///   - If `FALLING && isRooted` → clear rooted.
///   - If `FALLING` → `handleInjury` → publish `STEADY_FOOTING_CONTEXT(DropPlayerContext)`.
///   - If saboteur triggered defender → publish `DROP_PLAYER_CONTEXT` directly (bypass Steady Footing).
///   - If defender is own team and not already prone → publish `END_TURN(true)`.
///
/// Attacker path:
///   - If `FALLING && isRooted` → clear rooted.
///   - If `FALLING` → publish `END_TURN(true)` + `handleInjury` →
///     publish `STEADY_FOOTING_CONTEXT(InjuryResult)` (InjuryResult variant, not DropPlayer variant).
///   - If `fell_from_rush` → injury type `InjuryTypeDropGFI`; else `InjuryTypeBlock`.
///   - If saboteur triggered attacker → publish `DROP_PLAYER_CONTEXT` directly.
///
/// Saboteur paths: the flags come from the Saboteur hook (`skill_behaviour/bb2025/saboteur_behaviour.rs`).
/// The attacker path carries its drop as a `DeferredCommand` in the SteadyFootingContext.
pub struct StepDropFallingPlayers {
    /// Java: state.oldDefenderState
    pub old_defender_state: Option<PlayerState>,
    /// Java: state.injuryResultDefender — cached across sub-steps
    pub injury_result_defender: Option<Box<InjuryResult>>,
    /// Java: state.usingPilingOn (bb2016/bb2020 `PilingOnBehaviour` hook state) — None = not
    /// asked, Some = decided. Always None for BB2025 (no `PilingOn` skill/hook exists there).
    pub using_piling_on: Option<bool>,
    /// Java: local `success` flag from `PilingOnBehaviour.rollWeepingDagger` on the defender's
    /// initial (pre-PilingOn) injury — published as `StepParameter::DefenderPoisoned`.
    pub defender_poisoned: bool,
    /// Java: state.saboteurTriggeredAttacker
    pub saboteur_triggered_attacker: bool,
    /// Java: state.usingSaboteurAttacker (Boolean tristate)
    pub using_saboteur_attacker: Option<bool>,
    /// Java: state.saboteurTriggeredDefender
    pub saboteur_triggered_defender: bool,
    /// Java: state.usingSaboteurDefender (Boolean tristate)
    pub using_saboteur_defender: Option<bool>,
    /// Which side the outstanding Saboteur dialog asked (true = defender); routes the answer
    /// the way Java's `handleCommandHook` matches the command's player id.
    pub saboteur_dialog_defender: Option<bool>,
    /// Upstream `state.ballKnockedLoose` (n285 5a74e346f, §U1.5 STRIP_BALL_NO_SAFE_PAIR_OF_HANDS;
    /// StepDropFallingPlayers.java:68 at 1121): BALL_KNOCKED_LOSE, read but not consumed.
    pub ball_knocked_loose: bool,
}

impl StepDropFallingPlayers {
    pub fn new() -> Self {
        Self {
            old_defender_state: None,
            injury_result_defender: None,
            using_piling_on: None,
            defender_poisoned: false,
            saboteur_triggered_attacker: false,
            using_saboteur_attacker: None,
            saboteur_triggered_defender: false,
            using_saboteur_defender: None,
            saboteur_dialog_defender: None,
            ball_knocked_loose: false,
        }
    }
}

impl Default for StepDropFallingPlayers {
    fn default() -> Self { Self::new() }
}

impl Step for StepDropFallingPlayers {
    fn id(&self) -> StepId { StepId::DropFallingPlayers }

    /// Java `toJsonValue` (:223-234): INJURY_RESULT_DEFENDER when set, OLD_DEFENDER_STATE,
    /// SABOTEUR_TRIGGERED_DEFENDER, USING_SABOTEUR_DEFENDER, SABOTEUR_TRIGGERED_ATTACKER,
    /// USING_SABOTEUR_ATTACKER (the USING_ ones are Booleans, absent while null).
    fn json_fields(&self, rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        if let Some(result) = &self.injury_result_defender {
            obj.insert("injuryResultDefender".into(), result.to_json_value(rules));
        }
        obj.insert("oldDefenderState".into(), crate::step::step_json::player_state(self.old_defender_state));
        obj.insert("saboteurTriggeredDefender".into(), self.saboteur_triggered_defender.into());
        if let Some(using) = self.using_saboteur_defender {
            obj.insert("usingSaboteurDefender".into(), using.into());
        }
        obj.insert("saboteurTriggeredAttacker".into(), self.saboteur_triggered_attacker.into());
        if let Some(using) = self.using_saboteur_attacker {
            obj.insert("usingSaboteurAttacker".into(), using.into());
        }
        // Upstream :244 BALL_KNOCKED_LOOSE (n285); written only when set, so a 3.2.0 step's JSON
        // (which never has the key) is unchanged.
        if self.ball_knocked_loose {
            obj.insert("ballKnockedLoose".into(), true.into());
        }
    }

    /// Java `bb2025.shared.StepDropFallingPlayers.initFrom`: INJURY_RESULT_DEFENDER,
    /// OLD_DEFENDER_STATE, SABOTEUR_TRIGGERED_DEFENDER, USING_SABOTEUR_DEFENDER,
    /// SABOTEUR_TRIGGERED_ATTACKER, USING_SABOTEUR_ATTACKER — the inverse of `json_fields`.
    fn init_json_fields(&mut self, rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.injury_result_defender = obj.get("injuryResultDefender")
            .and_then(|v| crate::injury::InjuryResult::from_json(rules, v)).map(Into::into);
        self.old_defender_state = j.player_state("oldDefenderState");
        self.saboteur_triggered_defender = j.bool("saboteurTriggeredDefender");
        self.using_saboteur_defender = j.opt_bool("usingSaboteurDefender");
        self.saboteur_triggered_attacker = j.bool("saboteurTriggeredAttacker");
        self.using_saboteur_attacker = j.opt_bool("usingSaboteurAttacker");
        self.ball_knocked_loose = j.bool("ballKnockedLoose");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: CLIENT_USE_SKILL → handleSkillCommand → EXECUTE_STEP
        // (bb2016/bb2020 `PilingOnBehaviour.handleCommandHook`; never reached for BB2025 since
        // no `AgentPrompt::PilingOn` is ever emitted there.)
        // bb2025 `SaboteurBehaviour.handleCommandHook`: a canSabotageBlockerOnKnockdown answer
        // fills the tri-state of the side that was asked, then EXECUTE_STEP.
        if let Action::UseSkill { skill_id, use_skill } = action {
            if skill_id.properties().contains(&NamedProperties::CAN_SABOTAGE_BLOCKER_ON_KNOCKDOWN) {
                match self.saboteur_dialog_defender.take() {
                    Some(true) => self.using_saboteur_defender = Some(*use_skill),
                    Some(false) => self.using_saboteur_attacker = Some(*use_skill),
                    None => return StepOutcome::cont(),
                }
                return self.execute_step(game, rng);
            }
        }
        if let Action::UseSkill { use_skill, .. } = action {
            self.using_piling_on = Some(*use_skill);
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::OldDefenderState(v) => {
                self.old_defender_state = Some(*v);
                true
            }
            // Upstream :90-93 (n285): not consumed, Steady Footing still needs it. Only read
            // from STRIP_BALL_NO_SAFE_PAIR_OF_HANDS on.
            StepParameter::BallKnockedLoose(v) => {
                self.ball_knocked_loose = *v;
                true
            }
            _ => false,
        }
    }
}

impl StepDropFallingPlayers {
    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: if (getGameState().executeStepHooks(this, state)) return;
        // Runs SaboteurBehaviour::SaboteurStepModifier (BB2025 only; no-op on other
        // registries since Saboteur has no BB2016/BB2020 equivalent). The dialog-show
        // branches are headless no-ops (return false, never `true`), so this never
        // actually pauses the step here today — but it's what actually flips
        // saboteur_triggered_attacker/defender and rolls the Saboteur d6, which nothing
        // else in this file does.
        let mut hook_state = StepDropFallingPlayersHookState {
            old_defender_state: self.old_defender_state,
            saboteur_triggered_attacker: self.saboteur_triggered_attacker,
            using_saboteur_attacker: self.using_saboteur_attacker,
            saboteur_triggered_defender: self.saboteur_triggered_defender,
            using_saboteur_defender: self.using_saboteur_defender,
            dialog: None,
        };
        let hooked = dispatch::execute_step_hooks(game, rng, StepId::DropFallingPlayers, &mut hook_state);
        self.saboteur_triggered_attacker = hook_state.saboteur_triggered_attacker;
        self.using_saboteur_attacker = hook_state.using_saboteur_attacker;
        self.saboteur_triggered_defender = hook_state.saboteur_triggered_defender;
        self.using_saboteur_defender = hook_state.using_saboteur_defender;
        if hooked {
            if let Some((player_id, skill, defender)) = hook_state.dialog {
                self.saboteur_dialog_defender = Some(defender);
                return StepOutcome::cont().with_prompt(ffb_model::prompts::AgentPrompt::SkillUse {
                    player_id,
                    skill_id: skill as u16,
                    skill_name: format!("{:?}", skill),
                });
            }
            return StepOutcome::cont();
        }

        let attacker_id = game.acting_player.player_id.clone().unwrap_or_default();
        let defender_id = game.defender_id.clone().unwrap_or_default();

        // ── Defender fall ──────────────────────────────────────────────────────

        let mut defender_state = game.field_model.player_state(&defender_id);
        let defender_coord_opt = game.field_model.player_coordinate(&defender_id);
        let defender_coord = defender_coord_opt.unwrap_or(FieldCoordinate::new(0, 0));

        // Java :127-129: if (FALLING && isRooted) changeRooted(false) -- on the LOCAL state only;
        // the field keeps the bit until the drop (FUMBBL 1964641).
        if let Some(s) = defender_state {
            if s.base() == PS_FALLING && s.is_rooted() {
                defender_state = Some(s.change_rooted(false));
            }
        }
        // Java: `if (defenderState.getBase() == HIT_ON_GROUND) defenderState =
        // defenderState.changeBase(FALLING);` — a LOCAL variable only; the field keeps
        // HIT_ON_GROUND, so StepSteadyFooting later sees it and skips the Steady Footing dialog
        // (a Ball & Chain blocking an already-prone player). Rust wrote FALLING back to the field
        // and offered Steady Footing Java never offers (star tier: Fungus the Loon, bretonnian vs
        // skaven bb2025 seed 1).
        if let Some(s) = defender_state {
            if s.base() == PS_HIT_ON_GROUND {
                defender_state = Some(s.change_base(PS_FALLING));
            }
        }

        let defender_is_falling = defender_state.map(|s| s.base() == PS_FALLING).unwrap_or(false);

        // (Piling On -- BB2016 / BB2020 -- is `step/action/block/step_drop_falling_players.rs`,
        // Java's `action.block.StepDropFallingPlayers` with the PilingOnBehaviour hooks.)
        // Java :133: `FALLING && defenderCoordinate != null` -- a target pushed into the crowd is
        // off the field (StepPushback `fieldModel.remove`) and gets no block injury here.
        if defender_is_falling && defender_coord_opt.is_some() && self.injury_result_defender.is_none() {
            // Java: pick injuryType based on oldDefenderState
            // Java :139-142, Ball and Chain + Violent Innovator: grantsSpp = attacker has movesRandomly
            // && grantsSppFromSpecialActionsCas && the defender is on the other team.
            let grants_spp = game.acting_player.player_id.as_deref()
                .and_then(|aid| game.player(aid).map(|a| (aid, a)))
                .map(|(aid, a)| {
                    a.has_skill_property_in(game.rules, NamedProperties::MOVES_RANDOMLY)
                        && a.has_skill_property_in(game.rules, NamedProperties::GRANTS_SPP_FROM_SPECIAL_ACTIONS_CAS)
                        && game.team_home.player(aid).is_some() != game.team_home.player(&defender_id).is_some()
                })
                .unwrap_or(false);
            let injury_type_name = match self.old_defender_state {
                Some(s) if s.is_stunned() => {
                    if grants_spp { "InjuryTypeBlockStunnedForSpp" } else { "InjuryTypeBlockStunned" }
                }
                Some(s) if s.is_prone_or_stunned() => {
                    if grants_spp { "InjuryTypeBlockProneForSpp" } else { "InjuryTypeBlockProne" }
                }
                // Java: `new InjuryTypeBlock(InjuryTypeBlock.Mode.REGULAR, false)`.
                _ => "InjuryTypeBlockNoAttackerChainsaw",
            };
            // Saboteur overrides (flags set by the Saboteur hook)
            let injury_type_name = if self.saboteur_triggered_defender { "InjuryTypeSaboteur" }
                else if self.saboteur_triggered_attacker { "InjuryTypeSabotaged" }
                else { injury_type_name };

            let result = handle_injury_by_name(
                game, rng, injury_type_name,
                Some(&attacker_id.clone()), &defender_id,
                defender_coord, None, None, ApothecaryMode::Defender,
            );
            self.injury_result_defender = Some(Box::new(result));
        }

        let mut out = StepOutcome::next();

        // Java: droppedOwnTeam = FALLING && defender.team == attacker.team
        //                         && oldDefenderState != null && !oldDefenderState.isProneOrStunned()
        let attacker_team_id = game.player_team_id(&attacker_id).map(|s| s.to_owned());
        let defender_team_id = game.player_team_id(&defender_id).map(|s| s.to_owned());
        let dropped_own_team = defender_is_falling
            && attacker_team_id.is_some()
            && attacker_team_id == defender_team_id
            && self.old_defender_state.is_some()
            && !self.old_defender_state.map(|s| s.is_prone_or_stunned()).unwrap_or(false);

        if let Some(ref injury_result) = self.injury_result_defender {
            let dpc = DropPlayerContext {
                injury_result: Some(injury_result.clone()),
                end_turn: dropped_own_team,
                // STRIP_BALL_NO_SAFE_PAIR_OF_HANDS (n285 5a74e346f, master 10-27;
                // StepDropFallingPlayers.java:176-177 at 1121): a ball stripped during the pushback
                // bounces, Safe Pair of Hands does not apply. 3.2.0 :168 `true`.
                eligible_for_safe_pair_of_hands: !(self.ball_knocked_loose && game.server_revision
                    .is_on(ffb_model::model::server_revision::sw::STRIP_BALL_NO_SAFE_PAIR_OF_HANDS)),
                label: None,
                player_id: if defender_id.is_empty() { None } else { Some(defender_id.clone()) },
                apothecary_mode: Some(ApothecaryMode::Defender),
                requires_armour_break: false,
                ..DropPlayerContext::new()
            };

            if self.saboteur_triggered_defender {
                // Bypass Steady Footing — publish DROP_PLAYER_CONTEXT + INJURY_RESULT directly
                out = out.publish(StepParameter::DropPlayerContext(Box::new(dpc)));
                out = out.publish(StepParameter::InjuryResult(injury_result.clone()));
            } else {
                let ctx = SteadyFootingContext::from_drop_player(dpc);
                out = out.publish(StepParameter::SteadyFootingContext(Box::new(ctx)));
            }
        } else if dropped_own_team && !self.saboteur_triggered_defender && !self.saboteur_triggered_attacker {
            out = out.publish(StepParameter::EndTurn(true));
        }

        // ── Attacker fall ──────────────────────────────────────────────────────

        let mut attacker_state = game.field_model.player_state(&attacker_id);
        let attacker_coord_opt = game.field_model.player_coordinate(&attacker_id);
        let attacker_coord = attacker_coord_opt.unwrap_or(FieldCoordinate::new(0, 0));

        // Java :124-126: if (FALLING && isRooted) changeRooted(false) -- on the LOCAL state only;
        // the field keeps the bit until the deferred drop runs (FUMBBL 1964641).
        if let Some(s) = attacker_state {
            if s.base() == PS_FALLING && s.is_rooted() {
                attacker_state = Some(s.change_rooted(false));
            }
        }

        // Java :185: `FALLING && attackerCoordinate != null`.
        let attacker_is_falling = attacker_state.map(|s| s.base() == PS_FALLING).unwrap_or(false)
            && attacker_coord_opt.is_some();

        if attacker_is_falling {
            if !(self.saboteur_triggered_defender || self.saboteur_triggered_attacker) {
                out = out.publish(StepParameter::EndTurn(true));
            }

            let fell_from_rush = game.acting_player.fell_from_rush;

            let injury_result_attacker = {
                let injury_type_attacker = if fell_from_rush {
                    "InjuryTypeDropGFI"
                } else if self.saboteur_triggered_attacker {
                    "InjuryTypeSaboteur"
                } else if self.saboteur_triggered_defender {
                    "InjuryTypeSabotaged"
                } else if game.server_revision
                    .is_on(ffb_model::model::server_revision::sw::BLOCK_FALL_NO_DEFENDER_CHAINSAW) {
                    // §U1.5 BLOCK_FALL_NO_DEFENDER_CHAINSAW (upstream 6cdddc1c0, master 09-04):
                    // 0909 bb2025 `StepDropFallingPlayers.java:196` `new InjuryTypeBlock(REGULAR,
                    // false)`, the Chainsaw defender's armour modifier is not applied.
                    "InjuryTypeBlockNoAttackerChainsaw"
                } else {
                    // 3.2.0 :196 `new InjuryTypeBlock()` (allowAttackerChainsaw true).
                    "InjuryTypeBlock"
                };
                // Java: defender passed as attacker of the injury (punching back)
                handle_injury_by_name(
                    game, rng, injury_type_attacker,
                    Some(&defender_id),
                    &attacker_id,
                    attacker_coord, None, None, ApothecaryMode::Attacker,
                )
            };

            if self.saboteur_triggered_attacker {
                let dpc = DropPlayerContext {
                    injury_result: Some(Box::new(injury_result_attacker.clone())),
                    end_turn: false,
                    eligible_for_safe_pair_of_hands: false,
                    label: None,
                    player_id: if attacker_id.is_empty() { None } else { Some(attacker_id.clone()) },
                    apothecary_mode: Some(ApothecaryMode::Attacker),
                    requires_armour_break: false,
                    ..DropPlayerContext::new()
                };
                out = out.publish(StepParameter::DropPlayerContext(Box::new(dpc)));
                out = out.publish(StepParameter::InjuryResult(Box::new(injury_result_attacker)));
            } else {
                // Java: new SteadyFootingContext(injuryResultAttacker, deferredCommands) where
                // deferredCommands holds a DropPlayerCommand(attacker, ATTACKER, true) for the normal
                // (non-fell-from-rush) block fall. The drop is DEFERRED and executed later by
                // StepSteadyFooting.fail (which now has rng), so a Ball & Chain attacker rolls its
                // InjuryTypeBallAndChain there — applying drop_player directly here (rng-less) skipped
                // that roll (goblin seed 2 i=16: the away Fanatic blitzes, Skull → its chain injury was
                // never rolled → 2-die desync).
                if game.rules == ffb_model::enums::Rules::Bb2025
                    && game.server_revision.is_on(ffb_model::model::server_revision::sw::DWARFEN_GRIT)
                {
                    // §U1.5 DWARFEN_GRIT, n130 (upstream 47cdda727, PR #273; 0909
                    // StepDropFallingPlayers.java:212-216): `new SteadyFootingContext(new
                    // DropPlayerContext(injuryResultAttacker, actingPlayer.getPlayerId(), ATTACKER,
                    // true), deferredCommands)`, for the Block / BlitzBlock generators' new
                    // HANDLE_DROP_PLAYER_CONTEXT. deferredCommands is empty after a fall from rush
                    // (:191-194). 3.2.0 StepDropFallingPlayers.java:213-214 is the branch below.
                    let mut cmds: Vec<std::sync::Arc<dyn crate::step::framework::DeferredCommand>> = Vec::new();
                    if !fell_from_rush {
                        cmds.push(std::sync::Arc::new(crate::step::bb2025::command::drop_player_command::DropPlayerCommand::new(
                            attacker_id.clone(), ApothecaryMode::Attacker, true)));
                    }
                    let mut dpc = crate::drop_player_context::DropPlayerContext::with_injury(
                        injury_result_attacker, attacker_id.clone(), ApothecaryMode::Attacker, false);
                    dpc.already_dropped = true;
                    let ctx = SteadyFootingContext::from_drop_player_with_commands(dpc, cmds);
                    out = out.publish(StepParameter::SteadyFootingContext(Box::new(ctx)));
                } else if !fell_from_rush {
                    let cmd: std::sync::Arc<dyn crate::step::framework::DeferredCommand> =
                        std::sync::Arc::new(crate::step::bb2025::command::drop_player_command::DropPlayerCommand::new(
                            attacker_id.clone(), ApothecaryMode::Attacker, true));
                    let ctx = SteadyFootingContext::from_injury_result_with_commands(
                        injury_result_attacker, vec![cmd]);
                    out = out.publish(StepParameter::SteadyFootingContext(Box::new(ctx)));
                } else {
                    let ctx = SteadyFootingContext::from_injury_result(injury_result_attacker);
                    out = out.publish(StepParameter::SteadyFootingContext(Box::new(ctx)));
                }
            }
        }

        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::{StepAction, StepParameter};
    use ffb_model::enums::{PlayerState, PS_FALLING, PS_HIT_ON_GROUND, PS_STANDING, PS_STUNNED, Rules};
    use ffb_model::model::player::Player;
    use ffb_model::enums::{PlayerType, PlayerGender};
    use ffb_model::types::FieldCoordinate;

    fn make_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        Game::new(home, away, Rules::Bb2025)
    }

    fn make_game_with_rules(rules: Rules) -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        Game::new(home, away, rules)
    }

    fn add_player(game: &mut Game, team: &str, id: &str, coord: FieldCoordinate, state_base: u32) {
        let p = Player {
            id: id.into(), name: id.into(), nr: 1, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        };
        if team == "home" { game.team_home.players.push(p); }
        else { game.team_away.players.push(p); }
        game.field_model.set_player_coordinate(id, coord);
        game.field_model.set_player_state(id, PlayerState::new(state_base));
    }

    #[test]
    fn start_no_players_returns_next() {
        let mut game = make_game();
        let mut step = StepDropFallingPlayers::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn old_defender_state_parameter_accepted() {
        let mut step = StepDropFallingPlayers::default();
        let state = PlayerState::new(PS_STUNNED);
        assert!(step.set_parameter(&StepParameter::OldDefenderState(state)));
        assert_eq!(step.old_defender_state, Some(state));
    }

    /// n285 (5a74e346f): a defender whose ball was stripped during the pushback is not eligible
    /// for Safe Pair of Hands from STRIP_BALL_NO_SAFE_PAIR_OF_HANDS on
    /// (StepDropFallingPlayers.java:176-177 at 1121); 3.2.0 :168 always is.
    #[test]
    fn a_stripped_ball_leaves_no_safe_pair_of_hands_from_the_switch_on() {
        use crate::drop_player_context::SteadyFootingInner;
        use ffb_model::model::server_revision::ServerRevision;
        for (rev, loose, eligible) in [("base", true, true), ("0909", true, true), ("1121", true, false), ("1121", false, true)] {
            let mut game = make_game();
            game.server_revision = ServerRevision::at(rev).unwrap();
            add_player(&mut game, "home", "atk", FieldCoordinate::new(5, 5), PS_STANDING);
            add_player(&mut game, "away", "def", FieldCoordinate::new(6, 5), PS_FALLING);
            game.acting_player.player_id = Some("atk".into());
            game.defender_id = Some("def".into());
            let mut step = StepDropFallingPlayers::new();
            assert!(step.set_parameter(&StepParameter::BallKnockedLoose(loose)));
            assert!(!step.consumes_parameter(&StepParameter::BallKnockedLoose(loose)), "not consumed");
            let out = step.start(&mut game, &mut GameRng::new(0));
            let dpc = out.published.iter().find_map(|p| match p {
                StepParameter::SteadyFootingContext(c) => match &c.inner {
                    SteadyFootingInner::DropPlayer(d) => Some(d.clone()),
                    _ => None,
                },
                _ => None,
            }).expect("the defender's drop context");
            assert_eq!(dpc.eligible_for_safe_pair_of_hands, eligible, "{rev} {loose}");
        }
    }

    /// §U1.5 DWARFEN_GRIT, n130 (upstream 47cdda727): 0909 StepDropFallingPlayers.java:212-216
    /// wraps a falling attacker's injury in `new DropPlayerContext(injuryResultAttacker,
    /// actingPlayerId, ATTACKER, true)` with the deferred DropPlayerCommand; 3.2.0 :213-214 publishes
    /// the bare injury result with the command.
    #[test]
    fn a_falling_attacker_is_a_drop_player_context_from_the_switch_on() {
        use ffb_model::model::server_revision::ServerRevision;
        for (rev, dpc_route) in [(ServerRevision::base(), false), (ServerRevision::at("0909").unwrap(), true)] {
            let mut game = make_game();
            game.server_revision = rev;
            add_player(&mut game, "home", "atk", FieldCoordinate::new(5, 5), PS_FALLING);
            add_player(&mut game, "away", "def", FieldCoordinate::new(6, 5), PS_STANDING);
            game.acting_player.player_id = Some("atk".into());
            game.defender_id = Some("def".into());
            let mut step = StepDropFallingPlayers::new();
            let out = step.start(&mut game, &mut GameRng::new(0));
            let ctx = out.published.iter().find_map(|p| match p {
                StepParameter::SteadyFootingContext(c) => Some(c.clone()),
                _ => None,
            }).expect("the attacker's context");
            assert_eq!(ctx.deferred_commands.len(), 1, "the DropPlayerCommand");
            match ctx.drop_player_context() {
                Some(dpc) => {
                    assert!(dpc_route);
                    assert_eq!(dpc.player_id.as_deref(), Some("atk"));
                    assert_eq!(dpc.apothecary_mode, Some(ApothecaryMode::Attacker));
                    assert!(dpc.already_dropped && !dpc.end_turn && !dpc.eligible_for_safe_pair_of_hands);
                }
                None => {
                    assert!(!dpc_route);
                    assert!(ctx.injury_result().is_some());
                }
            }
        }
    }

    #[test]
    fn unknown_parameter_rejected() {
        let mut step = StepDropFallingPlayers::default();
        assert!(!step.set_parameter(&StepParameter::EndTurn(true)));
    }

    #[test]
    fn defender_falling_publishes_steady_footing_context() {
        let mut game = make_game();
        let coord = FieldCoordinate::new(5, 5);
        add_player(&mut game, "home", "atk", coord, PS_STANDING);
        add_player(&mut game, "away", "def", coord, PS_FALLING);
        game.acting_player.player_id = Some("atk".into());
        game.defender_id = Some("def".into());

        let mut step = StepDropFallingPlayers::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::SteadyFootingContext(_))),
            "expected SteadyFootingContext for falling defender");
    }

    /// Java StepDropFallingPlayers:139-146: a Ball & Chain attacker with Violent Innovator
    /// (movesRandomly + grantsSppFromSpecialActionsCas) hitting an opposing prone player uses
    /// InjuryTypeBlockProneForSpp.
    #[test]
    fn ball_and_chain_violent_innovator_hits_for_spp() {
        use ffb_model::model::skill_def::SkillWithValue;
        let mut game = make_game();
        let coord = FieldCoordinate::new(5, 5);
        add_player(&mut game, "home", "atk", coord, PS_STANDING);
        game.team_home.players[0].starting_skills = vec![
            SkillWithValue::new(ffb_model::enums::SkillId::BallAndChain),
            SkillWithValue::new(ffb_model::enums::SkillId::ViolentInnovator),
        ];
        add_player(&mut game, "away", "def", coord, PS_FALLING);
        game.acting_player.player_id = Some("atk".into());
        game.defender_id = Some("def".into());
        let mut step = StepDropFallingPlayers::new();
        step.old_defender_state = Some(PlayerState::new(ffb_model::enums::PS_PRONE));
        let out = step.start(&mut game, &mut GameRng::new(0));
        let name = out.published.iter().find_map(|p| match p {
            StepParameter::SteadyFootingContext(c) => c.drop_player_context()
                .and_then(|d| d.injury_result.as_ref())
                .and_then(|r| r.injury_context().injury_type_name.clone()),
            _ => None,
        });
        assert_eq!(name.as_deref(), Some("BlockProneForSpp"));
    }

    #[test]
    fn defender_hit_on_ground_upgraded_to_falling() {
        let mut game = make_game();
        let coord = FieldCoordinate::new(5, 5);
        add_player(&mut game, "home", "atk", coord, PS_STANDING);
        add_player(&mut game, "away", "def", coord, PS_HIT_ON_GROUND);
        game.acting_player.player_id = Some("atk".into());
        game.defender_id = Some("def".into());

        let mut step = StepDropFallingPlayers::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        // HIT_ON_GROUND is upgraded → injury is performed → STEADY_FOOTING_CONTEXT published
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::SteadyFootingContext(_))));
        // ...but only locally: Java leaves the FIELD state HIT_ON_GROUND, which is what makes
        // StepSteadyFooting skip its dialog.
        assert_eq!(game.field_model.player_state("def").map(|s| s.base()), Some(PS_HIT_ON_GROUND));
    }

    /// Java StepDropFallingPlayers :124-129: `changeRooted(false)` is applied to the LOCAL
    /// attackerState / defenderState only; the field keeps the rooted bit until the drop
    /// (UtilServerInjury.dropPlayer :345-347) runs. A rooted Take Root treeman knocked down by its
    /// own block stays rooted on the field while the defender's apothecary is asked (FUMBBL
    /// 1964641 cmd 47).
    #[test]
    fn a_falling_players_rooted_bit_stays_on_the_field() {
        let mut game = make_game();
        add_player(&mut game, "home", "atk", FieldCoordinate::new(5, 5), PS_FALLING);
        add_player(&mut game, "away", "def", FieldCoordinate::new(6, 5), PS_FALLING);
        for id in ["atk", "def"] {
            let s = game.field_model.player_state(id).unwrap().change_rooted(true);
            game.field_model.set_player_state(id, s);
        }
        game.acting_player.player_id = Some("atk".into());
        game.defender_id = Some("def".into());
        let mut step = StepDropFallingPlayers::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.field_model.player_state("atk").unwrap().is_rooted());
        assert!(game.field_model.player_state("def").unwrap().is_rooted());
    }

    #[test]
    fn attacker_falling_publishes_steady_footing_context_and_end_turn() {
        let mut game = make_game();
        let coord = FieldCoordinate::new(5, 5);
        add_player(&mut game, "home", "atk", coord, PS_FALLING);
        add_player(&mut game, "away", "def", coord, PS_STANDING);
        game.acting_player.player_id = Some("atk".into());
        game.defender_id = Some("def".into());

        let mut step = StepDropFallingPlayers::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::SteadyFootingContext(_))),
            "expected SteadyFootingContext for falling attacker");
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::EndTurn(true))),
            "expected END_TURN for falling attacker");
    }

    /// §U1.5 BLOCK_FALL_NO_DEFENDER_CHAINSAW. An attacker knocked down by his own block against a
    /// Chainsaw defender: 3.2.0 bb2025 `StepDropFallingPlayers.java:196` `new InjuryTypeBlock()`
    /// lets the defender's Chainsaw modify the armour roll; 0909 `:196` (upstream 6cdddc1c0)
    /// `new InjuryTypeBlock(REGULAR, false)` does not.
    #[test]
    fn a_failed_block_on_a_chainsaw_player_gets_no_chainsaw_modifier_from_the_switch_on() {
        use ffb_model::model::server_revision::ServerRevision;
        use ffb_model::model::skill_def::SkillWithValue;
        for (rev, chainsaw) in [(ServerRevision::base(), true), (ServerRevision::at("0909").unwrap(), false)] {
            let mut game = make_game();
            game.server_revision = rev;
            add_player(&mut game, "home", "atk", FieldCoordinate::new(5, 5), PS_FALLING);
            add_player(&mut game, "away", "def", FieldCoordinate::new(6, 5), PS_STANDING);
            game.team_away.players[0].starting_skills = vec![SkillWithValue::new(ffb_model::enums::SkillId::Chainsaw)];
            game.acting_player.player_id = Some("atk".into());
            game.defender_id = Some("def".into());
            let mut step = StepDropFallingPlayers::new();
            let out = step.start(&mut game, &mut GameRng::new(0));
            let mods = out.published.iter().find_map(|p| match p {
                StepParameter::SteadyFootingContext(c) => c.injury_result()
                    .or_else(|| c.drop_player_context().and_then(|d| d.injury_result.as_deref()))
                    .map(|r| format!("{:?}", r.injury_context().armor_modifiers)),
                _ => None,
            }).expect("the attacker's injury result");
            assert_eq!(mods.contains("Chainsaw"), chainsaw, "{rev:?}: {mods}");
        }
    }

    #[test]
    fn bb2025_falling_attacker_defers_drop_command() {
        // bb2025: a knocked-down attacker's drop is DEFERRED via a DropPlayerCommand in the published
        // SteadyFootingContext (1:1 with Java); StepSteadyFooting.fail executes it (with rng, so a Ball
        // & Chain attacker rolls its InjuryTypeBallAndChain there). The drop + ball scatter therefore
        // happen when the command runs, not inline here. Verify the context carries exactly one
        // deferred command, then run that command and confirm it drops the ball-carrier (ball scatters).
        let mut game = make_game();
        let coord = FieldCoordinate::new(5, 5);
        add_player(&mut game, "home", "atk", coord, PS_FALLING);
        add_player(&mut game, "away", "def", FieldCoordinate::new(6, 5), PS_STANDING);
        game.acting_player.player_id = Some("atk".into());
        game.defender_id = Some("def".into());
        game.field_model.ball_coordinate = Some(coord);
        game.field_model.ball_in_play = true;
        let mut step = StepDropFallingPlayers::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        // The drop is deferred (not inline), so the ball is not yet moving.
        assert!(!game.field_model.ball_moving, "attacker drop is deferred — ball must not move inline");
        let ctx = out.published.iter().find_map(|p| match p {
            StepParameter::SteadyFootingContext(c) => Some(c.clone()),
            _ => None,
        }).expect("a SteadyFootingContext must be published for the falling attacker");
        assert_eq!(ctx.deferred_commands.len(), 1, "attacker drop must be a single deferred command");
        // Executing the deferred command performs the drop → ball-carrier drops → ball scatters.
        let _ = ctx.execute_deferred_commands(&mut game, &mut GameRng::new(0));
        assert!(game.field_model.ball_moving, "executing the deferred drop must set the carried ball moving");
    }

    /// Java bb2025 StepDropFallingPlayers :133 (`defenderCoordinate != null`) and :185
    /// (`attackerCoordinate != null`): a FALLING player off the field (a multiple-block target
    /// pushed into the crowd, bb2025 StepPushback `fieldModel.remove`) gets no block injury.
    #[test]
    fn a_falling_player_off_the_field_gets_no_block_injury() {
        let mut game = make_game();
        add_player(&mut game, "home", "atk", FieldCoordinate::new(5, 5), PS_FALLING);
        add_player(&mut game, "away", "def", FieldCoordinate::new(6, 5), PS_FALLING);
        game.field_model.remove_player_coordinate("def");
        game.field_model.remove_player_coordinate("atk");
        game.acting_player.player_id = Some("atk".into());
        game.defender_id = Some("def".into());
        let mut rng = GameRng::new(7);
        let mut step = StepDropFallingPlayers::new();
        let out = step.start(&mut game, &mut rng);
        assert_eq!(out.action, StepAction::NextStep);
        assert!(step.injury_result_defender.is_none());
        assert!(out.published.is_empty(), "got {:?}", out.published);
        assert_eq!(rng.call_count, 0, "no dice consumed");
    }

    #[test]
    fn no_players_falling_no_parameters_published() {
        let mut game = make_game();
        let coord = FieldCoordinate::new(5, 5);
        add_player(&mut game, "home", "atk", coord, PS_STANDING);
        add_player(&mut game, "away", "def", coord, PS_STANDING);
        game.acting_player.player_id = Some("atk".into());
        game.defender_id = Some("def".into());

        let mut step = StepDropFallingPlayers::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(out.published.is_empty(), "expected no parameters published");
    }

    #[test]
    fn saboteur_defender_bypasses_steady_footing() {
        let mut game = make_game();
        let coord = FieldCoordinate::new(5, 5);
        add_player(&mut game, "home", "atk", coord, PS_STANDING);
        add_player(&mut game, "away", "def", coord, PS_FALLING);
        game.acting_player.player_id = Some("atk".into());
        game.defender_id = Some("def".into());

        let mut step = StepDropFallingPlayers::new();
        step.saboteur_triggered_defender = true;
        let out = step.start(&mut game, &mut GameRng::new(0));
        // Should publish DROP_PLAYER_CONTEXT + INJURY_RESULT, NOT STEADY_FOOTING_CONTEXT
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::DropPlayerContext(_))));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::InjuryResult(_))));
        assert!(!out.published.iter().any(|p| matches!(p, StepParameter::SteadyFootingContext(_))));
    }

    // ── Saboteur hook wiring (BB2025 only) ───────────────────────────────────────────

    fn add_saboteur(game: &mut Game, team: &str, player_id: &str) {
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::enums::SkillId;
        let player = if team == "home" { game.team_home.player_mut(player_id) }
            else { game.team_away.player_mut(player_id) };
        if let Some(p) = player {
            p.extra_skills.push(SkillWithValue::new(SkillId::Saboteur));
        }
    }

    #[test]
    fn saboteur_hook_actually_runs_and_flips_defender_falling() {
        // Before this step called dispatch::execute_step_hooks at all, self.saboteur_
        // triggered_attacker/using_saboteur_attacker were dead fields — always their
        // constructor defaults — since nothing ever invoked SaboteurStepModifier. With
        // the hook wired, an attacker who is FALLING with Saboteur and the "using" answer
        // pre-set to Some(true) should roll (deterministic seed chosen for a >=4 result)
        // and (on success) push the previously-standing defender into FALLING too.
        let mut found = false;
        for seed in 0u64..100 {
            let mut game = make_game_with_rules(Rules::Bb2025);
            let coord = FieldCoordinate::new(5, 5);
            add_player(&mut game, "home", "atk", coord, PS_FALLING);
            add_player(&mut game, "away", "def", coord, PS_STANDING);
            add_saboteur(&mut game, "home", "atk");
            game.acting_player.player_id = Some("atk".into());
            game.acting_player.player_action = Some(ffb_model::enums::PlayerAction::Block);
            game.defender_id = Some("def".into());

            let mut step = StepDropFallingPlayers::new();
            step.using_saboteur_attacker = Some(true);
            step.start(&mut game, &mut GameRng::new(seed));

            if step.saboteur_triggered_attacker {
                assert_eq!(
                    game.field_model.player_state("def").unwrap().base(),
                    PS_FALLING,
                    "successful attacker Saboteur roll should push the defender to FALLING"
                );
                assert!(game.report_list.has_report(ffb_model::report::ReportId::SABOTEUR_ROLL));
                found = true;
                break;
            }
        }
        assert!(found, "should find a seed where the wired Saboteur hook actually rolls >= 4");
    }

    // ── PilingOn (BB2016/BB2020 only) — Phase ABI ────────────────────────────────────

    fn add_piling_on_skill(game: &mut Game, player_id: &str) {
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::enums::SkillId;
        if let Some(p) = game.team_home.player_mut(player_id) {
            p.extra_skills.push(SkillWithValue::new(SkillId::PilingOn));
        }
    }

    #[test]
    fn bb2025_piling_on_never_offered_even_with_skill_present() {
        // BB2025 has no PilingOn model in Java; the gate must hold even if a player
        // somehow carries the skill (defense in depth beyond data-driven exclusion).
        let mut game = make_game_with_rules(Rules::Bb2025);
        add_player(&mut game, "home", "atk", FieldCoordinate::new(5, 5), PS_STANDING);
        add_player(&mut game, "away", "def", FieldCoordinate::new(6, 5), PS_FALLING);
        add_piling_on_skill(&mut game, "atk");
        game.acting_player.player_id = Some("atk".into());
        game.defender_id = Some("def".into());

        let mut step = StepDropFallingPlayers::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep, "BB2025 must never offer the PilingOn dialog");
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::SteadyFootingContext(_))));
    }
}
