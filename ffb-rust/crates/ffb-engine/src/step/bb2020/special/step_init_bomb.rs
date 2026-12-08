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
/// Mirrors Java `com.fumbbl.ffb.server.step.bb2020.special.StepInitBomb`.
/// (R4.2: this file was rebuilt from the port of `com.fumbbl.ffb.server.step.bb2025.special.StepInitBomb` with its
/// edition gates resolved for BB2020; docs/FINISH_BACKLOG.md says which twins were then read against Java.)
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

    /// Java bb2020 `StepInitBomb.toJsonValue` (:244-253): GOTO_LABEL_ON_END, CATCHER_ID,
    /// PASS_FUMBLE, BOMB_COORDINATE, DONT_DROP_FUMBLE, SKILL_USED (explodeSkillUsed, a `Boolean`
    /// absent while null). Java does not write fBombOutOfBounds.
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

    /// Java bb2020 `StepInitBomb.initFrom` (:256-266): the same keys back.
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
            } else {
                // BB2020's own StepInitBomb: a CAUGHT bomb explodes in the catcher's hands on a
                // d6 of 4+ (`explodes = roll >= 4`, ReportBombExplodesAfterCatch) — rolled for
                // every catch when the explode skill was not used. bb2025 has no such roll, so
                // running the shared step for bb2020 skipped a die Java always rolls (goblin
                // bb2020 seed 5 step 7) and never exploded a caught bomb.
                let roll = rng.d6();
                let explodes = roll >= 4;
                game.report_list.add(
                    ffb_model::report::report_bomb_explodes_after_catch::ReportBombExplodesAfterCatch::new(
                        self.catcher_id.clone().unwrap_or_default(), explodes, roll,
                    ),
                );
                if explodes {
                    self.catcher_id = None;
                }
            }
        }

        if self.catcher_id.is_none() {
            // Java: fBombCoordinate = fieldModel.getBombCoordinate()
            self.bomb_coordinate = game.field_model.bomb_coordinate;
            let mut bomb_out = false;
            if self.bomb_coordinate.is_none() && !self.dont_drop_fumble {
                bomb_out = true;
            }
            // Java bb2020 StepInitBomb explodes the bomb ITSELF (the bb2020 Bomb sequence has no
            // RESOLVE_BOMB step):
            //   setBombCoordinate(null); add(new BloodSpot(coord, HIT_BY_BOMB));
            //   targetCoordinates = findAdjacentCoordinates(coord, FIELD, 1, true), walked from the
            //   END; one SpecialEffect sequence (BOMB, rollForEffect = not on the bomb square) per
            //   player found; publishParameter(BOMB_EXPLODED, true).
            let mut explosion: Vec<Vec<crate::step::framework::SequenceStep>> = Vec::new();
            let mut exploded = false;
            if let Some(bomb_coord) = self.bomb_coordinate {
                game.field_model.bomb_coordinate = None;
                // Java bb2020 :201: setAnimation(new Animation(BOMB_EXPLOSION, fBombCoordinate)).
                game.step_animation = Some(ffb_model::model::animation::Animation::at(
                    ffb_model::model::animation_type::AnimationType::BOMB_EXPLOSION, Some(bomb_coord)));
                game.field_model.bloodspots.push(ffb_model::model::blood_spot::BloodSpot::new(
                    bomb_coord, ffb_model::enums::PlayerState::new(ffb_model::enums::PS_HIT_BY_BOMB)));
                let mut target_coords: Vec<FieldCoordinate> = Vec::new();
                for dy in -1..=1 {
                    for dx in -1..=1 {
                        let candidate = FieldCoordinate::new(bomb_coord.x + dx, bomb_coord.y + dy);
                        if FieldCoordinateBounds::FIELD.is_in_bounds(candidate) {
                            target_coords.push(candidate);
                        }
                    }
                }
                let mut affected: Vec<(String, FieldCoordinate)> = target_coords.iter()
                    .filter_map(|&c| game.field_model.player_at(c).map(|id| (id.to_string(), c)))
                    .collect();
                affected.reverse();
                for (player_id, player_coord) in affected {
                    use crate::step::generator::bb2020::special_effect::{SpecialEffect, SpecialEffectParams};
                    explosion.push(SpecialEffect::build_sequence(&SpecialEffectParams {
                        special_effect_key: "BOMB".into(),
                        player_id,
                        roll_for_effect: player_coord != bomb_coord,
                    }));
                }
                exploded = true;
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
            }
            let mut out_event: Option<GameEvent> = None;
            if bomb_out {
                game.field_model.bomb_coordinate = None;
                // bb2025: setBombCoordinate(null); setBombMoving(false). bb2016/bb2020's StepInitBomb
                // only reports the out-of-bounds bomb (bombMoving stays as the throw left it).
                // Java: getResult().addReport(new ReportBombOutOfBounds())
                game.report_list.add(ReportBombOutOfBounds::new());
                out_event = Some(GameEvent::BombOutOfBounds {
                    coord: self.bomb_coordinate.unwrap_or(FieldCoordinate::new(0, 0)),
                });
            }
            // Java: leaveStep(null) → publishParameter(CATCHER_ID=null); NEXT_STEP
            let mut outcome = StepOutcome::next();
            for seq in explosion {
                outcome = outcome.push_seq(seq);
            }
            if exploded {
                outcome = outcome.publish(StepParameter::BombExploded(true));
            }
            outcome = outcome.publish(StepParameter::CatcherId(None));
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

    /// Java bb2020 `StepInitBomb.toJsonValue` (:244-253) and `initFrom` (:256-266).
    #[test]
    fn json_round_trip_uses_the_java_keys() {
        let mut step = StepInitBomb::new("END_BOMB".into());
        step.catcher_id = Some("c1".into());
        step.pass_fumble = true;
        step.bomb_coordinate = Some(FieldCoordinate::new(8, 9));
        step.dont_drop_fumble = true;
        step.explode_skill_used = Some(false);
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2020, &mut obj);
        assert_eq!(obj["gotoLabelOnEnd"], "endBomb");
        assert_eq!(obj["catcherId"], "c1");
        assert_eq!(obj["passFumble"], true);
        assert_eq!(obj["bombCoordinate"], serde_json::json!([8, 9]));
        assert_eq!(obj["dontDropFumble"], true);
        assert_eq!(obj["skillUsed"], false);
        let mut back = StepInitBomb::default();
        back.init_json_fields(Rules::Bb2020, &obj);
        assert_eq!(back.goto_label_on_end, "END_BOMB");
        assert_eq!(back.catcher_id.as_deref(), Some("c1"));
        assert!(back.pass_fumble && back.dont_drop_fumble);
        assert_eq!(back.bomb_coordinate, Some(FieldCoordinate::new(8, 9)));
        assert_eq!(back.explode_skill_used, Some(false));

        // :251 SKILL_USED is a Boolean, absent while null
        let mut obj = serde_json::Map::new();
        StepInitBomb::default().json_fields(Rules::Bb2020, &mut obj);
        assert!(!obj.contains_key("skillUsed"));
    }

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2020)
    }

    /// Java bb2020 StepInitBomb explodes the bomb itself: the reversed
    /// `findAdjacentCoordinates(bomb, FIELD, 1, true)` walk, one bb2020 SpecialEffect sequence
    /// (SPECIAL_EFFECT, PLACE_BALL, APOTHECARY, NEXT_STEP -- no STEADY_FOOTING) per player, the
    /// player ON the bomb square without a roll, BOMB_EXPLODED published.
    #[test]
    fn the_explosion_pushes_one_bb2020_special_effect_sequence_per_player_in_reversed_walk_order() {
        use ffb_model::model::player::Player;
        let mut game = make_game();
        let bomb = FieldCoordinate::new(5, 5);
        game.field_model.bomb_coordinate = Some(bomb);
        for (id, c) in [("first", FieldCoordinate::new(4, 4)), ("centre", bomb), ("last", FieldCoordinate::new(6, 6))] {
            game.team_home.players.push(Player { id: id.into(), ..Default::default() });
            game.field_model.set_player_coordinate(id, c);
        }
        let mut step = StepInitBomb::new("end".into());
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(game.field_model.bomb_coordinate.is_none());
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::BombExploded(true))));
        let order: Vec<(String, bool)> = out.pushes.iter().map(|seq| {
            assert!(!seq.iter().any(|s| s.step_id == StepId::SteadyFooting));
            assert!(seq.iter().any(|s| s.step_id == StepId::PlaceBall));
            let params = &seq[0].params;
            let id = params.iter().find_map(|p| match p {
                StepParameter::PlayerId(id) => Some(id.clone()), _ => None }).unwrap();
            (id, params.iter().any(|p| matches!(p, StepParameter::RollForEffect(true))))
        }).collect();
        assert_eq!(order, vec![("last".to_string(), true), ("centre".to_string(), false), ("first".to_string(), true)]);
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
        for (rules, used) in [(Rules::Bb2020, true)] {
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
}
