/// 1:1 translation of `com.fumbbl.ffb.server.step.UtilServerSteps` (BB2025).
///
/// Static utility methods used by step implementations.
use ffb_model::model::game::Game;
use ffb_model::enums::{PlayerAction, Rules};
use ffb_model::types::{FieldCoordinate, FieldCoordinateBounds};
use crate::step::framework::StepId;

/// Java `UtilActingPlayer.changeActingPlayer`'s transient-state reset: when the acting player
/// changes (deselect / next activation), every BLOCKED player reverts to STANDING, and every MOVING
/// player except the current acting player and the thrower reverts to STANDING. Call this right after
/// the acting player is cleared/changed. A block DECLARED then CANCELLED before the block roll (e.g. a
/// failed Bone Head / Really Stupid) leaves the defender in the transient BLOCKED state that
/// StepInitBlocking sets before the ACTIVATION — only this reset clears it (human seed 16 i=11: an
/// Ogre's Bone-head-cancelled block left the defender BLOCKED in Rust vs STANDING in Java). A
/// normally-resolved block's defender is already Prone/Standing/Stunned by activation end, so this
/// only touches cancelled-block defenders and stray MOVING states.
pub fn reset_blocked_and_moving_players(game: &mut Game) {
    use ffb_model::enums::{PS_BLOCKED, PS_MOVING, PS_STANDING};
    let acting_id = game.acting_player.player_id.clone();
    let thrower_id = game.thrower_id.clone();
    // 1121 UtilActingPlayer.java:105-109 (n283 351cdeed9): during a pass block on dump-off the
    // player of the interrupted action keeps moving. DUMP_OFF_PASS_BLOCK is set only by the bb2025
    // StepPassBlock under §U1.5 DUMP_OFF_PASS_BLOCK.
    let dump_off_pass_block = game.turn_mode == ffb_model::enums::TurnMode::DumpOffPassBlock;
    let ids: Vec<String> = game.team_home.players.iter()
        .chain(game.team_away.players.iter())
        .map(|p| p.id.clone())
        .collect();
    for id in ids {
        if let Some(ps) = game.field_model.player_state(&id) {
            let base = ps.base();
            let reset = base == PS_BLOCKED
                || (base == PS_MOVING
                    && acting_id.as_deref() != Some(id.as_str())
                    && thrower_id.as_deref() != Some(id.as_str())
                    && !dump_off_pass_block);
            if reset {
                game.field_model.set_player_state(&id, ps.change_base(PS_STANDING));
            }
        }
    }
}

/// Java `validateStepId(IStep, StepId)`.
/// Panics if the step's id does not match `expected_id`.
pub fn validate_step_id(actual_id: StepId, expected_id: StepId) {
    if actual_id != expected_id {
        panic!("Wrong step id. Expected {:?} received {:?}", expected_id, actual_id);
    }
}

/// Java `checkCommandWithActingPlayer(GameState, ICommandWithActingPlayer)`.
/// Returns true if `acting_player_id` matches the current acting player.
pub fn check_command_with_acting_player(game: &Game, acting_player_id: &str) -> bool {
    !acting_player_id.is_empty()
        && game.acting_player.player_id.as_deref() == Some(acting_player_id)
}

/// Java `changePlayerAction(IStep, String, PlayerAction, boolean)`.
/// Updates the acting player in the game state, then recomputes move squares and
/// dice decorations (Java: UtilServerPlayerMove.updateMoveSquares +
/// ServerUtilBlock.updateDiceDecorations). Without the updateMoveSquares call the
/// first square of every move had no MoveSquare data, so StepInitMoving never set
/// actingPlayer.dodging and dodge rolls never fired.

/// Java `UtilActingPlayer.changeActingPlayer`'s OLD-player retire (the `oldState.getBase() ==
/// MOVING` branch): a player leaving the acting slot goes STANDING+INACTIVE if he has acted
/// (with the THROW_BOMB carve-out — a catcher re-throwing a caught bomb is not spending his
/// activation, but a Bombardier whose bomb skill is now used IS), PRONE if he was standing up,
/// STANDING otherwise. Java runs this on EVERY genuine acting-player change; Rust previously ran
/// it only in `change_player_action_to_none`, so a bomber handing the slot to his bomb's catcher
/// was never deactivated (goblin bb2016 seed 2 — surfaced the moment the state hash learned to
/// see the ACTIVE bit). MUST be evaluated BEFORE `set_player` resets the acting struct.
/// Java `UtilActingPlayer.changeActingPlayer`, the `if (!actingPlayer.hasActed())` block that
/// runs when the OLD acting player leaves without having acted:
///
/// ```java
/// enhancementsToRemoveAtEndOfTurn.forEach(e -> fieldModel.removeSkillEnhancements(oldPlayer, e));
/// actingPlayer.getSkillsGrantedBy().forEach((skillName, playerIds) -> playerIds.forEach(pid -> {
///     if (pid == oldPlayer.getId()) player.markUnused(skill, game);   // the GRANTER's mark reverts
///     else fieldModel.removeSkillEnhancements(player, skill.enhancementSourceName());
/// }));
/// ```
///
/// The bb2025 `enhancementsToRemoveAtEndOfTurn` set is exactly {Wisdom of the White Dwarf}. The
/// consequence that bit: a Grombrindal whose activation ends un-acted gets his ONCE_PER_GAME
/// Wisdom mark REVERTED — stock Java re-offers Wisdom every such activation (probed:
/// JAVA_WISDOM_MARK usedAfter=true, next JAVA_WISDOM_OFFER usedProp=false — dwarf bb2025 seed 21
/// k=16: Java offers away3's Wisdom again, Rust had withdrawn it, one candidate short, 15/100
/// gate reds all first-pick-of-turn splits).
fn cleanup_granted_skills_on_deselect(game: &mut Game) {
    if game.acting_player.acted() {
        return;
    }
    let Some(acting_id) = game.acting_player.player_id.clone() else { return };
    // Java: enhancementsToRemoveAtEndOfTurn — bb2025 {WisdomOfTheWhiteDwarf.enhancementSourceName()},
    // bb2020 {getName()}; bb2016 has none (and no Wisdom grants, so its removal is a no-op).
    let rules = game.rules;
    if let Some(p) = game.team_home.player_mut(&acting_id)
        .or_else(|| game.team_away.player_mut(&acting_id))
    {
        p.remove_enhancements(wisdom_enhancement_source(rules));
    }
    let granted: Vec<(ffb_model::enums::SkillId, Vec<String>)> = game
        .acting_player
        .skills_granted_by
        .iter()
        .map(|(k, v)| (*k, v.clone()))
        .collect();
    for (skill, pids) in granted {
        for pid in pids {
            if let Some(p) = game.team_home.player_mut(&pid)
                .or_else(|| game.team_away.player_mut(&pid))
            {
                if pid == acting_id {
                    // Java: player.markUnused(skill, game)
                    p.used_skills.remove(&skill);
                } else {
                    // Java: removeSkillEnhancements(player, skill.enhancementSourceName())
                    p.remove_enhancements(enhancement_source_for(skill, rules));
                }
            }
        }
    }
}

/// Java `wisdomSkill.enhancementSourceName()`: the source key of a Wisdom-granted temporary
/// skill (`FieldModel.addWisdomSkill`); the deselect cleanup must remove by the SAME source.
/// Only the bb2025 class overrides it ("Granted by ..."); bb2020 inherits `getName()`.
pub(crate) fn wisdom_enhancement_source(rules: ffb_model::enums::Rules) -> &'static str {
    match rules {
        ffb_model::enums::Rules::Bb2025 => "Granted by Wisdom of the White Dwarf",
        _ => "Wisdom of the White Dwarf",
    }
}

fn enhancement_source_for(skill: ffb_model::enums::SkillId, rules: ffb_model::enums::Rules) -> &'static str {
    match skill {
        ffb_model::enums::SkillId::WisdomOfTheWhiteDwarf => wisdom_enhancement_source(rules),
        _ => "",
    }
}

fn retire_old_acting_player(game: &mut Game) {
    use ffb_model::enums::{PS_MOVING, PS_PRONE, PS_STANDING};
    let Some(old_id) = game.acting_player.player_id.clone() else { return };
    let Some(state) = game.field_model.player_state(&old_id) else { return };
    if state.base() != PS_MOVING {
        squig_rage_deactivate_undeclared(game, &old_id, state);
        return;
    }
    let was_prone = game.acting_player.old_player_state
        .map(|s| s.base() == PS_PRONE)
        .unwrap_or(false);
    let is_bomb_action = matches!(
        game.acting_player.player_action,
        Some(ffb_model::enums::PlayerAction::ThrowBomb)
            | Some(ffb_model::enums::PlayerAction::HailMaryBomb)
    );
    // Java: `UtilCards.hasUnusedSkillWithProperty(actingPlayer, enableThrowBombAction)` —
    // the ACTING PLAYER's used set, not the team Player's. BombardierBehaviour marks the
    // skill used on the acting player (mark_skill_used writes that set; the Player-level
    // write is gated on track_outside_activation), so reading the Player here kept the
    // bomber ACTIVE after its own bomb (goblin bb2016 seed 21: Java A5:1:i, Rust A5:1:a).
    let bombardier_spent = {
        use ffb_model::model::property::NamedProperties;
        let has_prop = game.player(&old_id)
            .map(|p| p.has_skill_property(NamedProperties::ENABLE_THROW_BOMB_ACTION))
            .unwrap_or(false);
        let acting_used = game.acting_player.used_skills.iter().any(|sk|
            sk.properties_for(game.rules).contains(&NamedProperties::ENABLE_THROW_BOMB_ACTION));
        has_prop && acting_used
    };
    let retire_inactive = game.acting_player.acted() && (!is_bomb_action || bombardier_spent);
    let new_state = if retire_inactive {
        state.change_base(squig_rage_retired_base(game)).change_active(false)
    } else if game.acting_player.standing_up || was_prone {
        state.change_base(PS_PRONE)
    } else {
        state.change_base(PS_STANDING)
    };
    game.field_model.set_player_state(&old_id, new_state);
}

/// Upstream 47f456de4 (§U1.5 SQUIG_RAGE) UtilActingPlayer :44-46: the base a retired acting player
/// who has acted is left with -- PRONE when `GameMechanic.remainsProneWhenDeactivated` (a prone
/// player only activated by the Squig Rage roll), else STANDING (3.2.0).
fn squig_rage_retired_base(game: &Game) -> u32 {
    if game.server_revision.is_on(ffb_model::model::server_revision::sw::SQUIG_RAGE)
        && crate::mechanic::game_mechanic_for(game.rules).remains_prone_when_deactivated(game)
    {
        ffb_model::enums::PS_PRONE
    } else {
        ffb_model::enums::PS_STANDING
    }
}

/// Upstream 47f456de4 (§U1.5 SQUIG_RAGE) UtilActingPlayer :53-56: an old acting player who is not
/// MOVING, has acted and was activated without declaring an action is deactivated.
fn squig_rage_deactivate_undeclared(game: &mut Game, old_id: &str, state: ffb_model::enums::PlayerState) {
    if game.server_revision.is_on(ffb_model::model::server_revision::sw::SQUIG_RAGE)
        && game.acting_player.acted()
        && crate::mechanic::game_mechanic_for(game.rules).is_activation_without_declared_action(game.acting_player.player_action)
    {
        game.field_model.set_player_state(old_id, state.change_active(false));
    }
}

/// Java `UtilServerSteps.changePlayerAction(step, id, action, jumping)`:
///
/// ```java
/// UtilServerGame.changeActingPlayer(step, id, action, jumping);   // -> UtilActingPlayer
/// if (StringTool.isProvided(id)) {
///     UtilServerPlayerMove.updateMoveSquares(...);
///     ServerUtilBlock.updateDiceDecorations(...);
/// }
/// ```
///
/// The inner half is `change_acting_player` below. Callers that mirror a Java site invoking
/// `UtilActingPlayer.changeActingPlayer` DIRECTLY (e.g. `StepSwoop`) must call THAT, not this one.
pub fn change_player_action(game: &mut Game, player_id: &str, action: PlayerAction, jumping: bool) {
    // Java `UtilServerGame.changeActingPlayer` reports the DECLARED action when the acting player
    // changed to a different action TYPE, or the action forces a log:
    //     boolean playerChanged = UtilActingPlayer.changeActingPlayer(game, id, actualAction, jumping);
    //     if (pPlayerAction != null) {
    //         boolean differentAction = (oldPlayerAction == null) || (pPlayerAction.getType() != oldPlayerAction.getType());
    //         if ((playerChanged && differentAction) || pPlayerAction.forceLog()) { addReport(new ReportPlayerAction(id, pPlayerAction)); }
    //     }
    // Rust never wrote it — 216 of Java's ~480 reports per game were missing from the stream
    // (H.50). It belongs HERE, not in `change_acting_player`: that is the port of
    // `UtilActingPlayer.changeActingPlayer`, which StepSwoop and StepTakeRoot call directly and
    // which reports nothing (a `swoop` playerAction report Java never writes).
    let old_player_action = game.acting_player.player_action;
    let player_changed = !player_id.is_empty()
        && game.acting_player.player_id.as_deref() != Some(player_id);
    change_acting_player(game, player_id, action, jumping);
    if !player_id.is_empty() {
        let different_action = old_player_action
            .map(|old| old.action_type() != action.action_type())
            .unwrap_or(true);
        // Upstream 47f456de4 (§U1.5 SQUIG_RAGE) UtilServerGame.changeActingPlayer :87-90: the
        // actual action of a player activated without declaring one is declared later on.
        let declared_after_activation = different_action
            && game.server_revision.is_on(ffb_model::model::server_revision::sw::SQUIG_RAGE)
            && crate::mechanic::game_mechanic_for(game.rules).is_activation_without_declared_action(old_player_action);
        if (player_changed && different_action) || declared_after_activation || action.force_log() {
            // Java UtilServerGame:85-87: CLICK when there was no action before.
            if old_player_action.is_none() {
                game.step_sound = Some(ffb_model::model::SoundId::CLICK);
            }
            game.report_list.add(ffb_model::report::report_player_action::ReportPlayerAction::new(
                player_id.to_owned(),
                action,
            ));
        }
    }
    if !player_id.is_empty() {
        // Java: UtilServerPlayerMove.updateMoveSquares(pStep.getGameState(), actingPlayer.isJumping());
        crate::util::util_server_player_move::UtilServerPlayerMove::update_move_squares(game, jumping);
        // Java: ServerUtilBlock.updateDiceDecorations(pStep.getGameState());
        crate::util::server_util_block::ServerUtilBlock::update_dice_decorations(game);
    }
}

/// Java `UtilActingPlayer.changeActingPlayer(game, id, action, jumping)` — the acting-player
/// swap ALONE, with no move-square / dice-decoration refresh. Retires the outgoing acting player
/// (STANDING + INACTIVE when he has acted), runs the un-acted granted-skill cleanup, installs the
/// new player as MOVING, and resets the transient BLOCKED/MOVING states.
pub fn change_acting_player(game: &mut Game, player_id: &str, action: PlayerAction, jumping: bool) {
    // Java UtilServerGame.changeActingPlayer reports the DECLARED action (before the delegate
    // swap below) when the acting player changed to a different action type, or the action
    // forces a log: `new ReportPlayerAction(pActingPlayerId, pPlayerAction)`. Rust never added
    // that report — 216 of Java's ~480 reports per game were missing from the stream (H.50).
    // Java UtilServerGame.changeActingPlayer: `if (pPlayerAction.getDelegate() != null)
    // actualAction = pPlayerAction.getDelegate();` — a declared ALL_YOU_CAN_EAT is stored as
    // THROW_BOMB, so the pass/bomb dispatch and every downstream site see a plain bomb action.
    let action = action.delegate().unwrap_or(action);
    if !player_id.is_empty() {
        // Java UtilActingPlayer.changeActingPlayer gates the used-skills / blocked-moving resets on
        // `if (changed)` — i.e. only when the acting player actually CHANGES. Capture that before
        // set_player overwrites the id: re-dispatching the SAME player (e.g. a Blitz whose block
        // sub-activation re-invokes changePlayerAction on the blitzer) must NOT reset its per-activation
        // skill usage, or a once-per-activation negatrait like Bloodlust re-rolls (vampire seed 2 i=11:
        // home_03's failed-Bloodlust blitz re-rolled Bloodlust in the block sub-activation → extra dice).
        let changed = game.acting_player.player_id.as_deref() != Some(player_id);
        // the action before this change (upstream UtilActingPlayer :91-105 compares it).
        let previous_action = game.acting_player.player_action;
        // Java UtilActingPlayer.changeActingPlayer: `if (oldPlayer != null && oldPlayer !=
        // newPlayer)` retires the OLD acting player (STANDING+inactive when he has acted, with
        // the THROW_BOMB carve-out) BEFORE the new player takes the slot.
        if changed && game.acting_player.player_id.is_some() {
            retire_old_acting_player(game);
            // Java: the `if (!actingPlayer.hasActed())` granted-skill cleanup runs in the SAME
            // oldPlayer!=newPlayer branch, OUTSIDE the base==MOVING guard.
            cleanup_granted_skills_on_deselect(game);
        }
        // Java UtilActingPlayer.changeActingPlayer: standingUp = (oldState.base == PRONE). A prone
        // player being activated is "standing up" this activation, which lets StepStandUp resolve the
        // stand-up. set_player resets standing_up=false, so set it AFTER, from the pre-activation base.
        let pre_state = game.field_model.player_state(player_id);
        let was_prone = pre_state
            .map(|s| s.base() == ffb_model::enums::PS_PRONE).unwrap_or(false);
        game.acting_player.set_player(player_id.to_owned(), action);
        // Java `ActingPlayer.setPlayerId` (past its same-id early return):
        //   setStrength((player != null) ? player.getStrengthWithModifiers() : 0);
        // The model's `set_player` cannot see player stats, so the copy lives here. Without it a
        // MOVE kept the previous activation's (or 0) strength, and BB2016 Tentacles — the one
        // reader outside a block, `minimumRollTentaclesEscape(tentaclerST, actingPlayer.getStrength())`
        // — needed 11 where Java needs 8 (nurgle bb2016 seed 1, first tentacles roll).
        if changed {
            game.acting_player.strength = game.player(player_id)
                .map(|p| p.strength_with_modifiers())
                .unwrap_or(0);
        }
        // `standingUp` is set ONLY on a genuine player change: Java puts setPlayer /
        // setOldPlayerState / setStandingUp / the MOVING write inside `if (newPlayer != oldPlayer)`
        // and leaves only setPlayerAction / setJumping outside it. Rust set it unconditionally, so a
        // same-player RE-DISPATCH recomputed `was_prone` from the CURRENT state — by then MOVING, not
        // PRONE — and silently cleared the flag mid-activation, skipping the stand-up.
        if changed {
            // Java setStandingUp: setting it true also sets wasProne (read by justStoodUp).
            game.acting_player.set_standing_up(was_prone);
        }
        game.acting_player.set_jumping(jumping);
        // Java UtilActingPlayer.changeActingPlayer: "// show acting player as moving" —
        // fieldModel.setPlayerState(newPlayer, oldState.changeBase(PlayerState.MOVING)).
        // The base stays MOVING for the whole activation (Java's `isStanding()` treats
        // MOVING as standing) and is restored by the NEXT changeActingPlayer / the
        // activation-end changePlayerAction(null). Without it, a pass-block window's
        // mid-activation state snapshot shows the suspended thrower as Standing while
        // Java shows Moving (amazon seed 11 i=106).
        // Upstream d97d0232f/47f456de4/846e1a8c0 (§U1.5 SQUIG_RAGE) UtilActingPlayer :86-105: a
        // player activated without declaring an action keeps the current base until an action is
        // declared; declaring one then shows him MOVING, withdrawing it restores the base he was
        // activated with.
        let squig = game.server_revision.is_on(ffb_model::model::server_revision::sw::SQUIG_RAGE);
        let mechanic = crate::mechanic::game_mechanic_for(game.rules);
        let undeclared = |a: Option<PlayerAction>| squig && mechanic.is_activation_without_declared_action(a);
        if changed {
            if !undeclared(Some(action)) {
                if let Some(pre) = game.field_model.player_state(player_id) {
                    game.field_model.set_player_state(
                        player_id,
                        pre.change_base(ffb_model::enums::PS_MOVING),
                    );
                }
            }
        } else if undeclared(previous_action) && !undeclared(Some(action)) {
            if let Some(current) = game.field_model.player_state(player_id) {
                if current.base() != ffb_model::enums::PS_MOVING {
                    game.field_model.set_player_state(player_id, current.change_base(ffb_model::enums::PS_MOVING));
                }
            }
        } else if !undeclared(previous_action) && undeclared(Some(action)) {
            let current = game.field_model.player_state(player_id);
            if let (Some(current), Some(old)) = (current, game.acting_player.old_player_state) {
                if current.base() == ffb_model::enums::PS_MOVING {
                    game.field_model.set_player_state(player_id, current.change_base(old.base()));
                }
            }
        }
        // Java UtilActingPlayer.changeActingPlayer: actingPlayer.setOldPlayerState(oldState) — the
        // player's pre-activation PlayerState, STICKY (set_player cleared it on a genuine change; a
        // same-player re-dispatch keeps the earlier value). TakeRootBehaviour uses this to only roll
        // Take Root when the Treeman STARTED the activation standing — a prone Treeman blitzing (wood_elf
        // seed 1 i=49) must NOT roll Take Root, but Rust was defaulting old_player_state=None→STANDING
        // and rolling it (twice), shifting the block dice.
        if game.acting_player.old_player_state.is_none() {
            game.acting_player.old_player_state = pre_state;
        }
        // Java clears per-activation skill re-roll usage when the acting player changes (legacy
        // engine.rs StepInitSelecting did `used_skills.clear()`). Rust stores skill-reroll "used"
        // flags on Player.used_skills (util_server_re_roll::use_reroll), so reset the activated
        // player's Regular-usage skills here — a Regular skill (Pass, Sure Hands, Catch, …) re-roll
        // is available again on the player's next activation. SkillUsageType::Regular is precisely
        // the set NOT tracked outside the player's own activation (track_outside_activation == false);
        // OncePer{Turn,Half,Drive,Game} usage skills reset at their own boundaries and stay intact.
        // (Human seed 98 i=124: home_03 used its Pass re-roll at i=92 turn 5; without this reset it
        // stayed marked used through turn 7, so find_skill_reroll_source returned None and the pass
        // fell to a declined TRR offer instead of Java's auto-used Pass re-roll.)
        if changed {
            let rules = game.rules;
            if let Some(p) = game.team_home.player_mut(player_id)
                .or_else(|| game.team_away.player_mut(player_id))
            {
                // Java keeps two used-skill stores: ActingPlayer.usedSkills (per activation, what
                // this reset models) and RosterPlayer.usedSkills (`player.markUsed`, never reset for
                // REGULAR). Rust has one. I'll be back! is REGULAR and marked ONLY on the player
                // (StepEndTurn.getPlayerIds), so it must survive this reset -- otherwise a sent-off
                // secret weapon ignores every ban instead of the first (star tier: Kreek Rustgouger).
                let keep_player_marked = p.used_skills.contains(&ffb_model::enums::SkillId::IllBeBack);
                p.reset_used_skills_in(ffb_model::enums::SkillUsageType::Regular, rules);
                if keep_player_marked {
                    p.used_skills.insert(ffb_model::enums::SkillId::IllBeBack);
                }
            }
        }
        if changed {
            clear_activation_markers(game);
        }
        // Java UtilActingPlayer.changeActingPlayer (`if (changed)` block): resets transient
        // BLOCKED/MOVING states whenever the acting player changes. A block declared then cancelled
        // (e.g. failed Bone Head) leaves the defender BLOCKED until this runs (human seed 16 i=11).
        // Only `if (changed)` (UtilActingPlayer :89-109): a same-player action change - StepInitBlocking's
        // BLITZ_MOVE -> BLITZ, after it set the defender BLOCKED - keeps the defender BLOCKED (FUMBBL
        // replay tape 1897800 cmd 97).
        if changed {
            reset_blocked_and_moving_players(game);
        }
    }
}

/// Java `UtilActingPlayer.changeActingPlayer`, head of the `if (changed)` block:
/// `clearTrackNumbers(); clearDiceDecorations(); clearPushbackSquares(); clearMoveSquares();` --
/// the client-visible markers of the previous activation go when the acting player changes.
fn clear_activation_markers(game: &mut Game) {
    game.field_model.clear_track_numbers();
    game.field_model.clear_dice_decorations();
    game.field_model.pushback_squares.clear();
    game.field_model.clear_move_squares();
}

/// Java `ActingPlayer.markSkillUsed(Skill)`:
///
/// ```java
/// fUsedSkills.add(pSkill);                                   // the ACTING PLAYER's set
/// if (pSkill.getSkillUsageType().isTrackOutsideActivation() && !getPlayer().isUsed(pSkill)) {
///     getPlayer().markUsed(pSkill, getGame());               // the PLAYER's set, only if tracked
/// }
/// ```
///
/// The first line is the one that matters for parity: `fUsedSkills` is a term of Java's derived
/// `hasActed()`, and `hasActed()` is what `changeActingPlayer(null)` reads to decide whether the
/// player leaves his activation `STANDING + inactive` (used up) or merely `STANDING` (free to be
/// picked again). Five step-local `mark_skill_used` copies wrote ONLY to `Player.used_skills`, so a
/// star who spent her activation on a special (Estelle's Baleful Hex, bb2025 amazon seeds 70/97)
/// came out of the deselect still ACTIVE in Rust and inactive in Java -- one bit of state, and the
/// whole game downstream of it. `step_then_i_started_blastin.rs` had already fixed its own copy
/// for the identical reason (chaos_dwarf bb2025 seed 6); the other four had not.
pub fn mark_skill_used(game: &mut Game, player_id: &str, skill_id: ffb_model::enums::SkillId) {
    if game.acting_player.player_id.as_deref() == Some(player_id) {
        game.acting_player.used_skills.insert(skill_id);
    }
    if skill_id.usage_type_for(game.rules).track_outside_activation() {
        if let Some(p) = game.team_home.player_mut(player_id)
            .or_else(|| game.team_away.player_mut(player_id))
        {
            p.used_skills.insert(skill_id);
        }
    }
}

/// Java `ActingPlayer.isSkillUsed(skill)`: the activation's set OR `Player.isUsed`.
pub fn acting_skill_used(game: &Game, player_id: &str, skill_id: ffb_model::enums::SkillId) -> bool {
    (game.acting_player.player_id.as_deref() == Some(player_id)
        && game.acting_player.used_skills.contains(&skill_id))
        || game.player(player_id).map(|p| p.used_skills.contains(&skill_id)).unwrap_or(false)
}

/// Java `UtilCards.getUnusedSkillWithProperty(actingPlayer, property)`: the player's first skill
/// with the property that `ActingPlayer.isSkillUsed` does not report.
pub fn acting_unused_skill_with_property(game: &Game, player_id: &str, property: &str)
    -> Option<ffb_model::enums::SkillId>
{
    let player = game.player(player_id)?;
    player.all_skill_ids()
        .find(|id| id.properties().contains(&property) && !acting_skill_used(game, player_id, *id))
}

/// Java `ActingPlayer.markSkillUnused(skill)`: a no-op unless used; drops it from the activation's
/// set and, for a skill tracked outside the activation, `Player.markUnused`.
pub fn mark_skill_unused(game: &mut Game, player_id: &str, skill_id: ffb_model::enums::SkillId) {
    if !acting_skill_used(game, player_id, skill_id) {
        return;
    }
    if game.acting_player.player_id.as_deref() == Some(player_id) {
        game.acting_player.used_skills.remove(&skill_id);
    }
    if skill_id.usage_type_for(game.rules).track_outside_activation() {
        if let Some(p) = game.player_mut(player_id) {
            p.used_skills.remove(&skill_id);
        }
    }
}

/// Java `AbstractStep.markSkillsTrackedOutsideOfActivationAndRemoveEffects(game)`: every skill of
/// the acting player (temporary ones included) whose usage type is tracked outside the activation
/// AND removes its effects at end of turn, and whose enhancement (source = `getName()`) is active,
/// is marked used on the PLAYER (`Player.markUsed`, only when the acting player has acted) and its
/// enhancement removed. Called by `StepRemoveTargetSelectionState` and `StepEndFeeding`; this is
/// what spends Frenzied Rush / Slashing Nails and takes the granted Frenzy / Claws away again.
pub fn mark_skills_tracked_outside_of_activation_and_remove_effects(game: &mut Game) {
    let Some(pid) = game.acting_player.player_id.clone() else { return };
    let rules = game.rules;
    let has_acted = game.acting_player.acted();
    let Some(player) = game.player_mut(&pid) else { return };
    let skills: Vec<ffb_model::enums::SkillId> = player.all_skill_ids()
        .filter(|s| {
            let usage = s.usage_type_for(rules);
            usage.track_outside_activation()
                && usage.remove_effects_at_end_of_turn()
                && player.has_active_enhancement(s.category_and_name_for(rules).1)
        })
        .collect();
    for skill in skills {
        if has_acted {
            player.used_skills.insert(skill);
        }
        player.remove_enhancements(skill.category_and_name_for(rules).1);
    }
}

/// Java `UtilServerSteps.changePlayerAction(step, null, null, false)` — clear the acting
/// player. Mirrors `UtilActingPlayer.changeActingPlayer(game, null, null, false)`:
/// the OLD acting player (if any) leaves its transient MOVING base — a player who has
/// acted becomes STANDING **and inactive** (this is what retires a finished pass-block
/// mover so `checkNoPlayerActive` sees it used), a standing-up/was-prone player drops
/// back PRONE, anyone else becomes STANDING — then the acting player is reset.
/// (The Java bomb-action exception on the hasActed branch is not modelled: it only
/// matters for Bombardiers keeping their throw after moving.)
pub fn change_player_action_to_none(game: &mut Game) {
    use ffb_model::enums::{PS_MOVING, PS_PRONE, PS_STANDING};
    if let Some(old_id) = game.acting_player.player_id.clone() {
        if let Some(state) = game.field_model.player_state(&old_id) {
            if state.base() == PS_MOVING {
                // Java wasProne(): oldPlayerState base was PRONE.
                let was_prone = game.acting_player.old_player_state
                    .map(|s| s.base() == PS_PRONE)
                    .unwrap_or(false);
                // Java UtilActingPlayer.changeActingPlayer's hasActed branch carries a bomb
                // carve-out: `hasActed && ((!isThrowBomb && !isHailMaryBomb) || (player HAS
                // enableThrowBombAction && it is now USED))`. A player whose action is THROW_BOMB
                // but who does NOT own the Bombardier skill is the bomb-catcher re-throwing a
                // caught bomb — that throw is NOT his activation, so he must stay ACTIVE.
                let is_bomb_action = matches!(
                    game.acting_player.player_action,
                    Some(ffb_model::enums::PlayerAction::ThrowBomb)
                        | Some(ffb_model::enums::PlayerAction::HailMaryBomb)
                );
                // Same acting-player-set carve-out as retire_old_acting_player above.
                let bombardier_spent = {
                    use ffb_model::model::property::NamedProperties;
                    let has_prop = game.player(&old_id)
                        .map(|p| p.has_skill_property(NamedProperties::ENABLE_THROW_BOMB_ACTION))
                        .unwrap_or(false);
                    let acting_used = game.acting_player.used_skills.iter().any(|sk|
                        sk.properties_for(game.rules).contains(&NamedProperties::ENABLE_THROW_BOMB_ACTION));
                    has_prop && acting_used
                };
                let retire_inactive = game.acting_player.acted()
                    && (!is_bomb_action || bombardier_spent);
                let new_state = if retire_inactive {
                    state.change_base(squig_rage_retired_base(game)).change_active(false)
                } else if game.acting_player.standing_up || was_prone {
                    state.change_base(PS_PRONE)
                } else {
                    state.change_base(PS_STANDING)
                };
                game.field_model.set_player_state(&old_id, new_state);
            } else {
                squig_rage_deactivate_undeclared(game, &old_id, state);
            }
        }
        // Java: the `if (!actingPlayer.hasActed())` granted-skill cleanup (unmark the granter,
        // strip the receivers' enhancements) — same placement as the non-null path.
        cleanup_granted_skills_on_deselect(game);
        clear_activation_markers(game);
        // Java UtilActingPlayer.changeActingPlayer `if (changed)` block: reset transient
        // BLOCKED/MOVING states (same as the non-null path in change_player_action).
        reset_blocked_and_moving_players(game);
        // Java UtilActingPlayer.changeActingPlayer:72 `pGame.getActingPlayer().setPlayer(null)`,
        // inside the `oldPlayer != null` branch: ActingPlayer.setPlayerId(null) (ActingPlayer.java:70-103)
        // resets every per-activation field, used skills and skillsGrantedBy included, and sets
        // strength 0. With no old player Java changes nothing (setPlayerId's same-id early return).
        // FINISH_BACKLOG R2.1f: Rust reset a hand-written subset here and kept the deselected
        // player's strength, hasJumped, wasProne and jumpsWithoutModifiers.
        game.acting_player.clear_player_id();
    }
}

/// Java `checkTouchdown(GameState)`.
/// Returns true if there is a touchdown condition: a standing ball carrier is in the enemy
/// end zone and the ball is in play and not moving.
pub fn check_touchdown(game: &Game) -> bool {
    if !game.field_model.ball_in_play || game.field_model.ball_moving {
        return false;
    }
    let ball_pos = match game.field_model.ball_coordinate {
        Some(c) => c,
        None => return false,
    };
    let carrier_id = match game.field_model.player_at(ball_pos) {
        Some(id) => id,
        None => return false,
    };
    let carrier_state = match game.field_model.player_state(carrier_id) {
        Some(s) => s,
        None => return false,
    };
    if carrier_state.is_prone_or_stunned() {
        return false;
    }
    // Java: (ballCarrier != actingPlayer.getPlayer()) || !actingPlayer.isSufferingBloodLust() || !mechanic.allowMovementInEndZone()
    // In BB2020/BB2025 allowMovementInEndZone = false → the blood-lust guard never blocks touchdowns.
    // In BB2016 allowMovementInEndZone = true, so blood-lust could block, but we skip that
    // nuance here (blood-lust + movement in endzone is a rare edge case not relevant to parity).
    let allow_movement_in_endzone = matches!(game.rules, Rules::Bb2016);
    let acting_player_id = game.acting_player.player_id.as_deref();
    let is_acting_player = acting_player_id == Some(carrier_id);
    let suffering_blood_lust = game.acting_player.suffering_blood_lust;
    if is_acting_player && suffering_blood_lust && allow_movement_in_endzone {
        return false;
    }
    let home_has_carrier = game.team_home.players.iter().any(|p| p.id.as_str() == carrier_id);
    let away_has_carrier = game.team_away.players.iter().any(|p| p.id.as_str() == carrier_id);
    (home_has_carrier && FieldCoordinateBounds::ENDZONE_AWAY.is_in_bounds(ball_pos))
        || (away_has_carrier && FieldCoordinateBounds::ENDZONE_HOME.is_in_bounds(ball_pos))
}

/// Java `checkEndOfHalf(GameState)`.
/// Returns true when both teams have completed 8 turns (end of half).
pub fn check_end_of_half(game: &Game) -> bool {
    game.turn_data_home.turn_nr >= 8 && game.turn_data_away.turn_nr >= 8
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use ffb_model::enums::{PlayerAction, Rules, PS_STANDING, PS_PRONE};
    use ffb_model::types::FieldCoordinate;

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025)
    }

    /// Upstream d97d0232f / 47f456de4 / 846e1a8c0 (§U1.5 SQUIG_RAGE) UtilActingPlayer :86-105: a
    /// player activated with SQUIG_RAGE keeps his base; declaring an action shows him MOVING;
    /// withdrawing it restores the base. At the base revision (3.2.0) every activation is MOVING.
    #[test]
    fn squig_rage_activation_keeps_the_base_until_an_action_is_declared() {
        use ffb_model::enums::{PlayerState, PS_MOVING};
        use ffb_model::model::server_revision::ServerRevision;
        let mut game = make_game();
        game.field_model.set_player_coordinate("h1", FieldCoordinate::new(5, 5));
        game.field_model.set_player_state("h1", PlayerState::new(PS_PRONE).change_active(true));
        change_acting_player(&mut game, "h1", PlayerAction::SquigRage, false);
        assert_eq!(game.field_model.player_state("h1").unwrap().base(), PS_PRONE);
        change_acting_player(&mut game, "h1", PlayerAction::Move, false);
        assert_eq!(game.field_model.player_state("h1").unwrap().base(), PS_MOVING);
        change_acting_player(&mut game, "h1", PlayerAction::SquigRage, false);
        assert_eq!(game.field_model.player_state("h1").unwrap().base(), PS_PRONE);

        let mut game = make_game();
        game.server_revision = ServerRevision::base();
        game.field_model.set_player_state("h1", PlayerState::new(PS_STANDING).change_active(true));
        change_acting_player(&mut game, "h1", PlayerAction::SquigRage, false);
        assert_eq!(game.field_model.player_state("h1").unwrap().base(), PS_MOVING);
    }

    /// Upstream 47f456de4 UtilActingPlayer :53-56: a player who acted (rolled) but never declared
    /// an action is deactivated when the next acting player is selected, and keeps his base.
    #[test]
    fn an_undeclared_squig_rage_activation_is_used_up_on_deselect() {
        use ffb_model::enums::{PlayerState, SkillId};
        let mut game = make_game();
        game.field_model.set_player_state("h1", PlayerState::new(PS_STANDING).change_active(true));
        change_acting_player(&mut game, "h1", PlayerAction::SquigRage, false);
        game.acting_player.used_skills.insert(SkillId::SquigRage);
        change_player_action_to_none(&mut game);
        let st = game.field_model.player_state("h1").unwrap();
        assert_eq!(st.base(), PS_STANDING);
        assert!(!st.is_active());
    }

    #[test]
    fn validate_step_id_same_is_ok() {
        validate_step_id(StepId::EndTurn, StepId::EndTurn); // no panic
    }

    #[test]
    #[should_panic(expected = "Wrong step id")]
    fn validate_step_id_mismatch_panics() {
        validate_step_id(StepId::EndTurn, StepId::InitStartGame);
    }

    #[test]
    fn check_command_with_acting_player_matches() {
        let mut game = make_game();
        game.acting_player.set_player("p01".into(), PlayerAction::Move);
        assert!(check_command_with_acting_player(&game, "p01"));
        assert!(!check_command_with_acting_player(&game, "p02"));
        assert!(!check_command_with_acting_player(&game, ""));
    }

    #[test]
    fn seed31_moving_blitzer_that_acted_ends_standing_not_prone() {
        // high_elf seed 31 i=14: a Dragon Prince (Steady Footing) starts its blitz PRONE, stands up,
        // moves, blocks (Both Down/Skull → FALLING), and Steady Footing saves it → MOVING. At end of
        // activation changeActingPlayer restores the MOVING base: Java uses the COMPUTED hasActed()
        // (has_moved||has_blocked||…), so an acted player becomes STANDING. Rust read the STALE stored
        // `has_acted` flag (false here) and, since the player was_prone, dropped it back to PRONE →
        // divergence vs Java's Standing. This asserts the computed `acted()` path keeps it STANDING.
        use ffb_model::enums::PS_MOVING;
        let mut game = make_game();
        game.acting_player.set_player("home_01".into(), PlayerAction::Blitz);
        game.acting_player.has_moved = true;   // moved during the blitz
        game.acting_player.has_blocked = true; // blocked during the blitz
        game.acting_player.old_player_state = Some(ffb_model::enums::PlayerState::new(PS_PRONE)); // was_prone
        game.field_model.set_player_coordinate("home_01", FieldCoordinate::new(12, 7));
        game.field_model.set_player_state("home_01", ffb_model::enums::PlayerState::new(PS_MOVING));

        change_player_action_to_none(&mut game);

        assert_eq!(
            game.field_model.player_state("home_01").unwrap().base(),
            PS_STANDING,
            "a blitzer that moved+blocked has acted → MOVING must restore to STANDING, not PRONE"
        );
    }

    #[test]
    fn genuine_change_retires_old_acting_player_inactive() {
        // Java UtilActingPlayer.changeActingPlayer retires the OLD acting player on EVERY genuine
        // change — a mover who has acted goes STANDING+INACTIVE the moment another player takes
        // the slot (goblin bb2016 seed 2: the bomber handing the slot to his bomb's catcher was
        // never deactivated; invisible until the state hash carried the ACTIVE bit).
        use ffb_model::enums::{PS_MOVING, PS_STANDING};
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game();
        add_player_to_home(&mut game, "p1", FieldCoordinate::new(5, 5), PS_MOVING);
        add_player_to_home(&mut game, "p2", FieldCoordinate::new(7, 7), PS_STANDING);
        game.acting_player.set_player("p1".into(), PlayerAction::Move);
        game.acting_player.has_moved = true;
        change_player_action(&mut game, "p2", PlayerAction::Move, false);
        let s1 = game.field_model.player_state("p1").unwrap();
        assert_eq!(s1.base(), PS_STANDING);
        assert!(!s1.is_active(), "an acted mover must retire inactive when the slot changes hands");
    }

    fn granted_test_player(id: &str) -> ffb_model::model::player::Player {
        ffb_model::model::player::Player {
            id: id.into(), name: id.into(), nr: 1, position_id: "pos".into(),
            player_type: ffb_model::enums::PlayerType::Regular,
            gender: ffb_model::enums::PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            ..Default::default()
        }
    }

    
    #[test]
    #[test]
    fn deselect_without_acting_reverts_the_granted_skill_marks() {
        // Java UtilActingPlayer.changeActingPlayer `if (!hasActed())`: the granter's used-mark
        // is REVERTED (markUnused) and the receiver's granted enhancement stripped. Stock Java
        // therefore re-offers Wisdom after an un-acted activation (dwarf bb2025 seed 21 k=16).
        use ffb_model::enums::{Rules, SkillId, PlayerAction};
        let mut game = ffb_model::model::game::Game::new(
            crate::step::framework::test_team("home", 2),
            crate::step::framework::test_team("away", 0),
            Rules::Bb2025,
        );
        game.team_home.players.push(granted_test_player("granter"));
        game.team_home.players.push(granted_test_player("target"));
        let granter = "granter".to_string();
        let target = "target".to_string();
        game.acting_player.set_player(granter.clone(), PlayerAction::Move);
        // the wisdom step's writes:
        game.team_home.player_mut("granter").unwrap().used_skills.insert(SkillId::WisdomOfTheWhiteDwarf);
        game.team_home.player_mut("target").unwrap().add_prayer_skill(wisdom_enhancement_source(game.rules), SkillId::Dauntless, None);
        game.acting_player.add_granted_skill(SkillId::WisdomOfTheWhiteDwarf, Some(granter.clone()));
        game.acting_player.add_granted_skill(SkillId::WisdomOfTheWhiteDwarf, Some(target.clone()));
        assert!(!game.acting_player.acted());
        change_player_action_to_none(&mut game);
        assert!(!game.team_home.player("granter").unwrap().used_skills.contains(&SkillId::WisdomOfTheWhiteDwarf),
            "an un-acted granter's ONCE_PER_GAME mark must revert (Java markUnused)");
        assert!(!game.team_home.player("target").unwrap().all_skill_ids().any(|s| s == SkillId::Dauntless),
            "the receiver's granted enhancement must be stripped");
        assert!(game.acting_player.skills_granted_by.is_empty(), "ledger reset with the player");
    }

    #[test]
    fn deselect_after_acting_keeps_the_granted_skill_mark() {
        // Java: the cleanup is gated on !hasActed() — an acted granter keeps the mark.
        use ffb_model::enums::{Rules, SkillId, PlayerAction};
        let mut game = ffb_model::model::game::Game::new(
            crate::step::framework::test_team("home", 2),
            crate::step::framework::test_team("away", 0),
            Rules::Bb2025,
        );
        game.team_home.players.push(granted_test_player("granter"));
        let granter = "granter".to_string();
        game.acting_player.set_player(granter.clone(), PlayerAction::Move);
        game.team_home.player_mut("granter").unwrap().used_skills.insert(SkillId::WisdomOfTheWhiteDwarf);
        game.acting_player.add_granted_skill(SkillId::WisdomOfTheWhiteDwarf, Some(granter.clone()));
        game.acting_player.has_moved = true; // a term of acted()
        assert!(game.acting_player.acted());
        change_player_action_to_none(&mut game);
        assert!(game.team_home.player("granter").unwrap().used_skills.contains(&SkillId::WisdomOfTheWhiteDwarf),
            "an ACTED granter keeps the ONCE_PER_GAME mark");
    }

    #[test]
    fn change_player_action_sets_fields() {
        let mut game = make_game();
        change_player_action(&mut game, "p01", PlayerAction::Blitz, true);
        assert_eq!(game.acting_player.player_id.as_deref(), Some("p01"));
        assert_eq!(game.acting_player.player_action, Some(PlayerAction::Blitz));
        assert!(game.acting_player.jumping);
    }

    /// UtilServerGame.changeActingPlayer:84-87: CLICK only when there was no action before the
    /// reported change; a second, different player with an action already set gets no sound.
    #[test]
    fn change_player_action_clicks_only_from_no_action() {
        let mut game = make_game();
        change_player_action(&mut game, "p01", PlayerAction::Blitz, false);
        assert_eq!(game.step_sound, Some(ffb_model::model::SoundId::CLICK));
        game.step_sound = None;
        change_player_action(&mut game, "p02", PlayerAction::Move, false);
        assert_eq!(game.step_sound, None);
    }

    /// UtilActingPlayer.changeActingPlayer:72 -> ActingPlayer.setPlayerId(null) (ActingPlayer.java:70-103):
    /// deselecting resets strength to 0 and the jump / prone flags; with nobody acting it is a no-op.
    #[test]
    fn deselect_resets_the_whole_acting_player_as_java() {
        let mut game = make_game();
        change_player_action(&mut game, "p01", PlayerAction::Move, false);
        game.acting_player.strength = 3;
        game.acting_player.has_jumped = true;
        game.acting_player.was_prone = true;
        game.acting_player.jumps_without_modifiers = true;
        change_player_action_to_none(&mut game);
        assert!(game.acting_player.player_id.is_none());
        assert_eq!(game.acting_player.strength, 0);
        assert!(!game.acting_player.has_jumped && !game.acting_player.was_prone);
        assert!(!game.acting_player.jumps_without_modifiers);
        // Nobody acting: Java's setPlayerId(null) returns early, nothing changes.
        game.acting_player.strength = 5;
        change_player_action_to_none(&mut game);
        assert_eq!(game.acting_player.strength, 5);
    }

    #[test]
    fn change_player_action_empty_id_is_noop() {
        let mut game = make_game();
        change_player_action(&mut game, "", PlayerAction::Move, false);
        assert!(game.acting_player.player_id.is_none());
    }

    #[test]
    fn reset_blocked_and_moving_players_restores_blocked_and_stray_moving() {
        // Java UtilActingPlayer.changeActingPlayer: BLOCKED → STANDING (always), MOVING → STANDING
        // except the acting player and the thrower. This restores a defender left BLOCKED by a block
        // that was declared then cancelled before the block roll (human seed 16 i=11).
        use ffb_model::enums::{PS_BLOCKED, PS_MOVING, PlayerState, PlayerType, PlayerGender};
        use ffb_model::model::player::Player;
        let mut game = make_game();
        let mk = |id: &str| Player {
            id: id.into(), name: id.into(), nr: 1, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8, ..Default::default()
        };
        for id in ["blk", "mov", "thr", "act"] { game.team_home.players.push(mk(id)); }
        game.field_model.set_player_state("blk", PlayerState::new(PS_BLOCKED));
        game.field_model.set_player_state("mov", PlayerState::new(PS_MOVING));
        game.field_model.set_player_state("thr", PlayerState::new(PS_MOVING));
        game.field_model.set_player_state("act", PlayerState::new(PS_MOVING));
        game.thrower_id = Some("thr".into());
        game.acting_player.set_player("act".into(), PlayerAction::Move);

        reset_blocked_and_moving_players(&mut game);

        assert_eq!(game.field_model.player_state("blk").unwrap().base(), PS_STANDING, "BLOCKED → STANDING");
        assert_eq!(game.field_model.player_state("mov").unwrap().base(), PS_STANDING, "stray MOVING → STANDING");
        assert_eq!(game.field_model.player_state("thr").unwrap().base(), PS_MOVING, "thrower MOVING preserved");
        assert_eq!(game.field_model.player_state("act").unwrap().base(), PS_MOVING, "acting-player MOVING preserved");
    }

    /// 1121 UtilActingPlayer.java:105-109 (n283 351cdeed9, §U1.5 DUMP_OFF_PASS_BLOCK): in
    /// DUMP_OFF_PASS_BLOCK the interrupted player keeps MOVING when a pass blocker is activated;
    /// in PASS_BLOCK (the only pass block mode of 3.2.0) a stray MOVING still goes STANDING.
    #[test]
    fn the_interrupted_player_keeps_moving_in_a_dump_off_pass_block() {
        use ffb_model::enums::{PS_MOVING, PlayerState, TurnMode};
        use ffb_model::model::player::Player;
        for (mode, kept) in [(TurnMode::PassBlock, false), (TurnMode::DumpOffPassBlock, true)] {
            let mut game = make_game();
            game.team_home.players.push(Player { id: "blitzer".into(), name: "b".into(), ..Default::default() });
            game.field_model.set_player_state("blitzer", PlayerState::new(PS_MOVING).change_active(true));
            game.set_turn_mode(mode);
            reset_blocked_and_moving_players(&mut game);
            let base = game.field_model.player_state("blitzer").unwrap().base();
            assert_eq!(base == PS_MOVING, kept, "{mode:?}");
        }
    }

    /// Java UtilActingPlayer.changeActingPlayer resets BLOCKED players only `if (changed)`
    /// (:89-109); the same player switching BLITZ_MOVE -> BLITZ (StepInitBlocking :236-239, after
    /// the defender went BLOCKED) leaves the defender BLOCKED.
    #[test]
    fn a_same_player_action_change_keeps_the_defender_blocked() {
        use ffb_model::enums::{PS_BLOCKED, PlayerState};
        let mut game = make_game();
        game.acting_player.set_player("home_01".into(), PlayerAction::BlitzMove);
        game.field_model.set_player_state("def", PlayerState::new(PS_BLOCKED));
        change_player_action(&mut game, "home_01", PlayerAction::Blitz, false);
        assert_eq!(game.field_model.player_state("def").unwrap().base(), PS_BLOCKED);
    }

    /// Java puts `setPlayer` / `setOldPlayerState` / `setStandingUp` / the MOVING write inside
    /// `if (newPlayer != oldPlayer)` and leaves only `setPlayerAction` / `setJumping` outside it, so
    /// a SAME-player re-dispatch must not touch `standingUp`. Rust set it unconditionally from a
    /// `was_prone` recomputed off the CURRENT state — by then MOVING, never PRONE — which cleared
    /// the flag mid-activation and skipped the stand-up (skaven seed 30 i=29).
    #[test]
    fn a_same_player_redispatch_leaves_standing_up_alone() {
        use ffb_model::enums::{PlayerType, PlayerGender, PlayerState, PS_PRONE, PS_MOVING};
        use ffb_model::model::player::Player;
        let mut game = make_game();
        game.team_home.players.push(Player {
            id: "p1".into(), name: "p1".into(), nr: 1, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8, ..Default::default()
        });
        game.field_model.set_player_state("p1", PlayerState::new(PS_PRONE));

        // Genuine activation of a PRONE player: standing_up is set, the base becomes MOVING.
        change_player_action(&mut game, "p1", PlayerAction::Move, false);
        assert!(game.acting_player.standing_up, "activating a prone player sets standingUp");
        assert_eq!(game.field_model.player_state("p1").unwrap().base(), PS_MOVING);

        // Re-dispatching the SAME player (e.g. a Blitz whose block sub-activation re-invokes this)
        // must leave the flag alone, even though the state now reads MOVING rather than PRONE.
        change_player_action(&mut game, "p1", PlayerAction::Move, false);
        assert!(game.acting_player.standing_up,
            "a same-player re-dispatch must not clear standingUp");
    }

    #[test]
    fn change_player_action_resets_regular_skill_reroll_but_keeps_once_per_game() {
        // Human seed 98 i=124: a Thrower used its Pass (Regular) re-roll on an earlier turn's pass;
        // the "used" flag stayed set, so its next pass fell to a declined TRR offer instead of the
        // auto-used Pass re-roll. Activating the player must clear Regular-usage skills (Pass) while
        // leaving OncePerGame usage intact.
        use ffb_model::enums::{PlayerType, PlayerGender, SkillId};
        use ffb_model::model::player::Player;
        let mut game = make_game();
        let mut p = Player {
            id: "thr".into(), name: "thr".into(), nr: 1, position_id: "thrower".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8, ..Default::default()
        };
        p.used_skills.insert(SkillId::Pass);        // Regular  → should clear on activation
        p.used_skills.insert(SkillId::OldPro);      // OncePerGame → should persist
        game.team_home.players.push(p);

        change_player_action(&mut game, "thr", PlayerAction::Pass, false);

        let after = game.team_home.player("thr").unwrap();
        assert!(!after.used_skills.contains(&SkillId::Pass), "Regular Pass re-roll reset on activation");
        assert!(after.used_skills.contains(&SkillId::OldPro), "OncePerGame usage preserved");
    }

    #[test]
    fn check_end_of_half_false_when_turns_low() {
        let mut game = make_game();
        game.turn_data_home.turn_nr = 7;
        game.turn_data_away.turn_nr = 8;
        assert!(!check_end_of_half(&game));
    }

    #[test]
    fn check_end_of_half_true_when_both_eight() {
        let mut game = make_game();
        game.turn_data_home.turn_nr = 8;
        game.turn_data_away.turn_nr = 8;
        assert!(check_end_of_half(&game));
    }

    #[test]
    fn check_touchdown_false_when_ball_not_in_play() {
        let game = make_game();
        assert!(!check_touchdown(&game));
    }

    #[test]
    fn check_touchdown_false_when_ball_moving() {
        let mut game = make_game();
        game.field_model.ball_in_play = true;
        game.field_model.ball_moving = true;
        assert!(!check_touchdown(&game));
    }

    #[test]
    fn check_touchdown_false_when_no_carrier() {
        let mut game = make_game();
        game.field_model.ball_in_play = true;
        game.field_model.ball_coordinate = Some(FieldCoordinate::new(25, 7));
        assert!(!check_touchdown(&game));
    }

    fn add_player_to_home(game: &mut Game, id: &str, pos: FieldCoordinate, state: u32) {
        use ffb_model::model::player::Player;
        use ffb_model::enums::{PlayerType, PlayerGender, PlayerState};
        game.team_home.players.push(Player {
            id: id.into(),
            name: id.into(),
            nr: 1,
            position_id: "lineman".into(),
            player_type: PlayerType::Regular,
            gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![],
            current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.field_model.set_player_coordinate(id, pos);
        game.field_model.set_player_state(id, PlayerState::new(state));
    }

    #[test]
    fn check_touchdown_home_player_in_away_endzone() {
        let mut game = make_game();
        let ball_pos = FieldCoordinate::new(25, 7);
        game.field_model.ball_in_play = true;
        game.field_model.ball_coordinate = Some(ball_pos);
        add_player_to_home(&mut game, "p01", ball_pos, PS_STANDING);
        assert!(check_touchdown(&game));
    }

    #[test]
    fn check_touchdown_false_when_carrier_prone() {
        let mut game = make_game();
        let ball_pos = FieldCoordinate::new(25, 7);
        game.field_model.ball_in_play = true;
        game.field_model.ball_coordinate = Some(ball_pos);
        add_player_to_home(&mut game, "p01", ball_pos, PS_PRONE);
        assert!(!check_touchdown(&game));
    }

    /// Java `ActingPlayer.setPlayerId` copies `player.getStrengthWithModifiers()` into the acting
    /// player on every genuine change. BB2016 Tentacles reads it for a plain MOVE
    /// (`minimumRollTentaclesEscape(tentaclerST, actingPlayer.getStrength())`).
    #[test]
    fn change_acting_player_copies_the_new_players_strength() {
        let mut game = make_game();
        add_player_to_home(&mut game, "p01", FieldCoordinate::new(5, 5), PS_STANDING);
        add_player_to_home(&mut game, "p02", FieldCoordinate::new(6, 5), PS_STANDING);
        game.team_home.players[1].strength = 5;
        change_acting_player(&mut game, "p01", PlayerAction::Move, false);
        assert_eq!(game.acting_player.strength, 3);
        change_acting_player(&mut game, "p02", PlayerAction::Move, false);
        assert_eq!(game.acting_player.strength, 5);
        // A same-player re-dispatch keeps whatever a block step has set since (Java's early return).
        game.acting_player.strength = 7;
        change_acting_player(&mut game, "p02", PlayerAction::Block, false);
        assert_eq!(game.acting_player.strength, 7);
    }
}

#[cfg(test)]
mod mark_skill_used_tests {
    use super::*;
    use crate::step::framework::test_team;
    use ffb_model::enums::{PlayerAction, Rules, SkillId};

    fn game() -> Game {
        let mut home = test_team("home", 0);
        home.players.push(ffb_model::model::player::Player { id: "h1".into(), nr: 1, ..Default::default() });
        home.players.push(ffb_model::model::player::Player { id: "h2".into(), nr: 2, ..Default::default() });
        Game::new(home, test_team("away", 0), Rules::Bb2025)
    }

    /// Java `ActingPlayer.markSkillUsed`: the skill lands in the ACTING PLAYER's `fUsedSkills`,
    /// which is a term of the derived `hasActed()`.
    #[test]
    fn marking_the_acting_players_skill_makes_it_acted() {
        let mut g = game();
        g.acting_player.set_player("h1".into(), PlayerAction::Move);
        assert!(!g.acting_player.acted());
        mark_skill_used(&mut g, "h1", SkillId::BalefulHex);
        assert!(g.acting_player.used_skills.contains(&SkillId::BalefulHex));
        assert!(g.acting_player.acted(), "hasActed() = ... || !fUsedSkills.isEmpty()");
    }

    /// A skill used by someone who is NOT the acting player (a reactive skill) does not touch the
    /// acting player's set -- Java's `markSkillUsed` is a method of the one ActingPlayer.
    #[test]
    fn marking_a_non_acting_player_leaves_the_acting_player_alone() {
        let mut g = game();
        g.acting_player.set_player("h1".into(), PlayerAction::Move);
        mark_skill_used(&mut g, "h2", SkillId::BalefulHex);
        assert!(g.acting_player.used_skills.is_empty());
        assert!(!g.acting_player.acted());
    }

    /// The Player's own set is written only for usage types tracked outside the activation --
    /// Java: `if (usageType.isTrackOutsideActivation() && !player.isUsed(skill)) player.markUsed`.
    #[test]
    fn the_player_is_marked_only_when_the_usage_type_tracks_outside_the_activation() {
        for skill in [SkillId::BalefulHex, SkillId::Treacherous, SkillId::LookIntoMyEyes,
                      SkillId::CatchOfTheDay] {
            let mut g = game();
            g.acting_player.set_player("h1".into(), PlayerAction::Move);
            mark_skill_used(&mut g, "h1", skill);
            let on_player = g.team_home.player("h1").unwrap().used_skills.contains(&skill);
            assert_eq!(on_player, skill.usage_type_for(g.rules).track_outside_activation(), "{skill:?}");
        }
    }

    /// The edition's usage type decides: Dodge is ONCE_PER_TURN in bb2025 (marked on the Player)
    /// but REGULAR in bb2020 (`skill/mixed/Dodge`, the activation's set only).
    #[test]
    fn the_player_mark_follows_the_editions_usage_type() {
        for (rules, on_player) in [(ffb_model::enums::Rules::Bb2025, true), (ffb_model::enums::Rules::Bb2020, false)] {
            let mut g = game();
            g.rules = rules;
            g.acting_player.set_player("h1".into(), PlayerAction::Move);
            mark_skill_used(&mut g, "h1", SkillId::Dodge);
            assert!(g.acting_player.used_skills.contains(&SkillId::Dodge));
            assert_eq!(g.team_home.player("h1").unwrap().used_skills.contains(&SkillId::Dodge), on_player, "{rules:?}");
        }
    }
}
