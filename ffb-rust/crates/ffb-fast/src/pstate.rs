//! Player state word (FAST_CORE_SPEC §4.2).
//!
//! Re-expresses `ffb-model/src/enums/player.rs` (`PlayerState`): the same 32-bit value, base in
//! the low byte and flag bits above it, so the bridge copies the number and the canonical form
//! prints it unchanged.

pub const UNKNOWN: u32 = 0x00;
pub const STANDING: u32 = 0x01;
pub const MOVING: u32 = 0x02;
pub const PRONE: u32 = 0x03;
pub const STUNNED: u32 = 0x04;
pub const KNOCKED_OUT: u32 = 0x05;
pub const BADLY_HURT: u32 = 0x06;
pub const SERIOUS_INJURY: u32 = 0x07;
pub const RIP: u32 = 0x08;
pub const RESERVE: u32 = 0x09;
pub const MISSING: u32 = 0x0a;
pub const FALLING: u32 = 0x0b;
pub const BLOCKED: u32 = 0x0c;
pub const BANNED: u32 = 0x0d;
pub const EXHAUSTED: u32 = 0x0e;
pub const BEING_DRAGGED: u32 = 0x0f;
pub const PICKED_UP: u32 = 0x10;
pub const HIT_ON_GROUND: u32 = 0x11;
pub const HIT_BY_FIREBALL: u32 = 0x11;
pub const HIT_BY_LIGHTNING: u32 = 0x12;
pub const HIT_BY_BOMB: u32 = 0x13;
pub const SETUP_PREVENTED: u32 = 0x14;
pub const IN_THE_AIR: u32 = 0x15;

pub const BIT_ACTIVE: u32 = 0x00100;
pub const BIT_CONFUSED: u32 = 0x00200;
pub const BIT_ROOTED: u32 = 0x00400;
pub const BIT_HYPNOTIZED: u32 = 0x00800;
pub const BIT_SELECTED_STAB_TARGET: u32 = 0x01000;
pub const BIT_USED_PRO: u32 = 0x02000;
pub const BIT_SELECTED_BLITZ_TARGET: u32 = 0x04000;
pub const BIT_SELECTED_BLOCK_TARGET: u32 = 0x08000;
pub const BIT_SELECTED_GAZE_TARGET: u32 = 0x10000;
pub const BIT_EYE_GOUGED: u32 = 0x20000;
pub const BIT_CHOMPED: u32 = 0x40000;

/// The engine's `BASE_MASK`, by base VALUE. It has 20 entries, so the masks of the bases from
/// 0x12 on are the engine's as they stand (0x12 and 0x13 keep the flags, 0x14 and 0x15 fall off
/// the table and drop them); this table copies that, it does not correct it.
const BASE_MASK: [u32; 20] = [
    0x00000, 0xfff00, 0xfff00, 0xfff00, 0xfff00, 0x00000, 0x00000, 0x00000, 0x00000, 0x00000,
    0x00000, 0xfff00, 0xfff00, 0x00000, 0xfff00, 0xfff00, 0xfff00, 0xfff00, 0xfff00, 0xfff00,
];

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct PState(pub u32);

/// The bits of a `PlayerState` id a stored state word holds: the base (at most 0x15, five bits)
/// and the eleven flag bits 0x100 to 0x40000.
const WORD_BITS: u32 = 0x7ff1f;

impl PState {
    /// A `PlayerState` id as a 16-bit payload word (a step's stored `oldDefenderState`,
    /// `thrownPlayerState`, ...): the base in bits 0 to 4, the flag bits 0x100 to 0x40000 in
    /// bits 5 to 15. 0 stays 0, and a base without flags keeps its number. `None` for an id
    /// that holds anything else (a negative number, a bit no state has).
    #[inline]
    pub const fn to_word(v: i32) -> Option<i16> {
        if v < 0 || v as u32 & !WORD_BITS != 0 {
            return None;
        }
        let v = v as u32;
        Some(((v & 0x1f) | ((v >> 8) << 5)) as u16 as i16)
    }

    /// The state of a [`PState::to_word`] word.
    #[inline]
    pub const fn from_word(w: i16) -> PState {
        let w = w as u16 as u32;
        PState((w & 0x1f) | ((w >> 5) << 8))
    }

    #[inline]
    pub const fn base(self) -> u32 {
        self.0 & 0xff
    }

    /// `PlayerState::change_base`: the new base keeps only the flags its mask allows.
    #[inline]
    pub const fn change_base(self, base: u32) -> PState {
        let mask = if base > 0 && (base as usize) < BASE_MASK.len() { BASE_MASK[base as usize] } else { 0 };
        PState((self.0 & mask) | base)
    }

    #[inline]
    pub const fn has_bit(self, mask: u32) -> bool {
        self.0 & mask != 0
    }

    /// `PlayerState::change_bit`: clearing also drops everything above bit 19, as the engine's
    /// `0xfffff ^ mask` does.
    #[inline]
    pub const fn change_bit(self, mask: u32, set: bool) -> PState {
        if set {
            PState(self.0 | mask)
        } else {
            PState(self.0 & (0xfffff ^ mask))
        }
    }

    #[inline] pub const fn is_active(self) -> bool { self.has_bit(BIT_ACTIVE) }
    #[inline] pub const fn change_active(self, v: bool) -> PState { self.change_bit(BIT_ACTIVE, v) }
    #[inline] pub const fn is_confused(self) -> bool { self.has_bit(BIT_CONFUSED) }
    #[inline] pub const fn change_confused(self, v: bool) -> PState { self.change_bit(BIT_CONFUSED, v) }
    #[inline] pub const fn is_rooted(self) -> bool { self.has_bit(BIT_ROOTED) }
    #[inline] pub const fn change_rooted(self, v: bool) -> PState { self.change_bit(BIT_ROOTED, v) }
    #[inline] pub const fn is_hypnotized(self) -> bool { self.has_bit(BIT_HYPNOTIZED) }
    #[inline] pub const fn change_hypnotized(self, v: bool) -> PState { self.change_bit(BIT_HYPNOTIZED, v) }
    #[inline] pub const fn recover_tacklezones(self) -> PState { self.change_hypnotized(false).change_confused(false) }
    #[inline] pub const fn is_eye_gouged(self) -> bool { self.has_bit(BIT_EYE_GOUGED) }
    #[inline] pub const fn change_eye_gouged(self, v: bool) -> PState { self.change_bit(BIT_EYE_GOUGED, v) }
    #[inline] pub const fn is_chomped(self) -> bool { self.has_bit(BIT_CHOMPED) }
    #[inline] pub const fn change_chomped(self, v: bool) -> PState { self.change_bit(BIT_CHOMPED, v) }
    #[inline] pub const fn is_selected_stab_target(self) -> bool { self.has_bit(BIT_SELECTED_STAB_TARGET) }
    #[inline] pub const fn change_selected_stab_target(self, v: bool) -> PState { self.change_bit(BIT_SELECTED_STAB_TARGET, v) }
    #[inline] pub const fn is_selected_block_target(self) -> bool { self.has_bit(BIT_SELECTED_BLOCK_TARGET) }
    #[inline] pub const fn change_selected_block_target(self, v: bool) -> PState { self.change_bit(BIT_SELECTED_BLOCK_TARGET, v) }
    #[inline] pub const fn is_selected_blitz_target(self) -> bool { self.has_bit(BIT_SELECTED_BLITZ_TARGET) }
    #[inline] pub const fn change_selected_blitz_target(self, v: bool) -> PState { self.change_bit(BIT_SELECTED_BLITZ_TARGET, v) }
    #[inline] pub const fn is_selected_gaze_target(self) -> bool { self.has_bit(BIT_SELECTED_GAZE_TARGET) }
    #[inline] pub const fn change_selected_gaze_target(self, v: bool) -> PState { self.change_bit(BIT_SELECTED_GAZE_TARGET, v) }
    #[inline]
    pub const fn remove_all_target_selections(self) -> PState {
        self.change_selected_gaze_target(false).change_selected_blitz_target(false)
    }
    #[inline] pub const fn has_used_pro(self) -> bool { self.has_bit(BIT_USED_PRO) }
    #[inline] pub const fn change_used_pro(self, v: bool) -> PState { self.change_bit(BIT_USED_PRO, v) }

    #[inline]
    pub const fn is_casualty(self) -> bool {
        matches!(self.base(), BADLY_HURT | SERIOUS_INJURY | RIP)
    }
    #[inline] pub const fn is_killed(self) -> bool { self.base() == RIP }
    #[inline] pub const fn is_si(self) -> bool { self.base() == SERIOUS_INJURY }
    #[inline]
    pub const fn can_be_set_up_next_drive(self) -> bool {
        matches!(self.base(), STANDING | MOVING | PRONE | STUNNED | RESERVE | FALLING | HIT_ON_GROUND | BLOCKED)
    }
    #[inline]
    pub const fn can_be_moved_during_setup(self) -> bool {
        matches!(self.base(), STANDING | RESERVE)
    }
    /// `PlayerState::has_tacklezones`: an eye gouge does not take them away.
    #[inline]
    pub const fn has_tacklezones(self) -> bool {
        matches!(self.base(), STANDING | MOVING | BLOCKED) && !self.is_confused() && !self.is_hypnotized()
    }
    #[inline] pub const fn is_prone_or_stunned(self) -> bool { matches!(self.base(), PRONE | STUNNED) }
    #[inline] pub const fn is_prone(self) -> bool { self.base() == PRONE }
    #[inline] pub const fn is_ko(self) -> bool { self.base() == KNOCKED_OUT }
    #[inline] pub const fn is_stunned(self) -> bool { self.base() == STUNNED }
    #[inline]
    pub const fn is_able_to_move(self) -> bool {
        matches!(self.base(), STANDING | MOVING | PRONE) && self.is_active() && !self.is_pinned()
    }
    #[inline] pub const fn can_be_blocked(self) -> bool { matches!(self.base(), STANDING | MOVING) }
    #[inline] pub const fn can_be_fouled(self) -> bool { matches!(self.base(), PRONE | STUNNED) }
    #[inline] pub const fn is_standing(self) -> bool { matches!(self.base(), STANDING | MOVING | BLOCKED) }
    #[inline] pub const fn is_distracted(self) -> bool { self.is_confused() || self.is_hypnotized() }
    #[inline] pub const fn is_carried(self) -> bool { matches!(self.base(), PICKED_UP | IN_THE_AIR) }
    #[inline] pub const fn is_pinned(self) -> bool { self.is_chomped() || self.is_rooted() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn change_base_keeps_flags_only_for_on_pitch_bases() {
        let s = PState(STANDING | BIT_ACTIVE | BIT_ROOTED | BIT_CHOMPED);
        assert_eq!(s.change_base(PRONE).0, PRONE | BIT_ACTIVE | BIT_ROOTED | BIT_CHOMPED);
        assert_eq!(s.change_base(KNOCKED_OUT).0, KNOCKED_OUT);
        assert_eq!(s.change_base(RESERVE).0, RESERVE);
        assert_eq!(s.change_base(UNKNOWN).0, UNKNOWN);
        // The engine's table ends at 0x13: the last two bases drop the flags.
        assert_eq!(s.change_base(HIT_BY_BOMB).0, HIT_BY_BOMB | BIT_ACTIVE | BIT_ROOTED | BIT_CHOMPED);
        assert_eq!(s.change_base(SETUP_PREVENTED).0, SETUP_PREVENTED);
        assert_eq!(s.change_base(IN_THE_AIR).0, IN_THE_AIR);
    }

    /// Every base with every flag survives the 16-bit word; 0 is 0; a base alone is itself.
    #[test]
    fn a_state_word_holds_every_base_and_flag() {
        assert_eq!(PState::to_word(0), Some(0));
        let flags = [
            BIT_ACTIVE, BIT_CONFUSED, BIT_ROOTED, BIT_HYPNOTIZED, BIT_SELECTED_STAB_TARGET, BIT_USED_PRO,
            BIT_SELECTED_BLITZ_TARGET, BIT_SELECTED_BLOCK_TARGET, BIT_SELECTED_GAZE_TARGET, BIT_EYE_GOUGED, BIT_CHOMPED,
        ];
        let all = flags.iter().fold(0, |a, f| a | f);
        for base in UNKNOWN..=IN_THE_AIR {
            assert_eq!(PState::to_word(base as i32), Some(base as i16));
            for f in flags.iter().copied().chain([all, 0]) {
                let w = PState::to_word((base | f) as i32).unwrap();
                assert_eq!(PState::from_word(w), PState(base | f));
                assert_eq!(w == 0, base | f == 0);
            }
        }
        // The values the matrix handed back before: eye-gouged, chomped, a selected block target.
        assert_eq!(PState::from_word(PState::to_word(147713).unwrap()).0, 147713);
        assert_eq!(PState::from_word(PState::to_word(131329).unwrap()).0, 131329);
        assert_eq!(PState::from_word(PState::to_word(0x8101).unwrap()).0, 0x8101);
        assert_eq!(PState::to_word(-1), None);
        assert_eq!(PState::to_word(0x80001), None);
        assert_eq!(PState::to_word(0x21), None);
    }

    #[test]
    fn tacklezones_need_a_standing_undistracted_player() {
        assert!(PState(STANDING).has_tacklezones());
        assert!(PState(MOVING | BIT_EYE_GOUGED).has_tacklezones());
        assert!(PState(BLOCKED).has_tacklezones());
        assert!(!PState(PRONE).has_tacklezones());
        assert!(!PState(STANDING | BIT_CONFUSED).has_tacklezones());
        assert!(!PState(STANDING | BIT_HYPNOTIZED).has_tacklezones());
        assert!(PState(STANDING | BIT_HYPNOTIZED | BIT_CONFUSED).recover_tacklezones().has_tacklezones());
    }

    #[test]
    fn able_to_move_needs_active_and_not_pinned() {
        assert!(PState(STANDING | BIT_ACTIVE).is_able_to_move());
        assert!(PState(PRONE | BIT_ACTIVE).is_able_to_move());
        assert!(!PState(STANDING).is_able_to_move());
        assert!(!PState(STUNNED | BIT_ACTIVE).is_able_to_move());
        assert!(!PState(STANDING | BIT_ACTIVE | BIT_ROOTED).is_able_to_move());
        assert!(!PState(STANDING | BIT_ACTIVE | BIT_CHOMPED).is_able_to_move());
    }

    #[test]
    fn clearing_a_bit_leaves_the_others() {
        let s = PState(STANDING | BIT_ACTIVE | BIT_USED_PRO | BIT_SELECTED_BLITZ_TARGET | BIT_SELECTED_GAZE_TARGET);
        assert_eq!(s.change_active(false).0, STANDING | BIT_USED_PRO | BIT_SELECTED_BLITZ_TARGET | BIT_SELECTED_GAZE_TARGET);
        assert_eq!(s.remove_all_target_selections().0, STANDING | BIT_ACTIVE | BIT_USED_PRO);
    }
}
