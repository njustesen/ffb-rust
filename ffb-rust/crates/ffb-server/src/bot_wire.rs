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
        Action::Acknowledge => one(json!({"netCommandId": "clientConfirm"})),
        Action::ArgueTheCall { player_ids } => one(json!({"netCommandId": "clientArgueTheCall", "playerIds": player_ids})),
        Action::UseProReRollForBlock { die_index } => one(json!({"netCommandId": "clientUseProReRollForBlock", "proIndex": die_index})),
        Action::UseBrawler { target_id } => one(json!({"netCommandId": "clientUseBrawler", "playerId": target_id})),
        Action::UseInducement { inducement_type, card_id, player_ids } => {
            let mut cmd = json!({"netCommandId": "clientUseInducement", "playerIds": player_ids});
            if let Some(t) = inducement_type { cmd["inducementType"] = json!(t); }
            if let Some(c) = card_id { cmd["card"] = json!(c); }
            one(cmd)
        }
        Action::ApothecaryChoice { player_state, serious_injury, player_id } => {
            let mut cmd = json!({"netCommandId": "clientApothecaryChoice", "playerState": player_state});
            if let Some(p) = player_id { cmd["playerId"] = json!(p); }
            if let Some(si) = serious_injury { cmd["seriousInjury"] = json!(si); }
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
            Some(AgentPrompt::PlayerChoice { .. }) => one(json!({"netCommandId": "clientPlayerChoice",
                "playerChoiceMode": dialog.get("playerChoiceMode").cloned().unwrap_or(Value::Null),
                "playerIds": if player_id.is_empty() { vec![] } else { vec![player_id.clone()] }})),
            _ => unencoded(),
        },
        Action::PlayerChoice { player_ids, .. } => one(json!({"netCommandId": "clientPlayerChoice",
            "playerChoiceMode": dialog.get("playerChoiceMode").cloned().unwrap_or(Value::Null), "playerIds": player_ids})),
        // Java ClientCommandFieldCoordinate (CLIENT_FIELD_COORDINATE, "fieldCoordinate"): the
        // coach's own-view square; the server mirrors it back for the away coach
        // (server_command_handler_factory::field_coordinate_action).
        Action::PlaceBallSquare { coord: c } | Action::TricksterMove { coord: c } | Action::HitAndRun { coord: Some(c) } =>
            one(json!({"netCommandId": "clientFieldCoordinate", "fieldCoordinate": coord(*c)})),
        Action::InterceptWithSkill { player_id, skill_id } => one(json!({"netCommandId": "clientInterceptorChoice",
            "interceptorId": player_id, "skill": skill_name(*skill_id)?})),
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
            let raw = FieldCoordinate::from_json(&cmds[0]["fieldCoordinate"]);
            assert_eq!(field_coordinate_action(Some(&prompt), raw, side), Some(a.clone()), "{side:?}");
        }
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
