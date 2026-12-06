use ffb_model::enums::{BlockResult, PS_FALLING, PlayerState, SkillId};
use ffb_model::events::GameEvent;
use ffb_model::model::game::Game;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};
use crate::util::util_server_pushback::UtilServerPushback;

/// 1:1 translation of com.fumbbl.ffb.server.step.bb2020.block.StepBlockChoice.
/// (R4.2: this file was rebuilt from the port of `com.fumbbl.ffb.server.step.bb2025.block.StepBlockChoice` with its
/// edition gates resolved for BB2020; docs/FINISH_BACKLOG.md says which twins were then read against Java.)
/// Routes block die result to dodge/juggernaut/pushback sequence labels.
pub struct StepBlockChoice {
    pub goto_label_on_dodge: String,
    pub goto_label_on_juggernaut: String,
    pub goto_label_on_pushback: String,
    pub nr_of_dice: i32,
    pub block_roll: Vec<i32>,
    pub dice_index: usize,
    pub block_result: Option<BlockResult>,
    pub old_defender_state: Option<PlayerState>,
    pub suppress_extra_effect_handling: bool,
    pub show_name_in_report: bool,
    pub block_roll_id: i32,
}

impl StepBlockChoice {
    pub fn new(goto_label_on_dodge: String, goto_label_on_juggernaut: String, goto_label_on_pushback: String) -> Self {
        Self {
            goto_label_on_dodge,
            goto_label_on_juggernaut,
            goto_label_on_pushback,
            nr_of_dice: 0,
            block_roll: Vec::new(),
            dice_index: 0,
            block_result: None,
            old_defender_state: None,
            suppress_extra_effect_handling: false,
            show_name_in_report: false,
            block_roll_id: 0,
        }
    }
}

impl Step for StepBlockChoice {
    fn id(&self) -> StepId { StepId::BlockChoice }

    /// Java bb2020.block.StepBlockChoice `toJsonValue` (:231-245).
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        obj.insert("gotoLabelOnDodge".into(), step_json::label(&self.goto_label_on_dodge));
        obj.insert("gotoLabelOnJuggernaut".into(), step_json::label(&self.goto_label_on_juggernaut));
        obj.insert("gotoLabelOnPushback".into(), step_json::label(&self.goto_label_on_pushback));
        obj.insert("nrOfDice".into(), self.nr_of_dice.into());
        obj.insert("blockRoll".into(), step_json::ints_or_null(&self.block_roll));
        obj.insert("diceIndex".into(), (self.dice_index as i64).into());
        obj.insert("blockResult".into(), self.block_result.map(|r| r.name()).into());
        obj.insert("oldDefenderState".into(), step_json::player_state(self.old_defender_state));
        obj.insert("suppressExtraEffectHandling".into(), self.suppress_extra_effect_handling.into());
        obj.insert("showNameInReport".into(), self.show_name_in_report.into());
        obj.insert("blockRollId".into(), self.block_roll_id.into());
    }

    /// Java bb2020.block.StepBlockChoice `initFrom` (:248-...): the keys `json_fields` writes.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.goto_label_on_dodge = j.label("gotoLabelOnDodge");
        self.goto_label_on_juggernaut = j.label("gotoLabelOnJuggernaut");
        self.goto_label_on_pushback = j.label("gotoLabelOnPushback");
        self.nr_of_dice = j.i32("nrOfDice");
        self.block_roll = j.ints("blockRoll");
        self.dice_index = j.i32("diceIndex").max(0) as usize;
        self.block_result = j.opt_str("blockResult").and_then(|r| BlockResult::from_name(&r));
        self.old_defender_state = j.player_state("oldDefenderState");
        self.suppress_extra_effect_handling = j.bool("suppressExtraEffectHandling");
        self.show_name_in_report = j.bool("showNameInReport");
        self.block_roll_id = j.i32("blockRollId");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        if let Action::BlockChoice { die_index, .. } = action {
            self.dice_index = *die_index;
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::BlockResult(v) => { self.block_result = Some(*v); true }
            StepParameter::BlockRoll(v) => { self.block_roll = v.clone(); true }
            StepParameter::DiceIndex(v) => { self.dice_index = *v; true }
            StepParameter::NrOfDice(v) => { self.nr_of_dice = *v; true }
            StepParameter::OldDefenderState(v) => { self.old_defender_state = Some(*v); true }
            // Java: mandatory init params. Dropping these left the labels empty, so the
            // POW/PUSHBACK/BOTH_DOWN outcomes did goto("") — which silently drained the whole
            // step stack and ended the game on the first block.
            StepParameter::GotoLabelOnDodge(s)      => { self.goto_label_on_dodge = s.clone(); true }
            StepParameter::GotoLabelOnJuggernaut(s) => { self.goto_label_on_juggernaut = s.clone(); true }
            StepParameter::GotoLabelOnPushback(s)   => { self.goto_label_on_pushback = s.clone(); true }
            // Java init(): SUPPRESS_EXTRA_EFFECT_HANDLING / SHOW_NAME_IN_REPORT / BLOCK_ROLL_ID —
            // the multi-block evaluation sequence passes them and ReportBlockChoice carries them;
            // dropped, every multi-block blockChoice reported false/false/0 (Grim Ironjaw,
            // dwarf vs slann_fumbbl bb2025 seed 1).
            StepParameter::SuppressExtraEffectHandling(v) => { self.suppress_extra_effect_handling = *v; true }
            StepParameter::ShowNameInReport(v)      => { self.show_name_in_report = *v; true }
            StepParameter::BlockRollId(v)           => { self.block_roll_id = *v; true }
            _ => false,
        }
    }
}

impl StepBlockChoice {
    fn execute_step(&self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        // Java: UtilServerDialog.hideDialog(getGameState())
        crate::util::util_server_dialog::UtilServerDialog::hide_dialog(game);
        let block_result = match self.block_result {
            Some(r) => r,
            None => return StepOutcome::cont(),
        };
        let old_defender_state = self.old_defender_state.unwrap_or_default();
        let dodge_label = self.goto_label_on_dodge.clone();
        let juggernaut_label = self.goto_label_on_juggernaut.clone();
        let pushback_label = self.goto_label_on_pushback.clone();

        let outcome = match block_result {
            BlockResult::Skull => {
                // Java bb2020 StepBlockChoice SKULL: the attacker falls FIRST, then the defender gets
                // its old state back (bb2025 swapped the two so a chomp update is not overwritten;
                // the one difference between the two classes). The order is the order of the two
                // model changes the client sees.
                if let Some(attacker_id) = game.acting_player.player_id.clone() {
                    let attacker_state = game.field_model.player_state(&attacker_id).unwrap_or_default();
                    game.field_model.set_player_state(&attacker_id, attacker_state.change_base(PS_FALLING));
                }
                if let Some(defender_id) = game.defender_id.clone() {
                    game.field_model.set_player_state(&defender_id, old_defender_state);
                }
                StepOutcome::next()
            }
            BlockResult::BothDown => {
                StepOutcome::goto(&juggernaut_label)
            }
            BlockResult::PowPushback => {
                // Java: check if defender has Dodge (ignoreDefenderStumblesResult).
                // If Tackle on attacker cancels it, fall + pushback. Otherwise goto dodge.
                let defender_id = game.defender_id.clone();
                let acting_player_id = game.acting_player.player_id.clone();
                let mut defender_has_dodge = defender_id.as_deref()
                    .and_then(|id| game.player(id))
                    .map(|p| p.has_skill_property(NamedProperties::IGNORE_DEFENDER_STUMBLES_RESULT))
                    .unwrap_or(false);
                // Java: `if (defenderDodgeSkill == null && blockedByOpponent)` an UNUSED
                // ignoresDefenderStumblesResultForFirstBlock skill (Watch Out!) stands in for Dodge
                // (`usesWatchOut`); Tackle cancels it through its own cancel property. Rust had no
                // such branch, so a Watch Out defender was simply knocked down (star tier:
                // Withergrasp Doubledrool, bb2020).
                let blocked_by_opponent = acting_player_id.as_deref().zip(defender_id.as_deref())
                    .map(|(a, d)| game.player_team_id(a) != game.player_team_id(d))
                    .unwrap_or(true);
                let mut uses_watch_out = false;
                if !defender_has_dodge && blocked_by_opponent {
                    uses_watch_out = defender_id.as_deref()
                        .and_then(|id| game.player(id))
                        .map(|p| p.has_unused_skill_with_property(NamedProperties::IGNORES_DEFENDER_STUMBLES_RESULT_FOR_FIRST_BLOCK))
                        .unwrap_or(false);
                    defender_has_dodge = uses_watch_out;
                }
                if defender_has_dodge {
                    let cancel_property = if uses_watch_out {
                        NamedProperties::CANCELS_IGNORES_DEFENDER_STUMBLES_RESULT_FOR_FIRST_BLOCK
                    } else {
                        NamedProperties::CANCELS_IGNORE_DEFENDER_STUMBLES_RESULT
                    };
                    let attacker_has_tackle = acting_player_id.as_deref()
                        .and_then(|id| game.player(id))
                        .map(|p| p.has_skill_property(cancel_property))
                        .unwrap_or(false);
                    let attacker_can_block_same_team = acting_player_id.as_deref()
                        .and_then(|id| game.player(id))
                        .map(|p| p.has_skill_property(NamedProperties::CAN_BLOCK_SAME_TEAM_PLAYER))
                        .unwrap_or(false);
                    let same_team = acting_player_id.as_deref().zip(defender_id.as_deref())
                        .map(|(a, d)| game.player_team_id(a) == game.player_team_id(d))
                        .unwrap_or(false);
                    let tackle_applies = attacker_has_tackle && (!attacker_can_block_same_team || !same_team);
                    if tackle_applies {
                        let right_stuff_cancels_tackle = game.options.get("rightStuffCancelsTackle") == Some("true");
                        let defender_has_right_stuff = defender_id.as_deref()
                            .and_then(|id| game.player(id))
                            .map(|p| p.has_skill_property(NamedProperties::IGNORE_TACKLE_WHEN_BLOCKED))
                            .unwrap_or(false);
                        if right_stuff_cancels_tackle && defender_has_right_stuff {
                            // Java: getResult().addReport(new ReportSkillUse(game.getDefenderId(), ignoreTackleSkill, true, SkillUse.CANCEL_TACKLE))
                            if let Some(ref did) = defender_id {
                                use ffb_model::model::skill_use::SkillUse;
                                use ffb_model::report::report_skill_use::ReportSkillUse;
                                game.report_list.add(ReportSkillUse::new(
                                    Some(did.clone()), SkillId::RightStuff, true, SkillUse::CANCEL_TACKLE,
                                ));
                                game.report_list.add(ReportSkillUse::new(
                                    Some(did.clone()), SkillId::Dodge, true, SkillUse::AVOID_FALLING,
                                ));
                            }
                            let mut out = StepOutcome::goto(&dodge_label);
                            out
                        } else {
                            // Tackle cancels Dodge → defender falls + pushback
                            // Java: getResult().addReport(new ReportSkillUse(actingPlayer.getPlayerId(), attackerCanCancelDodgeSkill, true, SkillUse.CANCEL_DODGE))
                            if let Some(ref aid) = acting_player_id {
                                use ffb_model::model::skill_use::SkillUse;
                                use ffb_model::report::report_skill_use::ReportSkillUse;
                                game.report_list.add(ReportSkillUse::new(
                                    Some(aid.clone()), SkillId::Tackle, true,
                                    if uses_watch_out { SkillUse::CANCEL_WATCH_OUT } else { SkillUse::CANCEL_DODGE },
                                ));
                            }
                            if let Some(ref did) = defender_id {
                                let defender_state = game.field_model.player_state(did).unwrap_or_default();
                                game.field_model.set_player_state(did, defender_state.change_base(PS_FALLING));
                            }
                            let pushback_params = self.init_pushback(game);
                            let mut out = StepOutcome::goto(&pushback_label);
                            for p in pushback_params { out = out.publish(p); }
                            out
                        }
                    } else {
                        // No Tackle → Dodge works
                        let mut out = StepOutcome::goto(&dodge_label);
                        out
                    }
                } else {
                    // No Dodge → defender falls + pushback
                    if let Some(ref did) = defender_id {
                        let defender_state = game.field_model.player_state(did).unwrap_or_default();
                        game.field_model.set_player_state(did, defender_state.change_base(PS_FALLING));
                    }
                    let pushback_params = self.init_pushback(game);
                    let mut out = StepOutcome::goto(&pushback_label);
                    for p in pushback_params { out = out.publish(p); }
                    out
                }
            }
            BlockResult::Pow => {
                if let Some(defender_id) = game.defender_id.clone() {
                    let defender_state = game.field_model.player_state(&defender_id).unwrap_or_default();
                    game.field_model.set_player_state(&defender_id, defender_state.change_base(PS_FALLING));
                }
                let pushback_params = self.init_pushback(game);
                let mut out = StepOutcome::goto(&pushback_label);
                for p in pushback_params { out = out.publish(p); }
                out
            }
            BlockResult::Pushback => {
                // Restore old state (defender didn't fall)
                if let Some(defender_id) = game.defender_id.clone() {
                    game.field_model.set_player_state(&defender_id, old_defender_state);
                }
                let pushback_params = self.init_pushback(game);
                let mut out = StepOutcome::goto(&pushback_label);
                for p in pushback_params { out = out.publish(p); }
                out
            }
            _ => StepOutcome::next(),
        };

        // Java: getResult().addReport(new ReportBlockChoice(fNrOfDice, fBlockRoll, fDiceIndex,
        //         fBlockResult, game.getDefenderId(), suppressExtraEffectHandling, showNameInReport, blockRollId))
        {
            use ffb_model::report::report_block_choice::ReportBlockChoice;
            game.report_list.add(ReportBlockChoice::new(
                self.nr_of_dice,
                self.block_roll.clone(),
                self.dice_index as i32,
                block_result.name().to_string(),
                game.defender_id.clone().unwrap_or_default(),
                self.suppress_extra_effect_handling,
                self.show_name_in_report,
                self.block_roll_id,
            ));
        }

        outcome
    }

    /// Java: `UtilBlockSequence.initPushback(step)` (COMMON) — clears pushback squares, finds the
    /// starting square, and applies Strip Ball (ball knocked loose on a pushback of an opposing
    /// carrier). Delegates to the shared implementation so StepBlockChoice and StepBlockDodge (the
    /// dodged-stumble path) behave identically, exactly as Java routes both through
    /// UtilBlockSequence.initPushback.
    fn init_pushback(&self, game: &mut Game) -> Vec<StepParameter> {
        crate::step::action::block::util_block_sequence::init_pushback(game)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::StepAction;
    use ffb_model::enums::{Rules, BlockResult, PS_STANDING, PS_FALLING, PlayerType, PlayerGender, SkillId};
    use ffb_model::model::player::Player;
    use ffb_model::types::FieldCoordinate;

    fn add_home_player(game: &mut Game, id: &str) {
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
        game.field_model.set_player_coordinate(id, FieldCoordinate::new(5, 5));
        game.field_model.set_player_state(id, PlayerState::new(PS_STANDING));
    }

    fn add_away_player(game: &mut Game, id: &str) {
        game.team_away.players.push(Player {
            id: id.into(), name: id.into(), nr: 2, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.field_model.set_player_coordinate(id, FieldCoordinate::new(6, 5));
        game.field_model.set_player_state(id, PlayerState::new(PS_STANDING));
    }

    fn make_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        Game::new(home, away, Rules::Bb2020)
    }

    #[test]
    fn no_block_result_stays_cont() {
        let mut step = StepBlockChoice::new("dodge".into(), "jugger".into(), "push".into());
        let mut game = make_game();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
    }

    // ── Strip Ball (norse seed 30 i=137) ────────────────────────────────────────
    // A Strip Ball attacker pushing an opposing ball CARRIER knocks the ball loose:
    // init_pushback must publish SCATTER_BALL + BALL_KNOCKED_LOOSE (Java
    // UtilBlockSequence.initPushback). Previously the scatter_ball bool was computed then
    // discarded, so a pushed carrier kept the ball while Java scattered it — desyncing the
    // dice stream at the next bounce.
    fn strip_ball_setup(defender_skills: Vec<ffb_model::model::skill_def::SkillWithValue>, defender_standing: bool) -> (StepBlockChoice, Game) {
        use ffb_model::model::skill_def::SkillWithValue;
        let step = StepBlockChoice::new("dodge".into(), "jugger".into(), "push".into());
        let mut game = make_game();
        add_away_player(&mut game, "att"); // attacker at (6,5)
        add_home_player(&mut game, "def"); // defender at (5,5)
        // Attacker gets Strip Ball.
        game.team_away.players.last_mut().unwrap().starting_skills = vec![SkillWithValue::new(SkillId::StripBall)];
        game.team_home.players.last_mut().unwrap().starting_skills = defender_skills;
        // Defender carries the ball (ball coord == defender coord).
        let def_coord = game.field_model.player_coordinate("def").unwrap();
        game.field_model.ball_coordinate = Some(def_coord);
        game.field_model.ball_in_play = true;
        if !defender_standing {
            let st = game.field_model.player_state("def").unwrap();
            game.field_model.set_player_state("def", st.change_base(PS_FALLING));
        }
        game.acting_player.player_id = Some("att".into());
        game.defender_id = Some("def".into());
        (step, game)
    }

    #[test]
    fn strip_ball_pushing_carrier_knocks_ball_loose() {
        use ffb_model::model::catch_scatter_throw_in_mode::CatchScatterThrowInMode;
        let (step, mut game) = strip_ball_setup(vec![], true);
        let params = step.init_pushback(&mut game);
        assert!(params.iter().any(|p| matches!(p, StepParameter::CatchScatterThrowInMode(CatchScatterThrowInMode::ScatterBall))),
            "Strip Ball push of a carrier must publish SCATTER_BALL, got {:?}", params);
        assert!(params.iter().any(|p| matches!(p, StepParameter::BallKnockedLoose(true))),
            "Strip Ball push of a carrier must publish BALL_KNOCKED_LOOSE, got {:?}", params);
    }

    #[test]
    fn strip_ball_cancelled_by_sure_hands_with_tacklezones() {
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::model::catch_scatter_throw_in_mode::CatchScatterThrowInMode;
        // bb2025 canPreventStripBall == hasTacklezones(): a STANDING Sure Hands carrier keeps the ball.
        let (step, mut game) = strip_ball_setup(vec![SkillWithValue::new(SkillId::SureHands)], true);
        let params = step.init_pushback(&mut game);
        assert!(!params.iter().any(|p| matches!(p, StepParameter::CatchScatterThrowInMode(CatchScatterThrowInMode::ScatterBall))),
            "Sure Hands with tacklezones cancels Strip Ball — no SCATTER_BALL, got {:?}", params);
    }

    #[test]
    fn strip_ball_not_cancelled_when_carrier_has_no_tacklezones() {
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::model::catch_scatter_throw_in_mode::CatchScatterThrowInMode;
        // A Sure Hands carrier WITHOUT tacklezones (prone/falling) cannot prevent Strip Ball.
        let (step, mut game) = strip_ball_setup(vec![SkillWithValue::new(SkillId::SureHands)], false);
        let params = step.init_pushback(&mut game);
        assert!(params.iter().any(|p| matches!(p, StepParameter::CatchScatterThrowInMode(CatchScatterThrowInMode::ScatterBall))),
            "Sure Hands without tacklezones cannot cancel Strip Ball, got {:?}", params);
    }

    #[test]
    fn skull_result_sets_attacker_falling_and_next_step() {
        let mut step = StepBlockChoice::new("dodge".into(), "jugger".into(), "push".into());
        step.block_result = Some(BlockResult::Skull);
        let mut game = make_game();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn both_down_gotos_juggernaut_label() {
        let mut step = StepBlockChoice::new("dodge".into(), "jugger".into(), "push".into());
        step.block_result = Some(BlockResult::BothDown);
        let mut game = make_game();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("jugger"));
    }

    #[test]
    fn pow_gotos_pushback_label() {
        let mut step = StepBlockChoice::new("dodge".into(), "jugger".into(), "push".into());
        step.block_result = Some(BlockResult::Pow);
        let mut game = make_game();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("push"));
    }

    #[test]
    fn pushback_gotos_pushback_label() {
        let mut step = StepBlockChoice::new("dodge".into(), "jugger".into(), "push".into());
        step.block_result = Some(BlockResult::Pushback);
        let mut game = make_game();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("push"));
    }

    #[test]
    fn set_parameter_block_result_accepted() {
        let mut step = StepBlockChoice::new("d".into(), "j".into(), "p".into());
        step.set_parameter(&StepParameter::BlockResult(BlockResult::Skull));
        assert_eq!(step.block_result, Some(BlockResult::Skull));
    }

    #[test]
    fn set_parameter_old_defender_state_accepted() {
        let mut step = StepBlockChoice::new("d".into(), "j".into(), "p".into());
        let state = PlayerState::new(PS_STANDING);
        step.set_parameter(&StepParameter::OldDefenderState(state));
        assert!(step.old_defender_state.is_some());
    }

    #[test]
    fn pow_pushback_defender_no_dodge_falls_and_goto_pushback() {
        let mut step = StepBlockChoice::new("dodge".into(), "jugger".into(), "push".into());
        step.block_result = Some(BlockResult::PowPushback);
        let mut game = make_game();
        add_home_player(&mut game, "att");
        add_away_player(&mut game, "def");
        game.acting_player.player_id = Some("att".into());
        game.defender_id = Some("def".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.goto_label.as_deref(), Some("push"));
        assert_eq!(game.field_model.player_state("def").unwrap().base(), PS_FALLING);
    }

    #[test]
    fn pow_pushback_defender_has_dodge_no_attacker_tackle_goes_to_dodge_label() {
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::enums::SkillId;
        let mut step = StepBlockChoice::new("dodge".into(), "jugger".into(), "push".into());
        step.block_result = Some(BlockResult::PowPushback);
        let mut game = make_game();
        add_home_player(&mut game, "att");
        game.team_away.players.push(Player {
            id: "def".into(), name: "def".into(), nr: 2, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 4, passing: 4, armour: 9,
            starting_skills: vec![SkillWithValue::new(SkillId::Dodge)],
            extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.field_model.set_player_coordinate("def", FieldCoordinate::new(6, 5));
        game.field_model.set_player_state("def", PlayerState::new(PS_STANDING));
        game.acting_player.player_id = Some("att".into());
        game.defender_id = Some("def".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.goto_label.as_deref(), Some("dodge"));
        assert_eq!(game.field_model.player_state("def").unwrap().base(), PS_STANDING, "Dodge prevents falling");
    }

    #[test]
    fn pow_result_emits_report_block_choice() {
        use ffb_model::report::report_id::ReportId;
        let mut step = StepBlockChoice::new("dodge".into(), "jugger".into(), "push".into());
        step.block_result = Some(BlockResult::Pow);
        step.block_roll = vec![4];
        let mut game = make_game();
        add_away_player(&mut game, "def");
        game.defender_id = Some("def".into());
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.report_list.has_report(ReportId::BLOCK_CHOICE));
    }

    #[test]
    fn skull_result_emits_report_block_choice() {
        use ffb_model::report::report_id::ReportId;
        let mut step = StepBlockChoice::new("dodge".into(), "jugger".into(), "push".into());
        step.block_result = Some(BlockResult::Skull);
        step.block_roll = vec![1];
        let mut game = make_game();
        add_home_player(&mut game, "att");
        game.acting_player.player_id = Some("att".into());
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.report_list.has_report(ReportId::BLOCK_CHOICE));
    }

    #[test]
    fn tackle_cancels_dodge_emits_cancel_dodge_skill_use() {
        use ffb_model::report::report_id::ReportId;
        use ffb_model::model::skill_def::SkillWithValue;
        let mut step = StepBlockChoice::new("dodge".into(), "jugger".into(), "push".into());
        step.block_result = Some(BlockResult::PowPushback);
        let mut game = make_game();
        game.team_home.players.push(Player {
            id: "att".into(), name: "att".into(), nr: 1, position_id: "l".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![SkillWithValue::new(SkillId::Tackle)],
            extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.field_model.set_player_coordinate("att", FieldCoordinate::new(5, 5));
        game.field_model.set_player_state("att", PlayerState::new(PS_STANDING));
        game.team_away.players.push(Player {
            id: "def".into(), name: "def".into(), nr: 2, position_id: "l".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 4, passing: 4, armour: 9,
            starting_skills: vec![SkillWithValue::new(SkillId::Dodge)],
            extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.field_model.set_player_coordinate("def", FieldCoordinate::new(6, 5));
        game.field_model.set_player_state("def", PlayerState::new(PS_STANDING));
        game.acting_player.player_id = Some("att".into());
        game.defender_id = Some("def".into());
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.report_list.has_report(ReportId::SKILL_USE), "Tackle cancel dodge must emit ReportSkillUse");
        assert!(game.report_list.has_report(ReportId::BLOCK_CHOICE));
    }

    #[test]
    fn pow_pushback_defender_has_dodge_attacker_has_tackle_goes_to_pushback() {
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::enums::SkillId;
        let mut step = StepBlockChoice::new("dodge".into(), "jugger".into(), "push".into());
        step.block_result = Some(BlockResult::PowPushback);
        let mut game = make_game();
        game.team_home.players.push(Player {
            id: "att".into(), name: "att".into(), nr: 1, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![SkillWithValue::new(SkillId::Tackle)],
            extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.field_model.set_player_coordinate("att", FieldCoordinate::new(5, 5));
        game.field_model.set_player_state("att", PlayerState::new(PS_STANDING));
        game.team_away.players.push(Player {
            id: "def".into(), name: "def".into(), nr: 2, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 4, passing: 4, armour: 9,
            starting_skills: vec![SkillWithValue::new(SkillId::Dodge)],
            extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.field_model.set_player_coordinate("def", FieldCoordinate::new(6, 5));
        game.field_model.set_player_state("def", PlayerState::new(PS_STANDING));
        game.acting_player.player_id = Some("att".into());
        game.defender_id = Some("def".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.goto_label.as_deref(), Some("push"), "Tackle cancels Dodge");
        assert_eq!(game.field_model.player_state("def").unwrap().base(), PS_FALLING);
    }
}
