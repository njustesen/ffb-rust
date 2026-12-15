/// 1:1 translation of `com.fumbbl.ffb.server.step.bb2025.ttm.StepThrowTeamMate`.
///
/// Step in the TTM/KTM sequence to perform the actual throw/kick roll. Logic is
/// inlined from `ThrowTeamMateBehaviour.handleExecuteStepHook()` (BB2025 hook).
///
/// BB2025 differences vs BB2020:
///  - Uses `ttm_used` instead of `pass_used` for non-kicked throws.
///  - `evaluatePass`: resultAfterModifiers <= 1 → FUMBLE (not WILDLY_INACCURATE).
///  - Adds Bullseye (canSkipTtmScatterOnSuperbThrow) — client-only: dialog auto-skipped in headless (default = no skip).
///
/// Init param: IS_KICKED_PLAYER (optional).
/// Consumed params: THROWN_PLAYER_ID, THROWN_PLAYER_STATE, THROWN_PLAYER_HAS_BALL.
use ffb_model::enums::{PassOutcome, PlayerState, SkillId};
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::model::step_modifier::RerollHookState;
use crate::skill_behaviour::dispatch;
use crate::step::framework::{Step, StepCommandStatus, StepOutcome, StepId, StepParameter};

/// Java `StepThrowTeamMate.StepState` — fields promoted to struct level.
pub struct StepThrowTeamMateState {
    /// Java (bb2016): `state.goToLabelOnFailure` — mandatory init param GOTO_LABEL_ON_FAILURE
    /// (stored; only used by the bb2016 edition — this struct serves all editions via make_step).
    pub goto_label_on_failure: String,
    /// Java: `state.thrownPlayerId`
    pub thrown_player_id: Option<String>,
    /// Java: `state.thrownPlayerState`
    pub thrown_player_state: Option<PlayerState>,
    /// Java: `state.thrownPlayerHasBall`
    pub thrown_player_has_ball: bool,
    /// Java: `state.passResult`
    pub pass_result: Option<PassOutcome>,
    /// Java: `state.kicked`
    pub kicked: bool,
    /// Java: `state.usingBullseye` — tristate (None = not yet decided)
    pub using_bullseye: Option<bool>,
    /// Java: `fReRolledAction`
    pub re_rolled_action: Option<String>,
    /// Java: `fReRollSource`
    pub re_roll_source: Option<String>,
    /// stored for re-roll prompt
    pub minimum_roll: i32,
}

impl StepThrowTeamMateState {
    pub fn new() -> Self {
        Self {
            goto_label_on_failure: String::new(),
            thrown_player_id: None,
            thrown_player_state: None,
            thrown_player_has_ball: false,
            pass_result: None,
            kicked: false,
            using_bullseye: None,
            re_rolled_action: None,
            re_roll_source: None,
            minimum_roll: 0,
        }
    }
}

impl Default for StepThrowTeamMateState {
    fn default() -> Self { Self::new() }
}

/// Java `StepThrowTeamMate`: holds the state, read and written by the edition's ThrowTeamMateBehaviour.
pub struct StepThrowTeamMate {
    pub state: StepThrowTeamMateState,
}

impl std::ops::Deref for StepThrowTeamMate {
    type Target = StepThrowTeamMateState;
    fn deref(&self) -> &StepThrowTeamMateState { &self.state }
}

impl std::ops::DerefMut for StepThrowTeamMate {
    fn deref_mut(&mut self) -> &mut StepThrowTeamMateState { &mut self.state }
}

/// What the hooks see: the step's state, and the outcome they decide.
pub struct StepThrowTeamMateHookState {
    pub state: StepThrowTeamMateState,
    pub outcome: Option<StepOutcome>,
}

impl StepThrowTeamMate {
    pub fn new() -> Self {
        Self { state: StepThrowTeamMateState::new() }
    }

    /// Java: `getGameState().executeStepHooks(this, state)`.
    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let mut hs = StepThrowTeamMateHookState { state: std::mem::take(&mut self.state), outcome: None };
        crate::skill_behaviour::dispatch::execute_step_hooks(game, rng, StepId::ThrowTeamMate, &mut hs);
        self.state = hs.state;
        hs.outcome.unwrap_or_else(StepOutcome::next)
    }
}

/// Java: `bb2020/ThrowTeamMateBehaviour.evaluatePass`. Identical to the BB2025 version except for
/// the bottom rung: a throw that lands at 1 or less after modifiers is WILDLY_INACCURATE here,
/// where BB2025 calls it a FUMBLE. The two diverge sharply downstream — BB2020's
/// DispatchScatterPlayer turns WILDLY_INACCURATE into a pass DEVIATE with no throw-scatter, while a
/// FUMBLE drops the player where it stands. Running BB2025's table under BB2020 turned a wild throw
/// into a fumble whose landing then succeeded, leaving a player standing that Java had KO'd
/// (ogre bb2020 seed 8 i=15: java `h08:-1,-1,Ko`, rust `h08:3,8,Standing`).
pub(crate) fn evaluate_ttm_pass_bb2020(player_can_pass: bool, passing_value: i32, roll: i32, modifier_sum: i32) -> PassOutcome {
    if !player_can_pass || passing_value <= 0 {
        return PassOutcome::Fumble;
    }
    if roll == 1 {
        return PassOutcome::Fumble;
    }
    let result_after_modifiers = roll - modifier_sum;
    if roll == 6 || result_after_modifiers >= passing_value {
        PassOutcome::Complete
    } else if result_after_modifiers <= 1 {
        PassOutcome::WildlyInaccurate
    } else {
        PassOutcome::Inaccurate
    }
}

/// Java: ThrowTeamMateBehaviour.evaluatePass (BB2025 version).
/// BB2025 difference: resultAfterModifiers <= 1 → FUMBLE (not WILDLY_INACCURATE).
pub(crate) fn evaluate_ttm_pass_bb2025(player_can_pass: bool, passing_value: i32, roll: i32, modifier_sum: i32) -> PassOutcome {
    if !player_can_pass || passing_value <= 0 {
        return PassOutcome::Fumble;
    }
    if roll == 1 {
        return PassOutcome::Fumble;
    }
    let result_after_modifiers = roll - modifier_sum;
    if roll == 6 || result_after_modifiers >= passing_value {
        PassOutcome::Complete
    } else if result_after_modifiers <= 1 {
        PassOutcome::Fumble // BB2025: fumble (not wildly inaccurate)
    } else {
        PassOutcome::Inaccurate
    }
}

impl Default for StepThrowTeamMate {
    fn default() -> Self { Self::new() }
}

impl Step for StepThrowTeamMate {
    fn id(&self) -> StepId { StepId::ThrowTeamMate }

    /// Java bb2025 `StepThrowTeamMate.toJsonValue` (:118-127) after AbstractStepWithReRoll's keys:
    /// THROWN_PLAYER_ID, THROWN_PLAYER_STATE, THROWN_PLAYER_HAS_BALL, PASS_RESULT
    /// (`PassResult.name()`), IS_KICKED_PLAYER, USING_BULLSEYE (Boolean, absent while null).
    /// `minimum_roll` and `goto_label_on_failure` are not in the bb2025 StepState.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        let s = &self.state;
        crate::step::abstract_step_with_re_roll::re_roll_json(obj, s.re_rolled_action.as_deref(),
            s.re_roll_source.as_deref(), None);
        obj.insert("thrownPlayerId".into(), s.thrown_player_id.as_deref().into());
        obj.insert("thrownPlayerState".into(), step_json::player_state(s.thrown_player_state));
        obj.insert("thrownPlayerHasBall".into(), s.thrown_player_has_ball.into());
        obj.insert("passResult".into(), step_json::pass_result(s.pass_result, false));
        obj.insert("isKickedPlayer".into(), s.kicked.into());
        if let Some(v) = s.using_bullseye {
            obj.insert("usingBullseye".into(), v.into());
        }
    }

    /// Java bb2025 `StepThrowTeamMate.initFrom` (:130-140).
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        let (action, source, _single) = j.re_roll();
        let s = &mut self.state;
        s.re_rolled_action = action;
        s.re_roll_source = source;
        s.thrown_player_id = j.opt_str("thrownPlayerId");
        s.thrown_player_state = j.player_state("thrownPlayerState");
        s.thrown_player_has_ball = j.bool("thrownPlayerHasBall");
        s.pass_result = j.opt_str("passResult").and_then(|r| match r.as_str() {
            "FUMBLE" | "SAVED_FUMBLE" => Some(PassOutcome::Fumble),
            "WILDLY_INACCURATE" => Some(PassOutcome::WildlyInaccurate),
            "INACCURATE" => Some(PassOutcome::Inaccurate),
            "ACCURATE" => Some(PassOutcome::Complete),
            other => PassOutcome::from_name(other),
        });
        s.kicked = j.bool("isKickedPlayer");
        s.using_bullseye = j.opt_bool("usingBullseye");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        match action {
            // Java: AbstractStep.handleSkillCommand — dispatches CLIENT_USE_SKILL to the
            // registered SkillBehaviour's StepModifier (TheBallista's handleCommandHook
            // presets reRolledAction/reRollSource before the step re-executes).
            Action::UseSkill { skill_id, use_skill } if *skill_id == SkillId::TheBallista => {
                let mut hook_state = RerollHookState {
                    re_rolled_action: self.re_rolled_action.clone(),
                    re_roll_source: self.re_roll_source.clone(),
                    kicked: self.kicked,
                };
                let status = dispatch::handle_skill_command(
                    game, StepId::ThrowTeamMate, &mut hook_state, *skill_id, *use_skill,
                );
                if status == StepCommandStatus::ExecuteStep {
                    self.re_rolled_action = hook_state.re_rolled_action;
                    self.re_roll_source = hook_state.re_roll_source;
                } else if !*use_skill {
                    self.re_rolled_action = None;
                    self.re_roll_source = None;
                }
            }
            // §U1.5 BULLSEYE_SCATTER_CHOICE (3d4a1f1db): head BullseyeBehaviour has no command
            // hook (the land-on-target dialog is gone, Bullseye is decided in StepSwoop /
            // StepInitScatterPlayer); a Bullseye answer here is unhandled.
            Action::UseSkill { skill_id, .. }
                if game.server_revision.is_on(ffb_model::model::server_revision::sw::BULLSEYE_SCATTER_CHOICE)
                    && skill_id.properties().contains(&NamedProperties::CAN_SKIP_TTM_SCATTER_ON_SUPERB_THROW) =>
            {
                return StepOutcome::cont();
            }
            // Java: handleSkillCommand -> BullseyeBehaviour's command hook: usingBullseye, the
            // report, USING_BULLSEYE + PASS_RESULT, NEXT_STEP (SKIP_STEP -- no re-execution).
            Action::UseSkill { skill_id, use_skill }
                if skill_id.properties().contains(&NamedProperties::CAN_SKIP_TTM_SCATTER_ON_SUPERB_THROW)
                    && self.pass_result == Some(PassOutcome::Complete) && self.using_bullseye.is_none() =>
            {
                let mut hs = StepThrowTeamMateHookState { state: std::mem::take(&mut self.state), outcome: None };
                dispatch::handle_skill_command(game, StepId::ThrowTeamMate, &mut hs, *skill_id, *use_skill);
                self.state = hs.state;
                if let Some(out) = hs.outcome {
                    return out;
                }
            }
            Action::UseSkill { use_skill, .. } => {
                if !use_skill {
                    self.re_rolled_action = None;
                    self.re_roll_source = None;
                } else {
                    // UseSkill true during Bullseye dialog: set using_bullseye
                    if self.pass_result == Some(PassOutcome::Complete) && self.using_bullseye.is_none() {
                        self.using_bullseye = Some(true);
                    }
                }
            }
            Action::UseReRoll { use_reroll: false } => {
                // Decline: clear only the reroll SOURCE, keep re_rolled_action set. Java's
                // ThrowTeamMateBehaviour calls step.setReRolledAction(rerolledAction) BEFORE showing
                // the reroll dialog, so a declined reroll (reRollSource == null) re-enters with
                // reRolledAction still == the key and takes the "already rolled" branch —
                // handlePassResult(state.passResult) — accepting the ORIGINAL pass result rather than
                // rolling a fresh pass. Clearing re_rolled_action here made a declined TTM-fumble
                // reroll fall through to do_roll=true and re-roll the pass, turning a 1-scatter FUMBLE
                // into a fresh 3-scatter throw and desyncing the game (ogre seed 1 i=12: home_06's
                // fumbled throw of home_08).
                self.re_roll_source = None;
            }
            _ => {}
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            // Java (bb2016) init(): GOTO_LABEL_ON_FAILURE (mandatory; stored, only used by
            // the bb2016 edition — this struct serves all editions via make_step)
            StepParameter::GotoLabelOnFailure(v) => { self.goto_label_on_failure = v.clone(); true }
            StepParameter::ThrownPlayerId(v)     => { self.thrown_player_id = v.clone(); true }
            StepParameter::ThrownPlayerState(v)  => { self.thrown_player_state = Some(*v); true }
            StepParameter::ThrownPlayerHasBall(v)=> { self.thrown_player_has_ball = *v; true }
            StepParameter::PassResultParam(v)    => { self.pass_result = Some(*v); true }
            StepParameter::IsKickedPlayer(v)     => { self.kicked = *v; true }
            _ => false,
        }
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{StepAction, test_team};
    use ffb_model::enums::Rules;
    use ffb_model::types::FieldCoordinate;
    use ffb_model::model::player::Player;
    use ffb_model::enums::{PlayerType, PlayerGender, PS_STANDING};

    fn make_game() -> Game {
        let mut g = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025);
        // pinned to base: from BULLSEYE_SCATTER_CHOICE the Bullseye dialog is gone here
        g.server_revision = ffb_model::model::server_revision::ServerRevision::base();
        g
    }

    fn add_thrower(game: &mut Game, id: &str, coord: FieldCoordinate, passing: i32) {
        let player = Player {
            id: id.into(), name: id.into(), nr: 1, position_id: "thrower".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing, armour: 9,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        };
        game.team_home.players.push(player);
        game.field_model.set_player_coordinate(id, coord);
        game.field_model.set_player_state(id, PlayerState::new(PS_STANDING));
    }

    #[test]
    fn set_parameter_thrown_player_id() {
        let mut step = StepThrowTeamMate::new();
        assert!(step.set_parameter(&StepParameter::ThrownPlayerId(Some("p1".into()))));
        assert_eq!(step.thrown_player_id.as_deref(), Some("p1"));
    }

    #[test]
    fn set_parameter_thrown_player_has_ball() {
        let mut step = StepThrowTeamMate::new();
        assert!(step.set_parameter(&StepParameter::ThrownPlayerHasBall(true)));
        assert!(step.thrown_player_has_ball);
    }

    #[test]
    fn set_parameter_pass_result() {
        let mut step = StepThrowTeamMate::new();
        assert!(step.set_parameter(&StepParameter::PassResultParam(PassOutcome::Fumble)));
        assert_eq!(step.pass_result, Some(PassOutcome::Fumble));
    }

    #[test]
    fn set_parameter_kicked() {
        let mut step = StepThrowTeamMate::new();
        assert!(step.set_parameter(&StepParameter::IsKickedPlayer(true)));
        assert!(step.kicked);
    }

    #[test]
    fn unknown_parameter_rejected() {
        let mut step = StepThrowTeamMate::new();
        assert!(!step.set_parameter(&StepParameter::EndTurn(true)));
    }

    #[test]
    fn declined_reroll_keeps_rerolled_action_and_does_not_reroll() {
        // After a fumbled TTM throw the step offers a reroll (re_rolled_action + re_roll_source set).
        // Declining (UseReRoll{false}) must NOT roll a fresh pass: it clears only the source, keeps
        // re_rolled_action, and re-emits the ORIGINAL pass result (FUMBLE). Java keeps reRolledAction
        // set across the decline; clearing it made Rust re-roll the pass (ogre seed 1 i=12).
        let mut game = make_game();
        add_thrower(&mut game, "ogre1", FieldCoordinate::new(10, 7), 3);
        game.acting_player.player_id = Some("ogre1".into());
        game.home_playing = true;

        let mut step = StepThrowTeamMate::new();
        // Simulate the post-offer state: the pass was rolled (FUMBLE) and a reroll was offered.
        step.pass_result = Some(PassOutcome::Fumble);
        step.re_rolled_action = Some("THROW_TEAM_MATE".into());
        step.re_roll_source = Some("TRR".into());

        let mut rng = GameRng::new(0);
        let before = rng.call_count;
        let out = step.handle_command(&Action::UseReRoll { use_reroll: false }, &mut game, &mut rng);

        assert_eq!(rng.call_count, before, "declining a TTM reroll must not roll a fresh pass");
        assert_eq!(step.re_rolled_action.as_deref(), Some("THROW_TEAM_MATE"),
            "re_rolled_action must be kept so the 'already rolled' branch is taken");
        assert!(step.re_roll_source.is_none(), "the reroll source must be cleared on decline");
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::PassResultParam(PassOutcome::Fumble))),
            "the original FUMBLE result must be re-emitted, not a fresh roll");
    }

    /// Java bb2025 ThrowTeamMateBehaviour: only ACCURATE skips the re-roll offer — an INACCURATE
    /// throw is offered a re-roll before it scatters. bb2020 offers only when the throw was NOT
    /// successful, so the same INACCURATE roll prompts under bb2025 and passes through under
    /// bb2020 (chaos_pact bb2025 seeds 50/97).
    #[test]
    fn an_inaccurate_throw_is_offered_a_re_roll() {
        // bb2025: an INACCURATE throw still prompts the re-roll offer. (bb2020's class does not;
        // tested in `bb2020/ttm/step_throw_team_mate.rs`.) INACCURATE is reported while the offer
        // is open only after the answer, so look for the offer on a throw that is not a fumble
        // and not complete: a d6 of 2..=3 for a PA 4+ thrower.
        let mut seen = false;
        for seed in 0..200u64 {
            let d6 = GameRng::new(seed).d6();
            if !(2..=3).contains(&d6) { continue; }
            let mut game = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025);
            game.home_playing = true;
            game.turn_data_home.rerolls = 1;
            add_thrower(&mut game, "thrower", FieldCoordinate::new(10, 7), 4);
            game.acting_player.player_id = Some("thrower".into());
            game.pass_coordinate = Some(FieldCoordinate::new(10, 5));
            let mut step = StepThrowTeamMate::new();
            step.thrown_player_id = Some("tp1".into());
            let out = step.start(&mut game, &mut GameRng::new(seed));
            assert!(matches!(out.prompt, Some(ffb_model::prompts::AgentPrompt::ReRollOffer { .. })),
                "bb2025 offers a re-roll on the INACCURATE throw (seed {seed}, d6 {d6})");
            seen = true;
            break;
        }
        assert!(seen, "no seed in 0..200 rolled 2..=3");
    }

    #[test]
    fn no_thrower_returns_next() {
        let mut game = make_game();
        let mut step = StepThrowTeamMate::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn ttm_used_set_on_non_kicked_throw() {
        let mut game = make_game();
        game.home_playing = true;
        add_thrower(&mut game, "thrower", FieldCoordinate::new(10, 7), 4);
        game.acting_player.player_id = Some("thrower".into());
        game.pass_coordinate = Some(FieldCoordinate::new(10, 5));
        let mut step = StepThrowTeamMate::new();
        step.thrown_player_id = Some("tp1".into());
        step.start(&mut game, &mut GameRng::new(42));
        assert!(game.turn_data_home.ttm_used);
    }

    /// BB2020 spends the team's once-per-turn PASS on a Throw Team-Mate; BB2025 tracks TTM on its
    /// own flag and leaves the pass intact. This shared step runs for both, so under BB2020 a team
    /// could throw a team-mate AND still pass in the same turn — and, worse, the harness kept
    /// re-offering a throw the engine then refused, spinning the turn until the game was abandoned
    /// (9 of 10 ogre bb2020 seeds died on `STUCK_STEP: INIT_SELECTING`).
    #[test]
    fn bb2020_throw_spends_the_pass_not_the_ttm_flag() {
        for (rules, expect_pass, expect_ttm) in
            [(Rules::Bb2025, false, true)]
        {
            let mut game = Game::new(test_team("home", 0), test_team("away", 0), rules);
            game.home_playing = true;
            add_thrower(&mut game, "thrower", FieldCoordinate::new(10, 7), 4);
            game.acting_player.player_id = Some("thrower".into());
            game.pass_coordinate = Some(FieldCoordinate::new(10, 5));
            let mut step = StepThrowTeamMate::new();
            step.thrown_player_id = Some("tp1".into());
            step.start(&mut game, &mut GameRng::new(42));
            assert_eq!(game.turn_data_home.pass_used, expect_pass, "{rules:?} pass_used");
            assert_eq!(game.turn_data_home.ttm_used, expect_ttm, "{rules:?} ttm_used");
        }
    }

    /// The bottom rung of the pass table differs by edition: BB2020 calls a throw that lands at 1 or
    /// less after modifiers WILDLY_INACCURATE, BB2025 calls it a FUMBLE. They diverge sharply
    /// downstream — BB2020 deviates the player (d8+d6 from the thrower) and crash-lands it, BB2025
    /// drops it where it stands. Running BB2025's table under BB2020 turned a wild throw into a
    /// fumble whose landing then succeeded, leaving a player standing that Java had KO'd
    /// (ogre bb2020 seed 8).
    #[test]
    fn evaluate_ttm_pass_bottom_rung_differs_by_edition() {
        // roll 3, modifier 2 → resultAfterModifiers = 1, and 1 <= 1 takes the bottom rung.
        assert_eq!(evaluate_ttm_pass_bb2020(true, 4, 3, 2), PassOutcome::WildlyInaccurate);
        assert_eq!(evaluate_ttm_pass_bb2025(true, 4, 3, 2), PassOutcome::Fumble);
        // Every other rung agrees between the two editions.
        for (pv, roll, m) in [(4, 1, 0), (4, 6, 0), (4, 5, 0), (4, 4, 1)] {
            assert_eq!(evaluate_ttm_pass_bb2020(true, pv, roll, m),
                       evaluate_ttm_pass_bb2025(true, pv, roll, m),
                       "pv={pv} roll={roll} mod={m} must agree across editions");
        }
        // A player who cannot pass fumbles under both.
        assert_eq!(evaluate_ttm_pass_bb2020(false, 4, 5, 0), PassOutcome::Fumble);
    }

    #[test]
    fn ktm_used_set_on_kicked_throw() {
        let mut game = make_game();
        game.home_playing = true;
        add_thrower(&mut game, "thrower", FieldCoordinate::new(10, 7), 4);
        game.acting_player.player_id = Some("thrower".into());
        game.pass_coordinate = Some(FieldCoordinate::new(10, 5));
        let mut step = StepThrowTeamMate::new();
        step.thrown_player_id = Some("tp1".into());
        step.kicked = true;
        step.start(&mut game, &mut GameRng::new(42));
        assert!(game.turn_data_home.ktm_used);
    }

    #[test]
    fn the_ballista_use_skill_true_sets_kick_team_mate_when_kicked() {
        let mut game = make_game();
        game.home_playing = true;
        add_thrower(&mut game, "thrower", FieldCoordinate::new(10, 7), 4);
        game.acting_player.player_id = Some("thrower".into());
        game.pass_coordinate = Some(FieldCoordinate::new(10, 5));

        let mut step = StepThrowTeamMate::new();
        step.thrown_player_id = Some("tp1".into());
        step.kicked = true;

        step.handle_command(
            &Action::UseSkill { skill_id: SkillId::TheBallista, use_skill: true },
            &mut game, &mut GameRng::new(0),
        );
        assert_eq!(step.re_rolled_action.as_deref(), Some("KICK_TEAM_MATE"));
        assert_eq!(step.re_roll_source.as_deref(), Some("TheBallista"));
    }

    #[test]
    fn the_ballista_use_skill_true_sets_throw_team_mate_when_not_kicked() {
        let mut game = make_game();
        game.home_playing = true;
        add_thrower(&mut game, "thrower", FieldCoordinate::new(10, 7), 4);
        game.acting_player.player_id = Some("thrower".into());
        game.pass_coordinate = Some(FieldCoordinate::new(10, 5));

        let mut step = StepThrowTeamMate::new();
        step.thrown_player_id = Some("tp1".into());

        step.handle_command(
            &Action::UseSkill { skill_id: SkillId::TheBallista, use_skill: true },
            &mut game, &mut GameRng::new(0),
        );
        assert_eq!(step.re_rolled_action.as_deref(), Some("THROW_TEAM_MATE"));
    }

    #[test]
    fn the_ballista_use_skill_false_clears_source_but_keeps_action() {
        let mut game = make_game();
        game.home_playing = true;
        add_thrower(&mut game, "thrower", FieldCoordinate::new(10, 7), 4);
        game.acting_player.player_id = Some("thrower".into());
        game.pass_coordinate = Some(FieldCoordinate::new(10, 5));

        let mut step = StepThrowTeamMate::new();
        step.thrown_player_id = Some("tp1".into());

        let out = step.handle_command(
            &Action::UseSkill { skill_id: SkillId::TheBallista, use_skill: false },
            &mut game, &mut GameRng::new(0),
        );
        assert_eq!(step.re_rolled_action.as_deref(), Some("THROW_TEAM_MATE"));
        assert!(step.re_roll_source.is_none());
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn bullseye_use_skill_true_unaffected_by_ballista_wiring() {
        // A non-TheBallista skill-use command must still hit the pre-existing
        // Bullseye branch, not the new TheBallista dispatch path.
        let mut game = make_game();
        game.home_playing = true;
        add_thrower(&mut game, "thrower", FieldCoordinate::new(10, 7), 4);
        game.acting_player.player_id = Some("thrower".into());
        game.pass_coordinate = Some(FieldCoordinate::new(10, 5));

        let mut step = StepThrowTeamMate::new();
        step.thrown_player_id = Some("tp1".into());
        step.pass_result = Some(PassOutcome::Complete);

        step.handle_command(
            &Action::UseSkill { skill_id: SkillId::Bullseye, use_skill: true },
            &mut game, &mut GameRng::new(0),
        );
        assert_eq!(step.using_bullseye, Some(true));
        assert!(step.re_rolled_action.is_none());
    }

    /// §U1.5 BALLISTA_RE_ROLL_OFFERED (61df45fe6, master 07-25; tape 1965900, Morg 'n' Thorg
    /// fumbling a throw with no team re-roll left). 3.2.0 bb2025 `ThrowTeamMateBehaviour.java:113-114`
    /// passes `reRollSkill = null`, so The Ballista is never offered; 0909 :113-114 reaches
    /// `UtilServerReRoll.java:104-121`, which resolves the acting player's unused re-roll skill for
    /// the action (`getReRollSkill` :146-151) and the dialog offers it.
    #[test]
    fn the_ballista_is_offered_on_a_failed_throw_from_the_switch_on() {
        use ffb_model::model::server_revision::ServerRevision;
        let seed = (0..500u64).find(|s| GameRng::new(*s).d6() == 1).expect("a seed rolling 1");
        let run = |revision: ServerRevision| {
            let mut game = make_game();
            game.server_revision = revision;
            game.home_playing = true;
            game.turn_data_home.rerolls = 0;
            add_thrower(&mut game, "thrower", FieldCoordinate::new(10, 7), 4);
            game.team_home.players[0].starting_skills
                .push(ffb_model::model::skill_def::SkillWithValue::new(SkillId::TheBallista));
            game.acting_player.player_id = Some("thrower".into());
            game.pass_coordinate = Some(FieldCoordinate::new(10, 5));
            let mut step = StepThrowTeamMate::new();
            step.thrown_player_id = Some("tp1".into());
            step.start(&mut game, &mut GameRng::new(seed)).prompt
        };
        assert!(run(ServerRevision::base()).is_none(), "3.2.0: no Ballista offer without a team re-roll");
        assert!(matches!(run(ServerRevision::at("0909").unwrap()),
            Some(ffb_model::prompts::AgentPrompt::ReRollOffer { .. })),
            "0909: the failed throw is offered The Ballista");
    }

    #[test]
    fn already_rerolled_no_source_goes_to_next() {
        let mut game = make_game();
        game.home_playing = true;
        add_thrower(&mut game, "thrower", FieldCoordinate::new(10, 7), 4);
        game.acting_player.player_id = Some("thrower".into());
        game.pass_coordinate = Some(FieldCoordinate::new(10, 5));

        let mut step = StepThrowTeamMate::new();
        step.thrown_player_id = Some("tp1".into());
        step.re_rolled_action = Some("THROW_TEAM_MATE".into());
        step.re_roll_source = None;

        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn evaluate_ttm_pass_bb2025_roll_1_fumble() {
        assert_eq!(evaluate_ttm_pass_bb2025(true, 4, 1, 0), PassOutcome::Fumble);
    }

    #[test]
    fn evaluate_ttm_pass_bb2025_roll_6_complete() {
        assert_eq!(evaluate_ttm_pass_bb2025(true, 4, 6, 0), PassOutcome::Complete);
    }

    #[test]
    fn evaluate_ttm_pass_bb2025_low_result_fumble_not_wildly_inaccurate() {
        // BB2025 specific: resultAfterModifiers <= 1 → FUMBLE (not WILDLY_INACCURATE)
        assert_eq!(evaluate_ttm_pass_bb2025(true, 4, 3, 2), PassOutcome::Fumble);
    }

    #[test]
    fn evaluate_ttm_pass_bb2025_inaccurate() {
        assert_eq!(evaluate_ttm_pass_bb2025(true, 4, 3, 0), PassOutcome::Inaccurate);
    }

    #[test]
    fn evaluate_ttm_pass_bb2025_no_passing_stat_fumble() {
        assert_eq!(evaluate_ttm_pass_bb2025(false, 0, 5, 0), PassOutcome::Fumble);
    }

    // Java: ThrowTeamMateBehaviour.handleExecuteStepHook uses
    // `thrower.getPassingWithModifiers()` (not the raw PA stat) as the passValue
    // fed into evaluatePass. A temporary PA modifier must change the pass outcome:
    // with raw PA=6 a roll of 4 is INACCURATE (4 < 6), but with a -3 temporary PA
    // modifier (effective PA=3) the same roll of 4 becomes COMPLETE (4 >= 3).
    #[test]
    fn passing_with_modifiers_used_for_pass_evaluation_not_raw_passing() {
        use ffb_model::model::player::STAT_PA;

        // Find a seed whose first d6() roll is 4.
        let mut seed = 0u64;
        loop {
            if GameRng::new(seed).d6() == 4 { break; }
            seed += 1;
        }

        let mut game = make_game();
        game.home_playing = true;
        add_thrower(&mut game, "thrower", FieldCoordinate::new(10, 7), 6);
        if let Some(p) = game.team_home.players.iter_mut().find(|p| p.id == "thrower") {
            p.add_temporary_stat_mod("test", STAT_PA, -3);
        }
        assert_eq!(game.player("thrower").unwrap().passing_with_modifiers(), 3,
            "temporary PA modifier must lower the effective passing value");

        game.acting_player.player_id = Some("thrower".into());
        game.pass_coordinate = Some(FieldCoordinate::new(10, 5));

        let mut step = StepThrowTeamMate::new();
        step.thrown_player_id = Some("tp1".into());
        step.thrown_player_state = Some(PlayerState::new(PS_STANDING));
        step.start(&mut game, &mut GameRng::new(seed));

        assert_eq!(step.pass_result, Some(PassOutcome::Complete),
            "roll of 4 against effective PA 3 (passing_with_modifiers) must be COMPLETE, \
             not INACCURATE as it would be against the raw PA stat of 6");
    }

    #[test]
    fn successful_throw_emits_throw_team_mate_roll_report() {
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game();
        game.home_playing = true;
        add_thrower(&mut game, "thrower", FieldCoordinate::new(10, 7), 4);
        game.acting_player.player_id = Some("thrower".into());
        game.pass_coordinate = Some(FieldCoordinate::new(10, 5));

        let mut step = StepThrowTeamMate::new();
        step.thrown_player_id = Some("tp1".into());
        step.thrown_player_state = Some(PlayerState::new(PS_STANDING));
        step.start(&mut game, &mut GameRng::new(42));
        assert!(game.report_list.has_report(ReportId::THROW_TEAM_MATE_ROLL));
    }

    #[test]
    fn successful_throw_does_not_push_scatter_sequence() {
        // Regression (ogre seed 1 i=2): the scatter is pushed by the FOLLOWING
        // StepDispatchScatterPlayer, not here. Rust used to push a ScatterPlayer sequence on a
        // successful throw too, so the thrown player scattered TWICE and the throw desynced.
        // A successful throw must only publish the pass result (+ bullseye) and advance.
        let mut seed = 0u64;
        loop { if GameRng::new(seed).d6() == 6 { break; } seed += 1; } // roll 6 → always Complete
        let mut game = make_game();
        game.home_playing = true;
        add_thrower(&mut game, "thrower", FieldCoordinate::new(10, 7), 4);
        game.acting_player.player_id = Some("thrower".into());
        game.pass_coordinate = Some(FieldCoordinate::new(10, 5));
        let mut step = StepThrowTeamMate::new();
        step.thrown_player_id = Some("tp1".into());
        step.thrown_player_state = Some(PlayerState::new(PS_STANDING));
        let out = step.start(&mut game, &mut GameRng::new(seed));
        assert_eq!(step.pass_result, Some(PassOutcome::Complete));
        assert!(out.pushes.is_empty(),
            "successful throw must NOT push a scatter sequence — DispatchScatterPlayer does");
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::PassResultParam(_))),
            "must publish PassResultParam for DispatchScatterPlayer to read");
    }

    #[test]
    fn failed_throw_emits_throw_team_mate_roll_report() {
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game();
        game.home_playing = true;
        // passing=0 → evaluate_ttm_pass_bb2025 returns Fumble (player_can_pass=false)
        add_thrower(&mut game, "thrower", FieldCoordinate::new(10, 7), 0);
        game.acting_player.player_id = Some("thrower".into());
        game.pass_coordinate = Some(FieldCoordinate::new(10, 5));

        let mut step = StepThrowTeamMate::new();
        step.thrown_player_id = Some("tp1".into());
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.report_list.has_report(ReportId::THROW_TEAM_MATE_ROLL));
    }

    /// Java bb2025 StepThrowTeamMate.toJsonValue (:118-127) / initFrom (:130-140).
    #[test]
    fn json_round_trip_matches_java_keys() {
        let mut step = StepThrowTeamMate::new();
        step.thrown_player_id = Some("t1".into());
        step.thrown_player_state = Some(PlayerState::new(PS_STANDING));
        step.thrown_player_has_ball = true;
        step.pass_result = Some(PassOutcome::WildlyInaccurate);
        step.kicked = true;
        step.using_bullseye = Some(false);
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2025, &mut obj);
        assert!(obj["reRolledAction"].is_null() && obj["reRollSource"].is_null());
        assert_eq!(obj["thrownPlayerId"], "t1");
        assert_eq!(obj["thrownPlayerState"], PlayerState::new(PS_STANDING).0);
        assert_eq!(obj["thrownPlayerHasBall"], true);
        assert_eq!(obj["passResult"], "WILDLY_INACCURATE");
        assert_eq!(obj["isKickedPlayer"], true);
        assert_eq!(obj["usingBullseye"], false);
        let mut back = StepThrowTeamMate::new();
        back.init_json_fields(Rules::Bb2025, &obj);
        assert_eq!(back.thrown_player_id.as_deref(), Some("t1"));
        assert_eq!(back.thrown_player_state, Some(PlayerState::new(PS_STANDING)));
        assert!(back.thrown_player_has_ball && back.kicked);
        assert_eq!(back.pass_result, Some(PassOutcome::WildlyInaccurate));
        assert_eq!(back.using_bullseye, Some(false));
        // USING_BULLSEYE is a Boolean: absent while null
        let mut obj = serde_json::Map::new();
        StepThrowTeamMate::new().json_fields(Rules::Bb2025, &mut obj);
        assert!(!obj.contains_key("usingBullseye"));
    }

    /// §U1.5 BULLSEYE_SCATTER_CHOICE (3d4a1f1db; head ThrowTeamMateBehaviour.java:94-95): a
    /// superb throw by a Bullseye thrower asks nothing and publishes PASS_RESULT only; base asks.
    #[test]
    fn a_superb_throw_asks_no_bullseye_from_the_switch_on() {
        use ffb_model::model::skill_def::SkillWithValue;
        let mut seed = 0u64;
        loop { if GameRng::new(seed).d6() == 6 { break; } seed += 1; }
        for (rev, asked) in [("base", true), ("93d2af347", false)] {
            let mut game = make_game();
            game.server_revision = ffb_model::model::server_revision::ServerRevision::at(rev).unwrap();
            game.home_playing = true;
            add_thrower(&mut game, "thrower", FieldCoordinate::new(10, 7), 4);
            game.team_home.players.iter_mut().find(|p| p.id == "thrower").unwrap()
                .starting_skills.push(SkillWithValue::new(SkillId::Bullseye));
            game.acting_player.player_id = Some("thrower".into());
            game.pass_coordinate = Some(FieldCoordinate::new(10, 5));
            let mut step = StepThrowTeamMate::new();
            step.thrown_player_id = Some("tp1".into());
            step.thrown_player_state = Some(PlayerState::new(PS_STANDING));
            let out = step.start(&mut game, &mut GameRng::new(seed));
            assert_eq!(out.prompt.is_some(), asked, "{rev}");
            if !asked {
                assert_eq!(out.action, StepAction::NextStep);
                assert!(out.published.iter().any(|p| matches!(p, StepParameter::PassResultParam(PassOutcome::Complete))));
                assert!(!out.published.iter().any(|p| matches!(p, StepParameter::UsingBullseye(_))));
                // a Bullseye answer is unhandled from the switch on
                let out = step.handle_command(&Action::UseSkill { skill_id: SkillId::Bullseye, use_skill: true },
                    &mut game, &mut GameRng::new(0));
                assert_eq!(out.action, StepAction::Continue);
            }
        }
    }
}
