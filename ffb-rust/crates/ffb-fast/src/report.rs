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

/// One report.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Rep {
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
}
