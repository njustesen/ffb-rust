use std::collections::{HashSet, VecDeque};
use ffb_model::model::game::Game;
use ffb_model::model::player::PlayerId;
use ffb_model::types::FieldCoordinate;
use ffb_mechanics::skills::SkillId;
use ffb_mechanics::mechanics::STANDARD_GFI_SQUARES;
use ffb_model::enums::{Rules, PS_PRONE, PS_RESERVE, SkillCategory};
use crate::action::{Action, PlayerActionChoice};

/// The side (home or away) in the current game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TeamSide {
    Home,
    Away,
}

/// Returns all legal `ActivatePlayer` actions for the given side on their turn.
///
/// This lists which players can be activated and with which action type.
pub fn legal_activate_player_actions(game: &Game, side: TeamSide) -> Vec<Action> {
    let team = match side {
        TeamSide::Home => &game.team_home,
        TeamSide::Away => &game.team_away,
    };
    let opponent_team = match side {
        TeamSide::Home => &game.team_away,
        TeamSide::Away => &game.team_home,
    };
    let turn_data = match side {
        TeamSide::Home => &game.turn_data_home,
        TeamSide::Away => &game.turn_data_away,
    };

    let acted = match side {
        TeamSide::Home => &game.turn_data_home.acted_player_ids,
        TeamSide::Away => &game.turn_data_away.acted_player_ids,
    };
    let ball_coord = game.field_model.ball_coordinate;

    let mut actions = Vec::new();

    for player in &team.players {
        let pid = player.id.clone();
        if acted.contains(&pid) { continue; } // already activated this turn

        let coord = game.field_model.player_coordinate(&pid);
        let state = game.field_model.player_state(&pid);

        let coord = match coord {
            Some(c) => c,
            None => continue, // off-pitch
        };
        // Java ParityRunner.computeEligiblePlayers: `onPitch = x in 0..=25 && y in 0..=14` — a
        // boxed player keeps a coordinate of (-1,-1) with a Standing-looking base (e.g. a banned
        // Secret Weapon Bombardier), so the Some(coord) check above is NOT enough. Including him
        // made Rust's turn-start snapshot one entry longer than Java's, shifting every pick's
        // modulo for the rest of the turn (goblin bb2025 seed 99 step 23).
        if coord.x < 0 || coord.x > 25 || coord.y < 0 || coord.y > 14 {
            continue;
        }
        let state = match state {
            Some(s) => s,
            None => continue,
        };

        let is_standing = state.is_standing();
        let is_prone = state.base() == PS_PRONE;

        if !is_standing && !is_prone {
            continue; // stunned / KO / dead
        }

        // Prone players activate with MOVE (which stands them up, spending MA) or BLITZ — matching
        // Java computeEligiblePlayers (offers MOVE + BLITZ for prone, not a distinct STAND_UP). The
        // move path stands the player up prone→standing; offering StandUp here diverged from Java's
        // MOVE label AND (in Rust) left the player prone.
        if is_prone {
            actions.push(Action::ActivatePlayer {
                player_id: pid.clone(),
                player_action: PlayerActionChoice::Move,
                block_defender_id: None,
            });
            // §K Jump Up: the client's `LogicModule.isBlockActionAvailable` lets a PRONE player with
            // canStandUpForFree declare BLOCK (no preventRegularBlockAction, block allowed in this
            // turn mode, an adjacent blockable opponent). Offered between MOVE and BLITZ;
            // ParityRunner.computeEligiblePlayers inserts it at the same slot.
            if player.has_skill_property(
                    ffb_model::model::property::named_properties::NamedProperties::CAN_STAND_UP_FOR_FREE)
                && !player.has_skill_property(
                    ffb_model::model::property::named_properties::NamedProperties::PREVENT_REGULAR_BLOCK_ACTION)
                && (game.rules == Rules::Bb2016 || game.turn_mode != ffb_model::enums::TurnMode::Blitz)
                && !ffb_model::util::util_player::UtilPlayer::find_adjacent_blockable_players(
                    game, opponent_team, coord).is_empty()
            {
                actions.push(Action::ActivatePlayer {
                    player_id: pid.clone(),
                    player_action: PlayerActionChoice::Block,
                    block_defender_id: None,
                });
            }
            if !turn_data.blitz_used {
                let adj_opponent = opponent_team.players.iter().any(|op| {
                    game.field_model.player_coordinate(&op.id)
                        // ON-PITCH only — mirror Java's universal Features.onPitch filter (a boxed
                        // reserve at RSV_HOME_X=-1 is Chebyshev-adjacent to the x=0 sideline).
                        .map(|oc| oc.is_on_pitch() && oc.is_adjacent(coord))
                        .unwrap_or(false)
                        && game.field_model.player_state(&op.id)
                            .map(|os| os.has_tacklezones())
                            .unwrap_or(false)
                });
                if adj_opponent {
                    actions.push(Action::ActivatePlayer {
                        player_id: pid.clone(),
                        // A prone player blitzing declares plain BLITZ (dispatched as BLITZ_MOVE), NOT
                        // STAND_UP_BLITZ — Java ParityRunner.computeEligiblePlayers offers a prone player
                        // [MOVE, BLITZ] and the stand-up is handled by the standing_up activation flow
                        // (mirrors the prone MOVE case above). Offering StandUpBlitz diverged from Java's
                        // BLITZ label and dispatched a different step sequence.
                        player_action: PlayerActionChoice::Blitz,
                        block_defender_id: None,
                    });
                }
            }
            continue;
        }

        // Standing player actions
        actions.push(Action::ActivatePlayer {
            player_id: pid.clone(),
            player_action: PlayerActionChoice::Move,
            block_defender_id: None,
        });

        // Block / Blitz: require adjacent standing opponent; Block + Blitz both use blitz slot.
        // Mirrors Java computeEligiblePlayers: only offered when hasAdjacentBlockTarget().
        // No standalone move-into-contact Blitz — matches Java parity contract exactly.
        if !turn_data.blitz_used {
            let adj_standing_opponent = opponent_team.players.iter().any(|op| {
                game.field_model.player_coordinate(&op.id)
                    .map(|oc| oc.is_on_pitch() && oc.is_adjacent(coord))
                    .unwrap_or(false)
                    && game.field_model.player_state(&op.id)
                        .map(|os| os.has_tacklezones())
                        .unwrap_or(false)
            });
            if adj_standing_opponent {
                actions.push(Action::ActivatePlayer {
                    player_id: pid.clone(),
                    player_action: PlayerActionChoice::Block,
                    block_defender_id: None,
                });
                actions.push(Action::ActivatePlayer {
                    player_id: pid.clone(),
                    player_action: PlayerActionChoice::Blitz,
                    block_defender_id: None,
                });
            }
        }

        // Pass: only the ball-carrier can pass, and only if no skill forbids a regular pass.
        // Java gates this on the PROPERTY, not on a list of skill ids:
        //   `!p.hasSkillProperty(NamedProperties.preventRegularPassAction)`
        // (ParityRunner.computeEligiblePlayers, mirroring the engine). Rust hardcoded
        // `!MyBall && !NoBall`, which misses every OTHER skill that registers the property —
        // `bb2016/NoHands` and `bb2016/BallAndChain` both do. The goblin Fanatic carries both, so a
        // Fanatic standing on the ball got a 5-action snapshot here against Java's 4, and the shared
        // actionRng modulo picked a different action: goblin bb2016 seed 19 i=3, Java
        // `live=[MOVE,BLOCK,BLITZ,HAND_OVER] idx=2 → BLITZ` vs Rust
        // `[Move,Block,Blitz,Pass,HandOver] idx=0 → Move`.
        let prevents_regular_pass = player.has_skill_property(
            ffb_model::model::property::named_properties::NamedProperties::PREVENT_REGULAR_PASS_ACTION,
        );
        if !turn_data.pass_used && !prevents_regular_pass && ball_coord == Some(coord) {
            actions.push(Action::ActivatePlayer {
                player_id: pid.clone(),
                player_action: PlayerActionChoice::Pass,
                block_defender_id: None,
            });
        }

        // Hail Mary Pass: a canPassToAnySquare carrier declares HAIL_MARY_PASS as its own action
        // (StepDispatchPassing routes on it). Offered DIRECTLY AFTER Pass — ParityRunner inserts
        // it at the same slot, and the two turn-start snapshots must match in length and order.
        if !turn_data.pass_used && ball_coord == Some(coord)
            && player.has_skill_property(
                ffb_model::model::property::named_properties::NamedProperties::CAN_PASS_TO_ANY_SQUARE,
            )
        {
            actions.push(Action::ActivatePlayer {
                player_id: pid.clone(),
                player_action: PlayerActionChoice::HailMaryPass,
                block_defender_id: None,
            });
        }

        // HandOff: ball-carrier can hand off to an adjacent teammate
        if !turn_data.hand_over_used && ball_coord == Some(coord) {
            // ON-PITCH teammates only: boxed players keep a dugout coordinate, and the two
            // engines' box encodings differ (Rust SI = (-4,0), Java's slot fell within
            // Chebyshev-1 of the (0,0) corner), so the raw adjacency disagreed on identical
            // boards — chaos bb2016 seed 23 @1e6. The harness's hasAdjacentTeammate carries
            // the same isInBounds guard.
            let teammate_adjacent = team.players.iter().any(|tp| {
                tp.id != pid
                    && game.field_model.player_coordinate(&tp.id)
                        .map(|tc| tc.is_on_pitch() && tc.is_adjacent(coord))
                        .unwrap_or(false)
            });
            if std::env::var_os("FFB_TRACE").is_some() {
                let mates: Vec<String> = team.players.iter().filter(|tp| tp.id != pid).map(|tp| {
                    let tc = game.field_model.player_coordinate(&tp.id);
                    format!("{}@{:?}adj={:?}", tp.id, tc, tc.map(|c| c.is_on_pitch() && c.is_adjacent(coord)))
                }).collect();
                eprintln!("RHANDOFF pid={pid} coord={coord:?} adj={teammate_adjacent} {}", mates.join(" "));
            }
            if teammate_adjacent {
                actions.push(Action::ActivatePlayer {
                    player_id: pid.clone(),
                    player_action: PlayerActionChoice::HandOff,
                    block_defender_id: None,
                });
            }
        }

        // Foul: requires adjacent prone/stunned opponent, and the team's foul unspent -- unless the
        // player allowsAdditionalFoul (Sneakiest of the Lot, BACKLOG §M 2b(t)): Java
        // StepInitSelecting (bb2020 :203, bb2025 :221) accepts his foul after the team's.
        // An OFFER is no skill use: keep this harness-side question out of the §M touch ledger.
        if !turn_data.foul_used || {
            let _quiet = ffb_model::skill_touch::suppress();
            player.has_skill_property(
                ffb_model::model::property::named_properties::NamedProperties::ALLOWS_ADDITIONAL_FOUL,
            )
        } {
            let foul_target_exists = opponent_team.players.iter().any(|op| {
                game.field_model.player_coordinate(&op.id)
                    .map(|oc| oc.is_on_pitch() && oc.is_adjacent(coord))
                    .unwrap_or(false)
                    && game.field_model.player_state(&op.id)
                        .map(|os| !os.has_tacklezones() && (os.base() == PS_PRONE || os.base() == ffb_model::enums::PS_STUNNED))
                        .unwrap_or(false)
            });
            if foul_target_exists {
                actions.push(Action::ActivatePlayer {
                    player_id: pid.clone(),
                    player_action: PlayerActionChoice::Foul,
                    block_defender_id: None,
                });
            }
        }

        // ThrowBomb: Java ParityRunner gates on `!td.isBombUsed()` + the
        // enableThrowBombAction PROPERTY (never the pass slot: Java kept offering
        // THROW_BOMB after the team's pass — goblin bb2016 seed 2 k=58, the one-row
        // candidate gap). bombUsed is only ever SET by bb2020/bb2025 StepInitBomb,
        // so in bb2016 the bomb stays available all game, exactly like Java.
        if !turn_data.bomb_used
            && player.has_skill_property(ffb_model::model::property::NamedProperties::ENABLE_THROW_BOMB_ACTION)
        {
            actions.push(Action::ActivatePlayer {
                player_id: pid.clone(),
                player_action: PlayerActionChoice::ThrowBomb,
                block_defender_id: None,
            });

            // All You Can Eat (bb2020+ star special): the client's isAllYouCanEatAvailable
            // rule — Throw Bomb available + REGULAR turn mode + unused
            // canUseThrowBombActionTwice. Offer sits DIRECTLY AFTER ThrowBomb; ParityRunner
            // mirrors the position.
            if game.turn_mode == ffb_model::enums::TurnMode::Regular
                && player.has_skill(SkillId::AllYouCanEat)
                && !player.used_skills.contains(&SkillId::AllYouCanEat)
            {
                actions.push(Action::ActivatePlayer {
                    player_id: pid.clone(),
                    player_action: PlayerActionChoice::AllYouCanEat,
                    block_defender_id: None,
                });
            }
        }

        // ThrowTeamMate: player must have ThrowTeamMate skill and an adjacent teammate.
        // Availability follows the edition's `TtmMechanic.isTtmAvailable`: BB2025 tests its own
        // `ttmUsed` flag, while BB2016 and BB2020 spend the team's once-per-turn PASS on the throw
        // and test `!isPassUsed()`. Offering a second BB2020 throw after the pass was gone got the
        // command refused by StepInitSelecting, which advanced nothing and spun the turn.
        let ttm_available = if game.rules == ffb_model::enums::Rules::Bb2025 {
            !turn_data.ttm_used
        } else {
            !turn_data.ttm_used && !turn_data.pass_used
        };
        if ttm_available && player.has_skill(SkillId::ThrowTeamMate) {
            let adjacent_teammate = team.players.iter().any(|tp| {
                tp.id != pid
                    && game.field_model.player_coordinate(&tp.id)
                        // ON-PITCH teammates only (mirrors the HandOff site above and Java's
                        // universal Features.onPitch filter): a boxed reserve at RSV_HOME_X=-1 is
                        // Chebyshev-adjacent to the x=0 sideline, so without this guard a boxed
                        // teammate injected a phantom TTM/KTM action → the agent's action list grew
                        // by one → its modulo pick shifted (chaos_pact bb2020 @1.0 seed 50).
                        .map(|tc| tc.is_on_pitch() && tc.is_adjacent(coord))
                        .unwrap_or(false)
            });
            if adjacent_teammate {
                actions.push(Action::ActivatePlayer {
                    player_id: pid.clone(),
                    player_action: PlayerActionChoice::ThrowTeamMate,
                    block_defender_id: None,
                });
            }
        }

        // KickTeamMate: player must have the Kick Team-Mate skill and an adjacent teammate.
        // Availability follows the edition's `TtmMechanic.isKtmAvailable`: BB2020 and BB2025 test
        // their own `ktmUsed` flag, while BB2016 spends the team's BLITZ on the kick
        // (`bb2016/TtmMechanic.isKtmAvailable` is `!turnData.isBlitzUsed()`). This was gated to
        // BB2025 alone, which left the whole mechanic unreachable in BB2020 even though
        // `skill/mixed/KickTeamMate` is registered for BB2020 and the BB2020 ogre roster carries it.
        let ktm_available = if game.rules == Rules::Bb2016 {
            !turn_data.blitz_used
        } else {
            !turn_data.ktm_used
        };
        if ktm_available && player.has_skill(SkillId::KickTeamMate) {
            let adjacent_teammate = team.players.iter().any(|tp| {
                tp.id != pid
                    && game.field_model.player_coordinate(&tp.id)
                        // ON-PITCH teammates only (mirrors the HandOff site above and Java's
                        // universal Features.onPitch filter): a boxed reserve at RSV_HOME_X=-1 is
                        // Chebyshev-adjacent to the x=0 sideline, so without this guard a boxed
                        // teammate injected a phantom TTM/KTM action → the agent's action list grew
                        // by one → its modulo pick shifted (chaos_pact bb2020 @1.0 seed 50).
                        .map(|tc| tc.is_on_pitch() && tc.is_adjacent(coord))
                        .unwrap_or(false)
            });
            if adjacent_teammate {
                actions.push(Action::ActivatePlayer {
                    player_id: pid.clone(),
                    player_action: PlayerActionChoice::KickTeamMate,
                    block_defender_id: None,
                });
            }
        }

        // Multiple Block (bb2020/bb2025): the client's isMultiBlockActionAvailable rule —
        // canBlockTwoAtOnce (uncancelled) + standing + MORE THAN ONE adjacent blockable
        // opponent. bb2016's multi-block is a different mechanism (MULTI_BLOCK_DEFENDER_ID on
        // ordinary Block sequences) and never dispatches the multiblock step family, so the
        // offer is bb2020/bb2025-only. Declaring it is two-phase like Java: ActingPlayer
        // (MULTIPLE_BLOCK) then CLIENT_SYNCHRONOUS_MULTI_BLOCK with both targets.
        // bb2016 (R3.1): the same client rule with bb2016 Multiple Block's property,
        // canBlockMoreThanOnce (LogicModule.isMultiBlockActionAvailable :302-316). Its blocks run
        // one after the other through the ordinary Block sequence: the first target is folded into
        // the declaration like a BLOCK's, the second is asked at the re-pushed StepInitBlocking.
        let multi_block_property = if game.rules == Rules::Bb2016 {
            ffb_model::model::property::named_properties::NamedProperties::CAN_BLOCK_MORE_THAN_ONCE
        } else {
            ffb_model::model::property::named_properties::NamedProperties::CAN_BLOCK_TWO_AT_ONCE
        };
        if player.has_skill_property(multi_block_property)
            && !player.has_skill_property(
                ffb_model::model::property::named_properties::NamedProperties::PREVENT_REGULAR_BLOCK_ACTION,
            )
        {
            let blockable = ffb_model::util::util_player::UtilPlayer::find_adjacent_blockable_players(
                game, opponent_team, coord,
            );
            if blockable.len() > 1 {
                actions.push(Action::ActivatePlayer {
                    player_id: pid.clone(),
                    player_action: PlayerActionChoice::MultipleBlock,
                    block_defender_id: None,
                });
            }
        }

        // bb2025 declared block alternatives — the client's `SelectLogicModule.actionContext`
        // rule: `isSpecialBlockActionAvailable` (no preventRegularBlockAction, block allowed in
        // this turn mode, not PRONE, an adjacent blockable opponent) AND
        // `canDeclareSkillAction(property, state)` (an UNUSED skill with the property whose
        // declare condition — STANDING for all four bb2025 skills — holds). Offered in the
        // client's order STAB, CHAINSAW, PROJECTILE_VOMIT, BREATHE_FIRE, after MULTIPLE_BLOCK;
        // ParityRunner.computeEligiblePlayers inserts them at the same slot (BACKLOG §K).
        if game.rules == Rules::Bb2025
            && !player.has_skill_property(
                ffb_model::model::property::named_properties::NamedProperties::PREVENT_REGULAR_BLOCK_ACTION,
            )
            && game.turn_mode != ffb_model::enums::TurnMode::Blitz
            && state.base() == ffb_model::enums::PS_STANDING
            && !ffb_model::util::util_player::UtilPlayer::find_adjacent_blockable_players(
                game, opponent_team, coord,
            ).is_empty()
        {
            use ffb_model::model::property::named_properties::NamedProperties as NP;
            for (property, choice) in [
                (NP::PROVIDES_STAB_BLOCK_ALTERNATIVE, PlayerActionChoice::Stab),
                (NP::PROVIDES_CHAINSAW_BLOCK_ALTERNATIVE, PlayerActionChoice::Chainsaw),
                (NP::CAN_PERFORM_ARMOUR_ROLL_INSTEAD_OF_BLOCK_THAT_MIGHT_FAIL,
                    PlayerActionChoice::ProjectileVomit),
                (NP::CAN_PERFORM_ARMOUR_ROLL_INSTEAD_OF_BLOCK_THAT_MIGHT_FAIL_WITH_TURNOVER,
                    PlayerActionChoice::BreatheFire),
            ] {
                if player.has_unused_skill_with_property(property) {
                    actions.push(Action::ActivatePlayer {
                        player_id: pid.clone(),
                        player_action: choice,
                        block_defender_id: None,
                    });
                }
            }
        }

        // bb2020/bb2025 GAZE (§K): the client's `isHypnoticGazeActionAvailable(true, player,
        // inflictsConfusion)` -- both editions declare the gaze at the start
        // (`declareGazeActionAtStart`), so `canGaze` reduces to an unused inflictsConfusion skill on
        // an active player, plus `isGazeActionAllowed` (not the kick-off Blitz turn; bb2025 also not
        // PRONE, which a standing player never is). Declared as GAZE_MOVE; offered after the block
        // alternatives, ParityRunner.computeEligiblePlayers inserts it at the same slot.
        // bb2020 dispatches GAZE_MOVE into the SELECT_GAZE_TARGET family (target chosen first,
        // then CLIENT_GAZE on the selected target); both agents drive it since BACKLOG §K.
        if matches!(game.rules, Rules::Bb2020 | Rules::Bb2025)
            && game.turn_mode != ffb_model::enums::TurnMode::Blitz
            && state.is_active()
            && (player.has_unused_skill_with_property(
                ffb_model::model::property::named_properties::NamedProperties::INFLICTS_CONFUSION)
                // §M: GAZE_ZOAT -- `isHypnoticGazeActionAvailable(true, player, canGainGaze)`, the
                // bb2020 Zoat (edition-aware: only bb2020's ExcuseMeAreYouAZoat registers it). Also
                // declared GAZE_MOVE; the agent sends the UseSkill at the gaze-target prompt.
                || player.all_skill_ids().any(|id| id.has_property_in(game.rules,
                    ffb_model::model::property::named_properties::NamedProperties::CAN_GAIN_GAZE)
                    && !player.used_skills.contains(&id)))
        {
            actions.push(Action::ActivatePlayer {
                player_id: pid.clone(),
                player_action: PlayerActionChoice::HypnoticGaze,
                block_defender_id: None,
            });
        }

        // Treacherous (bb2020+ star special): the client's isTreacherousAvailable rule —
        // unused canStabTeamMateForBall skill + an adjacent BLOCKABLE teammate carrying the
        // ball (bb2025 SelectLogicModule.isTreacherousAvailable: UtilCards.hasUnusedSkill…
        // && findAdjacentBlockablePlayers(actingTeam, coord).anyMatch(hasBall)). Declaring it
        // maps to the client's ActingPlayer(PASS_MOVE)+UseSkill(treacherous) command pair.
        // Offer sits DIRECTLY AFTER KickTeamMate — ParityRunner inserts it at the same slot.
        if player.has_skill(SkillId::Treacherous)
            && !player.used_skills.contains(&SkillId::Treacherous)
        {
            let carrier_adjacent =
                ffb_model::util::util_player::UtilPlayer::find_adjacent_blockable_players(
                    game, team, coord,
                )
                .into_iter()
                .any(|tp_id| ffb_model::util::util_player::UtilPlayer::has_ball(game, tp_id));
            if carrier_adjacent {
                actions.push(Action::ActivatePlayer {
                    player_id: pid.clone(),
                    player_action: PlayerActionChoice::Treacherous,
                    block_defender_id: None,
                });
            }
        }

        // Raiding Party (bb2025 star special): the client's isRaidingPartyAvailable rule
        // (LogicModule :200-237) — unused canMoveOpenTeamMate + an acting-team mate that is
        // STANDING, within 5 steps, OPEN (no adjacent opponents with tacklezones) and has an
        // adjacent EMPTY in-field square that itself neighbours an opponent. Offer sits
        // DIRECTLY AFTER Treacherous; ParityRunner mirrors the same position.
        if player.has_skill(SkillId::RaidingParty)
            && !player.used_skills.contains(&SkillId::RaidingParty)
        {
            let own_team = if game.team_home.has_player(pid.as_str()) { &game.team_home } else { &game.team_away };
            let eligible_mate = own_team.players.iter().any(|tm| {
                let Some(tc) = game.field_model.player_coordinate(&tm.id) else { return false };
                let Some(ts) = game.field_model.player_state(&tm.id) else { return false };
                if !ts.is_standing() { return false; }
                if tc.distance_in_steps(coord) > 5 { return false; }
                let open = !opponent_team.players.iter().any(|op| {
                    game.field_model.player_coordinate(&op.id)
                        .map(|oc| oc.is_on_pitch() && oc.is_adjacent(tc)
                            && game.field_model.player_state(&op.id)
                                .map(|os| os.has_tacklezones()).unwrap_or(false))
                        .unwrap_or(false)
                });
                if !open { return false; }
                // an adjacent empty in-field square that neighbours an opponent
                let mut sq = Vec::new();
                for dx in -1i32..=1 { for dy in -1i32..=1 {
                    if dx == 0 && dy == 0 { continue; }
                    let n = ffb_model::types::FieldCoordinate::new(tc.x + dx, tc.y + dy);
                    if ffb_model::types::FieldCoordinateBounds::FIELD.is_in_bounds(n) { sq.push(n); }
                }}
                sq.into_iter().any(|s| {
                    game.field_model.player_at(s).is_none() && {
                        let mut adj = Vec::new();
                        for dx in -1i32..=1 { for dy in -1i32..=1 {
                            if dx == 0 && dy == 0 { continue; }
                            let n = ffb_model::types::FieldCoordinate::new(s.x + dx, s.y + dy);
                            if ffb_model::types::FieldCoordinateBounds::FIELD.is_in_bounds(n) { adj.push(n); }
                        }}
                        adj.into_iter().any(|a| {
                            game.field_model.player_at(a)
                                .map(|oid| opponent_team.has_player(oid))
                                .unwrap_or(false)
                        })
                    }
                })
            });
            if eligible_mate {
                actions.push(Action::ActivatePlayer {
                    player_id: pid.clone(),
                    player_action: PlayerActionChoice::RaidingParty,
                    block_defender_id: None,
                });
            }
        }

        // Look Into My Eyes (bb2025 star special): the client's isLookIntoMyEyesAvailable rule
        // — unused canStealBallFromOpponent + an adjacent BLOCKABLE opponent carrying the ball.
        // Offer sits DIRECTLY AFTER Raiding Party; ParityRunner mirrors the same position.
        if player.has_skill(SkillId::LookIntoMyEyes)
            && !player.used_skills.contains(&SkillId::LookIntoMyEyes)
        {
            let carrier_adjacent = ffb_model::util::util_player::UtilPlayer::find_adjacent_blockable_players(
                    game, opponent_team, coord,
                )
                .into_iter()
                .any(|op_id| ffb_model::util::util_player::UtilPlayer::has_ball(game, op_id));
            if carrier_adjacent {
                actions.push(Action::ActivatePlayer {
                    player_id: pid.clone(),
                    player_action: PlayerActionChoice::LookIntoMyEyes,
                    block_defender_id: None,
                });
            }
        }

        // Baleful Hex (bb2025 star special): the client's isBalefulHexAvailable rule —
        // unused canMakeOpponentMissTurn + any opponent within 5 Chebyshev steps.
        // Offer sits DIRECTLY AFTER Look Into My Eyes; ParityRunner mirrors the position.
        if player.has_skill(SkillId::BalefulHex)
            && !player.used_skills.contains(&SkillId::BalefulHex)
        {
            let opponent_near = opponent_team.players.iter().any(|op| {
                game.field_model.player_coordinate(&op.id)
                    .map(|c| c.distance_in_steps(coord) <= 5)
                    .unwrap_or(false)
            });
            if opponent_near {
                actions.push(Action::ActivatePlayer {
                    player_id: pid.clone(),
                    player_action: PlayerActionChoice::BalefulHex,
                    block_defender_id: None,
                });
            }
        }

        // Catch of the Day (bb2025 star special): the client's isCatchOfTheDayAvailable rule —
        // unused canGetBallOnGround + ball on the ground (isBallMoving) within 3 steps.
        // Offer sits DIRECTLY AFTER Baleful Hex; ParityRunner mirrors the position.
        if player.has_skill(SkillId::CatchOfTheDay)
            && !player.used_skills.contains(&SkillId::CatchOfTheDay)
        {
            let ball_near = game.field_model.ball_moving
                && game.field_model.ball_coordinate
                    .map(|bc| bc.distance_in_steps(coord) <= 3)
                    .unwrap_or(false);
            if ball_near {
                actions.push(Action::ActivatePlayer {
                    player_id: pid.clone(),
                    player_action: PlayerActionChoice::CatchOfTheDay,
                    block_defender_id: None,
                });
            }
        }

        // "Blastin' Solves Everything" (bb2025 star special): the client's
        // isThenIStartedBlastinAvailable rule — unused canBlastRemotePlayer + any opponent
        // within 3 Chebyshev steps. Offer sits DIRECTLY AFTER Catch of the Day; ParityRunner
        // mirrors the position.
        // Java gates on the PROPERTY (`hasUnusedSkillWithProperty(p, canBlastRemotePlayer)`), which
        // bb2020's "Then I Started Blastin'!" registers as well; keying on the bb2025 SkillId hid
        // the offer from every bb2020 Zzharg (star tier: goblin vs black_orc bb2020 step 2).
        if player.has_unused_skill_with_property(ffb_model::model::property::named_properties::NamedProperties::CAN_BLAST_REMOTE_PLAYER) {
            let opponent_near = opponent_team.players.iter().any(|op| {
                game.field_model.player_coordinate(&op.id)
                    .map(|c| c.distance_in_steps(coord) <= 3)
                    .unwrap_or(false)
            });
            if opponent_near {
                actions.push(Action::ActivatePlayer {
                    player_id: pid.clone(),
                    player_action: PlayerActionChoice::ThenIStartedBlastin,
                    block_defender_id: None,
                });
            }
        }

        // Furious Outburst (bb2025 star special): the client's isFuriousOutburstAvailable rule
        // (LogicModule.java) — the player's state is ACTIVE and STANDING, the team's blitz is
        // not yet used, the skill is unused, and there is a BLOCKABLE opponent within 3
        // Chebyshev steps. Offer sits DIRECTLY AFTER "Blastin' Solves Everything";
        // ParityRunner mirrors the position.
        if is_furious_outburst_available(game, pid.as_str()) {
            actions.push(Action::ActivatePlayer {
                player_id: pid.clone(),
                player_action: PlayerActionChoice::FuriousOutburst,
                block_defender_id: None,
            });
        }

        // Beer Barrel Bash! (bb2020+ star special): the client's isThrowKegAvailable rule
        // (LogicModule.java) — REGULAR turn mode, base STANDING, unused canThrowKeg. Note the
        // rule itself has NO target clause; the target is chosen afterwards, in the client's
        // THROW_KEG state, from opponents within 3 (ThrowKegLogicModule.isValidTarget). Offer
        // sits DIRECTLY AFTER Furious Outburst; ParityRunner mirrors the position.
        if is_throw_keg_available(game, pid.as_str()) {
            actions.push(Action::ActivatePlayer {
                player_id: pid.clone(),
                player_action: PlayerActionChoice::ThrowKeg,
                // Folded target, filled in by the agent: Java declares in TWO commands
                // (ActingPlayer(THROW_KEG) then ClientCommandThrowKeg(target)), both landing in
                // StepInitSelecting, which publishes TARGET_PLAYER_ID.
                block_defender_id: None,
            });
        }

        // Wisdom of the White Dwarf (bb2020+ star special): the client's isWisdomAvailable rule,
        // which delegates to GameMechanic.isWisdomAvailable. Offer sits DIRECTLY AFTER
        // Beer Barrel Bash; ParityRunner mirrors the position.
        if is_wisdom_available(game, pid.as_str()) {
            actions.push(Action::ActivatePlayer {
                player_id: pid.clone(),
                player_action: PlayerActionChoice::WisdomOfTheWhiteDwarf,
                block_defender_id: None,
            });
        }

        // "Excuse Me, Are You a Zoat?" (bb2025 star special): the client's
        // isAutoGazeZoatAvailable rule — unused canGazeAutomaticallyThreeSquaresAway plus an
        // opponent WITH TACKLE ZONES within 3 that is not already distracted. Offer sits
        // DIRECTLY AFTER Wisdom; ParityRunner mirrors the position.
        if is_auto_gaze_zoat_available(game, pid.as_str()) {
            actions.push(Action::ActivatePlayer {
                player_id: pid.clone(),
                player_action: PlayerActionChoice::AutoGazeZoat,
                block_defender_id: None,
            });
        }

        // Black Ink (bb2020+ star special): the client's isBlackInkAvailable rule — unused
        // canGazeAutomatically skill + an adjacent standing-or-prone, NOT-distracted opponent
        // (LogicModule.isBlackInkAvailable). Declaring it maps to the client's
        // ActingPlayer(MOVE)+UseSkill(blackInk) pair; the player continues the move after the
        // gaze. Offer sits DIRECTLY AFTER Treacherous.
        if player.has_skill(SkillId::BlackInk)
            && !player.used_skills.contains(&SkillId::BlackInk)
        {
            let opponent_adjacent = opponent_team.players.iter().any(|op| {
                game.field_model.player_coordinate(&op.id)
                    .map(|oc| oc.is_on_pitch() && oc.is_adjacent(coord))
                    .unwrap_or(false)
                    && game.field_model.player_state(&op.id)
                        .map(|os| (os.is_standing() || os.base() == PS_PRONE) && !os.is_distracted())
                        .unwrap_or(false)
            });
            if opponent_adjacent {
                actions.push(Action::ActivatePlayer {
                    player_id: pid.clone(),
                    player_action: PlayerActionChoice::BlackInk,
                    block_defender_id: None,
                });
            }
        }

        // Punt (BB2025): ball-carrier with Punt skill; once per drive
        if game.rules == Rules::Bb2025
            && !turn_data.punt_used
            && player.has_skill(SkillId::Punt)
            && game.field_model.ball_in_play
            && ball_coord == Some(coord)
        {
            actions.push(Action::ActivatePlayer {
                player_id: pid.clone(),
                player_action: PlayerActionChoice::Punt,
                block_defender_id: None,
            });
        }

        // SecureTheBall (BB2025): player at ball square can secure with 2+ roll; once per turn.
        // Java (`ParityRunner` eligibility, mirroring the client): the gate is the PROPERTY
        // `preventSecureTheBallAction`, which bb2025 Unsteady, No Ball AND Ball & Chain all
        // register. Testing the Unsteady SKILL alone offered the action to a Norse Beer Boar (No
        // Ball) standing on a loose, still-moving kick — one extra activation option, and the
        // uniform arm's next pick read a different index (norse bb2025 @1e6 seed 91 i=7).
        // R3.2h: under `--coverage-bias` the CLIENT's rule instead
        // (`LogicModule.isSecureTheBallActionAvailable` :332-343): the ball in play and loose, the
        // action unused, no prevent property, not a Big Guy (position keyword), and no opponent
        // with tackle zones within two squares of the ball -- wherever the player stands.
        // ParityRunner.computeEligiblePlayers applies the same switch.
        let client_rule = crate::agent::coverage_bias_on();
        let secure_square_ok = if client_rule {
            let opponents = if game.team_home.has_player(&pid) { &game.team_away } else { &game.team_home };
            !player.keywords.iter().any(|k| k.eq_ignore_ascii_case("Big Guy"))
                && ball_coord.is_some_and(|b| ffb_model::util::util_player::UtilPlayer::find_players_with_tackle_zones(
                    game, opponents, b, 2).is_empty())
                // ... and only when the walk the agents take has a first square: with none, Java's
                // phase-2 deselect is a no-op while Rust's EndPlayerAction runs StepEndMoving's
                // Secure the Ball turnover (orc bb2025 seed 1003137).
                && !crate::agent::secure_the_ball_path(game, &pid).is_empty()
        } else {
            ball_coord == Some(coord)
        };
        if game.rules == Rules::Bb2025
            && game.field_model.ball_in_play
            && game.field_model.ball_moving
            && secure_square_ok
            && !turn_data.secure_the_ball_used
            && !player.has_skill_property(ffb_model::model::property::named_properties::NamedProperties::PREVENT_SECURE_THE_BALL_ACTION)
        {
            actions.push(Action::ActivatePlayer {
                player_id: pid.clone(),
                player_action: PlayerActionChoice::SecureTheBall,
                block_defender_id: None,
            });
        }

        // HypnoticGaze — LAST in the list, matching ParityRunner.computeEligiblePlayers:
        //     if (p.hasSkillProperty(NamedProperties.canGazeDuringMove)) actions.add(PlayerAction.GAZE);
        // Offered to any standing player with the property, with no target/adjacency condition.
        // Rust never offered it, so a Vampire's snapshot was one action SHORT of the harness's and
        // the shared actionRng modulo picked a different action every time
        // (vampire bb2016 seed 1 i=1: Java `[MOVE,BLOCK,BLITZ,GAZE] idx=1 -> BLOCK` vs Rust
        // `[Move,Block,Blitz] idx=2 -> Blitz`). GAZE itself is one of the actions
        // `sendConcreteAction` does NOT handle, so both agents immediately DESELECT it (ITER80) —
        // it only has to be PRESENT so the two lists have the same length and order.
        // GATED TO BB2016: `canGazeDuringMove` is registered ONLY by `skill/bb2016/HypnoticGaze` —
        // bb2020's and bb2025's HypnoticGaze do not register it, so Java offers GAZE in bb2016 alone.
        // Rust's `SkillId::HypnoticGaze.properties()` is edition-agnostic and always returns the
        // property, so an ungated check added GAZE to every edition and regressed vampire bb2025 from
        // 0 to 100 fails. (Same trap as Decay's BB2016-only `requiresSecondCasualtyRoll`.)
        if game.rules == Rules::Bb2016
            && player.has_skill_property(
                ffb_model::model::property::named_properties::NamedProperties::CAN_GAZE_DURING_MOVE,
            )
        {
            actions.push(Action::ActivatePlayer {
                player_id: pid.clone(),
                player_action: PlayerActionChoice::HypnoticGaze,
                block_defender_id: None,
            });
        }
    }

    actions
}

/// Java `LogicModule.isFuriousOutburstAvailable(Player)`:
///   `playerState != null && playerState.isActive()
///    && playerState.getBase() == PlayerState.STANDING
///    && !game.getTurnData().isBlitzUsed()
///    && player.hasUnusedSkillProperty(canTeleportBeforeAndAfterAvRollAttack)
///    && ArrayTool.isProvided(UtilPlayer.findBlockablePlayers(game, opponentTeam, coord, 3))`
///
/// Factored out of the offer list because the AGENT must re-check it at DECLARATION time: the
/// turn-start eligible snapshot goes stale (the blitz gets spent, targets walk away), and
/// declaring a stale Furious Outburst makes STOCK JAVA THROW — every abort path in the bb2025
/// sequence jumps to the `END` label, which IS `StepEndFuriousOutburst`, and that step
/// dereferences `fieldModel.getTargetSelectionState().getSelectedPlayerId()` unconditionally.
/// The real client re-evaluates this rule at click time; both parity agents now do the same.
pub fn is_furious_outburst_available(game: &Game, player_id: &str) -> bool {
    let Some(player) = game.player(player_id) else { return false };
    if !player.has_skill(SkillId::FuriousOutburst)
        || player.used_skills.contains(&SkillId::FuriousOutburst)
    {
        return false;
    }
    let state_ok = game.field_model.player_state(player_id)
        .map(|s| s.is_active() && s.base() == ffb_model::enums::PS_STANDING)
        .unwrap_or(false);
    if !state_ok {
        return false;
    }
    let blitz_used = if game.home_playing {
        game.turn_data_home.blitz_used
    } else {
        game.turn_data_away.blitz_used
    };
    if blitz_used {
        return false;
    }
    let Some(coord) = game.field_model.player_coordinate(player_id) else { return false };
    let opponent_team = if game.team_home.player(player_id).is_some() {
        &game.team_away
    } else {
        &game.team_home
    };
    !ffb_model::util::util_player::UtilPlayer::find_blockable_players(game, opponent_team, coord, 3)
        .is_empty()
}

/// Java `LogicModule.isThrowKegAvailable(Player)`:
///   `game.getTurnMode() == TurnMode.REGULAR
///    && playerState.getBase() == PlayerState.STANDING
///    && UtilCards.hasUnusedSkillWithProperty(player, canThrowKeg)`
///
/// Deliberately has NO target clause — that matches Java. The target is picked afterwards from
/// `ThrowKegLogicModule.isValidTarget` (distance <= 3, STANDING, opposing team); when no such
/// target exists the agents DESELECT rather than declare, the same treatment `sendFoulAction`
/// gives a foul whose victim has moved.
pub fn is_throw_keg_available(game: &Game, player_id: &str) -> bool {
    if game.turn_mode != ffb_model::enums::TurnMode::Regular {
        return false;
    }
    let Some(player) = game.player(player_id) else { return false };
    if !player.has_skill(SkillId::BeerBarrelBash)
        || player.used_skills.contains(&SkillId::BeerBarrelBash)
    {
        return false;
    }
    game.field_model.player_state(player_id)
        .map(|s| s.base() == ffb_model::enums::PS_STANDING)
        .unwrap_or(false)
}

/// Java `ThrowKegLogicModule.isValidTarget`: `distance <= 3 && base == STANDING
/// && player.getTeam() != game.getActingTeam()`. Coordinate-sorted so both engines pick the
/// same target from a single actionRng draw (ParityRunner sorts identically).
pub fn legal_throw_keg_targets(game: &Game, thrower_id: &str) -> Vec<PlayerId> {
    let Some(coord) = game.field_model.player_coordinate(thrower_id) else { return Vec::new() };
    let opponent_team = if game.team_home.player(thrower_id).is_some() {
        &game.team_away
    } else {
        &game.team_home
    };
    let mut out: Vec<PlayerId> = opponent_team.players.iter()
        .filter(|op| {
            game.field_model.player_coordinate(&op.id)
                .map(|oc| oc.distance_in_steps(coord) <= 3)
                .unwrap_or(false)
                && game.field_model.player_state(&op.id)
                    .map(|s| s.base() == ffb_model::enums::PS_STANDING)
                    .unwrap_or(false)
        })
        .map(|op| op.id.clone())
        .collect();
    out.sort_by_key(|pid| {
        game.field_model.player_coordinate(pid)
            .map(|c| (c.x, c.y))
            .unwrap_or((i32::MAX, i32::MAX))
    });
    out
}

/// Java `mechanics/bb2025/GameMechanic.isWisdomAvailable(Game, Player)`:
///   unused `canGrantSkillsToTeamMates`, and among the STANDING-OR-PRONE team-mates within 2
///   squares at least one that is ACTIVE and is missing at least one grantable skill
///   (Constant.getGrantAbleSkills: Break Tackle, Dauntless, Mighty Blow, Sure Feet).
/// The client wrapper additionally requires `!actingPlayer.hasActed()`; the offer list is built
/// for players that have not acted this activation, so that clause is implicit here.
pub fn is_wisdom_available(game: &Game, player_id: &str) -> bool {
    let Some(player) = game.player(player_id) else { return false };
    if game.rules == Rules::Bb2020 {
        // Java bb2020 GameMechanic.isWisdomAvailable: the player RECEIVES -- it must be missing a
        // grantable skill and stand next to a team-mate (with tackle zones) holding an unused
        // canGrantSkillsToTeamMates skill. bb2025's rule (the star grants within 2) ran for
        // bb2020 too, so Rust offered Wisdom to Grombrindal and Java to his neighbours.
        let grantable = crate::step::bb2025::step_wisdom_of_the_white_dwarf::grant_able_skills();
        let can_gain = grantable.iter().any(|(id, _)| !player.all_skill_ids().any(|owned| owned == *id));
        let Some(coord) = game.field_model.player_coordinate(player_id) else { return false };
        let own_team = if game.team_home.player(player_id).is_some() { &game.team_home } else { &game.team_away };
        return can_gain && ffb_model::util::util_player::UtilPlayer::find_adjacent_players_with_tacklezones(
                game, own_team, coord, false)
            .into_iter()
            .any(|mate_id| game.player(mate_id).map(|m| m.all_skill_ids().any(|sk|
                sk.properties().contains(&ffb_model::model::property::named_properties::NamedProperties::CAN_GRANT_SKILLS_TO_TEAM_MATES)
                    && !m.used_skills.contains(&sk))).unwrap_or(false));
    }
    if !player.has_skill(SkillId::WisdomOfTheWhiteDwarf)
        || player.used_skills.contains(&SkillId::WisdomOfTheWhiteDwarf)
    {
        return false;
    }
    let Some(coord) = game.field_model.player_coordinate(player_id) else { return false };
    let own_team = if game.team_home.player(player_id).is_some() {
        &game.team_home
    } else {
        &game.team_away
    };
    let grantable = crate::step::bb2025::step_wisdom_of_the_white_dwarf::grant_able_skills();
    own_team.players.iter().any(|mate| {
        if mate.id == player_id { return false; }
        let Some(mc) = game.field_model.player_coordinate(&mate.id) else { return false };
        if mc.distance_in_steps(coord) > 2 { return false; }
        // UtilPlayer.findStandingOrPronePlayers reads FieldModel.getPlayer per square: a team-mate
        // under a later arrival on a shared square is not found (view-star cell chaos_dwarf vs
        // halfling seed 1162610: a07 shared 13,6 with an opponent, Java offered no Wisdom).
        if game.field_model.player_at(mc).map(|p| p.as_str() != mate.id.as_str()).unwrap_or(true) {
            return false;
        }
        let state_ok = game.field_model.player_state(&mate.id)
            .map(|s| s.is_active() && (s.base() == ffb_model::enums::PS_STANDING
                || s.base() == PS_PRONE))
            .unwrap_or(false);
        if !state_ok { return false; }
        grantable.iter().any(|(id, _)| !mate.all_skill_ids().any(|owned| owned == *id))
    })
}

/// Java `LogicModule.isAutoGazeZoatAvailable(Player)`:
///   `UtilCards.hasUnusedSkillWithProperty(player, canGazeAutomaticallyThreeSquaresAway)
///    && Arrays.stream(UtilPlayer.findPlayersWithTackleZones(game, otherTeam, coord, 3))
///        .anyMatch(opponent -> !fieldModel.getPlayerState(opponent).isDistracted())`
///
/// NOTE the property is `canGazeAutomaticallyThreeSquaresAway`, NOT `canGazeAutomatically` —
/// the latter is Black Ink's, and both live on the same UseSkill dispatch chain in
/// `StepInitSelecting` (Java :399 Black Ink, :407 the Zoat).
pub fn is_auto_gaze_zoat_available(game: &Game, player_id: &str) -> bool {
    let Some(player) = game.player(player_id) else { return false };
    // Edition-aware: bb2020's Zoat registers canGainGaze, NOT this property, so Java never offers
    // the auto-gaze in bb2020 (star tier: wood_elf+Zolcath bb2020 -- Rust's extra offer shifted
    // the heuristic's pick at step 5).
    if !player.all_skill_ids().any(|id| id.has_property_in(game.rules,
        ffb_model::model::property::named_properties::NamedProperties::CAN_GAZE_AUTOMATICALLY_THREE_SQUARES_AWAY))
    {
        return false;
    }
    // "unused": the once-per-game skill must not already be spent.
    if player.used_skills.contains(&SkillId::ExcuseMeAreYouAZoat) {
        return false;
    }
    let Some(coord) = game.field_model.player_coordinate(player_id) else { return false };
    let opponent_team = if game.team_home.player(player_id).is_some() {
        &game.team_away
    } else {
        &game.team_home
    };
    opponent_team.players.iter().any(|op| {
        let Some(oc) = game.field_model.player_coordinate(&op.id) else { return false };
        if oc.distance_in_steps(coord) > 3 { return false; }
        game.field_model.player_state(&op.id)
            .map(|s| s.has_tacklezones() && !s.is_distracted())
            .unwrap_or(false)
    })
}

/// The `(player, actions)` eligibility list for the `ActivatePlayer` prompt — the same
/// per-player action enumeration as `legal_activate_player_actions` (which Java
/// `ParityRunner.computeEligiblePlayers` mirrors), grouped per player and mapped into model
/// `PlayerAction`s. This is what `StepInitSelecting` should prompt with; a bare
/// "everyone with a coordinate can Move" list never shrinks as players act and never offers
/// Block/Blitz/Pass/HandOver/Foul at all.
pub fn eligible_players_for_activation(game: &Game) -> Vec<(PlayerId, Vec<ffb_model::enums::PlayerAction>)> {
    use ffb_model::enums::PlayerAction as PA;
    use crate::action::PlayerActionChoice as PAC;
    let side = if game.home_playing { TeamSide::Home } else { TeamSide::Away };
    let mut out: Vec<(PlayerId, Vec<PA>)> = Vec::new();
    for action in legal_activate_player_actions(game, side) {
        let Action::ActivatePlayer { player_id, player_action, .. } = action else { continue };
        let pa = match player_action {
            PAC::Move => PA::Move,
            PAC::Block => PA::Block,
            PAC::Blitz => PA::Blitz,
            PAC::StandUp => PA::StandUp,
            PAC::StandUpBlitz => PA::StandUpBlitz,
            PAC::Foul => PA::Foul,
            PAC::Pass => PA::Pass,
            PAC::HandOff => PA::HandOver,
            PAC::ThrowTeamMate => PA::ThrowTeamMate,
            PAC::KickTeamMate => PA::KickTeamMate,
            PAC::ThrowBomb => PA::ThrowBomb,
            PAC::HailMaryPass => PA::HailMaryPass,
            PAC::MultipleBlock => PA::MultipleBlock,
            PAC::Stab => PA::Stab,
            PAC::Chainsaw => PA::Chainsaw,
            PAC::ProjectileVomit => PA::ProjectileVomit,
            PAC::BreatheFire => PA::BreatheFire,
            PAC::RaidingParty => PA::RaidingParty,
            PAC::LookIntoMyEyes => PA::LookIntoMyEyes,
            PAC::BalefulHex => PA::BalefulHex,
            PAC::CatchOfTheDay => PA::CatchOfTheDay,
            PAC::ThenIStartedBlastin => PA::ThenIStartedBlastin,
            PAC::FuriousOutburst => PA::FuriousOutburst,
            PAC::ThrowKeg => PA::ThrowKeg,
            PAC::WisdomOfTheWhiteDwarf => PA::WisdomOfTheWhiteDwarf,
            PAC::AutoGazeZoat => PA::AutoGazeZoat,
            PAC::AllYouCanEat => PA::AllYouCanEat,
            PAC::Treacherous => PA::Treacherous,
            PAC::BlackInk => PA::BlackInk,
            PAC::Punt => PA::Punt,
            PAC::SecureTheBall => PA::SecureTheBall,
            // ParityRunner adds PlayerAction.GAZE for any canGazeDuringMove player; the two
            // eligibility lists must match in LENGTH and ORDER or idx%N diverges.
            PAC::HypnoticGaze => PA::Gaze,
            _ => continue,
        };
        match out.iter_mut().find(|(pid, _)| *pid == player_id) {
            Some((_, acts)) => acts.push(pa),
            None => out.push((player_id, vec![pa])),
        }
    }
    out
}

/// §K: the block kind the parity agents pick for a declared BLOCK in bb2016/bb2020, where the
/// kind is chosen AT THE BLOCK (the client's `BlockLogicExtension.blockActionContext` menu, shown
/// when the attacker has an unused `providesBlockAlternative` skill) rather than declared as an
/// action (bb2025). Policy, mirrored by `ParityRunner.blockCommand`: take the FIRST entry of the
/// client's menu order -- STAB, CHAINSAW, PROJECTILE_VOMIT, BREATHE_FIRE (multiBlock = false) --
/// that the attacker qualifies for; `None` = a plain block. Blitz / Frenzy blocks stay plain on
/// both sides. Returns the CLIENT_BLOCK flag as the step parameter Rust folds it into.
pub fn client_block_alternative(game: &Game, player_id: &str) -> Option<crate::step::framework::StepParameter> {
    use crate::step::framework::StepParameter;
    use ffb_model::model::property::named_properties::NamedProperties as NP;
    if game.rules == Rules::Bb2025 {
        return None;
    }
    let p = game.player(player_id)?;
    if !p.has_unused_skill_with_property(NP::PROVIDES_BLOCK_ALTERNATIVE) {
        return None;
    }
    if p.has_skill_property(NP::PROVIDES_STAB_BLOCK_ALTERNATIVE) {
        Some(StepParameter::UsingStab(true))
    } else if p.has_skill_property(NP::PROVIDES_CHAINSAW_BLOCK_ALTERNATIVE) {
        Some(StepParameter::UsingChainsaw(true))
    } else if p.has_unused_skill_with_property(NP::CAN_PERFORM_ARMOUR_ROLL_INSTEAD_OF_BLOCK_THAT_MIGHT_FAIL) {
        Some(StepParameter::UsingVomit(true))
    } else if p.has_unused_skill_with_property(NP::CAN_PERFORM_ARMOUR_ROLL_INSTEAD_OF_BLOCK_THAT_MIGHT_FAIL_WITH_TURNOVER) {
        Some(StepParameter::UsingBreatheFire(true))
    } else {
        None
    }
}

/// Returns all squares the player can legally move to (BFS, within MA moves, empty squares only).
/// Excludes the player's current square. Sorted by (x, y).
/// Returns the 8 adjacent squares of the player that are on-pitch and unoccupied,
/// sorted by (x, y). Mirrors Java ParityRunner.sendMoveAction: 1-step neighbours only.
/// Returns empty when the player has exhausted MA + GFI allowance (mirrors Java StepGoForIt cap).
pub fn legal_move_targets(game: &Game, player_id: &str) -> Vec<FieldCoordinate> {
    let start = match game.field_model.player_coordinate(player_id) {
        Some(c) => c,
        None => return vec![],
    };
    // Cap: no move offered once current_move has reached MA + GFI (Java: max MA + 2 rush squares).
    let ma = find_player_ma(game, player_id);
    let cur = game.acting_player.current_move;
    if cur >= ma + STANDARD_GFI_SQUARES {
        return vec![];
    }
    // Java `UtilServerPlayerMove.updateMoveSquares(gameState, jumping)`: a JUMP walks
    // `steps = 2` and `addMoveSquare` then drops every candidate the edition's
    // `JumpMechanic.isValidJump` refuses — which for BB2020/BB2025 is everything at a distance
    // other than 2. A declared jump therefore REPLACES the ordinary one-step list rather than
    // extending it, and that is what makes the declaration a commitment.
    if game.acting_player.jumping {
        return jump_move_targets(game, player_id, start);
    }
    let mut targets: Vec<FieldCoordinate> = start.neighbours().into_iter()
        .filter(|n| n.is_on_pitch() && game.field_model.player_at(*n).is_none())
        .collect();
    targets.sort_by_key(|c| (c.x, c.y));
    targets
}

/// The squares a player who has DECLARED a jump may land on: empty, on pitch, within two steps,
/// and accepted by the edition's `JumpMechanic.isValidJump`.
///
/// Java: the `steps = jumping ? 2 : 1` arm of `UtilServerPlayerMove.updateMoveSquares` plus
/// `addMoveSquare`'s `if (jumping && !jumpMechanic.isValidJump(...)) return;` guard.
fn jump_move_targets(game: &Game, player_id: &str, start: FieldCoordinate) -> Vec<FieldCoordinate> {
    let Some(player) = game.player(player_id) else { return vec![] };
    let mechanic = crate::mechanic::jump_mechanic_for(game.rules);
    let mut targets: Vec<FieldCoordinate> = Vec::new();
    for dy in -2i32..=2 {
        for dx in -2i32..=2 {
            if dx == 0 && dy == 0 {
                continue;
            }
            let c = FieldCoordinate::new(start.x + dx, start.y + dy);
            if !c.is_on_pitch() || game.field_model.player_at(c).is_some() {
                continue;
            }
            if mechanic.is_valid_jump(game, player, start, c) {
                targets.push(c);
            }
        }
    }
    targets.sort_by_key(|c| (c.x, c.y));
    targets
}

/// Adjacent empty on-pitch squares of `player_id`, sorted by (x, y) — like `legal_move_targets`
/// but WITHOUT the MA+GFI cap. The agent's phase-2 move-target PRE-DRAW (prone/rooted movers) runs
/// while `acting_player` is still the PREVIOUS activator, so `acting_player.current_move` (read by
/// `legal_move_targets`'s cap) is STALE and can wrongly zero the list (wood_elf seed 25 i=47: prone
/// home_01's list was capped to 0 because home_03 had current_move=4). A fresh activation hasn't spent
/// any MA, so the cap doesn't apply — mirror Java ParityRunner.sendMoveAction, which lists the 1-step
/// neighbours regardless of MA.
pub fn adjacent_empty_move_targets(game: &Game, player_id: &str) -> Vec<FieldCoordinate> {
    let start = match game.field_model.player_coordinate(player_id) {
        Some(c) => c,
        None => return vec![],
    };
    let mut targets: Vec<FieldCoordinate> = start.neighbours().into_iter()
        .filter(|n| n.is_on_pitch() && game.field_model.player_at(*n).is_none())
        .collect();
    targets.sort_by_key(|c| (c.x, c.y));
    targets
}

/// Returns all squares the blitzing player can legally move to for a BLITZ action:
/// empty squares within MA moves that are adjacent to `defender_id`, plus the player's
/// current square if it is already adjacent to the defender (0-move BLITZ).
/// Sorted by (x, y).
pub fn legal_blitz_move_targets(game: &Game, player_id: &str, defender_id: &str) -> Vec<FieldCoordinate> {
    let start = match game.field_model.player_coordinate(player_id) {
        Some(c) => c,
        None => return vec![],
    };
    let def_coord = match game.field_model.player_coordinate(defender_id) {
        Some(c) => c,
        None => return vec![],
    };
    let ma = find_player_ma(game, player_id);
    let reachable = bfs_reachable_empty(game, player_id, start, ma);

    let mut targets: Vec<FieldCoordinate> = reachable.into_iter()
        .filter(|c| c.is_adjacent(def_coord))
        .collect();

    // Include current position if already adjacent to defender (0-move BLITZ)
    if start.is_adjacent(def_coord) && !targets.contains(&start) {
        targets.push(start);
    }

    targets.sort_by_key(|c| (c.x, c.y));
    targets
}

/// BFS from `start` over empty squares (excluding `player_id`'s own square if it would
/// block a revisit). Returns up to `ma` moves deep, sorted by (x, y).
fn bfs_reachable_empty(game: &Game, player_id: &str, start: FieldCoordinate, ma: i32) -> Vec<FieldCoordinate> {
    let mut visited: HashSet<FieldCoordinate> = HashSet::new();
    let mut queue: VecDeque<(FieldCoordinate, i32)> = VecDeque::new();
    let mut result: Vec<FieldCoordinate> = Vec::new();

    visited.insert(start);
    queue.push_back((start, 0));

    while let Some((coord, dist)) = queue.pop_front() {
        for n in coord.neighbours() {
            if !n.is_on_pitch() { continue; }
            if visited.contains(&n) { continue; }
            // Occupied by any player (including the mover's own square is already visited)
            if let Some(occ) = game.field_model.player_at(n) {
                if occ != player_id {
                    visited.insert(n); // blocked, don't revisit
                    continue;
                }
            }
            visited.insert(n);
            result.push(n);
            if dist + 1 < ma {
                queue.push_back((n, dist + 1));
            }
        }
    }

    result.sort_by_key(|c| (c.x, c.y));
    result
}

/// Compute the shortest path from `src` to `dest` for `player_id` using BFS.
/// Returns each square visited, excluding `src`, including `dest`.
/// Returns an empty vec if `dest` is unreachable.
pub fn bfs_path(game: &Game, player_id: &str, src: FieldCoordinate, dest: FieldCoordinate) -> Vec<FieldCoordinate> {
    if src == dest { return vec![]; }
    let mut visited: HashSet<FieldCoordinate> = HashSet::new();
    let mut queue: VecDeque<(FieldCoordinate, Vec<FieldCoordinate>)> = VecDeque::new();
    visited.insert(src);
    queue.push_back((src, vec![]));
    while let Some((coord, path)) = queue.pop_front() {
        // Sort neighbours by (x, y) ascending so BFS path ties break the same way as Java's
        // smallest-coordinate-first traversal — without this, neighbour enum order gives a
        // different path than Java (SW before W), shifting dodge-roll positions.
        let mut ns: Vec<FieldCoordinate> = coord.neighbours().into_iter()
            .filter(|n| n.is_on_pitch() && !visited.contains(n))
            .collect();
        ns.sort_by_key(|n| (n.x, n.y));
        for n in ns {
            let occupied = game.field_model.player_at(n).map(|occ| occ != player_id).unwrap_or(false);
            if occupied && n != dest { visited.insert(n); continue; }
            visited.insert(n);
            let mut new_path = path.clone();
            new_path.push(n);
            if n == dest { return new_path; }
            queue.push_back((n, new_path));
        }
    }
    vec![]
}

fn find_player_ma(game: &Game, player_id: &str) -> i32 {
    game.team_home.players.iter()
        .chain(game.team_away.players.iter())
        .find(|p| p.id == player_id)
        .map(|p| p.movement_with_modifiers())
        .unwrap_or(6)
}

/// Returns all opponent players adjacent to the given player (valid block targets).
pub fn legal_block_targets(game: &Game, player_id: &str, side: TeamSide) -> Vec<PlayerId> {
    let coord = match game.field_model.player_coordinate(player_id) {
        Some(c) => c,
        None => return vec![],
    };

    let opponent_team = match side {
        TeamSide::Home => &game.team_away,
        TeamSide::Away => &game.team_home,
    };

    let mut targets: Vec<PlayerId> = opponent_team.players.iter()
        .filter(|p| {
            game.field_model.player_coordinate(&p.id)
                .map(|c| c.is_on_pitch() && c.is_adjacent(coord))
                .unwrap_or(false)
        })
        .filter(|p| {
            // NOTE: this is `can_be_blocked` (`STANDING || MOVING`), NOT Java's `hasTacklezones`
            // (`(STANDING || MOVING || BLOCKED) && !confused && !hypnotized`). Switching it to the
            // Java rule is correct for the HEURISTIC's board (`ActivationDriver.foes`) and it broke
            // the RANDOM contract: `--agent random` bb2025 amazon went 100 -> 93/100, because the
            // random agent's `idx % N` alignment is defined against ParityRunner's own picker, not
            // against `foes`. The tackle-zone rule is therefore applied in the heuristic's Block
            // arm instead. See docs/HISTORY.md (formerly PARITY_AMAZON_CAMPAIGN.md) ITER17.
            game.field_model.player_state(&p.id)
                .map(|s| s.can_be_blocked())
                .unwrap_or(false)
        })
        .map(|p| p.id.clone())
        .collect();
    // Java pickBlockTarget sorts by (x, y) before picking — match that order.
    targets.sort_by_key(|id| {
        game.field_model.player_coordinate(id)
            .map(|c| (c.x, c.y))
            .unwrap_or((i32::MAX, i32::MAX))
    });
    targets
}

/// Returns all adjacent friendly players (valid hand-off receivers), sorted by (x, y).
/// Mirrors Java ParityRunner.sendHandOverAction which sorts players by coordinate.
pub fn legal_handoff_receivers(game: &Game, player_id: &str, side: TeamSide) -> Vec<PlayerId> {
    let coord = match game.field_model.player_coordinate(player_id) {
        Some(c) => c,
        None => return vec![],
    };
    let team = match side {
        TeamSide::Home => &game.team_home,
        TeamSide::Away => &game.team_away,
    };
    let mut targets: Vec<PlayerId> = team.players.iter()
        .filter(|p| p.id != player_id)
        .filter(|p| {
            game.field_model.player_coordinate(&p.id)
                .map(|c| c.is_on_pitch() && c.is_adjacent(coord))
                .unwrap_or(false)
        })
        .map(|p| p.id.clone())
        .collect();
    targets.sort_by_key(|id| {
        game.field_model.player_coordinate(id)
            .map(|c| (c.x, c.y))
            .unwrap_or((i32::MAX, i32::MAX))
    });
    targets
}

/// Returns adjacent teammates the acting player may throw (Throw Team-Mate): standing teammates
/// carrying the `canBeThrown` property (Right Stuff), coordinate-sorted. Mirrors the reference
/// harness ParityRunner.sendThrowTeamMateAction's candidate set so both agents pick identically.
pub fn legal_throw_team_mate_targets(game: &Game, player_id: &str, side: TeamSide) -> Vec<PlayerId> {
    use ffb_model::enums::PS_STANDING;
    use ffb_model::model::property::named_properties::NamedProperties;
    let coord = match game.field_model.player_coordinate(player_id) {
        Some(c) => c,
        None => return vec![],
    };
    let team = match side {
        TeamSide::Home => &game.team_home,
        TeamSide::Away => &game.team_away,
    };
    let mut targets: Vec<PlayerId> = team.players.iter()
        .filter(|p| p.id != player_id)
        // Java ParityRunner.sendThrowTeamMateAction filters on `tp.canBeThrown()` — the ENGINE's own
        // predicate (`Player.canBeThrown`, the one every edition's `TtmMechanic` uses), not the raw
        // `canBeThrown` property.
        //
        // The distinction is the whole reason BB2020 had no Throw Team-Mate coverage. Right Stuff is
        // registered per edition: bb2016 and bb2025 grant `canBeThrown`, bb2020 grants
        // `canBeThrownIfStrengthIs3orLess`. Both harnesses used to test the raw property, so in
        // BB2020 the candidate list was ALWAYS empty — the action was declared 7,235 times per 8,700
        // games and `StepThrowTeamMate` was dispatched exactly zero times. Testing the engine
        // predicate instead lets BB2020 throw the players it is supposed to (ST<=3) and keeps
        // refusing the ones it is not, which the raw-union alternative did not.
        .filter(|p| p.can_be_thrown(game.rules))
        .filter(|p| {
            game.field_model.player_coordinate(&p.id)
                .map(|c| c.is_on_pitch() && c.is_adjacent(coord))
                .unwrap_or(false)
                && game.field_model.player_state(&p.id)
                    .map(|s| s.base() == PS_STANDING)
                    .unwrap_or(false)
        })
        .map(|p| p.id.clone())
        .collect();
    targets.sort_by_key(|id| {
        game.field_model.player_coordinate(id)
            .map(|c| (c.x, c.y))
            .unwrap_or((i32::MAX, i32::MAX))
    });
    targets
}

/// Returns all on-pitch teammates for the pass-target list (Java ParityRunner.sendPassAction).
/// Matches Java: all teammates with a valid on-field coordinate, sorted by (x, y), 1 actionRng pick.
pub fn legal_pass_receivers(game: &Game, player_id: &str, side: TeamSide) -> Vec<PlayerId> {
    let team = match side {
        TeamSide::Home => &game.team_home,
        TeamSide::Away => &game.team_away,
    };
    let mut targets: Vec<PlayerId> = team.players.iter()
        .filter(|p| p.id != player_id)
        .filter(|p| {
            game.field_model.player_coordinate(&p.id)
                .map(|c| c.x >= 0 && c.x <= 25 && c.y >= 0 && c.y <= 14)
                .unwrap_or(false)
        })
        .map(|p| p.id.clone())
        .collect();
    targets.sort_by_key(|id| {
        game.field_model.player_coordinate(id)
            .map(|c| (c.x, c.y))
            .unwrap_or((i32::MAX, i32::MAX))
    });
    targets
}

/// BACKLOG §M 2b(e): the agents' answer to `AgentPrompt::BlitzBlockSkill` (Gored by the Bull),
/// zero draws, mirrored by `ParityRunner.goredBlitzBlockSkill`: use the skill exactly when it adds
/// the die -- the engine's own canAddBlockDie condition (decoration 1|2 dice, or 3 when the
/// defender can move first, on an adjacent target) -- and the blitzer is not standing up (a
/// prone blitzer's UseSkill path re-runs the select negatraits, which this rule keeps out of
/// reach); otherwise the plain block.
pub fn gored_blitz_block_action(
    game: &Game,
    defender_id: &str,
    skill_id: ffb_model::enums::SkillId,
) -> crate::action::Action {
    let adds_die = crate::util::server_util_block::ServerUtilBlock::add_block_die_check(game, skill_id).1;
    if adds_die && !game.acting_player.standing_up {
        crate::action::Action::UseSkill { skill_id, use_skill: true }
    } else {
        crate::action::Action::Block { defender_id: defender_id.to_string() }
    }
}

/// Dump-Off receivers (BACKLOG §M): the thrower's on-pitch team-mates the edition's
/// `PassMechanic.findPassingDistance` accepts from the thrower's square (the same gate
/// StepInitPassing applies, Blizzard included), coordinate-sorted (x, then y). Both agents pick
/// from this list with ONE actionRng draw; ParityRunner's DEFENDER_ACTION arm
/// (`dumpOffReceivers`) is the Java mirror.
pub fn dump_off_receivers(game: &Game, thrower_id: &str) -> Vec<PlayerId> {
    use ffb_mechanics::pass_mechanic::PassMechanic as _;
    let from = match game.field_model.player_coordinate(thrower_id) {
        Some(c) => c,
        None => return vec![],
    };
    let team = if game.team_home.players.iter().any(|p| p.id == thrower_id) {
        &game.team_home
    } else {
        &game.team_away
    };
    let in_range = |to: FieldCoordinate| match game.rules {
        ffb_model::enums::Rules::Bb2016 => ffb_mechanics::bb2016::pass_mechanic::PassMechanic::new()
            .find_passing_distance(game, Some(from), Some(to), false)
            .is_some(),
        ffb_model::enums::Rules::Bb2020 => ffb_mechanics::bb2020::pass_mechanic::PassMechanic::new()
            .find_passing_distance(game, Some(from), Some(to), false)
            .is_some(),
        _ => ffb_mechanics::bb2025::pass_mechanic::PassMechanic::new()
            .find_passing_distance(game, Some(from), Some(to), false)
            .is_some(),
    };
    let mut out: Vec<(i32, i32, PlayerId)> = team
        .players
        .iter()
        .filter(|p| p.id != thrower_id)
        .filter_map(|p| {
            let c = game.field_model.player_coordinate(&p.id)?;
            (c.x >= 0 && c.x <= 25 && c.y >= 0 && c.y <= 14 && in_range(c))
                .then(|| (c.x, c.y, p.id.clone()))
        })
        .collect();
    out.sort_by_key(|(x, y, _)| (*x, *y));
    out.into_iter().map(|(_, _, id)| id).collect()
}

/// R3.2j: a Dump-Off with no team-mate in range. A real client cannot deselect there
/// (`DumpOffLogicModule` only passes); it throws a Quick Pass at any square in range, an empty one
/// included. The agents' square: the first free on-pitch square in (x, y) order, not the
/// thrower's, at Quick Pass distance (the edition's `findPassingDistance`). Mirrors
/// `ParityRunner.dumpOffEmptySquare`.
pub fn dump_off_empty_square(game: &Game, thrower_id: &str) -> Option<FieldCoordinate> {
    use ffb_mechanics::pass_mechanic::PassMechanic as _;
    use ffb_model::enums::PassingDistance;
    let from = game.field_model.player_coordinate(thrower_id)?;
    let distance = |to: FieldCoordinate| match game.rules {
        ffb_model::enums::Rules::Bb2016 => ffb_mechanics::bb2016::pass_mechanic::PassMechanic::new()
            .find_passing_distance(game, Some(from), Some(to), false),
        ffb_model::enums::Rules::Bb2020 => ffb_mechanics::bb2020::pass_mechanic::PassMechanic::new()
            .find_passing_distance(game, Some(from), Some(to), false),
        _ => ffb_mechanics::bb2025::pass_mechanic::PassMechanic::new()
            .find_passing_distance(game, Some(from), Some(to), false),
    };
    for x in 0..=25 {
        for y in 0..=14 {
            let to = FieldCoordinate::new(x, y);
            if to != from
                && game.field_model.player_at(to).is_none()
                && distance(to) == Some(PassingDistance::QuickPass)
            {
                return Some(to);
            }
        }
    }
    None
}

/// Returns all prone/stunned opponent players adjacent to the given player (valid foul targets).
pub fn legal_foul_targets(game: &Game, player_id: &str, side: TeamSide) -> Vec<PlayerId> {
    let coord = match game.field_model.player_coordinate(player_id) {
        Some(c) => c,
        None => return vec![],
    };

    let opponent_team = match side {
        TeamSide::Home => &game.team_away,
        TeamSide::Away => &game.team_home,
    };

    let mut targets: Vec<PlayerId> = opponent_team.players.iter()
        .filter(|p| {
            game.field_model.player_coordinate(&p.id)
                // ON-PITCH only — mirror Java's universal Features.onPitch filter.
                .map(|c| c.is_on_pitch() && c.is_adjacent(coord))
                .unwrap_or(false)
        })
        .filter(|p| {
            game.field_model.player_state(&p.id)
                .map(|s| s.can_be_fouled())
                .unwrap_or(false)
        })
        .map(|p| p.id.clone())
        .collect();
    // Java sortPlayersByCoordinate: sort by (x, y)
    targets.sort_by_key(|id| {
        game.field_model.player_coordinate(id)
            .map(|c| (c.x, c.y))
            .unwrap_or((i32::MAX, i32::MAX))
    });
    targets
}

/// Returns legal kickoff target coordinates (the opponent's half of the field).
///
/// The kicking team can kick to any square in the opponent's half.
pub fn legal_kickoff_targets(_game: &Game, side: TeamSide) -> Vec<FieldCoordinate> {
    // The opponent half: if home is kicking (home_playing = false), the away half is x in 0..=12
    // Field is 26 columns wide, home half is columns 0-12, away half 13-25
    let mut targets = Vec::new();
    let (x_start, x_end) = match side {
        TeamSide::Home => (13i32, 25i32), // home kicks to away half
        TeamSide::Away => (0i32, 12i32),  // away kicks to home half
    };
    for x in x_start..=x_end {
        for y in 1i32..=14i32 {
            let coord = FieldCoordinate::new(x, y);
            if coord.is_on_pitch() {
                targets.push(coord);
            }
        }
    }
    targets
}

/// Enumerates every legal inducement purchase for the `BuyInducements`/`BuyPrayersAndInducements`
/// prompts: every subset of `available` (each item bought 0 or 1 times — the prompt's `available`
/// list does not carry per-item unit prices for larger quantities) whose total cost is within
/// `budget`.
///
/// Design choice: full combinatorial power-set enumeration, not a single greedy/random-walk
/// sample. "Uniformly among all truly legal actions" only holds if every affordable subset is a
/// genuine candidate — a greedy-cheapest-first sampler would systematically bias toward small,
/// cheap purchases and never surface e.g. "skip the cheap apothecary, buy the expensive star
/// player instead." Realistic inducement catalogs are short (rulebook-bounded, well under 20
/// entries), so 2^n stays tractable. As a defensive fallback for a pathologically large
/// `available` list (currently never hit in practice), we cap full enumeration at 20 items and
/// fall back to a single cheapest-first greedy-affordable subset beyond that, to avoid a 2^n
/// blowup — documented here as an accepted approximation for that (currently theoretical) case.
pub fn legal_inducement_purchases(available: &[(String, i32)], budget: i32) -> Vec<Vec<(String, i32)>> {
    const MAX_FULL_ENUMERATION: usize = 20;
    if available.len() > MAX_FULL_ENUMERATION {
        let mut sorted: Vec<&(String, i32)> = available.iter().collect();
        sorted.sort_by_key(|(_, cost)| *cost);
        let mut remaining = budget;
        let mut subset = Vec::new();
        for (name, cost) in sorted {
            if *cost >= 0 && *cost <= remaining {
                subset.push((name.clone(), *cost));
                remaining -= *cost;
            }
        }
        return vec![subset];
    }

    let n = available.len();
    let mut results = Vec::new();
    for mask in 0u32..(1u32 << n) {
        let mut total = 0i32;
        let mut subset = Vec::new();
        for (i, item) in available.iter().enumerate() {
            if mask & (1 << i) != 0 {
                total += item.1;
                subset.push(item.clone());
            }
        }
        if total <= budget {
            results.push(subset);
        }
    }
    results
}

/// Flattens the `SelectSkill` prompt's `available: Vec<(SkillCategory, Vec<u16>)>` into the
/// concrete set of legal skill ids the coach may pick from (union across all offered
/// categories) — so a real choice can be made instead of the informational-only fallback.
pub fn legal_skill_choices(available: &[(SkillCategory, Vec<u16>)]) -> Vec<u16> {
    available.iter().flat_map(|(_, ids)| ids.iter().copied()).collect()
}

/// The canonical LOS squares for team setup (home-side coordinates; away is mirrored `x -> 25-x`).
/// 1:1 with Java `ParityRunner.placeReserves()`'s `losSquares` and Rust's (orphaned, pre-`driver.rs`)
/// `engine.rs::place_team_canonical`'s `los` array.
const SETUP_LOS_SQUARES: &[(i32, i32)] = &[(12, 7), (12, 6), (12, 8), (12, 5), (12, 9), (12, 4), (12, 10)];
/// The canonical overflow squares (behind the LOS) for team setup, same provenance as
/// `SETUP_LOS_SQUARES`.
const SETUP_OVERFLOW_SQUARES: &[(i32, i32)] = &[
    (5, 5), (5, 7), (5, 9), (6, 6), (6, 8), (4, 6), (4, 8), (3, 6), (3, 8), (2, 5), (2, 9), (1, 7),
];

/// The next legal action in response to `AgentPrompt::TeamSetup { team_id, .. }`: one
/// `Action::PlacePlayer` for the next still-in-RESERVE player of the canonical formation, or
/// `Action::ConfirmSetup` once no reserve remains to place. The engine re-emits `TeamSetup`
/// after every `PlacePlayer` until `ConfirmSetup` is sent, so agents invoke this once per
/// prompt — no internal state needed.
///
/// 1:1 with Java `ParityRunner.placeReserves()`: players in jersey-number order (top 11),
/// **base == RESERVE only** (KO'd/injured players are never placed; a player placed by an
/// earlier prompt is STANDING and simply drops out of the candidate list), first three fill
/// the LOS squares, the rest the overflow squares — and, exactly like Java, each square is
/// **skipped when already occupied** (checked on the mirrored coordinate for the away side;
/// the raw home-side coordinate is what goes into `Action::PlacePlayer`, since
/// `UtilServerSetup::setup_player` transforms it internally for away teams — mirroring here
/// too would double-transform). Without the occupancy skip, one leftover player on a target
/// square deadlocks the whole setup: the same rejected `PlacePlayer` repeats forever.
pub fn canonical_setup_action(game: &Game, team_id: &str) -> Action {
    let home = team_id == game.team_home.id;
    let team = if home { &game.team_home } else { &game.team_away };

    // Cap at 11 fielded players. The cap counts players ON PITCH, not "first 11 jerseys":
    // with 12+-man drafted teams (data/teams/), KO'd/injured players among jerseys 1-11 must
    // be replaced from the reserves (jersey 12+). Taking the first 11 jerseys and THEN
    // filtering out the unavailable ones fielded fewer than min(11, available) players, which
    // Java's setup validation rejects (endless SETUP_ERROR at the half-2 setup, human seed 2).
    // Java ParityRunner.placeReserves applies the same available-first rule.
    let on_pitch = team.players.iter()
        .filter(|p| game.field_model.player_coordinate(&p.id)
            .map(|c| c.is_on_pitch())
            .unwrap_or(false))
        .count();
    if on_pitch >= 11 {
        return Action::ConfirmSetup;
    }
    let mut players: Vec<(PlayerId, i32)> = team.players.iter().map(|p| (p.id.clone(), p.nr)).collect();
    players.sort_by_key(|&(_, nr)| nr);
    let candidates: Vec<PlayerId> = players.into_iter()
        .filter(|(pid, _)| game.field_model.player_state(pid)
            .map(|s| s.base() == PS_RESERVE)
            // At the very first setup no player_state entries exist yet — those players are
            // reserves in all but name (Java's fresh game starts everyone as RESERVE).
            .unwrap_or(true))
        .map(|(pid, _)| pid)
        .collect();
    let Some(next_pid) = candidates.first().cloned() else { return Action::ConfirmSetup };

    let occupied = |raw: FieldCoordinate| {
        let stored = if home { raw } else { raw.transform() };
        game.field_model.player_at(stored).is_some()
    };
    // Java's losNeeded = min(3, available): incrementally, keep filling the LOS until our
    // team holds min(3, held + remaining) of the LOS squares.
    let los_held = SETUP_LOS_SQUARES.iter().filter(|&&(x, y)| {
        let stored = if home { FieldCoordinate::new(x, y) } else { FieldCoordinate::new(x, y).transform() };
        game.field_model.player_at(stored)
            .map(|pid| team.players.iter().any(|p| p.id == *pid))
            .unwrap_or(false)
    }).count();
    let need_los = los_held < (los_held + candidates.len()).min(3);

    let square_lists: &[&[(i32, i32)]] = if need_los {
        &[SETUP_LOS_SQUARES, SETUP_OVERFLOW_SQUARES]
    } else {
        &[SETUP_OVERFLOW_SQUARES]
    };
    for list in square_lists {
        for &(x, y) in *list {
            let raw = FieldCoordinate::new(x, y);
            if !occupied(raw) {
                return Action::PlacePlayer { player_id: next_pid, coord: raw };
            }
        }
    }
    // Every canonical square is taken — nothing sensible left to place.
    Action::ConfirmSetup
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffb_model::model::player::Player;
    use ffb_model::enums::{PlayerState, PlayerType, PlayerGender, Rules, PS_PRONE, PS_STANDING, PS_STUNNED, PS_KNOCKED_OUT};

    fn make_game(rules: Rules) -> Game {
        Game::new(crate::step::framework::test_team("home", 0), crate::step::framework::test_team("away", 0), rules)
    }

    fn add_player(game: &mut Game, home: bool, id: &str, coord: FieldCoordinate, state_base: u32, skills: Vec<SkillId>) {
        let p = Player {
            id: id.into(), name: id.into(), nr: 1, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: skills.into_iter().map(ffb_model::model::SkillWithValue::new).collect(),
            extra_skills: vec![], temporary_skills: vec![], used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        };
        if home { game.team_home.players.push(p); } else { game.team_away.players.push(p); }
        game.field_model.set_player_coordinate(id, coord);
        game.field_model.set_player_state(id, PlayerState::new(state_base));
    }

    fn c(x: i32, y: i32) -> FieldCoordinate { FieldCoordinate::new(x, y) }

    fn has_action(actions: &[Action], player_id: &str, choice: PlayerActionChoice) -> bool {
        actions.iter().any(|a| matches!(a, Action::ActivatePlayer { player_id: pid, player_action, .. }
            if pid == player_id && *player_action == choice))
    }

    // ── legal_activate_player_actions ─────────────────────────────────────────

    /// R3.1, LogicModule.isMultiBlockActionAvailable :302-316: bb2016 offers MULTIPLE_BLOCK on
    /// canBlockMoreThanOnce (bb2016 Multiple Block) with more than one adjacent blockable
    /// opponent; one opponent is not enough. The second target is then the first coordinate-
    /// sorted block target other than the first defender, with no draw (ParityRunner's
    /// INIT_BLOCKING arm), or a deselect when there is none.
    #[test]
    fn bb2016_multiple_block_is_offered_and_its_second_target_is_draw_free() {
        let mut game = make_game(Rules::Bb2016);
        add_player(&mut game, true, "mb", c(10, 7), PS_STANDING, vec![SkillId::MultipleBlock]);
        add_player(&mut game, false, "a1", c(11, 7), PS_STANDING, vec![]);
        let actions = legal_activate_player_actions(&game, TeamSide::Home);
        assert!(!has_action(&actions, "mb", PlayerActionChoice::MultipleBlock), "one target is not enough");
        add_player(&mut game, false, "a2", c(11, 8), PS_STANDING, vec![]);
        let actions = legal_activate_player_actions(&game, TeamSide::Home);
        assert!(has_action(&actions, "mb", PlayerActionChoice::MultipleBlock));

        let second = crate::agent::RandomAgent::second_multi_block_target(&game, "mb", "a1");
        assert!(matches!(second, Action::Block { ref defender_id } if defender_id == "a2"));
        game.field_model.set_player_state("a2", PlayerState::new(PS_PRONE));
        let none = crate::agent::RandomAgent::second_multi_block_target(&game, "mb", "a1");
        assert!(matches!(none, Action::EndPlayerAction));
    }

    /// Throw Team-Mate availability follows the edition's `TtmMechanic.isTtmAvailable`: BB2025 tests
    /// its own `ttmUsed` flag, while BB2016 and BB2020 spend the team's once-per-turn PASS on the
    /// throw and test `!isPassUsed()`. Offering a BB2020 throw after the pass was gone got the
    /// command refused by StepInitSelecting, which advanced nothing and spun the turn until the
    /// harness abandoned the game (9 of 10 ogre bb2020 seeds).
    #[test]
    fn ttm_availability_follows_the_edition() {
        for (rules, offered_after_pass) in
            [(Rules::Bb2025, true), (Rules::Bb2020, false), (Rules::Bb2016, false)]
        {
            let mut game = make_game(rules);
            add_player(&mut game, true, "thrower", c(5, 5), PS_STANDING, vec![SkillId::ThrowTeamMate]);
            add_player(&mut game, true, "mate", c(5, 6), PS_STANDING, vec![SkillId::RightStuff]);
            // Before anything is spent, every edition offers the throw.
            let actions = legal_activate_player_actions(&game, TeamSide::Home);
            assert!(has_action(&actions, "thrower", PlayerActionChoice::ThrowTeamMate),
                "{rules:?}: a fresh turn must offer Throw Team-Mate");

            game.turn_data_home.pass_used = true;
            let actions = legal_activate_player_actions(&game, TeamSide::Home);
            assert_eq!(has_action(&actions, "thrower", PlayerActionChoice::ThrowTeamMate),
                offered_after_pass,
                "{rules:?}: Throw Team-Mate availability after the pass is spent");
        }
    }

    #[test]
    fn seed14_my_ball_carrier_not_offered_pass() {
        // high_elf seed 14: the Dragon Prince has My Ball (preventRegularPassAction +
        // preventRegularHandOverAction), so a My Ball ball-carrier must NOT be offered PASS — the
        // engine forbids a regular pass. This is the eligible-list contract the Java ParityRunner
        // harness (computeEligiblePlayers) was fixed to match; a bare ball-carrier IS offered Pass.
        let mut game = make_game(Rules::Bb2025);
        add_player(&mut game, true, "carrier", c(5, 5), PS_STANDING, vec![SkillId::MyBall]);
        game.field_model.ball_coordinate = Some(c(5, 5));
        game.field_model.ball_in_play = true;
        let actions = legal_activate_player_actions(&game, TeamSide::Home);
        assert!(!has_action(&actions, "carrier", PlayerActionChoice::Pass),
            "a My Ball carrier (preventRegularPassAction) must NOT be offered Pass");

        // Control: a plain carrier (no My Ball) IS offered Pass.
        let mut g2 = make_game(Rules::Bb2025);
        add_player(&mut g2, true, "plain", c(5, 5), PS_STANDING, vec![]);
        g2.field_model.ball_coordinate = Some(c(5, 5));
        g2.field_model.ball_in_play = true;
        let a2 = legal_activate_player_actions(&g2, TeamSide::Home);
        assert!(has_action(&a2, "plain", PlayerActionChoice::Pass),
            "a plain ball-carrier must be offered Pass");
    }

    #[test]
    fn already_acted_player_excluded() {
        let mut game = make_game(Rules::Bb2025);
        add_player(&mut game, true, "p1", c(5, 5), PS_STANDING, vec![]);
        game.turn_data_home.acted_player_ids.push("p1".into());
        let actions = legal_activate_player_actions(&game, TeamSide::Home);
        assert!(actions.is_empty());
    }

    #[test]
    fn off_pitch_player_excluded() {
        let mut game = make_game(Rules::Bb2025);
        game.team_home.players.push(Player {
            id: "p1".into(), name: "p1".into(), nr: 1, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(), niggling_injuries: 0, stat_injuries: vec![],
            current_spps: 0, career_spps: 0, race: None, is_big_guy: false,
            ..Default::default()
        });
        // Never placed on the field: no coordinate/state set.
        let actions = legal_activate_player_actions(&game, TeamSide::Home);
        assert!(actions.is_empty());
    }

    #[test]
    fn stunned_player_excluded() {
        let mut game = make_game(Rules::Bb2025);
        add_player(&mut game, true, "p1", c(5, 5), PS_STUNNED, vec![]);
        let actions = legal_activate_player_actions(&game, TeamSide::Home);
        assert!(actions.is_empty());
    }

    #[test]
    fn knocked_out_player_excluded() {
        let mut game = make_game(Rules::Bb2025);
        add_player(&mut game, true, "p1", c(5, 5), PS_KNOCKED_OUT, vec![]);
        let actions = legal_activate_player_actions(&game, TeamSide::Home);
        assert!(actions.is_empty());
    }

    #[test]
    fn standing_player_offered_move() {
        let mut game = make_game(Rules::Bb2025);
        add_player(&mut game, true, "p1", c(5, 5), PS_STANDING, vec![]);
        let actions = legal_activate_player_actions(&game, TeamSide::Home);
        assert!(has_action(&actions, "p1", PlayerActionChoice::Move));
    }

    #[test]
    fn prone_player_offered_move_without_adjacent_opponent() {
        let mut game = make_game(Rules::Bb2025);
        add_player(&mut game, true, "p1", c(5, 5), PS_PRONE, vec![]);
        let actions = legal_activate_player_actions(&game, TeamSide::Home);
        // Java offers a prone player MOVE (= stand up and move), no distinct StandUp; no adjacent
        // opponent means no Blitz.
        assert!(has_action(&actions, "p1", PlayerActionChoice::Move));
        assert!(!has_action(&actions, "p1", PlayerActionChoice::Blitz));
        assert!(!has_action(&actions, "p1", PlayerActionChoice::StandUpBlitz));
    }

    #[test]
    fn prone_player_offered_blitz_with_adjacent_standing_opponent() {
        let mut game = make_game(Rules::Bb2025);
        add_player(&mut game, true, "p1", c(5, 5), PS_PRONE, vec![]);
        add_player(&mut game, false, "op1", c(6, 5), PS_STANDING, vec![]);
        let actions = legal_activate_player_actions(&game, TeamSide::Home);
        // A prone player blitzing declares plain BLITZ (dispatched BLITZ_MOVE); Java ParityRunner
        // offers [MOVE, BLITZ], not STAND_UP_BLITZ.
        assert!(has_action(&actions, "p1", PlayerActionChoice::Blitz));
        assert!(!has_action(&actions, "p1", PlayerActionChoice::StandUpBlitz));
    }

    #[test]
    fn prone_player_blitz_omitted_when_blitz_used() {
        let mut game = make_game(Rules::Bb2025);
        add_player(&mut game, true, "p1", c(5, 5), PS_PRONE, vec![]);
        add_player(&mut game, false, "op1", c(6, 5), PS_STANDING, vec![]);
        game.turn_data_home.blitz_used = true;
        let actions = legal_activate_player_actions(&game, TeamSide::Home);
        assert!(!has_action(&actions, "p1", PlayerActionChoice::Blitz));
    }

    #[test]
    fn block_and_blitz_offered_with_adjacent_standing_opponent() {
        let mut game = make_game(Rules::Bb2025);
        add_player(&mut game, true, "p1", c(5, 5), PS_STANDING, vec![]);
        add_player(&mut game, false, "op1", c(6, 5), PS_STANDING, vec![]);
        let actions = legal_activate_player_actions(&game, TeamSide::Home);
        assert!(has_action(&actions, "p1", PlayerActionChoice::Block));
        assert!(has_action(&actions, "p1", PlayerActionChoice::Blitz));
    }

    #[test]
    fn block_and_blitz_omitted_without_adjacent_opponent() {
        let mut game = make_game(Rules::Bb2025);
        add_player(&mut game, true, "p1", c(5, 5), PS_STANDING, vec![]);
        add_player(&mut game, false, "op1", c(20, 5), PS_STANDING, vec![]);
        let actions = legal_activate_player_actions(&game, TeamSide::Home);
        assert!(!has_action(&actions, "p1", PlayerActionChoice::Block));
        assert!(!has_action(&actions, "p1", PlayerActionChoice::Blitz));
    }

    #[test]
    fn block_omitted_against_prone_adjacent_opponent() {
        let mut game = make_game(Rules::Bb2025);
        add_player(&mut game, true, "p1", c(5, 5), PS_STANDING, vec![]);
        add_player(&mut game, false, "op1", c(6, 5), PS_PRONE, vec![]);
        let actions = legal_activate_player_actions(&game, TeamSide::Home);
        assert!(!has_action(&actions, "p1", PlayerActionChoice::Block));
    }

    #[test]
    fn pass_offered_only_to_ball_carrier() {
        let mut game = make_game(Rules::Bb2025);
        add_player(&mut game, true, "p1", c(5, 5), PS_STANDING, vec![]);
        game.field_model.ball_coordinate = Some(c(5, 5));
        let actions = legal_activate_player_actions(&game, TeamSide::Home);
        assert!(has_action(&actions, "p1", PlayerActionChoice::Pass));
    }

    #[test]
    fn pass_omitted_without_ball() {
        let mut game = make_game(Rules::Bb2025);
        add_player(&mut game, true, "p1", c(5, 5), PS_STANDING, vec![]);
        let actions = legal_activate_player_actions(&game, TeamSide::Home);
        assert!(!has_action(&actions, "p1", PlayerActionChoice::Pass));
    }

    #[test]
    fn pass_omitted_with_no_ball_skill() {
        let mut game = make_game(Rules::Bb2025);
        add_player(&mut game, true, "p1", c(5, 5), PS_STANDING, vec![SkillId::NoBall]);
        game.field_model.ball_coordinate = Some(c(5, 5));
        let actions = legal_activate_player_actions(&game, TeamSide::Home);
        assert!(!has_action(&actions, "p1", PlayerActionChoice::Pass));
    }

    #[test]
    fn hand_off_offered_with_ball_and_adjacent_teammate() {
        let mut game = make_game(Rules::Bb2025);
        add_player(&mut game, true, "p1", c(5, 5), PS_STANDING, vec![]);
        add_player(&mut game, true, "p2", c(6, 5), PS_STANDING, vec![]);
        game.field_model.ball_coordinate = Some(c(5, 5));
        let actions = legal_activate_player_actions(&game, TeamSide::Home);
        assert!(has_action(&actions, "p1", PlayerActionChoice::HandOff));
    }

    #[test]
    fn hand_off_omitted_without_adjacent_teammate() {
        let mut game = make_game(Rules::Bb2025);
        add_player(&mut game, true, "p1", c(5, 5), PS_STANDING, vec![]);
        game.field_model.ball_coordinate = Some(c(5, 5));
        let actions = legal_activate_player_actions(&game, TeamSide::Home);
        assert!(!has_action(&actions, "p1", PlayerActionChoice::HandOff));
    }

    #[test]
    fn throw_team_mate_targets_are_adjacent_standing_right_stuff_teammates() {
        let mut game = make_game(Rules::Bb2025);
        add_player(&mut game, true, "ogre", c(5, 5), PS_STANDING, vec![SkillId::ThrowTeamMate]);
        // Adjacent Right Stuff teammate → a target.
        add_player(&mut game, true, "snot_ok", c(6, 5), PS_STANDING, vec![SkillId::RightStuff]);
        // Right Stuff but NOT adjacent → excluded.
        add_player(&mut game, true, "snot_far", c(9, 9), PS_STANDING, vec![SkillId::RightStuff]);
        // Adjacent Right Stuff but PRONE → excluded (can't be picked up).
        add_player(&mut game, true, "snot_prone", c(4, 5), PS_PRONE, vec![SkillId::RightStuff]);
        // Adjacent teammate WITHOUT Right Stuff → excluded (not throwable).
        add_player(&mut game, true, "lineman", c(5, 6), PS_STANDING, vec![]);
        let targets = legal_throw_team_mate_targets(&game, "ogre", TeamSide::Home);
        assert_eq!(targets, vec!["snot_ok".to_string()]);
    }

    #[test]
    fn throw_team_mate_targets_empty_without_right_stuff_teammate() {
        let mut game = make_game(Rules::Bb2025);
        add_player(&mut game, true, "ogre", c(5, 5), PS_STANDING, vec![SkillId::ThrowTeamMate]);
        add_player(&mut game, true, "lineman", c(6, 5), PS_STANDING, vec![]);
        assert!(legal_throw_team_mate_targets(&game, "ogre", TeamSide::Home).is_empty());
    }

    #[test]
    fn foul_offered_against_adjacent_prone_opponent() {
        let mut game = make_game(Rules::Bb2025);
        add_player(&mut game, true, "p1", c(5, 5), PS_STANDING, vec![]);
        add_player(&mut game, false, "op1", c(6, 5), PS_PRONE, vec![]);
        let actions = legal_activate_player_actions(&game, TeamSide::Home);
        assert!(has_action(&actions, "p1", PlayerActionChoice::Foul));
    }

    #[test]
    fn foul_omitted_against_standing_opponent() {
        let mut game = make_game(Rules::Bb2025);
        add_player(&mut game, true, "p1", c(5, 5), PS_STANDING, vec![]);
        add_player(&mut game, false, "op1", c(6, 5), PS_STANDING, vec![]);
        let actions = legal_activate_player_actions(&game, TeamSide::Home);
        assert!(!has_action(&actions, "p1", PlayerActionChoice::Foul));
    }

    /// §9: a canPassToAnySquare carrier is offered HAIL_MARY_PASS as its own declared action,
    /// DIRECTLY AFTER Pass — ParityRunner inserts it at the same slot, and the two turn-start
    /// snapshots must match in length and order or idx % N pairs different actions.
    #[test]
    fn hail_mary_pass_offered_to_carrier_right_after_pass() {
        for rules in [Rules::Bb2016, Rules::Bb2020, Rules::Bb2025] {
            let mut game = make_game(rules);
            add_player(&mut game, true, "p1", c(5, 5), PS_STANDING, vec![SkillId::HailMaryPass]);
            game.field_model.ball_coordinate = Some(c(5, 5));
            game.field_model.ball_in_play = true;
            let actions = legal_activate_player_actions(&game, TeamSide::Home);
            let p1_actions: Vec<_> = actions.iter().filter_map(|a| match a {
                Action::ActivatePlayer { player_id, player_action, .. } if player_id == "p1" =>
                    Some(*player_action),
                _ => None,
            }).collect();
            let pass_pos = p1_actions.iter().position(|a| *a == PlayerActionChoice::Pass)
                .unwrap_or_else(|| panic!("{rules:?}: Pass must be offered"));
            assert_eq!(p1_actions.get(pass_pos + 1), Some(&PlayerActionChoice::HailMaryPass),
                "{rules:?}: HailMaryPass must sit directly after Pass, got {p1_actions:?}");
            // No HMP without the ball
            let mut g2 = make_game(rules);
            add_player(&mut g2, true, "p1", c(5, 5), PS_STANDING, vec![SkillId::HailMaryPass]);
            let a2 = legal_activate_player_actions(&g2, TeamSide::Home);
            assert!(!has_action(&a2, "p1", PlayerActionChoice::HailMaryPass),
                "{rules:?}: no HMP offer without the ball");
        }
    }

    /// §9: Treacherous is offered under the CLIENT's rule (bb2025 SelectLogicModule
    /// isTreacherousAvailable): unused skill + an adjacent blockable teammate CARRYING the
    /// Raiding Party (seed-1 i=27 shape): the actor is marked but a STANDING team-mate one
    /// square away is OPEN and can step into an empty square beside an opponent.
    #[test]
    fn raiding_party_offered_with_open_movable_team_mate() {
        let mut game = make_game(Rules::Bb2025);
        add_player(&mut game, true, "ivar", c(12, 6), PS_STANDING, vec![SkillId::RaidingParty]);
        add_player(&mut game, true, "mate", c(11, 7), PS_STANDING, vec![]);
        add_player(&mut game, false, "opp1", c(13, 7), PS_STANDING, vec![]);
        add_player(&mut game, false, "opp2", c(13, 8), PS_STANDING, vec![]);
        let a = legal_activate_player_actions(&game, TeamSide::Home);
        assert!(has_action(&a, "ivar", PlayerActionChoice::RaidingParty),
            "open mate at (11,7) can step to (12,8) beside opp2 — must be offered");
        // Used skill withdraws the offer.
        game.team_home.players.iter_mut().find(|p| p.id == "ivar").unwrap()
            .used_skills.insert(SkillId::RaidingParty);
        let a2 = legal_activate_player_actions(&game, TeamSide::Home);
        assert!(!has_action(&a2, "ivar", PlayerActionChoice::RaidingParty));
    }

    /// ball. No adjacent carrier → no offer; used skill → no offer.
    #[test]
    fn treacherous_offered_only_with_adjacent_ball_carrier() {
        let mut game = make_game(Rules::Bb2020);
        add_player(&mut game, true, "p1", c(5, 5), PS_STANDING, vec![SkillId::Treacherous]);
        add_player(&mut game, true, "p2", c(6, 5), PS_STANDING, vec![]);
        // teammate adjacent but NOT carrying → no offer
        let a0 = legal_activate_player_actions(&game, TeamSide::Home);
        assert!(!has_action(&a0, "p1", PlayerActionChoice::Treacherous));
        // teammate carries the ball → offered
        game.field_model.ball_coordinate = Some(c(6, 5));
        game.field_model.ball_in_play = true;
        let a1 = legal_activate_player_actions(&game, TeamSide::Home);
        assert!(has_action(&a1, "p1", PlayerActionChoice::Treacherous),
            "unused Treacherous + adjacent carrier must be offered");
        // used skill withdraws it
        if let Some(p) = game.team_home.players.iter_mut().find(|p| p.id == "p1") {
            p.used_skills.insert(SkillId::Treacherous);
        }
        let a2 = legal_activate_player_actions(&game, TeamSide::Home);
        assert!(!has_action(&a2, "p1", PlayerActionChoice::Treacherous));
    }

    /// §K: bb2025 declares Stab/Chainsaw/Projectile Vomit/Breathe Fire as ACTIONS
    /// (SelectLogicModule.actionContext): an unused skill + STANDING + an adjacent blockable
    /// opponent, offered in the client's order right after Block/Blitz. bb2020 chooses the block
    /// kind at the block instead, so nothing is offered there; a used skill withdraws its entry.
    #[test]
    fn bb2025_special_blocks_offered_in_client_order() {
        let mut game = make_game(Rules::Bb2025);
        add_player(&mut game, true, "p1", c(5, 5), PS_STANDING,
            vec![SkillId::BreatheFire, SkillId::Stab, SkillId::ProjectileVomit, SkillId::Chainsaw]);
        // no adjacent opponent → nothing special
        let a0 = legal_activate_player_actions(&game, TeamSide::Home);
        assert!(!has_action(&a0, "p1", PlayerActionChoice::Stab));
        add_player(&mut game, false, "opp", c(6, 5), PS_STANDING, vec![]);
        let a1 = legal_activate_player_actions(&game, TeamSide::Home);
        let order: Vec<PlayerActionChoice> = a1.iter().filter_map(|a| match a {
            Action::ActivatePlayer { player_id, player_action, .. } if player_id == "p1" => Some(*player_action),
            _ => None,
        }).collect();
        assert_eq!(order, vec![
            PlayerActionChoice::Move, PlayerActionChoice::Block, PlayerActionChoice::Blitz,
            PlayerActionChoice::Stab, PlayerActionChoice::Chainsaw,
            PlayerActionChoice::ProjectileVomit, PlayerActionChoice::BreatheFire,
        ]);
        game.team_home.players.iter_mut().find(|p| p.id == "p1").unwrap()
            .used_skills.insert(SkillId::ProjectileVomit);
        let a2 = legal_activate_player_actions(&game, TeamSide::Home);
        assert!(!has_action(&a2, "p1", PlayerActionChoice::ProjectileVomit));
        assert!(has_action(&a2, "p1", PlayerActionChoice::Stab));
        game.rules = Rules::Bb2020;
        let a3 = legal_activate_player_actions(&game, TeamSide::Home);
        assert!(!has_action(&a3, "p1", PlayerActionChoice::Stab));
    }

    /// §K Jump Up: a PRONE canStandUpForFree player is offered BLOCK (client
    /// isBlockActionAvailable) between MOVE and BLITZ when an opponent is adjacent and blockable;
    /// a prone player without the skill still gets only MOVE (+ BLITZ).
    #[test]
    fn prone_jump_up_player_is_offered_block() {
        use ffb_model::enums::PS_PRONE;
        let mut game = make_game(Rules::Bb2025);
        add_player(&mut game, true, "ju", c(5, 5), PS_PRONE, vec![SkillId::JumpUp]);
        add_player(&mut game, true, "plain", c(9, 9), PS_PRONE, vec![]);
        add_player(&mut game, false, "opp", c(6, 5), PS_STANDING, vec![]);
        add_player(&mut game, false, "opp2", c(10, 9), PS_STANDING, vec![]);
        let a = legal_activate_player_actions(&game, TeamSide::Home);
        let order = |id: &str| -> Vec<PlayerActionChoice> { a.iter().filter_map(|x| match x {
            Action::ActivatePlayer { player_id, player_action, .. } if player_id == id => Some(*player_action),
            _ => None }).collect() };
        assert_eq!(order("ju"), vec![PlayerActionChoice::Move, PlayerActionChoice::Block, PlayerActionChoice::Blitz]);
        assert_eq!(order("plain"), vec![PlayerActionChoice::Move, PlayerActionChoice::Blitz]);
    }

    /// §K block-kind policy (mirrors ParityRunner.blockCommand): bb2016/bb2020 take the first
    /// entry of the client's menu order STAB > CHAINSAW > VOMIT > BREATHE FIRE, only when the
    /// attacker has an unused providesBlockAlternative skill; bb2025 declares kinds as actions.
    #[test]
    fn client_block_alternative_follows_menu_order() {
        use crate::step::framework::StepParameter;
        let mut game = make_game(Rules::Bb2020);
        add_player(&mut game, true, "v", c(5, 5), PS_STANDING, vec![SkillId::BreatheFire, SkillId::ProjectileVomit]);
        add_player(&mut game, true, "s", c(7, 7), PS_STANDING, vec![SkillId::Stab, SkillId::Chainsaw]);
        add_player(&mut game, true, "plain", c(9, 9), PS_STANDING, vec![SkillId::Block]);
        assert!(matches!(client_block_alternative(&game, "v"), Some(StepParameter::UsingVomit(true))));
        assert!(matches!(client_block_alternative(&game, "s"), Some(StepParameter::UsingStab(true))));
        assert!(client_block_alternative(&game, "plain").is_none());
        // a used vomit falls through to Breathe Fire
        game.team_home.players.iter_mut().find(|p| p.id == "v").unwrap()
            .used_skills.insert(SkillId::ProjectileVomit);
        assert!(matches!(client_block_alternative(&game, "v"), Some(StepParameter::UsingBreatheFire(true))));
        game.rules = Rules::Bb2025;
        assert!(client_block_alternative(&game, "s").is_none());
    }

    /// §11: Look Into My Eyes is offered under the CLIENT's rule
    /// (LogicModule.isLookIntoMyEyesAvailable): unused canStealBallFromOpponent + an
    /// adjacent BLOCKABLE opponent carrying the ball.
    #[test]
    fn look_into_my_eyes_offered_only_with_adjacent_opponent_carrier() {
        let mut game = make_game(Rules::Bb2025);
        add_player(&mut game, true, "boa", c(5, 5), PS_STANDING, vec![SkillId::LookIntoMyEyes]);
        add_player(&mut game, false, "opp", c(6, 5), PS_STANDING, vec![]);
        // adjacent opponent NOT carrying → no offer
        let a0 = legal_activate_player_actions(&game, TeamSide::Home);
        assert!(!has_action(&a0, "boa", PlayerActionChoice::LookIntoMyEyes));
        // opponent carries the ball → offered
        game.field_model.ball_coordinate = Some(c(6, 5));
        game.field_model.ball_in_play = true;
        let a1 = legal_activate_player_actions(&game, TeamSide::Home);
        assert!(has_action(&a1, "boa", PlayerActionChoice::LookIntoMyEyes),
            "unused Look Into My Eyes + adjacent opponent carrier must be offered");
        // used skill withdraws it
        if let Some(p) = game.team_home.players.iter_mut().find(|p| p.id == "boa") {
            p.used_skills.insert(SkillId::LookIntoMyEyes);
        }
        let a2 = legal_activate_player_actions(&game, TeamSide::Home);
        assert!(!has_action(&a2, "boa", PlayerActionChoice::LookIntoMyEyes));
    }

    /// §11: Baleful Hex is offered under the CLIENT's rule (LogicModule.isBalefulHexAvailable):
    /// unused canMakeOpponentMissTurn + any opponent within 5 Chebyshev steps.
    #[test]
    fn baleful_hex_offered_only_with_opponent_within_five() {
        let mut game = make_game(Rules::Bb2025);
        add_player(&mut game, true, "estelle", c(5, 5), PS_STANDING, vec![SkillId::BalefulHex]);
        add_player(&mut game, false, "opp", c(12, 5), PS_STANDING, vec![]);
        // opponent 7 steps away → no offer
        let a0 = legal_activate_player_actions(&game, TeamSide::Home);
        assert!(!has_action(&a0, "estelle", PlayerActionChoice::BalefulHex));
        // opponent within 5 → offered
        if let Some(op) = game.team_away.players.iter().map(|p| p.id.clone()).next() {
            game.field_model.set_player_coordinate(&op, c(10, 5));
        }
        let a1 = legal_activate_player_actions(&game, TeamSide::Home);
        assert!(has_action(&a1, "estelle", PlayerActionChoice::BalefulHex),
            "unused Baleful Hex + opponent within 5 steps must be offered");
        // used skill withdraws it
        if let Some(p) = game.team_home.players.iter_mut().find(|p| p.id == "estelle") {
            p.used_skills.insert(SkillId::BalefulHex);
        }
        let a2 = legal_activate_player_actions(&game, TeamSide::Home);
        assert!(!has_action(&a2, "estelle", PlayerActionChoice::BalefulHex));
    }

    /// §11: Catch of the Day is offered under the CLIENT's rule
    /// (LogicModule.isCatchOfTheDayAvailable): unused canGetBallOnGround + loose ball
    /// (isBallMoving) within 3 steps.
    #[test]
    fn catch_of_the_day_offered_only_with_loose_ball_within_three() {
        let mut game = make_game(Rules::Bb2025);
        add_player(&mut game, true, "rodney", c(5, 5), PS_STANDING, vec![SkillId::CatchOfTheDay]);
        add_player(&mut game, false, "opp", c(15, 5), PS_STANDING, vec![]);
        // loose ball 4 steps away → no offer
        game.field_model.ball_coordinate = Some(c(9, 5));
        game.field_model.ball_in_play = true;
        game.field_model.ball_moving = true;
        let a0 = legal_activate_player_actions(&game, TeamSide::Home);
        assert!(!has_action(&a0, "rodney", PlayerActionChoice::CatchOfTheDay));
        // within 3 → offered
        game.field_model.ball_coordinate = Some(c(8, 5));
        let a1 = legal_activate_player_actions(&game, TeamSide::Home);
        assert!(has_action(&a1, "rodney", PlayerActionChoice::CatchOfTheDay),
            "unused Catch of the Day + loose ball within 3 must be offered");
        // carried ball (not moving) → no offer
        game.field_model.ball_moving = false;
        let a2 = legal_activate_player_actions(&game, TeamSide::Home);
        assert!(!has_action(&a2, "rodney", PlayerActionChoice::CatchOfTheDay));
        // used skill withdraws it
        game.field_model.ball_moving = true;
        if let Some(p) = game.team_home.players.iter_mut().find(|p| p.id == "rodney") {
            p.used_skills.insert(SkillId::CatchOfTheDay);
        }
        let a3 = legal_activate_player_actions(&game, TeamSide::Home);
        assert!(!has_action(&a3, "rodney", PlayerActionChoice::CatchOfTheDay));
    }

    /// `add_player` builds a bare `PS_STANDING` state; the ACTIVE bit is a SEPARATE bit that the
    /// turn-start refresh sets in a real game. `isFuriousOutburstAvailable` tests it explicitly,
    /// so the fixtures below have to set it too.
    fn activate(game: &mut Game, id: &str) {
        let s = game.field_model.player_state(id).unwrap().change_active(true);
        game.field_model.set_player_state(id, s);
    }

    /// bb2020's Zoat registers canGainGaze (Java bb2020/special/ExcuseMeAreYouAZoat), not the
    /// bb2025 auto-gaze property: Java never offers AUTO_GAZE_ZOAT in bb2020.
    #[test]
    fn bb2020_zoat_is_not_offered_the_bb2025_auto_gaze() {
        let mut game = make_game(Rules::Bb2020);
        add_player(&mut game, true, "zolcath", c(5, 5), PS_STANDING, vec![SkillId::ExcuseMeAreYouAZoat]);
        activate(&mut game, "zolcath");
        add_player(&mut game, false, "opp", c(7, 5), PS_STANDING, vec![]);
        assert_eq!(game.rules, Rules::Bb2020);
        assert!(!SkillId::ExcuseMeAreYouAZoat.has_property_in(Rules::Bb2020,
            ffb_model::model::property::named_properties::NamedProperties::CAN_GAZE_AUTOMATICALLY_THREE_SQUARES_AWAY));
        let ids: Vec<SkillId> = game.player("zolcath").unwrap().all_skill_ids().collect();
        assert_eq!(ids, vec![SkillId::ExcuseMeAreYouAZoat]);
        assert!(!is_auto_gaze_zoat_available(&game, "zolcath"));
    }

    /// §11 Batch C: "Excuse Me, Are You a Zoat?" is offered under the CLIENT's
    /// isAutoGazeZoatAvailable rule — unused canGazeAutomaticallyThreeSquaresAway plus an
    /// opponent WITH TACKLE ZONES within 3 that is not already distracted.
    #[test]
    fn auto_gaze_zoat_offered_only_with_an_undistracted_opponent_within_three() {
        let mut game = make_game(Rules::Bb2025);
        add_player(&mut game, true, "zolcath", c(5, 5), PS_STANDING,
                   vec![SkillId::ExcuseMeAreYouAZoat]);
        activate(&mut game, "zolcath");
        // opponent 4 steps away → no offer
        add_player(&mut game, false, "opp", c(9, 5), PS_STANDING, vec![]);
        assert!(!is_auto_gaze_zoat_available(&game, "zolcath"));
        // within 3 → offered
        game.field_model.set_player_coordinate("opp", c(8, 5));
        assert!(is_auto_gaze_zoat_available(&game, "zolcath"));
        let a = legal_activate_player_actions(&game, TeamSide::Home);
        assert!(has_action(&a, "zolcath", PlayerActionChoice::AutoGazeZoat));
        // an ALREADY-DISTRACTED opponent does not count
        // is_distracted() == confused || hypnotized; set the hypnotized bit directly.
        game.field_model.set_player_state("opp",
            ffb_model::enums::PlayerState::new(PS_STANDING | 0x00800));
        assert!(!is_auto_gaze_zoat_available(&game, "zolcath"),
            "a distracted opponent cannot be gazed again");
        game.field_model.set_player_state("opp",
            ffb_model::enums::PlayerState::new(PS_STANDING));
        // used skill withdraws it (ONCE_PER_GAME)
        if let Some(pl) = game.team_home.players.iter_mut().find(|pl| pl.id == "zolcath") {
            pl.used_skills.insert(SkillId::ExcuseMeAreYouAZoat);
        }
        assert!(!is_auto_gaze_zoat_available(&game, "zolcath"));
    }

    /// The Zoat keys on `canGazeAutomaticallyThreeSquaresAway`; BLACK INK keys on
    /// `canGazeAutomatically`. Both sit on the SAME CLIENT_USE_SKILL dispatch chain in
    /// StepInitSelecting (Java :399 Black Ink, :407 the Zoat), so mixing them up would silently
    /// route one mechanic into the other. Pin that they are distinct offers.
    #[test]
    fn auto_gaze_zoat_and_black_ink_are_distinct_offers() {
        let mut game = make_game(Rules::Bb2025);
        add_player(&mut game, true, "zolcath", c(5, 5), PS_STANDING,
                   vec![SkillId::ExcuseMeAreYouAZoat]);
        activate(&mut game, "zolcath");
        add_player(&mut game, false, "opp", c(6, 5), PS_STANDING, vec![]);
        let a = legal_activate_player_actions(&game, TeamSide::Home);
        assert!(has_action(&a, "zolcath", PlayerActionChoice::AutoGazeZoat));
        assert!(!has_action(&a, "zolcath", PlayerActionChoice::BlackInk),
            "the Zoat must not be offered as Black Ink");
    }

    /// Java bb2025 GameMechanic.isWisdomAvailable :238 finds team-mates with
    /// UtilPlayer.findStandingOrPronePlayers, i.e. FieldModel.getPlayer per square: a team-mate
    /// sharing a square with an opponent who arrived later is not seen.
    #[test]
    fn wisdom_ignores_a_team_mate_hidden_on_a_shared_square() {
        let mut game = make_game(Rules::Bb2025);
        add_player(&mut game, true, "grombrindal", c(5, 5), PS_STANDING,
                   vec![SkillId::WisdomOfTheWhiteDwarf]);
        activate(&mut game, "grombrindal");
        add_player(&mut game, true, "mate", c(7, 5), PS_STANDING, vec![]);
        activate(&mut game, "mate");
        assert!(is_wisdom_available(&game, "grombrindal"));
        add_player(&mut game, false, "opp", c(7, 5), PS_STANDING, vec![]);
        assert!(!is_wisdom_available(&game, "grombrindal"),
            "getPlayer(7,5) is the opponent who arrived last");
    }

    /// §11: Wisdom of the White Dwarf is offered under GameMechanic.isWisdomAvailable — unused
    /// canGrantSkillsToTeamMates plus an ACTIVE, standing-or-prone team-mate within 2 squares
    /// that is missing at least one grantable skill.
    #[test]
    fn wisdom_offered_only_with_an_eligible_team_mate_within_two() {
        let mut game = make_game(Rules::Bb2025);
        add_player(&mut game, true, "grombrindal", c(5, 5), PS_STANDING,
                   vec![SkillId::WisdomOfTheWhiteDwarf]);
        activate(&mut game, "grombrindal");
        // team-mate 3 squares away → no offer
        add_player(&mut game, true, "mate", c(8, 5), PS_STANDING, vec![]);
        activate(&mut game, "mate");
        assert!(!is_wisdom_available(&game, "grombrindal"));
        // within 2 → offered
        game.field_model.set_player_coordinate("mate", c(7, 5));
        assert!(is_wisdom_available(&game, "grombrindal"),
            "an active team-mate within 2 missing a grantable skill must enable it");
        let a = legal_activate_player_actions(&game, TeamSide::Home);
        assert!(has_action(&a, "grombrindal", PlayerActionChoice::WisdomOfTheWhiteDwarf));
        // used skill withdraws it (ONCE_PER_GAME in bb2025)
        if let Some(pl) = game.team_home.players.iter_mut().find(|pl| pl.id == "grombrindal") {
            pl.used_skills.insert(SkillId::WisdomOfTheWhiteDwarf);
        }
        assert!(!is_wisdom_available(&game, "grombrindal"));
    }

    /// §Q3.6: the `GameMechanic.isWisdomAvailable` ports in ffb-mechanics (bb2020 was a stub
    /// `false`, bb2025 ignored the grantable skills) agree with this module's 1:1 port, per edition.
    #[test]
    fn mechanic_is_wisdom_available_matches_the_legal_actions_port() {
        for rules in [Rules::Bb2020, Rules::Bb2025] {
            // (granter skills, mate skills, mate square)
            let cases: Vec<(Vec<SkillId>, Vec<SkillId>, (i32, i32))> = vec![
                (vec![SkillId::WisdomOfTheWhiteDwarf], vec![], (6, 5)),
                (vec![SkillId::WisdomOfTheWhiteDwarf], vec![], (7, 5)),
                (vec![SkillId::WisdomOfTheWhiteDwarf], vec![SkillId::BreakTackle, SkillId::Dauntless,
                    SkillId::MightyBlow, SkillId::SureFeet], (6, 5)),
                (vec![], vec![], (6, 5)),
            ];
            for (granter, mate_skills, (x, y)) in cases {
                let mut game = make_game(rules);
                add_player(&mut game, true, "grombrindal", c(5, 5), PS_STANDING, granter.clone());
                activate(&mut game, "grombrindal");
                add_player(&mut game, true, "mate", c(x, y), PS_STANDING, mate_skills.clone());
                activate(&mut game, "mate");
                for id in ["grombrindal", "mate"] {
                    let player = game.player(id).unwrap().clone();
                    assert_eq!(
                        crate::mechanic::game_mechanic_for(rules).is_wisdom_available(&game, &player),
                        is_wisdom_available(&game, id),
                        "{rules:?} {id} granter={granter:?} mate={mate_skills:?} at ({x},{y})");
                }
            }
        }
    }

    /// A team-mate that already owns every grantable skill cannot be a target, so the offer
    /// disappears even though the team-mate is adjacent and active.
    #[test]
    fn wisdom_withdrawn_when_the_only_team_mate_owns_every_grantable_skill() {
        let mut game = make_game(Rules::Bb2025);
        add_player(&mut game, true, "grombrindal", c(5, 5), PS_STANDING,
                   vec![SkillId::WisdomOfTheWhiteDwarf]);
        activate(&mut game, "grombrindal");
        add_player(&mut game, true, "mate", c(6, 5), PS_STANDING,
                   vec![SkillId::BreakTackle, SkillId::Dauntless, SkillId::MightyBlow,
                        SkillId::SureFeet]);
        activate(&mut game, "mate");
        assert!(!is_wisdom_available(&game, "grombrindal"));
    }

    /// §11: Beer Barrel Bash! is offered under the CLIENT's rule
    /// (LogicModule.isThrowKegAvailable): REGULAR turn mode, base STANDING, unused canThrowKeg.
    /// Deliberately has NO target clause — that matches Java; the target is picked separately.
    #[test]
    fn throw_keg_offered_under_the_client_rule() {
        let mut game = make_game(Rules::Bb2025);
        // Game::new defaults to TurnMode::StartGame; isThrowKegAvailable requires REGULAR.
        game.set_turn_mode(ffb_model::enums::TurnMode::Regular);
        add_player(&mut game, true, "thorsson", c(5, 5), PS_STANDING, vec![SkillId::BeerBarrelBash]);
        assert!(is_throw_keg_available(&game, "thorsson"),
            "no adjacent opponent is required by the client rule");
        let a = legal_activate_player_actions(&game, TeamSide::Home);
        assert!(has_action(&a, "thorsson", PlayerActionChoice::ThrowKeg));
        // used skill withdraws it (ONCE_PER_DRIVE)
        if let Some(pl) = game.team_home.players.iter_mut().find(|pl| pl.id == "thorsson") {
            pl.used_skills.insert(SkillId::BeerBarrelBash);
        }
        assert!(!is_throw_keg_available(&game, "thorsson"));
    }

    /// A prone thrower cannot bash, and neither can one outside REGULAR turn mode.
    #[test]
    fn throw_keg_requires_standing_and_regular_turn_mode() {
        let mut game = make_game(Rules::Bb2025);
        // Game::new defaults to TurnMode::StartGame; isThrowKegAvailable requires REGULAR.
        game.set_turn_mode(ffb_model::enums::TurnMode::Regular);
        add_player(&mut game, true, "thorsson", c(5, 5), PS_STANDING, vec![SkillId::BeerBarrelBash]);
        assert!(is_throw_keg_available(&game, "thorsson"));
        game.field_model.set_player_state("thorsson", ffb_model::enums::PlayerState::new(PS_PRONE));
        assert!(!is_throw_keg_available(&game, "thorsson"));
        game.field_model.set_player_state("thorsson", ffb_model::enums::PlayerState::new(PS_STANDING));
        game.set_turn_mode(ffb_model::enums::TurnMode::Blitz);
        assert!(!is_throw_keg_available(&game, "thorsson"));
    }

    /// Java `ThrowKegLogicModule.isValidTarget`: distance <= 3, base STANDING, OPPOSING team.
    /// Coordinate-sorted so a single actionRng draw lands on the same target as ParityRunner.
    #[test]
    fn throw_keg_targets_are_opposing_standing_and_within_three() {
        let mut game = make_game(Rules::Bb2025);
        // Game::new defaults to TurnMode::StartGame; isThrowKegAvailable requires REGULAR.
        game.set_turn_mode(ffb_model::enums::TurnMode::Regular);
        add_player(&mut game, true, "thorsson", c(5, 5), PS_STANDING, vec![SkillId::BeerBarrelBash]);
        add_player(&mut game, true, "mate", c(6, 5), PS_STANDING, vec![]);          // own team
        add_player(&mut game, false, "far", c(9, 5), PS_STANDING, vec![]);          // 4 steps
        add_player(&mut game, false, "prone", c(6, 6), PS_PRONE, vec![]);           // not standing
        add_player(&mut game, false, "near_b", c(7, 5), PS_STANDING, vec![]);
        add_player(&mut game, false, "near_a", c(6, 4), PS_STANDING, vec![]);
        let targets = legal_throw_keg_targets(&game, "thorsson");
        assert_eq!(targets, vec!["near_a".to_string(), "near_b".to_string()],
            "opposing + standing + within 3, sorted by (x, y)");
    }

    /// §11: Furious Outburst is offered under the CLIENT's rule
    /// (LogicModule.isFuriousOutburstAvailable): ACTIVE + STANDING, the team blitz not yet used,
    /// unused canTeleportBeforeAndAfterAvRollAttack, and a BLOCKABLE opponent within 3 steps.
    #[test]
    fn furious_outburst_offered_only_under_the_client_rule() {
        let mut game = make_game(Rules::Bb2025);
        add_player(&mut game, true, "swiftvine", c(5, 5), PS_STANDING, vec![SkillId::FuriousOutburst]);
        activate(&mut game, "swiftvine");
        add_player(&mut game, false, "opp", c(9, 5), PS_STANDING, vec![]);
        // opponent 4 steps away → no offer
        let a0 = legal_activate_player_actions(&game, TeamSide::Home);
        assert!(!has_action(&a0, "swiftvine", PlayerActionChoice::FuriousOutburst));
        // within 3 → offered
        game.field_model.set_player_coordinate("opp", c(8, 5));
        let a1 = legal_activate_player_actions(&game, TeamSide::Home);
        assert!(has_action(&a1, "swiftvine", PlayerActionChoice::FuriousOutburst),
            "unused Furious Outburst + blockable opponent within 3 must be offered");
        // used skill withdraws it
        if let Some(p) = game.team_home.players.iter_mut().find(|p| p.id == "swiftvine") {
            p.used_skills.insert(SkillId::FuriousOutburst);
        }
        let a2 = legal_activate_player_actions(&game, TeamSide::Home);
        assert!(!has_action(&a2, "swiftvine", PlayerActionChoice::FuriousOutburst));
    }

    /// The blitz clause is the one that goes stale mid-turn, and declaring a stale Furious
    /// Outburst makes STOCK JAVA throw (StepEndFuriousOutburst dereferences a null
    /// targetSelectionState on every abort path). Both the offer and the agents' declaration-time
    /// re-check go through `is_furious_outburst_available`, so this pins the clause once.
    #[test]
    fn furious_outburst_withdrawn_once_the_blitz_is_used() {
        let mut game = make_game(Rules::Bb2025);
        add_player(&mut game, true, "swiftvine", c(5, 5), PS_STANDING, vec![SkillId::FuriousOutburst]);
        activate(&mut game, "swiftvine");
        add_player(&mut game, false, "opp", c(6, 5), PS_STANDING, vec![]);
        assert!(is_furious_outburst_available(&game, "swiftvine"));
        game.turn_data_home.blitz_used = true;
        assert!(!is_furious_outburst_available(&game, "swiftvine"),
            "a spent team blitz must withdraw the offer");
        let a = legal_activate_player_actions(&game, TeamSide::Home);
        assert!(!has_action(&a, "swiftvine", PlayerActionChoice::FuriousOutburst));
    }

    /// A prone star cannot outburst (the client requires base == STANDING).
    #[test]
    fn furious_outburst_requires_a_standing_star() {
        let mut game = make_game(Rules::Bb2025);
        add_player(&mut game, true, "swiftvine", c(5, 5), PS_STANDING, vec![SkillId::FuriousOutburst]);
        activate(&mut game, "swiftvine");
        add_player(&mut game, false, "opp", c(6, 5), PS_STANDING, vec![]);
        assert!(is_furious_outburst_available(&game, "swiftvine"));
        game.field_model.set_player_state("swiftvine", ffb_model::enums::PlayerState::new(PS_PRONE));
        assert!(!is_furious_outburst_available(&game, "swiftvine"));
    }

    /// §11: "Blastin' Solves Everything" is offered under the CLIENT's rule
    /// (LogicModule.isThenIStartedBlastinAvailable): unused canBlastRemotePlayer + any
    /// opponent within 3 Chebyshev steps.
    #[test]
    fn blastin_offered_only_with_opponent_within_three() {
        let mut game = make_game(Rules::Bb2025);
        add_player(&mut game, true, "zzharg", c(5, 5), PS_STANDING, vec![SkillId::BlastinSolvesEverything]);
        add_player(&mut game, false, "opp", c(9, 5), PS_STANDING, vec![]);
        // opponent 4 steps away → no offer
        let a0 = legal_activate_player_actions(&game, TeamSide::Home);
        assert!(!has_action(&a0, "zzharg", PlayerActionChoice::ThenIStartedBlastin));
        // within 3 → offered
        if let Some(op) = game.team_away.players.iter().map(|p| p.id.clone()).next() {
            game.field_model.set_player_coordinate(&op, c(8, 5));
        }
        let a1 = legal_activate_player_actions(&game, TeamSide::Home);
        assert!(has_action(&a1, "zzharg", PlayerActionChoice::ThenIStartedBlastin),
            "unused Blastin + opponent within 3 steps must be offered");
        // used skill withdraws it
        if let Some(p) = game.team_home.players.iter_mut().find(|p| p.id == "zzharg") {
            p.used_skills.insert(SkillId::BlastinSolvesEverything);
        }
        let a2 = legal_activate_player_actions(&game, TeamSide::Home);
        assert!(!has_action(&a2, "zzharg", PlayerActionChoice::ThenIStartedBlastin));
    }

    /// Star tier: bb2020's "Then I Started Blastin'!" registers the same canBlastRemotePlayer
    /// property, and Java's offer keys on the property -- so a bb2020 Zzharg gets the action too.
    #[test]
    fn bb2020_then_i_started_blastin_is_offered_by_property() {
        let mut game = make_game(Rules::Bb2020);
        add_player(&mut game, true, "zzharg", c(5, 5), PS_STANDING, vec![SkillId::ThenIStartedBlastin]);
        add_player(&mut game, false, "opp", c(8, 5), PS_STANDING, vec![]);
        let a = legal_activate_player_actions(&game, TeamSide::Home);
        assert!(has_action(&a, "zzharg", PlayerActionChoice::ThenIStartedBlastin), "{a:?}");
    }

    /// §11: All You Can Eat is offered under the CLIENT's rule
    /// (LogicModule.isAllYouCanEatAvailable): Throw Bomb available + REGULAR turn mode +
    /// unused canUseThrowBombActionTwice.
    #[test]
    fn all_you_can_eat_offered_only_with_bombardier_and_unused_skill() {
        let mut game = make_game(Rules::Bb2025);
        game.set_turn_mode(ffb_model::enums::TurnMode::Regular);
        add_player(&mut game, true, "cindy", c(5, 5), PS_STANDING,
            vec![SkillId::Bombardier, SkillId::AllYouCanEat]);
        add_player(&mut game, false, "opp", c(15, 5), PS_STANDING, vec![]);
        let a0 = legal_activate_player_actions(&game, TeamSide::Home);
        assert!(has_action(&a0, "cindy", PlayerActionChoice::ThrowBomb));
        assert!(has_action(&a0, "cindy", PlayerActionChoice::AllYouCanEat),
            "Bombardier + unused All You Can Eat in REGULAR mode must be offered");
        // used skill withdraws only the AYCE offer
        if let Some(p) = game.team_home.players.iter_mut().find(|p| p.id == "cindy") {
            p.used_skills.insert(SkillId::AllYouCanEat);
        }
        let a1 = legal_activate_player_actions(&game, TeamSide::Home);
        assert!(has_action(&a1, "cindy", PlayerActionChoice::ThrowBomb));
        assert!(!has_action(&a1, "cindy", PlayerActionChoice::AllYouCanEat));
        // a thrown bomb (bombUsed, set by bb2020/25 StepInitBomb) withdraws both;
        // the pass slot does NOT (Java offers THROW_BOMB after a pass).
        if let Some(p) = game.team_home.players.iter_mut().find(|p| p.id == "cindy") {
            p.used_skills.clear();
        }
        game.turn_data_home.pass_used = true;
        let a1b = legal_activate_player_actions(&game, TeamSide::Home);
        assert!(has_action(&a1b, "cindy", PlayerActionChoice::ThrowBomb),
            "a used pass slot must NOT withdraw ThrowBomb");
        game.turn_data_home.pass_used = false;
        game.turn_data_home.bomb_used = true;
        let a2 = legal_activate_player_actions(&game, TeamSide::Home);
        assert!(!has_action(&a2, "cindy", PlayerActionChoice::ThrowBomb));
        assert!(!has_action(&a2, "cindy", PlayerActionChoice::AllYouCanEat));
    }

    /// §9: Black Ink is offered under the CLIENT's rule (LogicModule.isBlackInkAvailable):
    /// unused canGazeAutomatically skill + adjacent standing-or-prone NOT-distracted opponent.
    #[test]
    fn black_ink_offered_only_with_adjacent_undistracted_opponent() {
        let mut game = make_game(Rules::Bb2020);
        add_player(&mut game, true, "p1", c(5, 5), PS_STANDING, vec![SkillId::BlackInk]);
        // no adjacent opponent → no offer
        let a0 = legal_activate_player_actions(&game, TeamSide::Home);
        assert!(!has_action(&a0, "p1", PlayerActionChoice::BlackInk));
        add_player(&mut game, false, "o1", c(6, 5), PS_STANDING, vec![]);
        let a1 = legal_activate_player_actions(&game, TeamSide::Home);
        assert!(has_action(&a1, "p1", PlayerActionChoice::BlackInk),
            "unused Black Ink + adjacent standing opponent must be offered");
        // used skill withdraws it
        if let Some(p) = game.team_home.players.iter_mut().find(|p| p.id == "p1") {
            p.used_skills.insert(SkillId::BlackInk);
        }
        let a2 = legal_activate_player_actions(&game, TeamSide::Home);
        assert!(!has_action(&a2, "p1", PlayerActionChoice::BlackInk));
    }

    #[test]
    fn throw_bomb_offered_for_bombardier_skill() {
        let mut game = make_game(Rules::Bb2025);
        add_player(&mut game, true, "p1", c(5, 5), PS_STANDING, vec![SkillId::Bombardier]);
        let actions = legal_activate_player_actions(&game, TeamSide::Home);
        assert!(has_action(&actions, "p1", PlayerActionChoice::ThrowBomb));
    }

    #[test]
    fn throw_team_mate_offered_with_skill_and_adjacent_teammate() {
        let mut game = make_game(Rules::Bb2025);
        add_player(&mut game, true, "p1", c(5, 5), PS_STANDING, vec![SkillId::ThrowTeamMate]);
        add_player(&mut game, true, "p2", c(6, 5), PS_STANDING, vec![]);
        let actions = legal_activate_player_actions(&game, TeamSide::Home);
        assert!(has_action(&actions, "p1", PlayerActionChoice::ThrowTeamMate));
    }

    /// Kick Team-Mate is available in EVERY edition — `skill/mixed/KickTeamMate` is registered for
    /// BB2020 and BB2025, `skill/bb2016/KickTeamMate` for BB2016, and all three TtmMechanics
    /// implement isKtmAvailable. What differs is WHICH once-per-turn slot the kick spends: BB2016
    /// spends the BLITZ, BB2020 and BB2025 use their own ktmUsed flag. This was gated to BB2025
    /// alone, which left the mechanic unreachable in BB2020 even though the BB2020 ogre roster
    /// carries the skill.
    #[test]
    fn kick_team_mate_availability_follows_the_edition() {
        for rules in [Rules::Bb2016, Rules::Bb2020, Rules::Bb2025] {
            let mut game = make_game(rules);
            add_player(&mut game, true, "p1", c(5, 5), PS_STANDING, vec![SkillId::KickTeamMate]);
            add_player(&mut game, true, "p2", c(6, 5), PS_STANDING, vec![]);
            let actions = legal_activate_player_actions(&game, TeamSide::Home);
            assert!(has_action(&actions, "p1", PlayerActionChoice::KickTeamMate),
                "{rules:?}: a fresh turn must offer Kick Team-Mate");

            // BB2016 spends the blitz; BB2020/BB2025 spend ktm_used.
            if rules == Rules::Bb2016 {
                game.turn_data_home.blitz_used = true;
            } else {
                game.turn_data_home.ktm_used = true;
            }
            let actions = legal_activate_player_actions(&game, TeamSide::Home);
            assert!(!has_action(&actions, "p1", PlayerActionChoice::KickTeamMate),
                "{rules:?}: Kick Team-Mate must be gone once its slot is spent");
        }
    }

    #[test]
    fn punt_only_offered_in_bb2025_with_ball_in_play() {
        let mut game = make_game(Rules::Bb2025);
        add_player(&mut game, true, "p1", c(5, 5), PS_STANDING, vec![SkillId::Punt]);
        game.field_model.ball_coordinate = Some(c(5, 5));
        game.field_model.ball_in_play = true;
        let actions = legal_activate_player_actions(&game, TeamSide::Home);
        assert!(has_action(&actions, "p1", PlayerActionChoice::Punt));
    }

    #[test]
    fn secure_the_ball_offered_when_ball_moving_at_coord() {
        let mut game = make_game(Rules::Bb2025);
        add_player(&mut game, true, "p1", c(5, 5), PS_STANDING, vec![]);
        game.field_model.ball_coordinate = Some(c(5, 5));
        game.field_model.ball_in_play = true;
        game.field_model.ball_moving = true;
        let actions = legal_activate_player_actions(&game, TeamSide::Home);
        assert!(has_action(&actions, "p1", PlayerActionChoice::SecureTheBall));
    }

    #[test]
    fn secure_the_ball_omitted_for_unsteady_player() {
        let mut game = make_game(Rules::Bb2025);
        add_player(&mut game, true, "p1", c(5, 5), PS_STANDING, vec![SkillId::Unsteady]);
        game.field_model.ball_coordinate = Some(c(5, 5));
        game.field_model.ball_in_play = true;
        game.field_model.ball_moving = true;
        let actions = legal_activate_player_actions(&game, TeamSide::Home);
        assert!(!has_action(&actions, "p1", PlayerActionChoice::SecureTheBall));
    }

    // ── legal_move_targets / legal_blitz_move_targets ─────────────────────────

    #[test]
    fn legal_move_targets_returns_adjacent_empty_squares() {
        let mut game = make_game(Rules::Bb2025);
        add_player(&mut game, true, "p1", c(5, 5), PS_STANDING, vec![]);
        let targets = legal_move_targets(&game, "p1");
        assert!(targets.contains(&c(6, 5)));
        assert!(!targets.is_empty());
    }

    #[test]
    fn legal_move_targets_excludes_occupied_squares() {
        let mut game = make_game(Rules::Bb2025);
        add_player(&mut game, true, "p1", c(5, 5), PS_STANDING, vec![]);
        add_player(&mut game, false, "op1", c(6, 5), PS_STANDING, vec![]);
        let targets = legal_move_targets(&game, "p1");
        assert!(!targets.contains(&c(6, 5)));
    }

    #[test]
    fn legal_move_targets_empty_when_ma_and_gfi_exhausted() {
        let mut game = make_game(Rules::Bb2025);
        add_player(&mut game, true, "p1", c(5, 5), PS_STANDING, vec![]);
        game.acting_player.current_move = 8; // movement 6 + STANDARD_GFI_SQUARES 2
        let targets = legal_move_targets(&game, "p1");
        assert!(targets.is_empty());
    }

    #[test]
    fn legal_move_targets_unknown_player_returns_empty() {
        let game = make_game(Rules::Bb2025);
        let targets = legal_move_targets(&game, "ghost");
        assert!(targets.is_empty());
    }

    #[test]
    fn legal_blitz_move_targets_includes_zero_move_when_already_adjacent() {
        let mut game = make_game(Rules::Bb2025);
        add_player(&mut game, true, "p1", c(5, 5), PS_STANDING, vec![]);
        add_player(&mut game, false, "op1", c(6, 5), PS_STANDING, vec![]);
        let targets = legal_blitz_move_targets(&game, "p1", "op1");
        assert!(targets.contains(&c(5, 5)));
    }

    #[test]
    fn legal_blitz_move_targets_reachable_and_adjacent_to_defender() {
        let mut game = make_game(Rules::Bb2025);
        add_player(&mut game, true, "p1", c(5, 5), PS_STANDING, vec![]);
        add_player(&mut game, false, "op1", c(8, 5), PS_STANDING, vec![]);
        let targets = legal_blitz_move_targets(&game, "p1", "op1");
        assert!(targets.iter().all(|t| t.is_adjacent(c(8, 5))));
        assert!(!targets.is_empty());
    }

    // ── bfs_path ───────────────────────────────────────────────────────────────

    #[test]
    fn bfs_path_same_square_returns_empty() {
        let mut game = make_game(Rules::Bb2025);
        add_player(&mut game, true, "p1", c(5, 5), PS_STANDING, vec![]);
        assert!(bfs_path(&game, "p1", c(5, 5), c(5, 5)).is_empty());
    }

    #[test]
    fn bfs_path_unreachable_returns_empty() {
        let mut game = make_game(Rules::Bb2025);
        add_player(&mut game, true, "p1", c(5, 5), PS_STANDING, vec![]);
        // Fully surround p1's destination-adjacent square isn't necessary; use an
        // out-of-pitch destination to force unreachability.
        let dest = c(-1, -1);
        assert!(bfs_path(&game, "p1", c(5, 5), dest).is_empty());
    }

    #[test]
    fn bfs_path_finds_short_path() {
        let mut game = make_game(Rules::Bb2025);
        add_player(&mut game, true, "p1", c(5, 5), PS_STANDING, vec![]);
        let path = bfs_path(&game, "p1", c(5, 5), c(7, 5));
        assert_eq!(path.last(), Some(&c(7, 5)));
        assert!(!path.is_empty());
    }

    // ── legal_block_targets / legal_foul_targets / legal_handoff_receivers / legal_pass_receivers ──

    #[test]
    fn legal_block_targets_returns_adjacent_blockable_opponents_sorted() {
        let mut game = make_game(Rules::Bb2025);
        add_player(&mut game, true, "p1", c(5, 5), PS_STANDING, vec![]);
        add_player(&mut game, false, "op_far", c(6, 4), PS_STANDING, vec![]);
        add_player(&mut game, false, "op_near", c(4, 5), PS_STANDING, vec![]);
        let targets = legal_block_targets(&game, "p1", TeamSide::Home);
        assert_eq!(targets, vec!["op_near".to_string(), "op_far".to_string()]);
    }

    #[test]
    fn legal_block_targets_excludes_prone_opponent() {
        let mut game = make_game(Rules::Bb2025);
        add_player(&mut game, true, "p1", c(5, 5), PS_STANDING, vec![]);
        add_player(&mut game, false, "op1", c(6, 5), PS_PRONE, vec![]);
        let targets = legal_block_targets(&game, "p1", TeamSide::Home);
        assert!(targets.is_empty());
    }

    #[test]
    fn legal_foul_targets_returns_adjacent_prone_or_stunned_opponents() {
        let mut game = make_game(Rules::Bb2025);
        add_player(&mut game, true, "p1", c(5, 5), PS_STANDING, vec![]);
        add_player(&mut game, false, "op1", c(6, 5), PS_STUNNED, vec![]);
        let targets = legal_foul_targets(&game, "p1", TeamSide::Home);
        assert_eq!(targets, vec!["op1".to_string()]);
    }

    #[test]
    fn legal_handoff_receivers_returns_adjacent_teammates_sorted() {
        let mut game = make_game(Rules::Bb2025);
        add_player(&mut game, true, "p1", c(5, 5), PS_STANDING, vec![]);
        add_player(&mut game, true, "p2", c(6, 5), PS_STANDING, vec![]);
        add_player(&mut game, true, "p3", c(4, 5), PS_STANDING, vec![]);
        let targets = legal_handoff_receivers(&game, "p1", TeamSide::Home);
        assert_eq!(targets, vec!["p3".to_string(), "p2".to_string()]);
    }

    #[test]
    fn eligible_players_excludes_boxed_standing_player() {
        // A banned/boxed player keeps a Standing-looking base at (-1,-1); ParityRunner's
        // computeEligiblePlayers has an explicit on-pitch guard, and without it Rust's turn-start
        // snapshot was one entry longer, shifting every pick modulo (goblin bb2025 seed 99).
        let mut game = make_game(Rules::Bb2025);
        game.home_playing = true;
        add_player(&mut game, true, "boxed", FieldCoordinate::new(-1, -1), PS_STANDING, vec![]);
        add_player(&mut game, true, "onpitch", FieldCoordinate::new(5, 5), PS_STANDING, vec![]);
        let eligible = eligible_players_for_activation(&game);
        assert!(!eligible.iter().any(|(id, _)| id == "boxed"),
            "an off-pitch (boxed) player must not appear in the activation snapshot");
        assert!(eligible.iter().any(|(id, _)| id == "onpitch"));
    }

    #[test]
    fn legal_pass_receivers_excludes_self_includes_all_onfield_teammates() {
        let mut game = make_game(Rules::Bb2025);
        add_player(&mut game, true, "p1", c(5, 5), PS_STANDING, vec![]);
        add_player(&mut game, true, "p2", c(20, 10), PS_STANDING, vec![]);
        let targets = legal_pass_receivers(&game, "p1", TeamSide::Home);
        assert_eq!(targets, vec!["p2".to_string()]);
    }

    // ── legal_kickoff_targets ──────────────────────────────────────────────────

    #[test]
    fn legal_kickoff_targets_home_kicks_to_away_half() {
        let game = make_game(Rules::Bb2025);
        let targets = legal_kickoff_targets(&game, TeamSide::Home);
        assert!(targets.iter().all(|t| t.x >= 13 && t.x <= 25));
        assert!(!targets.is_empty());
    }

    #[test]
    fn legal_kickoff_targets_away_kicks_to_home_half() {
        let game = make_game(Rules::Bb2025);
        let targets = legal_kickoff_targets(&game, TeamSide::Away);
        assert!(targets.iter().all(|t| t.x >= 0 && t.x <= 12));
        assert!(!targets.is_empty());
    }

    // ── legal_inducement_purchases ─────────────────────────────────────────────

    #[test]
    fn legal_inducement_purchases_includes_empty_subset() {
        let available = vec![("Wizard".to_string(), 150)];
        let subsets = legal_inducement_purchases(&available, 100);
        assert!(subsets.contains(&vec![]));
    }

    #[test]
    fn legal_inducement_purchases_excludes_over_budget_subsets() {
        let available = vec![("Wizard".to_string(), 150), ("Bribe".to_string(), 50)];
        let subsets = legal_inducement_purchases(&available, 50);
        for subset in &subsets {
            let total: i32 = subset.iter().map(|(_, c)| c).sum();
            assert!(total <= 50, "subset {:?} exceeds budget", subset);
        }
        assert!(subsets.contains(&vec![("Bribe".to_string(), 50)]));
        assert!(!subsets.iter().any(|s| s.iter().any(|(n, _)| n == "Wizard")));
    }

    #[test]
    fn legal_inducement_purchases_enumerates_all_affordable_subsets() {
        let available = vec![("A".to_string(), 10), ("B".to_string(), 20)];
        let subsets = legal_inducement_purchases(&available, 30);
        // All 4 subsets (empty, {A}, {B}, {A,B}) are affordable within budget 30.
        assert_eq!(subsets.len(), 4);
    }

    #[test]
    fn legal_inducement_purchases_large_catalog_falls_back_to_greedy() {
        let available: Vec<(String, i32)> = (0..25).map(|i| (format!("item{i}"), 10)).collect();
        let subsets = legal_inducement_purchases(&available, 55);
        // Fallback returns exactly one greedy-affordable subset (cheapest-first; all equal cost
        // here, so up to floor(55/10) = 5 items fit).
        assert_eq!(subsets.len(), 1);
        let total: i32 = subsets[0].iter().map(|(_, c)| c).sum();
        assert!(total <= 55);
        assert_eq!(subsets[0].len(), 5);
    }

    // ── legal_skill_choices ─────────────────────────────────────────────────────

    #[test]
    fn legal_skill_choices_flattens_across_categories() {
        let available = vec![
            (SkillCategory::General, vec![1u16, 2, 3]),
            (SkillCategory::Strength, vec![4, 5]),
        ];
        let ids = legal_skill_choices(&available);
        assert_eq!(ids, vec![1, 2, 3, 4, 5]);
    }

    #[test]
    fn legal_skill_choices_empty_when_no_categories() {
        let available: Vec<(SkillCategory, Vec<u16>)> = vec![];
        assert!(legal_skill_choices(&available).is_empty());
    }

    /// Java gates the PASS action on the PROPERTY, not on a list of skill ids:
    /// `!p.hasSkillProperty(NamedProperties.preventRegularPassAction)`. Rust hardcoded
    /// `!MyBall && !NoBall`, which misses `bb2016/NoHands` and `bb2016/BallAndChain` — both register
    /// the same property. The goblin Fanatic carries both, so a Fanatic standing on the ball got a
    /// 5-action snapshot against the harness's 4 and the shared actionRng modulo picked a different
    /// action (goblin bb2016 seed 19 i=3: Java `[MOVE,BLOCK,BLITZ,HAND_OVER] idx=2 -> BLITZ` vs Rust
    /// `[Move,Block,Blitz,Pass,HandOver] idx=0 -> Move`).
    #[test]
    fn every_prevent_regular_pass_skill_removes_pass_not_just_my_ball_and_no_ball() {
        for skill in [SkillId::MyBall, SkillId::NoBall, SkillId::NoHands, SkillId::BallAndChain] {
            let mut game = make_game(Rules::Bb2016);
            add_player(&mut game, true, "carrier", c(5, 5), PS_STANDING, vec![skill]);
            game.field_model.ball_coordinate = Some(c(5, 5));
            game.field_model.ball_in_play = true;
            let actions = legal_activate_player_actions(&game, TeamSide::Home);
            assert!(!has_action(&actions, "carrier", PlayerActionChoice::Pass),
                "{skill:?} registers preventRegularPassAction, so Pass must not be offered");
        }

        // Control: a plain carrier IS offered Pass.
        let mut g = make_game(Rules::Bb2016);
        add_player(&mut g, true, "plain", c(5, 5), PS_STANDING, vec![]);
        g.field_model.ball_coordinate = Some(c(5, 5));
        g.field_model.ball_in_play = true;
        assert!(has_action(&legal_activate_player_actions(&g, TeamSide::Home), "plain", PlayerActionChoice::Pass),
            "a plain ball-carrier must be offered Pass");
    }

    /// `ParityRunner.computeEligiblePlayers` adds `PlayerAction.GAZE` for any player with
    /// `canGazeDuringMove`, LAST in the list. Rust never offered it, so a Vampire's snapshot was one
    /// action short of the harness's and the shared actionRng modulo picked a different action
    /// (vampire bb2016 seed 1 i=1: Java `[MOVE,BLOCK,BLITZ,GAZE] idx=1 -> BLOCK` vs Rust
    /// `[Move,Block,Blitz] idx=2 -> Blitz`).
    ///
    /// It is BB2016-ONLY: `canGazeDuringMove` is registered by `skill/bb2016/HypnoticGaze` alone,
    /// while Rust's `SkillId::HypnoticGaze.properties()` is edition-agnostic. An ungated check
    /// regressed vampire bb2025 from 0 to 100 fails.
    #[test]
    fn hypnotic_gaze_is_offered_last_and_only_in_bb2016() {
        let build = |rules: Rules| {
            let mut game = make_game(rules);
            add_player(&mut game, true, "vamp", c(5, 5), PS_STANDING, vec![SkillId::HypnoticGaze]);
            legal_activate_player_actions(&game, TeamSide::Home)
        };

        let bb2016 = build(Rules::Bb2016);
        assert!(has_action(&bb2016, "vamp", PlayerActionChoice::HypnoticGaze),
            "bb2016 offers GAZE for a canGazeDuringMove player");
        // ...and LAST, so the two lists line up index-for-index.
        let last = bb2016.iter().rev().find_map(|a| match a {
            Action::ActivatePlayer { player_id, player_action, .. } if player_id == "vamp" => Some(*player_action),
            _ => None,
        });
        assert_eq!(last, Some(PlayerActionChoice::HypnoticGaze), "GAZE must be last in the list");

        for rules in [Rules::Bb2020, Rules::Bb2025] {
            assert!(!has_action(&build(rules), "vamp", PlayerActionChoice::HypnoticGaze),
                "{rules:?} HypnoticGaze does not register canGazeDuringMove, so no GAZE action");
        }
    }
}
