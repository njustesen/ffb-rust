/// 1:1 translation of `com.fumbbl.ffb.server.step.mixed.special.StepEndBomb`.
///
/// Final step of the bomb sequence (mixed, BB2020 + BB2025).
///
/// More complex than the BB2016 version: handles PassState, the
/// `throwTwoBombs` / `canUseThrowBombActionTwice` skill, `allowMoveAfterBomb`,
/// and the AllYouCanEat step.
///
/// Parameters consumed:
///   - CATCHER_ID
///   - END_TURN
///   - BOMB_EXPLODED
///
/// Java: uses `SequenceGeneratorFactory` to select edition-specific Pass/EndPlayerAction/Move.
/// Rust: uses BB2025 generators (the primary target for mixed).
use ffb_model::enums::{PlayerAction, TurnMode};
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{Step, StepId, StepOutcome, StepParameter};
use crate::step::generator::bb2025::{EndPlayerAction, Pass};
use crate::step::generator::bb2025::end_player_action::EndPlayerActionParams;
use crate::step::generator::bb2025::pass::PassParams;
use crate::step::util_server_steps::{change_player_action, check_touchdown};

/// Java: `StepEndBomb` (mixed/special, BB2020 + BB2025).
pub struct StepEndBomb {
    /// Java: fCatcherId
    pub catcher_id: Option<String>,
    /// Java: fEndTurn
    pub end_turn: bool,
    /// Java: fBombExploded
    pub bomb_exploded: bool,
}

impl StepEndBomb {
    pub fn new() -> Self {
        Self { catcher_id: None, end_turn: false, bomb_exploded: false }
    }

    fn execute_step(&mut self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        self.end_turn |= check_touchdown(game);

        // Java: boolean removePassCoordinate = true;
        let mut remove_pass_coordinate = true;

        if self.end_turn || self.catcher_id.is_none() || self.bomb_exploded {
            // Restore home_playing from bomb turn mode
            if std::env::var("FFB_BOMB").is_ok() {
                eprintln!(
                    "RENDBOMB tm={:?} home_playing={} end_turn={} catcher={:?} exploded={}",
                    game.turn_mode, game.home_playing, self.end_turn, self.catcher_id, self.bomb_exploded
                );
            }
            if game.turn_mode.is_bomb_turn() {
                game.home_playing = matches!(
                    game.turn_mode,
                    TurnMode::BombHome | TurnMode::BombHomeBlitz
                );
                // Restore turn mode: blitz → BLITZ, other bomb → REGULAR
                let mode =
                    if matches!(game.turn_mode, TurnMode::BombHomeBlitz | TurnMode::BombAwayBlitz) {
                        TurnMode::Blitz
                    } else {
                        TurnMode::Regular
                    };
                game.set_turn_mode(mode);
            }

            // Java: PassState state = getGameState().getPassState();
            // PassState is a stub in Rust; we read from game fields directly.
            // Java reads: state.getOriginalBombardier(), state.getThrowTwoBombs(),
            //             state.isAllowMoveAfterBomb(), state.getThrowTwoBombs()
            //
            // Since PassState is a stub (all None), the complex branching collapses:
            //   originalBomber == actingPlayer (state.getOriginalBombardier() is None)
            //   skill = null (no canUseThrowBombActionTwice property)
            //   threwOnlyFirstBomb = toPrimitive(null) → false
            //   state.getThrowTwoBombs() == null → else: push EndPlayerAction
            //
            // We mirror the final else-branch which is the common path.
            //
            // Note: Java's `if (!fEndTurn && threwOnlyFirstBomb && skill != null && ...)`
            // branch (StepEndBomb.java lines 114-118) is the only call site of
            // `actingPlayer.setMustCompleteAction(true)` in the whole Java codebase. It
            // requires `skill != null` (the `canUseThrowBombActionTwice` property, i.e.
            // Ninja's second bomb throw), which is unreachable here because `skill` is
            // always `null` given the PassState stub above — so there is currently no
            // reachable call site to wire `ActingPlayer::set_must_complete_action(true)`
            // to in this translation (see `acting_player.rs` for the now-real field/methods).
            // Java: `if (originalBomber != actingPlayer.getPlayer()) { changePlayerAction(
            // originalBomber, THROW_BOMB); if (prone/stunned) changeActive(false); }` — the
            // acting-player slot is handed BACK to the original bomber before EndPlayerAction, so
            // the activation being ended is the BOMBER's, not the catcher's. Without this, a
            // catcher who re-threw the bomb was retired STANDING+INACTIVE by the end of the
            // activation and could never activate for the rest of the game half (goblin bb2016
            // seed 4: home_10 caught+re-threw at turn 4; Java's harness picked him at step 56,
            // Rust's engine rejected him as inactive and the activation streams forked).
            // (`game.original_bombardier` is the Rust home of Java's PassState.originalBombardier;
            // the older comment claiming PassState is an all-None stub predates it.)
            // Java `PlayerState playerState = fieldModel.getPlayerState(originalBomber)` -- captured
            // BEFORE the acting-player hand-back below; the allowMoveAfterBomb branch re-activates
            // the bomber from THIS state.
            let bomber_state_before = game.original_bombardier.clone()
                .and_then(|o| game.field_model.player_state(&o));
            if let Some(orig) = game.original_bombardier.clone() {
                if game.acting_player.player_id.as_deref() != Some(orig.as_str()) {
                    // Java captures the bomber's PlayerState BEFORE changePlayerAction — the
                    // acting-player switch stamps the new acting player MOVING (UtilActingPlayer's
                    // "show acting player as moving"), and Java's prone/stunned write puts the
                    // CAPTURED state back with active=false. Reading the state after the switch
                    // saw MOVING, skipped the write, and a bomber stunned by his own fumbled bomb
                    // stood back up when the activation retired (goblin bb2025 seed 65 step 19).
                    let pre_state = game.field_model.player_state(&orig);
                    change_player_action(game, &orig, PlayerAction::ThrowBomb, false);
                    // §U1.5 BOMB_END_RESTORES_BOMBER_BASE (upstream 0bceaf9d9 + 9de75bfba, 0909):
                    // the bomber's base before he became the acting player again is restored —
                    // bb2025 `StepEndBomb.java:108-110` keeps the current active flag; bb2020
                    // `StepEndBomb.java:108` also sets it active. 3.2.0 has neither line.
                    if game.server_revision.is_on(ffb_model::model::server_revision::sw::BOMB_END_RESTORES_BOMBER_BASE) {
                        if let (Some(ps), Some(cur)) = (pre_state, game.field_model.player_state(&orig)) {
                            let mut restored = cur.change_base(ps.base());
                            if game.rules == ffb_model::enums::Rules::Bb2020 {
                                restored = restored.change_active(true);
                            }
                            game.field_model.set_player_state(&orig, restored);
                        }
                    }
                    if let Some(ps) = pre_state {
                        if ps.is_prone_or_stunned() {
                            game.field_model.set_player_state(&orig, ps.change_active(false));
                        }
                    }
                }
            }
            // Java StepEndBomb :114-134 — the All You Can Eat two-bomb chain.
            //   skill = originalBomber.getSkillWithProperty(canUseThrowBombActionTwice)
            //   threwOnlyFirstBomb = toPrimitive(state.getThrowTwoBombs())
            let bomber_id = game.original_bombardier.clone().unwrap_or_default();
            let bomber_has_skill = game.player(&bomber_id)
                .map(|p| p.has_skill(ffb_model::enums::SkillId::AllYouCanEat))
                .unwrap_or(false);
            let bomber_skill_unused = game.player(&bomber_id)
                .map(|p| !p.used_skills.contains(&ffb_model::enums::SkillId::AllYouCanEat))
                .unwrap_or(false);
            let bomber_has_tacklezones = game.field_model.player_state(&bomber_id)
                .map(|s| s.has_tacklezones())
                .unwrap_or(false);
            let threw_only_first_bomb = game.throw_two_bombs == Some(true);

            if !self.end_turn && threw_only_first_bomb && bomber_has_skill
                && bomber_skill_unused && bomber_has_tacklezones
            {
                // Java: markUsed + setMustCompleteAction(true) + setThrowTwoBombs(false)
                //       + Pass.pushSequence — the SECOND Throw Bomb Special Action.
                if let Some(p) = game.player_mut(&bomber_id) {
                    p.used_skills.insert(ffb_model::enums::SkillId::AllYouCanEat);
                }
                game.acting_player.must_complete_action = true;
                game.throw_two_bombs = Some(false);
                let seq = Pass::build_sequence(
                    &PassParams {
                        target_coordinate: None,
                        rules: game.rules,
                    });
                game.pass_coordinate = None;
                game.thrower_id = None;
                game.thrower_action = None;
                return StepOutcome::next().push_seq(seq);
            }
            if game.throw_two_bombs.is_some() && bomber_has_skill {
                if game.throw_two_bombs == Some(true) && bomber_skill_unused {
                    if let Some(p) = game.player_mut(&bomber_id) {
                        p.used_skills.insert(ffb_model::enums::SkillId::AllYouCanEat);
                    }
                }
                if game.throw_two_bombs == Some(false) {
                    // Second bomb thrown: roll the 4+ sent-off check. Java:
                    //   state.setThrowTwoBombs(null); removePassCoordinate = false;
                    //   pushCurrentStepOnStack(); stack.push(ALL_YOU_CAN_EAT)
                    // — EndBomb resumes after the roll (throw_two_bombs now None) and takes
                    // the plain EndPlayerAction path below. removePassCoordinate=false: the
                    // pass coordinate is deliberately KEPT across the roll.
                    game.throw_two_bombs = None;
                    let seq = vec![crate::step::generator::sequence::SequenceStep::new(StepId::AllYouCanEat)];
                    game.thrower_id = None;
                    game.thrower_action = None;
                    let mut out = StepOutcome::next().push_seq(seq);
                    out.push_self = true;
                    return out;
                }
                // throw_two_bombs == Some(true) but conditions above failed (end_turn / no
                // tacklezones): Java pushes EndPlayerAction like the default path.
            } else if !self.end_turn && game.allow_move_after_bomb {
                // Java StepEndBomb :135-142 `else if (!fEndTurn && state.isAllowMoveAfterBomb())`
                // -- the Running Pass bombardier keeps moving (never ported; BACKLOG §M phase 2):
                //   changePlayerAction(null)  (so the player base is set correctly)
                //   setPlayerState(originalBomber, playerState.changeActive(true))
                //   changePlayerAction(originalBomber, MOVE); Move.pushSequence
                //   actingPlayer.markSkillUsed(enableThrowBombAction)
                crate::step::util_server_steps::change_player_action_to_none(game);
                if let Some(ps) = bomber_state_before {
                    game.field_model.set_player_state(&bomber_id, ps.change_active(true));
                }
                change_player_action(game, &bomber_id, PlayerAction::Move, false);
                let bomb_skill = game.player(&bomber_id).and_then(|p| p.skill_id_with_property(
                    ffb_model::model::property::named_properties::NamedProperties::ENABLE_THROW_BOMB_ACTION));
                if let Some(skill) = bomb_skill {
                    crate::step::util_server_steps::mark_skill_used(game, &bomber_id, skill);
                }
                let seq = crate::step::generator::bb2025::move_::Move::build_sequence(
                    &crate::step::generator::bb2025::move_::MoveParams { server_revision: crate::step::generator::bb2025::bb2025_revision(game),
                        rules: game.rules,
                        ..Default::default()
                    });
                game.pass_coordinate = None;
                game.thrower_id = None;
                game.thrower_action = None;
                return StepOutcome::next().push_seq(seq);
            }
            let seq = EndPlayerAction::build_sequence(&EndPlayerActionParams {
                feeding_allowed: false,
                end_player_action: true,
                end_turn: self.end_turn,
                check_forgo: false,
                            rules: game.rules, revision: game.server_revision,
            });
            game.pass_coordinate = None;
            game.thrower_id = None;
            game.thrower_action = None;
            return StepOutcome::next().push_seq(seq);
        }

        // Catcher caught the bomb and is re-throwing it
        // Java: game.setPassCoordinate(null) (done explicitly before changePlayerAction)
        game.pass_coordinate = None;
        let catcher_id = self.catcher_id.as_ref().unwrap().clone();
        game.home_playing = game.team_home.players.iter().any(|p| p.id == catcher_id);
        change_player_action(game, &catcher_id, PlayerAction::ThrowBomb, false);

        // Java pushes the re-throw sequence via the game's per-ruleset SequenceGeneratorFactory,
        // so a bb2016 game gets the BB2016 Pass sequence. The step ORDER differs materially:
        // bb2016 places MissedPass AFTER ResolvePass (an inaccurate goto skips ResolvePass
        // entirely), while bb2025 places it BEFORE — so building the bb2025 sequence for a bb2016
        // re-throw let ResolvePass run after the scatter and drag the bomb back to the original
        // target square (goblin bb2016 seed 3 step 6: both engines scattered the inaccurate
        // re-throw to the empty (18,6), then Rust's ResolvePass reset bomb_coordinate to (21,6)
        // and rolled a catch for the player standing there).
        let seq = Pass::build_sequence(&PassParams { target_coordinate: None, rules: game.rules });

        // Java: removePassCoordinate stays true so passCoordinate is cleared again here
        if remove_pass_coordinate {
            game.pass_coordinate = None;
        }
        game.thrower_id = None;
        game.thrower_action = None;
        StepOutcome::next().push_seq(seq)
    }
}

impl Default for StepEndBomb {
    fn default() -> Self { Self::new() }
}

impl Step for StepEndBomb {
    fn id(&self) -> StepId { StepId::EndBomb }

    /// Java `toJsonValue` (mixed/special/StepEndBomb.java:168-173): CATCHER_ID, END_TURN
    /// (`fBombExploded` is not saved).
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        obj.insert("catcherId".into(), self.catcher_id.as_deref().into());
        obj.insert("endTurn".into(), self.end_turn.into());
    }

    /// Java `initFrom` (mixed/special/StepEndBomb.java:176-182): CATCHER_ID, END_TURN.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.catcher_id = j.opt_str("catcherId");
        self.end_turn = j.bool("endTurn");
    }

    /// m34: `fBombExploded` is not saved; written here for the fast-core bridge only
    /// (`DriverGameState::step_stack_unsaved_json`). No `init_unsaved_json`: a reload loses it
    /// as before.
    fn unsaved_json(&self, obj: &mut serde_json::Map<String, serde_json::Value>) {
        obj.insert("bombExploded".into(), self.bomb_exploded.into());
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, _action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::CatcherId(v) => { self.catcher_id = v.clone(); true }
            StepParameter::EndTurn(v) => { self.end_turn = *v; true }
            StepParameter::BombExploded(v) => { self.bomb_exploded = *v; true }
            _ => false,
        }
    }

    // Java: setParameter consume()s these keys.
    fn consumes_parameter(&self, param: &StepParameter) -> bool {
        matches!(param,
            StepParameter::CatcherId(_) | StepParameter::EndTurn(_)
            | StepParameter::BombExploded(_))
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{StepAction, StepId, test_team};
    use ffb_model::enums::{Rules, PS_STANDING, PlayerState, PlayerType, PlayerGender};
    use ffb_model::model::player::Player;
    use ffb_model::types::FieldCoordinate;

    fn make_game() -> Game {
        { let mut g = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025); g.server_revision = ffb_model::model::server_revision::ServerRevision::base(); g }
    }

    #[test]
    fn json_round_trip_fields() {
        // Java mixed/special/StepEndBomb.toJsonValue :170-171.
        let mut step = StepEndBomb::new();
        step.catcher_id = Some("c".into());
        step.end_turn = true;
        step.bomb_exploded = true;
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2025, &mut obj);
        assert_eq!(obj.len(), 2);
        assert_eq!(obj["catcherId"], serde_json::json!("c"));
        assert_eq!(obj["endTurn"], serde_json::json!(true));
        // Java initFrom :179-180.
        let mut back = StepEndBomb::new();
        back.init_json_fields(Rules::Bb2025, &obj);
        assert_eq!(back.catcher_id.as_deref(), Some("c"));
        assert!(back.end_turn);
        assert!(!back.bomb_exploded);
    }

    fn add_player(game: &mut Game, team: &str, id: &str) {
        let p = Player {
            id: id.into(), name: id.into(), nr: 1, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        };
        if team == "home" {
            game.team_home.players.push(p);
        } else {
            game.team_away.players.push(p);
        }
        game.field_model.set_player_coordinate(id, FieldCoordinate::new(5, 5));
        game.field_model.set_player_state(id, PlayerState::new(PS_STANDING));
    }

    /// The bomb was intercepted and re-thrown by "catcher"; the original bomber ("bomber",
    /// standing, already deactivated) gets the acting-player slot back at the end of the bomb.
    fn intercepted_bomb_end(rules: Rules, rev: ffb_model::model::server_revision::ServerRevision) -> PlayerState {
        let mut game = Game::new(test_team("home", 0), test_team("away", 0), rules);
        game.server_revision = rev;
        add_player(&mut game, "home", "bomber");
        add_player(&mut game, "away", "catcher");
        game.field_model.set_player_state("bomber", PlayerState::new(PS_STANDING).change_active(false));
        game.acting_player.player_id = Some("catcher".into());
        game.acting_player.player_action = Some(PlayerAction::ThrowBomb);
        game.original_bombardier = Some("bomber".into());
        let mut step = StepEndBomb::new();
        step.bomb_exploded = true;
        step.start(&mut game, &mut GameRng::new(0));
        game.field_model.player_state("bomber").unwrap()
    }

    /// §U1.5 BOMB_END_RESTORES_BOMBER_BASE. 3.2.0 mixed `StepEndBomb.java:106-111`: only
    /// changePlayerAction (which shows the new acting player MOVING). 0909 (upstream 0bceaf9d9,
    /// 9de75bfba): bb2025 `StepEndBomb.java:106-110` restores the captured base and keeps the
    /// active flag; bb2020 `StepEndBomb.java:106-108` restores the base and sets it active.
    #[test]
    fn the_intercepted_bombers_base_is_restored_from_the_switch_on() {
        use ffb_model::enums::PS_MOVING;
        use ffb_model::model::server_revision::ServerRevision;
        let at_0909 = ServerRevision::at("0909").unwrap();
        assert_eq!(intercepted_bomb_end(Rules::Bb2025, ServerRevision::base()).base(), PS_MOVING);
        let s = intercepted_bomb_end(Rules::Bb2025, at_0909);
        assert_eq!(s.base(), PS_STANDING);
        assert_eq!(intercepted_bomb_end(Rules::Bb2020, ServerRevision::base()).base(), PS_MOVING);
        let s20 = intercepted_bomb_end(Rules::Bb2020, at_0909);
        assert_eq!(s20.base(), PS_STANDING);
        assert!(s20.is_active());
    }

    /// The All You Can Eat two-bomb chain (Java StepEndBomb :114-134).
    #[test]
    fn all_you_can_eat_two_bomb_chain() {
        use ffb_model::enums::SkillId;
        use ffb_model::model::SkillWithValue;
        // Phase 1: first bomb resolved, throw_two_bombs = Some(true) → mark used, flip to
        // Some(false), push the SECOND Pass sequence (no EndPlayerAction yet).
        let mut game = make_game();
        add_player(&mut game, "home", "cindy");
        if let Some(pl) = game.team_home.player_mut("cindy") {
            pl.starting_skills.push(SkillWithValue { skill_id: SkillId::AllYouCanEat, value: None });
        }
        game.acting_player.player_id = Some("cindy".into());
        game.acting_player.player_action = Some(PlayerAction::ThrowBomb);
        game.original_bombardier = Some("cindy".into());
        game.throw_two_bombs = Some(true);
        game.field_model.ball_coordinate = Some(FieldCoordinate::new(20, 10));
        game.field_model.ball_in_play = true;
        let mut step = StepEndBomb::new();
        step.bomb_exploded = true;
        let mut rng = GameRng::new(0);
        let out = step.start(&mut game, &mut rng);
        assert_eq!(game.throw_two_bombs, Some(false), "committed second bomb pending");
        assert!(game.acting_player.must_complete_action);
        assert!(game.team_home.player("cindy").unwrap().used_skills.contains(&SkillId::AllYouCanEat));
        assert!(!out.pushes.is_empty());
        assert_eq!(out.pushes[0][0].step_id, StepId::InitPassing, "second bomb = Pass sequence");

        // Phase 2: second bomb resolved, throw_two_bombs = Some(false) → clear to None,
        // push StepAllYouCanEat (the 4+ sent-off roll) and re-push self.
        let mut step2 = StepEndBomb::new();
        step2.bomb_exploded = true;
        let out2 = step2.start(&mut game, &mut rng);
        assert_eq!(game.throw_two_bombs, None);
        assert!(out2.push_self, "EndBomb resumes after the sent-off roll");
        assert_eq!(out2.pushes[0][0].step_id, StepId::AllYouCanEat);

        // Phase 3 (the resumed run): no pending bombs → plain EndPlayerAction retirement.
        let mut step3 = StepEndBomb::new();
        step3.bomb_exploded = true;
        let out3 = step3.start(&mut game, &mut rng);
        assert!(!out3.push_self);
        assert_eq!(out3.pushes[0][0].step_id, StepId::RemoveTargetSelectionState);
    }

    #[test]
    fn no_catcher_pushes_end_player_action() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::BombHome);
        let mut step = StepEndBomb::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(out.pushes.len(), 1);
        // BB2025 EndPlayerAction sequence starts with RemoveTargetSelectionState
        assert_eq!(out.pushes[0][0].step_id, StepId::RemoveTargetSelectionState);
    }

    #[test]
    fn end_turn_flag_pushes_end_player_action() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::BombHome);
        let mut step = StepEndBomb::new();
        step.end_turn = true;
        step.catcher_id = Some("p1".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.pushes.len(), 1);
        assert_eq!(out.pushes[0][0].step_id, StepId::RemoveTargetSelectionState);
    }

    #[test]
    fn bomb_exploded_pushes_end_player_action() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::BombHome);
        let mut step = StepEndBomb::new();
        step.bomb_exploded = true;
        step.catcher_id = Some("p1".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.pushes.len(), 1);
        assert_eq!(out.pushes[0][0].step_id, StepId::RemoveTargetSelectionState);
    }

    #[test]
    fn bomb_home_sets_home_playing_true() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::BombHome);
        game.home_playing = false;
        let mut step = StepEndBomb::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.home_playing);
    }

    #[test]
    fn bomb_away_sets_home_playing_false() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::BombAway);
        game.home_playing = true;
        let mut step = StepEndBomb::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert!(!game.home_playing);
    }

    #[test]
    fn bomb_home_blitz_restores_blitz_mode() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::BombHomeBlitz);
        let mut step = StepEndBomb::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(game.turn_mode, TurnMode::Blitz);
    }

    #[test]
    fn bomb_away_non_blitz_restores_regular_mode() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::BombAway);
        let mut step = StepEndBomb::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(game.turn_mode, TurnMode::Regular);
    }

    #[test]
    fn catcher_present_pushes_pass_sequence() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::BombHome);
        add_player(&mut game, "away", "catcher1");
        let mut step = StepEndBomb::new();
        step.catcher_id = Some("catcher1".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.pushes.len(), 1);
        assert_eq!(out.pushes[0][0].step_id, StepId::InitPassing);
    }

    #[test]
    fn clears_pass_coordinate_and_thrower() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::BombHome);
        game.pass_coordinate = Some(FieldCoordinate::new(3, 4));
        game.thrower_id = Some("t1".into());
        game.thrower_action = Some(PlayerAction::ThrowBomb);
        let mut step = StepEndBomb::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.pass_coordinate.is_none());
        assert!(game.thrower_id.is_none());
        assert!(game.thrower_action.is_none());
    }

    #[test]
    fn set_parameter_catcher_id_accepted() {
        let mut step = StepEndBomb::new();
        assert!(step.set_parameter(&StepParameter::CatcherId(Some("p1".into()))));
        assert_eq!(step.catcher_id, Some("p1".into()));
    }

    #[test]
    fn set_parameter_end_turn_accepted() {
        let mut step = StepEndBomb::new();
        assert!(step.set_parameter(&StepParameter::EndTurn(true)));
        assert!(step.end_turn);
    }

    #[test]
    fn set_parameter_bomb_exploded_accepted() {
        let mut step = StepEndBomb::new();
        assert!(step.set_parameter(&StepParameter::BombExploded(true)));
        assert!(step.bomb_exploded);
    }

    #[test]
    fn unrecognised_parameter_returns_false() {
        let mut step = StepEndBomb::new();
        assert!(!step.set_parameter(&StepParameter::HomeTeam(true)));
    }
}
