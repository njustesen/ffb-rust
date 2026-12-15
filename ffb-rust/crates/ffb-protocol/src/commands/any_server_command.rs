//! Real dispatch layer over the 32 genuine 1:1-translated `ServerCommand*` structs.
//! 1:1 translation of the dispatch role played by `NetCommandId.createNetCommand()`
//! (the server-command half of the switch) plus `NetCommand`/`NetCommandFactory`.
//!
//! This is additive: the pre-existing `server_commands::ServerCommand` (a hand-rolled,
//! not-1:1 simplification used by the live WebSocket layer today) is untouched.

use ffb_model::enums::NetCommandId;
use crate::net_command::NetCommand;
use crate::commands::server_command_add_player::ServerCommandAddPlayer;
use crate::commands::server_command_add_sketches::ServerCommandAddSketches;
use crate::commands::server_command_admin_message::ServerCommandAdminMessage;
use crate::commands::server_command_automatic_player_markings::ServerCommandAutomaticPlayerMarkings;
use crate::commands::server_command_clear_sketches::ServerCommandClearSketches;
use crate::commands::server_command_game_list::ServerCommandGameList;
use crate::commands::server_command_game_state::ServerCommandGameState;
use crate::commands::server_command_game_time::ServerCommandGameTime;
use crate::commands::server_command_join::ServerCommandJoin;
use crate::commands::server_command_leave::ServerCommandLeave;
use crate::commands::server_command_model_sync::ServerCommandModelSync;
use crate::commands::server_command_password_challenge::ServerCommandPasswordChallenge;
use crate::commands::server_command_pong::ServerCommandPong;
use crate::commands::server_command_remove_player::ServerCommandRemovePlayer;
use crate::commands::server_command_remove_sketches::ServerCommandRemoveSketches;
use crate::commands::server_command_replay::ServerCommandReplay;
use crate::commands::server_command_replay_control::ServerCommandReplayControl;
use crate::commands::server_command_replay_status::ServerCommandReplayStatus;
use crate::commands::server_command_set_prevent_sketching::ServerCommandSetPreventSketching;
use crate::commands::server_command_sketch_add_coordinate::ServerCommandSketchAddCoordinate;
use crate::commands::server_command_sketch_set_color::ServerCommandSketchSetColor;
use crate::commands::server_command_sketch_set_label::ServerCommandSketchSetLabel;
use crate::commands::server_command_sound::ServerCommandSound;
use crate::commands::server_command_status::ServerCommandStatus;
use crate::commands::server_command_talk::ServerCommandTalk;
use crate::commands::server_command_team_list::ServerCommandTeamList;
use crate::commands::server_command_team_setup_list::ServerCommandTeamSetupList;
use crate::commands::server_command_unzap_player::ServerCommandUnzapPlayer;
use crate::commands::server_command_update_local_player_markers::ServerCommandUpdateLocalPlayerMarkers;
use crate::commands::server_command_user_settings::ServerCommandUserSettings;
use crate::commands::server_command_version::ServerCommandVersion;
use crate::commands::server_command_zap_player::ServerCommandZapPlayer;

/// Sum type over every genuine `ServerCommand*` struct, keyed the same way Java's
/// `NetCommandId.createNetCommand()` switch keys its instantiation.
///
/// Not `Clone`: `ServerCommandModelSync` holds a `ReportList` of `Box<dyn IReport>`
/// trait objects with no `Clone` impl (same pre-existing limitation noted in
/// `server_command_model_sync.rs`).
#[derive(Debug)]
pub enum AnyServerCommand {
    ServerAddPlayer(ServerCommandAddPlayer),
    ServerAddSketches(ServerCommandAddSketches),
    ServerAdminMessage(ServerCommandAdminMessage),
    ServerAutomaticPlayerMarkings(ServerCommandAutomaticPlayerMarkings),
    ServerClearSketches(ServerCommandClearSketches),
    ServerGameList(ServerCommandGameList),
    ServerGameState(ServerCommandGameState),
    ServerGameTime(ServerCommandGameTime),
    ServerJoin(ServerCommandJoin),
    ServerLeave(ServerCommandLeave),
    ServerModelSync(ServerCommandModelSync),
    ServerPasswordChallenge(ServerCommandPasswordChallenge),
    ServerPong(ServerCommandPong),
    ServerRemovePlayer(ServerCommandRemovePlayer),
    ServerRemoveSketches(ServerCommandRemoveSketches),
    ServerReplay(ServerCommandReplay),
    ServerReplayControl(ServerCommandReplayControl),
    ServerReplayStatus(ServerCommandReplayStatus),
    ServerSetPreventSketching(ServerCommandSetPreventSketching),
    ServerSketchAddCoordinate(ServerCommandSketchAddCoordinate),
    ServerSketchSetColor(ServerCommandSketchSetColor),
    ServerSketchSetLabel(ServerCommandSketchSetLabel),
    ServerSound(ServerCommandSound),
    ServerStatus(ServerCommandStatus),
    ServerTalk(ServerCommandTalk),
    ServerTeamList(ServerCommandTeamList),
    ServerTeamSetupList(ServerCommandTeamSetupList),
    ServerUnzapPlayer(ServerCommandUnzapPlayer),
    ServerUpdateLocalPlayerMarkers(ServerCommandUpdateLocalPlayerMarkers),
    ServerUserSettings(ServerCommandUserSettings),
    ServerVersion(ServerCommandVersion),
    ServerZapPlayer(ServerCommandZapPlayer),
}

impl NetCommand for AnyServerCommand {
    fn get_id(&self) -> NetCommandId {
        match self {
            AnyServerCommand::ServerAddPlayer(_) => NetCommandId::ServerAddPlayer,
            AnyServerCommand::ServerAddSketches(_) => NetCommandId::ServerAddSketches,
            AnyServerCommand::ServerAdminMessage(_) => NetCommandId::ServerAdminMessage,
            AnyServerCommand::ServerAutomaticPlayerMarkings(_) => NetCommandId::ServerAutomaticPlayerMarkings,
            AnyServerCommand::ServerClearSketches(_) => NetCommandId::ServerClearSketches,
            AnyServerCommand::ServerGameList(_) => NetCommandId::ServerGameList,
            AnyServerCommand::ServerGameState(_) => NetCommandId::ServerGameState,
            AnyServerCommand::ServerGameTime(_) => NetCommandId::ServerGameTime,
            AnyServerCommand::ServerJoin(_) => NetCommandId::ServerJoin,
            AnyServerCommand::ServerLeave(_) => NetCommandId::ServerLeave,
            AnyServerCommand::ServerModelSync(_) => NetCommandId::ServerModelSync,
            AnyServerCommand::ServerPasswordChallenge(_) => NetCommandId::ServerPasswordChallenge,
            AnyServerCommand::ServerPong(_) => NetCommandId::ServerPong,
            AnyServerCommand::ServerRemovePlayer(_) => NetCommandId::ServerRemovePlayer,
            AnyServerCommand::ServerRemoveSketches(_) => NetCommandId::ServerRemoveSketches,
            AnyServerCommand::ServerReplay(_) => NetCommandId::ServerReplay,
            AnyServerCommand::ServerReplayControl(_) => NetCommandId::ServerReplayControl,
            AnyServerCommand::ServerReplayStatus(_) => NetCommandId::ServerReplayStatus,
            AnyServerCommand::ServerSetPreventSketching(_) => NetCommandId::ServerSetPreventSketching,
            AnyServerCommand::ServerSketchAddCoordinate(_) => NetCommandId::ServerSketchAddCoordinate,
            AnyServerCommand::ServerSketchSetColor(_) => NetCommandId::ServerSketchSetColor,
            AnyServerCommand::ServerSketchSetLabel(_) => NetCommandId::ServerSketchSetLabel,
            AnyServerCommand::ServerSound(_) => NetCommandId::ServerSound,
            AnyServerCommand::ServerStatus(_) => NetCommandId::ServerStatus,
            AnyServerCommand::ServerTalk(_) => NetCommandId::ServerTalk,
            AnyServerCommand::ServerTeamList(_) => NetCommandId::ServerTeamList,
            AnyServerCommand::ServerTeamSetupList(_) => NetCommandId::ServerTeamSetupList,
            AnyServerCommand::ServerUnzapPlayer(_) => NetCommandId::ServerUnzapPlayer,
            AnyServerCommand::ServerUpdateLocalPlayerMarkers(_) => NetCommandId::ServerUpdateLocalPlayerMarkers,
            AnyServerCommand::ServerUserSettings(_) => NetCommandId::ServerUserSettings,
            AnyServerCommand::ServerVersion(_) => NetCommandId::ServerVersion,
            AnyServerCommand::ServerZapPlayer(_) => NetCommandId::ServerZapPlayer,
        }
    }
}

impl AnyServerCommand {
    /// Java: `NetCommand.toJsonValue()` dispatched to the concrete subclass.
    pub fn to_json_value(&self) -> serde_json::Value {
        match self {
            AnyServerCommand::ServerAddPlayer(c) => c.to_json_value(),
            AnyServerCommand::ServerAddSketches(c) => c.to_json_value(),
            AnyServerCommand::ServerAdminMessage(c) => c.to_json_value(),
            AnyServerCommand::ServerAutomaticPlayerMarkings(c) => c.to_json_value(),
            AnyServerCommand::ServerClearSketches(c) => c.to_json_value(),
            AnyServerCommand::ServerGameList(c) => c.to_json_value(),
            AnyServerCommand::ServerGameState(c) => c.to_json_value(),
            AnyServerCommand::ServerGameTime(c) => c.to_json_value(),
            AnyServerCommand::ServerJoin(c) => c.to_json_value(),
            AnyServerCommand::ServerLeave(c) => c.to_json_value(),
            AnyServerCommand::ServerModelSync(c) => c.to_json_value(),
            AnyServerCommand::ServerPasswordChallenge(c) => c.to_json_value(),
            AnyServerCommand::ServerPong(c) => c.to_json_value(),
            AnyServerCommand::ServerRemovePlayer(c) => c.to_json_value(),
            AnyServerCommand::ServerRemoveSketches(c) => c.to_json_value(),
            AnyServerCommand::ServerReplay(c) => c.to_json_value(),
            AnyServerCommand::ServerReplayControl(c) => c.to_json_value(),
            AnyServerCommand::ServerReplayStatus(c) => c.to_json_value(),
            AnyServerCommand::ServerSetPreventSketching(c) => c.to_json_value(),
            AnyServerCommand::ServerSketchAddCoordinate(c) => c.to_json_value(),
            AnyServerCommand::ServerSketchSetColor(c) => c.to_json_value(),
            AnyServerCommand::ServerSketchSetLabel(c) => c.to_json_value(),
            AnyServerCommand::ServerSound(c) => c.to_json_value(),
            AnyServerCommand::ServerStatus(c) => c.to_json_value(),
            AnyServerCommand::ServerTalk(c) => c.to_json_value(),
            AnyServerCommand::ServerTeamList(c) => c.to_json_value(),
            AnyServerCommand::ServerTeamSetupList(c) => c.to_json_value(),
            AnyServerCommand::ServerUnzapPlayer(c) => c.to_json_value(),
            AnyServerCommand::ServerUpdateLocalPlayerMarkers(c) => c.to_json_value(),
            AnyServerCommand::ServerUserSettings(c) => c.to_json_value(),
            AnyServerCommand::ServerVersion(c) => c.to_json_value(),
            AnyServerCommand::ServerZapPlayer(c) => c.to_json_value(),
        }
    }

    /// Java: `ServerCommand.getCommandNr()`, dispatched to the concrete subclass's
    /// own `command_nr` field.
    pub fn get_command_nr(&self) -> i32 {
        match self {
            AnyServerCommand::ServerAddPlayer(c) => c.command_nr,
            AnyServerCommand::ServerAddSketches(c) => c.command_nr,
            AnyServerCommand::ServerAdminMessage(c) => c.command_nr,
            AnyServerCommand::ServerAutomaticPlayerMarkings(c) => c.command_nr,
            AnyServerCommand::ServerClearSketches(c) => c.command_nr,
            AnyServerCommand::ServerGameList(c) => c.command_nr,
            AnyServerCommand::ServerGameState(c) => c.command_nr,
            AnyServerCommand::ServerGameTime(c) => c.command_nr,
            AnyServerCommand::ServerJoin(c) => c.command_nr,
            AnyServerCommand::ServerLeave(c) => c.command_nr,
            AnyServerCommand::ServerModelSync(c) => c.command_nr,
            AnyServerCommand::ServerPasswordChallenge(c) => c.command_nr,
            AnyServerCommand::ServerPong(c) => c.command_nr,
            AnyServerCommand::ServerRemovePlayer(c) => c.command_nr,
            AnyServerCommand::ServerRemoveSketches(c) => c.command_nr,
            AnyServerCommand::ServerReplay(c) => c.command_nr,
            AnyServerCommand::ServerReplayControl(c) => c.command_nr,
            AnyServerCommand::ServerReplayStatus(c) => c.command_nr,
            AnyServerCommand::ServerSetPreventSketching(c) => c.command_nr,
            AnyServerCommand::ServerSketchAddCoordinate(c) => c.command_nr,
            AnyServerCommand::ServerSketchSetColor(c) => c.command_nr,
            AnyServerCommand::ServerSketchSetLabel(c) => c.command_nr,
            AnyServerCommand::ServerSound(c) => c.command_nr,
            AnyServerCommand::ServerStatus(c) => c.command_nr,
            AnyServerCommand::ServerTalk(c) => c.command_nr,
            AnyServerCommand::ServerTeamList(c) => c.command_nr,
            AnyServerCommand::ServerTeamSetupList(c) => c.command_nr,
            AnyServerCommand::ServerUnzapPlayer(c) => c.command_nr,
            AnyServerCommand::ServerUpdateLocalPlayerMarkers(c) => c.command_nr,
            AnyServerCommand::ServerUserSettings(c) => c.command_nr,
            AnyServerCommand::ServerVersion(c) => c.command_nr,
            AnyServerCommand::ServerZapPlayer(c) => c.command_nr,
        }
    }

    /// Java: `ServerCommand.isReplayable()`, dispatched to the concrete subclass's
    /// own override where one exists (`ServerCommandAdminMessage`,
    /// `ServerCommandAutomaticPlayerMarkings`, `ServerCommandGameList`,
    /// `ServerCommandGameState`, `ServerCommandGameTime`, `ServerCommandJoin`,
    /// `ServerCommandLeave`, `ServerCommandPasswordChallenge`, `ServerCommandReplay`),
    /// falling back to the `ServerCommand` base default of `true` for every other
    /// leaf struct (none of which define their own `is_replayable()` override in Java).
    pub fn is_replayable(&self) -> bool {
        match self {
            AnyServerCommand::ServerAdminMessage(c) => c.is_replayable(),
            AnyServerCommand::ServerAutomaticPlayerMarkings(c) => c.is_replayable(),
            AnyServerCommand::ServerGameList(c) => c.is_replayable(),
            AnyServerCommand::ServerGameState(c) => c.is_replayable(),
            AnyServerCommand::ServerGameTime(c) => c.is_replayable(),
            AnyServerCommand::ServerJoin(c) => c.is_replayable(),
            AnyServerCommand::ServerLeave(c) => c.is_replayable(),
            AnyServerCommand::ServerPasswordChallenge(c) => c.is_replayable(),
            AnyServerCommand::ServerReplay(c) => c.is_replayable(),
            // Java: these ServerCommand subclasses override isReplayable() to return false.
            AnyServerCommand::ServerPong(_)
            | AnyServerCommand::ServerReplayControl(_)
            | AnyServerCommand::ServerReplayStatus(_)
            | AnyServerCommand::ServerSound(_)
            | AnyServerCommand::ServerStatus(_)
            | AnyServerCommand::ServerTalk(_)
            | AnyServerCommand::ServerTeamList(_)
            | AnyServerCommand::ServerTeamSetupList(_)
            | AnyServerCommand::ServerUserSettings(_)
            | AnyServerCommand::ServerVersion(_) => false,
            // Java: these inherit the ServerCommand base isReplayable() default of true.
            AnyServerCommand::ServerAddPlayer(_)
            | AnyServerCommand::ServerAddSketches(_)
            | AnyServerCommand::ServerClearSketches(_)
            | AnyServerCommand::ServerModelSync(_)
            | AnyServerCommand::ServerRemovePlayer(_)
            | AnyServerCommand::ServerRemoveSketches(_)
            | AnyServerCommand::ServerSetPreventSketching(_)
            | AnyServerCommand::ServerSketchAddCoordinate(_)
            | AnyServerCommand::ServerSketchSetColor(_)
            | AnyServerCommand::ServerSketchSetLabel(_)
            | AnyServerCommand::ServerUnzapPlayer(_)
            | AnyServerCommand::ServerUpdateLocalPlayerMarkers(_)
            | AnyServerCommand::ServerZapPlayer(_) => true,
        }
    }

    /// Java: `NetCommandId.createNetCommand()` + `NetCommand.initFrom(...)` with no factory
    /// source: a model sync's reports are not built (see `from_json_in`).
    pub fn from_json(id: NetCommandId, json: &serde_json::Value) -> Option<Self> {
        Self::from_json_in(None, id, json)
    }

    /// Java: `NetCommandId.createNetCommand()` + `NetCommand.initFrom(source, ...)`; `rules` is
    /// the source game's edition, which picks the report classes (`ReportFactory`).
    pub fn from_json_in(rules: Option<ffb_model::enums::Rules>, id: NetCommandId, json: &serde_json::Value) -> Option<Self> {
        Some(match id {
            NetCommandId::ServerAddPlayer => AnyServerCommand::ServerAddPlayer(ServerCommandAddPlayer::from_json(json)),
            NetCommandId::ServerAddSketches => AnyServerCommand::ServerAddSketches(ServerCommandAddSketches::from_json(json)),
            NetCommandId::ServerAdminMessage => AnyServerCommand::ServerAdminMessage(ServerCommandAdminMessage::from_json(json)),
            NetCommandId::ServerAutomaticPlayerMarkings => AnyServerCommand::ServerAutomaticPlayerMarkings(ServerCommandAutomaticPlayerMarkings::from_json(json)),
            NetCommandId::ServerClearSketches => AnyServerCommand::ServerClearSketches(ServerCommandClearSketches::from_json(json)),
            NetCommandId::ServerGameList => AnyServerCommand::ServerGameList(ServerCommandGameList::from_json(json)),
            NetCommandId::ServerGameState => AnyServerCommand::ServerGameState(ServerCommandGameState::from_json(json)),
            NetCommandId::ServerGameTime => AnyServerCommand::ServerGameTime(ServerCommandGameTime::from_json(json)),
            NetCommandId::ServerJoin => AnyServerCommand::ServerJoin(ServerCommandJoin::from_json(json)),
            NetCommandId::ServerLeave => AnyServerCommand::ServerLeave(ServerCommandLeave::from_json(json)),
            NetCommandId::ServerModelSync => AnyServerCommand::ServerModelSync(ServerCommandModelSync::init_from(rules, json)),
            NetCommandId::ServerPasswordChallenge => AnyServerCommand::ServerPasswordChallenge(ServerCommandPasswordChallenge::from_json(json)),
            NetCommandId::ServerPong => AnyServerCommand::ServerPong(ServerCommandPong::from_json(json)),
            NetCommandId::ServerRemovePlayer => AnyServerCommand::ServerRemovePlayer(ServerCommandRemovePlayer::from_json(json)),
            NetCommandId::ServerRemoveSketches => AnyServerCommand::ServerRemoveSketches(ServerCommandRemoveSketches::from_json(json)),
            NetCommandId::ServerReplay => AnyServerCommand::ServerReplay(ServerCommandReplay::from_json(json)),
            NetCommandId::ServerReplayControl => AnyServerCommand::ServerReplayControl(ServerCommandReplayControl::from_json(json)),
            NetCommandId::ServerReplayStatus => AnyServerCommand::ServerReplayStatus(ServerCommandReplayStatus::from_json(json)),
            NetCommandId::ServerSetPreventSketching => AnyServerCommand::ServerSetPreventSketching(ServerCommandSetPreventSketching::from_json(json)),
            NetCommandId::ServerSketchAddCoordinate => AnyServerCommand::ServerSketchAddCoordinate(ServerCommandSketchAddCoordinate::from_json(json)),
            NetCommandId::ServerSketchSetColor => AnyServerCommand::ServerSketchSetColor(ServerCommandSketchSetColor::from_json(json)),
            NetCommandId::ServerSketchSetLabel => AnyServerCommand::ServerSketchSetLabel(ServerCommandSketchSetLabel::from_json(json)),
            NetCommandId::ServerSound => AnyServerCommand::ServerSound(ServerCommandSound::from_json(json)),
            NetCommandId::ServerStatus => AnyServerCommand::ServerStatus(ServerCommandStatus::from_json(json)),
            NetCommandId::ServerTalk => AnyServerCommand::ServerTalk(ServerCommandTalk::from_json(json)),
            NetCommandId::ServerTeamList => AnyServerCommand::ServerTeamList(ServerCommandTeamList::from_json(json)),
            NetCommandId::ServerTeamSetupList => AnyServerCommand::ServerTeamSetupList(ServerCommandTeamSetupList::from_json(json)),
            NetCommandId::ServerUnzapPlayer => AnyServerCommand::ServerUnzapPlayer(ServerCommandUnzapPlayer::from_json(json)),
            NetCommandId::ServerUpdateLocalPlayerMarkers => AnyServerCommand::ServerUpdateLocalPlayerMarkers(ServerCommandUpdateLocalPlayerMarkers::from_json(json)),
            NetCommandId::ServerUserSettings => AnyServerCommand::ServerUserSettings(ServerCommandUserSettings::from_json(json)),
            NetCommandId::ServerVersion => AnyServerCommand::ServerVersion(ServerCommandVersion::from_json(json)),
            NetCommandId::ServerZapPlayer => AnyServerCommand::ServerZapPlayer(ServerCommandZapPlayer::from_json(json)),
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The reports of a model sync as the Rust wire writes them: a report's null-valued keys left
    /// out (`ReportList::to_json_value`, the server's `client_form`). Java's `getFrom` reads an
    /// absent key exactly as a JSON null, and several of its options reject a null that Java
    /// itself never writes, so the two forms decode alike in the Java client.
    fn reports_without_nulls(mut v: serde_json::Value) -> serde_json::Value {
        if let Some(reports) = v.pointer_mut("/reportList/reports").and_then(|r| r.as_array_mut()) {
            for report in reports {
                if let Some(o) = report.as_object_mut() {
                    o.retain(|_, value| !value.is_null());
                }
            }
        }
        v
    }

    /// Decodes each Java server command JSON line (bb2025) and encodes it back; returns the
    /// count and the lines that come out different.
    fn round_trip(text: &str) -> (usize, Vec<String>) {
        let mut differ = Vec::new();
        let mut n = 0;
        for line in text.lines().filter(|l| !l.trim().is_empty()) {
            let java: serde_json::Value = reports_without_nulls(serde_json::from_str(line).unwrap());
            let id = NetCommandId::from_name(java["netCommandId"].as_str().unwrap())
                .unwrap_or_else(|| panic!("unknown id in {line}"));
            let Some(cmd) = AnyServerCommand::from_json_in(Some(ffb_model::enums::Rules::Bb2025), id, &java) else {
                differ.push(format!("no decode: {line}"));
                continue;
            };
            let rust = cmd.to_json_value();
            n += 1;
            if rust != java {
                differ.push(format!("java {java}\nrust {rust}"));
            }
        }
        (n, differ)
    }

    /// FINISH_BACKLOG R5.1, the server half: server commands as the Java server wrote them
    /// (`java_server_command_fixtures.jsonl`, captured with the parity harness's
    /// FFB_CAPTURE_SERVER_JSON from bb2025 games), decoded and encoded back unchanged.
    /// FFB_SERVER_FIXTURES=<file> checks a whole capture instead.
    #[test]
    fn java_server_commands_decode_and_encode_back_unchanged() {
        let (text, shown) = match std::env::var("FFB_SERVER_FIXTURES") {
            Ok(path) => (std::fs::read_to_string(path).unwrap(), usize::MAX),
            Err(_) => (include_str!("java_server_command_fixtures.jsonl").to_string(), 5),
        };
        let (n, differ) = round_trip(&text);
        assert!(n >= 50, "{n} fixtures");
        assert!(differ.is_empty(), "{} of {n} differ:\n{}", differ.len(),
            differ.iter().take(shown).cloned().collect::<Vec<_>>().join("\n\n"));
    }

    /// FINISH_BACKLOG R5.1b: every net command Java can create (internal ones aside), its fields
    /// filled by type and written by Java's own toJsonValue (the harness's CommandFixtureDump,
    /// `java_generated_command_fixtures.jsonl`); a line whose toJsonValue threw is marked "error"
    /// and skipped. Server ids decode through AnyServerCommand, client ids through
    /// AnyClientCommand; each must encode back to Java's JSON.
    #[test]
    fn every_java_command_decodes_and_encodes_back_unchanged() {
        generated_fixtures_round_trip(include_str!("java_generated_command_fixtures.jsonl"));
    }

    /// UPSTREAM_BACKLOG U1.7: the same dump from the head client's jar (upstream 25e2eec3e,
    /// `D:/ffb_star/bin/ffb-ai-u17-head.jar`, `CommandFixtureDump`). Its net commands differ from
    /// 3.2.0 in clientJoin / clientJoinReplay (protocolVersion, clientName, clientVersion:
    /// upstream_delta.csv row n290), clientApothecaryChoice (playerId + choiceNewInjury, n268 / n293),
    /// clientUseProReRollForBlock (reRollSource, n321-n329) and the new
    /// clientReRollModifierChoice (n226 / n230); every one must round-trip as Java writes it.
    #[test]
    fn every_head_java_command_decodes_and_encodes_back_unchanged() {
        generated_fixtures_round_trip(include_str!("java_generated_command_fixtures_u14head.jsonl"));
    }

    fn generated_fixtures_round_trip(fixtures: &str) {
        // The filler can build a state Java's own initFrom would not reproduce; for these the
        // Java decode of the line differs from the line itself, exactly as Rust's does:
        // ServerCommandJoin :117-118 / ServerCommandLeave :88-89 recompute `spectators` from the
        // names; ClientCommandBuyInducements :128-130 fills its always-present inducement set and
        // :144 keeps mercenaries only when both arrays are provided. (The real GUI capture,
        // java_client_command_fixtures.jsonl, covers clientBuyInducements.)
        const NOT_A_JAVA_FIXED_POINT: &[&str] = &["serverJoin", "serverLeave", "clientBuyInducements"];
        let mut problems = Vec::new();
        let mut n = 0;
        for line in fixtures.lines().filter(|l| !l.trim().is_empty()) {
            let java: serde_json::Value = serde_json::from_str(line).unwrap();
            if java.get("error").is_some() {
                continue;
            }
            let name = java["netCommandId"].as_str().unwrap();
            if NOT_A_JAVA_FIXED_POINT.contains(&name) {
                continue;
            }
            let Some(id) = NetCommandId::from_name(name) else {
                problems.push(format!("unknown id: {name}"));
                continue;
            };
            n += 1;
            let rust = match AnyServerCommand::from_json_in(Some(ffb_model::enums::Rules::Bb2025), id, &java) {
                Some(cmd) => Some(reports_without_nulls(cmd.to_json_value())),
                None => crate::commands::any_client_command::AnyClientCommand::from_json(id, &java)
                    .map(|cmd| cmd.to_json_value()),
            };
            match rust {
                None => problems.push(format!("no decode: {name}")),
                Some(rust) if rust != reports_without_nulls(java.clone()) => {
                    problems.push(format!("{name}\n  java {java}\n  rust {rust}"))
                }
                Some(_) => {}
            }
        }
        assert!(n >= 100, "{n} fixtures");
        assert!(problems.is_empty(), "{} of {n}:\n{}", problems.len(), problems.join("\n"));
    }

    #[test]
    fn get_id_matches_wrapped_variant() {
        let cmd = AnyServerCommand::ServerGameTime(ServerCommandGameTime::new(1, 2));
        assert_eq!(cmd.get_id(), NetCommandId::ServerGameTime);
    }

    #[test]
    fn to_json_value_delegates_to_wrapped_command() {
        let cmd = AnyServerCommand::ServerGameTime(ServerCommandGameTime::new(1, 2));
        let json = cmd.to_json_value();
        assert_eq!(json["netCommandId"], "serverGameTime");
    }

    #[test]
    fn from_json_round_trip_for_known_id() {
        let original = AnyServerCommand::ServerGameTime(ServerCommandGameTime::new(60_000, 30_000));
        let json = original.to_json_value();
        let restored = AnyServerCommand::from_json(NetCommandId::ServerGameTime, &json).unwrap();
        assert_eq!(restored.get_id(), NetCommandId::ServerGameTime);
    }

    #[test]
    fn from_json_returns_none_for_a_client_only_id() {
        let json = serde_json::json!({});
        assert!(AnyServerCommand::from_json(NetCommandId::ClientEndTurn, &json).is_none());
    }

    #[test]
    fn from_json_dispatches_to_the_matching_struct_type() {
        let json = serde_json::json!({"netCommandId": "serverPong"});
        let restored = AnyServerCommand::from_json(NetCommandId::ServerPong, &json).unwrap();
        assert!(matches!(restored, AnyServerCommand::ServerPong(_)));
    }

    #[test]
    fn get_command_nr_delegates_to_wrapped_command() {
        let mut inner = ServerCommandGameTime::new(1, 2);
        inner.command_nr = 42;
        let cmd = AnyServerCommand::ServerGameTime(inner);
        assert_eq!(cmd.get_command_nr(), 42);
    }

    #[test]
    fn is_replayable_delegates_to_variant_override() {
        // ServerCommandGameTime overrides isReplayable() to return false in Java.
        let cmd = AnyServerCommand::ServerGameTime(ServerCommandGameTime::new(1, 2));
        assert!(!cmd.is_replayable());
    }

    #[test]
    fn is_replayable_matches_java_per_command_overrides() {
        // Java: ServerCommandPong (and Sound/Talk/Status/Version/TeamList/TeamSetupList/
        // ReplayControl/ReplayStatus/UserSettings) override isReplayable() to return false.
        // Previously the Rust dispatch wrongly returned true for these (translation bug — the
        // override was missing); it now matches Java.
        assert!(!AnyServerCommand::ServerPong(ServerCommandPong::default()).is_replayable());
        // Commands without an override inherit the ServerCommand base default of true.
        assert!(AnyServerCommand::ServerRemovePlayer(ServerCommandRemovePlayer::new("p")).is_replayable());
    }
}
