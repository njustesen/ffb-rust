/// Port of `com.fumbbl.ffb.server.util.UtilServerInjury`.
///
/// Provides `handle_injury()` (the main entry point for all injury resolution)
/// and the `drop_player()` family (place player prone + ball handling).
use ffb_model::enums::{
    ApothecaryMode, ApothecaryStatus, PlayerState, SendToBoxReason, SeriousInjuryKind,
    PS_KNOCKED_OUT, PS_PRONE, PS_RIP, PS_RESERVE, PS_SERIOUS_INJURY, PS_STUNNED,
};
use ffb_model::model::SoundId;
use ffb_model::types::FieldCoordinate;
use ffb_model::util::rng::GameRng;
use ffb_model::model::game::Game;
use ffb_model::model::property::named_properties::NamedProperties;
use crate::injury::{InjuryContext, InjuryResult, InjuryTypeServer};
use crate::step::framework::{CatchScatterThrowInMode, StepParameter};

// ── handle_injury ─────────────────────────────────────────────────────────────

/// Full port of `UtilServerInjury.handleInjury()`.
///
/// Delegates dice rolling to `injury_type.handle_injury()`, then runs
/// `evaluate_injury_context()` (serious injury, stun→KO, apothecary, send-to-box, sound).
pub fn handle_injury(
    game: &Game,
    rng: &mut GameRng,
    injury_type: &mut dyn InjuryTypeServer,
    attacker_id: Option<&str>,
    defender_id: &str,
    coord: FieldCoordinate,
    from_coord: Option<FieldCoordinate>,
    old_result: Option<&InjuryResult>,
    apo_mode: ApothecaryMode,
) -> InjuryResult {
    // Java lines 72–76: ball-and-chain players always get armor broken
    // (failedArmourPlacesProne AND defender has placedProneCausesInjuryRoll)
    if injury_type.failed_armour_places_prone() {
        if let Some(defender) = game.player(defender_id) {
            if defender.has_skill_property(NamedProperties::PLACED_PRONE_CAUSES_INJURY_ROLL) {
                injury_type.injury_context_mut().armor_broken = true;
            }
        }
    }

    let old_ctx = old_result.map(|r| r.injury_context());
    injury_type.handle_injury(game, rng, attacker_id, defender_id, coord, from_coord, old_ctx, apo_mode);

    // Java :88-92: `if (injuryResult.handleIgnoringArmourBreaks(pStep, pDefender, game))
    // pInjuryType.injuryContext().setModifiedInjuryContext(null)` -- a broken armour (with an
    // armour roll) on a defender with ignoreFirstArmourBreak becomes PRONE and the card named by
    // the property's source (Lucky Charm) is used up (InjuryResult :183-190). The deactivation
    // itself waits for the report (`pending_card_deactivation`).
    {
        let ctx = injury_type.injury_context();
        let source = if ctx.armor_broken && ctx.armor_roll.is_some() {
            game.player(defender_id)
                .filter(|p| p.has_skill_property(NamedProperties::IGNORE_FIRST_ARMOUR_BREAK))
                .map(|p| p.get_source(NamedProperties::IGNORE_FIRST_ARMOUR_BREAK).map(str::to_string))
        } else {
            None
        };
        if let Some(source) = source {
            let ctx = injury_type.injury_context_mut();
            ctx.armor_broken = false;
            ctx.injury = Some(ffb_model::enums::PlayerState::new(ffb_model::enums::PS_PRONE));
            ctx.modified_injury_context = None;
            ctx.pending_card_deactivation = source
                .and_then(|s| ffb_model::factory::card_factory::for_name_in(game.rules, &s).ok().flatten());
        }
    }

    // Java: InjuryType.isCausedByOpponent()/isWorthSpps() — propagate onto the context(s) so
    // InjuryResult::apply_to can gate casualty-SPP awarding and opponent-casualty counting.
    // Previously never set in production (only in this module's own tests), so casualty SPPs
    // and opponent-casualty stat counters were never awarded for any injury type.
    let is_caused_by_opponent = injury_type.is_caused_by_opponent();
    let is_worth_spps = injury_type.is_worth_spps();
    injury_type.injury_context_mut().is_caused_by_opponent = is_caused_by_opponent;
    injury_type.injury_context_mut().is_worth_spps = is_worth_spps;
    // Java: StepApothecary gates its pre-regeneration handleRegeneration on injuryType.canUseApo();
    // persist it on the context so the step can honour it (false for EatPlayer et al.).
    let can_use_apo_flag = injury_type.can_use_apo();
    injury_type.injury_context_mut().can_use_apo = can_use_apo_flag;

    // Capture flags before any mutable borrow of the context
    let flags = InjuryTypeFlags {
        stun_is_ko: injury_type.stun_is_treated_as_ko(),
        can_use_apo: injury_type.can_use_apo(),
        send_to_box_reason: injury_type.send_to_box_reason(),
        should_play_fall_sound: injury_type.should_play_fall_sound(),
    };

    // Java line 93: evaluateInjuryContext on primary context
    evaluate_injury_context(&flags, defender_id, injury_type.injury_context_mut(), game);

    // Java lines 95–97: if modified injury context present, evaluate it too
    let has_modified = injury_type.injury_context().modified_injury_context.is_some();
    if has_modified {
        let mut modified = injury_type.injury_context_mut().modified_injury_context.take().unwrap();
        modified.is_caused_by_opponent = is_caused_by_opponent;
        modified.is_worth_spps = is_worth_spps;
        evaluate_injury_context(&flags, defender_id, &mut modified, game);
        injury_type.injury_context_mut().modified_injury_context = Some(modified);
    }

    // Store the injury type's simple class name for post-hoc checks (e.g. isBlock()).
    let type_name = injury_type.java_class_name();
    if !type_name.is_empty() {
        injury_type.injury_context_mut().injury_type_name = Some(type_name.to_string());
    }
    let report_name = injury_type.java_type_name();
    if !report_name.is_empty() {
        injury_type.injury_context_mut().java_type_name = Some(report_name.to_string());
        if let Some(m) = injury_type.injury_context_mut().modified_injury_context.as_mut() {
            m.java_type_name = Some(report_name.to_string());
        }
    }

    let knocked_out = injury_type.injury_context().is_knocked_out();
    let rip = injury_type.injury_context().injury
        .map(|s| s.base() == PS_RIP).unwrap_or(false);

    InjuryResult {
        injury_context: injury_type.injury_context().clone(),
        knocked_out,
        rip,
        already_reported: false,
        pre_regeneration: true,
        uid: InjuryResult::next_uid(),
    }
}

/// Captured injury-type flags passed into `evaluate_injury_context()` to avoid
/// re-borrowing the trait object while we hold a `&mut InjuryContext`.
struct InjuryTypeFlags {
    stun_is_ko: bool,
    can_use_apo: bool,
    send_to_box_reason: Option<SendToBoxReason>,
    should_play_fall_sound: bool,
}

/// The TurnData whose turn number a KO / casualty / reserve is sent to the box at.
/// 3.2.0 `UtilServerInjury.java:137`: `game.getTurnData()`. §U1.5
/// BOMB_SEND_TO_BOX_TURN_OF_BOMBARDIER (upstream 54217e7bb, 0909 `UtilServerInjury.java:141-153`):
/// during a bomb turn with an original bombardier (PassState), the TurnData of the bombardier's
/// team (home if the home team has him, else away).
fn send_to_box_turn_data(game: &Game) -> &ffb_model::model::turn_data::TurnData {
    if game.server_revision.is_on(ffb_model::model::server_revision::sw::BOMB_SEND_TO_BOX_TURN_OF_BOMBARDIER)
        && game.turn_mode.is_bomb_turn() {
        if let Some(orig) = game.original_bombardier.as_deref().filter(|s| !s.is_empty()) {
            return if game.team_home.has_player(orig) { &game.turn_data_home } else { &game.turn_data_away };
        }
    }
    game.turn_data()
}

/// Port of `UtilServerInjury.evaluateInjuryContext()` (Java lines 103–161).
///
/// Interprets the injury context after dice have been rolled:
/// 1. Serious injury sub-table (if casualty tier = SERIOUS_INJURY)
/// 2. Stun → KO conversion (skill or injury-type flag)
/// 3. Apothecary eligibility
/// 4. Send-to-box turn/half/reason
/// 5. Sound effect
fn evaluate_injury_context(
    flags: &InjuryTypeFlags,
    defender_id: &str,
    ctx: &mut InjuryContext,
    game: &Game,
) {
    let defender = game.player(defender_id);

    // Java lines 106–113: serious injury sub-table
    if ctx.is_serious_injury() {
        // Java: `rollMechanic.interpretSeriousInjuryRoll(game, injuryContext)` — the EDITION
        // mechanic, not a fixed table. Rust called a local BB2025-only helper here, so a BB2020
        // game never reached `bb2020::RollMechanic::map_si_roll`: it neither applied the BB2020
        // table + casualty modifiers, nor — when the rolled injury cannot reduce a stat the
        // defender still has — did Java's `Collections.shuffle(injuriesWithReduceableStats)`
        // remap. That shuffle draws from the SHARED java.util.Collections stream, so the missing
        // draws desynced every later shuffle: ogre bb2020 seed 91 then picked prayer 10 at the
        // Cheering Fans where Java (four draws further along) picked 4 = Iron Man, and Java's h01
        // carried +1 AV from i=227 on.
        let mechanic = crate::mechanic::roll_mechanic_for(game.rules);
        ctx.serious_injury = mechanic.interpret_serious_injury_roll(game, ctx);
        // Java: requiresSecondCasualtyRoll (Decay skill) → `interpretSeriousInjuryRoll(game, ctx,
        // true)`. Only the bb2016 mechanic actually reads `casualtyRollDecay`; bb2020/bb2025
        // delegate to the primary roll (RollMechanic.java:122-123).
        // `requiresSecondCasualtyRoll` is registered by `skill/bb2016/Decay.java:28` ONLY;
        // `skill/mixed/Decay.java` (@RulesCollection BB2020 + BB2025) registers just
        // cancelsAllowsRaisingLineman. So the edition-aware accessor is mandatory here — the
        // agnostic `has_skill_property` reports the property for a BB2020 Decay player and Rust
        // then ran a decay interpretation Java never runs. In BB2020 that interpretation delegates
        // to the primary one, which re-enters `map_si_roll` and takes a SECOND
        // `Collections.shuffle` off the shared per-game stream. Measured on nurgle bb2020 seed 81:
        // Rust shuffled 5,5,16 where Java shuffled 5,16, so Rust's Cheering-Fans pick was 8 draws
        // in against Java's 4 — Rust drew Stiletto, Java drew Bad Habits, and Bad Habits' D3 then
        // desynced the DICE stream too (every roll one position early from i=~43 on).
        // `SkillId::properties_for` already models the split correctly; only this call site was
        // asking the wrong question.
        if defender.map(|d| d.has_skill_property_in(game.rules, NamedProperties::REQUIRES_SECOND_CASUALTY_ROLL)).unwrap_or(false) {
            ctx.serious_injury_decay = mechanic.interpret_serious_injury_roll_decay(game, ctx, true);
        }
    }

    // Java lines 115–118: stun → KO conversion
    let convert_stun = flags.stun_is_ko
        || defender.map(|d| d.has_skill_property(NamedProperties::CONVERT_STUN_TO_KO)).unwrap_or(false);
    if convert_stun {
        if let Some(s) = ctx.injury {
            if s.base() == PS_STUNNED {
                ctx.injury = Some(PlayerState::new(PS_KNOCKED_OUT));
            }
        }
    }

    // Java lines 120–133: apothecary eligibility
    // Java reads `injuryContext.getPlayerState()` -- the WORSE of the casualty and Decay's second
    // roll -- for every test here and for `setSufferedInjury` (the blood spot's injury): nurgle
    // bb2016 seed 12 i=129, a Decay casualty BH then SI, Java blood spot 7 (SI), Rust 6 (BH).
    if let Some(state) = ctx.get_player_state() {
        if state.base() == PS_KNOCKED_OUT || state.is_casualty() {
            ctx.suffered_injury = Some(state);
            let is_ball_and_chain = state.base() == PS_KNOCKED_OUT
                && defender.map(|d| d.has_skill_property(NamedProperties::PLACED_PRONE_CAUSES_INJURY_ROLL)).unwrap_or(false);

            if !flags.can_use_apo || is_ball_and_chain {
                ctx.apothecary_status = ApothecaryStatus::NoApothecary;
            } else {
                let can = defender
                    .map(|d| can_use_apo_for_edition(game, d, state))
                    .unwrap_or(false);
                ctx.apothecary_status = if can {
                    ApothecaryStatus::DoRequest
                } else {
                    ApothecaryStatus::NoApothecary
                };
            }
        }
    }

    // Java lines 136–141: send-to-box turn/half/reason
    if ctx.is_knocked_out() || ctx.is_casualty() || ctx.is_reserve() {
        ctx.send_to_box_turn = send_to_box_turn_data(game).turn_nr;
        ctx.send_to_box_half = game.half;
        ctx.send_to_box_reason = flags.send_to_box_reason;
    }

    // Java lines 143–161: sound effect
    if let Some(state) = ctx.injury {
        ctx.sound = Some(match state.base() {
            b if b == PS_RIP => SoundId::RIP,
            b if b == PS_SERIOUS_INJURY || state.is_casualty() => SoundId::INJURY,
            b if b == PS_KNOCKED_OUT => SoundId::KO,
            _ => {
                if flags.should_play_fall_sound { SoundId::FALL } else { return }
            }
        });
    }
}


/// Dispatch `InjuryMechanic.canUseApo()` to the appropriate edition mechanic.
fn can_use_apo_for_edition(game: &Game, defender: &ffb_model::model::player::Player, state: PlayerState) -> bool {
    use ffb_model::enums::Rules;
    use ffb_mechanics::injury_mechanic::InjuryMechanic as InjuryMechanicTrait;
    match game.rules {
        Rules::Bb2016 => ffb_mechanics::bb2016::injury_mechanic::InjuryMechanic::new().can_use_apo(game, defender, state),
        Rules::Bb2020 => ffb_mechanics::bb2020::injury_mechanic::InjuryMechanic::new().can_use_apo(game, defender, state),
        Rules::Bb2025 | Rules::Common => ffb_mechanics::bb2025::injury_mechanic::InjuryMechanic::new().can_use_apo(game, defender, state),
    }
}

// ── handle_regeneration ───────────────────────────────────────────────────────

/// Port of `UtilServerInjury.handleRegeneration()`.
///
/// Returns `true` if the player regenerated (casualty → reserve).
/// Callers must update the injury context themselves if needed.
/// Thin wrapper kept for the callers that do not report — see `handle_regeneration_reporting`.
/// The apothecary type of a CLIENT_USE_APOTHECARY answer (Java StepApothecary
/// `apothecaryType = useApothecaryCommand.getApothecaryType()`). `Action::UseApothecary` carries
/// none, so the answer is the open DialogUseApothecaryParameter's FIRST type -- what ParityRunner's
/// USE_APOTHECARY arm sends (`types.get(0)`) and the client's default -- else TEAM. A mercenary
/// may only take a WANDERING apothecary (bb2020 `ApothecaryType.forPlayer`), and spending a TEAM one
/// instead left `wanderingApothecaries` one too high (R3.4e2, vampire v necromantic bb2020 seed
/// 1004696).
pub fn dialog_apothecary_type(game: &Game) -> ffb_model::enums::ApothecaryType {
    match &game.dialog_parameter {
        Some(ffb_model::dialog::dialog_parameter_factory::DialogParameter::UseApothecary(p)) =>
            p.apothecary_types.first().copied().unwrap_or(ffb_model::enums::ApothecaryType::Team),
        _ => ffb_model::enums::ApothecaryType::Team,
    }
}

/// Java bb2020 / bb2025 StepApothecary `useApo(turnData, type)` (bb2020 :285-292, bb2025
/// :449-459): `turnData.useApothecary(type)`, and a PLAGUE use also spends one use of the
/// REGENERATION + APOTHECARY_JOURNEYMEN inducement (the Plague Doctor). Rust only lowered the
/// turn data's count (R3.4e2, nurgle v human bb2020 seed 1004691: Java `plagueDoctor:1:1`).
pub fn use_apo(td: &mut ffb_model::model::turn_data::TurnData, apo_type: ffb_model::enums::ApothecaryType) {
    use ffb_model::inducement::usage::Usage;
    td.use_apothecary(apo_type);
    if apo_type == ffb_model::enums::ApothecaryType::Plague {
        let plague = td.inducement_set.get_inducements().iter()
            .find(|i| i.has_usage(Usage::REGENERATION) && i.has_usage(Usage::APOTHECARY_JOURNEYMEN)
                && td.inducement_set.has_uses_left(&i.type_id))
            .map(|i| i.type_id.clone());
        if let Some(plague) = plague {
            crate::util::util_server_inducement_use::UtilServerInducementUse::use_inducement_in_set(
                &plague, 1, &mut td.inducement_set);
        }
    }
}

pub fn handle_regeneration(
    game: &mut Game,
    rng: &mut GameRng,
    player_id: &str,
) -> bool {
    handle_regeneration_reporting(game, rng, player_id).0
}

/// As above, but also returns the `GameEvent::RegenerationRoll` for the roll actually made.
///
/// The event had no construction site in the engine, so regeneration — which decides whether a
/// casualty on an undead/necromantic roster comes back — reported nothing at all. Regeneration is
/// not a step of its own in either engine (Java resolves it inside `StepApothecary`), so the roll
/// has to be reported from here, where the die is thrown.
pub fn handle_regeneration_reporting(
    game: &mut Game,
    rng: &mut GameRng,
    player_id: &str,
) -> (bool, Option<ffb_model::events::GameEvent>) {
    handle_regeneration_reporting_rerolled(game, rng, player_id, false)
}

/// `handle_regeneration_reporting` with Java's `rerolled` flag, which only the failed-Regeneration
/// team re-roll path sets; it lands on the `ReportRegenerationRoll`.
pub fn handle_regeneration_reporting_rerolled(
    game: &mut Game,
    rng: &mut GameRng,
    player_id: &str,
    rerolled: bool,
) -> (bool, Option<ffb_model::events::GameEvent>) {
    match game.field_model.player_state(player_id) {
        Some(state) => handle_regeneration_with_state(game, rng, player_id, state, rerolled),
        None => (false, None),
    }
}

/// Java `UtilServerInjury.handleRegeneration(IStep, Player, PlayerState, boolean rerolled)`: the
/// state to test is a PARAMETER (the injury context's, before `applyTo` has written it to the
/// field), which is what lets StepApothecary roll Regeneration in its pre-regeneration block.
pub fn handle_regeneration_with_state(
    game: &mut Game,
    rng: &mut GameRng,
    player_id: &str,
    state: PlayerState,
    rerolled: bool,
) -> (bool, Option<ffb_model::events::GameEvent>) {
    let can_regen = game.player(player_id)
        .map(|p| p.has_skill_property(NamedProperties::CAN_ROLL_TO_SAVE_FROM_INJURY))
        .unwrap_or(false);

    {
        if state.is_casualty() && can_regen {
            let roll = rng.d6();
            let successful = roll >= 4;
            if successful {
                let new_state = state.change_base(PS_RESERVE);
                game.field_model.set_player_state(player_id, new_state);
                // Java `UtilServerInjury.handleRegeneration` success branch also clears the
                // player result's serious injury and MOVES THE PLAYER INTO ITS BOX:
                //     playerResult.setSeriousInjury(null); playerResult.setSeriousInjuryDecay(null);
                //     UtilBox.putPlayerIntoBox(game, pPlayer); UtilBox.refreshBoxes(game);
                // Without these the regenerated player kept the RIP box column (x=-5) while its
                // state said RESERVE (x=-1) — invisible to the state hash, which clamps every
                // off-pitch coordinate to (-1,-1) (necromantic bb2025 seed 6 i=6).
                {
                    let is_home = game.team_home.has_player(player_id);
                    let tr = if is_home { &mut game.game_result.home } else { &mut game.game_result.away };
                    let pr = tr.player_result_mut(player_id);
                    pr.serious_injury = None;
                    pr.serious_injury_decay = None;
                }
                ffb_model::util::util_box::UtilBox::put_player_into_box(game, player_id);
                ffb_model::util::util_box::UtilBox::refresh_boxes(game);
                // Java :199: `UtilServerGame.updatePlayerStateDependentProperties(pStep)` -- a
                // Leader regenerated into the reserves takes the Leader re-roll with him
                // (FUMBBL 1963746 cmd 38).
                crate::util::util_server_game::UtilServerGame::update_player_state_dependent_properties(game);
            }
            // Java: `addReport(new ReportRegenerationRoll(pid, successful, roll, 4, rerolled, null))`.
            // Rust rolled and evented the die but never REPORTED it (`REGENERATION_ROLL` was one of
            // the 35 ReportIds the engine never produced, H.50).
            game.report_list.add(ffb_model::report::report_regeneration_roll::ReportRegenerationRoll::new(
                Some(player_id.to_string()),
                successful,
                roll,
                4,
                rerolled,
                Vec::new(),
            ));
            // The RegenerationRoll event is bridged from this report by the driver (FINISH_BACKLOG
            // R2.2b), so every regeneration roll gets one, whichever caller drops the second value.
            return (successful, None);
        }
    }
    (false, None)
}

// ── handle_injury_by_name ─────────────────────────────────────────────────────

/// Convenience: look up the injury type by name string and call `handle_injury()`.
/// Used by steps that receive `StepParameter::InjuryTypeName(name)`.
pub fn handle_injury_by_name(
    game: &Game,
    rng: &mut GameRng,
    injury_type_name: &str,
    attacker_id: Option<&str>,
    defender_id: &str,
    coord: FieldCoordinate,
    from_coord: Option<FieldCoordinate>,
    old_result: Option<&InjuryResult>,
    apo_mode: ApothecaryMode,
) -> InjuryResult {
    let mut injury_type = crate::injury::make_injury_type(injury_type_name);
    handle_injury(game, rng, &mut *injury_type, attacker_id, defender_id, coord, from_coord, old_result, apo_mode)
}

/// Returns `true` when the named injury type causes a turnover on fall.
pub fn injury_type_causes_turnover(name: &str) -> bool {
    let t = crate::injury::make_injury_type(name);
    t.falling_down_causes_turnover()
}

/// Test helper: `UtilServerInjury.dropPlayer` WITHOUT the Ball & Chain branch (no rng). Live code
/// calls `drop_player_rng`, which is the full Java method.
#[cfg(test)]
///
/// Places the player PRONE (unless already prone/stunned) and deactivates them.
/// If the player had the ball the returned parameters include a `ScatterBall` mode
/// and, when the ball carrier is on the acting team, an `EndTurn(true)` flag.
///
/// Ball-and-Chain players (Java: `placedProneCausesInjuryRoll`) are treated the same
/// as regular drops here — this rng-less variant is for the call sites where no
/// Ball & Chain player can occur. Use `drop_player_rng` where one can.
pub fn drop_player(
    game: &mut Game,
    player_id: &str,
    eligible_for_safe_pair_of_hands: bool,
) -> Vec<StepParameter> {
    drop_player_with_base(game, player_id, PS_PRONE, eligible_for_safe_pair_of_hands)
}

/// Full port of Java `UtilServerInjury.dropPlayer(step, player, PRONE, mode, spoh)` INCLUDING the
/// `placedProneCausesInjuryRoll` branch that the rng-less `drop_player` above skips:
///
/// ```java
/// if (pPlayer.hasSkillProperty(NamedProperties.placedProneCausesInjuryRoll)) {
///   pStep.publishParameter(new StepParameter(StepParameterKey.INJURY_RESULT,
///     UtilServerInjury.handleInjury(pStep, new InjuryTypeBallAndChain(), null, pPlayer,
///       playerCoordinate, null, null, pApothecaryMode)));
/// } else { ...place the player PRONE... }
/// ```
///
/// A Ball & Chain player is NOT placed prone — it takes a full `InjuryTypeBallAndChain` injury roll
/// (2d6, plus a casualty roll on a 10+) and the result is published for the apothecary step. Missing
/// this branch cost TWO d6 per Ball & Chain player dropped, so a goblin-vs-goblin both-down between
/// the two Fanatics desynced the shared dice stream by four calls (goblin bb2016 seed 1 i=1: Java
/// rolls B&C-injury + block-injury for BOTH the defender and the attacker, rng 17-26; Rust rolled
/// only the two block injuries).
///
/// This mirrors `stun_player_rng`, which is the same Java method with `pPlayerBase = STUNNED`.
pub fn drop_player_rng(
    game: &mut Game,
    rng: &mut GameRng,
    player_id: &str,
    eligible_for_safe_pair_of_hands: bool,
    apothecary_mode: ApothecaryMode,
) -> Vec<StepParameter> {
    drop_player_with_base_rng(game, Some(rng), player_id, PS_PRONE,
        eligible_for_safe_pair_of_hands, apothecary_mode)
}

/// Shared implementation of Java's private `UtilServerInjury.dropPlayer(step, player,
/// pPlayerBase, mode, eligibleForSafePairOfHands)` — parameterized by the target base state
/// so both `dropPlayer`/`stunPlayer` (PRONE/STUNNED) can share the same ball-scatter/end-turn
/// logic. The `apothecaryMode != THROWN_PLAYER` exception on the deactivate condition is not
/// threaded through (no caller of the public `drop_player` currently passes an ApothecaryMode);
/// the `STUNNED == pPlayerBase` half of that condition (Java: always deactivate a stunned
/// player) is implemented, since that's what `stun_player` genuinely needs. Test helpers only.
#[cfg(test)]
fn drop_player_with_base(
    game: &mut Game,
    player_id: &str,
    target_base: u32,
    eligible_for_safe_pair_of_hands: bool,
) -> Vec<StepParameter> {
    drop_player_with_base_rng(game, None, player_id, target_base, eligible_for_safe_pair_of_hands,
        ApothecaryMode::Defender)
}

/// The full Java body, with the `placedProneCausesInjuryRoll` branch wired up when an rng is
/// available. CRITICAL SHAPE DETAIL: in Java the Ball & Chain branch and the place-PRONE/STUNNED
/// branch are an `if/else` over the STATE CHANGE ONLY — the ball handling below
/// (`DROPPED_BALL_CARRIER`, `SCATTER_BALL`, the turnover) sits OUTSIDE that `if/else` and runs for a
/// Ball & Chain player too. Returning early from the B&C branch cost the ball bounce whenever a
/// Ball & Chain player was dropped on a loose ball (goblin bb2016 seed 19 i=3: the Fanatic blitzed
/// while standing on the loose ball, went down, and Java rolled a d8
/// `StepCatchScatterThrowIn.scatterBall` (rng 29) that Rust never rolled).
fn drop_player_with_base_rng(
    game: &mut Game,
    rng: Option<&mut GameRng>,
    player_id: &str,
    target_base: u32,
    eligible_for_safe_pair_of_hands: bool,
    apothecary_mode: ApothecaryMode,
) -> Vec<StepParameter> {
    use crate::injury::injuryType::injury_type_ball_and_chain::InjuryTypeBallAndChain;
    let mut params: Vec<StepParameter> = Vec::new();

    let coord: Option<FieldCoordinate> = game.field_model.player_coordinate(player_id);
    let state: Option<PlayerState> = game.field_model.player_state(player_id);

    // Java guards ONLY on `(playerCoordinate != null) && (playerState != null)` — there is NO
    // in-bounds test. Rust had one, and it silently skipped the whole body for a player already in
    // the dugout box. That cost the Ball & Chain chain injury on EVERY crowd-push after the first:
    // a Fanatic whose compulsory walk scatters off the edge is boxed by the first push, so the
    // second push found an out-of-bounds (box) coordinate and returned early, rolling 2 fewer d6
    // than Java and reading Java's chain-injury dice as its next scatter direction
    // (goblin bb2025 seed 20 pos 147/148: Java rolls InjuryTypeBallAndChain [1,4] where Rust took
    // pos 147 as a scatter roll of 1 instead of Java's 5 at pos 149).
    let (coord, state) = match (coord, state) {
        (Some(c), Some(s)) => (c, s),
        _ => return params,
    };

    // Java: `if (hasSkillProperty(placedProneCausesInjuryRoll)) { publish INJURY_RESULT(
    //        handleInjury(new InjuryTypeBallAndChain(), ...)) } else { ...place PRONE/STUNNED... }`
    let placed_prone_causes_injury = game.player(player_id)
        .map(|p| p.has_skill_property(NamedProperties::PLACED_PRONE_CAUSES_INJURY_ROLL))
        .unwrap_or(false);
    if placed_prone_causes_injury {
        // Only the rng-aware entry points can roll it; the rng-less ones are used where no Ball &
        // Chain player occurs and keep their historical behaviour (state change) to stay safe.
        if let Some(rng) = rng {
            let mut it = InjuryTypeBallAndChain::new();
            let res = handle_injury(game, rng, &mut it, None, player_id, coord, None, None, apothecary_mode);
            params.push(StepParameter::InjuryResult(Box::new(res)));
        }
    } else {
    // Java: !placedProneCausesInjuryRoll branch — place PRONE/STUNNED
    let base = state.base();
    if base != PS_PRONE && base != PS_STUNNED {
        let mut new_state = state;
        if base != ffb_model::enums::PS_HIT_ON_GROUND {
            new_state = new_state.change_rooted(false);
        }
        new_state = new_state.change_base(target_base);
        // Java: (player == actingPlayer && mode != THROWN_PLAYER) || (STUNNED == pPlayerBase) → deactivate
        //
        // The `mode != THROWN_PLAYER` term was missing, and it matters exactly when the dropped
        // player IS the acting player — which a THROWN player becomes the moment a swoop hands it
        // the activation. Deactivating it there left the landed player inactive where Java leaves it
        // active. The compared state hash encodes only the BASE state, so this was invisible to the
        // hash and surfaced instead through the agents: Java offered the landed player another
        // activation while Rust's inactive-skip rejected the same pick, burning an extra decisionRng
        // draw and diverging every activation afterwards (goblin bb2020 seed 9 i=248).
        let is_acting = game.acting_player.player_id.as_deref() == Some(player_id);
        let deactivates_acting = is_acting && apothecary_mode != ApothecaryMode::ThrownPlayer;
        if deactivates_acting || target_base == PS_STUNNED {
            new_state = new_state.change_active(false);
        }
        game.field_model.set_player_state(player_id, new_state);
    }
    }

    // Ball handling — Java places this OUTSIDE the if/else above, so it runs for Ball & Chain too.
    // Java: UtilPlayer.hasBall(game, player) — ballInPlay && !ballMoving && coords equal. The old
    // local check was bare coordinate equality, so a defender PUSHED ONTO A LOOSE BALL counted as
    // its carrier: DROPPED_BALL_CARRIER was published and StepPlaceBall raised a phantom Safe Pair
    // of Hands dialog Java never shows (chaos_pact bb2020 seed 99 @1e6 i=59: away_03 blocks
    // home_04 into the moving ball at (11,7); Java followup@165 → next pick@167, Rust spent two
    // extra draws on the dialog).
    let has_ball = ffb_model::util::util_player::UtilPlayer::has_ball(game, player_id);

    if eligible_for_safe_pair_of_hands && has_ball {
        params.push(StepParameter::DroppedBallCarrier(Some(player_id.to_owned())));
    }

    // Java: `if (playerCoordinate.equals(ballCoordinate) && game.getTurnMode() != TurnMode.BLITZ)`
    let ball_at_coord = game.field_model.ball_coordinate == Some(coord)
        && game.turn_mode != ffb_model::enums::TurnMode::Blitz;
    if ball_at_coord {
        game.field_model.ball_moving = true;
        params.push(StepParameter::CatchScatterThrowInMode(CatchScatterThrowInMode::ScatterBall));

        if has_ball {
            // Java: the turnover switch on game.getTurnMode() — during a BOMB the turnover
            // belongs to the team WHOSE TURN the bomb interrupted (BOMB_HOME → a HOME carrier
            // down is the turnover), NOT the momentary acting team: an intercepted-and-re-thrown
            // bomb flips home_playing to the re-thrower's side, and judging by the acting team
            // ended HOME's turn when home_05's re-thrown bomb dropped an AWAY carrier (goblin
            // bb2016 seed 85 i=80: Java home continues, Rust flipped to away t8). PASS_BLOCK
            // never turns over.
            use ffb_model::enums::TurnMode;
            let end_turn = match game.turn_mode {
                TurnMode::BombHome | TurnMode::BombHomeBlitz =>
                    game.team_home.players.iter().any(|p| p.id.as_str() == player_id),
                TurnMode::BombAway | TurnMode::BombAwayBlitz =>
                    game.team_away.players.iter().any(|p| p.id.as_str() == player_id),
                // 1121 UtilServerInjury.java:397-398 (n281): `case DUMP_OFF_PASS_BLOCK:` too.
                TurnMode::PassBlock | TurnMode::DumpOffPassBlock => false,
                _ => game.active_team().players.iter().any(|p| p.id.as_str() == player_id),
            };
            if end_turn {
                params.push(StepParameter::EndTurn(true));
            }
        }
    }

    // Java :392 `UtilServerPlayerMove.updateMoveSquares(gameState, false)`: the acting player's
    // move squares are redone -- a player who just went down has none (found by the R6.1a tape:
    // a fallen rusher kept his squares while the apothecary dialog waited).
    crate::util::util_server_player_move::UtilServerPlayerMove::update_move_squares(game, false);

    params
}

/// Test helper: `drop_player` without Safe Pair of Hands eligibility.
#[cfg(test)]
pub fn drop_player_no_sph(game: &mut Game, player_id: &str) -> Vec<StepParameter> {
    drop_player(game, player_id, false)
}

// ── stun_player ───────────────────────────────────────────────────────────────

/// Port of `UtilServerInjury.stunPlayer(step, player, mode)` — delegates to the same shared
/// `dropPlayer(step, player, STUNNED, mode, false)` path as `drop_player`, so it now returns
/// the same ball-scatter/end-turn `StepParameter`s that dropping a ball carrier can trigger
/// (previously a bare state mutation only). Used by PitchInvasion, cards' blockable-player
/// selection, and similar effects. Test helper (no Ball & Chain branch); live code calls
/// `stun_player_rng`.
#[cfg(test)]
pub fn stun_player(game: &mut Game, player_id: &str) -> Vec<StepParameter> {
    drop_player_with_base(game, player_id, PS_STUNNED, false)
}

/// Java UtilServerInjury.dropPlayer(step, player, STUNNED, mode, false) — the rng-aware variant used
/// where a Ball & Chain player may be stunned (e.g. a Pitch Invasion). Java's dropPlayer, for a
/// `placedProneCausesInjuryRoll` player, rolls InjuryTypeBallAndChain (2d6) and *publishes* the
/// InjuryResult instead of placing the player STUNNED. In the Pitch-Invasion path nothing consumes
/// that published result, so the chain injury's dice are rolled but its outcome is NOT applied — the
/// B&C player keeps its current (standing) state. The rng-less `stun_player` skipped the roll entirely,
/// desyncing the stream (goblin seed 28 kickoff Pitch Invasion stuns the home Fanatic). A normal player
/// is placed STUNNED as before.
pub fn stun_player_rng(
    game: &mut Game,
    rng: &mut GameRng,
    player_id: &str,
    apothecary_mode: ApothecaryMode,
) -> Vec<StepParameter> {
    drop_player_with_base_rng(game, Some(rng), player_id, PS_STUNNED, false, apothecary_mode)
}

/// Port of `UtilServerInjury.handleInjurySideEffects(IStep, InjuryResult)`.
///
/// Called after injury resolution is finalised (apothecary done or declined).
/// 1. `handleRaiseDead` — the opposing team may raise a RIP'd player as a Zombie/Thrall/Rotter.
/// 2. `mechanic.handlePumpUp` — grant extra re-roll if attacker has PumpUpTheCrowd skill.
///    Emits `GameEvent::PumpUpTheCrowdReRoll` when a re-roll is granted.
///
/// Returns the events to be included in the step's `StepOutcome`.
pub fn handle_injury_side_effects(
    game: &mut Game,
    injury_result: &InjuryResult,
) -> Vec<ffb_model::events::GameEvent> {
    let mut events = handle_raise_dead(game, injury_result.injury_context());
    events.extend(handle_pump_up(game, injury_result));
    events
}

/// Java `stateMechanic.handlePumpUp(step, injuryResult)` alone -- what bb2025 StepApothecary
/// calls after `applyTo` (it never calls `handleInjurySideEffects`, so no roster-default raise:
/// bb2025 raises from its own `PlayerState.RIP` branch).
pub fn handle_pump_up(
    game: &mut Game,
    injury_result: &InjuryResult,
) -> Vec<ffb_model::events::GameEvent> {
    use ffb_model::enums::Rules;
    use ffb_model::events::GameEvent;
    use crate::mechanic::state_mechanic::StateMechanic as StateMechanicTrait;

    let mut events = Vec::new();

    // Java: mechanic.handlePumpUp(pStep, pInjuryResult) — dispatch on edition
    let injury_context = injury_result.injury_context();
    let pump_up_granted = match game.rules {
        Rules::Bb2025 => {
            use crate::mechanic::bb2025::state_mechanic::StateMechanic;
            StateMechanic::new().handle_pump_up(game, injury_context)
        }
        _ => {
            use crate::mechanic::mixed::state_mechanic::StateMechanic;
            StateMechanic::new().handle_pump_up(game, injury_context)
        }
    };

    if pump_up_granted {
        let attacker_id = injury_result.injury_context().attacker_id.clone()
            .unwrap_or_default();
        // Java handlePumpUp: `addReport(new ReportPumpUpTheCrowdReRoll(attacker.getId()))` —
        // Rust emitted only the event, so the report stream lost it (star tier: bb2020 Skrorg
        // Snowpelt, imperial_nobility vs snotling seed 2).
        game.report_list.add(
            ffb_model::report::mixed::report_pump_up_the_crowd_re_roll::ReportPumpUpTheCrowdReRoll::new(
                Some(attacker_id.clone())));
        events.push(GameEvent::PumpUpTheCrowdReRoll { player_id: attacker_id });
    }
    events
}

/// Dispatch `InjuryMechanic` to the appropriate edition mechanic (boxed, since callers need
/// several of its methods together rather than one dispatched call at a time).
pub(crate) fn injury_mechanic_for(rules: ffb_model::enums::Rules) -> Box<dyn ffb_mechanics::injury_mechanic::InjuryMechanic> {
    use ffb_model::enums::Rules;
    match rules {
        Rules::Bb2016 => Box::new(ffb_mechanics::bb2016::injury_mechanic::InjuryMechanic::new()),
        Rules::Bb2020 => Box::new(ffb_mechanics::bb2020::injury_mechanic::InjuryMechanic::new()),
        Rules::Bb2025 | Rules::Common => Box::new(ffb_mechanics::bb2025::injury_mechanic::InjuryMechanic::new()),
    }
}

/// Port of `UtilServerInjury.handleRaiseDead` + `raisePlayer` + `sendRaisedPlayer`.
///
/// After a fatal injury (RIP), the opposing team may raise the dead player as a Zombie/Thrall
/// (necromancer/vampire-lord teams, via `canRaiseDead`) or a Rotter (infected-by-attacker teams
/// with Nurgle's Rot, via `canRaiseInfectedPlayers`). Returns the `PlayerAdded` event if a
/// player was raised; empty otherwise.
fn handle_raise_dead(
    game: &mut Game,
    injury_context: &InjuryContext,
) -> Vec<ffb_model::events::GameEvent> {
    use ffb_model::enums::{PlayerState, PlayerType, SendToBoxReason, PS_MISSING, PS_RESERVE, PS_RIP};
    use ffb_model::events::GameEvent;
    use ffb_model::model::player::Player;
    use ffb_model::report::report_raise_dead::ReportRaiseDead;
    use ffb_model::util::raise_type::RaiseType;

    let dead_player_id = match injury_context.defender_id.clone() {
        Some(id) => id,
        None => return vec![],
    };
    // Java: `injuryContext().getPlayerState()` -- the WORSE of the casualty and Decay's second
    // roll, not `getInjury()`: a Decay player whose second casualty roll is DEAD is raised
    // (undead vs nurgle bb2016 seed 1: Rotter casualty 18 = BH, decay 63 = RIP → Zombie).
    let is_rip = injury_context.get_player_state().map(|ps| ps.base() == PS_RIP).unwrap_or(false);
    if !is_rip {
        return vec![];
    }
    let dead_player = match game.player(&dead_player_id) {
        Some(p) => p.clone(),
        None => return vec![],
    };

    // Java: UtilPlayer.findOtherTeam(game, deadPlayer) — the necromantic/vampire team is the
    // opponent of the dead player's team.
    let necro_is_home = !game.team_home.has_player(&dead_player_id);
    let necro_team = if necro_is_home { game.team_home.clone() } else { game.team_away.clone() };
    let team_result = game.game_result.team_result(necro_is_home).clone();
    let mechanic = injury_mechanic_for(game.rules);

    let mut nurgles_rot = false;
    let raise_type = if mechanic.can_raise_dead(&necro_team, &team_result, &dead_player) {
        mechanic.raise_type(&necro_team)
    } else {
        let attacker = injury_context.attacker_id.as_deref().and_then(|id| game.player(id).cloned());
        if mechanic.can_raise_infected_players_in(game, &necro_team, &team_result, attacker.as_ref(), &dead_player) {
            nurgles_rot = true;
            RaiseType::ROTTER
        } else {
            return vec![];
        }
    };

    // Java :237 `necroTeam.getRoster()`: the roster the team carries, else its data file.
    let zombie_position = match crate::step::game::start::util_inducement_catalog::roster_of(game, &necro_team)
        .and_then(|roster| roster.raised_roster_position().cloned())
    {
        Some(pos) => pos,
        None => return vec![],
    };

    raise_player(game, necro_is_home, &dead_player_id, &dead_player.name, raise_type, &zombie_position, nurgles_rot)
}

/// Port of `UtilServerInjury.raisePlayer(game, necroTeam, necroTeamResult, playerName, raiseType,
/// killedId, zombiePosition)` -- the 7-arg overload that takes the position explicitly.
///
/// Split out of `handle_raise_dead` because BB2025 reaches it from a second place with a position
/// the roster default cannot supply: `bb2025/shared/StepApothecary`'s `PlayerState.RIP` branch
/// picks the position out of `InjuryMechanic.raisePositions(raisingTeam)`.
///
/// Callers must have established `canRaiseDead || canRaiseInfectedPlayers` and the `RIP` state
/// first, exactly as both Java call sites do.
pub(crate) fn raise_player(
    game: &mut Game,
    necro_is_home: bool,
    dead_player_id: &str,
    dead_player_name: &str,
    raise_type: ffb_model::util::raise_type::RaiseType,
    zombie_position: &ffb_model::model::roster_position::RosterPosition,
    nurgles_rot: bool,
) -> Vec<ffb_model::events::GameEvent> {
    use ffb_model::enums::{PlayerState, PlayerType, SendToBoxReason, PS_MISSING, PS_RESERVE};
    use ffb_model::events::GameEvent;
    use ffb_model::model::player::Player;
    use ffb_model::report::report_raise_dead::ReportRaiseDead;
    use ffb_model::util::raise_type::RaiseType;

    let mechanic = injury_mechanic_for(game.rules);
    let necro_team_id = if necro_is_home { game.team_home.id.clone() } else { game.team_away.id.clone() };
    let max_nr = if necro_is_home {
        game.team_home.players.iter().map(|p| p.nr).max().unwrap_or(0)
    } else {
        game.team_away.players.iter().map(|p| p.nr).max().unwrap_or(0)
    };

    // Java: playerResult.setSendToBoxTurn(pGame.getTurnData().getTurnNr()) -- the ACTING team's turn.
    let acting_turn_nr = game.turn_data().turn_nr;
    let team_result_mut = game.game_result.team_result_mut(necro_is_home);
    team_result_mut.raised_dead += 1;
    let raised_id = format!("{}R{}", dead_player_id, team_result_mut.raised_dead);

    let player_type = if raise_type == RaiseType::ROTTER {
        mechanic.raised_nurgle_type()
    } else {
        PlayerType::RaisedFromDead
    };
    let mut raised_player = Player::from_position(raised_id.clone(), dead_player_name.to_string(), max_nr + 1, zombie_position);
    raised_player.player_type = player_type;

    let (send_to_box_reason, new_state) = match raise_type {
        RaiseType::ROTTER => (
            Some(mechanic.raised_by_nurgle_reason()),
            if mechanic.infected_goes_to_reserves() { PlayerState::new(PS_RESERVE) } else { PlayerState::new(PS_MISSING) },
        ),
        RaiseType::ZOMBIE => (Some(SendToBoxReason::Raised), PlayerState::new(PS_RESERVE)),
        RaiseType::THRALL => (None, PlayerState::new(PS_MISSING)),
    };

    let player_result = team_result_mut.player_result_mut(&raised_id);
    player_result.send_to_box_half = game.half;
    player_result.send_to_box_turn = acting_turn_nr;
    player_result.send_to_box_reason = send_to_box_reason;

    if necro_is_home {
        game.team_home.players.push(raised_player);
    } else {
        game.team_away.players.push(raised_player);
    }
    game.field_model.set_player_state(&raised_id, new_state);
    ffb_model::util::util_box::UtilBox::put_player_into_box(game, &raised_id);

    game.report_list.add(ReportRaiseDead::new(raised_id.clone(), Some(zombie_position.name.clone()), nurgles_rot));
    // Java: getResult().setSound(SoundId.ORGAN).
    game.step_sound = Some(ffb_model::model::SoundId::ORGAN);

    vec![GameEvent::PlayerAdded {
        team_id: necro_team_id,
        player_id: raised_id,
        position_id: zombie_position.id.clone(),
    }]
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    /// §U1.5 BOMB_SEND_TO_BOX_TURN_OF_BOMBARDIER. A KO during a bomb turn (an intercepted bomb
    /// thrown on by the away team in a home turn: turn mode BOMB_AWAY, the original bombardier
    /// home). 3.2.0 `UtilServerInjury.java:137`: `game.getTurnData().getTurnNr()` (the playing
    /// team's). 0909 `UtilServerInjury.java:141-153` (upstream 54217e7bb): the bombardier team's.
    #[test]
    fn a_bomb_turn_sends_to_the_box_at_the_bombardier_teams_turn() {
        use ffb_model::enums::{PS_KNOCKED_OUT, TurnMode};
        use ffb_model::model::server_revision::ServerRevision;
        let mut game = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025);
        add_player(&mut game, "d1", PS_STANDING);
        game.home_playing = false;
        game.turn_data_home.turn_nr = 5;
        game.turn_data_away.turn_nr = 4;
        game.set_turn_mode(TurnMode::BombAway);
        game.original_bombardier = Some("d1".into()); // d1 is home
        let flags = InjuryTypeFlags {
            stun_is_ko: false, can_use_apo: false,
            send_to_box_reason: None, should_play_fall_sound: false,
        };
        for (rev, want) in [(ServerRevision::base(), 4), (ServerRevision::at("0909").unwrap(), 5)] {
            game.server_revision = rev;
            let mut ctx = InjuryContext::new(ApothecaryMode::Defender);
            ctx.defender_id = Some("d1".into());
            ctx.injury = Some(PlayerState::new(PS_KNOCKED_OUT));
            evaluate_injury_context(&flags, "d1", &mut ctx, &game);
            assert_eq!(ctx.send_to_box_turn, want, "{rev:?}");
        }
    }

    /// Java `UtilServerInjury.evaluateInjuryContext` calls
    /// `rollMechanic.interpretSeriousInjuryRoll(game, injuryContext)` — the EDITION mechanic.
    /// Under BB2020 that is `bb2020/RollMechanic.mapSIRoll`: the d6 indexes the BB2020 SI table,
    /// and when the rolled injury cannot reduce a stat the defender still has, Java remaps it via
    /// `Collections.shuffle(injuriesWithReduceableStats)` on the SHARED java.util.Collections
    /// stream. Rust used a BB2025-only helper here, so a BB2020 game got the BB2025 answer AND
    /// skipped four draws of that shared stream (ogre bb2020 seed 91: the later Cheering-Fans
    /// prayer pick then differed from Java's).
    #[test]
    fn bb2020_serious_injury_uses_the_bb2020_mechanic_and_its_shared_shuffle() {
        use ffb_model::enums::{SeriousInjuryKind, PS_SERIOUS_INJURY};
        use ffb_model::util::java_random::{JavaRandom, collections_shuffle};

        let mut game = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2020);
        add_player(&mut game, "d1", PS_STANDING);
        // ST 1 is at the BB2020 reduction threshold, so DISLOCATED_SHOULDER (-ST) is the one
        // entry of the table this defender cannot take; every other stat is still reduceable.
        game.team_home.players[0].strength = 1;
        game.collections_rng =
            ffb_model::model::game::CollectionsRng::new(JavaRandom::new(12345));

        let mut ctx = InjuryContext::new(ApothecaryMode::Defender);
        ctx.defender_id = Some("d1".into());
        ctx.injury = Some(PlayerState::new(PS_SERIOUS_INJURY));
        // d16 = 13 -> BB2020 SI detail table; d6 = 6 -> DISLOCATED_SHOULDER (-ST).
        ctx.casualty_roll = Some([13, 6]);
        let flags = InjuryTypeFlags {
            stun_is_ko: false, can_use_apo: false,
            send_to_box_reason: None, should_play_fall_sound: false,
        };
        evaluate_injury_context(&flags, "d1", &mut ctx, &game);

        // The BB2025 table would answer DISLOCATED_HIP for d16 = 13 and never look at the d6.
        assert_ne!(ctx.serious_injury, Some(SeriousInjuryKind::DislocatedHipAg),
            "a BB2020 game must not be scored on the BB2025 casualty table");
        let reduceable = [SeriousInjuryKind::HeadInjuryAv, SeriousInjuryKind::SmashedKneeMa,
                          SeriousInjuryKind::BrokenArmPa, SeriousInjuryKind::NeckInjuryAg];
        assert!(reduceable.contains(&ctx.serious_injury.expect("a serious injury must be set")),
            "the un-reduceable DISLOCATED_SHOULDER must be remapped to a reduceable injury, got {:?}",
            ctx.serious_injury);

        // ...and that remap must have consumed the shared Collections stream: exactly the four
        // nextInt draws a 5-element `Collections.shuffle` makes.
        let mut reference = JavaRandom::new(12345);
        let mut five = [0u8; 5];
        collections_shuffle(&mut five, &mut reference);
        assert_eq!(game.collections_rng.lock().next_int(1_000), reference.next_int(1_000),
            "the BB2020 SI remap must advance the shared Collections stream by one 5-element shuffle");
    }

    /// ...and a DECAY defender must not double it in BB2020. `requiresSecondCasualtyRoll` is
    /// registered by `skill/bb2016/Decay.java:28` alone — `skill/mixed/Decay.java`
    /// (@RulesCollection BB2020 + BB2025) registers only cancelsAllowsRaisingLineman — so outside
    /// BB2016 Java never runs the decay interpretation. Rust asked the EDITION-AGNOSTIC
    /// `has_skill_property`, got true, and ran it; in BB2020 it delegates to the primary
    /// interpretation, which re-enters `map_si_roll` and takes a SECOND shuffle off the shared
    /// per-game Collections stream.
    ///
    /// Live cost (nurgle bb2020 seed 81, whose Rotters all carry Decay): Rust shuffled 5, 5, 16
    /// where Java shuffled 5, 16, so the Cheering-Fans prayer pick read the stream 8 draws in
    /// instead of 4 — Rust drew Stiletto (no dice), Java drew Bad Habits (a D3). That D3 then
    /// shifted the DICE stream by one from i=~43 onward, and the visible failure was a block three
    /// steps later whose dice were [2,3] in Rust against [3,5] in Java.
    #[test]
    fn a_bb2020_decay_defender_does_not_take_a_second_shuffle_off_the_shared_stream() {
        use ffb_model::enums::{SkillId, PS_SERIOUS_INJURY};
        use ffb_model::util::java_random::{JavaRandom, collections_shuffle};

        // The property split itself, straight off the registry.
        let probe = {
            let mut g = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2020);
            add_player_with_skill(&mut g, "p", PS_STANDING, SkillId::Decay);
            g.player("p").expect("player").clone()
        };
        assert!(probe.has_skill_property_in(Rules::Bb2016, NamedProperties::REQUIRES_SECOND_CASUALTY_ROLL),
            "bb2016 Decay registers requiresSecondCasualtyRoll");
        for rules in [Rules::Bb2020, Rules::Bb2025] {
            assert!(!probe.has_skill_property_in(rules, NamedProperties::REQUIRES_SECOND_CASUALTY_ROLL),
                "{rules:?} Decay does NOT register requiresSecondCasualtyRoll");
        }

        let mut game = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2020);
        add_player_with_skill(&mut game, "d1", PS_STANDING, SkillId::Decay);
        // As in the test above: ST 1 is at the threshold, so the rolled DISLOCATED_SHOULDER is the
        // one entry this defender cannot take and the remap (and its 5-element shuffle) fires.
        game.team_home.players[0].strength = 1;
        game.collections_rng = ffb_model::model::game::CollectionsRng::new(JavaRandom::new(12345));

        let mut ctx = InjuryContext::new(ApothecaryMode::Defender);
        ctx.defender_id = Some("d1".into());
        ctx.injury = Some(PlayerState::new(PS_SERIOUS_INJURY));
        ctx.casualty_roll = Some([13, 6]);
        let flags = InjuryTypeFlags {
            stun_is_ko: false, can_use_apo: false,
            send_to_box_reason: None, should_play_fall_sound: false,
        };
        evaluate_injury_context(&flags, "d1", &mut ctx, &game);

        // ONE 5-element shuffle, not two — this is the whole assertion.
        let mut reference = JavaRandom::new(12345);
        let mut five = [0u8; 5];
        collections_shuffle(&mut five, &mut reference);
        assert_eq!(game.collections_rng.lock().next_int(1_000), reference.next_int(1_000),
            "a BB2020 Decay defender must advance the shared Collections stream by ONE              5-element shuffle; a second one desyncs every later prayer pick");
        assert!(ctx.serious_injury_decay.is_none(),
            "BB2020 Decay must not produce a decay serious injury at all");
    }

    use crate::step::framework::test_team;
    use crate::injury::{InjuryContext, InjuryTypeServer};
    use ffb_model::enums::{Rules, PS_STANDING, PS_PRONE, PS_BADLY_HURT};
    use ffb_model::enums::{PlayerType, PlayerGender};
    use ffb_model::model::player::Player;
    use ffb_model::model::skill_def::{SkillId, SkillWithValue};
    use ffb_model::types::FieldCoordinate;

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025)
    }

    fn add_player(game: &mut Game, id: &str, state: u32) -> FieldCoordinate {
        let pos = FieldCoordinate::new(5, 5);
        game.team_home.players.push(Player {
            id: id.into(),
            name: id.into(),
            nr: 1,
            position_id: "lineman".into(),
            player_type: PlayerType::Regular,
            gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![],
            extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![],
            current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
});
        game.field_model.set_player_coordinate(id, pos);
        game.field_model.set_player_state(id, PlayerState::new(state));
        pos
    }

    fn add_away_player(game: &mut Game, id: &str, state: u32) -> FieldCoordinate {
        let pos = FieldCoordinate::new(6, 5);
        game.team_away.players.push(Player {
            id: id.into(),
            name: id.into(),
            nr: 1,
            position_id: "lineman".into(),
            player_type: PlayerType::Regular,
            gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![],
            extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![],
            current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.field_model.set_player_coordinate(id, pos);
        game.field_model.set_player_state(id, PlayerState::new(state));
        pos
    }

    fn add_player_with_skill(game: &mut Game, id: &str, state: u32, skill: SkillId) -> FieldCoordinate {
        let pos = add_player(game, id, state);
        let p = game.team_home.players.iter_mut().find(|p| p.id == id).unwrap();
        p.starting_skills.push(SkillWithValue { skill_id: skill, value: None });
        pos
    }

    /// Regression (goblin seed 28 kickoff Pitch Invasion): `stun_player_rng` for a Ball & Chain
    /// player rolls InjuryTypeBallAndChain (2d6) — Java's dropPlayer:341 — but the outcome is only
    /// published (not applied), so the player keeps its state; the dice must still be consumed to
    /// match Java's stream. A normal player is placed STUNNED with no roll.
    #[test]
    fn stun_player_rng_ball_and_chain_rolls_injury_dice_but_leaves_state() {
        // Ball & Chain player: 2d6 rolled, state unchanged (still STANDING).
        let mut game = make_game();
        add_player_with_skill(&mut game, "bc", PS_STANDING, SkillId::BallAndChain);
        let mut rng = GameRng::new(0);
        let before = rng.call_count;
        stun_player_rng(&mut game, &mut rng, "bc", ApothecaryMode::Home);
        assert_eq!(rng.call_count - before, 2, "B&C stun must roll the chain injury's 2d6");
        assert_eq!(game.field_model.player_state("bc").map(|s| s.base()), Some(PS_STANDING),
            "the published chain injury is not applied — the B&C player keeps its state");

        // Normal player: no dice rolled, placed STUNNED.
        let mut game2 = make_game();
        add_player(&mut game2, "n", PS_STANDING);
        let mut rng2 = GameRng::new(0);
        let before2 = rng2.call_count;
        stun_player_rng(&mut game2, &mut rng2, "n", ApothecaryMode::Home);
        assert_eq!(rng2.call_count - before2, 0, "a normal Pitch-Invasion stun rolls no dice");
        assert_eq!(game2.field_model.player_state("n").map(|s| s.base()), Some(PS_STUNNED),
            "a normal player is placed STUNNED");
    }

    // ── Stub injury type for deterministic tests ──────────────────────────────

    /// A minimal `InjuryTypeServer` that sets the injury state directly without rolling dice.
    struct StubInjury {
        ctx: InjuryContext,
        preset_state: Option<PlayerState>,
        stun_is_ko: bool,
        can_apo: bool,
        send_reason: Option<SendToBoxReason>,
    }

    impl StubInjury {
        fn with_state(state: u32) -> Self {
            Self {
                ctx: InjuryContext::new(ApothecaryMode::Defender),
                preset_state: Some(PlayerState::new(state)),
                stun_is_ko: false,
                can_apo: true,
                send_reason: None,
            }
        }
        fn stun_is_ko(mut self) -> Self { self.stun_is_ko = true; self }
        fn no_apo(mut self) -> Self { self.can_apo = false; self }
        fn with_reason(mut self, r: SendToBoxReason) -> Self { self.send_reason = Some(r); self }
    }

    impl InjuryTypeServer for StubInjury {
        fn handle_injury(&mut self, _g: &Game, _rng: &mut GameRng, _att: Option<&str>, defender_id: &str,
            coord: FieldCoordinate, _from: Option<FieldCoordinate>, _old: Option<&InjuryContext>, apo_mode: ApothecaryMode) {
            self.ctx.defender_id = Some(defender_id.to_owned());
            self.ctx.defender_coordinate = Some(coord);
            self.ctx.apothecary_mode = apo_mode;
            self.ctx.injury = self.preset_state;
        }
        fn injury_context(&self) -> &InjuryContext { &self.ctx }
        fn injury_context_mut(&mut self) -> &mut InjuryContext { &mut self.ctx }
        fn stun_is_treated_as_ko(&self) -> bool { self.stun_is_ko }
        fn can_use_apo(&self) -> bool { self.can_apo }
        fn send_to_box_reason(&self) -> Option<SendToBoxReason> { self.send_reason }
    }

    fn run_handle_injury(game: &mut Game, rng: &mut GameRng, injury_type: &mut dyn InjuryTypeServer, defender_id: &str) -> InjuryResult {
        let coord = game.field_model.player_coordinate(defender_id).unwrap_or(FieldCoordinate::new(5, 5));
        handle_injury(game, rng, injury_type, None, defender_id, coord, None, None, ApothecaryMode::Defender)
    }

    /// Java `UtilServerInjury.handleInjury` :88-92 + `InjuryResult.handleIgnoringArmourBreaks`
    /// :183-190: a broken armour on a Lucky Charm holder becomes PRONE, and the card (named by
    /// the property's source) is deactivated, reported before the injury (bb2016 orc seed
    /// 1005501: a GFI fall, Java `cardDeactivated` then `injury`).
    #[test]
    fn lucky_charm_turns_a_broken_armour_into_prone_and_is_used_up() {
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game();
        game.rules = ffb_model::enums::Rules::Bb2016;
        add_player(&mut game, "p1", PS_STANDING);
        game.turn_data_home.inducement_set.add_available_card("Lucky Charm");
        let card = ffb_model::factory::card_factory::card_in(game.rules, "Lucky Charm").unwrap().unwrap();
        crate::util::util_server_cards::UtilServerCards::activate_card(&mut game, &mut GameRng::new(0), &card, true, Some("p1"));
        let mut t = StubInjury::with_state(PS_BADLY_HURT);
        t.ctx.armor_broken = true;
        t.ctx.armor_roll = Some([6, 6]);
        let mut rng = GameRng::new(1);
        let mut result = run_handle_injury(&mut game, &mut rng, &mut t, "p1");
        assert!(!result.injury_context.armor_broken);
        assert_eq!(result.injury_context.injury.map(|s| s.base()), Some(ffb_model::enums::PS_PRONE));
        assert_eq!(result.injury_context.pending_card_deactivation.as_deref(), Some("Lucky Charm"));
        let before = game.report_list.get_reports().len();
        result.report(&mut game);
        let ids: Vec<ReportId> = game.report_list.get_reports()[before..].iter().map(|r| r.get_id()).collect();
        assert_eq!(ids.first(), Some(&ReportId::CARD_DEACTIVATED));
        assert!(ids.contains(&ReportId::INJURY));
        assert!(!game.turn_data_home.inducement_set.is_active("Lucky Charm"));
    }

    // ── stun→KO conversion ────────────────────────────────────────────────────

    #[test]
    fn stunned_stays_stunned_without_convert_flag() {
        let mut game = make_game();
        add_player(&mut game, "p1", PS_STANDING);
        let mut t = StubInjury::with_state(PS_STUNNED);
        let mut rng = GameRng::new(1);
        let result = run_handle_injury(&mut game, &mut rng, &mut t, "p1");
        assert_eq!(result.injury_context.injury.map(|s| s.base()), Some(PS_STUNNED));
    }

    #[test]
    fn stunned_becomes_ko_from_injury_type_flag() {
        let mut game = make_game();
        add_player(&mut game, "p1", PS_STANDING);
        let mut t = StubInjury::with_state(PS_STUNNED).stun_is_ko();
        let mut rng = GameRng::new(1);
        let result = run_handle_injury(&mut game, &mut rng, &mut t, "p1");
        assert_eq!(result.injury_context.injury.map(|s| s.base()), Some(PS_KNOCKED_OUT));
    }

    #[test]
    fn ko_result_is_flagged_in_result() {
        let mut game = make_game();
        add_player(&mut game, "p1", PS_STANDING);
        let mut t = StubInjury::with_state(PS_KNOCKED_OUT);
        let mut rng = GameRng::new(1);
        let result = run_handle_injury(&mut game, &mut rng, &mut t, "p1");
        assert!(result.knocked_out);
        assert!(!result.rip);
    }

    #[test]
    fn rip_result_is_flagged_in_result() {
        let mut game = make_game();
        add_player(&mut game, "p1", PS_STANDING);
        let mut t = StubInjury::with_state(PS_RIP);
        let mut rng = GameRng::new(1);
        let result = run_handle_injury(&mut game, &mut rng, &mut t, "p1");
        assert!(result.rip);
        assert!(!result.knocked_out);
    }

    // ── sound effect ──────────────────────────────────────────────────────────

    #[test]
    fn ko_sound_is_ko() {
        let mut game = make_game();
        add_player(&mut game, "p1", PS_STANDING);
        let mut t = StubInjury::with_state(PS_KNOCKED_OUT);
        let mut rng = GameRng::new(1);
        let result = run_handle_injury(&mut game, &mut rng, &mut t, "p1");
        assert_eq!(result.injury_context.sound, Some(SoundId::KO));
    }

    #[test]
    fn rip_sound_is_rip() {
        let mut game = make_game();
        add_player(&mut game, "p1", PS_STANDING);
        let mut t = StubInjury::with_state(PS_RIP);
        let mut rng = GameRng::new(1);
        let result = run_handle_injury(&mut game, &mut rng, &mut t, "p1");
        assert_eq!(result.injury_context.sound, Some(SoundId::RIP));
    }

    #[test]
    fn serious_injury_sound_is_injury() {
        let mut game = make_game();
        add_player(&mut game, "p1", PS_STANDING);
        let mut t = StubInjury::with_state(PS_SERIOUS_INJURY);
        let mut rng = GameRng::new(1);
        let result = run_handle_injury(&mut game, &mut rng, &mut t, "p1");
        assert_eq!(result.injury_context.sound, Some(SoundId::INJURY));
    }

    #[test]
    fn prone_state_gets_fall_sound() {
        let mut game = make_game();
        add_player(&mut game, "p1", PS_STANDING);
        let mut t = StubInjury::with_state(PS_PRONE);
        let mut rng = GameRng::new(1);
        let result = run_handle_injury(&mut game, &mut rng, &mut t, "p1");
        assert_eq!(result.injury_context.sound, Some(SoundId::FALL));
    }

    // ── send-to-box ───────────────────────────────────────────────────────────

    #[test]
    fn send_to_box_set_for_ko() {
        let mut game = make_game();
        add_player(&mut game, "p1", PS_STANDING);
        let mut t = StubInjury::with_state(PS_KNOCKED_OUT).with_reason(SendToBoxReason::Blocked);
        let mut rng = GameRng::new(1);
        let result = run_handle_injury(&mut game, &mut rng, &mut t, "p1");
        assert_eq!(result.injury_context.send_to_box_reason, Some(SendToBoxReason::Blocked));
    }

    #[test]
    fn send_to_box_not_set_for_stun() {
        let mut game = make_game();
        add_player(&mut game, "p1", PS_STANDING);
        let mut t = StubInjury::with_state(PS_STUNNED).with_reason(SendToBoxReason::Blocked);
        let mut rng = GameRng::new(1);
        let result = run_handle_injury(&mut game, &mut rng, &mut t, "p1");
        assert_eq!(result.injury_context.send_to_box_reason, None);
    }

    // ── apothecary status ─────────────────────────────────────────────────────

    #[test]
    fn no_apothecary_when_injury_type_forbids() {
        let mut game = make_game();
        add_player(&mut game, "p1", PS_STANDING);
        let mut t = StubInjury::with_state(PS_KNOCKED_OUT).no_apo();
        let mut rng = GameRng::new(1);
        let result = run_handle_injury(&mut game, &mut rng, &mut t, "p1");
        assert_eq!(result.injury_context.apothecary_status, ApothecaryStatus::NoApothecary);
    }

    #[test]
    fn stun_does_not_request_apothecary() {
        let mut game = make_game();
        add_player(&mut game, "p1", PS_STANDING);
        let mut t = StubInjury::with_state(PS_STUNNED);
        let mut rng = GameRng::new(1);
        let result = run_handle_injury(&mut game, &mut rng, &mut t, "p1");
        assert_eq!(result.injury_context.apothecary_status, ApothecaryStatus::NoApothecary);
    }

    // ── suffered_injury ───────────────────────────────────────────────────────

    #[test]
    fn suffered_injury_set_for_ko() {
        let mut game = make_game();
        add_player(&mut game, "p1", PS_STANDING);
        let mut t = StubInjury::with_state(PS_KNOCKED_OUT);
        let mut rng = GameRng::new(1);
        let result = run_handle_injury(&mut game, &mut rng, &mut t, "p1");
        assert!(result.injury_context.suffered_injury.is_some());
        assert_eq!(result.injury_context.suffered_injury.unwrap().base(), PS_KNOCKED_OUT);
    }

    #[test]
    fn suffered_injury_not_set_for_stun() {
        let mut game = make_game();
        add_player(&mut game, "p1", PS_STANDING);
        let mut t = StubInjury::with_state(PS_STUNNED);
        let mut rng = GameRng::new(1);
        let result = run_handle_injury(&mut game, &mut rng, &mut t, "p1");
        assert!(result.injury_context.suffered_injury.is_none());
    }

    // ── handle_regeneration ───────────────────────────────────────────────────

    #[test]
    fn regeneration_succeeds_on_high_roll() {
        let mut game = make_game();
        add_player_with_skill(&mut game, "p1", PS_BADLY_HURT, SkillId::Regeneration);
        // GameRng::new(4) rolls 4 on first d6 — exactly meets the threshold
        let mut rng = GameRng::new(4);
        let success = handle_regeneration(&mut game, &mut rng, "p1");
        assert!(success);
        let state = game.field_model.player_state("p1").unwrap();
        assert_eq!(state.base(), PS_RESERVE);
    }

    /// Java `UtilServerInjury.handleRegeneration` success branch (:191-199) ends with
    /// `UtilServerGame.updatePlayerStateDependentProperties(pStep)`: a Leader regenerated into the
    /// reserves takes the team's Leader re-roll with him (bb2025 StateMechanic :37-52; FUMBBL
    /// 1963746 cmd 38: Java home re-rolls 2 / leader NONE, Rust 3 / AVAILABLE).
    #[test]
    fn a_regenerated_leader_takes_the_leader_re_roll_off() {
        use ffb_model::enums::LeaderState;
        let mut game = make_game();
        add_player_with_skill(&mut game, "p1", PS_BADLY_HURT, SkillId::Regeneration);
        game.team_home.players.iter_mut().find(|p| p.id == "p1").unwrap()
            .starting_skills.push(SkillWithValue { skill_id: SkillId::Leader, value: None });
        game.turn_data_home.leader_state = LeaderState::Available;
        game.turn_data_home.rerolls = 3;
        let mut rng = GameRng::new(4); // first d6 = 4: success
        assert!(handle_regeneration(&mut game, &mut rng, "p1"));
        assert_eq!(game.turn_data_home.leader_state, LeaderState::None);
        assert_eq!(game.turn_data_home.rerolls, 2);
    }

    #[test]
    fn regeneration_fails_on_low_roll() {
        let mut game = make_game();
        add_player_with_skill(&mut game, "p1", PS_BADLY_HURT, SkillId::Regeneration);
        // GameRng::new(1) rolls 1 on first d6 — below threshold
        let mut rng = GameRng::new(1);
        let success = handle_regeneration(&mut game, &mut rng, "p1");
        assert!(!success);
        let state = game.field_model.player_state("p1").unwrap();
        assert_eq!(state.base(), PS_BADLY_HURT);
    }

    #[test]
    fn regeneration_does_nothing_without_skill() {
        let mut game = make_game();
        add_player(&mut game, "p1", PS_BADLY_HURT);
        let mut rng = GameRng::new(6);
        let success = handle_regeneration(&mut game, &mut rng, "p1");
        assert!(!success);
    }

    #[test]
    fn regeneration_does_nothing_for_non_casualty_state() {
        let mut game = make_game();
        add_player_with_skill(&mut game, "p1", PS_STUNNED, SkillId::Regeneration);
        let mut rng = GameRng::new(6);
        let success = handle_regeneration(&mut game, &mut rng, "p1");
        assert!(!success);
    }

    #[test]
    fn standing_player_becomes_prone() {
        let mut game = make_game();
        add_player(&mut game, "p1", PS_STANDING);
        drop_player_no_sph(&mut game, "p1");
        let state = game.field_model.player_state("p1").unwrap();
        assert_eq!(state.base(), PS_PRONE);
    }

    #[test]
    fn already_prone_stays_prone() {
        let mut game = make_game();
        add_player(&mut game, "p1", PS_PRONE);
        drop_player_no_sph(&mut game, "p1");
        let state = game.field_model.player_state("p1").unwrap();
        assert_eq!(state.base(), PS_PRONE);
    }

    /// Java's `dropPlayer` guards ONLY on `(playerCoordinate != null) && (playerState != null)` —
    /// it has NO in-bounds test, so a player already off the pitch (in a dugout box) is still
    /// dropped: a STANDING one is placed PRONE. This test used to assert the opposite (an
    /// off-field player was a no-op), which encoded a Rust-only early return; that early return
    /// silently skipped the Ball & Chain chain injury for every crowd-push after the first, since
    /// the first push boxes the Fanatic (goblin bb2025 seeds 20/80, bb2020 seed 92).
    #[test]
    fn off_field_player_is_still_dropped() {
        let mut game = make_game();
        // Place player out of bounds (x=26 is out of bounds for 26-wide field)
        game.team_home.players.push(Player {
            id: "p2".into(), name: "p2".into(), nr: 2, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
});
        game.field_model.set_player_coordinate("p2", FieldCoordinate::new(26, 5));
        game.field_model.set_player_state("p2", PlayerState::new(PS_STANDING));
        let params = drop_player_no_sph(&mut game, "p2");
        // No ball involved, so no DROPPED_BALL_CARRIER / SCATTER_BALL parameters.
        assert!(params.is_empty());
        // Java still runs the place-PRONE branch for an off-field player.
        let state = game.field_model.player_state("p2").unwrap();
        assert_eq!(state.base(), PS_PRONE);
    }

    #[test]
    fn stun_player_sets_stunned_state() {
        let mut game = make_game();
        add_player(&mut game, "p1", PS_STANDING);
        stun_player(&mut game, "p1");
        let state = game.field_model.player_state("p1").unwrap();
        assert_eq!(state.base(), PS_STUNNED);
    }

    #[test]
    fn stun_player_noop_for_unknown_player() {
        let mut game = make_game();
        // No panic — just a no-op
        stun_player(&mut game, "does_not_exist");
    }

    #[test]
    fn ball_carrier_triggers_scatter() {
        let mut game = make_game();
        let pos = add_player(&mut game, "p1", PS_STANDING);
        game.field_model.ball_coordinate = Some(pos);
        game.field_model.ball_in_play = true;
        let params = drop_player(&mut game, "p1", true);
        assert!(params.iter().any(|p| matches!(p, StepParameter::CatchScatterThrowInMode(CatchScatterThrowInMode::ScatterBall))));
        assert!(game.field_model.ball_moving);
    }

    #[test]
    fn stun_player_ball_carrier_triggers_scatter() {
        // Java: UtilServerInjury.stunPlayer delegates to the same shared dropPlayer path as
        // drop_player, so a stunned ball carrier scatters the ball too (previously a bare
        // state mutation with no returned StepParameters at all).
        let mut game = make_game();
        let pos = add_player(&mut game, "p1", PS_STANDING);
        game.field_model.ball_coordinate = Some(pos);
        game.field_model.ball_in_play = true;
        let params = stun_player(&mut game, "p1");
        assert!(params.iter().any(|p| matches!(p, StepParameter::CatchScatterThrowInMode(CatchScatterThrowInMode::ScatterBall))));
        assert!(game.field_model.ball_moving);
        assert_eq!(game.field_model.player_state("p1").unwrap().base(), PS_STUNNED);
    }

    #[test]
    fn stun_player_always_deactivates_even_when_not_acting() {
        // Java: dropPlayer's deactivate condition is
        // `(player == actingPlayer && mode != THROWN_PLAYER) || (STUNNED == pPlayerBase)` —
        // a stunned player is deactivated unconditionally, regardless of who is acting.
        let mut game = make_game();
        add_player(&mut game, "p1", PS_STANDING);
        // Start active, to prove stun_player itself deactivates rather than the field already
        // being inactive by default.
        let active_state = game.field_model.player_state("p1").unwrap().change_active(true);
        game.field_model.set_player_state("p1", active_state);
        game.acting_player.player_id = Some("someone_else".into());
        stun_player(&mut game, "p1");
        let state = game.field_model.player_state("p1").unwrap();
        assert_eq!(state.base(), PS_STUNNED);
        assert!(!state.is_active());
    }

    #[test]
    fn stun_player_already_prone_is_left_unchanged() {
        // Java: dropPlayer's outer guard skips the state change entirely when the player is
        // already PRONE or STUNNED — shared by stunPlayer too, so a prone player stays prone
        // rather than being "upgraded" to stunned.
        let mut game = make_game();
        add_player(&mut game, "p1", PS_PRONE);
        stun_player(&mut game, "p1");
        let state = game.field_model.player_state("p1").unwrap();
        assert_eq!(state.base(), PS_PRONE);
    }

    // ── handle_injury_side_effects tests ─────────────────────────────────────

    fn make_pump_up_ir(game: &mut Game, home: bool, attacker_state: u32, injury_type: Option<&str>) -> InjuryResult {
        use ffb_model::enums::{ApothecaryMode, PS_RIP, PlayerState};
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::model::player::Player;
        use std::collections::HashSet;
        // Create attacker with PumpUpTheCrowd skill
        let mut attacker = Player {
            id: "att".into(), name: "att".into(), nr: 99,
            position_id: "pos".into(), player_type: PlayerType::Regular,
            gender: PlayerGender::Male, movement: 6, strength: 3, agility: 3,
            passing: 4, armour: 8, starting_skills: vec![], extra_skills: vec![],
            temporary_skills: vec![], used_skills: HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        };
        attacker.extra_skills.push(SkillWithValue { skill_id: SkillId::PumpUpTheCrowd, value: None });
        let coord = FieldCoordinate::new(5, 5);
        if home {
            game.team_home.players.push(attacker);
        } else {
            game.team_away.players.push(attacker);
        }
        game.field_model.set_player_coordinate("att", coord);
        game.field_model.set_player_state("att", PlayerState::new(attacker_state));

        let mut ir = InjuryResult::new(ApothecaryMode::Defender);
        ir.injury_context_mut().attacker_id = Some("att".into());
        ir.injury_context_mut().injury = Some(PlayerState::new(PS_RIP));
        ir.injury_context_mut().injury_type_name = injury_type.map(|s| s.to_string());
        ir
    }

    #[test]
    fn handle_injury_side_effects_no_attacker_no_events() {
        use ffb_model::enums::ApothecaryMode;
        let mut game = make_game();
        let ir = InjuryResult::new(ApothecaryMode::Defender);
        let events = handle_injury_side_effects(&mut game, &ir);
        assert!(events.is_empty());
    }

    #[test]
    fn handle_injury_side_effects_block_casualty_emits_pump_up_event() {
        use ffb_model::enums::PS_STANDING;
        use ffb_model::events::GameEvent;
        let mut game = make_game();
        game.home_playing = true;
        let ir = make_pump_up_ir(&mut game, true, PS_STANDING, Some("Block"));
        let events = handle_injury_side_effects(&mut game, &ir);
        assert_eq!(events.len(), 1);
        assert!(matches!(&events[0], GameEvent::PumpUpTheCrowdReRoll { player_id }
            if player_id == "att"));
        assert_eq!(game.turn_data_home.rerolls, 1);
    }

    /// Java handlePumpUp: `hasUnusedSkillWithProperty(...)` gates the grant, which marks the skill
    /// used and writes ReportPumpUpTheCrowdReRoll — a second casualty grants nothing more.
    #[test]
    fn pump_up_reports_once_and_needs_the_skill_unused() {
        use ffb_model::enums::PS_STANDING;
        use ffb_model::report::report_id::ReportId;
        let mut game = make_game();
        game.home_playing = true;
        let ir = make_pump_up_ir(&mut game, true, PS_STANDING, Some("Block"));
        assert_eq!(handle_injury_side_effects(&mut game, &ir).len(), 1);
        assert!(game.report_list.has_report(ReportId::PUMP_UP_THE_CROWD_RE_ROLL));
        assert!(handle_injury_side_effects(&mut game, &ir).is_empty());
        assert_eq!(game.turn_data_home.rerolls, 1);
    }

    #[test]
    fn handle_injury_side_effects_non_block_no_event() {
        use ffb_model::enums::PS_STANDING;
        let mut game = make_game();
        game.home_playing = true;
        let ir = make_pump_up_ir(&mut game, true, PS_STANDING, Some("Foul"));
        let events = handle_injury_side_effects(&mut game, &ir);
        // BB2025 rules: only Block casualties grant pump-up
        assert!(events.is_empty());
    }

    #[test]
    fn handle_injury_side_effects_mixed_rules_any_casualty() {
        use ffb_model::enums::{ApothecaryMode, PS_STANDING, PS_RIP, PlayerState};
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::model::player::Player;
        use std::collections::HashSet;
        use ffb_model::events::GameEvent;
        let mut game = Game::new(
            test_team("home", 0), test_team("away", 0), Rules::Bb2016
        );
        game.home_playing = true;
        // Create attacker with PumpUpTheCrowd on BB2016
        let mut attacker = Player {
            id: "att".into(), name: "att".into(), nr: 99,
            position_id: "pos".into(), player_type: PlayerType::Regular,
            gender: PlayerGender::Male, movement: 6, strength: 3, agility: 3,
            passing: 4, armour: 8, starting_skills: vec![], extra_skills: vec![],
            temporary_skills: vec![], used_skills: HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        };
        attacker.extra_skills.push(SkillWithValue { skill_id: SkillId::PumpUpTheCrowd, value: None });
        let coord = FieldCoordinate::new(5, 5);
        game.team_home.players.push(attacker);
        game.field_model.set_player_coordinate("att", coord);
        game.field_model.set_player_state("att", PlayerState::new(PS_STANDING));
        let mut ir = InjuryResult::new(ApothecaryMode::Defender);
        ir.injury_context_mut().attacker_id = Some("att".into());
        ir.injury_context_mut().injury = Some(PlayerState::new(PS_RIP));
        ir.injury_context_mut().injury_type_name = Some("Foul".into()); // Not Block — but mixed accepts any cas
        let events = handle_injury_side_effects(&mut game, &ir);
        assert_eq!(events.len(), 1);
        assert!(matches!(&events[0], GameEvent::PumpUpTheCrowdReRoll { .. }));
    }

    // ── handle_raise_dead tests ────────────────────────────────────────────────

    fn make_rip_ir(defender_id: &str) -> InjuryResult {
        use ffb_model::enums::{ApothecaryMode, PS_RIP, PlayerState};
        let mut ir = InjuryResult::new(ApothecaryMode::Defender);
        ir.injury_context_mut().defender_id = Some(defender_id.into());
        ir.injury_context_mut().injury = Some(PlayerState::new(PS_RIP));
        ir
    }

    #[test]
    fn handle_raise_dead_creates_zombie_for_necromancer_team() {
        use ffb_model::enums::PS_RIP;
        use ffb_model::events::GameEvent;
        let mut away = test_team("away", 0);
        away.roster_id = "necromantic.lrb6".into();
        away.necromancer = true;
        let mut game = Game::new(test_team("home", 0), away, Rules::Bb2016);
        add_player(&mut game, "dead1", PS_RIP);

        let ir = make_rip_ir("dead1");
        let events = handle_injury_side_effects(&mut game, &ir);

        assert_eq!(game.team_away.players.len(), 1, "zombie should be added to the necromancer team");
        assert_eq!(game.team_away.players[0].position_id, "necromantic.zombie");
        assert_eq!(game.game_result.away.raised_dead, 1);
        assert!(events.iter().any(|e| matches!(e, GameEvent::PlayerAdded { team_id, .. } if team_id == "away")));
    }

    /// Java UtilServerInjury :237 / :274 `necroTeam.getRoster().getRaisedRosterPosition()`: the
    /// roster the team carries, which for a team decoded from a game's JSON (a FUMBBL replay) has
    /// an id no data file knows.
    #[test]
    fn handle_raise_dead_reads_the_roster_the_team_carries() {
        use ffb_model::enums::PS_RIP;
        let mut away = test_team("away", 0);
        away.roster_id = "fumbbl_roster_not_in_the_data_files".into();
        away.necromancer = true;
        let mut roster = ffb_model::data::loader::find_roster("necromantic.lrb6", Rules::Bb2016)
            .expect("necromantic roster");
        roster.id = away.roster_id.clone();
        away.roster = Some(Box::new(roster));
        let mut game = Game::new(test_team("home", 0), away, Rules::Bb2016);
        add_player(&mut game, "dead1", PS_RIP);

        handle_injury_side_effects(&mut game, &make_rip_ir("dead1"));

        assert_eq!(game.team_away.players.len(), 1, "the carried roster's zombie is raised");
        assert_eq!(game.team_away.players[0].position_id, "necromantic.zombie");
    }

    /// Java handleRaiseDead reads `injuryContext().getPlayerState()`, the worse of the casualty and
    /// Decay's second roll: a BADLY_HURT first roll with a DEAD decay roll is raised.
    #[test]
    fn handle_raise_dead_reads_the_decay_roll() {
        use ffb_model::enums::{ApothecaryMode, PS_BADLY_HURT, PS_RIP, PlayerState};
        let mut away = test_team("away", 0);
        away.roster_id = "necromantic.lrb6".into();
        away.necromancer = true;
        let mut game = Game::new(test_team("home", 0), away, Rules::Bb2016);
        add_player(&mut game, "dead1", PS_RIP);

        let mut ir = InjuryResult::new(ApothecaryMode::Defender);
        ir.injury_context_mut().defender_id = Some("dead1".into());
        ir.injury_context_mut().injury = Some(PlayerState::new(PS_BADLY_HURT));
        ir.injury_context_mut().injury_decay = Some(PlayerState::new(PS_RIP));
        handle_injury_side_effects(&mut game, &ir);

        assert_eq!(game.team_away.players.len(), 1, "the decayed-to-dead player is raised");
        assert_eq!(game.game_result.away.raised_dead, 1);
    }

    #[test]
    fn handle_raise_dead_noop_when_not_rip() {
        use ffb_model::enums::{ApothecaryMode, PS_KNOCKED_OUT, PlayerState};
        let mut away = test_team("away", 0);
        away.roster_id = "necromantic.lrb6".into();
        away.necromancer = true;
        let mut game = Game::new(test_team("home", 0), away, Rules::Bb2016);
        add_player(&mut game, "dead1", PS_KNOCKED_OUT);

        let mut ir = InjuryResult::new(ApothecaryMode::Defender);
        ir.injury_context_mut().defender_id = Some("dead1".into());
        ir.injury_context_mut().injury = Some(PlayerState::new(PS_KNOCKED_OUT));
        handle_injury_side_effects(&mut game, &ir);

        assert!(game.team_away.players.is_empty());
        assert_eq!(game.game_result.away.raised_dead, 0);
    }

    #[test]
    fn handle_raise_dead_noop_without_necromancer_or_vampire_lord() {
        use ffb_model::enums::PS_RIP;
        let away = test_team("away", 0); // no necromancer, no vampire_lord
        let mut game = Game::new(test_team("home", 0), away, Rules::Bb2016);
        add_player(&mut game, "dead1", PS_RIP);

        let ir = make_rip_ir("dead1");
        handle_injury_side_effects(&mut game, &ir);

        assert!(game.team_away.players.is_empty());
        assert_eq!(game.game_result.away.raised_dead, 0);
    }

    #[test]
    fn handle_raise_dead_raises_thrall_for_vampire_lord_team() {
        use ffb_model::enums::PS_RIP;
        let mut away = test_team("away", 0);
        away.roster_id = "necromantic.lrb6".into();
        away.vampire_lord = true;
        let mut game = Game::new(test_team("home", 0), away, Rules::Bb2016);
        add_player(&mut game, "dead1", PS_RIP);

        let ir = make_rip_ir("dead1");
        handle_injury_side_effects(&mut game, &ir);

        assert_eq!(game.team_away.players.len(), 1);
        assert_eq!(game.team_away.players[0].player_type, PlayerType::RaisedFromDead);
        assert_eq!(game.game_result.away.raised_dead, 1);
    }

    #[test]
    fn handle_raise_dead_emits_raise_dead_report() {
        use ffb_model::enums::PS_RIP;
        let mut away = test_team("away", 0);
        away.roster_id = "necromantic.lrb6".into();
        away.necromancer = true;
        let mut game = Game::new(test_team("home", 0), away, Rules::Bb2016);
        add_player(&mut game, "dead1", PS_RIP);

        let ir = make_rip_ir("dead1");
        handle_injury_side_effects(&mut game, &ir);

        assert_eq!(game.report_list.size(), 1);
        assert!(game.report_list.has_report(ffb_model::report::report_id::ReportId::RAISE_DEAD));
    }

    // ── is_worth_spps / is_caused_by_opponent propagation (Phase ABD) ────────

    #[test]
    fn handle_injury_propagates_block_worth_spps_and_caused_by_opponent() {
        use crate::injury::injuryType::injury_type_block::{BlockMode, InjuryTypeBlock};
        let mut game = make_game();
        add_player(&mut game, "p1", PS_STANDING);
        let mut t = InjuryTypeBlock::new(BlockMode::Regular, true);
        let mut rng = GameRng::new(1);
        let result = run_handle_injury(&mut game, &mut rng, &mut t, "p1");
        assert!(result.injury_context.is_worth_spps);
        assert!(result.injury_context.is_caused_by_opponent);
    }

    #[test]
    fn handle_injury_propagates_foul_neither_worth_spps_nor_caused_by_opponent() {
        use crate::injury::injuryType::injury_type_foul::InjuryTypeFoul;
        let mut game = make_game();
        add_player(&mut game, "p1", PS_STANDING);
        let mut t = InjuryTypeFoul::new();
        let mut rng = GameRng::new(1);
        let result = run_handle_injury(&mut game, &mut rng, &mut t, "p1");
        assert!(!result.injury_context.is_worth_spps);
        assert!(!result.injury_context.is_caused_by_opponent);
    }

    #[test]
    fn handle_injury_propagates_foul_for_spp_both_true() {
        use crate::injury::injuryType::injury_type_foul_for_spp::InjuryTypeFoulForSpp;
        let mut game = make_game();
        add_player(&mut game, "p1", PS_STANDING);
        let mut t = InjuryTypeFoulForSpp::new();
        let mut rng = GameRng::new(1);
        let result = run_handle_injury(&mut game, &mut rng, &mut t, "p1");
        assert!(result.injury_context.is_worth_spps);
        assert!(result.injury_context.is_caused_by_opponent);
    }

    #[test]
    fn handle_injury_propagates_crowd_push_neither_flag() {
        use crate::injury::injuryType::injury_type_crowd_push::InjuryTypeCrowdPush;
        let mut game = make_game();
        add_player(&mut game, "p1", PS_STANDING);
        let mut t = InjuryTypeCrowdPush::new();
        let mut rng = GameRng::new(1);
        let result = run_handle_injury(&mut game, &mut rng, &mut t, "p1");
        assert!(!result.injury_context.is_worth_spps);
        assert!(!result.injury_context.is_caused_by_opponent);
    }

    #[test]
    fn handle_injury_propagates_crowd_push_for_spp_caused_by_opponent_only_asymmetry() {
        // CrowdPushForSpp overrides isCausedByOpponent=true (unlike base CrowdPush), matching
        // FoulForSpp's asymmetry — both flip independently of worth_spps.
        use crate::injury::injuryType::injury_type_crowd_push_for_spp::InjuryTypeCrowdPushForSpp;
        let mut game = make_game();
        add_player(&mut game, "p1", PS_STANDING);
        let mut t = InjuryTypeCrowdPushForSpp::new();
        let mut rng = GameRng::new(1);
        let result = run_handle_injury(&mut game, &mut rng, &mut t, "p1");
        assert!(result.injury_context.is_worth_spps);
        assert!(result.injury_context.is_caused_by_opponent);
    }

    #[test]
    fn handle_injury_block_casualty_increments_attacker_casualty_counter() {
        // Previously impossible: is_worth_spps/is_caused_by_opponent were never populated in
        // production, so InjuryResult::apply_to's casualty-counter gate never fired for any
        // injury type. Seed chosen to produce a casualty (d16 >= 9) on the injury roll.
        use crate::injury::injuryType::injury_type_block::{BlockMode, InjuryTypeBlock};
        let mut game = make_game();
        add_player(&mut game, "attacker", PS_STANDING);
        add_away_player(&mut game, "defender", PS_STANDING);
        let mut t = InjuryTypeBlock::new(BlockMode::Regular, true);
        let mut rng = GameRng::new(1);
        let coord = game.field_model.player_coordinate("defender").unwrap();
        let result = handle_injury(&mut game, &mut rng, &mut t, Some("attacker"), "defender", coord, None, None, ApothecaryMode::Defender);
        result.apply_to(&mut game);
        if result.injury_context.suffered_injury.map(|s| s.is_casualty()).unwrap_or(false) {
            let pr = game.game_result.home.player_result("attacker");
            assert!(pr.is_some() && pr.unwrap().casualties >= 1, "attacker casualty counter should increment");
        }
    }

    /// Java `UtilServerInjury.dropPlayer` rolls a full `InjuryTypeBallAndChain` injury for a
    /// `placedProneCausesInjuryRoll` player instead of placing it PRONE. The rng-less `drop_player`
    /// skips that, so each Ball & Chain player dropped cost 2 missing d6 (goblin bb2016 seed 1 i=1:
    /// a Fanatic-vs-Fanatic both-down needs FOUR injury rolls — B&C + block for the defender AND
    /// the attacker — where Rust rolled only the two block injuries).
    #[test]
    /// Java deactivates a dropped player only when it is the acting player AND the mode is not
    /// THROWN_PLAYER: `(player == actingPlayer && mode != THROWN_PLAYER) || (STUNNED == base)`.
    /// The mode term matters exactly when a thrown player has been handed the activation (a BB2020
    /// swoop does this), and the compared state hash cannot see the ACTIVE bit at all — the loss
    /// showed up only as the two agents' activation picks drifting apart (goblin bb2020 seed 9).
    #[test]
    fn dropping_a_thrown_acting_player_keeps_it_active() {
        for (mode, expect_active) in [
            (ApothecaryMode::ThrownPlayer, true),
            (ApothecaryMode::Defender, false),
        ] {
            let mut game = make_game();
            add_player(&mut game, "p1", PS_STANDING);
            // Mark it ACTIVE and make it the acting player, as a swoop hand-over does.
            let active_state = PlayerState::new(PS_STANDING).change_active(true);
            game.field_model.set_player_state("p1", active_state);
            game.acting_player.player_id = Some("p1".into());

            let mut rng = GameRng::new(0);
            drop_player_rng(&mut game, &mut rng, "p1", false, mode);

            let after = game.field_model.player_state("p1").unwrap();
            assert_eq!(after.base(), PS_PRONE, "{mode:?}: the player is dropped prone either way");
            assert_eq!(after.is_active(), expect_active,
                "{mode:?}: ACTIVE bit after dropping the acting player");
        }
    }

    /// Java dropPlayer :392 `updateMoveSquares(gameState, false)`: the acting player who is
    /// dropped keeps no move square.
    #[test]
    fn a_dropped_acting_player_keeps_no_move_square() {
        let mut game = make_game();
        add_player(&mut game, "p1", PS_STANDING);
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.player_action = Some(ffb_model::enums::PlayerAction::Move);
        game.field_model.add_move_square(ffb_model::types::MoveSquare::new(
            FieldCoordinate::new(6, 6), 0, 2));
        let mut rng = GameRng::new(7);
        drop_player_rng(&mut game, &mut rng, "p1", false, ApothecaryMode::Defender);
        assert!(game.field_model.move_squares.is_empty());
    }

    #[test]
    fn drop_player_rng_rolls_the_chain_injury_for_a_ball_and_chain_player() {
        let roll = |ball_and_chain: bool| {
            let mut game = make_game();
            game.rules = Rules::Bb2016;
            add_player(&mut game, "p1", PS_STANDING);
            if ball_and_chain {
                if let Some(p) = game.team_home.player_mut("p1") {
                    p.starting_skills.push(SkillWithValue::new(SkillId::BallAndChain));
                }
            }
            let mut rng = GameRng::new(7);
            let params = drop_player_rng(&mut game, &mut rng, "p1", false, ApothecaryMode::Defender);
            let published_injury = params.iter()
                .any(|p| matches!(p, StepParameter::InjuryResult(_)));
            (rng.call_count, published_injury, game.field_model.player_state("p1").map(|s| s.base()))
        };

        let (calls_bc, injury_bc, state_bc) = roll(true);
        assert_eq!(calls_bc, 2, "a Ball & Chain drop must roll the 2d6 chain injury");
        assert!(injury_bc, "the chain injury result must be published for the apothecary step");
        assert_ne!(state_bc, Some(PS_PRONE), "a Ball & Chain player is NOT placed prone by dropPlayer");

        let (calls_plain, injury_plain, state_plain) = roll(false);
        assert_eq!(calls_plain, 0, "a regular drop rolls nothing");
        assert!(!injury_plain, "a regular drop publishes no injury result");
        assert_eq!(state_plain, Some(PS_PRONE), "a regular player is placed prone");
    }

    /// Java's `dropPlayer` puts the Ball & Chain branch and the place-PRONE/STUNNED branch in an
    /// `if/else` over the STATE CHANGE ONLY — the ball handling below it (`DROPPED_BALL_CARRIER`,
    /// `SCATTER_BALL`, the turnover) sits OUTSIDE that `if/else`. Rust's B&C branch returned early,
    /// so dropping a Ball & Chain player standing on a loose ball never bounced it: goblin bb2016
    /// seed 19 i=3, the Fanatic blitzed off the ball square, went down, and Java rolled a d8
    /// `StepCatchScatterThrowIn.scatterBall` (rng 29) that Rust never rolled.
    #[test]
    fn ball_and_chain_drop_on_the_ball_square_still_scatters_the_ball() {
        let mut game = make_game();
        game.rules = Rules::Bb2016;
        add_player(&mut game, "bc", PS_STANDING);
        if let Some(p) = game.team_home.player_mut("bc") {
            p.starting_skills.push(SkillWithValue::new(SkillId::BallAndChain));
        }
        let coord = game.field_model.player_coordinate("bc").unwrap();
        game.field_model.ball_coordinate = Some(coord);
        game.field_model.ball_in_play = true;
        game.field_model.ball_moving = false;

        let mut rng = GameRng::new(11);
        let params = drop_player_rng(&mut game, &mut rng, "bc", false, ApothecaryMode::Defender);

        assert!(params.iter().any(|p| matches!(p, StepParameter::InjuryResult(_))),
            "the Ball & Chain chain injury is still rolled and published");
        assert!(params.iter().any(|p| matches!(
            p, StepParameter::CatchScatterThrowInMode(CatchScatterThrowInMode::ScatterBall))),
            "the loose ball under a dropped Ball & Chain player must still scatter");
        assert!(game.field_model.ball_moving, "dropPlayer sets ballMoving on the ball square");
        assert!(rng.call_count >= 2, "the chain injury's 2d6 are drawn");
    }
}
