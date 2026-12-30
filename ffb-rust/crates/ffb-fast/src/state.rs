//! The game state outside the player board (FAST_CORE_SPEC §4.4): game scalars, ball, turn data
//! of both teams, the acting player.
//!
//! Each field cites the model field it re-expresses (`docs/fast/state.md`, F2.6). Player ids
//! are slots; `NO_SLOT` stands for the engine's `None`. Fields the inventory classes as display
//! or never read on a live path are left out, except `TurnData.turn_started`, which the
//! engine's state string prints.
//!
//! `Position` derives `PartialEq` and `Debug`: the bridge builds one from the engine's `Game`
//! at a decision and compares it with the fast engine's own, field by field (F3.7).

use crate::board::{Board, Slot, NO_SLOT, TEAM_SLOTS};
use crate::enums::{GameStatus, LeaderState, PlayerAction, SkillId, TurnMode, Weather};
use crate::geom::Coord;
pub use crate::players::Players;
use crate::props::{skill_props, Prop, PropSet};
use crate::pstate::PState;

/// A set of skills by `SkillId` number (204 ids).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct SkillSet(pub [u64; 4]);

impl SkillSet {
    pub const EMPTY: SkillSet = SkillSet([0; 4]);

    #[inline]
    pub const fn has(&self, s: SkillId) -> bool {
        self.0[s as usize >> 6] >> (s as usize & 63) & 1 == 1
    }

    #[inline]
    pub fn insert(&mut self, s: SkillId) {
        self.0[s as usize >> 6] |= 1 << (s as usize & 63);
    }

    #[inline]
    pub fn remove(&mut self, s: SkillId) {
        self.0[s as usize >> 6] &= !(1 << (s as usize & 63));
    }

    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.0[0] | self.0[1] | self.0[2] | self.0[3] == 0
    }

    #[inline]
    pub const fn intersects(&self, o: &SkillSet) -> bool {
        (self.0[0] & o.0[0]) | (self.0[1] & o.0[1]) | (self.0[2] & o.0[2]) | (self.0[3] & o.0[3]) != 0
    }
}

/// The skills a player's used set can hold, by bit (F15 round 3): first the skills whose
/// usage type is not `REGULAR` (`props::SKILLS_USAGE_REGULAR`; the steps keep a regular skill
/// in the activation's set), then the regular skills the engines mark used by name, then
/// regular skills the engines mark through a property or a choice. 127 entries; bit 127 is
/// [`UsedSet::OVERFLOW`].
pub const USED_ORDER: [SkillId; 127] = {
    use SkillId::*;
    [
        SureFeet, Swoop, BrutalBlock, BurstOfSpeed, ConsummateProfessional, DwarfenScourge,
        ExcuseMeAreYouAZoat, FrenziedRush, GhostlyFlames, Incorporeal, LordOfChaos, MasterAssassin,
        MesmerizingDance, PumpUpTheCrowd, PutridRegurgitation, TheBallista, ThenIStartedBlastin,
        WhirlingDervish, WisdomOfTheWhiteDwarf, Yoink, BalefulHex, LookIntoMyEyes, Slayer,
        ToxinConnoisseur, Dodge, Leader, LoneFouler, Pro, BlastinSolvesEverything, DwarvenScourge,
        KrumpAndSmash, MesmerisingDance, SlashingNails, WoodlandFury, AllYouCanEat, BeerBarrelBash,
        BlackInk, BoundingLeap, CatchOfTheDay, CrushingBlow, FuriousOutburst, FuryOfTheBloodGod,
        GoredByTheBull, HalflingLuck, IllCarryYou, Indomitable, Kaboom, KickEmWhileTheyReDown,
        MaximumCarnage, OldPro, PrimalSavagery, QuickBite, RaidingParty, Ram, SavageBlow,
        SavageMauling, ShotToNothing, StarOfTheShow, StrongPassingGame, SwiftAsTheBreeze, TastyMorsel,
        TheFlashingBlade, ThinkingMansTroll, Treacherous, ViciousVines, WatchOut, DwarfenGrit, Block,
        Catch, Dauntless, Horns, JumpUp, Pass, Sprint, SureHands, AnimalSavagery, Animosity,
        Bombardier, BoneHead, Brawler, BreakTackle, BreatheFire, Chainsaw, HitAndRun, HypnoticGaze,
        Leap, PilingOn, ProjectileVomit, ReallyStupid, Stab, BlastIt, TwoForOne, IronHardSkin,
        SafePass, UnchannelledFury, AlwaysHungry, BloodLust, Frenzy, TakeRoot, WildAnimal, Bullseye,
        Hatred, Juggernaut, Kick, Punt, BlindRage, IllBeBack, UnstoppableMomentum, SquigRage,
        SteadyFooting, Fumblerooskie, Fumblerooski, PickMeUp, Shadowing, DivingTackle, SideStep,
        Sidestep, Trickster, Grab, SneakyGit, QuickFoul, PutTheBootIn, Taunt, GiveAndGo,
        ViolentInnovator, MultipleBlock, PileDriver,
    ]
};

/// By `SkillId` number its bit in a [`UsedSet`]; [`NO_USED_BIT`] for a skill of none.
pub const USED_BIT: [u8; SkillId::COUNT] = {
    let mut t = [NO_USED_BIT; SkillId::COUNT];
    let mut i = 0;
    while i < USED_ORDER.len() {
        assert!(t[USED_ORDER[i] as usize] == NO_USED_BIT, "a skill twice in USED_ORDER");
        t[USED_ORDER[i] as usize] = i as u8;
        i += 1;
    }
    t
};

/// [`USED_BIT`] of a skill no used set holds.
pub const NO_USED_BIT: u8 = 0xFF;

/// `Player.used_skills` of one player, in 16 bytes (F15 round 3: a [`SkillSet`] per slot was
/// 2,048 of the position's bytes). Bit [`USED_BIT`]`[s]` for skill `s`. A skill without a bit
/// is not expected to be marked used: marking one sets [`UsedSet::OVERFLOW`] (and fails a
/// debug build), and the bridge refuses to convert an engine set holding one.
#[derive(Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct UsedSet(pub [u64; 2]);

impl UsedSet {
    pub const EMPTY: UsedSet = UsedSet([0; 2]);
    /// Bit 127: a skill without a bit was marked used.
    pub const OVERFLOW: u32 = 127;

    #[inline]
    pub const fn has(&self, s: SkillId) -> bool {
        let b = USED_BIT[s as usize] as usize;
        b != NO_USED_BIT as usize && self.0[b >> 6] >> (b & 63) & 1 == 1
    }

    #[inline]
    pub fn insert(&mut self, s: SkillId) {
        let mut b = USED_BIT[s as usize] as u32;
        if b == NO_USED_BIT as u32 {
            debug_assert!(false, "{s:?} has no used-set bit (state::USED_ORDER)");
            b = Self::OVERFLOW;
        }
        self.0[(b >> 6) as usize] |= 1 << (b & 63);
    }

    #[inline]
    pub fn remove(&mut self, s: SkillId) {
        let b = USED_BIT[s as usize] as usize;
        if b != NO_USED_BIT as usize {
            self.0[b >> 6] &= !(1 << (b & 63));
        }
    }

    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.0[0] | self.0[1] == 0
    }

    /// The set holding the skills of `s` that have a bit (the others are dropped).
    pub const fn of_lossy(s: &SkillSet) -> UsedSet {
        let mut u = UsedSet::EMPTY;
        let mut i = 0;
        while i < USED_ORDER.len() {
            if s.has(USED_ORDER[i]) {
                u.0[i >> 6] |= 1 << (i & 63);
            }
            i += 1;
        }
        u
    }

    /// The same skills as `s`; `None` when `s` holds a skill without a bit.
    pub fn of(s: &SkillSet) -> Option<UsedSet> {
        let u = UsedSet::of_lossy(s);
        (u.to_set() == *s).then_some(u)
    }

    /// The skills as a [`SkillSet`] (without [`UsedSet::OVERFLOW`]).
    pub fn to_set(&self) -> SkillSet {
        let mut s = SkillSet::EMPTY;
        for (i, k) in USED_ORDER.iter().enumerate() {
            if self.0[i >> 6] >> (i & 63) & 1 == 1 {
                s.insert(*k);
            }
        }
        s
    }

    /// `self` without the skills of `mask` (`mask` built by [`UsedSet::of_lossy`]).
    #[inline]
    pub fn remove_all(&mut self, mask: &UsedSet) {
        self.0[0] &= !mask.0[0];
        self.0[1] &= !mask.0[1];
    }
}

impl std::fmt::Debug for UsedSet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut l = f.debug_set();
        for (i, k) in USED_ORDER.iter().enumerate() {
            if self.0[i >> 6] >> (i & 63) & 1 == 1 {
                l.entry(k);
            }
        }
        if self.0[1] >> 63 & 1 == 1 {
            l.entry(&"OVERFLOW");
        }
        l.finish()
    }
}

/// `TurnData` flags, one bit each.
pub mod td {
    pub const FIRST_TURN_AFTER_KICKOFF: u16 = 1 << 0;
    pub const TURN_STARTED: u16 = 1 << 1;
    pub const BLITZ_USED: u16 = 1 << 2;
    pub const FOUL_USED: u16 = 1 << 3;
    pub const REROLL_USED: u16 = 1 << 4;
    pub const HAND_OVER_USED: u16 = 1 << 5;
    pub const PASS_USED: u16 = 1 << 6;
    pub const TTM_USED: u16 = 1 << 7;
    pub const KTM_USED: u16 = 1 << 8;
    pub const BOMB_USED: u16 = 1 << 9;
    pub const SECURE_THE_BALL_USED: u16 = 1 << 10;
    pub const PUNT_USED: u16 = 1 << 11;
    pub const COACH_BANNED: u16 = 1 << 12;
}

/// What the rules read of `TurnData.inducement_set`, one bit each (`TurnData::inducements`).
/// The bits change only where an inducement is bought, granted (the Throw a Rock prayer) or
/// used (the Wizard, Weather Mage and Throw a Rock steps, a mascot re-roll); of that the mascot
/// re-roll (`reroll::named`), the Wizard (`steps::wizard`, with `TurnData::wizards` and
/// `rocks`) and the Weather Mage (`steps::weather_mage`) are ported.
pub mod ind {
    /// An inducement with usage SPELL or THROW_ROCK has a use left (`wizard`, `throwARock`).
    pub const SPELL_OR_ROCK: u8 = 1 << 0;
    /// An inducement with usage CHANGE_WEATHER has a use left (`weatherMage`).
    pub const WEATHER: u8 = 1 << 1;
    /// An inducement with usage KNOCKOUT_RESERVE has a use left (the Bretonnian Pastries,
    /// `knockout_reserve_service::available_inducement`).
    pub const KNOCKOUT_RESERVE: u8 = 1 << 2;
    /// An inducement with usage CONDITIONAL_REROLL has a use left (the Team Mascot,
    /// `RollMechanic::is_mascot_available`). Read by `reroll::offer`; a mascot is used only
    /// through a named re-roll source, which clears the bit (the bridge refuses a team with more
    /// than one mascot use left).
    pub const MASCOT: u8 = 1 << 3;
    /// An inducement with usage RESETUP_D3_PLAYERS has a use left (Dwarfen Wisdom,
    /// `StepDwarfenWisdom`).
    pub const RESETUP: u8 = 1 << 4;
    /// The set holds an inducement with usage REROLL_CHEERING_FANS (`for_usage(..).is_some()`,
    /// the Cheering Fans kick-off result).
    pub const REROLL_CHEERING_FANS: u8 = 1 << 5;
    /// The set holds an inducement with usage CONDITIONAL_REROLL (`for_usage(..).is_some()`);
    /// its uses, which `start_half` resets, are not held.
    pub const CONDITIONAL_REROLL: u8 = 1 << 6;
    /// An inducement with usage REGENERATION has a use left (a Mortuary Assistant, a Plague
    /// Doctor: `StepApothecary::regeneration_inducement_type`). Read by the Apothecary step
    /// after a failed Regeneration roll; the offer itself is not ported.
    pub const REGENERATION: u8 = 1 << 7;
}

/// `ffb-model` `TurnData`, the rules fields. Of the inducement set only the `ind::*` bits are
/// held; the rest joins with F12.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TurnData {
    pub turn_nr: i16,
    pub rerolls: i8,
    pub single_use_rerolls: i8,
    pub rerolls_brilliant_coaching_one_drive: i8,
    pub reroll_show_star_one_drive: i8,
    pub rerolls_pump_up_the_crowd_one_drive: i8,
    pub apothecaries: i8,
    pub wandering_apothecaries: i8,
    pub plague_doctors: i8,
    pub leader_state: LeaderState,
    /// The `td::*` bits.
    pub flags: u16,
    /// `acted_player_ids` as a bit per team slot (the engine only asks `contains`).
    pub acted: u32,
    /// The `ind::*` bits.
    pub inducements: u8,
    /// `blitzing_player_id`: the acting player when the blitz of the turn was used up
    /// (`TurnData::set_blitz_used`), `NO_SLOT` for none. No rule reads it; it is carried so the
    /// two engines can be compared.
    pub blitzing: Slot,
    /// `inducement_set.value(Usage::STEAL_REROLL)`: the team's Master Chefs.
    pub chefs: i8,
    /// `inducement_set.value(Usage::AVOID_BAN)`: the team's bribes (Get the Ref adds one).
    pub bribes: i8,
    /// `uses` of the team's AVOID_BAN inducement (the bribes used up): the uses left are
    /// `max(0, bribes - bribes_used)` (`Inducement::get_uses_left`). -1: the set does not hold
    /// its bribes as the one inducement "bribes" (several AVOID_BAN inducements, one of another
    /// name, a "bribes" without the usage); `StepBribes` is unported then where it asks for a
    /// bribe.
    pub bribes_used: i8,
    /// `inducement_set.value(Usage::ADD_TO_ARGUE_ROLL)`: what a Biased Referee adds to the
    /// argue-the-call roll.
    pub argue_bonus: i8,
    /// The uses left of the inducement with usage REROLL_ARGUE (Bribery and Corruption), 0
    /// without one.
    pub bribery_left: i8,
    /// `inducement_set.value(Usage::ADD_CHEERLEADER)` and `value(Usage::ADD_COACH)`.
    pub add_cheerleaders: i8,
    pub add_coaches: i8,
    /// `cheering_fans_block_assist`.
    pub cheering_fans_block_assist: i8,
    /// What a knock-out recovery roll adds: `inducement_set.value(Usage::KNOCKOUT_RECOVERY)` +
    /// `value(Usage::ADD_TO_KO_RECOVERY)`.
    pub ko_recovery_bonus: i8,
    /// The uses left of the team's inducement "wizard" (the one type with usage SPELL), -1 when
    /// the set does not hold it (`StepWizard` casts only with the type in the set, whatever its
    /// uses).
    pub wizards: i8,
    /// The uses left of the team's inducement "throwARock" (the one type with usage
    /// THROW_ROCK), 0 without one. With `wizards` it says whether `ind::SPELL_OR_ROCK` stays
    /// set when a wizard is used.
    pub rocks: i8,
    /// `inducement_set.value(Usage::SPOT_FOUL)`: the team's Biased Referees, whose dice the
    /// referee of an opponent's foul rolls (`sneaky_git_behaviour::referee`).
    pub biased_refs: i8,
    /// The uses left of the team's "mortuaryAssistant" and of its "plagueDoctor", the types
    /// with usage REGENERATION (0 without one): what `StepApothecary` offers after a failed
    /// Regeneration roll (WAIT_FOR_IGOR_USE, the Mortuary Assistant first) and spends. With
    /// them `ind::REGENERATION` is "either above 0".
    pub mortuary_left: i8,
    pub plague_regen_left: i8,
    /// The uses left of the team's "bretonnianPastries" (the one type with usage
    /// KNOCKOUT_RESERVE), 0 without one: what `StepApothecary` offers after a knock-out and
    /// spends (12-26). With it `ind::KNOCKOUT_RESERVE` is "above 0".
    pub pastries_left: i8,
}

impl TurnData {
    #[inline]
    pub const fn flag(&self, bit: u16) -> bool {
        self.flags & bit != 0
    }

    #[inline]
    pub fn set_flag(&mut self, bit: u16, v: bool) {
        if v {
            self.flags |= bit;
        } else {
            self.flags &= !bit;
        }
    }

    /// `acted_player_ids.contains`.
    #[inline]
    #[cfg(test)]
    pub const fn has_acted(&self, s: Slot) -> bool {
        self.acted >> (s as usize % TEAM_SLOTS) & 1 == 1
    }

    /// `if !acted_player_ids.contains(id) { push(id) }`.
    #[inline]
    pub fn mark_acted(&mut self, s: Slot) {
        self.acted |= 1 << (s as usize % TEAM_SLOTS);
    }
}

/// `ActingPlayer` flags, one bit each, in the order of the model struct.
pub mod ap {
    pub const GOES_FOR_IT: u32 = 1 << 0;
    pub const STANDING_UP: u32 = 1 << 1;
    pub const TOOK_SQUARE: u32 = 1 << 2;
    pub const JUMPING: u32 = 1 << 3;
    pub const JUMPS_WITHOUT_MODIFIERS: u32 = 1 << 4;
    pub const HAS_JUMPED: u32 = 1 << 5;
    pub const WAS_PRONE: u32 = 1 << 6;
    pub const HAS_FOULED: u32 = 1 << 7;
    pub const HELD_IN_PLACE: u32 = 1 << 8;
    pub const HAS_MOVED: u32 = 1 << 9;
    pub const HAS_BLOCKED: u32 = 1 << 10;
    pub const SUFFERING_BLOOD_LUST: u32 = 1 << 11;
    pub const BLOOD_LUST_DISCARDS_MOVE_STACK: u32 = 1 << 12;
    pub const MOVE_STACK_AT_SELECTION: u32 = 1 << 13;
    pub const MOVE_AFTER_FOUL: u32 = 1 << 14;
    pub const FORGONE: u32 = 1 << 15;
    pub const FELL_FROM_RUSH: u32 = 1 << 16;
    pub const HAS_TRIGGERED_EFFECT: u32 = 1 << 17;
    pub const DODGING: u32 = 1 << 18;
    pub const HAS_FED: u32 = 1 << 19;
    pub const HAS_PASSED: u32 = 1 << 20;
    pub const SUFFERING_ANIMOSITY: u32 = 1 << 21;
    pub const MUST_COMPLETE_ACTION: u32 = 1 << 22;
    pub const FUMBLEROOSKIE_PENDING: u32 = 1 << 23;
    pub const AWAITING_ACTION_DECLARATION: u32 = 1 << 24;

    /// `ActingPlayer::has_acted` as StepInitSelecting computes it: moved, fouled, blocked,
    /// passed, triggered an effect, or forgone.
    pub const ACTED: u32 = HAS_MOVED | HAS_FOULED | HAS_BLOCKED | HAS_PASSED | HAS_TRIGGERED_EFFECT | FORGONE;
}

/// `ffb-model` `ActingPlayer`. Not yet carried (a position with it set is not entered):
/// `initial_adjacent_partner_ids`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Acting {
    pub slot: Slot,
    pub action: Option<PlayerAction>,
    pub current_move: i16,
    pub strength: i16,
    pub old_state: Option<PState>,
    /// The `ap::*` bits.
    pub flags: u32,
    pub used_skills: SkillSet,
    /// `skills_granted_by`: the one form it takes in BB2025, `{Wisdom of the White Dwarf:
    /// [acting player, target]}` (`StepWisdomOfTheWhiteDwarf` adds both), held as the target's
    /// slot; `NO_SLOT` for an empty ledger.
    pub wisdom_target: Slot,
}

impl Acting {
    /// `ActingPlayer::default()` / `clear()`.
    pub const NONE: Acting = Acting {
        slot: NO_SLOT,
        action: None,
        current_move: 0,
        strength: 0,
        old_state: None,
        flags: 0,
        used_skills: SkillSet::EMPTY,
        wisdom_target: NO_SLOT,
    };

    #[inline]
    pub const fn flag(&self, bit: u32) -> bool {
        self.flags & bit != 0
    }

    #[inline]
    pub fn set_flag(&mut self, bit: u32, v: bool) {
        if v {
            self.flags |= bit;
        } else {
            self.flags &= !bit;
        }
    }
}

/// Stat indices of [`PlayerData::stats`] (the model's `STAT_MA..STAT_AV`).
pub mod stat {
    pub const MA: usize = 0;
    pub const ST: usize = 1;
    pub const AG: usize = 2;
    pub const PA: usize = 3;
    pub const AV: usize = 4;
}

/// What the rules read of one `Player` (F3.2). Stats are the model's `*_with_modifiers()`
/// values: whoever changes a temporary modifier writes the new value here.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PlayerData {
    /// MA, ST, AG, PA, AV with modifiers.
    pub stats: [i8; 5],
    /// `Player.agility`, without the temporary modifiers: the pick-up roll reads it
    /// (`pickup_modifier_selection_service::minimum_roll`). [`PlayerData::new`] sets it to the
    /// agility of `stats`; a player with a temporary agility modifier gets it written after.
    pub base_agility: i8,
    /// `Player.strength`, without the temporary modifiers: the Dauntless roll reads the
    /// attacker's (`DauntlessBehaviour`). [`PlayerData::new`] sets it to the strength of
    /// `stats`; the bridge writes the player's own.
    pub base_strength: i8,
    /// `all_skill_ids()`: starting, extra and temporary skills. (`Player.used_skills` is
    /// `Position::used`: it changes during play, this struct does not.)
    skills: SkillSet,
    /// `Player.temporary_properties`: properties granted without a skill.
    temp_props: PropSet,
    /// The properties of `skills` and `temp_props` together (kept by the setters).
    props: PropSet,
    /// The player holds the enhancement "Granted by Wisdom of the White Dwarf"
    /// (`has_active_enhancement`). Enhancement sources are not carried yet; code that would
    /// remove this one reports itself unported.
    pub wisdom_granted: bool,
    /// `Player::get_skill_value_int(SkillId::MightyBlow, 1)`: the value of the player's Mighty
    /// Blow, 1 without a value (and without the skill).
    pub mighty_blow: i8,
    /// `Player::get_skill_value_int(SkillId::BloodLust, 2)`: the value of the player's Blood
    /// Lust, 2 without a value (and without the skill).
    pub blood_lust: i8,
    /// `Player.is_lineman`: the position carries the LINEMAN keyword (a swarmer for the setup
    /// check of the bb2025 `SetupMechanic`). [`PlayerData::new`] sets it to false.
    pub lineman: bool,
    /// `Player::get_skill_int_value(hasToRollToUseTeamReroll)`: the minimum of the Loner roll
    /// (`RollMechanic::minimum_loner_roll`), 0 without a value (and without the skill).
    pub loner: i8,
    /// `Player::niggling_injury_count`: what the casualty roll adds for the player's niggling
    /// injuries (`CasualtyModifierFactory`).
    pub niggling: i8,
    /// The keywords of the player's position a seriously injured opponent can get even with
    /// (`Keyword::is_can_get_even_with`, the first half of `getting_even_keywords`): a bit per
    /// keyword (`keyword`: the official ones by their place in the order of the keywords, then
    /// the custom keywords of the match), and [`keyword::UNHELD`] when the position has one
    /// that is not held.
    pub get_even: u64,
    /// The keywords the player hates (the second half of `getting_even_keywords`): the values
    /// of his Hatred skill, his own and the temporary ones, apart from the hatred gained by
    /// Getting Even in this game (`Scalars::overlay`, `ov::HATRED`). 0 for a player without the
    /// property `canRerollSingleSkull`. Bits as in `get_even`; a keyword no player of the
    /// match has has none (it takes nothing away).
    pub hates: u64,
    /// What the block's Hatred re-roll reads of the player as the attacker
    /// (`evaluateHatredAvailability` of StepBlockRoll and StepBlockRollMultiple): the value of
    /// his skill with `canRerollSingleSkull`, without the temporary ones, in lower case, holds
    /// the defender's keyword (its lower-case name) as a substring. Bits as in `get_even`: the
    /// official keywords and the held custom keywords of the match whose name the value holds,
    /// and [`keyword::UNHELD`] for any non-empty value (a keyword that is not held could be in
    /// it: [`PlayerData::hatred_of`]). 0 without such a skill or with an empty value.
    pub hatred: u64,
    /// The keywords of the player's position, each as `Keyword::for_name` reads it: bits as in
    /// `get_even`, with [`keyword::UNHELD`] for one that is not held. What
    /// `SkillMechanic::animosity_exists` reads of the catcher.
    pub keywords: u64,
    /// The values of the player's skill with `hasToRollToPassBallOn` (Animosity), his own (or
    /// "all" without one) and the temporary ones, each split on ';' and read by
    /// `Keyword::for_name`: bits as in `get_even` ([`keyword::UNHELD`]: a value that is not
    /// held while the match has more custom keywords than are held). 0 without the skill.
    pub animosity: u64,
    /// One of those values is "all" (any case): the roll is made for every catcher. False
    /// without the skill.
    pub animosity_all: bool,
    /// `Player.passing != 0`, the stat without modifiers: the throw team-mate roll's
    /// `player_can_pass`. [`PlayerData::new`] sets it from the passing of `stats`; the bridge
    /// writes the player's own.
    pub can_pass: bool,
    /// `Player.is_thrall`: a team-mate a hungry player may feed on
    /// (`UtilPlayer::find_adjacent_players_to_feed_on`). [`PlayerData::new`] sets it to false.
    pub thrall: bool,
    /// `Player.player_type == PlayerType::Star`: an opponent a hungry player with
    /// `canBiteOpponents` may not feed on (`FeedingVictimService::find_opponents_to_feed_on`),
    /// and a player the bb2025 prayer `PlayerSelector` passes over. [`PlayerData::new`] sets it
    /// to false.
    pub star: bool,
    /// `Player::get_skill_int_value(getsSentOffAtEndOfDrive)`: the penalty value of the
    /// player's secret weapon (`StepEndTurn::report_secret_weapons_used` rolls 2d6 against it
    /// when it is above 0), 0 without a value (and without the skill).
    pub weapon_penalty: i8,
    /// The value of the player's own Working in Tandem (`skill_value_excluding_temporary_ones`,
    /// the skill with `canPassToPartnerWithNoModifiers`), as [`tandem`] reads it: what
    /// `UtilPlayer::is_passing_to_partner` asks of the thrower ("pass") and of the target
    /// ("block"). [`tandem::NONE`] without a value (and without the skill).
    pub tandem: u8,
}

/// [`PlayerData::tandem`]: the value of Working in Tandem, compared ignoring case.
pub mod tandem {
    /// No value, or no such skill of the player's own.
    pub const NONE: u8 = 0;
    pub const PASS: u8 = 1;
    pub const BLOCK: u8 = 2;
    /// Another value.
    pub const OTHER: u8 = 3;

    /// The role of a value.
    pub fn of(value: Option<&str>) -> u8 {
        match value {
            None => NONE,
            Some(v) if v.eq_ignore_ascii_case("pass") => PASS,
            Some(v) if v.eq_ignore_ascii_case("block") => BLOCK,
            Some(_) => OTHER,
        }
    }
}

/// The Intensive Training count of a player (`players::Hires::trainable_slots`: how many skills
/// Intensive Training would offer him without his temporary skills) from which it surely offers
/// a skill after the prayers of a pre-game: each gives a player at most one skill, which takes
/// at most itself and the skills it conflicts with off the list. The fast core reads only
/// whether the count is 0 (a gain gives none back) or at least this.
pub const TRAINABLE_SURE: u8 = 8;

impl PlayerData {
    pub const EMPTY: PlayerData = PlayerData {
        can_pass: false,
        thrall: false,
        star: false,
        weapon_penalty: 0,
        tandem: tandem::NONE,
        lineman: false,
        loner: 0,
        niggling: 0,
        get_even: 0,
        hates: 0,
        hatred: 0,
        keywords: 0,
        animosity: 0,
        animosity_all: false,
        stats: [0; 5],
        base_agility: 0,
        base_strength: 0,
        skills: SkillSet::EMPTY,
        temp_props: PropSet::EMPTY,
        props: PropSet::EMPTY,
        wisdom_granted: false,
        mighty_blow: 1,
        blood_lust: 2,
    };

    pub fn new(stats: [i8; 5], skills: SkillSet, temp_props: PropSet) -> PlayerData {
        let mut p = PlayerData {
            stats,
            base_agility: stats[stat::AG],
            base_strength: stats[stat::ST],
            skills,
            temp_props,
            props: PropSet::EMPTY,
            wisdom_granted: false,
            mighty_blow: 1,
            blood_lust: 2,
            lineman: false,
            loner: 0,
            niggling: 0,
            get_even: 0,
            hates: 0,
            hatred: 0,
            keywords: 0,
            animosity: 0,
            animosity_all: false,
            can_pass: stats[stat::PA] != 0,
            thrall: false,
            star: false,
            weapon_penalty: 0,
            tandem: tandem::NONE,
        };
        p.refresh();
        p
    }

    fn refresh(&mut self) {
        let mut props = self.temp_props;
        let mut i = 0;
        while i < SkillId::COUNT {
            let s = SkillId::ALL[i];
            if self.skills.has(s) {
                props.add(skill_props(s));
            }
            i += 1;
        }
        self.props = props;
    }

    #[inline]
    pub const fn skills(&self) -> &SkillSet {
        &self.skills
    }

    /// `hatredPresent` of `evaluateHatredAvailability` with this player as the attacker: one of
    /// the defender's keywords is in the value of his Hatred ([`PlayerData::hatred`]). `None`:
    /// not decided, a keyword of the defender that is not held could be.
    #[inline]
    pub const fn hatred_of(&self, defender: &PlayerData) -> Option<bool> {
        let both = self.hatred & defender.keywords;
        if both & !keyword::UNHELD != 0 {
            Some(true)
        } else if both & keyword::UNHELD != 0 {
            None
        } else {
            Some(false)
        }
    }

    #[inline]
    pub const fn temp_props(&self) -> &PropSet {
        &self.temp_props
    }

    /// `Player::has_skill`.
    #[inline]
    pub const fn has_skill(&self, s: SkillId) -> bool {
        self.skills.has(s)
    }

    /// `Player::has_skill_property_in(Rules::Bb2025, ..)`.
    #[inline]
    pub const fn has_prop(&self, p: Prop) -> bool {
        self.props.has(p)
    }

    /// `Player::has_unused_skill_property`: an unused skill with the property, or a temporary
    /// property grant. `used` is the player's own used skills (`Position::used` of his slot);
    /// [`Position::has_unused_prop`] asks by slot.
    pub fn has_unused_prop(&self, used: &UsedSet, p: Prop) -> bool {
        if self.temp_props.has(p) {
            return true;
        }
        if !self.props.has(p) {
            return false;
        }
        let mut i = 0;
        while i < SkillId::COUNT {
            let s = SkillId::ALL[i];
            if self.skills.has(s) && !used.has(s) && skill_props(s).has(p) {
                return true;
            }
            i += 1;
        }
        false
    }

    pub fn set_skills(&mut self, skills: SkillSet) {
        self.skills = skills;
        self.refresh();
    }

    pub fn set_temp_props(&mut self, temp_props: PropSet) {
        self.temp_props = temp_props;
        self.refresh();
    }
}

/// Game options the rules read, one bit each (`Scalars::options`). Fixed for a game.
pub mod opt {
    /// `divingTackleLeavingTzOnly`.
    pub const DIVING_TACKLE_LEAVING_TZ_ONLY: u32 = 1 << 0;
    /// `enableStallingCheck`.
    pub const ENABLE_STALLING_CHECK: u32 = 1 << 1;
    /// `standFirmNoDropOnFailedDodge`.
    pub const STAND_FIRM_NO_DROP_ON_FAILED_DODGE: u32 = 1 << 2;
    /// `askForKickAfterRoll` (the kick-off sequence then holds KickoffScatterRollAskAfter).
    pub const ASK_FOR_KICK_AFTER_ROLL: u32 = 1 << 3;
    /// `overtime`.
    pub const OVERTIME: u32 = 1 << 4;
    /// `overtimeKickOffResults` is "all" (the default).
    pub const OVERTIME_KICKOFF_ALL: u32 = 1 << 5;
    /// `enableGettingEven`.
    pub const ENABLE_GETTING_EVEN: u32 = 1 << 6;
    /// `endTurnWhenHittingAnyPlayerWithTtm`.
    pub const END_TURN_WHEN_HITTING_ANY_PLAYER_WITH_TTM: u32 = 1 << 7;
    /// `extraMvp`: two MVPs a team.
    pub const EXTRA_MVP: u32 = 1 << 8;
    /// `animalSavageryLashOutEndsActivation` (on unless the game stores "false").
    pub const SAVAGERY_LASH_OUT_ENDS_ACTIVATION: u32 = 1 << 9;
    /// `spikedBall`, or an active card with `droppedBallCausesArmourRoll`: a ball dropped onto
    /// a player stabs him (`StepCatchScatterThrowIn::handle_failed_catch`).
    pub const SPIKED_BALL: u32 = 1 << 10;
    /// `argueTheCall` (`StepBribes::ask_for_argue_the_call`).
    pub const ARGUE_THE_CALL: u32 = 1 << 11;
    /// `onlyOneBribePerSendOff` (`StepBribes::roll_bribes`).
    pub const ONLY_ONE_BRIBE_PER_SEND_OFF: u32 = 1 << 12;
    /// `grabCancelsSidestepDuringBlitz` (the Grab and Side Step hooks of `StepPushback`).
    pub const GRAB_CANCELS_SIDESTEP_DURING_BLITZ: u32 = 1 << 13;
    /// `clawDoesNotStack` (`InjuryTypeBlock::armour_roll`).
    pub const CLAW_DOES_NOT_STACK: u32 = 1 << 14;
    /// `mbStacksAgainstChainsaw` (`InjuryTypeBlock::armour_roll`).
    pub const MB_STACKS_AGAINST_CHAINSAW: u32 = 1 << 15;
    /// `allowSpecialBlocksWithBallAndChain` (`StepEndMoving::ask_for_block_kind`).
    pub const ALLOW_SPECIAL_BLOCKS_WITH_BALL_AND_CHAIN: u32 = 1 << 16;
    /// `allowSpecialActionsFromProne` (the throw team-mate test of a prone thrower in
    /// `StepEndMoving`).
    pub const ALLOW_SPECIAL_ACTIONS_FROM_PRONE: u32 = 1 << 17;
    /// `rightStuffCancelsTackle` is "true" (`StepBlockChoice`: `options.get(..) == Some("true")`).
    pub const RIGHT_STUFF_CANCELS_TACKLE: u32 = 1 << 18;
    /// `bombBouncesOnEmptySquares` is "true" (`get_option_with_default`, factory default "true":
    /// `StepInitBomb`, `StepRecheckExplodeSkill`).
    pub const BOMB_BOUNCES_ON_EMPTY_SQUARES: u32 = 1 << 19;
    /// `catchWorksForBombs` is "true" (`get_option_with_default`, default "false":
    /// `StepCatchScatterThrowIn`, the Catch re-roll of a bomb).
    pub const CATCH_WORKS_FOR_BOMBS: u32 = 1 << 20;
    /// `bombTeamMateKnockDownCausesTurnover` (`is_option_enabled`, default on:
    /// `StepSpecialEffect`).
    pub const BOMB_TEAM_MATE_KNOCK_DOWN_CAUSES_TURNOVER: u32 = 1 << 21;
    /// `bomberPlacedProneIgnoresTurnover` (`is_option_enabled`, default off:
    /// `StepSpecialEffect`).
    pub const BOMBER_PLACED_PRONE_IGNORES_TURNOVER: u32 = 1 << 22;
    /// `allowBrawlerOnBothBlocks` (`is_option_enabled`, default off: `StepBlockRoll`).
    pub const ALLOW_BRAWLER_ON_BOTH_BLOCKS: u32 = 1 << 23;
    /// `overtimeGoldenGoal` (`game.options.is_enabled`, default off: `touchdown_ends_game`,
    /// a touchdown in overtime ends the game).
    pub const OVERTIME_GOLDEN_GOAL: u32 = 1 << 24;
    /// `overtimeKickOffResults` is "randomBlitzOrSolidDefence" / "blitz" / "solidDefence"
    /// (`StepKickoffResultRoll`; none of the four bits: the kicking coach's dialog).
    pub const OVERTIME_KICKOFF_RANDOM: u32 = 1 << 26;
    pub const OVERTIME_KICKOFF_BLITZ: u32 = 1 << 27;
    pub const OVERTIME_KICKOFF_SOLID_DEFENCE: u32 = 1 << 28;
    /// `sneakyGitBanToKo` (`game.options.is_enabled`: the referee looks at a Sneaky Git's armour
    /// dice, `StepEjectPlayer` knocks him out instead of the ban).
    pub const SNEAKY_GIT_BAN_TO_KO: u32 = 1 << 29;
    /// `foulBonus` (`game.options.is_enabled`: `foul_armour_roll`'s Foul +1).
    pub const FOUL_BONUS: u32 = 1 << 30;
    /// `foulBonusOutsideTacklezone` (`game.options.is_enabled`: the Foul +1 of a fouler in no
    /// tackle zone).
    pub const FOUL_BONUS_OUTSIDE_TACKLEZONE: u32 = 1 << 31;
}

/// `Scalars::chainsaw_turnover`: the value of the option CHAINSAW_TURNOVER as
/// `StepBlockChainsaw` and `StepFoulChainsaw` compare it ("kickback" with `==`, the other two
/// ignoring case).
pub mod chainsaw_turnover {
    /// "kickback", the default.
    pub const KICKBACK: u8 = 0;
    /// "never", in any case.
    pub const NEVER: u8 = 1;
    /// "allAvBreaks", in any case.
    pub const ALL_AV_BREAKS: u8 = 2;
    /// Any other value (the steps are unported).
    pub const OTHER: u8 = 3;
}

/// `Pregame::flags` bits.
pub mod pg {
    /// The option `inducementsAlwaysUseTreasury`.
    pub const ALWAYS_USE_TREASURY: u16 = 1 << 0;
    /// The option `inducementsAllowUnderdogSpending` (on by default).
    pub const ALLOW_UNDERDOG_SPENDING: u16 = 1 << 1;
    /// The home / the away team has the special rule Bribery and Corruption (`<< 1` for away).
    pub const BRIBERY_AND_CORRUPTION_HOME: u16 = 1 << 2;
    pub const BRIBERY_AND_CORRUPTION_AWAY: u16 = 1 << 3;
    /// The option `inducementPrayersAvailableForUnderdog` (on by default).
    pub const PRAYERS_FOR_UNDERDOG: u16 = 1 << 4;
    /// The home / the away team's inducement set holds an inducement with usage ADD_LINEMEN
    /// (`StepRiotousRookies`). Not fixed: it is what the sets hold (a purchase of
    /// `riotousRookies` adds one, `steps::buy_inducements`).
    pub const ADD_LINEMEN_HOME: u16 = 1 << 5;
    pub const ADD_LINEMEN_AWAY: u16 = 1 << 6;
    /// `StepPrayers` draws roll 8 for every prayer (the server revision has
    /// PRAYER_BLESSING_OF_NUFFLE and not PRAYER_ROLL_NOT_HARD_CODED).
    pub const PRAYER_ROLL_8: u16 = 1 << 7;
    /// Roll 8 of the prayer table is Blessing of Nuffle (one random player gains Pro), not the
    /// Blessed Statue of Nuffle (a player dialog): the server revision has
    /// PRAYER_BLESSING_OF_NUFFLE (`Prayers::new_at`).
    pub const BLESSING_OF_NUFFLE: u16 = 1 << 8;
    /// With `ADD_LINEMEN_*`: the inducement's value is above 1 (`StepRiotousRookies` hires a
    /// batch per value; [`add_linemen_value`]).
    pub const ADD_LINEMEN_MORE_HOME: u16 = 1 << 9;
    pub const ADD_LINEMEN_MORE_AWAY: u16 = 1 << 10;
    /// With `ADD_LINEMEN_MORE_*` (12-26): the value is 3, not 2.
    pub const ADD_LINEMEN_THIRD_HOME: u16 = 1 << 11;
    pub const ADD_LINEMEN_THIRD_AWAY: u16 = 1 << 12;
    /// With `ADD_LINEMEN_MORE_*`: a value above 3 (unported).
    pub const ADD_LINEMEN_BEYOND_HOME: u16 = 1 << 13;
    pub const ADD_LINEMEN_BEYOND_AWAY: u16 = 1 << 14;

    /// The `ADD_LINEMEN_*` bits of a team (`home`) whose set holds an ADD_LINEMEN inducement
    /// of `value` (`hire_riotous_rookies` hires `value` batches; 0 hires none).
    pub const fn add_linemen_bits(home: bool, value: i32) -> u16 {
        let (bit, more, third, beyond) = if home {
            (ADD_LINEMEN_HOME, ADD_LINEMEN_MORE_HOME, ADD_LINEMEN_THIRD_HOME, ADD_LINEMEN_BEYOND_HOME)
        } else {
            (ADD_LINEMEN_AWAY, ADD_LINEMEN_MORE_AWAY, ADD_LINEMEN_THIRD_AWAY, ADD_LINEMEN_BEYOND_AWAY)
        };
        match value {
            i32::MIN..=0 => 0,
            1 => bit,
            2 => bit | more,
            3 => bit | more | third,
            _ => bit | more | beyond,
        }
    }

    /// The value of team `t`'s ADD_LINEMEN inducement (0: none); `None`: above 3.
    pub const fn add_linemen_value(flags: u16, t: usize) -> Option<u32> {
        let (bit, more, third, beyond) = if t == 0 {
            (ADD_LINEMEN_HOME, ADD_LINEMEN_MORE_HOME, ADD_LINEMEN_THIRD_HOME, ADD_LINEMEN_BEYOND_HOME)
        } else {
            (ADD_LINEMEN_AWAY, ADD_LINEMEN_MORE_AWAY, ADD_LINEMEN_THIRD_AWAY, ADD_LINEMEN_BEYOND_AWAY)
        };
        if flags & bit == 0 {
            Some(0)
        } else if flags & more == 0 {
            Some(1)
        } else if flags & beyond != 0 {
            None
        } else if flags & third != 0 {
            Some(3)
        } else {
            Some(2)
        }
    }
}

/// What the pre-game steps read that no other step does (`StepBuyInducements`,
/// `StepRiotousRookies`, `StepPrayers`). Fixed for a game but for `pg::ADD_LINEMEN_*`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Pregame {
    /// `team.team_value`, home, away.
    pub team_value: [i32; 2],
    /// `team.treasury`.
    pub treasury: [i32; 2],
    /// `game_result.{home,away}.petty_cash_from_tv_diff`.
    pub petty_cash_from_tv_diff: [i32; 2],
    /// `minimum_inducement_cost(game, team)`.
    pub min_inducement_cost: [i32; 2],
    /// The option `freeInducementCash`.
    pub free_cash: i32,
    /// The team value a free prayer of `StepPrayers` costs (`inducementPrayersCost`, the
    /// default when it is not above 0); 0 when the step grants none (the option set to 0 or
    /// less, `PRAYER_COST_ZERO_SKIPS`).
    pub prayers_cost: i32,
    /// The `pg::*` bits.
    pub flags: u16,
    /// Per team (home, away) and inducement type (`ity::NAMES`) what `StepBuyInducements`
    /// charges for one (`inducementCosts`: the option of `getActualCostId(team)`, 0 for a type
    /// without one) in thousands; [`ity::UNHELD`] for a cost that is no whole thousand, does not
    /// fit, or a type the game's collection does not have.
    pub costs: [[u16; ity::N]; 2],
}

impl Pregame {
    pub const BLANK: Pregame = Pregame {
        team_value: [0; 2],
        treasury: [0; 2],
        petty_cash_from_tv_diff: [0; 2],
        min_inducement_cost: [0; 2],
        free_cash: 0,
        prayers_cost: 50_000,
        flags: pg::ALLOW_UNDERDOG_SPENDING | pg::PRAYERS_FOR_UNDERDOG,
        costs: [[ity::UNHELD; ity::N]; 2],
    };
}

/// The inducement types of the BB2025 collection at the newest server revision
/// (`InducementTypeFactory::all_types_in(Bb2025)`, sorted by name), by index: what a purchase
/// (`act::BUY_INDUCEMENTS`) names and [`Pregame::costs`] prices.
pub mod ity {
    pub const NAMES: &[&str] = &[
        "biasedRef",
        "bloodweiserBabes",
        "bretonnianPastries",
        "briberyAndCorruption",
        "bribes",
        "bugmansXXXXXX",
        "dwarfenWisdom",
        "extraTeamTraining",
        "halflingMasterChef",
        "infamousStaff",
        "josefBugman",
        "mercenaries",
        "mortuaryAssistant",
        "partTimeCoach",
        "plagueDoctor",
        "prayers",
        "riotousRookies",
        "starPlayers",
        "teamMascot",
        "tempCheerleader",
        "throwARock",
        "wanderingApothecaries",
        "weatherMage",
        "wizard",
    ];
    pub const N: usize = 24;
    pub const BIASED_REF: usize = 0;
    pub const BLOODWEISER_BABES: usize = 1;
    pub const BRETONNIAN_PASTRIES: usize = 2;
    pub const BRIBERY_AND_CORRUPTION: usize = 3;
    pub const BRIBES: usize = 4;
    pub const BUGMANS_XXXXXX: usize = 5;
    pub const DWARFEN_WISDOM: usize = 6;
    pub const EXTRA_TEAM_TRAINING: usize = 7;
    pub const HALFLING_MASTER_CHEF: usize = 8;
    pub const INFAMOUS_STAFF: usize = 9;
    pub const JOSEF_BUGMAN: usize = 10;
    pub const MERCENARIES: usize = 11;
    pub const MORTUARY_ASSISTANT: usize = 12;
    pub const PART_TIME_COACH: usize = 13;
    pub const PLAGUE_DOCTOR: usize = 14;
    pub const PRAYERS: usize = 15;
    pub const RIOTOUS_ROOKIES: usize = 16;
    pub const STAR_PLAYERS: usize = 17;
    pub const TEAM_MASCOT: usize = 18;
    pub const TEMP_CHEERLEADER: usize = 19;
    pub const THROW_A_ROCK: usize = 20;
    pub const WANDERING_APOTHECARIES: usize = 21;
    pub const WEATHER_MAGE: usize = 22;
    pub const WIZARD: usize = 23;
    /// A cost [`super::Pregame::costs`] does not hold.
    pub const UNHELD: u16 = u16::MAX;

    /// The index of a type name.
    pub fn of_name(name: &str) -> Option<usize> {
        NAMES.iter().position(|n| *n == name)
    }
}

/// One `MoveSquare`: a square the acting player may step to, with the minimum dodge roll and
/// the minimum rush roll (0 = no roll).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct MoveSq {
    pub c: Coord,
    pub dodge: u8,
    pub gfi: u8,
}

/// `FieldModel.move_squares`. The engine keys them by coordinate and never reads their order;
/// here they stand in the order they were added, and [`MoveSquares::sorted`] gives the form to
/// compare.
#[derive(Clone, Copy, Debug)]
pub struct MoveSquares {
    n: u8,
    sq: [MoveSq; MoveSquares::CAP],
}

impl MoveSquares {
    /// A jump reaches the 24 squares within two steps.
    pub const CAP: usize = 24;
    const NO_SQ: MoveSq = MoveSq { c: Coord::NONE, dodge: 0, gfi: 0 };
    pub const EMPTY: MoveSquares = MoveSquares { n: 0, sq: [MoveSquares::NO_SQ; MoveSquares::CAP] };

    /// Back to [`MoveSquares::EMPTY`]. (The entries from `n` on are always `NO_SQ`: only
    /// `clear`, `add` and `push` write, so resetting the used ones is the whole reset.)
    #[inline]
    pub fn clear(&mut self) {
        let mut i = 0;
        while i < self.n as usize {
            self.sq[i] = MoveSquares::NO_SQ;
            i += 1;
        }
        self.n = 0;
    }

    /// [`MoveSquares::add`] for a square the caller knows is not in the list (no search).
    #[inline]
    pub fn push(&mut self, m: MoveSq) {
        debug_assert!(self.get(m.c).is_none());
        if (self.n as usize) < MoveSquares::CAP {
            self.sq[self.n as usize] = m;
            self.n += 1;
        }
    }

    /// [`MoveSquares::clear`], then [`MoveSquares::push`] of every one of `squares` in order
    /// (different squares, the caller knows), in one copy.
    #[inline]
    pub fn replace(&mut self, squares: &[MoveSq]) {
        let k = if squares.len() < MoveSquares::CAP { squares.len() } else { MoveSquares::CAP };
        self.sq[..k].copy_from_slice(&squares[..k]);
        let mut i = k;
        while i < self.n as usize {
            self.sq[i] = MoveSquares::NO_SQ;
            i += 1;
        }
        self.n = k as u8;
    }

    #[inline]
    pub fn as_slice(&self) -> &[MoveSq] {
        &self.sq[..self.n as usize]
    }

    /// `FieldModel::get_move_square`.
    pub fn get(&self, c: Coord) -> Option<MoveSq> {
        self.as_slice().iter().copied().find(|m| m.c == c)
    }

    /// `FieldModel::add_move_square`: the first square added for a coordinate stays.
    pub fn add(&mut self, m: MoveSq) {
        if self.get(m.c).is_none() && (self.n as usize) < MoveSquares::CAP {
            self.sq[self.n as usize] = m;
            self.n += 1;
        }
    }

    /// The squares ordered by coordinate, unused entries last.
    pub fn sorted(&self) -> [MoveSq; MoveSquares::CAP] {
        let mut out = self.sq;
        out[..self.n as usize].sort_unstable_by_key(|m| (m.c.x, m.c.y));
        out
    }
}

/// `Game` and `FieldModel` scalars.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Scalars {
    pub status: GameStatus,
    pub turn_mode: TurnMode,
    pub turn_mode_null: bool,
    pub last_turn_mode: Option<TurnMode>,
    pub half: i8,
    pub home_playing: bool,
    pub home_first_offense: bool,
    pub setup_offense: bool,
    pub defender: Slot,
    pub defender_action: Option<PlayerAction>,
    pub thrower: Slot,
    pub thrower_action: Option<PlayerAction>,
    pub pass_coordinate: Coord,
    pub last_defender: Slot,
    pub timeout_enforced: bool,
    pub concession_possible: bool,
    pub conceded_legally: bool,
    pub stalling: bool,
    pub home_additional_assists: i8,
    pub away_additional_assists: i8,
    /// `game_result.home.score` / `.away.score`.
    pub score: [i16; 2],
    /// `game_result.home.penalty_score` / `.away.penalty_score`: the penalty shoot-out's goals
    /// (0 to 5, `StepPenaltyShootout`; -1 before), read by `StepDedicatedFans`.
    pub penalty_score: [i8; 2],
    // FieldModel
    pub weather: Weather,
    pub ball: Coord,
    pub ball_moving: bool,
    pub ball_in_play: bool,
    pub out_of_bounds: bool,
    /// The `opt::*` bits.
    pub options: u32,
    /// `PrayerState.moles_under_the_pitch` holds the home / the away team.
    pub moles: [bool; 2],
    /// The game options `maxPlayersOnField`, `maxPlayersInWideZone`, `minPlayersOnLos`
    /// (`get_int_option`, the factory default when the game does not store one). Fixed for a
    /// game; the setup check reads them.
    pub max_players_on_field: i8,
    pub max_players_in_wide_zone: i8,
    pub min_players_on_los: i8,
    /// The game option `swoopDistance` (`get_int_option`; 0, the default, rolls the distance:
    /// `StepInitScatterPlayer::swoop_scatter`). Fixed for a game.
    pub swoop_distance: i8,
    /// `team_home.players.len()`, `team_away.players.len()`. A raised player is appended to
    /// his team's list (`steps::apothecary`, `UtilServerInjury::raise_player`): one more, in
    /// the slot after the others (`Raise::slot`).
    pub team_players: [u8; 2],
    /// `game_result.{home,away}.raised_dead != 0`: the team raised a dead player in this game
    /// (`can_raise_dead` and `can_raise_infected_players` ask for `raised_dead == 0`).
    pub raised: [bool; 2],
    /// `Game.kicking_swarmers`.
    pub kicking_swarmers: i8,
    /// The home / the away team has the special rule SWARMING. Fixed for a game.
    pub swarming_team: [bool; 2],
    /// `Game.active_leaders` (the leader registry of `StepMasterChef`): a bit per team slot,
    /// home, away.
    pub leaders: [u32; 2],
    /// `game_result.{home,away}.fan_factor`, `team.cheerleaders`, `team.assistant_coaches`,
    /// `team.rerolls`, `team.apothecaries`. Fixed for a game here.
    pub fan_factor: [i8; 2],
    pub cheerleaders: [i8; 2],
    pub assistant_coaches: [i8; 2],
    pub team_rerolls: [i8; 2],
    pub team_apothecaries: [i8; 2],
    /// What `StateMechanic::add_re_rolls` adds to the team's re-rolls at the start of a half:
    /// the value of the first inducement with usage REROLL, when above 0.
    pub extra_rerolls: [i8; 2],
    /// What `StateMechanic::add_apothecaries` adds at the start of the first half: the value
    /// of the first inducement with usage APOTHECARY (the wandering apothecaries) and of the
    /// first with usage APOTHECARY_JOURNEYMEN (the plague doctors), each when above 0.
    pub extra_apothecaries: [i8; 2],
    pub extra_plague_doctors: [i8; 2],
    /// State the end of the game reads that `Position` does not hold: a team that conceded,
    /// admin mode. The steps of the EndGame sequence, and
    /// `StepEndTurn` at the end of the game, are unported while it is set.
    pub end_unheld: bool,
    /// The option `mvpNominations` (the players a coach nominates for the MVP; 0 = none).
    pub mvp_nominations: i8,
    /// The players that cannot be MVP (stars, mercenaries, infamous staff): a bit per team
    /// slot, home, away. Fixed for a game.
    pub mvp_ineligible: [u32; 2],
    /// State the end of a drive changes that `Position` does not hold: a zapped player.
    /// `StepEndTurn` is unported at a drive end while it is set.
    pub drive_end_unheld: bool,
    /// State a foul reads that `Position` does not hold: an active card that breaks armour
    /// without a roll. `StepFoul` and `StepReferee` are unported while it is set. (Held: a
    /// Biased Referee, `TurnData::biased_refs`; the options FOUL_BONUS /
    /// FOUL_BONUS_OUTSIDE_TACKLEZONE, `opt::FOUL_BONUS*`, and SNEAKY_GIT_BAN_TO_KO,
    /// `opt::SNEAKY_GIT_BAN_TO_KO`; CHAINSAW_TURNOVER, `chainsaw_turnover`; the prayers
    /// Fouling Frenzy and Under Scrutiny, `fouling_frenzy` / `under_scrutiny`.)
    pub foul_unheld: bool,
    /// `PrayerState::has_fouling_frenzy` of the home / the away team: the team's fouls are
    /// `InjuryTypeFoulForSpp` (kind `injury::kind::FOUL_FOR_SPP`).
    pub fouling_frenzy: [bool; 2],
    /// `PrayerState::is_under_scrutiny` of the home / the away team: the referee spots a foul of
    /// the team that broke the armour.
    pub under_scrutiny: [bool; 2],
    /// The option CHAINSAW_TURNOVER (default "kickback") as the chainsaw steps compare it, one
    /// of [`chainsaw_turnover`]. Fixed for a game.
    pub chainsaw_turnover: u8,
    /// `PrayerState::is_friends_with_ref` of the home / the away team.
    pub friends_with_ref: [bool; 2],
    /// `PrayerState::has_fan_interaction` of the home / the away team (a player the team pushes
    /// into the crowd is injured "for SPP", with the pusher as the result's attacker).
    pub fan_interaction: [bool; 2],
    /// `Player::is_zapped`, a bit per team slot (home, away): a zapped player has no
    /// apothecary type (`ApothecaryMechanic::apothecary_types`).
    pub zapped: [u32; 2],
    /// State the argue-the-call roll reads that `Position` does not hold: a team with more
    /// than one inducement of the usage ADD_TO_ARGUE_ROLL or of the usage REROLL_ARGUE (the
    /// engine then reads the first of an unordered map). `StepBribes` is unported at the roll
    /// while it is set.
    pub argue_unheld: bool,
    /// `PlayerResult::has_used_secret_weapon`, a bit per team slot.
    pub secret_weapon_used: [u32; 2],
    /// The home / the away team has the special rule Masters of Undeath (`can_raise_dead`).
    /// Fixed for a game.
    pub masters_of_undeath: [bool; 2],
    /// `FieldModel.trap_doors`: the two trap doors of the Treacherous Trapdoor prayer are on
    /// the field, on `steps::trap_door::TRAP_DOOR_SQUARES` (the only trap doors the engine
    /// makes; a position with any other set is not entered).
    pub trap_doors: bool,
    /// `Game.pass_skill_used` (Java `PassState.passSkillUsed`): the pass step has offered the
    /// thrower's Pass skill. Back to false when a Pass sequence is built (`StepInitPassing`
    /// here, the first step of that sequence).
    pub pass_skill_used: bool,
    /// `Game.pass_result` (Java `PassState.result`), as the pass step left it: 0 none, else a
    /// [`pass_result`] value. Reset with `pass_skill_used`.
    pub pass_result: u8,
    /// `Game.pass_interceptor_id` (Java `PassState.interceptorId`): who the coach chose to
    /// intercept, `NO_SLOT` nobody. Reset with `pass_skill_used` and when the pass step starts.
    pub interceptor: Slot,
    /// `Game.interceptor_chosen` (Java `PassState.interceptorChosen`): the interception
    /// question was answered. Reset as `interceptor`.
    pub interceptor_chosen: bool,
    /// `Game.using_blast_it == Some(true)` (Java `PassState.usingBlastIt`): the thrower used
    /// Blast It! on the missed Hail Mary pass (`missed_pass`); the catch modifier "Blast It!"
    /// reads it, the catch step clears it. Reset with `pass_skill_used`. (`Some(false)`, the
    /// "never use" answer no agent sends or the catch step's clearing, reads as `None` does:
    /// the missed pass's own tri-state starts `None` with the step.)
    pub using_blast_it: bool,
    /// `Game.pass_old_turn_mode` (Java `PassState.oldTurnMode`): the turn mode the interception
    /// question replaced. Reset as `interceptor`.
    pub pass_old_turn_mode: Option<TurnMode>,
    /// `Game.original_bombardier` (Java `PassState.originalBombardier`): the player who declared
    /// the bomb (or threw it first), `NO_SLOT` none. Set by a bomb declaration and by the pass
    /// step of a bomb, cleared by every other declaration and at the start of a turn; it outlives
    /// the pass sequences.
    pub original_bombardier: Slot,
    /// `Game.throw_two_bombs` (Java `PassState.throwTwoBombs`).
    pub throw_two_bombs: Option<bool>,
    /// `Game.allow_move_after_bomb` (Java `PassState.allowMoveAfterBomb`).
    pub allow_move_after_bomb: bool,
    /// `FieldModel.bomb_coordinate`, `Coord::NONE` none.
    pub bomb: Coord,
    /// `FieldModel.bomb_moving`.
    pub bomb_moving: bool,
    /// `Game.active_shadowers` (Java `GameState.addShadower` / `getShadowerCount`): the players
    /// that rolled Shadowing since the last end of a turn, in the order of their first roll
    /// (`NO_SLOT` = unused), and in `shadow_counts` how often each did. The engine keeps one
    /// list entry a roll and reads only the count of a player; more than four players are not
    /// held (the position is not entered, the fifth roll is unported).
    pub shadowers: [Slot; 4],
    pub shadow_counts: [u8; 4],
    /// `Game::command_re_roll_source`: the source the accept of a re-roll offer names
    /// (`reroll::named`), set only while that command runs (`steps::command`); 0 at every
    /// decision.
    pub named_re_roll: u16,
    /// The modified injury contexts (`InjuryContext::modified_injury_context`, the alternate
    /// result of an attacker's injury modification, `injury::modified`) of the drop-player
    /// contexts on their way to `StepHandleDropPlayerContext`: the alternate `Injury::pack` of
    /// the context of mode DEFENDER (index 0) and of mode ATTACKER (index 1); 0 = none. Filled
    /// by `injury::handle_block_modified` (`StepDropFallingPlayers`), taken by
    /// `StepHandleDropPlayerContext` (into its payload while it asks). At a decision it holds
    /// the alternates of the contexts a waiting `StepSteadyFooting` holds (the bridge loads
    /// them from `steadyFootingContext`).
    pub modified: [i32; 2],
    /// What a player gained or lost in this game on top of the player table ([`Overlay`]).
    pub overlay: Overlay,
    /// What the pre-game steps read ([`Pregame`]).
    pub pregame: Pregame,
}

/// The official keywords of a position (`ffb-model` `Keyword`), in the order the engine sorts
/// them (`Keyword::sort_key`, the declaration order): a keyword is its index here.
pub mod keyword {
    /// `Keyword::get_name` by index.
    pub const NAMES: [&str; 45] = [
        "Master Chef", "Vampire Lord", "Animal", "Beastman", "Big Guy", "Blitzer", "Blocker", "Bugman", "Catcher",
        "Construct", "Dwarf", "Elf", "Ghoul", "Gnoblar", "Gnome", "Goblin", "Halfling", "Human", "Lineman",
        "Lizardman", "Minotaur", "Ogre", "Orc", "Runner", "Skaven", "Skeleton", "Snakeman", "Snotling", "Spawn",
        "Special", "Spite", "Squirrel", "Thrall", "Thrower", "Treeman", "Troll", "Undead", "Vampire", "Werewolf",
        "Wraith", "Yhetee", "Zoat", "Zombie", "all", "Unknown",
    ];
    /// The number of official keywords. A custom keyword of the players of the match is
    /// `OFFICIAL` + its place among the match's custom keywords in their order (Java's
    /// `key(name)`; the engine sorts custom keywords after the official ones, by that key).
    pub const OFFICIAL: usize = NAMES.len();
    /// The custom keywords a match can hold.
    pub const CUSTOMS: usize = 18;
    /// One more than the largest keyword.
    pub const COUNT: usize = OFFICIAL + CUSTOMS;
    /// The bit of `PlayerData::get_even` for "the position has a keyword that is not held"
    /// (more custom keywords in the match than `CUSTOMS`).
    pub const UNHELD: u64 = 1 << 63;
    /// "Big Guy" (`Keyword::BIG_GUY`): a dead player of the position is not raised by
    /// `allowsRaisingLineman` (`can_raise_infected_players`).
    pub const BIG_GUY: u8 = 4;
    /// "Dwarf" (`Keyword::DWARF`): Dwarven / Dwarfen Scourge add 2 against such a defender.
    pub const DWARF: u8 = 10;
}

/// [`OvEntry::kind`] values.
pub mod ov {
    /// The player gained Hatred of a keyword by Getting Even (the engine's enhancement
    /// "Getting Even <keyword>", which grants the skill Hatred with the keyword as its value):
    /// `value` = the keyword (`keyword::NAMES`). Only a seriously injured player has one, and
    /// he is out of the game: no rule but the Getting Even of the Apothecary step reads it.
    pub const HATRED: u8 = 1;
    /// The player ate a Dodgy Snack (the engine's enhancement "Dodgy Snack": MA - 1 and
    /// AV - 1 within the limits of the stats, to the end of the drive). `value` = 0.
    pub const SNACK: u8 = 2;
    /// The player is under the Baleful Hex (the engine's enhancement "Baleful Hex", which grants
    /// the property `hasToMissTurn` and nothing else; `StepBalefulHex` gives it, the turn start
    /// that does not set him active takes it away). `value` = 0.
    pub const HEX: u8 = 3;
}

/// One thing a player gained or lost in this game on top of the player table.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct OvEntry {
    pub slot: Slot,
    /// One of [`ov`].
    pub kind: u8,
    pub value: u8,
}

/// The per-position player overlay: what the players gained or lost during the game that the
/// player table (`players.rs`, shared and never written) does not say. The table holds a
/// player without these; whoever reads something an entry can change asks here
/// ([`Position::ma`], [`Position::av`], the Getting Even of the Apothecary step). The entries
/// stand in the order (slot, kind, value), unused ones last, so two overlays with the same
/// content are equal. 25 bytes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Overlay {
    n: u8,
    e: [OvEntry; Overlay::CAP],
}

impl Overlay {
    pub const CAP: usize = 8;
    const UNUSED: OvEntry = OvEntry { slot: NO_SLOT, kind: 0, value: 0 };
    pub const EMPTY: Overlay = Overlay { n: 0, e: [Overlay::UNUSED; Overlay::CAP] };

    /// The one test of the paths that are not affected while there is no entry.
    #[inline]
    pub const fn any(&self) -> bool {
        self.n != 0
    }

    #[inline]
    pub fn entries(&self) -> &[OvEntry] {
        &self.e[..self.n as usize]
    }

    pub fn has(&self, slot: Slot, kind: u8) -> bool {
        self.entries().iter().any(|x| x.slot == slot && x.kind == kind)
    }

    /// Adds an entry (nothing when it is there). `false`: the overlay is full, nothing changed.
    pub fn add(&mut self, slot: Slot, kind: u8, value: u8) -> bool {
        let new = OvEntry { slot, kind, value };
        let key = |x: &OvEntry| (x.slot, x.kind, x.value);
        let n = self.n as usize;
        let mut at = 0;
        while at < n && key(&self.e[at]) < key(&new) {
            at += 1;
        }
        if at < n && self.e[at] == new {
            return true;
        }
        if n == Overlay::CAP {
            return false;
        }
        let mut i = n;
        while i > at {
            self.e[i] = self.e[i - 1];
            i -= 1;
        }
        self.e[at] = new;
        self.n += 1;
        true
    }

    /// Removes every entry of `kind`; whether there was one.
    pub fn remove_kind(&mut self, kind: u8) -> bool {
        let n = self.n as usize;
        let mut kept = 0;
        let mut i = 0;
        while i < n {
            if self.e[i].kind != kind {
                self.e[kept] = self.e[i];
                kept += 1;
            }
            i += 1;
        }
        let mut i = kept;
        while i < n {
            self.e[i] = Overlay::UNUSED;
            i += 1;
        }
        self.n = kept as u8;
        kept != n
    }

    /// Removes the entries of `slot` and `kind`; whether there was one.
    pub fn remove(&mut self, slot: Slot, kind: u8) -> bool {
        let n = self.n as usize;
        let mut kept = 0;
        let mut i = 0;
        while i < n {
            if self.e[i].slot != slot || self.e[i].kind != kind {
                self.e[kept] = self.e[i];
                kept += 1;
            }
            i += 1;
        }
        let mut i = kept;
        while i < n {
            self.e[i] = Overlay::UNUSED;
            i += 1;
        }
        self.n = kept as u8;
        kept != n
    }

    /// The keywords the player gained Hatred of, as bits (`PlayerData::hates`).
    pub fn hated(&self, slot: Slot) -> u64 {
        let mut bits = 0;
        for x in self.entries() {
            if x.slot == slot && x.kind == ov::HATRED {
                bits |= 1u64 << (x.value & 63);
            }
        }
        bits
    }
}

/// A stat of the table under the Dodgy Snack: `stat_with_modifiers` with the one decrement and
/// the limits bb2025 gives the stat (MA 1 to 9, AV 3 to 11; a stat of 0 stays 0).
#[inline]
pub const fn snacked(v: i8, min: i8, max: i8) -> i8 {
    let s = if v - 1 > max { max } else { v - 1 };
    let floor = if v == 0 { 0 } else { min };
    if s < floor {
        floor
    } else {
        s
    }
}

/// `Scalars::pass_result`: the engine's `PassResult` names.
pub mod pass_result {
    pub const NONE: u8 = 0;
    pub const ACCURATE: u8 = 1;
    pub const INACCURATE: u8 = 2;
    pub const FUMBLE: u8 = 3;
    pub const SAVED_FUMBLE: u8 = 4;
    pub const WILDLY_INACCURATE: u8 = 5;
    /// The engine's names (`PassResult::get_name`), by value - 1.
    pub const NAMES: [&str; 5] = ["ACCURATE", "INACCURATE", "FUMBLE", "SAVED_FUMBLE", "WILDLY_INACCURATE"];
}

/// `TargetSelectionState.Status`, in the order of the model enum.
pub mod ts {
    pub const STARTED: u8 = 0;
    pub const CANCELED: u8 = 1;
    pub const SELECTED: u8 = 2;
    pub const SKIPPED: u8 = 3;
    pub const FAILED: u8 = 4;
}

/// `ffb-model` `TargetSelectionState`: the blitz (or gaze) target a player chose before moving.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TargetSel {
    /// One of `ts::*`.
    pub status: u8,
    /// `selected_player_id`, `NO_SLOT` for none.
    pub selected: Slot,
    pub committed: bool,
    /// `old_acting_player_state`.
    pub old_state: Option<PState>,
    pub used_skills: SkillSet,
}

impl TargetSel {
    /// `TargetSelectionState::default()`.
    pub const NEW: TargetSel =
        TargetSel { status: ts::STARTED, selected: NO_SLOT, committed: false, old_state: None, used_skills: SkillSet::EMPTY };

    #[inline]
    pub const fn is_selected(&self) -> bool {
        self.status == ts::SELECTED
    }
}

/// What `StepPassBlock` keeps on its instance while a pass-block window runs, beyond what its
/// payload holds (`steps::pass_steps::pass_block`). One window runs at a time.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PassBlockSave {
    /// `fOldPlayerStates`: by team slot (`slot % TEAM_SLOTS`) of the team that blocks the
    /// pass, the saved state as `PState::to_word`; 0 = none saved. The step's JSON writes them
    /// (`oldPlayerStates`, one id per player of that team in roster order).
    pub states: [i16; crate::board::TEAM_SLOTS],
    /// The team the states are of: the home team.
    pub home: bool,
    /// `fOldActingPlayerState`: the thrower's `ActingPlayer.old_player_state` (no JSON key).
    pub old_acting_state: Option<PState>,
    /// A pass block during a dump-off: `oldActingPlayer`, `oldDefenderId`,
    /// `oldTargetSelectionState` (no JSON keys).
    pub old_acting: Option<Acting>,
    pub old_defender: Slot,
    pub old_target: Option<TargetSel>,
}

impl PassBlockSave {
    /// No window: the step instance holds nothing.
    pub const EMPTY: PassBlockSave = PassBlockSave {
        states: [0; crate::board::TEAM_SLOTS],
        home: false,
        old_acting_state: None,
        old_acting: None,
        old_defender: NO_SLOT,
        old_target: None,
    };
}

/// Everything two engines must agree on at a decision, apart from the step stack and the dice.
#[derive(Clone, Copy)]
pub struct Position {
    /// `FieldModel.target_selection_state`.
    pub target: Option<TargetSel>,
    /// `Game.folded_blitz_target`: the chosen blitz target on its way to the block
    /// (`NO_SLOT` for none).
    pub folded_blitz_target: Slot,
    pub g: Scalars,
    pub acting: Acting,
    /// Home, away.
    pub turn: [TurnData; 2],
    pub board: Board,
    /// By slot: what does not change during play, in a table the position refers to
    /// (`players.rs`). Read as an array: `pos.players[slot]`.
    pub players: Players,
    /// `Player.used_skills`, by slot.
    pub used: [UsedSet; crate::board::SLOTS],
    pub move_squares: MoveSquares,
    /// `StepPassBlock`'s saved states while its window runs.
    pub pass_block: PassBlockSave,
}

impl TurnData {
    /// A team's turn data with nothing used and nothing owned.
    pub const BLANK: TurnData = TurnData {
        turn_nr: 0,
        rerolls: 0,
        single_use_rerolls: 0,
        rerolls_brilliant_coaching_one_drive: 0,
        reroll_show_star_one_drive: 0,
        rerolls_pump_up_the_crowd_one_drive: 0,
        apothecaries: 0,
        wandering_apothecaries: 0,
        plague_doctors: 0,
        leader_state: LeaderState::ALL[0],
        flags: 0,
        acted: 0,
        inducements: 0,
        blitzing: NO_SLOT,
        chefs: 0,
        bribes: 0,
        bribes_used: 0,
        argue_bonus: 0,
        bribery_left: 0,
        add_cheerleaders: 0,
        add_coaches: 0,
        cheering_fans_block_assist: 0,
        ko_recovery_bonus: 0,
        wizards: -1,
        rocks: 0,
        biased_refs: 0,
        mortuary_left: 0,
        plague_regen_left: 0,
        pastries_left: 0,
    };
}

impl Position {
    /// An empty pitch in a regular home turn: no player placed, no ball, nobody acting, every
    /// player with no stats and no skills. For unit tests and for building a position by hand.
    pub fn blank() -> Position {
        let mut id_rank = [0u8; crate::board::SLOTS];
        let mut i = 0;
        while i < crate::board::SLOTS {
            id_rank[i] = i as u8;
            i += 1;
        }
        Position {
            g: Scalars {
                status: GameStatus::Active,
                turn_mode: TurnMode::Regular,
                turn_mode_null: false,
                last_turn_mode: None,
                half: 1,
                home_playing: true,
                home_first_offense: true,
                setup_offense: false,
                defender: NO_SLOT,
                defender_action: None,
                thrower: NO_SLOT,
                thrower_action: None,
                pass_coordinate: Coord::NONE,
                last_defender: NO_SLOT,
                timeout_enforced: false,
                concession_possible: false,
                conceded_legally: false,
                stalling: false,
                home_additional_assists: 0,
                away_additional_assists: 0,
                score: [0; 2],
                // (`Game::new`: -1, Java's initial penaltyScore.)
                penalty_score: [-1; 2],
                weather: Weather::Nice,
                ball: Coord::NONE,
                ball_moving: false,
                ball_in_play: false,
                out_of_bounds: false,
                // The factory defaults of the options a bit stands for "on" by default.
                options: opt::BOMB_BOUNCES_ON_EMPTY_SQUARES | opt::BOMB_TEAM_MATE_KNOCK_DOWN_CAUSES_TURNOVER,
                moles: [false; 2],
                max_players_on_field: 11,
                max_players_in_wide_zone: 2,
                min_players_on_los: 3,
                swoop_distance: 0,
                team_players: [0; 2],
                raised: [false; 2],
                kicking_swarmers: 0,
                swarming_team: [false; 2],
                leaders: [0; 2],
                fan_factor: [0; 2],
                cheerleaders: [0; 2],
                assistant_coaches: [0; 2],
                team_rerolls: [0; 2],
                team_apothecaries: [0; 2],
                extra_rerolls: [0; 2],
                extra_apothecaries: [0; 2],
                extra_plague_doctors: [0; 2],
                end_unheld: false,
                mvp_nominations: 0,
                mvp_ineligible: [0; 2],
                drive_end_unheld: false,
                foul_unheld: false,
                fouling_frenzy: [false; 2],
                under_scrutiny: [false; 2],
                chainsaw_turnover: chainsaw_turnover::KICKBACK,
                friends_with_ref: [false; 2],
                fan_interaction: [false; 2],
                zapped: [0; 2],
                argue_unheld: false,
                secret_weapon_used: [0; 2],
                masters_of_undeath: [false; 2],
                trap_doors: false,
                pass_skill_used: false,
                pass_result: pass_result::NONE,
                interceptor: NO_SLOT,
                interceptor_chosen: false,
                using_blast_it: false,
                pass_old_turn_mode: None,
                original_bombardier: NO_SLOT,
                throw_two_bombs: None,
                allow_move_after_bomb: false,
                bomb: Coord::NONE,
                bomb_moving: false,
                shadowers: [NO_SLOT; 4],
                shadow_counts: [0; 4],
                named_re_roll: 0,
                modified: [0; 2],
                overlay: Overlay::EMPTY,
                pregame: Pregame::BLANK,
            },
            target: None,
            folded_blitz_target: NO_SLOT,
            acting: Acting::NONE,
            turn: [TurnData::BLANK; 2],
            board: Board::new(id_rank),
            players: Players::blank(),
            used: [UsedSet::EMPTY; crate::board::SLOTS],
            move_squares: MoveSquares::EMPTY,
            pass_block: PassBlockSave::EMPTY,
        }
    }

    /// `Player::movement_with_modifiers`: the table's MA, less the Dodgy Snack.
    #[inline]
    pub fn ma(&self, slot: Slot) -> i8 {
        let v = self.players[slot as usize].stats[stat::MA];
        if self.g.overlay.any() && self.g.overlay.has(slot, ov::SNACK) {
            snacked(v, 1, 9)
        } else {
            v
        }
    }

    /// `Player::has_skill_property(HAS_TO_MISS_TURN)`: the Baleful Hex (`ov::HEX`), or the
    /// property in the table.
    #[inline]
    pub fn has_to_miss_turn(&self, slot: Slot) -> bool {
        (self.g.overlay.any() && self.g.overlay.has(slot, ov::HEX))
            || self.players[slot as usize].has_prop(crate::props::prop::HAS_TO_MISS_TURN)
    }

    /// `Player::armour_with_modifiers`: the table's AV, less the Dodgy Snack.
    #[inline]
    pub fn av(&self, slot: Slot) -> i8 {
        let v = self.players[slot as usize].stats[stat::AV];
        if self.g.overlay.any() && self.g.overlay.has(slot, ov::SNACK) {
            snacked(v, 3, 11)
        } else {
            v
        }
    }

    /// `Player::has_unused_skill_property` of the player in `slot`.
    #[inline]
    pub fn has_unused_prop(&self, slot: Slot, p: Prop) -> bool {
        self.players[slot as usize].has_unused_prop(&self.used[slot as usize], p)
    }

    /// `Game::shadowing_count`: how often the player rolled Shadowing since the last end of a
    /// turn.
    pub fn shadowing_count(&self, slot: Slot) -> u8 {
        let mut i = 0;
        while i < 4 {
            if self.g.shadowers[i] == slot {
                return self.g.shadow_counts[i];
            }
            i += 1;
        }
        0
    }

    /// `Game::add_shadower`. `false`: a fifth player, which is not held (nothing changed).
    pub fn add_shadower(&mut self, slot: Slot) -> bool {
        let mut i = 0;
        while i < 4 {
            if self.g.shadowers[i] == slot || self.g.shadowers[i] == NO_SLOT {
                self.g.shadowers[i] = slot;
                self.g.shadow_counts[i] = self.g.shadow_counts[i].saturating_add(1);
                return self.g.shadow_counts[i] != u8::MAX;
            }
            i += 1;
        }
        false
    }

    /// `active_shadowers.clear()`.
    #[inline]
    pub fn clear_shadowers(&mut self) {
        self.g.shadowers = [NO_SLOT; 4];
        self.g.shadow_counts = [0; 4];
    }

    /// The turn data of the team that is playing (`home_playing`).
    #[inline]
    pub fn active_turn(&mut self) -> &mut TurnData {
        &mut self.turn[!self.g.home_playing as usize]
    }

    /// `Game::set_blitz_used` (`TurnData::set_blitz_used` with the acting player): nothing when
    /// the flag already has the value; else the flag, and the blitzing player with it.
    pub fn set_blitz_used(&mut self, used: bool) {
        let slot = self.acting.slot;
        let t = self.active_turn();
        if t.flag(td::BLITZ_USED) == used {
            return;
        }
        t.set_flag(td::BLITZ_USED, used);
        t.blitzing = if used { slot } else { NO_SLOT };
    }

    /// `step.commitTargetSelection()`: `TargetSelectionState::commit` when there is a state.
    #[inline]
    pub fn commit_target(&mut self) {
        if let Some(t) = self.target.as_mut() {
            t.committed = true;
        }
    }

    /// `mark_target_selection_failed`: `TargetSelectionState::failed` when there is a state.
    #[inline]
    pub fn fail_target(&mut self) {
        if let Some(t) = self.target.as_mut() {
            t.status = ts::FAILED;
        }
    }

    /// `Game::is_active_team_player`: the slot belongs to the team that is playing.
    #[inline]
    pub const fn is_active_team(&self, s: Slot) -> bool {
        crate::board::is_home_slot(s) == self.g.home_playing
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_skill_set_holds_the_first_and_the_last_skill() {
        let first = SkillId::ALL[0];
        let last = SkillId::ALL[SkillId::COUNT - 1];
        let mut s = SkillSet::EMPTY;
        assert!(s.is_empty());
        s.insert(first);
        s.insert(last);
        assert!(s.has(first) && s.has(last));
        assert!(!s.has(SkillId::ALL[100]));
        let mut o = SkillSet::EMPTY;
        o.insert(last);
        assert!(s.intersects(&o));
        s.remove(last);
        assert!(!s.intersects(&o));
        s.remove(first);
        assert!(s.is_empty());
    }

    /// (m37 ledger) bb2025 Insignificant: a draft-list rule only (no more players with it than
    /// without), with no property, modifier or behaviour in Java; the game server never reads
    /// it. A player who has it has no property more than one who does not, and it is no skill a
    /// player marks used.
    // Java: ffb-common/src/main/java/com/fumbbl/ffb/skill/bb2025/Insignificant.java
    #[test]
    fn insignificant_changes_nothing_in_a_game() {
        assert_eq!(*crate::props::skill_props(SkillId::Insignificant), PropSet::EMPTY);
        let plain = PlayerData::new([6, 3, 3, 4, 8], SkillSet::EMPTY, PropSet::EMPTY);
        let mut skills = SkillSet::EMPTY;
        skills.insert(SkillId::Insignificant);
        let insignificant = PlayerData::new([6, 3, 3, 4, 8], skills, PropSet::EMPTY);
        assert!(insignificant.has_skill(SkillId::Insignificant));
        assert_eq!(insignificant.props, plain.props);
        assert!(SkillSet(crate::props::SKILLS_USAGE_REGULAR).has(SkillId::Insignificant));
    }

    /// F15 round 3: every skill whose usage type is not `REGULAR` has a used-set bit; a used set
    /// holds what a skill set holds, skill for skill, and refuses a skill without a bit.
    #[test]
    fn a_used_set_holds_the_markable_skills_as_a_skill_set_does() {
        let regular = SkillSet(crate::props::SKILLS_USAGE_REGULAR);
        for s in SkillId::ALL {
            if !regular.has(s) {
                assert_ne!(USED_BIT[s as usize], NO_USED_BIT, "{s:?}");
            }
        }
        let mut r = 0x2545_F491_4F6C_DD1Du64;
        let mut next = || {
            r ^= r << 13;
            r ^= r >> 7;
            r ^= r << 17;
            r
        };
        for _ in 0..20_000 {
            let mut set = SkillSet::EMPTY;
            let mut used = UsedSet::EMPTY;
            for _ in 0..next() % 6 {
                let k = USED_ORDER[(next() % USED_ORDER.len() as u64) as usize];
                set.insert(k);
                used.insert(k);
            }
            if next() % 3 == 0 {
                let k = USED_ORDER[(next() % USED_ORDER.len() as u64) as usize];
                set.remove(k);
                used.remove(k);
            }
            assert_eq!(UsedSet::of(&set), Some(used));
            assert_eq!(used.to_set(), set);
            assert_eq!(used.is_empty(), set.is_empty());
            for s in SkillId::ALL {
                assert_eq!(used.has(s), set.has(s), "{s:?}");
            }
        }
        let mut unmarkable = SkillSet::EMPTY;
        unmarkable.insert(SkillId::Guard);
        assert_eq!(USED_BIT[SkillId::Guard as usize], NO_USED_BIT);
        assert_eq!(UsedSet::of(&unmarkable), None);
        assert!(!UsedSet([!0, !0]).has(SkillId::Guard));
    }

    /// The copy size of a position (F15): the used sets are 16 bytes a slot; the position
    /// without its players is 3,480 bytes. (m38) The whole position, 3,696 bytes with the
    /// production `Players` (216), is tested where `ffb-fast` is linked without `cfg(test)`:
    /// `ffb-fast-start/tests/position_size.rs`. Here `Players` is the test twin.
    #[test]
    fn a_position_without_its_players_is_3480_bytes() {
        assert_eq!(std::mem::size_of::<UsedSet>(), 16);
        assert_eq!(std::mem::size_of::<Position>() - std::mem::size_of::<Players>(), 3_480);
    }

    #[test]
    fn a_blank_position_is_an_empty_pitch_with_a_sound_board() {
        let mut pos = Position::blank();
        assert!(pos.board.check().is_ok());
        assert_eq!(pos.acting.slot, NO_SLOT);
        assert_eq!(pos.board.player_at(Coord::new(5, 5)), NO_SLOT);
        pos.board.set_coord(3, Coord::new(5, 5));
        pos.board.set_state(3, PState(crate::pstate::STANDING | crate::pstate::BIT_ACTIVE));
        assert_eq!(pos.board.player_at(Coord::new(5, 5)), 3);
        assert!(pos.is_active_team(3) && !pos.is_active_team(40));
        assert!(pos.board.check().is_ok());
    }

    #[test]
    fn acted_marks_are_per_team_slot() {
        let mut t = TurnData { turn_nr: 1, ..TurnData::BLANK };
        t.mark_acted(35);
        assert!(t.has_acted(35));
        assert!(!t.has_acted(36));
        t.set_flag(td::BLITZ_USED, true);
        assert!(t.flag(td::BLITZ_USED) && !t.flag(td::PASS_USED));
        t.set_flag(td::BLITZ_USED, false);
        assert_eq!(t.flags, 0);
    }

    #[test]
    fn the_acting_player_flags_do_not_overlap() {
        let all = [
            ap::GOES_FOR_IT, ap::STANDING_UP, ap::TOOK_SQUARE, ap::JUMPING, ap::JUMPS_WITHOUT_MODIFIERS,
            ap::HAS_JUMPED, ap::WAS_PRONE, ap::HAS_FOULED, ap::HELD_IN_PLACE, ap::HAS_MOVED, ap::HAS_BLOCKED,
            ap::SUFFERING_BLOOD_LUST, ap::BLOOD_LUST_DISCARDS_MOVE_STACK, ap::MOVE_STACK_AT_SELECTION,
            ap::MOVE_AFTER_FOUL, ap::FORGONE, ap::FELL_FROM_RUSH, ap::HAS_TRIGGERED_EFFECT, ap::DODGING,
            ap::HAS_FED, ap::HAS_PASSED, ap::SUFFERING_ANIMOSITY, ap::MUST_COMPLETE_ACTION,
            ap::FUMBLEROOSKIE_PENDING, ap::AWAITING_ACTION_DECLARATION,
        ];
        let mut seen = 0u32;
        for b in all {
            assert_eq!(b.count_ones(), 1);
            assert_eq!(seen & b, 0);
            seen |= b;
        }
        assert_eq!(ap::ACTED & seen, ap::ACTED);
    }
}
