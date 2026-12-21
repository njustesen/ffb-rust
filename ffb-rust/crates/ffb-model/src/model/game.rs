use serde::{Deserialize, Serialize};
use crate::dialog::dialog_id::DialogId;
use crate::enums::{GameStatus, TurnMode, PlayerAction, Rules, Weather};
use crate::model::property::NamedProperties;
use crate::types::FieldCoordinate;
use crate::model::acting_player::ActingPlayer;
use crate::model::blitz_turn_state::BlitzTurnState;
use crate::model::field_model::FieldModel;
use crate::model::game_options::GameOptions;
use crate::model::game_result::GameResult;
use crate::model::player::PlayerId;
use crate::model::team::Team;
use crate::model::turn_data::TurnData;
use crate::model::prayer_state::PrayerState;
use crate::model::zapped_player::ZappedPlayer;
use crate::model::zapped_position::ZappedPosition;
use crate::report::report_list::ReportList;

/// The complete game state — primary data structure for the headless engine.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Game {
    pub id: u64,
    /// Java: fScheduled (Date; JSON timestamp string or null).
    #[serde(default)]
    pub scheduled: Option<String>,
    /// Java: fStarted — set by StepInitStartGame once both coaches sent
    /// CLIENT_START_GAME; `started != None` is Java's "reconnecting" signal.
    #[serde(default)]
    pub started: Option<String>,
    /// Java: fFinished (Date; JSON timestamp string or null).
    #[serde(default)]
    pub finished: Option<String>,
    pub rules: Rules,
    pub status: GameStatus,
    pub turn_mode: TurnMode,
    pub last_turn_mode: Option<TurnMode>,
    pub half: i32,
    pub home_playing: bool,
    pub home_first_offense: bool,
    pub setup_offense: bool,
    pub weather: Weather,

    pub team_home: Team,
    pub team_away: Team,
    pub turn_data_home: TurnData,
    pub turn_data_away: TurnData,

    pub field_model: FieldModel,
    pub acting_player: ActingPlayer,
    pub game_result: GameResult,
    pub options: GameOptions,

    pub defender_id: Option<PlayerId>,
    pub defender_action: Option<PlayerAction>,
    pub thrower_id: Option<PlayerId>,
    pub thrower_action: Option<PlayerAction>,
    pub pass_coordinate: Option<FieldCoordinate>,
    /// Java: GameState.getPassState().getOriginalBombardier() — player ID of the bombardier
    /// who fired a bomb this turn; set by bomb-pass steps, cleared at start_turn().
    pub original_bombardier: Option<PlayerId>,
    /// Java: `PassState.interceptorChosen` (`step/mixed/pass/state/PassState.java:16`).
    ///
    /// Lives on the PASS STATE in BB2020/BB2025, not on the step, because the pass sequence can run
    /// `STEP_INTERCEPT` twice for ONE pass: Cloud Burster is a `PASS_INTERCEPT` hook that forces a
    /// re-roll of an interception of a long pass, and re-pushes the step. Java's second
    /// `StepIntercept` sees `interceptorChosen` already true and goes straight to the roll. A step
    /// field starts false on the re-push and shows the dialog a second time.
    ///
    /// BB2016 keeps it on the step instead (`bb2016/pass/StepIntercept.java:59` — a plain
    /// `fInterceptorChosen`), so the shared Rust step reads this field only outside BB2016.
    ///
    /// Reset per pass by `StepPass`, mirroring Java's `StepPass` CONSTRUCTOR doing
    /// `pGameState.setPassState(new PassState())` — `PassState.populate` carries over only the three
    /// bomb fields, so every other field, this one included, starts fresh for each pass.
    pub interceptor_chosen: bool,
    /// Opt-in corrections for stock-Java defects; see `docs/JAVA_DEFECTS.md`. Defaults to every
    /// flag OFF, i.e. the Java behaviour, so a parity run is byte-comparable unless a caller
    /// deliberately turns a correction on.
    pub defect_fixes: crate::model::java_defect_fixes::JavaDefectFixes,
    /// Which upstream Java server this game behaves as (backlog §U1.3,
    /// `model/server_revision.rs`). Default: the newest merged upstream. Not hashed.
    #[serde(default)]
    pub server_revision: crate::model::server_revision::ServerRevision,
    /// Java: `PassState.interceptorId` (`step/mixed/pass/state/PassState.java:15`).
    ///
    /// Shares `interceptor_chosen`'s lifetime and its reason for existing: the Cloud Burster
    /// re-push reads BOTH (`bb2020/pass/StepIntercept.java:135`
    /// `Player<?> interceptor = game.getPlayerById(state.getInterceptorId())`). Moving only the
    /// flag stopped the second DIALOG but left the re-pushed step with no interceptor, so it also
    /// skipped the forced re-ROLL Java makes — one die short instead of one dialog too many.
    /// BB2016 keeps it on the step, like the flag.
    pub pass_interceptor_id: Option<PlayerId>,
    /// Java: `PassState.oldTurnMode` (bb2020/bb2025; bb2016 keeps `fOldTurnMode` on the step):
    /// StepIntercept saves the turn mode and switches to INTERCEPTION while the interceptor is
    /// chosen and rolled, restoring it when the step finishes. The re-roll offer for a failed
    /// interception is asked under INTERCEPTION, so a Dump-Off (DUMP_OFF forbids team re-rolls)
    /// still offers the interceptor's team re-roll.
    #[serde(default)]
    pub pass_old_turn_mode: Option<crate::enums::TurnMode>,
    /// Java: PassState.throwTwoBombs — the All You Can Eat tri-state. Some(true) = committed
    /// to two Throw Bomb actions, first not yet thrown; Some(false) = second bomb thrown,
    /// the 4+ sent-off roll is pending; None = not in an All You Can Eat action.
    #[serde(default)]
    pub throw_two_bombs: Option<bool>,
    /// Java: PassState.usingBlastIt (Boolean). Set by StepMissedPass when the thrower re-rolls
    /// a Hail Mary deviation with Blast It!, read by the catch modifiers, cleared by a failed
    /// catch / a bounce, and null again whenever a StepPass is built (`new PassState()`).
    pub using_blast_it: Option<bool>,
    /// Java: PassState.allowMoveAfterBomb — set by StepEndPassing for a Running Pass bombardier
    /// (Quick Pass bomb, no fumble), read by StepEndBomb to hand the bomber a MOVE afterwards.
    /// Cleared with the rest of the bomb state (Java PassState.reset at end of turn).
    #[serde(default)]
    pub allow_move_after_bomb: bool,
    /// Java: PassState.catcherId / result (`PassResult.name()`) / passSkillUsed /
    /// throwerCoordinate / deflectionSuccessful (bb2020/bb2025; R5.4d2). Java keeps them on the
    /// one PassState the pass steps share and the game state saves; StepPass resets them as
    /// Java's `new PassState()` does and keeps them here between its executions.
    #[serde(default)]
    pub pass_catcher_id: Option<PlayerId>,
    #[serde(default)]
    pub pass_result: Option<String>,
    #[serde(default)]
    pub pass_skill_used: bool,
    #[serde(default)]
    pub pass_thrower_coordinate: Option<FieldCoordinate>,
    #[serde(default)]
    pub pass_deflection_successful: bool,
    pub waiting_for_opponent: bool,
    pub timeout_possible: bool,
    pub timeout_enforced: bool,
    pub concession_possible: bool,
    pub conceded_legally: bool,
    pub testing: bool,
    /// Java: `fTurnTime` (no notification for observers), kept by `UtilServerTimer`.
    #[serde(default)]
    pub turn_time: i64,
    /// Java: `GameState.fTurnTimeStarted` (server side, epoch millis, 0 = stopped). Kept on the
    /// Game, like the additional assists, because the steps that start and stop the turn timer
    /// reach only the Game.
    #[serde(default)]
    pub turn_time_started: i64,
    /// Java `StepResult.fSound` of the step that just ran (`getResult().setSound(...)`); the
    /// server sends it with that step's model sync, the driver clears it after every step. Not
    /// game state: never hashed, not in the game's JSON.
    #[serde(skip)]
    pub step_sound: Option<crate::model::SoundId>,
    /// Java `StepResult.fAnimation` (`getResult().setAnimation(..)`): the animation the step's
    /// model sync carries for the GUI. Like `step_sound`: set by a step, sent with that step's
    /// sync, then cleared. Not game state: never hashed, not in the game's JSON.
    #[serde(skip)]
    pub step_animation: Option<crate::model::animation::Animation>,
    /// Java StepEndTurn `updateFumbblGame` (bb2025 :777-785): a non-test game whose turn ended in
    /// a REGULAR turn mode, a new half or a touchdown asks for FumbblRequestUpdateGamestate. The
    /// engine raises this; the server takes it after the command and sends the request in FUMBBL
    /// mode only (Java's `server.getMode() == FUMBBL` gate). Not game state: never hashed, not in
    /// the game's JSON.
    #[serde(skip)]
    pub fumbbl_update_pending: bool,
    /// Java `server.getCommunication().sendSound(gameState, sound)` from inside a step (bb2025
    /// StepEndTurn :389, the TOUCHDOWN on a touchdown): its own `serverSound`, apart from the
    /// step's sound. The server sends and clears these before the step's model sync. Not game
    /// state: never hashed, not in the game's JSON. Pinned by `step_end_turn.rs`
    /// `a_touchdown_sends_the_touchdown_sound_apart_from_the_steps_sound`.
    #[serde(skip)]
    pub server_sounds: Vec<crate::model::SoundId>,
    /// Java `gameState.updatePlayerMarkings()` (InjuryResult :172 on a serious injury, the
    /// PrayerHandler of a player-changing prayer, ServerCommunication.sendAddPlayer): the server
    /// re-applies each session's automatic player markings after the command. Not game state.
    #[serde(skip)]
    pub player_markings_update_pending: bool,
    /// Java `gameCache.queueDbUpdate(gameState, true)` from inside a step (StepInitSelecting.start
    /// with UPDATE_PERSISTENCE, StepSpectators): the server queues the game's DB update after the
    /// command. Not game state: never hashed, not in the game's JSON.
    #[serde(skip)]
    pub db_update_pending: bool,
    /// The Rust agents' folded blitz: the target chosen at StepSelectBlitzTarget, handed to the
    /// BlitzBlock sequence when StepInitSelecting dispatches the blitz with no CLIENT_BLOCK (Java's
    /// client sends that command with the defender). Not game state: Java's game has no defender
    /// until the block (a FUMBBL replay tape: Rust carried it as defenderId, Java did not).
    ///
    /// Java lines it stands for (U6.3): the TargetSelectionState's selected player
    /// (`StepSelectBlitzTarget`, `StepSelectBlitzTargetEnd`, which set no defender) arriving at
    /// `bb2025/shared/StepInitSelecting.java` :229-246 as CLIENT_BLOCK's `BLOCK_DEFENDER_ID`, the
    /// Java client allowing only that player (`BlitzLogicModule`). Taken once by the BLITZ
    /// dispatch (`step_init_selecting.rs` `the_blitz_dispatch_takes_the_folded_target_once`), set
    /// by `step_select_blitz_target.rs` (both editions) and `step_select_blitz_target_end.rs`.
    #[serde(skip)]
    pub folded_blitz_target: Option<String>,
    /// Java `server.getMode() == ServerMode.FUMBBL`, as the steps read it (StepInitStartGame
    /// :94). The server sets it before it hands the engine a command; false everywhere else.
    /// Not game state: never hashed, not in the game's JSON.
    #[serde(skip)]
    pub fumbbl_mode: bool,
    /// Java StepInitStartGame :98 `requestProcessor.add(new FumbblRequestCreateGamestate(..))`:
    /// raised by the step, taken by the server after the command. Not game state.
    #[serde(skip)]
    pub fumbbl_create_pending: bool,
    /// Java StepInitStartGame :93 `gameCache.removeMappingForGameId(id)` once the game has
    /// started: raised by the step, taken by the server after the command. Not game state.
    #[serde(skip)]
    pub remove_name_mapping_pending: bool,
    /// The server's DebugLog lines a step writes itself (Java `getDebugLog().log(level, gameId,
    /// text)` inside a step: CatchScatterThrowIn's method traces, StepInitStartGame's WARN lines),
    /// as (level, text). `Some` only while the server collects (DriverGameState::begin_step_log);
    /// steps push with `Game::debug_log`. Not game state: never hashed, not in the game's JSON.
    #[serde(skip)]
    pub debug_lines: Option<Vec<(i32, String)>>,
    /// Java: `fGameTime` (no notification for observers); see `turn_time`.
    #[serde(default)]
    pub game_time: i64,
    /// Set true when a turnover occurs (failed pickup, failed dodge, etc.) so EndPlayerAction
    /// pushes end_turn_sequence() instead of select_sequence(). Cleared after consumption.
    pub turnover: bool,
    /// Cheering Fans kickoff bonus: team gets +1 to attacker strength for ONE block.
    /// Java: GameState.getAdditionalAssist / setTeamIdsAdditionalAssist / removeAdditionalAssist.
    pub home_additional_assists: i32,
    pub away_additional_assists: i32,
    /// Java: GameState.isStalling() / stallingDetected() / resetStalling().
    /// Set true when the acting player is detected to be stalling; cleared after consumption.
    pub stalling: bool,
    /// Java: GameState.activeEffects `oldWeather` -- the weather a Weather Mage replaced
    /// (`replaceWeather`), restored at the end of the drive (`restoreWeather`).
    pub old_weather: Option<crate::enums::Weather>,
    /// Java: GameState.activeEffects `skipRestoreWeather`.
    pub skip_restore_weather: bool,
    /// Java: game.isAdminMode() / setAdminMode — admin-controlled game allows reconnection.
    pub admin_mode: bool,
    /// Java: GameState.getLastDefenderId / setLastDefenderId — stores defender ID for MaximumCarnage second-block.
    pub last_defender_id: Option<PlayerId>,
    /// Java: GameState.getBlitzTurnState / setBlitzTurnState — tracks activations during the Blitz! kickoff result.
    pub blitz_turn_state: Option<BlitzTurnState>,
    /// Java: GameState.getPrayerState() — prayer effects active this game.
    pub prayer_state: PrayerState,
    /// Mirror of `java.util.Collections`' shared shuffle `Random`. Java's ONE-ARG
    /// `Collections.shuffle(list)` draws from that field rather than from the game's `DiceRoller`,
    /// so it is a SECOND random stream the engine consumes (prayer selection in
    /// `bb2020/StepApplyKickoffResult.handleCheeringFans`, and the per-player picks in
    /// `PlayerSelector.selectPlayers`). The parity harness seeds Java's field per game by
    /// reflection; the driver seeds this identically, so both engines draw the same permutations.
    /// Not serialised — it is reconstructed by the driver from the game seed.
    /// RefCell: Java's shared shuffle stream is reachable from &Game-only paths too
    /// (e.g. bb2020 RollMechanic.mapSIRoll's Collections.shuffle of the reduceable
    /// serious-injury list) — interior mutability mirrors Java's global mutable field.
    #[serde(skip)]
    pub collections_rng: CollectionsRng,
    /// Java: GameState.getKickingSwarmers / setKickingSwarmers — tracks how many
    /// kicking-team swarming players were placed during the Swarming kickoff result.
    pub kicking_swarmers: i32,
    /// Upstream `GameState.gameplaySettingsHome` / `gameplaySettingsAway` (§U1.5
    /// DODGE_BLOCK_SETTING, n326 fa3406ca3 / n327 6a4f0c052; head GameState.java:64-65,
    /// 255-280): the gameplay settings (`CommonProperty._SERVER_GAMEPLAY_SETTINGS`, setting key ->
    /// value) the coach of each side sent, read by bb2025 StepBlockDodge.
    #[serde(default)]
    pub gameplay_settings_home: std::collections::BTreeMap<String, String>,
    #[serde(default)]
    pub gameplay_settings_away: std::collections::BTreeMap<String, String>,
    /// Java: GameState.activeEffects.shadowers — list of player IDs that have shadowed
    /// this move (may contain duplicates; count per ID = shadowingCount for that player).
    pub active_shadowers: Vec<String>,
    /// Java: GameState.activeEffects `leaders` (ActiveEffects :22, a set of player ids): the
    /// players bb2025 StepMasterChef registers at a half's first turn (setLeaders :53-57,
    /// GameState.addLeader :450-452), cleared by StateMechanic.resetLeaderState (:88,
    /// GameState.resetLeaders :463-465), read by GameState.hasLeader (:454-461). Kept sorted
    /// without duplicates (Java's is a HashSet).
    #[serde(default)]
    pub active_leaders: Vec<String>,
    /// Java: GameState.getGame().getDialogParameter().getId() — which dialog is currently shown.
    /// Set by UtilServerDialog.showDialog(), cleared by hideDialog().
    pub dialog_id: Option<DialogId>,
    /// Java: `Game.fDialogParameter` -- the full parameter object. Only the replay loader (BACKLOG
    /// §O, `init_from`) fills it today; the engine still tracks just `dialog_id`, which the loader
    /// keeps in step (`getDialogParameter().getId()`).
    #[serde(skip)]
    pub dialog_parameter: Option<crate::dialog::dialog_parameter_factory::DialogParameter>,
    /// Java: GameState.getReportList() — all reports emitted this turn/game.
    /// Populated by step methods via report structs in ffb-model/src/report/.
    #[serde(skip)]
    pub report_list: ReportList,

    /// Java: GameState.zappedPlayerIds + team.addPlayer(zappedPlayer) —
    /// stores the original player snapshot before ZAP stats were applied.
    /// Players are restored (unzapped) at end of drive/half.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub zapped_players: Vec<ZappedPlayer>,

    /// The re-roll source a CLIENT_USE_SKILL answer chose (Java `AbstractStepWithReRoll`
    /// CLIENT_USE_SKILL arm: `setReRollSource(skill.getRerollSource(SINGLE_DIE))`). Rust steps
    /// record "TRR" when they raise the offer, so the driver sets this for the duration of ONE
    /// `handle_command` call and `use_reroll` spends it in place of the step's recorded source.
    /// Always `None` outside that call. BACKLOG §M phase 2b(a). Pinned by `util_server_re_roll.rs`
    /// `the_command_re_roll_source_wins_over_the_steps_and_is_taken`.
    #[serde(skip)]
    pub command_re_roll_source: Option<crate::enums::ReRollSource>,

    /// Java `UtilServerSteps.checkCommandIsFromHomePlayer(gameState, receivedCommand)`: which
    /// coach sent the command being handled. The server's `DriverGameState::apply` knows the
    /// sender's side and sets this for the duration of ONE `handle_command` call; the agents'
    /// path (`apply_action`) leaves it `None`. Rust-only, not state.
    #[serde(skip)]
    pub command_from_home: Option<bool>,

    /// Java: `Game.fTurnMode == null`. Rust's `turn_mode` is not optional; a replay's
    /// `gameSetTurnMode` with a value the in-repo `TurnModeFactory` does not know (a newer server's
    /// `dwarfenWisdom`) sets Java's field to null, which this flag records (`to_json_value` then
    /// writes null). Only the replay `ModelChangeProcessor` sets it (BACKLOG §O).
    #[serde(skip)]
    pub turn_mode_null: bool,
    /// BACKLOG §P: how often Java's `setDialogParameter` would have notified its observers (every
    /// non-null set, and a set to null from non-null). The server's model-change diff re-sends the
    /// dialog when this moved even if the parameter's content did not -- a client sees a NEW
    /// dialog for the same question asked again (e.g. Shadowing on the next square). Not state.
    /// Java `Game.setDialogParameter` :451-457; pinned by `util_server_dialog.rs`
    /// `dialog_set_count_counts_java_dialog_parameter_notifications`.
    #[serde(skip)]
    pub dialog_set_count: u64,
}

impl Game {
    /// Upstream `CommonProperty._SERVER_GAMEPLAY_SETTINGS` (head CommonProperty.java:121): the
    /// settings the server keeps per side (§U1.5 DODGE_BLOCK_SETTING).
    pub const SERVER_GAMEPLAY_SETTINGS: [&'static str; 1] = ["setting.dodgeBlock"];

    /// Upstream `GameState.setGameplaySetting(home, setting, value)` (head GameState.java:255-262):
    /// None removes the setting.
    pub fn set_gameplay_setting(&mut self, home: bool, setting: &str, value: Option<&str>) {
        let settings = if home { &mut self.gameplay_settings_home } else { &mut self.gameplay_settings_away };
        match value {
            Some(v) => { settings.insert(setting.to_string(), v.to_string()); }
            None => { settings.remove(setting); }
        }
    }

    /// Upstream `GameState.setGameplaySettings(home, settings)` (n327; head GameState.java:264-271):
    /// replaces every server gameplay setting of the side, missing ones are reset.
    pub fn set_gameplay_settings(&mut self, home: bool, settings: &std::collections::BTreeMap<String, String>) {
        for setting in Self::SERVER_GAMEPLAY_SETTINGS {
            self.set_gameplay_setting(home, setting, settings.get(setting).map(String::as_str));
        }
    }

    /// Upstream `GameState.getGameplaySetting(home, setting)` (head GameState.java:276-278).
    pub fn get_gameplay_setting(&self, home: bool, setting: &str) -> Option<&str> {
        (if home { &self.gameplay_settings_home } else { &self.gameplay_settings_away })
            .get(setting).map(String::as_str)
    }

    pub fn new(home: Team, away: Team, rules: Rules) -> Self {
        Game {
            id: 0,
            scheduled: None,
            started: None,
            finished: None,
            rules,
            status: GameStatus::Starting,
            turn_mode: TurnMode::StartGame,
            last_turn_mode: None,
            half: 1,
            home_playing: true,
            // Java `private boolean fHomeFirstOffense;` (no initializer): false until the coin
            // toss sets it. Found by R2.1e's hash part (start states differed in every game).
            home_first_offense: false,
            setup_offense: false,
            weather: Weather::Nice,
            team_home: home,
            team_away: away,
            // Java `new TurnData(this, true)`: the home turn data knows it is the home side
            // (serialized as `homeData`, what a client's model-change keys rely on).
            turn_data_home: TurnData { home_data: true, ..TurnData::new() },
            turn_data_away: TurnData::new(),
            field_model: FieldModel::new(),
            acting_player: ActingPlayer::new(),
            // Java `new GameResult(this)` -> `new TeamResult(..)`: `penaltyScore = -1` (no shootout).
            game_result: GameResult {
                home: crate::model::game_result::TeamResult { penalty_score: -1, ..Default::default() },
                away: crate::model::game_result::TeamResult { penalty_score: -1, ..Default::default() },
            },
            // Java `Game.initializeRules()` reads the ruleset from the `rulesVersion` option, so
            // every Java game carries it in its options (and in its JSON, which a reload reads
            // the rules back from, R5.4e).
            options: GameOptions::with_rules_version(rules),
            defender_id: None,
            defender_action: None,
            thrower_id: None,
            thrower_action: None,
            pass_coordinate: None,
            original_bombardier: None,
            interceptor_chosen: false,
            defect_fixes: Default::default(),
            server_revision: Default::default(),
            pass_interceptor_id: None,
            pass_old_turn_mode: None,
            throw_two_bombs: None,
            using_blast_it: None,
            allow_move_after_bomb: false,
            pass_catcher_id: None,
            pass_result: None,
            pass_skill_used: false,
            pass_thrower_coordinate: None,
            pass_deflection_successful: false,
            waiting_for_opponent: false,
            timeout_possible: false,
            timeout_enforced: false,
            concession_possible: false,
            conceded_legally: false,
            testing: false,
            turn_time: 0,
            turn_time_started: 0,
            step_sound: None,
            step_animation: None,
            fumbbl_update_pending: false,
            server_sounds: Vec::new(),
            player_markings_update_pending: false,
            db_update_pending: false,
            folded_blitz_target: None,
            fumbbl_mode: false,
            fumbbl_create_pending: false,
            remove_name_mapping_pending: false,
            debug_lines: None,
            game_time: 0,
            turnover: false,
            home_additional_assists: 0,
            away_additional_assists: 0,
            stalling: false,
            old_weather: None,
            skip_restore_weather: false,
            admin_mode: false,
            last_defender_id: None,
            blitz_turn_state: None,
            prayer_state: PrayerState::new(),
            collections_rng: CollectionsRng::default(),
            kicking_swarmers: 0,
            gameplay_settings_home: Default::default(),
            gameplay_settings_away: Default::default(),
            active_shadowers: Vec::new(),
            active_leaders: Vec::new(),
            dialog_id: None,
            dialog_parameter: None,
            report_list: ReportList::new(),
            zapped_players: Vec::new(),
            command_re_roll_source: None,
            command_from_home: None,
            turn_mode_null: false,
            dialog_set_count: 0,
        }
    }

    /// The team currently taking their turn.
    pub fn active_team(&self) -> &Team {
        if self.home_playing { &self.team_home } else { &self.team_away }
    }

    /// The team currently waiting (not taking their turn).
    pub fn inactive_team(&self) -> &Team {
        if self.home_playing { &self.team_away } else { &self.team_home }
    }

    pub fn active_team_mut(&mut self) -> &mut Team {
        if self.home_playing { &mut self.team_home } else { &mut self.team_away }
    }

    /// TurnData for the currently-active team.
    pub fn turn_data(&self) -> &TurnData {
        if self.home_playing { &self.turn_data_home } else { &self.turn_data_away }
    }

    pub fn turn_data_mut(&mut self) -> &mut TurnData {
        if self.home_playing { &mut self.turn_data_home } else { &mut self.turn_data_away }
    }

    /// Java: `game.getTurnData().setBlitzUsed(used)` (head TurnData.java:162-169): the playing
    /// team's flag, and its blitzing player from this game's acting player.
    pub fn set_blitz_used(&mut self, used: bool) {
        let acting = self.acting_player.player_id.clone();
        self.turn_data_mut().set_blitz_used(used, acting.as_deref());
    }

    /// Find a player by id (searches both teams).
    pub fn player(&self, id: &str) -> Option<&crate::model::player::Player> {
        self.team_home.player(id).or_else(|| self.team_away.player(id))
    }

    /// Find a player mutably by id (searches both teams).
    pub fn player_mut(&mut self, id: &str) -> Option<&mut crate::model::player::Player> {
        if self.team_home.player(id).is_some() {
            self.team_home.player_mut(id)
        } else {
            self.team_away.player_mut(id)
        }
    }

    /// Java: GameState.shadowingCount(playerId) — count of how many times a player has shadowed.
    pub fn shadowing_count(&self, player_id: &str) -> usize {
        self.active_shadowers.iter().filter(|id| id.as_str() == player_id).count()
    }

    /// Java: GameState.addShadower(playerId) — record that a player shadowed this move.
    pub fn add_shadower(&mut self, player_id: &str) {
        self.active_shadowers.push(player_id.to_owned());
    }

    /// Java: GameState.addLeader(leader) (:450-452) → ActiveEffects.addLeader (a set add).
    pub fn add_leader(&mut self, player_id: &str) {
        if let Err(at) = self.active_leaders.binary_search_by(|id| id.as_str().cmp(player_id)) {
            self.active_leaders.insert(at, player_id.to_owned());
        }
    }

    /// Java: GameState.resetLeaders() (:463-465) → ActiveEffects.clearLeaders.
    pub fn reset_leaders(&mut self) {
        self.active_leaders.clear();
    }

    /// Java: GameState.hasLeader(team) (:454-461): a player of the team on the pitch (a
    /// coordinate, not a box one) whose id is a registered leader. The registry, not the skill:
    /// a Leader never registered (a game loaded mid-half from a state without it) grants nothing.
    pub fn has_leader(&self, home: bool) -> bool {
        let team = if home { &self.team_home } else { &self.team_away };
        team.players.iter().any(|p| {
            self.field_model.player_coordinate(&p.id).map(|c| !c.is_box_coordinate()).unwrap_or(false)
                && self.active_leaders.iter().any(|id| *id == p.id)
        })
    }

    /// Java `Game.setTurnMode(turnMode)`: a no-op for the current mode; otherwise the old
    /// (non-null) mode moves into `lastTurnMode`, which the client shows and several steps
    /// restore from (`setTurnMode(getLastTurnMode())`).
    /// Java `gameState.setPassState(new PassState())`: every PassState field back to its
    /// default (GameStateService.resetStepStack; R5.4d2 keeps the PassState on the Game).
    pub fn reset_pass_state(&mut self) {
        self.pass_catcher_id = None;
        self.pass_interceptor_id = None;
        self.original_bombardier = None;
        self.pass_skill_used = false;
        self.interceptor_chosen = false;
        self.pass_deflection_successful = false;
        self.allow_move_after_bomb = false;
        self.pass_result = None;
        self.pass_thrower_coordinate = None;
        self.pass_old_turn_mode = None;
        self.using_blast_it = None;
        self.throw_two_bombs = None;
    }

    pub fn set_turn_mode(&mut self, turn_mode: TurnMode) {
        let old = if self.turn_mode_null { None } else { Some(self.turn_mode) };
        if old == Some(turn_mode) {
            return;
        }
        self.turn_mode = turn_mode;
        self.turn_mode_null = false;
        if let Some(old) = old {
            self.last_turn_mode = Some(old);
        }
    }

    /// Mark a skill as used for the given player (Java: actingPlayer.markSkillUsed / player.addUsedSkill).
    pub fn mark_skill_used(&mut self, player_id: &str, skill_id: crate::enums::SkillId) {
        if let Some(player) = self.player_mut(player_id) {
            player.used_skills.insert(skill_id);
        }
    }

    pub fn is_finished(&self) -> bool {
        matches!(self.status, GameStatus::Finished)
    }

    /// True if `team` is the home team.
    pub fn is_home_team(&self, team_id: &str) -> bool {
        self.team_home.id == team_id
    }

    /// Returns the team id that the given player belongs to, or None if not found.
    pub fn player_team_id(&self, player_id: &str) -> Option<&str> {
        if self.team_home.player(player_id).is_some() {
            Some(&self.team_home.id)
        } else if self.team_away.player(player_id).is_some() {
            Some(&self.team_away.id)
        } else {
            None
        }
    }

    /// True if the player belongs to the currently-active team.
    pub fn is_active_team_player(&self, player_id: &str) -> bool {
        self.player_team_id(player_id) == Some(self.active_team().id.as_str())
    }

    /// Returns the current thrower (player with thrower_id), if any.
    pub fn thrower(&self) -> Option<&crate::model::player::Player> {
        self.thrower_id.as_deref().and_then(|id| self.player(id))
    }

    /// Look up a team by its id; returns None if neither team matches.
    pub fn team_by_id(&self, id: &str) -> Option<&Team> {
        if self.team_home.id == id {
            Some(&self.team_home)
        } else if self.team_away.id == id {
            Some(&self.team_away)
        } else {
            None
        }
    }

    /// Java: `Game.isActive(ISkillProperty)` — true if any active card in either team's
    /// InducementSet has the given named property in its globalProperties().
    pub fn is_active(&self, named_property: &str) -> bool {
        let home = self.turn_data_home.inducement_set.get_active_cards();
        let away = self.turn_data_away.inducement_set.get_active_cards();
        home.into_iter().chain(away)
            .any(|card| Self::card_global_properties(card).contains(&named_property))
    }

    /// Static mapping of BB2016 card names → their globalProperties().
    /// Java: anonymous Card subclasses override globalProperties() per card.
    fn card_global_properties(card_name: &str) -> &'static [&'static str] {
        match card_name {
            "Blatant Foul" => &[NamedProperties::FOUL_BREAKS_ARMOUR_WITHOUT_ROLL],
            "Greased Shoes" => &[NamedProperties::SET_GFI_ROLL_TO_FIVE],
            "Spiked Ball" => &[NamedProperties::DROPPED_BALL_CAUSES_ARMOUR_ROLL],
            _ => &[],
        }
    }

    /// Java: GameState.addZappedPlayer(player) + team.addPlayer(zappedPlayer) —
    /// saves the original player, then overwrites the in-team player with ZAP stats and skills.
    pub fn add_zapped_player(&mut self, zapped: ZappedPlayer) {
        let id = zapped.original_player.id.clone();
        let rules = self.rules;
        // Apply zap stats to the live player in the team.
        if let Some(p) = self.player_mut(&id) {
            p.movement = zapped.position.movement;
            p.strength = zapped.position.strength;
            p.agility = zapped.position.agility;
            p.passing = zapped.position.passing;
            p.armour = zapped.position.armour;
            p.starting_skills = ZappedPosition::get_skills_for(rules);
            p.extra_skills.clear();
            // The zapped player's position is a ZappedPosition: no keywords (ZappedPosition.java
            // :205-207 `getKeywords` = emptyList) and not a thrall (:179-182). Animosity's catcher
            // check reads `catcher.getPosition().getKeywords()` (bb2025 SkillMechanic :104), so a
            // frog is no Goblin to an Orc's Animosity (goblin) (bc cert38 s80074 command 522).
            // The unzap puts the original back with its keywords (`restore_original`).
            p.keywords.clear();
            p.is_big_guy = false;
            p.is_lineman = false;
            p.is_thrall = false;
            // The temporary skills stay: Java ZappedPlayer.getTemporarySkills (:291-294), like its
            // temporary modifiers (:276-289) and properties (:311-324), is the original player's,
            // so a prayer's skill (Bad Habits) outlives the zap (bc8 s1198747 command 268).
            p.zapped = true;
        }
        self.zapped_players.push(zapped);
    }

    /// Java: GameState.removeZappedPlayer(player) — called after unzapping restores the original.
    pub fn remove_zapped_player(&mut self, player_id: &str) {
        self.zapped_players.retain(|z| z.original_player.id != player_id);
    }

    /// Java: GameState.isZapped(player).
    pub fn is_zapped_player(&self, player_id: &str) -> bool {
        self.zapped_players.iter().any(|z| z.original_player.id == player_id)
    }

    /// The unzap puts the original back. Java ZappedPlayer :392-409 sends isUsed / markUsed /
    /// markUnused / resetUsedSkills to `originalPlayer`, which the live (zapped) Rust player stands
    /// in for, so its used skills are the original's (FUMBBL 1963882). The temporary skills,
    /// modifiers and properties are the original's the same way (ZappedPlayer :276-324 add /
    /// remove / read them on `originalPlayer`): what was granted or removed while zapped stays so.
    fn restore_original(live: &mut crate::model::player::Player, mut original: crate::model::player::Player) {
        original.used_skills = std::mem::take(&mut live.used_skills);
        original.temporary_skills = std::mem::take(&mut live.temporary_skills);
        original.temporary_skill_sources = std::mem::take(&mut live.temporary_skill_sources);
        original.temporary_skills_map = std::mem::take(&mut live.temporary_skills_map);
        original.temporary_stat_mods = std::mem::take(&mut live.temporary_stat_mods);
        original.temporary_modifiers_map = std::mem::take(&mut live.temporary_modifiers_map);
        original.temporary_properties = std::mem::take(&mut live.temporary_properties);
        original.temporary_properties_map = std::mem::take(&mut live.temporary_properties_map);
        *live = original;
    }

    /// Java StepEndTurn's per-player unzap (bb2025 :592-599, bb2020 :571-578, bb2016 :270-277):
    /// a ZappedPlayer is replaced in its team by `getOriginalPlayer()` (`team.addPlayer`) and
    /// `GameState.removeZappedPlayer`. Returns whether the player was zapped.
    pub fn unzap_player(&mut self, player_id: &str) -> bool {
        let Some(i) = self.zapped_players.iter().position(|z| z.original_player.id == player_id) else {
            return false;
        };
        let z = self.zapped_players.remove(i);
        if let Some(p) = self.player_mut(player_id) {
            Self::restore_original(p, z.original_player);
        }
        true
    }

    /// Java: end-of-drive unzap loop in StepEndTurn — restores all zapped players to their original stats.
    /// Returns the IDs of all players that were unzapped.
    pub fn unzap_all_players(&mut self) -> Vec<String> {
        let zapped = std::mem::take(&mut self.zapped_players);
        let mut ids = Vec::with_capacity(zapped.len());
        for z in zapped {
            let id = z.original_player.id.clone();
            if let Some(p) = self.player_mut(&id) {
                Self::restore_original(p, z.original_player);
            }
            ids.push(id);
        }
        ids
    }

    /// Java: `Game.isTurnTimeEnabled()` (Game.java:491-494): started, not finished, and a regular
    /// or Blitz turn.
    /// Java `getGameState().getServer().getDebugLog().log(level, game.getId(), text)` from a step:
    /// kept only while the server collects (`debug_lines` is `Some`), else nothing.
    pub fn debug_log(&mut self, level: i32, text: &str) {
        if let Some(lines) = &mut self.debug_lines {
            lines.push((level, text.to_string()));
        }
    }

    pub fn is_turn_time_enabled(&self) -> bool {
        self.started.is_some()
            && self.finished.is_none()
            && matches!(self.turn_mode, TurnMode::Regular | TurnMode::Blitz)
    }

    /// Java: `Game.startTurn()` — resets per-turn state on both teams' TurnData and clears acting player.
    /// Called at the start of each team turn (end-turn, blitz turn, etc.).
    pub fn start_turn(&mut self) {
        self.pass_coordinate = None;
        self.original_bombardier = None;
        self.throw_two_bombs = None;
        self.allow_move_after_bomb = false;
        self.acting_player.clear();
        self.turn_data_home.reset_for_turn();
        self.turn_data_away.reset_for_turn();
        self.thrower_id = None;
        self.thrower_action = None;
        self.defender_id = None;
        self.defender_action = None;
        self.waiting_for_opponent = false;
        self.timeout_possible = false;
        self.timeout_enforced = false;
        self.concession_possible = true;
        self.last_defender_id = None;
    }
}

/// Java `Game.transform()` (BACKLOG §P): the game as the AWAY coach's client sees it.
impl Game {
    /// Java: `Game.transform()` -- a NEW game: the listed values copied unchanged, then home and
    /// away swapped (teams, turn data, game result, homePlaying / homeFirstOffense negated), the
    /// field model and the pass coordinate mirrored. Values Java does not copy keep the fresh
    /// game's defaults. `zapped_players` rides along with the teams (Java keeps zapped players
    /// inside the `Team`).
    pub fn transform(&self) -> Game {
        let mut t = Game::new(self.team_away.clone(), self.team_home.clone(), self.rules);
        // unmodified values
        t.id = self.id;
        t.turn_mode = self.turn_mode;
        t.turn_mode_null = self.turn_mode_null;
        t.last_turn_mode = self.last_turn_mode;
        t.half = self.half;
        t.acting_player = self.acting_player.clone();
        t.scheduled = self.scheduled.clone();
        t.started = self.started.clone();
        t.finished = self.finished.clone();
        t.setup_offense = self.setup_offense;
        t.waiting_for_opponent = self.waiting_for_opponent;
        t.dialog_parameter = self.dialog_parameter.clone();
        t.dialog_set_count = self.dialog_set_count;
        t.defender_id = self.defender_id.clone();
        t.defender_action = self.defender_action;
        t.turn_time = self.turn_time;
        t.game_time = self.game_time;
        t.timeout_possible = self.timeout_possible;
        t.timeout_enforced = self.timeout_enforced;
        t.testing = self.testing;
        t.thrower_id = self.thrower_id.clone();
        t.thrower_action = self.thrower_action;
        t.options = self.options.clone();
        t.zapped_players = self.zapped_players.clone();
        // transformed values
        t.home_playing = !self.home_playing;
        t.home_first_offense = !self.home_first_offense;
        t.field_model = self.field_model.transform();
        t.turn_data_home = self.turn_data_away.clone();
        t.turn_data_away = self.turn_data_home.clone();
        t.pass_coordinate = self.pass_coordinate.map(FieldCoordinate::transform);
        t.game_result = GameResult { home: self.game_result.away.clone(), away: self.game_result.home.clone() };
        t.conceded_legally = self.conceded_legally;
        t
    }
}

/// Java `Game.toJsonValue()` / `Game.initFrom(source, json)` (BACKLOG §O O2(a)).
impl Game {
    /// Java: `Game.toJsonValue()`. Every key is written (null where the Java field is null);
    /// `dialogParameter` only for a non-null parameter. `teamState` is always `FULL`: the
    /// SKELETON form is never loaded (see `init_from`).
    pub fn to_json_value(&self) -> Result<serde_json::Value, String> {
        use crate::util::java_json as j;
        use serde_json::Value;
        let rules = self.rules;
        let mut o = serde_json::Map::new();
        o.insert("gameId".into(), Value::from(self.id));
        o.insert("scheduled".into(), j::string_or_null(self.scheduled.as_deref()));
        o.insert("started".into(), j::string_or_null(self.started.as_deref()));
        o.insert("finished".into(), j::string_or_null(self.finished.as_deref()));
        o.insert("homePlaying".into(), Value::Bool(self.home_playing));
        o.insert("half".into(), Value::from(self.half));
        o.insert("homeFirstOffense".into(), Value::Bool(self.home_first_offense));
        o.insert("setupOffense".into(), Value::Bool(self.setup_offense));
        o.insert("waitingForOpponent".into(), Value::Bool(self.waiting_for_opponent));
        o.insert("turnTime".into(), Value::from(self.turn_time));
        o.insert("gameTime".into(), Value::from(self.game_time));
        o.insert("timeoutPossible".into(), Value::Bool(self.timeout_possible));
        o.insert("timeoutEnforced".into(), Value::Bool(self.timeout_enforced));
        o.insert("concessionPossible".into(), Value::Bool(self.concession_possible));
        o.insert("testing".into(), Value::Bool(self.testing));
        o.insert("turnMode".into(), j::string_or_null((!self.turn_mode_null).then(|| self.turn_mode.name())));
        o.insert("lastTurnMode".into(), j::string_or_null(self.last_turn_mode.map(TurnMode::name)));
        o.insert("defenderId".into(), j::string_or_null(self.defender_id.as_deref()));
        o.insert("lastDefenderId".into(), j::string_or_null(self.last_defender_id.as_deref()));
        o.insert("defenderAction".into(), j::string_or_null(self.defender_action.map(PlayerAction::name)));
        o.insert("passCoordinate".into(), j::field_coordinate_or_null(self.pass_coordinate));
        o.insert("throwerId".into(), j::string_or_null(self.thrower_id.as_deref()));
        o.insert("throwerAction".into(), j::string_or_null(self.thrower_action.map(PlayerAction::name)));
        o.insert("teamState".into(), Value::String("FULL".into()));
        o.insert("teamAway".into(), self.team_away.to_json_value_with(rules, &self.zapped_players)?);
        o.insert("turnDataAway".into(), self.turn_data_away.to_json_value(rules)?);
        o.insert("teamHome".into(), self.team_home.to_json_value_with(rules, &self.zapped_players)?);
        o.insert("turnDataHome".into(), self.turn_data_home.to_json_value(rules)?);
        o.insert("fieldModel".into(), self.field_model.to_json_value(rules, &self.team_home, &self.team_away)?);
        o.insert("actingPlayer".into(), self.acting_player.to_json_value(rules)?);
        o.insert(
            "gameResult".into(),
            self.game_result.to_json_value(rules, Some(&self.team_home), Some(&self.team_away))?,
        );
        o.insert("gameOptions".into(), self.options.to_json_value());
        if let Some(parameter) = &self.dialog_parameter {
            o.insert("dialogParameter".into(), parameter.to_json_value(rules)?);
        }
        o.insert("concededLegally".into(), Value::Bool(self.conceded_legally));
        Ok(Value::Object(o))
    }

    /// Java: `Game.initFrom(source, json)` on a freshly constructed `Game`: the options first
    /// (they select the ruleset whose factories decode the rest), then the scalars, both teams
    /// (away, then home, IN PLACE), both turn data, the field model, the acting player, the game
    /// result, the dialog parameter, `concededLegally` (null-safe) and `lastDefenderId` (only when
    /// defined -- the old value is kept otherwise).
    ///
    /// `Err` where Java throws (a primitive `boolean`/`int` from an absent key, `toDate` of an absent
    /// key, `TeamState.valueOf` of an unknown name) and where the Rust model cannot hold the Java
    /// value: a null `turnMode` (Rust `TurnMode` is not optional -- an unknown name from a newer
    /// server is null in Java) and the SKELETON team state (`TeamSkeleton` is not ported; no corpus
    /// start state uses it).
    pub fn init_from(&mut self, json: &serde_json::Value) -> Result<(), String> {
        use crate::util::java_json as j;
        let obj = j::to_json_object(json)?;

        let options_json = j::get_object(obj, "gameOptions")?.map(|o| serde_json::Value::Object(o.clone()));
        self.options.init_from(options_json.as_ref().unwrap_or(&serde_json::Value::Null))?;
        let rules = self.options.rules_version()?;
        self.rules = rules;

        self.id = u64::try_from(j::get_long(obj, "gameId")?).map_err(|_| "gameId: negative id".to_string())?;
        self.scheduled = j::get_date(obj, "scheduled")?;
        self.started = j::get_date(obj, "started")?;
        self.finished = j::get_date(obj, "finished")?;
        self.home_playing = j::get_boolean(obj, "homePlaying")?;
        self.half = j::get_int(obj, "half")?;
        self.home_first_offense = j::get_boolean(obj, "homeFirstOffense")?;
        self.setup_offense = j::get_boolean(obj, "setupOffense")?;
        self.waiting_for_opponent = j::get_boolean(obj, "waitingForOpponent")?;
        self.turn_time = j::get_long(obj, "turnTime")?;
        self.game_time = j::get_long(obj, "gameTime")?;
        self.timeout_possible = j::get_boolean(obj, "timeoutPossible")?;
        self.timeout_enforced = j::get_boolean(obj, "timeoutEnforced")?;
        self.concession_possible = j::get_boolean(obj, "concessionPossible")?;
        self.testing = j::get_boolean(obj, "testing")?;
        let turn_mode_for_name = |key: &str| -> Result<Option<TurnMode>, String> {
            // TurnModeFactory.forName of the loading revision's enum
            Ok(j::get_enum_name(obj, key)?
                .and_then(|name| TurnMode::for_name_at(name, crate::model::server_revision::loading_revision())))
        };
        self.turn_mode = turn_mode_for_name("turnMode")?
            .ok_or_else(|| format!("turnMode: null ({:?}) -- the Rust Game cannot hold a null turn mode", obj.get("turnMode")))?;
        self.last_turn_mode = turn_mode_for_name("lastTurnMode")?;
        self.defender_id = j::get_string(obj, "defenderId")?;
        self.defender_action = j::get_enum_name(obj, "defenderAction")?.and_then(PlayerAction::for_name_loaded);
        self.pass_coordinate = j::get_field_coordinate(obj, "passCoordinate")?;
        self.thrower_id = j::get_string(obj, "throwerId")?;
        self.thrower_action = j::get_enum_name(obj, "throwerAction")?.and_then(PlayerAction::for_name_loaded);

        let team_state = j::get_string(obj, "teamState")?;
        if j::is_provided(team_state.as_deref()) {
            match team_state.as_deref() {
                Some("FULL") => {}
                Some("SKELETON") => return Err("teamState SKELETON: TeamSkeleton is not ported".into()),
                Some(other) => return Err(format!("TeamState.valueOf({other:?}): no such constant")),
                None => unreachable!(),
            }
        }

        let sub = |key: &str| -> serde_json::Value { obj.get(key).cloned().unwrap_or(serde_json::Value::Null) };
        self.team_away.init_from(rules, &sub("teamAway"))?;
        self.team_home.init_from(rules, &sub("teamHome"))?;
        let options = self.options.clone();
        self.turn_data_away.init_from(rules, &options, &sub("turnDataAway"))?;
        self.turn_data_home.init_from(rules, &options, &sub("turnDataHome"))?;
        self.field_model.init_from(rules, &self.team_home, &self.team_away, &sub("fieldModel"))?;
        self.acting_player.init_from(rules, &sub("actingPlayer"))?;
        self.game_result.init_from(rules, &self.team_home, &self.team_away, &sub("gameResult"))?;

        self.dialog_parameter = None;
        if let Some(dialog_object) = j::get_object(obj, "dialogParameter")? {
            let factory = crate::dialog::dialog_parameter_factory::DialogParameterFactory::new();
            self.dialog_parameter = factory.for_json_value(rules, &serde_json::Value::Object(dialog_object.clone()))?;
        }
        self.dialog_id = self.dialog_parameter.as_ref().map(|p| p.get_id());
        self.conceded_legally = j::get_boolean_object(obj, "concededLegally")?.unwrap_or(false);

        if j::is_defined_in(obj, "lastDefenderId") {
            self.last_defender_id = j::get_string(obj, "lastDefenderId")?;
        }
        Ok(())
    }

    /// A Java `new Game(source, manager)` followed by `initFrom(source, json)`.
    pub fn from_java_json(json: &serde_json::Value) -> Result<Game, String> {
        let mut game = Game::new(Team::new(), Team::new(), Rules::Bb2016);
        game.init_from(json)?;
        Ok(game)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enums::Rules;

    /// Upstream GameState.setGameplaySetting / setGameplaySettings / getGameplaySetting
    /// (§U1.5 DODGE_BLOCK_SETTING; head GameState.java:255-278): per side, None removes, the
    /// map form resets the server settings it lacks and ignores any other key.
    #[test]
    fn gameplay_settings_are_kept_per_side() {
        let mut g = Game::new(empty_team("home"), empty_team("away"), Rules::Bb2025);
        g.set_gameplay_setting(true, "setting.dodgeBlock", Some("dodgeBlockNever"));
        assert_eq!(g.get_gameplay_setting(true, "setting.dodgeBlock"), Some("dodgeBlockNever"));
        assert_eq!(g.get_gameplay_setting(false, "setting.dodgeBlock"), None);
        let mut m = std::collections::BTreeMap::new();
        m.insert("setting.sound.mode".to_string(), "on".to_string());
        g.set_gameplay_settings(true, &m);
        assert_eq!(g.get_gameplay_setting(true, "setting.dodgeBlock"), None, "reset");
        assert_eq!(g.get_gameplay_setting(true, "setting.sound.mode"), None, "not a server setting");
        m.insert("setting.dodgeBlock".to_string(), "dodgeBlockAlways".to_string());
        g.set_gameplay_settings(false, &m);
        assert_eq!(g.get_gameplay_setting(false, "setting.dodgeBlock"), Some("dodgeBlockAlways"));
    }

    /// Java ZappedPlayer :397-409: markUsed / markUnused / resetUsedSkills go to `originalPlayer`,
    /// and StepEndTurn's unzap puts that same `originalPlayer` back -- so a skill used while zapped
    /// stays used after the unzap (FUMBBL 1963882: a zapped frog's Dodge re-roll).
    #[test]
    fn the_unzapped_player_keeps_the_skills_used_while_zapped() {
        use crate::enums::SkillId;
        use crate::model::zapped_player::ZappedPlayer;
        use crate::model::zapped_position::ZappedPosition;
        let mut g = Game::new(empty_team("home"), empty_team("away"), Rules::Bb2025);
        g.team_home.players.push(crate::model::player::Player { id: "p1".into(), nr: 1, ..Default::default() });
        g.team_home.players[0].used_skills.insert(SkillId::Block);
        let original = g.team_home.players[0].clone();
        g.add_zapped_player(ZappedPlayer::new(original, ZappedPosition::new_bb2020("p".into(), "P".into())));
        g.player_mut("p1").unwrap().used_skills.insert(SkillId::Dodge);
        assert!(g.unzap_player("p1"));
        let used = &g.player("p1").unwrap().used_skills;
        assert!(used.contains(&SkillId::Dodge) && used.contains(&SkillId::Block), "{used:?}");
    }

    #[test]
    fn a_zapped_player_keeps_the_temporary_skills_of_the_original() {
        // Java ZappedPlayer.getTemporarySkills (:291-294) returns originalPlayer's, so a prayer's
        // skill (Bad Habits) survives the zap, and what is granted or removed while zapped goes
        // to the original (addTemporarySkills / removeTemporarySkills :301-309) that the unzap
        // puts back. R9.1 bc8 s1198747: Rust cleared them at the zap (state `,t0` against `,t1`).
        use crate::enums::SkillId;
        use crate::model::zapped_player::ZappedPlayer;
        use crate::model::zapped_position::ZappedPosition;
        let mut g = Game::new(empty_team("home"), empty_team("away"), Rules::Bb2025);
        g.team_home.players.push(crate::model::player::Player { id: "p1".into(), nr: 1, ..Default::default() });
        g.team_home.players[0].add_skill_enhancement("Bad Habits", &[SkillId::Loner]);
        let original = g.team_home.players[0].clone();
        g.add_zapped_player(ZappedPlayer::new(original, ZappedPosition::new_bb2020("p".into(), "P".into())));
        assert_eq!(g.player("p1").unwrap().temporary_skills.len(), 1, "the zap keeps the prayer's skill");
        // removed while zapped: the unzapped original no longer has it either
        g.player_mut("p1").unwrap().remove_enhancements("Bad Habits");
        assert!(g.unzap_player("p1"));
        let p = g.player("p1").unwrap();
        assert!(p.temporary_skills.is_empty() && !p.has_active_enhancement("Bad Habits"));
    }

    /// Java ZappedPosition.java:205-207: `getKeywords()` is `Collections.emptyList()`, and
    /// :179-182 `isThrall()` false; the unzap puts the original position back (StepEndTurn).
    /// bc cert38 s80074: Rust's frog kept "Goblin" and an Orc's Animosity (goblin) rolled.
    #[test]
    fn a_zapped_player_has_no_keywords_until_the_unzap() {
        use crate::model::zapped_player::ZappedPlayer;
        use crate::model::zapped_position::ZappedPosition;
        let mut g = Game::new(empty_team("home"), empty_team("away"), Rules::Bb2025);
        g.team_home.players.push(crate::model::player::Player {
            id: "p1".into(), nr: 1, keywords: vec!["Goblin".into(), "Lineman".into()], is_lineman: true,
            ..Default::default()
        });
        let original = g.team_home.players[0].clone();
        g.add_zapped_player(ZappedPlayer::new(original, ZappedPosition::new_bb2020("p".into(), "P".into())));
        let frog = g.player("p1").unwrap();
        assert!(frog.keywords.is_empty() && !frog.is_lineman, "{:?}", frog.keywords);
        assert!(g.unzap_player("p1"));
        let back = g.player("p1").unwrap();
        assert_eq!(back.keywords, vec!["Goblin".to_string(), "Lineman".to_string()]);
        assert!(back.is_lineman);
    }

    fn empty_team(id: &str) -> Team {
        Team {
            id: id.into(),
            name: id.into(),
            race: "Human".into(),
            roster_id: "human".into(),
            coach: "Coach".into(),
            rerolls: 0,
            apothecaries: 0,
            bribes: 0,
            master_chefs: 0,
            prayers_to_nuffle: 0, bloodweiser_kegs: 0, riotous_rookies: 0,
            cheerleaders: 0,
            assistant_coaches: 0,
            fan_factor: 0,
            dedicated_fans: 0,
            team_value: 0,
            treasury: 0,
            special_rules: vec![],
            players: vec![],
            vampire_lord: false, roster: None, base_icon_path: None, logo_url: None,
            necromancer: false,
        }
    }

    /// Java `Game.toJsonValue` -> `initFrom` -> `toJsonValue` is a fixed point; the scalars Java
    /// reads with primitive unboxing (`homePlaying`, ...) are `Err` when absent; `lastDefenderId`
    /// keeps its old value when the key is absent; `turnMode` is matched case-insensitively.
    #[test]
    fn json_game_round_trip_and_java_read_rules() {
        let mut g = Game::new(Team::new(), Team::new(), Rules::Bb2025);
        g.options.init_from(&serde_json::json!({"gameOptionArray": [
            {"gameOptionId": "rulesVersion", "gameOptionValue": "BB2025"}]})).unwrap();
        g.id = 42;
        g.started = Some("2026-11-22T10:11:12.345".into());
        g.turn_time = 7;
        g.game_time = 99;
        g.last_turn_mode = Some(TurnMode::Setup);
        g.thrower_action = Some(PlayerAction::Pass);
        g.pass_coordinate = Some(FieldCoordinate::new(3, 4));
        let json = g.to_json_value().unwrap();
        let back = Game::from_java_json(&json).unwrap();
        assert_eq!(back.to_json_value().unwrap(), json);
        assert_eq!((back.id, back.turn_time, back.game_time, back.rules), (42, 7, 99, Rules::Bb2025));
        assert_eq!(json["teamState"], "FULL");
        assert!(json.get("dialogParameter").is_none(), "written only for a non-null parameter");

        let mut no_home_playing = json.clone();
        no_home_playing.as_object_mut().unwrap().remove("homePlaying");
        assert!(Game::from_java_json(&no_home_playing).is_err());

        let mut absent_date = json.clone();
        absent_date.as_object_mut().unwrap().remove("scheduled");
        assert!(Game::from_java_json(&absent_date).is_err(), "toDate(null) NPEs");

        let mut odd = json.clone();
        odd["turnMode"] = "REGULAR".into();
        odd["lastDefenderId"] = "p7".into();
        let mut game = Game::from_java_json(&odd).unwrap();
        assert_eq!(game.turn_mode, TurnMode::Regular);
        odd.as_object_mut().unwrap().remove("lastDefenderId");
        game.init_from(&odd).unwrap();
        assert_eq!(game.last_defender_id.as_deref(), Some("p7"), "kept when not defined");

        odd["teamState"] = "SKELETON".into();
        assert!(Game::from_java_json(&odd).is_err());
    }

    /// Java `Game.transform`: home/away swapped, homePlaying / homeFirstOffense negated, ball and
    /// pass coordinate mirrored, the bomb NOT carried over (Java's FieldModel.transform drops
    /// it); transforming twice restores the Java JSON of a game that holds only copied state.
    #[test]
    fn transform_swaps_sides_and_mirrors_the_field() {
        let mut g = Game::new(empty_team("home"), empty_team("away"), Rules::Bb2025);
        g.id = 7;
        g.home_playing = true;
        g.home_first_offense = false;
        g.turn_data_home.turn_nr = 3;
        g.game_result.home.score = 2;
        g.field_model.ball_coordinate = Some(FieldCoordinate::new(5, 6));
        g.pass_coordinate = Some(FieldCoordinate::new(1, 2));
        let t = g.transform();
        assert_eq!((t.team_home.id.as_str(), t.team_away.id.as_str()), ("away", "home"));
        assert!(!t.home_playing && t.home_first_offense);
        assert_eq!((t.turn_data_away.turn_nr, t.game_result.away.score), (3, 2));
        assert_eq!(t.field_model.ball_coordinate, Some(FieldCoordinate::new(5, 6).transform()));
        assert_eq!(t.pass_coordinate, Some(FieldCoordinate::new(1, 2).transform()));
        assert_eq!(t.id, 7);
        assert_eq!(t.transform().to_json_value().unwrap(), g.to_json_value().unwrap());

        g.field_model.bomb_coordinate = Some(FieldCoordinate::new(4, 4));
        assert_eq!(g.transform().field_model.bomb_coordinate, None);
    }

    #[test]
    fn active_team() {
        let g = Game::new(empty_team("home"), empty_team("away"), Rules::Bb2020);
        assert_eq!(g.active_team().id, "home");
        assert_eq!(g.inactive_team().id, "away");
    }

    #[test]
    fn serde_round_trip() {
        let g = Game::new(empty_team("home"), empty_team("away"), Rules::Bb2020);
        let json = serde_json::to_string(&g).unwrap();
        let back: Game = serde_json::from_str(&json).unwrap();
        assert_eq!(g.rules, back.rules);
        assert_eq!(g.turn_mode, back.turn_mode);
    }

    #[test]
    fn active_team_is_away_when_away_playing() {
        let mut g = Game::new(empty_team("home"), empty_team("away"), Rules::Bb2020);
        g.home_playing = false;
        assert_eq!(g.active_team().id, "away");
        assert_eq!(g.inactive_team().id, "home");
    }

    #[test]
    fn is_finished_true_when_status_finished() {
        let mut g = Game::new(empty_team("home"), empty_team("away"), Rules::Bb2020);
        g.status = GameStatus::Finished;
        assert!(g.is_finished());
    }

    #[test]
    fn is_home_team_identifies_correct_team() {
        let g = Game::new(empty_team("home"), empty_team("away"), Rules::Bb2020);
        assert!(g.is_home_team("home"));
        assert!(!g.is_home_team("away"));
    }

    #[test]
    fn turn_data_returns_home_data_when_home_playing() {
        let mut g = Game::new(empty_team("home"), empty_team("away"), Rules::Bb2020);
        g.turn_data_home.turn_nr = 3;
        g.turn_data_away.turn_nr = 7;
        assert_eq!(g.turn_data().turn_nr, 3);
    }

    #[test]
    fn turn_data_returns_away_data_when_away_playing() {
        let mut g = Game::new(empty_team("home"), empty_team("away"), Rules::Bb2020);
        g.home_playing = false;
        g.turn_data_home.turn_nr = 3;
        g.turn_data_away.turn_nr = 7;
        assert_eq!(g.turn_data().turn_nr, 7);
    }

    #[test]
    fn player_lookup_searches_both_teams() {
        use std::collections::HashSet;
        use crate::enums::{PlayerType, PlayerGender};
        use crate::model::player::Player;
        let mut home = empty_team("home");
        home.players.push(Player {
            id: "h1".into(), name: "HomePlayer".into(), nr: 1,
            position_id: "lineman".into(), player_type: PlayerType::Regular,
            gender: PlayerGender::Male, movement: 6, strength: 3, agility: 3,
            passing: 4, armour: 8, starting_skills: vec![], extra_skills: vec![],
            temporary_skills: vec![], used_skills: HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0,
            career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
});
        let mut away = empty_team("away");
        away.players.push(Player {
            id: "a1".into(), name: "AwayPlayer".into(), nr: 1,
            position_id: "lineman".into(), player_type: PlayerType::Regular,
            gender: PlayerGender::Male, movement: 6, strength: 3, agility: 3,
            passing: 4, armour: 8, starting_skills: vec![], extra_skills: vec![],
            temporary_skills: vec![], used_skills: HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0,
            career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
});
        let g = Game::new(home, away, Rules::Bb2020);
        assert_eq!(g.player("h1").map(|p| p.name.as_str()), Some("HomePlayer"));
        assert_eq!(g.player("a1").map(|p| p.name.as_str()), Some("AwayPlayer"));
        assert!(g.player("x99").is_none());
    }

    #[test]
    fn mark_skill_used_inserts_into_player_used_skills() {
        use std::collections::HashSet;
        use crate::enums::{PlayerType, PlayerGender, SkillId, Rules};
        use crate::model::player::Player;
        let mut home = empty_team("home");
        home.players.push(Player {
            id: "p1".into(), name: "P".into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
});
        let mut g = Game::new(home, empty_team("away"), Rules::Bb2020);
        assert!(!g.player("p1").unwrap().used_skills.contains(&SkillId::BlastIt));
        g.mark_skill_used("p1", SkillId::BlastIt);
        assert!(g.player("p1").unwrap().used_skills.contains(&SkillId::BlastIt));
    }

    #[test]
    fn mark_skill_used_unknown_player_is_noop() {
        let mut g = Game::new(empty_team("home"), empty_team("away"), Rules::Bb2020);
        // Should not panic
        g.mark_skill_used("nonexistent", crate::enums::SkillId::BlastIt);
    }

    /// Java `Game.setTurnMode`: the old mode moves into lastTurnMode; re-setting the current
    /// mode changes nothing; a null (unset) old mode leaves lastTurnMode alone.
    #[test]
    fn set_turn_mode_records_the_last_turn_mode() {
        let mut g = Game::new(empty_team("home"), empty_team("away"), Rules::Bb2025);
        g.turn_mode = TurnMode::Regular;
        g.last_turn_mode = None;
        g.set_turn_mode(TurnMode::Blitz);
        assert_eq!((g.turn_mode, g.last_turn_mode), (TurnMode::Blitz, Some(TurnMode::Regular)));
        g.set_turn_mode(TurnMode::Blitz);
        assert_eq!(g.last_turn_mode, Some(TurnMode::Regular));
        g.turn_mode_null = true;
        g.set_turn_mode(TurnMode::Kickoff);
        assert_eq!((g.turn_mode, g.last_turn_mode, g.turn_mode_null), (TurnMode::Kickoff, Some(TurnMode::Regular), false));
    }

    #[test]
    fn start_turn_clears_per_turn_state() {
        let mut g = Game::new(empty_team("home"), empty_team("away"), Rules::Bb2020);
        use crate::types::FieldCoordinate;
        g.pass_coordinate = Some(FieldCoordinate::new(5, 7));
        g.thrower_id = Some("p1".into());
        g.thrower_action = Some(crate::enums::PlayerAction::Pass);
        g.defender_id = Some("p2".into());
        g.defender_action = Some(crate::enums::PlayerAction::Blitz);
        g.waiting_for_opponent = true;
        g.timeout_possible = true;
        g.timeout_enforced = true;
        g.concession_possible = false;
        g.last_defender_id = Some("p3".into());
        g.turn_data_home.blitz_used = true;
        g.turn_data_away.foul_used = true;

        g.start_turn();

        assert!(g.pass_coordinate.is_none());
        assert!(g.thrower_id.is_none());
        assert!(g.thrower_action.is_none());
        assert!(g.defender_id.is_none());
        assert!(g.defender_action.is_none());
        assert!(!g.waiting_for_opponent);
        assert!(!g.timeout_possible);
        assert!(!g.timeout_enforced);
        assert!(g.concession_possible);
        assert!(g.last_defender_id.is_none());
        assert!(!g.turn_data_home.blitz_used);
        assert!(!g.turn_data_away.foul_used);
    }

    #[test]
    fn is_active_returns_false_with_no_active_cards() {
        let g = Game::new(empty_team("home"), empty_team("away"), Rules::Bb2016);
        assert!(!g.is_active(NamedProperties::FOUL_BREAKS_ARMOUR_WITHOUT_ROLL));
    }

    #[test]
    fn is_active_returns_true_when_blatant_foul_active_on_home() {
        let mut g = Game::new(empty_team("home"), empty_team("away"), Rules::Bb2016);
        g.turn_data_home.inducement_set.add_available_card("Blatant Foul");
        g.turn_data_home.inducement_set.activate_card("Blatant Foul");
        assert!(g.is_active(NamedProperties::FOUL_BREAKS_ARMOUR_WITHOUT_ROLL));
    }

    #[test]
    fn is_active_returns_true_when_blatant_foul_active_on_away() {
        let mut g = Game::new(empty_team("home"), empty_team("away"), Rules::Bb2016);
        g.turn_data_away.inducement_set.add_available_card("Blatant Foul");
        g.turn_data_away.inducement_set.activate_card("Blatant Foul");
        assert!(g.is_active(NamedProperties::FOUL_BREAKS_ARMOUR_WITHOUT_ROLL));
    }

    #[test]
    fn is_active_greased_shoes_sets_gfi_property() {
        let mut g = Game::new(empty_team("home"), empty_team("away"), Rules::Bb2016);
        g.turn_data_home.inducement_set.add_available_card("Greased Shoes");
        g.turn_data_home.inducement_set.activate_card("Greased Shoes");
        assert!(g.is_active(NamedProperties::SET_GFI_ROLL_TO_FIVE));
        assert!(!g.is_active(NamedProperties::FOUL_BREAKS_ARMOUR_WITHOUT_ROLL));
    }

    #[test]
    fn card_deactivated_is_no_longer_active() {
        let mut g = Game::new(empty_team("home"), empty_team("away"), Rules::Bb2016);
        g.turn_data_home.inducement_set.add_available_card("Blatant Foul");
        g.turn_data_home.inducement_set.activate_card("Blatant Foul");
        assert!(g.is_active(NamedProperties::FOUL_BREAKS_ARMOUR_WITHOUT_ROLL));
        g.turn_data_home.inducement_set.deactivate_card("Blatant Foul");
        assert!(!g.is_active(NamedProperties::FOUL_BREAKS_ARMOUR_WITHOUT_ROLL));
    }
}


/// Java's `java.util.Collections` shared shuffle Random, mirrored per game (seeded by the
/// driver and by ParityRunner identically). Mutex-wrapped so `&Game`-only paths (e.g. the
/// bb2020 serious-injury remap inside the roll mechanic) can draw from the shared stream,
/// while `Game` stays `Sync` for the ffb-server handlers; `Clone` clones the inner state.
#[derive(Debug, Default)]
pub struct CollectionsRng(std::sync::Mutex<crate::util::java_random::JavaRandom>);

impl CollectionsRng {
    pub fn new(rng: crate::util::java_random::JavaRandom) -> Self {
        Self(std::sync::Mutex::new(rng))
    }
    pub fn lock(&self) -> std::sync::MutexGuard<'_, crate::util::java_random::JavaRandom> {
        self.0.lock().unwrap()
    }
}

impl Clone for CollectionsRng {
    fn clone(&self) -> Self {
        Self(std::sync::Mutex::new(self.0.lock().unwrap().clone()))
    }
}
