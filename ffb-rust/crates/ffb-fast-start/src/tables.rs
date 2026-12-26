//! The row types of the generated tables (`data25.rs`).

/// A keyword as `Keyword::for_name` of the newest server revision reads it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kw {
    /// An official keyword: its place in `ffb_fast::state::keyword::NAMES`.
    Off(u8),
    /// A custom keyword: Java's `key(name)` (trimmed, lower case).
    Custom(&'static str),
    /// An official keyword whose name is not in `keyword::NAMES` (the fast core cannot name it).
    NoName,
}

/// What the player table holds of a player made from a position, before the keywords are
/// numbered for a match (`convert::player_data`, with the keywords as `Kw`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Proto {
    /// MA, ST, AG, PA, AV with modifiers.
    pub stats: [i8; 5],
    pub base_agility: i8,
    pub base_strength: i8,
    /// `all_skill_ids()` as `SkillSet` words.
    pub skills: [u64; 4],
    pub lineman: bool,
    pub thrall: bool,
    pub can_pass: bool,
    pub niggling: i8,
    pub mighty_blow: i8,
    pub blood_lust: i8,
    pub weapon_penalty: i8,
    pub loner: i8,
    /// The player type is Star (`convert::player_data`'s `star`).
    pub star: bool,
    /// The position's keywords, in its order.
    pub keywords: &'static [Kw],
    /// The keywords that `is_can_get_even_with`.
    pub get_even: &'static [Kw],
    /// The parts of the player's Hatred values (only with `canRerollSingleSkull`).
    pub hates: &'static [Kw],
    /// The value of his skill with `canRerollSingleSkull` without the temporary ones, "" for
    /// none (`PlayerData::hatred`, `game_start::hatred_bits`).
    pub hatred: &'static str,
    /// The player has a skill with `hasToRollToPassBallOn`.
    pub animosity: bool,
    /// One of its values is "all".
    pub animosity_all: bool,
    /// The parts of its values (split on ';').
    pub animosity_parts: &'static [Kw],
    /// The position's skills (`starting_skills`) in order: `SkillId` discriminant and value.
    pub start: &'static [(u8, Option<&'static str>)],
    /// `skill_categories_normal`: bit = `SkillCategory` discriminant.
    pub categories: u16,
}

/// `SkillRow::category` of a skill outside the bb2025 ruleset.
pub const NO_CATEGORY: u8 = 0xff;

/// What the start reads of a skill (`SKILLS`, by `SkillId` discriminant).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SkillRow {
    /// `skill_flag` bits.
    pub flags: u8,
    /// `SkillId::default_skill_value`.
    pub default: i8,
    /// Intensive Training (`convert::trainable`): the skill's bb2025 `SkillCategory`
    /// discriminant, `NO_CATEGORY` outside the ruleset (`SkillFactory::name_in`).
    pub category: u8,
    /// `can_be_assigned_to` needs a skill of `need` (StrongArm, Bullseye: canThrowTeamMates;
    /// LethalFlight: canBeThrown; Saboteur: getsSentOffAtEndOfDrive) ...
    pub needs: bool,
    pub need: [u64; 4],
    /// ... else none of `conflicts`: the skills whose bb2025 properties hold one of its
    /// conflicting properties (`SkillSet` words).
    pub conflicts: [u64; 4],
}

/// `SkillRow::flags`.
pub mod skill_flag {
    /// `properties()` holds `getsSentOffAtEndOfDrive` (the secret weapon penalty).
    pub const SENT_OFF: u8 = 1 << 0;
    /// `properties()` holds `hasToRollToUseTeamReroll` (Loner).
    pub const LONER: u8 = 1 << 1;
    /// `properties_for(Bb2025)` holds `canRerollSingleSkull` (Hatred).
    pub const SINGLE_SKULL: u8 = 1 << 2;
    /// `properties()` holds `hasToRollToPassBallOn` (Animosity).
    pub const PASS_BALL_ON: u8 = 1 << 3;
    /// `get_skill_int_value`'s ROLL evaluator (the least of several values).
    pub const ROLL: u8 = 1 << 4;
    /// Bits 5-7: the stat its `PlayerModifier` raises (`STAT_*`), 0 for none.
    pub const STAT_SHIFT: u8 = 5;
    pub const STAT_MA: u8 = 1;
    pub const STAT_ST: u8 = 2;
    pub const STAT_AG: u8 = 3;
    pub const STAT_PA: u8 = 4;
    pub const STAT_AV: u8 = 5;
}

/// One hireable star (`data/star_players/bb2025.json`): its players, as `apply_star` makes them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct StarRow {
    pub id: &'static str,
    /// The squads that may hire it (`eligible`).
    pub eligible: &'static [&'static str],
    /// Indexes into `STAR_PLAYERS`: `first .. first + count`.
    pub first: u16,
    pub count: u16,
}

/// One player of a star: `Player::from_position` of the star position (no player modifier).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct StarPlayerRow {
    pub id: &'static str,
    pub cost: i32,
    /// Star, Mercenary or Infamous Staff.
    pub mvp_never: bool,
    pub proto: Proto,
    /// The position's name: the player is `"{side} {name} {nr}"`.
    pub name: &'static str,
    /// `players::hire::STAR` / `STAFF` for the type STAR / INFAMOUS_STAFF, else 0.
    pub kind: u8,
    /// His Intensive Training count (`convert::trainable`).
    pub trainable: u8,
}

/// One position of a roster (`RosterPosition`), its infamous staff included.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PositionRow {
    pub id: &'static str,
    /// The index of its roster in `ROSTERS`.
    pub roster: u16,
    /// Star, Mercenary or Infamous Staff: never an MVP (`StepMvp::find_eligible_player_ids`).
    pub mvp_never: bool,
    pub quantity: i32,
    pub cost: i32,
    /// The roster JSON's `player_type` ("Star", "Infamous Staff", ...): what
    /// `make_team_from_roster` drafts from.
    pub json_type: &'static str,
    /// The player of a team file: `Player::from_position` and
    /// `apply_player_modifiers_from_behaviours`.
    pub team: Proto,
    /// The raised player: `Player::from_position` alone (`convert::raise_of`).
    pub raise: Proto,
    /// The position's name (`RosterPosition.name`): a hire candidate's name, and part of the
    /// name of a team file's player (`"{side} {name} {nr}"`).
    pub name: &'static str,
    /// `players::hire::STAR` / `STAFF` for a position of the type STAR / INFAMOUS_STAFF, else 0
    /// (`Hires::kind_slots` of a team's player).
    pub team_kind: u8,
    /// The team's player's Intensive Training count (`convert::trainable`).
    pub team_trainable: u8,
    /// The kind of the position's hire candidate (`players::hire::*`), 0 for IRREGULAR (none).
    pub hire_kind: u8,
    /// The hire candidate as `convert::hires_of` makes him (a mercenary with his type and Loner).
    pub hire: Proto,
    pub hire_trainable: u8,
    /// A mercenary candidate's `Hires::merc_drop` and `merc_keep` (`convert::merc_trainable`,
    /// the words of a `SkillSet`; 12-26).
    pub hire_merc_drop: [u64; 4],
    pub hire_merc_keep: [u64; 4],
    /// The riotous rookie of the position (`StepRiotousRookies::riotous_player`).
    pub rookie: Proto,
    pub rookie_trainable: u8,
}

/// One bb2025 roster (`bb2025_rosters()`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RosterRow {
    pub id: &'static str,
    pub name: &'static str,
    pub undead: bool,
    pub apothecary: bool,
    pub necromancer: bool,
    pub vampire_lord: bool,
    pub special_rules: &'static [&'static str],
    /// Its positions in `POSITIONS`: `first .. first + count`, the infamous staff last.
    pub first: u16,
    pub count: u16,
    /// Of those, the roster's positions without the infamous staff (`find_roster`'s
    /// `Roster.positions`, which the hires and the rookies read): `first .. first + positions`;
    /// the rest are its `infamous_staff`.
    pub positions: u16,
    /// `InjuryMechanic::raise_positions` (bb2025): indexes into `POSITIONS`, the engine's order.
    pub raise: &'static [u16],
}

/// Which teams use an inducement type's reduced cost option (`useReducedCostId(team)`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Reduce {
    /// None (the type has no override).
    Never,
    /// A team with the special rule Bribery and Corruption.
    Bribery,
    /// A team of a roster whose bit is set in `INDUCEMENT_ROSTER_REDUCED` (the roster's
    /// keywords or name).
    Roster,
}

/// One inducement type of `ffb_fast::state::ity::NAMES`, as `StepBuyInducements::inducementCosts`
/// reads its cost: `get_int_option(getActualCostId(team))`, 0 without a cost option.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CostRow {
    pub name: &'static str,
    /// The bb2025 collection of the default server revision has the type.
    pub held: bool,
    pub cost_id: Option<&'static str>,
    pub reduced_cost_id: Option<&'static str>,
    pub reduce: Reduce,
}

/// How a game option's value is read (`GameOptionBoolean`, `GameOptionInt`, `GameOptionString`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OptKind {
    Bool,
    Int,
    Text,
}

/// One `GameOptionId` with its factory default (`GameOptionFactory::create_game_option`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct OptionRow {
    pub name: &'static str,
    pub kind: OptKind,
    pub default: &'static str,
}
