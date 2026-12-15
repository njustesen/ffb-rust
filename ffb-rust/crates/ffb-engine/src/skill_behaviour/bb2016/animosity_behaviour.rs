/// 1:1 translation of com.fumbbl.ffb.server.skillbehaviour.bb2016.AnimosityBehaviour.
///
/// Structurally different from bb2020 / bb2025: an upfront branch for a player ALREADY suffering
/// Animosity this action (a HAND_OVER looks for a same-race adjacent target, a PASS checks the
/// catcher's race), `doRoll` from `hasSkill && race mismatch && same team` (bb2016 has no
/// `animosityExists`), and after a failure a team-wide search for a still-possible same-race
/// pass / hand-over before the failure label.
use crate::model::skill_behaviour::SkillBehaviour as SbContainer;
use crate::model::step_modifier::StepModifierTrait;
use crate::skill_behaviour::registry::SkillRegistry;
use crate::step::action::pass::step_animosity::StepAnimosityHookState;
use crate::step::framework::{StepId, StepOutcome, StepParameter};
use crate::step::util_server_re_roll::{ask_for_reroll_if_available_for, use_reroll};
use ffb_mechanics::mechanics::{is_skill_roll_successful, minimum_roll_animosity};
use ffb_model::enums::{ReRollSource, SkillId};
use ffb_model::events::GameEvent;
use ffb_model::model::game::Game;
use ffb_model::report::report_animosity_roll::ReportAnimosityRoll;
use ffb_model::util::rng::GameRng;
use ffb_mechanics::bb2016::pass_mechanic::PassMechanic as Bb2016PassMechanic;
use ffb_mechanics::pass_mechanic::PassMechanic as PassMechanicTrait;
use ffb_model::enums::PlayerAction;
use ffb_model::model::Player;
use ffb_model::types::FieldCoordinate;
use ffb_model::util::util_player::UtilPlayer;

pub struct AnimosityBehaviour;

impl AnimosityBehaviour {
    pub fn new() -> Self { Self }

    pub fn register_into(registry: &mut SkillRegistry) {
        let mut sb = SbContainer::new();
        sb.register_step_modifier(Box::new(AnimosityStepModifier));
        registry.register(SkillId::Animosity, sb);
    }
}

impl Default for AnimosityBehaviour {
    fn default() -> Self { Self::new() }
}

pub struct AnimosityStepModifier;

impl StepModifierTrait for AnimosityStepModifier {
    fn applies_to(&self, step_id: StepId) -> bool { step_id == StepId::Animosity }

    fn priority(&self) -> i32 { 0 }

    /// Java: AnimosityBehaviour.handleExecuteStepHook(StepAnimosity step, StepState state)
    fn handle_execute_step(&self, game: &mut Game, rng: &mut GameRng, step_state: &mut dyn std::any::Any) -> bool {
        let hs = step_state.downcast_mut::<StepAnimosityHookState>().expect("StepAnimosityHookState");
        let out = execute(hs, game, rng);
        hs.outcome = Some(out);
        false
    }
}

/// Java: `AnimosityBehaviour(bb2016).handleExecuteStepHook`.
fn execute(hs: &mut StepAnimosityHookState, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
    let thrower = game.thrower().cloned();
    let thrower_coordinate = thrower.as_ref().and_then(|t| game.field_model.player_coordinate(&t.id));
    let catcher = hs.catcher_id.as_deref().and_then(|id| game.player(id).cloned());

    if game.acting_player.suffering_animosity {
        if game.acting_player.player_action == Some(PlayerAction::HandOver) {
            // Java: findAdjacentBlockablePlayers(otherTeam, throwerCoordinate), any same race.
            let target_available = match (&thrower, thrower_coordinate) {
                (Some(t), Some(coord)) => {
                    let other_team = UtilPlayer::find_other_team(game, &t.id);
                    let targets = UtilPlayer::find_adjacent_blockable_players(game, other_team, coord);
                    targets.iter().any(|target_id| {
                        game.player(target_id)
                            .and_then(|tp| tp.race.as_deref())
                            .zip(t.race.as_deref())
                            .map(|(a, b)| a.eq_ignore_ascii_case(b))
                            .unwrap_or(false)
                    })
                }
                _ => false,
            };
            if target_available {
                StepOutcome::next()
            } else {
                StepOutcome::goto(&hs.goto_label_on_failure).publish(StepParameter::EndPlayerAction(true))
            }
        } else if let (Some(t), Some(c)) = (&thrower, &catcher) {
            let races_differ = match (t.race.as_deref(), c.race.as_deref()) {
                (Some(tr), Some(cr)) => !tr.eq_ignore_ascii_case(cr),
                _ => false,
            };
            if races_differ {
                game.pass_coordinate = None;
                game.field_model.range_ruler = None;
                StepOutcome::goto(&hs.goto_label_on_failure)
            } else {
                StepOutcome::next()
            }
        } else {
            StepOutcome::next()
        }
    } else {
        let re_rolled = hs.re_rolled_action.as_deref() == Some("ANIMOSITY");
        let mut do_roll = false;
        if re_rolled {
            if let Some(ref source_str) = hs.re_roll_source.clone() {
                let source = ReRollSource::new(source_str.as_str());
                let thrower_id = thrower.as_ref().map(|t| t.id.clone()).unwrap_or_default();
                if use_reroll(game, &source, &thrower_id, rng) {
                    do_roll = true;
                } else {
                    game.acting_player.suffering_animosity = true;
                }
            } else {
                game.acting_player.suffering_animosity = true;
            }
        } else if let (Some(t), Some(c)) = (&thrower, &catcher) {
            // Java: bb2016 never uses `SkillMechanic.animosityExists` (that mechanic hardcodes
            // `false` for bb2016) — it checks `hasSkill(Animosity) && race mismatch && same team`
            // directly.
            if let (Some(tr), Some(cr)) = (t.race.as_deref(), c.race.as_deref()) {
                let same_team = game.team_home.has_player(&t.id) == game.team_home.has_player(&c.id);
                do_roll = t.has_skill(SkillId::Animosity) && !tr.eq_ignore_ascii_case(cr) && same_team;
            }
        }

        if do_roll {
            let roll = rng.d6();
            let min_roll = minimum_roll_animosity();
            let successful = is_skill_roll_successful(roll, min_roll);
            let thrower_id = thrower.as_ref().map(|t| t.id.clone()).unwrap_or_default();
            // Java bb2016 AnimosityBehaviour :96 `actingPlayer.markSkillUsed(skill)` and :109
            // `ReportAnimosityRoll(actingPlayer.getPlayerId(), ...)`: the acting player, which a
            // Dump-Off's thrower is not (bc RED s1292054 in bb2025).
            let acting_id = game.acting_player.player_id.clone().unwrap_or_default();
            if !acting_id.is_empty() {
                crate::step::util_server_steps::mark_skill_used(game, &acting_id, SkillId::Animosity);
            }
            let event = GameEvent::AnimosityRoll { player_id: acting_id.clone(), roll, success: successful };

            // Java: `reRolled = (ANIMOSITY == getReRolledAction()) && (getReRollSource() != null)`
            // — evaluated with the fields as they stood at hook entry, i.e. BEFORE this call's own
            // ask_for_reroll_if_available offer mutates them for the next invocation.
            let reported_rerolled = re_rolled && hs.re_roll_source.is_some();
            // Java: `step.getResult().addReport(new ReportAnimosityRoll(actingPlayer.getPlayerId(),
            //         successful, roll, minimumRoll, reRolled, null))`
            game.report_list.add(ReportAnimosityRoll::new(
                Some(acting_id),
                successful,
                roll,
                min_roll,
                reported_rerolled,
                Vec::new(),
            ));

            if successful {
                game.acting_player.suffering_animosity = false;
            } else if !re_rolled {
                // Java :102-103: the PLAYER overload, for the thrower.
                let thrower_ref = (!thrower_id.is_empty()).then_some(thrower_id.as_str());
                if let Some(prompt) = ask_for_reroll_if_available_for(game, thrower_ref, "ANIMOSITY", min_roll, false) {
                    hs.re_rolled_action = Some("ANIMOSITY".into());
                    hs.re_roll_source = Some("TRR".into());
                    return StepOutcome::cont().with_event(event).with_prompt(prompt);
                }
                game.acting_player.suffering_animosity = true;
            } else {
                game.acting_player.suffering_animosity = true;
            }

            if game.acting_player.suffering_animosity {
                fail_bb2016_tail(hs, game, thrower_coordinate).with_event(event)
            } else {
                StepOutcome::next().with_event(event)
            }
        } else if game.acting_player.suffering_animosity {
            fail_bb2016_tail(hs, game, thrower_coordinate)
        } else {
            StepOutcome::next()
        }
    }
}

/// Java: bb2016 hook's shared tail — `if (actingPlayer.isSufferingAnimosity()) { ... }` team
/// search for a still-possible same-race animosity pass/hand-over target before the final
/// `GOTO_LABEL`. Only reachable from the roll branch (`state.doRoll` true or false), never from
/// the upfront "already suffering" branch (which has its own distinct target-search logic).
fn fail_bb2016_tail(hs: &mut StepAnimosityHookState, game: &mut Game, thrower_coordinate: Option<FieldCoordinate>) -> StepOutcome {
    let acting_id = game.acting_player.player_id.clone();
    let is_home = acting_id.as_deref().map(|id| game.team_home.has_player(id)).unwrap_or(false);
    let acting_race = acting_id.as_deref().and_then(|id| game.player(id)).and_then(|p| p.race.clone());
    let player_action = game.acting_player.player_action;
    let team_players: Vec<Player> =
        if is_home { game.team_home.players.clone() } else { game.team_away.players.clone() };

    let mechanic = Bb2016PassMechanic;
    let mut animosity_pass_possible = false;
    for player in &team_players {
        let player_state = game.field_model.player_state(&player.id);
        let has_tz = player_state.map(|s| s.has_tacklezones()).unwrap_or(false);
        // Java: `StringTool.isEqual(actingPlayer.getRace(), player.getRace())` — null-safe exact
        // equality (not case-insensitive, unlike the other race comparisons in this file).
        if has_tz && acting_race == player.race {
            let player_coordinate = game.field_model.player_coordinate(&player.id);
            let possible = match player_action {
                Some(PlayerAction::HandOver) => match (player_coordinate, thrower_coordinate) {
                    (Some(pc), Some(tc)) => pc.is_adjacent(tc),
                    _ => false,
                },
                Some(PlayerAction::Pass) => {
                    mechanic.find_passing_distance(game, thrower_coordinate, player_coordinate, false).is_some()
                }
                _ => false,
            };
            if possible {
                animosity_pass_possible = true;
                break;
            }
        }
    }

    if animosity_pass_possible {
        game.pass_coordinate = None;
        game.field_model.range_ruler = None;
    }
    StepOutcome::goto(&hs.goto_label_on_failure)
}

