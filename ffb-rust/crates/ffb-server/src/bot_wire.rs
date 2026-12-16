//! FINISH_BACKLOG R9.1: a seated bot's decision as the client commands a Java client sends for
//! it, so that a bot game's tape can be replayed by both engines through their command paths.
//!
//! The bots play the engine's folded actions (`Action`); the Java client sends commands, some
//! decisions taking two (a block is `CLIENT_ACTING_PLAYER(BLOCK)` then `CLIENT_BLOCK`). The
//! mapping is the inverse of `decode_command` (server_command_handler_factory.rs) together with
//! the pairs the Java parity harness sends for the folded declarations (ParityRunner
//! `actionFromName`, `sendConcreteAction`): coordinates in the coach's own view (the away coach's
//! mirrored), a Foul declared as FOUL_MOVE, a Blitz as BLITZ_MOVE, a pass as PASS_MOVE then
//! CLIENT_PASS. A decision with no such command is an error naming it: the tape stops there.
use ffb_engine::action::{Action, PlayerActionChoice};
use ffb_engine::legal_actions::TeamSide;
use ffb_model::enums::PlayerAction;
use ffb_model::model::game::Game;
use ffb_model::prompts::AgentPrompt;
use ffb_model::types::FieldCoordinate;
use serde_json::{json, Value};

/// The client commands (Java JSON) the coach of `side` sends for `action` while `prompt` waits.
pub fn encode(game: &Game, prompt: Option<&AgentPrompt>, side: TeamSide, action: &Action) -> Result<Vec<Value>, String> {
    let away = side == TeamSide::Away;
    let view = |c: FieldCoordinate| if away { c.transform() } else { c };
    let coord = |c: FieldCoordinate| view(c).to_json_value();
    let acting = game.acting_player.player_id.clone();
    let dialog = game.dialog_parameter.as_ref().and_then(|d| d.to_json_value(game.rules).ok()).unwrap_or(Value::Null);
    let skill_name = |s: ffb_model::enums::SkillId| {
        ffb_model::factory::skill_factory::SkillFactory::name_in(game.rules, s)
            .map(str::to_string)
            .ok_or_else(|| format!("no Java name for skill {s:?}"))
    };
    let re_rolled_action = || dialog.get("reRolledAction").cloned().filter(|v| !v.is_null())
        .or_else(|| match prompt {
            Some(AgentPrompt::ReRollOffer { action, .. }) => Some(json!(action)),
            _ => None,
        })
        .unwrap_or(Value::Null);
    let unencoded = || Err(format!("{action:?}").chars().take(160).collect::<String>());
    let one = |v: Value| Ok(vec![v]);
    match action {
        Action::StartGame { .. } => one(json!({"netCommandId": "clientStartGame"})),
        Action::CoinChoice { heads } => one(json!({"netCommandId": "clientCoinChoice", "choiceHeads": heads})),
        Action::ReceiveChoice { receive } => one(json!({"netCommandId": "clientReceiveChoice", "choiceReceive": receive})),
        Action::PlacePlayer { player_id, coord } => one(json!({"netCommandId": "clientSetupPlayer",
            "playerId": player_id, "coordinate": coord.to_json_value()})),
        Action::ConfirmSetup | Action::EndTurn => one(json!({"netCommandId": "clientEndTurn",
            "turnMode": game.turn_mode.name(), "playersAtCoordinates": {}})),
        Action::KickBall { coord } => one(json!({"netCommandId": "clientKickoff", "ballCoordinate": coord.to_json_value()})),
        Action::Touchback { player_id } => {
            let c = game.field_model.player_coordinate(player_id).ok_or("touchback: the player has no square")?;
            one(json!({"netCommandId": "clientTouchback", "ballCoordinate": coord(c)}))
        }
        Action::EndPlayerAction => one(deselect()),
        Action::ActivatePlayer { player_id, player_action, block_defender_id } =>
            activation(game, side, player_id, *player_action, block_defender_id.as_deref()).ok_or(()).or_else(|_| unencoded()),
        Action::Move { path } | Action::BlitzMove { path } => {
            let id = acting.clone().ok_or("move: no acting player")?;
            let from = game.field_model.player_coordinate(&id).ok_or("move: the acting player has no square")?;
            let name = if matches!(action, Action::BlitzMove { .. }) { "clientBlitzMove" } else { "clientMove" };
            one(json!({"netCommandId": name, "actingPlayerId": id, "coordinateFrom": coord(from),
                "coordinatesTo": path.iter().map(|c| coord(*c)).collect::<Vec<_>>(), "ballAndChainReRollSetting": null}))
        }
        Action::Block { defender_id } => one(block(acting.as_deref().unwrap_or_default(), defender_id, Kind::Plain)),
        Action::Foul { target_id } => one(foul(acting.as_deref().unwrap_or_default(), target_id)),
        Action::HandOff { receiver_id } => one(hand_over(acting.as_deref().unwrap_or_default(), receiver_id)),
        Action::Pass { coord: c } => one(json!({"netCommandId": "clientPass", "actingPlayerId": acting, "targetCoordinate": coord(*c)})),
        Action::HypnoticGaze { target_id } => one(gaze(acting.as_deref().unwrap_or_default(), target_id)),
        Action::BlockChoice { die_index, target_id: None } => one(json!({"netCommandId": "clientBlockChoice", "diceIndex": die_index})),
        // ParityRunner RE_ROLL_BLOCK_FOR_TARGETS(_PROPERTIES): a multiple block's die is
        // CLIENT_BLOCK_OR_RE_ROLL_CHOICE_FOR_TARGET (target, die, no Pro -1, no re-roll source).
        Action::BlockChoice { die_index, target_id: Some(t) } => one(json!({
            "netCommandId": "clientBlockOrReRollChoiceForTarget", "playerId": t, "diceIndex": die_index, "proIndex": -1})),
        Action::PushTo { coord: c } => match prompt {
            Some(AgentPrompt::Pushback { defender_id, .. }) => one(json!({"netCommandId": "clientPushback",
                "pushback": {"playerId": defender_id, "coordinate": coord(*c)}})),
            _ => unencoded(),
        },
        Action::Pushback { player_id, coord: c } => one(json!({"netCommandId": "clientPushback",
            "pushback": {"playerId": player_id, "coordinate": coord(*c)}})),
        Action::FollowUp { follow_up } => one(json!({"netCommandId": "clientFollowupChoice", "choiceFollowup": follow_up})),
        // The block dice dialog carries the re-roll offer; the Java client has no decline command
        // for it (ParityRunner.answerBlockReRoll: `sendUseReRoll(BLOCK, null)` only re-shows the
        // dialog), the die choice that follows is the decline. Nothing is sent.
        Action::UseReRoll { use_reroll: false }
            if dialog["dialogId"].as_str().is_some_and(|id| id.starts_with("blockRoll")) => Ok(vec![]),
        // The Bribery and Corruption re-roll of a natural-one argue: the Java client's
        // DialogBriberyAndCorruptionHandler :40 sends CLIENT_USE_RE_ROLL(ARGUE_THE_CALL, the
        // BRIBERY_AND_CORRUPTION source or null), the only answer bb2025 / bb2020 StepEndTurn
        // :172-184 / :178-190 and StepBribes take; a confirm leaves the dialog open (cert36 s1323272).
        Action::UseReRoll { .. } | Action::Acknowledge if dialog["dialogId"] == "briberyAndCorruptionReRoll" => {
            let used = matches!(action, Action::UseReRoll { use_reroll: true });
            one(json!({"netCommandId": "clientUseReRoll", "reRolledAction": "Argue the Call",
                "reRollSource": if used { json!("Bribery and Corruption") } else { Value::Null }}))
        }
        Action::UseReRoll { use_reroll } => one(json!({"netCommandId": "clientUseReRoll",
            "reRolledAction": re_rolled_action(), "reRollSource": if *use_reroll { json!("Team ReRoll") } else { Value::Null }})),
        Action::UseNamedReRoll { source } => one(json!({"netCommandId": "clientUseReRoll",
            "reRolledAction": re_rolled_action(), "reRollSource": source})),
        Action::UseSkillReRoll { skill_id } => {
            // Java AbstractStepWithReRoll :61-68: a single-die skill re-roll is the dialog's
            // CLIENT_USE_SKILL button; any other skill re-roll is CLIENT_USE_RE_ROLL by source.
            let single = skill_id.properties().contains(
                &ffb_model::model::property::named_properties::NamedProperties::CAN_REROLL_SINGLE_DIE_ONCE_PER_PERIOD);
            if single {
                one(json!({"netCommandId": "clientUseSkill", "skill": skill_name(*skill_id)?, "skillUsed": true,
                    "playerId": dialog.get("playerId").cloned().unwrap_or(json!(acting)), "reRolledAction": re_rolled_action(),
                    "skillNeverUse": false}))
            } else {
                one(json!({"netCommandId": "clientUseReRoll", "reRolledAction": re_rolled_action(),
                    "reRollSource": skill_name(*skill_id)?}))
            }
        }
        Action::UseSkill { skill_id, use_skill } => one(json!({"netCommandId": "clientUseSkill",
            "skill": skill_name(*skill_id)?, "skillUsed": use_skill,
            "playerId": dialog.get("playerId").cloned().filter(|v| !v.is_null()).unwrap_or(json!(acting)),
            "reRolledAction": null, "skillNeverUse": false})),
        Action::UseSkillNeverUse { skill_id } => one(json!({"netCommandId": "clientUseSkill",
            "skill": skill_name(*skill_id)?, "skillUsed": false,
            "playerId": dialog.get("playerId").cloned().filter(|v| !v.is_null()).unwrap_or(json!(acting)),
            "reRolledAction": null, "skillNeverUse": true})),
        // The Java client always names an apothecary type (ClientCommandUseApothecary.initFrom
        // reads it with valueOf): the one the agent chose, else the dialog's first, else TEAM,
        // as ParityRunner's USE_APOTHECARY answer; and the dialog's serious injury.
        // A Multiple Block's casualties (DialogUseApothecariesParameter): the Java client's
        // DialogUseApothecaries button (:137, :148-153; DialogUseApothecariesHandler :77-85) sends
        // the player, the chosen type and the description's serious injury AND player state,
        // which bb2025 StepApothecaryMultiple :220-225 (bb2020 alike) requires to match; "No
        // Apothecaries" is CLIENT_USE_APOTHECARIES with no description (:86-87).
        Action::UseApothecary { player_id, use_apothecary: true, apothecary_type } if dialog["dialogId"] == "useApothecaries" => {
            let description = dialog["injuryDescriptions"].as_array().and_then(|a| a.iter()
                .find(|d| d["playerId"].as_str() == Some(player_id.as_str())))
                .ok_or_else(|| format!("useApothecaries: no injury description for {player_id}"))?;
            let kind = apothecary_type.map(|t| t.name().to_string())
                .or_else(|| description["apothecaryTypes"][0].as_str().map(str::to_string))
                .unwrap_or_else(|| "TEAM".to_string());
            let mut cmd = json!({"netCommandId": "clientUseApothecary", "playerId": player_id,
                "apothecaryUsed": true, "apothecaryType": kind});
            for key in ["seriousInjury", "playerState"] {
                if let Some(v) = description.get(key).filter(|v| !v.is_null()) {
                    cmd[key] = v.clone();
                }
            }
            one(cmd)
        }
        Action::UseApothecary { use_apothecary: false, .. } | Action::Acknowledge if dialog["dialogId"] == "useApothecaries" =>
            one(json!({"netCommandId": "clientUseApothecaries", "injuryDescriptions": []})),
        Action::UseApothecary { player_id, use_apothecary, apothecary_type } => {
            let kind = apothecary_type.map(|t| t.name().to_string())
                .or_else(|| dialog["apothecaryTypes"][0].as_str().map(str::to_string))
                .unwrap_or_else(|| "TEAM".to_string());
            let mut cmd = json!({"netCommandId": "clientUseApothecary", "playerId": player_id,
                "apothecaryUsed": use_apothecary, "apothecaryType": kind});
            if let Some(si) = dialog.get("seriousInjury").filter(|v| !v.is_null()) {
                cmd["seriousInjury"] = si.clone();
            }
            one(cmd)
        }
        // ParityRunner USE_INDUCEMENT / WIZARD_SPELL: a decline is the dialog's own command with no
        // inducement (sendUseInducement(null)) or no spell (StepWizard: null spell = cancel).
        Action::Acknowledge if dialog["dialogId"] == "useInducement" =>
            one(json!({"netCommandId": "clientUseInducement", "playerIds": []})),
        Action::Acknowledge if dialog["dialogId"] == "wizardSpell" =>
            one(json!({"netCommandId": "clientWizardSpell"})),
        Action::Acknowledge => one(json!({"netCommandId": "clientConfirm"})),
        Action::ArgueTheCall { player_ids } => one(json!({"netCommandId": "clientArgueTheCall", "playerIds": player_ids})),
        // Java StepPrayer / StepWisdomOfTheWhiteDwarf CLIENT_SKILL_SELECTION (sent as
        // clientPrayerSelection): the dialog's player and the skill's name.
        Action::SelectSkill { skill_id } => {
            let player = match prompt {
                Some(AgentPrompt::SelectSkill { player_id, .. }) => json!(player_id),
                _ => Value::Null,
            };
            one(json!({"netCommandId": "clientPrayerSelection", "playerId": player, "skill": skill_name(*skill_id)?}))
        }
        // Java CLIENT_KEYWORD_SELECTION (Getting Even): the player and the keyword names.
        Action::KeywordSelection { player_id, keywords } => one(json!({
            "netCommandId": "clientKeywordSelection", "playerId": player_id, "keywords": keywords})),
        // Java CLIENT_BLOODLUST_ACTION (StepBloodLust): `changeToMove`.
        Action::BloodlustAction { change } => one(json!({"netCommandId": "clientBloodlustAction", "changeToMove": change})),
        // Java CLIENT_POSITION_SELECTION (raise dead / position choice): the team and the positions.
        Action::PositionSelection { team_id, positions } => one(json!({
            "netCommandId": "clientPositionSelection", "teamId": team_id, "positionIds": positions})),
        // Java CLIENT_SYNCHRONOUS_MULTI_BLOCK (StepInitSelecting): the chosen block targets.
        Action::MultiBlock { targets } => one(
            ffb_protocol::commands::client_command_synchronous_multi_block::ClientCommandSynchronousMultiBlock::with_targets(
                targets.clone()).to_json_value()),
        // Java CLIENT_USE_SINGLE_BLOCK_DIE_RE_ROLL: the source's name and the die.
        Action::UseSingleBlockDieReRoll { re_roll_source, die_index } => one(json!({
            "netCommandId": "clientUseSingleBlockDieReRoll", "reRollSource": re_roll_source, "blockDieIndex": die_index})),
        // Java CLIENT_WIZARD_SPELL: the spell and the square in the coach's view (StepWizard
        // un-mirrors it; the folded action is taken by the same arm).
        Action::WizardSpell { spell, coord } => {
            use ffb_engine::action::WizardSpellChoice as W;
            let name = match spell { W::Lightning => "lightning", W::Fireball => "fireball", W::Zap => "zap" };
            one(json!({"netCommandId": "clientWizardSpell", "wizardSpell": name, "targetCoordinate": coord.to_json_value()}))
        }
        // StepIntercept: the agents' yes/no takes the prompt's first candidate; the client's
        // CLIENT_INTERCEPTOR_CHOICE names it, or null to decline.
        Action::Intercept { attempt } => {
            let id = match (attempt, prompt) {
                (false, _) => Value::Null,
                (true, Some(AgentPrompt::Interception { player_id, .. })) => json!(player_id),
                (true, _) => return Err("Intercept without an Interception prompt".into()),
            };
            one(json!({"netCommandId": "clientInterceptorChoice", "interceptorId": id, "skill": null}))
        }
        // Java StepHitAndRun :94-100: CLIENT_FIELD_COORDINATE in the coach's view (the step
        // un-mirrors the away coach's square). A decline has no command of its own here.
        // Java bb2025 StepTrickster :128-139 likewise: CLIENT_FIELD_COORDINATE, un-mirrored for
        // the away coach. Java ClientCommandFieldCoordinate for the kick-off place-ball square
        // too (bc7 seed 1197958 stopped on it unencoded).
        Action::PlaceBallSquare { coord: c } | Action::TricksterMove { coord: c } | Action::HitAndRun { coord: Some(c) } => {
            let c = if side == TeamSide::Away { c.transform() } else { *c };
            one(json!({"netCommandId": "clientFieldCoordinate", "fieldCoordinate": {"x": c.x, "y": c.y}}))
        }
        // Java's client sends Throw / Kick Team-Mate in two CLIENT_THROW_TEAM_MATE commands
        // (StepInitMoving :219-231 the thrown player and `kicked`, StepInitThrowTeamMate
        // :101-113 the square). The folded action answers the move prompt with the first and
        // the ThrowTeamMateTarget prompt with the second; the step un-mirrors the square in
        // both forms alike (`home_playing`), so it goes as the agent gave it.
        Action::ThrowTeamMate { player_id, coord } | Action::KickTeamMate { player_id, coord } => {
            let kicked = matches!(action, Action::KickTeamMate { .. });
            let actor = game.acting_player.player_id.clone();
            match prompt {
                Some(AgentPrompt::ThrowTeamMateTarget { .. }) => one(json!({"netCommandId": "clientThrowTeamMate",
                    "actingPlayerId": actor, "targetCoordinate": coord.to_json_value(), "kicked": kicked})),
                _ => one(json!({"netCommandId": "clientThrowTeamMate", "actingPlayerId": actor,
                    "thrownPlayerId": player_id, "kicked": kicked})),
            }
        }
        // Java CLIENT_SWOOP (SwoopLogicModule.sendSwoop -> ClientCommandSwoop(actingPlayerId,
        // targetCoordinate)): the square in the coach's view; StepSwoop un-mirrors the away
        // coach's square itself, so it goes as the agent gave it (R9.1 bc RED s1207309).
        Action::Swoop { coord: c } => one(json!({"netCommandId": "clientSwoop",
            "actingPlayerId": acting, "targetCoordinate": c.to_json_value()})),
        Action::UseProReRollForBlock { die_index } => one(json!({"netCommandId": "clientUseProReRollForBlock", "proIndex": die_index})),
        Action::UseBrawler { target_id } => one(json!({"netCommandId": "clientUseBrawler", "playerId": target_id})),
        Action::UseInducement { inducement_type, card_id, player_ids } => {
            let mut cmd = json!({"netCommandId": "clientUseInducement", "playerIds": player_ids});
            if let Some(t) = inducement_type { cmd["inducementType"] = json!(t); }
            if let Some(c) = card_id { cmd["card"] = json!(c); }
            one(cmd)
        }
        // ParityRunner APOTHECARY_CHOICE: `sendApothecaryChoice(playerId, new or old state, its
        // serious injury, playerStateOld)`, all read from the dialog (the dialog spells the
        // serious injury the way Java's command reads it back).
        Action::ApothecaryChoice { player_state, serious_injury, player_id } => {
            // When both results have the same state (two serious injuries), the injury named
            // decides which one was taken (Java StepApothecary reads the command's seriousInjury).
            let same_state = dialog["playerStateNew"].as_u64().is_some()
                && dialog["playerStateNew"] == dialog["playerStateOld"];
            let take_new = if same_state {
                use ffb_model::dialog::dialog_parameter_factory::DialogParameter;
                let kind_name = |k: Option<ffb_model::enums::SeriousInjuryKind>| k.and_then(|k|
                    serde_json::to_value(k).ok()).and_then(|v| v.as_str().map(str::to_string));
                match &game.dialog_parameter {
                    Some(DialogParameter::ApothecaryChoice(p)) =>
                        serious_injury.is_some() && kind_name(p.serious_injury_new) == *serious_injury,
                    _ => true,
                }
            } else {
                dialog["playerStateNew"].as_u64() == Some(u64::from(*player_state))
            };
            let si = if take_new { &dialog["seriousInjuryNew"] } else { &dialog["seriousInjuryOld"] };
            let mut cmd = json!({"netCommandId": "clientApothecaryChoice", "playerState": player_state,
                "playerId": player_id.as_deref().map(Value::from).unwrap_or_else(|| dialog["playerId"].clone()),
                "playerStateOld": dialog["playerStateOld"].clone()});
            if !si.is_null() {
                cmd["seriousInjury"] = si.clone();
            } else if dialog.is_null() {
                if let Some(si) = serious_injury { cmd["seriousInjury"] = json!(si); }
            }
            one(cmd)
        }
        // Java ClientCommandBuyInducements: the team, the InducementSet bought (type -> count),
        // the stars, mercenaries (a skill name each, "" for none) and staff hired.
        Action::BuyInducements { home, purchases, star_player_position_ids, mercenary_position_ids,
                                 mercenary_skills, staff_position_ids } => {
            let team_id = if *home { &game.team_home.id } else { &game.team_away.id };
            let skills = mercenary_skills.iter()
                .map(|s| s.map_or(Ok(String::new()), skill_name))
                .collect::<Result<Vec<_>, _>>()?;
            one(json!({"netCommandId": "clientBuyInducements", "teamId": team_id,
                "inducementSet": {"inducementArray": purchases.iter()
                    .map(|p| json!({"inducementType": p.id, "value": p.count, "uses": 0})).collect::<Vec<_>>(),
                    "cardsAvailable": [], "cardsActive": [], "cardsDeactivated": [], "prayers": []},
                "starPlayerPositionIds": star_player_position_ids, "availableGold": 0,
                "mercenaryPositionIds": mercenary_position_ids, "mercenarySkills": skills,
                "staffPositionIds": staff_position_ids}))
        }
        Action::SelectPlayer { player_id } => match prompt {
            Some(AgentPrompt::BlitzTarget { .. } | AgentPrompt::GazeTarget { .. }) =>
                one(json!({"netCommandId": "targetSelected", "playerId": player_id})),
            Some(AgentPrompt::Interception { .. }) => one(json!({"netCommandId": "clientInterceptorChoice",
                "interceptorId": if player_id.is_empty() { Value::Null } else { json!(player_id) }, "skill": null})),
            Some(AgentPrompt::PlayerChoice { reason, .. }) if reason == "pileDriver" => one(json!({"netCommandId": "clientPileDriver",
                "playerId": if player_id.is_empty() { Value::Null } else { json!(player_id) }})),
            // U5.1: the (mis)named SwarmingPlayers prompt is bb2025 StepCatchScatterThrowIn's
            // DECLARE_DIVING_CATCH DialogPlayerChoiceParameter (:450, :460), answered with
            // CLIENT_PLAYER_CHOICE (:143-148); bc smoke s1198977.
            Some(AgentPrompt::PlayerChoice { .. } | AgentPrompt::SwarmingPlayers { .. }) => one(json!({"netCommandId": "clientPlayerChoice",
                "playerChoiceMode": dialog.get("playerChoiceMode").cloned().unwrap_or(Value::Null),
                "playerIds": if player_id.is_empty() { vec![] } else { vec![player_id.clone()] }})),
            _ => unencoded(),
        },
        // StepEndBlocking's Pile Driver dialog is answered with CLIENT_PILE_DRIVER (the
        // knocked-down target, none to decline), not a player choice.
        Action::PlayerChoice { player_id, player_ids, .. }
            if matches!(prompt, Some(AgentPrompt::PlayerChoice { reason, .. }) if reason == "pileDriver") =>
            one(json!({"netCommandId": "clientPileDriver",
                "playerId": player_id.as_ref().or(player_ids.first())})),
        // Single-choice steps read `getPlayerId()`, the FIRST id (StepAnimalSavagery :125-130);
        // the engine reads the action's `player_id`: it goes first, the rest keep their order.
        Action::PlayerChoice { player_id, player_ids, .. } => {
            let mut ids: Vec<&String> = player_id.iter().collect();
            ids.extend(player_ids.iter().filter(|id| Some(*id) != player_id.as_ref()));
            one(json!({"netCommandId": "clientPlayerChoice",
                "playerChoiceMode": dialog.get("playerChoiceMode").cloned().unwrap_or(Value::Null), "playerIds": ids}))
        }
        // Java DialogReRollForTargetsHandler.dialogClosed :47: CLIENT_USE_RE_ROLL_FOR_TARGET with the
        // dialog's re-rolled action (`ReRolledAction.getName()`: a skill's class name, e.g.
        // FOUL_APPEARANCE's com.fumbbl.ffb.skill.common.FoulAppearance), the source and the target;
        // a decline names neither (bc RED s1271975).
        Action::UseReRollForTarget { re_rolled_action: a, re_roll_source, target_id } => {
            use ffb_model::model::{re_roll_sources, re_rolled_actions};
            let a = a.as_deref().and_then(re_rolled_actions::java_name).map(str::to_string)
                .or_else(|| re_rolled_action().as_str().map(str::to_string));
            let source = match re_roll_source.as_deref() {
                Some(s) => Some(re_roll_sources::java_name(s).ok_or_else(|| format!("no Java re-roll source {s}"))?.to_string()),
                None => None,
            };
            one(ffb_protocol::commands::client_command_use_re_roll_for_target::ClientCommandUseReRollForTarget {
                entropy: None, target_id: target_id.clone(), re_rolled_action: a, re_roll_source: source,
            }.to_json_value())
        }
        Action::InterceptWithSkill { player_id, skill_id } => one(json!({"netCommandId": "clientInterceptorChoice",
            "interceptorId": player_id, "skill": skill_name(*skill_id)?})),
        // U5.1, the model agent's last decisions with no command:
        // Java CLIENT_USE_MULTI_BLOCK_DICE_RE_ROLL (Savage Blow): the dice to re-roll.
        Action::UseMultiBlockDiceReRoll { dice_indexes } => one(json!({
            "netCommandId": "clientUseMultiBlockDiceReRoll", "blockDiceIndexes": dice_indexes})),
        // Java StepWeatherMage :54-60 CLIENT_SELECT_WEATHER: `Weather.valueOf(name)` and the
        // modifier, which the client takes from the dialog's option for that weather.
        Action::SelectWeather { weather } => {
            use ffb_engine::step::mixed::inducements::step_weather_mage::java_weather_constant;
            let name = java_weather_constant(*weather);
            let modifier = match &game.dialog_parameter {
                Some(ffb_model::dialog::dialog_parameter_factory::DialogParameter::SelectWeather(p)) =>
                    p.options.get(name).copied().ok_or_else(|| format!("weather {name} is not in the dialog"))?,
                _ => return Err("SelectWeather without its dialog".into()),
            };
            one(json!({"netCommandId": "clientSelectWeather", "name": name, "modifier": modifier}))
        }
        // Java bb2025 StepPickUp / StepTrickster CLIENT_PICK_UP_CHOICE.
        Action::PickUpChoice { pick_up } => one(json!({"netCommandId": "clientPickUpChoice", "choicePickUp": pick_up})),
        // Java StepInitPunt CLIENT_PUNT_TO_CROWD.
        Action::PuntToCrowd { punt_to_crowd } => one(json!({"netCommandId": "clientPuntToCrowd", "puntToCrowd": punt_to_crowd})),
        // The punt's square at StepInitPunt's wait: CLIENT_FIELD_COORDINATE in the coach's view,
        // as the agent gives it (the step un-mirrors the away coach's square, `field_coordinate_action`).
        // Before it, at the PUNT_MOVE player's move prompt: the client's switch to PUNT,
        // CLIENT_ACTING_PLAYER(player, PUNT), which StepInitMoving takes as changePlayerAction and
        // dispatches (bb2025 StepInitMoving `case PUNT`).
        Action::Punt { coord: c } => match prompt {
            Some(AgentPrompt::PuntTarget { .. }) =>
                one(json!({"netCommandId": "clientFieldCoordinate", "fieldCoordinate": {"x": c.x, "y": c.y}})),
            _ => match acting.as_deref() {
                Some(id) => one(declare(id, PlayerAction::Punt)),
                None => unencoded(),
            },
        },
        _ => unencoded(),
    }
}

/// The Java client's deselect: `ClientCommandActingPlayer(null, null, false)`.
fn deselect() -> Value {
    json!({"netCommandId": "clientActingPlayer", "playerId": null, "playerAction": null, "leaping": false})
}

fn declare(player_id: &str, action: PlayerAction) -> Value {
    json!({"netCommandId": "clientActingPlayer", "playerId": player_id, "playerAction": action.name(), "leaping": false})
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Plain,
    Stab,
    Chainsaw,
    Vomit,
    BreatheFire,
    Chomp,
}

fn block(attacker: &str, defender: &str, kind: Kind) -> Value {
    json!({"netCommandId": "clientBlock", "actingPlayerId": attacker, "defenderId": defender,
        "usingStab": kind == Kind::Stab, "usingChainsaw": kind == Kind::Chainsaw, "usingVomit": kind == Kind::Vomit,
        "usingBreatheFire": kind == Kind::BreatheFire, "usingChomp": kind == Kind::Chomp})
}

fn foul(attacker: &str, defender: &str) -> Value {
    json!({"netCommandId": "clientFoul", "actingPlayerId": attacker, "defenderId": defender, "usingChainsaw": false})
}

fn hand_over(thrower: &str, catcher: &str) -> Value {
    json!({"netCommandId": "clientHandOver", "actingPlayerId": thrower, "catcherId": catcher})
}

fn gaze(actor: &str, victim: &str) -> Value {
    json!({"netCommandId": "clientGaze", "actingPlayerId": actor, "victimId": victim})
}

/// A folded activation as the declaration and, where the engine folds the target in, the
/// target's command (ParityRunner `actionFromName` and the senders it calls).
fn activation(game: &Game, side: TeamSide, id: &str, choice: PlayerActionChoice, target: Option<&str>) -> Option<Vec<Value>> {
    use PlayerActionChoice as C;
    let alone = |pa: PlayerAction| Some(vec![declare(id, pa)]);
    let with_block = |pa: PlayerAction, kind: Kind| target.map(|t| vec![declare(id, pa), block(id, t, kind)]);
    // A prone player's Move stays MOVE: UtilActingPlayer.changeActingPlayer marks a PRONE player
    // standingUp for any action, and Java's StepInitSelecting ignores a CLIENT_MOVE after a
    // STAND_UP declaration (not `isMoving()`), so the client moves a prone player with MOVE.
    match (choice, target) {
        (C::Move, None) => alone(PlayerAction::Move),
        (C::Blitz | C::StandUpBlitz, None) => alone(PlayerAction::BlitzMove),
        (C::StandUp, None) => alone(PlayerAction::StandUp),
        (C::FoulMove, None) => alone(PlayerAction::FoulMove),
        (C::PassMove, None) => alone(PlayerAction::PassMove),
        (C::HandOffMove, None) => alone(PlayerAction::HandOverMove),
        (C::GazeMove, None) => alone(PlayerAction::GazeMove),
        (C::ThrowTeamMateMove, None) => alone(PlayerAction::ThrowTeamMateMove),
        (C::KickTeamMateMove, None) => alone(PlayerAction::KickTeamMateMove),
        (C::PuntMove, None) => alone(PlayerAction::PuntMove),
        (C::RemoveConfusion, None) => alone(PlayerAction::RemoveConfusion),
        (C::Forgo, None) => alone(PlayerAction::Forgo),
        (C::SecureTheBall, None) => alone(PlayerAction::SecureTheBall),
        (C::MultipleBlock, None) => alone(PlayerAction::MultipleBlock),
        (C::ThrowBombDeclare, None) => alone(PlayerAction::ThrowBomb),
        (C::Block, Some(_)) => with_block(PlayerAction::Block, Kind::Plain),
        (C::Stab, Some(_)) => with_block(PlayerAction::Stab, Kind::Stab),
        (C::Chainsaw, Some(_)) => with_block(PlayerAction::Chainsaw, Kind::Chainsaw),
        (C::ProjectileVomit, Some(_)) => with_block(PlayerAction::ProjectileVomit, Kind::Vomit),
        (C::BreatheFire, Some(_)) => with_block(PlayerAction::BreatheFire, Kind::BreatheFire),
        (C::Chomp, Some(_)) => with_block(PlayerAction::Chomp, Kind::Chomp),
        (C::KickEmBlock, Some(_)) => with_block(PlayerAction::KickEmBlock, Kind::Chainsaw),
        (C::TheFlashingBlade, Some(_)) => with_block(PlayerAction::TheFlashingBlade, Kind::Stab),
        (C::ViciousVines, Some(_)) => with_block(PlayerAction::ViciousVines, Kind::Plain),
        (C::Foul, Some(t)) => Some(vec![declare(id, PlayerAction::FoulMove), foul(id, t)]),
        (C::HandOff | C::HandOffMoveFired, Some(t)) => Some(vec![declare(id, PlayerAction::HandOverMove), hand_over(id, t)]),
        (C::Pass | C::PassMoveFired, Some(t)) => {
            let c = game.field_model.player_coordinate(t)?;
            let c = if side == TeamSide::Away { c.transform() } else { c };
            Some(vec![declare(id, PlayerAction::PassMove),
                json!({"netCommandId": "clientPass", "actingPlayerId": id, "targetCoordinate": c.to_json_value()})])
        }
        (C::HypnoticGaze, Some(t)) => Some(vec![declare(id, PlayerAction::GazeMove), gaze(id, t)]),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::handler::server_command_handler_factory::decode_command;
    use ffb_protocol::net_command_factory::{AnyNetCommand, NetCommandFactory};

    fn decode(v: &Value, side: TeamSide) -> Action {
        let Some(AnyNetCommand::Client(c)) = NetCommandFactory::new().for_json_value(v) else { panic!("not a client command: {v}") };
        decode_command(c, side).unwrap()
    }

    fn game() -> Game {
        let mut home = ffb_model::model::team::Team::default();
        home.id = "home".into();
        let mut away = ffb_model::model::team::Team::default();
        away.id = "away".into();
        for (home_side, id) in [(true, "h1"), (true, "h2"), (false, "a1")] {
            let team = if home_side { &mut home } else { &mut away };
            let mut p = ffb_model::model::player::Player::default();
            p.id = id.into();
            team.players.push(p);
        }
        let mut g = Game::new(home, away, ffb_model::enums::Rules::Bb2025);
        g.field_model.set_player_coordinate("h1", FieldCoordinate::new(5, 5));
        g.field_model.set_player_coordinate("h2", FieldCoordinate::new(8, 7));
        g.field_model.set_player_coordinate("a1", FieldCoordinate::new(20, 3));
        g
    }

    /// The one-to-one commands decode back to the action they stand for (`decode_command`, the
    /// server's reading of the Java client's commands), for both coaches.
    #[test]
    fn single_commands_decode_back_to_the_action() {
        let mut g = game();
        g.acting_player.player_id = Some("a1".into());
        let cases = |side: TeamSide| vec![
            Action::CoinChoice { heads: true },
            Action::ReceiveChoice { receive: false },
            Action::KickBall { coord: FieldCoordinate::new(4, 9) },
            Action::PlacePlayer { player_id: "h1".into(), coord: FieldCoordinate::new(10, 3) },
            Action::EndTurn,
            Action::EndPlayerAction,
            Action::Move { path: vec![FieldCoordinate::new(19, 3), FieldCoordinate::new(18, 4)] },
            Action::BlitzMove { path: vec![FieldCoordinate::new(19, 4)] },
            Action::Block { defender_id: "h1".into() },
            Action::Foul { target_id: "h1".into() },
            Action::HandOff { receiver_id: "h2".into() },
            Action::Pass { coord: FieldCoordinate::new(8, 7) },
            Action::BlockChoice { die_index: 1, target_id: None },
            Action::FollowUp { follow_up: true },
            Action::UseReRoll { use_reroll: false },
            Action::UseReRoll { use_reroll: true },
            Action::UseSkill { skill_id: ffb_model::enums::SkillId::Fend, use_skill: true },
            Action::UseApothecary { player_id: "h1".into(), use_apothecary: true, apothecary_type: Some(ffb_model::enums::ApothecaryType::Wandering) },
            Action::Acknowledge,
            Action::ArgueTheCall { player_ids: vec!["h1".into()] },
            Action::UseProReRollForBlock { die_index: 1 },
            // ClientCommandSwoop (actingPlayerId, targetCoordinate): bc RED s1207309.
            Action::Swoop { coord: FieldCoordinate::new(12, 7) },
            Action::UseSingleBlockDieReRoll { re_roll_source: "Lord of Chaos".into(), die_index: 1 },
            Action::WizardSpell { spell: ffb_engine::action::WizardSpellChoice::Fireball, coord: FieldCoordinate::new(12, 4) },
            Action::SelectSkill { skill_id: ffb_model::enums::SkillId::Fend },
            Action::KeywordSelection { player_id: "a1".into(), keywords: vec!["Vampire".into()] },
            Action::BloodlustAction { change: true },
            Action::PositionSelection { team_id: "home".into(), positions: vec!["zombie".into()] },
            Action::MultiBlock { targets: vec![
                ffb_model::model::block_target::BlockTarget::new("a1", ffb_model::model::block_kind::BlockKind::BLOCK, None),
                ffb_model::model::block_target::BlockTarget::new("a2", ffb_model::model::block_kind::BlockKind::BLOCK, None)] },
            Action::UseBrawler { target_id: Some("a1".into()) },
            Action::UseInducement { inducement_type: Some("wizard".into()), card_id: None, player_ids: vec![] },
            Action::ApothecaryChoice { player_state: 2, serious_injury: None, player_id: Some("h1".into()) },
            Action::BuyInducements { home: side == TeamSide::Home, purchases: vec![
                ffb_engine::action::InducementPurchase { id: "bribes".into(), count: 2 },
                ffb_engine::action::InducementPurchase { id: "prayers".into(), count: 1 }],
                star_player_position_ids: vec!["star1".into()], mercenary_position_ids: vec![],
                mercenary_skills: vec![], staff_position_ids: vec![] },
        ];
        for side in [TeamSide::Home, TeamSide::Away] {
            for a in &cases(side) {
                let cmds = encode(&g, None, side, a).unwrap_or_else(|e| panic!("{a:?}: {e}"));
                assert_eq!(cmds.len(), 1, "{a:?}");
                assert_eq!(&decode(&cmds[0], side), a, "{a:?} as {side:?}: {}", cmds[0]);
            }
        }
    }

    /// The move's from-square is the acting player's, in the coach's view (Java
    /// UtilServerPlayerMove.isValidMove transforms it back for the away coach).
    #[test]
    fn a_move_names_the_acting_players_square_in_the_coachs_view() {
        let mut g = game();
        g.acting_player.player_id = Some("a1".into());
        let cmds = encode(&g, None, TeamSide::Away, &Action::Move { path: vec![FieldCoordinate::new(19, 3)] }).unwrap();
        assert_eq!(cmds[0]["coordinateFrom"], FieldCoordinate::new(20, 3).transform().to_json_value());
    }

    /// ParityRunner.actionFromName / sendBlockAction: a folded block is the declaration and
    /// CLIENT_BLOCK; a foul is declared FOUL_MOVE then CLIENT_FOUL; a pass PASS_MOVE then
    /// CLIENT_PASS at the receiver's square; a blitz is declared BLITZ_MOVE alone.
    #[test]
    fn folded_activations_are_the_java_clients_command_pairs() {
        let g = game();
        let act = |c, t: Option<&str>| Action::ActivatePlayer { player_id: "h1".into(), player_action: c, block_defender_id: t.map(String::from) };
        let block = encode(&g, None, TeamSide::Home, &act(PlayerActionChoice::Block, Some("a1"))).unwrap();
        assert_eq!(block[0]["playerAction"], "block");
        assert_eq!(decode(&block[1], TeamSide::Home), Action::Block { defender_id: "a1".into() });
        let foul = encode(&g, None, TeamSide::Home, &act(PlayerActionChoice::Foul, Some("a1"))).unwrap();
        assert_eq!(foul[0]["playerAction"], "foulMove");
        assert_eq!(decode(&foul[1], TeamSide::Home), Action::Foul { target_id: "a1".into() });
        let pass = encode(&g, None, TeamSide::Home, &act(PlayerActionChoice::Pass, Some("h2"))).unwrap();
        assert_eq!(pass[0]["playerAction"], "passMove");
        assert_eq!(decode(&pass[1], TeamSide::Home), Action::Pass { coord: FieldCoordinate::new(8, 7) });
        let blitz = encode(&g, None, TeamSide::Home, &act(PlayerActionChoice::Blitz, None)).unwrap();
        assert_eq!(blitz.len(), 1);
        assert_eq!(blitz[0]["playerAction"], "blitzMove");
        let chomp = encode(&g, None, TeamSide::Home, &act(PlayerActionChoice::Chomp, Some("a1"))).unwrap();
        assert_eq!(chomp[1]["usingChomp"], true);
        assert_eq!(encode(&g, None, TeamSide::Home, &act(PlayerActionChoice::Move, None)).unwrap()[0]["playerAction"], "move");
    }

    /// Java StepInitSelecting ignores CLIENT_MOVE after STAND_UP (not `isMoving()`) and
    /// UtilActingPlayer stands a PRONE mover up for MOVE: a prone player's Move stays MOVE.
    #[test]
    fn a_prone_players_move_is_declared_move() {
        let mut g = game();
        let prone = ffb_model::enums::PlayerState::new(ffb_model::enums::PS_PRONE);
        g.field_model.set_player_state("h1", prone);
        let cmd = encode(&g, None, TeamSide::Home, &Action::ActivatePlayer { player_id: "h1".into(),
            player_action: PlayerActionChoice::Move, block_defender_id: None }).unwrap();
        assert_eq!(cmd[0]["playerAction"], "move");
    }

    /// ParityRunner USE_APOTHECARY: with no type chosen the client names the dialog's first (here
    /// no dialog: TEAM) -- Java's initFrom cannot read a missing type.
    #[test]
    fn an_apothecary_answer_always_names_a_type() {
        let g = game();
        let cmd = encode(&g, None, TeamSide::Home, &Action::UseApothecary { player_id: "h1".into(),
            use_apothecary: false, apothecary_type: None }).unwrap();
        assert_eq!(cmd[0]["apothecaryType"], "TEAM");
    }

    /// bc RED s1291122 (cert30): a Multiple Block casualty's apothecary. Java bb2025
    /// StepApothecaryMultiple :220-225 takes CLIENT_USE_APOTHECARY only for the injury whose
    /// player, serious injury AND player state the command names; without the state it asks again
    /// (:251-254) and the live Rust game had moved on. The Java client's DialogUseApothecaries
    /// button sends the description's serious injury and state (:137, :148-153, handler :77-85);
    /// "No Apothecaries" is CLIENT_USE_APOTHECARIES with no description (handler :86-87), which
    /// the step takes (:210-217) where it ignores a CLIENT_CONFIRM.
    #[test]
    fn a_multiple_block_apothecary_answer_names_the_injured_state() {
        let mut g = game();
        g.dialog_parameter = ffb_model::dialog::dialog_parameter_factory::DialogParameterFactory::new().for_json_value(
            g.rules, &json!({"dialogId": "useApothecaries", "teamId": "home", "injuryDescriptions": [
                {"playerId": "h2", "playerState": 5, "seriousInjury": null, "apothecaryTypes": ["TEAM"]},
                {"playerId": "h1", "playerState": 8, "seriousInjury": "Dislocated Shoulder (-ST)", "apothecaryTypes": ["WANDERING", "TEAM"]}]})).unwrap();
        let used = encode(&g, None, TeamSide::Home, &Action::UseApothecary { player_id: "h2".into(),
            use_apothecary: true, apothecary_type: None }).unwrap();
        assert_eq!(used, vec![json!({"netCommandId": "clientUseApothecary", "playerId": "h2",
            "apothecaryUsed": true, "apothecaryType": "TEAM", "playerState": 5})]);
        let si = encode(&g, None, TeamSide::Home, &Action::UseApothecary { player_id: "h1".into(),
            use_apothecary: true, apothecary_type: None }).unwrap();
        assert_eq!(si[0]["playerState"], 8);
        assert_eq!(si[0]["apothecaryType"], "WANDERING");
        assert_eq!(si[0]["seriousInjury"], "Dislocated Shoulder (-ST)");
        assert_eq!(decode(&si[0], TeamSide::Home), Action::UseApothecary { player_id: "h1".into(),
            use_apothecary: true, apothecary_type: Some(ffb_model::enums::ApothecaryType::Wandering) });
        let none = json!({"netCommandId": "clientUseApothecaries", "injuryDescriptions": []});
        assert_eq!(encode(&g, None, TeamSide::Home, &Action::Acknowledge).unwrap(), vec![none.clone()]);
        assert_eq!(encode(&g, None, TeamSide::Home, &Action::UseApothecary { player_id: "h1".into(),
            use_apothecary: false, apothecary_type: None }).unwrap(), vec![none.clone()]);
        assert_eq!(decode(&none, TeamSide::Home), Action::Acknowledge);
    }

    /// ParityRunner.answerBlockReRoll: the block dice dialog's re-roll is declined by choosing a
    /// die, no command of its own; an accepted re-roll is sent.
    #[test]
    fn a_declined_block_re_roll_sends_nothing() {
        let mut g = game();
        g.dialog_parameter = ffb_model::dialog::dialog_parameter_factory::DialogParameterFactory::new().for_json_value(
            g.rules, &json!({"dialogId": "blockRollProperties", "choosingTeamId": "home", "nrOfDice": 1,
                "blockRoll": [3], "reRollProperties": ["TRR"], "reRollActionToSourceMap": {}})).unwrap();
        assert_eq!(encode(&g, None, TeamSide::Home, &Action::UseReRoll { use_reroll: false }).unwrap(), Vec::<Value>::new());
        assert_eq!(encode(&g, None, TeamSide::Home, &Action::UseReRoll { use_reroll: true }).unwrap().len(), 1);
    }

    /// bc RED s1323272 (cert36): the bot declined the Bribery and Corruption re-roll of a natural-1
    /// argue with a CLIENT_CONFIRM, which Java bb2025 StepEndTurn (:159-213) leaves unhandled: its
    /// dialog stayed open and the 9 dice of the half's KO recovery and kick-off were never rolled.
    /// The Java client's answer (DialogBriberyAndCorruptionHandler :40) is CLIENT_USE_RE_ROLL with
    /// ARGUE_THE_CALL and the BRIBERY_AND_CORRUPTION source or null (StepEndTurn :172-184).
    #[test]
    fn a_bribery_and_corruption_answer_is_the_argue_re_roll_command() {
        let mut g = game();
        g.dialog_parameter = ffb_model::dialog::dialog_parameter_factory::DialogParameterFactory::new().for_json_value(
            g.rules, &json!({"dialogId": "briberyAndCorruptionReRoll", "teamId": "home"})).unwrap();
        let prompt = AgentPrompt::BriberyAndCorruption { team_id: "home".into() };
        let declined = json!({"netCommandId": "clientUseReRoll", "reRolledAction": "Argue the Call", "reRollSource": null});
        for decline in [Action::Acknowledge, Action::UseReRoll { use_reroll: false }] {
            assert_eq!(encode(&g, Some(&prompt), TeamSide::Home, &decline).unwrap(), vec![declined.clone()], "{decline:?}");
        }
        assert_eq!(decode(&declined, TeamSide::Home), Action::UseReRoll { use_reroll: false });
        let used = encode(&g, Some(&prompt), TeamSide::Home, &Action::UseReRoll { use_reroll: true }).unwrap();
        assert_eq!(used, vec![json!({"netCommandId": "clientUseReRoll", "reRolledAction": "Argue the Call",
            "reRollSource": "Bribery and Corruption"})]);
        assert_eq!(decode(&used[0], TeamSide::Home), Action::UseReRoll { use_reroll: true });
    }

    /// StepIntercept's yes/no, StepHitAndRun's square and the two Throw Team-Mate commands
    /// (StepInitMoving :219-231 / StepInitThrowTeamMate :101-113).
    #[test]
    fn interception_hit_and_run_and_team_mate_throws_are_the_clients_commands() {
        let g = game();
        let offer = AgentPrompt::Interception { player_id: "a1".into(), target_number: 3,
            candidates: vec!["a1".into()], interception_skill: None };
        let no = encode(&g, Some(&offer), TeamSide::Away, &Action::Intercept { attempt: false }).unwrap();
        assert_eq!(decode(&no[0], TeamSide::Away), Action::SelectPlayer { player_id: String::new() });
        let yes = encode(&g, Some(&offer), TeamSide::Away, &Action::Intercept { attempt: true }).unwrap();
        assert_eq!(decode(&yes[0], TeamSide::Away), Action::SelectPlayer { player_id: "a1".into() });

        let hr = encode(&g, None, TeamSide::Away, &Action::HitAndRun { coord: Some(FieldCoordinate::new(8, 8)) }).unwrap();
        assert_eq!(hr[0]["fieldCoordinate"], json!({"x": FieldCoordinate::new(8, 8).transform().x, "y": 8}));

        let ttm = Action::ThrowTeamMate { player_id: "h2".into(), coord: FieldCoordinate::new(12, 6) };
        let first = encode(&g, None, TeamSide::Home, &ttm).unwrap();
        assert_eq!((first[0]["thrownPlayerId"].as_str(), first[0]["kicked"].as_bool()), (Some("h2"), Some(false)));
        let target = AgentPrompt::ThrowTeamMateTarget { thrower_id: "h1".into(), thrown_player_id: "h2".into() };
        let second = encode(&g, Some(&target), TeamSide::Home, &ttm).unwrap();
        assert_eq!(second[0]["targetCoordinate"], json!([12, 6]));
        let ktm = encode(&g, None, TeamSide::Home, &Action::KickTeamMate { player_id: "h2".into(),
            coord: FieldCoordinate::new(12, 6) }).unwrap();
        assert_eq!(ktm[0]["kicked"], true);
    }

    /// ParityRunner APOTHECARY_CHOICE: the chosen side's state and serious injury as the dialog
    /// names them, the dialog's player and old state.
    #[test]
    fn an_apothecary_choice_takes_the_dialogs_names() {
        let mut g = game();
        let si_json = |name: &str| json!(name);
        let dialog = json!({"dialogId": "apothecaryChoice", "playerId": "h1",
            "playerStateOld": 8, "seriousInjuryOld": si_json("Seriously Hurt (MNG)"),
            "playerStateNew": 7, "seriousInjuryNew": null});
        g.dialog_parameter = ffb_model::dialog::dialog_parameter_factory::DialogParameterFactory::new()
            .for_json_value(g.rules, &dialog).unwrap();
        let back = g.dialog_parameter.as_ref().unwrap().to_json_value(g.rules).unwrap();
        let old = encode(&g, None, TeamSide::Home, &Action::ApothecaryChoice { player_state: 8,
            serious_injury: Some("SeriouslyHurt".into()), player_id: None }).unwrap();
        assert_eq!((&old[0]["playerId"], &old[0]["seriousInjury"], &old[0]["playerStateOld"]),
            (&json!("h1"), &back["seriousInjuryOld"], &json!(8)));
        let new = encode(&g, None, TeamSide::Home, &Action::ApothecaryChoice { player_state: 7,
            serious_injury: None, player_id: None }).unwrap();
        assert!(new[0].get("seriousInjury").is_none());
    }

    /// Java bb2025 StepTrickster :128-139: the square as CLIENT_FIELD_COORDINATE in the coach's
    /// view, which the server's `field_coordinate_action` turns back into the move (bc5 s1194970).
    #[test]
    fn a_trickster_square_is_a_field_coordinate_in_the_coachs_view() {
        let g = game();
        let to = FieldCoordinate::new(15, 4);
        let cmd = encode(&g, None, TeamSide::Away, &Action::TricksterMove { coord: to }).unwrap();
        assert_eq!(cmd[0]["netCommandId"], "clientFieldCoordinate");
        let sent = FieldCoordinate::new(cmd[0]["fieldCoordinate"]["x"].as_i64().unwrap() as i32,
            cmd[0]["fieldCoordinate"]["y"].as_i64().unwrap() as i32);
        let prompt = AgentPrompt::TricksterMove { player_id: "a1".into(), squares: vec![to] };
        assert_eq!(crate::handler::server_command_handler_factory::field_coordinate_action(
            Some(&prompt), Some(sent), TeamSide::Away), Some(Action::TricksterMove { coord: to }));
    }

    /// Java ClientCommandFieldCoordinate: the place-ball square goes out in the coach's view as
    /// "fieldCoordinate" and the server's field_coordinate_action reads it back to the same
    /// canonical square for either coach (bc7 seed 1197958 stopped on this action unencoded).
    #[test]
    fn a_place_ball_square_is_a_field_coordinate_command() {
        use crate::handler::server_command_handler_factory::field_coordinate_action;
        let g = game();
        let prompt = AgentPrompt::PlaceBallSquare { player_id: "h1".into(), squares: vec![] };
        let a = Action::PlaceBallSquare { coord: FieldCoordinate::new(10, 6) };
        for side in [TeamSide::Home, TeamSide::Away] {
            let cmds = encode(&g, Some(&prompt), side, &a).unwrap();
            assert_eq!(cmds[0]["netCommandId"], "clientFieldCoordinate");
            // ClientCommandFieldCoordinate :38: `fieldCoordinate.toJsonValue()`, an {x, y} object.
            let sent = &cmds[0]["fieldCoordinate"];
            let raw = FieldCoordinate::new(sent["x"].as_i64().unwrap() as i32, sent["y"].as_i64().unwrap() as i32);
            assert_eq!(field_coordinate_action(Some(&prompt), Some(raw), side), Some(a.clone()), "{side:?}");
        }
    }

    /// bc RED s1271975 (unencoded): a multiple block's Foul Appearance / Dauntless re-roll dialog
    /// (DialogReRollForTargetsParameter) is answered with CLIENT_USE_RE_ROLL_FOR_TARGET
    /// (DialogReRollForTargetsHandler.dialogClosed :47; ParityRunner's decline :2233-2235 sends
    /// the dialog's action, no source, no target). The re-rolled action goes by its Java name
    /// (ReRolledAction.java:20-23, the skill's class name; ReRolledActions.java:29) and reads back
    /// as the constant StepFoulAppearanceMultiple :80 compares against.
    #[test]
    fn a_re_roll_for_target_is_the_clients_command() {
        let g = game();
        for a in [
            Action::UseReRollForTarget { re_rolled_action: Some("FOUL_APPEARANCE".into()), re_roll_source: None, target_id: None },
            Action::UseReRollForTarget { re_rolled_action: Some("DAUNTLESS".into()), re_roll_source: Some("TRR".into()),
                target_id: Some("a1".into()) },
        ] {
            let cmds = encode(&g, None, TeamSide::Home, &a).unwrap();
            assert_eq!(cmds[0]["netCommandId"], "clientUseReRollForTarget");
            assert_eq!(decode(&cmds[0], TeamSide::Home), a);
        }
        let cmds = encode(&g, None, TeamSide::Home, &Action::UseReRollForTarget {
            re_rolled_action: Some("FOUL_APPEARANCE".into()), re_roll_source: Some("TRR".into()), target_id: Some("a1".into()) }).unwrap();
        assert_eq!((&cmds[0]["reRolledAction"], &cmds[0]["reRollSource"], &cmds[0]["playerId"]),
            (&json!("com.fumbbl.ffb.skill.common.FoulAppearance"), &json!("Team ReRoll"), &json!("a1")));
    }

    /// U5.1: the model agent's last decisions without a command. Savage Blow's dice
    /// (CLIENT_USE_MULTI_BLOCK_DICE_RE_ROLL), the Weather Mage's weather (StepWeatherMage :54-60:
    /// `Weather.valueOf(name)` with the dialog's modifier for it), the pick-up and punt-to-crowd
    /// answers each decode back to the decision; the punt is CLIENT_ACTING_PLAYER(PUNT) at the
    /// move prompt (bb2025 StepInitMoving `case PUNT`) and the square at StepInitPunt's wait.
    #[test]
    fn the_last_model_decisions_are_client_commands() {
        use crate::handler::server_command_handler_factory::field_coordinate_action;
        use ffb_model::dialog::dialog_parameter_factory::DialogParameter;
        use ffb_model::dialog::dialog_select_weather_parameter::DialogSelectWeatherParameter;
        let mut g = game();
        for a in [Action::UseMultiBlockDiceReRoll { dice_indexes: vec![0, 2] },
                  Action::PickUpChoice { pick_up: true }, Action::PuntToCrowd { punt_to_crowd: false }] {
            let cmds = encode(&g, None, TeamSide::Away, &a).unwrap();
            assert_eq!(decode(&cmds[0], TeamSide::Away), a);
        }
        let weather = Action::SelectWeather { weather: ffb_model::enums::Weather::Blizzard };
        assert!(encode(&g, None, TeamSide::Home, &weather).is_err(), "no dialog, no modifier");
        let mut options = std::collections::HashMap::new();
        options.insert("BLIZZARD".to_string(), -2);
        options.insert("NICE".to_string(), 0);
        g.dialog_parameter = Some(DialogParameter::SelectWeather(DialogSelectWeatherParameter { options }));
        let cmds = encode(&g, None, TeamSide::Home, &weather).unwrap();
        assert_eq!((&cmds[0]["name"], &cmds[0]["modifier"]), (&json!("BLIZZARD"), &json!(-2)));
        assert_eq!(decode(&cmds[0], TeamSide::Home), weather);

        g.acting_player.player_id = Some("a1".into());
        let punt = Action::Punt { coord: FieldCoordinate::new(9, 4) };
        let switch = encode(&g, None, TeamSide::Away, &punt).unwrap();
        assert_eq!((&switch[0]["playerId"], &switch[0]["playerAction"]), (&json!("a1"), &json!("punt")));
        let wait = AgentPrompt::PuntTarget { player_id: "a1".into(), squares: vec![] };
        let square = encode(&g, Some(&wait), TeamSide::Away, &punt).unwrap();
        let sent = &square[0]["fieldCoordinate"];
        let raw = FieldCoordinate::new(sent["x"].as_i64().unwrap() as i32, sent["y"].as_i64().unwrap() as i32);
        assert_eq!(field_coordinate_action(Some(&wait), Some(raw), TeamSide::Away), Some(punt));

        // StepCatchScatterThrowIn :450 DECLARE_DIVING_CATCH, answered at :143-148 (s1198977)
        let dc = AgentPrompt::SwarmingPlayers { team_id: "away".into(), eligible_players: vec!["a1".into()] };
        let pick = encode(&g, Some(&dc), TeamSide::Away, &Action::SelectPlayer { player_id: "a1".into() }).unwrap();
        assert_eq!((&pick[0]["netCommandId"], &pick[0]["playerIds"]), (&json!("clientPlayerChoice"), &json!(["a1"])));
        let none = encode(&g, Some(&dc), TeamSide::Away, &Action::SelectPlayer { player_id: String::new() }).unwrap();
        assert_eq!(none[0]["playerIds"], json!([]));
    }

    /// ParityRunner RE_ROLL_BLOCK_FOR_TARGETS_PROPERTIES: a multiple block's die goes as
    /// CLIENT_BLOCK_OR_RE_ROLL_CHOICE_FOR_TARGET with no Pro die and no re-roll (bc3 s1192303).
    #[test]
    fn a_multiple_block_die_is_the_choice_for_its_target() {
        let g = game();
        let cmd = encode(&g, None, TeamSide::Home, &Action::BlockChoice { die_index: 1, target_id: Some("a1".into()) }).unwrap();
        assert_eq!(decode(&cmd[0], TeamSide::Home), Action::BlockOrReRollChoiceForTarget { target_id: "a1".into(),
            selected_index: 1, pro_index: -1, re_roll_source: None, any_dice_indexes: vec![] });
    }

    /// bc3 s1192927: two serious injuries share the state (SERIOUS_INJURY), so the injury the
    /// agent kept names the side, as the client's command carries it.
    #[test]
    fn an_apothecary_choice_between_two_injuries_follows_the_injury_kept() {
        let mut g = game();
        let dialog = json!({"dialogId": "apothecaryChoice", "playerId": "h1",
            "playerStateOld": 7, "seriousInjuryOld": "Dislocated Hip (-AG)",
            "playerStateNew": 7, "seriousInjuryNew": "Smashed Knee (-MA)"});
        g.dialog_parameter = ffb_model::dialog::dialog_parameter_factory::DialogParameterFactory::new()
            .for_json_value(g.rules, &dialog).unwrap();
        let back = g.dialog_parameter.as_ref().unwrap().to_json_value(g.rules).unwrap();
        let keep = encode(&g, None, TeamSide::Home, &Action::ApothecaryChoice { player_state: 7,
            serious_injury: Some("DislocatedHipAg".into()), player_id: None }).unwrap();
        assert_eq!(keep[0]["seriousInjury"], back["seriousInjuryOld"]);
        let take = encode(&g, None, TeamSide::Home, &Action::ApothecaryChoice { player_state: 7,
            serious_injury: Some("SmashedKneeMa".into()), player_id: None }).unwrap();
        assert_eq!(take[0]["seriousInjury"], back["seriousInjuryNew"]);
        assert_ne!(back["seriousInjuryOld"], back["seriousInjuryNew"]);
    }

    /// ParityRunner USE_INDUCEMENT: a decline is CLIENT_USE_INDUCEMENT with no inducement, not
    /// a confirm (StepInitInducement ignores CLIENT_CONFIRM).
    #[test]
    fn a_declined_inducement_is_a_use_inducement_without_a_type() {
        let mut g = game();
        g.dialog_parameter = ffb_model::dialog::dialog_parameter_factory::DialogParameterFactory::new()
            .for_json_value(g.rules, &json!({"dialogId": "useInducement", "teamId": "home",
                "inducementTypeArray": ["wizard"], "cards": []})).unwrap();
        let cmd = encode(&g, None, TeamSide::Home, &Action::Acknowledge).unwrap();
        assert_eq!(decode(&cmd[0], TeamSide::Home),
            Action::UseInducement { inducement_type: None, card_id: None, player_ids: vec![] });
    }

    /// StepAnimalSavagery :125-130 reads `getPlayerId()`, the first id: the chosen one leads;
    /// StepEndBlocking's Pile Driver takes CLIENT_PILE_DRIVER.
    #[test]
    fn a_player_choice_names_the_chosen_player_first() {
        let g = game();
        let pile = AgentPrompt::PlayerChoice { eligible_players: vec!["a1".into()], reason: "pileDriver".into(),
            descriptions: vec![] };
        let cmd = encode(&g, Some(&pile), TeamSide::Home, &Action::PlayerChoice { player_id: Some("a1".into()),
            mode: String::new(), player_ids: vec!["a1".into()] }).unwrap();
        assert_eq!((cmd[0]["netCommandId"].as_str(), cmd[0]["playerId"].as_str()), (Some("clientPileDriver"), Some("a1")));
        let cmd = encode(&g, None, TeamSide::Home, &Action::PlayerChoice { player_id: Some("h3".into()),
            mode: "ANIMAL_SAVAGERY".into(), player_ids: vec!["h1".into(), "h3".into(), "h2".into()] }).unwrap();
        assert_eq!(cmd[0]["playerIds"], json!(["h3", "h1", "h2"]));
    }

    /// A decision without a client command is refused, never sent as something else.
    #[test]
    fn a_decision_without_a_command_is_refused() {
        let g = game();
        assert!(encode(&g, None, TeamSide::Home, &Action::ActivatePlayer { player_id: "h1".into(),
            player_action: PlayerActionChoice::Treacherous, block_defender_id: None }).is_err());
        assert!(encode(&g, None, TeamSide::Home, &Action::PushTo { coord: FieldCoordinate::new(1, 1) }).is_err());
    }
}
