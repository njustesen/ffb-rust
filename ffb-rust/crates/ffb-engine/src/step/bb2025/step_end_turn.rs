/// 1:1 translation of com.fumbbl.ffb.server.step.bb2025.StepEndTurn (BB2025).
///
/// Ends the current turn and drives the turn/half/game state machine:
/// - TurnMode skip guard (BLITZ/KICKOFF_RETURN/etc.) → publish END_TURN + NEXT_STEP
/// - Touchdown detection → score update, TurnMode → SETUP
/// - End-of-half detection (both teams at turn_nr >= 8)
/// - KICKOFF/REGULAR TurnMode transitions (home_playing flip, turn_nr++)
/// - start_turn: resets both TurnData for the next turn
///
/// Ported: argue the call / bribes / Star of the Show dialogs, secret-weapon bans, card and prayer
/// deactivation, drive re-roll removal, KO recovery and Sweltering Heat fainting, and the
/// Kickoff / Inducement / EndGame sequence pushes (see `execute_step`'s tail).
/// Server-only, not part of the engine: sounds, turn timers, the FUMBBL game update.
use std::collections::HashSet;
use crate::util::util_server_timer::{now_millis, UtilServerTimer};
use ffb_model::enums::{ApothecaryMode, Rules, TurnMode, Weather, PS_KNOCKED_OUT, PS_EXHAUSTED, PS_RESERVE, PS_SETUP_PREVENTED, PS_STANDING};
use ffb_model::events::GameEvent;
use ffb_model::inducement::usage::Usage;
use ffb_model::model::game::Game;
use ffb_model::report::mixed::report_turn_end::{ReportTurnEnd, KnockoutRecovery, HeatExhaustion};
use ffb_model::types::FIELD_WIDTH;
use ffb_model::util::rng::GameRng;
use ffb_model::util::util_box::UtilBox;
use crate::action::Action;
use crate::dice_interpreter::DiceInterpreter;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{SequenceStep, StepId, StepParameter};
use crate::util::util_server_game::UtilServerGame;

pub struct StepEndTurn {
    /// `GameEvent::TurnEnd` parked at `game.start_turn()` and attached at the step's exit.
    /// The event had no construction site anywhere in the engine, so the single most frequent
    /// transition in the game — a team's turn ending — reported nothing at all.
    pending_turn_end: Option<GameEvent>,
    /// Java: fTouchdown (Boolean tristate — None = unchecked)
    pub touchdown: Option<bool>,
    /// Java: fBribesChoiceHome
    pub bribes_choice_home: Option<bool>,
    /// Java: fBribesChoiceAway
    pub bribes_choice_away: Option<bool>,
    /// Java: fArgueTheCallChoiceHome
    pub argue_the_call_choice_home: Option<bool>,
    /// Java: fArgueTheCallChoiceAway
    pub argue_the_call_choice_away: Option<bool>,
    /// Java: useStarOfTheShow
    pub use_star_of_the_show: Option<bool>,
    /// Java: fNextSequencePushed
    pub next_sequence_pushed: bool,
    /// Java: fRemoveUsedSecretWeapons
    pub remove_used_secret_weapons: bool,
    /// Java: fNewHalf
    pub new_half: bool,
    /// Java: fEndGame
    pub end_game: bool,
    /// Java: fWithinSecretWeaponHandling
    pub within_secret_weapon_handling: bool,
    /// Java: turnNr (captured at step start for send-to-box reason)
    pub turn_nr: i32,
    /// Java: half (captured at step start)
    pub half: i32,
    /// Java: playerIdsNaturalOnes
    pub player_ids_natural_ones: Vec<String>,
    /// Java: playerIdsFailedBribes
    pub player_ids_failed_bribes: HashSet<String>,
    /// Java: playerIdsArgued
    pub player_ids_argued: HashSet<String>,
    /// Guards the KO-recovery/fainting block against running twice — bb2016 runs it BEFORE the
    /// Secret Weapon send-off, bb2025 after.
    pub ko_recovery_done: bool,
    /// Java: touchdownPlayerId
    pub touchdown_player_id: Option<String>,
    /// Java: isHomeTurnEnding = game.isHomePlaying() — captured before home_playing is flipped.
    pub is_home_turn_ending: Option<bool>,
    /// BB2016 starts the new half BEFORE `ReportTurnEnd` (bb2016 StepEndTurn:320 then :352), so
    /// its `startHalf` report precedes the turn end and the Secret Weapon ban. Set when that early
    /// start ran, so the later half-transition block does not start the half a second time.
    half_started_early: bool,
    /// The StateMechanic events of that early start, attached when the step leaves.
    early_half_events: Vec<GameEvent>,
    /// The team whose coach the open secret-weapon dialog asks (Java reads the command's sender).
    dialog_team_home: Option<bool>,
    /// The prompt of the dialog this step waits on.
    prompt: Option<ffb_model::prompts::AgentPrompt>,
    /// Java reportSecretWeaponsUsed runs once, inside the `!fNextSequencePushed` block.
    secret_weapons_reported: bool,
}

impl StepEndTurn {
    pub fn new() -> Self {
        Self {
            pending_turn_end: None,
            touchdown: None,
            bribes_choice_home: None,
            bribes_choice_away: None,
            argue_the_call_choice_home: None,
            argue_the_call_choice_away: None,
            use_star_of_the_show: None,
            next_sequence_pushed: false,
            remove_used_secret_weapons: false,
            new_half: false,
            end_game: false,
            within_secret_weapon_handling: false,
            turn_nr: 0,
            half: 0,
            player_ids_natural_ones: Vec::new(),
            player_ids_failed_bribes: HashSet::new(),
            player_ids_argued: HashSet::new(),
            ko_recovery_done: false,
            touchdown_player_id: None,
            is_home_turn_ending: None,
            half_started_early: false,
            early_half_events: Vec::new(),
            dialog_team_home: None,
            prompt: None,
            secret_weapons_reported: false,
        }
    }

    /// Java: UtilServerSteps.checkTouchdown — ball in play, not moving, carrier not
    /// prone/stunned, ball is in the correct end zone for the carrier's team.
    fn check_touchdown(game: &Game) -> bool {
        if !game.field_model.ball_in_play || game.field_model.ball_moving {
            return false;
        }
        let ball_coord = match game.field_model.ball_coordinate {
            Some(c) => c,
            None => return false,
        };
        let carrier_id = match game.field_model.player_at(ball_coord) {
            Some(id) => id.clone(),
            None => return false,
        };
        let carrier_state = match game.field_model.player_state(&carrier_id) {
            Some(s) => s,
            None => return false,
        };
        if carrier_state.is_prone_or_stunned() {
            return false;
        }
        let home_has_carrier = game.team_home.player(&carrier_id).is_some();
        if home_has_carrier {
            ball_coord.x == FIELD_WIDTH - 1  // FieldCoordinateBounds.ENDZONE_AWAY
        } else {
            ball_coord.x == 0               // FieldCoordinateBounds.ENDZONE_HOME
        }
    }

    /// Java: UtilServerSteps.checkEndOfHalf — both teams have used all 8 turns.
    fn check_end_of_half(game: &Game) -> bool {
        game.turn_data_home.turn_nr >= 8 && game.turn_data_away.turn_nr >= 8
    }

    /// Java: reportSecretWeaponsUsed(415) → argueTheCall AWAY(422) then HOME(437) → removeUsedSecretWeapons(471).
    /// The end-of-drive Secret Weapon send-off. A played Secret Weapon (getsSentOffAtEndOfDrive, marked by
    /// `mark_played_and_secret_weapons`) is sent off UNLESS its coach argues the call successfully. The parity
    /// harness (ParityRunner ARGUE_THE_CALL) ALWAYS argues the first eligible player per team, looping until
    /// none remain — AWAY team first, then HOME. Each argue rolls one `rollArgueTheCall` d6: success (6) keeps
    /// the player, 1 bans the coach (no more argues for that team), otherwise the player is banned. These argue
    /// dice enter the shared stream BEFORE the half-2 kickoff dice (dwarf seed 1: pos53 away=fail, pos54 home=success).
    /// Java StepEndTurn.reportSecretWeaponsUsed — Phase A of the Secret Weapon send-off. Runs at
    /// EVERY drive end (fNewHalf || fTouchdown), INCLUDING the end of the game — Java gates only the
    /// argue/remove phases by `!fEndGame`, never this ban roll. Each played Stunty-Leeg secret weapon
    /// (skill int value > 0) rolls 2d6 and its has_used_secret_weapon flag is set to `banned`
    /// (total >= penalty). Because it consumes dice even at game end, skipping it there desynced the
    /// shared stream from the end-of-game KO-recovery / MVP rolls (goblin seed 2 step 250: both teams'
    /// Bombardiers rolled in Java but not Rust). Java iterates game.getPlayers() = home then away.
    /// Java `StepEndTurn`: the end-of-drive KO-recovery / Sweltering-Heat fainting block
    /// (`recoverKnockout` + `heatExhaust`, bb2025 via `getFaintingCount`).
    ///
    /// **The ORDER of this block relative to the Secret Weapon send-off is edition-specific**, and
    /// both consume game rng:
    ///   bb2016 `StepEndTurn`: `recoverKnockout` (line 281) runs BEFORE
    ///     `reportSecretWeaponsUsed` (364) / `askForArgueTheCall` (387, 395) /
    ///     `removeUsedSecretWeapons` (404).
    ///   bb2025 `StepEndTurn`: `reportSecretWeaponsUsed` (415) / argue (427, 442) /
    ///     `removeUsedSecretWeapons` (471) run FIRST, then the KO recovery via
    ///     `getFaintingCount` (478 → 597).
    /// So the two editions roll these dice in OPPOSITE order. Extracted into a method so the
    /// caller can place it on either side of the send-off (dwarf bb2016 seed 5 step 128: the
    /// three halftime dice are 4, 6, 3 — Java spends 4 on the KO recovery (recovers) then 6/3
    /// on the away/home argues; the bb2025 order spent 4/6 on the argues and 3 on the KO
    /// recovery, so the KO'd player stayed down and the wrong team's Deathroller was banned).
    /// 1:1 port of Java `StepEndTurn.removeReRollsLastingForDrive(boolean)` (`:634-668`).
    ///
    /// Brilliant Coaching, Pump Up The Crowd and Show Star each grant a re-roll that lasts ONE
    /// DRIVE. Java grants them into the main pool AND records them in a per-source one-drive
    /// counter, then subtracts the sum back out of the pool here, at end of drive.
    ///
    /// Rust granted Brilliant Coaching straight into `turn_data.rerolls` and left the mirrored
    /// `rerolls_brilliant_coaching_one_drive` field permanently 0, so the re-roll NEVER EXPIRED —
    /// the team kept it for the rest of the half. Invisible until re-roll counts entered the state
    /// hash (human bb2025 seeds 1/6/10: Java `r3,3` at the final whistle, Rust `r3,4`).
    ///
    /// The `!new_half || half > 1` guard is Java's: on the transition INTO half 1 the pool was just
    /// refilled from the team sheet, so there is nothing to subtract.
    fn remove_rerolls_lasting_for_drive(game: &mut Game, home_team: bool, new_half: bool) {
        let half = game.half;
        let turn_data = if home_team { &mut game.turn_data_home } else { &mut game.turn_data_away };

        let brilliant_coaching = turn_data.rerolls_brilliant_coaching_one_drive;
        let pump_up_the_crowd = turn_data.rerolls_pump_up_the_crowd_one_drive;
        let show_star = turn_data.reroll_show_star_one_drive;
        let sum = brilliant_coaching + pump_up_the_crowd + show_star;
        if sum <= 0 {
            return;
        }
        // Java reports each lost source separately, in this order, as it zeroes the counter.
        let team_id = Some(if home_team { game.team_home.id.clone() } else { game.team_away.id.clone() });
        let turn_data = if home_team { &mut game.turn_data_home } else { &mut game.turn_data_away };
        turn_data.rerolls_brilliant_coaching_one_drive = 0;
        turn_data.rerolls_pump_up_the_crowd_one_drive = 0;
        turn_data.reroll_show_star_one_drive = 0;
        if !new_half || half > 1 {
            turn_data.rerolls = (turn_data.rerolls - sum).max(0);
        }
        if brilliant_coaching > 0 {
            game.report_list.add(ffb_model::report::mixed::report_brilliant_coaching_re_rolls_lost::ReportBrilliantCoachingReRollsLost::new(team_id.clone(), brilliant_coaching));
        }
        if pump_up_the_crowd > 0 {
            game.report_list.add(ffb_model::report::mixed::report_pump_up_the_crowd_re_rolls_lost::ReportPumpUpTheCrowdReRollsLost::new(team_id.clone(), pump_up_the_crowd));
        }
        if show_star > 0 {
            game.report_list.add(ffb_model::report::mixed::report_show_star_re_rolls_lost::ReportShowStarReRollsLost::new(team_id, show_star));
        }
    }

    fn recover_knockouts_and_fainting(&mut self, game: &mut Game, rng: &mut GameRng, touchdown: bool) {
        let mut ko_recoveries: Vec<KnockoutRecovery> = Vec::new();
        let mut heat_exhaustions: Vec<HeatExhaustion> = Vec::new();
        let mut fainting_count: i32 = 0;
        let mut unzapped_players: Vec<serde_json::Value> = Vec::new();
        // Java: getFaintingCount / heatExhaustions / KO recovery — only on new half or touchdown
        if self.new_half || touchdown {
            // BB2016 and BB2020+ resolve Sweltering-Heat fainting DIFFERENTLY. BB2016
            // (bb2016.StepEndTurn) rolls, PER on-pitch player, one rollKnockoutRecovery d6 and
            // faints (EXHAUSTED) on isExhausted(roll) — interleaved with KO recovery in the same
            // game.getPlayers() loop. BB2020+ (mixed/bb2025) instead roll a single d3 fainting
            // COUNT and pick that many random on-pitch players per team. Rust shared this step
            // (make_step routes EndTurn to bb2025's, make_step_for(bb2016) doesn't override) and
            // applied the BB2020+ d3-count model to bb2016 too — so a bb2016 Sweltering-Heat drive
            // end rolled a d3 where Java rolled one d6 per on-pitch player, missing ~1 die per
            // on-pitch player (amazon bb2016 seed20: half-2 kickoff, Java rolled 22 heatExhaust
            // d6s, Rust rolled 0 via the d3 path → 17-die desync at the transition). Edition-gate:
            // bb2016 → per-player heatExhaust; bb2020+ → the d3-count block, unchanged.
            let sweltering = game.field_model.weather == Weather::SwelteringHeat;
            let all_player_ids: Vec<String> = game.team_home.players.iter()
                .chain(game.team_away.players.iter())
                .map(|p| p.id.clone())
                .collect();
            for player_id in &all_player_ids {
                // Java StepEndTurn getFaintingCount (bb2025 :592-599; bb2020 :571-578; bb2016
                // :270-277): a ZappedPlayer gets its original player back first (the server sends
                // serverUnzapPlayer from the zapped flag) and goes into the report's unzap array.
                if game.unzap_player(player_id) {
                    unzapped_players.push(unzapped_player_json(game, player_id));
                }
                let player_state = match game.field_model.player_state(player_id) {
                    Some(s) => s,
                    None => continue,
                };
                // Java captures playerCoordinate BEFORE KO recovery (recover→box); a player that
                // is not on-pitch here never rolls heatExhaust.
                let on_pitch_before = game.field_model.player_coordinate(player_id)
                    .map(|c| !c.is_box_coordinate())
                    .unwrap_or(false);
                let base = player_state.base();
                if base == PS_KNOCKED_OUT {
                    let is_home = game.team_home.has_player(player_id);
                    let bloodweiser_keg = if is_home {
                        game.turn_data_home.inducement_set.value(Usage::KNOCKOUT_RECOVERY)
                    } else {
                        game.turn_data_away.inducement_set.value(Usage::KNOCKOUT_RECOVERY)
                    };
                    // Java: `reRollKOsInducement = <team's InducementSet>.forUsage(REROLL_ONES_ON_KOS)`
                    // (Bugman's XXXXXX, granted in StepBuyInducements / StepBuyCardsAndInducements
                    // leaveStep when the team has a canReRollOnesOnKORecovery player), then
                    // `recoverKnockout(player, reRollKOsInducement, playerRecoveries)`: a natural 1
                    // with the inducement adds an entry whose reason is the inducement's
                    // description and recurses ONCE with a null inducement. The player recovers
                    // when ANY entry recovers. Java mixed/bb2025 StepEndTurn.recoverKnockout.
                    //
                    // From BUGMANS_KO_RECOVERY_MODIFIER (upstream f25ace7e0, 0909 StepEndTurn
                    // .recoverKnockout): no re-roll of ones; `bugmansXXXXXXValue =
                    // inducementSet.value(ADD_TO_KO_RECOVERY)` is added to the keg value for
                    // isRecoveringFromKnockout and recorded in the KnockoutRecovery.
                    let bugmans_on = game.server_revision.is_on(
                        ffb_model::model::server_revision::sw::BUGMANS_KO_RECOVERY_MODIFIER);
                    let (re_roll_kos, bugmans_value) = {
                        let set = if is_home { &game.turn_data_home.inducement_set } else { &game.turn_data_away.inducement_set };
                        if bugmans_on {
                            (false, set.value(Usage::ADD_TO_KO_RECOVERY))
                        } else {
                            (set.for_usage(Usage::REROLL_ONES_ON_KOS).is_some(), 0)
                        }
                    };
                    let mut any_recovering = false;
                    let mut offer_re_roll = re_roll_kos;
                    loop {
                        let roll = rng.d6();
                        let recovered = DiceInterpreter::is_recovering_from_knockout(roll, bloodweiser_keg + bugmans_value);
                        let will_be_re_rolled = roll == 1 && offer_re_roll;
                        let mut entry = KnockoutRecovery::with_roll(player_id.clone(), recovered, roll, bloodweiser_keg);
                        if bugmans_on {
                            entry.bugmans_xxxxxx_modifier = Some(bugmans_value);
                        }
                        if will_be_re_rolled {
                            // Java: reRollKOsInducement.getDescription() (bb2020/bb2025
                            // InducementCollection: "Bugman's XXXXXX").
                            entry.re_roll_reason = Some("Bugman's XXXXXX".to_string());
                        }
                        ko_recoveries.push(entry);
                        any_recovering |= recovered;
                        if !will_be_re_rolled { break; }
                        offer_re_roll = false;
                    }
                    if any_recovering {
                        game.field_model.set_player_state(player_id, player_state.change_base(PS_RESERVE));
                        // Java (all editions): UtilBox.putPlayerIntoBox(game, player) right away --
                        // the reserve box fills in call order, so a recovered KO takes its slot
                        // before putAllPlayersIntoBox boxes the pitch players.
                        UtilBox::put_player_into_box(game, player_id);
                    }
                }
                // Java mixed/bb2025: `EXHAUSTED || SETUP_PREVENTED` -> RESERVE (a Keen Player kept
                // off the pitch by UtilServerGame.prepareForSetup is available again; the next
                // prepareForSetup decides anew). bb2016/StepEndTurn:290 resets EXHAUSTED only.
                if base == PS_EXHAUSTED || base == PS_SETUP_PREVENTED {
                    game.field_model.set_player_state(player_id, player_state.change_base(PS_RESERVE));
                }
                // BB2016: per on-pitch player, roll one rollKnockoutRecovery d6 → faint on
                // isExhausted (Java bb2016.StepEndTurn heatExhaust). Interleaved here to match the
                // Java per-player loop order exactly.
            }
            // BB2020+ (mixed/bb2025): AFTER KO recovery, roll ONE d3 fainting COUNT and pick that
            // many random on-pitch players per team (one rollDice(onPitch.size()) per faint, the
            // list shrinking as each is removed). NOT used for bb2016 (handled per-player above).
            if sweltering {
                fainting_count = rng.d3();
                for is_home in [true, false] {
                    let team = if is_home { &game.team_home } else { &game.team_away };
                    let mut on_pitch: Vec<String> = team.players.iter()
                        .filter(|p| game.field_model.player_coordinate(&p.id)
                            .map(|c| !c.is_box_coordinate())
                            .unwrap_or(false))
                        .map(|p| p.id.clone())
                        .collect();
                    let mut i = 0;
                    while i < fainting_count && !on_pitch.is_empty() {
                        let idx = rng.range(on_pitch.len());
                        let pid = on_pitch.remove(idx);
                        if let Some(cur) = game.field_model.player_state(&pid) {
                            game.field_model.set_player_state(&pid, cur.change_base(PS_EXHAUSTED));
                        }
                        UtilBox::put_player_into_box(game, &pid);
                        heat_exhaustions.push(HeatExhaustion::new(pid, 0));
                        i += 1;
                    }
                }
            }
            UtilBox::put_all_players_into_box(game);
        }
        // Java StepEndTurn:495 adds `ReportTurnEnd` on EVERY turn end, outside the
        // newHalf/touchdown gate — `getFaintingCount` merely leaves the arrays empty when the gate
        // is closed. Rust added it only inside the gate, so ~34 of Java's turnEnd reports per game
        // were missing from the stream (H.50).
        // Java: `touchdownPlayerId` — set when the touchdown check found the scorer.
        let td_player_id = if touchdown { self.touchdown_player_id.clone() } else { None };
        // Java has a BB2016 ReportTurnEnd whose `toJsonValue` stops at UNZAP_ARRAY, and a mixed
        // one that also writes HEAT_ROLL. This shared step serves all three editions (the driver
        // deliberately does NOT reroute EndTurn -- see the bb2020 kickoff lesson at
        // driver.rs:393), so gate the ONE differing thing here rather than the whole step:
        // bb2016 games were writing a `heatRoll` key Java never emits, on the single
        // highest-volume report in the sweep (1.14M turnEnds).
        game.report_list.add(ReportTurnEnd::new(
            td_player_id,
            ko_recoveries,
            heat_exhaustions,
            unzapped_players,
            fainting_count,
        ));
    }

    fn report_secret_weapons_used(&mut self, game: &mut Game, rng: &mut GameRng) {
        use ffb_model::model::property::named_properties::NamedProperties;

        // A standard secret weapon (penalty 0, e.g. the dwarf Deathroller) is auto-banned with no die
        // (flag left set); a Stunty-Leeg secret weapon (penalty > 0) rolls 2d6 and is banned on total >= penalty.
        // Java: `ReportSecretWeaponBan reportBan = new ReportSecretWeaponBan(); ... reportBan.add(pid,
        // total, banned)` per used weapon, added when non-empty (all three editions). Rust never
        // wrote it (report diff, goblin bb2020; H.50).
        let mut report_ban = ffb_model::report::report_secret_weapon_ban::ReportSecretWeaponBan::new();
        for is_home in [true, false] {
            let ids: Vec<String> = {
                let t = if is_home { &game.team_home } else { &game.team_away };
                t.players.iter().map(|p| p.id.clone()).collect()
            };
            for pid in ids {
                if !game.game_result.team_result_mut(is_home).player_result_mut(&pid).has_used_secret_weapon {
                    continue;
                }
                let (has_skill, penalty) = game.player(&pid)
                    .map(|p| (
                        p.has_skill_property(NamedProperties::GETS_SENT_OFF_AT_END_OF_DRIVE),
                        p.get_skill_int_value(NamedProperties::GETS_SENT_OFF_AT_END_OF_DRIVE),
                    ))
                    .unwrap_or((false, 0));
                if has_skill && penalty > 0 {
                    let total = rng.d6() + rng.d6();
                    let banned = total >= penalty;
                    report_ban.add(pid.clone(), total, banned);
                    game.game_result.team_result_mut(is_home).player_result_mut(&pid).has_used_secret_weapon = banned;
                } else if has_skill {
                    // Java: `reportBan.add(player.getId(), 0, true)` — the lrb6 auto-ban.
                    report_ban.add(pid.clone(), 0, true);
                }
            }
        }
        if !report_ban.player_ids.is_empty() {
            game.report_list.add(report_ban);
        }
    }

    /// Java StepEndTurn argueTheCall (AWAY then HOME) + removeUsedSecretWeapons — Phases B & C of the
    /// Secret Weapon send-off. The caller runs this only when NOT end-of-game (Java's `!fEndGame` guard
    /// on askForArgueTheCall / removeUsedSecretWeapons): a Secret Weapon is physically banned at a
    /// drive end that is not the end of the game, but the final half ending keeps it on the pitch.
    /// Java gates argueTheCall/removeUsedSecretWeapons by `!fEndGame`. The end of the GAME is the
    /// FINAL half ending — by whistle or by a turn-8 touchdown — never a half-1 drive end. The
    /// old approximation `touchdown && both turn_nr >= 8` ignored the half, so a touchdown that
    /// ended HALF 1 on turn 8 skipped the halftime argue entirely: Java argued the away Zzharg
    /// (roll 4, failed, banned for half 2) while Rust kept and FIELDED him (chaos_dwarf bb2025
    /// seeds 9/24/41 @0 — all three ended half 1 with a turn-8 touchdown).
    /// Java `fEndGame` (:369-381): a new half after half 2 ends the game -- except when OVERTIME is
    /// on and the score is tied (`overtime_tie`): then overtime kicks off and the used secret
    /// weapons are removed (human_sk bb2025 overtime gate: Rust kept a played Secret Weapon star on
    /// the pitch into overtime).
    fn is_end_of_game(new_half: bool, touchdown: bool, half: i32, home_turn: i32, away_turn: i32, overtime_tie: bool) -> bool {
        half > 1 && (new_half || (touchdown && home_turn >= 8 && away_turn >= 8))
            && !(half == 2 && overtime_tie)
    }

    fn team_id_of(game: &Game, is_home: bool) -> String {
        if is_home { game.team_home.id.clone() } else { game.team_away.id.clone() }
    }

    fn turn_data_of(game: &mut Game, is_home: bool) -> &mut ffb_model::model::turn_data::TurnData {
        if is_home { &mut game.turn_data_home } else { &mut game.turn_data_away }
    }

    /// Java `getPlayerIds(team, game)`: the team's players that used a secret weapon and are not
    /// out of play. EDITION-SPECIFIC:
    ///   bb2020/bb2025: `!PlayerState.REMOVED_FROM_PLAY.contains(base)`, and an unused I'll be
    ///     back! (`ignoreFirstSecretWeaponSentOff`) is spent here instead (flag cleared, skill
    ///     marked used, ReportSkillUse IGNORE_SENT_OFF) -- for the whole team, before any roll.
    ///   bb2016: `base != BANNED` only (a CASUALTY secret weapon is still argued for and banned;
    ///     dwarf seed 3 step 155), no I'll be back! clause.
    fn secret_weapon_player_ids(game: &mut Game, is_home: bool) -> Vec<String> {
        use ffb_model::enums::PS_BANNED;
        use ffb_model::model::property::named_properties::NamedProperties;
        let ids: Vec<String> = {
            let t = if is_home { &game.team_home } else { &game.team_away };
            t.players.iter().map(|p| p.id.clone()).collect()
        };
        let mut out = Vec::new();
        for pid in ids {
            if !game.game_result.team_result_mut(is_home).player_result_mut(&pid).has_used_secret_weapon {
                continue;
            }
            let removed = game.field_model.player_state(&pid)
                .map(|s| s.is_casualty() || s.base() == PS_BANNED)
                .unwrap_or(true);
            if removed {
                continue;
            }
            let ignore_skill = {
                game.player(&pid).and_then(|p| p.all_skill_ids().find(|sk|
                    sk.properties().contains(&NamedProperties::IGNORE_FIRST_SECRET_WEAPON_SENT_OFF)
                        && !p.used_skills.contains(sk)))
            };
            if let Some(sk) = ignore_skill {
                game.game_result.team_result_mut(is_home).player_result_mut(&pid).has_used_secret_weapon = false;
                if let Some(p) = game.player_mut(&pid) { p.used_skills.insert(sk); }
                game.report_list.add(ffb_model::report::report_skill_use::ReportSkillUse::new(
                    Some(pid.clone()), sk, true, ffb_model::model::skill_use::SkillUse::IGNORE_SENT_OFF));
            } else {
                out.push(pid);
            }
        }
        out
    }

    /// Java `playersForArgue` (bb2020/bb2025: minus the already argued; bb2016 has no such set).
    fn players_for_argue(&self, game: &mut Game, is_home: bool) -> Vec<String> {
        let mut ids = Self::secret_weapon_player_ids(game, is_home);
        ids.retain(|id| !self.player_ids_argued.contains(id));
        ids
    }

    /// Java `playersForBribe`: minus the players whose bribe failed (ONLY_ONE_BRIBE_PER_SEND_OFF).
    fn players_for_bribe(&self, game: &mut Game, is_home: bool) -> Vec<String> {
        let mut ids = Self::secret_weapon_player_ids(game, is_home);
        ids.retain(|id| !self.player_ids_failed_bribes.contains(id));
        ids
    }

    /// Java `askForArgueTheCall(team, ...)`: DialogArgueTheCallParameter(team, stayOnPitch=false,
    /// friendsWithTheRef, biasedRefs) over the team's secret weapons, unless the option is off,
    /// none is left or the coach is banned. The team's coach names the players to argue for.
    fn ask_for_argue_the_call(&mut self, game: &mut Game, is_home: bool) -> bool {
        use ffb_model::option::{game_option_id, util_game_option::is_option_enabled};
        if !is_option_enabled(game, game_option_id::ARGUE_THE_CALL) {
            return false;
        }
        let player_ids = self.players_for_argue(game, is_home);
        if player_ids.is_empty() || Self::turn_data_of(game, is_home).coach_banned {
            return false;
        }
        let team_id = Self::team_id_of(game, is_home);
        let friends = game.prayer_state.is_friends_with_ref(&team_id);
        let biased_refs = Self::turn_data_of(game, is_home).inducement_set.value(Usage::ADD_TO_ARGUE_ROLL);
        let stop_timer = game.home_playing != is_home;
        crate::util::util_server_dialog::UtilServerDialog::show_dialog(game,
            ffb_model::dialog::dialog_parameter_factory::DialogParameter::ArgueTheCall(
                ffb_model::dialog::dialog_argue_the_call_parameter::DialogArgueTheCallParameter {
                    team_id: Some(team_id.clone()),
                    player_ids: player_ids.clone(),
                    stay_on_pitch: false,
                    friends_with_the_ref: friends,
                    biased_refs,
                }), stop_timer);
        self.dialog_team_home = Some(is_home);
        self.prompt = Some(ffb_model::prompts::AgentPrompt::ArgueTheCall { team_id, player_ids });
        true
    }

    /// Java `askForSecretWeaponBribes(team)`: DialogBribesParameter(team, usesLeft, players) when the
    /// team holds an AVOID_BAN inducement with a use left.
    fn ask_for_secret_weapon_bribes(&mut self, game: &mut Game, is_home: bool) -> bool {
        let player_ids = self.players_for_bribe(game, is_home);
        if player_ids.is_empty() {
            return false;
        }
        let set = &Self::turn_data_of(game, is_home).inducement_set;
        let Some(bribes) = set.for_usage(Usage::AVOID_BAN).and_then(|t| set.get(t)) else { return false };
        let uses_left = bribes.get_uses_left();
        if uses_left <= 0 {
            return false;
        }
        let team_id = Self::team_id_of(game, is_home);
        let mut dialog = ffb_model::dialog::dialog_bribes_parameter::DialogBribesParameter::new_with(team_id.clone(), uses_left);
        dialog.player_ids = player_ids.clone();
        let stop_timer = game.home_playing != is_home;
        crate::util::util_server_dialog::UtilServerDialog::show_dialog(game,
            ffb_model::dialog::dialog_parameter_factory::DialogParameter::Bribes(dialog), stop_timer);
        self.dialog_team_home = Some(is_home);
        self.prompt = Some(ffb_model::prompts::AgentPrompt::Bribes {
            team_id,
            inducement_type: bribes.type_id.clone(),
            player_ids,
            max_nr_of_bribes: uses_left,
        });
        true
    }

    fn set_argue_choice(&mut self, is_home: bool, choice: bool) {
        if is_home { self.argue_the_call_choice_home = Some(choice); } else { self.argue_the_call_choice_away = Some(choice); }
    }

    fn set_bribes_choice(&mut self, is_home: bool, choice: bool) {
        if is_home { self.bribes_choice_home = Some(choice); } else { self.bribes_choice_away = Some(choice); }
    }

    /// Java `argueTheCall(team, playerIds, friendsWithTheRef)` -- the CLIENT_ARGUE_THE_CALL answer.
    /// bb2020/bb2025 track the argued players (the dialog comes back until none is left), roll on
    /// the MODIFIED roll's coach ban, and re-roll a natural 1 with Bribery and Corruption; bb2016
    /// answers once per team, rolls the plain die and writes its own report class.
    fn argue_the_call(&mut self, game: &mut Game, rng: &mut GameRng, is_home: bool, player_ids: &[String]) {
        use ffb_model::report::mixed::report_argue_the_call_roll::ReportArgueTheCallRoll;
        let provided = !player_ids.is_empty();
        self.player_ids_argued.extend(player_ids.iter().cloned());
        if self.players_for_argue(game, is_home).is_empty() || !provided {
            self.set_argue_choice(is_home, provided);
        }
        if !provided {
            return;
        }
        let team_id = Self::team_id_of(game, is_home);
        let friends = game.prayer_state.is_friends_with_ref(&team_id);
        let bribery: Option<String> = Self::turn_data_of(game, is_home).inducement_set
            .for_usage(Usage::REROLL_ARGUE).map(str::to_owned);
        for pid in player_ids {
            let on_team = if is_home { game.team_home.has_player(pid) } else { game.team_away.has_player(pid) };
            if !on_team || Self::turn_data_of(game, is_home).coach_banned {
                continue;
            }
            let roll = rng.d6();
            let mut modified = if friends && roll > 1 { roll + 1 } else { roll };
            let biased_ref_bonus = Self::turn_data_of(game, is_home).inducement_set.value(Usage::ADD_TO_ARGUE_ROLL);
            modified += biased_ref_bonus;
            let successful = DiceInterpreter::is_argue_the_call_successful(modified);
            // §U1.5 ARGUE_THE_CALL_NATURAL_BAN (upstream 5f95b1d62, master 11-18; head
            // StepEndTurn.java:817 `isCoachBanned(roll)`): the ban reads the natural roll, so a
            // Biased Referee no longer saves a natural 1. 3.2.0 :821 `isCoachBanned(modifiedRoll)`.
            let coach_banned = if game.server_revision.is_on(ffb_model::model::server_revision::sw::ARGUE_THE_CALL_NATURAL_BAN) {
                DiceInterpreter::is_coach_banned(roll)
            } else {
                DiceInterpreter::is_coach_banned(modified)
            };
            game.report_list.add(ReportArgueTheCallRoll::new(
                Some(pid.clone()), successful, coach_banned, roll, false, friends, biased_ref_bonus));
            if successful {
                game.game_result.team_result_mut(is_home).player_result_mut(pid).has_used_secret_weapon = false;
            }
            let can_be_re_rolled = roll == 1
                && bribery.as_deref().is_some_and(|t| Self::turn_data_of(game, is_home).inducement_set.has_uses_left(t));
            if can_be_re_rolled && coach_banned {
                // (dwarf seed 2 i=155: a natural 1 re-rolled to a 6 keeps the Deathroller.)
                self.re_roll_argue(game, rng, is_home, pid, bribery.as_deref().unwrap());
            } else if coach_banned {
                Self::turn_data_of(game, is_home).coach_banned = true;
                // bb2020 only: `removeUsedSecretWeapon(game, player)` right here -- the banned
                // player takes his box slot before the later removeUsedSecretWeapons loop.
            } else if can_be_re_rolled {
                self.player_ids_natural_ones.push(pid.clone());
            }
        }
    }

    /// Java `reRollArgue`: one Bribery-and-Corruption use, ReportBriberyAndCorruptionReRoll(USED),
    /// then the player is argued for again.
    fn re_roll_argue(&mut self, game: &mut Game, rng: &mut GameRng, is_home: bool, player_id: &str, bribery: &str) {
        Self::turn_data_of(game, is_home).inducement_set.use_one_of(bribery);
        let team_id = Self::team_id_of(game, is_home);
        game.report_list.add(
            ffb_model::report::mixed::report_bribery_and_corruption_re_roll::ReportBriberyAndCorruptionReRoll::new(
                Some(team_id), "USED".into()));
        self.argue_the_call(game, rng, is_home, &[player_id.to_string()]);
    }

    /// Java `reRollArgueFailures`: natural 1s a biased referee kept from banning the coach may be
    /// re-rolled with Bribery and Corruption -- one player: DialogBriberyAndCorruptionParameter
    /// (or at once when the roll was not modified), several: a BRIBERY_AND_CORRUPTION player choice.
    fn re_roll_argue_failures(&mut self, game: &mut Game, rng: &mut GameRng) -> bool {
        let Some(player_id) = self.player_ids_natural_ones.first().cloned() else { return false };
        let is_home = game.team_home.has_player(&player_id);
        let team_id = Self::team_id_of(game, is_home);
        let set = &Self::turn_data_of(game, is_home).inducement_set;
        let bribery = set.for_usage(Usage::REROLL_ARGUE).map(str::to_owned);
        let roll_was_modified = set.for_usage(Usage::ADD_TO_ARGUE_ROLL).is_some();
        if self.player_ids_natural_ones.len() == 1 {
            if roll_was_modified {
                crate::util::util_server_dialog::UtilServerDialog::show_dialog(game,
                    ffb_model::dialog::dialog_parameter_factory::DialogParameter::BriberyAndCorruption(
                        ffb_model::dialog::dialog_bribery_and_corruption_parameter::DialogBriberyAndCorruptionParameter {
                            team_id: Some(team_id.clone()),
                        }), false);
                self.dialog_team_home = Some(is_home);
                self.prompt = Some(ffb_model::prompts::AgentPrompt::BriberyAndCorruption { team_id });
                return true;
            }
            if let Some(t) = bribery {
                self.re_roll_argue(game, rng, is_home, &player_id, &t);
            }
            self.player_ids_natural_ones.clear();
            return false;
        }
        let players = std::mem::take(&mut self.player_ids_natural_ones);
        crate::util::util_server_dialog::UtilServerDialog::show_dialog(game,
            ffb_model::dialog::dialog_parameter_factory::DialogParameter::PlayerChoice(
                ffb_model::dialog::dialog_player_choice_parameter::DialogPlayerChoiceParameter {
                    team_id: Some(team_id),
                    player_choice_mode: Some(ffb_model::model::player_choice_mode::PlayerChoiceMode::BRIBERY_AND_CORRUPTION.get_name().to_string()),
                    player_ids: players.clone(),
                    descriptions: Vec::new(),
                    max_selects: 1,
                    min_selects: if roll_was_modified { 0 } else { 1 },
                }), false);
        self.dialog_team_home = Some(is_home);
        self.prompt = Some(ffb_model::prompts::AgentPrompt::PlayerChoice {
            eligible_players: players,
            reason: "BRIBERY_AND_CORRUPTION".into(),
            descriptions: Vec::new(),
        });
        true
    }

    /// The B&C natural-one answer (CLIENT_USE_RE_ROLL / CLIENT_PLAYER_CHOICE): re-roll the argue
    /// for `player_id` when the team still has a Bribery-and-Corruption use.
    fn answer_natural_one(&mut self, game: &mut Game, rng: &mut GameRng, is_home: bool, player_id: Option<String>) {
        self.player_ids_natural_ones.clear();
        let set = &Self::turn_data_of(game, is_home).inducement_set;
        let bribery = set.for_usage(Usage::REROLL_ARGUE).filter(|t| set.has_uses_left(t)).map(str::to_owned);
        if let (Some(t), Some(pid)) = (bribery, player_id.filter(|p| !p.is_empty())) {
            self.re_roll_argue(game, rng, is_home, &pid, &t);
        }
    }

    /// Java `useSecretWeaponBribes(team, playerIds)` -- the CLIENT_USE_INDUCEMENT (AVOID_BAN) answer.
    fn use_secret_weapon_bribes(&mut self, game: &mut Game, rng: &mut GameRng, is_home: bool, player_ids: &[String]) {
        use ffb_model::option::{game_option_id, util_game_option::is_option_enabled};
        let bribes_type = Self::turn_data_of(game, is_home).inducement_set.for_usage(Usage::AVOID_BAN).map(str::to_owned);
        let n = player_ids.len() as i32;
        let enough = bribes_type.as_deref()
            .and_then(|t| Self::turn_data_of(game, is_home).inducement_set.get(t))
            .is_some_and(|i| i.get_uses_left() >= n);
        if let (Some(t), true, true) = (bribes_type, !player_ids.is_empty(), enough) {
            for _ in 0..n {
                Self::turn_data_of(game, is_home).inducement_set.use_one_of(&t);
            }
            for pid in player_ids {
                let on_team = if is_home { game.team_home.has_player(pid) } else { game.team_away.has_player(pid) };
                if !on_team {
                    continue;
                }
                let roll = rng.d6();
                let successful = DiceInterpreter::is_bribes_successful(roll);
                game.report_list.add(ffb_model::report::report_bribes_roll::ReportBribesRoll::new(pid.clone(), successful, roll));
                if successful {
                    game.game_result.team_result_mut(is_home).player_result_mut(pid).has_used_secret_weapon = false;
                } else if is_option_enabled(game, game_option_id::ONLY_ONE_BRIBE_PER_SEND_OFF) {
                    self.player_ids_failed_bribes.insert(pid.clone());
                }
            }
        }
        if (self.players_for_bribe(game, is_home).is_empty() || player_ids.is_empty()) {
            self.set_bribes_choice(is_home, !player_ids.is_empty());
            self.player_ids_failed_bribes.clear();
        }
    }

    /// The argue / bribes gates of Java `executeStep` (bb2020/bb2025 :428-471: argue AWAY, HOME,
    /// then bribes AWAY, HOME; bb2016 :371-398: bribes first, then argue). Each is asked only at a
    /// drive end that is not the end of the game (`ask`). Returns true while a dialog waits.
    fn secret_weapon_gates(&mut self, game: &mut Game, rng: &mut GameRng, ask: bool) -> bool {
        if self.argue_the_call_choice_away.is_none() {
            self.argue_the_call_choice_away = Some(false);
            if ask && self.ask_for_argue_the_call(game, false) { self.argue_the_call_choice_away = None; }
        }
        if self.re_roll_argue_failures(game, rng) {
            return true;
        }
        if self.argue_the_call_choice_home.is_none() && self.argue_the_call_choice_away.is_some() {
            self.argue_the_call_choice_home = Some(false);
            if ask && self.ask_for_argue_the_call(game, true) { self.argue_the_call_choice_home = None; }
        }
        if self.re_roll_argue_failures(game, rng) {
            return true;
        }
        if self.bribes_choice_away.is_none() && self.argue_the_call_choice_home.is_some() && self.argue_the_call_choice_away.is_some() {
            self.bribes_choice_away = Some(false);
            if ask && self.ask_for_secret_weapon_bribes(game, false) { self.bribes_choice_away = None; }
        }
        if self.bribes_choice_home.is_none() && self.bribes_choice_away.is_some()
            && self.argue_the_call_choice_home.is_some() && self.argue_the_call_choice_away.is_some()
        {
            self.bribes_choice_home = Some(false);
            if ask && self.ask_for_secret_weapon_bribes(game, true) { self.bribes_choice_home = None; }
        }
        self.prompt.is_some()
    }

    /// Java `removeUsedSecretWeapons` (run once the choices are made, not at the end of the game):
    /// every player still flagged is BANNED and boxed.
    ///   bb2016: no removed-from-play guard (a casualty secret weapon is banned too);
    ///   bb2020/bb2025: players already out of play are skipped.
    fn remove_used_secret_weapons(&mut self, game: &mut Game) {
        for is_home in [true, false] {
            let ids: Vec<String> = {
                let t = if is_home { &game.team_home } else { &game.team_away };
                t.players.iter().map(|p| p.id.clone()).collect()
            };
            for pid in ids {
                self.remove_used_secret_weapon(game, is_home, &pid);
            }
        }
    }

    /// Java `removeUsedSecretWeapon(game, player)`: one flagged player BANNED and boxed.
    fn remove_used_secret_weapon(&mut self, game: &mut Game, is_home: bool, pid: &str) {
        use ffb_model::enums::{PS_BANNED, SendToBoxReason};
        if !game.game_result.team_result_mut(is_home).player_result_mut(pid).has_used_secret_weapon {
            return;
        }
        game.game_result.team_result_mut(is_home).player_result_mut(pid).has_used_secret_weapon = false;
        let removed = game.field_model.player_state(pid)
            // bb2016 has no guard at all: a player already sent off for a foul is re-banned and
            // the reason becomes SECRET_WEAPON_BAN (Java bb2016 StepEndTurn.removeUsedSecretWeapons).
            .map(|s| s.is_casualty() || s.base() == PS_BANNED)
            .unwrap_or(true);
        if removed { return; }
        // Java removeUsedSecretWeapon: setPlayerState(playerState.changeBase(BANNED)), the
        // send-to-box fields (by-player null), then UtilBox.putPlayerIntoBox -- the banned
        // player sits in his team's box (the client draws him there), not nowhere.
        let state = game.field_model.player_state(pid).unwrap_or_default();
        game.field_model.set_player_state(pid, state.change_base(PS_BANNED));
        let pr = game.game_result.team_result_mut(is_home).player_result_mut(pid);
        pr.send_to_box_by_player_id = None;
        pr.send_to_box_reason = Some(SendToBoxReason::SecretWeaponBan);
        pr.send_to_box_turn = self.turn_nr;
        pr.send_to_box_half = self.half;
        ffb_model::util::util_box::UtilBox::put_player_into_box(game, pid);
    }

    /// Test driver: the gates answered as the parity agents do (argue for the first listed player,
    /// decline bribes and Bribery-and-Corruption re-rolls), then the ban.
    #[cfg(test)]
    fn argue_and_remove_secret_weapons(&mut self, game: &mut Game, rng: &mut GameRng) {
        while self.secret_weapon_gates(game, rng, true) {
            let is_home = self.dialog_team_home.unwrap_or(true);
            match self.prompt.take() {
                Some(ffb_model::prompts::AgentPrompt::ArgueTheCall { player_ids, .. }) => {
                    let first: Vec<String> = player_ids.into_iter().take(1).collect();
                    self.argue_the_call(game, rng, is_home, &first);
                }
                Some(ffb_model::prompts::AgentPrompt::Bribes { .. }) => self.use_secret_weapon_bribes(game, rng, is_home, &[]),
                Some(_) => self.answer_natural_one(game, rng, is_home, None),
                None => break,
            }
        }
        self.remove_used_secret_weapons(game);
    }

    /// Java: `touchdownPlayer = fieldModel.getPlayer(ballCoordinate)` with an UNUSED
    /// canGrantReRollAfterTouchdown skill (`UtilCards.hasUnusedSkillWithProperty`).
    fn unused_star_of_the_show(game: &Game) -> Option<(String, ffb_model::enums::SkillId)> {
        use ffb_model::model::property::named_properties::NamedProperties;
        let ball = game.field_model.ball_coordinate?;
        let pid = game.field_model.player_at(ball)?.clone();
        let p = game.player(&pid)?;
        if !p.has_unused_skill_with_property(NamedProperties::CAN_GRANT_RE_ROLL_AFTER_TOUCHDOWN) {
            return None;
        }
        let skill = p.skill_id_with_property(NamedProperties::CAN_GRANT_RE_ROLL_AFTER_TOUCHDOWN)?;
        Some((pid, skill))
    }

    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: UtilServerDialog.hideDialog(getGameState())
        crate::util::util_server_dialog::UtilServerDialog::hide_dialog(game);
        self.prompt = None;
        // Java: if (turnNr == 0) capture turnNr + half for later send-to-box use
        if self.turn_nr == 0 {
            self.turn_nr = game.turn_data().turn_nr;
            self.half = game.half;
            // Java: isHomeTurnEnding = game.isHomePlaying() — captured before state flip.
            self.is_home_turn_ending = Some(game.home_playing);
        }

        // Events collected during this pass, attached to the final outcome.
        let mut pending_events: Vec<GameEvent> = Vec::new();
        // The sequences the `!fNextSequencePushed` block pushes on this pass (Java pushes them onto
        // the stack at once; Rust hands them to the driver with whatever outcome this pass returns).
        let mut next_sequences: Vec<Vec<SequenceStep>> = Vec::new();
        // Java `if (!fWithinSecretWeaponHandling) { ... }`: once a secret-weapon dialog has been
        // answered, only the argue / bribes gates below run again.
        if !self.within_secret_weapon_handling {
        // Skip guard: non-player-turn modes just propagate END_TURN and exit
        let skip_mode = matches!(
            game.turn_mode,
            TurnMode::Blitz | TurnMode::KickoffReturn | TurnMode::PassBlock
                | TurnMode::IllegalSubstitution | TurnMode::Swarming
                // 1121 StepEndTurn.java:262 (n281): `|| isPassBlock()`.
                | TurnMode::DumpOffPassBlock
        );
        if skip_mode {
            return StepOutcome::next().publish(StepParameter::EndTurn(true));
        }

        // Stub: within_secret_weapon_handling path (uses server dialogs) → treat as false
        // i.e. always enter the main block below

        // Touchdown check (cached tristate)
        if self.touchdown.is_none() {
            self.touchdown = Some(Self::check_touchdown(game));
        }
        let touchdown = self.touchdown.unwrap_or(false);

        // Java (bb2020 + bb2025 StepEndTurn): on a touchdown, if the scorer has an UNUSED
        // canGrantReRollAfterTouchdown skill (Star of the Show), show DialogSkillUseParameter and
        // wait; otherwise (or without a touchdown) useStarOfTheShow = false. Rust never asked
        // (star tier: Count Luthor von Drakenborg, khemri vs lizardman bb2025 seed 2 — Java's
        // coach accepted, the team got the one-drive re-roll and two extra draws).
        if self.use_star_of_the_show.is_none() {
            let skill = if touchdown {
                Self::unused_star_of_the_show(game)
            } else {
                None
            };
            match skill {
                Some((player_id, skill)) => {
                    // Java: showDialog(new DialogSkillUseParameter(touchdownPlayer.getId(),
                    //   touchdownPlayer.getSkillWithProperty(canGrantReRollAfterTouchdown), 0), false)
                    crate::util::util_server_dialog::UtilServerDialog::show_dialog(
                        game,
                        ffb_model::dialog::dialog_parameter_factory::DialogParameter::SkillUse(
                            ffb_model::dialog::dialog_skill_use_parameter::DialogSkillUseParameter {
                                player_id: Some(player_id.clone()),
                                skill: Some(skill),
                                minimum_roll: 0,
                                ..Default::default()
                            },
                        ),
                        false,
                    );
                    return StepOutcome::cont().with_prompt(ffb_model::prompts::AgentPrompt::SkillUse {
                        player_id,
                        skill_id: skill as u16,
                        skill_name: format!("{:?}", skill),
                    });
                }
                None => self.use_star_of_the_show = Some(false),
            }
        }

        UtilServerGame::mark_played_and_secret_weapons(game);

        // Java bb2025/StepEndTurn:298: `fEndGame = false;` on every pass outside the secret-weapon
        // handling; the `!fNextSequencePushed` block below sets it again.
        self.end_game = false;
        // Once a bb2016 half has been started early (see `half_started_early`) the turn counters
        // are reset, so re-checking on a re-entered pass would forget that the half ended.
        if !self.half_started_early {
            self.new_half = Self::check_end_of_half(game);
        }

        if !self.next_sequence_pushed {
            self.next_sequence_pushed = true;

            // Java StepEndTurn: removeAdditionalAssist(actingTeam) when ending a REGULAR/BLITZ turn.
            // The Cheering Fans additional block assist lasts only for the turn it was granted; without
            // this clear it leaked into later turns and inflated a block's dice count, rolling an extra
            // die and desyncing the game-die stream. Runs before any home_playing flip so it targets the
            // acting team.
            // Java StepEndTurn:236-237 clears the ACTING team's additional assist at every
            // REGULAR/BLITZ turn end, with NO turn_started guard. The clear runs BEFORE the
            // transition block below, so at the kickoff->turn-1 handoff turn_mode is still Kickoff
            // (line ~340 flips it to Regular only afterward) → the handoff is naturally skipped,
            // matching Java (whose kickoff handoff is turnMode=KICKOFF). A prior `turn_started`
            // guard was WRONG: a turn played only via a deselecting ThrowTeamMate leaves
            // turn_started=false (it's set only by InitMoving/InitPassing/InitFouling/StandUp/
            // BlockStatistics), so the acting team's assist was never cleared and leaked into its
            // next turn (underworld seed 26: home_02's turn-2 blitz got a stale +1 → a 2-dice block
            // where Java rolled 1 die → wrong both-down injury). Clear on turn_mode alone, like Java.
            // Clear the ACTING team's Cheering-Fans additional assist at its turn end (it lasts only
            // for the turn granted). Java (StepEndTurn.java:236-237) clears at every REGULAR/BLITZ
            // turn end with no extra guard, relying on the kickoff→turn-1 handoff being turnMode=KICKOFF.
            // Rust's handoff can arrive here with turn_mode already Regular (Java's is Kickoff there),
            // so a bare turn_mode check would clear the RECEIVING team's assist before it ever plays
            // (seed 8: away_aa cleared at the pre-turn-1 handoff → away's turn-1 block lost its +1 die).
            // A `turn_started` guard was also wrong: a turn played only via a deselecting ThrowTeamMate
            // never sets turn_started (it's set by InitMoving/InitPassing/InitFouling/StandUp/
            // BlockStatistics), so the acting team's assist leaked into its next turn (underworld seed 26:
            // home turn 1 was a lone deselecting TTM → home_02's turn-2 blitz kept a stale +1 → a 2-dice
            // block where Java rolled 1). The correct discriminator is the ACTING team's turn_nr: it is 0
            // at the pre-turn-1 handoff (preserve) and ≥1 once that team has actually taken a turn (clear).
            // Java StepEndTurn: `getGameState().resetStalling()` in the same REGULAR/BLITZ block
            // (no turn_nr guard: a cleared flag before turn 1 is the flag's initial state anyway).
            if matches!(game.turn_mode, TurnMode::Regular | TurnMode::Blitz) {
                game.stalling = false;
            }
            if matches!(game.turn_mode, TurnMode::Regular | TurnMode::Blitz)
                && game.turn_data().turn_nr >= 1
            {
                if game.home_playing {
                    game.home_additional_assists = 0;
                } else {
                    game.away_additional_assists = 0;
                }
            }
            // CHEERING_FANS_IN_TURN_DATA (n36; StepEndTurn.java:238 at 0909): right after
            // removeAdditionalAssist, in the same REGULAR / BLITZ block.
            if matches!(game.turn_mode, TurnMode::Regular | TurnMode::Blitz)
                && game.server_revision.is_on(ffb_model::model::server_revision::sw::CHEERING_FANS_IN_TURN_DATA)
            {
                let left = if game.home_playing { game.home_additional_assists } else { game.away_additional_assists };
                game.turn_data_mut().cheering_fans_block_assist = left;
            }
            // Java `bb2025/StepEndTurn:246`: `getGameState().resetShadowers()` — unconditional,
            // every turn end. Rust never cleared the list, so the BB2025 once-per-MA Shadowing cap
            // (`movement > shadowingCount`) accumulated over the whole game and a shadower Java
            // offers on a later turn was filtered out (dark_elf bb2025 @1e6 seed 8 i=104).
            // Harmless for BB2020, whose Shadowing never records shadowers.
            game.active_shadowers.clear();

            if touchdown {
                // Identify ball carrier and update score
                if let Some(ball_coord) = game.field_model.ball_coordinate {
                    if let Some(carrier_id) = game.field_model.player_at(ball_coord).cloned() {
                        self.touchdown_player_id = Some(carrier_id.clone());
                        // Java: server reports the touchdown; coverage counts it via GameEvent.
                        pending_events.push(GameEvent::Touchdown {
                            player_id: carrier_id.clone(),
                            coord: ball_coord,
                        });
                        let home_has_carrier = game.team_home.player(&carrier_id).is_some();
                        // Java: touchdownPlayerResult.setTouchdowns(getTouchdowns() + 1)
                        let team_result = if home_has_carrier { &mut game.game_result.home }
                            else { &mut game.game_result.away };
                        team_result.player_results.entry(carrier_id.clone()).or_default().touchdowns += 1;
                        let off_turn_touchdown;
                        if home_has_carrier {
                            game.game_result.home.score += 1;
                            off_turn_touchdown = !game.home_playing;
                        } else {
                            game.game_result.away.score += 1;
                            off_turn_touchdown = game.home_playing;
                        }
                        game.home_playing = home_has_carrier;
                        if off_turn_touchdown {
                            game.turn_data_mut().turn_nr += 1;
                            if !self.half_started_early {
                                self.new_half = Self::check_end_of_half(game);
                            }
                        }
                    }
                }
                game.set_turn_mode(TurnMode::Setup);
                game.setup_offense = false;
                // Stub: kickoffGenerator / endGenerator pushes → skip
                // Stub: ball clear, sound → skip (the setup/kickoff path already re-places the
                // ball; greens prove the equivalence)
                // `resetSpecialSkillAtEndOfDrive` → below, in Java's `else if (fTouchdown)` arm.
            } else {
                match game.turn_mode {
                    TurnMode::Kickoff => {
                        game.home_playing = !game.home_playing;
                        game.turn_data_mut().turn_nr += 1;
                        game.turn_data_mut().turn_started = false;
                        game.turn_data_mut().first_turn_after_kickoff = true;
                        game.set_turn_mode(TurnMode::Regular);
                    }
                    TurnMode::Regular => {
                        if self.new_half {
                            game.set_turn_mode(TurnMode::Setup);
                            game.setup_offense = false;
                        } else {
                            game.home_playing = !game.home_playing;
                            game.turn_data_mut().turn_nr += 1;
                        }
                        game.turn_data_mut().turn_started = false;
                        game.turn_data_mut().first_turn_after_kickoff = false;
                    }
                    _ => {}
                }
                // The Kickoff / EndGame / Inducement sequence pushes follow below (Java's tail).
            }

            // Java StepEndTurn (all editions — bb2016:260, bb2025:358): UtilPlayer.
            // refreshPlayersForTurnStart runs UNCONDITIONALLY after the touchdown/turn-flip
            // handling — INCLUDING touchdowns and new halves, BEFORE the KO-recovery /
            // Sweltering-Heat fainting block. The old `Regular && !new_half` gate skipped the
            // refresh at drive ends, so players retired inactive by their last activation were
            // fainted/boxed while still INACTIVE and carried the dead bit into the next drive's
            // Reserve state (Java: Reserve+active) — invisible until the state hash learned the
            // ACTIVE bit (goblin bb2016 seed 75 step 119).
            {
                let gm = crate::mechanic::game_mechanic_for(game.rules);
                let etr = gm.enhancements_to_remove_at_end_of_turn();
                let etr_wna = gm.enhancements_to_remove_at_end_of_turn_when_not_setting_active();
                ffb_model::util::util_player::UtilPlayer::refresh_players_for_turn_start(game, &etr, &etr_wna);
            }

            // Java: fieldModel.clearMoveSquares(); clearTrackNumbers(); clearDiceDecorations()
            game.field_model.clear_move_squares();
            game.field_model.clear_track_numbers();
            game.field_model.clear_dice_decorations();
            // Java StepEndTurn (bb2016:325, bb2020:384, bb2025:387) `else if (fTouchdown) {
            // setBallCoordinate(null); setBallInPlay(false); ... }` — a touchdown that is not also a
            // new half takes the ball off the pitch. The next kickoff used to hide the gap; a
            // sudden-death overtime touchdown ends the game with the ball still on the end zone
            // (§Q3.1, bb2016 overtime seed 20: final hash `b25,0,true` vs Java `b-1,-1,false`).
            if !self.new_half && self.touchdown == Some(true) {
                game.field_model.ball_coordinate = None;
                game.field_model.ball_in_play = false;
                // Java StepEndTurn (bb2020:390, bb2025:394), same `else if (fTouchdown)` arm:
                // `stateMechanic.resetSpecialSkillAtEndOfDrive(game)` — ONCE_PER_DRIVE skills
                // (Beer Barrel Bash!) come back after a touchdown drive (dwarf bb2025 seed 22
                // k=50). The arm is the ELSE of `if (fNewHalf)`: a touchdown that also ends the
                // half does not reset here. Half 1 still resets through startHalf
                // (resetSpecialSkillsAtHalfTime); a touchdown on the game's last turn goes to
                // fEndGame with no startHalf, so the marks stay. Rust reset on every touchdown
                // and the client view after the game lost Thorsson's used keg (bb2025 orc v
                // old_world_alliance_ogre, fungus_the_loon + thorsson_stoutmead, seed 1 i=133).
                let sm = crate::mechanic::state_mechanic_for(game.rules);
                sm.reset_special_skill_at_end_of_drive(game);
            }
            // Java bb2025/StepEndTurn:369-413: the next sequence (Kickoff, EndGame or Inducement)
            // is pushed HERE, once, before the argue-the-call / bribes dialogs (:428-471) -- while
            // one of them waits, the kickoff already sits on the stack.
            next_sequences = self.push_next_sequence(game);
            // Java bb2025/StepEndTurn:415-418, the close of the `!fNextSequencePushed` block.
            if game.is_turn_time_enabled() {
                UtilServerTimer::stop_turn_timer(game, now_millis());
                game.turn_time = 0;
            }
            // Java: reportSecretWeaponsUsed → below, once (`secret_weapons_reported`)
        }
        }
        let touchdown = self.touchdown.unwrap_or(false);

        // Secret Weapon end-of-drive send-off: reportSecretWeaponsUsed → argueTheCall (away then home) →
        // removeUsedSecretWeapons, all resolved deterministically (ParityRunner always argues; bribes
        // declined). Runs ONCE, only at end of drive (new_half||touchdown) and not end_game — matching
        // Java's `!fEndGame && (fNewHalf || fTouchdown)` argue gate — so its argue d6 dice land in the
        // shared stream BEFORE the half-2 kickoff dice. Non-end-of-drive turns skip it. Bribes remain
        // stubbed (declined). The `argue_the_call_choice_*` flags are then set so `all_choices_done` proceeds.
        // Java gates the argue/remove by `!fEndGame`: Secret Weapons are sent off at a drive end that
        // is NOT the end of the game (end of half 1, or a mid-game touchdown), but NOT when the final
        // half ends. `self.end_game` is never set here, so compute the end-of-game condition directly
        // (game.half is not yet incremented at this point): the final half ending, or a game-ending TD.
        // Without this Rust banned a played Secret Weapon at the end of half 2 (game end) where Java
        // keeps it — a final-state (game_end hash) divergence, dwarf seed 4 step 294.
        // The half that just ENDED (a bb2016 early start has already advanced `game.half`).
        let ended_half = if self.half_started_early { game.half - 1 } else { game.half };
        let overtime_tie = ffb_model::option::util_game_option::is_option_enabled(
                game, ffb_model::option::game_option_id::OVERTIME)
            && game.game_result.home.score == game.game_result.away.score;
        let is_end_of_game = Self::is_end_of_game(
            self.new_half, touchdown, ended_half,
            game.turn_data_home.turn_nr, game.turn_data_away.turn_nr, overtime_tie,
        );
        // bb2016 `StepEndTurn` calls `recoverKnockout` (line 281) BEFORE `reportSecretWeaponsUsed`
        // (364) and the argue asks (387/395); bb2025 does the reverse. Both consume game rng, so the
        // block must move with the edition.
        if std::env::var_os("FFB_TRACE").is_some() {
            eprintln!("RETGATE new_half={} td={} half={} choiceA={:?} eog={} mode={:?}",
                self.new_half, touchdown, game.half, self.argue_the_call_choice_away, is_end_of_game, game.turn_mode);
        }
        // Java reportSecretWeaponsUsed (in the `!fNextSequencePushed` block, at every drive end, even
        // the final one): the 2d6 Stunty-Leeg ban rolls come before the end-of-game KO recovery.
        if (self.new_half || touchdown) && !self.secret_weapons_reported {
            self.secret_weapons_reported = true;
            self.report_secret_weapons_used(game, rng);
        }
        // Java `!fEndGame && (fNewHalf || fTouchdown)`: the argue / bribes dialogs, coach by coach.
        let ask = !is_end_of_game && (self.new_half || touchdown);
        if self.secret_weapon_gates(game, rng, ask) {
            let prompt = self.prompt.clone().expect("a waiting gate leaves its prompt");
            let mut out = StepOutcome::cont().with_prompt(prompt);
            for ev in pending_events { out = out.with_event(ev); }
            for seq in next_sequences { out = out.push_seq(seq); }
            return out;
        }

        let all_choices_done = self.argue_the_call_choice_home.is_some()
            && self.argue_the_call_choice_away.is_some()
            && self.bribes_choice_home.is_some()
            && self.bribes_choice_away.is_some();

        if self.end_game || all_choices_done {
            // Java: `if (!fEndGame && fRemoveUsedSecretWeapons) removeUsedSecretWeapons();`
            if ask {
                self.remove_used_secret_weapons(game);
            }
            // Java bb2020/bb2025 StepEndTurn: `getGameState().restoreWeather(fNewHalf || fTouchdown)`
            // before the fainting / KO-recovery block (a Weather Mage's weather lasts one turn, or
            // until the end of the drive). bb2016's StepEndTurn has no such call. From
            // WEATHER_MAGE_STAYS (upstream 2a460b85d, 0909 bb2025 StepEndTurn) the call is gone.
            if !crate::step::mixed::inducements::step_weather_mage::weather_mage_weather_stays(game) {
                crate::step::mixed::inducements::step_weather_mage::restore_weather(
                    game, self.new_half || touchdown);
            }
            // Java StepEndTurn:489-495: `getFaintingCount` (the KO-recovery / fainting dice) and
            // `ReportTurnEnd` come BEFORE `deactivateEffectsAndPrayers` and
            // `removeReRollsLastingForDrive`; Rust ran them after, so the lost-re-roll reports
            // preceded the turnEnd report (report diff, H.50). Same dice, same state — order only.
            // bb2016 has already recovered above (its Java step does it before the send-off).
            if !self.ko_recovery_done {
                self.ko_recovery_done = true;
                self.recover_knockouts_and_fainting(game, rng, touchdown);
            }
            // Java: deactivateEffectsAndPrayers / deactivateCards
            {
                use crate::util::util_server_cards::UtilServerCards;
                use ffb_model::enums::InducementDuration;
                let is_home = self.is_home_turn_ending.unwrap_or(game.home_playing);
                // Java `deactivateEffectsAndPrayers(duration, isHomeTurnEnding)` does BOTH the card
                // and the prayer deactivation at each of these points (`StepEndTurn.java:489-506`).
                use crate::factory::mixed::prayer_handler_factory::PrayerHandlerFactory;
                UtilServerCards::deactivate_cards(game, InducementDuration::UntilEndOfTurn, is_home);
                PrayerHandlerFactory::deactivate_prayers_for_duration(
                    game, InducementDuration::UntilEndOfTurn, is_home);
                UtilServerCards::deactivate_cards(game, InducementDuration::UntilEndOfOpponentsTurn, is_home);
                PrayerHandlerFactory::deactivate_prayers_for_duration(
                    game, InducementDuration::UntilEndOfOpponentsTurn, is_home);
                if self.new_half || touchdown {
                    // Java bb2020/StepEndTurn:490 — `updatePlayerStateDependentProperties(this)`
                    // opens the (fNewHalf || fTouchdown) block (leader / single-use re-rolls follow
                    // the players into the box).
                    UtilServerCards::deactivate_cards(game, InducementDuration::UntilEndOfDrive, is_home);
                    PrayerHandlerFactory::deactivate_prayers_for_duration(
                        game, InducementDuration::UntilEndOfDrive, is_home);
                    UtilServerCards::deactivate_cards(game, InducementDuration::UntilEndOfHalf, is_home);
                    // Java StepEndTurn (fNewHalf || fTouchdown): remove the Dodgy Snack kickoff
                    // enhancement from every player — it lasts UNTIL_END_OF_DRIVE. Rust stores it as a
                    // "Dodgy Snack" temporary stat-mod (-1 MA / -1 AV); without this the -AV persisted
                    // across drives, so a player snacked in an earlier drive kept AV-1 forever and its
                    // armour broke on a roll Java's (restored) AV survives (elf seed 38 i=265: away_03
                    // eff_av 6 vs Java 7 → Rust breaks armour 6 & casualties where Java stays Prone).
                    // Java: filter(hasActiveEnhancement(DODGY_SNACK)) -> fieldModel.removeSkillEnhancements
                    // = player.removeEnhancements(name): all three client-visible maps, not just the
                    // modifiers (Rust left empty skill/property keys behind).
                    let mut snack_removed = false;
                    for p in game.team_home.players.iter_mut()
                        .chain(game.team_away.players.iter_mut())
                        .filter(|p| p.has_active_enhancement("Dodgy Snack"))
                    {
                        p.remove_enhancements("Dodgy Snack");
                        snack_removed = true;
                    }
                    // DODGY_SNACK_MARKINGS (n29 e94e50bd3, master 04-07; StepEndTurn.java:494-497
                    // at 0909): each removal also calls gameState.updatePlayerMarkings().
                    if snack_removed && game.server_revision.is_on(ffb_model::model::server_revision::sw::DODGY_SNACK_MARKINGS) {
                        game.player_markings_update_pending = true;
                    }
                    // Java: removeReRollsLastingForDrive(true); removeReRollsLastingForDrive(false)
                    // — `StepEndTurn.java:497-498`, inside this same (fNewHalf || fTouchdown) block.
                    // Both teams every time, not just the one whose turn ended.
                    //
                    // BB2016 ONLY: `bb2016/StepEndTurn.java` has no such method — grep it for
                    // `OneDrive` or `setReRolls` and there is nothing. That edition never takes a
                    // one-drive re-roll back. Rust routes every edition's EndTurn to this shared
                    // step, and the mixed `handle_pump_up` (which BB2016 uses) DOES fill the
                    // pump-up counter, so without this gate BB2016 would lose a re-roll Java keeps.
                    Self::remove_rerolls_lasting_for_drive(game, true, self.new_half);
                    Self::remove_rerolls_lasting_for_drive(game, false, self.new_half);
                    // Java mixed/bb2025 StepEndTurn (bb2020 :494, bb2025 :508):
                    // `UtilServerGame.prepareForSetup(game)` closes this block, AFTER
                    // getFaintingCount (KO recovery + the SETUP_PREVENTED -> RESERVE reset)
                    // ran above. A Keen Player (canJoinTeamIfLessThanEleven) goes back to
                    // SETUP_PREVENTED while >= 11 other players are in reserve. bb2016's
                    // StepEndTurn has no such call; StepInitKickoff covers the first drive.
                    crate::util::util_server_game::UtilServerGame::prepare_for_setup(game);
                }
                // Java gates UNTIL_END_OF_HALF on `if (fNewHalf)` ALONE (`StepEndTurn.java:502-506`),
                // NOT on `fNewHalf || fTouchdown` like the drive-duration block above. (The
                // `deactivate_cards(UntilEndOfHalf)` call sits in the wider block — a pre-existing
                // deviation left untouched, since BB2025 is 30/30 with it.)
                if self.new_half {
                    // Java bb2025/StepEndTurn:511-514 — `if (game.getHalf() <= 1)
                    // updatePlayerStateDependentProperties(this)` before the UNTIL_END_OF_HALF
                    // deactivation: the boxed leader drops the team's Leader re-roll and reports
                    // `leader: none` (Lord Borak, chaos_dwarf vs elf bb2025 seed 2).
                    if game.half <= 1 {
                        crate::util::util_server_game::UtilServerGame::update_player_state_dependent_properties(game);
                    }
                    PrayerHandlerFactory::deactivate_prayers_for_duration(
                        game, InducementDuration::UntilEndOfHalf, is_home);
                }
            }
            // bb2025 order: the KO recovery / fainting block runs AFTER the Secret Weapon
            // send-off. bb2016 runs it BEFORE (see recover_knockouts_and_fainting) and has
            // already done so above, so skip it here.
            if !self.ko_recovery_done {
                self.ko_recovery_done = true;
                self.recover_knockouts_and_fainting(game, rng, touchdown);
            }

            // Java: game.startTurn() — resets pass_coordinate, acting_player, thrower/defender
            // ids+actions, waiting_for_opponent, timeout flags, concession_possible,
            // last_defender_id, AND per-turn flags for both teams' TurnData.
            // Coverage: report the turn that just ended, before start_turn() clears the state it
            // describes. `is_home_turn_ending` was captured at entry, before the active-team flip.
            if let Some(is_home) = self.is_home_turn_ending {
                let team_id = if is_home { game.team_home.id.clone() } else { game.team_away.id.clone() };
                self.pending_turn_end = Some(GameEvent::TurnEnd { team_id, turn_nr: self.turn_nr });
            }
            // Java: `if ((fNewHalf || fTouchdown) && useStarOfTheShow) { turnData(isHomeTurnEnding)
            //   .setReRolls(+1); setReRollShowStarOneDrive(+1);
            //   addReport(new ReportShowStarReRoll(touchdownPlayerId)); }` — just before startTurn.
            //
            // Java runs `stateMechanic.startHalf(this, half + 1)` BEFORE this block (its
            // `if (fNewHalf) { ... }` precedes it), and startHalf resets the re-rolls and reports
            // ReportStartHalf. Rust starts the half further down, so when it will, the grant
            // waits for it: granted first, the re-roll was wiped by the new half and the two
            // reports came out in the other order (ogre + Scrappa v khemri + Count Luthor bb2025
            // seed 3, a touchdown on the last turn of the half).
            let star_of_the_show = (self.new_half || touchdown) && self.use_star_of_the_show == Some(true);
            let star_home = self.is_home_turn_ending.unwrap_or(game.home_playing);
            let star_scorer = self.touchdown_player_id.clone();
            let grant_star_of_the_show = |game: &mut Game| {
                let td = if star_home { &mut game.turn_data_home } else { &mut game.turn_data_away };
                td.rerolls += 1;
                td.reroll_show_star_one_drive += 1;
                game.report_list.add(
                    ffb_model::report::mixed::report_show_star_re_roll::ReportShowStarReRoll::new(
                        star_scorer.clone()));
            };
            let half_starts_below = self.new_half && !self.half_started_early && {
                let ended_half = game.half;
                !(ended_half > 2 || (ended_half == 2 && !draw_with_overtime(game)))
            };
            if star_of_the_show && !half_starts_below {
                grant_star_of_the_show(game);
            }
            game.start_turn();
            // Java bb2016/StepEndTurn:407-408 and bb2020/StepEndTurn:514-515:
            // `game.startTurn(); UtilServerGame.updatePlayerStateDependentProperties(this);`
            // (bb2025's StepEndTurn has no such call).

            let mut outcome = StepOutcome::next();
            for ev in pending_events { outcome = outcome.with_event(ev); }
            for seq in next_sequences { outcome = outcome.push_seq(seq); }
            if self.new_half {
                // Java :511-522: `if (game.getHalf() == 1 || (half == 2 && drawWithOvertime))
                // stateMechanic.startHalf(this, half + 1)` -- the Kickoff was pushed in the
                // `!fNextSequencePushed` block (`push_next_sequence`), the half starts here.
                let ended_half = if self.half_started_early { game.half - 1 } else { game.half };
                let overtime = ended_half == 2 && draw_with_overtime(game);
                if !(ended_half > 2 || (ended_half == 2 && !overtime)) {
                    // Java: if (game.getHalf() == 1 || (half == 2 && drawWithOvertime))
                    //   stateMechanic.startHalf(this, game.getHalf() + 1)
                    // — increments game.half and resets both teams' turn counters. Without it
                    // the game stays in half 1 at turn 8 forever, re-running the H2 kickoff.
                    {
                        use crate::mechanic::bb2025::state_mechanic::StateMechanic;
                        use crate::mechanic::state_mechanic::StateMechanic as StateMechanicTrait;
                        // bb2016 already started it before ReportTurnEnd (`half_started_early`).
                        let half_events = if self.half_started_early {
                            std::mem::take(&mut self.early_half_events)
                        } else {
                            StateMechanic::new().start_half(game, game.half + 1)
                        };
                        if star_of_the_show && half_starts_below {
                            grant_star_of_the_show(game);
                        }
                        for ev in half_events { outcome = outcome.with_event(ev); }
                        // Java: ReportStartHalf for the new (second) half. H1's StartHalf is
                        // emitted by StepInitKickoff (TurnMode::StartGame path); the H2 kickoff
                        // enters InitKickoff in TurnMode::Setup, so it must be emitted here.
                        outcome = outcome.with_event(GameEvent::StartHalf { half: game.half });
                    }
                }
            }
            // Java bb2025/StepEndTurn:533-535: `if (fEndGame) endGenerator.pushSequence(...)` --
            // the end of the game's last half pushes EndGame here, after the choices.
            if self.end_game {
                outcome = outcome.push_seq(crate::step::sequences::end_game_sequence_at(
                    game.rules, game.admin_mode, game.server_revision));
            }
            // Java bb2025/StepEndTurn:537-539.
            if !self.end_game && game.is_turn_time_enabled() {
                UtilServerTimer::start_turn_timer(game, now_millis());
            }
            // Java :541 updateFumbblGame(gameState, fNewHalf, fTouchdown) (:777-785): the server
            // sends FumbblRequestUpdateGamestate for it in FUMBBL mode (`fumbbl_update_pending`).
            if !game.testing && (game.turn_mode == TurnMode::Regular || self.new_half || touchdown) {
                game.fumbbl_update_pending = true;
            }
            return outcome;
        }

        // In the stub, all_choices_done is always true so we never reach here.
        // Kept for correctness if dialogs are later wired in.
        let mut out = StepOutcome::cont();
        for seq in next_sequences { out = out.push_seq(seq); }
        out
    }

    /// Java bb2025/StepEndTurn:369-413, inside `if (!fNextSequencePushed)`: sets `fEndGame` and
    /// `fRemoveUsedSecretWeapons`, the step's sound, and pushes the next sequence -- Kickoff (a new
    /// half that is not the last, a touchdown that does not end the game, a non-REGULAR turn end),
    /// EndGame (a touchdown that ends the game) or the START_OF_OWN_TURN Inducement sequence. The
    /// end of the last half only sets `fEndGame`; its EndGame is pushed in the tail (:533-535).
    /// Java pushes the sequence before the argue-the-call / bribes dialogs (:428-471), so it lies
    /// on the stack while they wait; the returned sequences go out with this pass's outcome.
    fn push_next_sequence(&mut self, game: &mut Game) -> Vec<Vec<SequenceStep>> {
        use ffb_model::enums::InducementPhase;
        use crate::step::sequences::{inducement_sequence, h2_kickoff_sequence_for, end_game_sequence_for};
        // Java bb2025 `Kickoff.pushSequence` (the hand-built h2 kickoff with the
        // ASK_FOR_KICK_AFTER_ROLL scatter step).
        let kickoff_seq = |game: &Game, with_coin_choice: bool| {
            let mut seq = h2_kickoff_sequence_for(game.rules);
            crate::step::sequences::apply_ask_for_kick_after_roll(&mut seq, game);
            crate::step::sequences::apply_dwarfen_wisdom(&mut seq, game);
            // Java Kickoff.SequenceParams(gameState, withCoinChoice = true): COIN_CHOICE and
            // RECEIVE_CHOICE first, then the same kickoff.
            if with_coin_choice {
                seq.insert(0, SequenceStep::new(StepId::ReceiveChoice));
                seq.insert(0, SequenceStep::new(StepId::CoinChoice));
            }
            seq
        };
        let touchdown = self.touchdown.unwrap_or(false);
        let mut pushes = Vec::new();
        if self.new_half {
            // :370-384 half > 2 -> fEndGame; half > 1 -> OVERTIME && drawn ? Kickoff(true) :
            // fEndGame; else Kickoff(false).
            if game.half > 2 {
                self.end_game = true;
            } else if game.half > 1 {
                if draw_with_overtime(game) {
                    pushes.push(kickoff_seq(game, true));
                    self.remove_used_secret_weapons = true;
                } else {
                    self.end_game = true;
                }
            } else {
                pushes.push(kickoff_seq(game, false));
                self.remove_used_secret_weapons = true;
            }
            // :385
            game.step_sound = Some(ffb_model::model::SoundId::WHISTLE);
        } else if touchdown {
            // :387-388 (ball off the pitch) and :394 (resetSpecialSkillAtEndOfDrive) run in the
            // block above. :389 `sendSound(gameState, SoundId.TOUCHDOWN)` -- for the server.
            game.server_sounds.push(ffb_model::model::SoundId::TOUCHDOWN);
            game.step_sound = Some(ffb_model::model::SoundId::WHISTLE);
            // :396 mechanic.touchdownEndsGame(game) (half == 3 && OVERTIME_GOLDEN_GOAL).
            if crate::mechanic::game_mechanic_for(game.rules).touchdown_ends_game(game) {
                pushes.push(crate::step::sequences::end_game_sequence_at(game.rules, game.admin_mode, game.server_revision));
            } else {
                pushes.push(kickoff_seq(game, false));
                self.remove_used_secret_weapons = true;
            }
        } else if game.turn_mode != TurnMode::Regular {
            // :402-406 (UtilBox.refreshBoxes is not ported here).
            game.step_sound = Some(ffb_model::model::SoundId::DING);
            pushes.push(kickoff_seq(game, false));
            self.remove_used_secret_weapons = true;
        } else {
            // :407-412
            game.step_sound = Some(ffb_model::model::SoundId::DING);
            pushes.push(inducement_sequence(InducementPhase::StartOfOwnTurn, game.home_playing));
        }
        pushes
    }
}

/// Java StepEndTurn getFaintingCount (bb2025 :595-597; bb2020 :574-576; bb2016 :273-275):
/// `player = ((ZappedPlayer) player).getOriginalPlayer(); ... unzappedPlayers.add(player)`, and
/// ReportTurnEnd.toJsonValue writes `unzappedPlayer.toJsonValue()` (mixed/ReportTurnEnd.java:126-130)
/// — the whole `RosterPlayer`, not its id. Called right after `Game::unzap_player` restored the
/// original. The `playerId`-only fallback is unreachable for a player of the game's own edition
/// (`to_json_value` fails only on a skill the edition does not know).
pub(crate) fn unzapped_player_json(game: &Game, player_id: &str) -> serde_json::Value {
    game.player(player_id)
        .and_then(|p| p.to_json_value(game.rules).ok())
        .unwrap_or_else(|| serde_json::json!({ "playerId": player_id }))
}

/// §Q3.1 Java StepEndTurn: `drawWithOvertime = isOptionEnabled(OVERTIME) && scoreHome == scoreAway`.
fn draw_with_overtime(game: &Game) -> bool {
    game.options.is_enabled("overtime") && game.game_result.home.score == game.game_result.away.score
}

impl Default for StepEndTurn {
    fn default() -> Self { Self::new() }
}

impl Step for StepEndTurn {
    fn id(&self) -> StepId { StepId::EndTurn }

    /// Java `toJsonValue` (:1002-1022). TOUCHDOWN, the four ARGUE_THE_CALL / BRIBES choices and
    /// USE_STAR_OF_THE_SHOW are Booleans, absent while null; the two id sets are written sorted
    /// (Java's HashSet order is not reproduced).
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        for (key, value) in [
            ("touchdown", self.touchdown),
            ("argueTheCallChoiceHome", self.argue_the_call_choice_home),
            ("argueTheCallChoiceAway", self.argue_the_call_choice_away),
            ("bribesChoiceHome", self.bribes_choice_home),
            ("bribesChoiceAway", self.bribes_choice_away),
        ] {
            if let Some(v) = value {
                obj.insert(key.into(), v.into());
            }
        }
        obj.insert("nextSequencePushed".into(), self.next_sequence_pushed.into());
        obj.insert("removeUsedSecretWeapons".into(), self.remove_used_secret_weapons.into());
        obj.insert("newHalf".into(), self.new_half.into());
        obj.insert("endGame".into(), self.end_game.into());
        obj.insert("withinSecretWeaponHandling".into(), self.within_secret_weapon_handling.into());
        obj.insert("half".into(), self.half.into());
        obj.insert("turnNr".into(), self.turn_nr.into());
        obj.insert("playerIdsNaturalOnes".into(), step_json::strings(Some(&self.player_ids_natural_ones)));
        let sorted = |s: &HashSet<String>| { let mut v: Vec<String> = s.iter().cloned().collect(); v.sort(); v };
        obj.insert("playerIdsFailedBribe".into(), step_json::strings(Some(&sorted(&self.player_ids_failed_bribes))));
        obj.insert("playerIdsArgued".into(), step_json::strings(Some(&sorted(&self.player_ids_argued))));
        if let Some(v) = self.use_star_of_the_show {
            obj.insert("useStarOfTheShow".into(), v.into());
        }
        obj.insert("playerIdTouchdown".into(), self.touchdown_player_id.as_deref().into());
    }

    /// Java `bb2025.StepEndTurn.initFrom` — the inverse of `json_fields`.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.touchdown = j.opt_bool("touchdown");
        self.argue_the_call_choice_home = j.opt_bool("argueTheCallChoiceHome");
        self.argue_the_call_choice_away = j.opt_bool("argueTheCallChoiceAway");
        self.bribes_choice_home = j.opt_bool("bribesChoiceHome");
        self.bribes_choice_away = j.opt_bool("bribesChoiceAway");
        self.next_sequence_pushed = j.bool("nextSequencePushed");
        self.remove_used_secret_weapons = j.bool("removeUsedSecretWeapons");
        self.new_half = j.bool("newHalf");
        self.end_game = j.bool("endGame");
        self.within_secret_weapon_handling = j.bool("withinSecretWeaponHandling");
        self.half = j.i32("half");
        self.turn_nr = j.i32("turnNr");
        self.player_ids_natural_ones = j.strings("playerIdsNaturalOnes").unwrap_or_default();
        self.player_ids_failed_bribes = j.strings("playerIdsFailedBribe").unwrap_or_default().into_iter().collect();
        self.player_ids_argued = j.strings("playerIdsArgued").unwrap_or_default().into_iter().collect();
        self.use_star_of_the_show = j.opt_bool("useStarOfTheShow");
        self.touchdown_player_id = j.opt_str("playerIdTouchdown");
    }

    /// R5.4e: isHomeTurnEnding (not in Java's toJsonValue) and the Rust bridges for the open
    /// dialog, its asked team and the step's once-only guards and parked events.
    fn unsaved_json(&self, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json::unsaved_put;
        unsaved_put(obj, "isHomeTurnEnding", &self.is_home_turn_ending);
        unsaved_put(obj, "koRecoveryDone", &self.ko_recovery_done);
        unsaved_put(obj, "halfStartedEarly", &self.half_started_early);
        unsaved_put(obj, "earlyHalfEvents", &self.early_half_events);
        unsaved_put(obj, "dialogTeamHome", &self.dialog_team_home);
        unsaved_put(obj, "prompt", &self.prompt);
        unsaved_put(obj, "secretWeaponsReported", &self.secret_weapons_reported);
        unsaved_put(obj, "pendingTurnEnd", &self.pending_turn_end);
    }

    fn init_unsaved_json(&mut self, obj: &serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json::unsaved_get;
        self.is_home_turn_ending = unsaved_get(obj, "isHomeTurnEnding").unwrap_or(None);
        self.ko_recovery_done = unsaved_get(obj, "koRecoveryDone").unwrap_or(false);
        self.half_started_early = unsaved_get(obj, "halfStartedEarly").unwrap_or(false);
        self.early_half_events = unsaved_get(obj, "earlyHalfEvents").unwrap_or_default();
        self.dialog_team_home = unsaved_get(obj, "dialogTeamHome").unwrap_or(None);
        self.prompt = unsaved_get(obj, "prompt").unwrap_or(None);
        self.secret_weapons_reported = unsaved_get(obj, "secretWeaponsReported").unwrap_or(false);
        self.pending_turn_end = unsaved_get(obj, "pendingTurnEnd").unwrap_or(None);
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let out = self.execute_step(game, rng);
        match self.pending_turn_end.take() {
            Some(ev) => out.with_event(ev),
            None => out,
        }
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java CLIENT_USE_SKILL: `if (player.hasUnused(skill) && skill.hasSkillProperty(
        //   canGrantReRollAfterTouchdown)) { useStarOfTheShow = isSkillUsed();
        //   if (used) player.markUsed(skill, game); EXECUTE_STEP }`
        // The secret-weapon dialogs (Java CLIENT_ARGUE_THE_CALL / CLIENT_USE_INDUCEMENT /
        // CLIENT_USE_RE_ROLL / CLIENT_PLAYER_CHOICE BRIBERY_AND_CORRUPTION), answered by the coach of
        // the team the dialog asks.
        if let Some(prompt) = self.prompt.clone() {
            use ffb_model::prompts::AgentPrompt as P;
            let is_home = self.dialog_team_home.unwrap_or(game.home_playing);
            match (action, &prompt) {
                (Action::ArgueTheCall { player_ids }, P::ArgueTheCall { .. }) => {
                    self.argue_the_call(game, rng, is_home, player_ids);
                    self.within_secret_weapon_handling = true;
                }
                (Action::UseInducement { inducement_type, player_ids, .. }, P::Bribes { .. }) => {
                    let avoid_ban = inducement_type.as_deref()
                        .and_then(|t| Self::turn_data_of(game, is_home).inducement_set.get(t))
                        .is_some_and(|i| i.has_usage(Usage::AVOID_BAN));
                    if avoid_ban {
                        self.within_secret_weapon_handling = true;
                        self.use_secret_weapon_bribes(game, rng, is_home, player_ids);
                    }
                }
                (Action::UseReRoll { use_reroll }, P::BriberyAndCorruption { .. }) => {
                    let player_id = if *use_reroll { self.player_ids_natural_ones.first().cloned() } else { None };
                    self.answer_natural_one(game, rng, is_home, player_id);
                }
                // No CLIENT_CONFIRM arm: Java :159-213 answers the Bribery and Corruption dialog
                // only with CLIENT_USE_RE_ROLL (ARGUE_THE_CALL, :172-184; the client's decline is
                // a null source, DialogBriberyAndCorruptionHandler :40). A confirm is unhandled
                // and the dialog stays (cert36 BC s1323272).
                (Action::PlayerChoice { player_id, .. }, P::PlayerChoice { reason, .. }) if reason == "BRIBERY_AND_CORRUPTION" => {
                    self.answer_natural_one(game, rng, is_home, player_id.clone());
                }
                (Action::SelectPlayer { player_id }, P::PlayerChoice { reason, .. }) if reason == "BRIBERY_AND_CORRUPTION" => {
                    self.answer_natural_one(game, rng, is_home, Some(player_id.clone()));
                }
                // Java: UNHANDLED_COMMAND -- the dialog stays open.
                _ => return StepOutcome::cont().with_prompt(prompt),
            }
        }
        if let Action::UseSkill { skill_id, use_skill } = action {
            if let Some((player_id, skill)) = Self::unused_star_of_the_show(game) {
                if skill == *skill_id {
                    self.use_star_of_the_show = Some(*use_skill);
                    if *use_skill {
                        if let Some(p) = game.team_home.player_mut(&player_id)
                            .or_else(|| game.team_away.player_mut(&player_id))
                        {
                            p.used_skills.insert(skill);
                        }
                    }
                }
            }
        }
        let out = self.execute_step(game, rng);
        match self.pending_turn_end.take() {
            Some(ev) => out.with_event(ev),
            None => out,
        }
    }

    // Java StepEndTurn does not override setParameter.
    fn set_parameter(&mut self, _param: &StepParameter) -> bool { false }
}

#[cfg(test)]
mod tests {
    /// Java `!fEndGame`: a turn-8 touchdown that ends HALF 1 is a normal drive end — the argue
    /// runs (chaos_dwarf bb2025 seed 41 @0); only the FINAL half ending is the end of the game.
    #[test]
    fn a_half_one_turn_eight_touchdown_is_not_the_end_of_the_game() {
        assert!(!StepEndTurn::is_end_of_game(true, true, 1, 8, 8, false));
        assert!(!StepEndTurn::is_end_of_game(true, false, 1, 8, 8, false));
        assert!(StepEndTurn::is_end_of_game(true, false, 2, 8, 8, false), "final whistle");
        assert!(StepEndTurn::is_end_of_game(false, true, 2, 8, 8, false), "game-ending touchdown");
        assert!(!StepEndTurn::is_end_of_game(false, true, 2, 5, 5, false), "mid-half-2 touchdown");
        // Java StepEndTurn :372-377: OVERTIME on and a tie at the end of half 2 -> overtime, not
        // the end of the game; the end of half 3 always ends it.
        assert!(!StepEndTurn::is_end_of_game(true, false, 2, 8, 8, true), "tie with overtime");
        assert!(StepEndTurn::is_end_of_game(true, false, 3, 8, 8, true), "end of overtime");
    }

    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::StepAction;
    use ffb_model::enums::{Rules, PS_STANDING, PlayerState, PlayerType, PlayerGender};
    use ffb_model::model::player::Player;
    use ffb_model::model::skill_def::SkillWithValue;
    use ffb_model::types::FieldCoordinate;

    fn make_player(id: &str) -> Player {
        Player {
            id: id.into(), name: id.into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(), niggling_injuries: 0, stat_injuries: vec![],
            current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        }
    }

    fn make_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        let mut game = Game::new(home, away, Rules::Bb2025);
        game.set_turn_mode(TurnMode::Regular);
        game.home_playing = true;
        game.turn_data_home.turn_nr = 1;
        game.turn_data_away.turn_nr = 1;
        game
    }

    /// A mid-half home touchdown (turn 3) with a played Secret Weapon on each side.
    fn touchdown_with_a_secret_weapon_per_team(rules: Rules) -> Game {
        use ffb_model::enums::SkillId;
        let mut game = make_game();
        game.rules = rules;
        game.half = 1;
        game.turn_data_home.turn_nr = 3;
        game.turn_data_away.turn_nr = 3;
        game.team_home.players.push(make_player("scorer"));
        let ball_coord = FieldCoordinate::new(FIELD_WIDTH - 1, 7);
        game.field_model.set_player_coordinate("scorer", ball_coord);
        game.field_model.set_player_state("scorer", PlayerState::new(PS_STANDING));
        game.field_model.ball_coordinate = Some(ball_coord);
        game.field_model.ball_in_play = true;
        game.field_model.ball_moving = false;
        for (id, home, x) in [("sw_home", true, 5), ("sw_away", false, 20)] {
            let mut p = make_player(id);
            p.starting_skills = vec![SkillWithValue { skill_id: SkillId::SecretWeapon, value: None }];
            if home { game.team_home.players.push(p) } else { game.team_away.players.push(p) }
            game.field_model.set_player_coordinate(id, FieldCoordinate::new(x, 3));
            game.field_model.set_player_state(id, PlayerState::new(PS_STANDING));
        }
        game
    }

    fn step_ids(seq: &[SequenceStep]) -> Vec<StepId> {
        seq.iter().map(|s| s.step_id).collect()
    }

    /// Java bb2025/StepEndTurn:302-413: the `!fNextSequencePushed` block pushes the Kickoff after
    /// a touchdown (:399) BEFORE the argue-the-call dialogs (:428-451). While the away coach's
    /// dialog waits (:433, CONTINUE), InitKickoff .. EndKickoff already lie on the stack below
    /// the step (U5.1 tape verdict, agentu51_bc9 s1198838). Each answer re-enters executeStep
    /// (handleCommand :185-190, :215-216); `fNextSequencePushed` (:302-304) keeps the block from
    /// running again, so the Kickoff is pushed exactly once across the two dialogs and the final
    /// pass (:543 NEXT_STEP) pushes nothing more.
    #[test]
    fn the_kickoff_is_pushed_once_before_the_argue_the_call_dialogs() {
        use ffb_model::prompts::AgentPrompt;
        let mut game = touchdown_with_a_secret_weapon_per_team(Rules::Bb2025);
        let mut step = StepEndTurn::new();
        let mut rng = GameRng::new(0);

        let out = step.start(&mut game, &mut rng);
        assert_eq!(out.action, StepAction::Continue);
        let away = game.team_away.id.clone();
        assert!(matches!(&out.prompt, Some(AgentPrompt::ArgueTheCall { team_id, .. }) if *team_id == away),
            "the away coach is asked first, got {:?}", out.prompt);
        assert_eq!(out.pushes.len(), 1, "the Kickoff is pushed while the argue dialog waits");
        let ids = step_ids(&out.pushes[0]);
        assert_eq!(ids.first(), Some(&StepId::InitKickoff));
        assert!(ids.contains(&StepId::EndKickoff));
        assert!(step.next_sequence_pushed);
        assert!(step.remove_used_secret_weapons, "Java :400 fRemoveUsedSecretWeapons");
        assert!(!step.end_game);
        assert_eq!(game.step_sound, Some(ffb_model::model::SoundId::WHISTLE), "Java :390, with the push");

        let out = step.handle_command(
            &Action::ArgueTheCall { player_ids: vec!["sw_away".into()] }, &mut game, &mut rng);
        let home = game.team_home.id.clone();
        assert!(matches!(&out.prompt, Some(AgentPrompt::ArgueTheCall { team_id, .. }) if *team_id == home),
            "then the home coach, got {:?}", out.prompt);
        assert!(out.pushes.is_empty(), "re-entry does not push a second Kickoff");

        let out = step.handle_command(
            &Action::ArgueTheCall { player_ids: vec!["sw_home".into()] }, &mut game, &mut rng);
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.pushes.is_empty(), "the final pass pushes nothing more");
        assert_eq!(game.turn_mode, TurnMode::Setup);
    }

    /// Java bb2025/StepEndTurn:369-381 + :533-535: the end of half 2 (no overtime) only sets
    /// `fEndGame` in the block; EndGame is pushed in the tail, once.
    #[test]
    fn the_end_of_the_game_pushes_end_game_in_the_tail() {
        let mut game = make_game();
        game.server_revision = ffb_model::model::server_revision::ServerRevision::base();
        game.half = 2;
        game.turn_data_home.turn_nr = 8;
        game.turn_data_away.turn_nr = 8;
        let mut step = StepEndTurn::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(step.end_game);
        assert_eq!(out.pushes.len(), 1);
        assert_eq!(step_ids(&out.pushes[0]),
            step_ids(&crate::step::sequences::end_game_sequence_for(Rules::Bb2025, game.admin_mode)));
    }

    /// Java `removeReRollsLastingForDrive` zeroes the one-drive counters and subtracts their sum
    /// from the main pool at end of drive. Rust never did, so a Brilliant Coaching re-roll survived
    /// to the final whistle (human bb2025 seeds 1/6/10: Java `r3,3`, Rust `r3,4`).
    #[test]
    fn one_drive_rerolls_are_taken_back_out_of_the_pool_at_end_of_drive() {
        let mut game = make_game();
        game.half = 2;
        game.turn_data_home.rerolls = 4;
        game.turn_data_home.rerolls_brilliant_coaching_one_drive = 1;
        game.turn_data_away.rerolls = 5;
        game.turn_data_away.rerolls_pump_up_the_crowd_one_drive = 1;
        game.turn_data_away.reroll_show_star_one_drive = 1;

        StepEndTurn::remove_rerolls_lasting_for_drive(&mut game, true, false);
        StepEndTurn::remove_rerolls_lasting_for_drive(&mut game, false, false);

        assert_eq!(game.turn_data_home.rerolls, 3, "the Brilliant Coaching re-roll expires");
        assert_eq!(game.turn_data_home.rerolls_brilliant_coaching_one_drive, 0);
        assert_eq!(game.turn_data_away.rerolls, 3, "both one-drive sources expire together");
        assert_eq!(game.turn_data_away.rerolls_pump_up_the_crowd_one_drive, 0);
        assert_eq!(game.turn_data_away.reroll_show_star_one_drive, 0);
    }

    /// R7.3 (the cert20 census never saw `showStarReRollLost`). Java bb2025 StepEndTurn
    /// removeReRollsLastingForDrive :661-672: each expiring source is reported for its team with
    /// its count, Brilliant Coaching, then Pump Up the Crowd, then Star of the Show.
    #[test]
    fn each_expiring_one_drive_re_roll_is_reported_in_java_s_order() {
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game();
        game.half = 2;
        game.turn_data_away.rerolls = 5;
        game.turn_data_away.rerolls_brilliant_coaching_one_drive = 1;
        game.turn_data_away.rerolls_pump_up_the_crowd_one_drive = 2;
        game.turn_data_away.reroll_show_star_one_drive = 1;
        StepEndTurn::remove_rerolls_lasting_for_drive(&mut game, false, false);
        let reports: Vec<serde_json::Value> = game.report_list.get_reports().iter()
            .map(|r| r.to_json().expect("these reports have Java JSON")).collect();
        let ids: Vec<ReportId> = game.report_list.get_reports().iter().map(|r| r.get_id()).collect();
        assert_eq!(ids, vec![ReportId::BRILLIANT_COACHING_RE_ROLLS_LOST, ReportId::PUMP_UP_THE_CROWD_RE_ROLLS_LOST,
            ReportId::SHOW_STAR_RE_ROLLS_LOST]);
        let away = game.team_away.id.clone();
        let keys = ["rerollBrilliantCoachingOneDrive", "rerollPumpUpTheCrowdOneDrive", "rerollShowStarOneDrive"];
        for ((report, key), amount) in reports.iter().zip(keys).zip([1, 2, 1]) {
            assert_eq!(report["teamId"], away.as_str());
            assert_eq!(report[key], amount);
        }
        // Nothing expires, nothing is reported.
        let mut game = make_game();
        StepEndTurn::remove_rerolls_lasting_for_drive(&mut game, true, false);
        assert!(game.report_list.is_empty());
    }

    /// Java's guard: on the transition INTO half 1 the pool was just refilled from the team sheet,
    /// so the counters clear but nothing is subtracted.
    #[test]
    fn one_drive_rerolls_clear_without_subtracting_on_the_half_one_transition() {
        let mut game = make_game();
        game.half = 1;
        game.turn_data_home.rerolls = 3;
        game.turn_data_home.rerolls_brilliant_coaching_one_drive = 1;
        StepEndTurn::remove_rerolls_lasting_for_drive(&mut game, true, true);
        assert_eq!(game.turn_data_home.rerolls, 3, "nothing to subtract after the half-1 refill");
        assert_eq!(game.turn_data_home.rerolls_brilliant_coaching_one_drive, 0);
    }

    /// Regression: end-of-drive Secret Weapon send-off with argue-the-call. A played Secret Weapon
    /// (getsSentOffAtEndOfDrive) is banned unless its coach argues successfully (roll 6). On a failed
    /// argue the player is removed to the box (PS_BANNED, off-field → state string "-1,-1,Reserve");
    /// on success it stays on the pitch. The argue roll consumes one game die (dwarf seed 1 step 166:
    /// Java rolled away+home argue dice before the half-2 kickoff; Rust used to roll neither).
    #[test]
    fn secret_weapon_argue_bans_on_failure_and_keeps_on_success() {
        use ffb_model::enums::{SkillId, PS_BANNED};
        fn setup() -> (Game, StepEndTurn) {
            let mut game = make_game();
            let mut p = make_player("sw");
            p.starting_skills = vec![SkillWithValue { skill_id: ffb_model::enums::SkillId::SecretWeapon, value: None }];
            game.team_home.players.push(p);
            game.field_model.set_player_coordinate("sw", FieldCoordinate::new(5, 5));
            game.field_model.set_player_state("sw", PlayerState::new(PS_STANDING));
            game.game_result.team_result_mut(true).player_result_mut("sw").has_used_secret_weapon = true;
            (game, StepEndTurn::new())
        }
        // Find seeds whose first d6 is 6 (argue success) and 2 (argue failure).
        let mut seed_ok = 0u64;
        while GameRng::new(seed_ok).d6() != 6 { seed_ok += 1; assert!(seed_ok < 200); }
        let mut seed_fail = 0u64;
        while GameRng::new(seed_fail).d6() != 2 { seed_fail += 1; assert!(seed_fail < 200); }

        // Success: stays on the pitch, flag cleared. (penalty-0 SW → Phase A rolls no die, so the
        // argue die in Phase B is the first d6.)
        let (mut game, mut step) = setup();
        let mut rng_ok = GameRng::new(seed_ok);
        step.report_secret_weapons_used(&mut game, &mut rng_ok);
        step.argue_and_remove_secret_weapons(&mut game, &mut rng_ok);
        assert!(game.field_model.player_coordinate("sw").is_some(), "argued (6) → stays on pitch");
        assert_ne!(game.field_model.player_state("sw").unwrap().base(), PS_BANNED);
        assert!(!game.game_result.team_result_mut(true).player_result_mut("sw").has_used_secret_weapon);

        // Failure: banned to the box (off-field, PS_BANNED).
        let (mut game, mut step) = setup();
        let mut rng_fail = GameRng::new(seed_fail);
        step.report_secret_weapons_used(&mut game, &mut rng_fail);
        step.argue_and_remove_secret_weapons(&mut game, &mut rng_fail);
        // Java UtilBox.putPlayerIntoBox: the banned player sits in his box (off the pitch).
        let box_coord = game.field_model.player_coordinate("sw").expect("failed argue → in the box");
        assert!(box_coord.is_box_coordinate(), "failed argue → removed from pitch into the box: {box_coord:?}");
        assert_eq!(game.field_model.player_state("sw").unwrap().base(), PS_BANNED);
        assert!(!game.game_result.team_result_mut(true).player_result_mut("sw").has_used_secret_weapon);
    }

    /// §U1.5 ARGUE_THE_CALL_NATURAL_BAN. A natural 1 with one Biased Referee (+1): 3.2.0 bb2025
    /// `StepEndTurn.java:821` bans on the modified roll (2: no ban); 1121 / head `:817` (upstream
    /// 5f95b1d62) bans on the natural roll (1: banned).
    #[test]
    fn a_natural_one_bans_the_coach_despite_a_biased_referee_from_the_switch_on() {
        use ffb_model::inducement::inducement::Inducement as InducementModel;
        use ffb_model::model::server_revision::ServerRevision;
        let mut seed = 0u64;
        while GameRng::new(seed).d6() != 1 { seed += 1; assert!(seed < 200); }
        for (rev, banned) in [(ServerRevision::base(), false), (ServerRevision::at("0909").unwrap(), false),
                              (ServerRevision::at("1121").unwrap(), true)] {
            let mut game = make_game();
            game.server_revision = rev;
            game.team_home.players.push(make_player("sw"));
            game.turn_data_home.inducement_set.add_inducement(
                InducementModel::new("biasedRef", 1, vec![Usage::ADD_TO_ARGUE_ROLL]));
            let mut step = StepEndTurn::new();
            step.argue_the_call(&mut game, &mut GameRng::new(seed), true, &["sw".to_string()]);
            assert_eq!(game.turn_data_home.coach_banned, banned, "{rev:?}");
        }
    }

    /// The end-of-drive KO-recovery block and the Secret Weapon send-off BOTH consume game rng, and
    /// Java runs them in OPPOSITE order per edition:
    ///   bb2016 `StepEndTurn`: `recoverKnockout` (281) BEFORE `reportSecretWeaponsUsed` (364) /
    ///                         `askForArgueTheCall` (387, 395) / `removeUsedSecretWeapons` (404).
    ///   bb2025 `StepEndTurn`: report (415) / argue (427, 442) / remove (471) FIRST, then the KO
    ///                         recovery via `getFaintingCount` (478 -> 597).
    /// dwarf bb2016 seed 5 step 128: the three halftime dice are 4, 6, 3. Java spends 4 on the KO
    /// recovery (the player recovers) and 6/3 on the away/home argues (away keeps its Deathroller,
    /// home's is banned). Running the bb2025 order under bb2016 spent 4/6 on the argues and 3 on the
    /// KO recovery — the KO'd player stayed down AND the other team's Deathroller was banned.
    #[test]
    fn bb2016_recovers_knockouts_before_the_secret_weapon_argue() {
        use ffb_model::enums::{Rules, PS_KNOCKED_OUT};

        fn setup(rules: Rules) -> (Game, StepEndTurn) {
            let mut game = Game::new(test_team("home", 0), test_team("away", 0), rules);
            // A KO'd away player (needs recovering) and a home Secret Weapon (needs arguing).
            let ko = make_player("ko");
            game.team_away.players.push(ko);
            game.field_model.set_player_state("ko", PlayerState::new(PS_KNOCKED_OUT));
            let mut sw = make_player("sw");
            sw.starting_skills = vec![SkillWithValue { skill_id: ffb_model::enums::SkillId::SecretWeapon, value: None }];
            game.team_home.players.push(sw);
            game.field_model.set_player_coordinate("sw", FieldCoordinate::new(5, 5));
            game.field_model.set_player_state("sw", PlayerState::new(PS_STANDING));
            game.game_result.team_result_mut(true).player_result_mut("sw").has_used_secret_weapon = true;
            let mut step = StepEndTurn::new();
            step.new_half = true;
            (game, step)
        }

        // Order is observable through which die each mechanic consumes: give the rng a sequence whose
        // first d6 recovers a KO (4+) and whose second fails an argue (< 6). Under the bb2016 order the
        // KO recovers and the SW is banned; under the bb2025 order the dice swap roles.
        let mut seed = 0u64;
        let found = loop {
            let mut r = GameRng::new(seed);
            let (a, b) = (r.d6(), r.d6());
            if a >= 4 && b < 6 && !(b >= 4 && a < 6) { break (a, b); }
            seed += 1;
            assert!(seed < 5000, "no suitable seed");
        };
        let _ = found;

        // bb2016: KO recovery takes the FIRST die.
        let (mut game, mut step) = setup(Rules::Bb2016);
        let first = GameRng::new(seed).d6();
        let mut rng = GameRng::new(seed);
        step.recover_knockouts_and_fainting(&mut game, &mut rng, false);
        assert_eq!(rng.call_count, 1, "the KO recovery consumed exactly the first d6");
        assert!(first >= 4, "chosen seed's first d6 recovers a KO");
        assert_ne!(game.field_model.player_state("ko").unwrap().base(), PS_KNOCKED_OUT,
            "bb2016 recovers the KO with the FIRST halftime die");

        // bb2025 keeps the block AFTER the send-off, so under bb2025 the first two dice go to the
        // argue and the KO recovery reads a later one — the ordering is what this guards.
        let (mut game, mut step) = setup(Rules::Bb2025);
        let mut rng = GameRng::new(seed);
        step.report_secret_weapons_used(&mut game, &mut rng);
        step.argue_and_remove_secret_weapons(&mut game, &mut rng);
        assert!(rng.call_count >= 1, "bb2025 spends halftime dice on the argue FIRST");
        assert_eq!(game.field_model.player_state("ko").unwrap().base(), PS_KNOCKED_OUT,
            "bb2025 has not touched the KO'd player yet at this point in the step");
    }

    /// BACKLOG §M 2b(n): Java mixed/bb2025 `StepEndTurn.recoverKnockout` -- a team holding the
    /// Bugman's XXXXXX inducement (REROLL_ONES_ON_KOS) re-rolls a natural-1 KO recovery ONCE: two
    /// entries, the first with reason "Bugman's XXXXXX", the player recovering if either does.
    /// Without the inducement a 1 is final. Also `EXHAUSTED || SETUP_PREVENTED` -> RESERVE
    /// (bb2020/bb2025 only).
    #[test]
    fn bugmans_xxxxxx_re_rolls_a_natural_one_ko_recovery_once() {
        use ffb_model::enums::{PS_KNOCKED_OUT, PS_SETUP_PREVENTED};
        use ffb_model::inducement::inducement::Inducement as InducementModel;
        use ffb_model::inducement::usage::Usage;
        let mut seed = 0u64;
        let second = loop {
            let mut r = GameRng::new(seed);
            let (a, b) = (r.d6(), r.d6());
            if a == 1 && b >= 4 { break b; }
            seed += 1;
            assert!(seed < 5000, "no seed with a 1 then a recovering die");
        };
        let setup = |rules: Rules, bugman: bool| {
            let mut game = Game::new(test_team("home", 0), test_team("away", 0), rules);
            // 3.2.0: BUGMANS_KO_RECOVERY_MODIFIER drops the re-roll of ones.
            game.server_revision = ffb_model::model::server_revision::ServerRevision::base();
            game.team_home.players.push(make_player("ko"));
            game.field_model.set_player_state("ko", PlayerState::new(PS_KNOCKED_OUT));
            let mut keen = make_player("keen");
            keen.nr = 2;
            game.team_home.players.push(keen);
            game.field_model.set_player_state("keen", PlayerState::new(PS_SETUP_PREVENTED));
            if bugman {
                game.turn_data_home.inducement_set.add_inducement(
                    InducementModel::new("bugmansXXXXXX", 1, vec![Usage::REROLL_ONES_ON_KOS]));
            }
            let mut step = StepEndTurn::new();
            step.new_half = true;
            (game, step)
        };

        for rules in [Rules::Bb2020, Rules::Bb2025] {
            // With Bugman: 1 is re-rolled, the second die recovers the player.
            let (mut game, mut step) = setup(rules, true);
            let mut rng = GameRng::new(seed);
            step.recover_knockouts_and_fainting(&mut game, &mut rng, false);
            assert_eq!(rng.call_count, 2, "{rules:?}: the natural 1 is re-rolled once");
            assert_eq!(game.field_model.player_state("ko").unwrap().base(), PS_RESERVE,
                "{rules:?}: the re-rolled {second} recovers the player");
            assert_eq!(game.field_model.player_state("keen").unwrap().base(), PS_RESERVE,
                "{rules:?}: SETUP_PREVENTED is reset to RESERVE");

            // Without: the 1 stands, one die only.
            let (mut game, mut step) = setup(rules, false);
            let mut rng = GameRng::new(seed);
            step.recover_knockouts_and_fainting(&mut game, &mut rng, false);
            assert_eq!(rng.call_count, 1, "{rules:?}: no inducement, no re-roll");
            assert_eq!(game.field_model.player_state("ko").unwrap().base(), PS_KNOCKED_OUT);
        }
    }

    /// §U1.5 BUGMANS_KO_RECOVERY_MODIFIER (upstream f25ace7e0, 0909 bb2025
    /// StepEndTurn.recoverKnockout): Bugman's XXXXXX (ADD_TO_KO_RECOVERY, value 1) adds to the KO
    /// recovery roll -- a 3 recovers -- and nothing is re-rolled; at the base the same 3 stays KO.
    #[test]
    fn bugmans_xxxxxx_adds_to_ko_recovery_from_the_switch_on() {
        use ffb_model::enums::PS_KNOCKED_OUT;
        use ffb_model::inducement::inducement::Inducement as InducementModel;
        use ffb_model::inducement::usage::Usage;
        use ffb_model::model::server_revision::ServerRevision;
        let seed = (0..5000u64).find(|s| GameRng::new(*s).d6() == 3).expect("a seed rolling 3");
        for (revision, recovers) in [(ServerRevision::base(), false), (ServerRevision::at("0909").unwrap(), true)] {
            let mut game = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025);
            game.server_revision = revision;
            game.team_home.players.push(make_player("ko"));
            game.field_model.set_player_state("ko", PlayerState::new(PS_KNOCKED_OUT));
            game.turn_data_home.inducement_set.add_inducement(
                InducementModel::new("bugmansXXXXXX", 1, vec![Usage::ADD_TO_KO_RECOVERY]));
            let mut step = StepEndTurn::new();
            step.new_half = true;
            let mut rng = GameRng::new(seed);
            step.recover_knockouts_and_fainting(&mut game, &mut rng, false);
            assert_eq!(rng.call_count, 1, "one die");
            let base = game.field_model.player_state("ko").unwrap().base();
            assert_eq!(base == PS_RESERVE, recovers, "{revision:?}");
        }
    }

    /// Java's `getPlayerIds` eligibility filter is EDITION-SPECIFIC, and this step is shared:
    ///   bb2025 — `!PlayerState.REMOVED_FROM_PLAY.contains(base)`, so a CASUALTY secret weapon is
    ///            neither argued for nor banned.
    ///   bb2016 — `playerState.getBase() != PlayerState.BANNED` only, so a casualty secret weapon
    ///            IS argued for (consuming a d6) and IS set BANNED.
    /// dwarf bb2016 seed 3 step 155: the away Deathroller is a casualty at halftime; Java rolled its
    /// argue die and banned it, Rust skipped it — one fewer d6 before the half-2 kickoff, so the
    /// kickoff scatter d8 read the wrong shared-stream position.
    #[test]
    fn casualty_secret_weapon_is_argued_and_banned_only_in_bb2016() {
        use ffb_model::enums::{PS_BANNED, PS_BADLY_HURT, Rules};

        fn setup(rules: Rules) -> (Game, StepEndTurn) {
            let mut game = Game::new(test_team("home", 0), test_team("away", 0), rules);
            let mut p = make_player("sw");
            p.starting_skills = vec![SkillWithValue { skill_id: ffb_model::enums::SkillId::SecretWeapon, value: None }];
            game.team_home.players.push(p);
            // A casualty: off the pitch, BADLY_HURT.
            game.field_model.set_player_state("sw", PlayerState::new(PS_BADLY_HURT));
            game.game_result.team_result_mut(true).player_result_mut("sw").has_used_secret_weapon = true;
            (game, StepEndTurn::new())
        }

        // bb2025: the casualty is skipped entirely — no die, still a casualty.
        let (mut game, mut step) = setup(Rules::Bb2025);
        let mut rng = GameRng::new(0);
        let before = rng.call_count;
        step.report_secret_weapons_used(&mut game, &mut rng);
        step.argue_and_remove_secret_weapons(&mut game, &mut rng);
        assert_eq!(rng.call_count - before, 0, "bb2025 excludes REMOVED_FROM_PLAY from getPlayerIds");
        assert_eq!(game.field_model.player_state("sw").unwrap().base(), PS_BADLY_HURT);
    }

    /// Regression (goblin seed 2 step 250): a Stunty-Leeg Secret Weapon (penalty > 0) must roll its
    /// 2d6 ban die at the end of the game too — Java's reportSecretWeaponsUsed runs on every drive end,
    /// only the argue/remove phases are gated by !fEndGame. `report_secret_weapons_used` therefore rolls
    /// even at end-of-game; skipping it desynced the shared stream from the end-of-game KO/MVP rolls.
    #[test]
    fn end_of_game_secret_weapon_ban_roll_still_consumes_dice() {
        use ffb_model::enums::SkillId;
        let mut game = make_game();
        let mut p = make_player("sw");
        // A Secret Weapon carrying a penalty value (Stunty-Leeg send-off number, like the goblin Bombardier's 5).
        p.starting_skills = vec![SkillWithValue { skill_id: SkillId::SecretWeapon, value: Some("5".into()) }];
        game.team_home.players.push(p);
        game.field_model.set_player_coordinate("sw", FieldCoordinate::new(5, 5));
        game.field_model.set_player_state("sw", PlayerState::new(PS_STANDING));
        game.game_result.team_result_mut(true).player_result_mut("sw").has_used_secret_weapon = true;

        let mut step = StepEndTurn::new();
        let mut rng = GameRng::new(0);
        let before = rng.call_count;
        step.report_secret_weapons_used(&mut game, &mut rng);
        // 2d6 rolled for the penalty-5 Secret Weapon.
        assert_eq!(rng.call_count - before, 2, "penalty>0 Secret Weapon must roll 2d6 even at game end");
    }

    /// Regression (dwarf seed 2 i=155): a played Secret Weapon whose argue roll is a natural 1
    /// (coach-banned) must be re-rolled when the team holds a Bribery and Corruption
    /// (REROLL_ARGUE) inducement — Java StepEndTurn.argueTheCall: `canBeReRolled = roll==1 &&
    /// briberyReRoll present && hasUsesLeft; if (canBeReRolled && coachBanned) reRollArgue(...)`.
    /// The re-roll consumes the inducement use and rolls a fresh argue d6; a 6 keeps the player.
    /// Without the inducement the coach is banned on the 1. Here the first two d6 are 1 (natural
    /// one) then 6 (successful re-roll) → the SW stays on the pitch and the coach is not banned.
    #[test]
    fn seed2_bribery_and_corruption_rerolls_natural_one_argue() {
        use ffb_model::inducement::inducement::Inducement as InducementModel;
        use ffb_model::inducement::usage::Usage;
        // Seed whose first two d6 are 1 then 6.
        let mut seed = 0u64;
        loop {
            let mut r = GameRng::new(seed);
            if r.d6() == 1 && r.d6() == 6 { break; }
            seed += 1;
            assert!(seed < 100_000, "no seed with d6 sequence 1,6 found");
        }
        let mut game = make_game();
        let mut p = make_player("sw");
        p.starting_skills = vec![SkillWithValue { skill_id: ffb_model::enums::SkillId::SecretWeapon, value: None }];
        game.team_home.players.push(p);
        game.field_model.set_player_coordinate("sw", FieldCoordinate::new(5, 5));
        game.field_model.set_player_state("sw", PlayerState::new(PS_STANDING));
        game.game_result.team_result_mut(true).player_result_mut("sw").has_used_secret_weapon = true;
        // Grant the team its Bribery and Corruption argue re-roll (Java StepBuyInducements.leaveStep).
        game.turn_data_home.inducement_set.add_inducement(
            InducementModel::new("briberyAndCorruption", 1, vec![Usage::REROLL_ARGUE]));

        let mut step = StepEndTurn::new();
        let mut rng = GameRng::new(seed);
        step.report_secret_weapons_used(&mut game, &mut rng);       // penalty-0 SW: no die
        step.argue_and_remove_secret_weapons(&mut game, &mut rng);  // argue 1 → B&C reroll 6
        assert_eq!(rng.call_count, 2, "one natural-1 argue + one B&C re-roll = 2 d6");
        assert!(game.field_model.player_coordinate("sw").is_some(), "re-rolled argue (6) keeps the SW on the pitch");
        assert!(!game.turn_data_home.coach_banned, "successful re-roll → coach not banned");
        assert!(!game.game_result.team_result_mut(true).player_result_mut("sw").has_used_secret_weapon);
        assert!(!game.turn_data_home.inducement_set.has_uses_left("briberyAndCorruption"),
            "the B&C re-roll charge was consumed");
    }

    /// cert36 BC s1323272: a Biased Referee saved a natural-1 argue from the ban, so bb2025
    /// StepEndTurn.reRollArgueFailures (:561-565) asked DialogBriberyAndCorruptionParameter. The
    /// coach answered with CLIENT_CONFIRM. Java's handleCommand (:159-213) has no CLIENT_CONFIRM
    /// case: UNHANDLED_COMMAND, no executeStep, the dialog stays and nothing is rolled. Only
    /// CLIENT_USE_RE_ROLL(ARGUE_THE_CALL) answers it (:172-184); a null source declines (no die).
    /// Rust took the confirm as a decline and went on to the KO recovery and the kick-off.
    #[test]
    fn a_confirm_leaves_the_bribery_and_corruption_question_open() {
        use ffb_model::inducement::inducement::Inducement as InducementModel;
        use ffb_model::prompts::AgentPrompt;
        let mut game = make_game();
        game.team_home.players.push(make_player("sw"));
        game.turn_data_home.inducement_set.add_inducement(
            InducementModel::new("briberyAndCorruption", 1, vec![Usage::REROLL_ARGUE]));
        game.turn_data_home.inducement_set.add_inducement(
            InducementModel::new("biasedRef", 1, vec![Usage::ADD_TO_ARGUE_ROLL]));
        let mut step = StepEndTurn::new();
        step.player_ids_natural_ones = vec!["sw".into()];
        assert!(step.re_roll_argue_failures(&mut game, &mut GameRng::new(0)), "the question is asked");
        let asked = step.prompt.clone();
        assert!(matches!(asked, Some(AgentPrompt::BriberyAndCorruption { .. })));

        let mut rng = GameRng::new(0);
        let out = step.handle_command(&Action::Acknowledge, &mut game, &mut rng);
        assert_eq!(out.action, StepAction::Continue, "a confirm is unhandled");
        assert!(matches!(out.prompt, Some(AgentPrompt::BriberyAndCorruption { .. })), "the dialog stays");
        assert_eq!(rng.call_count, 0, "nothing is rolled");
        assert_eq!(step.player_ids_natural_ones, vec!["sw".to_string()], "the natural one still waits");
        assert!(game.turn_data_home.inducement_set.has_uses_left("briberyAndCorruption"));

        // The client's decline, CLIENT_USE_RE_ROLL with no source: the natural one is dropped
        // without a re-roll (:172-184).
        step.handle_command(&Action::UseReRoll { use_reroll: false }, &mut game, &mut rng);
        assert!(step.player_ids_natural_ones.is_empty(), "declined");
        assert!(game.turn_data_home.inducement_set.has_uses_left("briberyAndCorruption"), "no use spent");
    }

    #[test]
    fn blitz_mode_publishes_end_turn_and_returns_next_step() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::Blitz);
        let mut step = StepEndTurn::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::EndTurn(true))));
    }

    #[test]
    fn regular_turn_flips_home_playing_and_increments_turn_nr() {
        let mut game = make_game();
        game.turn_data_home.turn_nr = 3;
        game.turn_data_away.turn_nr = 3;
        let mut step = StepEndTurn::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        // After home's turn ends, home_playing flips to false (away's turn)
        assert!(!game.home_playing);
        // Away's turn_nr was 3, now 4
        assert_eq!(game.turn_data_away.turn_nr, 4);
        assert_eq!(game.turn_data_home.turn_nr, 3);
    }

    /// `Game::server_sounds` (Rust-only, not state): Java :386-389 sends TOUCHDOWN through the
    /// server's communication from inside the step (`sendSound(gameState, SoundId.TOUCHDOWN)`),
    /// apart from the step's own WHISTLE (:390 `getResult().setSound`). Raised on the touchdown
    /// branch only.
    #[test]
    fn a_touchdown_sends_the_touchdown_sound_apart_from_the_steps_sound() {
        let mut game = make_game();
        game.turn_mode = TurnMode::Regular;
        StepEndTurn::new().start(&mut game, &mut GameRng::new(0));
        assert!(game.server_sounds.is_empty(), "no touchdown, no server sound");

        let mut game = make_game();
        game.turn_mode = TurnMode::Regular;
        let mut step = StepEndTurn::new();
        step.touchdown = Some(true);
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(game.server_sounds, vec![ffb_model::model::SoundId::TOUCHDOWN]);
        assert_eq!(game.step_sound, Some(ffb_model::model::SoundId::WHISTLE));
    }

    /// R5.6d. Java StepEndTurn :541 updateFumbblGame (:777-785): a non-test game's regular turn
    /// end asks for FumbblRequestUpdateGamestate (the server sends it in FUMBBL mode); a test game
    /// never does.
    #[test]
    fn a_regular_turn_end_asks_for_the_fumbbl_gamestate_update() {
        let mut game = make_game();
        game.turn_mode = TurnMode::Regular;
        StepEndTurn::new().start(&mut game, &mut GameRng::new(0));
        assert!(game.fumbbl_update_pending);

        let mut game = make_game();
        game.turn_mode = TurnMode::Regular;
        game.testing = true;
        StepEndTurn::new().start(&mut game, &mut GameRng::new(0));
        assert!(!game.fumbbl_update_pending, "a test game updates nothing");
    }

    #[test]
    fn end_of_half_transitions_to_setup() {
        let mut game = make_game();
        game.turn_data_home.turn_nr = 8;
        game.turn_data_away.turn_nr = 8;
        let mut step = StepEndTurn::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(game.turn_mode, TurnMode::Setup);
    }

    /// n29 (e94e50bd3): removing Dodgy Snack at the drive end asks for the player markings
    /// update from DODGY_SNACK_MARKINGS on (StepEndTurn.java:494-497 at 0909).
    #[test]
    fn removing_dodgy_snack_updates_the_markings_from_the_switch_on() {
        for (rev, want) in [("base", false), ("0909", true)] {
            let mut game = make_game();
            game.server_revision = ffb_model::model::server_revision::ServerRevision::at(rev).unwrap();
            game.team_home.players.push(make_player("snacked"));
            game.field_model.set_player_coordinate("snacked", FieldCoordinate::new(5, 5));
            game.field_model.set_player_state("snacked", PlayerState::new(PS_STANDING));
            game.player_mut("snacked").unwrap().begin_enhancement("Dodgy Snack");
            assert!(game.player("snacked").unwrap().has_active_enhancement("Dodgy Snack"));
            game.turn_data_home.turn_nr = 8;
            game.turn_data_away.turn_nr = 8;
            StepEndTurn::new().start(&mut game, &mut GameRng::new(0));
            assert!(!game.player("snacked").unwrap().has_active_enhancement("Dodgy Snack"), "{rev}");
            assert_eq!(game.player_markings_update_pending, want, "{rev}");
        }
    }

    #[test]
    fn dodgy_snack_enhancement_cleared_at_end_of_drive() {
        use ffb_model::model::player::{STAT_MA, STAT_AV};
        // Java StepEndTurn (fNewHalf || fTouchdown) removes the Dodgy Snack enhancement (lasts
        // UNTIL_END_OF_DRIVE). A player snacked in an earlier drive must have base AV/MA restored at
        // the drive break — else the -AV lingers and its armour breaks on a roll Java survives
        // (elf seed 38 i=265). turn_nr 8 makes this end-of-turn a new half (end of drive).
        let mut game = make_game();
        game.team_home.players.push(make_player("snacked"));
        game.field_model.set_player_coordinate("snacked", FieldCoordinate::new(5, 5));
        game.field_model.set_player_state("snacked", PlayerState::new(PS_STANDING));
        {
            let p = game.player_mut("snacked").unwrap();
            p.add_temporary_stat_mod("Dodgy Snack", STAT_MA, -1);
            p.add_temporary_stat_mod("Dodgy Snack", STAT_AV, -1);
            assert_eq!(p.armour_with_modifiers(), p.armour - 1);
        }
        game.turn_data_home.turn_nr = 8;
        game.turn_data_away.turn_nr = 8;
        let mut step = StepEndTurn::new();
        step.start(&mut game, &mut GameRng::new(0));
        let p = game.player("snacked").unwrap();
        assert_eq!(p.armour_with_modifiers(), p.armour, "Dodgy Snack -AV must be cleared at drive end");
        assert!(p.temporary_stat_mods.iter().all(|(s, _, _, _, _)| s != "Dodgy Snack"),
            "Dodgy Snack stat-mods must be removed at drive end");
    }

    #[test]
    fn touchdown_resets_once_per_drive_skills() {
        use ffb_model::enums::SkillId;
        // Java StepEndTurn (bb2025:394, fTouchdown branch): resetSpecialSkillAtEndOfDrive —
        // ONCE_PER_DRIVE skills (Beer Barrel Bash!) come back after a touchdown drive. Rust ran
        // the reset only at half time, so Thorsson's keg stayed used across TD drives (dwarf
        // bb2025 seed 22 k=50: Java re-offers THROW_KEG, Rust one candidate short).
        let mut game = make_game();
        game.team_home.players.push(make_player("kegger"));
        game.team_home.players.push(make_player("scorer"));
        game.field_model.set_player_coordinate("kegger", FieldCoordinate::new(5, 5));
        game.field_model.set_player_state("kegger", PlayerState::new(PS_STANDING));
        // scorer stands in the AWAY end zone (x=25) carrying the ball → touchdown
        game.field_model.set_player_coordinate("scorer", FieldCoordinate::new(25, 7));
        game.field_model.set_player_state("scorer", PlayerState::new(PS_STANDING));
        game.field_model.ball_coordinate = Some(FieldCoordinate::new(25, 7));
        game.field_model.ball_in_play = true;
        game.field_model.ball_moving = false;
        game.player_mut("kegger").unwrap().used_skills.insert(SkillId::BeerBarrelBash);
        let mut step = StepEndTurn::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert!(!game.player("kegger").unwrap().used_skills.contains(&SkillId::BeerBarrelBash),
            "ONCE_PER_DRIVE marks must reset at a touchdown drive end");
    }

    #[test]
    fn touchdown_on_the_last_turn_of_the_game_keeps_once_per_drive_marks() {
        use ffb_model::enums::SkillId;
        // Java StepEndTurn (bb2025:369-394): `if (fNewHalf) { ... half > 1, no overtime ->
        // fEndGame = true ... } else if (fTouchdown) { ... resetSpecialSkillAtEndOfDrive(game) }`.
        // A touchdown that also ends half 2 takes the fNewHalf arm, and line 519 calls startHalf
        // only for `half == 1 || (half == 2 && drawWithOvertime)`: nothing resets ONCE_PER_DRIVE,
        // so the game ends with "Beer Barrel Bash!" still in the player's usedSkills.
        let mut game = make_game();
        game.half = 2;
        game.turn_data_home.turn_nr = 8;
        game.turn_data_away.turn_nr = 8;
        game.team_home.players.push(make_player("kegger"));
        game.team_home.players.push(make_player("scorer"));
        game.field_model.set_player_coordinate("kegger", FieldCoordinate::new(5, 5));
        game.field_model.set_player_state("kegger", PlayerState::new(PS_STANDING));
        game.field_model.set_player_coordinate("scorer", FieldCoordinate::new(25, 7));
        game.field_model.set_player_state("scorer", PlayerState::new(PS_STANDING));
        game.field_model.ball_coordinate = Some(FieldCoordinate::new(25, 7));
        game.field_model.ball_in_play = true;
        game.field_model.ball_moving = false;
        game.player_mut("kegger").unwrap().used_skills.insert(SkillId::BeerBarrelBash);
        let mut step = StepEndTurn::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(game.game_result.home.score, 1, "the touchdown itself must still count");
        assert!(game.player("kegger").unwrap().used_skills.contains(&SkillId::BeerBarrelBash),
            "a touchdown that ends the game is Java's fNewHalf arm: no ONCE_PER_DRIVE reset");
    }

    /// Java StepEndTurn: `stateMechanic.startHalf(this, half + 1)` runs inside `if (fNewHalf)`,
    /// BEFORE `if ((fNewHalf || fTouchdown) && useStarOfTheShow) { reRolls + 1;
    /// reRollShowStarOneDrive + 1; }`. A touchdown on the last turn of the half therefore grants
    /// the re-roll INTO the new half; granted before startHalf it was wiped by it.
    #[test]
    fn star_of_the_show_is_granted_after_the_new_half_starts() {
        let mut game = make_game();
        game.half = 1;
        game.turn_data_home.turn_nr = 8;
        game.turn_data_away.turn_nr = 8;
        game.team_home.players.push(make_player("scorer"));
        game.field_model.set_player_coordinate("scorer", FieldCoordinate::new(25, 7));
        game.field_model.set_player_state("scorer", PlayerState::new(PS_STANDING));
        game.field_model.ball_coordinate = Some(FieldCoordinate::new(25, 7));
        game.field_model.ball_in_play = true;
        game.field_model.ball_moving = false;
        let mut step = StepEndTurn::new();
        step.use_star_of_the_show = Some(true);
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(game.half, 2, "the half was started");
        // startHalf sets each team's re-rolls back to the team's own (0 for these teams), so
        // the one re-roll left afterwards is the grant.
        let rerolls = game.turn_data_home.rerolls + game.turn_data_away.rerolls;
        assert_eq!(rerolls, 1, "the granted re-roll survives startHalf");
    }

    #[test]
    fn touchdown_on_the_last_turn_of_half_one_resets_once_per_drive_through_start_half() {
        use ffb_model::enums::SkillId;
        // Java StepEndTurn bb2025:519-520 `if (game.getHalf() == 1 || ...) startHalf(half + 1)`
        // -> StateMechanic.resetSpecialSkillsAtHalfTime -> resetSpecialSkillAtEndOfDrive.
        let mut game = make_game();
        game.half = 1;
        game.turn_data_home.turn_nr = 8;
        game.turn_data_away.turn_nr = 8;
        game.team_home.players.push(make_player("kegger"));
        game.team_home.players.push(make_player("scorer"));
        game.field_model.set_player_coordinate("kegger", FieldCoordinate::new(5, 5));
        game.field_model.set_player_state("kegger", PlayerState::new(PS_STANDING));
        game.field_model.set_player_coordinate("scorer", FieldCoordinate::new(25, 7));
        game.field_model.set_player_state("scorer", PlayerState::new(PS_STANDING));
        game.field_model.ball_coordinate = Some(FieldCoordinate::new(25, 7));
        game.field_model.ball_in_play = true;
        game.field_model.ball_moving = false;
        game.player_mut("kegger").unwrap().used_skills.insert(SkillId::BeerBarrelBash);
        let mut step = StepEndTurn::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert!(!game.player("kegger").unwrap().used_skills.contains(&SkillId::BeerBarrelBash),
            "half time resets ONCE_PER_DRIVE marks");
    }

    #[test]
    fn sweltering_heat_faints_random_players_at_half_end() {
        use ffb_model::enums::{Weather, PS_EXHAUSTED};
        // Java StepEndTurn.getFaintingCount: under Sweltering Heat a d3 count of random on-pitch
        // players per team is knocked EXHAUSTED at the half break. d3 is always >= 1, so with plenty
        // of standing players at least one per team must faint.
        let mut game = make_game();
        game.field_model.weather = Weather::SwelteringHeat;
        for i in 0..6 {
            let hid = format!("hh{i}");
            let aid = format!("aa{i}");
            game.team_home.players.push(make_player(&hid));
            game.team_away.players.push(make_player(&aid));
            game.field_model.set_player_coordinate(&hid, FieldCoordinate::new(4 + i, 5));
            game.field_model.set_player_state(&hid, PlayerState::new(PS_STANDING));
            game.field_model.set_player_coordinate(&aid, FieldCoordinate::new(20 - i, 5));
            game.field_model.set_player_state(&aid, PlayerState::new(PS_STANDING));
        }
        game.turn_data_home.turn_nr = 8;
        game.turn_data_away.turn_nr = 8;
        let mut step = StepEndTurn::new();
        let mut rng = GameRng::new(3);
        step.start(&mut game, &mut rng);
        let exhausted = game.team_home.players.iter().chain(game.team_away.players.iter())
            .filter(|p| game.field_model.player_state(&p.id).map(|s| s.base() == PS_EXHAUSTED).unwrap_or(false))
            .count();
        assert!(exhausted >= 2, "sweltering heat should faint at least one player per team, got {exhausted}");
    }

    #[test]
    fn a_zapped_player_gets_his_original_player_back_at_the_half_end() {
        // Java bb2025 StepEndTurn.getFaintingCount :592-599: on a new half or a touchdown every
        // ZappedPlayer is replaced by getOriginalPlayer() and removed from the zapped ids
        // (replay 1965012: the frog zapped at command 1032 is a roster player again at 1125).
        use ffb_model::model::zapped_player::ZappedPlayer;
        use ffb_model::model::zapped_position::ZappedPosition;
        let mut game = make_game();
        game.team_home.players.push(make_player("frog"));
        game.field_model.set_player_coordinate("frog", FieldCoordinate::new(5, 5));
        game.field_model.set_player_state("frog", PlayerState::new(PS_STANDING));
        let original = game.player("frog").unwrap().clone();
        game.add_zapped_player(ZappedPlayer::new(original, ZappedPosition::new_bb2020("pos".into(), "frog".into())));
        assert_eq!(game.player("frog").unwrap().strength, 1);
        game.turn_data_home.turn_nr = 8;
        game.turn_data_away.turn_nr = 8;
        let mut step = StepEndTurn::new();
        let mut rng = GameRng::new(3);
        step.start(&mut game, &mut rng);
        let p = game.player("frog").unwrap();
        assert_eq!(p.strength, 3);
        assert!(!p.zapped);
        assert!(game.zapped_players.is_empty());
    }

    /// Java bb2025 StepEndTurn.getFaintingCount :595-597 adds the original player to
    /// `unzappedPlayers`, and mixed/ReportTurnEnd.toJsonValue :126-130 writes
    /// `unzappedPlayer.toJsonValue()` — the whole RosterPlayer (`playerKind`, stats, skillArray, ...),
    /// not `{"playerId":..}` (BC tape s1198790 report 682).
    #[test]
    fn the_turn_end_report_writes_the_whole_unzapped_player() {
        use ffb_model::model::zapped_player::ZappedPlayer;
        use ffb_model::model::zapped_position::ZappedPosition;
        let mut game = make_game();
        game.team_home.players.push(make_player("frog"));
        game.field_model.set_player_coordinate("frog", FieldCoordinate::new(5, 5));
        game.field_model.set_player_state("frog", PlayerState::new(PS_STANDING));
        let original = game.player("frog").unwrap().clone();
        game.add_zapped_player(ZappedPlayer::new(original, ZappedPosition::new_bb2020("pos".into(), "frog".into())));
        game.turn_data_home.turn_nr = 8;
        game.turn_data_away.turn_nr = 8;
        StepEndTurn::new().start(&mut game, &mut GameRng::new(3));
        let report = game.report_list.get_reports().iter()
            .filter_map(|r| r.to_json())
            .find(|j| j["reportId"] == "turnEnd")
            .expect("turnEnd report");
        let expected = game.player("frog").unwrap().to_json_value(game.rules).unwrap();
        assert_eq!(report["unzapArray"], serde_json::json!([expected]));
        assert_eq!(report["unzapArray"][0]["playerKind"], "rosterPlayer");
        assert_eq!(report["unzapArray"][0]["strength"], 3);
    }

    #[test]
    fn touchdown_increments_home_score_and_transitions_to_setup() {
        let mut game = make_game();
        game.team_home.players.push(make_player("scorer"));
        let ball_coord = FieldCoordinate::new(FIELD_WIDTH - 1, 7);
        game.field_model.set_player_coordinate("scorer", ball_coord);
        game.field_model.set_player_state("scorer", PlayerState::new(PS_STANDING));
        game.field_model.ball_coordinate = Some(ball_coord);
        game.field_model.ball_in_play = true;
        game.field_model.ball_moving = false;

        let mut step = StepEndTurn::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(game.game_result.home.score, 1);
        assert_eq!(game.game_result.home.player_results.get("scorer").map(|r| r.touchdowns), Some(1),
            "Java credits the scorer's PlayerResult.touchdowns");
        assert_eq!(game.turn_mode, TurnMode::Setup);
        assert_eq!(step.touchdown_player_id.as_deref(), Some("scorer"));
        // Java `else if (fTouchdown) { setBallCoordinate(null); setBallInPlay(false); }`.
        assert_eq!(game.field_model.ball_coordinate, None);
        assert!(!game.field_model.ball_in_play);
    }

    /// §Q3.1 Java bb2016 StepEndTurn:325-330: a sudden-death touchdown in half 3 takes the ball off
    /// the pitch and pushes EndGame. Rust left it in the end zone (bb2016 overtime seed 20).
    #[test]
    fn a_sudden_death_touchdown_clears_the_ball_and_ends_the_game() {
        let mut game = make_game();
        game.rules = Rules::Bb2016;
        game.half = 3;
        game.team_home.players.push(make_player("scorer"));
        let ball_coord = FieldCoordinate::new(FIELD_WIDTH - 1, 7);
        game.field_model.set_player_coordinate("scorer", ball_coord);
        game.field_model.set_player_state("scorer", PlayerState::new(PS_STANDING));
        game.field_model.ball_coordinate = Some(ball_coord);
        game.field_model.ball_in_play = true;
        game.field_model.ball_moving = false;

        let mut step = StepEndTurn::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(game.field_model.ball_coordinate, None);
        assert!(!game.field_model.ball_in_play);
        assert!(out.pushes.iter().flatten().any(|s| s.step_id == StepId::PenaltyShootout),
            "a half-3 touchdown pushes the EndGame sequence");
    }

    /// Java StepEndTurn: a touchdown by an UNUSED Star of the Show scorer shows a SkillUse dialog
    /// and waits; accepting marks the skill used and grants +1 team re-roll and +1 one-drive
    /// show-star re-roll to the team whose turn ended (Count Luthor, khemri vs lizardman bb2025).
    #[test]
    fn star_of_the_show_is_offered_on_a_touchdown_and_grants_a_drive_reroll() {
        use ffb_model::enums::SkillId;
        use ffb_model::model::skill_def::SkillWithValue;
        let mut game = make_game();
        let mut scorer = make_player("scorer");
        scorer.starting_skills.push(SkillWithValue::new(SkillId::StarOfTheShow));
        game.team_home.players.push(scorer);
        let ball_coord = FieldCoordinate::new(FIELD_WIDTH - 1, 7);
        game.field_model.set_player_coordinate("scorer", ball_coord);
        game.field_model.set_player_state("scorer", PlayerState::new(PS_STANDING));
        game.field_model.ball_coordinate = Some(ball_coord);
        game.field_model.ball_in_play = true;
        game.field_model.ball_moving = false;
        let rerolls_before = game.turn_data_home.rerolls;

        let mut step = StepEndTurn::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(matches!(out.prompt, Some(ffb_model::prompts::AgentPrompt::SkillUse { .. })),
            "expected the Star of the Show dialog, got {:?}", out.prompt);
        assert_eq!(game.game_result.home.score, 0, "nothing is applied before the answer");

        let out = step.handle_command(
            &Action::UseSkill { skill_id: SkillId::StarOfTheShow, use_skill: true },
            &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(game.game_result.home.score, 1);
        assert_eq!(game.turn_data_home.rerolls, rerolls_before + 1);
        assert_eq!(game.turn_data_home.reroll_show_star_one_drive, 1);
        assert!(game.player("scorer").unwrap().used_skills.contains(&SkillId::StarOfTheShow));
    }

    #[test]
    fn touchdown_increments_away_score() {
        let mut game = make_game();
        game.home_playing = false;
        game.team_away.players.push(make_player("scorer2"));
        let ball_coord = FieldCoordinate::new(0, 7);
        game.field_model.set_player_coordinate("scorer2", ball_coord);
        game.field_model.set_player_state("scorer2", PlayerState::new(PS_STANDING));
        game.field_model.ball_coordinate = Some(ball_coord);
        game.field_model.ball_in_play = true;
        game.field_model.ball_moving = false;

        let mut step = StepEndTurn::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(game.game_result.away.score, 1);
        assert_eq!(game.game_result.home.score, 0);
        assert_eq!(game.turn_mode, TurnMode::Setup);
    }

    #[test]
    fn additional_assist_not_cleared_before_team_plays_a_turn() {
        // The kickoff->turn-1 transition can run StepEndTurn with turn_mode=Regular but the acting
        // team's turn_nr still 0 (it never took a turn). It must NOT clear that team's Cheering Fans
        // additional assist — the assist lasts until the team actually plays and ends its turn.
        // (Discriminator is the acting team's turn_nr, not turn_started: a turn played only via a
        // deselecting ThrowTeamMate leaves turn_started=false yet must still clear at its end.)
        let mut game = make_game();
        game.home_playing = false; // away = the "acting"/kicking team at the transition
        game.set_turn_mode(TurnMode::Regular);
        game.turn_data_away.turn_nr = 0; // away has not taken a turn yet
        game.away_additional_assists = 1;
        let mut step = StepEndTurn::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(game.away_additional_assists, 1, "assist must survive before the team plays a turn");
    }

    #[test]
    fn additional_assist_cleared_at_real_turn_end_even_without_turn_started() {
        // A turn played only via a deselecting ThrowTeamMate never sets turn_started, but the acting
        // team's turn_nr is >= 1, so its Cheering Fans assist MUST be cleared at that turn's end
        // (underworld seed 26 regression: else a stale +1 inflated a later block's dice count).
        let mut game = make_game();
        game.home_playing = true;
        game.set_turn_mode(TurnMode::Regular);
        game.turn_data_home.turn_nr = 1;
        game.turn_data_home.turn_started = false; // deselecting-TTM turn: never set true
        game.home_additional_assists = 1;
        let mut step = StepEndTurn::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(game.home_additional_assists, 0, "assist must clear at a real turn end (turn_nr>=1)");
    }

    #[test]
    fn additional_assist_cleared_at_real_turn_end() {
        let mut game = make_game();
        game.home_playing = false;
        game.set_turn_mode(TurnMode::Regular);
        game.turn_data_away.turn_started = true; // away actually played this turn
        game.away_additional_assists = 1;
        let mut step = StepEndTurn::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(game.away_additional_assists, 0, "assist cleared at a real (started) turn end");
    }

    #[test]
    fn kickoff_mode_transitions_to_regular_and_flips_team() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::Kickoff);
        game.turn_data_away.turn_nr = 2;
        let mut step = StepEndTurn::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(game.turn_mode, TurnMode::Regular);
        // Home was playing, so now away is playing
        assert!(!game.home_playing);
        // Away's turn_nr incremented
        assert_eq!(game.turn_data_away.turn_nr, 3);
        assert!(game.turn_data_away.first_turn_after_kickoff);
    }

    #[test]
    fn start_turn_resets_both_turn_data() {
        let mut game = make_game();
        game.turn_data_home.blitz_used = true;
        game.turn_data_away.foul_used = true;
        let mut step = StepEndTurn::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert!(!game.turn_data_home.blitz_used);
        assert!(!game.turn_data_away.foul_used);
    }

    /// Java `Game.startTurn()` clears far more than the two TurnData objects: it also
    /// resets pass_coordinate, acting_player, thrower/defender ids+actions,
    /// waiting_for_opponent, timeout flags, concession_possible and last_defender_id.
    /// A prior translation only called `turn_data_{home,away}.reset_for_turn()`, leaving
    /// stale acting-player/defender/thrower state from the ended turn.
    #[test]
    fn start_turn_clears_acting_player_defender_and_thrower_state() {
        let mut game = make_game();
        game.acting_player.player_id = Some("stale_actor".into());
        game.defender_id = Some("stale_defender".into());
        game.thrower_id = Some("stale_thrower".into());
        game.pass_coordinate = Some(FieldCoordinate::new(3, 3));
        game.waiting_for_opponent = true;
        game.timeout_possible = true;

        let mut step = StepEndTurn::new();
        step.start(&mut game, &mut GameRng::new(0));

        assert!(game.acting_player.player_id.is_none(), "acting_player must be cleared by startTurn()");
        assert!(game.defender_id.is_none(), "defender_id must be cleared by startTurn()");
        assert!(game.thrower_id.is_none(), "thrower_id must be cleared by startTurn()");
        assert!(game.pass_coordinate.is_none(), "pass_coordinate must be cleared by startTurn()");
        assert!(!game.waiting_for_opponent, "waiting_for_opponent must be cleared by startTurn()");
        assert!(!game.timeout_possible, "timeout_possible must be cleared by startTurn()");
    }

    #[test]
    fn set_parameter_returns_false() {
        let mut step = StepEndTurn::new();
        assert!(!step.set_parameter(&StepParameter::EndTurn(true)));
        assert!(!step.set_parameter(&StepParameter::AdminMode(true)));
    }

    #[test]
    fn check_end_of_half_requires_both_teams_at_8() {
        let mut game = make_game();
        game.turn_data_home.turn_nr = 8;
        game.turn_data_away.turn_nr = 7;
        assert!(!StepEndTurn::check_end_of_half(&game));
        game.turn_data_away.turn_nr = 8;
        assert!(StepEndTurn::check_end_of_half(&game));
    }

    /// How many argue dice a TEAM rolls is edition-specific.
    /// bb2025 `StepEndTurn` keeps a `playerIdsArgued` set and `playersForArgue` excludes anyone
    /// already argued, so `askForArgueTheCall` re-fires until the team has no un-argued secret
    /// weapon left — one d6 per eligible player. bb2016 `StepEndTurn` has no such tracking:
    /// `askForArgueTheCall` is guarded by `fArgueTheCallChoice{Home,Away} == null` so it fires ONCE
    /// per team, and `argueTheCall(team, playerIds)` rolls only for the ids the CLIENT named —
    /// ParityRunner names exactly one (`playerIds[0]`). Rust looped in both editions, so a goblin
    /// mirror (Fanatic + Bombardier per team) drew 4 argue d6 where Java drew 2 and the halftime
    /// kickoff read the wrong stream position (goblin bb2016 seed 1 i=124).
    #[test]
    fn bb2016_argues_once_per_team_bb2025_argues_every_secret_weapon() {
        use ffb_model::enums::SkillId;

        fn setup(rules: Rules) -> (Game, StepEndTurn) {
            let mut game = Game::new(test_team("home", 0), test_team("away", 0), rules);
            for (i, id) in ["sw1", "sw2"].iter().enumerate() {
                let mut p = make_player(id);
                p.starting_skills = vec![SkillWithValue { skill_id: SkillId::SecretWeapon, value: None }];
                game.team_home.players.push(p);
                game.field_model.set_player_coordinate(id, FieldCoordinate::new(5, 5 + i as i32));
                game.field_model.set_player_state(id, PlayerState::new(PS_STANDING));
                game.game_result.team_result_mut(true).player_result_mut(id).has_used_secret_weapon = true;
            }
            (game, StepEndTurn::new())
        }

        // A seed whose first two d6 are neither 6 (success) nor 1 (coach ban), so nothing short-circuits.
        let seed = (0u64..10_000)
            .find(|s| {
                let mut r = GameRng::new(*s);
                matches!(r.d6(), 2..=5) && matches!(r.d6(), 2..=5)
            })
            .expect("some seed yields two mid d6");

        let (mut game, mut step) = setup(Rules::Bb2025);
        let mut rng = GameRng::new(seed);
        let before = rng.call_count;
        step.argue_and_remove_secret_weapons(&mut game, &mut rng);
        assert_eq!(rng.call_count - before, 2,
            "bb2025 re-fires the dialog until every eligible secret weapon has been argued");
    }

    /// NEVER_REACHED bb2025 dialog briberyAndCorruptionReRoll. Java bb2025/StepEndTurn.java: the secret-weapon
    /// argue (:807-842) rolls a natural 1 that a Biased Referee (ADD_TO_ARGUE_ROLL) keeps from
    /// banning the coach (isCoachBanned(modifiedRoll)), so with a Bribery and Corruption use left
    /// the player goes on `playerIdsNaturalOnes`; `reRollArgueFailures` (:551-565) then shows
    /// `DialogBriberyAndCorruptionParameter(team.getId())` for the one player whose roll was
    /// modified. CLIENT_USE_RE_ROLL (ARGUE_THE_CALL) answers it (:172-184): the list is cleared and,
    /// with source BRIBERY_AND_CORRUPTION and a use left, `reRollArgue` spends the use, reports
    /// USED and argues again; any other source declines without a die.
    #[test]
    fn a_natural_one_saved_by_a_biased_ref_asks_for_the_bribery_and_corruption_re_roll() {
        use ffb_model::dialog::dialog_id::DialogId;
        use ffb_model::dialog::dialog_parameter_factory::DialogParameter;
        use ffb_model::inducement::inducement::Inducement as InducementModel;
        use ffb_model::prompts::AgentPrompt;
        use ffb_model::report::report_id::ReportId;
        let built = crate::step::driver::make_step_for(StepId::EndTurn, Rules::Bb2025);
        assert!(built.type_name().contains("::bb2025::step_end_turn::"), "{}", built.type_name());
        let mut seed = 0u64;
        loop {
            let mut r = GameRng::new(seed);
            if r.d6() == 1 && r.d6() == 6 { break; }
            seed += 1;
            assert!(seed < 100_000, "no seed with d6 sequence 1,6 found");
        }
        for accept in [true, false] {
            let mut game = make_game();
            game.rules = Rules::Bb2025;
            // The in-repo Java is 3.2.0 (:821 `isCoachBanned(modifiedRoll)`). From the
            // ARGUE_THE_CALL_NATURAL_BAN switch on (upstream 5f95b1d62) a natural 1 always bans,
            // so it is re-rolled at once (:832-833) and this dialog is not shown: see
            // `a_natural_one_bans_the_coach_despite_a_biased_referee_from_the_switch_on`.
            game.server_revision = ffb_model::model::server_revision::ServerRevision::base();
            game.team_home.players.push(make_player("sw"));
            game.field_model.set_player_coordinate("sw", FieldCoordinate::new(5, 5));
            game.field_model.set_player_state("sw", PlayerState::new(PS_STANDING));
            game.game_result.team_result_mut(true).player_result_mut("sw").has_used_secret_weapon = true;
            game.turn_data_home.inducement_set.add_inducement(
                InducementModel::new("briberyAndCorruption", 1, vec![Usage::REROLL_ARGUE]));
            game.turn_data_home.inducement_set.add_inducement(
                InducementModel::new("biasedRef", 1, vec![Usage::ADD_TO_ARGUE_ROLL]));
            let mut step = StepEndTurn::new();
            let mut rng = GameRng::new(seed);

            // The argue: natural 1, +1 Biased Referee = 2: failed, no ban, re-rollable.
            step.argue_the_call(&mut game, &mut rng, true, &["sw".to_string()]);
            assert_eq!(rng.call_count, 1);
            assert_eq!(step.player_ids_natural_ones, vec!["sw".to_string()]);
            assert!(!game.turn_data_home.coach_banned);
            assert!(game.report_list.has_report(ReportId::ARGUE_THE_CALL));
            assert!(game.game_result.team_result_mut(true).player_result_mut("sw").has_used_secret_weapon);

            // The dialog.
            assert!(step.re_roll_argue_failures(&mut game, &mut rng), "the step waits");
            match &game.dialog_parameter {
                Some(DialogParameter::BriberyAndCorruption(p)) => assert_eq!(p.team_id.as_deref(), Some("home")),
                other => panic!("no briberyAndCorruptionReRoll dialog: {other:?}"),
            }
            assert_eq!(game.dialog_id, Some(DialogId::BRIBERY_AND_CORRUPTION_RE_ROLL));
            assert_eq!(step.prompt, Some(AgentPrompt::BriberyAndCorruption { team_id: "home".into() }));
            assert_eq!(rng.call_count, 1, "no die before the answer");
            assert!(!game.report_list.has_report(ReportId::BRIBERY_AND_CORRUPTION_RE_ROLL));

            // The answer.
            step.handle_command(&Action::UseReRoll { use_reroll: accept }, &mut game, &mut rng);
            assert!(step.player_ids_natural_ones.is_empty(), "accept={accept}");
            if accept {
                assert!(!game.turn_data_home.inducement_set.has_uses_left("briberyAndCorruption"));
                assert!(game.report_list.has_report(ReportId::BRIBERY_AND_CORRUPTION_RE_ROLL));
                assert!(!game.game_result.team_result_mut(true).player_result_mut("sw").has_used_secret_weapon,
                    "the re-rolled argue (6) succeeds");
                assert!(!game.turn_data_home.coach_banned);
            } else {
                assert!(game.turn_data_home.inducement_set.has_uses_left("briberyAndCorruption"));
                assert!(!game.report_list.has_report(ReportId::BRIBERY_AND_CORRUPTION_RE_ROLL));
            }
        }
    }
}
