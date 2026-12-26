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
    /// The player has a skill with `hasToRollToPassBallOn`.
    pub animosity: bool,
    /// One of its values is "all".
    pub animosity_all: bool,
    /// The parts of its values (split on ';').
    pub animosity_parts: &'static [Kw],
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
    /// `Roster.positions`, which the hires and the rookies read): `first .. first + positions`.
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
