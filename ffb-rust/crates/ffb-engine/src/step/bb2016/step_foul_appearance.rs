/// BB2016 class (`com.fumbbl.ffb.server.step.bb2016.StepFoulAppearance` + the bb2016
/// FoulAppearanceBehaviour). The step class itself is the same code as the mixed one; the
/// behaviour's failure path is bb2016's own (hasBlocked + turnStarted + goto, nothing else).
/// Rebuilt from the mixed port with its bb2016 branches (FINISH_BACKLOG §R4.2). The description
/// below is the mixed file's:
/// 1:1 translation of `com.fumbbl.ffb.server.step.bb2016.StepFoulAppearance` (BB2020 + BB2025).
/// (R4.2: this file was rebuilt from the port of `com.fumbbl.ffb.server.step.mixed.StepFoulAppearance` with its
/// edition gates resolved for BB2016; docs/FINISH_BACKLOG.md says which twins were then read against Java.)
///
/// Handles the Foul Appearance skill in the block/attack sequence.
/// Needs `GOTO_LABEL_ON_FAILURE` initialisation parameter.
///
/// Java flow (via FoulAppearanceBehaviour.handleExecuteStepHook, BB2020 edition):
/// 1. Resolve defender from TargetSelectionState (if set) or game.defender_id.
/// 2. If defender has FoulAppearance AND attacker lacks forceRollBeforeBeingBlocked cancel:
///    a. If re-rolling: consume re-roll or → handleFailure (hasBlocked=true, turnStarted=true → goto)
///    b. Roll 1d6 (rollSkill); success = roll >= minimumRollResistingFoulAppearance (= 2)
///    c. On success: commitTargetSelection + NEXT_STEP
///    d. On failure: ask for re-roll, or → handleFailure
/// 3. Else: NEXT_STEP immediately
///
/// Java: `StepFoulAppearance extends AbstractStepWithReRoll` (mixed, BB2020 + BB2025).
use ffb_model::model::game::Game;
use ffb_model::enums::{SkillId, ReRollSource, PlayerAction, PS_PRONE};
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::util::rng::GameRng;
use ffb_model::events::GameEvent;
use crate::action::Action;
use crate::dice_interpreter::DiceInterpreter;
use crate::step::framework::{Step, StepOutcome, StepId, StepParameter};
use crate::step::abstract_step_with_re_roll::{ReRollState, find_skill_reroll_source};
use crate::step::util_server_re_roll::{ask_for_reroll_if_available, use_reroll};

/// Java: `StepFoulAppearance` (mixed, BB2020 + BB2025).
pub struct StepFoulAppearance {
    /// Java: `state.goToLabelOnFailure` (mandatory init param GOTO_LABEL_ON_FAILURE).
    pub goto_label_on_failure: String,
    /// Java: AbstractStepWithReRoll fields
    pub re_roll_state: ReRollState,
    /// Roll value (0 = not yet rolled)
    pub roll: i32,
    /// True for the copy of this step that sits in the SELECT sequence (`StepParameter::InSelect`).
    ///
    /// `bb2020/SelectBlitzTarget.java:35` rolls Foul Appearance in the blitz's SELECT phase —
    /// after BLOOD_LUST, BEFORE JUMP_UP/STAND_UP and before the blitz's GO_FOR_IT — while
    /// `bb2025/BlitzBlock.java:37` rolls it inside the block sequence, after GO_FOR_IT. Rust runs
    /// the BB2025 step-set for BB2020 games, so the select copy exists in every edition and this
    /// flag makes it a no-op except for the one case Java puts there: a BB2020 blitz.
    pub in_select: bool,
}

impl StepFoulAppearance {
    pub fn new(goto_label_on_failure: impl Into<String>) -> Self {
        Self {
            goto_label_on_failure: goto_label_on_failure.into(),
            re_roll_state: ReRollState::new(),
            roll: 0,
            in_select: false,
        }
    }

    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // The SELECT-sequence copy only stands in for `bb2020/SelectBlitzTarget.java:35`; every
        // other edition/action rolls Foul Appearance from its own sequence, so skip silently here
        // (a second roll would consume an extra die and desync the whole stream).
        // (bb2016: the select-phase copy never rolls; that stand-in exists for bb2020 only.)
        if self.in_select {
            return StepOutcome::next();
        }

        // Java (`bb2025/FoulAppearanceBehaviour.handleExecuteStepHook`, and the bb2016/bb2020
        // twins alike) resolves the defender as a strict either/or:
        //
        //     if (game.getFieldModel().getTargetSelectionState() != null) {
        //         defender = game.getPlayerById(targetSelectionState.getSelectedPlayerId());
        //     } else {
        //         defender = game.getDefender();
        //     }
        //
        // When a TargetSelectionState EXISTS it is the only source — even if its selected id is
        // null, in which case `hasSkill(null, skill)` is false and Java rolls nothing. Java never
        // falls back to `game.getDefender()` while a TargetSelectionState is present.
        //
        // Rust filtered on `is_selected() && is_committed()` and then fell back to
        // `game.defender_id`, which is STALE — it still names the victim of an earlier block. On a
        // PASS_MOVE with a target-selection state open, that resurrected a Foul Appearance
        // defender and rolled a d6 Java never rolls, putting Rust one die ahead for the rest of the
        // game (necromantic bb2025 seed 6 i=20: Rust's die 44 is StepFoulAppearance, so its pass
        // roll lands at 46 = 5 INACCURATE where Java's is 45 = 2 FUMBLE).
        let from_target_selection = game.field_model.target_selection_state.is_some();
        let defender_id = match game.field_model.target_selection_state.as_ref() {
            Some(ts) => ts.get_selected_player_id().cloned(),
            None => game.defender_id.clone(),
        };
        // Java only ever SETS `game.defenderId` for actions that can actually block: StepInitBlocking
        // (block), StepInitFouling (foul) and StepEndMoving (the blitz's block defender). A
        // PASS_MOVE / HAND_OVER_MOVE leaves it null, so Java's `game.getDefender()` is null here and
        // it rolls nothing.
        //
        // Rust reuses `Action::ActivatePlayer.block_defender_id` as a GENERIC target channel
        // (`step_init_selecting.rs:382` — TTM and the give chain need it), so a pass RECEIVER lands
        // in `game.defender_id`. That made this step roll a Foul Appearance check against our own
        // receiver whenever the receiver happened to have the skill — one d6 Java never spends,
        // putting Rust's whole dice stream one ahead (necromantic bb2025 seed 6 i=20: away_10's
        // PassMove resolved `defender=away_05`, a Wraith with Foul Appearance).
        //
        // Gate on the acting action instead of on the channel, so the legitimate BLITZ_MOVE case
        // (whose defender StepEndMoving publishes) is untouched.
        let action_can_block = game.acting_player.player_action
            .map(|pa| pa.is_block_action() || pa.is_blitzing() || pa.is_kicking_downed())
            .unwrap_or(false);
        // The one other way Java's defender becomes non-null mid-move: bb2025 `StepShadowing`'s
        // PLAYER_CHOICE arm sets `game.setDefenderId(shadower)`, and the next square's move sequence
        // runs this step against it — a Foul-Appearance shadower costs the mover a d6 on every
        // square (star tier: Gretchen Wächter, elf vs vampire bb2025 seed 1). A shadower is always
        // an OPPONENT, while the receiver channel above carries a team-mate. The foul victim that
        // channel also carries is an opponent Java has not made the defender yet (StepInitFouling
        // does), so fouls stay excluded. A GAZE victim IS Java's defender here: the bb2025 Move
        // sequence runs SET_DEFENDER (`withEventualDefender(gazeVictimId)`) before this step
        // (star tier: Count Luthor gazing a Nurgle player, vampire vs nurgle bb2025 seed 1).
        let shadower_defender = !action_can_block
            && !game.acting_player.player_action
                .map(|pa| matches!(pa, PlayerAction::Foul | PlayerAction::FoulMove))
                .unwrap_or(true)
            && defender_id.as_deref().map(|d| {
                let acting_home = game.home_playing;
                if acting_home { game.team_away.has_player(d) } else { game.team_home.has_player(d) }
            }).unwrap_or(false);
        // The action gate guards only the `game.defender_id` channel. A defender read from the
        // TargetSelectionState is exactly Java's, whatever the action: the bb2020 gaze's
        // SelectGazeTarget sequence rolls Foul Appearance against the selected victim (star tier:
        // Count Luthor gazing a Nurgle player, vampire vs nurgle bb2020 seed 2 -- Java die 99).
        if !from_target_selection && !action_can_block && !shadower_defender {
            return StepOutcome::next();
        }
        let defender_has_fa = defender_id.as_deref()
            .and_then(|id| game.player(id))
            .map(|p| p.has_skill(SkillId::FoulAppearance))
            .unwrap_or(false);
        // Java: `!UtilCards.hasSkillToCancelProperty(actingPlayer.getPlayer(),
        // NamedProperties.forceRollBeforeBeingBlocked)` — the attacker skips the Foul Appearance roll
        // only if it has a skill that CANCELS the property (e.g. Nerves of Steel), NOT if it merely
        // HAS the property itself. The old code tested `has_skill_property(FORCE_ROLL_BEFORE_BEING_
        // BLOCKED)` — so a Foul-Appearance attacker (e.g. any Nurgle player) wrongly cancelled its own
        // Foul Appearance roll against a Foul-Appearance defender, skipping the d6 Java always rolls
        // and desyncing the dice stream (nurgle seed 1 i=1: away_03 blitz).
        let attacker_cancels = game.acting_player.player_id.as_deref()
            .and_then(|id| game.player(id))
            .map(|p| ffb_model::util::util_cards::UtilCards::has_skill_to_cancel_property(p, NamedProperties::FORCE_ROLL_BEFORE_BEING_BLOCKED))
            .unwrap_or(false);

        if !defender_has_fa || attacker_cancels {
            return StepOutcome::next();
        }

        // Java runs the BB2020 blitz's Foul Appearance exactly once, in SelectBlitzTarget. Rust has
        // to carry TWO copies of that one roll: the SELECT sequence covers a PRONE blitzer (whose
        // select body runs, standing it up), the EndSelecting blitz-dispatch prepend covers a
        // STANDING one (whose select body is force-gotoed straight to END_SELECTING). Only one of
        // them may roll — mark the activation on the first, and bail out on the second. Cleared with
        // the rest of `used_skills` when the acting player changes, and NOT consulted by the
        // blitz-block copy, so a Frenzy re-block still rolls again as Java does.
        if self.in_select {
            let first_entry = self.re_roll_state.re_rolled_action.is_none();
            if first_entry {
                if game.acting_player.used_skills.contains(&SkillId::FoulAppearance) {
                    return StepOutcome::next();
                }
                game.acting_player.used_skills.insert(SkillId::FoulAppearance);
            }
        }

        // Java: if (FOUL_APPEARANCE == reRolledAction)
        //         if (source == null || !useReRoll) → handleFailure
        let already_rerolled = self.re_roll_state.re_rolled_action
            .as_ref().map(|a| a.name == "FOUL_APPEARANCE").unwrap_or(false);

        if already_rerolled {
            let pid = game.acting_player.player_id.clone();
            let source_opt = self.re_roll_state.re_roll_source.clone();
            let consumed = source_opt
                .as_ref()
                .map(|s| use_reroll(game, s, pid.as_deref().unwrap_or(""), rng))
                .unwrap_or(false);
            if !consumed {
                return self.fail_fa(game);
            }
            self.roll = 0;
        }

        // Java: roll = diceRoller.rollSkill() (1d6); minimumRoll = 2
        if self.roll == 0 {
            self.roll = rng.d6();
        }
        let minimum_roll = DiceInterpreter::minimum_roll_resisting_foul_appearance();
        let may_block = DiceInterpreter::is_skill_roll_successful(self.roll, minimum_roll);

        // Coverage: `GameEvent::FoulAppearanceRoll` had no construction site anywhere in the engine,
        // so the counter read 0 across 8,700 games for a roll that demonstrably fires — this file's
        // own BB2020 ordering bug was found by watching it in a dice trace. Report-only.
        // Java `FoulAppearanceBehaviour` (bb2016:58, bb2020/bb2025:73):
        //   `addReport(new ReportFoulAppearanceRoll(pid, mayBlock, roll, minimumRoll, reRolled, null))`
        // — the six-argument form, so no defender id. Rust emitted the event and wrote no report.
        game.report_list.add(ffb_model::report::report_foul_appearance_roll::ReportFoulAppearanceRoll::new(
            game.acting_player.player_id.clone(),
            may_block,
            self.roll,
            minimum_roll,
            already_rerolled && self.re_roll_state.re_roll_source.is_some(),
            Vec::new(),
            None,
        ));
        let roll_event = GameEvent::FoulAppearanceRoll {
            player_id: game.acting_player.player_id.clone().unwrap_or_default(),
            roll: self.roll,
            failed: !may_block,
        };

        if may_block {
            // Java: step.commitTargetSelection() — calls targetSelectionState.commit() if not null
            if let Some(ref mut ts) = game.field_model.target_selection_state {
                ts.commit();
            }
            return StepOutcome::next().with_event(roll_event);
        }

        // Failure — try re-roll if first failure
        if !already_rerolled {
            use ffb_model::model::re_rolled_action::ReRolledAction;
            self.re_roll_state.re_rolled_action = Some(ReRolledAction::new("FOUL_APPEARANCE"));

            let pid = game.acting_player.player_id.clone();
            let skill_source = find_skill_reroll_source(game, "FOUL_APPEARANCE");
            if let Some(source) = skill_source {
                use_reroll(game, &source, pid.as_deref().unwrap_or(""), rng);
                self.re_roll_state.re_roll_source = Some(source);
                self.roll = 0;
                return self.execute_step(game, rng);
            }

            // Java: if (reRolled || !askForReRollIfAvailable) → handleFailure
            // Note: BB2020 version only asks if NOT already reRolled
            if let Some(prompt) = ask_for_reroll_if_available(game, "FOUL_APPEARANCE", minimum_roll, false) {
                self.re_roll_state.re_roll_source = Some(ReRollSource::new("TRR"));
                self.roll = 0;
                return StepOutcome::cont().with_prompt(prompt).with_event(roll_event);
            }
        }

        self.fail_fa(game).with_event(roll_event)
    }

    fn fail_fa(&mut self, game: &mut Game) -> StepOutcome {
        let player_action = game.acting_player.player_action;

        // Java bb2016 FoulAppearanceBehaviour failure: `actingPlayer.setHasBlocked(true);
        // turnData.setTurnStarted(true); GOTO_LABEL goToLabelOnFailure` -- nothing else: no PRONE
        // revert of a stood-up blocker/blitzer, no END_PLAYER_ACTION publish, no target-selection
        // or defender change (§Q3.9: the bb2020/bb2025 extras below ran for bb2016 too).
        let _ = player_action;
        game.acting_player.has_blocked = true;
        game.turn_data_mut().turn_started = true;
        StepOutcome::goto(&self.goto_label_on_failure.clone())
    }
}

impl Default for StepFoulAppearance {
    fn default() -> Self { Self::new("") }
}

impl Step for StepFoulAppearance {
    fn id(&self) -> StepId { StepId::FoulAppearance }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        match action {
            Action::UseReRoll { use_reroll: true } => self.execute_step(game, rng),
            Action::UseReRoll { use_reroll: false } => {
                self.re_roll_state.re_roll_source = None;
                self.execute_step(game, rng)
            }
            _ => self.execute_step(game, rng),
        }
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::GotoLabelOnFailure(v) => { self.goto_label_on_failure = v.clone(); true }
            StepParameter::InSelect(v) => { self.in_select = *v; true }
            _ => false,
        }
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{test_team, StepAction};
    use ffb_model::enums::{Rules, SkillId, PlayerType, PlayerGender, PlayerState};
    use ffb_model::model::game::Game;
    use ffb_model::model::player::Player;
    use ffb_model::model::skill_def::SkillWithValue;
    use ffb_model::util::rng::GameRng;
    use std::collections::HashSet;

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2016)
    }

    fn add_player(game: &mut Game, id: &str, skills: Vec<SkillId>) {
        game.team_home.players.push(Player {
            id: id.into(), name: id.into(), nr: 1, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 4, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: skills.iter().map(|&s| SkillWithValue { skill_id: s, value: None }).collect(),
            extra_skills: vec![], temporary_skills: vec![],
            used_skills: HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
    }

    #[test]
    fn no_defender_returns_next_step() {
        let mut step = StepFoulAppearance::new("fail");
        let mut game = make_game();
        game.defender_id = None;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn defender_without_foul_appearance_returns_next() {
        let mut game = make_game();
        add_player(&mut game, "def", vec![]);
        game.defender_id = Some("def".into());
        let mut step = StepFoulAppearance::new("fail");
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn successful_roll_returns_next_step() {
        let mut game = make_game();
        add_player(&mut game, "atk", vec![]);
        add_player(&mut game, "def", vec![SkillId::FoulAppearance]);
        game.acting_player.player_id = Some("atk".into());
        game.acting_player.player_action = Some(ffb_model::enums::PlayerAction::Block);
        game.defender_id = Some("def".into());
        let mut step = StepFoulAppearance::new("fail");
        step.roll = 2; // success (>= 2)
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    /// Java bb2016 FoulAppearanceBehaviour failure: `actingPlayer.setHasBlocked(true);
    /// turnData.setTurnStarted(true);` and GOTO_LABEL goToLabelOnFailure. Nothing else: a
    /// stood-up blocker stays Standing, no END_PLAYER_ACTION, the defender is kept, no blitz
    /// is spent.
    #[test]
    fn failure_only_sets_has_blocked_and_turn_started() {
        for action in [ffb_model::enums::PlayerAction::Block, ffb_model::enums::PlayerAction::Blitz] {
            let mut game = make_game();
            add_player(&mut game, "atk", vec![]);
            add_player(&mut game, "def", vec![SkillId::FoulAppearance]);
            game.field_model.set_player_state("atk",
                PlayerState::new(ffb_model::enums::PS_STANDING).change_active(true));
            game.acting_player.player_id = Some("atk".into());
            game.acting_player.player_action = Some(action);
            game.acting_player.standing_up = true;
            game.defender_id = Some("def".into());
            let mut step = StepFoulAppearance::new("fail");
            let out = step.fail_fa(&mut game);
            assert_eq!(out.action, StepAction::GotoLabel);
            assert_eq!(out.goto_label.as_deref(), Some("fail"));
            assert!(!out.published.iter().any(|p| matches!(p, StepParameter::EndPlayerAction(_))));
            assert_eq!(game.field_model.player_state("atk").map(|s| s.base()), Some(ffb_model::enums::PS_STANDING));
            assert_eq!(game.defender_id.as_deref(), Some("def"));
            assert!(game.acting_player.has_blocked && game.turn_data().turn_started);
            assert!(!game.turn_data().blitz_used, "{action:?}: bb2016 spends no blitz here");
        }
    }

    /// The select-phase copy of the step stands in for bb2020's SelectBlitzTarget only; in a
    /// bb2016 game it never rolls.
    #[test]
    fn the_select_phase_copy_never_rolls_in_bb2016() {
        let mut game = make_game();
        add_player(&mut game, "atk", vec![]);
        add_player(&mut game, "def", vec![SkillId::FoulAppearance]);
        game.acting_player.player_id = Some("atk".into());
        game.acting_player.player_action = Some(ffb_model::enums::PlayerAction::Blitz);
        game.defender_id = Some("def".into());
        let mut step = StepFoulAppearance::new("fail");
        step.in_select = true;
        let mut rng = GameRng::new(0);
        let before = rng.call_count;
        let out = step.start(&mut game, &mut rng);
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(rng.call_count, before);
    }
}
