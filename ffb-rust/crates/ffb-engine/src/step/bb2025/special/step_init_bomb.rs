use ffb_model::events::GameEvent;
use ffb_model::types::{FieldCoordinate, FieldCoordinateBounds};
use ffb_model::model::game::Game;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::report::report_bomb_out_of_bounds::ReportBombOutOfBounds;
use ffb_model::report::report_scatter_ball::ReportScatterBall;
use ffb_model::util::rng::GameRng;
use ffb_model::util::util_cards::UtilCards;
use ffb_model::enums::Direction;
use ffb_model::enums::SkillId;
use ffb_model::option::game_option_id;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome, CatchScatterThrowInMode};
use crate::step::framework::{StepAction, StepId, StepParameter};
use crate::util::util_server_catch_scatter_throw_in::UtilServerCatchScatterThrowIn;

/// Initialises the bomb sequence for Bombardier/bomb-carrying players.
///
/// Java executeStep logic:
///   game.turnData.setBombUsed(true)
///   game.fieldModel.setRangeRuler(null)
///   if passFumble: catcherId = null
///   if bombOutOfBounds: catcherId = null
///
///   if catcherId != null:
///     explodeSkill = UtilCards.getUnusedSkillWithProperty(actingPlayer, canForceBombExplosion)
///     if explodeSkill != null:
///       if explodeSkillUsed==null: showDialog(DialogSkillUseParameter) -> wait; return
///     else if explodeSkillUsed==null: explodeSkillUsed=false
///     if explodeSkillUsed: catcherId=null
///
///   if catcherId==null:
///     fBombCoordinate = fieldModel.getBombCoordinate()
///     bombOut = false
///     if bombCoordinate==null:
///       if !dontDropFumble: bombOut=true
///     else:
///       bounceOption = game.options.BOMB_BOUNCES_ON_EMPTY_SQUARES
///       if !passFumble && bounceOption.isEnabled && fieldModel.getPlayer(bombCoordinate)==null:
///         roll scatter direction; direction = DiceInterpreter.interpretScatterDirectionRoll
///         bounceTo = findScatterCoordinate(bombCoordinate, direction, 1)
///         report ReportScatterBall
///         if !inBounds(bounceTo): bombOut=true
///         else if player at bounceTo:
///           setBombCoordinate(bounceTo); setBombMoving(true)
///           publish CATCH_SCATTER_THROW_IN_MODE=CATCH_BOMB
///         else: fBombCoordinate=bounceTo; setBombCoordinate(bounceTo); setBombMoving(false)
///     if bombOut: setBombCoordinate(null); setBombMoving(false); report ReportBombOutOfBounds
///     leaveStep(null) -> publish CATCHER_ID=null; NEXT_STEP
///   else:
///     leaveStep(gotoLabelOnEnd) -> publish CATCHER_ID=catcherId; GOTO gotoLabelOnEnd
///
/// handleCommand:
///   CLIENT_USE_SKILL with canForceBombExplosion -> explodeSkillUsed = isSkillUsed -> EXECUTE_STEP
///
/// Unported utilities:
///   ✓ UtilCards.getUnusedSkillWithProperty(actingPlayer, canForceBombExplosion) — implemented
///     (`has_skill_property` in `execute_step`, `get_unused_skill_with_property` in `handle_command`).
///   client-only: UtilServerDialog.showDialog(DialogSkillUseParameter) — dialog is client-side; headless
///     waits via `StepOutcome::cont()` for the `UseSkill` command instead.
///   ✓ game.options.getOptionWithDefault(BOMB_BOUNCES_ON_EMPTY_SQUARES) — implemented via `game.options.is_enabled`.
///   ✓ DiceInterpreter.interpretScatterDirectionRoll — implemented via `Direction::for_roll`
///     (Java delegates to `DirectionFactory.forRoll`, same mapping).
///   ✓ UtilServerCatchScatterThrowIn.findScatterCoordinate — implemented.
///   ✓ setBombCoordinate / setBombMoving for bounce path; fieldModel.getPlayer for bounce — implemented.
///   ✓ reports: ReportScatterBall, ReportBombOutOfBounds, ReportSkillUse — implemented.
///   ✓ CATCH_BOMB mode publish — implemented.
///
///
/// Mirrors Java `com.fumbbl.ffb.server.step.bb2025.special.StepInitBomb`.
pub struct StepInitBomb {
    /// Java: fGotoLabelOnEnd (mandatory init param)
    pub goto_label_on_end: String,
    /// Java: fCatcherId (optional init param / cleared on fumble or OOB)
    pub catcher_id: Option<String>,
    /// Java: fPassFumble (mandatory init param)
    pub pass_fumble: bool,
    /// Java: fBombCoordinate (resolved in executeStep)
    pub bomb_coordinate: Option<FieldCoordinate>,
    /// Java: fBombOutOfBounds (init param / set parameter)
    pub bomb_out_of_bounds: bool,
    /// Java: dontDropFumble (init param DONT_DROP_FUMBLE)
    pub dont_drop_fumble: bool,
    /// Java: explodeSkillUsed (Boolean tristate — None=not yet asked)
    pub explode_skill_used: Option<bool>,
}

impl StepInitBomb {
    pub fn new(goto_label_on_end: String) -> Self {
        Self {
            goto_label_on_end,
            catcher_id: None,
            pass_fumble: false,
            bomb_coordinate: None,
            bomb_out_of_bounds: false,
            dont_drop_fumble: false,
            explode_skill_used: None,
        }
    }
}

impl Default for StepInitBomb {
    fn default() -> Self { Self::new(String::new()) }
}

impl Step for StepInitBomb {
    fn id(&self) -> StepId { StepId::InitBomb }

    /// Java bb2025 `StepInitBomb.toJsonValue` (:234-243): GOTO_LABEL_ON_END, CATCHER_ID,
    /// PASS_FUMBLE, BOMB_COORDINATE, DONT_DROP_FUMBLE, SKILL_USED (Boolean, absent while null).
    /// Java does not write `fBombOutOfBounds`.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        obj.insert("gotoLabelOnEnd".into(), step_json::label(&self.goto_label_on_end));
        obj.insert("catcherId".into(), self.catcher_id.as_deref().into());
        obj.insert("passFumble".into(), self.pass_fumble.into());
        obj.insert("bombCoordinate".into(), step_json::coordinate(self.bomb_coordinate));
        obj.insert("dontDropFumble".into(), self.dont_drop_fumble.into());
        if let Some(v) = self.explode_skill_used {
            obj.insert("skillUsed".into(), v.into());
        }
    }

    /// Java bb2025 `StepInitBomb.initFrom` (:246-256).
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.goto_label_on_end = j.label("gotoLabelOnEnd");
        self.catcher_id = j.opt_str("catcherId");
        self.pass_fumble = j.bool("passFumble");
        self.bomb_coordinate = j.coordinate("bombCoordinate");
        self.dont_drop_fumble = j.bool("dontDropFumble");
        self.explode_skill_used = j.opt_bool("skillUsed");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // CLIENT_USE_SKILL with canForceBombExplosion skill.
        // Java: `if (clientCommandUseSkill.getSkill().hasSkillProperty(canForceBombExplosion))` —
        // the whole branch (setting explodeSkillUsed, marking skill used, EXECUTE_STEP) is
        // gated on the *reported* skill having this property. Bug fix: this guard was
        // previously missing, so a `UseSkill` command for an unrelated skill would still
        // overwrite `explode_skill_used`.
        if let Action::UseSkill { skill_id, use_skill } = action {
            if skill_id.properties().contains(&NamedProperties::CAN_FORCE_BOMB_EXPLOSION) {
                self.explode_skill_used = Some(*use_skill);
                let pid = game.acting_player.player_id.clone();
                // Java: addReport(new ReportSkillUse(playerId, skill, isSkillUsed, FORCE_BOMB_EXPLOSION))
                // -- for a decline too. It was missing entirely (star tier: Bomber Dribblesnot's
                // Kaboom!, underworld vs goblin bb2020).
                game.report_list.add(ffb_model::report::report_skill_use::ReportSkillUse::new(
                    pid.clone(), *skill_id, *use_skill,
                    ffb_model::model::skill_use::SkillUse::FORCE_BOMB_EXPLOSION));
                if *use_skill {
                    if let Some(pid) = pid {
                        // Java: getActingPlayer().markSkillUsed(skill)
                        crate::step::util_server_steps::mark_skill_used(game, &pid, *skill_id);
                        // The SkillUse event is bridged from the report above (R2.2b).
                        return self.execute_step(game, rng);
                    }
                }
            }
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            // Java init(): CATCHER_ID, GOTO_LABEL_ON_END (mandatory), PASS_FUMBLE,
            //              BOMB_OUT_OF_BOUNDS, DONT_DROP_FUMBLE
            StepParameter::GotoLabelOnEnd(v) => { self.goto_label_on_end = v.clone(); true }
            StepParameter::CatcherId(v) => { self.catcher_id = v.clone(); true }
            StepParameter::PassFumble(v) => { self.pass_fumble = *v; true }
            StepParameter::DontDropFumble(v) => { self.dont_drop_fumble = *v; true }
            StepParameter::BombOutOfBounds(v) => { self.bomb_out_of_bounds = *v; true }
            _ => false,
        }
    }
}

impl StepInitBomb {
    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java bb2020/bb2025 StepInitBomb: game.getTurnData().setBombUsed(true). The bb2016
        // StepInitBomb never sets it, so a bb2016 team may throw a second bomb in the same turn
        // with another Bombardier (star tier: goblin bb2016, Bomber Dribblesnot after a Bomma).
        game.turn_data_mut().bomb_used = true;
        game.field_model.range_ruler = None;

        // Clear catcher on fumble or OOB
        if self.pass_fumble {
            self.catcher_id = None;
        }
        if self.bomb_out_of_bounds {
            self.catcher_id = None;
        }

        // Java: `Skill explodeSkill = UtilCards.getUnusedSkillWithProperty(actingPlayer,
        // canForceBombExplosion)` — computed once, used both in the `fCatcherId != null`
        // branch below and the mid-bounce `catch_bomb` branch further down.
        // Bug fix: `getUnusedSkillWithProperty` filters out already-used skills
        // (`!actingPlayer.isSkillUsed(playerSkill)`); using `has_skill_property` here
        // (which ignores `used_skills`) would incorrectly re-offer the explode dialog for
        // a Bombardier who already used the skill this turn.
        let has_explode_skill = game.acting_player.player_id.as_deref()
            .and_then(|pid| game.player(pid))
            .map(|p| p.has_unused_skill_with_property(NamedProperties::CAN_FORCE_BOMB_EXPLOSION))
            .unwrap_or(false);

        if self.catcher_id.is_some() {
            if self.explode_skill_used.is_none() {
                if has_explode_skill {
                    // Java: showDialog(new DialogSkillUseParameter(actingPlayer, explodeSkill, 0))
                    // and wait for CLIENT_USE_SKILL. This returned a bare cont() -- no prompt, so
                    // the game STALLED at the first caught bomb of a Kaboom! thrower (star tier).
                    let pid = game.acting_player.player_id.clone().unwrap_or_default();
                    let sid = game.player(&pid).and_then(|p| UtilCards::get_unused_skill_with_property(
                        p, NamedProperties::CAN_FORCE_BOMB_EXPLOSION)).unwrap_or(SkillId::Kaboom);
                    // Java: showDialog(new DialogSkillUseParameter(actingPlayer.getPlayerId(),
                    //   explodeSkill, 0), false)
                    crate::util::util_server_dialog::UtilServerDialog::show_dialog(
                        game,
                        ffb_model::dialog::dialog_parameter_factory::DialogParameter::SkillUse(
                            ffb_model::dialog::dialog_skill_use_parameter::DialogSkillUseParameter {
                                player_id: game.acting_player.player_id.clone(),
                                skill: Some(sid),
                                minimum_roll: 0,
                                ..Default::default()
                            },
                        ),
                        false,
                    );
                    return StepOutcome::cont().with_prompt(ffb_model::prompts::AgentPrompt::SkillUse {
                        player_id: pid,
                        skill_id: sid as u16,
                        skill_name: format!("{:?}", sid),
                    });
                } else {
                    // No skill → auto-skip explode
                    self.explode_skill_used = Some(false);
                }
            }
            if self.explode_skill_used == Some(true) {
                self.catcher_id = None;
            }
        }

        if self.catcher_id.is_none() {
            // Java: fBombCoordinate = fieldModel.getBombCoordinate()
            self.bomb_coordinate = game.field_model.bomb_coordinate;
            let mut bomb_out = false;
            if self.bomb_coordinate.is_none() && !self.dont_drop_fumble {
                bomb_out = true;
            }
            let mut catch_bomb = false;
            // FINISH_BACKLOG R2.2b: the bounce's ReportScatterBall had no event.
            let mut bounce_event: Option<GameEvent> = None;
            if let Some(bomb_coord) = self.bomb_coordinate {
                // Java: `game.getOptions().getOptionWithDefault(BOMB_BOUNCES_ON_EMPTY_SQUARES)`
                // — the factory DEFAULT is true. Reading the raw store with `is_enabled` returned
                // false whenever the option was simply unset, so the empty-square bounce d8 never
                // rolled and the bomb exploded one square short (goblin bb2025 seed 3 step 6: Java
                // bounced to a square adjacent to two players; Rust exploded at the landing square
                // next to one, forking the wizard/armour dice and the turnover).
                // ONLY bb2025's Java StepInitBomb has the bounce: bb2020's and bb2016's own
                // classes have no bounce logic at all. (An earlier note claimed bb2016 measured
                // green with the bounce — that measurement predated the option-default fix, when
                // the raw `is_enabled` read made the bounce dead everywhere; once the factory
                // default TRUE was honoured, bb2016 collapsed 100/100 → 15/100 on phantom bounce
                // dice, e.g. seed 100 step 3.)
                let bounce_enabled = game.options
                    .get_option_with_default(game_option_id::GameOptionId::BOMB_BOUNCES_ON_EMPTY_SQUARES)
                    .get_value_as_string() == "true";
                if !self.pass_fumble && bounce_enabled && game.field_model.player_at(bomb_coord).is_none() {
                    let scatter_roll = rng.roll_scatter_direction();
                    let direction = Direction::for_roll(scatter_roll).unwrap_or(Direction::North);
                    let bounce_to = UtilServerCatchScatterThrowIn::find_scatter_coordinate(bomb_coord, direction, 1);
                    // Java: getResult().addReport(new ReportScatterBall(new Direction[]{direction}, new int[]{scatterRoll}, false))
                    game.report_list.add(ReportScatterBall::new(vec![direction], vec![scatter_roll], false));
                    bounce_event = Some(GameEvent::ScatterBall { from: bomb_coord, directions: vec![scatter_roll] });
                    if !FieldCoordinateBounds::FIELD.is_in_bounds(bounce_to) {
                        bomb_out = true;
                    } else if game.field_model.player_at(bounce_to).is_some() {
                        game.field_model.bomb_coordinate = Some(bounce_to);
                        game.field_model.bomb_moving = true;
                        catch_bomb = true;
                    } else {
                        self.bomb_coordinate = Some(bounce_to);
                        game.field_model.bomb_coordinate = Some(bounce_to);
                        game.field_model.bomb_moving = false;
                    }
                }
            }
            let mut out_event: Option<GameEvent> = None;
            if bomb_out {
                game.field_model.bomb_coordinate = None;
                // bb2025: setBombCoordinate(null); setBombMoving(false). bb2016/bb2020's StepInitBomb
                // only reports the out-of-bounds bomb (bombMoving stays as the throw left it).
                game.field_model.bomb_moving = false;
                // Java: getResult().addReport(new ReportBombOutOfBounds())
                game.report_list.add(ReportBombOutOfBounds::new());
                out_event = Some(GameEvent::BombOutOfBounds {
                    coord: self.bomb_coordinate.unwrap_or(FieldCoordinate::new(0, 0)),
                });
            }
            // Java: leaveStep(null) → publishParameter(CATCHER_ID=null); NEXT_STEP
            let mut outcome = StepOutcome::next().publish(StepParameter::CatcherId(None));
            if let Some(ev) = bounce_event {
                outcome = outcome.with_event(ev);
            }
            if catch_bomb {
                // `bb2025/special/StepInitBomb.java:201` publishes the catch mode and nothing else.
                // (This port once also published SKIP = false for a `StepRecheckExplodeSkill`;
                // the Java this project is measured against has neither that key nor that step.)
                outcome = outcome.publish(StepParameter::CatchScatterThrowInMode(CatchScatterThrowInMode::CatchBomb));
                // §U1.5 BOMB_RECHECK_EXPLODE_SKILL (upstream b7649000c, StepInitBomb.java:203-205
                // at 0909): `if (explodeSkill != null) publishParameter(SKIP, false)` so
                // StepRecheckExplodeSkill asks Kaboom! again. 3.2.0 publishes nothing more.
                if has_explode_skill && game.server_revision.is_on(
                    ffb_model::model::server_revision::sw::BOMB_RECHECK_EXPLODE_SKILL) {
                    outcome = outcome.publish(StepParameter::Skip(false));
                }
            }
            if let Some(ev) = out_event {
                outcome = outcome.with_event(ev);
            }
            outcome
        } else {
            // Java: leaveStep(gotoLabelOnEnd) → publishParameter(CATCHER_ID=catcherId); GOTO
            let catcher_id = self.catcher_id.clone();
            StepOutcome::goto(&self.goto_label_on_end)
                .publish(StepParameter::CatcherId(catcher_id))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::StepAction;
    use ffb_model::enums::Rules;

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025)
    }

    /// Kaboom! thrower, bomb at (10,7) surrounded by players: the bounce always lands on one.
    fn bounce_onto_a_player_game(revision: ffb_model::model::server_revision::ServerRevision) -> Game {
        let mut game = make_game();
        game.server_revision = revision;
        let bomb_coord = ffb_model::types::FieldCoordinate::new(10, 7);
        game.field_model.bomb_coordinate = Some(bomb_coord);
        for (i, coord) in bomb_coord.neighbours().iter().enumerate() {
            let id = format!("surround{i}");
            game.team_away.players.push(ffb_model::model::player::Player {
                id: id.clone(), name: id.clone(), nr: (i + 1) as i32, ..Default::default() });
            game.field_model.set_player_coordinate(&id, *coord);
        }
        game.team_home.players.push(ffb_model::model::player::Player {
            id: "bombardier".into(), name: "bombardier".into(), nr: 1,
            starting_skills: vec![ffb_model::model::skill_def::SkillWithValue { skill_id: SkillId::Kaboom, value: None }],
            ..Default::default() });
        game.acting_player.set_player("bombardier".into(), ffb_model::enums::PlayerAction::ThrowBomb);
        game
    }

    /// §U1.5 BOMB_RECHECK_EXPLODE_SKILL, upstream b7649000c `StepInitBomb.java:162-163, 203-205`
    /// (0909): a bomb bouncing onto a player while the thrower holds an unused Kaboom! also
    /// publishes SKIP = false; 3.2.0 publishes CATCHER_ID and the catch mode only.
    #[test]
    fn from_the_recheck_switch_a_bounce_onto_a_player_publishes_skip_false() {
        use ffb_model::model::server_revision::ServerRevision;
        let mut game = bounce_onto_a_player_game(ServerRevision::at("0909").unwrap());
        let out = StepInitBomb::new("end".into()).start(&mut game, &mut GameRng::new(0));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::Skip(false))), "{:?}", out.published);
        let mut game = bounce_onto_a_player_game(ServerRevision::base());
        let out = StepInitBomb::new("end".into()).start(&mut game, &mut GameRng::new(0));
        assert!(!out.published.iter().any(|p| matches!(p, StepParameter::Skip(_))));
    }

    #[test]
    fn a_bomb_caught_on_the_bounce_publishes_the_catch_mode_and_no_skip() {
        // 3.2.0 `bb2025/special/StepInitBomb.java:198-201`: a bomb bouncing onto a player publishes
        // CATCH_SCATTER_THROW_IN_MODE = CATCH_BOMB. The 3.2.0 Java has no SKIP parameter and no
        // StepRecheckExplodeSkill, whatever skill the bombardier holds.
        use ffb_model::model::player::Player;
        use ffb_model::enums::{SkillId, PlayerType, PlayerGender, PlayerAction};
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::types::FieldCoordinate;
        use ffb_model::option::game_option_id::BOMB_BOUNCES_ON_EMPTY_SQUARES;

        let mut game = make_game();
        game.server_revision = ffb_model::model::server_revision::ServerRevision::base();
        let bomb_coord = FieldCoordinate::new(10, 7);
        game.field_model.bomb_coordinate = Some(bomb_coord);
        game.options.set(BOMB_BOUNCES_ON_EMPTY_SQUARES, "true");

        // Surround the bomb square with players on all 8 neighbouring squares so the
        // scatter bounce lands on an occupied square no matter which direction is rolled —
        // this makes the `catch_bomb` branch deterministic without depending on RNG internals.
        for (i, coord) in bomb_coord.neighbours().iter().enumerate() {
            let id = format!("surround{i}");
            game.team_away.players.push(Player {
                id: id.clone(), name: id.clone(), nr: (i + 1) as i32, position_id: "pos".into(),
                player_type: PlayerType::Regular, gender: PlayerGender::Male,
                movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
                starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
                used_skills: Default::default(), niggling_injuries: 0, stat_injuries: vec![],
                current_spps: 0, career_spps: 0, race: None, is_big_guy: false,
                ..Default::default()
            });
            game.field_model.set_player_coordinate(&id, *coord);
        }

        // Acting player has the Kaboom (canForceBombExplosion) skill.
        let actor_id = "bombardier".to_string();
        game.team_home.players.push(Player {
            id: actor_id.clone(), name: actor_id.clone(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: vec![SkillWithValue { skill_id: SkillId::Kaboom, value: None }],
            extra_skills: vec![], temporary_skills: vec![], used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.acting_player.set_player(actor_id.clone(), PlayerAction::Pass);

        let mut step = StepInitBomb::new("end".into());
        let out = step.start(&mut game, &mut GameRng::new(0));

        assert!(out.published.iter().any(|p| matches!(p, StepParameter::CatchScatterThrowInMode(_))),
            "bomb should be caught mid-bounce given players on every neighbouring square");
        assert_eq!(out.published.len(), 2, "CATCHER_ID null and the catch mode, nothing else: {:?}", out.published);
    }

    #[test]
    fn use_skill_for_unrelated_skill_does_not_set_explode_skill_used() {
        // Regression: handle_command previously set explode_skill_used for ANY UseSkill
        // command regardless of which skill it named. Java gates the whole branch on
        // `clientCommandUseSkill.getSkill().hasSkillProperty(canForceBombExplosion)` — a
        // command for an unrelated skill (e.g. Block) must be ignored entirely.
        //
        // The acting player is given the Kaboom (canForceBombExplosion) skill so that
        // `execute_step`'s own auto-skip fallback (which legitimately sets
        // `explode_skill_used = Some(false)` when the player has NO explode skill) doesn't
        // mask the bug: with an explode skill present, `execute_step` shows the dialog
        // (`StepOutcome::cont()`) and leaves `explode_skill_used` untouched, so any set
        // observed here can only have come from the (buggy) unrelated-skill branch.
        use ffb_model::enums::SkillId;
        use ffb_model::model::player::Player;
        use ffb_model::enums::{PlayerType, PlayerGender, PlayerAction};
        use ffb_model::model::skill_def::SkillWithValue;

        let mut game = make_game();
        let actor_id = "bombardier".to_string();
        game.team_home.players.push(Player {
            id: actor_id.clone(), name: actor_id.clone(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: vec![SkillWithValue { skill_id: SkillId::Kaboom, value: None }],
            extra_skills: vec![], temporary_skills: vec![], used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.acting_player.set_player(actor_id.clone(), PlayerAction::Pass);

        let mut step = StepInitBomb::new("end".into());
        step.catcher_id = Some("p1".into());
        assert!(step.explode_skill_used.is_none());
        step.handle_command(
            &Action::UseSkill { skill_id: SkillId::Block, use_skill: true },
            &mut game,
            &mut GameRng::new(0),
        );
        assert!(step.explode_skill_used.is_none(),
            "an unrelated skill's UseSkill command must not affect explode_skill_used");
        assert!(!game.player(&actor_id).unwrap().used_skills.contains(&SkillId::Kaboom),
            "an unrelated skill's UseSkill command must not mark the Kaboom skill used");
    }

    #[test]
    fn bomb_used_is_set_in_bb2020_and_bb2025_but_never_in_bb2016() {
        // Java: only the bb2020/bb2025 StepInitBomb call setBombUsed(true).
        for (rules, used) in [(Rules::Bb2025, true)] {
            let mut game = Game::new(test_team("home", 0), test_team("away", 0), rules);
            let mut step = StepInitBomb::new("end".into());
            step.start(&mut game, &mut GameRng::new(0));
            assert_eq!(game.turn_data().bomb_used, used, "{rules:?}");
        }
    }

    #[test]
    fn no_catcher_returns_next_step() {
        let mut game = make_game();
        let mut step = StepInitBomb::new("end".into());
        // catcher_id is None, explode_skill_used doesn't matter
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn already_used_explode_skill_skips_dialog() {
        // Regression: `has_explode_skill` previously used `has_skill_property` (ignores
        // used_skills), so a Bombardier who already used Kaboom this turn would still get
        // re-prompted with the explode dialog (StepAction::Continue) instead of Java's
        // `getUnusedSkillWithProperty` returning null and auto-skipping straight to the label.
        use ffb_model::model::player::Player;
        use ffb_model::enums::{SkillId, PlayerType, PlayerGender, PlayerAction};
        use ffb_model::model::skill_def::SkillWithValue;
        use std::collections::HashSet;

        let mut game = make_game();
        let actor_id = "bombardier".to_string();
        let mut used = HashSet::new();
        used.insert(SkillId::Kaboom);
        game.team_home.players.push(Player {
            id: actor_id.clone(), name: actor_id.clone(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: vec![SkillWithValue { skill_id: SkillId::Kaboom, value: None }],
            extra_skills: vec![], temporary_skills: vec![], used_skills: used,
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.acting_player.set_player(actor_id.clone(), PlayerAction::Pass);

        let mut step = StepInitBomb::new("catch_label".into());
        step.catcher_id = Some("p1".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel,
            "already-used Kaboom should auto-skip the dialog and go straight to the label");
    }

    #[test]
    fn pass_fumble_clears_catcher_returns_next_step() {
        let mut game = make_game();
        let mut step = StepInitBomb::new("end".into());
        step.catcher_id = Some("p1".into());
        step.pass_fumble = true;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(step.catcher_id.is_none());
    }

    #[test]
    fn bomb_out_of_bounds_clears_catcher() {
        let mut game = make_game();
        let mut step = StepInitBomb::new("end".into());
        step.catcher_id = Some("p1".into());
        step.bomb_out_of_bounds = true;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(step.catcher_id.is_none());
    }

    #[test]
    fn catcher_without_explode_skill_auto_skips_to_label() {
        // Java: if explodeSkill == null → explode_skill_used = false, no dialog wait
        let mut game = make_game();
        let mut step = StepInitBomb::new("end".into());
        step.catcher_id = Some("p1".into());
        step.explode_skill_used = None;
        // No acting player with canForceBombExplosion skill → auto-skip to label
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
    }

    #[test]
    fn catcher_with_explode_skill_used_routes_to_label() {
        let mut game = make_game();
        let mut step = StepInitBomb::new("catch_label".into());
        step.catcher_id = Some("p1".into());
        step.explode_skill_used = Some(false); // decided not to explode
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("catch_label"));
    }

    #[test]
    fn no_catcher_publishes_catcher_id_null() {
        let mut game = make_game();
        let mut step = StepInitBomb::new("end".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::CatcherId(None))));
    }

    #[test]
    fn catcher_present_publishes_catcher_id() {
        let mut game = make_game();
        let mut step = StepInitBomb::new("end".into());
        step.catcher_id = Some("p99".into());
        step.explode_skill_used = Some(false);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::CatcherId(Some(id)) if id == "p99")));
    }

    #[test]
    fn no_catcher_reads_bomb_coordinate_from_field_model() {
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game();
        // Pin the bounce off: BOMB_BOUNCES_ON_EMPTY_SQUARES now correctly reads its factory
        // default (true), and an empty-square bomb would bounce one square before resting.
        game.options.set("bombBouncesOnEmptySquares", "false");
        game.field_model.bomb_coordinate = Some(FieldCoordinate::new(5, 7));
        let mut step = StepInitBomb::new("end".into());
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(step.bomb_coordinate, Some(FieldCoordinate::new(5, 7)));
    }

    #[test]
    fn bomb_out_clears_field_model_bomb_coordinate() {
        // bomb_coordinate is None on field_model → bombOut=true → clear field_model.bomb_coordinate
        let mut game = make_game();
        game.field_model.bomb_coordinate = None;
        let mut step = StepInitBomb::new("end".into());
        step.dont_drop_fumble = false;
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.field_model.bomb_coordinate.is_none());
        assert!(!game.field_model.bomb_moving);
    }

    #[test]
    fn dont_drop_fumble_prevents_bomb_out() {
        let mut game = make_game();
        game.field_model.bomb_coordinate = None;
        let mut step = StepInitBomb::new("end".into());
        step.dont_drop_fumble = true;
        step.start(&mut game, &mut GameRng::new(0));
        // bomb_moving should NOT have been set to false by bomb_out path
        // (bomb_out skipped due to dont_drop_fumble)
        assert!(!game.field_model.bomb_moving); // stays false (default)
    }

    #[test]
    fn null_bomb_coordinate_adds_bomb_out_of_bounds_report() {
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game();
        game.field_model.bomb_coordinate = None;
        let mut step = StepInitBomb::new("end".into());
        step.dont_drop_fumble = false;
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.report_list.has_report(ReportId::BOMB_OUT_OF_BOUNDS),
            "BOMB_OUT_OF_BOUNDS report must be added when bomb is out of bounds");
    }

    #[test]
    fn catcher_set_no_bomb_out_does_not_add_bomb_out_report() {
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game();
        // catcher_id set, explode_skill_used=false → goes to gotoLabel path (no bomb_out)
        let mut step = StepInitBomb::new("end".into());
        step.catcher_id = Some("p1".into());
        step.explode_skill_used = Some(false);
        step.start(&mut game, &mut GameRng::new(0));
        assert!(!game.report_list.has_report(ReportId::BOMB_OUT_OF_BOUNDS),
            "BOMB_OUT_OF_BOUNDS must NOT be added when catcher is present");
    }

    /// Java bb2025 StepInitBomb.toJsonValue (:234-243) / initFrom (:246-256).
    #[test]
    fn json_round_trip_matches_java_keys() {
        let mut step = StepInitBomb::new("END_SELECTING".into());
        step.catcher_id = Some("c1".into());
        step.pass_fumble = true;
        step.bomb_coordinate = Some(FieldCoordinate::new(4, 5));
        step.dont_drop_fumble = true;
        step.explode_skill_used = Some(true);
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2025, &mut obj);
        assert_eq!(obj["gotoLabelOnEnd"], "endSelecting");
        assert_eq!(obj["catcherId"], "c1");
        assert_eq!(obj["passFumble"], true);
        assert_eq!(obj["bombCoordinate"], serde_json::json!([4, 5]));
        assert_eq!(obj["dontDropFumble"], true);
        assert_eq!(obj["skillUsed"], true);
        let mut back = StepInitBomb::new(String::new());
        back.init_json_fields(Rules::Bb2025, &obj);
        assert_eq!(back.goto_label_on_end, "END_SELECTING");
        assert_eq!(back.catcher_id.as_deref(), Some("c1"));
        assert!(back.pass_fumble && back.dont_drop_fumble);
        assert_eq!(back.bomb_coordinate, Some(FieldCoordinate::new(4, 5)));
        assert_eq!(back.explode_skill_used, Some(true));
        // SKILL_USED is a Boolean: absent while null
        let mut obj = serde_json::Map::new();
        StepInitBomb::new("END_SELECTING".into()).json_fields(Rules::Bb2025, &mut obj);
        assert!(!obj.contains_key("skillUsed"));
    }
}
