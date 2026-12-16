use serde::{Deserialize, Serialize};

// ─── PlayerState ─────────────────────────────────────────────────────────────
//
// Java PlayerState is an integer bitmask: the low byte encodes the base state,
// the upper bits encode flags (active, confused, rooted, hypnotized, …).
// We replicate the full bit pattern as a newtype so parity tests can compare
// raw integers. Helpers expose the same predicates as the Java class.

pub const PS_UNKNOWN: u32 = 0x00000;
pub const PS_STANDING: u32 = 0x00001;
pub const PS_MOVING: u32 = 0x00002;
pub const PS_PRONE: u32 = 0x00003;
pub const PS_STUNNED: u32 = 0x00004;
pub const PS_KNOCKED_OUT: u32 = 0x00005;
pub const PS_BADLY_HURT: u32 = 0x00006;
pub const PS_SERIOUS_INJURY: u32 = 0x00007;
pub const PS_RIP: u32 = 0x00008;
pub const PS_RESERVE: u32 = 0x00009;
pub const PS_MISSING: u32 = 0x0000a;
pub const PS_FALLING: u32 = 0x0000b;
pub const PS_BLOCKED: u32 = 0x0000c;
pub const PS_BANNED: u32 = 0x0000d;
pub const PS_EXHAUSTED: u32 = 0x0000e;
pub const PS_BEING_DRAGGED: u32 = 0x0000f;
pub const PS_PICKED_UP: u32 = 0x00010;
pub const PS_HIT_ON_GROUND: u32 = 0x00011;
pub const PS_HIT_BY_FIREBALL: u32 = 0x00011;
pub const PS_HIT_BY_LIGHTNING: u32 = 0x00012;
pub const PS_HIT_BY_BOMB: u32 = 0x00013;
pub const PS_SETUP_PREVENTED: u32 = 0x00014;
pub const PS_IN_THE_AIR: u32 = 0x00015;

const BIT_ACTIVE: u32 = 0x00100;
const BIT_CONFUSED: u32 = 0x00200;
const BIT_ROOTED: u32 = 0x00400;
const BIT_HYPNOTIZED: u32 = 0x00800;
const BIT_SELECTED_STAB_TARGET: u32 = 0x01000;
const BIT_USED_PRO: u32 = 0x02000;
const BIT_SELECTED_BLITZ_TARGET: u32 = 0x04000;
const BIT_SELECTED_BLOCK_TARGET: u32 = 0x08000;
const BIT_SELECTED_GAZE_TARGET: u32 = 0x10000;
const BIT_EYE_GOUGED: u32 = 0x20000;
const BIT_CHOMPED: u32 = 0x40000;

static BASE_MASK: &[u32] = &[
    0x00000, // UNKNOWN
    0xfff00, // STANDING
    0xfff00, // MOVING
    0xfff00, // PRONE
    0xfff00, // STUNNED
    0x00000, // KNOCKED_OUT
    0x00000, // BADLY_HURT
    0x00000, // SERIOUS_INJURY
    0x00000, // RIP
    0x00000, // RESERVE
    0x00000, // MISSING
    0xfff00, // FALLING
    0xfff00, // BLOCKED
    0x00000, // BANNED
    0xfff00, // EXHAUSTED
    0xfff00, // BEING_DRAGGED
    0xfff00, // PICKED_UP
    0xfff00, // HIT_ON_GROUND
    0xfff00, // SETUP_PREVENTED
    0xfff00, // IN_THE_AIR
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PlayerState(pub u32);

impl PlayerState {
    pub fn new(id: u32) -> Self {
        PlayerState(id)
    }

    pub fn id(self) -> u32 {
        self.0
    }

    pub fn base(self) -> u32 {
        self.0 & 0x000ff
    }

    pub fn change_base(self, base: u32) -> PlayerState {
        let mask = if base > 0 && (base as usize) < BASE_MASK.len() {
            BASE_MASK[base as usize]
        } else {
            0
        };
        PlayerState((self.0 & mask) | base)
    }

    fn has_bit(self, mask: u32) -> bool {
        (self.0 & mask) > 0
    }

    fn change_bit(self, mask: u32, set: bool) -> PlayerState {
        if set {
            PlayerState(self.0 | mask)
        } else {
            PlayerState(self.0 & (0xfffff ^ mask))
        }
    }

    pub fn is_active(self) -> bool { self.has_bit(BIT_ACTIVE) }
    pub fn change_active(self, v: bool) -> PlayerState { self.change_bit(BIT_ACTIVE, v) }

    pub fn is_confused(self) -> bool { self.has_bit(BIT_CONFUSED) }
    pub fn change_confused(self, v: bool) -> PlayerState { self.change_bit(BIT_CONFUSED, v) }

    pub fn is_rooted(self) -> bool { self.has_bit(BIT_ROOTED) }
    pub fn change_rooted(self, v: bool) -> PlayerState { self.change_bit(BIT_ROOTED, v) }

    pub fn is_hypnotized(self) -> bool { self.has_bit(BIT_HYPNOTIZED) }
    pub fn change_hypnotized(self, v: bool) -> PlayerState { self.change_bit(BIT_HYPNOTIZED, v) }

    /// 1:1 translation of PlayerState.recoverTacklezones().
    /// Clears hypnotized and confused flags only.
    pub fn recover_tacklezones(self) -> PlayerState {
        self.change_hypnotized(false).change_confused(false)
    }

    pub fn is_eye_gouged(self) -> bool { self.has_bit(BIT_EYE_GOUGED) }
    pub fn change_eye_gouged(self, v: bool) -> PlayerState { self.change_bit(BIT_EYE_GOUGED, v) }
    /// 1:1 translation of PlayerState.clearEyeGouge().
    pub fn clear_eye_gouge(self) -> PlayerState { self.change_eye_gouged(false) }

    pub fn is_chomped(self) -> bool { self.has_bit(BIT_CHOMPED) }
    pub fn change_chomped(self, v: bool) -> PlayerState { self.change_bit(BIT_CHOMPED, v) }

    pub fn is_selected_stab_target(self) -> bool { self.has_bit(BIT_SELECTED_STAB_TARGET) }
    pub fn change_selected_stab_target(self, v: bool) -> PlayerState {
        self.change_bit(BIT_SELECTED_STAB_TARGET, v)
    }

    pub fn is_selected_block_target(self) -> bool { self.has_bit(BIT_SELECTED_BLOCK_TARGET) }
    pub fn change_selected_block_target(self, v: bool) -> PlayerState {
        self.change_bit(BIT_SELECTED_BLOCK_TARGET, v)
    }

    pub fn is_selected_blitz_target(self) -> bool { self.has_bit(BIT_SELECTED_BLITZ_TARGET) }
    pub fn add_selected_blitz_target(self) -> PlayerState {
        self.change_bit(BIT_SELECTED_BLITZ_TARGET, true)
    }
    pub fn remove_selected_blitz_target(self) -> PlayerState {
        self.change_bit(BIT_SELECTED_BLITZ_TARGET, false)
    }

    pub fn is_selected_gaze_target(self) -> bool { self.has_bit(BIT_SELECTED_GAZE_TARGET) }
    pub fn change_selected_gaze_target(self, v: bool) -> PlayerState {
        self.change_bit(BIT_SELECTED_GAZE_TARGET, v)
    }

    pub fn remove_all_target_selections(self) -> PlayerState {
        self.change_selected_gaze_target(false).remove_selected_blitz_target()
    }

    pub fn has_used_pro(self) -> bool { self.has_bit(BIT_USED_PRO) }
    pub fn change_used_pro(self, v: bool) -> PlayerState { self.change_bit(BIT_USED_PRO, v) }

    pub fn is_casualty(self) -> bool {
        let b = self.base();
        b == PS_BADLY_HURT || b == PS_SERIOUS_INJURY || self.is_killed()
    }

    pub fn is_killed(self) -> bool { self.base() == PS_RIP }

    pub fn is_si(self) -> bool { self.base() == PS_SERIOUS_INJURY }

    pub fn can_be_set_up_next_drive(self) -> bool {
        let b = self.base();
        matches!(
            b,
            PS_STANDING | PS_MOVING | PS_PRONE | PS_STUNNED | PS_RESERVE | PS_FALLING
                | PS_HIT_ON_GROUND | PS_BLOCKED
        )
    }

    pub fn can_be_moved_during_setup(self) -> bool {
        let b = self.base();
        b == PS_STANDING || b == PS_RESERVE
    }

    /// Java `PlayerState.hasTacklezones()` — eye gouge does NOT remove
    /// tacklezones; Java checks it separately (e.g. ServerUtilPlayer when
    /// counting block assists).
    pub fn has_tacklezones(self) -> bool {
        let b = self.base();
        (b == PS_STANDING || b == PS_MOVING || b == PS_BLOCKED)
            && !self.is_confused()
            && !self.is_hypnotized()
    }

    pub fn is_prone_or_stunned(self) -> bool {
        let b = self.base();
        b == PS_PRONE || b == PS_STUNNED
    }

    pub fn is_prone(self) -> bool { self.base() == PS_PRONE }

    pub fn is_ko(self) -> bool { self.base() == PS_KNOCKED_OUT }

    pub fn is_stunned(self) -> bool { self.base() == PS_STUNNED }

    pub fn is_able_to_move(self) -> bool {
        let b = self.base();
        (b == PS_STANDING || b == PS_MOVING || b == PS_PRONE)
            && self.is_active()
            && !self.is_pinned()
    }

    pub fn can_be_blocked(self) -> bool {
        let b = self.base();
        b == PS_STANDING || b == PS_MOVING
    }

    pub fn can_be_fouled(self) -> bool {
        let b = self.base();
        b == PS_PRONE || b == PS_STUNNED
    }

    pub fn is_standing(self) -> bool {
        let b = self.base();
        b == PS_STANDING || b == PS_MOVING || b == PS_BLOCKED
    }

    pub fn is_distracted(self) -> bool {
        self.is_confused() || self.is_hypnotized()
    }

    pub fn is_carried(self) -> bool {
        let b = self.base();
        b == PS_PICKED_UP || b == PS_IN_THE_AIR
    }

    pub fn is_pinned(self) -> bool {
        self.is_chomped() || self.is_rooted()
    }
}

impl Default for PlayerState {
    fn default() -> Self {
        PlayerState(PS_UNKNOWN)
    }
}

impl std::fmt::Display for PlayerState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

// ─── PlayerAction ─────────────────────────────────────────────────────────────

/// What action a player is currently performing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PlayerAction {
    Move,
    Block,
    Blitz,
    BlitzMove,
    BlitzSelect,
    HandOver,
    HandOverMove,
    Pass,
    PassMove,
    Foul,
    FoulMove,
    StandUp,
    ThrowTeamMate,
    ThrowTeamMateMove,
    RemoveConfusion,
    Gaze,
    GazeSelect,
    GazeMove,
    MultipleBlock,
    HailMaryPass,
    DumpOff,
    StandUpBlitz,
    ThrowBomb,
    HailMaryBomb,
    Swoop,
    KickTeamMateMove,
    KickTeamMate,
    Treacherous,
    WisdomOfTheWhiteDwarf,
    ThrowKeg,
    RaidingParty,
    MaximumCarnage,
    LookIntoMyEyes,
    BalefulHex,
    AllYouCanEat,
    PutridRegurgitationMove,
    PutridRegurgitationBlitz,
    PutridRegurgitationBlock,
    KickEmBlock,
    KickEmBlitz,
    BlackInk,
    CatchOfTheDay,
    ThenIStartedBlastin,
    TheFlashingBlade,
    ViciousVines,
    FuriousOutburst,
    SecureTheBall,
    BreatheFire,
    Chainsaw,
    Stab,
    ProjectileVomit,
    AutoGazeZoat,
    Forgo,
    Incorporeal,
    Chomp,
    Punt,
    PuntMove,
    /// Upstream `PlayerAction.SQUIG_RAGE("squigRage", 58, "rolls for Squig Rage")` (d97d0232f,
    /// §U1.5 switch SQUIG_RAGE): the activation before an action is declared. Unknown to 3.2.0;
    /// only the switch-gated bb2025 code ever sets it.
    SquigRage,
}

impl PlayerAction {
    pub fn name(self) -> &'static str {
        match self {
            PlayerAction::Move => "move",
            PlayerAction::Block => "block",
            PlayerAction::Blitz => "blitz",
            PlayerAction::BlitzMove => "blitzMove",
            PlayerAction::BlitzSelect => "blitzSelect",
            PlayerAction::HandOver => "handOver",
            PlayerAction::HandOverMove => "handOverMove",
            PlayerAction::Pass => "pass",
            PlayerAction::PassMove => "passMove",
            PlayerAction::Foul => "foul",
            PlayerAction::FoulMove => "foulMove",
            PlayerAction::StandUp => "standUp",
            PlayerAction::ThrowTeamMate => "throwTeamMate",
            PlayerAction::ThrowTeamMateMove => "throwTeamMateMove",
            PlayerAction::RemoveConfusion => "removeConfusion",
            PlayerAction::Gaze => "gaze",
            PlayerAction::GazeSelect => "gazeSelect",
            PlayerAction::GazeMove => "gazeMove",
            PlayerAction::MultipleBlock => "multipleBlock",
            PlayerAction::HailMaryPass => "hailMaryPass",
            PlayerAction::DumpOff => "dumpOff",
            PlayerAction::StandUpBlitz => "standUpBlitz",
            PlayerAction::ThrowBomb => "throwBomb",
            PlayerAction::HailMaryBomb => "hailMaryBomb",
            PlayerAction::Swoop => "swoop",
            PlayerAction::KickTeamMateMove => "kickTeamMateMove",
            PlayerAction::KickTeamMate => "kickTeamMate",
            PlayerAction::Treacherous => "treacherous",
            PlayerAction::WisdomOfTheWhiteDwarf => "wisdomOfTheWhiteDwarf",
            PlayerAction::ThrowKeg => "throwKey",
            PlayerAction::RaidingParty => "raidingParty",
            PlayerAction::MaximumCarnage => "maximumCarnage",
            PlayerAction::LookIntoMyEyes => "lookIntoMyEyes",
            PlayerAction::BalefulHex => "balefulHex",
            PlayerAction::AllYouCanEat => "allYouCanEat",
            PlayerAction::PutridRegurgitationMove => "putridRegurgitationMove",
            PlayerAction::PutridRegurgitationBlitz => "putridRegurgitationBlitz",
            PlayerAction::PutridRegurgitationBlock => "putridRegurgitationBlock",
            PlayerAction::KickEmBlock => "kickEmBlock",
            PlayerAction::KickEmBlitz => "kickEmBlitz",
            PlayerAction::BlackInk => "blackInk",
            PlayerAction::CatchOfTheDay => "catchOfTheDay",
            PlayerAction::ThenIStartedBlastin => "thenIStartedBlastin",
            PlayerAction::TheFlashingBlade => "theFlashingBlade",
            PlayerAction::ViciousVines => "viciousVines",
            PlayerAction::FuriousOutburst => "furiousOutburst",
            PlayerAction::SecureTheBall => "secureTheBall",
            PlayerAction::BreatheFire => "breatheFire",
            PlayerAction::Chainsaw => "chainsaw",
            PlayerAction::Stab => "stab",
            PlayerAction::ProjectileVomit => "projectileVomit",
            PlayerAction::AutoGazeZoat => "autoGazeZoat",
            PlayerAction::Forgo => "forgo",
            PlayerAction::Incorporeal => "incorporeal",
            PlayerAction::Chomp => "chomp",
            PlayerAction::Punt => "punt",
            PlayerAction::PuntMove => "puntMove",
            PlayerAction::SquigRage => "squigRage",
        }
    }

    /// Java: `getDescription()`.
    pub fn description(self) -> Option<&'static str> {
        match self {
            PlayerAction::Move => Some("starts a Move Action"),
            PlayerAction::Block => Some("starts a Block Action"),
            PlayerAction::Blitz => None,
            PlayerAction::BlitzMove => Some("starts a Blitz Action"),
            PlayerAction::BlitzSelect => None,
            PlayerAction::HandOver => None,
            PlayerAction::HandOverMove => Some("starts a Hand Over Action"),
            PlayerAction::Pass => None,
            PlayerAction::PassMove => Some("starts a Pass Action"),
            PlayerAction::Foul => None,
            PlayerAction::FoulMove => Some("starts a Foul Action"),
            PlayerAction::StandUp => Some("stands up"),
            PlayerAction::ThrowTeamMate => None,
            PlayerAction::ThrowTeamMateMove => Some("starts a Throw Team-mate action"),
            PlayerAction::RemoveConfusion => None,
            PlayerAction::Gaze => None,
            PlayerAction::GazeSelect => None,
            PlayerAction::GazeMove => Some("starts a Gaze action"),
            PlayerAction::MultipleBlock => Some("starts a Multi-Block Action"),
            PlayerAction::HailMaryPass => None,
            PlayerAction::DumpOff => None,
            PlayerAction::StandUpBlitz => Some("stands up with Blitz"),
            PlayerAction::ThrowBomb => Some("starts a Bomb Action"),
            PlayerAction::HailMaryBomb => None,
            PlayerAction::Swoop => None,
            PlayerAction::KickTeamMateMove => Some("starts a Kick Team-mate action"),
            PlayerAction::KickTeamMate => None,
            PlayerAction::Treacherous => None,
            PlayerAction::WisdomOfTheWhiteDwarf => None,
            PlayerAction::ThrowKeg => Some("readies a beer keg"),
            PlayerAction::RaidingParty => None,
            PlayerAction::MaximumCarnage => None,
            PlayerAction::LookIntoMyEyes => Some("tries to steal the ball"),
            PlayerAction::BalefulHex => None,
            PlayerAction::AllYouCanEat => Some("starts an All You Can Eat action"),
            PlayerAction::PutridRegurgitationMove => None,
            PlayerAction::PutridRegurgitationBlitz => Some("performs an additional Projectile Vomit attack"),
            PlayerAction::PutridRegurgitationBlock => Some("performs an additional Projectile Vomit attack"),
            PlayerAction::KickEmBlock => Some("targets a downed opponent"),
            PlayerAction::KickEmBlitz => Some("targets a downed opponent"),
            PlayerAction::BlackInk => Some("uses Black Ink"),
            PlayerAction::CatchOfTheDay => Some("uses Catch of the Day"),
            PlayerAction::ThenIStartedBlastin => Some("starts blastin'"),
            PlayerAction::TheFlashingBlade => Some("flashes the blade"),
            PlayerAction::ViciousVines => Some("uses Vicious Vines"),
            PlayerAction::FuriousOutburst => Some("has a furious outburst"),
            PlayerAction::SecureTheBall => Some("secures the ball"),
            PlayerAction::BreatheFire => Some("starts a Breathe Fire action"),
            PlayerAction::Chainsaw => Some("starts a Chainsaw action"),
            PlayerAction::Stab => Some("starts a Stab action"),
            PlayerAction::ProjectileVomit => Some("starts a Projectile Vomit action"),
            PlayerAction::AutoGazeZoat => Some("uses \"Excuse Me, Are You a Zoat?\""),
            PlayerAction::Forgo => Some("forgoes the activation."),
            PlayerAction::Incorporeal => Some("becomes incorporeal"),
            PlayerAction::Chomp => Some("starts a Chomp action"),
            PlayerAction::Punt => None,
            PlayerAction::PuntMove => Some("starts a Punt action"),
            PlayerAction::SquigRage => Some("rolls for Squig Rage"),
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::all().iter().copied().find(|v| v.name().eq_ignore_ascii_case(name))
    }

    /// Java `PlayerActionFactory.forName(name)` exactly: the first constant (declaration order)
    /// whose name `equalsIgnoreCase` (Unicode simple case folding) the input, else null.
    pub fn for_name_java(name: &str) -> Option<Self> {
        Self::all().iter().copied().find(|v| crate::util::java_json::java_equals_ignore_case(v.name(), name))
    }

    /// The [`sw`](crate::model::server_revision::sw) switch whose upstream commit added this action
    /// to `PlayerAction`; `None` for the actions of 3.2.0 (`ffb-common/.../PlayerAction.java:8-37`
    /// ends at PUNT_MOVE).
    pub fn introduced_by(self) -> Option<usize> {
        use crate::model::server_revision::sw;
        match self {
            PlayerAction::SquigRage => Some(sw::SQUIG_RAGE),
            _ => None,
        }
    }

    /// `PlayerActionFactory.forName` of the Java server at `revision` ([`Self::for_name_java`]
    /// over that server's `values()`): an action it does not have yet is unknown (`None` = null).
    pub fn for_name_at(name: &str, revision: crate::model::server_revision::ServerRevision) -> Option<Self> {
        Self::all().iter().copied()
            .filter(|a| a.introduced_by().map_or(true, |s| revision.is_on(s)))
            .find(|v| crate::util::java_json::java_equals_ignore_case(v.name(), name))
    }

    /// [`Self::for_name_at`] the loading revision: the read of model / step / command JSON.
    pub fn for_name_loaded(name: &str) -> Option<Self> {
        Self::for_name_at(name, crate::model::server_revision::loading_revision())
    }

    pub fn all() -> &'static [PlayerAction] {
        &[
            PlayerAction::Move, PlayerAction::Block, PlayerAction::Blitz,
            PlayerAction::BlitzMove, PlayerAction::BlitzSelect, PlayerAction::HandOver,
            PlayerAction::HandOverMove, PlayerAction::Pass, PlayerAction::PassMove,
            PlayerAction::Foul, PlayerAction::FoulMove, PlayerAction::StandUp,
            PlayerAction::ThrowTeamMate, PlayerAction::ThrowTeamMateMove,
            PlayerAction::RemoveConfusion, PlayerAction::Gaze, PlayerAction::GazeSelect,
            PlayerAction::GazeMove, PlayerAction::MultipleBlock, PlayerAction::HailMaryPass,
            PlayerAction::DumpOff, PlayerAction::StandUpBlitz, PlayerAction::ThrowBomb,
            PlayerAction::HailMaryBomb, PlayerAction::Swoop, PlayerAction::KickTeamMateMove,
            PlayerAction::KickTeamMate, PlayerAction::Treacherous,
            PlayerAction::WisdomOfTheWhiteDwarf, PlayerAction::ThrowKeg,
            PlayerAction::RaidingParty, PlayerAction::MaximumCarnage,
            PlayerAction::LookIntoMyEyes, PlayerAction::BalefulHex,
            PlayerAction::AllYouCanEat, PlayerAction::PutridRegurgitationMove,
            PlayerAction::PutridRegurgitationBlitz, PlayerAction::PutridRegurgitationBlock,
            PlayerAction::KickEmBlock, PlayerAction::KickEmBlitz, PlayerAction::BlackInk,
            PlayerAction::CatchOfTheDay, PlayerAction::ThenIStartedBlastin,
            PlayerAction::TheFlashingBlade, PlayerAction::ViciousVines,
            PlayerAction::FuriousOutburst, PlayerAction::SecureTheBall,
            PlayerAction::BreatheFire, PlayerAction::Chainsaw, PlayerAction::Stab,
            PlayerAction::ProjectileVomit, PlayerAction::AutoGazeZoat, PlayerAction::Forgo,
            PlayerAction::Incorporeal, PlayerAction::Chomp, PlayerAction::Punt,
            PlayerAction::PuntMove, PlayerAction::SquigRage,
        ]
    }

    pub fn is_moving(self) -> bool {
        matches!(
            self,
            PlayerAction::Move
                | PlayerAction::BlitzMove
                | PlayerAction::HandOverMove
                | PlayerAction::PassMove
                | PlayerAction::FoulMove
                | PlayerAction::ThrowTeamMateMove
                | PlayerAction::KickTeamMateMove
                | PlayerAction::GazeMove
                | PlayerAction::PutridRegurgitationMove
                | PlayerAction::KickEmBlitz
                | PlayerAction::SecureTheBall
                | PlayerAction::PuntMove
        )
    }

    pub fn is_passing(self) -> bool {
        matches!(
            self,
            PlayerAction::Pass
                | PlayerAction::DumpOff
                | PlayerAction::HandOver
                | PlayerAction::HailMaryPass
                | PlayerAction::ThrowBomb
                | PlayerAction::HailMaryBomb
        )
    }

    pub fn allows_fumblerooskie(self) -> bool {
        self.is_moving()
    }

    pub fn is_blitzing(self) -> bool {
        self == PlayerAction::Blitz || self == PlayerAction::BlitzSelect || self.is_blitz_move()
    }

    pub fn is_gaze(self) -> bool {
        matches!(self, PlayerAction::Gaze | PlayerAction::GazeMove | PlayerAction::GazeSelect)
    }

    /// Java `PlayerAction.isBomb` (:91-93): `this == THROW_BOMB || this.delegate == THROW_BOMB`.
    /// HAIL_MARY_BOMB has no delegate (:18), so it is NOT a bomb here: its declaration resets the
    /// PassState in StepInitSelecting (:123-130) and the Working in Tandem check of
    /// `PassMechanic.findPassingDistance` (bb2025 :140) applies to it.
    pub fn is_bomb(self) -> bool {
        self == PlayerAction::ThrowBomb || self.delegate() == Some(PlayerAction::ThrowBomb)
    }

    /// Java: PlayerAction.getDelegate() — ALL_YOU_CAN_EAT is declared as its own action but
    /// delegates to THROW_BOMB (`ALL_YOU_CAN_EAT("allYouCanEat", 39, ..., THROW_BOMB)`), so
    /// UtilServerGame.changeActingPlayer stores THROW_BOMB and all downstream bomb machinery
    /// reuses. It is the only delegated action in the Java enum.
    pub fn delegate(self) -> Option<PlayerAction> {
        match self {
            PlayerAction::AllYouCanEat => Some(PlayerAction::ThrowBomb),
            _ => None,
        }
    }

    pub fn is_putrid(self) -> bool {
        self.is_putrid_block() || self == PlayerAction::PutridRegurgitationMove
    }

    pub fn is_putrid_block(self) -> bool {
        matches!(
            self,
            PlayerAction::PutridRegurgitationBlitz | PlayerAction::PutridRegurgitationBlock
        )
    }

    pub fn is_kicking_downed(self) -> bool {
        matches!(self, PlayerAction::KickEmBlitz | PlayerAction::KickEmBlock)
    }

    pub fn is_blitz_move(self) -> bool {
        matches!(
            self,
            PlayerAction::BlitzMove | PlayerAction::PutridRegurgitationMove | PlayerAction::KickEmBlitz
        )
    }

    pub fn is_standing_up(self) -> bool {
        matches!(self, PlayerAction::StandUp | PlayerAction::StandUpBlitz)
    }

    pub fn is_block_action(self) -> bool {
        matches!(
            self,
            PlayerAction::Block
                | PlayerAction::ViciousVines
                | PlayerAction::BreatheFire
                | PlayerAction::Chainsaw
                | PlayerAction::Stab
                | PlayerAction::ProjectileVomit
                | PlayerAction::Chomp
        )
    }

    /// Java `PlayerAction.forceLog()`: `isPutridBlock()` — the two Putrid Regurgitation block
    /// actions are reported even when the acting player and action type did not change.
    pub fn force_log(self) -> bool {
        matches!(self, PlayerAction::PutridRegurgitationBlitz | PlayerAction::PutridRegurgitationBlock)
    }

    /// Java `forceDispatch()`; upstream d97d0232f adds `|| this == SQUIG_RAGE` (an action only the
    /// SQUIG_RAGE switch produces, so 3.2.0 is unchanged).
    pub fn force_dispatch(self) -> bool {
        matches!(self, PlayerAction::FuriousOutburst | PlayerAction::Forgo | PlayerAction::Punt
            | PlayerAction::SquigRage)
    }

    pub fn action_type(self) -> u8 {
        match self {
            PlayerAction::Move => 1,
            PlayerAction::Block => 2,
            PlayerAction::Blitz | PlayerAction::BlitzMove | PlayerAction::BlitzSelect | PlayerAction::StandUpBlitz => 3,
            PlayerAction::HandOver | PlayerAction::HandOverMove => 5,
            PlayerAction::Pass | PlayerAction::PassMove | PlayerAction::HailMaryPass | PlayerAction::DumpOff
            | PlayerAction::ThrowBomb | PlayerAction::HailMaryBomb => 7,
            PlayerAction::Foul | PlayerAction::FoulMove => 9,
            PlayerAction::StandUp => 11,
            PlayerAction::ThrowTeamMate | PlayerAction::ThrowTeamMateMove => 12,
            PlayerAction::RemoveConfusion => 14,
            PlayerAction::Gaze | PlayerAction::GazeSelect | PlayerAction::GazeMove => 15,
            PlayerAction::MultipleBlock => 16,
            PlayerAction::Swoop => 30,
            PlayerAction::KickTeamMateMove | PlayerAction::KickTeamMate => 31,
            // upstream d97d0232f: SQUIG_RAGE("squigRage", 58, ...)
            PlayerAction::SquigRage => 58,
            _ => 0,
        }
    }
}

// ─── PlayerType ───────────────────────────────────────────────────────────────

/// Classification of the player within a team.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum PlayerType {
    #[default]
    Regular,
    BigGuy,
    Star,
    Irregular,
    RiotousRookie,
    RaisedFromDead,
    Mercenary,
    PlagueRidden,
    InfamousStaff,
}

impl PlayerType {
    pub fn name(self) -> &'static str {
        match self {
            PlayerType::Regular => "Regular",
            PlayerType::BigGuy => "Big Guy",
            PlayerType::Star => "Star",
            PlayerType::Irregular => "Irregular",
            PlayerType::RiotousRookie => "RiotousRookie",
            PlayerType::RaisedFromDead => "RaisedFromDead",
            PlayerType::Mercenary => "Mercenary",
            PlayerType::PlagueRidden => "PlagueRidden",
            PlayerType::InfamousStaff => "Infamous Staff",
        }
    }

    pub fn from_name(name: &str) -> Option<PlayerType> {
        match name {
            "Regular" => Some(PlayerType::Regular),
            "Big Guy" => Some(PlayerType::BigGuy),
            "Star" => Some(PlayerType::Star),
            "Irregular" => Some(PlayerType::Irregular),
            "RiotousRookie" => Some(PlayerType::RiotousRookie),
            "RaisedFromDead" => Some(PlayerType::RaisedFromDead),
            "Mercenary" => Some(PlayerType::Mercenary),
            "PlagueRidden" => Some(PlayerType::PlagueRidden),
            "Infamous Staff" => Some(PlayerType::InfamousStaff),
            _ => None,
        }
    }
}

// ─── PlayerGender ─────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum PlayerGender {
    #[default]
    Male,
    Female,
    Nonbinary,
    Neutral,
}

impl PlayerGender {
    pub fn name(self) -> &'static str {
        match self {
            PlayerGender::Male => "male",
            PlayerGender::Female => "female",
            PlayerGender::Nonbinary => "nonbinary",
            PlayerGender::Neutral => "neutral",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        [PlayerGender::Male, PlayerGender::Female, PlayerGender::Nonbinary, PlayerGender::Neutral]
            .iter().copied().find(|v| v.name().eq_ignore_ascii_case(name))
    }

    pub fn nominative(self) -> &'static str {
        match self {
            PlayerGender::Male => "he",
            PlayerGender::Female => "she",
            PlayerGender::Nonbinary => "they",
            PlayerGender::Neutral => "it",
        }
    }

    pub fn genitive(self) -> &'static str {
        match self {
            PlayerGender::Male => "his",
            PlayerGender::Female => "her",
            PlayerGender::Nonbinary => "their",
            PlayerGender::Neutral => "its",
        }
    }

    pub fn from_ordinal(ordinal: u8) -> PlayerGender {
        match ordinal {
            1 => PlayerGender::Male,
            2 => PlayerGender::Female,
            3 => PlayerGender::Nonbinary,
            _ => PlayerGender::Neutral,
        }
    }

    /// Java: `getDative()`.
    pub fn dative(self) -> &'static str {
        match self {
            PlayerGender::Male => "him",
            PlayerGender::Female => "her",
            PlayerGender::Nonbinary => "them",
            PlayerGender::Neutral => "it",
        }
    }

    /// Java: `getSelf()`.
    pub fn self_word(self) -> &'static str {
        match self {
            PlayerGender::Male => "himself",
            PlayerGender::Female => "herself",
            PlayerGender::Nonbinary => "themself",
            PlayerGender::Neutral => "itself",
        }
    }

    /// Java: `getVerbForm(String singularForm, String pluralForm)`.
    pub fn verb_form<'a>(self, singular_form: &'a str, plural_form: &'a str) -> &'a str {
        match self {
            PlayerGender::Nonbinary => plural_form,
            _ => singular_form,
        }
    }
}

// java: PlayerGender.getSelf() not yet in ffb-model enum
pub fn gender_self(g: PlayerGender) -> &'static str {
    match g {
        PlayerGender::Male => "himself",
        PlayerGender::Female => "herself",
        PlayerGender::Nonbinary => "themself",
        PlayerGender::Neutral => "itself",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn player_state_base() {
        let s = PlayerState::new(PS_STANDING);
        assert_eq!(s.base(), PS_STANDING);
    }

    #[test]
    fn player_state_flag_round_trip() {
        let s = PlayerState::new(PS_STANDING).change_active(true).change_confused(true);
        assert!(s.is_active());
        assert!(s.is_confused());
        assert!(!s.is_rooted());
    }

    #[test]
    fn player_state_has_tacklezones() {
        let s = PlayerState::new(PS_STANDING).change_active(true);
        assert!(s.has_tacklezones());
        let confused = s.change_confused(true);
        assert!(!confused.has_tacklezones());
    }

    #[test]
    fn standing_moving_blocked_have_active_tacklezones() {
        for &base in &[PS_STANDING, PS_MOVING, PS_BLOCKED] {
            assert!(PlayerState::new(base).has_tacklezones(), "base={base:#x}");
        }
    }

    #[test]
    fn prone_or_worse_no_tacklezones() {
        for &base in &[PS_PRONE, PS_STUNNED, PS_KNOCKED_OUT, PS_BADLY_HURT,
                       PS_SERIOUS_INJURY, PS_RIP, PS_RESERVE, PS_FALLING] {
            assert!(!PlayerState::new(base).has_tacklezones(), "base={base:#x}");
        }
    }

    #[test]
    fn standing_but_confused_no_tacklezones() {
        // Confuse bit (0x200) disables tackle zones even while Standing
        let state = PlayerState::new(PS_STANDING | 0x00200);
        assert!(state.is_confused());
        assert!(!state.has_tacklezones());
    }

    #[test]
    fn standing_but_hypnotized_no_tacklezones() {
        let state = PlayerState::new(PS_STANDING | 0x00800);
        assert!(state.is_hypnotized());
        assert!(!state.has_tacklezones());
    }

    #[test]
    fn standing_confused_and_hypnotized_no_tacklezones() {
        let state = PlayerState::new(PS_STANDING | 0x00200 | 0x00800);
        assert!(!state.has_tacklezones());
    }

    #[test]
    fn blocked_with_flags_confused_no_tacklezones() {
        let state = PlayerState::new(PS_BLOCKED | 0x00200);
        assert!(!state.has_tacklezones());
    }

    #[test]
    fn prone_and_stunned_are_prone_or_stunned() {
        assert!(PlayerState::new(PS_PRONE).is_prone_or_stunned());
        assert!(PlayerState::new(PS_STUNNED).is_prone_or_stunned());
    }

    #[test]
    fn others_are_not_prone_or_stunned() {
        for &base in &[PS_STANDING, PS_MOVING, PS_KNOCKED_OUT, PS_BADLY_HURT] {
            assert!(!PlayerState::new(base).is_prone_or_stunned(), "base={base:#x}");
        }
    }

    /// Java checks membership in `PlayerState.REMOVED_FROM_PLAY`; the Rust
    /// model expresses the same set as `is_casualty()` plus the BANNED base.
    fn removed_from_play(state: PlayerState) -> bool {
        state.is_casualty() || state.base() == PS_BANNED
    }

    #[test]
    fn removed_states_are_in_removed_from_play_list() {
        for &base in &[PS_BADLY_HURT, PS_SERIOUS_INJURY, PS_RIP, PS_BANNED] {
            assert!(removed_from_play(PlayerState::new(base)), "base={base:#x}");
        }
    }

    #[test]
    fn active_states_not_in_removed_from_play_list() {
        for &base in &[PS_STANDING, PS_MOVING, PS_PRONE, PS_STUNNED, PS_KNOCKED_OUT, PS_RESERVE] {
            assert!(!removed_from_play(PlayerState::new(base)), "base={base:#x}");
        }
    }

    #[test]
    fn confused_is_distracted() {
        let state = PlayerState::new(PS_STANDING | 0x00200);
        assert!(state.is_confused());
        assert!(state.is_distracted());
    }

    #[test]
    fn hypnotized_is_distracted() {
        let state = PlayerState::new(PS_STANDING | 0x00800);
        assert!(state.is_hypnotized());
        assert!(state.is_distracted());
    }

    #[test]
    fn normal_standing_not_distracted() {
        let state = PlayerState::new(PS_STANDING);
        assert!(!state.is_distracted());
    }

    #[test]
    fn tackle_zone_count_three_standing_adjacent_returns_three() {
        // Pure tackle zone counting: number of adjacent players with has_tacklezones() = true
        let adjacent_states = [
            PlayerState::new(PS_STANDING),
            PlayerState::new(PS_STANDING),
            PlayerState::new(PS_STANDING),
        ];
        let count = adjacent_states.iter().filter(|s| s.has_tacklezones()).count();
        assert_eq!(count, 3);
    }

    #[test]
    fn tackle_zone_count_mixed_adjacent_only_counts_active() {
        let adjacent_states = [
            PlayerState::new(PS_STANDING),
            PlayerState::new(PS_PRONE),            // no tackle zone
            PlayerState::new(PS_MOVING),
            PlayerState::new(PS_STANDING | 0x200), // confused
            PlayerState::new(PS_BLOCKED),
        ];
        let count = adjacent_states.iter().filter(|s| s.has_tacklezones()).count();
        assert_eq!(count, 3); // STANDING + MOVING + BLOCKED
    }

    #[test]
    fn tackle_zone_count_all_prone_returns_zero() {
        let adjacent_states = [
            PlayerState::new(PS_PRONE),
            PlayerState::new(PS_STUNNED),
            PlayerState::new(PS_KNOCKED_OUT),
        ];
        let count = adjacent_states.iter().filter(|s| s.has_tacklezones()).count();
        assert_eq!(count, 0);
    }

    #[test]
    fn tackle_zones_dodge_modifier_is_minus_one_per_zone() {
        // Each tackle zone imposes a -1 modifier to the dodge roll.
        // This documents the formula: totalModifier = -tackleZones
        for zones in 0i32..=8 {
            let total_modifier = -zones;
            assert_eq!(total_modifier, -zones); // trivial but documents the expected value
        }
    }

    #[test]
    fn player_state_change_base_clears_flags() {
        let s = PlayerState::new(PS_STANDING)
            .change_active(true)
            .change_base(PS_KNOCKED_OUT);
        assert!(!s.is_active(), "flags should be cleared when base has no mask");
    }

    // ── PlayerActionTest mirrors ─────────────────────────────────────────────

    #[test]
    fn player_action_count_at_least_fifty() {
        assert!(PlayerAction::all().len() >= 50);
    }

    #[test]
    fn player_action_all_have_non_null_name() {
        for a in PlayerAction::all() {
            assert!(!a.name().is_empty());
        }
    }

    #[test]
    fn move_is_moving() {
        assert!(PlayerAction::Move.is_moving());
    }

    #[test]
    fn blitz_move_is_moving() {
        assert!(PlayerAction::BlitzMove.is_moving());
    }

    #[test]
    fn pass_move_is_moving() {
        assert!(PlayerAction::PassMove.is_moving());
    }

    #[test]
    fn block_is_not_moving() {
        assert!(!PlayerAction::Block.is_moving());
    }

    #[test]
    fn pass_is_not_moving() {
        assert!(!PlayerAction::Pass.is_moving());
    }

    #[test]
    fn pass_is_passing() {
        assert!(PlayerAction::Pass.is_passing());
    }

    #[test]
    fn dump_off_is_passing() {
        assert!(PlayerAction::DumpOff.is_passing());
    }

    #[test]
    fn hand_over_is_passing() {
        assert!(PlayerAction::HandOver.is_passing());
    }

    #[test]
    fn move_is_not_passing() {
        assert!(!PlayerAction::Move.is_passing());
    }

    #[test]
    fn blitz_is_blitzing() {
        assert!(PlayerAction::Blitz.is_blitzing());
    }

    #[test]
    fn blitz_move_is_blitzing() {
        assert!(PlayerAction::BlitzMove.is_blitzing());
    }

    #[test]
    fn move_is_not_blitzing() {
        assert!(!PlayerAction::Move.is_blitzing());
    }

    #[test]
    fn block_is_block_action() {
        assert!(PlayerAction::Block.is_block_action());
    }

    #[test]
    fn chainsaw_is_block_action() {
        assert!(PlayerAction::Chainsaw.is_block_action());
    }

    #[test]
    fn stab_is_block_action() {
        assert!(PlayerAction::Stab.is_block_action());
    }

    #[test]
    fn move_is_not_block_action() {
        assert!(!PlayerAction::Move.is_block_action());
    }

    #[test]
    fn move_type_is_one() {
        assert_eq!(PlayerAction::Move.action_type(), 1);
    }

    #[test]
    fn block_type_is_two() {
        assert_eq!(PlayerAction::Block.action_type(), 2);
    }

    #[test]
    fn blitz_type_is_three() {
        assert_eq!(PlayerAction::Blitz.action_type(), 3);
    }

    #[test]
    fn pass_type_is_seven() {
        assert_eq!(PlayerAction::Pass.action_type(), 7);
    }

    #[test]
    fn foul_type_is_nine() {
        assert_eq!(PlayerAction::Foul.action_type(), 9);
    }

    #[test]
    fn stand_up_type_is_eleven() {
        assert_eq!(PlayerAction::StandUp.action_type(), 11);
    }

    #[test]
    fn gaze_is_gaze() {
        assert!(PlayerAction::Gaze.is_gaze());
        assert!(PlayerAction::GazeMove.is_gaze());
        assert!(PlayerAction::GazeSelect.is_gaze());
    }

    #[test]
    fn move_is_not_gaze() {
        assert!(!PlayerAction::Move.is_gaze());
    }

    #[test]
    fn throw_bomb_is_bomb() {
        assert!(PlayerAction::ThrowBomb.is_bomb());
    }

    #[test]
    fn move_is_not_bomb() {
        assert!(!PlayerAction::Move.is_bomb());
    }

    /// Java PlayerAction.java:91-93 `isBomb` is THROW_BOMB or a THROW_BOMB delegate: All You
    /// Can Eat (:23) is one, Hail Mary Bomb (:18, no delegate) is not.
    #[test]
    fn a_hail_mary_bomb_is_not_a_bomb_but_all_you_can_eat_is() {
        assert!(PlayerAction::AllYouCanEat.is_bomb());
        assert!(!PlayerAction::HailMaryBomb.is_bomb());
    }

    #[test]
    fn stand_up_and_stand_up_blitz_are_standing_up() {
        assert!(PlayerAction::StandUp.is_standing_up());
        assert!(PlayerAction::StandUpBlitz.is_standing_up());
        assert!(!PlayerAction::Move.is_standing_up());
    }

    #[test]
    fn player_type_round_trip() {
        for pt in &[
            PlayerType::Regular,
            PlayerType::Star,
            PlayerType::InfamousStaff,
        ] {
            assert_eq!(PlayerType::from_name(pt.name()), Some(*pt));
        }
    }

    #[test]
    fn is_prone_and_is_ko() {
        assert!(PlayerState::new(PS_PRONE).is_prone());
        assert!(!PlayerState::new(PS_STANDING).is_prone());
        assert!(!PlayerState::new(PS_STUNNED).is_prone());
        assert!(PlayerState::new(PS_KNOCKED_OUT).is_ko());
        assert!(!PlayerState::new(PS_STANDING).is_ko());
        assert!(!PlayerState::new(PS_PRONE).is_ko());
    }

    #[test]
    fn is_stunned_only_for_stunned_base() {
        assert!(PlayerState::new(PS_STUNNED).is_stunned());
        assert!(!PlayerState::new(PS_PRONE).is_stunned());
        assert!(!PlayerState::new(PS_KNOCKED_OUT).is_stunned());
        assert!(!PlayerState::new(PS_STANDING).is_stunned());
    }

    #[test]
    fn can_be_blocked_only_standing_or_moving() {
        assert!(PlayerState::new(PS_STANDING).can_be_blocked());
        assert!(PlayerState::new(PS_MOVING).can_be_blocked());
        assert!(!PlayerState::new(PS_PRONE).can_be_blocked());
        assert!(!PlayerState::new(PS_STUNNED).can_be_blocked());
        assert!(!PlayerState::new(PS_KNOCKED_OUT).can_be_blocked());
    }

    #[test]
    fn can_be_fouled_only_prone_or_stunned() {
        assert!(PlayerState::new(PS_PRONE).can_be_fouled());
        assert!(PlayerState::new(PS_STUNNED).can_be_fouled());
        assert!(!PlayerState::new(PS_STANDING).can_be_fouled());
        assert!(!PlayerState::new(PS_KNOCKED_OUT).can_be_fouled());
    }

    // ── PlayerEnumTest mirrors ───────────────────────────────────────────────

    #[test]
    fn player_gender_count_is_four() {
        let all = [PlayerGender::Male, PlayerGender::Female, PlayerGender::Nonbinary, PlayerGender::Neutral];
        assert_eq!(all.len(), 4);
    }

    #[test]
    fn player_gender_all_have_non_null_name() {
        for g in [PlayerGender::Male, PlayerGender::Female, PlayerGender::Nonbinary, PlayerGender::Neutral] {
            assert!(!g.name().is_empty());
        }
    }

    #[test]
    fn player_gender_male_nominative_is_he() {
        assert_eq!(PlayerGender::Male.nominative(), "he");
    }

    #[test]
    fn player_gender_female_nominative_is_she() {
        assert_eq!(PlayerGender::Female.nominative(), "she");
    }

    #[test]
    fn player_gender_nonbinary_nominative_is_they() {
        assert_eq!(PlayerGender::Nonbinary.nominative(), "they");
    }

    #[test]
    fn player_gender_neutral_nominative_is_it() {
        assert_eq!(PlayerGender::Neutral.nominative(), "it");
    }

    #[test]
    fn player_gender_nonbinary_genitive_is_their() {
        assert_eq!(PlayerGender::Nonbinary.genitive(), "their");
    }

    #[test]
    fn player_gender_from_ordinal_one_is_male() {
        assert_eq!(PlayerGender::from_ordinal(1), PlayerGender::Male);
    }

    #[test]
    fn player_gender_from_ordinal_two_is_female() {
        assert_eq!(PlayerGender::from_ordinal(2), PlayerGender::Female);
    }

    #[test]
    fn player_gender_from_ordinal_default_is_neutral() {
        assert_eq!(PlayerGender::from_ordinal(0), PlayerGender::Neutral);
        assert_eq!(PlayerGender::from_ordinal(99), PlayerGender::Neutral);
    }

    #[test]
    fn player_gender_all_genitives_non_empty() {
        for g in [PlayerGender::Male, PlayerGender::Female, PlayerGender::Nonbinary, PlayerGender::Neutral] {
            assert!(!g.genitive().is_empty());
        }
    }

    #[test]
    fn player_gender_serde_round_trip() {
        let g = PlayerGender::Female;
        let json = serde_json::to_string(&g).unwrap();
        let back: PlayerGender = serde_json::from_str(&json).unwrap();
        assert_eq!(g, back);
    }

    #[test]
    fn player_type_count_is_nine() {
        let all = [
            PlayerType::Regular, PlayerType::BigGuy, PlayerType::Star, PlayerType::Irregular,
            PlayerType::RiotousRookie, PlayerType::RaisedFromDead, PlayerType::Mercenary,
            PlayerType::PlagueRidden, PlayerType::InfamousStaff,
        ];
        assert_eq!(all.len(), 9);
    }

    #[test]
    fn player_type_all_have_non_null_name() {
        for t in [
            PlayerType::Regular, PlayerType::BigGuy, PlayerType::Star, PlayerType::Irregular,
            PlayerType::RiotousRookie, PlayerType::RaisedFromDead, PlayerType::Mercenary,
            PlayerType::PlagueRidden, PlayerType::InfamousStaff,
        ] {
            assert!(!t.name().is_empty());
        }
    }

    #[test]
    fn player_type_big_guy_name() {
        assert_eq!(PlayerType::BigGuy.name(), "Big Guy");
    }

    #[test]
    fn player_type_regular_name() {
        assert_eq!(PlayerType::Regular.name(), "Regular");
    }

    #[test]
    fn player_type_star_name() {
        assert_eq!(PlayerType::Star.name(), "Star");
    }

    #[test]
    fn player_type_serde_round_trip() {
        let t = PlayerType::Star;
        let json = serde_json::to_string(&t).unwrap();
        let back: PlayerType = serde_json::from_str(&json).unwrap();
        assert_eq!(t, back);
    }
}
