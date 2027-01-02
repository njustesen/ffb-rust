//! The report records (F17.1, `docs/fast/F17_SCOPE.md` "F17.1 design").
//!
//! One compact `Copy` record per report the existing engine adds to `Game::report_list`. Each
//! record carries the report's fields as slots, small numbers, flags and modifier sets as bits;
//! `ffb-fast-bridge` `reports.rs` rebuilds the engine's own report type from it (player ids,
//! enum names, modifier names, text), so nothing here is a string.
//!
//! A step makes a record through its dice (`Dice::report`), only when the dice record
//! (`Dice::RECORDS`): `if D::RECORDS { ctx.dice.report(Rep::..) }`. With the search's dice the
//! branch is a constant false and the record is never built.
//!
//! A report whose engine form holds a list is made of item records followed by the record
//! that closes it (the bridge folds them): [`Rep::TurnEndKo`] items, then [`Rep::TurnEnd`].
//!
//! Data a report needs that the position does not keep from one apply to a later one is
//! carried by the recorder (its "carry", outside `Position`, not hashed): a step only writes
//! to it, through `Dice::report` (which returns nothing), and the recorder joins it to the
//! record that needs it. No step can read it (`docs/fast/state_gaps.tsv`, the carried data).
//!
//! Each variant names the engine report (its `ReportId` name) and the engine file that adds it.

use crate::board::Slot;
use crate::enums::PlayerAction;

/// Which `ReportSkillRoll` a [`Rep::Roll`] is (the engine report class and its `ReportId`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum RollId {
    /// `ReportGoForItRoll`, `goForItRoll`.
    GoForIt,
    /// `ReportDodgeRoll`, `dodgeRoll`.
    Dodge,
    /// `ReportPickupRoll`, `pickUpRoll`.
    PickUp,
    /// `ReportPassRoll`, `passRoll`: the report's other fields ride in the modifier word
    /// ([`pass_mod`]).
    Pass,
    /// `ReportCatchRoll`, `catchRoll` ([`catch_mod`]).
    Catch,
    /// `ReportInterceptionRoll`, `interceptionRoll` ([`intercept_mod`]).
    Interception,
    /// `ReportDauntlessRoll`, `dauntlessRoll`: the word holds the report's strength and target
    /// ([`dauntless_mod`]), no modifiers.
    Dauntless,
    /// `ReportFoulAppearanceRoll`, `foulAppearanceRoll`: the word holds the target of the
    /// multiple block's roll ([`dauntless_mod::TARGET_SHIFT`], slot + 1, 0 none), no modifiers.
    FoulAppearance,
    /// `ReportThrowTeamMateRoll`, `throwTeamMateRoll`: the player is the thrower; the report's
    /// other fields ride in the modifier word ([`ttm_mod`]).
    ThrowTeamMate,
    /// `ReportRightStuffRoll`, `rightStuffRoll`: the player is the thrown one ([`right_stuff_mod`]).
    RightStuff,
    /// `ReportJumpRoll`, `leapRoll` ([`jump_mod`]).
    Jump,
}

/// The modifier bits of a [`Rep::Roll`] of [`RollId::Jump`] (`JumpModifierSelectionService`
/// bb2025: the tackle zones and Prehensile Tails counted, Very Long Legs, Leap, Diving Tackle).
pub mod jump_mod {
    pub const VERY_LONG_LEGS: u64 = 1 << 0;
    pub const LEAP: u64 = 1 << 1;
    pub const DIVING_TACKLE: u64 = 1 << 2;
    pub const TZ_SHIFT: u32 = 8;
    pub const TZ_MASK: u64 = 0xf << TZ_SHIFT;
    pub const PT_SHIFT: u32 = 12;
    pub const PT_MASK: u64 = 0xf << PT_SHIFT;
}

/// The modifier bits of a [`Rep::Roll`] of [`RollId::ThrowTeamMate`] (`PassModifierFactory` with
/// the team-mate throw flag, BB2025: Very Sunny, the tackle zones and Disturbing Presences
/// counted, Strong Arm), and above them the report's other fields: the thrown player (slot + 1),
/// the passing distance (0 Quick Pass, 1 Short Pass), the result ([`pass_mod::result`]), the kick.
pub mod ttm_mod {
    pub const VERY_SUNNY: u64 = 1 << 0;
    pub const STRONG_ARM: u64 = 1 << 1;
    pub const TZ_SHIFT: u32 = 8;
    pub const TZ_MASK: u64 = 0xf << TZ_SHIFT;
    pub const DP_SHIFT: u32 = 12;
    pub const DP_MASK: u64 = 0xf << DP_SHIFT;
    /// The bits that are not modifiers.
    pub const FIELDS: u64 = !0 << 32;
    pub const THROWN_SHIFT: u32 = 32;
    pub const THROWN_MASK: u64 = 0xff << THROWN_SHIFT;
    pub const SHORT_PASS: u64 = 1 << 40;
    pub const RESULT_SHIFT: u32 = 41;
    pub const RESULT_MASK: u64 = 0x7 << RESULT_SHIFT;
    pub const KICKED: u64 = 1 << 44;
}

/// The modifier bits of a [`Rep::Roll`] of [`RollId::RightStuff`] (bb2025
/// `RightStuffModifierCollection`): "Subpar Throw", "Fumbled Throw", the tackle zones counted.
pub mod right_stuff_mod {
    pub const SUBPAR: u64 = 1 << 0;
    pub const FUMBLED: u64 = 1 << 1;
    pub const TZ_SHIFT: u32 = 8;
    pub const TZ_MASK: u64 = 0xf << TZ_SHIFT;
}

/// The report fields a [`Rep::Roll`] of [`RollId::Dauntless`] / [`RollId::FoulAppearance`]
/// carries in its word: the strength (Dauntless only, low byte) and the target (slot + 1, 0 for
/// none).
pub mod dauntless_mod {
    pub const STRENGTH_MASK: u64 = 0xff;
    pub const TARGET_SHIFT: u32 = 8;
    pub const TARGET_MASK: u64 = 0xff << TARGET_SHIFT;

    pub const fn of(strength: i32, target: crate::board::Slot) -> u64 {
        let t = if target == crate::board::NO_SLOT { 0 } else { target as u64 + 1 };
        (strength as u8) as u64 | t << TARGET_SHIFT
    }
}

/// The modifier bits of a [`Rep::Roll`] of [`RollId::Interception`] (`InterceptionModifierFactory`
/// for BB2025: Pouring Rain, "Accurate Pass", "Inaccurate Pass", the tackle zones and Disturbing
/// Presences counted, the skill modifiers Extra Arms, Very Long Legs and the Nerves of Steel
/// marker); `BOMB` and `EASY` (`ignoreAgility`, the easy interception) are report fields.
pub mod intercept_mod {
    pub const RAIN: u64 = 1 << 0;
    pub const ACCURATE_PASS: u64 = 1 << 1;
    pub const INACCURATE_PASS: u64 = 1 << 2;
    pub const EXTRA_ARMS: u64 = 1 << 3;
    pub const VERY_LONG_LEGS: u64 = 1 << 4;
    pub const NERVES_OF_STEEL: u64 = 1 << 5;
    pub const TZ_SHIFT: u32 = 8;
    pub const TZ_MASK: u64 = 0xf << TZ_SHIFT;
    pub const DP_SHIFT: u32 = 12;
    pub const DP_MASK: u64 = 0xf << DP_SHIFT;
    pub const EASY: u64 = 1 << 62;
    pub const BOMB: u64 = 1 << 63;
}

/// The modifier bits of a [`Rep::Roll`] of [`RollId::Pass`] (`PassModifierFactory` for BB2025:
/// Very Sunny, the tackle zones and Disturbing Presences counted, the skill modifiers Accurate,
/// Cannoneer and the Nerves of Steel marker), and above them the report's other fields: the
/// passing distance (`DIST_SHIFT`, the fast distance + 1, 0 for none), the result (`RESULT_SHIFT`,
/// [`pass_mod::result`]), bomb, Hail Mary, the Strong Passing Game ST added (`STAT_SHIFT`, 0 for
/// none).
pub mod pass_mod {
    pub const VERY_SUNNY: u64 = 1 << 0;
    pub const ACCURATE: u64 = 1 << 1;
    pub const CANNONEER: u64 = 1 << 2;
    pub const NERVES_OF_STEEL: u64 = 1 << 3;
    pub const TZ_SHIFT: u32 = 8;
    pub const TZ_MASK: u64 = 0xf << TZ_SHIFT;
    pub const DP_SHIFT: u32 = 12;
    pub const DP_MASK: u64 = 0xf << DP_SHIFT;
    /// The bits that are not modifiers.
    pub const FIELDS: u64 = !0 << 32;
    pub const DIST_SHIFT: u32 = 32;
    pub const DIST_MASK: u64 = 0x7 << DIST_SHIFT;
    pub const RESULT_SHIFT: u32 = 36;
    pub const RESULT_MASK: u64 = 0x7 << RESULT_SHIFT;
    pub const BOMB: u64 = 1 << 40;
    pub const HAIL_MARY: u64 = 1 << 41;
    pub const STAT_SHIFT: u32 = 44;
    pub const STAT_MASK: u64 = 0xf << STAT_SHIFT;
    /// `PassResult` codes of `RESULT_SHIFT`.
    pub mod result {
        pub const ACCURATE: u64 = 1;
        pub const INACCURATE: u64 = 2;
        pub const FUMBLE: u64 = 3;
        pub const SAVED_FUMBLE: u64 = 4;
        pub const WILDLY_INACCURATE: u64 = 5;
    }
}

/// The modifier bits of a [`Rep::Roll`] of [`RollId::Catch`] (`CatchModifierFactory` for BB2025:
/// Pouring Rain, "Inaccurate Pass or Scatter", "Blast It!", the tackle zones and Disturbing
/// Presences counted, the skill modifiers Extra Arms, Diving Catch and the Nerves of Steel
/// marker); `BOMB` is the report's `bomb`, not a modifier.
pub mod catch_mod {
    pub const RAIN: u64 = 1 << 0;
    pub const INACCURATE: u64 = 1 << 1;
    pub const BLAST_IT: u64 = 1 << 2;
    pub const EXTRA_ARMS: u64 = 1 << 3;
    pub const DIVING_CATCH: u64 = 1 << 4;
    pub const NERVES_OF_STEEL: u64 = 1 << 5;
    pub const TZ_SHIFT: u32 = 8;
    pub const TZ_MASK: u64 = 0xf << TZ_SHIFT;
    pub const DP_SHIFT: u32 = 12;
    pub const DP_MASK: u64 = 0xf << DP_SHIFT;
    pub const BOMB: u64 = 1 << 63;
}

/// The modifier bits of a [`Rep::Roll`] of [`RollId::GoForIt`]
/// (`GoForItModifierFactory` for BB2025: Blizzard, Moles under the Pitch, Drunkard).
pub mod gfi_mod {
    pub const BLIZZARD: u64 = 1 << 0;
    pub const MOLES: u64 = 1 << 1;
    pub const DRUNKARD: u64 = 1 << 2;
}

/// The modifier bits of a [`Rep::Roll`] of [`RollId::Dodge`] (bb2025 1121
/// `dodge_modifier_selection_service::modifiers` with no selected skill): the number of tackle
/// zones on the target (`TZ_SHIFT`) and of Prehensile Tails at the source (`PT_SHIFT`), Two
/// Heads, Titchy, the Diving Tackle modifier.
pub mod dodge_mod {
    pub const TWO_HEADS: u64 = 1 << 0;
    pub const TITCHY: u64 = 1 << 1;
    pub const DIVING_TACKLE: u64 = 1 << 2;
    pub const TZ_SHIFT: u32 = 8;
    pub const TZ_MASK: u64 = 0xf << TZ_SHIFT;
    pub const PT_SHIFT: u32 = 12;
    pub const PT_MASK: u64 = 0xf << PT_SHIFT;
}

/// The modifier bits of a [`Rep::Roll`] of [`RollId::PickUp`] (`PickupModifierFactory`):
/// Pouring Rain, the number of tackle zones (`TZ_SHIFT`, 0 for none), Extra Arms, the Big Hand
/// marker; `SECURE` is the report's `secureTheBallUsed`, not a modifier.
pub mod pickup_mod {
    pub const RAIN: u64 = 1 << 0;
    pub const EXTRA_ARMS: u64 = 1 << 1;
    pub const BIG_HAND: u64 = 1 << 2;
    pub const TZ_SHIFT: u32 = 8;
    pub const TZ_MASK: u64 = 0xf << TZ_SHIFT;
    pub const SECURE: u64 = 1 << 63;
}

/// The injury type of a [`Rep::InjuryRolls`] (`InjuryType.getName()`, the report's
/// `injuryType`; the bridge names them).
pub mod ity {
    pub const BLOCK: u8 = 1;
    pub const DROP_GFI: u8 = 2;
    pub const DROP_DODGE: u8 = 3;
    pub const DROP_DODGE_FOR_SPP: u8 = 4;
    pub const DROP_LEAP: u8 = 5;
    pub const FOUL: u8 = 6;
    pub const FOUL_WITH_CHAINSAW: u8 = 7;
    pub const FOUL_FOR_SPP: u8 = 8;
    pub const CROWD_PUSH: u8 = 9;
    pub const CROWD_PUSH_FOR_SPP: u8 = 10;
    pub const TTM_LANDING: u8 = 11;
    pub const TTM_HIT_PLAYER: u8 = 12;
    pub const KEG_HIT: u8 = 13;
    pub const TRAP_DOOR_FALL: u8 = 14;
    pub const TRAP_DOOR_FALL_FOR_SPP: u8 = 15;
    pub const FIREBALL: u8 = 16;
    pub const BOMB: u8 = 17;
    pub const BOMB_FOR_SPP: u8 = 18;
    pub const QUICK_BITE: u8 = 19;
    pub const PROJECTILE_VOMIT: u8 = 20;
    pub const BREATHE_FIRE: u8 = 21;
    pub const BREATHE_FIRE_FOR_SPP: u8 = 22;
    pub const STAB: u8 = 23;
    pub const STAB_FOR_SPP: u8 = 24;
    pub const THROW_A_ROCK: u8 = 25;
    pub const BLOCK_PRONE: u8 = 26;
    pub const BLOCK_STUNNED: u8 = 27;
    pub const SABOTAGED: u8 = 28;
    pub const SABOTEUR: u8 = 29;
    pub const EAT_PLAYER: u8 = 30;
    pub const KTM_FUMBLE_APO_KO: u8 = 31;
    pub const CHAINSAW: u8 = 32;
    pub const CHAINSAW_FOR_SPP: u8 = 33;
    pub const BALL_AND_CHAIN: u8 = 34;
    pub const BLOCK_PRONE_FOR_SPP: u8 = 35;
    pub const BLOCK_STUNNED_FOR_SPP: u8 = 36;
    pub const TTM_HIT_PLAYER_FOR_SPP: u8 = 37;
    pub const BITTEN: u8 = 38;
    pub const STARTED_BLASTIN: u8 = 39;
}

/// The armour and injury modifier codes of a [`Rep::InjuryRolls`] (the names the engine's
/// injury context lists; the bridge names them). A list holds up to eight codes in the order the
/// engine added them ([`mods_add`]).
pub mod imod {
    pub const CHAINSAW: u8 = 1;
    pub const CLAWS: u8 = 2;
    pub const MIGHTY_BLOW: u8 = 3;
    pub const IRON_HARD_SKIN: u8 = 4;
    pub const STUNTY: u8 = 5;
    pub const THICK_SKULL: u8 = 6;
    pub const ARM_BAR: u8 = 7;
    pub const CRUSHING_BLOW: u8 = 8;
    pub const RAM: u8 = 9;
    pub const SLAYER: u8 = 10;
    /// "DwarfenScourge": the armour modifier of Dwarfen Scourge, the injury modifier of both.
    pub const DWARFEN_SCOURGE: u8 = 11;
    pub const DWARVEN_SCOURGE: u8 = 12;
    pub const BRUTAL_BLOCK: u8 = 13;
    /// The Foul +1 of the options (`ARMOR_FOUL`).
    pub const FOUL: u8 = 14;
    pub const DIRTY_PLAYER: u8 = 15;
    pub const A_SNEAKY_PAIR: u8 = 16;
    /// The FIREBALL special effect (armour or injury).
    pub const FIREBALL: u8 = 17;
    pub const TOXIN_CONNOISSEUR: u8 = 18;
    /// Lethal Flight's 1 (`InjuryTypeTTMHitPlayerForSpp`, armour or injury).
    pub const LETHAL_FLIGHT: u8 = 19;
    /// "N Offensive Assist(s)": `OFFENSIVE_ASSISTS + n`, n 1..=7.
    pub const OFFENSIVE_ASSISTS: u8 = 20;
    /// "N Defensive Assist(s)": `DEFENSIVE_ASSISTS + n`, n 1..=5.
    pub const DEFENSIVE_ASSISTS: u8 = 30;
}

/// `list` with `code` appended (the engine's modifier set: a code already listed is not added
/// again); at most eight codes, the first in the low byte.
pub const fn mods_add(list: u64, code: u8) -> u64 {
    let mut i = 0;
    while i < 8 {
        let c = (list >> (8 * i)) as u8;
        if c == code {
            return list;
        }
        if c == 0 {
            return list | (code as u64) << (8 * i);
        }
        i += 1;
    }
    list
}

/// The casualty modifier bits of a [`Rep::InjuryRolls`] (`CasualtyModifierFactory`): Decay,
/// and the niggling injuries' count above it.
pub mod cmod {
    pub const DECAY: u8 = 1;
    pub const NIGGLING_SHIFT: u32 = 1;
    /// A zapped player: BADLY HURT whatever the dice, no modifier added.
    pub const ZAPPED: u8 = 0x80;
}

/// The stats of a defender whose serious injury could reduce them (bb2025 `can_be_reduced`, the
/// bits of a [`Rep::InjuryRolls`]): MA, ST, AG, PA, AV.
pub mod reducible {
    pub const MA: u8 = 1;
    pub const ST: u8 = 2;
    pub const AG: u8 = 4;
    pub const PA: u8 = 8;
    pub const AV: u8 = 16;
}

/// `PlayerAction::action_type` (`ffb-model/src/enums/player.rs`): the action's type number, 0
/// for the actions without one.
pub const fn action_type(a: PlayerAction) -> u8 {
    use PlayerAction as A;
    match a {
        A::Move => 1,
        A::Block => 2,
        A::Blitz | A::BlitzMove | A::BlitzSelect | A::StandUpBlitz => 3,
        A::HandOver | A::HandOverMove => 5,
        A::Pass | A::PassMove | A::HailMaryPass | A::DumpOff | A::ThrowBomb | A::HailMaryBomb => 7,
        A::Foul | A::FoulMove => 9,
        A::StandUp => 11,
        A::ThrowTeamMate | A::ThrowTeamMateMove => 12,
        A::RemoveConfusion => 14,
        A::Gaze | A::GazeSelect | A::GazeMove => 15,
        A::MultipleBlock => 16,
        A::Swoop => 30,
        A::KickTeamMateMove | A::KickTeamMate => 31,
        A::SquigRage => 58,
        _ => 0,
    }
}

/// `PlayerAction::force_log`: the two Putrid Regurgitation block actions.
pub const fn force_log(a: PlayerAction) -> bool {
    matches!(a, PlayerAction::PutridRegurgitationBlitz | PlayerAction::PutridRegurgitationBlock)
}

/// The re-roll source of a [`Rep::ReRoll`] (the report's `reRollSource`, a `ReRollSource` name;
/// the bridge names them): the fixed ones, and a skill's ([`rr_src::skill`], named by the
/// skill's bb2025 name).
pub mod rr_src {
    pub const LONER: u16 = 1;
    pub const PRO: u16 = 2;
    /// "Team ReRoll".
    pub const TEAM_RE_ROLL: u16 = 3;
    pub const LEADER: u16 = 4;
    /// "Brilliant Coaching ReRoll".
    pub const BRILLIANT_COACHING: u16 = 5;
    pub const PUMP_UP_THE_CROWD: u16 = 6;
    pub const STAR_OF_THE_SHOW: u16 = 7;
    /// "Blind Rage" (the Dauntless re-roll's literal source).
    pub const BLIND_RAGE: u16 = 8;
    /// A skill's source: this bit and the skill id in the low byte.
    pub const SKILL: u16 = 0x100;

    pub const fn skill(s: crate::enums::SkillId) -> u16 {
        SKILL | s as u16
    }
}

/// The `SkillUse` of a [`Rep::SkillUse`]: the engine's `SkillUse` discriminant + 1 (the bridge
/// names them; a test there checks the numbers), 0 for none (`skillUse` null).
pub mod su {
    pub const NONE: u8 = 0;
    pub const WOULD_NOT_HELP: u8 = 1;
    pub const NO_TEAM_MATE_IN_RANGE: u8 = 2;
    pub const STOP_OPPONENT: u8 = 3;
    pub const PUSH_BACK_OPPONENT: u8 = 4;
    pub const BRING_DOWN_OPPONENT: u8 = 5;
    pub const AVOID_PUSH: u8 = 6;
    pub const CANCEL_FEND: u8 = 7;
    pub const CANCEL_STAND_FIRM: u8 = 8;
    pub const STAY_AWAY_FROM_OPPONENT: u8 = 9;
    pub const CATCH_BALL: u8 = 10;
    pub const STEAL_BALL: u8 = 11;
    pub const CANCEL_STRIP_BALL: u8 = 12;
    pub const HALVE_KICKOFF_SCATTER: u8 = 13;
    pub const CANCEL_DODGE: u8 = 14;
    pub const CANCEL_WATCH_OUT: u8 = 15;
    pub const AVOID_FALLING: u8 = 16;
    pub const CANCEL_TACKLE: u8 = 17;
    pub const INCREASE_STRENGTH_BY_1: u8 = 18;
    pub const CANCEL_DIVING_CATCH: u8 = 19;
    pub const PLACE_BALL: u8 = 20;
    pub const RE_ROLL_SINGLE_ARMOUR_DIE: u8 = 21;
    pub const ADD_ARMOUR_MODIFIER: u8 = 22;
    pub const INCREASE_CHAINSAW_DAMAGE: u8 = 23;
    pub const ADD_INJURY_MODIFIER: u8 = 24;
    pub const RE_ROLL_INJURY: u8 = 25;
    pub const RE_ROLL_ARMOUR: u8 = 26;
    pub const FUMBLED_PLAYER_LANDS_SAFELY: u8 = 27;
    pub const GAIN_FRENZY_FOR_BLITZ: u8 = 28;
    pub const GAIN_GAZE: u8 = 29;
    pub const GAIN_HAIL_MARY: u8 = 30;
    pub const TREACHEROUS: u8 = 31;
    pub const RUSH_ADDITIONAL_SQUARE_ONCE: u8 = 32;
    pub const ADD_STRENGTH_TO_ROLL: u8 = 33;
    pub const GAIN_GRANTED_SKILL: u8 = 34;
    pub const IGNORE_SENT_OFF: u8 = 35;
    pub const MOVE_OPEN_TEAM_MATE: u8 = 36;
    pub const MOVE_SQUARE: u8 = 37;
    pub const ADD_BLOCK_DIE: u8 = 38;
    pub const PERFORM_SECOND_CHAINSAW_ATTACK: u8 = 39;
    pub const PERFORM_SECOND_TWO_BLOCKS: u8 = 40;
    pub const FORCE_BOMB_EXPLOSION: u8 = 41;
    pub const RE_ROLL_DIRECTION: u8 = 42;
    pub const GRANT_CATCH_BONUS: u8 = 43;
    pub const RE_ROLL_CATCH: u8 = 44;
    pub const LOOK_INTO_MY_EYES: u8 = 45;
    pub const MAKE_OPPONENT_MISS_TURN: u8 = 46;
    pub const LASH_OUT_AGAINST_OPPONENT: u8 = 47;
    pub const EASY_INTERCEPT: u8 = 48;
    pub const PERFORM_ADDITIONAL_ATTACK: u8 = 49;
    pub const CANCEL_WRESTLE: u8 = 50;
    pub const REMOVE_TACKLEZONE: u8 = 51;
    pub const GET_BALL_ON_GROUND: u8 = 52;
    pub const PASS_DODGE_WITHOUT_MODIFIERS: u8 = 53;
    pub const PASS_JUMP_WITHOUT_MODIFIERS: u8 = 54;
    pub const PASS_RUSH_WITHOUT_MODIFIERS: u8 = 55;
    pub const QUICK_BITE: u8 = 56;
    pub const STEADY_FOOTING: u8 = 57;
    pub const NO_TACKLEZONE: u8 = 58;
    pub const FORCE_FOLLOW_UP: u8 = 59;
    pub const EYE_GOUGED: u8 = 60;
    pub const DISTRACT_OPPONENT: u8 = 61;
    pub const BULLSEYE: u8 = 62;
    pub const SAVED_FUMBLE_BALL: u8 = 63;
    pub const SAVED_FUMBLE_BOMB: u8 = 64;
    pub const GAIN_CLAWS_FOR_BLITZ: u8 = 65;
    pub const RE_ROLL_PUNT_DIRECTION: u8 = 66;
    pub const RE_ROLL_PUNT_DISTANCE: u8 = 67;
    pub const AVOID_DODGING: u8 = 68;
    pub const GRANT_SKILL_TO_TEAM_MATE: u8 = 69;
    pub const ILL_CARRY_YOU: u8 = 70;
    pub const ADD_DODGE_MODIFIER: u8 = 71;
    pub const REDUCE_TTM_SCATTER: u8 = 72;
    pub const ADD_AGILITY_MODIFIER: u8 = 73;
    /// The number of codes (the last + 1).
    pub const COUNT: u8 = 74;
}

/// One report.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Rep {
    /// `ReportConfusionRoll` (`confusionRoll`): the negative trait's roll (Bone Head, Really
    /// Stupid, Take Root, Unchannelled Fury, Animal Savagery): the player, success, the roll, the
    /// minimum roll, whether it is the re-roll, the skill.
    ConfusionRoll { slot: Slot, ok: bool, roll: i8, minimum: i8, re_rolled: bool, skill: crate::enums::SkillId },
    /// `ReportSelectBlitzTarget` (`selectBlitzTarget`): bb2025 `StepSelectBlitzTarget`, an
    /// opponent selected.
    SelectBlitzTarget { attacker: Slot, defender: Slot },
    /// `ReportReRoll` (`reRoll`): a re-roll used (`util_server_re_roll.rs`, the Pro step, Blind
    /// Rage): the player, the source ([`rr_src`]), success, the roll.
    ReRoll { slot: Slot, source: u16, ok: bool, roll: i8 },
    /// `ReportMascotUsed` (`mascotUsed`): bb2025 `use_mascot`. The team of the re-roll (0 home,
    /// 1 away), the roll (minimum 4), success, `reRollUsed` (the team re-roll falls back).
    MascotUsed { team: u8, roll: i8, ok: bool, fallback: bool },
    /// `ReportSkillUse` (`skillUse`): the player (`NO_SLOT` for none), the skill, used, the
    /// skill use ([`su`]); `null_skill`: the report's `skill` is null.
    SkillUse { slot: Slot, skill: crate::enums::SkillId, used: bool, use_: u8, null_skill: bool },
    /// `ReportPlayerAction` (`playerAction`): `util_server_steps::change_player_action`.
    PlayerAction { slot: Slot, action: PlayerAction },
    /// A `ReportSkillRoll` (`id` names which): the player, success, the roll, the minimum
    /// roll, whether it is the re-roll, the modifiers as bits of the roll's table.
    Roll { id: RollId, slot: Slot, ok: bool, roll: i8, minimum: i8, re_rolled: bool, mods: u64 },
    /// An item of [`Rep::TurnEnd`]'s `knockoutRecoveryArray` (`KnockoutRecovery::with_roll`):
    /// the player, whether he recovered, the roll, the team's knock-out recovery bonus (the
    /// sum the position holds). `bugmans`: the part of it that is Bugman's XXXXXX, which the
    /// position does not hold apart; the step writes 0 and the recorder fills it from its carry
    /// ([`Rep::KoBonusBugmans`]).
    TurnEndKo { slot: Slot, recovered: bool, roll: i8, bonus: i8, bugmans: i8 },
    /// No report: for the recorder's carry. The team (0 home, 1 away) gained `n` Bugman's
    /// XXXXXX in its knock-out recovery bonus (bought, or with Josef Bugman).
    KoBonusBugmans { team: u8, n: i8 },
    /// An item of [`Rep::TurnEnd`]'s `heatExhaustionArray` (`HeatExhaustion::new(player, 0)`).
    TurnEndHeat { slot: Slot },
    /// `ReportTurnEnd` (`turnEnd`), closing its items: bb2025 `StepEndTurn::
    /// recover_knockouts_and_fainting` at every turn end. The scorer (`NO_SLOT` for none), the
    /// fainting count (`heatRoll`), the number of zapped players given back (their whole
    /// players are the report's `unzapArray`; not rebuilt).
    TurnEnd { scorer: Slot, fainting: i8, unzapped: u8 },
    /// `ReportBlock`: the defender of a roll pass that rolls.
    Block { defender: Slot },
    /// `ReportBlockRoll` (`showBlockRollDialog`): whether the home team chooses, the dice
    /// (`steps::pack_dice`), their number.
    BlockRoll { home_chooses: bool, dice: i16, n: i8 },
    /// `ReportBlockReRoll`: the acting player, the dice drawn, their number, the step's source
    /// (`block_roll::src`).
    BlockReRoll { slot: Slot, dice: i16, n: i8, source: i8 },
    /// The dice of the next `BlockChoice` (BlockRoll publishes them; BlockChoice does not hold
    /// them): an item record, joined to that report. The recorder carries it to the choice,
    /// which may run in a later apply, and puts it right before it.
    BlockChoiceDice { dice: i16 },
    /// `ReportBlockChoice`: the step's report word and result, the defender.
    BlockChoice { nr: i8, dice_index: i8, result: i8, defender: Slot, suppress: bool, show_name: bool, id: i8 },
    /// One injury context as `handle_injury` made it (`InjuryContext`), an item the recorder
    /// keeps (its carry, `injuryContexts`) and joins to each [`Rep::Injury`] of it: the
    /// defender and the apothecary mode (the result's key), the fast core's kind of the result
    /// (checked against the report's), the type ([`ity`]), `alt` (0: the context; 1 / 2: the
    /// modified context of an ARMOUR / INJURY modification, `modified_injury_context`, which
    /// follows its context), the armour dice (`d1 << 4 | d2`, 0 = not rolled) and modifiers
    /// ([`imod`] list), the injury dice and modifiers, the casualty dice (`cas_d16` 0 = not
    /// rolled) and modifiers ([`cmod`]), the defender's reducible stats ([`reducible`]).
    InjuryRolls {
        defender: Slot,
        mode: crate::enums::ApothecaryMode,
        kind: u8,
        ty: u8,
        alt: u8,
        armour: u8,
        armour_mods: u64,
        injury: u8,
        injury_mods: u64,
        cas_d16: i8,
        cas_d6: i8,
        cas_mods: u8,
        reducible: u8,
    },
    /// `ReportInjury`: an `InjuryResult::report` of the engine (bb2025 `StateMechanic::
    /// report_injury`), on the result as the step holds it. `pre_regen`: the result is before
    /// its regeneration; `reset`: `set_already_reported(false)` follows. The recorder decides
    /// (its carry holds `alreadyReported` and the modified context) whether a report is made and
    /// with which `skipInjuryParts` (`skip`: the step writes 0, the recorder the part + 1), and
    /// puts the context's [`Rep::InjuryRolls`] right before it.
    Injury { injury: crate::injury::Injury, pre_regen: bool, reset: bool, skip: u8 },
    /// No report: for the recorder's carry. `swap_to_alternate_context` of the result of this
    /// defender and mode (`use`), or its modified context dropped (`!use`).
    InjuryAlternate { defender: Slot, mode: crate::enums::ApothecaryMode, used: bool },
    /// `ReportScatterBall` (`scatterBall`): the scatter rolls (1 to 8, their directions
    /// `Direction::for_roll`), their number, `gustOfWind`. `carried`: the rolls are the
    /// recorder's (the [`Rep::ScatterRoll`] items since the last carried report; the step
    /// writes none), as `StepMissedPass` reports its `rollList`, which `Position` does not hold
    /// across the Blast It dialog.
    ScatterBall { rolls: [i8; 3], n: u8, gust: bool, carried: bool },
    /// No report: for the recorder's carry (`missedPassRolls`). A roll `StepMissedPass` added to
    /// its `rollList`.
    ScatterRoll { roll: i8 },
    /// `ReportHandOver` (`handOver`): bb2025 `StepHandOver`, a catcher next to the thrower.
    HandOver { catcher: Slot },
    /// `ReportThrowIn` (`throwIn`): bb2025 `StepCatchScatterThrowIn::throw_in_ball`. The
    /// direction (its `Direction::for_roll` number, 1 to 8), the direction roll, the two
    /// distance dice.
    ThrowIn { direction: i8, roll: i8, d1: i8, d2: i8 },
    /// `ReportApothecaryRoll` (`apothecaryRoll`): bb2025 `StepApothecary` (the apothecary not
    /// used, or used on a casualty) and `StepApothecaryMultiple` (used on a casualty). `d16` 0:
    /// no roll (casualty roll, state, injuries null, no modifiers). Else the new casualty dice,
    /// the casualty modifiers ([`cmod`], the player's: the first result's context lists the same)
    /// and the player's reducible stats ([`reducible`]): the bridge interprets the new result as
    /// it does an injury's casualty roll.
    ApothecaryRoll { slot: Slot, d16: i8, d6: i8, cas_mods: u8, reducible: u8 },
    /// `ReportApothecaryChoice` (`apothecaryChoice`): the apothecary healed the player without a
    /// choice (a knock-out STUNNED or a RESERVE): the player, his new state's base.
    ApothecaryChoice { slot: Slot, state: u32 },
    /// `ReportRegenerationRoll` (`regenerationRoll`): `handle_regeneration_with_state` (minimum
    /// 4): the player, success, the roll, whether it is a re-roll.
    RegenerationRoll { slot: Slot, ok: bool, roll: i8, re_rolled: bool },
    /// `ReportPushback` (`pushback`): bb2025 `StepPushback` after its hooks, when the starting
    /// square is gone (a Stand Firm, a rooted or chomped player, a side step, a Grab, a push into
    /// the crowd): the pushed player, the mode ([`pushback_mode`]).
    Pushback { defender: Slot, mode: u8 },
    /// `ReportStandUpRoll(player, successful, roll, modifier, reRolled)`.
    StandUpRoll { slot: Slot, ok: bool, roll: i8, modifier: i8, re_rolled: bool },
    /// `ReportJumpUpRoll(player, successful, roll, minimum, reRollUsed, ["Jump Up"])` (the bb2025
    /// collection's one modifier).
    JumpUpRoll { slot: Slot, ok: bool, roll: i8, minimum: i8, re_rolled: bool },
    /// `ReportBloodLustRoll(player, successful, roll, minimum, reRolled, [])`.
    BloodLustRoll { slot: Slot, ok: bool, roll: i8, minimum: i8, re_rolled: bool },
    /// `ReportGettingEvenRoll(player, successful, roll, 4, rerolled, keyword)`: the keyword as
    /// `state::keyword`.
    GettingEvenRoll { slot: Slot, ok: bool, roll: i8, re_rolled: bool, keyword: u8 },
    /// `ReportTentaclesShadowingRoll(Tentacles or Shadowing, defender, roll, successful,
    /// minimum, reRolled)`.
    TentaclesShadowingRoll { tentacles: bool, defender: Slot, roll: i8, ok: bool, minimum: i8, re_rolled: bool },
    /// `ReportAnimalSavagery(player, target)`: the lash-out target, `NO_SLOT` when there is
    /// none (the action is cancelled).
    AnimalSavagery { slot: Slot, target: Slot },
    /// `ReportFoul(defender)`: mixed `StepFoul`, before the foul's injury.
    Foul { defender: Slot },
    /// `ReportReferee(foulingPlayerBanned, underScrutiny)`: the bb2025 referee hook
    /// (`sneaky_git_behaviour.rs` `referee`), before the Biased Referees roll.
    Referee { banned: bool, under_scrutiny: bool },
    /// `ReportArgueTheCallRoll(player, successful, coachBanned, roll, staysOnPitch,
    /// friendsWithRef, biasedRefs)`: bb2025 `StepBribes` (`staysOnPitch` true) and `StepEndTurn`'s
    /// secret-weapon argue (false), one per roll.
    ArgueTheCall { slot: Slot, ok: bool, coach_banned: bool, roll: i8, stays_on_pitch: bool, friends: bool, biased_refs: i8 },
    /// `ReportBriberyAndCorruptionReRoll(team, "ADDED" | "USED")`: the team (0 home, 1 away),
    /// `used` (else added: bb2025 `grant_special_rule_inducements`).
    BriberyReRoll { team: u8, used: bool },
    /// An item of [`Rep::SecretWeaponBan`]: `reportBan.add(player, roll, banned)`.
    SecretWeaponBanItem { slot: Slot, roll: i8, banned: bool },
    /// `ReportSecretWeaponBan`, closing its items (bb2025 `StepEndTurn::
    /// report_secret_weapons_used`; made only with at least one item).
    SecretWeaponBan,
    /// `ReportKickoffResult(result, roll)`: bb2025 `StepKickoffResultRoll`. The result as
    /// `steps::kickoff::result`; the two dice (0, 0: the result was not rolled from two dice, the
    /// roll is empty).
    KickoffResult { result: i8, d1: i8, d2: i8 },
    /// `ReportKickoffScatter(ballCoordinateEnd, direction, rollScatterDirection, distance)`: the
    /// end square of the whole flight (it may lie off the pitch), the direction roll (1 to 8), the
    /// distance rolled.
    KickoffScatter { end_x: i8, end_y: i8, roll: i8, distance: i8 },
    /// `ReportStartHalf(half)`: bb2025 `StateMechanic::start_half`.
    StartHalf { half: i8 },
    /// `ReportCoinThrow(coinThrowHeads, coach, coinChoiceHeads)`: the coach is the one of the
    /// team that plays (`home_playing`: 0 home, 1 away), roster data (`coachName` of
    /// MODEL_VIEW_NEEDS).
    CoinThrow { heads: bool, team: u8, called_heads: bool },
    /// `ReportReceiveChoice(team, receiveChoice)`: the team (0 home, 1 away).
    ReceiveChoice { team: u8, receive: bool },
    /// `ReportWeather(weather, roll)`: `StepWeather` and the Weather Change kick-off result; the
    /// weather is the dice's (`Weather::for_roll` of their sum).
    Weather { d1: i8, d2: i8 },
    /// bb2025 `ReportCheeringFans(winners, rollHome, rollAway, rerolled)`: the teams as bits
    /// (1 home, 2 away).
    CheeringFans { roll_home: i8, roll_away: i8, winners: u8, rerolled: u8 },
    /// `ReportKickoffExtraReRoll(rollHome, rollAway, team)`: Brilliant Coaching; the team of the
    /// higher total (0 home, 1 away, 2 none on a tie).
    ExtraReRoll { roll_home: i8, roll_away: i8, team: u8 },
    /// `ReportBrilliantCoachingReRollsLost(team, amount)`: bb2025 `StepEndTurn::
    /// remove_rerolls_lasting_for_drive`.
    BrilliantCoachingLost { team: u8, amount: i8 },
    /// `ReportBlitzRoll(team, amount, roll)` of a Charge.
    BlitzRoll { team: u8, roll: i8, amount: i8 },
    /// `ReportQuickSnapRoll(team, roll, amount)`.
    QuickSnapRoll { team: u8, roll: i8, amount: i8 },
    /// `ReportSolidDefenceRoll(team, roll, amount)`.
    SolidDefenceRoll { team: u8, roll: i8, amount: i8 },
    /// bb2025 `ReportKickoffDodgySnack(rollHome, rollAway, players)`: the players picked, home
    /// first (`NO_SLOT` for none).
    KickoffDodgySnack { roll_home: i8, roll_away: i8, players: [Slot; 2] },
    /// bb2025 `ReportDodgySnackRoll(roll, player)`.
    DodgySnackRoll { slot: Slot, roll: i8 },
    /// `ReportKickoffTimeout(turnNumber, turnModifier)`: the kicking team's turn before the change.
    KickoffTimeout { turn: i8, modifier: i8 },
    /// An item of [`Rep::KickoffPitchInvasion`]: a stunned player, in the order picked.
    PitchInvasionPlayer { slot: Slot },
    /// `ReportKickoffPitchInvasion(rollHome, rollAway, amount, players)`, closing its items.
    KickoffPitchInvasion { roll_home: i8, roll_away: i8 },
    /// `ReportEvent(message)`: the message by [`event`] code.
    Event { code: u8 },
    /// `ReportScatterPlayer(start, end, directions, rolls, throwScatter)`: bb2025
    /// `StepInitScatterPlayer` (`scatter_player`, `report_throw_scatter`: D8 rolls, each its own
    /// direction) and `StepMoveBallAndChain` (a D6 throw-in direction). The rolls, their
    /// directions (as `Direction::for_roll` numbers, 1 to 8) and their number; `throw_scatter` 0
    /// null, 1 false, 2 true.
    ScatterPlayer { start: crate::geom::Coord, end: crate::geom::Coord, rolls: [i8; 3], dirs: [i8; 3], n: u8, throw_scatter: u8 },
    /// bb2025 `ReportSwoopPlayer(start, end, direction, distance, outOfBounds)`: the direction as
    /// its roll number (`Direction::for_roll`, 1 to 8).
    SwoopPlayer { start: crate::geom::Coord, end: crate::geom::Coord, direction: i8, distance: i8, out: bool },
    /// bb2025 `ReportSwoopDirection(direction, roll, player, outOfBounds)` (`SwoopBehaviour`): the
    /// direction as its roll number (1 to 8), the D6.
    SwoopDirectionRoll { slot: Slot, direction: i8, roll: i8, out: bool },
    /// bb2025 `ReportSteadyFootingRoll(player, successful, roll, 6, reRolled)`.
    SteadyFootingRoll { slot: Slot, ok: bool, roll: i8, re_rolled: bool },
    /// `ReportStallerDetected(player)`: bb2025 `StepInitSelecting`.
    StallerDetected { slot: Slot },
    /// `ReportThrowAtStallingPlayer(player, roll, successful)`: bb2025 `stalling_extension`.
    ThrowAtStallingPlayer { slot: Slot, roll: i8, ok: bool },
    /// bb2025 `ReportSwarmingRoll(team, roll)`: the team (0 home, 1 away), the amount rolled.
    SwarmingRoll { team: u8, roll: i8 },
    /// `ReportBribesRoll(player, successful, roll)`: bb2025 `StepBribes`, `StepEndTurn`.
    BribesRoll { slot: Slot, ok: bool, roll: i8 },
    /// `ReportFumblerooskie(player, used)`.
    Fumblerooskie { slot: Slot, used: bool },
    /// bb2025 `ReportBreatheFire`: `result` the breathe-fire status (1 FAILURE, 2 NO_EFFECT,
    /// 3 PRONE, 4 KNOCK_DOWN), success = KNOCK_DOWN, minimum 3 against a strong opponent else 2.
    BreatheFire { slot: Slot, defender: Slot, roll: i8, re_rolled: bool, strong: bool, result: u8 },
    /// `ReportSpecialEffectRoll(effect, player, roll, successful)`: `effect` the index in
    /// `seqs::special_effect_key::NAMES` + 1; roll 0 when nothing is rolled.
    SpecialEffectRoll { effect: u8, slot: Slot, roll: i8, ok: bool },
    /// bb2025 `ReportPuntDirection(direction, roll, punter, outOfBounds)`: `direction` the roll
    /// number of the direction (`Dir` + 1), 0 for none (a punt that starts out of bounds).
    PuntDirection { slot: Slot, direction: i8, roll: i8, out: bool },
    /// bb2025 `ReportPuntDistance(distance, outOfBounds)`.
    PuntDistance { roll: i8, out: bool },
    /// `ReportPlaceBallDirection(player, direction)`: `dir` the direction roll number from the
    /// ball's square to the chosen one, 0 for none.
    PlaceBallDirection { slot: Slot, dir: i8 },
    /// `ReportHitAndRun(player, direction)`: `dir` the direction roll number ([`dir_code`]).
    HitAndRun { slot: Slot, dir: i8 },
    /// `ReportPickMeUp(player, roll, success)`: `StepPickMeUp`, one per chosen player.
    PickMeUp { slot: Slot, roll: i8, ok: bool },
    /// `ReportKickTeamMateFumble`: bb2025 `StepDispatchScatterPlayer`, a fumbled kick.
    KickTeamMateFumble,
    /// `ReportBombOutOfBounds`: bb2025 `StepInitBomb`, a bomb that lands off the pitch.
    BombOutOfBounds,
    /// A `ReportSkillRoll` without modifiers (`id` names which): the player, success, the roll,
    /// the minimum roll, whether it is the re-roll, and `other` (the defender of the reports that
    /// have one, `NO_SLOT` for none).
    SkillRoll { id: SkillRollId, slot: Slot, ok: bool, roll: i8, minimum: i8, re_rolled: bool, other: Slot },
    /// `ReportPlayerEvent(player, message)`: the message by [`player_event`] code; `skill` (a
    /// `SkillId` as its number, else 0) for the "gains <skill>" messages.
    PlayerEvent { slot: Slot, code: u8, skill: u8 },
    /// `ReportMostValuablePlayers(home ids, away ids)`: bb2025 `StepMvp`, the end of the
    /// awards; each team's MVPs in their order (`NO_SLOT` past the end).
    MostValuablePlayers { home: [Slot; 2], away: [Slot; 2] },
    /// `ReportLeader(team, leaderState)`: `StateMechanic::update_leader_re_rolls_for_team`, a
    /// team (0 home, 1 away) whose Leader re-roll comes (`available`) or goes.
    Leader { team: u8, available: bool },
    /// bb2025 `ReportThrowAtPlayer(target, roll, successful)`: `StepThrowARock`.
    ThrowAtPlayer { slot: Slot, roll: i8, ok: bool },
    /// `ReportRaiseDead(raised, position, nurglesRot)`: `UtilServerInjury::raise_dead`, the
    /// raised player (his slot after the raise). The position name is a model-view need.
    RaiseDead { slot: Slot, nurgles_rot: bool },
    /// `ReportThrownKeg(thrower, target, roll, success, fumble)`: `StepThrowKeg`; the target
    /// `NO_SLOT` for none.
    ThrownKeg { slot: Slot, target: Slot, roll: i8, ok: bool, fumble: bool },
    /// bb2025 `ReportDwarfenWisdomRoll(team, roll, amount)`: `StepDwarfenWisdom`.
    DwarfenWisdomRoll { team: u8, roll: i8, amount: i8 },
    /// `ReportTrapDoor(player, roll, escaped)`: `StepTrapDoor`.
    TrapDoor { slot: Slot, roll: i8, escaped: bool },
    /// `ReportRaidingParty(acting, mover, direction)`: bb2025 `StepRaidingParty`; `dir` the
    /// direction roll number ([`dir_code`]), 0 for none.
    RaidingParty { slot: Slot, other: Slot, dir: i8 },
    /// `ReportThenIStartedBlastin(player, target, roll, success, fumble)`: bb2025
    /// `StepThenIStartedBlastin`; the target `NO_SLOT` for none.
    ThenIStartedBlastin { slot: Slot, target: Slot, roll: i8, ok: bool, fumble: bool },
    /// `ReportIndomitable(player, defender)`: the Dauntless step's Indomitable hook and
    /// `StepDoubleStrength`; the defender `NO_SLOT` for none.
    Indomitable { slot: Slot, defender: Slot },
    /// `ReportFanFactor(roll, dedicatedFans, teamId)`: mixed `StepSpectators`, the home team's then
    /// the away team's; the dedicated fans are the step's payload (the team's, which the position
    /// does not hold).
    FanFactor { team: u8, roll: i8, dedicated: i16 },
    /// `ReportFreePettyCash(teamId, gold)`: mixed `StepPettyCash`, the underdog's petty cash, made
    /// only without INDUCEMENTS_ALWAYS_USE_TREASURY.
    FreePettyCash { team: u8, gold: i32 },
    /// `ReportPrayerAmount(tvHome, tvAway, prayerAmount, homeTeamReceivesPrayers)`: bb2025
    /// `StepPrayers`, the underdog's additional prayers.
    PrayerAmount { tv_home: i32, tv_away: i32, amount: i16, home: bool },
    /// `ReportPrayerRoll(teamName, roll, homeTeam)`: bb2025 `StepPrayer`'s first run (the team's
    /// name is roster data: `teamName` of the bridge's model-view needs).
    PrayerRoll { roll: u8, home: bool },
    /// `ReportPrayerWasted(prayerName, playerId)`: a bb2025 prayer handler without a player to
    /// enhance (`slot` NO_SLOT for none; Intensive Training names the drawn player who has nothing
    /// to learn). `blessing`: roll 8 is Blessing of Nuffle (`pg::BLESSING_OF_NUFFLE`).
    PrayerWasted { roll: u8, blessing: bool, slot: Slot },
    /// (The recorder's carry, `inducementsBought` of the bridge's state gaps; no report) A team's
    /// purchase as bb2025 `generate_report` reads its set: the values of the types that are no
    /// star, mercenary or staff type plus the prayers bought (`other`), the staff, star (-1: not
    /// in the set) and mercenary values.
    InducementsBoughtSet { team: u8, other: i16, staff: i16, stars: i16, mercs: i16 },
    /// `ReportDoubleHiredStarPlayer(name)`: a star both teams hired, removed from the other team
    /// (the name is roster data: `hireName`); one star off both teams' STAR inducement.
    DoubleHiredStarPlayer,
    /// `ReportDoubleHiredStaff(name)`: as [`Rep::DoubleHiredStarPlayer`] for the infamous staff.
    DoubleHiredStaff,
    /// `ReportPrayersAndInducementsBought(teamId, inducements, stars, mercenaries, gold, newTv)`:
    /// bb2025 `StepBuyInducements` (the counts come from the recorder's carry: a step reports
    /// them 0).
    PrayersAndInducementsBought { team: u8, inducements: i16, stars: i16, mercs: i16, gold: i32, new_tv: i32 },
    /// `ReportMasterChefRoll(teamId, [d1, d2, d3], reRollsStolen)`: bb2025 `StepMasterChef`, one
    /// per chef, home's chefs first.
    MasterChefRoll { team: u8, dice: [u8; 3], stolen: i8 },
    /// `ReportRiotousRookies([d1, d2], d1 + d2 + 1, teamId)`: `StepRiotousRookies`, a batch of a
    /// team with a rookie position.
    RiotousRookies { team: u8, d1: u8, d2: u8 },
    /// `ReportPenaltyShootout(rollHome, scoreHome, rollAway, scoreAway, homeTeamWon, round,
    /// winner)`: mixed `StepPenaltyShootout`, each pair of d6, with the penalty scores after it.
    PenaltyShootout { roll_home: u8, roll_away: u8, home: i8, away: i8 },
    /// `ReportWinnings(home, away)`: bb2025 `StepWinnings`, the scores and the attendance (the
    /// two fan factors); `stalled` (bit 0 home, bit 1 away) is the recorder's (`stalledTeams`:
    /// a step reports 0).
    Winnings { score: [i16; 2], attendance: i16, stalled: u8 },
    /// `ReportDedicatedFans(rollHome, modifierHome, rollAway, modifierAway, null, false)`: mixed
    /// `StepDedicatedFans` without a concession; `winner` 0 a draw (no rolls), 1 home, 2 away.
    DedicatedFans { rolls: [u8; 2], winner: u8 },
    /// `ReportKickoffSequenceActivationsCount(amount, available, limit)`: bb2025
    /// `StepApplyKickoffResult::handle_quick_snap`, a player moved.
    KickoffActivationsCount { amount: i8, available: i8, limit: i8 },
    /// `ReportKickoffSequenceActivationsExhausted(limitReached)`: the Quick Snap ends.
    KickoffActivationsExhausted { limit_reached: bool },
    /// `ReportBiasedRef(spotted, roll)`: a Biased Referee's d6 after an unspotted foul
    /// (bb2025 `sneaky_git_behaviour`).
    BiasedRef { spotted: bool, roll: i8 },
    /// `ReportWizardUse(teamId, spell)`: mixed `StepWizard`, a spell cast at a square (`spell`:
    /// `seqs::special_effect_key` + 1).
    WizardUse { team: u8, spell: u8 },
    /// `ReportWeatherMageRoll([d1, d2])`: `StepWeatherMage`.
    WeatherMageRoll { d1: u8, d2: u8 },
    /// `ReportWeatherMageResult(modifier, newWeather, effect, oldWeather)`: the weathers as
    /// `Weather` indices, `effect` `steps::weather_mage::WM_*`.
    WeatherMageResult { modifier: i8, new: u8, effect: u8, old: u8 },
    /// `ReportInducement(teamId, type, value)`: `kind` the type (`state::ity`). Made by
    /// `StateMechanic::start_half` (wandering apothecaries, extra team training), the apothecary
    /// steps and the knock-out reserve (a use: value 1).
    Inducement { team: u8, kind: u8, value: i8 },
    /// `ReportBretonnianPastriesRoll(teamId, playerId, roll, roll >= 2)`:
    /// `knockout_reserve_service::use_inducement` (the injured player's team).
    BretonnianPastriesRoll { slot: Slot, roll: i8 },
    /// `ReportPumpUpTheCrowdReRollsLost(team, amount)`: `remove_rerolls_lasting_for_drive`.
    PumpUpTheCrowdLost { team: u8, amount: i8 },
    /// `ReportShowStarReRollsLost(team, amount)`: `remove_rerolls_lasting_for_drive`.
    ShowStarLost { team: u8, amount: i8 },
    /// `ReportPumpUpTheCrowdReRoll(attacker)`: `handle_pump_up` of `StepApothecary`.
    PumpUpTheCrowdReRoll { attacker: Slot },
    /// `ReportShowStarReRoll(touchdownPlayerId)`: the Star of the Show grant of `StepEndTurn`
    /// (`scorer` `NO_SLOT` when the drive ended without a touchdown).
    ShowStarReRoll { scorer: Slot },
    /// `ReportAllYouCanEatRoll(player, roll >= 4, roll, 4, reRolled)`: `StepAllYouCanEat`.
    AllYouCanEatRoll { slot: Slot, roll: i8, re_rolled: bool },
    /// `ReportModifiedPassResult(skill, modifiedResult)`: the side effect of each bb2025
    /// `StepPass::modifying_skill` call whose result with the unused Strong Passing Game ST
    /// (none when used or not had) differs from the step's result. `skill`: the thrower's skill
    /// that adds strength to the pass (`skill_id_with_property`, used or not; `None`: null);
    /// `result` the modified result ([`pass_mod::result`]).
    ModifiedPassResult { skill: Option<crate::enums::SkillId>, result: u8 },
    /// No report: for the recorder's carry (`oldProDice`). Old Pro's modification of the
    /// armour of the result of this defender and apothecary mode (`OldProModification::
    /// modify_armour`): the report's player (the defender when self-inflicted, else the
    /// attacker), the die replaced, the new die, self-inflicted.
    OldProDice { defender: Slot, mode: crate::enums::ApothecaryMode, player: Slot, old: i8, new: i8, self_inflicted: bool },
    /// `ReportOldPro(player, oldRoll, roll, selfInflicted)`: the modified context's report,
    /// replayed by bb2025 `StepHandleDropPlayerContext::successful_skill_use` before the swap
    /// (a successful PRO of a used Old Pro). The step writes the key (defender, mode) and zeros;
    /// the recorder fills the rest from its carry ([`Rep::OldProDice`]).
    OldPro { defender: Slot, mode: crate::enums::ApothecaryMode, player: Slot, old: i8, new: i8, self_inflicted: bool },
    /// `ReportChompRemoved(chompee, successful)`, one per chompee of one removal of the bb2025
    /// `ChompRemovalObserver` (a chomper's changed state without tackle zones, his changed
    /// square: `FieldModel::remove_chomps` / `update_chomps`) or of `release_all_chomps`
    /// (StepTrickster, StepFirstMoveFuriousOutburst, `release_all`): the chomper (the released
    /// player), the chompees let go (`n` of them; with `release_all` the released player himself
    /// last when a chomper held him) and, bit per chompee, whether no chomper holds him any more.
    /// The engine reports them in the Java HashMap order of the chompee ids put in the order of
    /// the chomper's list (the order of the chomps; the released player last), which decides
    /// between ids of one bucket: the core writes them in slot order, the recorder puts them in
    /// the order of its carry ([`Rep::ChompAdded`]) and the bridge in the HashMap order.
    ChompRemoved { chomper: Slot, chompees: [Slot; crate::board::CHOMPS], cleared: u8, n: u8, release_all: bool },
    /// No report: for the recorder's carry (`injuryContexts`). StepPro ended without
    /// publishing SUCCESSFUL_PRO (a failed first Pro roll, no re-roll offered): the engine's
    /// StepHandleDropPlayerContext then keeps the modified context (it drops it on a published
    /// false only), so the next [`Rep::InjuryAlternate`] (not used) keeps the alternate.
    ProNotPublished,
    /// No report: for the recorder's carry (`chompOrder`). `FieldModel::add_chomp` added the
    /// chomp (a new one) at the end of the chomper's list.
    ChompAdded { chomper: Slot, chompee: Slot },
    /// (F17.2 W2) No report: a write of the engine to the game result or the inducement set
    /// that no rule reads, for the host carry (`ffb-fast-bridge` `host/carry.rs`), at the write
    /// site (`docs/fast/F17_2_MODEL_VIEW.md` section 8). The recorder keeps it in its carry.
    Res(Res),
}

/// (F17.2 W2) The host carry's records ([`Rep::Res`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Res {
    /// `PlayerResult.<stat> += n` for the player in `slot` (`stat`: a [`stat`] code).
    Add { slot: Slot, stat: u8, n: i16 },
    /// A completion of the thrower in `slot` (`completions`, its SPP); for a team the Perfect
    /// Passing prayer names (the prayer set, the carry's) also `completionsWithAdditionalSpp`
    /// and, when `prayer_spp`, its SPP (StepEndPassing adds it, StepRightStuff does not).
    Completion { slot: Slot, prayer_spp: bool },
    /// A catch of the player in `slot` holding the ball (`SppMechanic::add_catch`: only
    /// `catchesWithAdditionalSpp`, for a team in the carry's prayer set).
    Catch { slot: Slot },
    /// The player in `slot` is a most valuable player (StepMvp: `mvp`, `playerAwards + 1`,
    /// `sppGained + 4`).
    Mvp { slot: Slot },
    /// `InjuryResult::apply_to` of `injury` as StepApothecary applies it: `rolled` the state the
    /// injury rolled (its `suffered_injury` when KNOCKED OUT or a casualty), `choice` the status
    /// RESULT_CHOICE, `turn` / `half` the send-to-box turn and half; the rolled state is the one
    /// of the result's [`Res::Rolled`] when there is one. `multi`: StepApothecaryMultiple applies
    /// it (`apply_to_with_stats`, stats on at the newest revision).
    Injury { injury: crate::injury::Injury, rolled: u32, choice: bool, turn: i16, half: i8, multi: bool },
    /// A step changes the state of the result `injury` before the code that applies it reads it
    /// (StepApothecary's re-rolled or induced Regeneration; StepApothecaryMultiple's
    /// regeneration, apothecary and pastries): `injury.base` is the state it rolled, kept for its
    /// `Res::Injury` (the result of the same defender, attacker, kind and mode).
    Rolled { injury: crate::injury::Injury },
    /// StepApothecaryMultiple applied its results: the rolled states of the ones it did not apply
    /// (a double attacker down applies one) are dropped.
    RolledDone,
    /// The coach took the apothecary's second casualty result for the player in `slot`: its
    /// serious injury is the one applied.
    ApothecarySecond { slot: Slot },
    /// A successful Regeneration (`handle_regeneration_with_state`): the player's serious
    /// injury and its decay are cleared.
    Regenerated { slot: Slot },
    /// The player in `slot` sent to his box outside an injury: the reason (one of
    /// [`box_reason`]), turn and half; `clear_by` also clears `send_to_box_by_player_id` (the
    /// secret weapon ban).
    SendToBox { slot: Slot, reason: u8, turn: i16, half: i8, clear_by: bool },
    /// `raise_player`: the team's `raised_dead` count goes up by one.
    RaisedDead { home: bool },
    /// `StallingExtension::handle_staller`: the team's `stalled` mark.
    Stalled { home: bool },
    /// StepWinnings (bb2025, no concession): each team's `winnings` from the score, the
    /// attendance (the two fan factors) and its `stalled` mark (the host carry holds it).
    Winnings { score: [i16; 2], attendance: i16 },
    /// StepDedicatedFans with a winner (`winner` 1 home, 2 away; a draw sets nothing): the two
    /// rolls; each team's `dedicated_fans_modifier` also reads its dedicated fans (roster data
    /// the host carry holds).
    DedicatedFans { rolls: [u8; 2], winner: u8 },
    /// StepBuyInducements' leave: the team's `treasury_spent_on_inducements`, and with
    /// `underdog` (`setUnderDogCashValues`) its `petty_cash_used` too.
    Treasury { home: bool, spent: i32, petty_used: i32, underdog: bool },
    /// StepPettyCash: each team's `team_value` becomes the larger of it and the team's value.
    TeamValue { tv: [i32; 2] },
    /// Right after a context's `Rep::InjuryRolls` (not an alternate's): the send-to-box turn and
    /// half of `evaluate_injury_context`, the roll's, which its result's apply writes; `at` the
    /// defender's square then (`defender_coordinate`: the apply's blood spot).
    InjuryTurn { turn: i16, half: i8, at: crate::geom::Coord },
    /// A blood spot not of an injury apply (`FieldModel::bloodspots`): the bomb's square
    /// (HIT_BY_BOMB) and the wizard's target (HIT_BY_FIREBALL, else HIT_BY_LIGHTNING); `state`
    /// the `pstate` base.
    BloodSpot { at: crate::geom::Coord, state: u8 },
    /// StepApothecaryMultiple's main apply is done (no host-carry change, a reach count for the
    /// engine's double-attacker branch, step_apothecary_multiple.rs:623-657): `double` two
    /// results of the acting team, `regen` a result's player can roll to save from injury,
    /// `pair_left` exactly two results left unapplied and both of one player (the branch's
    /// first two conditions; its third, failed regenerations left, never holds: section 8.1).
    MultipleEnd { double: bool, regen: bool, pair_left: bool },
    /// bb2025 StepPrayer, Perfect Passing (`catches` false: `add_get_additional_completion_spp`)
    /// or Dazzling Catching (`catches` true: `add_get_additional_catches_spp`) for the team. The
    /// bb2025 prayers last for the game (`UntilEndOfGame`): nothing of the engine removes a team
    /// from these sets, so no record clears them.
    PrayerSpp { home: bool, catches: bool },
    /// The team's inducement set gains (`add`: bb2025 StepPrayer, `add_prayer` before the
    /// handler's effect) or loses (StepThrowARock, `remove_prayer("THROW_A_ROCK")`) a prayer:
    /// `prayer` is its index in the bb2025 `Prayer::ALL` (0 to 15 the rolls 1 to 16, 16 the
    /// Blessing of Nuffle).
    Prayer { home: bool, prayer: u8, add: bool },
    /// A change of the team's inducement set (`InducementSet::inducements`): the inducement of
    /// type `kind` (a `state::ity` index) by [`ind_op`] `op` with the numbers `n` and `m`.
    Inducement { home: bool, kind: u8, op: u8, n: i16, m: i16 },
    /// A change of the engine's dialog (`Game::dialog_id`, `dialog_parameter`,
    /// `dialog_set_count`, `waiting_for_opponent`) by [`dlg_op`] `op`: `id` a [`dialog_id`]
    /// ordinal, `flag` the op's boolean.
    Dialog { op: u8, id: u8, flag: bool },
}

/// The changes of [`Res::Dialog`].
pub mod dlg_op {
    /// `UtilServerDialog::show_dialog`: the dialog `id`, counted; `flag` the turn timer stopped
    /// (`waiting_for_opponent` set).
    pub const SHOW: u8 = 0;
    /// `UtilServerDialog::hide_dialog`: no dialog, counted when a parameter was set,
    /// `waiting_for_opponent` cleared.
    pub const HIDE: u8 = 1;
    /// `game.dialog_parameter = None` alone (the id stays, nothing counted).
    pub const CLEAR_PARAMETER: u8 = 2;
    /// `game.dialog_parameter = Some(..)` alone (the id stays, nothing counted).
    pub const SET_PARAMETER: u8 = 3;
    /// `game.waiting_for_opponent = flag` alone.
    pub const WAITING: u8 = 4;
}

/// [`Res::Dialog`] of a shown dialog (call inside `if D::RECORDS`).
#[inline]
pub fn show_dialog<D: crate::dice::Dice>(dice: &mut D, id: u8, stop: bool) {
    dice.report(Rep::Res(Res::Dialog { op: dlg_op::SHOW, id, flag: stop }));
}

/// [`Res::Dialog`] of `hide_dialog` (call inside `if D::RECORDS`).
#[inline]
pub fn hide_dialog<D: crate::dice::Dice>(dice: &mut D) {
    dice.report(Rep::Res(Res::Dialog { op: dlg_op::HIDE, id: 0, flag: false }));
}

/// bb2025 `show_re_roll_properties_dialog_full` for a re-roll of `slot` (call inside
/// `if D::RECORDS`): `DialogReRollPropertiesParameter`, the timer stopped when the player is
/// not on the playing team; no dialog without a player.
#[inline]
pub fn show_re_roll_dialog<D: crate::dice::Dice>(dice: &mut D, pos: &crate::state::Position, slot: crate::board::Slot) {
    if slot != crate::board::NO_SLOT {
        show_dialog(dice, dialog_id::RE_ROLL_PROPERTIES, crate::board::is_home_slot(slot) != pos.g.home_playing);
    }
}

/// bb2025 `ask_for_re_roll_modifier_choice`'s dialog for `slot` (call inside `if D::RECORDS`):
/// `DialogReRollModifierChoiceParameter`, the timer stopped when the player is not on the
/// playing team.
#[inline]
pub fn show_modifier_choice_dialog<D: crate::dice::Dice>(dice: &mut D, pos: &crate::state::Position, slot: crate::board::Slot) {
    if slot != crate::board::NO_SLOT {
        show_dialog(dice, dialog_id::RE_ROLL_MODIFIER_CHOICE, crate::board::is_home_slot(slot) != pos.g.home_playing);
    }
}

/// A [`Res::Dialog`] record of `op` with no id (call inside `if D::RECORDS`).
#[inline]
pub fn dialog_op<D: crate::dice::Dice>(dice: &mut D, op: u8, flag: bool) {
    dice.report(Rep::Res(Res::Dialog { op, id: 0, flag }));
}

/// The engine's `DialogId` by its ordinal (Java `DialogId.values()` order).
pub mod dialog_id {
    pub const INFORMATION: u8 = 0;
    pub const YES_OR_NO_QUESTION: u8 = 1;
    pub const GAME_COACH_PASSWORD: u8 = 2;
    pub const TEAM_CHOICE: u8 = 3;
    pub const COIN_CHOICE: u8 = 4;
    pub const RE_ROLL: u8 = 5;
    pub const RE_ROLL_PROPERTIES: u8 = 6;
    pub const RE_ROLL_FOR_TARGETS: u8 = 7;
    pub const RE_ROLL_BLOCK_FOR_TARGETS: u8 = 8;
    pub const SKILL_USE: u8 = 9;
    pub const PROGRESS_BAR: u8 = 10;
    pub const TEAM_SETUP: u8 = 11;
    pub const USE_APOTHECARY: u8 = 12;
    pub const USE_APOTHECARIES: u8 = 13;
    pub const USE_IGORS: u8 = 14;
    pub const USE_MORTUARY_ASSISTANTS: u8 = 15;
    pub const RECEIVE_CHOICE: u8 = 16;
    pub const FOLLOWUP_CHOICE: u8 = 17;
    pub const START_GAME: u8 = 18;
    pub const APOTHECARY_CHOICE: u8 = 19;
    pub const TOUCHBACK: u8 = 20;
    pub const INTERCEPTION: u8 = 21;
    pub const SETUP_ERROR: u8 = 22;
    pub const GAME_STATISTICS: u8 = 23;
    pub const WINNINGS_RE_ROLL: u8 = 24;
    pub const GAME_CHOICE: u8 = 25;
    pub const KEY_BINDINGS: u8 = 26;
    pub const BLOCK_ROLL: u8 = 27;
    pub const PLAYER_CHOICE: u8 = 28;
    pub const DEFENDER_ACTION: u8 = 29;
    pub const JOIN: u8 = 30;
    pub const CONCEDE_GAME: u8 = 31;
    pub const ABOUT: u8 = 32;
    pub const END_TURN: u8 = 33;
    pub const LEAVE_GAME: u8 = 34;
    pub const BRIBES: u8 = 35;
    pub const PILING_ON: u8 = 36;
    pub const BUY_INDUCEMENTS: u8 = 37;
    pub const SOUND_VOLUME: u8 = 38;
    pub const JOURNEYMEN: u8 = 39;
    pub const SCALING_FACTOR: u8 = 40;
    pub const CHAT_COMMANDS: u8 = 41;
    pub const KICK_SKILL: u8 = 42;
    pub const USE_IGOR: u8 = 43;
    pub const USE_MORTUARY_ASSISTANT: u8 = 44;
    pub const KICKOFF_RETURN: u8 = 45;
    pub const SWARMING: u8 = 46;
    pub const SWARMING_ERROR: u8 = 47;
    pub const PETTY_CASH: u8 = 48;
    pub const WIZARD_SPELL: u8 = 49;
    pub const USE_INDUCEMENT: u8 = 50;
    pub const PASS_BLOCK: u8 = 51;
    pub const BUY_CARDS: u8 = 52;
    pub const BUY_CARDS_AND_INDUCEMENTS: u8 = 53;
    pub const ARGUE_THE_CALL: u8 = 54;
    pub const SELECT_BLITZ_TARGET: u8 = 55;
    pub const OPPONENT_BLOCK_SELECTION: u8 = 56;
    pub const PILE_DRIVER: u8 = 57;
    pub const USE_CHAINSAW: u8 = 58;
    pub const BLOCK_ROLL_PARTIAL_RE_ROLL: u8 = 59;
    pub const INVALID_SOLID_DEFENCE: u8 = 60;
    pub const SELECT_SKILL: u8 = 61;
    pub const BRIBERY_AND_CORRUPTION_RE_ROLL: u8 = 62;
    pub const SELECT_GAZE_TARGET: u8 = 63;
    pub const CONFIRM_END_ACTION: u8 = 64;
    pub const CHANGE_LIST: u8 = 65;
    pub const SELECT_WEATHER: u8 = 66;
    pub const INFORMATION_OKAY: u8 = 67;
    pub const STORE_PROPERTIES_LOCAL: u8 = 68;
    pub const KICK_OFF_RESULT: u8 = 69;
    pub const BLOODLUST_ACTION: u8 = 70;
    pub const PENALTY_SHOOTOUT: u8 = 71;
    pub const REPLAY_MODE_CHOICE: u8 = 72;
    pub const CREDITS: u8 = 73;
    pub const CREDITS_LICENSE: u8 = 74;
    pub const BUY_PRAYERS_AND_INDUCEMENTS: u8 = 75;
    pub const BLOCK_ROLL_PROPERTIES: u8 = 76;
    pub const RE_ROLL_BLOCK_FOR_TARGETS_PROPERTIES: u8 = 77;
    pub const OPPONENT_BLOCK_SELECTION_PROPERTIES: u8 = 78;
    pub const PICK_UP_CHOICE: u8 = 79;
    pub const SELECT_KEYWORD: u8 = 80;
    pub const SELECT_POSITION: u8 = 81;
    pub const RE_ROLL_REGENERATION_MULTIPLE: u8 = 82;
    pub const PUNT_TO_CROWD: u8 = 83;
    pub const RE_ROLL_MODIFIER_CHOICE: u8 = 84;
    pub const RE_ROLL_FOR_TARGETS_PROPERTIES: u8 = 85;
    /// How many ids there are.
    pub const COUNT: usize = 86;
}

/// The changes of [`Res::Inducement`].
pub mod ind_op {
    /// `add_inducement`: value `n`, uses `m` (replacing the type's).
    pub const SET: u8 = 0;
    /// `remove_inducement`.
    pub const REMOVE: u8 = 1;
    /// The value `n` more (Get the Ref, the Throw a Rock prayer); a type the set lacks joins it
    /// with value `n` and no use.
    pub const ADD_VALUE: u8 = 2;
    /// `use_one_of` `n` times: each a use more when one is left.
    pub const USE: u8 = 3;
    /// `set_uses(0)` of a type the set holds (`reset_conditional_reroll`).
    pub const RESET_USES: u8 = 4;
    /// `remove_duplicate_player_inducements`: the value `n` less, the type removed at 0 or below.
    pub const REDUCE: u8 = 5;
}

/// A [`Res::Inducement`] record for `dice` (call inside `if D::RECORDS`).
#[inline]
pub fn inducement<D: crate::dice::Dice>(dice: &mut D, home: bool, kind: usize, op: u8, n: i16, m: i16) {
    dice.report(Rep::Res(Res::Inducement { home, kind: kind as u8, op, n, m }));
}

/// [`Res::Prayer`]'s index of the THROW_A_ROCK prayer.
pub const PRAYER_THROW_A_ROCK: u8 = 13;
/// [`Res::Prayer`]'s index of the BLESSING_OF_NUFFLE prayer (roll 8 from the revision
/// PRAYER_BLESSING_OF_NUFFLE).
pub const PRAYER_BLESSING_OF_NUFFLE: u8 = 16;

/// The send-to-box reasons of [`Res::SendToBox`] (0: none).
pub mod box_reason {
    pub const NONE: u8 = 0;
    pub const FOUL_BAN: u8 = 1;
    pub const OFFICIOUS_REF: u8 = 2;
    pub const THREW_TWO_BOMBS: u8 = 3;
    pub const SECRET_WEAPON_BAN: u8 = 4;
    pub const RAISED: u8 = 5;
    /// `InjuryMechanic::raised_by_nurgle_reason`.
    pub const RAISED_BY_NURGLE: u8 = 6;
}

/// The `PlayerResult` counters of [`Res::Add`], in `state_hash`'s order first.
pub mod stat {
    pub const TOUCHDOWNS: u8 = 0;
    pub const COMPLETIONS: u8 = 1;
    pub const CASUALTIES: u8 = 2;
    pub const INTERCEPTIONS: u8 = 3;
    pub const DEFLECTIONS: u8 = 4;
    pub const LANDINGS: u8 = 5;
    pub const BLOCKS: u8 = 6;
    pub const FOULS: u8 = 7;
    pub const RUSHING: u8 = 8;
    pub const PASSING: u8 = 9;
    pub const PLAYER_AWARDS: u8 = 10;
    pub const TURNS_PLAYED: u8 = 11;
    pub const SPP_GAINED: u8 = 12;
    pub const CATCHES_WITH_ADDITIONAL_SPP: u8 = 13;
    pub const COMPLETIONS_WITH_ADDITIONAL_SPP: u8 = 14;
    pub const CASUALTIES_WITH_ADDITIONAL_SPP: u8 = 15;
    /// The number of codes (the last + 1).
    pub const COUNT: usize = 16;
}

/// (F17.1) The records of the bb2025 `ChompRemovalObserver` (`Rep::ChompRemoved`). The board
/// changes the chomps inside `Board::set_state` / `set_coord`, which have no dice. The recorder
/// (`ffb-fast-bridge` `reports.rs`) sets a sink for the apply it records
/// (`chomp_obs::set_sink`, thread-local); a removal there hands the board, the chomper and
/// the chompees let go to the sink, which makes the record ([`record`]) and queues it; the
/// recorder takes the queue before the next report it gets and at the end of the apply (as the
/// engine's `ReportList::add` flushes its chomp queue before the next report and the driver at
/// the end of the step).
pub mod chomp_rec {
    use super::Rep;
    use crate::board::{Board, Slot, CHOMPS, NO_SLOT};

    /// The record of one removal of `chomper` that let `freed` go (the board after it): each
    /// chompee and whether no chomper holds him any more.
    pub fn record(board: &Board, chomper: Slot, freed: &[Slot]) -> Rep {
        let mut chompees = [NO_SLOT; CHOMPS];
        let mut cleared = 0u8;
        let n = freed.len().min(CHOMPS);
        for (i, &c) in freed[..n].iter().enumerate() {
            chompees[i] = c;
            if !board.is_held(c) {
                cleared |= 1 << i;
            }
        }
        Rep::ChompRemoved { chomper, chompees, cleared, n: n as u8, release_all: false }
    }

    /// Before `Board::release_all_chomps(player)`: the chompees it will let go (the player's,
    /// slot order, then the player when a chomper holds him) and their number.
    pub fn before_release(board: &Board, player: Slot) -> ([Slot; CHOMPS], usize) {
        let mut out = [NO_SLOT; CHOMPS];
        let mut n = 0;
        let mut held = false;
        for &p in board.chomps() {
            if (p >> 8) as u8 == player && n < CHOMPS {
                out[n] = p as u8;
                n += 1;
            }
            held |= p as u8 == player;
        }
        if held && n < CHOMPS {
            out[n] = player;
            n += 1;
        }
        (out, n)
    }

    /// After `Board::release_all_chomps(player)`: its record (`released` from
    /// [`before_release`]); `None` when it let no one go (the engine reports nothing).
    pub fn released(board: &Board, player: Slot, released: &[Slot]) -> Option<Rep> {
        if released.is_empty() {
            return None;
        }
        match record(board, player, released) {
            Rep::ChompRemoved { chomper, chompees, cleared, n, .. } => Some(Rep::ChompRemoved { chomper, chompees, cleared, n, release_all: true }),
            r => Some(r),
        }
    }
}

/// The direction roll number (`Direction::for_roll`: 1 North, clockwise to 8 Northwest) of a
/// step by the signs of (dx, dy); no step reads North (the engine's `from_coords` fallback).
pub fn dir_code(dx: i32, dy: i32) -> i8 {
    match (dx.signum(), dy.signum()) {
        (1, -1) => 2,
        (1, 0) => 3,
        (1, 1) => 4,
        (0, 1) => 5,
        (-1, 1) => 6,
        (-1, 0) => 7,
        (-1, -1) => 8,
        _ => 1,
    }
}

/// Which report a [`Rep::SkillRoll`] is (the engine report class and its `ReportId`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum SkillRollId {
    /// `ReportAlwaysHungryRoll`, `alwaysHungryRoll`.
    AlwaysHungry,
    /// `ReportEscapeRoll`, `escapeRoll`.
    Escape,
    /// `ReportProjectileVomit`, `projectileVomit` (with the defender).
    ProjectileVomit,
    /// `ReportHypnoticGazeRoll`, `hypnoticGazeRoll` (with the defender).
    HypnoticGaze,
    /// `ReportAnimosityRoll`, `animosityRoll`.
    Animosity,
    /// `ReportChainsawRoll`, `chainsawRoll` (with the defender).
    Chainsaw,
    /// bb2025 `ReportChompRoll`, `chompRoll`: the chomper is the player, the chompee `other`
    /// (`NO_SLOT`: the empty id).
    Chomp,
    /// `ReportBalefulHexRoll`, `balefulHex` (with the target).
    BalefulHex,
    /// `ReportCatchOfTheDayRoll`, `catchOfTheDay`.
    CatchOfTheDay,
    /// `ReportLookIntoMyEyesRoll`, `lookIntoMyEyesRoll`.
    LookIntoMyEyes,
    /// bb2025 `ReportSaboteurRoll`, `saboteurRoll`.
    Saboteur,
}

/// The messages of a [`Rep::PlayerEvent`] (the engine's literal texts; the bridge writes them).
pub mod player_event {
    /// bb2025 `StepInitScatterPlayer::handle_landing`, `StepPlaceCarriedPlayer`.
    pub const WAS_HIT: u8 = 1;
    /// bb2025 `StepEndMoving`.
    pub const SECURE_THE_BALL_FAILED: u8 = 2;
    /// bb2025 `StepInitFeeding`.
    pub const FAILED_TO_BITE: u8 = 3;
    /// bb2025 `StepForgoneStalling`.
    pub const IS_STALLING: u8 = 4;
    /// bb2025 `StepStallingPlayer`.
    pub const DID_NOT_STALL: u8 = 5;
    /// "gains <skill>" (`SkillId::display_name`): bb2025 `StepWisdomOfTheWhiteDwarf`.
    pub const GAINS_SKILL: u8 = 6;
    /// The prayer's `eventMessage()` (`skill` is the bb2025 prayer roll, 1 to 16): the random
    /// selection and the select-player prayer handlers.
    pub const PRAYER: u8 = 7;
    /// "gains <skill>" (`SkillFactory::name_in(Bb2025)`): Intensive Training.
    pub const TRAINED: u8 = 8;
    /// The texts by code (index 0 unused, the skill's and the prayer's messages are built by the
    /// bridge).
    pub const TEXTS: [&str; 9] = [
        "",
        "was hit",
        "could not secure the ball, causing a turnover",
        "failed to bite anyone causing a turnover",
        "is stalling",
        "did not stall after all",
        "gains ",
        "",
        "gains ",
    ];
}

/// The messages of a [`Rep::Event`] (the engine's literal texts; the bridge writes them).
pub mod event {
    /// bb2025 `StepKickoffScatterRoll` / `StepKickoffScatterRollAskAfter`.
    pub const KICKOFF_TOUCHBACK: u8 = 1;
    /// bb2025 `StepMissedPass::report_direction_roll`.
    pub const BALL_WOULD_LAND_OUT: u8 = 2;
    /// bb2025 `StandFirmBehaviour`.
    pub const STRIP_BALL_STANDING_FIRM: u8 = 3;
    /// bb2025 `TakeRootBehaviour`.
    pub const STRIP_BALL_ROOTED: u8 = 4;
    /// bb2025 `MonstrousMouthBehaviour`.
    pub const STRIP_BALL_CHOMPED: u8 = 5;
    /// The texts by code (index 0 unused).
    pub const TEXTS: [&str; 6] = [
        "",
        "The ball lands out of bounds -> TOUCHBACK!!",
        "The ball would land out of bounds!",
        "Strip ball is prevented as the player is standing firm.",
        "Strip ball is prevented as the player is rooted.",
        "Strip ball is prevented as the player is chomped.",
    ];
}

/// The `PushbackMode` of a [`Rep::Pushback`].
pub mod pushback_mode {
    pub const REGULAR: u8 = 0;
    pub const SIDE_STEP: u8 = 1;
    pub const GRAB: u8 = 2;
}

/// (F17.1) The chomp observer's records; the test lives here, not in `board.rs`: the board
/// names no report type (the cache's conversion key reads `board.rs` whole).
#[cfg(test)]
mod chomp_tests {
    use super::{chomp_rec, Rep};
    use crate::board::{Board, Slot, CHOMPS, NO_SLOT, SLOTS};
    use crate::chomp_obs;
    use crate::geom::Coord;
    use crate::pstate::{self, PState};

    fn board() -> Board {
        let mut rank = [0u8; SLOTS];
        for (i, r) in rank.iter_mut().enumerate() {
            *r = i as u8;
        }
        Board::new(rank)
    }

    const UP: PState = PState(pstate::STANDING);

    thread_local! {
        static SEEN: std::cell::RefCell<Vec<Rep>> = const { std::cell::RefCell::new(Vec::new()) };
    }

    fn seen(board: &Board, chomper: Slot, freed: &[Slot]) {
        let r = chomp_rec::record(board, chomper, freed);
        SEEN.with(|s| s.borrow_mut().push(r));
    }

    /// (F17.1) The ChompRemovalObserver's records: with a sink set, each removal of
    /// `set_state` / `set_coord` hands one record (its chomper, the chompees let go, whether each
    /// is free now) to it; a write that removes nothing hands none; without a sink nothing is
    /// recorded. `release_all_chomps` hands none (its steps report it): `before_release` /
    /// `released` make its record, the released player last.
    #[test]
    fn the_chomp_observer_hands_its_records_to_the_sink() {
        let mut b = board();
        for s in 1..=5 {
            b.set_state(s, UP);
            b.set_coord(s, Coord::new(5 + s as i8, 5));
        }
        for (a, c) in [(1, 2), (1, 3), (4, 3)] {
            assert!(b.add_chomp(a, c));
        }
        SEEN.with(|s| s.borrow_mut().clear());
        chomp_obs::set_sink(Some(seen));
        // A state with tackle zones removes nothing.
        b.set_state(1, UP);
        // Prone: chomper 1 lets 2 (free) and 3 (still held by 4) go.
        b.set_state(1, PState(pstate::PRONE));
        // 3 is not next to 4 any more after 4 moves: 3 is free.
        b.set_coord(4, Coord::new(20, 5));
        chomp_obs::set_sink(None);
        let mut expect = [NO_SLOT; CHOMPS];
        expect[..2].copy_from_slice(&[2, 3]);
        let first = Rep::ChompRemoved { chomper: 1, chompees: expect, cleared: 0b01, n: 2, release_all: false };
        expect[..2].copy_from_slice(&[3, NO_SLOT]);
        let second = Rep::ChompRemoved { chomper: 4, chompees: expect, cleared: 0b1, n: 1, release_all: false };
        assert_eq!(SEEN.with(|s| s.borrow().clone()), vec![first, second]);
        // No sink: nothing.
        b.set_state(1, UP);
        b.add_chomp(1, 2);
        b.set_state(1, PState(pstate::PRONE));
        assert_eq!(SEEN.with(|s| s.borrow().len()), 2);
        // release_all_chomps: player 2 holds 5 and is held by 1.
        b.set_state(1, UP);
        b.add_chomp(1, 2);
        b.add_chomp(2, 5);
        let (list, n) = chomp_rec::before_release(&b, 2);
        assert_eq!(&list[..n], &[5, 2]);
        b.release_all_chomps(2);
        let mut expect = [NO_SLOT; CHOMPS];
        expect[..2].copy_from_slice(&[5, 2]);
        assert_eq!(chomp_rec::released(&b, 2, &list[..n]), Some(Rep::ChompRemoved { chomper: 2, chompees: expect, cleared: 0b11, n: 2, release_all: true }));
        assert_eq!(chomp_rec::released(&b, 2, &[]), None);
        b.check().unwrap();
    }
}
