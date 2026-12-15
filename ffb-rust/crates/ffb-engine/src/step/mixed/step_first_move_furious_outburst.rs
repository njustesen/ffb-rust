/// 1:1 translation of `com.fumbbl.ffb.server.step.mixed.StepFirstMoveFuriousOutburst`.
///
/// First teleport move in the Furious Outburst sequence.
/// Needs `GOTO_LABEL_ON_END` init parameter.
///
/// Java logic (executeStep):
///   - CONTINUE by default.
///   - If `end_player_action`:
///     - If player has acted → report SkillWasted.
///     - Cancel target selection → GOTO goto_label_on_end.
///   - If `coordinate` not yet chosen:
///     - Set defender, mark target, compute eligible squares, show MoveSquares.
///     - `with_ball` = acting player has ball.
///   - If `coordinate` chosen:
///     - Animate TRICKSTER move, teleport player, commit target selection.
///     - Publish USING_STAB=true.
///     - If `with_ball`: move ball too.
///     - `bounceBall()` → maybe SCATTER_BALL.
///     - → NEXT_STEP.
///
/// Java fields: `eligibleSquares`, `endPlayerAction`, `withBall`,
///              `goToLabelOnEnd`, `coordinate`.
use std::collections::HashSet;
use ffb_model::types::{FieldCoordinate, MoveSquare};
use ffb_model::model::game::Game;
use ffb_model::model::property::NamedProperties;
use ffb_model::report::mixed::report_skill_wasted::ReportSkillWasted;
use ffb_model::util::util_cards::UtilCards;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome, StepId, StepParameter, CatchScatterThrowInMode};

/// Java: `StepFirstMoveFuriousOutburst` (mixed, BB2020 + BB2025).
pub struct StepFirstMoveFuriousOutburst {
    /// Java: `eligibleSquares`
    pub eligible_squares: HashSet<FieldCoordinate>,
    /// Java: `endPlayerAction`
    pub end_player_action: bool,
    /// Java: `withBall`
    pub with_ball: bool,
    /// Java: `goToLabelOnEnd` (mandatory init param)
    pub goto_label_on_end: String,
    /// Java: `coordinate` — the teleport destination once chosen
    pub coordinate: Option<FieldCoordinate>,
}

impl StepFirstMoveFuriousOutburst {
    pub fn new(goto_label_on_end: impl Into<String>) -> Self {
        Self {
            eligible_squares: HashSet::new(),
            end_player_action: false,
            with_ball: false,
            goto_label_on_end: goto_label_on_end.into(),
            coordinate: None,
        }
    }

    fn bounce_ball(&self, game: &Game) -> Option<StepParameter> {
        let coord = self.coordinate?;
        if !self.with_ball && game.field_model.ball_coordinate == Some(coord) && game.field_model.ball_moving {
            Some(StepParameter::CatchScatterThrowInMode(CatchScatterThrowInMode::ScatterBall))
        } else {
            None
        }
    }

    fn execute_step(&mut self, game: &mut Game) -> StepOutcome {
        if self.end_player_action {
            // Java: if (actingPlayer.hasActed()) getResult().addReport(new ReportSkillWasted(actingPlayer.getPlayerId(), skill))
            // Java: `actingPlayer.hasActed()` — a COMPUTED predicate
            // (hasMoved||hasFouled||hasBlocked||hasPassed||hasTriggeredEffect||!usedSkills.isEmpty()
            // ||isForgone), not a stored flag. The Furious Outburst stab sets has_blocked, never the
            // bare `has_acted` field, so reading the field skipped `setBlitzUsed(true)` entirely —
            // Java `f0000,1100` vs Rust `f0000,0100` (wood_elf bb2025 seed 1 i=24). `acted()` is the
            // documented mirror; the bare field alone is always wrong here.
            if game.acting_player.acted() {
                let player_id = game.acting_player.player_id.clone();
                let skill = player_id.as_deref()
                    .and_then(|pid| game.player(pid))
                    .and_then(|p| UtilCards::get_unused_skill_with_property(p, NamedProperties::CAN_TELEPORT_BEFORE_AND_AFTER_AV_ROLL_ATTACK));
                game.report_list.add(ReportSkillWasted::new(player_id, skill));
            }
            // Java: fieldModel.getTargetSelectionState().cancel()
            if let Some(ref mut ts) = game.field_model.target_selection_state {
                ts.cancel();
            }
            return StepOutcome::goto(&self.goto_label_on_end);
        }

        if self.coordinate.is_none() {
            // Java: first pass — set up eligible squares for trickster move
            // Java: String targetId = game.getFieldModel().getTargetSelectionState().getSelectedPlayerId()
            let target_id = game.field_model.target_selection_state.as_ref()
                .and_then(|ts| ts.get_selected_player_id().cloned());

            if let Some(ref tid) = target_id {
                game.defender_id = Some(tid.clone());
                // Java: fieldModel.setPlayerState(target, state.changeSelectedStabTarget(true))
                // (first pass only sets the stab-target bit; removeSelectedBlitzTarget() is
                // only applied on the second pass, see below)
                let old_state = game.field_model.player_state(tid)
                    .unwrap_or_default();
                game.field_model.set_player_state(tid, old_state.change_selected_stab_target(true));
                // Java: find empty adjacent squares to target, add as MoveSquares
                let target_coord = game.field_model.player_coordinate(tid);
                if let Some(tc) = target_coord {
                    let adj: Vec<FieldCoordinate> = game.field_model.adjacent_on_pitch(tc)
                        .into_iter()
                        .filter(|c| game.field_model.player_at(*c).is_none())
                        .collect();
                    self.eligible_squares = adj.iter().cloned().collect();
                    for c in &adj {
                        game.field_model.move_squares.insert(*c, MoveSquare::new(*c, 0, 0));
                    }
                }
                // Java: withBall = UtilPlayer.hasBall(game, actingPlayer.getPlayer())
                self.with_ball = game.acting_player.player_id.as_deref()
                    .map(|pid| game.field_model.ball_coordinate == game.field_model.player_coordinate(pid))
                    .unwrap_or(false);
            }
            // Java: getResult().setNextAction(StepAction.CONTINUE) with the eligible squares
            // published as MoveSquares — the step waits for a CLIENT_FIELD_COORDINATE naming one.
            // There is NO dialog, so the wait must be carried by an explicit prompt: a bare
            // `cont()` here is the driver's stall shape and the sequence would hang.
            let squares: Vec<FieldCoordinate> = {
                let mut v: Vec<FieldCoordinate> = self.eligible_squares.iter().cloned().collect();
                v.sort_by_key(|c| (c.x, c.y));
                v
            };
            return StepOutcome::cont().with_prompt(
                ffb_model::prompts::AgentPrompt::FuriousOutburstSquare {
                    player_id: game.acting_player.player_id.clone().unwrap_or_default(),
                    squares,
                });
        }

        // Java: second pass — perform the teleport
        let coord = self.coordinate.unwrap();
        let acting_id = game.acting_player.player_id.clone();
        if let Some(ref pid) = acting_id {
            // Java :146: new Animation(TRICKSTER, player's square, coordinate, player.getId()).
            game.step_animation = Some(ffb_model::model::animation::Animation::moving(
                ffb_model::model::animation_type::AnimationType::TRICKSTER,
                game.field_model.player_coordinate(pid), Some(coord), Some(pid.clone())));
            // §U1.5 TRICKSTER_RELEASES_CHOMPS (n406 268a985bb; head bb2025
            // StepFirstMoveFuriousOutburst.java:164-165, a bb2025 copy of this class): all chomps
            // the player is involved in end before the teleport.
            if game.rules == ffb_model::enums::Rules::Bb2025
                && game.server_revision.is_on(ffb_model::model::server_revision::sw::TRICKSTER_RELEASES_CHOMPS)
            {
                for (id, released) in game.field_model.release_all_chomps(pid) {
                    game.report_list.add(ffb_model::report::bb2025::report_chomp_removed::ReportChompRemoved::new(id, released));
                }
            }
            game.field_model.set_player_coordinate(pid, coord);
            if self.with_ball {
                game.field_model.ball_coordinate = Some(coord);
            }
        }
        // Java: fieldModel.setPlayerState(target, fieldModel.getPlayerState(target)
        //         .changeSelectedStabTarget(true).removeSelectedBlitzTarget());
        // `target` is recomputed from the target-selection state (same as Java re-derives it
        // unconditionally at the top of executeStep), since this struct doesn't retain the id
        // across the first/second pass.
        let target_id = game.field_model.target_selection_state.as_ref()
            .and_then(|ts| ts.get_selected_player_id().cloned());
        if let Some(ref tid) = target_id {
            let old_state = game.field_model.player_state(tid).unwrap_or_default();
            game.field_model.set_player_state(
                tid,
                old_state.change_selected_stab_target(true).remove_selected_blitz_target(),
            );
        }
        // Java: fieldModel.getTargetSelectionState().commit(game)
        if let Some(ref mut ts) = game.field_model.target_selection_state {
            ts.commit();
        }

        let mut outcome = StepOutcome::next()
            .publish(StepParameter::UsingStab(true));

        if let Some(scatter_param) = self.bounce_ball(game) {
            outcome = outcome.publish(scatter_param);
        }

        outcome
    }
}

impl Default for StepFirstMoveFuriousOutburst {
    fn default() -> Self { Self::new("") }
}

impl Step for StepFirstMoveFuriousOutburst {
    fn id(&self) -> StepId { StepId::FirstMoveFuriousOutburst }

    /// Java `toJsonValue` (StepFirstMoveFuriousOutburst.java:167-177): END_PLAYER_ACTION,
    /// GOTO_LABEL_ON_END, FIELD_COORDINATES (eligibleSquares), COORDINATE, WITH_BALL. Java's
    /// eligibleSquares is a hash set; Rust writes it sorted by (x, y) so the output is stable.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        let mut squares: Vec<FieldCoordinate> = self.eligible_squares.iter().copied().collect();
        squares.sort_by_key(|c| (c.x, c.y));
        obj.insert("endPlayerAction".into(), self.end_player_action.into());
        obj.insert("gotoLabelOnEnd".into(), step_json::label(&self.goto_label_on_end));
        obj.insert("fieldCoordinates".into(), step_json::coordinates(&squares));
        obj.insert("coordinate".into(), step_json::coordinate(self.coordinate));
        obj.insert("withBall".into(), self.with_ball.into());
    }

    /// Java `initFrom` (StepFirstMoveFuriousOutburst.java:180-193): END_PLAYER_ACTION,
    /// GOTO_LABEL_ON_END, FIELD_COORDINATES (replaces eligibleSquares when present), COORDINATE,
    /// WITH_BALL.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.end_player_action = j.bool("endPlayerAction");
        self.goto_label_on_end = j.label("gotoLabelOnEnd");
        if j.has("fieldCoordinates") {
            self.eligible_squares = j.coordinates("fieldCoordinates").into_iter().collect();
        }
        self.coordinate = j.coordinate("coordinate");
        self.with_ball = j.bool("withBall");
    }

    fn start(&mut self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        match action {
            // Java: CLIENT_FIELD_COORDINATE — accepted only when the square is in
            // `eligibleSquares`; anything else leaves the step waiting.
            Action::FuriousOutburstSquare { coord } => {
                if self.eligible_squares.contains(coord) {
                    self.coordinate = Some(*coord);
                }
            }
            // Java: CLIENT_ACTING_PLAYER with a null action → endPlayerAction. That is the
            // step's ONLY abort — it has no CLIENT_END_TURN handler — so the agents answer an
            // empty square list with EndPlayerAction, and ParityRunner injects the matching
            // null-action ClientCommandActingPlayer.
            Action::EndPlayerAction => { self.end_player_action = true; }
            _ => {}
        }
        self.execute_step(game)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::EndPlayerAction(v) => { self.end_player_action = *v; true }
            StepParameter::GotoLabelOnEnd(v) => { self.goto_label_on_end = v.clone(); true }
            _ => false,
        }
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{test_team, StepAction};
    use ffb_model::enums::{Rules, PS_STANDING, PlayerAction};
    use ffb_model::model::game::Game;
    use ffb_model::model::player::Player;
    use ffb_model::enums::{PlayerType, PlayerGender};
    use ffb_model::types::FieldCoordinate;
    use ffb_model::util::rng::GameRng;

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025)
    }

    #[test]
    fn json_round_trip_fields() {
        // Java StepFirstMoveFuriousOutburst.toJsonValue :169-175.
        let mut step = StepFirstMoveFuriousOutburst::new("END_SELECTING");
        step.end_player_action = true;
        step.eligible_squares.insert(FieldCoordinate::new(4, 2));
        step.eligible_squares.insert(FieldCoordinate::new(3, 7));
        step.coordinate = Some(FieldCoordinate::new(3, 7));
        step.with_ball = true;
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2025, &mut obj);
        assert_eq!(obj["endPlayerAction"], serde_json::json!(true));
        assert_eq!(obj["gotoLabelOnEnd"], serde_json::json!("endSelecting"));
        assert_eq!(obj["fieldCoordinates"], serde_json::json!([[3, 7], [4, 2]]));
        assert_eq!(obj["coordinate"], serde_json::json!([3, 7]));
        assert_eq!(obj["withBall"], serde_json::json!(true));
        // Java initFrom :183-191.
        let mut back = StepFirstMoveFuriousOutburst::new("");
        back.init_json_fields(Rules::Bb2025, &obj);
        assert!(back.end_player_action);
        assert_eq!(back.goto_label_on_end, "END_SELECTING");
        assert_eq!(back.eligible_squares, step.eligible_squares);
        assert_eq!(back.coordinate, Some(FieldCoordinate::new(3, 7)));
        assert!(back.with_ball);
    }

    fn add_player(game: &mut Game, id: &str, state: u32) {
        let pos = FieldCoordinate::new(5, 5);
        game.team_home.players.push(Player {
            id: id.into(), name: id.into(), nr: 1, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
});
        game.field_model.set_player_coordinate(id, pos);
        game.field_model.set_player_state(id, ffb_model::enums::PlayerState::new(state));
        game.acting_player.set_player(id.into(), PlayerAction::Block);
    }

    #[test]
    fn no_coordinate_continues() {
        let mut step = StepFirstMoveFuriousOutburst::new("end");
        let mut game = make_game();
        add_player(&mut game, "att", PS_STANDING);
        let mut rng = GameRng::new(0);
        let out = step.start(&mut game, &mut rng);
        assert_eq!(out.action, StepAction::Continue);
    }

    #[test]
    fn end_player_action_goes_to_label() {
        let mut step = StepFirstMoveFuriousOutburst::new("end_label");
        step.end_player_action = true;
        let mut game = make_game();
        add_player(&mut game, "att", PS_STANDING);
        let mut rng = GameRng::new(0);
        let out = step.start(&mut game, &mut rng);
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label, Some("end_label".into()));
    }

    #[test]
    fn coordinate_set_publishes_using_stab_and_next_steps() {
        let mut step = StepFirstMoveFuriousOutburst::new("end");
        step.coordinate = Some(FieldCoordinate::new(6, 6));
        let mut game = make_game();
        add_player(&mut game, "att", PS_STANDING);
        let mut rng = GameRng::new(0);
        let out = step.start(&mut game, &mut rng);
        assert_eq!(out.action, StepAction::NextStep);
        let has_stab = out.published.iter().any(|p| matches!(p, StepParameter::UsingStab(true)));
        assert!(has_stab, "should publish UsingStab(true)");
    }

    #[test]
    fn coordinate_moves_player_to_target() {
        let mut step = StepFirstMoveFuriousOutburst::new("end");
        step.coordinate = Some(FieldCoordinate::new(7, 7));
        let mut game = make_game();
        add_player(&mut game, "att", PS_STANDING);
        let mut rng = GameRng::new(0);
        step.start(&mut game, &mut rng);
        let pos = game.field_model.player_coordinate("att");
        assert_eq!(pos, Some(FieldCoordinate::new(7, 7)));
    }

    #[test]
    fn skill_wasted_report_added_when_has_acted() {
        let mut step = StepFirstMoveFuriousOutburst::new("end");
        step.end_player_action = true;
        let mut game = make_game();
        add_player(&mut game, "att", PS_STANDING);
        game.acting_player.has_triggered_effect = true;
        let mut rng = GameRng::new(0);
        step.start(&mut game, &mut rng);
        assert!(game.report_list.has_report(ffb_model::report::report_id::ReportId::SKILL_WASTED));
    }

    #[test]
    fn no_skill_wasted_report_when_not_acted() {
        let mut step = StepFirstMoveFuriousOutburst::new("end");
        step.end_player_action = true;
        let mut game = make_game();
        add_player(&mut game, "att", PS_STANDING);
        let mut rng = GameRng::new(0);
        step.start(&mut game, &mut rng);
        assert!(!game.report_list.has_report(ffb_model::report::report_id::ReportId::SKILL_WASTED));
    }

    #[test]
    fn end_player_action_cancels_target_selection_state() {
        use ffb_model::model::target_selection_state::TargetSelectionState;
        let mut step = StepFirstMoveFuriousOutburst::new("end");
        step.end_player_action = true;
        let mut game = make_game();
        add_player(&mut game, "att", PS_STANDING);
        let mut ts = TargetSelectionState::new("target");
        ts.select();
        game.field_model.target_selection_state = Some(ts);
        let mut rng = GameRng::new(0);
        step.start(&mut game, &mut rng);
        assert!(game.field_model.target_selection_state.as_ref().map(|ts| ts.is_canceled()).unwrap_or(false));
    }

    #[test]
    fn first_pass_marks_stab_target_without_clearing_blitz_target() {
        // Java: first pass calls only `changeSelectedStabTarget(true)` on the target's state —
        // `removeSelectedBlitzTarget()` must NOT run until the second pass.
        use ffb_model::model::target_selection_state::TargetSelectionState;
        let mut step = StepFirstMoveFuriousOutburst::new("end");
        let mut game = make_game();
        add_player(&mut game, "att", PS_STANDING);
        add_player(&mut game, "target", PS_STANDING);
        game.field_model.set_player_state(
            "target",
            ffb_model::enums::PlayerState::new(PS_STANDING).add_selected_blitz_target(),
        );
        game.field_model.target_selection_state = Some(TargetSelectionState::new("target"));
        let mut rng = GameRng::new(0);
        step.start(&mut game, &mut rng);
        let target_state = game.field_model.player_state("target").unwrap();
        assert!(target_state.is_selected_stab_target(), "first pass should mark stab target");
        assert!(target_state.is_selected_blitz_target(), "first pass must not clear the blitz-target bit");
    }

    #[test]
    fn second_pass_marks_stab_target_and_clears_blitz_target() {
        // Java: second pass calls `changeSelectedStabTarget(true).removeSelectedBlitzTarget()`
        // on the target — this was previously missing entirely from the Rust translation.
        use ffb_model::model::target_selection_state::TargetSelectionState;
        let mut step = StepFirstMoveFuriousOutburst::new("end");
        step.coordinate = Some(FieldCoordinate::new(6, 6));
        let mut game = make_game();
        add_player(&mut game, "att", PS_STANDING);
        add_player(&mut game, "target", PS_STANDING);
        game.field_model.set_player_state(
            "target",
            ffb_model::enums::PlayerState::new(PS_STANDING).add_selected_blitz_target(),
        );
        game.field_model.target_selection_state = Some(TargetSelectionState::new("target"));
        let mut rng = GameRng::new(0);
        step.start(&mut game, &mut rng);
        let target_state = game.field_model.player_state("target").unwrap();
        assert!(target_state.is_selected_stab_target(), "second pass should mark stab target");
        assert!(!target_state.is_selected_blitz_target(), "second pass should clear the blitz-target bit");
    }

    #[test]
    fn second_pass_commits_target_selection_state() {
        use ffb_model::model::target_selection_state::TargetSelectionState;
        let mut step = StepFirstMoveFuriousOutburst::new("end");
        step.coordinate = Some(FieldCoordinate::new(6, 6));
        let mut game = make_game();
        add_player(&mut game, "att", PS_STANDING);
        let mut ts = TargetSelectionState::new("target");
        ts.select();
        game.field_model.target_selection_state = Some(ts);
        let mut rng = GameRng::new(0);
        step.start(&mut game, &mut rng);
        assert!(game.field_model.target_selection_state.as_ref().map(|ts| ts.is_committed()).unwrap_or(false));
    }

    /// §U1.5 TRICKSTER_RELEASES_CHOMPS (n406 268a985bb; head bb2025
    /// StepFirstMoveFuriousOutburst.java:164-165): the teleporting player's chomps end first.
    #[test]
    fn furious_outburst_releases_all_chomps_from_the_switch_on() {
        use ffb_model::report::report_id::ReportId;
        for (rev, on) in [("base", false), ("3e260320d", true)] {
            let mut game = make_game();
            game.server_revision = ffb_model::model::server_revision::ServerRevision::at(rev).unwrap();
            add_player(&mut game, "att", PS_STANDING);
            game.field_model.set_player_coordinate("chomper", FieldCoordinate::new(5, 6));
            game.field_model.set_player_state("chomper", ffb_model::enums::PlayerState::new(PS_STANDING));
            game.field_model.add_chomp("chomper", "att");
            let mut step = StepFirstMoveFuriousOutburst::new("end");
            step.coordinate = Some(FieldCoordinate::new(9, 9));
            step.start(&mut game, &mut GameRng::new(0));
            assert_eq!(game.field_model.player_state("att").unwrap().is_chomped(), !on, "{rev}");
            assert_eq!(game.report_list.has_report(ReportId::CHOMP_REMOVED), on, "{rev}");
        }
    }
}
