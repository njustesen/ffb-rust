//! Falls and injuries: what the engine's `step/util_server_injury.rs` (`handle_injury`,
//! `drop_player_rng`), `injury.rs` (`do_armor_roll`, `do_injury_roll_for_player`,
//! `InjuryResult::apply_to`) and the drop injury types (`InjuryTypeDropGFI`,
//! `InjuryTypeDropDodge`) do, for the outcomes the fast core holds.
//!
//! # A player without skills falls on the pitch (failed rush or dodge, no re-roll)
//!
//! Dice and state changes in the engine's order:
//!
//! 1. `StepGoForIt::fail_gfi` publishes END_TURN true and the steady-footing context "fall of
//!    type DropGFI"; `StepMoveDodge::fail_dodge` publishes the context "fall of type DropDodge
//!    without arm bar" (no END_TURN). Both go to their failure label. No state changes (the
//!    Ball and Chain rush sets `fell_from_rush`).
//! 2. `StepSteadyFooting` (the labelled one that takes the context): the player has no skill
//!    that avoids falling, so `fail()`: INJURY_TYPE is published, go to FALL_DOWN.
//! 3. `StepFallDown` → `handle_injury` (attacker none, defender the acting player, apothecary
//!    mode ATTACKER):
//!    - armour roll: **D6, D6**; broken when the sum is at least the armour value with
//!      modifiers (no armour modifier applies to a plain fall);
//!    - not broken: the injury is PRONE;
//!    - broken, injury roll: **D6, D6**; total up to 7 STUNNED, 8 or 9 KNOCKED OUT, 10 and more
//!      a casualty (Stunty: 7 KNOCKED OUT, 9 BADLY HURT; Thick Skull: 8, or a Stunty 7, STUNNED);
//!    - a casualty, casualty roll: **D16, D6** (the D16 with the casualty modifiers: BADLY HURT
//!      up to 8, SERIOUS INJURY 9-14 with the D6 for its kind, RIP from 15;
//!      `map_casualty_roll_bb2025`);
//!    - KNOCKED OUT or a casualty: the apothecary status is DO_REQUEST when the team has an
//!      apothecary type for the player, else NO_APOTHECARY; the send-to-box turn, half and
//!      reason are noted.
//!    Nothing of the game changes yet. DROP_PLAYER_CONTEXT is published: the result, the
//!    player, mode ATTACKER, eligible for Safe Pair of Hands, `end_turn` (a fall of these types
//!    is a turnover outside a pass block).
//! 4. `StepHandleDropPlayerContext` → `drop_player_rng`:
//!    - the player's state: not rooted, base PRONE, inactive (he is the acting player);
//!    - he carried the ball: DROPPED_BALL_CARRIER;
//!    - the ball is on his square (and the turn mode is not BLITZ): the ball moves,
//!      CATCH_SCATTER_THROW_IN_MODE SCATTER_BALL, and END_TURN when he carried it and is on the
//!      team whose turn it is;
//!    - the move squares are redone (the acting player is down: none);
//!    then END_TURN (the context's `end_turn`) and INJURY_RESULT are published.
//! 5. `StepPlaceBall`: without Safe Pair of Hands DROPPED_BALL_CARRIER none.
//! 6. `StepApothecary` of mode ATTACKER (the DEFENDER one before it has no result): no
//!    regeneration, no apothecary; `InjuryResult::apply_to`: the state becomes the injury when
//!    it is worse than the current one (PRONE over PRONE is not): STUNNED also inactive while
//!    his team plays; KNOCKED OUT and casualties go to their box column (first free row), and
//!    the Leader re-roll, partner and single-use re-roll properties are redone.
//! 7. `StepCatchScatterThrowIn` with SCATTER_BALL: the bounce, **D8** (and whatever the landing
//!    square brings).
//! 8. `StepEndMoving` holds END_TURN: the EndPlayerAction sequence with the end of the turn.
//!
//! # What is held
//!
//! An injury result is seven values: the defender, the apothecary mode, the injury (PRONE,
//! STUNNED, KNOCKED OUT, a casualty, or RESERVE after an apothecary), whether the armour
//! broke, the attacker, whether the apothecary is asked for (DO_REQUEST), and the injury type.
//! They pack into 27 bits ([`Injury`]), so a result travels as a parameter value and rests in
//! two payload words. No side store (in the machine or in `Position`) is used: everything a
//! rule the fast core plays reads of a result fits these bits, a store would have to be
//! filled, emptied and compared at every decision, and `Ctx` is built by a struct literal in
//! every test module. What the engine's result holds beyond this (dice, modifier names, the
//! lasting injury, the send-to-box turn) is report data. A drop-player context is the result
//! plus its five flags ([`DropCtx`], 31 bits; no victim state key is held, and the label is the
//! one its kind names, `kind::context_label`). A steady-footing context is an injury type
//! ([`fall`]) or a drop-player context ([`Sfc`], 31 bits; one of a kind with the third kind
//! bit only without deferred commands, as the breathe fire makes it).
//!
//! The contexts rest in the step that took them only from the publish to that step's own
//! `start`, inside one run between two decisions: in words the engine step's JSON has no
//! field for, cleared before the step goes on. The engine's JSON keys for them
//! (`steadyFootingContext`, `dropPlayerContext`, `injuryType`) stay "must be unset" for the
//! bridge: a decision taken while one is set is a prompt of the fall itself (Steady Footing,
//! an injury modification), and those are unported. The Apothecary step's `injuryResult` is
//! loaded (`FieldKind::Injury`): the step waits with it at the apothecary prompt.
//!
//! A knock-down in a block (`StepDropFallingPlayers`, [`handle_block_modified`]) is the same with
//! `InjuryTypeBlock`: the other player of the block is the injury's attacker, and when he is
//! an opponent his Claws (armour above 8 breaks on 8) or his Mighty Blow (its value on the
//! armour roll the dice did not break, else on the injury roll) count. The defender's context
//! goes to the Steady Footing step of mode DEFENDER, the attacker's (with the drop deferred to
//! that step) to the one of mode ATTACKER.
//!
//! A zapped player (`Scalars::zapped`) has no apothecary type, so his knock-out or casualty
//! asks for none; the bb2025 injury and casualty rolls do not read the zap.
//!
//! Not held, so `None` / `Err` here and `Flow::Unported` at the caller: an injury with an
//! attacker's injury modification skill (Old Pro, ...) or the defender's unused Dwarfen Grit on
//! an armour that broke (`grit_blocks`; a niggling injury adds nothing to bb2025 rolls but the
//! casualty roll), a
//! defender whose properties change the rolls or the fall (Ball and Chain, Lucky Charm, Iron
//! Hard Skin at a foul or marked used, chainsaw, stun-to-KO, the armour and injury modification blockers), and a
//! knock-out while a Leader re-roll or a partner property could change with it.

use crate::acting::Unported;
use crate::board::{is_home_slot, Slot, NO_SLOT, SLOTS, TEAM_SLOTS};
use crate::dice::{Dice, RollKind};
use crate::enums::{ApothecaryMode, ParamKey, SkillId, TurnMode};
use crate::geom::{
    Coord, BH_AWAY_X, BH_HOME_X, KO_AWAY_X, KO_HOME_X, MNG_AWAY_X, MNG_HOME_X, RIP_AWAY_X, RIP_HOME_X, RSV_AWAY_X, RSV_HOME_X,
    SI_AWAY_X, SI_HOME_X,
};
use crate::machine::Fx;
use crate::moves::{find_tacklezones, update_move_squares};
use crate::props::prop;
use crate::pstate::{BADLY_HURT, HIT_ON_GROUND, KNOCKED_OUT, MISSING, PRONE, RESERVE, RIP, SERIOUS_INJURY, STUNNED, UNKNOWN};
use crate::rules::Ctx;
use crate::select::has_ball;
#[cfg(test)]
use crate::state::stat;
use crate::state::{ind, opt, PlayerData, Position};
use crate::steps::catch_scatter_throw_in::mode as catch_mode;

/// The injury types of a fall, as the value of INJURY_TYPE and inside a steady-footing
/// context. 0 = none.
pub mod fall {
    /// `InjuryTypeDropGFI`.
    pub const GFI: i32 = 1;
    /// `InjuryTypeDropDodge#noArmBar`.
    pub const DODGE: i32 = 2;
    /// `InjuryTypeDropDodgeForSpp` with the arm bar player in slot `s`: `DODGE_FOR_SPP + s`.
    pub const DODGE_FOR_SPP: i32 = 3;

    /// The type of a dodge fall next to the arm bar player in `slot`.
    pub const fn dodge_for_spp(slot: crate::board::Slot) -> i32 {
        DODGE_FOR_SPP + slot as i32
    }

    /// The arm bar player of a [`DODGE_FOR_SPP`] type.
    pub const fn arm_bar_of(t: i32) -> Option<crate::board::Slot> {
        if t >= DODGE_FOR_SPP && t < DODGE_FOR_SPP + crate::board::SLOTS as i32 {
            Some((t - DODGE_FOR_SPP) as crate::board::Slot)
        } else {
            None
        }
    }

    /// `InjuryTypeDropJump` without a diving tackler ("dropLeap"); with the diving tackler in
    /// slot `s` (`InjuryTypeDropJump#dt:<id>`, the defender `StepJump::handle_failure` passes):
    /// `DROP_JUMP + 1 + s`.
    pub const DROP_JUMP: i32 = 128;

    /// The type of a failed jump with the diving tackler `tackler` (`NO_SLOT` for none).
    pub const fn drop_jump(tackler: crate::board::Slot) -> i32 {
        if tackler == crate::board::NO_SLOT {
            DROP_JUMP
        } else {
            DROP_JUMP + 1 + tackler as i32
        }
    }

    /// The diving tackler (`NO_SLOT` for none) of a [`DROP_JUMP`] type.
    pub const fn jump_tackler_of(t: i32) -> Option<crate::board::Slot> {
        if t == DROP_JUMP {
            Some(crate::board::NO_SLOT)
        } else if t > DROP_JUMP && t <= DROP_JUMP + crate::board::SLOTS as i32 {
            Some((t - DROP_JUMP - 1) as crate::board::Slot)
        } else {
            None
        }
    }

    /// `InjuryTypeCrowdPush` of a Ball and Chain player who scattered off the pitch
    /// (`StepMoveBallAndChain`; JSON "crowdpush").
    pub const CROWD_PUSH: i32 = 100;

    /// One of the types above.
    pub const fn is_known(t: i32) -> bool {
        t == GFI || t == DODGE || t == CROWD_PUSH || arm_bar_of(t).is_some() || jump_tackler_of(t).is_some()
    }
}

/// The injury types the fast core makes (`InjuryContext::injury_type_name`), as
/// [`Injury::kind`].
pub mod kind {
    /// `InjuryTypeDropGFI`.
    pub const GFI: u8 = 0;
    /// `InjuryTypeDropDodge`.
    pub const DODGE: u8 = 1;
    /// `InjuryTypeBlock`.
    pub const BLOCK: u8 = 2;
    /// `InjuryTypeFoul`; only with the apothecary mode DEFENDER.
    pub const FOUL: u8 = 3;
    /// `InjuryTypeTTMLanding`; only with the apothecary mode THROWN_PLAYER.
    pub const TTM_LANDING: u8 = 4;
    /// `InjuryTypeTTMHitPlayer`; only with the apothecary mode HIT_PLAYER.
    pub const TTM_HIT_PLAYER: u8 = 5;
    /// `InjuryTypeDropDodgeForSpp` (a dodge fall next to an arm bar player, who is the result's
    /// attacker); only with the apothecary mode ATTACKER.
    pub const DODGE_FOR_SPP: u8 = 6;
    /// `InjuryTypeCrowdPush` (a result without an attacker) and `InjuryTypeCrowdPushForSpp`
    /// (with one: the acting player of a team with the Fan Interaction prayer); with the
    /// apothecary mode CROWD_PUSH, as whose fourth code it packs, or THROWN_PLAYER (a thrown
    /// player who left the pitch, `TtmToCrowdHandler`, no attacker), in which it packs as the
    /// code of [`GFI`] (no GFI fall has that mode), or ATTACKER (the Ball and Chain player's
    /// fall off the pitch, `StepFallDown`, no attacker), in which it packs as the third-bit code
    /// of [`PROJECTILE_VOMIT`] without an attacker (the vomiter's own result has himself).
    pub const CROWD_PUSH: u8 = 7;
    /// `InjuryTypeStab` (an attacker without `grantsSppFromSpecialActionsCas`); the mode
    /// DEFENDER. A result whose armour held has no injury (`pstate::UNKNOWN`). Its drop-player
    /// context goes to the label DEFENDER_DROPPED (`StabBehaviour`).
    pub const STAB: u8 = 8;
    /// `InjuryTypeStabForSpp` (the attacker has `grantsSppFromSpecialActionsCas`); otherwise as
    /// [`STAB`].
    pub const STAB_FOR_SPP: u8 = 9;
    /// `InjuryTypeProjectileVomit`: the mode DEFENDER (the vomit hit the defender; its context
    /// goes to DEFENDER_DROPPED) or ATTACKER (the vomiter hit himself and is the result's
    /// attacker; ATTACKER_DROPPED). A result whose armour held has no injury
    /// (`pstate::UNKNOWN`).
    pub const PROJECTILE_VOMIT: u8 = 10;
    /// `InjuryTypeBreatheFire`: the mode DEFENDER (the fire knocked the defender down; its
    /// context goes to DEFENDER_DROPPED) or ATTACKER (the breather's failure, he is the result's
    /// attacker; ATTACKER_DROPPED). Armour that held places the player PRONE. The "for SPP" type
    /// (`InjuryTypeBreatheFireForSpp`, an attacker with `grantsSppFromSpecialActionsCas` in the
    /// mode DEFENDER) rolls alike and is held as this kind (m37 round 8), told apart by that
    /// property alone.
    pub const BREATHE_FIRE: u8 = 11;
    /// `InjuryTypeBombWithModifier` (no attacker); only with the apothecary mode
    /// SPECIAL_EFFECT, as whose fourth code it packs. Armour that held places the player PRONE.
    pub const BOMB: u8 = 12;
    /// `InjuryTypeDropJump` ("dropLeap") without an attacker; only with the apothecary mode
    /// ATTACKER, whose fourth code it shares with [`DODGE_FOR_SPP`] (which always has its arm
    /// bar player as the attacker): the fourth code without an attacker is this kind.
    pub const DROP_JUMP: u8 = 13;
    /// `InjuryTypeFumbledKtmApoKo` ("ktmFumbleApoKoInjury", the failed landing of a fumbled
    /// kick); only with the apothecary mode THROWN_PLAYER, in which it packs as the code of
    /// [`BLOCK`] (no block injury has that mode: a BLOCK in the mode THROWN_PLAYER does not come
    /// back from `unpack` as it went in).
    pub const KTM_FUMBLE: u8 = 14;
    /// `InjuryTypeEatPlayer` ("eatPlayer", the team-mate eaten by an Always Hungry thrower: RIP,
    /// the armour broken, no dice, `can_use_apo` false); only with the apothecary mode
    /// THROWN_PLAYER, in which it packs as the code of [`DODGE`] (no dodge fall has that mode).
    pub const EAT_PLAYER: u8 = 15;
    /// `InjuryTypeChainsaw` ("chainsaw") of a successful chainsaw attack (`StepBlockChainsaw`):
    /// only with the apothecary mode DEFENDER, in which it packs as the code of [`GFI`] (no GFI
    /// fall has that mode). A result whose armour held has no injury (`pstate::UNKNOWN`); its
    /// context goes to DEFENDER_DROPPED. The "for SPP" type is not made.
    pub const CHAINSAW: u8 = 16;
    /// `InjuryTypeFoulChainsaw` ("foulWithChainsaw", `StepFoul` with `usingChainsaw`): only with
    /// the apothecary mode DEFENDER, in which it packs as the code of [`DODGE`] (no dodge fall
    /// has that mode). Otherwise as [`FOUL`].
    pub const FOUL_CHAINSAW: u8 = 17;
    /// `InjuryTypeChainsaw` on the attacker whose chainsaw kicked back in a block
    /// (SELF_INJURY_HAS_ATTACKER: he is the result's attacker): only with the apothecary mode
    /// ATTACKER, in which it packs as the third-bit code of [`STAB`] (no stab has that mode).
    /// No injury when the armour held; its context goes to ATTACKER_DROPPED.
    pub const CHAINSAW_KICKBACK: u8 = 18;
    /// `InjuryTypeChainsaw` on the fouler whose chainsaw kicked back (`StepFoulChainsaw`, no
    /// attacker): only with the apothecary mode ATTACKER, in which it packs as the third-bit
    /// code of [`STAB_FOR_SPP`]. No injury when the armour held; its context goes to
    /// APOTHECARY_ATTACKER.
    pub const CHAINSAW_FOUL_KICKBACK: u8 = 19;
    /// `InjuryTypeBallAndChain` ("ballAndChain", `drop_player_rng` of a player with
    /// `placedProneCausesInjuryRoll`): never an attacker, the armour broken; in the apothecary
    /// mode of the drop. It packs as the code of [`BLOCK`] without an attacker (every block
    /// injury has its other player as the attacker); in THROWN_PLAYER, where that code is
    /// [`KTM_FUMBLE`] (whose kicker may be none), as the third-bit code of [`STAB`] without an
    /// attacker (no stab has that mode). (m37 round 7) The mode THROWN_PLAYER: a Ball and Chain
    /// player named as the thrown player of a team-mate throw (the engine's
    /// `StepInitThrowTeamMate` takes any player id, `canBeThrown` is the client's test).
    pub const BALL_AND_CHAIN: u8 = 20;
    /// `InjuryTypeThrowARockStalling` ("throwARock", the rock thrown at a staller,
    /// `StallingExtension::handle_staller`): no attacker; only with the apothecary mode
    /// HIT_PLAYER, in which it packs as the code of [`GFI`] (no GFI fall has that mode).
    pub const THROW_A_ROCK: u8 = 21;
    /// `InjuryTypeBlockProne` ("blockProne", `StepDropFallingPlayers` on a defender who was
    /// prone before the block: a Ball and Chain that hit him on the ground): the acting player
    /// is the attacker; only with the apothecary mode DEFENDER. It sets the fourth kind bit
    /// ([`EXT`]).
    pub const BLOCK_PRONE: u8 = 22;
    /// `InjuryTypeBlockStunned` ("blockStunned", the same on a defender who was stunned: armour
    /// that held leaves him STUNNED); otherwise as [`BLOCK_PRONE`].
    pub const BLOCK_STUNNED: u8 = 23;
    /// `InjuryTypeBallAndChain` with an attacker (`wrestle_behaviour::drop_both`: the second
    /// injury of a Ball and Chain defender brought down by Wrestle, the acting player its
    /// attacker): only with the apothecary mode DEFENDER; it sets the fourth kind bit ([`EXT`]).
    pub const BALL_AND_CHAIN_HIT: u8 = 24;
    /// `InjuryTypeSabotaged` ("sabotaged", `StepDropFallingPlayers` after a successful Saboteur
    /// roll: the other player of the block falls with an armour roll and an injury roll without
    /// modifiers; the injury roll ignores Stunty): the other player is the result's attacker
    /// (never none). The mode DEFENDER (the defender sabotaged by the attacker; it packs as the
    /// fourth code of the fourth kind bit, [`EXT`]) or ATTACKER (the attacker sabotaged by the
    /// defender; it packs as the code of [`DODGE`] with an attacker, which no dodge fall has).
    pub const SABOTAGED: u8 = 25;
    /// `InjuryTypeSaboteur` ("saboteur", the Saboteur player himself after his successful roll:
    /// KNOCKED_OUT with the armour broken, no dice, `can_use_apo` false so nothing is
    /// requested): the other player of the block is the result's attacker. The mode DEFENDER or
    /// ATTACKER; it packs with both the third and the fourth kind bit (bits 25 and 26) and the
    /// code 0. Its contexts go out as DROP_PLAYER_CONTEXT, never in a steady-footing context.
    pub const SABOTEUR: u8 = 26;
    /// `InjuryTypeKegHit` ("kegHit", the keg of `StepThrowKeg::hit_player`): never an attacker,
    /// only with the apothecary mode DEFENDER; every flag of the base type (an apothecary may
    /// be used, a knock-out healed into a stun, no SPP). Armour that held places the player
    /// PRONE. It packs as the fourth code of the fourth kind bit without an attacker (that code
    /// with an attacker is [`SABOTAGED`]).
    pub const KEG_HIT: u8 = 27;
    /// `InjuryTypeFireball` ("fireball", the wizard's fireball, `StepSpecialEffect`): never an
    /// attacker, only with the apothecary mode SPECIAL_EFFECT, in which it packs as the code of
    /// [`GFI`] (no GFI fall has that mode). Armour that held places the player PRONE. It sets no
    /// fourth kind bit, although its number is above [`EXT`]. (30: 28 is fast-core's
    /// BOMB_FOR_SPP, which packs as the special code with an attacker, no clash with this code.)
    pub const FIREBALL: u8 = 30;
    /// `InjuryTypeFoulForSpp` ("foulForSpp", the foul of a team with the Fouling Frenzy prayer,
    /// with or without `usingChainsaw`: one JSON name): mode DEFENDER, always with an attacker.
    /// It packs with both the third and the fourth kind bit and the code 1 (SABOTEUR has those
    /// bits with the code 0).
    pub const FOUL_FOR_SPP: u8 = 29;
    /// `InjuryTypeBombWithModifierForSpp` ("bombForSpp", the bomb of a bombardier with
    /// `grantsSppFromSpecialActionsCas` on a player of the other team): the bombardier is the
    /// result's attacker (never none); only with the apothecary mode SPECIAL_EFFECT, in which it
    /// packs as the fourth code with an attacker (the plain [`BOMB`] has none).
    pub const BOMB_FOR_SPP: u8 = 28;
    /// `InjuryTypeThenIStartedBlastin` ("startedBlastin", `StepThenIStartedBlastin::hit_player`):
    /// never an attacker, only with the apothecary mode DEFENDER. A result whose armour held has
    /// no injury (`pstate::UNKNOWN`). It packs as the third-bit code of [`STAB`] without an
    /// attacker (every stab has its attacker).
    pub const BLASTIN: u8 = 31;
    /// `InjuryTypeStab(true, true)` of `StepTreacherous` (the stab of a team-mate with the
    /// ball): the engine's injury type is the plain stab ("stab", the acting player the
    /// attacker, the mode DEFENDER), but its drop-player context has no label (and does not ask
    /// for an armour break). The kind lives only in that context, which StepHandleDropPlayerContext
    /// takes in the same run: it publishes the result as a [`STAB`]. It packs with both the third
    /// and the fourth kind bit and the code 3 (code 0 is [`SABOTEUR`], code 1 [`FOUL_FOR_SPP`],
    /// code 2 the inducement's [`THROW_A_ROCK`]); never in a steady-footing context.
    pub const TREACHEROUS: u8 = 32;
    /// `InjuryTypeStab` of the StepStab of the FuriousOutburst sequence (12-26), whose
    /// GOTO_LABEL_ON_SUCCESS is NEXT: the engine's injury type is the plain stab ("stab", the
    /// acting player the attacker, the mode DEFENDER); its drop-player context goes to NEXT. As
    /// [`TREACHEROUS`], the kind lives only in that context, which StepHandleDropPlayerContext
    /// takes in the same run and publishes as a [`STAB`]. It packs with both the third and the
    /// fourth kind bit and the code 2 with an attacker (that code without one is the
    /// inducement's [`THROW_A_ROCK`]); never in a steady-footing context.
    pub const FO_STAB: u8 = 33;
    /// `InjuryTypeTrapDoorFall` ("trapdoorFall", no attacker) and `InjuryTypeTrapDoorFallForSpp`
    /// ("trapdoorFallForSpp", with the acting player as the attacker: a pushed player and a team
    /// with the Fan Interaction prayer), the fall through a trap door (`StepTrapDoor`): only with
    /// the apothecary mode TRAP_DOOR, in which it packs as the code of [`GFI`] (no GFI fall has
    /// that mode). The two types are told apart by the attacker alone, as [`CROWD_PUSH`]. It
    /// sets no fourth kind bit, although its number is above [`EXT`].
    pub const TRAP_DOOR_FALL: u8 = 40;
    /// `InjuryTypeQuickBite` ("quickBite", `StepQuickBite`: the biter is the attacker, the
    /// catcher the defender): only with the apothecary mode QUICK_BITE, in which it packs as the
    /// code of [`GFI`] (no GFI fall has that mode). A result whose armour held has no injury
    /// (`pstate::UNKNOWN`). It sets no fourth kind bit, although its number is above [`EXT`].
    pub const QUICK_BITE: u8 = 41;
    /// `InjuryTypeBitten` ("bitten", `StepInitFeeding`: the feeding player is the attacker, the
    /// victim the defender): only with the apothecary mode FEEDING, in which it packs as the
    /// code of [`GFI`] (no GFI fall has that mode). The armour broken, no armour dice; a
    /// casualty total is BADLY HURT without the casualty dice. It sets no fourth kind bit,
    /// although its number is above [`EXT`].
    pub const BITTEN: u8 = 42;

    /// The kinds from this one on set the fourth kind bit (bit 26 of a packed result); the two
    /// low kind bits are the kind less this.
    pub const EXT: u8 = 22;

    /// The fourth code of the two kind bits stands for the one kind above that goes with the
    /// result's apothecary mode.
    pub(super) const SPECIAL_CODE: i32 = 3;
    /// The kinds from this one on set the third kind bit; the two low bits are the kind less
    /// this.
    pub(super) const HIGH: u8 = 8;
    /// The kinds of the third kind bit.
    pub(super) const HIGH_KINDS: u8 = 4;

    /// A result of this kind leaves its drop-player context's label to the kind and the mode:
    /// the label the context goes to (`DropPlayerContext::label`), `None` for a context without
    /// one.
    pub const fn context_label(k: u8, mode: crate::enums::ApothecaryMode) -> Option<crate::enums::Label> {
        match k {
            STAB | STAB_FOR_SPP => Some(crate::enums::Label::DEFENDER_DROPPED),
            FO_STAB => Some(crate::enums::Label::NEXT),
            PROJECTILE_VOMIT | BREATHE_FIRE if matches!(mode, crate::enums::ApothecaryMode::Attacker) => {
                Some(crate::enums::Label::ATTACKER_DROPPED)
            }
            PROJECTILE_VOMIT | BREATHE_FIRE => Some(crate::enums::Label::DEFENDER_DROPPED),
            CHAINSAW => Some(crate::enums::Label::DEFENDER_DROPPED),
            CHAINSAW_KICKBACK => Some(crate::enums::Label::ATTACKER_DROPPED),
            CHAINSAW_FOUL_KICKBACK => Some(crate::enums::Label::APOTHECARY_ATTACKER),
            _ => None,
        }
    }

    /// A result of this kind can have no injury (`saved_by_armour` leaves none).
    pub const fn may_have_no_injury(k: u8) -> bool {
        matches!(
            k,
            STAB | STAB_FOR_SPP
                | PROJECTILE_VOMIT
                | CHAINSAW
                | CHAINSAW_KICKBACK
                | CHAINSAW_FOUL_KICKBACK
                | BLASTIN
                | TREACHEROUS
                | FO_STAB
                | QUICK_BITE
        )
    }

    /// The kind the fourth code stands for with this mode.
    pub const fn special_of(mode: crate::enums::ApothecaryMode) -> Option<u8> {
        match mode {
            crate::enums::ApothecaryMode::Attacker => Some(DODGE_FOR_SPP),
            crate::enums::ApothecaryMode::Defender => Some(FOUL),
            crate::enums::ApothecaryMode::ThrownPlayer => Some(TTM_LANDING),
            crate::enums::ApothecaryMode::HitPlayer => Some(TTM_HIT_PLAYER),
            crate::enums::ApothecaryMode::CrowdPush => Some(CROWD_PUSH),
            crate::enums::ApothecaryMode::SpecialEffect => Some(BOMB),
            _ => None,
        }
    }
}

/// An injury result the fast core can hold: what the rules read of the engine's `InjuryResult`
/// after `handle_injury`. Not held, because no rule the fast core plays reads it: the armour,
/// injury and casualty dice, the modifier names, the serious injury of the casualty table, the
/// send-to-box turn, half and reason, the sound.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Injury {
    pub defender: Slot,
    pub mode: ApothecaryMode,
    /// `injury_context.injury`: PRONE, STUNNED, KNOCKED_OUT, BADLY_HURT, SERIOUS_INJURY, RIP,
    /// and RESERVE once an apothecary healed the player.
    pub base: u32,
    pub armor_broken: bool,
    /// `injury_context.attacker_id`; `NO_SLOT` for none.
    pub attacker: Slot,
    /// `injury_context.apothecary_status` as `handle_injury` left it: DO_REQUEST (true) or
    /// NO_APOTHECARY.
    pub request: bool,
    /// One of [`kind`].
    pub kind: u8,
}

impl Injury {
    /// A fall without an attacker and without an apothecary to ask, for struct updates.
    pub const FALL: Injury = Injury {
        defender: 0,
        mode: ApothecaryMode::Attacker,
        base: PRONE,
        armor_broken: false,
        attacker: NO_SLOT,
        request: false,
        kind: kind::GFI,
    };

    /// Bit 0 set, the injury (3 bits; 7 is no injury, `pstate::UNKNOWN`), armour
    /// broken, the mode (4 bits), the defender (6 bits), the attacker + 1 (7 bits), the
    /// request, the kind (2 bits: GFI, DODGE, BLOCK, or "the kind of the mode",
    /// `kind::special_of`, BOMB among them; with bit 25 set the kind less `kind::HIGH`; with bit 26
    /// set, and bit 25 clear, the kind less `kind::EXT`): 27 bits. Never 0. A FOUL, BOMB,
    /// TTM_LANDING or TTM_HIT_PLAYER with another mode than its own does not come back from
    /// `unpack` as it went in; in THROWN_PLAYER the codes of GFI, DODGE and BLOCK are CROWD_PUSH,
    /// EAT_PLAYER and KTM_FUMBLE; in DEFENDER the codes of GFI and DODGE are CHAINSAW and
    /// FOUL_CHAINSAW; in HIT_PLAYER the code of GFI is THROW_A_ROCK; in ATTACKER the third-bit codes of STAB and STAB_FOR_SPP are
    /// CHAINSAW_KICKBACK and CHAINSAW_FOUL_KICKBACK.
    pub const fn pack(self) -> i32 {
        let kind_code = if self.kind == kind::SABOTEUR {
            // Bits 25 and 26 together, code 0.
            12
        } else if self.kind == kind::FOUL_FOR_SPP {
            // Bits 25 and 26 together, code 1.
            13
        } else if self.kind == kind::THROW_A_ROCK && matches!(self.mode, ApothecaryMode::Defender) {
            // The rock of the inducement (`StepThrowARock`): bits 25 and 26 together, code 2.
            14
        } else if self.kind == kind::TREACHEROUS {
            // Bits 25 and 26 together, code 3.
            15
        } else if self.kind == kind::FO_STAB {
            // Bits 25 and 26 together, code 2 (with an attacker).
            14
        } else if self.kind == kind::SABOTAGED && matches!(self.mode, ApothecaryMode::Attacker) {
            kind::DODGE as i32
        } else if self.kind == kind::KEG_HIT {
            // SABOTAGED's code, without an attacker.
            (kind::SABOTAGED - kind::EXT) as i32 | 8
        } else if self.kind == kind::BLASTIN {
            // STAB's code, without an attacker.
            (kind::STAB - kind::HIGH) as i32 | 4
        } else if self.kind == kind::FIREBALL || self.kind == kind::TRAP_DOOR_FALL || self.kind == kind::QUICK_BITE || self.kind == kind::BITTEN {
            kind::GFI as i32
        } else if self.kind == kind::BOMB_FOR_SPP {
            // BOMB's code, with an attacker.
            kind::SPECIAL_CODE
        } else if self.kind >= kind::EXT {
            (self.kind - kind::EXT) as i32 | 8
        } else if self.kind == kind::BOMB || self.kind == kind::DROP_JUMP {
            kind::SPECIAL_CODE
        } else if self.kind == kind::BALL_AND_CHAIN && matches!(self.mode, ApothecaryMode::ThrownPlayer) {
            // STAB's third-bit code (no stab has the mode THROWN_PLAYER), without an attacker.
            (kind::STAB - kind::HIGH) as i32 | 4
        } else if self.kind == kind::KTM_FUMBLE || self.kind == kind::BALL_AND_CHAIN {
            kind::BLOCK as i32
        } else if self.kind == kind::EAT_PLAYER {
            kind::DODGE as i32
        } else if self.kind == kind::CROWD_PUSH && matches!(self.mode, ApothecaryMode::ThrownPlayer) {
            kind::GFI as i32
        } else if self.kind == kind::CROWD_PUSH && matches!(self.mode, ApothecaryMode::Attacker) {
            // PROJECTILE_VOMIT's code, without an attacker.
            (kind::PROJECTILE_VOMIT - kind::HIGH) as i32 | 4
        } else if self.kind == kind::CHAINSAW || self.kind == kind::THROW_A_ROCK {
            kind::GFI as i32
        } else if self.kind == kind::FOUL_CHAINSAW {
            kind::DODGE as i32
        } else if self.kind == kind::CHAINSAW_KICKBACK {
            (kind::STAB - kind::HIGH) as i32 | 4
        } else if self.kind == kind::CHAINSAW_FOUL_KICKBACK {
            (kind::STAB_FOR_SPP - kind::HIGH) as i32 | 4
        } else if self.kind >= kind::HIGH {
            (self.kind - kind::HIGH) as i32 | 4
        } else if self.kind > kind::BLOCK {
            kind::SPECIAL_CODE
        } else {
            self.kind as i32
        };
        let o = match self.base {
            STUNNED => 1,
            KNOCKED_OUT => 2,
            BADLY_HURT => 3,
            SERIOUS_INJURY => 4,
            RIP => 5,
            RESERVE => 6,
            UNKNOWN => 7,
            _ => 0,
        };
        let attacker = if self.attacker == NO_SLOT { 0 } else { self.attacker as i32 + 1 };
        1 | o << 1
            | (self.armor_broken as i32) << 4
            | (self.mode as i32) << 5
            | (self.defender as i32 & 0x3f) << 9
            | attacker << 15
            | (self.request as i32) << 22
            | kind_code << 23
    }

    /// The result of a packed value; `None` for 0 ("no result") and for a value [`Injury::pack`]
    /// does not make.
    pub const fn unpack(v: i32) -> Option<Injury> {
        if v & 1 == 0 || v >> 27 != 0 {
            return None;
        }
        let base = match v >> 1 & 7 {
            0 => PRONE,
            1 => STUNNED,
            2 => KNOCKED_OUT,
            3 => BADLY_HURT,
            4 => SERIOUS_INJURY,
            5 => RIP,
            6 => RESERVE,
            _ => UNKNOWN,
        };
        let attacker = v >> 15 & 0x7f;
        if attacker > SLOTS as i32 {
            return None;
        }
        let mode = ApothecaryMode::from_u8((v >> 5 & 15) as u8);
        let kind = if v >> 26 & 1 == 1 && v >> 25 & 1 == 1 {
            // Both: SABOTEUR (code 0), with an attacker, in the mode ATTACKER or DEFENDER;
            // FOUL_FOR_SPP (code 1), with an attacker, in the mode DEFENDER; THROW_A_ROCK (code 2),
            // without one, in the mode DEFENDER; TREACHEROUS (code 3), with an attacker, in the
            // mode DEFENDER.
            if v >> 23 & 3 == 1 && attacker != 0 && matches!(mode, ApothecaryMode::Defender) {
                kind::FOUL_FOR_SPP
            } else if v >> 23 & 3 == 2 && attacker == 0 && matches!(mode, ApothecaryMode::Defender) {
                kind::THROW_A_ROCK
            } else if v >> 23 & 3 == 2 && attacker != 0 && matches!(mode, ApothecaryMode::Defender) {
                // FO_STAB (code 2 with an attacker).
                kind::FO_STAB
            } else if v >> 23 & 3 == 3 && attacker != 0 && matches!(mode, ApothecaryMode::Defender) {
                kind::TREACHEROUS
            } else if v >> 23 & 3 != 0 || attacker == 0 || !matches!(mode, ApothecaryMode::Attacker | ApothecaryMode::Defender) {
                return None;
            } else {
                kind::SABOTEUR
            }
        } else if v >> 26 & 1 == 1 {
            // The fourth kind bit: the kinds from EXT on, only with their mode DEFENDER;
            // the fourth code is SABOTAGED with an attacker, KEG_HIT without one.
            if (v >> 23 & 3) as u8 > kind::SABOTAGED - kind::EXT || !matches!(mode, ApothecaryMode::Defender) {
                return None;
            }
            if (v >> 23 & 3) as u8 + kind::EXT == kind::SABOTAGED && attacker == 0 {
                kind::KEG_HIT
            } else {
                (v >> 23 & 3) as u8 + kind::EXT
            }
        } else if v >> 25 & 1 == 1 {
            if (v >> 23 & 3) as u8 >= kind::HIGH_KINDS {
                return None;
            }
            match ((v >> 23 & 3) as u8 + kind::HIGH, mode) {
                (kind::STAB, ApothecaryMode::Attacker) => kind::CHAINSAW_KICKBACK,
                (kind::STAB_FOR_SPP, ApothecaryMode::Attacker) => kind::CHAINSAW_FOUL_KICKBACK,
                (kind::STAB, ApothecaryMode::Defender) if attacker == 0 => kind::BLASTIN,
                (kind::STAB, ApothecaryMode::ThrownPlayer) if attacker == 0 => kind::BALL_AND_CHAIN,
                (kind::PROJECTILE_VOMIT, ApothecaryMode::Attacker) if attacker == 0 => kind::CROWD_PUSH,
                (k, _) => k,
            }
        } else if v >> 23 & 3 == kind::GFI as i32 && matches!(mode, ApothecaryMode::Defender) {
            kind::CHAINSAW
        } else if v >> 23 & 3 == kind::DODGE as i32 && matches!(mode, ApothecaryMode::Defender) {
            kind::FOUL_CHAINSAW
        } else if v >> 23 & 3 == kind::DODGE as i32 && matches!(mode, ApothecaryMode::Attacker) && attacker != 0 {
            kind::SABOTAGED
        } else if v >> 23 & 3 == kind::SPECIAL_CODE {
            match kind::special_of(mode) {
                Some(kind::DODGE_FOR_SPP) if attacker == 0 => kind::DROP_JUMP,
                Some(kind::BOMB) if attacker != 0 => kind::BOMB_FOR_SPP,
                Some(k) => k,
                None => return None,
            }
        } else if v >> 23 & 3 == kind::BLOCK as i32 && matches!(mode, ApothecaryMode::ThrownPlayer) {
            kind::KTM_FUMBLE
        } else if v >> 23 & 3 == kind::BLOCK as i32 && attacker == 0 {
            kind::BALL_AND_CHAIN
        } else if v >> 23 & 3 == kind::DODGE as i32 && matches!(mode, ApothecaryMode::ThrownPlayer) {
            kind::EAT_PLAYER
        } else if v >> 23 & 3 == kind::GFI as i32 && matches!(mode, ApothecaryMode::ThrownPlayer) {
            kind::CROWD_PUSH
        } else if v >> 23 & 3 == kind::GFI as i32 && matches!(mode, ApothecaryMode::HitPlayer) {
            kind::THROW_A_ROCK
        } else if v >> 23 & 3 == kind::GFI as i32 && matches!(mode, ApothecaryMode::SpecialEffect) {
            kind::FIREBALL
        } else if v >> 23 & 3 == kind::GFI as i32 && matches!(mode, ApothecaryMode::TrapDoor) {
            kind::TRAP_DOOR_FALL
        } else if v >> 23 & 3 == kind::GFI as i32 && matches!(mode, ApothecaryMode::QuickBite) {
            kind::QUICK_BITE
        } else if v >> 23 & 3 == kind::GFI as i32 && matches!(mode, ApothecaryMode::Feeding) {
            kind::BITTEN
        } else {
            (v >> 23 & 3) as u8
        };
        Some(Injury {
            defender: (v >> 9 & 0x3f) as Slot,
            mode,
            base,
            armor_broken: v >> 4 & 1 == 1,
            attacker: if attacker == 0 { NO_SLOT } else { (attacker - 1) as Slot },
            request: v >> 22 & 1 == 1,
            kind,
        })
    }

    /// The packed value as two payload words: the low 16 bits and the rest.
    pub const fn words(self) -> [i16; 2] {
        let v = self.pack();
        [v as u16 as i16, (v >> 16) as i16]
    }

    /// The result of two payload words.
    pub const fn of_words(low: i16, high: i16) -> Option<Injury> {
        if high < 0 {
            return None;
        }
        Injury::unpack(low as u16 as i32 | (high as i32) << 16)
    }

    /// `InjuryContext::is_casualty`.
    pub const fn is_casualty(self) -> bool {
        matches!(self.base, BADLY_HURT | SERIOUS_INJURY | RIP)
    }
}

/// A drop-player context: the injury result (its defender is the context's player, its mode
/// the context's mode) and the flags of the engine's `DropPlayerContext`. No label and no
/// victim state key are held, but the two keys of an Animal Savagery lash out
/// ([`DropCtx::savagery_thrown_keys`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DropCtx {
    pub injury: Injury,
    pub end_turn: bool,
    pub eligible_for_safe_pair_of_hands: bool,
    pub requires_armour_break: bool,
    pub already_dropped: bool,
    pub end_turn_without_knockdown: bool,
}

impl DropCtx {
    const END_TURN: i32 = 1 << 25;
    const ELIGIBLE: i32 = 1 << 26;
    const ARMOUR_BREAK: i32 = 1 << 27;
    const DROPPED: i32 = 1 << 28;
    const WITHOUT_KNOCKDOWN: i32 = 1 << 29;
    /// Bit 25 of the injury (the third kind bit).
    const HIGH_KIND: i32 = 1 << 30;
    /// The injury's low 25 bits.
    const LOW: i32 = 0x1ff_ffff;

    /// The injury's low 25 bits, a flag per bit above, and the injury's bit 25 in bit 30: 31
    /// bits. The injury's bit 0 is always set: a context of a result with the fourth kind bit
    /// (bit 26, `kind::EXT`; those are of the mode DEFENDER) clears it instead. Never 0 and never
    /// negative.
    pub const fn pack(self) -> i32 {
        let i = self.injury.pack();
        let mut v = i & DropCtx::LOW | (i >> 25 & 1) * DropCtx::HIGH_KIND;
        if i >> 26 & 1 == 1 {
            v &= !1;
        }
        if self.end_turn {
            v |= DropCtx::END_TURN;
        }
        if self.eligible_for_safe_pair_of_hands {
            v |= DropCtx::ELIGIBLE;
        }
        if self.requires_armour_break {
            v |= DropCtx::ARMOUR_BREAK;
        }
        if self.already_dropped {
            v |= DropCtx::DROPPED;
        }
        if self.end_turn_without_knockdown {
            v |= DropCtx::WITHOUT_KNOCKDOWN;
        }
        v
    }

    /// (m37 round 10) The victim state keys THROWN_PLAYER_STATE and OLD_DEFENDER_STATE of a lash
    /// out at the thrown player whose action does not go on (`AnimalSavageryBehaviour::lash_out`
    /// with `animalSavageryLashOutEndsActivation` off). A context of the mode ANIMAL_SAVAGERY
    /// never sets `end_turn_without_knockdown` (and is always dropped, so the flag is read
    /// nowhere else): the flag carries them for that mode.
    pub const fn savagery_thrown_keys(self) -> bool {
        matches!(self.injury.mode, ApothecaryMode::AnimalSavagery) && self.end_turn_without_knockdown
    }

    pub const fn unpack(v: i32) -> Option<DropCtx> {
        if v < 0 {
            return None;
        }
        let ext = (v & 1 == 0) as i32;
        let Some(injury) = Injury::unpack(v & DropCtx::LOW | 1 | (v >> 30 & 1) << 25 | ext << 26) else { return None };
        Some(DropCtx {
            injury,
            end_turn: v & DropCtx::END_TURN != 0,
            eligible_for_safe_pair_of_hands: v & DropCtx::ELIGIBLE != 0,
            requires_armour_break: v & DropCtx::ARMOUR_BREAK != 0,
            already_dropped: v & DropCtx::DROPPED != 0,
            end_turn_without_knockdown: v & DropCtx::WITHOUT_KNOCKDOWN != 0,
        })
    }
}

/// A steady-footing context without deferred commands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sfc {
    /// `from_injury_type_name`: one of [`fall`].
    Type(i32),
    /// `from_drop_player`.
    Drop(DropCtx),
    /// `from_drop_player_with_commands` with one deferred `DropPlayerCommand` for the context's
    /// player in the context's mode, eligible for Safe Pair of Hands (the attacker's fall in a
    /// block).
    DropDeferred(DropCtx),
    /// `from_drop_player_with_commands` with one deferred `HitPlayerTurnOverCommand` (a thrown
    /// player landed on a player whose fall ends the turn). Only for a context of the mode
    /// HIT_PLAYER.
    DropTurnOver(DropCtx),
    /// The bomb's context (`StepSpecialEffect`, DWARFEN_GRIT and BOMB_TURNOVER_WHEN_DOWN on):
    /// `DropPlayerContext(injury, player, SPECIAL_EFFECT, false)` already dropped, with one
    /// deferred `DropPlayerFromBombCommand(player, SPECIAL_EFFECT, true, was_active,
    /// suppress_end_turn = false, causes_turnover)`. Only for a BOMB result in the mode
    /// SPECIAL_EFFECT.
    DropFromBomb { injury: Injury, was_active: bool, causes_turnover: bool },
    /// `from_drop_player_with_commands` with the three deferred commands of a lash-out at a
    /// team-mate who holds the ball (`AnimalSavageryBehaviour::lash_out`): `StandingUpCommand`,
    /// `AnimalSavageryCancelActionCommand`, `AnimalSavageryControlCommand`. Only for a context
    /// of the mode ANIMAL_SAVAGERY that ends the turn.
    DropSavageryControl(DropCtx),
}

impl Sfc {
    /// Two bits of kind (1 the type, 2 the drop-player context, 3 the same with the deferred
    /// drop, 0 the same with the deferred turn-over or, in the mode SPECIAL_EFFECT, the bomb's
    /// command or, in the mode ANIMAL_SAVAGERY, the lash-out's three commands) and the value above them (a drop-player context without its bit 0, which is
    /// always set): 31 bits. Never 0 (the modes HIT_PLAYER and SPECIAL_EFFECT are not 0) and
    /// never negative but for a SABOTEUR result, which no steady-footing context holds (-1). The bomb's context is always already dropped and has no other flag of
    /// its own: its `end_turn` bit carries `causes_turnover`, its Safe Pair of Hands bit
    /// `was_active`.
    ///
    /// A drop-player context whose result has the third kind bit (its bit 30) would not fit:
    /// it packs with the kind 0 and without that bit, which the modes ATTACKER and DEFENDER
    /// (the modes of those kinds, and never of the turn-over or the bomb) stand for. Only a
    /// plain `Drop` of such a result is held.
    ///
    /// A plain `Drop` of a result with the fourth kind bit (`kind::EXT`, the mode DEFENDER, the
    /// defender's context of `StepDropFallingPlayers`) packs as the kind 1 with bit 30 set (no
    /// injury type comes near it): the result's bits 1 to 24 above the kind, Safe Pair of Hands
    /// in bit 29. Such a context holds no other flag; one that does packs with bit 28 set, which
    /// `unpack` refuses.
    pub const fn pack(self) -> i32 {
        match self {
            // A SABOTEUR result is never in a steady-footing context: -1, which `unpack` refuses.
            // (A SABOTAGED one of the mode ATTACKER packs as a plain code, the arms below.)
            // Nor a TREACHEROUS one (its context is taken in the same run), nor a FOUL_FOR_SPP one
            // (the fouled player is already down), nor the inducement's rock of the mode DEFENDER
            // (it bypasses Steady Footing).
            _ if matches!(self.drop_context(), Some(d) if d.injury.kind == kind::SABOTEUR
                || d.injury.kind == kind::TREACHEROUS
                || d.injury.kind == kind::FO_STAB
                || d.injury.kind == kind::FOUL_FOR_SPP
                || (d.injury.kind == kind::THROW_A_ROCK && matches!(d.injury.mode, ApothecaryMode::Defender))) => -1,
            // The kinds above EXT that set no fourth kind bit (BLASTIN, FIREBALL, TRAP_DOOR_FALL)
            // pack as their codes say, in the arms below.
            Sfc::Drop(d)
                if d.injury.kind >= kind::EXT
                    && d.injury.kind != kind::SABOTEUR
                    && d.injury.kind != kind::BLASTIN
                    && d.injury.kind != kind::FIREBALL
                    && d.injury.kind != kind::TRAP_DOOR_FALL
                    && d.injury.kind != kind::QUICK_BITE
                    && !(d.injury.kind == kind::SABOTAGED && matches!(d.injury.mode, ApothecaryMode::Attacker)) =>
            {
                let other = d.end_turn || d.requires_armour_break || d.already_dropped || d.end_turn_without_knockdown;
                1 | 1 << 30
                    | (d.eligible_for_safe_pair_of_hands as i32) << 29
                    | (other as i32) << 28
                    | (d.injury.pack() >> 1 & 0xff_ffff) << 2
            }
            Sfc::Type(t) => 1 | t << 2,
            Sfc::Drop(d) if d.pack() & DropCtx::HIGH_KIND != 0 => ((d.pack() & !DropCtx::HIGH_KIND) >> 1) << 2,
            Sfc::Drop(d) => 2 | (d.pack() >> 1) << 2,
            Sfc::DropDeferred(d) => 3 | (d.pack() >> 1) << 2,
            Sfc::DropTurnOver(d) | Sfc::DropSavageryControl(d) => (d.pack() >> 1) << 2,
            Sfc::DropFromBomb { injury, was_active, causes_turnover } => {
                let d = DropCtx {
                    injury,
                    end_turn: causes_turnover,
                    eligible_for_safe_pair_of_hands: was_active,
                    requires_armour_break: false,
                    already_dropped: true,
                    end_turn_without_knockdown: false,
                };
                (d.pack() >> 1) << 2
            }
        }
    }

    /// The drop-player context a steady-footing step hands on (DROP_PLAYER_CONTEXT); `None`
    /// for an injury type.
    pub const fn drop_context(self) -> Option<DropCtx> {
        match self {
            Sfc::Type(_) => None,
            Sfc::Drop(d) | Sfc::DropDeferred(d) | Sfc::DropTurnOver(d) | Sfc::DropSavageryControl(d) => Some(d),
            Sfc::DropFromBomb { injury, .. } => Some(DropCtx {
                injury,
                end_turn: false,
                eligible_for_safe_pair_of_hands: false,
                requires_armour_break: false,
                already_dropped: true,
                end_turn_without_knockdown: false,
            }),
        }
    }

    pub const fn unpack(v: i32) -> Option<Sfc> {
        if v <= 0 {
            return None;
        }
        match v & 3 {
            // A drop-player context of a result with the fourth kind bit (see `pack`).
            1 if v >> 30 & 1 == 1 => {
                if v >> 28 & 1 == 1 {
                    return None;
                }
                match Injury::unpack((v >> 2 & 0xff_ffff) << 1 | 1 | 1 << 26) {
                    Some(injury) => Some(Sfc::Drop(DropCtx {
                        injury,
                        end_turn: false,
                        eligible_for_safe_pair_of_hands: v >> 29 & 1 == 1,
                        requires_armour_break: false,
                        already_dropped: false,
                        end_turn_without_knockdown: false,
                    })),
                    None => None,
                }
            }
            1 if fall::is_known(v >> 2) => Some(Sfc::Type(v >> 2)),
            1 => None,
            // A plain drop-player context of a result with the third kind bit (see `pack`).
            0 if matches!(
                ApothecaryMode::from_u8((((v >> 2) << 1) >> 5 & 15) as u8),
                ApothecaryMode::Attacker | ApothecaryMode::Defender
            ) =>
            {
                match DropCtx::unpack((v >> 2) << 1 | 1 | DropCtx::HIGH_KIND) {
                    Some(d) => Some(Sfc::Drop(d)),
                    None => None,
                }
            }
            code => match DropCtx::unpack((v >> 2) << 1 | 1) {
                Some(d) if code == 2 => Some(Sfc::Drop(d)),
                Some(d) if code == 3 => Some(Sfc::DropDeferred(d)),
                Some(d) if matches!(d.injury.mode, ApothecaryMode::HitPlayer) => Some(Sfc::DropTurnOver(d)),
                Some(d) if matches!(d.injury.mode, ApothecaryMode::AnimalSavagery) && d.end_turn => {
                    Some(Sfc::DropSavageryControl(d))
                }
                Some(d)
                    if matches!(d.injury.mode, ApothecaryMode::SpecialEffect)
                        && matches!(d.injury.kind, kind::BOMB | kind::BOMB_FOR_SPP)
                        && d.already_dropped
                        && !d.requires_armour_break
                        && !d.end_turn_without_knockdown =>
                {
                    Some(Sfc::DropFromBomb {
                        injury: d.injury,
                        was_active: d.eligible_for_safe_pair_of_hands,
                        causes_turnover: d.end_turn,
                    })
                }
                _ => None,
            },
        }
    }

    /// `SteadyFootingContext::get_apothecary_mode`: the mode of the drop-player context;
    /// ATTACKER for an injury type.
    pub const fn mode(self) -> ApothecaryMode {
        match self {
            Sfc::Type(_) => ApothecaryMode::Attacker,
            Sfc::Drop(d) | Sfc::DropDeferred(d) | Sfc::DropTurnOver(d) | Sfc::DropSavageryControl(d) => d.injury.mode,
            Sfc::DropFromBomb { injury, .. } => injury.mode,
        }
    }
}

/// The skills with an `InjuryContextModification` (`injury/modification/mod.rs`
/// `modification_for_skill`).
const MODIFICATION_SKILLS: [SkillId; 14] = [
    SkillId::OldPro,
    SkillId::CrushingBlow,
    SkillId::SavageMauling,
    SkillId::Ram,
    SkillId::DwarfenScourge,
    SkillId::DwarvenScourge,
    SkillId::BrutalBlock,
    SkillId::GhostlyFlames,
    SkillId::MasterAssassin,
    SkillId::Slayer,
    SkillId::ToxinConnoisseur,
    SkillId::KrumpAndSmash,
    SkillId::LoneFouler,
    SkillId::DwarfenGrit,
];

/// The player has a skill with an injury modification that does not apply to the defender,
/// used or not, valid for the injury type or not. (Dwarfen Grit, the one modification that
/// applies to the defender, is not among them: an attacker's is filtered out by
/// `modification_aware_handle_injury`, `.filter(|m| !m.applies_to_defender())`, and a
/// defender's is [`grit_blocks`].)
pub fn has_modification_skill(p: &PlayerData) -> bool {
    let mut i = 0;
    while i < MODIFICATION_SKILLS.len() {
        if MODIFICATION_SKILLS[i] != SkillId::DwarfenGrit && p.has_skill(MODIFICATION_SKILLS[i]) {
            return true;
        }
        i += 1;
    }
    false
}

/// The DWARFEN_GRIT branch of `modification_aware_handle_injury` (bb2025
/// `DwarfenGritModification`: valid for every injury type, applies to the defender, only to an
/// armour that was rolled and broke) after a broken armour: true when the defender's unused
/// Dwarfen Grit would re-roll the armour into a modified context (the coach's choice, which the
/// fast core does not play), or when it cannot be told (`unused_injury_modification` returns the
/// first unused modification skill in skill order: another unused one may come first and be
/// filtered out). The caller, a modification-aware injury type, returns `None` then. Types
/// that are not modification-aware (crowd push, Ball and Chain, fumbled kick) never ask.
pub fn grit_blocks(pos: &Position, slot: Slot) -> bool {
    let p = &pos.players[slot as usize];
    p.has_skill(SkillId::DwarfenGrit) && !pos.used[slot as usize].has(SkillId::DwarfenGrit)
}

/// The Java class names of the injury types (`ModificationAwareInjuryTypeServer::java_class_name`)
/// that the injury modifications list (`InjuryContextModification::valid_types`), a bit each.
/// A type no modification lists (TTMLanding, Sabotaged, BreatheFire, ...) is [`itype::OTHER`]:
/// only Dwarfen Grit (`validForAllInjuryTypes`) is valid for it.
pub mod itype {
    pub const OTHER: u16 = 0;
    pub const BLOCK: u16 = 1 << 0;
    pub const BLOCK_PRONE: u16 = 1 << 1;
    pub const BLOCK_STUNNED: u16 = 1 << 2;
    pub const CHAINSAW: u16 = 1 << 3;
    pub const FOUL: u16 = 1 << 4;
    pub const FOUL_FOR_SPP: u16 = 1 << 5;
    pub const FOUL_WITH_CHAINSAW: u16 = 1 << 6;
    pub const FOUL_FOR_SPP_WITH_CHAINSAW: u16 = 1 << 7;
    pub const STAB: u16 = 1 << 8;
    pub const STAB_FOR_SPP: u16 = 1 << 9;
    pub const PROJECTILE_VOMIT: u16 = 1 << 10;
    /// The four foul types.
    pub const FOULS: u16 = FOUL | FOUL_FOR_SPP | FOUL_WITH_CHAINSAW | FOUL_FOR_SPP_WITH_CHAINSAW;
    /// Every type (Dwarfen Grit).
    pub const ALL: u16 = u16::MAX;
}

/// `modification_for_skill` (bb2025) with each modification's `valid_types`.
const MODIFICATIONS: [(SkillId, u16); 14] = {
    use itype::*;
    [
        (SkillId::OldPro, BLOCK | CHAINSAW | FOULS | BLOCK_PRONE | BLOCK_STUNNED | STAB | PROJECTILE_VOMIT),
        (SkillId::CrushingBlow, BLOCK),
        (SkillId::SavageMauling, BLOCK | BLOCK_STUNNED | BLOCK_PRONE | FOUL | FOUL_FOR_SPP | PROJECTILE_VOMIT | STAB),
        (SkillId::Ram, BLOCK),
        (SkillId::DwarfenScourge, BLOCK),
        (SkillId::DwarvenScourge, BLOCK),
        (SkillId::BrutalBlock, BLOCK),
        (SkillId::GhostlyFlames, CHAINSAW),
        (SkillId::MasterAssassin, STAB),
        (SkillId::Slayer, BLOCK),
        (SkillId::ToxinConnoisseur, STAB | STAB_FOR_SPP),
        (SkillId::KrumpAndSmash, BLOCK),
        (SkillId::LoneFouler, FOULS),
        (SkillId::DwarfenGrit, ALL),
    ]
};

/// `Player.getUnusedInjuryModification(type)` followed by `.filter(!applies_to_defender)`, as
/// `modification_aware_handle_injury` asks it of the injury's attacker: the skill of the
/// player's first unused skill with a modification valid for the type `t` (an [`itype`] bit),
/// `Some(None)` without one or when that first one is Dwarfen Grit. Always `Some` since m37: no
/// bb2025 position or star has two skills with a modification (each is a star's special rule,
/// category 9 or 10, never learnt; `ffb-fast-start/src/data25.rs`), so the skill order that
/// would pick between two is never asked (debug-asserted; the first in table order is taken).
/// The callers' `None` arms are removable.
pub fn unused_modification(pos: &Position, slot: Slot, t: u16) -> Option<Option<SkillId>> {
    if slot as usize >= SLOTS {
        return Some(None);
    }
    let p = &pos.players[slot as usize];
    let used = &pos.used[slot as usize];
    let mut found = None;
    let mut i = 0;
    while i < MODIFICATIONS.len() {
        let (s, valid) = MODIFICATIONS[i];
        if valid & t != 0 && p.has_skill(s) && !used.has(s) {
            debug_assert!(found.is_none(), "two unused injury modification skills");
            if found.is_none() {
                found = Some(s);
            }
        }
        i += 1;
    }
    Some(found.filter(|s| *s != SkillId::DwarfenGrit))
}

/// How many skills with an injury modification the player has (the [`MODIFICATIONS`] table,
/// Dwarfen Grit included): the entry's class-c gate refuses two (`entry::class_c`).
pub fn modification_skills(p: &PlayerData) -> u32 {
    let mut n = 0;
    let mut i = 0;
    while i < MODIFICATIONS.len() {
        n += p.has_skill(MODIFICATIONS[i].0) as u32;
        i += 1;
    }
    n
}

/// Whether the player has a skill with an injury modification valid for one of the types `t`
/// (an [`itype`] mask; the [`MODIFICATIONS`] table, Dwarfen Grit included when `t` holds a type).
pub fn has_modification_for(p: &PlayerData, t: u16) -> bool {
    let mut i = 0;
    while i < MODIFICATIONS.len() {
        let (s, valid) = MODIFICATIONS[i];
        if valid & t != 0 && p.has_skill(s) {
            return true;
        }
        i += 1;
    }
    false
}

/// The acting player has tacklezones (`InjuryContextModification::acting_player_has_tacklezones`).
fn acting_has_tacklezones(pos: &Position) -> bool {
    pos.acting.slot != NO_SLOT && pos.board.state(pos.acting.slot).is_some_and(|s| s.has_tacklezones())
}

/// `SlayerModification::defender_is_big_guy` (bb2025): the player has the keyword "Big Guy"
/// (compared without case). Always `Some` since m37: "Big Guy" in any case is the official
/// keyword (`Keyword::for_name`), which is always held; a keyword that is not held is a custom
/// one, never "Big Guy".
fn is_big_guy(p: &PlayerData) -> Option<bool> {
    Some(p.keywords >> crate::state::keyword::BIG_GUY & 1 == 1)
}

/// The armour roll of an injury as `modification_aware_handle_injury` hands it to the
/// attacker's modification (`modify_armour`): the two dice (none for a Ball & Chain defender,
/// whose armour is broken without a roll), whether it broke, the sum of the armour modifiers on
/// it (`None` when Claws are among them: their recalculation is not held), whether Mighty Blow
/// is among them, and whether the defender ignores the armour modifiers of skills.
#[derive(Clone, Copy)]
pub struct ArmourFacts {
    pub dice: Option<(i32, i32)>,
    pub broken: bool,
    pub modifier: Option<i32>,
    pub mighty_blow: bool,
    pub ignores: bool,
}

/// Whether the attacker's modification `m` may give the injury `t` an alternate context at the
/// armour roll (`modify_armour` returning true): its gates, and, for the modifications that
/// draw no die before they can tell, whether it helps. True also when it cannot be told. The
/// caller refuses then (the coach's choice of `StepHandleDropPlayerContext` is not played).
fn armour_may_fire(pos: &Position, m: SkillId, t: u16, attacker: Slot, defender: Slot, mode: ApothecaryMode, a: ArmourFacts) -> bool {
    // `modify_armour`: nothing against a defender with an unused `ignoresArmourModifiersFromSkills`.
    if a.ignores {
        return false;
    }
    let opponents = is_home_slot(attacker) != is_home_slot(defender);
    let av = pos.av(defender) as i32;
    let tz = acting_has_tacklezones(pos);
    // The recalculation of the armour with one more modifier.
    let breaks_with = |extra: i32| match (a.dice, a.modifier) {
        (Some((d1, d2)), Some(sum)) => Some(d1 + d2 + sum + extra >= av),
        _ => None,
    };
    match m {
        SkillId::OldPro => {
            // `armor_roll.is_none()`: no Old Pro on an armour that was not rolled.
            let Some((d1, d2)) = a.dice else { return false };
            let lash_out = matches!(mode, ApothecaryMode::AnimalSavagery | ApothecaryMode::SquigRage);
            let vomit_or_chainsaw = t & (itype::PROJECTILE_VOMIT | itype::CHAINSAW | itype::FOUL_WITH_CHAINSAW | itype::FOUL_FOR_SPP_WITH_CHAINSAW) != 0;
            let self_inflicted = if attacker == NO_SLOT { vomit_or_chainsaw } else { !opponents && !lash_out };
            let spotted_foul = d1 == d2 && t & itype::FOULS != 0;
            // `has_prerequisite`: Pro available for the attacker, else for the defender.
            let pro = if attacker != NO_SLOT { attacker } else { defender };
            match crate::reroll::pro_available(pos, pro) {
                Some(true) => {}
                Some(false) => return false,
                None => return true,
            }
            if a.broken != self_inflicted && !spotted_foul {
                return false;
            }
            if spotted_foul {
                return true;
            }
            // The lower die made a 6 (the higher a 1 when self-inflicted): can it help?
            let replaced = if (d1 < d2) != self_inflicted { (if self_inflicted { 1 } else { 6 }, d2) } else { (d1, if self_inflicted { 1 } else { 6 }) };
            match a.modifier {
                Some(sum) => (replaced.0 + replaced.1 + sum >= av) != self_inflicted,
                None => true,
            }
        }
        SkillId::CrushingBlow => {
            if !opponents || !tz || (a.broken && !a.mighty_blow) {
                return false;
            }
            // Broken with Mighty Blow: the blow's modifier is taken off and +1 put on.
            if a.broken {
                return true;
            }
            breaks_with(1).unwrap_or(true)
        }
        SkillId::Ram => opponents && tz && !a.broken && breaks_with(1).unwrap_or(true),
        SkillId::DwarfenScourge | SkillId::DwarvenScourge => opponents && tz && !a.broken,
        SkillId::Slayer => {
            opponents && tz && !a.broken && is_big_guy(&pos.players[defender as usize]).unwrap_or(true)
        }
        SkillId::KrumpAndSmash => opponents && !a.broken,
        // The other armour re-rolls (`RerollArmourModification`, Lone Fouler's own gate on
        // top): not decided here.
        SkillId::MasterAssassin => !a.broken,
        // `LoneFoulerModification` at LONE_FOULER_DOUBLE_OR_STALLING (the newest revision): a
        // rolled armour, and then unbroken, a broken double, or a stalling roll the end of the
        // turn would cost a team-mate of the acting player (the assists gate: not decided here).
        SkillId::LoneFouler => match a.dice {
            None => false,
            Some((d1, d2)) => {
                !a.broken
                    || d1 == d2
                    || crate::steps::move_dodge::stalling_roll_at_end_of_turn(pos, pos.acting.slot).unwrap_or(true)
            }
        },
        // No armour modification (`try_armour_roll_modification` false).
        SkillId::BrutalBlock | SkillId::SavageMauling | SkillId::ToxinConnoisseur => false,
        _ => true,
    }
}

/// Whether the attacker's modification `m` may give the injury `t` an alternate context at the
/// injury roll (`modify_injury` returning true), after an armour roll that broke and an injury
/// `base`: its gates (`try_injury_modification`, the teams). True also when it cannot be told.
fn injury_may_fire(pos: &Position, m: SkillId, t: u16, attacker: Slot, defender: Slot, mode: ApothecaryMode, base: u32) -> bool {
    let opponents = attacker == NO_SLOT || is_home_slot(attacker) != is_home_slot(defender);
    let tz = acting_has_tacklezones(pos);
    let casualty = matches!(base, BADLY_HURT | SERIOUS_INJURY | RIP);
    match m {
        SkillId::SavageMauling => {
            let lash_out = matches!(mode, ApothecaryMode::AnimalSavagery | ApothecaryMode::SquigRage);
            // (A foul's spotted-foul clause is not decided here.)
            !casualty || t & itype::FOULS != 0 || (!opponents && !lash_out && tz)
        }
        SkillId::BrutalBlock | SkillId::Ram | SkillId::DwarfenScourge | SkillId::DwarvenScourge => opponents && !casualty && tz,
        SkillId::Slayer => opponents && !casualty && tz && is_big_guy(&pos.players[defender as usize]).unwrap_or(true),
        // No injury modification (`try_injury_modification` false).
        SkillId::OldPro | SkillId::CrushingBlow | SkillId::KrumpAndSmash | SkillId::LoneFouler | SkillId::MasterAssassin => false,
        _ => true,
    }
}

/// `modification_aware_handle_injury` up to the alternate context, for the callers that play
/// the injury natively only when the attacker's modification gives none: `Some(m)` the
/// modification the attacker brings (`None` without one). Always `Some` since m37 (as
/// [`unused_modification`]); the callers' refusing arms are removable.
fn modification_or_refuse(pos: &Position, attacker: Slot, t: u16) -> Option<Option<SkillId>> {
    if attacker == NO_SLOT {
        return Some(None);
    }
    unused_modification(pos, attacker, t)
}

/// A defender whose own skills and properties leave the armour roll, the injury roll and the
/// fall as the rules give them for a player without skills (Stunty and Thick Skull are
/// applied by [`injury_roll`], so they are plain here; Dwarfen Grit is, up to a broken armour:
/// [`grit_blocks`]).
pub fn plain_defender(p: &PlayerData) -> bool {
    plain_but_chainsaw(p) && !p.has_prop(prop::BLOCKS_LIKE_CHAINSAW)
}

/// The defender's Ball & Chain properties, `(placedProneCausesInjuryRoll, convertStunToKO)`,
/// which `handle_injury` applies to every type (the armour broken before a type that places a
/// failed armour prone; STUNNED made KNOCKED_OUT; no apothecary for a knocked-out Ball & Chain
/// player: `evaluated_converting`). `None`: a property no bb2025 player has ([`unfielded_props`]).
fn ball_and_chain_props(p: &PlayerData) -> Option<(bool, bool)> {
    if unfielded_props(p) {
        return None;
    }
    Some((p.has_prop(prop::PLACED_PRONE_CAUSES_INJURY_ROLL), p.has_prop(prop::CONVERT_STUN_TO_K_O)))
}

/// (m37, class c) The defender properties `handle_injury` and the dice interpreter read that no
/// bb2025 player has: `ignoreFirstArmourBreak` (the bb2016 card Lucky Charm; the bb2025 prayers,
/// `PrayerHandlerFactory`, have no such result), `preventArmourModifications` and
/// `preventDamagingInjuryModifications` (bb2016 cards too); no bb2025 skill, roster or star
/// carries them. Debug-asserted; the callers refuse with them.
fn unfielded_props(p: &PlayerData) -> bool {
    let any = p.has_prop(prop::IGNORE_FIRST_ARMOUR_BREAK)
        || p.has_prop(prop::PREVENT_ARMOUR_MODIFICATIONS)
        || p.has_prop(prop::PREVENT_DAMAGING_INJURY_MODIFICATIONS);
    debug_assert!(!any, "a defender property no bb2025 player has");
    any
}

/// [`plain_defender`] but for the chainsaw (`blocksLikeChainsaw`), which the caller applies:
/// its 3 on the armour roll of its own player.
fn plain_but_chainsaw(p: &PlayerData) -> bool {
    !(p.has_prop(prop::PLACED_PRONE_CAUSES_INJURY_ROLL) || p.has_prop(prop::CONVERT_STUN_TO_K_O) || unfielded_props(p))
}

/// The armour modifier of the chainsaw.
const CHAINSAW: i32 = 3;

/// `UtilPlayer::partner_marks_defender(game, defender, ASneakyPair)`: more than one player of the
/// other team next to the defender, with tackle zones, has A Sneaky Pair.
pub fn partner_marks_defender(pos: &Position, defender: Slot) -> bool {
    partner_marks_defender_with(pos, defender, SkillId::ASneakyPair)
}

/// `UtilPlayer.partnerMarksDefender(game, defender, skill)`: more than one player of the other
/// team with tackle zones next to the defender has the skill.
pub fn partner_marks_defender_with(pos: &Position, defender: Slot, skill: SkillId) -> bool {
    let at = pos.board.coord(defender);
    if !at.is_some() {
        return false;
    }
    let mut n = 0;
    for c in at.neighbours() {
        if !c.is_on_pitch() {
            continue;
        }
        let s = pos.board.player_at(c);
        if s == NO_SLOT || is_home_slot(s) == is_home_slot(defender) {
            continue;
        }
        if pos.board.state(s).is_some_and(|st| st.has_tacklezones()) && pos.players[s as usize].has_skill(skill) {
            n += 1;
        }
    }
    n > 1
}

/// The defender ignores the armour modifiers of skills (`ignoresArmourModifiersFromSkills`:
/// Iron Hard Skin). The injury types ask for an unused skill with the property and
/// `ArmorModifierFactory::find_armor_modifiers` for the property alone; the two agree unless
/// the skill is marked used, which nothing does (Iron Hard Skin is never marked used in the
/// engine: debug-asserted; the unused form, which the injury types ask, is the answer). With it
/// nothing of another player goes on the armour roll (Claws, Mighty Blow, the arm bar); a
/// fall, whose armour roll takes no modifier, rolls as without it. The skill's own modifier
/// (value 0) only names it. Always `Some` since m37.
pub fn ignores_skill_armour_modifiers(pos: &Position, slot: Slot) -> Option<bool> {
    let p = &pos.players[slot as usize];
    let unused = p.has_unused_prop(&pos.used[slot as usize], prop::IGNORES_ARMOUR_MODIFIERS_FROM_SKILLS);
    debug_assert_eq!(unused, p.has_prop(prop::IGNORES_ARMOUR_MODIFIERS_FROM_SKILLS), "a used Iron Hard Skin");
    Some(unused)
}

/// `ApothecaryMechanic::apothecary_types` (bb2025) is not empty for a player of the team: a
/// team or wandering apothecary, or a plague doctor. (A zapped player has none either way; a
/// team with none is the case that is told apart here.)
pub fn team_has_apothecary(pos: &Position, slot: Slot) -> bool {
    let t = &pos.turn[!is_home_slot(slot) as usize];
    t.apothecaries > t.wandering_apothecaries || t.wandering_apothecaries > 0 || t.plague_doctors > 0
}

/// `do_armor_roll` without armour modifiers: two D6 against the armour value.
pub fn armour_roll<D: Dice>(ctx: &mut Ctx<D>, defender: Slot, modifier: i32) -> bool {
    let d1 = ctx.dice.d6(RollKind::Armour);
    let d2 = ctx.dice.d6(RollKind::Armour);
    d1 + d2 + modifier >= ctx.pos.av(defender) as i32
}

/// `CasualtyModifierFactory::find_modifiers`, summed: Decay adds one, and each niggling injury
/// one.
pub fn casualty_modifier(p: &PlayerData) -> i32 {
    p.has_skill(SkillId::Decay) as i32 + if p.niggling > 0 { p.niggling as i32 } else { 0 }
}

/// `RollMechanic::roll_casualty` and `interpret_casualty_roll_and_add_modifiers` (bb2025): a
/// **D16** and a **D6**; the D16 with the casualty modifiers gives BADLY HURT (up to 8),
/// SERIOUS INJURY (9 to 14) or RIP. The D6 picks the lasting injury of the serious-injury
/// table (`interpret_serious_injury_roll` draws nothing more), which is not held. (Only the
/// bb2016 injury roll reads a zap; `Option` is kept for the callers: always `Some`, see
/// [`casualty`].)
pub fn casualty_roll<D: Dice>(ctx: &mut Ctx<D>, defender: Slot) -> Option<u32> {
    Some(casualty(ctx, defender))
}

/// [`casualty_roll`], total.
fn casualty<D: Dice>(ctx: &mut Ctx<D>, defender: Slot) -> u32 {
    casualty_full(ctx, defender).0
}

/// The casualty dice of an injury context and its casualty modifiers (`report::cmod`; none for a
/// zapped player, whose modifiers are not added): report data ([`Rep::InjuryRolls`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct CasRoll {
    pub d16: i8,
    pub d6: i8,
    pub mods: u8,
}

/// [`casualty`] with its dice.
pub(crate) fn casualty_full<D: Dice>(ctx: &mut Ctx<D>, defender: Slot) -> (u32, CasRoll) {
    let d16 = ctx.dice.die(16, RollKind::Casualty);
    let lasting = ctx.dice.d6(RollKind::Casualty);
    let mut roll = CasRoll { d16: d16 as i8, d6: lasting as i8, mods: 0 };
    // bb2025 RollMechanic :145-147: a ZappedPlayer is BADLY HURT, the dice rolled, no modifier.
    // (m37 r13) The engine asks the zap list (`Game::is_zapped_player`: an entry of his id), not
    // the player's zapped flag: a frog zapped again keeps his second entry after the first
    // unzap, his own player back and not zapped (zapwisdom s940269). With the entries unknown
    // (`drive_end_unheld`, the conversion's) the flag stands in.
    let listed = if ctx.pos.g.drive_end_unheld {
        is_zapped(&ctx.pos, defender)
    } else {
        ctx.pos.players.has_zap_entry(defender)
    };
    if listed {
        roll.mods = crate::report::cmod::ZAPPED;
        return (BADLY_HURT, roll);
    }
    let p = &ctx.pos.players[defender as usize];
    if D::RECORDS {
        roll.mods = cas_mods(p);
    }
    let total = d16 + casualty_modifier(p);
    let base = if total >= 15 {
        RIP
    } else if total >= 9 {
        SERIOUS_INJURY
    } else {
        BADLY_HURT
    };
    (base, roll)
}

/// The casualty modifiers of a (not zapped) player's casualty roll (`report::cmod`): Decay and
/// his niggling injuries (report data).
pub(crate) fn cas_mods(p: &PlayerData) -> u8 {
    p.has_skill(SkillId::Decay) as u8 * crate::report::cmod::DECAY | (p.niggling.clamp(0, 15) as u8) << crate::report::cmod::NIGGLING_SHIFT
}

/// [`injury_roll`] with its report data: the injury, the dice, the casualty dice
/// ([`CasRoll::default`] when none were rolled).
pub(crate) fn injury_roll_full<D: Dice>(ctx: &mut Ctx<D>, defender: Slot, modifier: i32) -> (u32, (i32, i32), CasRoll) {
    let d1 = ctx.dice.d6(RollKind::Injury);
    let d2 = ctx.dice.d6(RollKind::Injury);
    let (base, cas) = injury_or_casualty_full(ctx, defender, d1 + d2 + modifier);
    (base, (d1, d2), cas)
}

/// The report data of an injury context (`report::Rep::InjuryRolls`), when the dice record.
#[derive(Clone, Copy)]
pub(crate) struct Rolls {
    pub kind: u8,
    pub ty: u8,
    pub alt: u8,
    pub armour: Option<(i32, i32)>,
    pub armour_mods: u64,
    pub injury: Option<(i32, i32)>,
    pub injury_mods: u64,
    pub cas: CasRoll,
}

/// Records the injury context `r` of `defender` and `mode` (`report::Rep::InjuryRolls`).
pub(crate) fn report_rolls<D: Dice>(ctx: &mut Ctx<D>, defender: Slot, mode: ApothecaryMode, r: Rolls) {
    if !D::RECORDS || r.ty == 0 {
        return;
    }
    let at = ctx.pos.board.coord(defender);
    report_rolls_at(ctx, defender, mode, r, at);
}

/// [`report_rolls`] with the context's `defender_coordinate` `at` (the defender's square unless
/// the handler is given another).
pub(crate) fn report_rolls_at<D: Dice>(ctx: &mut Ctx<D>, defender: Slot, mode: ApothecaryMode, r: Rolls, at: Coord) {
    // (Type 0: a context whose type the reports do not name yet.)
    if !D::RECORDS || r.ty == 0 {
        return;
    }
    let dice = |d: Option<(i32, i32)>| d.map_or(0, |(a, b)| (a as u8) << 4 | b as u8);
    let reducible = reducible_stats(&ctx.pos.players[defender as usize]);
    ctx.dice.report(crate::report::Rep::InjuryRolls {
        defender,
        mode,
        kind: r.kind,
        ty: r.ty,
        alt: r.alt,
        armour: dice(r.armour),
        armour_mods: r.armour_mods,
        injury: dice(r.injury),
        injury_mods: r.injury_mods,
        cas_d16: r.cas.d16,
        cas_d6: r.cas.d6,
        cas_mods: r.cas.mods,
        reducible,
    });
    if r.alt == 0 {
        // (F17.2 W2) `evaluate_injury_context`: the send-to-box turn and half are the roll's
        // (`send_to_box_turn_data`: the acting team's, the bombardier's in a bomb turn), kept by
        // the context until its result is applied, whatever turn the apply comes in.
        let pos = &ctx.pos;
        let team = if is_bomb_turn(pos.g.turn_mode) && pos.g.original_bombardier != crate::board::NO_SLOT {
            !crate::board::is_home_slot(pos.g.original_bombardier)
        } else {
            !pos.g.home_playing
        };
        let (turn, half) = (pos.turn[team as usize].turn_nr, pos.g.half);
        ctx.dice.report(crate::report::Rep::Res(crate::report::Res::InjuryTurn { turn, half, at }));
    }
}

/// bb2025 `can_be_reduced` of each stat of the player (`report::reducible`): above 0 and not at
/// the edition's floor (MA 1, ST 1, AG 6, PA 6, AV 3).
pub(crate) fn reducible_stats(p: &PlayerData) -> u8 {
    use crate::report::reducible as r;
    let ok = |v: i8, floor: i8| v > 0 && v != floor;
    (ok(p.stats[0], 1) as u8 * r::MA)
        | (ok(p.base_strength, 1) as u8 * r::ST)
        | (ok(p.base_agility, 6) as u8 * r::AG)
        | (ok(p.stats[3], 6) as u8 * r::PA)
        | (ok(p.stats[4], 3) as u8 * r::AV)
}

/// `standard_armour_roll`'s armour modifiers (`report::imod`): Iron Hard Skin's marker for a
/// defender who ignores the armour modifiers of skills (`has_unused_skill_with_property`), else
/// his own chainsaw.
pub(crate) fn standard_armour_mods(pos: &Position, defender: Slot) -> u64 {
    let p = &pos.players[defender as usize];
    if p.has_unused_prop(&pos.used[defender as usize], prop::IGNORES_ARMOUR_MODIFIERS_FROM_SKILLS) {
        crate::report::mods_add(0, crate::report::imod::IRON_HARD_SKIN)
    } else if p.has_prop(prop::BLOCKS_LIKE_CHAINSAW) {
        crate::report::mods_add(0, crate::report::imod::CHAINSAW)
    } else {
        0
    }
}

/// The injury modifiers every injury roll of `InjuryModifierFactory::find_injury_modifiers`
/// without an attacker lists (`report::imod`): the defender's Stunty (the bb2025 table has no
/// niggling injury modifier, `get_niggling_injury_modifier` finds none); then Thick Skull when it
/// changed the total (`interpret_and_set_injury`).
pub(crate) fn defender_injury_mods(p: &PlayerData, total: i32) -> u64 {
    let mut m = 0;
    if p.has_skill(SkillId::Stunty) {
        m = crate::report::mods_add(m, crate::report::imod::STUNTY);
    }
    thick_skull_mod(m, p, total)
}

/// Thick Skull appended when it changed `total` (`interpret_and_set_injury`: a 8, a Stunty
/// player's 7; Stunty as the defender's skill).
pub(crate) fn thick_skull_mod(m: u64, p: &PlayerData, total: i32) -> u64 {
    let stunty = p.has_skill(SkillId::Stunty);
    if p.has_skill(SkillId::ThickSkull) && ((total == 7 && stunty) || (total == 8 && !stunty)) {
        crate::report::mods_add(m, crate::report::imod::THICK_SKULL)
    } else {
        m
    }
}

/// `do_injury_roll_for_player` with the summed injury modifiers: two D6 and
/// `interpret_injury_total_bb2020`; a casualty rolls the casualty dice ([`casualty_roll`]), a
/// Stunty player's 9 is BADLY HURT without them. `None` as [`casualty_roll`].
pub fn injury_roll<D: Dice>(ctx: &mut Ctx<D>, defender: Slot, modifier: i32) -> Option<u32> {
    injury_roll_dice(ctx, defender, modifier).0
}

/// [`injury_roll`], and whether its two D6 showed the same number (the referee of a foul
/// looks at that).
pub fn injury_roll_dice<D: Dice>(ctx: &mut Ctx<D>, defender: Slot, modifier: i32) -> (Option<u32>, bool) {
    let d1 = ctx.dice.d6(RollKind::Injury);
    let d2 = ctx.dice.d6(RollKind::Injury);
    (injury_with_casualty(ctx, defender, d1 + d2 + modifier), d1 == d2)
}

/// The part of `handle_injury` after the injury type (`evaluate_injury_context`): a knock-out
/// or a casualty asks for the apothecary (DO_REQUEST) when the team has an apothecary type
/// for the player: a zapped player has none. (`Option` is kept for the callers: always `Some`,
/// see [`evaluate`].)
fn evaluated(pos: &Position, injury: Injury) -> Option<Injury> {
    Some(evaluate(pos, injury))
}

/// [`evaluated`], total.
fn evaluate(pos: &Position, mut injury: Injury) -> Injury {
    if injury.base == KNOCKED_OUT || injury.is_casualty() {
        injury.request = team_has_apothecary(pos, injury.defender) && !is_zapped(pos, injury.defender);
    }
    injury
}

/// `Player::is_zapped`.
pub fn is_zapped(pos: &Position, slot: Slot) -> bool {
    pos.g.zapped[slot as usize / TEAM_SLOTS] >> (slot as usize % TEAM_SLOTS) & 1 == 1
}

/// `handle_injury` for a fall without an attacker (`InjuryTypeDropGFI`, and
/// `InjuryTypeDropDodge` built without arm bar modifiers; the two differ in the send-to-box
/// reason only). `None`: an outcome or a defender that is not held.
pub fn handle_fall<D: Dice>(ctx: &mut Ctx<D>, defender: Slot, mode: ApothecaryMode, kind: u8) -> Option<Injury> {
    fall_with_arm_bar(ctx, defender, mode, kind, false)
}

/// [`handle_fall`] with the Arm Bar of `InjuryTypeDropJump` (`arm_bar`: its `av_or_inj`): its
/// +1 goes on the armour roll the dice and the chainsaw did not break, else on the injury roll.
///
/// A Ball & Chain defender (`placedProneCausesInjuryRoll`; these types place a failed armour
/// prone, so `handle_injury` breaks his armour before the type runs): no armour dice, the Arm
/// Bar on the injury roll; `convertStunToKO` makes a STUNNED a KNOCKED_OUT, and such a
/// knocked-out Ball & Chain player gets no apothecary (as [`handle_block_modified`]).
fn fall_with_arm_bar<D: Dice>(ctx: &mut Ctx<D>, defender: Slot, mode: ApothecaryMode, kind: u8, arm_bar: bool) -> Option<Injury> {
    if defender as usize >= SLOTS {
        return None;
    }
    let (ball_and_chain, convert_stun) = ball_and_chain_props(&ctx.pos.players[defender as usize])?;
    let fallen = Injury { defender, mode, kind, ..Injury::FALL };
    let adds = arm_bar as i32;
    let mut armour_dice = None;
    let mut armour_mods = 0;
    let (broken, injury_modifier) = if ball_and_chain {
        (true, adds)
    } else {
        // `standard_armour_roll`: the chainsaw of the player who falls adds 3 to his armour
        // roll, unless he ignores the armour modifiers of skills.
        let chainsaw = if ctx.pos.players[defender as usize].has_prop(prop::BLOCKS_LIKE_CHAINSAW)
            && !ignores_skill_armour_modifiers(&ctx.pos, defender)?
        {
            CHAINSAW
        } else {
            0
        };
        let av = ctx.pos.av(defender) as i32;
        let d1 = ctx.dice.d6(RollKind::Armour);
        let d2 = ctx.dice.d6(RollKind::Armour);
        if D::RECORDS {
            armour_dice = Some((d1, d2));
            armour_mods = standard_armour_mods(&ctx.pos, defender);
        }
        let sum = d1 + d2 + chainsaw;
        if sum >= av {
            (true, adds)
        } else {
            // `InjuryTypeDropJump::armour_roll`: the Arm Bar goes on the armour roll that held.
            if D::RECORDS && arm_bar {
                armour_mods = crate::report::mods_add(armour_mods, crate::report::imod::ARM_BAR);
            }
            (sum + adds >= av, 0)
        }
    };
    let ty = match kind {
        kind::GFI => crate::report::ity::DROP_GFI,
        kind::DODGE => crate::report::ity::DROP_DODGE,
        kind::DROP_JUMP => crate::report::ity::DROP_LEAP,
        kind::TTM_HIT_PLAYER => crate::report::ity::TTM_HIT_PLAYER,
        kind::TTM_LANDING => crate::report::ity::TTM_LANDING,
        kind::KEG_HIT => crate::report::ity::KEG_HIT,
        _ => 0,
    };
    let rolls = |injury, injury_mods, cas| Rolls { kind, ty, alt: 0, armour: armour_dice, armour_mods, injury, injury_mods, cas };
    if !broken {
        report_rolls(ctx, defender, mode, rolls(None, 0, CasRoll::default()));
        return Some(fallen);
    }
    // (A Ball & Chain defender's armour was not rolled: no Dwarfen Grit.)
    if !ball_and_chain && grit_blocks(&ctx.pos, defender) {
        return None;
    }
    let (base, dice, cas) = injury_roll_full(ctx, defender, injury_modifier);
    if D::RECORDS {
        let p = &ctx.pos.players[defender as usize];
        // `standard_injury_roll`: the factory's Stunty, then the Arm Bar not spent on the armour,
        // then Thick Skull from the interpretation.
        let mut mods = if p.has_skill(SkillId::Stunty) { crate::report::mods_add(0, crate::report::imod::STUNTY) } else { 0 };
        if injury_modifier != 0 {
            mods = crate::report::mods_add(mods, crate::report::imod::ARM_BAR);
        }
        let mods = thick_skull_mod(mods, p, dice.0 + dice.1 + injury_modifier);
        report_rolls(ctx, defender, mode, rolls(Some(dice), mods, cas));
    }
    evaluated_converting(&ctx.pos, Injury { base, armor_broken: true, ..fallen }, convert_stun, ball_and_chain)
}

/// `handle_injury` for `InjuryTypeDropDodgeForSpp` (`armour_roll` / `injury_roll` of
/// `injury_type_drop_dodge_for_spp.rs`; `StepFallDown` passes no attacker, so no injury
/// modification of his is looked up): the fall of a dodger next to the arm bar player
/// `arm_bar`, who is the result's attacker. His property adds one to the armour roll the dice
/// alone did not break, else one to the injury roll. The dodger's own chainsaw adds 3 to the
/// armour roll first (`standard_armour_roll`, as [`handle_fall`]). `None` as [`handle_fall`].
pub fn handle_dodge_for_spp<D: Dice>(ctx: &mut Ctx<D>, defender: Slot, arm_bar: Slot) -> Option<Injury> {
    debug_assert!((defender as usize) < SLOTS && (arm_bar as usize) < SLOTS, "a dodge fall without its players");
    let (ball_and_chain, convert_stun) = ball_and_chain_props(&ctx.pos.players[defender as usize])?;
    let av = ctx.pos.av(defender) as i32;
    // `has_av_or_inj_skill`: none against a defender who ignores the modifiers of skills.
    let ignores = ignores_skill_armour_modifiers(&ctx.pos, defender)?;
    let adds = (!ignores && ctx.pos.players[arm_bar as usize].has_prop(prop::AFFECTS_EITHER_ARMOUR_OR_INJURY_ON_DODGE)) as i32;
    // A Ball & Chain defender (`handle_injury` breaks his armour before the type runs, which then
    // rolls no armour): the Arm Bar goes on the injury roll.
    let mut armour = None;
    let mut armour_mods = 0;
    let (broken, injury_modifier) = if ball_and_chain {
        (true, adds)
    } else {
        let chainsaw = if !ignores && ctx.pos.players[defender as usize].has_prop(prop::BLOCKS_LIKE_CHAINSAW) { CHAINSAW } else { 0 };
        let d1 = ctx.dice.d6(RollKind::Armour);
        let d2 = ctx.dice.d6(RollKind::Armour);
        let sum = d1 + d2 + chainsaw;
        if D::RECORDS {
            armour = Some((d1, d2));
            armour_mods = standard_armour_mods(&ctx.pos, defender);
            // The Arm Bar on the armour roll that held.
            if sum < av && adds != 0 {
                armour_mods = crate::report::mods_add(armour_mods, crate::report::imod::ARM_BAR);
            }
        }
        if sum >= av { (true, adds) } else { (sum + adds >= av, 0) }
    };
    let fallen =
        Injury { defender, mode: ApothecaryMode::Attacker, attacker: arm_bar, kind: kind::DODGE_FOR_SPP, ..Injury::FALL };
    let rolls = |injury, injury_mods, cas| Rolls {
        kind: kind::DODGE_FOR_SPP,
        ty: crate::report::ity::DROP_DODGE_FOR_SPP,
        alt: 0,
        armour,
        armour_mods,
        injury,
        injury_mods,
        cas,
    };
    if !broken {
        report_rolls(ctx, defender, ApothecaryMode::Attacker, rolls(None, 0, CasRoll::default()));
        return Some(fallen);
    }
    if !ball_and_chain && grit_blocks(&ctx.pos, defender) {
        return None;
    }
    let (base, dice, cas) = injury_roll_full(ctx, defender, injury_modifier);
    if D::RECORDS {
        let mods = arm_bar_injury_mods(&ctx.pos.players[defender as usize], injury_modifier != 0, dice.0 + dice.1 + injury_modifier);
        report_rolls(ctx, defender, ApothecaryMode::Attacker, rolls(Some(dice), mods, cas));
    }
    evaluated_converting(&ctx.pos, Injury { base, armor_broken: true, ..fallen }, convert_stun, ball_and_chain)
}

/// The injury modifiers of a fall with an Arm Bar (`standard_injury_roll` with no attacker):
/// Stunty, the Arm Bar not spent on the armour (`arm_bar`), Thick Skull when it changed `total`.
fn arm_bar_injury_mods(p: &PlayerData, arm_bar: bool, total: i32) -> u64 {
    use crate::report::{imod, mods_add};
    let mut m = if p.has_skill(SkillId::Stunty) { mods_add(0, imod::STUNTY) } else { 0 };
    if arm_bar {
        m = mods_add(m, imod::ARM_BAR);
    }
    thick_skull_mod(m, p, total)
}

/// `handle_injury` for `InjuryTypeDropJump` (`injury_type_drop_jump.rs`, modification-aware;
/// `StepFallDown` passes no attacker): the fall of a jumper, mode ATTACKER, kind DROP_JUMP.
/// `vacated` is the square the jump left (COORDINATE_FROM, `Coord::NONE` for none), `tackler`
/// the diving tackler the type names (`NO_SLOT` for none). An Arm Bar that applies (`av_or_inj`:
/// an opponent with tackle zones next to the vacated square, else the faller's square, or the
/// player on the vacated square, with AFFECTS_EITHER_ARMOUR_OR_INJURY_ON_JUMP; the diving tackler
/// with ..._ON_DODGE; none against a defender who ignores the armour modifiers of skills) adds
/// one to the armour roll the dice did not break, else one to the injury roll. `None`: as
/// [`handle_fall`].
pub fn handle_drop_jump<D: Dice>(ctx: &mut Ctx<D>, defender: Slot, vacated: Coord, tackler: Slot) -> Option<Injury> {
    if defender as usize >= SLOTS || (tackler != NO_SLOT && tackler as usize >= SLOTS) {
        return None;
    }
    let arm_bar = !ignores_skill_armour_modifiers(&ctx.pos, defender)? && drop_jump_arm_bar(&ctx.pos, defender, vacated, tackler);
    fall_with_arm_bar(ctx, defender, ApothecaryMode::Attacker, kind::DROP_JUMP, arm_bar)
}

/// `InjuryTypeDropJump::has_av_or_inj_skill`.
fn drop_jump_arm_bar(pos: &Position, defender: Slot, vacated: Coord, tackler: Slot) -> bool {
    let from = if vacated != Coord::NONE { vacated } else { pos.board.coord(defender) };
    if from == Coord::NONE {
        return false;
    }
    let opp_home = !is_home_slot(defender);
    for c in from.neighbours() {
        if !c.is_on_pitch() {
            continue;
        }
        let s = pos.board.player_at(c);
        if s != NO_SLOT
            && is_home_slot(s) == opp_home
            && pos.board.state(s).is_some_and(|st| st.has_tacklezones())
            && pos.players[s as usize].has_prop(prop::AFFECTS_EITHER_ARMOUR_OR_INJURY_ON_JUMP)
        {
            return true;
        }
    }
    if vacated != Coord::NONE && vacated.is_on_pitch() {
        let s = pos.board.player_at(vacated);
        if s != NO_SLOT && pos.players[s as usize].has_prop(prop::AFFECTS_EITHER_ARMOUR_OR_INJURY_ON_JUMP) {
            return true;
        }
    }
    tackler != NO_SLOT && pos.players[tackler as usize].has_prop(prop::AFFECTS_EITHER_ARMOUR_OR_INJURY_ON_DODGE)
}

/// `handle_injury` for `InjuryTypeTTMHitPlayer` without an attacker (the player a thrown
/// player lands on, `StepInitScatterPlayer::handle_landing`): the armour and injury rolls of a
/// fall, in the mode HIT_PLAYER. `None` as [`handle_fall`].
pub fn handle_ttm_hit<D: Dice>(ctx: &mut Ctx<D>, hit: Slot) -> Option<Injury> {
    handle_fall(ctx, hit, ApothecaryMode::HitPlayer, kind::TTM_HIT_PLAYER)
}

/// `handle_injury` for `InjuryTypeTTMHitPlayerForSpp` (`armour_roll` / `injury_roll` of
/// `injury_type_ttm_hit_player_for_spp.rs`, DWARFEN_GRIT on; the type is no modification's, so
/// only Dwarfen Grit counts): the player a thrown player lands on, with `attacker` (the thrown
/// Lethal Flight player, or the thrower of a kicked player) as the result's attacker; the kind
/// is [`kind::TTM_HIT_PLAYER`], told apart from the plain type by the attacker alone (as
/// [`kind::CROWD_PUSH`]). The armour roll (**D6, D6**, `standard_armour_roll`: the hit player's
/// own chainsaw adds 3 unless he ignores the armour modifiers of skills); armour that held, when
/// the attacker has `affectsEitherArmourOrInjuryOnTtm` and the defender does not ignore the
/// armour modifiers of skills, takes Lethal Flight's 1 (only against an opponent) and is looked
/// at again. Held: PRONE. Broken: the injury roll (**D6, D6**; no `find_injury_modifiers`, so
/// Thick Skull but not Stunty), with Lethal Flight's 1 against an opponent unless the armour
/// took it; a casualty the **D16, D6**.
///
/// A Ball & Chain hit player (`placedProneCausesInjuryRoll`; the type places a failed armour
/// prone, so `handle_injury` breaks his armour before it runs): no armour dice, Lethal Flight's
/// 1 on the injury roll against an opponent; `convertStunToKO` and the apothecary as
/// [`handle_fall`].
///
/// `None`: after a rolled, broken armour, the defender's unused Dwarfen Grit (not fielded in
/// bb2025); and as [`handle_fall`] for the outcome.
pub fn handle_ttm_hit_for_spp<D: Dice>(ctx: &mut Ctx<D>, attacker: Slot, hit: Slot) -> Option<Injury> {
    debug_assert!((attacker as usize) < SLOTS && (hit as usize) < SLOTS, "a team-mate hit without its players");
    let (ball_and_chain, convert_stun) = ball_and_chain_props(&ctx.pos.players[hit as usize])?;
    let ignores = ignores_skill_armour_modifiers(&ctx.pos, hit)?;
    let lethal_flight = ctx.pos.players[attacker as usize].has_prop(prop::AFFECTS_EITHER_ARMOUR_OR_INJURY_ON_TTM);
    let opponent = is_home_slot(attacker) != is_home_slot(hit);
    let held = Injury { defender: hit, mode: ApothecaryMode::HitPlayer, attacker, kind: kind::TTM_HIT_PLAYER, ..Injury::FALL };
    let mut on_armour = false;
    // The report (`report::ity::TTM_HIT_PLAYER_FOR_SPP`): `standard_armour_roll`'s modifiers, Lethal
    // Flight's where it went.
    let mut armour = None;
    let mut armour_mods = 0;
    let rolls = |armour, armour_mods, injury, injury_mods, cas| Rolls {
        kind: kind::TTM_HIT_PLAYER,
        ty: crate::report::ity::TTM_HIT_PLAYER_FOR_SPP,
        alt: 0,
        armour,
        armour_mods,
        injury,
        injury_mods,
        cas,
    };
    if !ball_and_chain {
        let chainsaw = if ctx.pos.players[hit as usize].has_prop(prop::BLOCKS_LIKE_CHAINSAW) && !ignores { CHAINSAW } else { 0 };
        let av = ctx.pos.av(hit) as i32;
        let d1 = ctx.dice.d6(RollKind::Armour);
        let d2 = ctx.dice.d6(RollKind::Armour);
        let sum = d1 + d2 + chainsaw;
        let mut broken = sum >= av;
        if D::RECORDS {
            armour = Some((d1, d2));
            armour_mods = standard_armour_mods(&ctx.pos, hit);
        }
        // Lethal Flight's armour modifier (on the armour only when it held).
        if !broken && lethal_flight && !ignores && opponent {
            on_armour = true;
            broken = sum + 1 >= av;
            if D::RECORDS {
                armour_mods = crate::report::mods_add(armour_mods, crate::report::imod::LETHAL_FLIGHT);
            }
        }
        if !broken {
            report_rolls(ctx, hit, ApothecaryMode::HitPlayer, rolls(armour, armour_mods, None, 0, CasRoll::default()));
            return evaluated(&ctx.pos, held);
        }
        if grit_blocks(&ctx.pos, hit) {
            return None;
        }
    }
    let modifier = (lethal_flight && opponent && !on_armour) as i32;
    let i1 = ctx.dice.d6(RollKind::Injury);
    let i2 = ctx.dice.d6(RollKind::Injury);
    let total = i1 + i2 + modifier;
    let thick_skull = total == 8 && ctx.pos.players[hit as usize].has_skill(SkillId::ThickSkull);
    let mut cas = CasRoll::default();
    let base = if thick_skull {
        STUNNED
    } else if total > 9 {
        let (b, c) = casualty_full(ctx, hit);
        cas = c;
        b
    } else if total > 7 {
        KNOCKED_OUT
    } else {
        STUNNED
    };
    if D::RECORDS {
        // No `find_injury_modifiers` (no Stunty): Lethal Flight's 1, then Thick Skull on an 8.
        let mut mods = if modifier != 0 { crate::report::mods_add(0, crate::report::imod::LETHAL_FLIGHT) } else { 0 };
        if thick_skull {
            mods = crate::report::mods_add(mods, crate::report::imod::THICK_SKULL);
        }
        report_rolls(ctx, hit, ApothecaryMode::HitPlayer, rolls(armour, armour_mods, Some((i1, i2)), mods, cas));
    }
    evaluated_converting(&ctx.pos, Injury { base, armor_broken: true, ..held }, convert_stun, ball_and_chain)
}

/// `handle_injury` for `InjuryTypeTTMLanding` (a failed landing, `StepRightStuff`): the armour
/// and injury rolls of a fall (the type passes no attacker to the injury modifiers), in the
/// mode THROWN_PLAYER. `thrower` (the acting player, `NO_SLOT` for none) is the result's
/// attacker; with one, his unused injury modification is looked up, and no modification but
/// Dwarfen Grit (filtered out) lists "TTMLanding". `None`: as [`handle_fall`].
pub fn handle_ttm_landing<D: Dice>(ctx: &mut Ctx<D>, thrower: Slot, thrown: Slot) -> Option<Injury> {
    debug_assert!(thrower == NO_SLOT || (thrower as usize) < SLOTS, "a thrower off the slots");
    let landed = handle_fall(ctx, thrown, ApothecaryMode::ThrownPlayer, kind::TTM_LANDING)?;
    Some(Injury { attacker: thrower, ..landed })
}

/// `handle_injury` for `InjuryTypeFumbledKtmApoKo` (the failed landing of a fumbled kick,
/// bb2025 `StepRightStuff`): the armour counts as broken without a roll; the injury roll
/// (**D6, D6**, a casualty the **D16, D6**) takes no modifier of the kicker (the type passes no
/// attacker to the injury modifiers); STUNNED is KNOCKED_OUT (`stun_is_treated_as_ko`). The mode
/// is THROWN_PLAYER, `kicker` (the acting player, `NO_SLOT` for none) only the result's attacker.
/// A Ball & Chain kicked player: the same rolls (the armour is broken either way); a knock-out
/// of his gets no apothecary (`evaluated_converting`). `None`: as [`handle_fall`] for the
/// outcome.
pub fn handle_ktm_fumble<D: Dice>(ctx: &mut Ctx<D>, kicker: Slot, kicked: Slot) -> Option<Injury> {
    debug_assert!((kicked as usize) < SLOTS && (kicker == NO_SLOT || (kicker as usize) < SLOTS), "a fumbled kick off the slots");
    let (ball_and_chain, _) = ball_and_chain_props(&ctx.pos.players[kicked as usize])?;
    let (rolled, dice, cas) = injury_roll_full(ctx, kicked, 0);
    if D::RECORDS {
        let mods = plain_injury_mods(0, &ctx.pos.players[kicked as usize], dice.0 + dice.1);
        let rolls = Rolls { kind: kind::KTM_FUMBLE, ty: crate::report::ity::KTM_FUMBLE_APO_KO, alt: 0, armour: None, armour_mods: 0, injury: Some(dice), injury_mods: mods, cas };
        report_rolls(ctx, kicked, ApothecaryMode::ThrownPlayer, rolls);
    }
    // `stun_is_treated_as_ko`.
    let base = if rolled == STUNNED { KNOCKED_OUT } else { rolled };
    evaluated_converting(
        &ctx.pos,
        Injury { defender: kicked, mode: ApothecaryMode::ThrownPlayer, base, armor_broken: true, attacker: kicker, request: false, kind: kind::KTM_FUMBLE },
        false,
        ball_and_chain,
    )
}

/// `handle_injury` for `InjuryTypeEatPlayer` (`StepEatTeamMate`, no attacker): RIP with the
/// armour broken and no dice; the type cannot use the apothecary, so nothing is requested.
pub const fn eaten(defender: Slot) -> Injury {
    Injury { defender, mode: ApothecaryMode::ThrownPlayer, base: RIP, armor_broken: true, attacker: NO_SLOT, request: false, kind: kind::EAT_PLAYER }
}

/// [`eaten`], its (empty) rolls recorded for the report.
pub fn eaten_recorded<D: Dice>(ctx: &mut Ctx<D>, defender: Slot) -> Injury {
    let rolls = Rolls { kind: kind::EAT_PLAYER, ty: crate::report::ity::EAT_PLAYER, alt: 0, armour: None, armour_mods: 0, injury: None, injury_mods: 0, cas: CasRoll::default() };
    report_rolls(ctx, defender, ApothecaryMode::ThrownPlayer, rolls);
    eaten(defender)
}

/// `handle_injury` for `InjuryTypeCrowdPush` and `InjuryTypeCrowdPushForSpp`
/// (`crowd_handle_injury`): a player pushed off the pitch. The armour counts as broken without
/// a roll; the injury roll (**D6, D6**, a casualty the **D16, D6**) has no modifier of the
/// pusher (the crowd causes the injury: `CROWD_INJURY_NO_ATTACKER_MODIFIERS`); anything short
/// of a knock-out is RESERVE. The apothecary mode is CROWD_PUSH. `attacker` (`NO_SLOT` for
/// the plain type) is only the result's attacker.
///
/// A niggling injury adds nothing to an injury roll: `find_injury_modifiers` looks its modifier
/// up in the edition's table, and the bb2025 one has none (`Bb2025InjuryModifiers`: Fireball and
/// Lightning only); it counts on the casualty roll ([`casualty_modifier`]).
///
/// (The chainsaw's armour modifier has no armour roll to add to here.) A Ball & Chain defender:
/// the same rolls (the armour is broken either way; the type made the stun a RESERVE before
/// `convertStunToKO` looks), and no apothecary for his knock-out (`evaluated_converting`).
///
/// `None`: as [`handle_fall`] for the outcome.
pub fn handle_crowd_push<D: Dice>(ctx: &mut Ctx<D>, attacker: Slot, defender: Slot) -> Option<Injury> {
    // The report's type: `InjuryTypeCrowdPushForSpp` comes with the pusher as the attacker.
    let ty = if attacker == NO_SLOT { crate::report::ity::CROWD_PUSH } else { crate::report::ity::CROWD_PUSH_FOR_SPP };
    crowd_injury(ctx, attacker, defender, ApothecaryMode::CrowdPush, kind::CROWD_PUSH, ty)
}

/// `crowd_handle_injury` with the injury type of the report (`ty`) in the mode and kind of the
/// result: the roll of [`handle_crowd_push`], its rolls recorded (no armour roll; the injury
/// modifiers are the defender's alone, CROWD_INJURY_NO_ATTACKER_MODIFIERS).
fn crowd_injury<D: Dice>(ctx: &mut Ctx<D>, attacker: Slot, defender: Slot, mode: ApothecaryMode, k: u8, ty: u8) -> Option<Injury> {
    crowd_injury_at(ctx, attacker, defender, mode, k, ty, Coord::NONE)
}

/// [`crowd_injury`] with the context's square `at` (recorded only; `Coord::NONE` for the
/// defender's).
fn crowd_injury_at<D: Dice>(ctx: &mut Ctx<D>, attacker: Slot, defender: Slot, mode: ApothecaryMode, k: u8, ty: u8, at: Coord) -> Option<Injury> {
    debug_assert!((defender as usize) < SLOTS, "a crowd push off the slots");
    let (ball_and_chain, convert_stun) = ball_and_chain_props(&ctx.pos.players[defender as usize])?;
    let (rolled, dice, cas) = injury_roll_full(ctx, defender, 0);
    if D::RECORDS {
        let mods = defender_injury_mods(&ctx.pos.players[defender as usize], dice.0 + dice.1);
        let rolls = Rolls { kind: k, ty, alt: 0, armour: None, armour_mods: 0, injury: Some(dice), injury_mods: mods, cas };
        let at = if at == Coord::NONE { ctx.pos.board.coord(defender) } else { at };
        report_rolls_at(ctx, defender, mode, rolls, at);
    }
    let base = if rolled == KNOCKED_OUT || matches!(rolled, BADLY_HURT | SERIOUS_INJURY | RIP) { rolled } else { RESERVE };
    evaluated_converting(
        &ctx.pos,
        Injury { defender, mode, base, armor_broken: true, attacker, request: false, kind: k },
        convert_stun,
        ball_and_chain,
    )
}

/// `StepFallDown`'s `handle_injury` for `InjuryTypeCrowdPush` (no attacker, mode ATTACKER): the
/// Ball and Chain player who scattered off the pitch (`StepMoveBallAndChain`). The dice as
/// [`handle_crowd_push`]; the armour is broken without a roll, so the chainsaw adds nothing. The
/// defender's Ball & Chain properties as [`handle_fall`] applies them: no apothecary for his
/// knock-out. `None`: a property [`handle_fall`] does not hold, no die drawn.
pub fn handle_crowd_fall<D: Dice>(ctx: &mut Ctx<D>, defender: Slot) -> Option<Injury> {
    if defender as usize >= SLOTS {
        return None;
    }
    crowd_injury(ctx, NO_SLOT, defender, ApothecaryMode::Attacker, kind::CROWD_PUSH, crate::report::ity::CROWD_PUSH)
}

/// `StepTrapDoor::trap_door_triggered`'s `handle_injury`: `InjuryTypeTrapDoorFall` (`attacker`
/// `NO_SLOT`) or `InjuryTypeTrapDoorFallForSpp`, whose `handle_injury` is the crowd's
/// (`crowd_handle_injury`), in the mode TRAP_DOOR. `None` as [`handle_crowd_push`].
pub fn handle_trap_door<D: Dice>(ctx: &mut Ctx<D>, attacker: Slot, defender: Slot) -> Option<Injury> {
    let ty = if attacker == NO_SLOT { crate::report::ity::TRAP_DOOR_FALL } else { crate::report::ity::TRAP_DOOR_FALL_FOR_SPP };
    crowd_injury(ctx, attacker, defender, ApothecaryMode::TrapDoor, kind::TRAP_DOOR_FALL, ty)
}

/// `StepInitFeeding`'s `handle_injury`: `InjuryTypeBitten` (`injury_type_bitten.rs`), the bite of
/// `attacker` on `defender` in the mode FEEDING, kind [`kind::BITTEN`]. The armour is broken
/// without dice; the injury roll (**D6, D6**) takes no modifier (bb2025 registers no niggling
/// injury modifier, and the type adds no other, so a Stunty victim reads the normal table,
/// `RollMechanic::interpret_injury_roll`); Thick Skull makes an 8 STUNNED; a casualty total is
/// BADLY HURT without the casualty dice. Then `evaluate_injury_context` (the apothecary request).
/// (`PREVENT_DAMAGING_INJURY_MODIFICATIONS` clears no modifier: there is none.)
pub fn handle_bitten<D: Dice>(ctx: &mut Ctx<D>, attacker: Slot, defender: Slot) -> Injury {
    debug_assert!((attacker as usize) < SLOTS && (defender as usize) < SLOTS, "a bite without its players");
    let d1 = ctx.dice.d6(RollKind::Injury);
    let d2 = ctx.dice.d6(RollKind::Injury);
    let total = d1 + d2;
    let thick_skull = ctx.pos.players[defender as usize].has_skill(SkillId::ThickSkull);
    if D::RECORDS {
        // No Stunty modifier (the normal table): Thick Skull listed when it saved an 8.
        let mods = if thick_skull && total == 8 { crate::report::mods_add(0, crate::report::imod::THICK_SKULL) } else { 0 };
        let rolls = Rolls {
            kind: kind::BITTEN,
            ty: crate::report::ity::BITTEN,
            alt: 0,
            armour: None,
            armour_mods: 0,
            injury: Some((d1, d2)),
            injury_mods: mods,
            cas: CasRoll::default(),
        };
        report_rolls(ctx, defender, ApothecaryMode::Feeding, rolls);
    }
    let base = if total <= 7 || (total == 8 && thick_skull) {
        STUNNED
    } else if total <= 9 {
        KNOCKED_OUT
    } else {
        BADLY_HURT
    };
    evaluate(&ctx.pos, Injury { defender, mode: ApothecaryMode::Feeding, base, armor_broken: true, attacker, request: false, kind: kind::BITTEN })
}

/// `TtmToCrowdHandler::handle`'s `handle_injury`: `InjuryTypeCrowdPush` for a thrown player who
/// left the pitch, no attacker, in the mode THROWN_PLAYER. `None` as [`handle_crowd_push`].
/// `end`, the last square on the pitch, is the context's `defender_coordinate` (the handler's
/// `coordinate`; the thrown player still stands where he was thrown from).
pub fn handle_ttm_crowd<D: Dice>(ctx: &mut Ctx<D>, thrown: Slot, end: Coord) -> Option<Injury> {
    crowd_injury_at(ctx, NO_SLOT, thrown, ApothecaryMode::ThrownPlayer, kind::CROWD_PUSH, crate::report::ity::CROWD_PUSH, end)
}

/// `handle_injury` for `InjuryTypeThrowARockStalling` (`StallingExtension::handle_staller`, no
/// attacker, mode HIT_PLAYER; modification-aware under DWARFEN_GRIT: with no attacker only the
/// defender's own Dwarfen Grit could apply): the armour roll (**D6, D6**) without modifiers;
/// held: PRONE; broken: the injury roll (**D6, D6**, a casualty the **D16, D6**) with the
/// defender's injury modifiers (`find_injury_modifiers`, no attacker).
///
/// The defender's chainsaw adds nothing: the type's `armour_roll` calls `do_armor_roll` with no
/// modifier (not `standard_armour_roll`). A Ball & Chain defender (`placedProneCausesInjuryRoll`;
/// the type places a failed armour prone, so `handle_injury` breaks his armour before it runs):
/// no armour dice and so no Dwarfen Grit, the injury roll; `convertStunToKO` makes a STUNNED a
/// KNOCKED_OUT, and such a knocked-out Ball & Chain player gets no apothecary
/// (`evaluated_converting`, as [`handle_fall`]).
///
/// `None`: a defender property [`handle_fall`] does not hold (`ball_and_chain_props`), no die
/// drawn; an unused Dwarfen Grit after a rolled, broken armour; and as [`handle_fall`] for the
/// outcome. (A niggling injury: as [`handle_crowd_push`].)
pub fn handle_rock<D: Dice>(ctx: &mut Ctx<D>, defender: Slot) -> Option<Injury> {
    handle_rock_in(ctx, defender, ApothecaryMode::HitPlayer)
}

/// [`handle_rock`] in the apothecary `mode` of the result (the inducement's rock: DEFENDER).
pub fn handle_rock_in<D: Dice>(ctx: &mut Ctx<D>, defender: Slot, mode: ApothecaryMode) -> Option<Injury> {
    if defender as usize >= SLOTS {
        return None;
    }
    let (ball_and_chain, convert_stun) = ball_and_chain_props(&ctx.pos.players[defender as usize])?;
    let hit = Injury { defender, mode, kind: kind::THROW_A_ROCK, ..Injury::FALL };
    let mut armour = None;
    if !ball_and_chain {
        let (dice, broken) = plain_armour(ctx, defender);
        armour = Some(dice);
        if !broken {
            if D::RECORDS {
                let rolls = Rolls { kind: kind::THROW_A_ROCK, ty: crate::report::ity::THROW_A_ROCK, alt: 0, armour, armour_mods: 0, injury: None, injury_mods: 0, cas: CasRoll::default() };
                report_rolls(ctx, defender, mode, rolls);
            }
            return Some(hit);
        }
        if grit_blocks(&ctx.pos, defender) {
            return None;
        }
    }
    let (base, dice, cas) = injury_roll_full(ctx, defender, 0);
    if D::RECORDS {
        let mods = plain_injury_mods(0, &ctx.pos.players[defender as usize], dice.0 + dice.1);
        let rolls = Rolls { kind: kind::THROW_A_ROCK, ty: crate::report::ity::THROW_A_ROCK, alt: 0, armour, armour_mods: 0, injury: Some(dice), injury_mods: mods, cas };
        report_rolls(ctx, defender, mode, rolls);
    }
    evaluated_converting(&ctx.pos, Injury { base, armor_broken: true, ..hit }, convert_stun, ball_and_chain)
}

/// `handle_injury` for `InjuryTypeBlockProne` / `InjuryTypeBlockStunned` (`stunned`), mode
/// DEFENDER (`StepDropFallingPlayers` on a defender who was prone or stunned before the block;
/// modification-aware): the armour roll (**D6, D6**, `do_armor_roll` with no modifier); held:
/// PRONE (BlockProne) or STUNNED (BlockStunned); broken: the injury roll
/// (`do_injury_roll_for_player`: **D6, D6**, Stunty and Thick Skull, no niggling modifier; a
/// casualty the **D16, D6**). `attacker` is the result's attacker.
///
/// A Ball & Chain defender: `handle_injury` breaks his armour before the type runs, but the
/// type's `armour_roll` rolls it again (no already-broken check), so he rolls as anyone;
/// `convertStunToKO` (a held BlockStunned too) and the apothecary as [`handle_fall`].
///
/// `None`: an attacker's injury modification that may give an alternate result (the coach's
/// choice, not played); after a rolled, broken armour, the defender's unused Dwarfen Grit (not
/// fielded in bb2025). A defender's chainsaw changes nothing here: `do_armor_roll` adds no
/// modifier (a prone Looney hit by a Ball and Chain, goblin v snotling seeds 61113 and 61115 of
/// the engine self-play).
pub fn handle_block_prone<D: Dice>(ctx: &mut Ctx<D>, attacker: Slot, defender: Slot, stunned: bool) -> Option<Injury> {
    debug_assert!((attacker as usize) < SLOTS && (defender as usize) < SLOTS, "a prone block without its players");
    let (ball_and_chain, convert_stun) = ball_and_chain_props(&ctx.pos.players[defender as usize])?;
    let t = if stunned { itype::BLOCK_STUNNED } else { itype::BLOCK_PRONE };
    let modification = modification_or_refuse(&ctx.pos, attacker, t)?;
    let held = Injury {
        defender,
        mode: ApothecaryMode::Defender,
        base: if stunned { STUNNED } else { PRONE },
        attacker,
        kind: if stunned { kind::BLOCK_STUNNED } else { kind::BLOCK_PRONE },
        ..Injury::FALL
    };
    // (`armour_roll` rolls even an armour `handle_injury` broke before: a Ball & Chain
    // defender's armour is rolled as anyone's.)
    let d1 = ctx.dice.d6(RollKind::Armour);
    let d2 = ctx.dice.d6(RollKind::Armour);
    let broken = d1 + d2 >= ctx.pos.av(defender) as i32;
    if let Some(m) = modification {
        let ignores = ignores_skill_armour_modifiers(&ctx.pos, defender)?;
        let facts = ArmourFacts { dice: Some((d1, d2)), broken, modifier: Some(0), mighty_blow: false, ignores };
        if armour_may_fire(&ctx.pos, m, t, attacker, defender, ApothecaryMode::Defender, facts) {
            // (m37 round 6, class c) See the note below the function.
            debug_assert!(false, "Old Pro or Savage Mauling on a Ball and Chain player is refused at entry (entry::class_c)");
            return None;
        }
    }
    // The "for SPP" types (StepDropFallingPlayers: an attacker who moves randomly and has
    // `grantsSppFromSpecialActionsCas`, against an opponent) make the same rolls.
    let a = &ctx.pos.players[attacker as usize];
    let for_spp = a.has_prop(prop::MOVES_RANDOMLY) && a.has_prop(prop::GRANTS_SPP_FROM_SPECIAL_ACTIONS_CAS) && is_home_slot(attacker) != is_home_slot(defender);
    let ty = match (stunned, for_spp) {
        (true, false) => crate::report::ity::BLOCK_STUNNED,
        (true, true) => crate::report::ity::BLOCK_STUNNED_FOR_SPP,
        (false, false) => crate::report::ity::BLOCK_PRONE,
        (false, true) => crate::report::ity::BLOCK_PRONE_FOR_SPP,
    };
    let rolls = |injury, injury_mods, cas| Rolls { kind: held.kind, ty, alt: 0, armour: Some((d1, d2)), armour_mods: 0, injury, injury_mods, cas };
    if !broken {
        report_rolls(ctx, defender, ApothecaryMode::Defender, rolls(None, 0, CasRoll::default()));
        // (A held BlockStunned is STUNNED: `convertStunToKO` makes it a knock-out.)
        return evaluated_converting(&ctx.pos, held, convert_stun, ball_and_chain);
    }
    if grit_blocks(&ctx.pos, defender) {
        return None;
    }
    let (base, dice, cas) = injury_roll_full(ctx, defender, 0);
    if D::RECORDS {
        let mods = plain_injury_mods(0, &ctx.pos.players[defender as usize], dice.0 + dice.1);
        report_rolls(ctx, defender, ApothecaryMode::Defender, rolls(Some(dice), mods, cas));
    }
    if modification.is_some_and(|m| injury_may_fire(&ctx.pos, m, t, attacker, defender, ApothecaryMode::Defender, base)) {
        debug_assert!(false, "Old Pro or Savage Mauling on a Ball and Chain player is refused at entry (entry::class_c)");
        return None;
    }
    evaluated_converting(&ctx.pos, Injury { base, armor_broken: true, ..held }, convert_stun, ball_and_chain)
}

// (m37 round 6, class c) The alternate result of a prone or stunned defender's block
// (`InjuryTypeBlockProne` / `BlockStunned`, valid for Old Pro and Savage Mauling only): the
// types are made for a defender who was prone or stunned when the block began
// (`StepDropFallingPlayers` with OLD_DEFENDER_STATE), whom only a Ball and Chain player
// (`movesRandomly`, `StepBlockBallAndChain`) blocks (a block, blitz, multiple block or stab
// targets a standing player); the entry refuses Old Pro and Savage Mauling on a Ball and Chain
// player (`entry::player_gate`; both are category-9 star rules no advancement or prayer gives).

/// `handle_injury` for `InjuryTypeSaboteur` (`StepDropFallingPlayers`, the Saboteur player
/// after his successful roll): KNOCKED_OUT with the armour broken and no dice; the type cannot
/// use the apothecary (`can_use_apo` false), so nothing is requested. `attacker` is the other
/// player of the block, `mode` DEFENDER or ATTACKER.
pub const fn saboteur(attacker: Slot, defender: Slot, mode: ApothecaryMode) -> Injury {
    Injury { defender, mode, base: KNOCKED_OUT, armor_broken: true, attacker, request: false, kind: kind::SABOTEUR }
}

/// [`saboteur`], its (empty) rolls recorded for the report.
pub fn saboteur_recorded<D: Dice>(ctx: &mut Ctx<D>, attacker: Slot, defender: Slot, mode: ApothecaryMode) -> Injury {
    let rolls = Rolls { kind: kind::SABOTEUR, ty: crate::report::ity::SABOTEUR, alt: 0, armour: None, armour_mods: 0, injury: None, injury_mods: 0, cas: CasRoll::default() };
    report_rolls(ctx, defender, mode, rolls);
    saboteur(attacker, defender, mode)
}

/// `handle_injury` for `InjuryTypeSabotaged` (`StepDropFallingPlayers`, the other player of the
/// block after a successful Saboteur roll; modification-aware under DWARFEN_GRIT): the armour
/// roll (**D6, D6**, `do_armor_roll` with no modifier: no Claws, Mighty Blow or chainsaw);
/// held: PRONE (`saved_by_armour`); broken: the injury roll with no modifier
/// (`do_injury_roll_for_player_no_stunty`: **D6, D6**, Thick Skull but not Stunty; a casualty
/// the **D16, D6**). `attacker` (the Saboteur player) is the result's attacker, `mode`
/// DEFENDER or ATTACKER.
///
/// The chainsaw adds nothing here (the type gathers no armour modifier). A Ball & Chain
/// defender: `handle_injury` breaks his armour, but `armour_roll` rolls it again (no
/// already-broken check), so he rolls as anyone; `convertStunToKO` and the apothecary as
/// [`handle_fall`].
///
/// `None`: after a rolled, broken armour, the defender's unused Dwarfen Grit (not fielded in
/// bb2025).
pub fn handle_sabotaged<D: Dice>(ctx: &mut Ctx<D>, attacker: Slot, defender: Slot, mode: ApothecaryMode) -> Option<Injury> {
    debug_assert!((attacker as usize) < SLOTS && (defender as usize) < SLOTS, "a sabotage without its players");
    // (No modification but Dwarfen Grit lists "Sabotaged": the attacker brings none,
    // `unused_modification` with `itype::OTHER`.)
    let (ball_and_chain, convert_stun) = ball_and_chain_props(&ctx.pos.players[defender as usize])?;
    let held = Injury { defender, mode, attacker, kind: kind::SABOTAGED, ..Injury::FALL };
    let (armour, broken) = plain_armour(ctx, defender);
    let rolls = |injury, injury_mods, cas| Rolls { kind: kind::SABOTAGED, ty: crate::report::ity::SABOTAGED, alt: 0, armour: Some(armour), armour_mods: 0, injury, injury_mods, cas };
    if !broken {
        report_rolls(ctx, defender, mode, rolls(None, 0, CasRoll::default()));
        return Some(held);
    }
    if grit_blocks(&ctx.pos, defender) {
        return None;
    }
    let d1 = ctx.dice.d6(RollKind::Injury);
    let d2 = ctx.dice.d6(RollKind::Injury);
    let total = d1 + d2;
    let thick_skull = total == 8 && ctx.pos.players[defender as usize].has_skill(SkillId::ThickSkull);
    let mut cas = CasRoll::default();
    let base = if thick_skull {
        STUNNED
    } else if total > 9 {
        let (b, c) = casualty_full(ctx, defender);
        cas = c;
        b
    } else if total > 7 {
        KNOCKED_OUT
    } else {
        STUNNED
    };
    if D::RECORDS {
        // (`do_injury_roll_for_player_no_stunty`: Thick Skull alone.)
        let mods = if thick_skull { crate::report::mods_add(0, crate::report::imod::THICK_SKULL) } else { 0 };
        report_rolls(ctx, defender, mode, rolls(Some((d1, d2)), mods, cas));
    }
    evaluated_converting(&ctx.pos, Injury { base, armor_broken: true, ..held }, convert_stun, ball_and_chain)
}

/// `handle_injury` for `InjuryTypeBlock` (REGULAR, the attacker's chainsaw not allowed): a
/// player knocked down in a block. `attacker` is the injury's attacker, the other player of
/// the block.
///
/// The armour roll takes the attacker's armour modifiers when the two are on different teams
/// and the dice alone did not break it; the injury roll takes his injury modifiers. Held:
/// none; Claws alone (armour above 8 breaks on 8); Mighty Blow alone (an attacker who is not
/// distracted adds its value to the armour roll the dice did not break, else to the injury
/// roll); Claws with Mighty Blow (Claws alone first, then Mighty Blow with them, or in their
/// place under `clawDoesNotStack`). A Ball & Chain defender (`placedProneCausesInjuryRoll`) has
/// his armour broken without a roll, Mighty Blow on the injury roll; `convertStunToKO` makes a
/// STUNNED a KNOCKED_OUT, and such a knocked-out Ball & Chain player gets no apothecary; the
/// attacker's injury modification then plays its `modify_injury` on him
/// ([`block_injury_alternate`], no armour modification fires without an armour roll).
///
/// With the modified injury context: the result and, when the attacker's injury modification
/// fired (`modification_aware_handle_injury`, [`block_with_modification`]), the alternate
/// result (`InjuryContext::modified_injury_context`). `None`: an outcome or a pair that is not
/// held: a chainsaw, a defender with Dwarfen Grit or a property that ignores the first armour
/// break or prevents armour or injury modifications.
pub fn handle_block_modified<D: Dice>(ctx: &mut Ctx<D>, attacker: Slot, defender: Slot, mode: ApothecaryMode) -> Option<(Injury, Option<Injury>)> {
    if attacker as usize >= SLOTS || defender as usize >= SLOTS {
        return None;
    }
    let a = &ctx.pos.players[attacker as usize];
    let d = &ctx.pos.players[defender as usize];
    // Ball & Chain (`placedProneCausesInjuryRoll`, `convertStunToKO`): held here (below).
    let ball_and_chain = d.has_prop(prop::PLACED_PRONE_CAUSES_INJURY_ROLL);
    let convert_stun = d.has_prop(prop::CONVERT_STUN_TO_K_O);
    if unfielded_props(d) {
        return None;
    }
    // The attacker's injury modification (`modification_aware_handle_injury`): played here
    // when it gives no alternate context.
    // (Both always `Some` since m37.)
    let modification = modification_or_refuse(&ctx.pos, attacker, itype::BLOCK).unwrap_or(None);
    let av = ctx.pos.av(defender) as i32;
    // `find_armor_modifiers`: nothing of the attacker against a defender who ignores the
    // armour modifiers of skills; his Mighty Blow then goes on the injury roll.
    let ignores = ignores_skill_armour_modifiers(&ctx.pos, defender).unwrap_or(false);
    // `InjuryTypeBlock` REGULAR: the modifiers of a player of the other team only.
    let opponents = is_home_slot(attacker) != is_home_slot(defender);
    // The attacker's chainsaw is not allowed: it adds nothing, but his Claws do not apply
    // (`Claws::appliesToContext`). The chainsaw of the player who falls adds 3.
    let chainsaw = if !ignores && d.has_prop(prop::BLOCKS_LIKE_CHAINSAW) { CHAINSAW } else { 0 };
    let claws = !ignores && opponents && a.has_skill(SkillId::Claw) && !a.has_prop(prop::BLOCKS_LIKE_CHAINSAW) && av > 8;
    let distracted = ctx.pos.board.state(attacker).is_some_and(|s| s.is_distracted());
    let mighty_blow = if opponents && a.has_skill(SkillId::MightyBlow) && !distracted { Some(a.mighty_blow as i32) } else { None };
    let no_stack = ctx.pos.g.options & crate::state::opt::CLAW_DOES_NOT_STACK != 0;
    let mb_stacks = ctx.pos.g.options & crate::state::opt::MB_STACKS_AGAINST_CHAINSAW != 0;
    // The attacker's modification against a defender whose armour is rolled: the whole
    // `modification_aware_handle_injury`, the alternate context with it.
    if let (Some(m), false) = (modification, ball_and_chain) {
        let f = BlockFacts {
            av,
            opponents,
            chainsaw: chainsaw != 0,
            claws,
            mighty_blow: mighty_blow.unwrap_or(0),
            ignores,
            no_stack,
            mb_stacks,
        };
        return block_with_modification(ctx, attacker, defender, mode, m, f, convert_stun);
    }
    // `handle_injury`: the type places a failed armour prone, so a Ball & Chain defender's
    // armour is broken before the type runs; `armour_roll` then draws nothing and no armour
    // modifier is used, so Mighty Blow goes on the injury roll.
    let (d1, d2) = if ball_and_chain { (0, 0) } else { (ctx.dice.d6(RollKind::Armour), ctx.dice.d6(RollKind::Armour)) };
    let sum = d1 + d2;
    // Mighty Blow goes on the armour roll whenever the dice alone did not break it, and then
    // not on the injury roll.
    // With each outcome: the armour modifiers left on the roll (`None`: Claws among them, or
    // not known after the dice alone broke it) and whether Mighty Blow is among them, which the
    // attacker's modification reads.
    let (broken, injury_modifier, on_armour, mb_on_armour) = if ball_and_chain {
        (true, mighty_blow.unwrap_or(0), Some(0), false)
    } else if sum >= av {
        (true, mighty_blow.unwrap_or(0), None, false)
    } else if ignores {
        (false, 0, Some(0), false)
    } else if chainsaw != 0 && !mb_stacks {
        // Without `mbStacksAgainstChainsaw` the chainsaw alone goes on the armour roll (of a
        // team-mate too), and Mighty Blow stays for the injury roll.
        (sum + chainsaw >= av, mighty_blow.unwrap_or(0), Some(chainsaw), false)
    } else if !opponents {
        // No modifier applies between team-mates, the chainsaw included.
        (false, 0, Some(0), false)
    } else if claws {
        // Claws alone first (armour above 8 breaks on 8): Mighty Blow then stays for the injury
        // roll. Else Mighty Blow joins the armour roll: with the Claws, or (`clawDoesNotStack`)
        // in their place, and only then with the chainsaw.
        match mighty_blow {
            _ if sum >= 8 => (true, mighty_blow.unwrap_or(0), None, false),
            _ if no_stack => (sum + mighty_blow.unwrap_or(0) + chainsaw >= av, 0, None, mighty_blow.is_some()),
            Some(value) => (sum + value >= 8, 0, None, true),
            None => (false, 0, None, false),
        }
    } else if chainsaw != 0 {
        // `handleChainsawAndMb`: the chainsaw first; Mighty Blow joins it only when that did
        // not break the armour, else it stays for the injury roll.
        match mighty_blow {
            _ if sum + chainsaw >= av => (true, mighty_blow.unwrap_or(0), Some(chainsaw), false),
            Some(value) => (sum + chainsaw + value >= av, 0, Some(chainsaw + value), true),
            None => (false, 0, Some(chainsaw), false),
        }
    } else if let Some(value) = mighty_blow {
        (sum + value >= av, 0, Some(value), true)
    } else {
        (false, 0, Some(0), false)
    };
    if let Some(m) = modification {
        let facts = ArmourFacts {
            dice: if ball_and_chain { None } else { Some((d1, d2)) },
            broken,
            modifier: on_armour,
            mighty_blow: mb_on_armour,
            ignores,
        };
        if armour_may_fire(&ctx.pos, m, itype::BLOCK, attacker, defender, mode, facts) {
            // (m37 round 6, class a) Only a Ball & Chain defender's block reaches here (the others
            // went to `block_with_modification`): no armour dice, the armour broken, no Mighty
            // Blow on it. Of the modifications valid for a block, Old Pro wants dice, Crushing
            // Blow a held armour or Mighty Blow on it, Ram, the Scourges, Slayer and Krump and
            // Smash a held armour, Brutal Block and Savage Mauling none: none fires.
            debug_assert!(false, "an armour modification on a Ball & Chain defender's broken armour");
            return None;
        }
    }
    let fallen = Injury { defender, mode, attacker, kind: kind::BLOCK, ..Injury::FALL };
    // The report data (recording only): the armour roll's dice and modifiers.
    let f = BlockFacts { av, opponents, chainsaw: chainsaw != 0, claws, mighty_blow: mighty_blow.unwrap_or(0), ignores, no_stack, mb_stacks };
    let (armour_dice, armour_mods) = if D::RECORDS && !ball_and_chain { (Some((d1, d2)), block_armour_list(&f, (d1, d2))) } else { (None, 0) };
    let rolls = |injury, injury_mods, cas| Rolls {
        kind: kind::BLOCK,
        ty: crate::report::ity::BLOCK,
        alt: 0,
        armour: armour_dice,
        armour_mods,
        injury,
        injury_mods,
        cas,
    };
    if !broken {
        report_rolls(ctx, defender, mode, rolls(None, 0, CasRoll::default()));
        return Some((fallen, None));
    }
    // (A Ball & Chain defender's armour was not rolled: no Dwarfen Grit.)
    if !ball_and_chain && grit_blocks(&ctx.pos, defender) {
        return None;
    }
    let d1 = ctx.dice.d6(RollKind::Injury);
    let d2 = ctx.dice.d6(RollKind::Injury);
    let total = d1 + d2 + injury_modifier;
    let (base, cas) = injury_or_casualty_full(ctx, defender, total);
    let mut own = rolls(Some((d1, d2)), 0, cas);
    if D::RECORDS {
        own.injury_mods = block_injury_list(&ctx.pos.players[defender as usize], &f, armour_mods, total);
    }
    let injury = Injury { base, armor_broken: true, ..fallen };
    // (A modification here is a Ball & Chain defender's: the others went to
    // `block_with_modification`.) Its `modify_injury`, the alternate result with it, as
    // `block_with_modification` plays it. Only the modifications valid for a block reach here
    // (`unused_modification` with `itype::BLOCK`; Dwarfen Grit is filtered out), and
    // [`block_injury_alternate`] gives the others none.
    let mut modified = None;
    let mut alt_rolls = None;
    if let Some(m) = modification {
        debug_assert!(MODIFICATIONS.iter().any(|(s, t)| *s == m && t & itype::BLOCK != 0));
        let tz = acting_has_tacklezones(&ctx.pos);
        (modified, alt_rolls) = block_injury_alternate(ctx, m, injury, (d1, d2), total, injury_modifier, opponents, tz, &own);
    }
    report_rolls(ctx, defender, mode, own);
    if let Some(r) = alt_rolls {
        report_rolls(ctx, defender, mode, r);
    }
    let injury = evaluate_converting(&ctx.pos, injury, convert_stun, ball_and_chain);
    let modified = modified.map(|alt| evaluate_converting(&ctx.pos, Injury { request: false, ..alt }, convert_stun, ball_and_chain));
    Some((injury, modified))
}

/// The index of `Scalars::modified` that holds the alternate result of a drop-player context
/// of `mode`: 0 for DEFENDER, 1 for ATTACKER, `None` for the others (which have none).
pub const fn modified_index(mode: ApothecaryMode) -> Option<usize> {
    match mode {
        ApothecaryMode::Defender => Some(0),
        ApothecaryMode::Attacker => Some(1),
        _ => None,
    }
}

/// The armour modifiers of a block's injury context (`InjuryContext::armor_modifiers`, a set
/// by name): Claws (worth 0; they cap the armour at 8 for `recalc_armor_broken_claws_aware`),
/// Mighty Blow (its value; 0 = not there), the defender's chainsaw (3), and the modification's
/// own modifier (`skill_armour_modifiers`: Crushing Blow, Ram, Slayer +1, the Scourges +1 or +2
/// against a Dwarf; 0 = not there).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct BlockArmour {
    pub claws: bool,
    pub mighty_blow: i32,
    pub chainsaw: bool,
    pub skill: i32,
}

impl BlockArmour {
    pub const NONE: BlockArmour = BlockArmour { claws: false, mighty_blow: 0, chainsaw: false, skill: 0 };

    const fn sum(self) -> i32 {
        self.mighty_blow + if self.chainsaw { CHAINSAW } else { 0 } + self.skill
    }

    /// `recalc_armor_broken_claws_aware` (the block's own armour roll): Claws cap the armour at 8.
    const fn breaks_capped(self, dice: (i32, i32), av: i32) -> bool {
        let armour = if self.claws && av > 8 { 8 } else { av };
        dice.0 + dice.1 + self.sum() >= armour
    }

    /// `recalc_armor_broken` (the modification's own check, `DiceInterpreter.isArmourBroken`
    /// without the Claws cap).
    const fn breaks(self, dice: (i32, i32), av: i32) -> bool {
        dice.0 + dice.1 + self.sum() >= av
    }
}

/// What `InjuryTypeBlock` (REGULAR, the attacker's chainsaw not allowed) reads of the two
/// players for its rolls.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BlockFacts {
    /// `armour_with_modifiers` of the defender.
    pub av: i32,
    /// The two players are on different teams.
    pub opponents: bool,
    /// The defender blocks like a chainsaw and does not ignore skill modifiers.
    pub chainsaw: bool,
    /// The factory gives Claws (an opponent with Claws, no chainsaw, armour above 8, the
    /// defender not ignoring skill modifiers).
    pub claws: bool,
    /// The value of the attacker's Mighty Blow (an opponent, not distracted); 0 = none.
    pub mighty_blow: i32,
    /// The defender ignores the armour modifiers of skills (the factory gives nothing then).
    pub ignores: bool,
    /// The options `clawDoesNotStack` and `mbStacksAgainstChainsaw`.
    pub no_stack: bool,
    pub mb_stacks: bool,
}

/// `InjuryTypeBlock::armour_roll` past the dice (the `roll` flag only says whether the dice are
/// new), on a context whose armour is not broken: the chainsaw, then (opponents, not broken by
/// what the context holds) the factory's Claws and Mighty Blow, as the engine adds them to
/// `mods` (a set) and clears it. The armour broke.
pub fn block_armour(f: &BlockFacts, dice: (i32, i32), mods: &mut BlockArmour) -> bool {
    block_armour_listed(f, dice, mods, &mut 0)
}

/// [`block_armour`], keeping `list`, the context's armour modifiers as the report names them
/// (`report::imod`, in the order the engine adds them; report data): the chainsaw; Claws, then
/// Mighty Blow, or (`clawDoesNotStack`) cleared, Mighty Blow and the chainsaw, Claws alone again
/// when that held; the chainsaw, then (`handleChainsawAndMb`) cleared, the chainsaw, Mighty Blow
/// when that held; Iron Hard Skin's marker (the factory's for a defender who ignores the armour
/// modifiers of skills).
pub fn block_armour_listed(f: &BlockFacts, dice: (i32, i32), mods: &mut BlockArmour, list: &mut u64) -> bool {
    use crate::report::{imod, mods_add};
    let av = f.av;
    let mut broken = mods.breaks_capped(dice, av);
    if f.chainsaw && !f.mb_stacks {
        mods.chainsaw = true;
        *list = mods_add(*list, imod::CHAINSAW);
        return mods.breaks_capped(dice, av);
    }
    if broken || !f.opponents {
        return broken;
    }
    let mb = if f.ignores { 0 } else { f.mighty_blow };
    if f.claws {
        mods.claws = true;
        *list = mods_add(*list, imod::CLAWS);
        broken = mods.breaks_capped(dice, av);
        if !broken {
            if f.no_stack {
                *mods = BlockArmour { mighty_blow: mb, chainsaw: f.chainsaw, ..BlockArmour::NONE };
                *list = 0;
                if mb != 0 {
                    *list = mods_add(*list, imod::MIGHTY_BLOW);
                }
                if f.chainsaw {
                    *list = mods_add(*list, imod::CHAINSAW);
                }
                broken = mods.breaks_capped(dice, av);
                if !broken && !f.chainsaw {
                    *mods = BlockArmour { claws: true, ..BlockArmour::NONE };
                    *list = mods_add(0, imod::CLAWS);
                }
            } else if mb != 0 {
                mods.mighty_blow = mb;
                *list = mods_add(*list, imod::MIGHTY_BLOW);
            }
            broken = mods.breaks_capped(dice, av);
        }
    } else {
        if f.chainsaw {
            mods.chainsaw = true;
            *list = mods_add(*list, imod::CHAINSAW);
        }
        if f.chainsaw && mb != 0 {
            // `handleChainsawAndMb`: cleared, the chainsaw alone, Mighty Blow when that held.
            *mods = BlockArmour { chainsaw: true, ..BlockArmour::NONE };
            *list = mods_add(0, imod::CHAINSAW);
            if !mods.breaks_capped(dice, av) {
                mods.mighty_blow = mb;
                *list = mods_add(*list, imod::MIGHTY_BLOW);
            }
        } else if mb != 0 {
            mods.mighty_blow = mb;
            *list = mods_add(*list, imod::MIGHTY_BLOW);
        } else if f.ignores {
            *list = mods_add(*list, imod::IRON_HARD_SKIN);
        }
        broken = mods.breaks_capped(dice, av);
    }
    broken
}

/// Report data: the armour modifier list of a block's armour roll with fresh `dice` on a
/// context without modifiers ([`block_armour_listed`]).
fn block_armour_list(f: &BlockFacts, dice: (i32, i32)) -> u64 {
    let mut list = 0;
    let mut mods = BlockArmour::NONE;
    block_armour_listed(f, dice, &mut mods, &mut list);
    list
}

/// Report data: the injury modifier list of `InjuryTypeBlock::injury_roll` (`armour` the armour
/// modifier list, `total` the injury total): the defender's Stunty (no niggling injury modifier
/// in bb2025), the attacker's Mighty Blow (opponents, not on the armour), Thick Skull when it
/// changed the total.
fn block_injury_list(p: &PlayerData, f: &BlockFacts, armour: u64, total: i32) -> u64 {
    use crate::report::{imod, mods_add};
    let mut m = 0;
    if p.has_skill(SkillId::Stunty) {
        m = mods_add(m, imod::STUNTY);
    }
    let mb_on_armour = (0..4).any(|i| (armour >> (8 * i)) as u8 == imod::MIGHTY_BLOW);
    if f.opponents && f.mighty_blow != 0 && !mb_on_armour {
        m = mods_add(m, imod::MIGHTY_BLOW);
    }
    thick_skull_mod(m, p, total)
}

/// `InjuryTypeBlock::injury_roll`'s modifiers: the attacker's Mighty Blow (an opponent) unless
/// it is among the context's armour modifiers (`affectsEitherArmourOrInjuryOnBlock`).
const fn block_injury_modifier(f: &BlockFacts, mods: BlockArmour) -> i32 {
    if f.opponents && mods.mighty_blow == 0 {
        f.mighty_blow
    } else {
        0
    }
}

/// `interpret_injury_roll` (bb2025) of an injury total: the injury, `None` for a casualty whose
/// kind the casualty roll gives (a Stunty player's 9 is BADLY HURT without it).
fn injury_of_total(p: &PlayerData, total: i32) -> Option<u32> {
    let stunty = p.has_skill(SkillId::Stunty);
    let thick_skull = p.has_skill(SkillId::ThickSkull);
    if total == 7 && stunty {
        return Some(if thick_skull { STUNNED } else { KNOCKED_OUT });
    }
    if total == 8 && thick_skull && !stunty {
        return Some(STUNNED);
    }
    if total == 9 && stunty {
        return Some(BADLY_HURT);
    }
    if total > 9 {
        return None;
    }
    Some(if total > 7 { KNOCKED_OUT } else { STUNNED })
}

/// `interpret_and_set_injury`: the injury of a total, the casualty roll for a casualty.
/// (Always `Some`, see [`injury_or_casualty`].)
fn injury_with_casualty<D: Dice>(ctx: &mut Ctx<D>, defender: Slot, total: i32) -> Option<u32> {
    Some(injury_or_casualty(ctx, defender, total))
}

/// [`injury_with_casualty`], total.
fn injury_or_casualty<D: Dice>(ctx: &mut Ctx<D>, defender: Slot, total: i32) -> u32 {
    injury_or_casualty_full(ctx, defender, total).0
}

/// [`injury_or_casualty`] with the casualty dice ([`CasRoll::default`] when none were rolled).
fn injury_or_casualty_full<D: Dice>(ctx: &mut Ctx<D>, defender: Slot, total: i32) -> (u32, CasRoll) {
    match injury_of_total(&ctx.pos.players[defender as usize], total) {
        Some(s) => (s, CasRoll::default()),
        None => casualty_full(ctx, defender),
    }
}

/// The value of the modification's own armour modifier (`skill_armour_modifiers`) and injury
/// modifier (`skill_injury_modifiers`) against `defender`: the Scourges 2 against a Dwarf
/// (`defender_is_dwarf`, by keyword without case), else 1. Always `Some` since m37: "Dwarf" in
/// any case is the official keyword, always held (as [`is_big_guy`]).
fn skill_modifier(pos: &Position, m: SkillId, defender: Slot) -> Option<i32> {
    let dwarf = pos.players[defender as usize].keywords >> crate::state::keyword::DWARF & 1 == 1;
    Some(if dwarf && matches!(m, SkillId::DwarfenScourge | SkillId::DwarvenScourge) { 2 } else { 1 })
}

/// `modification_aware_handle_injury` for `InjuryTypeBlock` with the attacker's modification
/// `m` (Old Pro, Crushing Blow, Ram, the Scourges, Slayer, Krump and Smash, Brutal Block,
/// Savage Mauling), the defender's armour rolled (not a Ball & Chain player). In the engine's
/// order:
///
/// 1. the armour roll (**D6, D6**, [`block_armour`]);
/// 2. `modify_armour` (nothing against a defender who ignores skill modifiers): Old Pro
///    (`OldProModification`: Pro available for the attacker; the armour broke exactly when the
///    injury is self-inflicted, a team-mate; the lower die (the higher when self-inflicted) made
///    a 6 (a 1) would change that: that die is re-rolled, **D6**, on a context without
///    modifiers); Crushing Blow (opponents, the acting player with tacklezones, the armour held
///    or Mighty Blow on it, which is taken off; +1 breaks it: a context with the +1 alone);
///    Ram, the Scourges, Slayer (`AvOrInjModification`: opponents, tacklezones, the armour held,
///    Slayer against a Big Guy; the same); Krump and Smash (opponents, the armour held: both dice
///    re-rolled, **D6, D6**, the context's modifiers kept);
/// 3. the defender's Dwarfen Grit after a broken armour without an alternate (refused);
/// 4. a fired armour modification: the alternate's armour again on its dice and modifiers
///    ([`block_armour`]); broken, its injury roll (**D6, D6**, the casualty dice); else PRONE;
/// 5. the original: held PRONE; broken, its injury roll (**D6, D6**, Mighty Blow unless on the
///    armour), then `modify_injury`: Ram, the Scourges, Slayer, Brutal Block (opponents, not a
///    casualty, tacklezones, Slayer against a Big Guy: the modifier changes the injury) and
///    Savage Mauling (not a casualty, or a team-mate with the acting player's tacklezones: the
///    injury dice re-rolled, **D6, D6**); the alternate's casualty dice;
/// 6. `evaluate_injury_context` of both.
///
/// Since m37 `None` only for the defender's unused Dwarfen Grit after a broken armour without an
/// alternate (the coach's choice; no bb2025 position or star has the skill, so the entry
/// refuses a team with it).
pub fn block_with_modification<D: Dice>(
    ctx: &mut Ctx<D>,
    attacker: Slot,
    defender: Slot,
    mode: ApothecaryMode,
    m: SkillId,
    f: BlockFacts,
    convert_stun: bool,
) -> Option<(Injury, Option<Injury>)> {
    let av = f.av;
    let dice = (ctx.dice.d6(RollKind::Armour), ctx.dice.d6(RollKind::Armour));
    let mut mods = BlockArmour::NONE;
    // Report data: the armour modifier lists of the context and of the alternate.
    let mut list = 0;
    let mut alt_list = 0;
    let broken = block_armour_listed(&f, dice, &mut mods, &mut list);
    let tz = acting_has_tacklezones(&ctx.pos);
    // `modify_armour`: the alternate's dice and armour modifiers.
    let mut alternate: Option<((i32, i32), BlockArmour)> = None;
    if !f.ignores {
        match m {
            SkillId::OldPro => {
                // `is_self_inflicted`: a team-mate hurt (a block is no lash-out).
                let self_inflicted = !f.opponents;
                if broken == self_inflicted && crate::reroll::pro_available(&ctx.pos, attacker) == Some(true) {
                    let first = (dice.0 < dice.1) != self_inflicted;
                    let forced = if self_inflicted { 1 } else { 6 };
                    let tried = if first { (forced, dice.1) } else { (dice.0, forced) };
                    // `armourModificationCantHelp`, on the context's modifiers.
                    if mods.breaks(tried, av) != self_inflicted {
                        let die = ctx.dice.d6(RollKind::Armour);
                        let new = if first { (die, dice.1) } else { (dice.0, die) };
                        alternate = Some((new, BlockArmour::NONE));
                        if D::RECORDS {
                            let old = if first { dice.0 } else { dice.1 };
                            let player = if self_inflicted { defender } else { attacker };
                            ctx.dice.report(crate::report::Rep::OldProDice { defender, mode, player, old: old as i8, new: die as i8, self_inflicted });
                        }
                    }
                }
            }
            SkillId::CrushingBlow | SkillId::Ram | SkillId::DwarfenScourge | SkillId::DwarvenScourge | SkillId::Slayer
                if f.opponents =>
            {
                let tried = match m {
                    SkillId::CrushingBlow => (!broken || mods.mighty_blow != 0) && tz,
                    SkillId::Slayer => !broken && tz && is_big_guy(&ctx.pos.players[defender as usize]) == Some(true),
                    _ => !broken && tz,
                };
                if tried {
                    let value = skill_modifier(&ctx.pos, m, defender).unwrap_or(1);
                    let mut prepared = mods;
                    if m == SkillId::CrushingBlow && broken {
                        prepared.mighty_blow = 0;
                    }
                    prepared.skill = value;
                    if prepared.breaks(dice, av) {
                        alternate = Some((dice, BlockArmour { skill: value, ..BlockArmour::NONE }));
                        alt_list = crate::report::mods_add(0, skill_armour_code(m));
                    }
                }
            }
            SkillId::KrumpAndSmash if f.opponents && !broken => {
                let new = (ctx.dice.d6(RollKind::Armour), ctx.dice.d6(RollKind::Armour));
                alternate = Some((new, mods));
                alt_list = list;
            }
            _ => {}
        }
    }
    if alternate.is_none() && broken && grit_blocks(&ctx.pos, defender) {
        return None;
    }
    let fallen = Injury { defender, mode, attacker, kind: kind::BLOCK, ..Injury::FALL };
    let rolls = |alt, armour, armour_mods, injury, injury_mods, cas| Rolls {
        kind: kind::BLOCK,
        ty: crate::report::ity::BLOCK,
        alt,
        armour: Some(armour),
        armour_mods,
        injury,
        injury_mods,
        cas,
    };
    let mut modified = None;
    let mut alt_rolls = None;
    if let Some((alt_dice, mut alt_mods)) = alternate {
        let alt_broken = block_armour_listed(&f, alt_dice, &mut alt_mods, &mut alt_list);
        modified = Some(if alt_broken {
            let i1 = ctx.dice.d6(RollKind::Injury);
            let i2 = ctx.dice.d6(RollKind::Injury);
            let total = i1 + i2 + block_injury_modifier(&f, alt_mods);
            let (base, cas) = injury_or_casualty_full(ctx, defender, total);
            if D::RECORDS {
                let mods = block_injury_list(&ctx.pos.players[defender as usize], &f, alt_list, total);
                alt_rolls = Some(rolls(1, alt_dice, alt_list, Some((i1, i2)), mods, cas));
            }
            Injury { base, armor_broken: true, ..fallen }
        } else {
            alt_rolls = Some(rolls(1, alt_dice, alt_list, None, 0, CasRoll::default()));
            fallen
        });
    }
    let mut injury = fallen;
    let mut own = rolls(0, dice, list, None, 0, CasRoll::default());
    if broken {
        let modifier = block_injury_modifier(&f, mods);
        let d1 = ctx.dice.d6(RollKind::Injury);
        let d2 = ctx.dice.d6(RollKind::Injury);
        let total = d1 + d2 + modifier;
        let (base, cas) = injury_or_casualty_full(ctx, defender, total);
        if D::RECORDS {
            let mods = block_injury_list(&ctx.pos.players[defender as usize], &f, list, total);
            own = rolls(0, dice, list, Some((d1, d2)), mods, cas);
        }
        injury = Injury { base, armor_broken: true, ..fallen };
        // `modify_injury` (no armour modification of these fires on a broken armour, so the
        // context is a new one: the original's dice and modifiers).
        if modified.is_none() {
            let (alt, rolls2) = block_injury_alternate(ctx, m, injury, (d1, d2), total, modifier, f.opponents, tz, &own);
            modified = alt;
            alt_rolls = rolls2;
        }
    }
    report_rolls(ctx, defender, mode, own);
    if let Some(r) = alt_rolls {
        report_rolls(ctx, defender, mode, r);
    }
    let injury = evaluate_converting(&ctx.pos, injury, convert_stun, false);
    let modified = modified.map(|alt| evaluate_converting(&ctx.pos, Injury { request: false, ..alt }, convert_stun, false));
    Some((injury, modified))
}

/// `modify_injury` of the attacker's modification `m` on a block's broken armour, after the
/// injury roll of `total` (the dice and `modifier`) gave `injury`: Ram, the Scourges, Slayer,
/// Brutal Block (opponents, not a casualty, the acting player with tacklezones, Slayer against
/// a Big Guy: the modifier changes the injury, the casualty dice for a casualty) and Savage
/// Mauling (not a casualty, or a team-mate with the acting player's tacklezones: the injury
/// dice re-rolled, **D6, D6**, then the casualty dice). The alternate result, `None` when there
/// is none (every case decided since m37: the keywords are held, see [`is_big_guy`]).
///
/// With the report data of the alternate (when the dice record): the
/// context's (`own`, its injury `dice`) copied, the injury modification's (`alt` 2): the skill's
/// injury modifier added and the injury interpreted again (Thick Skull when it changed the
/// total), or the injury dice re-rolled (Savage Mauling); its own casualty dice.
#[allow(clippy::too_many_arguments)]
fn block_injury_alternate<D: Dice>(
    ctx: &mut Ctx<D>,
    m: SkillId,
    injury: Injury,
    dice: (i32, i32),
    total: i32,
    modifier: i32,
    opponents: bool,
    tz: bool,
    own: &Rolls,
) -> (Option<Injury>, Option<Rolls>) {
    let defender = injury.defender;
    let casualty = injury.is_casualty();
    let copy = |injury, injury_mods, cas| Rolls { alt: 2, injury, injury_mods, cas, ..*own };
    match m {
        SkillId::Ram | SkillId::DwarfenScourge | SkillId::DwarvenScourge | SkillId::Slayer | SkillId::BrutalBlock
            if opponents && !casualty && tz =>
        {
            let big_guy = m != SkillId::Slayer || is_big_guy(&ctx.pos.players[defender as usize]) == Some(true);
            if big_guy {
                let value = if m == SkillId::BrutalBlock { 1 } else { skill_modifier(&ctx.pos, m, defender).unwrap_or(1) };
                let again = injury_of_total(&ctx.pos.players[defender as usize], total + value);
                if again != Some(injury.base) {
                    let (alt_base, cas) = injury_or_casualty_full(ctx, defender, total + value);
                    let mut rolls = None;
                    if D::RECORDS {
                        let code = match m {
                            SkillId::Ram => crate::report::imod::RAM,
                            SkillId::Slayer => crate::report::imod::SLAYER,
                            SkillId::BrutalBlock => crate::report::imod::BRUTAL_BLOCK,
                            _ => crate::report::imod::DWARFEN_SCOURGE,
                        };
                        let mods = crate::report::mods_add(own.injury_mods, code);
                        let mods = thick_skull_mod(mods, &ctx.pos.players[defender as usize], total + value);
                        rolls = Some(copy(Some(dice), mods, cas));
                    }
                    return (Some(Injury { base: alt_base, ..injury }), rolls);
                }
            }
        }
        SkillId::SavageMauling if !casualty || (!opponents && tz) => {
            let n1 = ctx.dice.d6(RollKind::Injury);
            let n2 = ctx.dice.d6(RollKind::Injury);
            let (alt_base, cas) = injury_or_casualty_full(ctx, defender, n1 + n2 + modifier);
            let mut rolls = None;
            if D::RECORDS {
                let mods = thick_skull_mod(own.injury_mods, &ctx.pos.players[defender as usize], n1 + n2 + modifier);
                rolls = Some(copy(Some((n1, n2)), mods, cas));
            }
            return (Some(Injury { base: alt_base, ..injury }), rolls);
        }
        _ => {}
    }
    (None, None)
}

/// The armour modifier code of an armour modification's skill (`skill_armour_modifiers`).
fn skill_armour_code(m: SkillId) -> u8 {
    use crate::report::imod;
    match m {
        SkillId::CrushingBlow => imod::CRUSHING_BLOW,
        SkillId::Ram => imod::RAM,
        SkillId::Slayer => imod::SLAYER,
        SkillId::DwarfenScourge => imod::DWARFEN_SCOURGE,
        _ => imod::DWARVEN_SCOURGE,
    }
}

/// `evaluate_injury_context` with the defender's own properties: `convertStunToKO` makes a
/// STUNNED a KNOCKED_OUT first; a knocked-out Ball & Chain player (`placedProneCausesInjuryRoll`)
/// gets no apothecary.
/// (Always `Some`, see [`evaluate_converting`].)
fn evaluated_converting(pos: &Position, injury: Injury, convert_stun: bool, ball_and_chain: bool) -> Option<Injury> {
    Some(evaluate_converting(pos, injury, convert_stun, ball_and_chain))
}

/// [`evaluated_converting`], total.
fn evaluate_converting(pos: &Position, mut injury: Injury, convert_stun: bool, ball_and_chain: bool) -> Injury {
    if convert_stun && injury.base == STUNNED {
        injury.base = KNOCKED_OUT;
    }
    let mut injury = evaluate(pos, injury);
    if ball_and_chain && injury.base == KNOCKED_OUT {
        injury.request = false;
    }
    injury
}

/// `handle_injury` for `InjuryTypeStab` / `InjuryTypeStabForSpp` with injury modifiers
/// (`StabBehaviour`, apothecary mode DEFENDER): the stab of `attacker` on `defender`
/// (`injury_type_stab.rs`, `modification_aware_handle_injury`). The armour roll (**D6, D6**)
/// takes the attacker's armour modifiers for a stab (`ArmorModifierFactory` with `isStab`: of
/// the bb2025 skills only A Sneaky Pair; the Iron Hard Skin modifier is worth 0); armour the
/// dice did not break is a result without an injury (`saved_by_armour`: `pstate::UNKNOWN`), no
/// prone placement (`failed_armour_places_prone` is false). Broken: the injury roll with the
/// stab's injury modifiers (Stunty and Thick Skull as [`injury_roll`] applies them; Mighty
/// Blow and the other block modifiers do not apply to a stab).
///
/// `None`, no die drawn: an attacker with A Sneaky Pair (its modifier on the armour roll the
/// dice did not break, else on the injury roll) or an injury modification skill (Master
/// Assassin and the others: the alternate context); after a broken armour, the defender's
/// unused Dwarfen Grit (not fielded in bb2025); and as [`handle_fall`] for the outcome. A stab
/// adds no chainsaw; a Ball & Chain defender rolls his armour (no prone placement), his stun is
/// a knock-out without the apothecary. (A niggling injury: as [`handle_crowd_push`].)
pub fn handle_stab<D: Dice>(ctx: &mut Ctx<D>, attacker: Slot, defender: Slot) -> Option<Injury> {
    match handle_stab_modified(ctx, attacker, defender)? {
        (injury, None) => Some(injury),
        (_, Some(_)) => None,
    }
}

/// [`handle_stab`] with the attacker's Toxin Connoisseur (bb2025 `ToxinConnoisseurModification`:
/// valid for Stab and StabForSpp, `ADD_INJURY_MODIFIER`): after a broken armour and an injury
/// that is not a casualty, against an opponent, the injury total with the skill's +1
/// (`modify_injury_internal`) is interpreted again; when that changes the injury it is the
/// alternate result (`InjuryContext::modified_injury_context`, its casualty dice drawn after
/// the original's injury dice), which the drop-player context carries to
/// `StepHandleDropPlayerContext`. Both are evaluated as the block's are.
///
/// Master Assassin (bb2025 `MasterAssassinModification`, valid for Stab only): the armour the
/// dice did not break, against an opponent who does not ignore the armour modifiers of skills,
/// is rolled again into the alternate result (JD-007 is fixed at the newest revision: the
/// alternate's injury is interpreted on itself).
///
/// `None` as [`handle_stab`]; also A Sneaky Pair with a modification, and any other
/// modification.
pub fn handle_stab_modified<D: Dice>(ctx: &mut Ctx<D>, attacker: Slot, defender: Slot) -> Option<(Injury, Option<Injury>)> {
    stab_modified(ctx, attacker, defender, 0)
}

/// [`handle_stab_modified`]; `rec_kind` (not 0): the kind the caller gives the result, under
/// which the report data is recorded.
pub(crate) fn stab_modified<D: Dice>(ctx: &mut Ctx<D>, attacker: Slot, defender: Slot, rec_kind: u8) -> Option<(Injury, Option<Injury>)> {
    debug_assert!((attacker as usize) < SLOTS && (defender as usize) < SLOTS, "a stab without its players");
    let a = &ctx.pos.players[attacker as usize];
    // The stab does not place a failed armour prone: a Ball & Chain defender rolls his armour;
    // `convertStunToKO` and the apothecary as [`handle_fall`].
    let (ball_and_chain, convert_stun) = ball_and_chain_props(&ctx.pos.players[defender as usize])?;
    // A Sneaky Pair (bb2025, 12-26): `stab_armour_roll` holds the +1 back for a second pass
    // after the roll; not spent there, it goes on the injury roll. Not with a modification.
    let sneaky = a.has_skill(SkillId::ASneakyPair) && partner_marks_defender(&ctx.pos, defender);
    let k = if a.has_prop(prop::GRANTS_SPP_FROM_SPECIAL_ACTIONS_CAS) { kind::STAB_FOR_SPP } else { kind::STAB };
    let t = if k == kind::STAB_FOR_SPP { itype::STAB_FOR_SPP } else { itype::STAB };
    let (toxin, assassin) = match modification_or_refuse(&ctx.pos, attacker, t)? {
        None => (false, false),
        Some(SkillId::ToxinConnoisseur) => (true, false),
        Some(SkillId::MasterAssassin) => (false, true),
        // (m37 round 6, class c) The other modifications valid for a stab are Old Pro and
        // Savage Mauling, which the entry refuses on a stabber (`entry::player_gate`: they are
        // star rules, no bb2025 star has them with Stab, and the Stiletto prayer gives Stab to
        // non-stars only).
        Some(_) => {
            debug_assert!(false, "Old Pro or Savage Mauling on a stabber is refused at entry (entry::class_c)");
            return None;
        }
    };
    if sneaky && (toxin || assassin) {
        // (m37 round 6, class c) A Sneaky Pair is a star rule (Dribl and Drull), never learnt.
        debug_assert!(false, "A Sneaky Pair with Toxin Connoisseur or Master Assassin is refused at entry (entry::class_c)");
        return None;
    }
    // `find_armor_modifiers` gives nothing but Iron Hard Skin's marker against it.
    let sneaky_armour = if sneaky { !ignores_skill_armour_modifiers(&ctx.pos, defender)? } else { false };
    let stabbed = Injury { defender, mode: ApothecaryMode::Defender, attacker, kind: k, ..Injury::FALL };
    let mut sneaky_injury = sneaky as i32;
    let a1 = ctx.dice.d6(RollKind::Armour);
    let a2 = ctx.dice.d6(RollKind::Armour);
    let av = ctx.pos.av(defender) as i32;
    let mut broken = a1 + a2 >= av;
    // The report's armour modifiers (`stab_armour_roll`): Iron Hard Skin's marker; A Sneaky Pair
    // when the dice did not break the armour.
    let mut armour_mods = if D::RECORDS && special_effect_marker(&ctx.pos, defender) {
        crate::report::mods_add(0, crate::report::imod::IRON_HARD_SKIN)
    } else {
        0
    };
    if !broken && sneaky_armour {
        broken = a1 + a2 + 1 >= av;
        sneaky_injury = 0;
        armour_mods = crate::report::mods_add(armour_mods, crate::report::imod::A_SNEAKY_PAIR);
    }
    let ty = if k == kind::STAB_FOR_SPP { crate::report::ity::STAB_FOR_SPP } else { crate::report::ity::STAB };
    let rk = if rec_kind != 0 { rec_kind } else { k };
    let rolls = |armour, armour_mods, injury, injury_mods, cas, alt| Rolls { kind: rk, ty, alt, armour: Some(armour), armour_mods, injury, injury_mods, cas };
    if !broken {
        if D::RECORDS {
            report_rolls(ctx, defender, ApothecaryMode::Defender, rolls((a1, a2), armour_mods, None, 0, CasRoll::default(), 0));
        }
        let saved = evaluated(&ctx.pos, Injury { base: UNKNOWN, ..stabbed })?;
        // Master Assassin (`RerollArmourModification`): against an opponent who does not
        // ignore the armour modifiers of skills, the armour the dice did not break is rolled
        // again (**D6, D6**) into the alternate context, which is evaluated as the stab is
        // (broken: its injury roll; JD-007 fixed at the newest revision). The original stays
        // saved; Dwarfen Grit does not come in (the modification fired).
        if assassin && is_home_slot(attacker) != is_home_slot(defender) && !ignores_skill_armour_modifiers(&ctx.pos, defender)? {
            let r1 = ctx.dice.d6(RollKind::Armour);
            let r2 = ctx.dice.d6(RollKind::Armour);
            let alt = if r1 + r2 >= av {
                let n1 = ctx.dice.d6(RollKind::Injury);
                let n2 = ctx.dice.d6(RollKind::Injury);
                let (base, cas) = injury_or_casualty_full(ctx, defender, n1 + n2);
                if D::RECORDS {
                    let mods = plain_injury_mods(0, &ctx.pos.players[defender as usize], n1 + n2);
                    report_rolls(ctx, defender, ApothecaryMode::Defender, rolls((r1, r2), armour_mods, Some((n1, n2)), mods, cas, 1));
                }
                Injury { base, armor_broken: true, ..stabbed }
            } else {
                if D::RECORDS {
                    report_rolls(ctx, defender, ApothecaryMode::Defender, rolls((r1, r2), armour_mods, None, 0, CasRoll::default(), 1));
                }
                Injury { base: UNKNOWN, ..stabbed }
            };
            return Some((saved, Some(evaluated_converting(&ctx.pos, Injury { request: false, ..alt }, convert_stun, ball_and_chain)?)));
        }
        return Some((saved, None));
    }
    if grit_blocks(&ctx.pos, defender) {
        return None;
    }
    let d1 = ctx.dice.d6(RollKind::Injury);
    let d2 = ctx.dice.d6(RollKind::Injury);
    let total = d1 + d2 + sneaky_injury;
    let (base, cas) = injury_or_casualty_full(ctx, defender, total);
    let injury = Injury { base, armor_broken: true, ..stabbed };
    let own_mods = if D::RECORDS {
        let m = if sneaky_injury != 0 { crate::report::mods_add(0, crate::report::imod::A_SNEAKY_PAIR) } else { 0 };
        plain_injury_mods(m, &ctx.pos.players[defender as usize], total)
    } else {
        0
    };
    if D::RECORDS {
        report_rolls(ctx, defender, ApothecaryMode::Defender, rolls((a1, a2), armour_mods, Some((d1, d2)), own_mods, cas, 0));
    }
    // `modify_injury`: not a casualty (`try_injury_modification`), opponents
    // (`allowed_for_attacker_and_defender_teams`), the +1 changes the injury.
    let mut modified = None;
    if toxin && !injury.is_casualty() && is_home_slot(attacker) != is_home_slot(defender) {
        let again = injury_of_total(&ctx.pos.players[defender as usize], total + 1);
        if again != Some(base) {
            let (alt_base, alt_cas) = injury_or_casualty_full(ctx, defender, total + 1);
            if D::RECORDS {
                let mods = crate::report::mods_add(own_mods, crate::report::imod::TOXIN_CONNOISSEUR);
                let mods = thick_skull_mod(mods, &ctx.pos.players[defender as usize], total + 1);
                report_rolls(ctx, defender, ApothecaryMode::Defender, rolls((a1, a2), armour_mods, Some((d1, d2)), mods, alt_cas, 2));
            }
            modified = Some(Injury { base: alt_base, ..injury });
        }
    }
    let injury = evaluated_converting(&ctx.pos, injury, convert_stun, ball_and_chain)?;
    let modified = match modified {
        Some(alt) => Some(evaluated_converting(&ctx.pos, Injury { request: false, ..alt }, convert_stun, ball_and_chain)?),
        None => None,
    };
    Some((injury, modified))
}

/// `handle_injury` for `StepTreacherous`'s `InjuryTypeStab(true, true)`: the plain stab of
/// [`handle_stab`] (always `InjuryTypeStab`, never the "for SPP" type) as the kind
/// [`kind::TREACHEROUS`]. `add_defender_chainsaw` adds the defender's Chainsaw (+3) to the armour
/// roll.
///
/// `None`, no die drawn: a defender with `blocksLikeChainsaw` (the +3 is not held), an attacker
/// with `grantsSppFromSpecialActionsCas` (`handle_stab` would make the "for SPP" kind), and as
/// [`handle_stab`].
pub fn handle_treacherous_stab<D: Dice>(ctx: &mut Ctx<D>, attacker: Slot, defender: Slot) -> Option<Injury> {
    if attacker as usize >= SLOTS || defender as usize >= SLOTS {
        return None;
    }
    if ctx.pos.players[defender as usize].has_prop(prop::BLOCKS_LIKE_CHAINSAW)
        || ctx.pos.players[attacker as usize].has_prop(prop::GRANTS_SPP_FROM_SPECIAL_ACTIONS_CAS)
    {
        return None;
    }
    match stab_modified(ctx, attacker, defender, kind::TREACHEROUS)? {
        (i, None) => Some(Injury { kind: kind::TREACHEROUS, ..i }),
        (_, Some(_)) => None,
    }
}

/// `handle_injury` for `InjuryTypeThenIStartedBlastin` (`StepThenIStartedBlastin::hit_player`:
/// no attacker, apothecary mode DEFENDER, `injury_type_then_i_started_blastin.rs`). The armour
/// roll (**D6, D6**, `do_armor_roll`) takes no modifier; armour the dice did not break is a
/// result without an injury (`saved_by_armour`: `pstate::UNKNOWN`), no prone placement
/// (`failed_armour_places_prone` is false). Broken: the injury roll with the defender's injury
/// modifiers alone (no attacker: Stunty and Thick Skull as [`injury_roll`] applies them). No
/// attacker and not a chainsaw or vomit: no injury modification but the defender's Dwarfen Grit.
///
/// A Ball & Chain defender rolls his armour (the type does not place a failed armour prone);
/// `convertStunToKO` and the apothecary as [`handle_fall`].
///
/// `None`: after a broken armour, the defender's unused Dwarfen Grit (not fielded in bb2025);
/// and as [`handle_fall`] for the outcome. (A niggling injury: as [`handle_crowd_push`].)
pub fn handle_blastin<D: Dice>(ctx: &mut Ctx<D>, defender: Slot) -> Option<Injury> {
    debug_assert!((defender as usize) < SLOTS, "a blast off the slots");
    let (ball_and_chain, convert_stun) = ball_and_chain_props(&ctx.pos.players[defender as usize])?;
    let hit = Injury { defender, mode: ApothecaryMode::Defender, kind: kind::BLASTIN, ..Injury::FALL };
    // The report (`report::ity::STARTED_BLASTIN`): `do_armor_roll` lists no modifier; the injury
    // modifiers of `find_injury_modifiers` without an attacker (Stunty), Thick Skull.
    let rolls = |armour, injury, injury_mods, cas| Rolls {
        kind: kind::BLASTIN,
        ty: crate::report::ity::STARTED_BLASTIN,
        alt: 0,
        armour: Some(armour),
        armour_mods: 0,
        injury,
        injury_mods,
        cas,
    };
    let (armour, broken) = plain_armour(ctx, defender);
    if !broken {
        report_rolls(ctx, defender, ApothecaryMode::Defender, rolls(armour, None, 0, CasRoll::default()));
        return evaluated(&ctx.pos, Injury { base: UNKNOWN, ..hit });
    }
    if grit_blocks(&ctx.pos, defender) {
        return None;
    }
    let (base, dice, cas) = injury_roll_full(ctx, defender, 0);
    if D::RECORDS {
        let mods = plain_injury_mods(0, &ctx.pos.players[defender as usize], dice.0 + dice.1);
        report_rolls(ctx, defender, ApothecaryMode::Defender, rolls(armour, Some(dice), mods, cas));
    }
    evaluated_converting(&ctx.pos, Injury { base, armor_broken: true, ..hit }, convert_stun, ball_and_chain)
}

/// `handle_injury` for the spiked ball (`StepCatchScatterThrowIn::handle_failed_catch`:
/// `InjuryTypeStab(true)` without an attacker, apothecary mode CATCHER) on the player under the
/// ball who failed to catch or pick it up. The armour roll (**D6, D6**, `stab_armour_roll` with no
/// attacker: no modifier, Iron Hard Skin's is worth 0) takes no modifier; armour the dice did not
/// break is a result without an injury (`saved_by_armour`: `pstate::UNKNOWN`), no prone placement.
/// Broken: the injury roll with the defender's injury modifiers alone (Stunty and Thick Skull as
/// [`injury_roll`] applies them). No attacker: no injury modification but the defender's Dwarfen
/// Grit. The kind is [`kind::STAB`] in the mode CATCHER, without an attacker.
///
/// A stab adds no chainsaw. A Ball & Chain defender rolls his armour (a stab does not place a
/// failed armour prone); `convertStunToKO` and the apothecary as [`handle_fall`].
///
/// `None`: after a broken armour, the defender's unused Dwarfen Grit (not fielded in bb2025);
/// and as [`handle_fall`] for the outcome.
pub fn handle_spiked_ball<D: Dice>(ctx: &mut Ctx<D>, defender: Slot) -> Option<Injury> {
    debug_assert!((defender as usize) < SLOTS, "a spiked ball off the slots");
    let (ball_and_chain, convert_stun) = ball_and_chain_props(&ctx.pos.players[defender as usize])?;
    let hit = Injury { defender, mode: ApothecaryMode::Catcher, kind: kind::STAB, ..Injury::FALL };
    // The report (`report::ity::STAB`): `stab_armour_roll` lists Iron Hard Skin's marker alone (as
    // the stab of an attacker does); the injury modifiers without an attacker (Stunty), Thick Skull.
    let armour_mods = if D::RECORDS && special_effect_marker(&ctx.pos, defender) {
        crate::report::mods_add(0, crate::report::imod::IRON_HARD_SKIN)
    } else {
        0
    };
    let rolls = |armour, injury, injury_mods, cas| Rolls {
        kind: kind::STAB,
        ty: crate::report::ity::STAB,
        alt: 0,
        armour: Some(armour),
        armour_mods,
        injury,
        injury_mods,
        cas,
    };
    let (armour, broken) = plain_armour(ctx, defender);
    if !broken {
        report_rolls(ctx, defender, ApothecaryMode::Catcher, rolls(armour, None, 0, CasRoll::default()));
        return evaluated(&ctx.pos, Injury { base: UNKNOWN, ..hit });
    }
    if grit_blocks(&ctx.pos, defender) {
        return None;
    }
    let (base, dice, cas) = injury_roll_full(ctx, defender, 0);
    if D::RECORDS {
        let mods = plain_injury_mods(0, &ctx.pos.players[defender as usize], dice.0 + dice.1);
        report_rolls(ctx, defender, ApothecaryMode::Catcher, rolls(armour, Some(dice), mods, cas));
    }
    evaluated_converting(&ctx.pos, Injury { base, armor_broken: true, ..hit }, convert_stun, ball_and_chain)
}

/// `handle_injury` for `InjuryTypeQuickBite` (`StepQuickBite`: the bite of `attacker` on the
/// catcher `defender`, apothecary mode QUICK_BITE, `injury_type_quick_bite.rs`). The armour roll
/// (**D6, D6**, `do_armor_roll`) takes no modifier; armour the dice did not break is a result
/// without an injury (`saved_by_armour`: `pstate::UNKNOWN`), no prone placement
/// (`failed_armour_places_prone` is false, so a Ball & Chain defender rolls his armour). Broken:
/// the injury roll with the injury modifiers of an attack that is no stab, foul or vomit: the
/// attacker's Mighty Blow (its value, unless he is distracted), Stunty and Thick Skull as
/// [`injury_roll`] applies them. No modification lists the type: only the defender's Dwarfen
/// Grit.
///
/// `None`, no die drawn: an attacker with Dirty Player, Lethal Flight or A Sneaky Pair (their
/// modifiers are not on this attack, but not checked here), a defender with a property
/// [`ball_and_chain_props`] does not hold; and as [`handle_fall`] for the outcome. (A niggling
/// injury: as [`handle_crowd_push`].)
pub fn handle_quick_bite<D: Dice>(ctx: &mut Ctx<D>, attacker: Slot, defender: Slot) -> Option<Injury> {
    if attacker as usize >= SLOTS || defender as usize >= SLOTS {
        return None;
    }
    let a = &ctx.pos.players[attacker as usize];
    if a.has_skill(SkillId::DirtyPlayer) || a.has_skill(SkillId::LethalFlight) || a.has_skill(SkillId::ASneakyPair) {
        return None;
    }
    let distracted = ctx.pos.board.state(attacker).is_some_and(|s| s.is_distracted());
    let mighty_blow = if a.has_skill(SkillId::MightyBlow) && !distracted { a.mighty_blow as i32 } else { 0 };
    let (ball_and_chain, convert_stun) = ball_and_chain_props(&ctx.pos.players[defender as usize])?;
    let bite = Injury { defender, mode: ApothecaryMode::QuickBite, attacker, kind: kind::QUICK_BITE, ..Injury::FALL };
    let (armour, broken) = plain_armour(ctx, defender);
    let rolls = |injury, injury_mods, cas| Rolls {
        kind: kind::QUICK_BITE,
        ty: crate::report::ity::QUICK_BITE,
        alt: 0,
        armour: Some(armour),
        armour_mods: 0,
        injury,
        injury_mods,
        cas,
    };
    if !broken {
        report_rolls(ctx, defender, ApothecaryMode::QuickBite, rolls(None, 0, CasRoll::default()));
        return evaluated(&ctx.pos, Injury { base: UNKNOWN, ..bite });
    }
    if grit_blocks(&ctx.pos, defender) {
        return None;
    }
    let (base, dice, cas) = injury_roll_full(ctx, defender, mighty_blow);
    if D::RECORDS {
        let m = if mighty_blow != 0 { crate::report::mods_add(0, crate::report::imod::MIGHTY_BLOW) } else { 0 };
        let mods = plain_injury_mods(m, &ctx.pos.players[defender as usize], dice.0 + dice.1 + mighty_blow);
        report_rolls(ctx, defender, ApothecaryMode::QuickBite, rolls(Some(dice), mods, cas));
    }
    evaluated_converting(&ctx.pos, Injury { base, armor_broken: true, ..bite }, convert_stun, ball_and_chain)
}

/// `do_armor_roll` without modifiers: the dice (**D6, D6**) and whether they broke the armour.
fn plain_armour<D: Dice>(ctx: &mut Ctx<D>, defender: Slot) -> ((i32, i32), bool) {
    let d1 = ctx.dice.d6(RollKind::Armour);
    let d2 = ctx.dice.d6(RollKind::Armour);
    ((d1, d2), d1 + d2 >= ctx.pos.av(defender) as i32)
}

/// The injury modifiers `m` (the attacker's) then the defender's Stunty, then Thick Skull when it
/// changed `total`.
fn plain_injury_mods(m: u64, p: &PlayerData, total: i32) -> u64 {
    let m = if p.has_skill(SkillId::Stunty) { crate::report::mods_add(m, crate::report::imod::STUNTY) } else { m };
    thick_skull_mod(m, p, total)
}

/// `handle_injury` for `InjuryTypeProjectileVomit` (`StepProjectileVomit`): the vomit of
/// `attacker` on `defender` in the mode DEFENDER, or on himself in the mode ATTACKER
/// (`defender == attacker`; SELF_INJURY_HAS_ATTACKER: the vomiter is his own attacker). The
/// armour roll (**D6, D6**, `do_armor_roll`) takes no modifier; armour the dice did not break
/// is a result without an injury (`saved_by_armour`: `pstate::UNKNOWN`), no prone placement.
/// Broken: the injury roll with the vomit's injury modifiers (`isVomitLike`: no skill modifier
/// of the attacker; Stunty and Thick Skull as [`injury_roll`] applies them).
///
/// `None`, no die drawn: an attacker with an injury modification skill (the alternate
/// context), a defender with a property [`ball_and_chain_props`] does not hold (the vomit adds
/// no armour modifier, so a chainsaw plays no part; a Ball & Chain defender rolls his armour,
/// the type does not place a failed armour prone); and as [`handle_fall`] for the outcome. (A
/// niggling injury: as [`handle_crowd_push`].)
pub fn handle_vomit<D: Dice>(ctx: &mut Ctx<D>, attacker: Slot, defender: Slot, mode: ApothecaryMode) -> Option<Injury> {
    if attacker as usize >= SLOTS || defender as usize >= SLOTS {
        return None;
    }
    let d = &ctx.pos.players[defender as usize];
    if modification_or_refuse(&ctx.pos, attacker, itype::PROJECTILE_VOMIT)?.is_some() {
        return None;
    }
    // The type does not place a failed armour prone: a Ball & Chain defender rolls his armour.
    let (ball_and_chain, convert_stun) = ball_and_chain_props(d)?;
    let hit = Injury { defender, mode, attacker, kind: kind::PROJECTILE_VOMIT, ..Injury::FALL };
    let (armour, broken) = plain_armour(ctx, defender);
    let rolls = |injury, injury_mods, cas| Rolls {
        kind: kind::PROJECTILE_VOMIT,
        ty: crate::report::ity::PROJECTILE_VOMIT,
        alt: 0,
        armour: Some(armour),
        armour_mods: 0,
        injury,
        injury_mods,
        cas,
    };
    if !broken {
        report_rolls(ctx, defender, mode, rolls(None, 0, CasRoll::default()));
        return evaluated(&ctx.pos, Injury { base: UNKNOWN, ..hit });
    }
    if grit_blocks(&ctx.pos, defender) {
        return None;
    }
    let (base, dice, cas) = injury_roll_full(ctx, defender, 0);
    if D::RECORDS {
        let mods = plain_injury_mods(0, &ctx.pos.players[defender as usize], dice.0 + dice.1);
        report_rolls(ctx, defender, mode, rolls(Some(dice), mods, cas));
    }
    evaluated_converting(&ctx.pos, Injury { base, armor_broken: true, ..hit }, convert_stun, ball_and_chain)
}

/// `handle_injury` for `InjuryTypeBreatheFire` (`StepBreatheFire`): the fire of `attacker` on
/// `defender` in the mode DEFENDER, or the breather's failure on himself in the mode ATTACKER
/// (`defender == attacker`; SELF_INJURY_HAS_ATTACKER: the breather is his own attacker). The
/// armour roll (**D6, D6**, `do_armor_roll`) takes no modifier; armour the dice did not break
/// places the player PRONE (`saved_by_armour`'s default). Broken: the injury roll with the
/// fire's injury modifiers (`isVomitLike`: no skill modifier of the attacker; Stunty and Thick
/// Skull as [`injury_roll`] applies them).
///
/// The mode DEFENDER with an attacker who has `grantsSppFromSpecialActionsCas` is the engine's
/// `InjuryTypeBreatheFireForSpp`, which rolls alike (m37 round 8: held as this kind).
///
/// `None`, no die drawn: a defender property [`ball_and_chain_props`] does not hold; after a
/// rolled, broken armour, the defender's unused Dwarfen Grit (not fielded in
/// bb2025); and as [`handle_fall`] for the outcome. (A niggling injury: as
/// [`handle_crowd_push`].)
///
/// The fire adds no armour modifier, so a chainsaw plays no part. A Ball & Chain defender (the
/// type places a failed armour prone, so `handle_injury` breaks his armour first, and
/// `armour_roll` rolls none on a broken one): no armour dice, the injury roll;
/// `convertStunToKO` and the apothecary as [`handle_fall`].
pub fn handle_breathe_fire<D: Dice>(ctx: &mut Ctx<D>, attacker: Slot, defender: Slot, mode: ApothecaryMode) -> Option<Injury> {
    debug_assert!((attacker as usize) < SLOTS && (defender as usize) < SLOTS, "a fire without its players");
    // (No modification but Dwarfen Grit lists "BreatheFire": the attacker brings none.)
    let (ball_and_chain, convert_stun) = ball_and_chain_props(&ctx.pos.players[defender as usize])?;
    // (m37 round 8) The "for SPP" type (`InjuryTypeBreatheFireForSpp`, an attacker with
    // `grantsSppFromSpecialActionsCas` in the mode DEFENDER) rolls as the plain one: the same
    // armour and injury rolls, modifiers and PRONE on held armour; only `is_worth_spps` (not
    // held) differs. It is held as the plain kind, as the chainsaw's is.
    let hit = Injury { defender, mode, attacker, kind: kind::BREATHE_FIRE, ..Injury::FALL };
    let for_spp = matches!(mode, ApothecaryMode::Defender)
        && ctx.pos.players[attacker as usize].has_prop(prop::GRANTS_SPP_FROM_SPECIAL_ACTIONS_CAS);
    let ty = if for_spp { crate::report::ity::BREATHE_FIRE_FOR_SPP } else { crate::report::ity::BREATHE_FIRE };
    let mut armour = None;
    if !ball_and_chain {
        let (dice, broken) = plain_armour(ctx, defender);
        armour = Some(dice);
        if !broken {
            if D::RECORDS {
                let rolls = Rolls { kind: kind::BREATHE_FIRE, ty, alt: 0, armour, armour_mods: 0, injury: None, injury_mods: 0, cas: CasRoll::default() };
                report_rolls(ctx, defender, mode, rolls);
            }
            return evaluated(&ctx.pos, hit);
        }
        if grit_blocks(&ctx.pos, defender) {
            return None;
        }
    }
    let (base, dice, cas) = injury_roll_full(ctx, defender, 0);
    if D::RECORDS {
        let mods = plain_injury_mods(0, &ctx.pos.players[defender as usize], dice.0 + dice.1);
        let rolls = Rolls { kind: kind::BREATHE_FIRE, ty, alt: 0, armour, armour_mods: 0, injury: Some(dice), injury_mods: mods, cas };
        report_rolls(ctx, defender, mode, rolls);
    }
    evaluated_converting(&ctx.pos, Injury { base, armor_broken: true, ..hit }, convert_stun, ball_and_chain)
}

/// `handle_injury` for `InjuryTypeChainsaw` (`injury_type_chainsaw.rs`): kind
/// [`kind::CHAINSAW`] (the chainsaw of `attacker` on `defender`, mode DEFENDER),
/// [`kind::CHAINSAW_KICKBACK`] (the block's kickback, `attacker == defender`, mode ATTACKER) or
/// [`kind::CHAINSAW_FOUL_KICKBACK`] (the foul's kickback, `attacker` NO_SLOT, mode ATTACKER).
/// The armour roll (**D6, D6**, `do_armor_roll`) takes the chainsaw's 3 unless the defender
/// ignores the armour modifiers of skills; armour the dice did not break is a result without
/// an injury (`saved_by_armour`: `pstate::UNKNOWN`). Broken: the injury roll with the
/// chainsaw's injury modifiers (`find_injury_modifiers_chainsaw`: no Mighty Blow, Dirty Player
/// and A Sneaky Pair only on a foul or stab; Stunty and Thick Skull as [`injury_roll`] applies
/// them).
///
/// A Ball & Chain defender rolls his armour (the type does not place a failed armour prone, so
/// `handle_injury` breaks nothing first); `convertStunToKO` makes his STUNNED a KNOCKED_OUT, and
/// such a knock-out gets no apothecary ([`evaluated_converting`]).
///
/// `None`, no die drawn: an injury modification skill of the attacker, or of the defender when
/// there is no attacker (the alternate context); a defender with a property
/// [`ball_and_chain_props`] does not hold or whose Iron Hard Skin is marked used; and as
/// [`handle_fall`] for the outcome. (A niggling injury: as [`handle_crowd_push`].)
pub fn handle_chainsaw<D: Dice>(ctx: &mut Ctx<D>, attacker: Slot, defender: Slot, k: u8) -> Option<Injury> {
    if defender as usize >= SLOTS || (attacker != NO_SLOT && attacker as usize >= SLOTS) {
        return None;
    }
    let mode = match k {
        kind::CHAINSAW if attacker != NO_SLOT && attacker != defender => ApothecaryMode::Defender,
        kind::CHAINSAW_KICKBACK if attacker == defender => ApothecaryMode::Attacker,
        kind::CHAINSAW_FOUL_KICKBACK if attacker == NO_SLOT => ApothecaryMode::Attacker,
        _ => return None,
    };
    // The type does not place a failed armour prone: a Ball & Chain defender rolls his armour
    // (as the vomit's), his stun is a knock-out and his knock-out gets no apothecary.
    let (ball_and_chain, convert_stun) = ball_and_chain_props(&ctx.pos.players[defender as usize])?;
    // The modification of the attacker, or of the defender without one (`is_chainsaw`).
    let modifying = if attacker == NO_SLOT { defender } else { attacker };
    if unused_modification(&ctx.pos, modifying, chainsaw_type(&ctx.pos, attacker, k))?.is_some() {
        return None;
    }
    let ignores = ignores_skill_armour_modifiers(&ctx.pos, defender)?;
    let modifier = if ignores { 0 } else { CHAINSAW };
    let hit = Injury { defender, mode, attacker, kind: k, ..Injury::FALL };
    let av = ctx.pos.av(defender) as i32;
    let d1 = ctx.dice.d6(RollKind::Armour);
    let d2 = ctx.dice.d6(RollKind::Armour);
    let rolls = chainsaw_rolls(&ctx.pos, attacker, k, ignores, (d1, d2));
    if d1 + d2 + modifier < av {
        report_rolls(ctx, defender, mode, rolls);
        return evaluated(&ctx.pos, Injury { base: UNKNOWN, ..hit });
    }
    if grit_blocks(&ctx.pos, defender) {
        return None;
    }
    let (base, dice, cas) = injury_roll_full(ctx, defender, 0);
    if D::RECORDS {
        let mods = plain_injury_mods(0, &ctx.pos.players[defender as usize], dice.0 + dice.1);
        report_rolls(ctx, defender, mode, Rolls { injury: Some(dice), injury_mods: mods, cas, ..rolls });
    }
    evaluated_converting(&ctx.pos, Injury { base, armor_broken: true, ..hit }, convert_stun, ball_and_chain)
}

/// The injury type of a chainsaw result for the modifications: `InjuryTypeChainsawForSpp`
/// (StepBlockChainsaw's pick for an attacker with `grantsSppFromSpecialActionsCas`), which no
/// modification but Dwarfen Grit lists ([`itype::OTHER`]), else `InjuryTypeChainsaw`. Both
/// make the same rolls and the same result: the fast core holds the "for SPP" type as
/// [`kind::CHAINSAW`], told apart by the attacker's property alone.
/// The report data of a chainsaw's armour roll `armour` (no injury yet): the armour modifiers
/// Chainsaw, or Iron Hard Skin's marker for a defender who ignores them.
fn chainsaw_rolls(pos: &Position, attacker: Slot, k: u8, ignores: bool, armour: (i32, i32)) -> Rolls {
    let ty = if chainsaw_type(pos, attacker, k) == itype::OTHER { crate::report::ity::CHAINSAW_FOR_SPP } else { crate::report::ity::CHAINSAW };
    let m = if ignores { crate::report::imod::IRON_HARD_SKIN } else { crate::report::imod::CHAINSAW };
    Rolls { kind: k, ty, alt: 0, armour: Some(armour), armour_mods: crate::report::mods_add(0, m), injury: None, injury_mods: 0, cas: CasRoll::default() }
}

fn chainsaw_type(pos: &Position, attacker: Slot, k: u8) -> u16 {
    if k == kind::CHAINSAW && attacker != NO_SLOT && pos.players[attacker as usize].has_prop(prop::GRANTS_SPP_FROM_SPECIAL_ACTIONS_CAS) {
        itype::OTHER
    } else {
        itype::CHAINSAW
    }
}

/// [`handle_chainsaw`] with the modification of the attacker (of the defender without one)
/// when it is Old Pro (`OldProModification`, 12-26): the result and the alternate result
/// (`InjuryContext::modified_injury_context`). In the engine's order: the armour roll (**D6,
/// D6**, the chainsaw's 3); unless the defender ignores the armour modifiers of skills, Pro
/// available for the attacker (the defender without one), and the armour broke exactly when
/// the injury is self-inflicted (a team-mate, the kickback; no attacker: the chainsaw always
/// is): the lower die (the higher when self-inflicted, the first on a tie) made a 6 (a 1)
/// would change that, so that die is rolled again (**D6**), and the alternate's armour is read
/// on its dice with the chainsaw's 3 again; broken, its injury roll (**D6, D6**, the casualty
/// dice). Then the original: broken, its injury roll; else no injury. Without a modification:
/// [`handle_chainsaw`].
///
/// `None`, no die drawn: another modification (Ghostly Flames, two), Pro's availability not
/// decided; and as [`handle_chainsaw`].
pub fn handle_chainsaw_modified<D: Dice>(ctx: &mut Ctx<D>, attacker: Slot, defender: Slot, k: u8) -> Option<(Injury, Option<Injury>)> {
    if defender as usize >= SLOTS || (attacker != NO_SLOT && attacker as usize >= SLOTS) {
        return None;
    }
    let modifying = if attacker == NO_SLOT { defender } else { attacker };
    match unused_modification(&ctx.pos, modifying, chainsaw_type(&ctx.pos, attacker, k))? {
        None => return handle_chainsaw(ctx, attacker, defender, k).map(|i| (i, None)),
        Some(SkillId::OldPro) => {}
        // (m37 round 6, class c) The modifications valid for a chainsaw are Old Pro and Ghostly
        // Flames; the entry refuses Ghostly Flames (`entry::player_gate`).
        Some(_) => {
            debug_assert!(false, "Ghostly Flames is refused at entry (entry::class_c)");
            return None;
        }
    }
    let mode = match k {
        kind::CHAINSAW if attacker != NO_SLOT && attacker != defender => ApothecaryMode::Defender,
        kind::CHAINSAW_KICKBACK if attacker == defender => ApothecaryMode::Attacker,
        kind::CHAINSAW_FOUL_KICKBACK if attacker == NO_SLOT => ApothecaryMode::Attacker,
        // (m37 round 6, class a) The callers pass these three pairs only (StepBlockChainsaw's
        // chainsaw and kickback, StepFoulChainsaw's kickback).
        _ => {
            debug_assert!(false, "a chainsaw kind with players it does not take");
            return None;
        }
    };
    let (ball_and_chain, convert_stun) = ball_and_chain_props(&ctx.pos.players[defender as usize])?;
    let ignores = ignores_skill_armour_modifiers(&ctx.pos, defender)?;
    let modifier = if ignores { 0 } else { CHAINSAW };
    // `is_self_inflicted` (the modes are no lash-out) and `has_prerequisite`.
    let self_inflicted = attacker == NO_SLOT || is_home_slot(attacker) == is_home_slot(defender);
    let pro = if attacker != NO_SLOT { attacker } else { defender };
    let pro_ok = !ignores && crate::reroll::pro_available(&ctx.pos, pro)?;
    let av = ctx.pos.av(defender) as i32;
    let d1 = ctx.dice.d6(RollKind::Armour);
    let d2 = ctx.dice.d6(RollKind::Armour);
    let breaks = |a: i32, b: i32| a + b + modifier >= av;
    let broken = breaks(d1, d2);
    let mut alternate: Option<bool> = None;
    let mut alt_dice = (d1, d2);
    if pro_ok && broken == self_inflicted {
        let first = (d1 < d2) != self_inflicted;
        let forced = if self_inflicted { 1 } else { 6 };
        let tried = if first { (forced, d2) } else { (d1, forced) };
        // `armourModificationCantHelp`.
        if breaks(tried.0, tried.1) != self_inflicted {
            let die = ctx.dice.d6(RollKind::Armour);
            let new = if first { (die, d2) } else { (d1, die) };
            alt_dice = new;
            alternate = Some(breaks(new.0, new.1));
            if D::RECORDS {
                let old = if first { d1 } else { d2 };
                let player = if self_inflicted { defender } else { attacker };
                ctx.dice.report(crate::report::Rep::OldProDice { defender, mode, player, old: old as i8, new: die as i8, self_inflicted });
            }
        }
    }
    if alternate.is_none() && broken && grit_blocks(&ctx.pos, defender) {
        return None;
    }
    let hit = Injury { defender, mode, attacker, kind: k, ..Injury::FALL };
    let mut alt_rolls = Rolls { alt: 1, ..chainsaw_rolls(&ctx.pos, attacker, k, ignores, alt_dice) };
    let modified = match alternate {
        Some(true) => {
            let (base, dice, cas) = injury_roll_full(ctx, defender, 0);
            if D::RECORDS {
                let mods = plain_injury_mods(0, &ctx.pos.players[defender as usize], dice.0 + dice.1);
                alt_rolls = Rolls { injury: Some(dice), injury_mods: mods, cas, ..alt_rolls };
            }
            Some(evaluated_converting(&ctx.pos, Injury { base, armor_broken: true, ..hit }, convert_stun, ball_and_chain)?)
        }
        Some(false) => Some(evaluated(&ctx.pos, Injury { base: UNKNOWN, ..hit })?),
        None => None,
    };
    let mut rolls = chainsaw_rolls(&ctx.pos, attacker, k, ignores, (d1, d2));
    let injury = if broken {
        let (base, dice, cas) = injury_roll_full(ctx, defender, 0);
        if D::RECORDS {
            let mods = plain_injury_mods(0, &ctx.pos.players[defender as usize], dice.0 + dice.1);
            rolls = Rolls { injury: Some(dice), injury_mods: mods, cas, ..rolls };
        }
        evaluated_converting(&ctx.pos, Injury { base, armor_broken: true, ..hit }, convert_stun, ball_and_chain)?
    } else {
        evaluated(&ctx.pos, Injury { base: UNKNOWN, ..hit })?
    };
    report_rolls(ctx, defender, mode, rolls);
    if alternate.is_some() {
        report_rolls(ctx, defender, mode, alt_rolls);
    }
    Some((injury, modified))
}

/// `handle_injury` for `InjuryTypeBombWithModifier` (`StepSpecialEffect`, the mode
/// SPECIAL_EFFECT, no attacker; `bomb_armour_roll` / `bomb_injury_roll` of
/// `injury_type_bomb_with_modifier.rs`): the armour roll (**D6, D6**, `do_armor_roll`); BB2025
/// has no BOMB armour or injury modifier (Iron Hard Skin's marker is worth 0), so armour the
/// dice did not break places the player PRONE; broken, the injury roll with the defender's
/// injury modifiers (Stunty and Thick Skull as [`injury_roll`] applies them). A Ball & Chain
/// defender (`placedProneCausesInjuryRoll`, BOMB_BALL_AND_CHAIN_NO_ARMOUR_ROLL) has his armour
/// broken without dice; `convertStunToKO` makes a STUNNED a KNOCKED_OUT, and such a knocked-out
/// Ball & Chain player gets no apothecary (`evaluate_injury_context`, as [`handle_block_modified`]).
///
/// `None`, no die drawn: a defender who is not plain but for a chainsaw and those two
/// properties (the bomb adds no armour modifier); and as [`handle_fall`] for the outcome. (A
/// niggling injury: as [`handle_crowd_push`].)
///
/// With a `bombardier` (not `NO_SLOT`): `InjuryTypeBombWithModifierForSpp`, the bombardier the
/// result's attacker ([`kind::BOMB_FOR_SPP`]). It is caused by the opponent, so the injury roll
/// has the attacker's injury modifiers (BOMB_INJURY_ATTACKER_BY_CAUSE): his Mighty Blow when he
/// is not distracted (bb2025 `find_injury_modifiers` with no stab, foul or vomit; no other
/// attacker skill applies to it). The type is no modification's, so only Dwarfen Grit counts.
pub fn handle_bomb<D: Dice>(ctx: &mut Ctx<D>, defender: Slot, bombardier: Slot) -> Option<Injury> {
    if defender as usize >= SLOTS || (bombardier != NO_SLOT && bombardier as usize >= SLOTS) {
        return None;
    }
    let mighty_blow = if bombardier == NO_SLOT {
        0
    } else {
        let a = &ctx.pos.players[bombardier as usize];
        let distracted = ctx.pos.board.state(bombardier).is_some_and(|s| s.is_distracted());
        if a.has_skill(SkillId::MightyBlow) && !distracted { a.mighty_blow as i32 } else { 0 }
    };
    let k = if bombardier == NO_SLOT { kind::BOMB } else { kind::BOMB_FOR_SPP };
    let d = &ctx.pos.players[defender as usize];
    let ball_and_chain = d.has_prop(prop::PLACED_PRONE_CAUSES_INJURY_ROLL);
    let convert_stun = d.has_prop(prop::CONVERT_STUN_TO_K_O);
    if unfielded_props(d) {
        return None;
    }
    let hit = Injury { defender, mode: ApothecaryMode::SpecialEffect, attacker: bombardier, kind: k, ..Injury::FALL };
    let ty = if bombardier == NO_SLOT { crate::report::ity::BOMB } else { crate::report::ity::BOMB_FOR_SPP };
    let mut armour = None;
    let mut armour_mods = 0;
    if !ball_and_chain {
        let d1 = ctx.dice.d6(RollKind::Armour);
        let d2 = ctx.dice.d6(RollKind::Armour);
        let broken = d1 + d2 >= ctx.pos.av(defender) as i32;
        if D::RECORDS {
            armour = Some((d1, d2));
            // `special_effect_armour_modifiers(BOMB)`: none in bb2025 but Iron Hard Skin's marker.
            if !broken && special_effect_marker(&ctx.pos, defender) {
                armour_mods = crate::report::mods_add(0, crate::report::imod::IRON_HARD_SKIN);
            }
        }
        if !broken {
            if D::RECORDS {
                let rolls = Rolls { kind: k, ty, alt: 0, armour, armour_mods, injury: None, injury_mods: 0, cas: CasRoll::default() };
                report_rolls(ctx, defender, ApothecaryMode::SpecialEffect, rolls);
            }
            return evaluated(&ctx.pos, hit);
        }
    }
    if !ball_and_chain && grit_blocks(&ctx.pos, defender) {
        return None;
    }
    let (base, dice, cas) = injury_roll_full(ctx, defender, mighty_blow);
    if D::RECORDS {
        use crate::report::{imod, mods_add};
        let p = &ctx.pos.players[defender as usize];
        let mut mods = if mighty_blow != 0 { mods_add(0, imod::MIGHTY_BLOW) } else { 0 };
        if p.has_skill(SkillId::Stunty) {
            mods = mods_add(mods, imod::STUNTY);
        }
        let mods = thick_skull_mod(mods, p, dice.0 + dice.1 + mighty_blow);
        let rolls = Rolls { kind: k, ty, alt: 0, armour, armour_mods, injury: Some(dice), injury_mods: mods, cas };
        report_rolls(ctx, defender, ApothecaryMode::SpecialEffect, rolls);
    }
    evaluated_converting(&ctx.pos, Injury { base, armor_broken: true, ..hit }, convert_stun, ball_and_chain)
}

/// The injury modifiers of a fireball's injury roll (`standard_injury_roll`): Stunty, the
/// FIREBALL +1 when the armour did not take it (`bonus`), Thick Skull when it changed `total`.
fn fireball_injury_mods(p: &PlayerData, bonus: bool, total: i32) -> u64 {
    use crate::report::{imod, mods_add};
    let mut m = 0;
    if p.has_skill(SkillId::Stunty) {
        m = mods_add(m, imod::STUNTY);
    }
    if bonus {
        m = mods_add(m, imod::FIREBALL);
    }
    thick_skull_mod(m, p, total)
}

/// `ArmorModifierFactory::special_effect_armour_modifiers`'s Iron Hard Skin marker: a defender
/// with an unused skill that ignores the armour modifiers of skills.
fn special_effect_marker(pos: &Position, defender: Slot) -> bool {
    pos.players[defender as usize].has_unused_prop(&pos.used[defender as usize], prop::IGNORES_ARMOUR_MODIFIERS_FROM_SKILLS)
}

/// `handle_injury` for `InjuryTypeFireball` (`StepSpecialEffect`, the mode SPECIAL_EFFECT, no
/// attacker; `armour_roll` / `injury_roll` of `injury_type_fireball.rs`, DWARFEN_GRIT on): the
/// armour roll (**D6, D6**, `do_armor_roll`); armour the dice did not break takes the
/// FIREBALL modifier (+1; for a defender who ignores the armour modifiers of skills, Iron Hard
/// Skin's marker, worth 0, in its place) and is looked at again; armour that still holds places
/// the player PRONE. Broken: the injury roll with the defender's injury modifiers (Stunty and
/// Thick Skull as [`injury_roll`] applies them) and the FIREBALL +1 unless the armour took the
/// modifier. `convertStunToKO` makes a STUNNED a KNOCKED_OUT. A Ball & Chain defender
/// (`placedProneCausesInjuryRoll`) has his armour broken without dice (the injury roll with the
/// +1; no apothecary for his knock-out).
///
/// `None`, no die drawn: a defender
/// with the properties [`handle_bomb`] turns away, and one whose Iron Hard Skin is marked used;
/// after a broken armour an unused Dwarfen Grit ([`grit_blocks`]); and as [`handle_fall`] for
/// the outcome.
pub fn handle_fireball<D: Dice>(ctx: &mut Ctx<D>, defender: Slot) -> Option<Injury> {
    if defender as usize >= SLOTS {
        return None;
    }
    let d = &ctx.pos.players[defender as usize];
    let convert_stun = d.has_prop(prop::CONVERT_STUN_TO_K_O);
    let ball_and_chain = d.has_prop(prop::PLACED_PRONE_CAUSES_INJURY_ROLL);
    if unfielded_props(d) {
        return None;
    }
    let hit = Injury { defender, mode: ApothecaryMode::SpecialEffect, kind: kind::FIREBALL, ..Injury::FALL };
    if ball_and_chain {
        // `handle_injury`: the type's failed armour places prone, so the Ball & Chain player's
        // armour is broken before the type runs; no armour dice, no FIREBALL armour modifier, so
        // the injury roll takes the +1.
        if grit_blocks(&ctx.pos, defender) {
            return None;
        }
        let (base, dice, cas) = injury_roll_full(ctx, defender, 1);
        if D::RECORDS {
            let mods = fireball_injury_mods(&ctx.pos.players[defender as usize], true, dice.0 + dice.1 + 1);
            let rolls = Rolls { kind: kind::FIREBALL, ty: crate::report::ity::FIREBALL, alt: 0, armour: None, armour_mods: 0, injury: Some(dice), injury_mods: mods, cas };
            report_rolls(ctx, defender, ApothecaryMode::SpecialEffect, rolls);
        }
        return evaluated_converting(&ctx.pos, Injury { base, armor_broken: true, ..hit }, convert_stun, true);
    }
    let ignores = ignores_skill_armour_modifiers(&ctx.pos, defender)?;
    let av = ctx.pos.av(defender) as i32;
    let d1 = ctx.dice.d6(RollKind::Armour);
    let d2 = ctx.dice.d6(RollKind::Armour);
    let mut broken = d1 + d2 >= av;
    // The armour took the FIREBALL modifier (`SpecialEffectArmourModifier`).
    let mut armour_bonus = false;
    if !broken && !ignores {
        armour_bonus = true;
        broken = d1 + d2 + 1 >= av;
    }
    // The report's armour modifiers: the FIREBALL one, or Iron Hard Skin's marker in its place.
    let armour_mods = if !D::RECORDS || d1 + d2 >= av {
        0
    } else if armour_bonus {
        crate::report::mods_add(0, crate::report::imod::FIREBALL)
    } else {
        crate::report::mods_add(0, crate::report::imod::IRON_HARD_SKIN)
    };
    let rolls = |injury, injury_mods, cas| Rolls {
        kind: kind::FIREBALL,
        ty: crate::report::ity::FIREBALL,
        alt: 0,
        armour: Some((d1, d2)),
        armour_mods,
        injury,
        injury_mods,
        cas,
    };
    if !broken {
        if D::RECORDS {
            report_rolls(ctx, defender, ApothecaryMode::SpecialEffect, rolls(None, 0, CasRoll::default()));
        }
        return evaluated(&ctx.pos, hit);
    }
    if grit_blocks(&ctx.pos, defender) {
        return None;
    }
    let modifier = if armour_bonus { 0 } else { 1 };
    let (base, dice, cas) = injury_roll_full(ctx, defender, modifier);
    if D::RECORDS {
        let mods = fireball_injury_mods(&ctx.pos.players[defender as usize], !armour_bonus, dice.0 + dice.1 + modifier);
        report_rolls(ctx, defender, ApothecaryMode::SpecialEffect, rolls(Some(dice), mods, cas));
    }
    evaluated_converting(&ctx.pos, Injury { base, armor_broken: true, ..hit }, convert_stun, false)
}

/// `handle_injury` for `InjuryTypeBlock` in the mode USE_ARMOUR_MODIFIERS_ONLY_AGAINST_TEAM_MATES
/// with the attacker's chainsaw allowed, apothecary mode ANIMAL_SAVAGERY (the lash-out of
/// `AnimalSavageryBehaviour::lash_out`): the attacker's Claws and Mighty Blow count on the
/// armour roll whatever the teams, nothing of his on the injury roll.
///
/// The chainsaw of either player (12-26: the attacker's is allowed) adds 3 to the armour roll
/// the dice did not break, unless the defender ignores the armour modifiers of skills; without
/// `mbStacksAgainstChainsaw` alone, with it Claws and Mighty Blow as in [`handle_block_modified`]. A Ball
/// & Chain defender (`placedProneCausesInjuryRoll`) has his armour broken without a roll;
/// `convertStunToKO` makes a STUNNED a KNOCKED_OUT, and such a knocked-out Ball & Chain player
/// gets no apothecary (`evaluated_converting`).
///
/// `None`: an injury modification skill of the attacker, a defender with a property
/// [`ball_and_chain_props`] does not hold, an outcome that is not held.
pub fn handle_savagery<D: Dice>(ctx: &mut Ctx<D>, attacker: Slot, defender: Slot) -> Option<Injury> {
    if attacker as usize >= SLOTS || defender as usize >= SLOTS {
        return None;
    }
    let (ball_and_chain, convert_stun) = ball_and_chain_props(&ctx.pos.players[defender as usize])?;
    if modification_or_refuse(&ctx.pos, attacker, itype::BLOCK)?.is_some() {
        return None;
    }
    let a = &ctx.pos.players[attacker as usize];
    let av = ctx.pos.av(defender) as i32;
    // `find_armor_modifiers`: nothing against a defender who ignores the modifiers of skills.
    let ignores = ignores_skill_armour_modifiers(&ctx.pos, defender)?;
    let chainsaw = if !ignores
        && (a.has_prop(prop::BLOCKS_LIKE_CHAINSAW) || ctx.pos.players[defender as usize].has_prop(prop::BLOCKS_LIKE_CHAINSAW))
    {
        CHAINSAW
    } else {
        0
    };
    let claws = !ignores && a.has_skill(SkillId::Claw) && !a.has_prop(prop::BLOCKS_LIKE_CHAINSAW) && av > 8;
    let distracted = ctx.pos.board.state(attacker).is_some_and(|s| s.is_distracted());
    let mighty_blow = if !ignores && a.has_skill(SkillId::MightyBlow) && !distracted { Some(a.mighty_blow as i32) } else { None };
    let no_stack = ctx.pos.g.options & crate::state::opt::CLAW_DOES_NOT_STACK != 0;
    let mb_stacks = ctx.pos.g.options & crate::state::opt::MB_STACKS_AGAINST_CHAINSAW != 0;
    // `handle_injury`: a Ball & Chain defender's armour is broken before the type runs.
    let (d1, d2) = if ball_and_chain { (0, 0) } else { (ctx.dice.d6(RollKind::Armour), ctx.dice.d6(RollKind::Armour)) };
    let sum = d1 + d2;
    let broken = if ball_and_chain || sum >= av {
        true
    } else if chainsaw != 0 && !mb_stacks {
        sum + chainsaw >= av
    } else if claws {
        // As in `handle_block_modified`: Claws alone, then with Mighty Blow (or it in their place, and
        // only then with the chainsaw).
        match mighty_blow {
            _ if sum >= 8 => true,
            _ if no_stack => sum + mighty_blow.unwrap_or(0) + chainsaw >= av,
            Some(value) => sum + value >= 8,
            None => false,
        }
    } else if chainsaw != 0 {
        // `handleChainsawAndMb`: the chainsaw first, Mighty Blow with it when that held.
        sum + chainsaw + mighty_blow.unwrap_or(0) >= av
    } else if let Some(value) = mighty_blow {
        sum + value >= av
    } else {
        false
    };
    let fallen = Injury { defender, mode: ApothecaryMode::AnimalSavagery, attacker, kind: kind::BLOCK, ..Injury::FALL };
    // The report data: the armour modifiers as `InjuryTypeBlock::armour_roll` lists them in this
    // mode (the factory's Claws and Mighty Blow whatever the teams; Iron Hard Skin's marker is
    // not among those kept), the injury modifiers without the attacker's.
    let armour_mods = if D::RECORDS && !ball_and_chain {
        let f = BlockFacts {
            av,
            opponents: true,
            chainsaw: chainsaw != 0,
            claws,
            mighty_blow: mighty_blow.unwrap_or(0),
            ignores: false,
            no_stack,
            mb_stacks,
        };
        block_armour_list(&f, (d1, d2))
    } else {
        0
    };
    let armour = if ball_and_chain { None } else { Some((d1, d2)) };
    let rolls = |injury, injury_mods, cas| Rolls {
        kind: kind::BLOCK,
        ty: crate::report::ity::BLOCK,
        alt: 0,
        armour,
        armour_mods,
        injury,
        injury_mods,
        cas,
    };
    if !broken {
        report_rolls(ctx, defender, ApothecaryMode::AnimalSavagery, rolls(None, 0, CasRoll::default()));
        return Some(fallen);
    }
    // (A Ball & Chain defender's armour was not rolled: no Dwarfen Grit.)
    if !ball_and_chain && grit_blocks(&ctx.pos, defender) {
        return None;
    }
    let (base, dice, cas) = injury_roll_full(ctx, defender, 0);
    if D::RECORDS {
        let mods = defender_injury_mods(&ctx.pos.players[defender as usize], dice.0 + dice.1);
        report_rolls(ctx, defender, ApothecaryMode::AnimalSavagery, rolls(Some(dice), mods, cas));
    }
    evaluated_converting(&ctx.pos, Injury { base, armor_broken: true, ..fallen }, convert_stun, ball_and_chain)
}

/// `UtilPlayer::find_offensive_foul_assists` less `find_defensive_foul_assists`.
///
/// Offensive: a player of the fouler's team with tackle zones next to the defender, not the
/// fouler, that no player of the defender's team with tackle zones stands next to, or that
/// can always assist a foul (Put the Boot In) and is not next to a player that cancels it.
/// Defensive: a player of the defender's team with tackle zones next to the fouler, not the
/// defender, with fewer than two players of the fouler's team with tackle zones next to it.
pub fn net_foul_assists(pos: &Position, attacker: Slot, defender: Slot) -> i32 {
    let (offensive, defensive) = foul_assists(pos, attacker, defender);
    offensive - defensive
}

/// `UtilPlayer::find_offensive_foul_assists` and `find_defensive_foul_assists`, each (see
/// [`net_foul_assists`]).
pub fn foul_assists(pos: &Position, attacker: Slot, defender: Slot) -> (i32, i32) {
    let a_home = is_home_slot(attacker);
    let d_home = is_home_slot(defender);
    let has_tz = |s: Slot| pos.board.state(s).is_some_and(|st| st.has_tacklezones());
    let mut net = 0;
    let mut defensive = 0;
    let d_coord = pos.board.coord(defender);
    if d_coord != Coord::NONE {
        for c in d_coord.neighbours() {
            if !c.is_on_pitch() {
                continue;
            }
            let s = pos.board.player_at(c);
            if s == NO_SLOT || s == attacker || is_home_slot(s) != a_home || !has_tz(s) {
                continue;
            }
            let mut marked = false;
            let mut cancelled = false;
            for n in c.neighbours() {
                if !n.is_on_pitch() {
                    continue;
                }
                let m = pos.board.player_at(n);
                if m != NO_SLOT && is_home_slot(m) == d_home && has_tz(m) {
                    marked = true;
                    cancelled |= pos.players[m as usize].has_prop(prop::CANCELS_CAN_ALWAYS_ASSIST_FOULS);
                }
            }
            if !marked || (pos.players[s as usize].has_prop(prop::CAN_ALWAYS_ASSIST_FOULS) && !cancelled) {
                net += 1;
            }
        }
    }
    let a_coord = pos.board.coord(attacker);
    if a_coord != Coord::NONE {
        for c in a_coord.neighbours() {
            if !c.is_on_pitch() {
                continue;
            }
            let s = pos.board.player_at(c);
            if s == NO_SLOT || s == defender || is_home_slot(s) != d_home || !has_tz(s) {
                continue;
            }
            if crate::moves::adjacent_with_tacklezones(pos, a_home, c) < 2 {
                defensive += 1;
            }
        }
    }
    (net, defensive)
}

/// The armour dice of a foul were a double.
pub const FOUL_ARMOUR_DOUBLE: i32 = 1;
/// The injury dice of a foul were a double.
pub const FOUL_INJURY_DOUBLE: i32 = 2;
/// The foul broke the armour without an armour roll (a Ball & Chain defender).
pub const FOUL_NO_ARMOUR_ROLL: i32 = 4;

/// `handle_injury` for `InjuryTypeFoul` (no chainsaw): the armour roll with the net foul
/// assists (`foul_assist_armor_modifier`: a net of -5 to 7, anything else adds nothing), which
/// Dirty Player's 1 breaks when the roll did not; the injury roll, with Dirty Player's 1 when
/// the armour roll did not take it. With the result, the doubles the referee looks at
/// ([`FOUL_ARMOUR_DOUBLE`], [`FOUL_INJURY_DOUBLE`]).
///
/// The chainsaw of either player plays no part (`InjuryTypeFoul` without `usingChainsaw` adds
/// no chainsaw modifier, `foul_armour_roll` does not read the defender's, and the factory's
/// Chainsaw modifier never applies). A defender with Iron Hard Skin
/// (`ignoresArmourModifiersFromSkills`, unused) takes no foul assists (`getFoulAssist`) and no
/// Dirty Player on the armour roll (`find_armor_modifiers` gives only the skill's value-0
/// marker), so Dirty Player goes on the injury roll of a broken armour. The options
/// `opt::FOUL_BONUS` and `opt::FOUL_BONUS_OUTSIDE_TACKLEZONE` (with a fouler in no tackle
/// zone) add the Foul +1, not against Iron Hard Skin.
///
/// A Ball & Chain defender: the armour broken without dice ([`FOUL_NO_ARMOUR_ROLL`]), the injury
/// roll with Dirty Player's 1, `convertStunToKO`, no apothecary for his knock-out.
///
/// `None`: `Scalars::foul_unheld`; a fouler and a defender of one team; a defender that is
/// not plain (but for the chainsaw and Ball & Chain); Iron Hard Skin marked used; a fouler with A Sneaky Pair,
/// or with two unused injury modification skills; after the dice, a fouler's injury
/// modification other than the three held below (Lone Fouler, Old Pro, Savage Mauling) that
/// may give the armour or the injury an alternate context (`armour_may_fire`,
/// `injury_may_fire`; 12-26: before, any such skill refused the foul). (A niggling injury: as [`handle_crowd_push`].)
///
/// `using_chainsaw` (`InjuryTypeFoulChainsaw`, kind [`kind::FOUL_CHAINSAW`]): the first armour
/// roll takes the chainsaw's 3 as well when the fouler blocks like a chainsaw and the defender
/// does not ignore the armour modifiers of skills.
///
/// With the Fouling Frenzy prayer of the team that plays (`Scalars::fouling_frenzy`) the type
/// is `InjuryTypeFoulForSpp` (kind [`kind::FOUL_FOR_SPP`], with or without the chainsaw): the
/// same rolls, the "for SPP" modification types.
///
/// With the fouler's injury modification (`modification_aware_handle_injury`):
/// the result, its doubles, and the alternate result with its own doubles
/// (`InjuryContext::modified_injury_context`) when the modification fired. Held:
///
/// - Lone Fouler (bb2025 `LoneFoulerModification` at LONE_FOULER_DOUBLE_OR_STALLING, a
///   `RerollArmourModification`): against a defender who does not ignore the armour modifiers
///   of skills, no offensive and no defensive foul assist, and the armour held, or broke on a
///   double, or the end of the turn would make a team-mate of the acting player roll for
///   stalling: the armour re-rolled (**D6, D6**) on a copy of the context (its armour
///   modifiers kept: the Foul +1, the chainsaw's 3, Dirty Player when the first check took
///   it), checked again as the foul's armour roll (`roll` false: Dirty Player joins a check that
///   did not break); broken, its injury roll (**D6, D6**, the casualty dice; Dirty Player's 1
///   when the armour did not take it), else PRONE. The original's injury roll after it.
/// - Old Pro (`OldProModification`, 12-26): one armour die rolled again (see the arm below).
/// - Savage Mauling (`SavageMaulingModification`, Foul and FoulForSpp): after a broken armour
///   and the original's injury roll, when that is no casualty or its dice are a double (a
///   spotted foul), the injury dice re-rolled (**D6, D6**, the casualty dice) with the same
///   modifiers.
///
/// Also `None`: a Pro or a stalling roll that cannot be told.
pub fn handle_foul_modified<D: Dice>(
    ctx: &mut Ctx<D>,
    attacker: Slot,
    defender: Slot,
    using_chainsaw: bool,
) -> Option<(Injury, i32, Option<(Injury, i32)>)> {
    if attacker as usize >= SLOTS || defender as usize >= SLOTS || ctx.pos.g.foul_unheld {
        return None;
    }
    if is_home_slot(attacker) == is_home_slot(defender) {
        return None;
    }
    let a = &ctx.pos.players[attacker as usize];
    let d = &ctx.pos.players[defender as usize];
    // A Ball & Chain defender (`placedProneCausesInjuryRoll`: the foul places a failed armour
    // prone, so `handle_injury` breaks his armour before the type runs): no armour dice.
    let (ball_and_chain, convert_stun) = ball_and_chain_props(d)?;
    // A Sneaky Pair (bb2025, 12-26): the fouler's +1, held back for the last armour pass, else
    // on the injury roll; with a modification of the fouler as well: not held.
    let sneaky = a.has_skill(SkillId::ASneakyPair) && partner_marks_defender(&ctx.pos, defender);
    // `StepFoul`: the acting team's Fouling Frenzy makes the type `InjuryTypeFoulForSpp` (with
    // the chainsaw `InjuryTypeFoulChainsawForSpp`; both "foulForSpp"), whose rolls are the foul's.
    let frenzy = ctx.pos.g.fouling_frenzy[!ctx.pos.g.home_playing as usize];
    let t = match (frenzy, using_chainsaw) {
        (true, true) => itype::FOUL_FOR_SPP_WITH_CHAINSAW,
        (true, false) => itype::FOUL_FOR_SPP,
        (false, true) => itype::FOUL_WITH_CHAINSAW,
        (false, false) => itype::FOUL,
    };
    // The fouler's injury modification (Old Pro, Savage Mauling, Lone Fouler): asked after the
    // armour roll and after the injury roll as for a block; refused when it may fire.
    let modification = modification_or_refuse(&ctx.pos, attacker, t)?;
    if sneaky && modification.is_some() {
        debug_assert!(false, "A Sneaky Pair with a foul modification is refused at entry (entry::class_c)");
        return None;
    }
    let iron_hard_skin = ignores_skill_armour_modifiers(&ctx.pos, defender)?;
    // `find_armor_modifiers` gives nothing but Iron Hard Skin's marker against it.
    let sneaky_armour = sneaky && !iron_hard_skin;
    let av = ctx.pos.av(defender) as i32;
    let dirty_player = a.has_skill(SkillId::DirtyPlayer);
    if ball_and_chain {
        // The broken armour without a roll (no assists; Dirty Player and A Sneaky Pair on the
        // injury roll: `InjuryTypeFoul.armourRoll` adds the skill modifiers only to an unbroken
        // armour, so neither is spent there); `convertStunToKO`, and no apothecary for his
        // knock-out. Without an armour roll no armour modification fires (Old Pro and Lone
        // Fouler need rolled dice, Savage Mauling has none) and Dwarfen Grit does not come in;
        // the fouler's injury modification is asked after the injury roll as below.
        let k = if frenzy { kind::FOUL_FOR_SPP } else if using_chainsaw { kind::FOUL_CHAINSAW } else { kind::FOUL };
        let modifier = dirty_player as i32 + sneaky as i32;
        let (base, dice, cas) = injury_roll_full(ctx, defender, modifier);
        let double = dice.0 == dice.1;
        if D::RECORDS {
            let p = &ctx.pos.players[defender as usize];
            let mods = foul_injury_mods(p, dirty_player, sneaky, dice.0 + dice.1 + modifier);
            let rolls = Rolls { kind: k, ty: foul_ty(frenzy, using_chainsaw), alt: 0, armour: None, armour_mods: 0, injury: Some(dice), injury_mods: mods, cas };
            report_rolls(ctx, defender, ApothecaryMode::Defender, rolls);
        }
        if modification.is_some_and(|m| injury_may_fire(&ctx.pos, m, t, attacker, defender, ApothecaryMode::Defender, base)) {
            return None;
        }
        let fallen = Injury { defender, mode: ApothecaryMode::Defender, attacker, kind: k, base, armor_broken: true, ..Injury::FALL };
        let injury = evaluated_converting(&ctx.pos, fallen, convert_stun, true)?;
        return Some((injury, FOUL_NO_ARMOUR_ROLL | if double { FOUL_INJURY_DOUBLE } else { 0 }, None));
    }
    let (offensive, defensive) = foul_assists(&ctx.pos, attacker, defender);
    let net = if iron_hard_skin { 0 } else { offensive - defensive };
    let mut assists = if (-5..=7).contains(&net) { net } else { 0 };
    // The report's armour modifiers in the order `foul_armour_roll` adds them: Iron Hard Skin's
    // marker, or the assists and the Foul +1; the chainsaw; then (below) Dirty Player and
    // A Sneaky Pair.
    let mut armour_list: u64 = 0;
    if D::RECORDS {
        use crate::report::{imod, mods_add};
        if iron_hard_skin {
            armour_list = mods_add(armour_list, imod::IRON_HARD_SKIN);
        } else if assists > 0 {
            armour_list = mods_add(armour_list, imod::OFFENSIVE_ASSISTS + assists as u8);
        } else if assists < 0 {
            armour_list = mods_add(armour_list, imod::DEFENSIVE_ASSISTS + (-assists) as u8);
        }
    }
    // The Foul +1 of the options (`ARMOR_FOUL`), not for an Iron Hard Skin defender.
    let options = ctx.pos.g.options;
    if !iron_hard_skin
        && (options & opt::FOUL_BONUS != 0
            || (options & opt::FOUL_BONUS_OUTSIDE_TACKLEZONE != 0 && find_tacklezones(&ctx.pos, attacker) < 1))
    {
        assists += 1;
        armour_list = crate::report::mods_add(armour_list, crate::report::imod::FOUL);
    }
    if using_chainsaw && !iron_hard_skin && a.has_prop(prop::BLOCKS_LIKE_CHAINSAW) {
        assists += CHAINSAW;
        armour_list = crate::report::mods_add(armour_list, crate::report::imod::CHAINSAW);
    }
    // Iron Hard Skin: Dirty Player is not an armour modifier, so it waits for the injury roll.
    let dirty_player_armour = dirty_player && !iron_hard_skin;
    let d1 = ctx.dice.d6(RollKind::Armour);
    let d2 = ctx.dice.d6(RollKind::Armour);
    let mut doubles = if d1 == d2 { FOUL_ARMOUR_DOUBLE } else { 0 };
    let sum = d1 + d2 + assists;
    // The passes of `foul_armour_roll`: the roll with the assists; then the skills' modifiers
    // (Dirty Player); then A Sneaky Pair. A modifier on the armour roll is not on the injury
    // roll.
    let (broken, injury_modifier) = if sum >= av {
        (true, dirty_player as i32 + sneaky as i32)
    } else if dirty_player_armour {
        if sum + 1 >= av {
            (true, sneaky as i32)
        } else if sneaky_armour {
            (sum + 2 >= av, 0)
        } else {
            (false, 0)
        }
    } else if sneaky_armour {
        (sum + 1 >= av, 0)
    } else {
        (false, 0)
    };
    let k = if frenzy {
        kind::FOUL_FOR_SPP
    } else if using_chainsaw {
        kind::FOUL_CHAINSAW
    } else {
        kind::FOUL
    };
    let fallen = Injury { defender, mode: ApothecaryMode::Defender, attacker, kind: k, ..Injury::FALL };
    // Dirty Player's 1 among the context's armour modifiers: `foul_armour_roll` adds it when
    // the first check did not break (broken by it or not).
    let dp_on_armour = dirty_player_armour && sum < av;
    // A Sneaky Pair's 1, held back for the last pass: on the armour when nothing before broke it.
    let sneaky_on_armour = sneaky_armour && sum < av && !(dirty_player_armour && sum + 1 >= av);
    // (What `foul_armour_roll` adds before the skills' pass.)
    let armour_base = armour_list;
    if D::RECORDS {
        use crate::report::{imod, mods_add};
        if dp_on_armour {
            armour_list = mods_add(armour_list, imod::DIRTY_PLAYER);
        }
        if sneaky_on_armour {
            armour_list = mods_add(armour_list, imod::A_SNEAKY_PAIR);
        }
    }
    let ty = foul_ty(frenzy, using_chainsaw);
    let rolls = |armour: (i32, i32), armour_mods: u64, injury: Option<(i32, i32)>, injury_mods: u64, cas: CasRoll, alt: u8| Rolls {
        kind: k,
        ty,
        alt,
        armour: Some(armour),
        armour_mods,
        injury,
        injury_mods,
        cas,
    };
    // The alternate context's rolls (Lone Fouler, Old Pro: ARMOUR; Savage Mauling: INJURY),
    // recorded after the context's.
    let mut alt_rolls: Option<Rolls> = None;
    // The alternate result and its doubles.
    let mut alternate: Option<(Injury, i32)> = None;
    match modification {
        Some(SkillId::LoneFouler) => {
            // `modify_armour`: not against `ignoresArmourModifiersFromSkills`; opponents (held
            // above); `try_armour_roll_modification` at LONE_FOULER_DOUBLE_OR_STALLING.
            let fires = !iron_hard_skin
                && offensive == 0
                && defensive == 0
                && (!broken
                    || d1 == d2
                    || crate::steps::move_dodge::stalling_roll_at_end_of_turn(&ctx.pos, ctx.pos.acting.slot)?);
            if fires {
                // `RerollArmourModification::modify_armour_internal`: two new dice; then the
                // alternate's `armour_roll(roll = false)` on the copied modifiers.
                let n1 = ctx.dice.d6(RollKind::Armour);
                let n2 = ctx.dice.d6(RollKind::Armour);
                let mut alt_doubles = if n1 == n2 { FOUL_ARMOUR_DOUBLE } else { 0 };
                let alt_sum = n1 + n2 + assists + dp_on_armour as i32;
                let (alt_broken, alt_injury_modifier) = if alt_sum >= av {
                    (true, if dp_on_armour { 0 } else { dirty_player as i32 })
                } else if dirty_player_armour && !dp_on_armour {
                    (alt_sum + 1 >= av, 0)
                } else {
                    (false, 0)
                };
                // The copied modifiers; Dirty Player joins a check that did not break.
                let mut alt_list = armour_list;
                if dirty_player_armour && !dp_on_armour && alt_sum < av {
                    alt_list = crate::report::mods_add(alt_list, crate::report::imod::DIRTY_PLAYER);
                }
                let alt = if alt_broken {
                    let (base, dice, cas) = injury_roll_full(ctx, defender, alt_injury_modifier);
                    if dice.0 == dice.1 {
                        alt_doubles |= FOUL_INJURY_DOUBLE;
                    }
                    if D::RECORDS {
                        let p = &ctx.pos.players[defender as usize];
                        let mods = foul_injury_mods(p, alt_injury_modifier > 0, false, dice.0 + dice.1 + alt_injury_modifier);
                        alt_rolls = Some(rolls((n1, n2), alt_list, Some(dice), mods, cas, 1));
                    }
                    Injury { base, armor_broken: true, ..fallen }
                } else {
                    if D::RECORDS {
                        alt_rolls = Some(rolls((n1, n2), alt_list, None, 0, CasRoll::default(), 1));
                    }
                    fallen
                };
                alternate = Some((alt, alt_doubles));
            }
        }
        Some(SkillId::OldPro) => {
            // `OldProModification::modify_armour` (12-26): not against `ignoresArmourModifiersFromSkills`;
            // Pro available for the fouler; the armour held (a foul is not self-inflicted) or a
            // spotted foul (a double). The lower die (the second of a double) is tried as a 6:
            // `armourModificationCantHelp` unless a spotted foul; then one new die (**D6**). The
            // alternate's armour, its modifiers cleared: `foul_armour_roll(roll = false)` rebuilds
            // the assists, the Foul +1, the chainsaw's 3 and then Dirty Player. Broken, its injury
            // roll (**D6, D6**; Dirty Player's 1 when the armour did not take it); the original's
            // after it.
            let spotted = d1 == d2;
            if !iron_hard_skin && (!broken || spotted) && crate::reroll::pro_available(&ctx.pos, attacker)? {
                let first = d1 < d2;
                let tried = if first { 6 + d2 } else { d1 + 6 };
                if spotted || tried + assists + dp_on_armour as i32 >= av {
                    let die = ctx.dice.d6(RollKind::Armour);
                    let (n1, n2) = if first { (die, d2) } else { (d1, die) };
                    if D::RECORDS {
                        let old = if first { d1 } else { d2 };
                        ctx.dice.report(crate::report::Rep::OldProDice { defender, mode: fallen.mode, player: attacker, old: old as i8, new: die as i8, self_inflicted: false });
                    }
                    let mut alt_doubles = if n1 == n2 { FOUL_ARMOUR_DOUBLE } else { 0 };
                    let raw = n1 + n2;
                    // The alternate's armour is judged with the rebuilt modifiers only
                    // (`modify_armour` clears them, `armor_broken = false`, then
                    // `foul_armour_roll(roll = false)` re-adds the assists and recalculates): dice
                    // that alone reach the armour do not break it against defensive assists
                    // (F17.1 close-out, scene `oldprofoul`).
                    let (alt_broken, alt_injury_modifier) = if raw + assists >= av {
                        (true, dirty_player as i32)
                    } else if dirty_player_armour {
                        (raw + assists + 1 >= av, 0)
                    } else {
                        (false, 0)
                    };
                    // The cleared modifiers rebuilt: the alternate is rolled again unbroken
                    // (`modification_aware_injury_type_server`: `armor_broken = false`, then
                    // `foul_armour_roll(roll = false)`), so the assists, the Foul +1 and the
                    // chainsaw's 3 are always on it (also when the dice alone break the armour,
                    // F17.1 L5: oldPro run seed 49956), Dirty Player joining a check that did not
                    // break.
                    let alt_list = if dirty_player_armour && raw + assists < av {
                        crate::report::mods_add(armour_base, crate::report::imod::DIRTY_PLAYER)
                    } else {
                        armour_base
                    };
                    let alt = if alt_broken {
                        let (base, dice, cas) = injury_roll_full(ctx, defender, alt_injury_modifier);
                        if dice.0 == dice.1 {
                            alt_doubles |= FOUL_INJURY_DOUBLE;
                        }
                        if D::RECORDS {
                            let p = &ctx.pos.players[defender as usize];
                            let mods = foul_injury_mods(p, alt_injury_modifier > 0, false, dice.0 + dice.1 + alt_injury_modifier);
                            alt_rolls = Some(rolls((n1, n2), alt_list, Some(dice), mods, cas, 1));
                        }
                        Injury { base, armor_broken: true, ..fallen }
                    } else {
                        if D::RECORDS {
                            alt_rolls = Some(rolls((n1, n2), alt_list, None, 0, CasRoll::default(), 1));
                        }
                        fallen
                    };
                    alternate = Some((alt, alt_doubles));
                }
            }
        }
        // Savage Mauling has no armour modification; its injury one comes below.
        Some(SkillId::SavageMauling) | None => {}
        Some(m) => {
            let facts = ArmourFacts {
                dice: Some((d1, d2)),
                broken,
                modifier: Some(assists + dp_on_armour as i32),
                mighty_blow: false,
                ignores: iron_hard_skin,
            };
            if armour_may_fire(&ctx.pos, m, t, attacker, defender, ApothecaryMode::Defender, facts) {
                return None;
            }
        }
    }
    let alternate = match alternate {
        Some((alt, d)) => Some((evaluated(&ctx.pos, Injury { request: false, ..alt })?, d)),
        None => None,
    };
    if !broken {
        if D::RECORDS {
            report_rolls(ctx, defender, ApothecaryMode::Defender, rolls((d1, d2), armour_list, None, 0, CasRoll::default(), 0));
            if let Some(r) = alt_rolls {
                report_rolls(ctx, defender, ApothecaryMode::Defender, r);
            }
        }
        return Some((fallen, doubles, alternate));
    }
    if alternate.is_none() && grit_blocks(&ctx.pos, defender) {
        return None;
    }
    let i1 = ctx.dice.d6(RollKind::Injury);
    let i2 = ctx.dice.d6(RollKind::Injury);
    if i1 == i2 {
        doubles |= FOUL_INJURY_DOUBLE;
    }
    let (base, cas) = injury_or_casualty_full(ctx, defender, i1 + i2 + injury_modifier);
    let injury = Injury { base, armor_broken: true, ..fallen };
    // The context's injury modifiers: Dirty Player and A Sneaky Pair not spent on the armour.
    let own = if D::RECORDS {
        let p = &ctx.pos.players[defender as usize];
        let mods = foul_injury_mods(p, dirty_player && !dp_on_armour, sneaky && !sneaky_on_armour, i1 + i2 + injury_modifier);
        rolls((d1, d2), armour_list, Some((i1, i2)), mods, cas, 0)
    } else {
        rolls((d1, d2), 0, None, 0, CasRoll::default(), 0)
    };
    let mut alternate = alternate;
    match modification {
        Some(SkillId::SavageMauling) if alternate.is_none() => {
            // `try_injury_modification`: no casualty, or a spotted foul (the injury dice equal);
            // `allowed_for_attacker_and_defender_teams` true.
            if !injury.is_casualty() || i1 == i2 {
                let n1 = ctx.dice.d6(RollKind::Injury);
                let n2 = ctx.dice.d6(RollKind::Injury);
                let (alt_base, alt_cas) = injury_or_casualty_full(ctx, defender, n1 + n2 + injury_modifier);
                if D::RECORDS {
                    let mods = thick_skull_mod(own.injury_mods, &ctx.pos.players[defender as usize], n1 + n2 + injury_modifier);
                    alt_rolls = Some(Rolls { alt: 2, injury: Some((n1, n2)), injury_mods: mods, cas: alt_cas, ..own });
                }
                let alt_doubles = doubles & FOUL_ARMOUR_DOUBLE | if n1 == n2 { FOUL_INJURY_DOUBLE } else { 0 };
                let alt = evaluated(&ctx.pos, Injury { base: alt_base, request: false, ..injury })?;
                alternate = Some((alt, alt_doubles));
            }
        }
        // (Old Pro has no injury modification.)
        Some(SkillId::LoneFouler) | Some(SkillId::SavageMauling) | Some(SkillId::OldPro) | None => {}
        Some(m) => {
            if injury_may_fire(&ctx.pos, m, t, attacker, defender, ApothecaryMode::Defender, base) {
                return None;
            }
        }
    }
    if D::RECORDS {
        report_rolls(ctx, defender, ApothecaryMode::Defender, own);
        if let Some(r) = alt_rolls {
            report_rolls(ctx, defender, ApothecaryMode::Defender, r);
        }
    }
    let injury = evaluated(&ctx.pos, injury)?;
    Some((injury, doubles, alternate))
}

/// The report's injury type of a foul (`InjuryTypeFoul` "foul" / "foulWithChainsaw",
/// `InjuryTypeFoulForSpp` "foulForSpp" with or without the chainsaw).
fn foul_ty(frenzy: bool, using_chainsaw: bool) -> u8 {
    if frenzy {
        crate::report::ity::FOUL_FOR_SPP
    } else if using_chainsaw {
        crate::report::ity::FOUL_WITH_CHAINSAW
    } else {
        crate::report::ity::FOUL
    }
}

/// The injury modifiers of a foul's injury roll (`foul_injury_roll`: the attacker's skills, then
/// the defender's, then Thick Skull from the interpretation): Dirty Player and A Sneaky Pair
/// when not spent on the armour, Stunty, Thick Skull when it changed `total`.
fn foul_injury_mods(p: &PlayerData, dirty_player: bool, sneaky: bool, total: i32) -> u64 {
    use crate::report::{imod, mods_add};
    let mut m = 0;
    if dirty_player {
        m = mods_add(m, imod::DIRTY_PLAYER);
    }
    if sneaky {
        m = mods_add(m, imod::A_SNEAKY_PAIR);
    }
    if p.has_skill(SkillId::Stunty) {
        m = mods_add(m, imod::STUNTY);
    }
    thick_skull_mod(m, p, total)
}

/// `handle_injury` for `InjuryTypeBallAndChain` (no attacker; `drop_player_rng` of a player with
/// `placedProneCausesInjuryRoll`, in the apothecary mode of the drop). The armour is broken
/// without a roll (no Lucky Charm then: it needs an armour roll); BALL_AND_CHAIN_PITCH_INVASION
/// (on in every game the fast core plays) fixes the injury roll at 5 + 5 without dice, and the
/// defender's injury modifiers (Stunty's is worth 0) leave the 10 a casualty under every
/// interpretation (Stunty, Thick Skull): the casualty roll, **D16, D6**. The type is no
/// modification-aware one, so no Dwarfen Grit; it can use the apothecary (`evaluated`; the
/// knock-out that bars a Ball and Chain player from it does not happen).
///
/// Every apothecary mode, THROWN_PLAYER among them (m37 round 7: a Ball and Chain player named
/// as the thrown player of a team-mate throw; the engine rolls the same type in that mode).
/// `None` only off the slots or as [`casualty_roll`]. (A niggling injury: as
/// [`handle_crowd_push`]; it counts on the casualty roll.)
pub fn handle_ball_and_chain<D: Dice>(ctx: &mut Ctx<D>, defender: Slot, mode: ApothecaryMode) -> Option<Injury> {
    if defender as usize >= SLOTS {
        return None;
    }
    let base = ball_and_chain_casualty(ctx, defender, mode, kind::BALL_AND_CHAIN);
    evaluated(
        &ctx.pos,
        Injury { defender, mode, base, armor_broken: true, attacker: NO_SLOT, request: false, kind: kind::BALL_AND_CHAIN },
    )
}

/// The casualty roll of a Ball and Chain injury (the fixed 5 + 5), its rolls recorded for the
/// report under `k` (the defender's injury modifiers: Stunty; Thick Skull does not change a 10).
fn ball_and_chain_casualty<D: Dice>(ctx: &mut Ctx<D>, defender: Slot, mode: ApothecaryMode, k: u8) -> u32 {
    let (base, cas) = casualty_full(ctx, defender);
    if D::RECORDS {
        let mods = plain_injury_mods(0, &ctx.pos.players[defender as usize], 10);
        let rolls = Rolls { kind: k, ty: crate::report::ity::BALL_AND_CHAIN, alt: 0, armour: None, armour_mods: 0, injury: Some((5, 5)), injury_mods: mods, cas };
        report_rolls(ctx, defender, mode, rolls);
    }
    base
}

/// `wrestle_behaviour::drop_both`'s second injury of a Ball and Chain defender:
/// `InjuryTypeBallAndChain` with the acting player `attacker` as its attacker, mode DEFENDER,
/// kind [`kind::BALL_AND_CHAIN_HIT`]. The fixed injury roll 5 + 5 is a casualty with any injury
/// modifier the attacker adds (no BB2025 injury modifier lowers it), so the dice are those of
/// [`handle_ball_and_chain`].
pub fn handle_ball_and_chain_hit<D: Dice>(ctx: &mut Ctx<D>, attacker: Slot, defender: Slot) -> Option<Injury> {
    if defender as usize >= SLOTS || attacker as usize >= SLOTS {
        return None;
    }
    let base = ball_and_chain_casualty(ctx, defender, ApothecaryMode::Defender, kind::BALL_AND_CHAIN_HIT);
    evaluated(
        &ctx.pos,
        Injury { defender, mode: ApothecaryMode::Defender, base, armor_broken: true, attacker, request: false, kind: kind::BALL_AND_CHAIN_HIT },
    )
}

/// `drop_player_rng`: the player goes PRONE and the ball he stands on comes loose. The
/// parameters go out through `fx` in the engine's order. A Ball and Chain player
/// (`placedProneCausesInjuryRoll`) is not placed prone: his injury ([`handle_ball_and_chain`])
/// goes out first as INJURY_RESULT, and the ball is handled as for any player.
pub fn drop_player<D: Dice>(ctx: &mut Ctx<D>, fx: &mut Fx, slot: Slot, eligible_for_safe_pair_of_hands: bool, mode: ApothecaryMode) -> Result<(), Unported> {
    let coord = ctx.pos.board.coord(slot);
    let Some(state) = ctx.pos.board.state(slot) else { return Ok(()) };
    if coord == Coord::NONE {
        return Ok(());
    }
    if ctx.pos.players[slot as usize].has_prop(prop::PLACED_PRONE_CAUSES_INJURY_ROLL) {
        let Some(injury) = handle_ball_and_chain(ctx, slot, mode) else {
            // (m37 round 7, class a) handle_ball_and_chain is total on the slots (every mode).
            debug_assert!(false, "drop_player: a Ball and Chain player off the slots");
            return Err(Unported("ball and chain placed prone"));
        };
        fx.publish(ParamKey::InjuryResult, injury.pack());
        return drop_ball(&mut ctx.pos, fx, slot, coord, eligible_for_safe_pair_of_hands);
    }
    let pos = &mut ctx.pos;
    let base = state.base();
    if base != PRONE && base != STUNNED {
        let mut s = state;
        if base != HIT_ON_GROUND {
            s = s.change_rooted(false);
        }
        s = s.change_base(PRONE);
        if slot == pos.acting.slot && mode != ApothecaryMode::ThrownPlayer {
            s = s.change_active(false);
        }
        pos.board.set_state(slot, s);
    }
    drop_ball(pos, fx, slot, coord, eligible_for_safe_pair_of_hands)
}

/// The part of `drop_player_rng` after the state change (or the Ball and Chain injury): the
/// ball the player carried or stands on, the move squares.
fn drop_ball(pos: &mut Position, fx: &mut Fx, slot: Slot, coord: Coord, eligible_for_safe_pair_of_hands: bool) -> Result<(), Unported> {
    let carried = has_ball(pos, slot);
    if eligible_for_safe_pair_of_hands && carried {
        fx.publish(ParamKey::DroppedBallCarrier, slot as i32);
    }
    if pos.g.ball == coord && pos.g.turn_mode != TurnMode::Blitz {
        pos.g.ball_moving = true;
        // The parameter value is the mode's discriminant; the payload value is one more.
        fx.publish(ParamKey::CatchScatterThrowInMode, catch_mode::SCATTER_BALL as i32 - 1);
        if carried {
            let end_turn = match pos.g.turn_mode {
                TurnMode::BombHome | TurnMode::BombHomeBlitz => is_home_slot(slot),
                TurnMode::BombAway | TurnMode::BombAwayBlitz => !is_home_slot(slot),
                TurnMode::PassBlock | TurnMode::DumpOffPassBlock => false,
                _ => pos.is_active_team(slot),
            };
            if end_turn {
                fx.publish(ParamKey::EndTurn, 1);
            }
        }
    }
    update_move_squares(pos, false)
}

/// `stun_player_rng` where the engine discards the parameters it returns but the Ball & Chain
/// injury (the Pitch Invasion on the newest revision): the player goes STUNNED and inactive,
/// the ball he stands on comes loose (no parameter), the move squares are redone. A Ball and
/// Chain player is not stunned: his injury ([`handle_ball_and_chain`] in `mode`) goes out as
/// an ordered INJURY_RESULT (after the pushes made before), the ball as for any player.
pub fn stun_player<D: Dice>(ctx: &mut Ctx<D>, fx: &mut Fx, slot: Slot, mode: ApothecaryMode) -> Result<(), Unported> {
    let coord = ctx.pos.board.coord(slot);
    let Some(state) = ctx.pos.board.state(slot) else { return Ok(()) };
    if coord == Coord::NONE {
        return Ok(());
    }
    let ball_and_chain = ctx.pos.players[slot as usize].has_prop(prop::PLACED_PRONE_CAUSES_INJURY_ROLL);
    if ball_and_chain {
        let Some(injury) = handle_ball_and_chain(ctx, slot, mode) else {
            // (m37 round 7, class a) handle_ball_and_chain is total on the slots (every mode).
            debug_assert!(false, "stun_player: a Ball and Chain player off the slots");
            return Err(Unported("ball and chain stunned"));
        };
        fx.then_publish(ParamKey::InjuryResult, injury.pack());
    }
    let pos = &mut ctx.pos;
    let base = state.base();
    if !ball_and_chain && base != PRONE && base != STUNNED {
        let mut s = state;
        if base != HIT_ON_GROUND {
            s = s.change_rooted(false);
        }
        pos.board.set_state(slot, s.change_base(STUNNED).change_active(false));
    }
    if pos.g.ball == coord && pos.g.turn_mode != TurnMode::Blitz {
        pos.g.ball_moving = true;
    }
    update_move_squares(pos, false)
}

/// `UtilBox::put_player_into_box` for a reserve, a knocked-out player, a casualty or a missing
/// player (a raised Thrall): the first free row of the column of his state and team. Nothing for
/// another state.
pub(crate) fn put_into_box(pos: &mut Position, slot: Slot) {
    let home = is_home_slot(slot);
    let x = match pos.board.state(slot).map(|s| s.base()) {
        Some(MISSING) if home => MNG_HOME_X,
        Some(MISSING) => MNG_AWAY_X,
        Some(RESERVE) if home => RSV_HOME_X,
        Some(RESERVE) => RSV_AWAY_X,
        Some(KNOCKED_OUT) if home => KO_HOME_X,
        Some(KNOCKED_OUT) => KO_AWAY_X,
        Some(BADLY_HURT) if home => BH_HOME_X,
        Some(BADLY_HURT) => BH_AWAY_X,
        Some(SERIOUS_INJURY) if home => SI_HOME_X,
        Some(SERIOUS_INJURY) => SI_AWAY_X,
        Some(RIP) if home => RIP_HOME_X,
        Some(RIP) => RIP_AWAY_X,
        _ => return,
    };
    pos.board.remove_coord(slot);
    let mut y = 0;
    while pos.board.player_at(Coord::new(x, y)) != NO_SLOT {
        y += 1;
    }
    pos.board.set_coord(slot, Coord::new(x, y));
}

/// Whether `update_player_state_dependent_properties` can be redone from what `Position`
/// holds when a player leaves the pitch: no partner property on either team (the partner
/// enhancement of `check_for_missing_partners` is not held). The Leader re-rolls are
/// (`Scalars::leaders`, `kickoff::update_player_state_dependent_properties`).
fn state_dependent_properties_held(pos: &Position) -> bool {
    let mut s = 0;
    while s < SLOTS {
        if pos.players[s].has_prop(prop::REDUCES_LONER_ROLL_IF_PARTNER_IS_HURT) {
            return false;
        }
        s += 1;
    }
    true
}

/// `UtilServerGame::update_player_state_dependent_properties` after a player went to a box:
/// the Leader re-rolls of both teams and the single-use re-rolls. `Err` with a partner
/// property ([`state_dependent_properties_held`], checked by the callers before they change
/// anything).
fn update_state_dependent_properties<D: crate::dice::Dice>(pos: &mut Position, dice: &mut D) -> Result<(), Unported> {
    if !crate::steps::kickoff::update_player_state_dependent_properties(pos, dice) {
        debug_assert!(false, "Two for One is refused at entry (entry::class_c)");
        return Err(Unported("partner at a knock-out or casualty"));
    }
    Ok(())
}

/// The base states `InjuryResult::apply_to` ranks, in its order.
const PRECEDENCE: [u32; 7] = [PRONE, STUNNED, KNOCKED_OUT, BADLY_HURT, SERIOUS_INJURY, RIP, RESERVE];

fn rank(base: u32) -> Option<usize> {
    let mut i = 0;
    while i < PRECEDENCE.len() {
        if PRECEDENCE[i] == base {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// `InjuryResult::apply_to`, the part `Position` holds (the player results, the team's
/// suffered counters and the blood spots are not).
pub fn apply<D: crate::dice::Dice>(pos: &mut Position, dice: &mut D, injury: Injury) -> Result<(), Unported> {
    let slot = injury.defender;
    // First of all: a defender who is sent off at the end of the drive has used his secret
    // weapon.
    if pos.players[slot as usize].has_prop(prop::GETS_SENT_OFF_AT_END_OF_DRIVE) {
        pos.g.secret_weapon_used[slot as usize / TEAM_SLOTS] |= 1 << (slot as usize % TEAM_SLOTS);
    }
    // A result without an injury (a stab the armour held) changes nothing more.
    if injury.base == UNKNOWN {
        return Ok(());
    }
    let current = pos.board.state(slot);
    let set = match current.and_then(|c| rank(c.base())) {
        None => true,
        Some(cr) => rank(injury.base).is_some_and(|nr| nr > cr),
    };
    if !set {
        return Ok(());
    }
    // The states that go to a box (`put_player_into_box`, then the state-dependent properties).
    let boxed = injury.base == KNOCKED_OUT || injury.base == RESERVE || injury.is_casualty();
    if boxed && !state_dependent_properties_held(pos) {
        debug_assert!(false, "Two for One is refused at entry (entry::class_c)");
        return Err(Unported("partner at a knock-out or casualty"));
    }
    let state = current.unwrap_or(crate::pstate::PState(injury.base)).change_base(injury.base);
    pos.board.set_state(slot, state);
    // A stunned player is inactive when his team plays, or when it is the team of the original
    // bombardier (a bomb that hits his own team-mates).
    let bomber = pos.g.original_bombardier;
    let bomber_team = bomber != NO_SLOT && is_home_slot(bomber) == is_home_slot(slot);
    if injury.base == STUNNED && (pos.is_active_team(slot) || bomber_team) {
        pos.board.set_state(slot, state.change_active(false));
    }
    if boxed {
        put_into_box(pos, slot);
        update_state_dependent_properties(pos, dice)?;
    }
    Ok(())
}

/// `handle_regeneration_with_state`, the success branch: the player is a RESERVE (the state
/// is the injury context's with that base, so no bit of his state on the pitch stays), in his
/// box, every box is packed (`UtilBox::refresh_boxes`), and the state-dependent properties
/// are redone. `Err`: as [`apply`] for a player who goes to a box.
pub fn regenerate<D: crate::dice::Dice>(pos: &mut Position, dice: &mut D, slot: Slot) -> Result<(), Unported> {
    if !state_dependent_properties_held(pos) {
        debug_assert!(false, "Two for One is refused at entry (entry::class_c)");
        return Err(Unported("partner at a regeneration"));
    }
    pos.board.set_state(slot, crate::pstate::PState(RESERVE));
    put_into_box(pos, slot);
    pos.board.refresh_boxes();
    // (F17.2 W2) The player result's serious injury and decay are cleared (host carry).
    if D::RECORDS {
        dice.report(crate::report::Rep::Res(crate::report::Res::Regenerated { slot }));
    }
    update_state_dependent_properties(pos, dice)
}

/// `TurnMode::is_bomb_turn`.
pub fn is_bomb_turn(m: TurnMode) -> bool {
    matches!(m, TurnMode::BombHome | TurnMode::BombHomeBlitz | TurnMode::BombAway | TurnMode::BombAwayBlitz)
}

/// The injured team could be offered the Bretonnian Pastries for a knocked-out player
/// (`knockout_reserve_service::inducement_for`).
pub fn knockout_reserve_on_offer(pos: &Position, injury: Injury) -> bool {
    injury.base == KNOCKED_OUT && pos.turn[!is_home_slot(injury.defender) as usize].inducements & ind::KNOCKOUT_RESERVE != 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Path;
    use crate::pstate::{PState, BIT_ACTIVE, BIT_ROOTED, MOVING, STANDING};
    use crate::state::SkillSet;

    /// The live block injury (`handle_block_modified`, as `drop_falling_players` calls it) of a
    /// block whose attacker's injury modification does not fire: the result, the alternate
    /// asserted absent.
    fn block_plain<D: Dice>(c: &mut Ctx<D>, attacker: Slot, defender: Slot, mode: ApothecaryMode) -> Option<Injury> {
        handle_block_modified(c, attacker, defender, mode).map(|(i, alt)| {
            assert_eq!(alt, None, "an alternate result");
            i
        })
    }

    /// The live foul injury (`handle_foul_modified`, as `steps::foul` calls it) with no
    /// alternate: the result and its doubles.
    fn foul_plain<D: Dice>(c: &mut Ctx<D>, attacker: Slot, defender: Slot, using_chainsaw: bool) -> Option<(Injury, i32)> {
        handle_foul_modified(c, attacker, defender, using_chainsaw).map(|(i, doubles, alt)| {
            assert_eq!(alt, None, "an alternate result");
            (i, doubles)
        })
    }

    pub struct Fixed(pub &'static [i32], pub usize);
    impl Dice for Fixed {
        fn die(&mut self, _sides: u32, _kind: RollKind) -> i32 {
            self.1 += 1;
            self.0[self.1 - 1]
        }
        fn collections_next_int(&mut self, _bound: i32) -> i32 {
            0
        }
        fn main_calls(&self) -> u64 {
            self.1 as u64
        }
    }

    const P: Slot = 3;

    fn ctx(rolls: &'static [i32], av: i8) -> Box<Ctx<Fixed>> {
        let mut c = Box::new(Ctx { pos: Position::blank(), dice: Fixed(rolls, 0), path: Path::EMPTY });
        c.pos.board.set_coord(P, Coord::new(5, 5));
        c.pos.board.set_state(P, PState(MOVING | BIT_ACTIVE));
        c.pos.players[P as usize].stats[stat::AV] = av;
        c.pos.acting.slot = P;
        c
    }

    fn with_skill(c: &mut Ctx<Fixed>, s: SkillId) {
        let mut skills = SkillSet::EMPTY;
        skills.insert(s);
        c.pos.players[P as usize].set_skills(skills);
    }

    #[test]
    fn a_result_packs_into_a_word_and_back() {
        for base in [PRONE, STUNNED, KNOCKED_OUT, BADLY_HURT, SERIOUS_INJURY, RIP, RESERVE] {
            for (defender, mode) in [(0, ApothecaryMode::Attacker), (63, ApothecaryMode::SquigRage), (40, ApothecaryMode::Defender)] {
                for armor_broken in [false, true] {
                    // (No dodge fall has the mode DEFENDER: its code is FOUL_CHAINSAW's there; nor
                    // an attacker in the mode ATTACKER: that is SABOTAGED's code.)
                    let k = if base == RIP || mode == ApothecaryMode::Defender {
                        kind::BLOCK
                    } else if mode == ApothecaryMode::Attacker {
                        kind::GFI
                    } else {
                        kind::DODGE
                    };
                    // (A block injury always has an attacker: without one its code is the Ball
                    // and Chain's.)
                    let attacker = if armor_broken || k == kind::BLOCK { 63 - defender } else { NO_SLOT };
                    let i = Injury { defender, mode, base, armor_broken, attacker, request: armor_broken, kind: k };
                    assert_eq!(Injury::unpack(i.pack()), Some(i));
                    let w = i.words();
                    assert_eq!(Injury::of_words(w[0], w[1]), Some(i));
                    assert!(i.pack() > 0);
                    let d = DropCtx {
                        injury: i,
                        end_turn: armor_broken,
                        eligible_for_safe_pair_of_hands: true,
                        requires_armour_break: !armor_broken,
                        already_dropped: false,
                        end_turn_without_knockdown: armor_broken,
                    };
                    assert_eq!(DropCtx::unpack(d.pack()), Some(d));
                    assert_eq!(Sfc::unpack(Sfc::Drop(d).pack()), Some(Sfc::Drop(d)));
                    assert_eq!(Sfc::unpack(Sfc::DropDeferred(d).pack()), Some(Sfc::DropDeferred(d)));
                    assert!(Sfc::DropDeferred(d).pack() > 0);
                    assert_eq!(Sfc::Drop(d).mode(), mode);
                }
            }
        }
        // The lash-out at a ball carrier: the mode ANIMAL_SAVAGERY, a context that ends the turn.
        for base in [PRONE, STUNNED, BADLY_HURT, RIP] {
            let i = Injury { defender: 40, mode: ApothecaryMode::AnimalSavagery, base, armor_broken: base != PRONE, attacker: 7, request: false, kind: kind::BLOCK };
            let d = DropCtx { injury: i, end_turn: true, eligible_for_safe_pair_of_hands: true, requires_armour_break: false, already_dropped: false, end_turn_without_knockdown: false };
            assert_eq!(Sfc::unpack(Sfc::DropSavageryControl(d).pack()), Some(Sfc::DropSavageryControl(d)));
            assert_eq!(Sfc::unpack(Sfc::Drop(d).pack()), Some(Sfc::Drop(d)));
            assert_eq!(Sfc::DropSavageryControl(d).drop_context(), Some(d));
        }
        // The Ball and Chain injury with an attacker (Wrestle): its own kind in the mode
        // DEFENDER, the attacker kept; in another mode the fourth kind bit is refused.
        for base in [BADLY_HURT, SERIOUS_INJURY, RIP, RESERVE] {
            let i = Injury { defender: 40, mode: ApothecaryMode::Defender, base, armor_broken: true, attacker: 3, request: base != RESERVE, kind: kind::BALL_AND_CHAIN_HIT };
            assert_eq!(Injury::unpack(i.pack()), Some(i));
            let w = i.words();
            assert_eq!(Injury::of_words(w[0], w[1]), Some(i));
            assert_eq!(Injury::unpack(Injury { mode: ApothecaryMode::Attacker, ..i }.pack()), None);
        }
        assert_eq!(Injury::unpack(0), None);
        assert_eq!(Injury::of_words(0, 0), None);
        assert_eq!(DropCtx::unpack(0), None);
        assert_eq!(Sfc::unpack(0), None);
        for t in [fall::GFI, fall::DODGE] {
            assert_eq!(Sfc::unpack(Sfc::Type(t).pack()), Some(Sfc::Type(t)));
            assert_eq!(Sfc::Type(t).mode(), ApothecaryMode::Attacker);
        }
        // A dodge fall next to an arm bar player carries his slot.
        for slot in [0, 31, 63] {
            let t = fall::dodge_for_spp(slot);
            assert_eq!(fall::arm_bar_of(t), Some(slot));
            assert_eq!(Sfc::unpack(Sfc::Type(t).pack()), Some(Sfc::Type(t)));
        }
        assert_eq!(fall::arm_bar_of(fall::DODGE), None);
        assert_eq!(Sfc::unpack(Sfc::Type(0).pack()), None);
        assert_eq!(Sfc::unpack(Sfc::Type(fall::DODGE_FOR_SPP + SLOTS as i32).pack()), None);
    }

    /// `InjuryTypeDropDodgeForSpp` (`armour_roll`, `injury_roll`): the arm bar player is the
    /// attacker; his +1 goes on the armour roll the dice did not break, else on the injury roll.
    #[test]
    fn a_dodge_fall_next_to_an_arm_bar_player() {
        const A: Slot = 40;
        let rig = |rolls: &'static [i32], av| {
            let mut c = ctx(rolls, av);
            let mut skills = SkillSet::EMPTY;
            skills.insert(SkillId::ArmBar);
            c.pos.players[A as usize].set_skills(skills);
            c
        };
        // 7 against 8: the +1 breaks the armour, the injury roll has no modifier (7: stunned).
        let mut c = rig(&[3, 4, 3, 4], 8);
        let i = handle_dodge_for_spp(&mut c, P, A).unwrap();
        assert_eq!((i.base, i.armor_broken, i.attacker, i.kind, i.mode), (STUNNED, true, A, kind::DODGE_FOR_SPP, ApothecaryMode::Attacker));
        assert_eq!(Injury::unpack(i.pack()), Some(i));
        assert_eq!(c.dice.main_calls(), 4);
        // 6 against 8: holds.
        let mut c = rig(&[3, 3], 8);
        let i = handle_dodge_for_spp(&mut c, P, A).unwrap();
        assert_eq!((i.base, i.armor_broken, i.attacker), (PRONE, false, A));
        assert_eq!(Injury::unpack(i.pack()), Some(i));
        // The dice break it alone: the +1 is on the injury roll (7 + 1: knocked out).
        let mut c = rig(&[4, 4, 3, 4], 8);
        assert_eq!(handle_dodge_for_spp(&mut c, P, A).unwrap().base, KNOCKED_OUT);
        // injury_type_drop_jump.rs `armour_roll` / `injury_roll`: the Arm Bar of the diving
        // tackler the type names, as above (no attacker on the result).
        let mut c = rig(&[3, 4, 3, 4], 8);
        let i = handle_drop_jump(&mut c, P, Coord::new(5, 5), A).unwrap();
        assert_eq!((i.base, i.armor_broken, i.attacker, i.kind), (STUNNED, true, NO_SLOT, kind::DROP_JUMP));
        let mut c = rig(&[4, 4, 3, 4], 8);
        assert_eq!(handle_drop_jump(&mut c, P, Coord::new(5, 5), A).map(|i| i.base), Some(KNOCKED_OUT));
        let mut c = rig(&[3, 3], 8);
        assert_eq!(handle_drop_jump(&mut c, P, Coord::new(5, 5), A).map(|i| i.armor_broken), Some(false));
        // modification_aware_injury_type_server.rs `standard_armour_roll`: the dodger's own
        // chainsaw adds 3 first (2 + 3 = 5 against 8 holds, the +1 does not reach; 3 + 3 + 3
        // breaks alone, so the +1 goes on the injury roll: 3 + 4 + 1, knocked out).
        let mut c = rig(&[1, 1], 8);
        with_skill(&mut c, SkillId::Chainsaw);
        assert_eq!(handle_dodge_for_spp(&mut c, P, A).map(|i| i.armor_broken), Some(false));
        let mut c = rig(&[3, 3, 3, 4], 8);
        with_skill(&mut c, SkillId::Chainsaw);
        assert_eq!(handle_dodge_for_spp(&mut c, P, A).map(|i| (i.armor_broken, i.base)), Some((true, KNOCKED_OUT)));
        // modification_aware_injury_type_server.rs `a_broken_armour_offers_the_defenders_dwarfen_
        // grit_from_the_switch_on`, dwarfen_grit_modification.rs `only_a_rolled_broken_armour_is_
        // re_rolled`: an unused Dwarfen Grit is offered on a broken armour (not held, after the
        // armour dice), not on one that holds, nor once used.
        let mut c = rig(&[4, 4, 3, 4], 8);
        with_skill(&mut c, SkillId::DwarfenGrit);
        assert_eq!(handle_dodge_for_spp(&mut c, P, A), None);
        assert_eq!(c.dice.main_calls(), 2);
        let mut c = rig(&[3, 3], 8);
        with_skill(&mut c, SkillId::DwarfenGrit);
        assert_eq!(handle_dodge_for_spp(&mut c, P, A).map(|i| i.armor_broken), Some(false));
        let mut c = rig(&[4, 4, 3, 4], 8);
        with_skill(&mut c, SkillId::DwarfenGrit);
        c.pos.used[P as usize].insert(SkillId::DwarfenGrit);
        assert_eq!(handle_dodge_for_spp(&mut c, P, A).map(|i| i.base), Some(KNOCKED_OUT));
        // An attacker's Dwarfen Grit is filtered out (`!applies_to_defender`): no modification.
        assert!(!has_modification_skill(&c.pos.players[P as usize]));
        // A Ball & Chain dodger (`handle_injury` breaks the armour; `standard_armour_roll` rolls
        // none on a broken one): the +1 on the injury roll (3 + 3 + 1 = 7, a stun made a
        // knock-out, without the apothecary).
        let mut c = rig(&[3, 3], 8);
        with_skill(&mut c, SkillId::BallAndChain);
        let i = handle_dodge_for_spp(&mut c, P, A).unwrap();
        assert_eq!((i.base, i.armor_broken, i.request, i.attacker), (KNOCKED_OUT, true, false, A));
        assert_eq!(c.dice.main_calls(), 2);
    }

    /// The kinds that go with one apothecary mode share the fourth kind code; the turn-over
    /// context is a HIT_PLAYER context.
    #[test]
    fn the_special_kinds_pack_with_their_mode() {
        for (mode, k) in [
            (ApothecaryMode::Defender, kind::FOUL),
            (ApothecaryMode::ThrownPlayer, kind::TTM_LANDING),
            (ApothecaryMode::HitPlayer, kind::TTM_HIT_PLAYER),
            (ApothecaryMode::Attacker, kind::DODGE_FOR_SPP),
        ] {
            for defender in [0, 63] {
                let i = Injury { defender, mode, kind: k, attacker: 5, ..Injury::FALL };
                assert_eq!(Injury::unpack(i.pack()), Some(i));
                let w = i.words();
                assert_eq!(Injury::of_words(w[0], w[1]), Some(i));
                // The plain kinds keep their codes in every mode but BLOCK in THROWN_PLAYER,
                // whose code is the fumbled kick's.
                let b = Injury { kind: kind::BLOCK, ..i };
                let back = if matches!(mode, ApothecaryMode::ThrownPlayer) { kind::KTM_FUMBLE } else { kind::BLOCK };
                assert_eq!(Injury::unpack(b.pack()), Some(Injury { kind: back, ..b }));
            }
        }
        // A kind with another mode than its own does not come back.
        let wrong = Injury { mode: ApothecaryMode::Catcher, kind: kind::FOUL, ..Injury::FALL };
        assert_eq!(Injury::unpack(wrong.pack()), None);
        let wrong = Injury { mode: ApothecaryMode::Attacker, kind: kind::FOUL, attacker: 5, ..Injury::FALL };
        assert_eq!(Injury::unpack(wrong.pack()).map(|i| i.kind), Some(kind::DODGE_FOR_SPP));
        // The fourth code of the mode ATTACKER without an attacker: the jumper's fall.
        let wrong = Injury { mode: ApothecaryMode::Attacker, kind: kind::FOUL, ..Injury::FALL };
        assert_eq!(Injury::unpack(wrong.pack()).map(|i| i.kind), Some(kind::DROP_JUMP));
        let jump = Injury { defender: 7, mode: ApothecaryMode::Attacker, kind: kind::DROP_JUMP, base: STUNNED, armor_broken: true, ..Injury::FALL };
        assert_eq!(Injury::unpack(jump.pack()), Some(jump));
        assert_eq!(DropCtx::unpack(DropCtx { injury: jump, end_turn: true, eligible_for_safe_pair_of_hands: true, requires_armour_break: false, already_dropped: false, end_turn_without_knockdown: false }.pack()).map(|d| d.injury), Some(jump));
        assert_eq!(fall::jump_tackler_of(fall::drop_jump(NO_SLOT)), Some(NO_SLOT));
        assert_eq!(fall::jump_tackler_of(fall::drop_jump(41)), Some(41));
        assert!(fall::is_known(fall::DROP_JUMP) && !fall::is_known(fall::DROP_JUMP - 1));
        assert_eq!(Sfc::unpack(Sfc::Type(fall::drop_jump(41)).pack()), Some(Sfc::Type(fall::drop_jump(41))));
        let wrong = Injury { mode: ApothecaryMode::Defender, kind: kind::TTM_LANDING, ..Injury::FALL };
        assert_eq!(Injury::unpack(wrong.pack()).map(|i| i.kind), Some(kind::FOUL));
        // The thrown player in the crowd: CROWD_PUSH in THROWN_PLAYER takes the code of GFI (a
        // knock-out he keeps apart from a landing: the apothecary heals it to RESERVE).
        for mode in [ApothecaryMode::CrowdPush, ApothecaryMode::ThrownPlayer] {
            let crowd = Injury { defender: 63, mode, kind: kind::CROWD_PUSH, base: KNOCKED_OUT, armor_broken: true, request: true, ..Injury::FALL };
            assert_eq!(Injury::unpack(crowd.pack()), Some(crowd));
            let w = crowd.words();
            assert_eq!(Injury::of_words(w[0], w[1]), Some(crowd));
        }
        let gfi = Injury { mode: ApothecaryMode::ThrownPlayer, ..Injury::FALL };
        assert_eq!(Injury::unpack(gfi.pack()).map(|i| i.kind), Some(kind::CROWD_PUSH));

        let hit = DropCtx {
            injury: Injury { defender: 0, mode: ApothecaryMode::HitPlayer, kind: kind::TTM_HIT_PLAYER, ..Injury::FALL },
            end_turn: false,
            eligible_for_safe_pair_of_hands: true,
            requires_armour_break: false,
            already_dropped: false,
            end_turn_without_knockdown: false,
        };
        let v = Sfc::DropTurnOver(hit).pack();
        assert!(v > 0);
        assert_eq!(Sfc::unpack(v), Some(Sfc::DropTurnOver(hit)));
        assert_eq!(Sfc::DropTurnOver(hit).mode(), ApothecaryMode::HitPlayer);
        assert_ne!(v, Sfc::Drop(hit).pack());
        // Only a HIT_PLAYER context has the turn-over command. (The kind code 0 of the modes
        // ATTACKER and DEFENDER is the plain context of a result with the third kind bit.)
        let other = DropCtx { injury: Injury { mode: ApothecaryMode::Catcher, kind: kind::BLOCK, ..hit.injury }, ..hit };
        assert_eq!(Sfc::unpack(Sfc::DropTurnOver(other).pack()), None);
    }

    /// The kinds of the third kind bit in a steady-footing context (the breathe fire's): a plain
    /// drop-player context in the modes ATTACKER and DEFENDER packs into 31 bits and back.
    #[test]
    fn a_high_kind_context_packs_into_a_steady_footing_context() {
        // The stabs have the mode DEFENDER only, the chainsaw kickbacks (with their codes) the
        // mode ATTACKER only.
        for (k, modes) in [
            (kind::STAB, &[ApothecaryMode::Defender][..]),
            (kind::STAB_FOR_SPP, &[ApothecaryMode::Defender][..]),
            (kind::CHAINSAW_KICKBACK, &[ApothecaryMode::Attacker][..]),
            (kind::CHAINSAW_FOUL_KICKBACK, &[ApothecaryMode::Attacker][..]),
            (kind::PROJECTILE_VOMIT, &[ApothecaryMode::Attacker, ApothecaryMode::Defender][..]),
            (kind::BREATHE_FIRE, &[ApothecaryMode::Attacker, ApothecaryMode::Defender][..]),
        ] {
            for &mode in modes {
                for (defender, attacker, base, broken) in [(0, 0, PRONE, false), (63, 40, RIP, true), (40, 63, UNKNOWN, false)] {
                    let injury = Injury { defender, mode, base, armor_broken: broken, attacker, request: broken, kind: k };
                    assert_eq!(Injury::unpack(injury.pack()), Some(injury));
                    for (end_turn, flags) in [(false, false), (true, true)] {
                        let d = DropCtx {
                            injury,
                            end_turn,
                            eligible_for_safe_pair_of_hands: !flags,
                            requires_armour_break: flags,
                            already_dropped: flags,
                            end_turn_without_knockdown: flags,
                        };
                        let v = Sfc::Drop(d).pack();
                        assert!(v > 0, "{k} {mode:?}");
                        assert_eq!(Sfc::unpack(v), Some(Sfc::Drop(d)), "{k} {mode:?}");
                        assert_eq!(Sfc::Drop(d).mode(), mode);
                        assert_eq!(Sfc::Drop(d).drop_context(), Some(d));
                    }
                }
            }
        }
        assert_eq!(kind::context_label(kind::BREATHE_FIRE, ApothecaryMode::Defender), Some(crate::enums::Label::DEFENDER_DROPPED));
        assert_eq!(kind::context_label(kind::BREATHE_FIRE, ApothecaryMode::Attacker), Some(crate::enums::Label::ATTACKER_DROPPED));
        assert!(!kind::may_have_no_injury(kind::BREATHE_FIRE));
        // The chainsaw kinds of the mode DEFENDER take the codes of GFI and DODGE.
        for k in [kind::CHAINSAW, kind::FOUL_CHAINSAW] {
            let i = Injury { defender: 40, mode: ApothecaryMode::Defender, base: UNKNOWN, attacker: 3, kind: k, ..Injury::FALL };
            assert_eq!(Injury::unpack(i.pack()), Some(i));
        }
        assert_eq!(kind::context_label(kind::CHAINSAW_FOUL_KICKBACK, ApothecaryMode::Attacker), Some(crate::enums::Label::APOTHECARY_ATTACKER));
        // The bomb keeps its fourth code with its mode.
        let bomb = Injury { mode: ApothecaryMode::SpecialEffect, kind: kind::BOMB, ..Injury::FALL };
        assert_eq!(Injury::unpack(bomb.pack()), Some(bomb));
    }

    /// injury_type_then_i_started_blastin.rs (`armor_save_leaves_no_injury`,
    /// `armor_break_results_in_injury_roll`, `failed_armour_places_prone_is_false`;
    /// `no_mighty_blow_no_injury_modifier`: the type has no attacker): armour that holds leaves
    /// no injury, broken armour rolls the injury; never an attacker, the mode DEFENDER; it packs
    /// as STAB's third-bit code without an attacker, alone and in a steady-footing context with
    /// the armour break required. Not held: a Ball and Chain defender (no die), an unused Dwarfen
    /// Grit on the broken armour (after the armour dice).
    #[test]
    fn the_blastin_injury() {
        let mut c = ctx(&[3, 4], 8);
        let i = handle_blastin(&mut c, P).unwrap();
        assert_eq!((i.base, i.armor_broken, i.attacker, i.kind, i.mode), (UNKNOWN, false, NO_SLOT, kind::BLASTIN, ApothecaryMode::Defender));
        assert_eq!(Injury::unpack(i.pack()), Some(i));
        assert!(kind::may_have_no_injury(kind::BLASTIN));
        let mut c = ctx(&[4, 4, 4, 4], 8);
        let i = handle_blastin(&mut c, P).unwrap();
        assert_eq!((i.base, i.armor_broken, i.attacker, i.kind), (KNOCKED_OUT, true, NO_SLOT, kind::BLASTIN));
        assert_eq!(c.dice.main_calls(), 4);
        assert_eq!(Injury::unpack(i.pack()), Some(i));
        // With an attacker the code is the stab's.
        let stab = Injury { attacker: 7, kind: kind::STAB, ..i };
        assert_eq!(Injury::unpack(Injury { attacker: 7, ..i }.pack()), Some(stab));
        let d = DropCtx {
            injury: i,
            end_turn: true,
            eligible_for_safe_pair_of_hands: true,
            requires_armour_break: true,
            already_dropped: false,
            end_turn_without_knockdown: false,
        };
        assert_eq!(DropCtx::unpack(d.pack()), Some(d));
        let v = Sfc::Drop(d).pack();
        assert!(v > 0);
        assert_eq!(Sfc::unpack(v), Some(Sfc::Drop(d)));
        let mut c = ctx(&[4, 4, 4, 4], 8);
        with_skill(&mut c, SkillId::DwarfenGrit);
        assert_eq!(handle_blastin(&mut c, P), None);
        assert_eq!(c.dice.main_calls(), 2);
        // A Ball & Chain defender rolls his armour (the type does not place a failed armour
        // prone); `convertStunToKO` makes his stun a knock-out, which gets no apothecary.
        let mut c = ctx(&[4, 4, 3, 3], 8);
        with_skill(&mut c, SkillId::BallAndChain);
        let i = handle_blastin(&mut c, P).unwrap();
        assert_eq!((i.base, i.armor_broken, i.request), (KNOCKED_OUT, true, false));
        assert_eq!(c.dice.main_calls(), 4);
        let mut c = ctx(&[3, 4], 8);
        with_skill(&mut c, SkillId::BallAndChain);
        assert_eq!(handle_blastin(&mut c, P).map(|i| (i.base, i.armor_broken)), Some((UNKNOWN, false)));
    }

    /// `InjuryTypeBreatheFire` (`armor_save_results_in_prone`, `armor_break_results_in_injury_roll`,
    /// `pre_broken_armour_is_not_rerolled` as a Ball and Chain defender that is not held): armour
    /// that holds places the player prone, broken armour rolls the injury; the "for SPP" type
    /// rolls alike.
    #[test]
    fn the_breathe_fire_injury() {
        const A: Slot = 40;
        let mut c = ctx(&[3, 4], 8);
        let i = handle_breathe_fire(&mut c, A, P, ApothecaryMode::Defender).unwrap();
        assert_eq!((i.base, i.armor_broken, i.attacker, i.kind, i.mode), (PRONE, false, A, kind::BREATHE_FIRE, ApothecaryMode::Defender));
        assert_eq!(Injury::unpack(i.pack()), Some(i));
        let mut c = ctx(&[4, 4, 4, 4], 8);
        let i = handle_breathe_fire(&mut c, P, P, ApothecaryMode::Attacker).unwrap();
        assert_eq!((i.base, i.armor_broken, i.attacker, i.mode), (KNOCKED_OUT, true, P, ApothecaryMode::Attacker));
        assert_eq!(c.dice.main_calls(), 4);
        // Not held: an unused Dwarfen Grit on the broken armour (after the armour dice).
        let mut c = ctx(&[4, 4, 4, 4], 8);
        with_skill(&mut c, SkillId::DwarfenGrit);
        assert_eq!(handle_breathe_fire(&mut c, A, P, ApothecaryMode::Defender), None);
        assert_eq!(c.dice.main_calls(), 2);
        // `pre_broken_armour_is_not_rerolled`: a Ball and Chain defender arrives with the
        // armour broken, rolls none, and his injury roll's stun is a knock-out without the
        // apothecary.
        let mut c = ctx(&[3, 3], 8);
        with_skill(&mut c, SkillId::BallAndChain);
        let i = handle_breathe_fire(&mut c, A, P, ApothecaryMode::Defender).unwrap();
        assert_eq!((i.base, i.armor_broken, i.request), (KNOCKED_OUT, true, false));
        assert_eq!(c.dice.main_calls(), 2);
        let mut c = ctx(&[4, 4, 4, 4], 8);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::ViolentInnovator);
        c.pos.players[A as usize].set_skills(skills);
        // (m37 round 8) `InjuryTypeBreatheFireForSpp` rolls as the plain type
        // (`armor_break_results_in_injury_roll`): held as the plain kind.
        let i = handle_breathe_fire(&mut c, A, P, ApothecaryMode::Defender).unwrap();
        assert_eq!((i.base, i.armor_broken, i.attacker, i.kind), (KNOCKED_OUT, true, A, kind::BREATHE_FIRE));
        assert_eq!(c.dice.main_calls(), 4);
        // His own failure is the plain type.
        let mut c = ctx(&[3, 4], 8);
        c.pos.players[P as usize].set_skills(skills);
        assert_eq!(handle_breathe_fire(&mut c, P, P, ApothecaryMode::Attacker).map(|i| i.base), Some(PRONE));
        // bb2025 injury_modifiers.rs `no_niggling_modifiers`: a niggling injury adds nothing
        // to the injury roll.
        let mut c = ctx(&[4, 4, 4, 4], 8);
        c.pos.players[P as usize].niggling = 1;
        assert_eq!(handle_breathe_fire(&mut c, A, P, ApothecaryMode::Defender).map(|i| i.base), Some(KNOCKED_OUT));
    }

    /// injury_type_ttm_hit_player_for_spp.rs `lethal_flight_adds_armor_modifier_against_opposing_team`,
    /// `lethal_flight_does_not_apply_against_own_team`,
    /// `lethal_flight_applies_to_injury_when_armor_already_broken`,
    /// `a_stunty_victim_is_read_on_the_ordinary_injury_table`: Lethal Flight's 1 on the armour
    /// that held, else on the injury; nothing against a team-mate; no Stunty table.
    #[test]
    fn the_ttm_hit_for_spp_takes_lethal_flight_once() {
        const LF: Slot = 40;
        const MATE: Slot = 9;
        let lethal = |c: &mut Ctx<Fixed>, s: Slot| {
            let mut skills = SkillSet::EMPTY;
            skills.insert(SkillId::LethalFlight);
            c.pos.players[s as usize].set_skills(skills);
        };
        // 4 + 3 against AV 8: Lethal Flight breaks it; the injury 4 + 4 has no modifier: KO.
        let mut c = ctx(&[4, 3, 4, 4], 8);
        lethal(&mut c, LF);
        let i = handle_ttm_hit_for_spp(&mut c, LF, P).unwrap();
        assert_eq!((i.base, i.armor_broken, i.mode, i.kind, i.attacker), (KNOCKED_OUT, true, ApothecaryMode::HitPlayer, kind::TTM_HIT_PLAYER, LF));
        assert_eq!(Injury::unpack(i.pack()), Some(i));
        // The dice break it: the 1 goes on the injury, 4 + 3 + 1 = 8: KO.
        let mut c = ctx(&[4, 4, 4, 3], 8);
        lethal(&mut c, LF);
        assert_eq!(handle_ttm_hit_for_spp(&mut c, LF, P).map(|i| i.base), Some(KNOCKED_OUT));
        // A team-mate: no modifier, 4 + 3 holds.
        let mut c = ctx(&[4, 3], 8);
        lethal(&mut c, MATE);
        assert_eq!(handle_ttm_hit_for_spp(&mut c, MATE, P).map(|i| (i.base, i.armor_broken)), Some((PRONE, false)));
        // A Stunty victim: 4 + 3 is STUNNED (not the Stunty table's KO), no Lethal Flight.
        let mut c = ctx(&[4, 4, 4, 3], 8);
        with_skill(&mut c, SkillId::Stunty);
        assert_eq!(handle_ttm_hit_for_spp(&mut c, LF, P).map(|i| i.base), Some(STUNNED));
        // `lethal_flight_applies_to_injury_when_armor_already_broken`: a Ball & Chain victim
        // arrives with the armour broken (no armour dice), Lethal Flight's 1 on the injury:
        // 4 + 3 + 1 = 8, KO, which gets no apothecary.
        let mut c = ctx(&[4, 3], 8);
        lethal(&mut c, LF);
        with_skill(&mut c, SkillId::BallAndChain);
        let i = handle_ttm_hit_for_spp(&mut c, LF, P).unwrap();
        assert_eq!((i.base, i.armor_broken, i.request), (KNOCKED_OUT, true, false));
        assert_eq!(c.dice.main_calls(), 2);
        // From a team-mate: no modifier, the stun of 3 + 3 is a knock-out (`convertStunToKO`).
        let mut c = ctx(&[3, 3], 8);
        lethal(&mut c, MATE);
        with_skill(&mut c, SkillId::BallAndChain);
        assert_eq!(handle_ttm_hit_for_spp(&mut c, MATE, P).map(|i| (i.base, i.request)), Some((KNOCKED_OUT, false)));
    }

    /// `InjuryTypeTTMHitPlayer` / `InjuryTypeTTMLanding` (`armor_save_results_in_prone`,
    /// `armor_break_results_in_injury_roll` of both files): the rolls of a fall; the landing
    /// carries the thrower as its attacker; no modification but Dwarfen Grit lists
    /// "TTMLanding", so the thrower's Old Pro plays no part.
    #[test]
    fn the_ttm_injuries_roll_like_a_fall() {
        let mut c = ctx(&[3, 4], 8);
        let i = handle_ttm_hit(&mut c, P).unwrap();
        assert_eq!((i.base, i.mode, i.kind, i.attacker), (PRONE, ApothecaryMode::HitPlayer, kind::TTM_HIT_PLAYER, NO_SLOT));
        let mut c = ctx(&[4, 4, 4, 4], 8);
        let i = handle_ttm_landing(&mut c, 7, P).unwrap();
        assert_eq!((i.base, i.armor_broken, i.mode, i.kind, i.attacker), (KNOCKED_OUT, true, ApothecaryMode::ThrownPlayer, kind::TTM_LANDING, 7));
        assert_eq!(c.dice.main_calls(), 4);
        assert_eq!(Injury::unpack(i.pack()), Some(i));
        let mut c = ctx(&[3, 4], 8);
        assert_eq!(handle_ttm_landing(&mut c, NO_SLOT, P).unwrap().attacker, NO_SLOT);
        let mut c = ctx(&[3, 4], 8);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::OldPro);
        c.pos.players[7].set_skills(skills);
        assert_eq!(handle_ttm_landing(&mut c, 7, P).map(|i| (i.base, i.attacker)), Some((PRONE, 7)));
        assert_eq!(c.dice.main_calls(), 2);
    }

    /// `modification/mod.rs` `unused_injury_modification_finds_old_pro_for_chainsaw` (the
    /// defender's Old Pro for a chainsaw without attacker), `Player.getUnusedInjuryModification`
    /// (the first unused skill with a modification valid for the type; a used one is passed
    /// over) and `modification_aware_handle_injury`'s `.filter(!applies_to_defender)` (an
    /// attacker's Dwarfen Grit is no modification). Two candidates: not decided.
    #[test]
    fn the_unused_modification_is_looked_up_by_type() {
        let mut c = ctx(&[], 8);
        with_skill(&mut c, SkillId::OldPro);
        assert_eq!(unused_modification(&c.pos, P, itype::CHAINSAW), Some(Some(SkillId::OldPro)));
        assert_eq!(unused_modification(&c.pos, P, itype::OTHER), Some(None));
        c.pos.used[P as usize].insert(SkillId::OldPro);
        assert_eq!(unused_modification(&c.pos, P, itype::CHAINSAW), Some(None));
        with_skill(&mut c, SkillId::CrushingBlow);
        assert_eq!(unused_modification(&c.pos, P, itype::BLOCK), Some(Some(SkillId::CrushingBlow)));
        assert_eq!(unused_modification(&c.pos, P, itype::STAB), Some(None));
        with_skill(&mut c, SkillId::DwarfenGrit);
        assert_eq!(unused_modification(&c.pos, P, itype::BLOCK), Some(None));
        // Two skills with a modification on one player: no bb2025 position or star has them
        // (debug-asserted since m37). One of them used leaves the other.
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::DwarfenGrit);
        skills.insert(SkillId::BrutalBlock);
        c.pos.players[P as usize].set_skills(skills);
        c.pos.used[P as usize].insert(SkillId::DwarfenGrit);
        assert_eq!(unused_modification(&c.pos, P, itype::BLOCK), Some(Some(SkillId::BrutalBlock)));
        assert_eq!(unused_modification(&c.pos, P, itype::OTHER), Some(None));
        // bb2025 Master Assassin and Toxin Connoisseur: the stab types only.
        with_skill(&mut c, SkillId::ToxinConnoisseur);
        assert_eq!(unused_modification(&c.pos, P, itype::STAB_FOR_SPP), Some(Some(SkillId::ToxinConnoisseur)));
        with_skill(&mut c, SkillId::MasterAssassin);
        assert_eq!(unused_modification(&c.pos, P, itype::STAB_FOR_SPP), Some(None));
    }

    /// `slayer_modification.rs` `defender_is_big_guy` and `injury_context_modification.rs`
    /// `defender_is_dwarf`: the names compared without case, which are the official keywords
    /// (`Keyword::for_name`), so a custom keyword that is not held never answers them (m37).
    #[test]
    fn big_guy_and_dwarf_are_official_keywords() {
        use crate::state::keyword;
        let mut c = ctx(&[], 8);
        let p = &mut c.pos.players[P as usize];
        p.keywords = keyword::UNHELD;
        assert_eq!(is_big_guy(p), Some(false));
        p.keywords |= 1 << keyword::BIG_GUY;
        assert_eq!(is_big_guy(p), Some(true));
        assert_eq!(skill_modifier(&c.pos, SkillId::DwarvenScourge, P), Some(1));
        c.pos.players[P as usize].keywords = keyword::UNHELD | 1 << keyword::DWARF;
        assert_eq!(skill_modifier(&c.pos, SkillId::DwarvenScourge, P), Some(2));
        assert_eq!(skill_modifier(&c.pos, SkillId::DwarfenScourge, P), Some(2));
        assert_eq!(skill_modifier(&c.pos, SkillId::Ram, P), Some(1));
    }

    /// The attacker's modification on a block injury (`modification_aware_handle_injury` with
    /// `InjuryTypeBlock`), with and without an alternate: `crushing_blow_modification.rs`
    /// `try_armour_false_when_broken_without_mb`, `try_armour_false_when_not_broken_but_no_active_player`
    /// and `prepare_strips_mb_when_broken` (Mighty Blow off, +1 on), the default
    /// `armourModificationCantHelp` (+1 that leaves the armour held), `av_or_inj_modification.rs`
    /// (Ram: the armour, else the injury roll), `brutal_block` / `savage_mauling`
    /// `try_injury_modification` (a casualty is kept; an injury the +1 does not change gives no
    /// alternate, `modify_injury_internal`), bb2025 `slayer_modification.rs` (the keyword "Big
    /// Guy"), the Scourges' +2 against a Dwarf (`skill_armour_modifiers`), `krump_and_smash`
    /// `try_armour` (a held armour only; both dice re-rolled), and the teams
    /// (`allowedForAttackerAndDefenderTeams`). The dice in the engine's order: the armour, the
    /// modification's own, the alternate's injury roll, the original's, Savage Mauling's.
    #[test]
    fn a_modification_gives_an_alternate_result_or_none() {
        const A: Slot = 40;
        type Out = (Option<((u32, bool), Option<(u32, bool)>)>, u64);
        let block = |rolls: &'static [i32], av, s: &[SkillId], setup: &dyn Fn(&mut Ctx<Fixed>)| -> Out {
            let mut c = ctx(rolls, av);
            let mut skills = SkillSet::EMPTY;
            for x in s {
                skills.insert(*x);
            }
            c.pos.players[A as usize].set_skills(skills);
            c.pos.players[A as usize].mighty_blow = 1;
            setup(&mut c);
            let r = handle_block_modified(&mut c, A, P, ApothecaryMode::Defender);
            (r.map(|(i, m)| ((i.base, i.armor_broken), m.map(|m| (m.base, m.armor_broken)))), c.dice.main_calls())
        };
        let none = |_: &mut Ctx<Fixed>| {};
        use SkillId::*;
        // Crushing Blow: broken by the dice alone (no Mighty Blow on it): nothing to do.
        assert_eq!(block(&[5, 5, 3, 3], 9, &[CrushingBlow], &none), (Some(((STUNNED, true), None)), 4));
        // Held: +1 breaks 4 + 4 against 9 (the alternate, 3 + 3 a stun), not 3 + 4.
        assert_eq!(block(&[4, 4, 3, 3], 9, &[CrushingBlow], &none), (Some(((PRONE, false), Some((STUNNED, true)))), 4));
        assert_eq!(block(&[3, 4], 9, &[CrushingBlow], &none), (Some(((PRONE, false), None)), 2));
        // Broken with Mighty Blow on it: the alternate has the +1 instead, Mighty Blow then on
        // its injury roll (3 + 4 + 1 a knock-out); the original's injury roll without it
        // (2 + 2 a stun).
        assert_eq!(
            block(&[4, 4, 3, 4, 2, 2], 9, &[CrushingBlow, MightyBlow], &none),
            (Some(((STUNNED, true), Some((KNOCKED_OUT, true)))), 6)
        );
        // No acting player: no tacklezones.
        let no_acting = |c: &mut Ctx<Fixed>| c.pos.acting.slot = NO_SLOT;
        assert_eq!(block(&[4, 4], 9, &[CrushingBlow], &no_acting), (Some(((PRONE, false), None)), 2));
        // A team-mate.
        let mut c = ctx(&[4, 4], 9);
        let mut skills = SkillSet::EMPTY;
        skills.insert(CrushingBlow);
        c.pos.players[5].set_skills(skills);
        assert_eq!(block_plain(&mut c, 5, P, ApothecaryMode::Defender).map(|i| i.base), Some(PRONE));
        // Ram: +1 on a held armour; on a broken one +1 on the injury roll (7 + 1 a knock-out).
        assert_eq!(block(&[4, 4, 3, 3], 9, &[Ram], &none), (Some(((PRONE, false), Some((STUNNED, true)))), 4));
        assert_eq!(block(&[5, 5, 3, 4], 9, &[Ram], &none), (Some(((STUNNED, true), Some((KNOCKED_OUT, true)))), 4));
        // Brutal Block and Savage Mauling: a casualty is kept (6 + 6, then 6 + 5 and the
        // casualty dice); Brutal Block's +1 that changes the injury, Savage Mauling's new dice.
        for s in [BrutalBlock, SavageMauling] {
            assert_eq!(block(&[6, 6, 6, 5, 1, 1], 9, &[s], &none), (Some(((BADLY_HURT, true), None)), 6), "{s:?}");
            assert_eq!(block(&[3, 3], 9, &[s], &none), (Some(((PRONE, false), None)), 2), "{s:?}");
        }
        assert_eq!(block(&[6, 6, 3, 4], 9, &[BrutalBlock], &none), (Some(((STUNNED, true), Some((KNOCKED_OUT, true)))), 4));
        assert_eq!(block(&[6, 6, 3, 3], 9, &[BrutalBlock], &none), (Some(((STUNNED, true), None)), 4));
        assert_eq!(block(&[6, 6, 3, 3, 4, 4], 9, &[SavageMauling], &none), (Some(((STUNNED, true), Some((KNOCKED_OUT, true)))), 6));
        // Slayer against a defender who is no Big Guy: nothing; against one: the alternate.
        assert_eq!(block(&[4, 4], 9, &[Slayer], &none), (Some(((PRONE, false), None)), 2));
        let big_guy = |c: &mut Ctx<Fixed>| c.pos.players[P as usize].keywords = 1 << crate::state::keyword::BIG_GUY;
        assert_eq!(block(&[4, 4, 3, 3], 9, &[Slayer], &big_guy), (Some(((PRONE, false), Some((STUNNED, true)))), 4));
        // Dwarven Scourge: +2 against a Dwarf (3 + 4 + 2 breaks 9), else +1 (holds).
        let dwarf = |c: &mut Ctx<Fixed>| c.pos.players[P as usize].keywords = 1 << crate::state::keyword::DWARF;
        assert_eq!(block(&[3, 4, 3, 3], 9, &[DwarvenScourge], &dwarf), (Some(((PRONE, false), Some((STUNNED, true)))), 4));
        assert_eq!(block(&[3, 4], 9, &[DwarvenScourge], &none), (Some(((PRONE, false), None)), 2));
        // Krump and Smash re-rolls an armour that held (5 + 5 breaks), never a broken one.
        assert_eq!(block(&[5, 5, 3, 3], 9, &[KrumpAndSmash], &none), (Some(((STUNNED, true), None)), 4));
        assert_eq!(block(&[1, 1, 5, 5, 3, 3], 9, &[KrumpAndSmash], &none), (Some(((PRONE, false), Some((STUNNED, true)))), 6));
        assert_eq!(block(&[1, 1, 1, 2], 9, &[KrumpAndSmash], &none), (Some(((PRONE, false), Some((PRONE, false)))), 4));
        // Ram's modification fires: the live function gives the alternate with the result.
        let mut c = ctx(&[4, 4, 3, 3], 9);
        let mut skills = SkillSet::EMPTY;
        skills.insert(Ram);
        c.pos.players[A as usize].set_skills(skills);
        assert!(matches!(handle_block_modified(&mut c, A, P, ApothecaryMode::Defender), Some((_, Some(_)))));
    }

    /// `block_armour` (`InjuryTypeBlock::armour_roll` past the dice) against the existing path of
    /// [`handle_block_modified`] (`claws_break_high_armour_on_8`, `handleChainsawAndMb`): every armour
    /// value, dice sum and modifier combination breaks the same and leaves the same Mighty Blow
    /// for the injury roll.
    #[test]
    fn the_block_armour_roll_agrees_with_the_plain_path() {
        for av in 3..=11 {
            for sum in 2..=12 {
                for bits in 0..64u32 {
                    let f = BlockFacts {
                        av,
                        opponents: bits & 1 != 0,
                        chainsaw: bits & 2 != 0,
                        claws: bits & 4 != 0 && av > 8 && bits & 1 != 0,
                        mighty_blow: if bits & 8 != 0 { 1 } else { 0 },
                        ignores: false,
                        no_stack: bits & 16 != 0,
                        mb_stacks: bits & 32 != 0,
                    };
                    let dice = (sum / 2, sum - sum / 2);
                    let mut mods = BlockArmour::NONE;
                    let broken = block_armour(&f, dice, &mut mods);
                    // The plain path's decision (`handle_block_modified` without a modification).
                    let chainsaw = if f.chainsaw { CHAINSAW } else { 0 };
                    let mb = if f.mighty_blow != 0 && f.opponents { Some(1) } else { None };
                    let want = if sum >= av {
                        (true, mb.unwrap_or(0))
                    } else if chainsaw != 0 && !f.mb_stacks {
                        (sum + chainsaw >= av, mb.unwrap_or(0))
                    } else if !f.opponents {
                        (false, 0)
                    } else if f.claws {
                        match mb {
                            _ if sum >= 8 => (true, mb.unwrap_or(0)),
                            _ if f.no_stack => (sum + mb.unwrap_or(0) + chainsaw >= av, 0),
                            Some(v) => (sum + v >= 8, 0),
                            None => (false, 0),
                        }
                    } else if chainsaw != 0 {
                        match mb {
                            _ if sum + chainsaw >= av => (true, mb.unwrap_or(0)),
                            Some(v) => (sum + chainsaw + v >= av, 0),
                            None => (false, 0),
                        }
                    } else if let Some(v) = mb {
                        (sum + v >= av, 0)
                    } else {
                        (false, 0)
                    };
                    let f2 = BlockFacts { mighty_blow: mb.unwrap_or(0), ..f };
                    let got = (broken, if broken { block_injury_modifier(&f2, mods) } else { 0 });
                    let want = (want.0, if want.0 { want.1 } else { 0 });
                    assert_eq!(got, want, "av {av} sum {sum} bits {bits:06b}");
                }
            }
        }
    }

    /// `InjuryTypeFumbledKtmApoKo` (`armor_always_broken_and_injury_set`, `stun_is_ko`,
    /// `attacker_skill_never_applies_because_attacker_passed_as_null`): no armour roll, the two
    /// injury dice alone; STUNNED becomes KNOCKED_OUT; the kicker's Mighty Blow adds nothing; the
    /// result packs back in the mode THROWN_PLAYER.
    #[test]
    fn the_fumbled_kick_breaks_the_armour_and_stun_is_ko() {
        let mut c = ctx(&[3, 3], 8);
        let i = handle_ktm_fumble(&mut c, 7, P).unwrap();
        assert_eq!((i.base, i.armor_broken, i.mode, i.kind, i.attacker), (KNOCKED_OUT, true, ApothecaryMode::ThrownPlayer, kind::KTM_FUMBLE, 7));
        assert_eq!(c.dice.main_calls(), 2);
        assert_eq!(Injury::unpack(i.pack()), Some(i));
        let w = i.words();
        assert_eq!(Injury::of_words(w[0], w[1]), Some(i));
        let mut c = ctx(&[4, 5], 8);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::MightyBlow);
        c.pos.players[7].set_skills(skills);
        assert_eq!(handle_ktm_fumble(&mut c, 7, P).map(|i| i.base), Some(KNOCKED_OUT));
        let mut c = ctx(&[1, 2], 8);
        assert_eq!(handle_ktm_fumble(&mut c, NO_SLOT, P).map(|i| (i.base, i.attacker)), Some((KNOCKED_OUT, NO_SLOT)));
        // The type is not modification-aware: Dwarfen Grit plays no part (3 + 3, a stun, is KO).
        let mut c = ctx(&[3, 3], 8);
        with_skill(&mut c, SkillId::DwarfenGrit);
        assert_eq!(handle_ktm_fumble(&mut c, 7, P).map(|i| i.base), Some(KNOCKED_OUT));
        // A Ball & Chain player: the same rolls; his knock-out gets no apothecary.
        let mut c = ctx(&[3, 3], 8);
        with_skill(&mut c, SkillId::BallAndChain);
        assert_eq!(handle_ktm_fumble(&mut c, 7, P).map(|i| (i.base, i.request)), Some((KNOCKED_OUT, false)));
        assert_eq!(c.dice.main_calls(), 2);
    }

    /// `InjuryTypeEatPlayer` (`armor_always_broken`, `injury_is_ps_rip`, `can_use_apo_is_false`):
    /// RIP, the armour broken, no request; it packs back in the mode THROWN_PLAYER, where a
    /// DODGE does not.
    #[test]
    fn the_eaten_player_is_dead_without_dice() {
        let i = eaten(P);
        assert_eq!((i.base, i.armor_broken, i.request, i.mode, i.kind, i.attacker), (RIP, true, false, ApothecaryMode::ThrownPlayer, kind::EAT_PLAYER, NO_SLOT));
        assert_eq!(Injury::unpack(i.pack()), Some(i));
        let dodge = Injury { kind: kind::DODGE, ..i };
        assert_eq!(Injury::unpack(dodge.pack()).map(|i| i.kind), Some(kind::EAT_PLAYER));
    }

    /// bb2025 toxin_connoisseur_modification.rs `valid_types`, `try_injury_false_when_casualty`,
    /// `try_injury_true_when_not_casualty` and injury_context_modification.rs
    /// `modify_injury_internal` (the skill's +1, an alternate only when the injury changes): the
    /// stab of a Toxin Connoisseur. Armour held: no alternate, two dice. Broken, 3 + 3 a stun,
    /// +1 still a stun: none. 4 + 3 a stun, +1 a knock-out: the alternate. 5 + 4 a knock-out,
    /// +1 a casualty: the alternate with the casualty dice after the injury dice. A casualty
    /// (5 + 5) is kept without one. A team-mate gets no alternate.
    #[test]
    fn a_toxin_connoisseur_stab_gives_the_alternate() {
        const A: Slot = 40;
        type Out = (Option<(u32, Option<u32>)>, u64);
        let stab = |rolls: &'static [i32], skill: SkillId, attacker: Slot| -> Out {
            let mut c = ctx(rolls, 8);
            let mut skills = SkillSet::EMPTY;
            skills.insert(SkillId::Stab);
            skills.insert(skill);
            c.pos.players[attacker as usize].set_skills(skills);
            let r = handle_stab_modified(&mut c, attacker, P);
            (r.map(|(i, m)| (i.base, m.map(|m| m.base))), c.dice.main_calls())
        };
        use SkillId::ToxinConnoisseur as Tc;
        assert_eq!(stab(&[3, 3], Tc, A), (Some((UNKNOWN, None)), 2));
        assert_eq!(stab(&[4, 4, 3, 3], Tc, A), (Some((STUNNED, None)), 4));
        assert_eq!(stab(&[4, 4, 4, 3], Tc, A), (Some((STUNNED, Some(KNOCKED_OUT))), 4));
        // 16 on the D16 is RIP.
        assert_eq!(stab(&[4, 4, 5, 4, 16, 1], Tc, A), (Some((KNOCKED_OUT, Some(RIP))), 6));
        assert_eq!(stab(&[4, 4, 5, 5, 16, 1], Tc, A), (Some((RIP, None)), 6));
        // A team-mate of the stabber (slot 1, the home team as P).
        assert_eq!(stab(&[4, 4, 4, 3], Tc, 1), (Some((STUNNED, None)), 4));
        // Master Assassin (12-26): armour that broke is not re-rolled; armour that held is
        // (3 + 3, then 5 + 4 and a 4 + 3 stun); a team-mate's is not.
        assert_eq!(stab(&[4, 4, 4, 3], SkillId::MasterAssassin, A), (Some((STUNNED, None)), 4));
        assert_eq!(stab(&[3, 3, 5, 4, 4, 3], SkillId::MasterAssassin, A), (Some((UNKNOWN, Some(STUNNED))), 6));
        assert_eq!(stab(&[3, 3], SkillId::MasterAssassin, 1), (Some((UNKNOWN, None)), 2));
        // `handle_stab` refuses the alternate.
        let mut c = ctx(&[4, 4, 4, 3], 8);
        let mut skills = SkillSet::EMPTY;
        skills.insert(Tc);
        c.pos.players[A as usize].set_skills(skills);
        assert!(handle_stab(&mut c, A, P).is_none());
        // A Ball & Chain victim rolls his armour (the stab does not place a failed armour prone:
        // 3 + 3 holds, no injury); broken, his stun is a knock-out without the apothecary.
        let mut c = ctx(&[3, 3], 8);
        with_skill(&mut c, SkillId::BallAndChain);
        assert_eq!(handle_stab(&mut c, A, P).map(|i| (i.base, i.armor_broken)), Some((UNKNOWN, false)));
        let mut c = ctx(&[4, 4, 3, 3], 8);
        with_skill(&mut c, SkillId::BallAndChain);
        assert_eq!(handle_stab(&mut c, A, P).map(|i| (i.base, i.request)), Some((KNOCKED_OUT, false)));
        assert_eq!(c.dice.main_calls(), 4);
        // The spiked ball (a stab without an attacker): the same.
        let mut c = ctx(&[4, 4, 3, 3], 8);
        with_skill(&mut c, SkillId::BallAndChain);
        assert_eq!(handle_spiked_ball(&mut c, P).map(|i| (i.base, i.request)), Some((KNOCKED_OUT, false)));
        assert_eq!(c.dice.main_calls(), 4);
    }

    /// injury_type_stab.rs `sneaky_pair_breaks_armour_only_on_the_second_pass`,
    /// `sneaky_pair_not_added_when_the_roll_already_breaks`, and the injury half (bb2025
    /// `ASneakyPair`): the stabber (40, at (6,5)) and a partner (41, at (4,5)) with A Sneaky Pair
    /// next to the victim (P, AV 8 here). 3 + 4 misses, the +1 breaks, and a 3 + 4 injury stays a
    /// stun; 4 + 4 breaks alone and the +1 makes 3 + 4 a knock-out. Without the partner nothing
    /// is added; with Toxin Connoisseur as well: not held.
    #[test]
    fn a_sneaky_pair_stab_spends_its_one_once() {
        const A: Slot = 40;
        let stab = |rolls: &'static [i32], partner: bool, toxin: bool| {
            let mut c = ctx(rolls, 8);
            let mut skills = SkillSet::EMPTY;
            skills.insert(SkillId::Stab);
            skills.insert(SkillId::ASneakyPair);
            if toxin {
                skills.insert(SkillId::ToxinConnoisseur);
            }
            c.pos.players[A as usize].set_skills(skills);
            c.pos.board.set_coord(A, Coord::new(6, 5));
            c.pos.board.set_state(A, PState(MOVING | BIT_ACTIVE));
            if partner {
                c.pos.players[41].set_skills(skills);
                c.pos.board.set_coord(41, Coord::new(4, 5));
                c.pos.board.set_state(41, PState(MOVING | BIT_ACTIVE));
            }
            let r = handle_stab_modified(&mut c, A, P);
            (r.map(|(i, m)| (i.base, i.armor_broken, m.is_some())), c.dice.main_calls())
        };
        assert_eq!(stab(&[3, 4, 3, 4], true, false), (Some((STUNNED, true, false)), 4));
        assert_eq!(stab(&[4, 4, 3, 4], true, false), (Some((KNOCKED_OUT, true, false)), 4));
        assert_eq!(stab(&[3, 3], true, false), (Some((UNKNOWN, false, false)), 2));
        assert_eq!(stab(&[3, 4], false, false), (Some((UNKNOWN, false, false)), 2));
        assert_eq!(stab(&[4, 4, 3, 4], false, false), (Some((STUNNED, true, false)), 4));
        // (m37 round 6) With Toxin Connoisseur: refused at entry.
        crate::entry::assert_refused_at_entry((None, 0), || stab(&[4, 4], true, true));
    }

    /// injury_type_saboteur.rs `armor_always_broken`, `injury_is_ps_knocked_out`,
    /// `cannot_use_apo`: KNOCKED_OUT, the armour broken, nothing requested, no dice. The packing
    /// of SABOTEUR and SABOTAGED in both modes, in results, drop-player contexts and the
    /// steady-footing contexts the step makes (a SABOTEUR one is refused).
    #[test]
    fn the_saboteur_kinds_pack() {
        for mode in [ApothecaryMode::Defender, ApothecaryMode::Attacker] {
            let ko = saboteur(7, 40, mode);
            assert_eq!((ko.base, ko.armor_broken, ko.request, ko.attacker, ko.kind), (KNOCKED_OUT, true, false, 7, kind::SABOTEUR));
            for base in [PRONE, STUNNED, KNOCKED_OUT, BADLY_HURT, SERIOUS_INJURY, RIP, RESERVE] {
                for (attacker, defender) in [(0, 63), (63, 0), (7, 40)] {
                    for request in [false, true] {
                        for k in [kind::SABOTEUR, kind::SABOTAGED] {
                            let i = Injury { defender, mode, base, armor_broken: base != PRONE, attacker, request, kind: k };
                            assert_eq!(Injury::unpack(i.pack()), Some(i), "{i:?}");
                            let [lo, hi] = i.words();
                            assert_eq!(Injury::of_words(lo, hi), Some(i));
                            for flags in 0..32u8 {
                                let d = DropCtx {
                                    injury: i,
                                    end_turn: flags & 1 != 0,
                                    eligible_for_safe_pair_of_hands: flags & 2 != 0,
                                    requires_armour_break: flags & 4 != 0,
                                    already_dropped: flags & 8 != 0,
                                    end_turn_without_knockdown: flags & 16 != 0,
                                };
                                assert!(d.pack() > 0);
                                assert_eq!(DropCtx::unpack(d.pack()), Some(d));
                            }
                            let plain = DropCtx {
                                injury: i,
                                end_turn: false,
                                eligible_for_safe_pair_of_hands: true,
                                requires_armour_break: false,
                                already_dropped: false,
                                end_turn_without_knockdown: false,
                            };
                            let deferred = DropCtx { eligible_for_safe_pair_of_hands: false, already_dropped: true, ..plain };
                            if k == kind::SABOTEUR {
                                assert_eq!(Sfc::unpack(Sfc::Drop(plain).pack()), None);
                                assert_eq!(Sfc::unpack(Sfc::DropDeferred(deferred).pack()), None);
                            } else if mode == ApothecaryMode::Defender {
                                assert_eq!(Sfc::unpack(Sfc::Drop(plain).pack()), Some(Sfc::Drop(plain)));
                            } else {
                                assert_eq!(Sfc::unpack(Sfc::DropDeferred(deferred).pack()), Some(Sfc::DropDeferred(deferred)));
                            }
                        }
                    }
                }
            }
            // Without an attacker, or in another mode, neither kind comes back.
            for k in [kind::SABOTEUR, kind::SABOTAGED] {
                let i = Injury { defender: 3, mode, base: PRONE, armor_broken: false, attacker: NO_SLOT, request: false, kind: k };
                assert_ne!(Injury::unpack(i.pack()).map(|i| i.kind), Some(k));
                let other = Injury { attacker: 7, mode: ApothecaryMode::CrowdPush, ..i };
                assert_ne!(Injury::unpack(other.pack()).map(|i| i.kind), Some(k));
            }
        }
    }

    /// injury_type_keg_hit.rs (`InjuryTypeKegHit::new`: the mode DEFENDER; `StepThrowKeg::
    /// hit_player` passes no attacker; armour that held is PRONE): KEG_HIT packs without an
    /// attacker in the mode DEFENDER, in results, drop-player contexts and a plain
    /// steady-footing context, and does not come back with an attacker (SABOTAGED) or in
    /// another mode.
    #[test]
    fn the_keg_hit_kind_packs() {
        for base in [PRONE, STUNNED, KNOCKED_OUT, BADLY_HURT, SERIOUS_INJURY, RIP, RESERVE] {
            for defender in [0, 40, 63] {
                for request in [false, true] {
                    let i = Injury {
                        defender,
                        mode: ApothecaryMode::Defender,
                        base,
                        armor_broken: base != PRONE,
                        attacker: NO_SLOT,
                        request,
                        kind: kind::KEG_HIT,
                    };
                    assert_eq!(Injury::unpack(i.pack()), Some(i), "{i:?}");
                    let [lo, hi] = i.words();
                    assert_eq!(Injury::of_words(lo, hi), Some(i));
                    for flags in 0..32u8 {
                        let d = DropCtx {
                            injury: i,
                            end_turn: flags & 1 != 0,
                            eligible_for_safe_pair_of_hands: flags & 2 != 0,
                            requires_armour_break: flags & 4 != 0,
                            already_dropped: flags & 8 != 0,
                            end_turn_without_knockdown: flags & 16 != 0,
                        };
                        assert_eq!(DropCtx::unpack(d.pack()), Some(d));
                    }
                    let plain = DropCtx {
                        injury: i,
                        end_turn: false,
                        eligible_for_safe_pair_of_hands: true,
                        requires_armour_break: false,
                        already_dropped: false,
                        end_turn_without_knockdown: false,
                    };
                    assert_eq!(Sfc::unpack(Sfc::Drop(plain).pack()), Some(Sfc::Drop(plain)));
                    // With an attacker the code is SABOTAGED's.
                    let hit = Injury { attacker: 7, ..i };
                    assert_eq!(Injury::unpack(hit.pack()).map(|i| i.kind), Some(kind::SABOTAGED));
                }
            }
        }
        for mode in [ApothecaryMode::Attacker, ApothecaryMode::ThrownPlayer, ApothecaryMode::HitPlayer] {
            let i = Injury { defender: 3, mode, base: PRONE, armor_broken: false, attacker: NO_SLOT, request: false, kind: kind::KEG_HIT };
            assert_ne!(Injury::unpack(i.pack()).map(|i| i.kind), Some(kind::KEG_HIT));
        }
    }

    /// injury_type_foul_for_spp.rs (`InjuryTypeFoulForSpp::new`: the mode DEFENDER; StepFoul
    /// passes the fouler): FOUL_FOR_SPP packs with an attacker in the mode DEFENDER, in results
    /// and drop-player contexts; no steady-footing context holds it; without an attacker or in
    /// another mode it does not come back, and SABOTEUR keeps its code.
    #[test]
    fn the_foul_for_spp_kind_packs() {
        for base in [PRONE, STUNNED, KNOCKED_OUT, BADLY_HURT, SERIOUS_INJURY, RIP, RESERVE] {
            for (attacker, defender) in [(0, 63), (63, 0), (7, 40)] {
                for request in [false, true] {
                    let i = Injury {
                        defender,
                        mode: ApothecaryMode::Defender,
                        base,
                        armor_broken: base != PRONE,
                        attacker,
                        request,
                        kind: kind::FOUL_FOR_SPP,
                    };
                    assert_eq!(Injury::unpack(i.pack()), Some(i), "{i:?}");
                    let [lo, hi] = i.words();
                    assert_eq!(Injury::of_words(lo, hi), Some(i));
                    for flags in 0..32u8 {
                        let d = DropCtx {
                            injury: i,
                            end_turn: flags & 1 != 0,
                            eligible_for_safe_pair_of_hands: flags & 2 != 0,
                            requires_armour_break: flags & 4 != 0,
                            already_dropped: flags & 8 != 0,
                            end_turn_without_knockdown: flags & 16 != 0,
                        };
                        assert!(d.pack() > 0);
                        assert_eq!(DropCtx::unpack(d.pack()), Some(d));
                        assert_eq!(Sfc::unpack(Sfc::Drop(d).pack()), None);
                    }
                    let saboteur = Injury { kind: kind::SABOTEUR, ..i };
                    assert_eq!(Injury::unpack(saboteur.pack()), Some(saboteur));
                }
            }
        }
        let i = Injury { defender: 3, mode: ApothecaryMode::Defender, base: PRONE, armor_broken: false, attacker: NO_SLOT, request: false, kind: kind::FOUL_FOR_SPP };
        assert_ne!(Injury::unpack(i.pack()).map(|i| i.kind), Some(kind::FOUL_FOR_SPP));
        for mode in [ApothecaryMode::Attacker, ApothecaryMode::CrowdPush, ApothecaryMode::SpecialEffect] {
            let other = Injury { attacker: 7, mode, ..i };
            assert_ne!(Injury::unpack(other.pack()).map(|i| i.kind), Some(kind::FOUL_FOR_SPP));
        }
    }

    /// step_throw_a_rock.rs (`InjuryTypeThrowARockStalling` in the mode DEFENDER, no attacker):
    /// THROW_A_ROCK packs in the mode DEFENDER as in HIT_PLAYER, in results and drop-player
    /// contexts; no steady-footing context holds the DEFENDER one; with an attacker it does not
    /// come back.
    #[test]
    fn the_inducement_rock_packs_in_the_mode_defender() {
        for mode in [ApothecaryMode::Defender, ApothecaryMode::HitPlayer] {
            for base in [PRONE, STUNNED, KNOCKED_OUT, BADLY_HURT, SERIOUS_INJURY, RIP, RESERVE] {
                for defender in [0, 40, 63] {
                    for request in [false, true] {
                        let i = Injury { defender, mode, base, armor_broken: base != PRONE, attacker: NO_SLOT, request, kind: kind::THROW_A_ROCK };
                        assert_eq!(Injury::unpack(i.pack()), Some(i), "{i:?}");
                        let [lo, hi] = i.words();
                        assert_eq!(Injury::of_words(lo, hi), Some(i));
                        let d = DropCtx {
                            injury: i,
                            end_turn: false,
                            eligible_for_safe_pair_of_hands: true,
                            requires_armour_break: false,
                            already_dropped: false,
                            end_turn_without_knockdown: false,
                        };
                        assert_eq!(DropCtx::unpack(d.pack()), Some(d));
                        let sfc = Sfc::unpack(Sfc::Drop(d).pack());
                        assert_eq!(sfc, if mode == ApothecaryMode::Defender { None } else { Some(Sfc::Drop(d)) });
                    }
                }
            }
        }
        let hit = Injury { defender: 3, mode: ApothecaryMode::Defender, attacker: 7, kind: kind::THROW_A_ROCK, ..Injury::FALL };
        assert_ne!(Injury::unpack(hit.pack()).map(|i| i.kind), Some(kind::THROW_A_ROCK));
    }

    /// injury_type_bomb_with_modifier_for_spp.rs (`is_worth_spps_and_caused_by_opponent`: the
    /// bombardier is the attacker; `StepSpecialEffect` passes the mode SPECIAL_EFFECT):
    /// BOMB_FOR_SPP packs with its attacker in the mode SPECIAL_EFFECT, in results and in the
    /// bomb's steady-footing context; without an attacker the code is the plain BOMB's.
    #[test]
    fn the_bomb_for_spp_kind_packs() {
        for base in [PRONE, STUNNED, KNOCKED_OUT, BADLY_HURT, SERIOUS_INJURY, RIP, RESERVE] {
            for (defender, attacker) in [(40, 1), (3, 63), (63, 0)] {
                for request in [false, true] {
                    let i = Injury {
                        defender,
                        mode: ApothecaryMode::SpecialEffect,
                        base,
                        armor_broken: base != PRONE,
                        attacker,
                        request,
                        kind: kind::BOMB_FOR_SPP,
                    };
                    assert_eq!(Injury::unpack(i.pack()), Some(i), "{i:?}");
                    let [lo, hi] = i.words();
                    assert_eq!(Injury::of_words(lo, hi), Some(i));
                    for (was_active, causes_turnover) in [(false, false), (true, false), (false, true), (true, true)] {
                        let s = Sfc::DropFromBomb { injury: i, was_active, causes_turnover };
                        assert_eq!(Sfc::unpack(s.pack()), Some(s));
                    }
                    let plain = Injury { attacker: NO_SLOT, ..i };
                    assert_eq!(Injury::unpack(plain.pack()).map(|i| i.kind), Some(kind::BOMB));
                    // The fireball shares the mode, not the code.
                    let fireball = Injury { attacker: NO_SLOT, kind: kind::FIREBALL, ..i };
                    assert_eq!(Injury::unpack(fireball.pack()), Some(fireball));
                }
            }
        }
    }

    /// TRAP_DOOR_FALL packs with and without an attacker in the mode TRAP_DOOR (the code of GFI,
    /// which no fall has in that mode); the other kinds keep their codes.
    #[test]
    fn the_trap_door_fall_kind_packs() {
        for base in [KNOCKED_OUT, BADLY_HURT, SERIOUS_INJURY, RIP, RESERVE] {
            for (defender, attacker) in [(40, 1), (3, 63), (63, NO_SLOT), (0, NO_SLOT)] {
                for request in [false, true] {
                    let i = Injury { defender, mode: ApothecaryMode::TrapDoor, base, armor_broken: true, attacker, request, kind: kind::TRAP_DOOR_FALL };
                    assert_eq!(Injury::unpack(i.pack()), Some(i), "{i:?}");
                    let [lo, hi] = i.words();
                    assert_eq!(Injury::of_words(lo, hi), Some(i));
                    // In another mode the code is GFI's or the mode's own.
                    let crowd = Injury { mode: ApothecaryMode::CrowdPush, kind: kind::CROWD_PUSH, ..i };
                    assert_eq!(Injury::unpack(crowd.pack()), Some(crowd));
                }
            }
        }
    }

    /// Every kind in every mode it is made in, with and without the attacker it may have, comes
    /// back from `unpack` as it went in: no two kinds share a packed code (the merge of the
    /// inducement branch's FOUL_FOR_SPP, THROW_A_ROCK in DEFENDER, FIREBALL and TRAP_DOOR_FALL
    /// with BLASTIN and TREACHEROUS). Engine side: `InjuryContext` keeps the type as it is.
    #[test]
    fn every_kind_round_trips_and_no_codes_overlap() {
        use ApothecaryMode as M;
        const A: Slot = 7;
        let cases: &[(u8, M, Slot)] = &[
            (kind::GFI, M::Attacker, NO_SLOT),
            (kind::DODGE, M::Attacker, NO_SLOT),
            (kind::BLOCK, M::Defender, A),
            (kind::BLOCK, M::Attacker, A),
            (kind::FOUL, M::Defender, A),
            (kind::TTM_LANDING, M::ThrownPlayer, A),
            (kind::TTM_HIT_PLAYER, M::HitPlayer, A),
            (kind::DODGE_FOR_SPP, M::Attacker, A),
            (kind::CROWD_PUSH, M::CrowdPush, NO_SLOT),
            (kind::CROWD_PUSH, M::CrowdPush, A),
            (kind::CROWD_PUSH, M::ThrownPlayer, NO_SLOT),
            (kind::CROWD_PUSH, M::Attacker, NO_SLOT),
            (kind::STAB, M::Defender, A),
            (kind::STAB, M::Catcher, NO_SLOT),
            (kind::STAB_FOR_SPP, M::Defender, A),
            (kind::PROJECTILE_VOMIT, M::Defender, A),
            (kind::PROJECTILE_VOMIT, M::Attacker, A),
            (kind::BREATHE_FIRE, M::Defender, A),
            (kind::BREATHE_FIRE, M::Attacker, A),
            (kind::BOMB, M::SpecialEffect, NO_SLOT),
            (kind::DROP_JUMP, M::Attacker, NO_SLOT),
            (kind::KTM_FUMBLE, M::ThrownPlayer, A),
            (kind::KTM_FUMBLE, M::ThrownPlayer, NO_SLOT),
            (kind::EAT_PLAYER, M::ThrownPlayer, NO_SLOT),
            (kind::CHAINSAW, M::Defender, A),
            (kind::FOUL_CHAINSAW, M::Defender, A),
            (kind::CHAINSAW_KICKBACK, M::Attacker, A),
            (kind::CHAINSAW_FOUL_KICKBACK, M::Attacker, NO_SLOT),
            (kind::BALL_AND_CHAIN, M::Attacker, NO_SLOT),
            (kind::BALL_AND_CHAIN, M::Defender, NO_SLOT),
            (kind::THROW_A_ROCK, M::HitPlayer, NO_SLOT),
            (kind::THROW_A_ROCK, M::Defender, NO_SLOT),
            (kind::BLOCK_PRONE, M::Defender, A),
            (kind::BLOCK_STUNNED, M::Defender, A),
            (kind::BALL_AND_CHAIN_HIT, M::Defender, A),
            (kind::SABOTAGED, M::Defender, A),
            (kind::SABOTAGED, M::Attacker, A),
            (kind::SABOTEUR, M::Defender, A),
            (kind::SABOTEUR, M::Attacker, A),
            (kind::KEG_HIT, M::Defender, NO_SLOT),
            (kind::BOMB_FOR_SPP, M::SpecialEffect, A),
            (kind::FOUL_FOR_SPP, M::Defender, A),
            (kind::FIREBALL, M::SpecialEffect, NO_SLOT),
            (kind::BLASTIN, M::Defender, NO_SLOT),
            (kind::TREACHEROUS, M::Defender, A),
            (kind::FO_STAB, M::Defender, A),
            (kind::TRAP_DOOR_FALL, M::TrapDoor, NO_SLOT),
            (kind::TRAP_DOOR_FALL, M::TrapDoor, A),
            (kind::QUICK_BITE, M::QuickBite, A),
        ];
        // Every kind number in use is in the table.
        for k in (0..=kind::FO_STAB).chain([kind::TRAP_DOOR_FALL, kind::QUICK_BITE]) {
            assert!(cases.iter().any(|c| c.0 == k), "kind {k} not covered");
        }
        let mut seen: [(i32, u8); 64] = [(0, 0); 64];
        for (n, &(k, mode, attacker)) in cases.iter().enumerate() {
            for base in [PRONE, KNOCKED_OUT, UNKNOWN] {
                let i = Injury { defender: 40, mode, base, armor_broken: base == KNOCKED_OUT, attacker, request: base == KNOCKED_OUT, kind: k };
                assert_eq!(Injury::unpack(i.pack()), Some(i), "{i:?}");
                let [lo, hi] = i.words();
                assert_eq!(Injury::of_words(lo, hi), Some(i));
                // Every kind goes through a drop-player context as well (FO_STAB's both kind
                // bits, QUICK_BITE's mode, the Catcher stab without an attacker).
                let d = DropCtx { injury: i, end_turn: true, eligible_for_safe_pair_of_hands: false, requires_armour_break: true, already_dropped: false, end_turn_without_knockdown: true };
                assert_eq!(DropCtx::unpack(d.pack()), Some(d), "{d:?}");
            }
            // The kind code with the mode and the attacker's presence: unique per kind.
            let v = Injury { defender: 40, mode, base: PRONE, armor_broken: false, attacker, request: false, kind: k }.pack();
            for &(w, other) in &seen[..n] {
                assert!(w != v || other == k, "kind {k} packs as kind {other}");
            }
            seen[n] = (v, k);
        }
        // An empty drop-player context word (a step that holds none) stays none, and the crowd
        // push of the mode ATTACKER goes through a drop-player context.
        assert_eq!(DropCtx::unpack(0), None);
        let crowd = Injury { defender: 0, mode: M::Attacker, base: RESERVE, armor_broken: true, attacker: NO_SLOT, request: false, kind: kind::CROWD_PUSH };
        let d = DropCtx { injury: crowd, end_turn: false, eligible_for_safe_pair_of_hands: true, requires_armour_break: false, already_dropped: false, end_turn_without_knockdown: false };
        assert_eq!(DropCtx::unpack(d.pack()), Some(d));
    }

    /// injury_type_quick_bite.rs `armor_save_leaves_no_injury`, `armor_break_results_in_injury_roll`,
    /// `failed_armour_does_not_place_prone`: the plain armour roll; held, no injury (UNKNOWN),
    /// not prone; broken, the injury roll with the biter's Mighty Blow (not when distracted);
    /// the mode QUICK_BITE, the biter the attacker; a Ball & Chain catcher rolls his armour;
    /// Dirty Player / A Sneaky Pair biters and the catcher's unused Dwarfen Grit are not held.
    #[test]
    fn a_quick_bite_rolls_plain_armour_and_the_biters_mighty_blow() {
        const A: Slot = 40;
        let bite = |rolls: &'static [i32], av, attacker: &[SkillId], defender: &[SkillId]| {
            let mut c = ctx(rolls, av);
            let mut skills = SkillSet::EMPTY;
            for s in attacker {
                skills.insert(*s);
            }
            c.pos.players[A as usize].set_skills(skills);
            c.pos.players[A as usize].mighty_blow = 1;
            c.pos.board.set_coord(A, Coord::new(6, 5));
            c.pos.board.set_state(A, PState(STANDING));
            let mut skills = SkillSet::EMPTY;
            for s in defender {
                skills.insert(*s);
            }
            c.pos.players[P as usize].set_skills(skills);
            let r = handle_quick_bite(&mut c, A, P);
            (r.map(|i| (i.base, i.armor_broken, i.attacker, i.mode, i.kind)), c.dice.main_calls())
        };
        let q = |base, broken| Some((base, broken, A, ApothecaryMode::QuickBite, kind::QUICK_BITE));
        assert_eq!(bite(&[4, 4], 9, &[], &[]), (q(UNKNOWN, false), 2));
        assert_eq!(bite(&[5, 4, 3, 4], 9, &[], &[]), (q(STUNNED, true), 4));
        // Mighty Blow: 7 + 1 is a knock-out.
        assert_eq!(bite(&[5, 4, 3, 4], 9, &[SkillId::MightyBlow], &[]), (q(KNOCKED_OUT, true), 4));
        // A Ball & Chain catcher: the armour is rolled (held: no injury), a stun becomes a
        // knock-out without an apothecary.
        assert_eq!(bite(&[1, 1], 9, &[], &[SkillId::BallAndChain]), (q(UNKNOWN, false), 2));
        let mut c = ctx(&[5, 4, 3, 4], 9);
        with_skill(&mut c, SkillId::BallAndChain);
        let i = handle_quick_bite(&mut c, 40, P).unwrap();
        assert_eq!((i.base, i.request), (KNOCKED_OUT, false));
        // Not held.
        assert_eq!(bite(&[], 9, &[SkillId::DirtyPlayer], &[]), (None, 0));
        assert_eq!(bite(&[], 9, &[SkillId::ASneakyPair], &[]), (None, 0));
        assert_eq!(bite(&[5, 4], 9, &[], &[SkillId::DwarfenGrit]), (None, 2));
        let i = Injury { defender: P, mode: ApothecaryMode::QuickBite, base: UNKNOWN, armor_broken: false, attacker: A, request: false, kind: kind::QUICK_BITE };
        assert_eq!(Injury::unpack(i.pack()), Some(i));
        assert!(kind::may_have_no_injury(kind::QUICK_BITE));
        assert_eq!(kind::context_label(kind::QUICK_BITE, ApothecaryMode::QuickBite), None);
    }

    /// injury_type_trap_door_fall.rs `armor_always_broken`, `injury_is_reserve_or_ko_or_casualty`,
    /// `context_stores_defender_id`; step_trap_door.rs `eligible_for_spp_false_without_fan_interaction`
    /// (the attacker is only the result's): the armour broken without dice, the crowd's injury
    /// roll (no attacker modifier), short of a knock-out a RESERVE, the mode TRAP_DOOR.
    #[test]
    fn a_trap_door_fall_is_the_crowds_injury_in_its_mode() {
        let cases: [(&'static [i32], u32); 3] = [(&[1, 2], RESERVE), (&[4, 4], KNOCKED_OUT), (&[6, 5, 3, 1], BADLY_HURT)];
        for (rolls, base) in cases {
            for attacker in [NO_SLOT, 40] {
                let mut c = ctx(rolls, 9);
                let i = handle_trap_door(&mut c, attacker, P).unwrap();
                assert_eq!(c.dice.1, rolls.len());
                assert_eq!((i.defender, i.mode, i.kind, i.base, i.armor_broken, i.attacker), (P, ApothecaryMode::TrapDoor, kind::TRAP_DOOR_FALL, base, true, attacker));
            }
        }
    }

    /// injury_type_crowd.rs `crowd_handle_injury`: no armour roll, so a pushed player's own
    /// chainsaw (an armour modifier, `blocksLikeChainsaw`) plays no part: the crowd's injury
    /// roll as for anyone.
    #[test]
    fn a_chainsaw_player_pushed_into_the_crowd_is_injured_as_anyone() {
        let mut c = ctx(&[4, 4], 9);
        with_skill(&mut c, SkillId::Chainsaw);
        let i = handle_crowd_push(&mut c, 40, P).unwrap();
        assert_eq!((c.dice.1, i.mode, i.kind, i.base, i.armor_broken), (2, ApothecaryMode::CrowdPush, kind::CROWD_PUSH, KNOCKED_OUT, true));
        // A Ball & Chain player: the same roll; his knock-out gets no apothecary, a stun is the
        // crowd's RESERVE before `convertStunToKO` looks. As a thrown player
        // (`handle_ttm_crowd`) and through a trap door the same.
        let mut c = ctx(&[4, 4], 9);
        c.pos.turn[0].apothecaries = 1;
        with_skill(&mut c, SkillId::BallAndChain);
        assert_eq!(handle_crowd_push(&mut c, 40, P).map(|i| (i.base, i.request)), Some((KNOCKED_OUT, false)));
        let mut c = ctx(&[3, 3], 9);
        with_skill(&mut c, SkillId::BallAndChain);
        assert_eq!(handle_ttm_crowd(&mut c, P, Coord::new(0, 3)).map(|i| (i.base, i.mode)), Some((RESERVE, ApothecaryMode::ThrownPlayer)));
        let mut c = ctx(&[4, 4], 9);
        with_skill(&mut c, SkillId::BallAndChain);
        assert_eq!(handle_trap_door(&mut c, NO_SLOT, P).map(|i| (i.base, i.request)), Some((KNOCKED_OUT, false)));
    }

    /// injury_type_sabotaged.rs: the armour roll without modifiers (the attacker's Mighty Blow
    /// and Claws add nothing): held PRONE; broken, the injury roll without modifiers, Stunty
    /// ignored (`stuntyDefenderAtTotal7Bb2020`: 7 is STUNNED), Thick Skull kept (8 STUNNED); a
    /// casualty rolls the casualty dice; an attacker's Old Pro plays no part; a Ball and Chain
    /// defender rolls his armour as anyone.
    #[test]
    fn the_sabotaged_player_rolls_without_modifiers() {
        let attacker = 40;
        let mut c = ctx(&[4, 4], 9);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::MightyBlow);
        skills.insert(SkillId::Claw);
        c.pos.players[attacker as usize].set_skills(skills);
        c.pos.players[attacker as usize].mighty_blow = 1;
        let i = handle_sabotaged(&mut c, attacker, P, ApothecaryMode::Defender).unwrap();
        assert_eq!((i.base, i.armor_broken, i.attacker, i.kind, c.dice.main_calls()), (PRONE, false, attacker, kind::SABOTAGED, 2));
        let mut c = ctx(&[5, 4, 3, 4], 9);
        with_skill(&mut c, SkillId::Stunty);
        assert_eq!(handle_sabotaged(&mut c, attacker, P, ApothecaryMode::Attacker).map(|i| (i.base, i.armor_broken)), Some((STUNNED, true)));
        let mut c = ctx(&[5, 4, 4, 4], 9);
        with_skill(&mut c, SkillId::ThickSkull);
        assert_eq!(handle_sabotaged(&mut c, attacker, P, ApothecaryMode::Defender).map(|i| i.base), Some(STUNNED));
        let mut c = ctx(&[5, 4, 5, 4], 9);
        assert_eq!(handle_sabotaged(&mut c, attacker, P, ApothecaryMode::Defender).map(|i| i.base), Some(KNOCKED_OUT));
        let mut c = ctx(&[6, 6, 6, 6, 3, 1], 9);
        assert_eq!(handle_sabotaged(&mut c, attacker, P, ApothecaryMode::Defender).map(|i| i.base), Some(BADLY_HURT));
        assert_eq!(c.dice.main_calls(), 6);
        // No modification but Dwarfen Grit lists "Sabotaged": an attacker's Old Pro plays no part.
        let mut c = ctx(&[6, 6, 3, 4], 9);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::OldPro);
        c.pos.players[attacker as usize].set_skills(skills);
        assert_eq!(handle_sabotaged(&mut c, attacker, P, ApothecaryMode::Defender).map(|i| i.base), Some(STUNNED));
        // A Ball & Chain defender: `armourRoll` has no already-broken check, so his armour is
        // rolled (4 + 3 holds against 9: PRONE); broken, his stun is a knock-out without the
        // apothecary.
        let mut c = ctx(&[4, 3], 9);
        with_skill(&mut c, SkillId::BallAndChain);
        assert_eq!(handle_sabotaged(&mut c, attacker, P, ApothecaryMode::Defender).map(|i| (i.base, i.armor_broken)), Some((PRONE, false)));
        let mut c = ctx(&[6, 6, 3, 4], 9);
        with_skill(&mut c, SkillId::BallAndChain);
        assert_eq!(handle_sabotaged(&mut c, attacker, P, ApothecaryMode::Defender).map(|i| (i.base, i.request)), Some((KNOCKED_OUT, false)));
        assert_eq!(c.dice.main_calls(), 4);
    }

    /// injury_type_block_prone.rs / injury_type_block_stunned.rs (`armour_roll` calls
    /// `do_armor_roll` with no already-broken check) with util_server_injury.rs `handle_injury`
    /// (Java :72-76, :115-133): held, PRONE or STUNNED; broken, the injury roll. A Ball & Chain
    /// defender rolls his armour as anyone; a held BlockStunned's STUNNED and a rolled stun are
    /// knock-outs (`convertStunToKO`) without the apothecary.
    #[test]
    fn a_block_on_a_prone_or_stunned_player() {
        const A: Slot = 40;
        let mut c = ctx(&[3, 4], 9);
        assert_eq!(handle_block_prone(&mut c, A, P, false).map(|i| (i.base, i.armor_broken, i.kind)), Some((PRONE, false, kind::BLOCK_PRONE)));
        let mut c = ctx(&[3, 4], 9);
        assert_eq!(handle_block_prone(&mut c, A, P, true).map(|i| (i.base, i.kind)), Some((STUNNED, kind::BLOCK_STUNNED)));
        let mut c = ctx(&[5, 4, 4, 4], 9);
        assert_eq!(handle_block_prone(&mut c, A, P, false).map(|i| (i.base, i.armor_broken)), Some((KNOCKED_OUT, true)));
        let mut c = ctx(&[3, 4], 9);
        c.pos.turn[0].apothecaries = 1;
        with_skill(&mut c, SkillId::BallAndChain);
        assert_eq!(handle_block_prone(&mut c, A, P, false).map(|i| (i.base, i.armor_broken)), Some((PRONE, false)));
        assert_eq!(c.dice.main_calls(), 2);
        let mut c = ctx(&[3, 4], 9);
        c.pos.turn[0].apothecaries = 1;
        with_skill(&mut c, SkillId::BallAndChain);
        assert_eq!(handle_block_prone(&mut c, A, P, true).map(|i| (i.base, i.armor_broken, i.request)), Some((KNOCKED_OUT, false, false)));
        let mut c = ctx(&[5, 4, 3, 3], 9);
        c.pos.turn[0].apothecaries = 1;
        with_skill(&mut c, SkillId::BallAndChain);
        assert_eq!(handle_block_prone(&mut c, A, P, false).map(|i| (i.base, i.armor_broken, i.request)), Some((KNOCKED_OUT, true, false)));
        assert_eq!(c.dice.main_calls(), 4);
    }

    /// `armor_save_results_in_prone` (injury_type_drop_dodge.rs, injury_type_drop_gfi.rs): two
    /// dice, no injury roll.
    #[test]
    fn armour_that_holds_gives_prone() {
        let mut c = ctx(&[3, 4], 8);
        let i = handle_fall(&mut c, P, ApothecaryMode::Attacker, kind::GFI).unwrap();
        assert_eq!((i.base, i.armor_broken, i.defender, i.mode), (PRONE, false, P, ApothecaryMode::Attacker));
        assert_eq!(c.dice.main_calls(), 2);
    }

    /// `armor_break_results_in_injury_roll`, with the bb2025 table: the armour breaks on its
    /// value; up to 7 stunned, 8 and 9 knocked out, 10 a casualty (not held).
    #[test]
    fn broken_armour_rolls_the_injury() {
        let mut c = ctx(&[4, 4, 3, 4], 8);
        let i = handle_fall(&mut c, P, ApothecaryMode::Attacker, kind::GFI).unwrap();
        assert_eq!((i.base, i.armor_broken), (STUNNED, true));
        assert_eq!(c.dice.main_calls(), 4);
        let mut c = ctx(&[6, 6, 4, 4], 8);
        assert_eq!(handle_fall(&mut c, P, ApothecaryMode::Attacker, kind::GFI).unwrap().base, KNOCKED_OUT);
        let mut c = ctx(&[6, 6, 4, 5], 8);
        assert_eq!(handle_fall(&mut c, P, ApothecaryMode::Attacker, kind::GFI).unwrap().base, KNOCKED_OUT);
        // A casualty (`roll_casualty`, `interpret_casualty_roll_and_add_modifiers`): a D16 and a
        // D6; up to 8 BADLY HURT, 9 to 14 a SERIOUS INJURY, 15 and 16 RIP.
        for (d16, want) in [(1, BADLY_HURT), (8, BADLY_HURT), (9, SERIOUS_INJURY), (14, SERIOUS_INJURY), (15, RIP), (16, RIP)] {
            let rolls: &'static [i32] = Box::leak(Box::new([6, 6, 5, 5, d16, 3]));
            let mut c = ctx(rolls, 8);
            let i = handle_fall(&mut c, P, ApothecaryMode::Attacker, kind::DODGE).unwrap();
            assert_eq!((i.base, i.request, i.attacker, i.kind), (want, false, NO_SLOT, kind::DODGE), "{d16}");
            assert_eq!(c.dice.main_calls(), 6);
        }
        // The casualty modifiers: a niggling injury and Decay add one each.
        let mut c = ctx(&[6, 6, 5, 5, 8, 3], 8);
        c.pos.players[P as usize].niggling = 1;
        assert_eq!(handle_fall(&mut c, P, ApothecaryMode::Attacker, kind::GFI).unwrap().base, SERIOUS_INJURY);
        let mut c = ctx(&[6, 6, 5, 5, 13, 3], 8);
        c.pos.players[P as usize].niggling = 1;
        with_skill(&mut c, SkillId::Decay);
        assert_eq!(handle_fall(&mut c, P, ApothecaryMode::Attacker, kind::GFI).unwrap().base, RIP);
        // The bb2025 rolls do not read a zap (only bb2016's injury roll does).
        let mut c = ctx(&[6, 6, 5, 5, 8, 3], 8);
        c.pos.g.drive_end_unheld = true;
        c.pos.g.zapped = [1 << P, 0];
        assert_eq!(handle_fall(&mut c, P, ApothecaryMode::Attacker, kind::GFI).unwrap().base, BADLY_HURT);
        assert_eq!(c.dice.main_calls(), 6);
    }

    /// `interpret_injury_total_bb2020` (ffb-mechanics `mechanics/injury.rs`).
    #[test]
    fn stunty_and_thick_skull_move_the_table() {
        let roll = |rolls, skills: &[SkillId]| {
            let mut c = ctx(rolls, 2);
            let mut set = SkillSet::EMPTY;
            for s in skills {
                set.insert(*s);
            }
            c.pos.players[P as usize].set_skills(set);
            handle_fall(&mut c, P, ApothecaryMode::Attacker, kind::GFI).map(|i| i.base)
        };
        assert_eq!(roll(&[1, 1, 3, 4], &[SkillId::Stunty]), Some(KNOCKED_OUT));
        assert_eq!(roll(&[1, 1, 3, 4], &[SkillId::Stunty, SkillId::ThickSkull]), Some(STUNNED));
        assert_eq!(roll(&[1, 1, 4, 4], &[SkillId::ThickSkull]), Some(STUNNED));
        assert_eq!(roll(&[1, 1, 4, 4], &[SkillId::Stunty, SkillId::ThickSkull]), Some(KNOCKED_OUT));
        assert_eq!(roll(&[1, 1, 4, 5], &[SkillId::ThickSkull]), Some(KNOCKED_OUT));
        // A Stunty player's 9 is BADLY HURT without the casualty dice.
        assert_eq!(roll(&[1, 1, 4, 5], &[SkillId::Stunty]), Some(BADLY_HURT));
        assert_eq!(roll(&[1, 1, 3, 3], &[SkillId::Stunty]), Some(STUNNED));
    }

    #[test]
    fn a_knock_out_with_an_apothecary_asks_and_a_changed_defender_is_not_held() {
        // `evaluate_injury_context`: DO_REQUEST for a knock-out of a team with an apothecary.
        let mut c = ctx(&[6, 6, 4, 4], 8);
        c.pos.turn[0].apothecaries = 1;
        assert!(handle_fall(&mut c, P, ApothecaryMode::Attacker, kind::GFI).unwrap().request);
        // `ApothecaryMechanic::apothecary_types` (bb2025): a zapped player has none; another
        // player's zap does not matter.
        for (zapped, want) in [(P, false), (P + 1, true)] {
            let mut c = ctx(&[6, 6, 4, 4], 8);
            c.pos.turn[0].apothecaries = 1;
            c.pos.g.drive_end_unheld = true;
            c.pos.g.zapped = [1 << zapped, 0];
            assert_eq!(handle_fall(&mut c, P, ApothecaryMode::Attacker, kind::GFI).unwrap().request, want);
        }
        // The other team's apothecary does not matter, nor does it for a stun.
        let mut c = ctx(&[6, 6, 4, 4], 8);
        c.pos.turn[1].apothecaries = 1;
        assert!(!handle_fall(&mut c, P, ApothecaryMode::Attacker, kind::GFI).unwrap().request);
        let mut c = ctx(&[6, 6, 1, 1], 8);
        c.pos.turn[0].plague_doctors = 1;
        assert!(!handle_fall(&mut c, P, ApothecaryMode::Attacker, kind::GFI).unwrap().request);
        // Dwarfen Grit: a held armour is a plain fall; a broken one offers it (not held).
        let mut c = ctx(&[1, 1], 8);
        with_skill(&mut c, SkillId::DwarfenGrit);
        assert_eq!(handle_fall(&mut c, P, ApothecaryMode::Attacker, kind::GFI).map(|i| i.base), Some(PRONE));
        let mut c = ctx(&[6, 6], 8);
        with_skill(&mut c, SkillId::DwarfenGrit);
        assert_eq!(handle_fall(&mut c, P, ApothecaryMode::Attacker, kind::GFI), None);
        // util_server_injury.rs `handle_injury` (Java :72-76, :115-133): a Ball & Chain player's
        // armour is broken without dice; the stun (1 + 1) is a knock-out, with no apothecary.
        let mut c = ctx(&[1, 1], 8);
        c.pos.turn[0].apothecaries = 1;
        with_skill(&mut c, SkillId::BallAndChain);
        let i = handle_fall(&mut c, P, ApothecaryMode::HitPlayer, kind::TTM_HIT_PLAYER).unwrap();
        assert_eq!((i.base, i.armor_broken, i.request), (KNOCKED_OUT, true, false));
        assert_eq!(c.dice.main_calls(), 2);
    }

    /// roll_mechanic.rs (bb2025) `a_frog_casualty_is_always_badly_hurt`: the casualty dice are
    /// rolled, a zapped player is BADLY HURT whatever they show; another player is not.
    #[test]
    fn a_zapped_players_casualty_is_badly_hurt() {
        // (m37 r13) The engine asks the zap list (`Game::is_zapped_player`), not the flag: an
        // entry without the flag (a frog zapped again, his own player back) is BADLY HURT, the
        // flag without an entry (the frog for good) is not; with the entries unknown
        // (`drive_end_unheld`) the flag stands in.
        for (entry, flag, unheld, want) in [
            (true, true, false, BADLY_HURT),
            (true, false, false, BADLY_HURT),
            (false, true, false, RIP),
            (false, true, true, BADLY_HURT),
            (false, false, false, RIP),
        ] {
            let mut c = ctx(&[16, 6], 8);
            if entry {
                let orig = c.pos.players[P as usize];
                c.pos.players.set_zap_entry(P, orig, false);
            }
            if flag {
                c.pos.g.zapped = [1 << P, 0];
            }
            c.pos.g.drive_end_unheld = unheld;
            assert_eq!(casualty_roll(&mut c, P), Some(want), "entry {entry} flag {flag} unheld {unheld}");
            assert_eq!(c.dice.main_calls(), 2);
        }
    }

    /// `foul_armour_roll` (injury_type_foul.rs; no engine test of its own): the options
    /// `foulBonus` and, for a fouler in no tackle zone, `foulBonusOutsideTacklezone` add the
    /// Foul +1 (`ARMOR_FOUL`) to the armour roll; not for an Iron Hard Skin defender.
    #[test]
    fn the_foul_bonus_options_add_one_to_the_armour() {
        const A: Slot = 40;
        let game = |rolls, options| {
            let mut c = ctx(rolls, 9);
            c.pos.board.set_state(P, PState(PRONE));
            c.pos.board.set_coord(A, Coord::new(6, 5));
            c.pos.board.set_state(A, PState(MOVING | BIT_ACTIVE));
            c.pos.acting.slot = A;
            c.pos.g.options |= options;
            c
        };
        let broken = |c: &mut Ctx<Fixed>| foul_plain(c, A, P, false).unwrap().0.armor_broken;
        // 4 + 4 against 9: held without the bonus, broken with either option.
        assert!(!broken(&mut game(&[4, 4, 1, 2], 0)));
        assert!(broken(&mut game(&[4, 4, 1, 2], opt::FOUL_BONUS)));
        assert!(broken(&mut game(&[4, 4, 1, 2], opt::FOUL_BONUS_OUTSIDE_TACKLEZONE)));
        // A standing player of the fouled team next to the fouler (a defensive assist, -1): no
        // bonus outside a tackle zone (4 + 5 - 1), the plain bonus still (4 + 5 - 1 + 1).
        for (options, want) in [(opt::FOUL_BONUS_OUTSIDE_TACKLEZONE, false), (opt::FOUL_BONUS, true)] {
            let mut c = game(&[4, 5, 1, 2], options);
            c.pos.board.set_coord(5, Coord::new(7, 5));
            c.pos.board.set_state(5, PState(MOVING | BIT_ACTIVE));
            assert_eq!(find_tacklezones(&c.pos, A), 1);
            assert_eq!(broken(&mut c), want);
        }
        // Iron Hard Skin takes no bonus.
        let mut c = game(&[4, 4], opt::FOUL_BONUS);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::IronHardSkin);
        c.pos.players[P as usize].set_skills(skills);
        assert!(!broken(&mut c));
    }

    /// `InjuryTypeFoul`: `foul_armour_roll` (the net assists on the roll, Dirty Player only on
    /// a roll that did not break the armour) and `foul_injury_roll` (Dirty Player when the
    /// armour roll did not take it); `UtilPlayer::find_offensive_foul_assists` /
    /// `find_defensive_foul_assists`.
    #[test]
    fn a_foul_rolls_with_its_assists_and_dirty_player() {
        const A: Slot = 40;
        // The fouled player P (home) lies at (5,5); the fouler A (away) stands at (6,5).
        let game = |rolls, av| {
            let mut c = ctx(rolls, av);
            c.pos.board.set_state(P, PState(PRONE));
            c.pos.board.set_coord(A, Coord::new(6, 5));
            c.pos.board.set_state(A, PState(MOVING | BIT_ACTIVE));
            c.pos.acting.slot = A;
            c
        };
        let dirty = |c: &mut Ctx<Fixed>| {
            let mut skills = SkillSet::EMPTY;
            skills.insert(SkillId::DirtyPlayer);
            c.pos.players[A as usize].set_skills(skills);
        };
        let foul = |c: &mut Ctx<Fixed>| {
            let r = foul_plain(c, A, P, false);
            (r.map(|(i, d)| (i.base, i.armor_broken, d)), c.dice.main_calls())
        };
        // `chainsaw_foul_adds_chainsaw_modifier`, `chainsaw_foul_no_chainsaw_on_attacker_no_modifier`:
        // with usingChainsaw the 3 goes on the armour roll of a fouler with a chainsaw (4 + 2 + 3
        // against 9), of the kind FOUL_CHAINSAW; without the skill nothing is added.
        let mut c = game(&[4, 2, 3, 4], 9);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::Chainsaw);
        c.pos.players[A as usize].set_skills(skills);
        let r = foul_plain(&mut c, A, P, true).unwrap().0;
        assert_eq!((r.kind, r.base, r.armor_broken), (kind::FOUL_CHAINSAW, STUNNED, true));
        assert_eq!(Injury::unpack(r.pack()), Some(r));
        let r = foul_plain(&mut game(&[4, 2], 9), A, P, true).unwrap().0;
        assert_eq!((r.kind, r.base, r.armor_broken), (kind::FOUL_CHAINSAW, PRONE, false));
        // No assists, no skills: 2D6 against the armour, then the injury roll.
        assert_eq!(foul(&mut game(&[4, 4], 9)), (Some((PRONE, false, FOUL_ARMOUR_DOUBLE)), 2));
        assert_eq!(foul(&mut game(&[4, 5, 3, 3], 9)), (Some((STUNNED, true, FOUL_INJURY_DOUBLE)), 4));
        assert_eq!(foul(&mut game(&[3, 6, 3, 5], 9)), (Some((KNOCKED_OUT, true, 0)), 4));
        let r = foul_plain(&mut game(&[4, 5, 3, 4], 9), A, P, false).unwrap().0;
        assert_eq!((r.kind, r.mode, r.attacker, r.defender), (kind::FOUL, ApothecaryMode::Defender, A, P));
        // step_foul.rs `fouling_frenzy_prayer_selects_for_spp_injury_type` /
        // `without_fouling_frenzy_foul_is_not_worth_spp`, injury_type_foul_for_spp.rs
        // `armor_save_results_in_prone`, `armor_break_results_in_injury_roll`,
        // `chainsaw_foul_adds_chainsaw_modifier`: the acting team's Fouling Frenzy makes the kind
        // FOUL_FOR_SPP (with and without the chainsaw) on the same rolls; the other team's does
        // nothing.
        for (frenzy, home_playing, want) in [([false, true], false, true), ([true, false], false, false), ([true, false], true, true)] {
            let mut c = game(&[4, 5, 3, 4], 9);
            c.pos.g.fouling_frenzy = frenzy;
            c.pos.g.home_playing = home_playing;
            let r = foul_plain(&mut c, A, P, false).unwrap().0;
            assert_eq!((r.kind == kind::FOUL_FOR_SPP, r.base, r.armor_broken, r.attacker), (want, STUNNED, true, A));
            assert_eq!(Injury::unpack(r.pack()), Some(r));
        }
        let mut c = game(&[4, 2, 3, 4], 9);
        c.pos.g.fouling_frenzy = [false, true];
        c.pos.g.home_playing = false;
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::Chainsaw);
        c.pos.players[A as usize].set_skills(skills);
        let r = foul_plain(&mut c, A, P, true).unwrap().0;
        assert_eq!((r.kind, r.base, r.armor_broken), (kind::FOUL_FOR_SPP, STUNNED, true));
        let mut c = game(&[4, 4], 9);
        c.pos.g.fouling_frenzy = [false, true];
        c.pos.g.home_playing = false;
        assert_eq!(foul_plain(&mut c, A, P, false).map(|(i, d)| (i.kind, i.base, d)), Some((kind::FOUL_FOR_SPP, PRONE, FOUL_ARMOUR_DOUBLE)));
        // Dirty Player: on an armour roll one short, and then not on the injury roll (3 + 4
        // stays a stun); else on the injury roll (3 + 4 + 1 is a knock-out).
        let mut c = game(&[4, 4, 3, 4], 9);
        dirty(&mut c);
        assert_eq!(foul(&mut c), (Some((STUNNED, true, FOUL_ARMOUR_DOUBLE)), 4));
        let mut c = game(&[4, 5, 3, 4], 9);
        dirty(&mut c);
        assert_eq!(foul(&mut c), (Some((KNOCKED_OUT, true, 0)), 4));
        let mut c = game(&[3, 4], 9);
        dirty(&mut c);
        assert_eq!(foul(&mut c), (Some((PRONE, false, 0)), 2));
        // An offensive assist: a team-mate of the fouler next to the fouled player.
        let mut c = game(&[4, 4, 1, 2], 9);
        c.pos.board.set_coord(41, Coord::new(4, 5));
        c.pos.board.set_state(41, PState(MOVING | BIT_ACTIVE));
        assert_eq!(net_foul_assists(&c.pos, A, P), 1);
        assert_eq!(foul(&mut c).0, Some((STUNNED, true, FOUL_ARMOUR_DOUBLE)));
        // Marked by a player of the fouled team, he assists no more; that player, next to the
        // assister only, is no defensive assist.
        let mut c = game(&[4, 4], 9);
        c.pos.board.set_coord(41, Coord::new(4, 5));
        c.pos.board.set_state(41, PState(MOVING | BIT_ACTIVE));
        c.pos.board.set_coord(5, Coord::new(3, 5));
        c.pos.board.set_state(5, PState(MOVING | BIT_ACTIVE));
        assert_eq!(net_foul_assists(&c.pos, A, P), 0);
        // A defensive assist: a team-mate of the fouled player next to the fouler, with fewer
        // than two of the fouler's team next to him (the fouler is one).
        let mut c = game(&[4, 5], 9);
        c.pos.board.set_coord(5, Coord::new(7, 5));
        c.pos.board.set_state(5, PState(MOVING | BIT_ACTIVE));
        assert_eq!(net_foul_assists(&c.pos, A, P), -1);
        assert_eq!(foul(&mut c), (Some((PRONE, false, 0)), 2));
        c.pos.board.set_coord(41, Coord::new(8, 5));
        c.pos.board.set_state(41, PState(MOVING | BIT_ACTIVE));
        assert_eq!(net_foul_assists(&c.pos, A, P), 0);
        // A prone player assists nobody.
        c.pos.board.set_state(5, PState(PRONE));
        c.pos.board.set_state(41, PState(PRONE));
        assert_eq!(net_foul_assists(&c.pos, A, P), 0);
        // Not held: what `foul_unheld` covers, A Sneaky Pair, an injury modification, a
        // defender that is not plain (no die), a team-mate. The fouler's chainsaw is held (no
        // `usingChainsaw`: it adds nothing).
        let mut c = game(&[6, 6], 9);
        c.pos.g.foul_unheld = true;
        assert_eq!(foul(&mut c), (None, 0));
        let mut c = game(&[4, 4], 9);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::Chainsaw);
        c.pos.players[A as usize].set_skills(skills);
        assert_eq!(foul(&mut c), (Some((PRONE, false, FOUL_ARMOUR_DOUBLE)), 2));
        // A Sneaky Pair (12-26; injury_type_foul.rs `sneaky_pair_is_held_back_and_spent_only_on_the_second_pass`,
        // `sneaky_pair_goes_on_the_armour_roll_or_on_the_injury_roll`): with a partner (slot 41,
        // an offensive assist too) next to the fouled player, the +1 goes on the armour roll
        // when the roll with the assist did not break (7 + 1 + 1 against 9, then a 7 stays a
        // stun), else on the injury roll (8 + 1 breaks, 7 + 1 is a knock-out). Alone, the
        // fouler gets nothing (7 + 0).
        let sneaky = |rolls, partner: bool| {
            let mut c = game(rolls, 9);
            let mut skills = SkillSet::EMPTY;
            skills.insert(SkillId::ASneakyPair);
            c.pos.players[A as usize].set_skills(skills);
            if partner {
                c.pos.players[41].set_skills(skills);
                c.pos.board.set_coord(41, Coord::new(4, 5));
                c.pos.board.set_state(41, PState(MOVING | BIT_ACTIVE));
            }
            c
        };
        assert!(partner_marks_defender(&sneaky(&[], true).pos, P));
        assert!(!partner_marks_defender(&sneaky(&[], false).pos, P));
        assert_eq!(foul(&mut sneaky(&[3, 4, 3, 4], true)), (Some((STUNNED, true, 0)), 4));
        assert_eq!(foul(&mut sneaky(&[4, 4, 3, 4], true)), (Some((KNOCKED_OUT, true, FOUL_ARMOUR_DOUBLE)), 4));
        assert_eq!(foul(&mut sneaky(&[3, 4], false)), (Some((PRONE, false, 0)), 2));
        // The fouled player's own skill adds nothing (the modifiers are the fouler's).
        let mut c = sneaky(&[3, 4], false);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::ASneakyPair);
        c.pos.players[P as usize].set_skills(skills);
        assert_eq!(foul(&mut c), (Some((PRONE, false, 0)), 2));
        // Old Pro (12-26): played on; refused after the armour dice only when it may fire
        // (`armour_may_fire`), after the injury dice when it may change the injury. Without a
        // Pro re-roll on offer (a blank position) it never fires.
        let old_pro = |rolls| {
            let mut c = game(rolls, 9);
            let mut skills = SkillSet::EMPTY;
            skills.insert(SkillId::OldPro);
            c.pos.players[A as usize].set_skills(skills);
            c
        };
        assert_eq!(foul(&mut old_pro(&[4, 4])), (Some((PRONE, false, FOUL_ARMOUR_DOUBLE)), 2));
        assert_eq!(foul(&mut old_pro(&[6, 6, 3, 4])), (Some((STUNNED, true, FOUL_ARMOUR_DOUBLE)), 4));
        // lone_fouler_modification.rs `a_broken_double_is_re_rollable_from_the_switch_on`
        // (skill-set game old_world_alliance_ogre_sk seed 31024): Lone Fouler is offered on an
        // unbroken armour and on a broken double, not on a broken roll without a double (no
        // stalling roll here).
        // (12-26: the alternate is made, `handle_foul_modified`: offered, it holds an alternate.)
        for (rolls, offered, want) in [
            (&[4, 4, 1, 2][..], true, None),
            (&[6, 6, 1, 2, 3, 4][..], true, None),
            (&[4, 5, 3, 3][..], false, Some((STUNNED, true, FOUL_INJURY_DOUBLE))),
        ] {
            let mut c = game(rolls, 9);
            let mut skills = SkillSet::EMPTY;
            skills.insert(SkillId::LoneFouler);
            c.pos.players[A as usize].set_skills(skills);
            if offered {
                assert!(matches!(handle_foul_modified(&mut c, A, P, false), Some((_, _, Some(_)))), "{rolls:?}");
            } else {
                assert_eq!(foul(&mut c).0, want, "{rolls:?}");
            }
            assert_eq!(c.dice.main_calls() as usize, rolls.len(), "{rolls:?}");
        }
        // A defender's unused Dwarfen Grit on the broken armour: after the armour dice.
        let mut c = game(&[6, 6], 9);
        with_skill(&mut c, SkillId::DwarfenGrit);
        assert_eq!(foul(&mut c), (None, 2));
        let mut c = game(&[6, 6], 9);
        assert_eq!(foul_plain(&mut c, 5, P, false), None);
        assert_eq!(c.dice.main_calls(), 0);
        // bb2025 injury_modifiers.rs `no_niggling_modifiers`: a niggling injury adds nothing
        // to the injury roll (6 + 6, then 3 + 4 stays a stun).
        let mut c = game(&[6, 6, 3, 4], 9);
        c.pos.players[P as usize].niggling = 1;
        assert_eq!(foul(&mut c), (Some((STUNNED, true, FOUL_ARMOUR_DOUBLE)), 4));
        let mut c = game(&[1, 2], 9);
        c.pos.players[P as usize].niggling = 1;
        assert_eq!(foul(&mut c), (Some((PRONE, false, 0)), 2));
        // A Ball & Chain defender (goblin v snotling 62108 d137): `handle_injury` breaks the
        // armour before the foul's armour roll, so no armour dice; the injury roll with Dirty
        // Player's 1; `convertStunToKO`; his knock-out gets no apothecary, a casualty does.
        for (rolls, dirty_player, base, request) in
            [(&[2, 2][..], false, KNOCKED_OUT, false), (&[6, 3, 1, 1][..], false, KNOCKED_OUT, false), (&[6, 3, 1, 1][..], true, BADLY_HURT, true)]
        {
            let mut b = game(rolls, 9);
            b.pos.turn[0].apothecaries = 1;
            with_skill(&mut b, SkillId::BallAndChain);
            if dirty_player {
                dirty(&mut b);
            }
            let (i, d) = foul_plain(&mut b, A, P, false).unwrap();
            assert_eq!((i.base, i.armor_broken, i.request, i.kind), (base, true, request, kind::FOUL), "{rolls:?}");
            let double = if rolls[0] == rolls[1] { FOUL_INJURY_DOUBLE } else { 0 };
            assert_eq!(d, FOUL_NO_ARMOUR_ROLL | double);
            assert_eq!(b.dice.main_calls() as usize, if base == BADLY_HURT { 4 } else { 2 });
            // jd002_referee.rs `jd002_missing_armour_roll_stalls_by_default_...` (the defect
            // left in): StepReferee, given this result and these doubles, parks without a
            // prompt, rolling and publishing nothing (Java's NullPointerException).
            use crate::steps::referee;
            let mut e = crate::stack::Entry::new(crate::enums::StepId::Referee);
            let p = |key, v| crate::machine::Param { key, v };
            referee::set_param(&mut e, &p(ParamKey::GotoLabelOnEnd, crate::enums::Label::END_FOULING as i32));
            assert_eq!(referee::set_param(&mut e, &p(ParamKey::FoulDoubles, d)), crate::machine::Recv::Consumed);
            assert_eq!(referee::set_param(&mut e, &p(ParamKey::InjuryResult, i.pack())), crate::machine::Recv::Pass);
            b.pos.acting.slot = A;
            let calls = b.dice.main_calls();
            let mut fx = crate::machine::Fx::new();
            assert_eq!(referee::start(&mut b, &mut e, &mut fx), crate::machine::Flow::Continue, "{rolls:?}");
            assert!(fx.published(0).is_none());
            assert_eq!(b.dice.main_calls(), calls);
        }
    }

    /// old_pro_modification.rs `modify_armour_spotted_foul_gate_passes`,
    /// `modify_armour_false_when_gate_not_met`: the fouler's Old Pro rolls the lower armour die
    /// again on a held armour (unless a 6 could not help) or on a spotted foul.
    #[test]
    fn a_foulers_old_pro_rolls_one_armour_die_again() {
        const A: Slot = 40;
        let game = |rolls| {
            let mut c = ctx(rolls, 9);
            c.pos.g.turn_mode = crate::enums::TurnMode::Regular;
            c.pos.board.set_state(P, PState(PRONE));
            c.pos.board.set_coord(A, Coord::new(6, 5));
            c.pos.board.set_state(A, PState(MOVING | BIT_ACTIVE));
            c.pos.acting.slot = A;
            let mut skills = SkillSet::EMPTY;
            skills.insert(SkillId::OldPro);
            skills.insert(SkillId::Pro);
            c.pos.players[A as usize].set_skills(skills);
            c
        };
        let run = |c: &mut Ctx<Fixed>| {
            let (o, d, alt) = handle_foul_modified(c, A, P, false).unwrap();
            ((o.base, o.armor_broken, d), alt.map(|(a, ad)| (a.base, a.armor_broken, ad)), c.dice.main_calls())
        };
        // 2 + 5 held against 9: the 2 again, a 5: 5 + 5 breaks, injury 4 + 4 a knock-out.
        let mut c = game(&[2, 5, 5, 4, 4]);
        assert_eq!(run(&mut c), ((PRONE, false, 0), Some((KNOCKED_OUT, true, FOUL_ARMOUR_DOUBLE | FOUL_INJURY_DOUBLE)), 5));
        // 1 + 1 held, a spotted foul: the second die again.
        let mut c = game(&[1, 1, 2]);
        assert_eq!(run(&mut c), ((PRONE, false, FOUL_ARMOUR_DOUBLE), Some((PRONE, false, 0)), 3));
        // 1 + 2: a 6 for the 1 makes 8, which cannot help.
        let mut c = game(&[1, 2]);
        assert_eq!(run(&mut c), ((PRONE, false, 0), None, 2));
        // Broken without a double: no Old Pro; the injury roll.
        let mut c = game(&[4, 5, 3, 4]);
        assert_eq!(run(&mut c), ((STUNNED, true, 0), None, 4));
    }

    /// modification_aware_injury_type_server.rs (the alternate context resolved at once),
    /// lone_fouler_modification.rs `try_armour_true_when_no_assists_and_not_broken`,
    /// reroll_armour_modification.rs (two new armour dice), savage_mauling_modification.rs
    /// (`try_injury_modification`: no casualty or a spotted foul; the injury dice re-rolled):
    /// the alternate result of the fouler's Lone Fouler and Savage Mauling, with its doubles.
    #[test]
    fn a_foulers_modification_gives_the_alternate_result() {
        const A: Slot = 40;
        let game = |rolls, skill: SkillId| {
            let mut c = ctx(rolls, 9);
            c.pos.board.set_state(P, PState(PRONE));
            c.pos.board.set_coord(A, Coord::new(6, 5));
            c.pos.board.set_state(A, PState(MOVING | BIT_ACTIVE));
            c.pos.acting.slot = A;
            let mut skills = SkillSet::EMPTY;
            skills.insert(skill);
            c.pos.players[A as usize].set_skills(skills);
            c
        };
        let run = |c: &mut Ctx<Fixed>| {
            let (o, d, alt) = handle_foul_modified(c, A, P, false).unwrap();
            assert_eq!((o.kind, o.attacker, o.defender), (kind::FOUL, A, P));
            if let Some((a, _)) = alt {
                assert_eq!((a.kind, a.attacker, a.defender, a.mode), (kind::FOUL, A, P, ApothecaryMode::Defender));
            }
            ((o.base, o.armor_broken, d), alt.map(|(a, ad)| (a.base, a.armor_broken, ad)), c.dice.main_calls())
        };
        // Lone Fouler on a held armour (4 + 4 against 9): 5 + 5 breaks, its injury 4 + 4 a
        // knock-out; the original stays PRONE.
        let mut c = game(&[4, 4, 5, 5, 4, 4], SkillId::LoneFouler);
        assert_eq!(
            run(&mut c),
            (
                (PRONE, false, FOUL_ARMOUR_DOUBLE),
                Some((KNOCKED_OUT, true, FOUL_ARMOUR_DOUBLE | FOUL_INJURY_DOUBLE)),
                6
            )
        );
        // The re-roll holds too: PRONE.
        let mut c = game(&[2, 3, 1, 2], SkillId::LoneFouler);
        assert_eq!(run(&mut c), ((PRONE, false, 0), Some((PRONE, false, 0)), 4));
        // A broken double: the alternate first, then the original's injury roll.
        let mut c = game(&[6, 6, 1, 2, 3, 4], SkillId::LoneFouler);
        assert_eq!(run(&mut c), ((STUNNED, true, FOUL_ARMOUR_DOUBLE), Some((PRONE, false, 0)), 6));
        // With Dirty Player: its 1 broke the original (4 + 4 + 1), so it stays among the
        // alternate's armour modifiers (5 + 3 + 1 breaks) and the alternate's injury roll has
        // none (3 + 5 a knock-out, not a casualty); the original's has none either.
        let mut c = game(&[4, 4, 5, 3, 3, 5, 3, 4], SkillId::LoneFouler);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::LoneFouler);
        skills.insert(SkillId::DirtyPlayer);
        c.pos.players[A as usize].set_skills(skills);
        assert_eq!(run(&mut c), ((STUNNED, true, FOUL_ARMOUR_DOUBLE), Some((KNOCKED_OUT, true, 0)), 8));
        let mut c = game(&[3, 4, 4, 5, 3, 4], SkillId::LoneFouler);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::LoneFouler);
        skills.insert(SkillId::DirtyPlayer);
        c.pos.players[A as usize].set_skills(skills);
        // 3 + 4 + 1 = 8 holds (Dirty Player among the modifiers), so the re-roll 4 + 5 + 1
        // breaks with it and its injury roll has none (3 + 4 a stun).
        assert_eq!(run(&mut c), ((PRONE, false, 0), Some((STUNNED, true, 0)), 6));
        // An offensive assist: no Lone Fouler (the assist's +1: 4 + 4 + 1 breaks, 1 + 2).
        let mut c = game(&[4, 4, 1, 2], SkillId::LoneFouler);
        c.pos.board.set_coord(41, Coord::new(4, 5));
        c.pos.board.set_state(41, PState(MOVING | BIT_ACTIVE));
        assert_eq!(run(&mut c), ((STUNNED, true, FOUL_ARMOUR_DOUBLE), None, 4));
        // A defensive assist cancels nothing of the gate: no Lone Fouler either.
        let mut c = game(&[4, 4], SkillId::LoneFouler);
        c.pos.board.set_coord(5, Coord::new(7, 5));
        c.pos.board.set_state(5, PState(MOVING | BIT_ACTIVE));
        assert_eq!(run(&mut c), ((PRONE, false, FOUL_ARMOUR_DOUBLE), None, 2));
        // Iron Hard Skin: `modify_armour` does nothing.
        let mut c = game(&[4, 4], SkillId::LoneFouler);
        with_skill(&mut c, SkillId::IronHardSkin);
        assert_eq!(run(&mut c), ((PRONE, false, FOUL_ARMOUR_DOUBLE), None, 2));
        // Savage Mauling: a stun (3 + 4) re-rolled into a casualty (5 + 5, the casualty dice).
        let mut c = game(&[4, 5, 3, 4, 5, 5, 3, 1], SkillId::SavageMauling);
        assert_eq!(run(&mut c), ((STUNNED, true, 0), Some((BADLY_HURT, true, FOUL_INJURY_DOUBLE)), 8));
        // A casualty is not re-rolled, unless its dice are a double (a spotted foul).
        let mut c = game(&[4, 5, 5, 6, 3, 1], SkillId::SavageMauling);
        assert_eq!(run(&mut c), ((BADLY_HURT, true, 0), None, 6));
        let mut c = game(&[5, 5, 6, 6, 3, 1, 1, 2], SkillId::SavageMauling);
        assert_eq!(
            run(&mut c),
            ((BADLY_HURT, true, FOUL_ARMOUR_DOUBLE | FOUL_INJURY_DOUBLE), Some((STUNNED, true, FOUL_ARMOUR_DOUBLE)), 8)
        );
        // A held armour: nothing to re-roll.
        let mut c = game(&[1, 2], SkillId::SavageMauling);
        assert_eq!(run(&mut c), ((PRONE, false, 0), None, 2));
    }

    /// `InjuryTypeBlock::armour_roll` / `injury_roll` for an attacker without modifiers, and
    /// with Claws (`claws_break_high_armour_on_8`); Mighty Blow and the modification skills
    /// are not held.
    #[test]
    fn a_block_injury_rolls_like_a_fall_and_claws_cap_the_armour() {
        const A: Slot = 40;
        let block = |rolls, av, skill: Option<SkillId>| {
            let mut c = ctx(rolls, av);
            if let Some(s) = skill {
                let mut skills = SkillSet::EMPTY;
                skills.insert(s);
                c.pos.players[A as usize].set_skills(skills);
            }
            let r = block_plain(&mut c, A, P, ApothecaryMode::Defender);
            (r.map(|i| (i.base, i.armor_broken, i.mode)), c.dice.main_calls())
        };
        assert_eq!(block(&[4, 4], 9, None), (Some((PRONE, false, ApothecaryMode::Defender)), 2));
        assert_eq!(block(&[4, 5, 3, 3], 9, None), (Some((STUNNED, true, ApothecaryMode::Defender)), 4));
        assert_eq!(block(&[4, 4, 3, 3], 9, Some(SkillId::Claw)), (Some((STUNNED, true, ApothecaryMode::Defender)), 4));
        assert_eq!(block(&[3, 4], 9, Some(SkillId::Claw)), (Some((PRONE, false, ApothecaryMode::Defender)), 2));
        // Claws do nothing against armour 8 or less.
        assert_eq!(block(&[3, 4], 8, Some(SkillId::Claw)), (Some((PRONE, false, ApothecaryMode::Defender)), 2));
        // Old Pro without Pro gives no alternate (`has_prerequisite`); Ram's +1 that breaks the
        // armour does (the alternate after its dice), one that does not break it does not.
        assert_eq!(block(&[4, 4], 9, Some(SkillId::OldPro)), (Some((PRONE, false, ApothecaryMode::Defender)), 2));
        let mut c = ctx(&[4, 4, 3, 3], 9);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::Ram);
        c.pos.players[A as usize].set_skills(skills);
        assert!(matches!(handle_block_modified(&mut c, A, P, ApothecaryMode::Defender), Some((_, Some(_)))));
        assert_eq!(c.dice.main_calls(), 4);
        assert_eq!(block(&[3, 4], 9, Some(SkillId::Ram)), (Some((PRONE, false, ApothecaryMode::Defender)), 2));
        // The attacker's own chainsaw adds nothing to a block injury.
        assert_eq!(block(&[4, 4], 9, Some(SkillId::Chainsaw)), (Some((PRONE, false, ApothecaryMode::Defender)), 2));
        // Mighty Blow: on the armour roll the dice did not break, and then not on the injury
        // roll (3 + 4 stays a stun); else on the injury roll (3 + 4 + 1 is a knock-out).
        let mb = Some(SkillId::MightyBlow);
        assert_eq!(block(&[3, 4], 9, mb), (Some((PRONE, false, ApothecaryMode::Defender)), 2));
        assert_eq!(block(&[4, 4, 3, 4], 9, mb), (Some((STUNNED, true, ApothecaryMode::Defender)), 4));
        assert_eq!(block(&[4, 5, 3, 4], 9, mb), (Some((KNOCKED_OUT, true, ApothecaryMode::Defender)), 4));
        assert_eq!(block(&[4, 5, 3, 3], 9, mb), (Some((STUNNED, true, ApothecaryMode::Defender)), 4));
        // Mighty Blow (2), a distracted attacker, a team-mate, and Claws with it.
        let mut c = ctx(&[3, 4, 1, 1], 9);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::MightyBlow);
        c.pos.players[A as usize].set_skills(skills);
        c.pos.players[A as usize].mighty_blow = 2;
        assert_eq!(block_plain(&mut c, A, P, ApothecaryMode::Defender).map(|i| i.base), Some(STUNNED));
        let mut c = ctx(&[4, 4], 9);
        c.pos.players[A as usize].set_skills(skills);
        c.pos.board.set_state(A, PState(MOVING | crate::pstate::BIT_CONFUSED));
        assert_eq!(block_plain(&mut c, A, P, ApothecaryMode::Defender).map(|i| i.base), Some(PRONE));
        let mut c = ctx(&[4, 4], 9);
        c.pos.players[5].set_skills(skills);
        assert_eq!(block_plain(&mut c, 5, P, ApothecaryMode::Defender).map(|i| i.base), Some(PRONE));
        // Claws with Mighty Blow against armour 10 (`InjuryTypeBlock::armour_roll`, the Claws
        // branch): 8 breaks by the Claws alone and Mighty Blow goes on the injury roll (3 + 4 + 1
        // a knock-out); 7 breaks with Mighty Blow on the armour roll (3 + 4 a stun); 6 holds.
        // With `clawDoesNotStack` Mighty Blow counts against the real armour: 7 + 1 holds.
        skills.insert(SkillId::Claw);
        let both = |rolls, no_stack: bool| {
            let mut c = ctx(rolls, 10);
            c.pos.players[A as usize].set_skills(skills);
            if no_stack {
                c.pos.g.options |= crate::state::opt::CLAW_DOES_NOT_STACK;
            }
            let r = block_plain(&mut c, A, P, ApothecaryMode::Defender);
            (r.map(|i| (i.base, i.armor_broken)), c.dice.main_calls())
        };
        assert_eq!(both(&[4, 4, 3, 4], false), (Some((KNOCKED_OUT, true)), 4));
        assert_eq!(both(&[3, 4, 3, 4], false), (Some((STUNNED, true)), 4));
        assert_eq!(both(&[3, 3], false), (Some((PRONE, false)), 2));
        assert_eq!(both(&[4, 4, 3, 4], true), (Some((KNOCKED_OUT, true)), 4));
        assert_eq!(both(&[3, 4], true), (Some((PRONE, false)), 2));
        assert_eq!(both(&[4, 5, 3, 4], true), (Some((KNOCKED_OUT, true)), 4));
        // A team-mate's claws do not count.
        let mut c = ctx(&[4, 4], 9);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::Claw);
        c.pos.players[5].set_skills(skills);
        assert_eq!(block_plain(&mut c, 5, P, ApothecaryMode::Defender).map(|i| i.base), Some(PRONE));
    }

    /// The chainsaw of the player who falls (`InjuryTypeBlock::armour_roll` with
    /// `allow_attacker_chainsaw` false, its tests `chainsaw_*`; `standard_armour_roll` for a
    /// fall): 3 on his armour roll. Without `mbStacksAgainstChainsaw` nothing else goes on it;
    /// with it Mighty Blow joins only when the chainsaw did not break the armour, and nothing
    /// applies between team-mates. Iron Hard Skin keeps the chainsaw off.
    #[test]
    fn a_chainsaw_adds_three_to_its_players_armour_roll() {
        const A: Slot = 40;
        let block = |rolls, attacker: Slot, mb: bool, stacks: bool| {
            let mut c = ctx(rolls, 9);
            with_skill(&mut c, SkillId::Chainsaw);
            if mb {
                let mut skills = SkillSet::EMPTY;
                skills.insert(SkillId::MightyBlow);
                c.pos.players[attacker as usize].set_skills(skills);
                c.pos.players[attacker as usize].mighty_blow = 1;
            }
            if stacks {
                c.pos.g.options |= crate::state::opt::MB_STACKS_AGAINST_CHAINSAW;
            }
            let r = block_plain(&mut c, attacker, P, ApothecaryMode::Defender);
            (r.map(|i| (i.base, i.armor_broken)), c.dice.main_calls())
        };
        for stacks in [false, true] {
            assert_eq!(block(&[3, 3, 3, 4], A, false, stacks), (Some((STUNNED, true)), 4));
            assert_eq!(block(&[2, 3], A, false, stacks), (Some((PRONE, false)), 2));
            // The chainsaw broke it: Mighty Blow is on the injury roll (3 + 4 + 1).
            assert_eq!(block(&[3, 3, 3, 4], A, true, stacks), (Some((KNOCKED_OUT, true)), 4));
        }
        // 5 + 3 holds; with the option Mighty Blow joins the chainsaw (and is off the injury).
        assert_eq!(block(&[2, 3], A, true, false), (Some((PRONE, false)), 2));
        assert_eq!(block(&[2, 3, 3, 4], A, true, true), (Some((STUNNED, true)), 4));
        // A team-mate: the chainsaw alone without the option, nothing with it.
        assert_eq!(block(&[3, 3, 3, 4], 5, true, false), (Some((STUNNED, true)), 4));
        assert_eq!(block(&[3, 3], 5, true, true), (Some((PRONE, false)), 2));
        // A fall: 3 on the armour roll; not with Iron Hard Skin.
        let mut c = ctx(&[3, 3, 3, 4], 9);
        with_skill(&mut c, SkillId::Chainsaw);
        assert_eq!(handle_fall(&mut c, P, ApothecaryMode::Attacker, kind::GFI).map(|i| i.base), Some(STUNNED));
        let mut c = ctx(&[2, 3], 9);
        with_skill(&mut c, SkillId::Chainsaw);
        assert_eq!(handle_fall(&mut c, P, ApothecaryMode::Attacker, kind::GFI).map(|i| i.base), Some(PRONE));
        let mut c = ctx(&[3, 3], 9);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::Chainsaw);
        skills.insert(SkillId::IronHardSkin);
        c.pos.players[P as usize].set_skills(skills);
        assert_eq!(handle_fall(&mut c, P, ApothecaryMode::Attacker, kind::GFI).map(|i| i.base), Some(PRONE));
        let mut c = ctx(&[3, 3], 9);
        c.pos.players[P as usize].set_skills(skills);
        assert_eq!(block_plain(&mut c, A, P, ApothecaryMode::Defender).map(|i| i.base), Some(PRONE));
    }

    /// A Ball & Chain player knocked down in a block (`handle_injury` with `InjuryTypeBlock`,
    /// which places a failed armour prone: `placedProneCausesInjuryRoll` breaks the armour
    /// before the type runs; `evaluate_injury_context`: `convertStunToKO`, and no apothecary
    /// for the knocked-out chain player; no engine test covers the block case, the cases are
    /// read off that code): no armour dice, the injury roll alone, a stun is a knock-out.
    #[test]
    fn a_ball_and_chain_player_is_injured_without_an_armour_roll() {
        const A: Slot = 40;
        let mut c = ctx(&[3, 4], 9);
        with_skill(&mut c, SkillId::BallAndChain);
        let r = block_plain(&mut c, A, P, ApothecaryMode::Defender);
        assert_eq!(r.map(|i| (i.base, i.armor_broken, i.request)), Some((KNOCKED_OUT, true, false)));
        assert_eq!(c.dice.main_calls(), 2);
        // A Mighty Blow attacker's value is on the injury roll; still a knock-out.
        let mut c = ctx(&[2, 2], 9);
        with_skill(&mut c, SkillId::BallAndChain);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::MightyBlow);
        c.pos.players[A as usize].set_skills(skills);
        c.pos.players[A as usize].mighty_blow = 1;
        let r = block_plain(&mut c, A, P, ApothecaryMode::Defender);
        assert_eq!(r.map(|i| (i.base, i.armor_broken)), Some((KNOCKED_OUT, true)));
        assert_eq!(c.dice.main_calls(), 2);
    }

    /// The Ball & Chain player knocked down by an attacker with an injury modification (engine
    /// self-play options2 goblin v undead seed 47060: the Ball & Chain's both-down against a
    /// Savage Mauling player; `modification_aware_handle_injury`): no armour roll, the injury
    /// roll, then `modify_injury` as on a rolled armour; both results converted (a stun is a
    /// knock-out) and without the apothecary. Savage Mauling: 2 + 2 a stun, the new dice 2 + 1
    /// a stun, both knock-outs; a casualty against an opponent is kept. Ram: 5 + 4 + 1 is a
    /// casualty (the casualty dice), 3 + 3 + 1 changes nothing.
    #[test]
    fn a_ball_and_chain_player_and_the_attackers_injury_modification() {
        const A: Slot = 40;
        let block = |rolls: &'static [i32], m: SkillId| {
            let mut c = ctx(rolls, 9);
            with_skill(&mut c, SkillId::BallAndChain);
            let mut skills = SkillSet::EMPTY;
            skills.insert(m);
            c.pos.players[A as usize].set_skills(skills);
            let r = handle_block_modified(&mut c, A, P, ApothecaryMode::Attacker);
            (r.map(|(i, m)| ((i.base, i.armor_broken, i.request), m.map(|m| (m.base, m.request)))), c.dice.main_calls())
        };
        assert_eq!(
            block(&[2, 2, 2, 1], SkillId::SavageMauling),
            (Some(((KNOCKED_OUT, true, false), Some((KNOCKED_OUT, false)))), 4)
        );
        assert_eq!(block(&[6, 6, 1, 1], SkillId::SavageMauling).0.map(|(_, m)| m), Some(None));
        assert_eq!(block(&[5, 4, 1, 1], SkillId::Ram).0.map(|((b, ..), m)| (b, m.map(|m| m.0))), Some((KNOCKED_OUT, Some(BADLY_HURT))));
        assert_eq!(block(&[3, 3], SkillId::Ram), (Some(((KNOCKED_OUT, true, false), None)), 2));
    }

    /// The rock (`InjuryTypeThrowARockStalling`, `armour_roll` = `do_armor_roll` with no
    /// modifier; `handle_injury` breaks a Ball & Chain player's armour first, the type placing
    /// a failed armour prone; options2 goblin seeds 47042 and 47057): a chainsaw adds nothing
    /// to its player's armour roll (5 + 3 would break AV 8; 5 holds); a Ball & Chain player
    /// rolls no armour dice, the injury roll alone, and his stun is a knock-out.
    #[test]
    fn the_rock_takes_no_chainsaw_and_breaks_a_ball_and_chain_players_armour() {
        let mut c = ctx(&[2, 3], 8);
        with_skill(&mut c, SkillId::Chainsaw);
        assert_eq!(handle_rock(&mut c, P).map(|i| (i.base, i.armor_broken, i.kind)), Some((PRONE, false, kind::THROW_A_ROCK)));
        assert_eq!(c.dice.main_calls(), 2);
        let mut c = ctx(&[5, 4, 3, 4], 8);
        with_skill(&mut c, SkillId::Chainsaw);
        assert_eq!(handle_rock(&mut c, P).map(|i| (i.base, i.armor_broken)), Some((STUNNED, true)));
        let mut c = ctx(&[3, 4], 9);
        with_skill(&mut c, SkillId::BallAndChain);
        let r = handle_rock(&mut c, P);
        assert_eq!(r.map(|i| (i.base, i.armor_broken, i.request, i.mode)), Some((KNOCKED_OUT, true, false, ApothecaryMode::HitPlayer)));
        assert_eq!(c.dice.main_calls(), 2);
        // An unused Dwarfen Grit after a broken armour is not held (the coach's choice).
        let mut c = ctx(&[5, 4], 8);
        with_skill(&mut c, SkillId::DwarfenGrit);
        assert_eq!(handle_rock(&mut c, P), None);
        assert_eq!(c.dice.main_calls(), 2);
    }

    /// `ArmorModifierFactory::find_armor_modifiers` for a defender with
    /// `ignoresArmourModifiersFromSkills` (Iron Hard Skin; `defender_ignores` in
    /// `InjuryTypeBlock::armour_roll` and `InjuryTypeDropDodgeForSpp`; no engine test covers
    /// the block case, the cases are read off that code): nothing of another player goes on his armour roll. Mighty Blow, never on the armour
    /// roll, is on the injury roll; a fall rolls as ever; the arm bar adds nothing.
    #[test]
    fn iron_hard_skin_keeps_skills_off_the_armour_roll() {
        const A: Slot = 40;
        let game = |rolls, attacker: &[SkillId]| {
            let mut c = ctx(rolls, 9);
            with_skill(&mut c, SkillId::IronHardSkin);
            let mut skills = SkillSet::EMPTY;
            for s in attacker {
                skills.insert(*s);
            }
            c.pos.players[A as usize].set_skills(skills);
            c.pos.players[A as usize].mighty_blow = 1;
            c
        };
        let block = |rolls, attacker: &[SkillId]| {
            let mut c = game(rolls, attacker);
            let r = block_plain(&mut c, A, P, ApothecaryMode::Defender);
            (r.map(|i| (i.base, i.armor_broken)), c.dice.main_calls())
        };
        // Claws do not cap the armour; Mighty Blow does not break it, and adds to the injury
        // roll of an armour the dice broke (3 + 4 + 1 is a knock-out); both together are held.
        assert_eq!(block(&[4, 4], &[SkillId::Claw]), (Some((PRONE, false)), 2));
        assert_eq!(block(&[4, 4], &[SkillId::MightyBlow]), (Some((PRONE, false)), 2));
        assert_eq!(block(&[4, 5, 3, 4], &[SkillId::MightyBlow]), (Some((KNOCKED_OUT, true)), 4));
        assert_eq!(block(&[4, 4], &[SkillId::Claw, SkillId::MightyBlow]), (Some((PRONE, false)), 2));
        assert_eq!(block(&[4, 5, 3, 4], &[SkillId::Claw, SkillId::MightyBlow]), (Some((KNOCKED_OUT, true)), 4));
        assert_eq!(block(&[4, 5, 3, 4], &[]), (Some((STUNNED, true)), 4));
        // The lash-out of Animal Savagery: the dice alone, nothing on the injury roll.
        let mut c = game(&[4, 4], &[SkillId::MightyBlow]);
        assert_eq!(handle_savagery(&mut c, A, P).map(|i| i.base), Some(PRONE));
        let mut c = game(&[4, 5, 3, 4], &[SkillId::MightyBlow]);
        assert_eq!(handle_savagery(&mut c, A, P).map(|i| i.base), Some(STUNNED));
        // A fall, and a dodge fall next to an arm bar player (no +1 on either roll).
        let mut c = game(&[4, 5, 3, 4], &[]);
        assert_eq!(handle_fall(&mut c, P, ApothecaryMode::Attacker, kind::GFI).map(|i| i.base), Some(STUNNED));
        let mut c = game(&[4, 4], &[SkillId::ArmBar]);
        assert_eq!(handle_dodge_for_spp(&mut c, P, A).map(|i| (i.base, i.attacker)), Some((PRONE, A)));
        let mut c = game(&[4, 5, 3, 4], &[SkillId::ArmBar]);
        assert_eq!(handle_dodge_for_spp(&mut c, P, A).map(|i| i.base), Some(STUNNED));
        // A foul: no assists and no Dirty Player on the armour roll (`foul_armour_roll`,
        // `find_armor_modifiers`), Dirty Player on the injury roll. The skill marked used is
        // not held: no die.
        let foul = |rolls, attacker: &[SkillId]| {
            let mut c = game(rolls, attacker);
            c.pos.board.set_state(P, PState(PRONE));
            c.pos.board.set_coord(A, Coord::new(6, 5));
            c.pos.board.set_state(A, PState(MOVING | BIT_ACTIVE));
            c.pos.board.set_coord(5, Coord::new(7, 5));
            c.pos.board.set_state(5, PState(MOVING | BIT_ACTIVE));
            assert_eq!(net_foul_assists(&c.pos, A, P), -1);
            (foul_plain(&mut c, A, P, false).map(|(i, _)| (i.base, i.armor_broken)), c.dice.main_calls())
        };
        assert_eq!(foul(&[4, 5, 3, 4], &[]), (Some((STUNNED, true)), 4));
        assert_eq!(foul(&[4, 4], &[SkillId::DirtyPlayer]), (Some((PRONE, false)), 2));
        assert_eq!(foul(&[4, 5, 3, 4], &[SkillId::DirtyPlayer]), (Some((KNOCKED_OUT, true)), 4));
        // (A used Iron Hard Skin: nothing marks it used, debug-asserted since m37.)
        assert_eq!(ignores_skill_armour_modifiers(&game(&[], &[]).pos, P), Some(true));
        assert_eq!(ignores_skill_armour_modifiers(&ctx(&[], 9).pos, P), Some(false));
    }

    /// `drop_player` tests of util_server_injury.rs: prone, not rooted, the acting player
    /// inactive; nothing for a player without the ball.
    #[test]
    fn a_dropped_player_goes_prone() {
        let mut c = ctx(&[], 8);
        c.pos.board.set_state(P, PState(MOVING | BIT_ACTIVE | BIT_ROOTED));
        let mut fx = Box::new(Fx::new());
        drop_player(&mut *c, &mut fx, P, true, ApothecaryMode::Attacker).unwrap();
        assert_eq!(c.pos.board.state(P), Some(PState(PRONE)));
        assert!(fx.published(0).is_none());
        // Another player than the acting one stays active; a thrown acting player too.
        let mut c = ctx(&[], 8);
        c.pos.acting.slot = 4;
        drop_player(&mut *c, &mut fx, P, true, ApothecaryMode::Defender).unwrap();
        assert_eq!(c.pos.board.state(P), Some(PState(PRONE | BIT_ACTIVE)));
        let mut c = ctx(&[], 8);
        drop_player(&mut *c, &mut fx, P, true, ApothecaryMode::ThrownPlayer).unwrap();
        assert_eq!(c.pos.board.state(P), Some(PState(PRONE | BIT_ACTIVE)));
        // A stunned player keeps his state.
        let mut c = ctx(&[], 8);
        c.pos.board.set_state(P, PState(STUNNED));
        drop_player(&mut *c, &mut fx, P, true, ApothecaryMode::Attacker).unwrap();
        assert_eq!(c.pos.board.state(P), Some(PState(STUNNED)));
        assert!(fx.published(0).is_none());
    }

    /// The ball carrier: DROPPED_BALL_CARRIER, SCATTER_BALL, END_TURN for the team that plays.
    #[test]
    fn a_dropped_carrier_loses_the_ball() {
        let mut c = ctx(&[], 8);
        c.pos.g.ball = Coord::new(5, 5);
        c.pos.g.ball_in_play = true;
        let mut fx = Box::new(Fx::new());
        drop_player(&mut *c, &mut fx, P, true, ApothecaryMode::Attacker).unwrap();
        assert!(c.pos.g.ball_moving);
        assert_eq!(fx.published(0), Some(crate::machine::Param { key: ParamKey::DroppedBallCarrier, v: P as i32 }));
        assert_eq!(fx.published(1), Some(crate::machine::Param { key: ParamKey::CatchScatterThrowInMode, v: 17 }));
        assert_eq!(fx.published(2), Some(crate::machine::Param { key: ParamKey::EndTurn, v: 1 }));
        // The other team's carrier: no turnover; not eligible: no carrier parameter.
        let mut c = ctx(&[], 8);
        c.pos.g.ball = Coord::new(5, 5);
        c.pos.g.ball_in_play = true;
        c.pos.g.home_playing = false;
        let mut fx = Box::new(Fx::new());
        drop_player(&mut *c, &mut fx, P, false, ApothecaryMode::Defender).unwrap();
        assert_eq!(fx.published(0), Some(crate::machine::Param { key: ParamKey::CatchScatterThrowInMode, v: 17 }));
        assert!(fx.published(1).is_none());
        // A loose ball under the player bounces without a turnover.
        let mut c = ctx(&[], 8);
        c.pos.g.ball = Coord::new(5, 5);
        c.pos.g.ball_in_play = true;
        c.pos.g.ball_moving = true;
        let mut fx = Box::new(Fx::new());
        drop_player(&mut *c, &mut fx, P, true, ApothecaryMode::Attacker).unwrap();
        assert_eq!(fx.published(0), Some(crate::machine::Param { key: ParamKey::CatchScatterThrowInMode, v: 17 }));
        assert!(fx.published(1).is_none());
    }

    /// util_server_injury.rs `drop_player_rng_rolls_the_chain_injury_for_a_ball_and_chain_player`,
    /// `ball_and_chain_drop_on_the_ball_square_still_scatters_the_ball`; injury_type_ball_and_chain.rs
    /// `armor_always_broken`, `the_injury_roll_is_a_fixed_five_five_from_the_switch_on`: a Ball
    /// and Chain player is not placed prone; his injury (no armour roll, the fixed 10: the
    /// casualty dice alone) goes out first, then the ball as for any player.
    #[test]
    fn a_dropped_ball_and_chain_player_takes_his_own_injury() {
        let chained = |rolls: &'static [i32]| {
            let mut c = ctx(rolls, 8);
            with_skill(&mut c, SkillId::BallAndChain);
            c
        };
        let mut c = chained(&[3, 4]);
        c.pos.g.ball = Coord::new(5, 5);
        c.pos.g.ball_in_play = true;
        c.pos.g.ball_moving = true;
        let mut fx = Box::new(Fx::new());
        drop_player(&mut *c, &mut fx, P, true, ApothecaryMode::Defender).unwrap();
        let want = Injury {
            defender: P,
            mode: ApothecaryMode::Defender,
            base: BADLY_HURT,
            armor_broken: true,
            attacker: NO_SLOT,
            request: false,
            kind: kind::BALL_AND_CHAIN,
        };
        assert_eq!(fx.published(0), Some(crate::machine::Param { key: ParamKey::InjuryResult, v: want.pack() }));
        assert_eq!(fx.published(1), Some(crate::machine::Param { key: ParamKey::CatchScatterThrowInMode, v: 17 }));
        assert!(fx.published(2).is_none());
        assert_eq!(c.pos.board.state(P), Some(PState(MOVING | BIT_ACTIVE)));
        assert_eq!(c.dice.main_calls(), 2);
        // A 15 on the D16 is a RIP; with an apothecary the result asks for it.
        let mut c = chained(&[15, 1]);
        c.pos.turn[0].apothecaries = 1;
        let mut fx = Box::new(Fx::new());
        drop_player(&mut *c, &mut fx, P, true, ApothecaryMode::Attacker).unwrap();
        let rip = Injury { mode: ApothecaryMode::Attacker, base: RIP, request: true, ..want };
        assert_eq!(fx.published(0), Some(crate::machine::Param { key: ParamKey::InjuryResult, v: rip.pack() }));
        assert!(fx.published(1).is_none());
        // A niggling injury counts on the casualty roll only (bb2025 injury_modifiers.rs
        // `no_niggling_modifiers`): 14 + 1 is a RIP.
        let mut c = chained(&[14, 1]);
        c.pos.players[P as usize].niggling = 1;
        let mut fx = Box::new(Fx::new());
        drop_player(&mut *c, &mut fx, P, true, ApothecaryMode::Defender).unwrap();
        let rip = Injury { base: RIP, ..want };
        assert_eq!(fx.published(0), Some(crate::machine::Param { key: ParamKey::InjuryResult, v: rip.pack() }));
        // (m37 round 7) The mode THROWN_PLAYER (a Ball and Chain player named as the thrown
        // player of a team-mate throw: `drop_player_with_base_rng` rolls InjuryTypeBallAndChain
        // in the drop's mode): the same casualty dice, the result in that mode.
        let mut c = chained(&[9, 2]);
        let mut fx = Box::new(Fx::new());
        drop_player(&mut *c, &mut fx, P, true, ApothecaryMode::ThrownPlayer).unwrap();
        let thrown = Injury { mode: ApothecaryMode::ThrownPlayer, base: SERIOUS_INJURY, ..want };
        assert_eq!(fx.published(0), Some(crate::machine::Param { key: ParamKey::InjuryResult, v: thrown.pack() }));
        assert_eq!(c.dice.main_calls(), 2);
        let mut c = chained(&[2, 2]);
        let mut fx = Box::new(Fx::new());
        stun_player(&mut *c, &mut fx, P, ApothecaryMode::ThrownPlayer).unwrap();
        assert_eq!(Injury::unpack(fx.published(0).unwrap().v), Some(Injury { base: BADLY_HURT, ..thrown }));
        // The kind packs in every mode; a block injury keeps its attacker.
        for m in 0..ApothecaryMode::COUNT as u8 {
            let mode = ApothecaryMode::from_u8(m);
            for base in [BADLY_HURT, SERIOUS_INJURY, RIP, RESERVE] {
                let i = Injury { mode, base, ..want };
                assert_eq!(Injury::unpack(i.pack()), Some(i));
                let d = DropCtx { injury: i, end_turn: false, eligible_for_safe_pair_of_hands: true, requires_armour_break: false, already_dropped: false, end_turn_without_knockdown: false };
                assert_eq!(DropCtx::unpack(d.pack()), Some(d));
            }
            let block = Injury { mode, kind: kind::BLOCK, attacker: 7, ..want };
            if !matches!(mode, ApothecaryMode::ThrownPlayer) {
                assert_eq!(Injury::unpack(block.pack()), Some(block));
            }
        }
    }

    /// step_apply_kickoff_result.rs (the Pitch Invasion from BALL_AND_CHAIN_PITCH_INVASION on):
    /// a Ball and Chain player is not stunned; his injury goes out as an ordered INJURY_RESULT
    /// in the team's mode.
    #[test]
    fn a_stunned_ball_and_chain_player_takes_his_own_injury() {
        let mut c = ctx(&[3, 4], 8);
        with_skill(&mut c, SkillId::BallAndChain);
        let mut fx = Box::new(Fx::new());
        stun_player(&mut *c, &mut fx, P, ApothecaryMode::Home).unwrap();
        let want = Injury {
            defender: P,
            mode: ApothecaryMode::Home,
            base: BADLY_HURT,
            armor_broken: true,
            attacker: NO_SLOT,
            request: false,
            kind: kind::BALL_AND_CHAIN,
        };
        assert_eq!(fx.published(0), Some(crate::machine::Param { key: ParamKey::InjuryResult, v: want.pack() }));
        assert_eq!(c.pos.board.state(P), Some(PState(MOVING | BIT_ACTIVE)));
        // Any other player is stunned, nothing published.
        let mut c = ctx(&[], 8);
        let mut fx = Box::new(Fx::new());
        stun_player(&mut *c, &mut fx, P, ApothecaryMode::Home).unwrap();
        assert_eq!(c.pos.board.state(P), Some(PState(STUNNED)));
        assert!(fx.published(0).is_none());
    }

    /// `InjuryResult::apply_to`: the precedence list, the stunned player inactive on his own
    /// turn, the knocked-out player in the first free row of the box.
    #[test]
    fn a_result_is_applied_by_precedence() {
        let inj = |base| Injury { defender: P, base, armor_broken: base != PRONE, ..Injury::FALL };
        let mut c = ctx(&[], 8);
        c.pos.board.set_state(P, PState(PRONE));
        apply(&mut c.pos, &mut c.dice, inj(PRONE)).unwrap();
        assert_eq!(c.pos.board.state(P), Some(PState(PRONE)));
        c.pos.board.set_state(P, PState(PRONE | BIT_ACTIVE));
        apply(&mut c.pos, &mut c.dice, inj(STUNNED)).unwrap();
        assert_eq!(c.pos.board.state(P), Some(PState(STUNNED)));
        apply(&mut c.pos, &mut c.dice, inj(PRONE)).unwrap();
        assert_eq!(c.pos.board.state(P), Some(PState(STUNNED)));
        // Not his team's turn: he stays active.
        let mut c = ctx(&[], 8);
        c.pos.g.home_playing = false;
        c.pos.board.set_state(P, PState(PRONE | BIT_ACTIVE));
        apply(&mut c.pos, &mut c.dice, inj(STUNNED)).unwrap();
        assert_eq!(c.pos.board.state(P), Some(PState(STUNNED | BIT_ACTIVE)));
        // A standing player takes any state.
        let mut c = ctx(&[], 8);
        c.pos.board.set_state(P, PState(STANDING | BIT_ACTIVE));
        apply(&mut c.pos, &mut c.dice, inj(PRONE)).unwrap();
        assert_eq!(c.pos.board.state(P), Some(PState(PRONE | BIT_ACTIVE)));
        // The box.
        let mut c = ctx(&[], 8);
        c.pos.board.set_coord(7, Coord::new(KO_HOME_X, 0));
        c.pos.board.set_state(7, PState(KNOCKED_OUT));
        c.pos.board.set_state(P, PState(PRONE));
        c.pos.turn[0].single_use_rerolls = 2;
        apply(&mut c.pos, &mut c.dice, inj(KNOCKED_OUT)).unwrap();
        assert_eq!(c.pos.board.state(P), Some(PState(KNOCKED_OUT)));
        assert_eq!(c.pos.board.coord(P), Coord::new(KO_HOME_X, 1));
        assert_eq!(c.pos.turn[0].single_use_rerolls, 0);
        assert!(c.pos.board.check().is_ok());
    }

    /// `apply_to_sets_secret_weapon_flag_...` (engine `injury.rs`): the flag is set first,
    /// whatever the injury. And a casualty goes to the box of its state.
    #[test]
    fn a_secret_weapon_is_marked_used_and_a_casualty_is_boxed() {
        let mut c = ctx(&[], 8);
        with_skill(&mut c, SkillId::SecretWeapon);
        assert!(c.pos.players[P as usize].has_prop(prop::GETS_SENT_OFF_AT_END_OF_DRIVE));
        c.pos.board.set_state(P, PState(PRONE));
        apply(&mut c.pos, &mut c.dice, Injury { defender: P, ..Injury::FALL }).unwrap();
        let mut want = [0u32; 2];
        want[P as usize / TEAM_SLOTS] = 1 << (P as usize % TEAM_SLOTS);
        assert_eq!(c.pos.g.secret_weapon_used, want);
        assert_eq!(c.pos.board.state(P), Some(PState(PRONE)));
        for (base, x) in [(BADLY_HURT, BH_HOME_X), (SERIOUS_INJURY, SI_HOME_X), (RIP, RIP_HOME_X), (RESERVE, RSV_HOME_X)] {
            let mut c = ctx(&[], 8);
            c.pos.board.set_state(P, PState(PRONE));
            apply(&mut c.pos, &mut c.dice, Injury { defender: P, base, armor_broken: true, ..Injury::FALL }).unwrap();
            assert_eq!((c.pos.board.state(P), c.pos.board.coord(P)), (Some(PState(base)), Coord::new(x, 0)));
            assert_eq!(c.pos.g.secret_weapon_used, [0, 0]);
        }
    }

    /// `InjuryResult::apply_to` then `update_player_state_dependent_properties`, bb2025
    /// `state_mechanic.rs` `update_leader_available_to_none_no_leader_on_field` and
    /// `update_leader_registered_leader_on_pitch_grants_re_roll`: the registered leader who is
    /// knocked out takes his team's Leader re-roll with him; the other team's leader on the
    /// pitch keeps his; a used Leader re-roll stays used.
    #[test]
    fn a_knocked_out_leader_takes_the_leader_re_roll_with_him() {
        use crate::enums::LeaderState;
        let inj = Injury { defender: P, base: KNOCKED_OUT, armor_broken: true, ..Injury::FALL };
        let mut c = ctx(&[], 8);
        c.pos.board.set_coord(40, Coord::new(20, 5));
        c.pos.board.set_state(40, PState(STANDING));
        c.pos.g.leaders = [1 << P, 1 << (40 - TEAM_SLOTS)];
        for t in 0..2 {
            c.pos.turn[t].leader_state = LeaderState::Available;
            c.pos.turn[t].rerolls = 2;
        }
        apply(&mut c.pos, &mut c.dice, inj).unwrap();
        assert_eq!((c.pos.turn[0].leader_state, c.pos.turn[0].rerolls), (LeaderState::None, 1));
        assert_eq!((c.pos.turn[1].leader_state, c.pos.turn[1].rerolls), (LeaderState::Available, 2));
        let mut c = ctx(&[], 8);
        c.pos.g.leaders = [1 << P, 0];
        c.pos.turn[0].leader_state = LeaderState::Used;
        c.pos.turn[0].rerolls = 2;
        apply(&mut c.pos, &mut c.dice, inj).unwrap();
        assert_eq!((c.pos.turn[0].leader_state, c.pos.turn[0].rerolls), (LeaderState::Used, 2));
    }

    /// `UtilBox::put_player_into_box` (the engine's `put_player_into_box_*` tests): a MISSING
    /// player (a raised Thrall, who has no square yet) goes to the first free row of his team's
    /// missing column, with a new arrival stamp; a player of no boxed state stays where he is.
    #[test]
    fn a_missing_player_goes_to_the_missing_box() {
        use crate::pstate::{MISSING, STANDING};
        let mut c = ctx(&[], 8);
        c.pos.board.set_state(44, PState(MISSING));
        c.pos.board.set_coord(44, Coord::new(MNG_AWAY_X, 0));
        c.pos.board.set_state(45, PState(MISSING));
        let stamps = c.pos.board.arrival_counter();
        put_into_box(&mut c.pos, 45);
        assert_eq!(c.pos.board.coord(45), Coord::new(MNG_AWAY_X, 1));
        assert_eq!(c.pos.board.arrival(45), stamps + 1);
        c.pos.board.set_state(5, PState(MISSING));
        put_into_box(&mut c.pos, 5);
        assert_eq!(c.pos.board.coord(5), Coord::new(MNG_HOME_X, 0));
        c.pos.board.set_state(6, PState(STANDING));
        c.pos.board.set_coord(6, Coord::new(3, 3));
        put_into_box(&mut c.pos, 6);
        assert_eq!(c.pos.board.coord(6), Coord::new(3, 3));
    }

    /// (m37 ledger) Put the Boot In (`canAlwaysAssistFouls`; bb2025 `SkillMechanic
    /// .canAlwaysAssistFoul` is the property): `UtilPlayer.findOffensiveFoulAssists` counts a
    /// team-mate of the fouler next to the fouled player even when an opponent marks him, unless
    /// one of the opponents marking him has a skill that cancels the property; without the skill a
    /// marked team-mate does not assist.
    // Java: ffb-common/src/main/java/com/fumbbl/ffb/skill/bb2025/PutTheBootIn.java
    // Java: ffb-common/src/main/java/com/fumbbl/ffb/util/UtilPlayer.java (findOffensiveFoulAssists)
    #[test]
    fn put_the_boot_in_assists_a_foul_while_marked() {
        use crate::pstate::STANDING;
        const A: Slot = 40;
        // The fouled player P (home) lies at (5,5); the fouler A (away) stands at (6,5); his
        // team-mate 41 stands at (4,5), marked by the home player 5 at (3,5).
        let game = |boot: bool| {
            let mut c = ctx(&[], 9);
            c.pos.board.set_state(P, PState(PRONE));
            c.pos.board.set_coord(A, Coord::new(6, 5));
            c.pos.board.set_state(A, PState(MOVING | BIT_ACTIVE));
            c.pos.acting.slot = A;
            c.pos.board.set_coord(41, Coord::new(4, 5));
            c.pos.board.set_state(41, PState(STANDING));
            c.pos.board.set_coord(5, Coord::new(3, 5));
            c.pos.board.set_state(5, PState(STANDING));
            if boot {
                let mut s = SkillSet::EMPTY;
                s.insert(SkillId::PutTheBootIn);
                c.pos.players[41].set_skills(s);
            }
            c
        };
        let c = game(false);
        assert_eq!(foul_assists(&c.pos, A, P), (0, 0));
        let c = game(true);
        assert!(c.pos.players[41].has_prop(prop::CAN_ALWAYS_ASSIST_FOULS));
        assert_eq!(foul_assists(&c.pos, A, P), (1, 0));
        assert_eq!(net_foul_assists(&c.pos, A, P), 1);
        // Unmarked, he assists with or without it.
        for boot in [false, true] {
            let mut c = game(boot);
            c.pos.board.set_state(5, PState(PRONE));
            assert_eq!(foul_assists(&c.pos, A, P), (1, 0), "boot {boot}");
        }
        // A marking opponent whose skill cancels the property.
        let cancel = SkillId::ALL.iter().copied().find(|s| crate::props::skill_props(*s).has(prop::CANCELS_CAN_ALWAYS_ASSIST_FOULS));
        if let Some(cancel) = cancel {
            let mut c = game(true);
            let mut s = SkillSet::EMPTY;
            s.insert(cancel);
            c.pos.players[5].set_skills(s);
            assert_eq!(foul_assists(&c.pos, A, P), (0, 0), "{cancel:?}");
        }
    }
}
