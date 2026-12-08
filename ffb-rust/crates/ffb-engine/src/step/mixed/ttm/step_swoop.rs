use ffb_model::enums::{Direction, PlayerAction, PlayerState};
use ffb_model::types::FieldCoordinate;
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use ffb_model::prompts::agent_prompt::AgentPrompt;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};
use crate::util::util_server_player_swoop::UtilServerPlayerSwoop;

/// Handles the Swoop skill: deflects a scattered TTM player toward a chosen target square.
///
/// Java executeStep logic:
///   thrownPlayer = game.getPlayerById(thrownPlayerId)
///   if thrownPlayer==null || thrownPlayerCoordinate==null -> NEXT_STEP; return
///
///   if usingSwoop==null:
///     showDialog(DialogSkillUseParameter(thrownPlayer, swoopSkill))
///     return (wait for CLIENT_USE_SKILL)
///
///   if !usingSwoop:
///     publish USING_SWOOP=false; NEXT_STEP; return
///
///   passCoordinate = game.passCoordinate
///   if throwScatter:
///     game.fieldModel.setRangeRuler(null); clearMoveSquares
///     // client-only: render animation(thrownPlayerCoordinate -> passCoordinate)
///     // client-only: syncGameModel
///     setPlayerCoordinate(thrownPlayer, passCoordinate)
///     UtilActingPlayer.changeActingPlayer(thrownPlayerId, SWOOP) — ported (retires the thrower)
///     if blitzTurnState != null: blitzTurnState.changeActingPlayer() — ported (§Q3.7)
///     if thrownPlayerHasBall: setBallCoordinate(passCoordinate)
///     setCurrentMove(thrownPlayer.movementWithModifiers - 3)
///     publish THROWN_PLAYER_ID, THROWN_PLAYER_STATE, THROWN_PLAYER_HAS_BALL
///     // client-only: syncGameModel
///
///   if coordinateTo==null:
///     UtilServerPlayerSwoop.updateSwoopSquares(thrownPlayer)
///     publish USING_SWOOP=true
///     return (wait for CLIENT_SWOOP)
///   // else: coordinateTo was set by CLIENT_SWOOP -> executeSwoop hook runs
///
/// handleCommand additionally handles:
///   CLIENT_USE_SKILL -> usingSwoop = isSkillUsed -> executeStep
///   CLIENT_SWOOP -> coordinateTo = swoopCommand.targetCoordinate -> executeSwoop()
///   CLIENT_USE_RE_ROLL -> reRollSource / reRolledAction -> executeSwoop()
///
/// executeSwoop delegates to: getGameState().executeStepHooks(this, state)
///
/// Unported utilities (all documented, out-of-scope structural gaps — not invented workarounds):
///   client-only: UtilServerDialog.showDialog (Swoop skill dialog) — headless waits via `Continue`.
///   (RESOLVED) UtilActingPlayer.changeActingPlayer(game, thrownPlayerId, SWOOP) is ported as
///     `util_server_steps::change_acting_player` and called here, so the outgoing thrower is
///     retired (STANDING + INACTIVE once he has acted) exactly as Java retires him.
///   client-only: fieldModel animation, syncGameModel — client rendering/sync, no server-state effect.
///   (RESOLVED, §Q3.7) game.blitzTurnState.changeActingPlayer() is called when a blitz turn is running.
///   TODO(hook-infra): executeStepHooks (Swoop scatter/deflection hook) — this crate's `SkillBehaviour`
///     hook-dispatch registry is not wired into the step framework (see
///     `skill_behaviour::bb2016::ThrowTeamMateBehaviour` for the same, project-wide limitation); where a
///     step's behavior has actually been ported, it is inlined directly into the step instead.
///   convention: coordinate transform for away-team CLIENT_SWOOP command — this crate has no network
///     session layer, so "is the command from the home coach" (Java's `checkCommandIsFromHomePlayer`,
///     which checks WebSocket session identity) is approximated as "is the thrown player on the home
///     team", the same convention used by every other away-team-coordinate-transform in this crate
///     (see `step_init_throw_team_mate.rs`, `step_wizard.rs`, etc.).
///
/// Mirrors Java `com.fumbbl.ffb.server.step.bb2025.ttm.StepSwoop`.
/// Java `StepSwoop.StepState` (the bb2025 fields are unused by this class).
#[derive(Default)]
pub struct StepSwoopState {
    /// Java: state.status (ActionStatus)
    pub status: Option<String>,
    /// Java: state.thrownPlayerId (mandatory init param)
    pub thrown_player_id: Option<String>,
    /// Java: state.thrownPlayerState (mandatory init param)
    pub thrown_player_state: Option<PlayerState>,
    /// Java: state.thrownPlayerHasBall (init param)
    pub thrown_player_has_ball: bool,
    /// Java: state.thrownPlayerCoordinate (mandatory init param)
    pub thrown_player_coordinate: Option<FieldCoordinate>,
    /// Java: state.throwScatter (init param)
    pub throw_scatter: bool,
    /// Java: state.coordinateFrom (set by COORDINATE_FROM parameter)
    pub coordinate_from: Option<FieldCoordinate>,
    /// Java: state.coordinateTo (set by CLIENT_SWOOP command)
    pub coordinate_to: Option<FieldCoordinate>,
    /// Java: state.goToLabelOnFallDown (mandatory init param)
    pub goto_label_on_fall_down: String,
    /// Java: state.usingSwoop (Boolean tristate — None=not yet asked)
    pub using_swoop: Option<bool>,
    /// Java: state.swoopDirection (Direction enum)
    pub swoop_direction: Option<Direction>,
    /// Java: state.reRolledAction
    pub re_rolled_action: Option<String>,
    /// Java: state.reRollSource
    pub re_roll_source: Option<String>,
}

/// Java `StepSwoop`: holds the state, read and written by the edition's SwoopBehaviour.
pub struct StepSwoop {
    pub state: StepSwoopState,
}

impl std::ops::Deref for StepSwoop {
    type Target = StepSwoopState;
    fn deref(&self) -> &StepSwoopState { &self.state }
}

impl std::ops::DerefMut for StepSwoop {
    fn deref_mut(&mut self) -> &mut StepSwoopState { &mut self.state }
}

/// What the hooks see: the step's state, and the outcome they decide (None: Java sets no next
/// action and the step keeps waiting for a CLIENT_SWOOP).
pub struct StepSwoopHookState {
    pub state: StepSwoopState,
    pub outcome: Option<StepOutcome>,
}

impl StepSwoop {
    pub fn new(goto_label_on_fall_down: String) -> Self {
        Self { state: StepSwoopState {
            status: None,
            thrown_player_id: None,
            thrown_player_state: None,
            thrown_player_has_ball: false,
            thrown_player_coordinate: None,
            throw_scatter: false,
            coordinate_from: None,
            coordinate_to: None,
            goto_label_on_fall_down,
            using_swoop: None,
            swoop_direction: None,
            re_rolled_action: None,
            re_roll_source: None,
        } }
    }
}

impl Default for StepSwoop {
    fn default() -> Self { Self::new(String::new()) }
}

impl Step for StepSwoop {
    fn id(&self) -> StepId { StepId::Swoop }

    /// Java `toJsonValue` (mixed/ttm/StepSwoop.java:220-230): THROWN_PLAYER_ID,
    /// THROWN_PLAYER_STATE (the int id), THROWN_PLAYER_HAS_BALL, THROWN_PLAYER_COORDINATE,
    /// THROW_SCATTER, COORDINATE_FROM, COORDINATE_TO. The rest of the state is not saved.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        obj.insert("thrownPlayerId".into(), self.state.thrown_player_id.as_deref().into());
        obj.insert("thrownPlayerState".into(), step_json::player_state(self.state.thrown_player_state));
        obj.insert("thrownPlayerHasBall".into(), self.state.thrown_player_has_ball.into());
        obj.insert("thrownPlayerCoordinate".into(), step_json::coordinate(self.state.thrown_player_coordinate));
        obj.insert("throwScatter".into(), self.state.throw_scatter.into());
        obj.insert("coordinateFrom".into(), step_json::coordinate(self.state.coordinate_from));
        obj.insert("coordinateTo".into(), step_json::coordinate(self.state.coordinate_to));
    }

    /// Java `initFrom` (mixed/ttm/StepSwoop.java:233-244): the same seven keys.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.state.thrown_player_id = j.opt_str("thrownPlayerId");
        self.state.thrown_player_state = j.player_state("thrownPlayerState");
        self.state.thrown_player_has_ball = j.bool("thrownPlayerHasBall");
        self.state.thrown_player_coordinate = j.coordinate("thrownPlayerCoordinate");
        self.state.throw_scatter = j.bool("throwScatter");
        self.state.coordinate_from = j.coordinate("coordinateFrom");
        self.state.coordinate_to = j.coordinate("coordinateTo");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        match action {
            // (Java mixed `StepSwoop` has no CLIENT_USE_SKILL case: there is no "use Swoop?"
            // dialog before bb2025.)
            // Java (bb2016/bb2020 `StepSwoop`): CLIENT_SWOOP sets coordinateTo (un-mirrored for the
            // away coach) and then runs executeSwoop → the edition's SwoopBehaviour hook, which
            // rolls a throw-in direction and publishes DIRECTION for StepInitScatterPlayer.
            Action::Swoop { coord } => {
                let is_home_player = self.thrown_player_id.as_deref()
                    .map(|id| game.team_home.player(id).is_some())
                    .unwrap_or(game.home_playing);
                let to = if is_home_player { *coord } else { coord.transform() };
                self.coordinate_to = Some(to);
                return self.execute_swoop(game, rng);
            }
            // §Q3.7: the old `Action::Pass` arm (a no-op NEXT_STEP that skipped the hook) and the
            // non-bb2025 re-roll arm are gone: CLIENT_SWOOP is `Action::Swoop` (above), and Java's
            // bb2016/bb2020 StepSwoop (mixed/ttm) has no CLIENT_USE_RE_ROLL arm at all.
            _ => {}
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            // Java init(): THROWN_PLAYER_ID, THROWN_PLAYER_HAS_BALL, THROWN_PLAYER_COORDINATE,
            //              THROWN_PLAYER_STATE, THROW_SCATTER (mandatory), GOTO_LABEL_ON_FALL_DOWN
            StepParameter::ThrownPlayerId(v) => { self.thrown_player_id = v.clone(); true }
            StepParameter::ThrownPlayerHasBall(v) => { self.thrown_player_has_ball = *v; true }
            StepParameter::ThrownPlayerCoordinate(v) => { self.thrown_player_coordinate = *v; true }
            StepParameter::ThrownPlayerState(v) => { self.thrown_player_state = Some(*v); true }
            StepParameter::ThrowScatter(v) => { self.throw_scatter = *v; true }
            StepParameter::GotoLabelOnFallDown(v) => { self.goto_label_on_fall_down = v.clone(); true }
            StepParameter::CoordinateFrom(v) => { self.coordinate_from = *v; true }
            StepParameter::CoordinateTo(v) => { self.coordinate_to = Some(*v); true }
            _ => false,
        }
    }
}

impl StepSwoop {
    /// Java `executeSwoop()`: `getGameState().executeStepHooks(this, state)`, the edition's
    /// SwoopBehaviour (bb2020: roll the direction, publish DIRECTION; bb2016: move the player one
    /// square per CLIENT_SWOOP). A hook that sets no next action leaves the step waiting for the
    /// next CLIENT_SWOOP, which the headless driver needs as a prompt naming the offered squares.
    fn execute_swoop(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let mut hs = StepSwoopHookState { state: std::mem::take(&mut self.state), outcome: None };
        crate::skill_behaviour::dispatch::execute_step_hooks(game, rng, StepId::Swoop, &mut hs);
        self.state = hs.state;
        hs.outcome.unwrap_or_else(|| {
            let player_id = game.acting_player.player_id.clone().unwrap_or_default();
            let squares: Vec<FieldCoordinate> = game.field_model.move_squares.keys().copied().collect();
            StepOutcome::cont().with_prompt(AgentPrompt::SwoopTarget { player_id, squares })
        })
    }

    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: thrownPlayer = game.getPlayerById(state.thrownPlayerId)
        // Java: if (thrownPlayer == null || state.thrownPlayerCoordinate == null) -> NEXT_STEP
        let player_id = match self.thrown_player_id.as_deref() {
            Some(id) if game.player(id).is_some() => id.to_string(),
            _ => return StepOutcome::next(),
        };
        if self.thrown_player_coordinate.is_none() {
            return StepOutcome::next();
        }

        // Java mixed StepSwoop has no usingSwoop state and no dialog: it goes straight to the
        // swoop squares and waits for a CLIENT_SWOOP naming one.
        // usingSwoop == true
        // Java: if (state.throwScatter):
        //   fieldModel.setRangeRuler(null); fieldModel.clearMoveSquares()
        //   passCoordinate = game.getPassCoordinate()
        //   [animation — client-only]
        //   [syncGameModel — client-only]
        //   fieldModel.setPlayerCoordinate(thrownPlayer, passCoordinate)
        //   [UtilActingPlayer.changeActingPlayer — implemented: sets acting_player.player_id/action]
        //   if blitzTurnState != null: blitzTurnState.changeActingPlayer()
        //   if thrownPlayerHasBall: setBallCoordinate(passCoordinate)
        //   actingPlayer.setCurrentMove(thrownPlayer.movementWithModifiers - 3)
        //   publish THROWN_PLAYER_ID, THROWN_PLAYER_STATE, THROWN_PLAYER_HAS_BALL
        //   [syncGameModel — client-only]
        let mut outcome = StepOutcome::cont();
        if self.throw_scatter {
            game.field_model.range_ruler = None;
            game.field_model.clear_move_squares();
            // Java :189-191: the flying animation, thrown player's square to the pass square.
            game.step_animation = Some(ffb_model::model::animation::Animation::thrown(
                self.thrown_player_coordinate, game.pass_coordinate, self.thrown_player_id.clone(),
                self.thrown_player_has_ball));
            if let Some(pass_coord) = game.pass_coordinate {
                // Move player to the pass coordinate
                game.field_model.set_player_coordinate(&player_id, pass_coord);
                // Java: UtilActingPlayer.changeActingPlayer(game, thrownPlayerId, SWOOP, false)
                //
                // That helper does more than set the acting-player fields: it records the old state,
                // sets `standingUp`, and shows the new acting player as MOVING (preserving every
                // other bit, ACTIVE included). Setting only the ids left the swooping player's state
                // untouched, so it came out of the landing inactive where Java's came out active —
                // invisible to the compared hash, which encodes only the BASE state, but decisive
                // for the agents: Java offered the landed player another activation and Rust's
                // inactive-skip rejected it, burning an extra decisionRng draw and picking a
                // different player from there on (goblin bb2020 seed 9 i=248).
                // Hand-setting those fields was still not the helper: Java's
                // `UtilActingPlayer.changeActingPlayer` FIRST retires the OUTGOING acting player —
                // the thrower, who is MOVING and hasActed, so he leaves STANDING **and INACTIVE**
                // — then runs the un-acted granted-skill cleanup and the transient
                // BLOCKED/MOVING reset. Skipping that left the Troll ACTIVE for the rest of the
                // drive; the state hash sees the ACTIVE bit, so every bb2020 goblin TTM seed went
                // red one step after the throw (seed 88 i=24: Java `a00:...,0`, Rust `a00:...,1`).
                // Java calls the bare `UtilActingPlayer` helper here, NOT
                // `UtilServerSteps.changePlayerAction`, so no move-square/dice refresh.
                crate::step::util_server_steps::change_acting_player(
                    game, &player_id, PlayerAction::Swoop, false);
                // Java: `if (gameState.getBlitzTurnState() != null) blitzTurnState.changeActingPlayer()`
                // (§Q3.7: was a no-op; the mixed twin already did this).
                if let Some(ref mut bts) = game.blitz_turn_state {
                    bts.change_acting_player();
                }
                if self.thrown_player_has_ball {
                    game.field_model.ball_coordinate = Some(pass_coord);
                }
                // setCurrentMove(thrownPlayer.movementWithModifiers - 3)
                let movement = game.player(&player_id)
                    .map(|p| p.movement_with_modifiers())
                    .unwrap_or(0);
                game.acting_player.current_move = movement - 3;
            }
            // publish THROWN_PLAYER_ID, THROWN_PLAYER_STATE, THROWN_PLAYER_HAS_BALL
            outcome = outcome
                .publish(StepParameter::ThrownPlayerId(self.thrown_player_id.clone()))
                .publish(StepParameter::ThrownPlayerState(self.thrown_player_state.unwrap_or_default()))
                .publish(StepParameter::ThrownPlayerHasBall(self.thrown_player_has_ball));
        }

        // Java: if (state.coordinateTo == null):
        //   UtilServerPlayerSwoop.updateSwoopSquares(gameState, thrownPlayer)
        //   publishParameter(USING_SWOOP, true)
        //   [implicit wait for CLIENT_SWOOP]
        if self.coordinate_to.is_none() {
            UtilServerPlayerSwoop::update_swoop_squares(game, &player_id);
            // BB2016/BB2020: Java WAITS here for CLIENT_SWOOP, so the agent must be asked. Surface
            // the offered squares (a bare `cont()` with no prompt reads as a stall to the headless
            // driver and abandons the throw).
            // BB2025 waits the same way once Swoop is accepted (both agents accept it since §M,
            // and ParityRunner answers the SWOOP wait with sendSwoopTarget in every edition).
            let squares: Vec<ffb_model::types::FieldCoordinate> =
                game.field_model.move_squares.keys().copied().collect();
            // USING_SWOOP is NOT a parameter of Java's mixed class (bb2025 added it). It is still
            // published here because the scatter steps that follow are the bb2025 classes for
            // BB2020 until the Throw Team-Mate unit is routed (INIT_SCATTER_PLAYER reads it);
            // drop it with that unit.
            return outcome
                .publish(StepParameter::UsingSwoop(true))
                .with_prompt(AgentPrompt::SwoopTarget {
                    player_id: player_id.clone(),
                    squares,
                });
        }

        // Java executeStep sets no next action once coordinateTo is known: the hook runs from the
        // CLIENT_SWOOP / CLIENT_USE_RE_ROLL arms (execute_swoop_bb2025 / execute_swoop), not here.
        // Only an unrelated command reaches this point; Rust advances where Java would keep
        // waiting (no agent sends one, and a bare cont() reads as a driver stall).
        StepOutcome::next()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::StepAction;
    use ffb_model::enums::Rules;

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2020)
    }

    #[test]
    fn json_round_trip_fields() {
        // Java mixed/ttm/StepSwoop.toJsonValue :222-228.
        let mut step = StepSwoop::new(String::new());
        step.state.thrown_player_id = Some("t".into());
        step.state.thrown_player_state = Some(PlayerState::new(ffb_model::enums::PS_STANDING));
        step.state.thrown_player_has_ball = true;
        step.state.thrown_player_coordinate = Some(FieldCoordinate::new(5, 5));
        step.state.throw_scatter = true;
        step.state.coordinate_from = Some(FieldCoordinate::new(5, 5));
        step.state.coordinate_to = Some(FieldCoordinate::new(7, 6));
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2020, &mut obj);
        assert_eq!(obj.len(), 7);
        assert_eq!(obj["thrownPlayerId"], serde_json::json!("t"));
        assert_eq!(obj["thrownPlayerState"], serde_json::json!(ffb_model::enums::PS_STANDING));
        assert_eq!(obj["thrownPlayerHasBall"], serde_json::json!(true));
        assert_eq!(obj["thrownPlayerCoordinate"], serde_json::json!([5, 5]));
        assert_eq!(obj["throwScatter"], serde_json::json!(true));
        assert_eq!(obj["coordinateFrom"], serde_json::json!([5, 5]));
        assert_eq!(obj["coordinateTo"], serde_json::json!([7, 6]));
        // Java initFrom :236-242.
        let mut back = StepSwoop::new(String::new());
        back.init_json_fields(Rules::Bb2020, &obj);
        assert_eq!(back.state.thrown_player_id.as_deref(), Some("t"));
        assert_eq!(back.state.thrown_player_state, Some(PlayerState::new(ffb_model::enums::PS_STANDING)));
        assert!(back.state.thrown_player_has_ball);
        assert_eq!(back.state.thrown_player_coordinate, Some(FieldCoordinate::new(5, 5)));
        assert!(back.state.throw_scatter);
        assert_eq!(back.state.coordinate_from, Some(FieldCoordinate::new(5, 5)));
        assert_eq!(back.state.coordinate_to, Some(FieldCoordinate::new(7, 6)));
    }

    #[test]
    fn start_no_player_returns_next_step() {
        let mut game = make_game();
        let mut step = StepSwoop::new("fall".into());
        // thrown_player_id is None -> guard -> NEXT_STEP
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    fn add_player(game: &mut Game, id: &str) {
        use ffb_model::model::player::Player;
        use ffb_model::enums::{PlayerType, PlayerGender};
        use std::collections::HashSet;
        game.team_home.players.push(Player {
            id: id.into(), name: id.into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.field_model.set_player_coordinate(id, FieldCoordinate { x: 3, y: 3 });
    }

    /// Java `StepSwoop.executeStep`, the `throwScatter` branch, line-for-line:
    ///
    /// ```java
    /// game.getFieldModel().setPlayerCoordinate(thrownPlayer, passCoordinate);
    /// UtilActingPlayer.changeActingPlayer(game, state.thrownPlayerId, PlayerAction.SWOOP, false);
    /// ```
    ///
    /// and `UtilActingPlayer.changeActingPlayer`'s `oldPlayer != newPlayer` branch:
    ///
    /// ```java
    /// if (currentState.getBase() == PlayerState.MOVING) {
    ///   if (actingPlayer.hasActed() && ...) {
    ///     setPlayerState(oldPlayer, currentState.changeBase(STANDING).changeActive(false));
    /// ```
    ///
    /// So the THROWER — MOVING and `hasActed()` after his throw — must come out of the landing
    /// STANDING and INACTIVE, and the thrown player must take the acting slot as MOVING with
    /// `currentMove = MA - 3`. Rust hand-set only the new acting player's fields and never retired
    /// the old one, so the Troll stayed ACTIVE for the rest of the drive (goblin bb2020 seed 88
    /// i=24: Java `a00:14,8,Standing,4/5/5/10,0`, Rust `...,1`).
    #[test]
    fn a_landing_swoop_retires_the_thrower_standing_and_inactive() {
        use ffb_model::enums::{PS_MOVING, PS_STANDING};
        let mut game = make_game();
        add_player(&mut game, "thrower");
        add_player(&mut game, "thrown");
        game.field_model.set_player_coordinate("thrower", FieldCoordinate { x: 3, y: 3 });
        game.field_model.set_player_coordinate("thrown", FieldCoordinate { x: 4, y: 3 });
        game.field_model.set_player_state("thrower", PlayerState::new(PS_MOVING).change_active(true));
        game.field_model.set_player_state("thrown", PlayerState::new(PS_STANDING).change_active(true));
        // The thrower is mid-activation and HAS acted (he threw).
        game.acting_player.set_player("thrower".into(), PlayerAction::ThrowTeamMate);
        game.acting_player.has_passed = true;
        assert!(game.acting_player.acted());
        game.pass_coordinate = Some(FieldCoordinate { x: 8, y: 6 });

        let mut step = StepSwoop::new("fall".into());
        step.thrown_player_id = Some("thrown".into());
        step.thrown_player_coordinate = Some(FieldCoordinate { x: 4, y: 3 });
        step.thrown_player_state = Some(PlayerState::new(PS_STANDING));
        step.throw_scatter = true;
        step.using_swoop = Some(true);
        // coordinateTo already set → Java falls straight through the CLIENT_SWOOP wait.
        step.coordinate_to = Some(FieldCoordinate { x: 8, y: 6 });
        step.start(&mut game, &mut GameRng::new(0));

        let thrower_state = game.field_model.player_state("thrower").unwrap();
        assert_eq!(thrower_state.base(), PS_STANDING, "the thrower leaves MOVING for STANDING");
        assert!(!thrower_state.is_active(),
            "an acted thrower must be retired INACTIVE by changeActingPlayer");
        assert_eq!(game.acting_player.player_id.as_deref(), Some("thrown"),
            "the thrown player takes the acting slot");
        assert_eq!(game.acting_player.player_action, Some(PlayerAction::Swoop));
        assert_eq!(game.field_model.player_state("thrown").unwrap().base(), PS_MOVING,
            "the new acting player shows as MOVING");
        assert!(game.field_model.player_state("thrown").unwrap().is_active(),
            "the landing player stays ACTIVE (goblin bb2020 seed 9 i=248)");
        assert_eq!(game.acting_player.current_move, 6 - 3,
            "setCurrentMove(movementWithModifiers - 3)");
    }

    /// Java StepFactory: `mixed.ttm.StepSwoop` is the class of BB2016 and BB2020 games.
    #[test]
    fn the_driver_builds_this_class_for_bb2016_and_bb2020() {
        for rules in [Rules::Bb2016, Rules::Bb2020] {
            let step = crate::step::driver::make_step_for(StepId::Swoop, rules);
            assert!(step.type_name().contains("::mixed::ttm::step_swoop::"), "{rules:?}");
        }
    }

    /// Java mixed `executeStep`: no "use Swoop?" dialog -- straight to the swoop squares and
    /// a wait for CLIENT_SWOOP.
    #[test]
    fn the_step_waits_for_the_swoop_square_without_asking_to_use_the_skill() {
        let mut game = make_game();
        add_player(&mut game, "p1");
        let mut step = StepSwoop::new("fall".into());
        step.thrown_player_id = Some("p1".into());
        step.thrown_player_coordinate = Some(FieldCoordinate { x: 3, y: 3 });
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
        assert!(matches!(out.prompt, Some(AgentPrompt::SwoopTarget { .. })), "{:?}", out.prompt);
        assert!(game.dialog_parameter.is_none(), "no skill-use dialog before bb2025");
    }

    /// Java mixed CLIENT_SWOOP: the square is taken (un-mirrored for the away coach) and
    /// `executeSwoop()` runs the edition's SwoopBehaviour: one throw-in direction d6, DIRECTION
    /// published, no report and no re-roll offer.
    #[test]
    fn the_swoop_command_rolls_one_direction_die() {
        let mut game = make_game();
        add_player(&mut game, "p1");
        let mut step = StepSwoop::new("fall".into());
        step.thrown_player_id = Some("p1".into());
        step.thrown_player_coordinate = Some(FieldCoordinate { x: 3, y: 3 });
        game.team_home.players[0].starting_skills.push(
            ffb_model::model::skill_def::SkillWithValue { skill_id: ffb_model::enums::SkillId::Swoop, value: None });
        game.acting_player.set_player("p1".into(), PlayerAction::Swoop);
        let mut rng = GameRng::new(4);
        let out = step.handle_command(
            &Action::Swoop { coord: FieldCoordinate { x: 4, y: 3 } }, &mut game, &mut rng);
        assert_eq!(rng.call_count, 1);
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::Direction(_))));
        assert!(out.prompt.is_none());
    }

    /// Java mixed has no CLIENT_USE_SKILL and no CLIENT_USE_RE_ROLL case.
    #[test]
    fn use_skill_and_use_re_roll_are_not_taken() {
        let mut game = make_game();
        add_player(&mut game, "p1");
        let mut step = StepSwoop::new("fall".into());
        step.thrown_player_id = Some("p1".into());
        step.thrown_player_coordinate = Some(FieldCoordinate { x: 3, y: 3 });
        let mut rng = GameRng::new(4);
        for action in [
            Action::UseSkill { skill_id: ffb_model::enums::SkillId::Swoop, use_skill: false },
            Action::UseReRoll { use_reroll: true },
        ] {
            let out = step.handle_command(&action, &mut game, &mut rng);
            assert!(matches!(out.prompt, Some(AgentPrompt::SwoopTarget { .. })), "still waiting: {action:?}");
            assert!(step.using_swoop.is_none());
        }
        assert_eq!(rng.call_count, 0);
    }

    #[test]
    fn set_coordinate_from_accepted() {
        let mut step = StepSwoop::default();
        let c = FieldCoordinate { x: 1, y: 2 };
        assert!(step.set_parameter(&StepParameter::CoordinateFrom(Some(c))));
        assert_eq!(step.coordinate_from, Some(c));
    }

    #[test]
    fn set_coordinate_to_accepted() {
        let mut step = StepSwoop::default();
        let c = FieldCoordinate { x: 3, y: 4 };
        assert!(step.set_parameter(&StepParameter::CoordinateTo(c)));
        assert_eq!(step.coordinate_to, Some(c));
    }

    #[test]
    fn using_swoop_true_with_no_coord_to_publishes_using_swoop_true() {
        use ffb_model::model::player::Player;
        use ffb_model::enums::{PlayerType, PlayerGender};
        use std::collections::HashSet;
        let mut game = make_game();
        let p = Player {
            id: "p1".into(), name: "p1".into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        };
        game.team_home.players.push(p);
        game.field_model.set_player_coordinate("p1", FieldCoordinate { x: 5, y: 5 });
        let mut step = StepSwoop::new("fall".into());
        step.thrown_player_id = Some("p1".into());
        step.thrown_player_coordinate = Some(FieldCoordinate { x: 5, y: 5 });
        step.using_swoop = Some(true);
        // coordinate_to is None -> should publish UsingSwoop(true) and wait
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::UsingSwoop(true))));
    }
}
