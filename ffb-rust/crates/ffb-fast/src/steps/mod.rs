//! The ported BB2025 step kinds, one module each, and the tables that tie them to the machine
//! (`rules.rs`) and to the bridge.
//!
//! # What a step module holds
//!
//! - The payload layout: `pub const NAME: usize` per payload word (`Entry::p`), one word per
//!   field of the engine step that lives longer than one execution.
//! - `pub const FIELDS: &[Field]`: every such field as the engine step's JSON names it, so the
//!   bridge can load an entry from the engine's stack. `pub const UNSET: &[&str]`: JSON keys of
//!   fields the payload cannot hold (lists, injury results); a stack with one of them set is
//!   not entered.
//! - `pub fn start(ctx, e, fx) -> Flow` (`Step::start`), `pub fn command(ctx, e, a, fx) -> Flow`
//!   (`Step::handle_command`, only for a step that waits), `pub fn set_param(e, p) -> Recv`
//!   (`Step::set_parameter` with `consumes_parameter`; also called for the parameters a
//!   sequence gives the step when it is built), and `pub fn init_param(e, p)` only when the
//!   engine step overrides `init_parameter`.
//!
//! A rule path that is not ported returns `Flow::Unported`; a parameter the payload cannot
//! hold returns `Recv::Unknown`. Both stop native play at that point and never guess.
//!
//! # Porting a step (the rules every module follows)
//!
//! 1. **The source is the engine's live BB2025 step**, the one `make_step_for` in
//!    `ffb-engine/src/step/driver.rs` builds for `Rules::Bb2025` (several editions have a file
//!    of the same name). The game runs on the newest server revision: every
//!    `server_revision.is_on(..)` is true, `game.rules` is BB2025. Other editions are not
//!    ported.
//! 2. **Same state, same dice, same order.** Every change to the game the engine step makes is
//!    made here, in the same order; every die is drawn in the same order on the same stream
//!    (`Dice`). What is not state is left out: reports, sounds, animations, dialogs, debug
//!    logs, statistics that no rule reads, the prompt object itself.
//! 3. **Flow.** `StepOutcome::next()` → `Flow::Next`, `goto(l)` → `Flow::Goto(l)`, `cont()`
//!    (with or without a prompt) → `Flow::Continue`, a repeat → `Flow::Repeat`;
//!    `.publish(P)` → `fx.publish(key, value)`, `.then_publish` / `.then_push` likewise,
//!    `push_self` → `fx.push_self()`, a pushed sequence → the generator in `seqs.rs`. A
//!    generator that is not there yet: `Flow::Unported`.
//! 4. **Parameter values** (`Param::v`, and the same in a payload word): boolean 0 / 1, label
//!    `Label as i32`, player a slot ([`NO_PLAYER`] for none), coordinate `Coord::pack`, enum
//!    its discriminant ([`NONE`] for none). MOVE_STACK carries only the path's length; the
//!    squares are `Ctx::path`, which the publisher writes before it publishes.
//! 5. **Unported is exact.** Port every condition that decides whether the step does anything;
//!    return `Flow::Unported` at the branch that needs something the fast core does not hold
//!    (an injury, a re-roll offer, a skill use prompt, a model field `Position` lacks), never
//!    earlier and never by guessing. The cheap path (the step has nothing to do) must be
//!    exact, because it is what runs for most players.
//! 6. **No heap, no strings, no formatting** outside the unit tests (`tests/source_checks.rs`);
//!    the unit-test module is the last item of the file.
//! 7. **Unit tests** come from the engine step's own tests, for the paths that are ported, on
//!    `Position::blank()` with players placed by hand. The differential runner of
//!    `ffb-fast-bridge` then compares whole games.

use crate::dice::Dice;
use crate::enums::StepId;
use crate::machine::{Flow, Fx, Param, Recv};
use crate::rules::{goto_label, Action, Ctx};
use crate::stack::Entry;

// Group A: the tail of the Select sequence.
pub mod end_selecting;
pub mod wisdom_of_the_white_dwarf;
pub mod raiding_party;
pub mod auto_gaze_zoat;
pub mod black_ink;
pub mod jump_up;
pub mod reset_fumblerooskie;
pub mod stand_up;
// Group B: the activation rolls.
pub mod animal_savagery;
pub mod blood_lust;
pub mod bone_head;
pub mod init_activation;
pub mod really_stupid;
pub mod set_defender;
pub mod take_root;
pub mod unchannelled_fury;
// Group C: falls, injuries and the loose ball.
pub mod apothecary;
pub mod catch_scatter_throw_in;
pub mod getting_even;
pub mod handle_drop_player_context;
pub mod place_ball;
pub mod steady_footing;
pub mod trap_door;
// Group D: the head of the Move sequence.
pub mod dump_off;
pub mod foul_appearance;
pub mod hypnotic_gaze;
pub mod init_moving;
pub mod move_;
pub mod move_ball_and_chain;
pub mod trickster;
// Group E: the tail of the Move sequence.
pub mod diving_tackle;
pub mod drop_diving_tackler;
pub mod end_moving;
pub mod fall_down;
pub mod go_for_it;
pub mod jump;
pub mod move_dodge;
pub mod pick_up;
pub mod shadowing;
pub mod tentacles;
// Group F: the end of a player's action.
pub mod end_feeding;
pub mod init_feeding;
pub mod place_carried_player;
pub mod remove_target_selection_state;
pub mod stalling_player;
// Group G: the end of a turn.
pub mod block_ball_and_chain;
pub mod block_chainsaw;
pub mod block_choice;
pub mod block_dodge;
pub mod block_roll;
pub mod drop_falling_players;
pub mod followup;
pub mod pushback;
pub mod block_statistics;
pub mod both_down;
pub mod juggernaut;
pub mod wrestle;
pub mod breathe_fire;
pub mod chomp;
pub mod dauntless;
pub mod end_blocking;
pub mod hit_and_run;
pub mod init_blocking;
pub mod projectile_vomit;
// The blitz.
pub mod horns;
pub mod select_blitz_target;
pub mod select_blitz_target_end;
pub mod stab;

pub mod end_inducement;
pub mod end_turn;
pub mod forgone_stalling;
pub mod init_inducement;
pub mod weather_mage;
pub mod wizard;
pub mod throw_a_rock;
pub mod kickoff;
use kickoff::{
    animation, apply_kickoff_result, blitz_turn, dwarfen_wisdom, end_kickoff, init_kickoff, kick, kickoff_return, master_chef,
    result_roll,
    scatter_roll, scatter_roll_ask_after, swarming, touchback,
};
pub mod pick_me_up;
pub mod end_game;
use end_game::{
    assign_touchdowns, dedicated_fans, end_game as end_game_step, init_end_game, mvp, penalty_shootout, player_loss, winnings,
};
// Throw team-mate.
pub mod always_hungry;
pub mod throw_team_mate;
pub mod end_throw_team_mate;
pub mod eat_team_mate;
pub mod swoop;
pub mod init_throw_team_mate;
// The coin and the choice to receive.
pub mod coin_choice;
pub mod consume_parameter;
pub mod receive_choice;
// The foul.
pub mod bribes;
pub mod eject_player;
pub mod end_fouling;
pub mod foul;
pub mod foul_chainsaw;
pub mod init_fouling;
pub mod referee;
pub mod reset_to_move;
// The Pile Driver foul (12-26).
pub mod drop_acting_player;
pub mod pile_driver;
pub mod pro;
pub mod dispatch_scatter_player;
pub mod init_scatter_player;
pub mod end_scatter_player;
pub mod right_stuff;

pub mod end_passing;
pub mod init_passing;
pub mod pass_steps;
use pass_steps::{animosity, bombardier, dispatch_passing, hail_mary_pass, hand_over, intercept, missed_pass, pass, pass_block, resolve_pass};
pub mod bomb_steps;
use bomb_steps::{all_you_can_eat, end_bomb, init_bomb, recheck_explode_skill, resolve_bomb};
pub mod punt_steps;
use punt_steps::{end_punt, init_punt, punt_direction, punt_distance};
pub mod throw_keg_steps;
use throw_keg_steps::{end_throw_keg, throw_keg};
pub mod then_i_started_blastin;
use then_i_started_blastin::{blastin, end_blastin};
// The multiple block (12-26).
pub mod multi_block;
use multi_block::{
    apothecary_multiple, block_roll_multiple, dauntless_multiple, dispatch_dump_off, double_strength, foul_appearance_multiple,
    multiple_block_fork,
};
pub mod baleful_hex;
// Catch of the Day (12-26).
pub mod catch_of_the_day;
// Look Into My Eyes (12-26).
pub mod look_into_my_eyes;
use look_into_my_eyes::{init_look_into_my_eyes, look_into_my_eyes as look_into_my_eyes_step};
pub mod treacherous;
// Furious Outburst (12-26).
pub mod furious_outburst;
pub mod init_furious_outburst;
pub mod first_move_furious_outburst;
pub mod second_move_furious_outburst;
pub mod end_furious_outburst;
pub mod quick_bite;
pub mod next_step;
pub mod special_effect;
// The kick-off.
pub mod setup;
// The start of the game.
pub mod buy_inducements;
pub mod prayer;
pub mod prayers;
pub mod riotous_rookies;
// The standalone start of a game (F12.27; StepBuyInducements' `start` is in buy_inducements).
pub mod init_start_game;
pub mod petty_cash;
pub mod spectators;
pub mod weather;

/// How a JSON field of an engine step maps to a payload word.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FieldKind {
    /// `true` / `false` → 1 / 0.
    Bool,
    /// A JSON number.
    Int,
    /// A `PlayerState` id → `PState::to_word` (the base and every flag bit in 16 bits; read
    /// with `block_ball_and_chain::word_state`). A number that is no state refuses the step.
    State,
    /// A goto label (Java label string) → `Label as i16`.
    Label,
    /// A player id → slot.
    Player,
    /// `[x, y]` → `Coord::pack`.
    Coord,
    /// `[x, y]` → [`sq9_word`] (nine bits; `null` → 0). A square further than one step off the
    /// pitch refuses the step.
    Square9,
    /// A `PlayerAction` name → its discriminant.
    PlayerAction,
    /// One of these JSON strings → its index in the list.
    Names(&'static [&'static str]),
    /// A list → 1 when it has elements, else 0. For a `moveStack`: the squares are in
    /// `Ctx::path`, the step holds only whether it has them.
    NonEmpty,
    /// A list of block dice (`[2, 5]`, each 1 to 6) → [`pack_dice`]; `null` or `[]` → 0.
    Dice,
    /// A `PushbackSquare` object → `pushback::square_word`; `null` or absent → 0.
    PushbackSquare,
    /// An `InjuryResult` object → `Injury::words` in this word and the next, and the status
    /// and regeneration bits of the word after them (`apothecary::STATE`); `null` or absent → 0.
    Injury,
    /// A `SteadyFootingContext` object → `Sfc::pack`, its low 16 bits in this word and the
    /// rest above bit 0 of `steady_footing::SKIP`; `null` or absent → 0.
    SteadyFooting,
    /// The `InjuryResult` object of a foul → what the referee reads of it (`referee::F_*`:
    /// held, armour broken, the armour dice a double, the injury dice a double); `null` or
    /// absent → 0.
    FoulFacts,
    /// A team id → 1 for the home team, 0 for the away team.
    HomeTeam,
    /// A list of up to two player ids → slot + 1 in seven bits each, the first lowest; `null`
    /// or `[]` → 0.
    PlayerPair,
    /// A list → the number of its elements; `null` → 0.
    Count,
    /// A map of player id → boolean with at most one entry → `pushback::answer_word` (slot + 1,
    /// the boolean in bit 7); empty or `null` → 0. More entries refuse the step.
    PlayerAnswer,
    /// A boolean whose engine default is `true` → the field's `phase` bits are set when the
    /// JSON holds `false`; no payload word is written.
    PhaseWhenFalse,
    /// A list of up to `2 n` player ids → slot + 1 in seven bits each, two a word at bits 1 to
    /// 14 of the `n` words from this one (the first lowest; bit 0 of each word is another
    /// field's); `null` or `[]` → 0. A longer list refuses the step.
    PlayerRun(u8),
    /// A list of squares inside one 3 × 3 box → `place_ball::square_words` in this word and the
    /// next; `null` or `[]` → 0. Squares wider apart or off the pitch refuse the step.
    SquareSet,
    /// A list of player ids of one team → a bit a player (slot % TEAM_SLOTS), the low 16 bits
    /// in this word and the high 16 in the next; `null` or `[]` → 0.
    PlayerSet,
    /// StepEndTurn's player sets, a list of player ids of both teams (`null` or `[]`: none).
    /// `true`, the argued players, written by `end_turn::put_argued`; `false`, the failed
    /// bribes, written by `end_turn::put_failed`: a bit a team slot of each team (a player in
    /// team slot 17 or up refuses the step).
    TeamSet(bool),
    /// StepEndBlocking's knocked-down players, a list of player ids of both teams (`null` or
    /// `[]`: none), written by `end_blocking::put_knocked_set`: up to seven players of any slots
    /// (an eighth refuses the step; m37 r11).
    KnockedSet,
    /// A `FieldCoordinateBounds` object → `kickoff::BOUNDS_HALF_HOME` / `BOUNDS_HALF_AWAY`;
    /// `null` or absent → 0. Other bounds refuse the step.
    Bounds,
    /// The injury type name of a fall as `step_json::injury_type` writes it → `injury::fall`
    /// ("dropGfi", "InjuryTypeDropDodge#noArmBar", "InjuryTypeDropDodgeForSpp#<player id>");
    /// `null` or absent → 0. Any other name refuses the step.
    FallType,
    /// A keyword's name → the keyword as the fast core holds it (`state::keyword`: an official
    /// keyword its place in `keyword::NAMES`, a custom keyword of the match's players
    /// `keyword::OFFICIAL` + its place among them). Any other name refuses the step.
    Keyword,
    /// A sum of gold or a team value → the number of thousands. A number that is no whole
    /// thousand, or does not fit the word, refuses the step.
    Thousands,
    /// A `ScatterResult` object (`fieldCoordinate`, `outOfBounds`) whose square is the step's
    /// `thrownPlayerCoordinate` → 1, and 2 for `outOfBounds`; `null` or absent → 0. Another
    /// square refuses the step.
    ScatterResult,
    /// The `DropPlayerContext` object of a StepHandleDropPlayerContext that asks whether to use
    /// an injury modification (its result carries a modified injury context) → `DropCtx::pack`
    /// in this word and the next, the alternate's `Injury::pack` in the two after
    /// (`handle_drop_player_context::ALT_LOW`); `null` or absent → 0. A context without a
    /// modified injury context, or one the fast core does not make, refuses the step.
    DropPlayerContext,
    /// A skill's name (`SkillFactory::for_name_in`, BB2025) → its `SkillId`. Any other name
    /// refuses the step.
    Skill,
    /// A list of at most one skill name (as [`FieldKind::Skill`]) → its `SkillId`; `null` or
    /// `[]` → the field's `absent` (with `plus_one`, 0). A longer list refuses the step.
    SkillList,
}

/// The answer of a `reroll::use_*` helper (`use_skill`, `use_source`, `use_pro`, `use_team`),
/// which is always `Some` since m37 (m37 r6, class a): `true` when the re-roll is spent and
/// works. `None` is a debug assertion and re-rolls nothing.
#[inline]
pub(crate) fn re_rolled(used: Option<bool>) -> bool {
    debug_assert!(used.is_some(), "the reroll use helpers are total since m37");
    used == Some(true)
}

/// `injury::drop_player` for a player on the board in a mode other than THROWN_PLAYER (m37 r6,
/// class a): its only refusal is the Ball and Chain injury of a thrown player or of a slot off
/// the board (`handle_ball_and_chain`), so a refusal is a debug assertion; it changes nothing
/// before refusing.
#[inline]
pub(crate) fn drop_held<D: Dice>(ctx: &mut Ctx<D>, fx: &mut Fx, slot: crate::board::Slot, eligible: bool, mode: crate::enums::ApothecaryMode) {
    debug_assert!(mode != crate::enums::ApothecaryMode::ThrownPlayer, "drop_held of a thrown player");
    let dropped = crate::injury::drop_player(ctx, fx, slot, eligible, mode);
    debug_assert!(dropped.is_ok(), "drop_player refused a player on the board");
}

/// Up to five block dice in one word: three bits a die, the first die lowest; 0 = no dice.
pub const fn pack_dice(dice: &[i32]) -> i16 {
    let mut w = 0i16;
    let mut i = 0;
    while i < dice.len() && i < 5 {
        w |= ((dice[i] & 7) as i16) << (3 * i);
        i += 1;
    }
    w
}

/// Die `i` of a [`pack_dice`] word; 0 = there is none.
pub const fn packed_die(w: i16, i: usize) -> i32 {
    if i >= 5 {
        return 0;
    }
    ((w >> (3 * i)) & 7) as i32
}

/// One field of an engine step: its JSON key, the payload word, the kind, and the payload value
/// for a JSON `null` or a missing key.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Field {
    pub json: &'static str,
    pub at: usize,
    pub kind: FieldKind,
    pub absent: i16,
    /// Bits of `Entry::phase` that say "this field has a value" (0 for most fields). For an
    /// optional coordinate or player whose payload word cannot show "none" (square (0,0) and
    /// slot 0 are both 0, the value of a fresh entry).
    pub phase: u8,
    /// Added to a value the JSON holds (0 for most fields; 1 for a word stored as slot + 1 or
    /// discriminant + 1, so that 0 means "none").
    pub bias: i16,
    /// 0 for a field that has its word to itself. Else the field is `bits` wide and shares the
    /// word: its value (two's complement, cut to `bits`) is OR-ed in at `shift`. Every field of
    /// a shared word is packed, and a value that does not fit refuses the entry.
    pub bits: u8,
    pub shift: u8,
}

impl Field {
    pub const fn new(json: &'static str, at: usize, kind: FieldKind, absent: i16) -> Field {
        Field { json, at, kind, absent, phase: 0, bias: 0, bits: 0, shift: 0 }
    }
    /// The same field, `bits` wide at `shift` of a shared word.
    pub const fn packed(self, shift: u8, bits: u8) -> Field {
        Field { bits, shift, ..self }
    }
    /// A boolean that is bit `shift` of a shared word.
    pub const fn bit(json: &'static str, at: usize, shift: u8) -> Field {
        Field::flag(json, at).packed(shift, 1)
    }
    /// The same field, stored as value + `bias`.
    pub const fn biased(self, bias: i16) -> Field {
        Field { bias, ..self }
    }
    /// The same field, stored as value + 1.
    pub const fn plus_one(self) -> Field {
        Field { bias: 1, ..self }
    }
    /// The same field, with `bits` of `Entry::phase` set when the JSON holds a value.
    pub const fn written(self, bits: u8) -> Field {
        Field { phase: bits, ..self }
    }
    /// A boolean, `false` when absent.
    pub const fn flag(json: &'static str, at: usize) -> Field {
        Field::new(json, at, FieldKind::Bool, 0)
    }
    /// A goto label, `Label::None` when absent.
    pub const fn label(json: &'static str, at: usize) -> Field {
        Field::new(json, at, FieldKind::Label, 0)
    }
    /// A player id, `NO_PLAYER` when absent.
    pub const fn player(json: &'static str, at: usize) -> Field {
        Field::new(json, at, FieldKind::Player, NO_PLAYER)
    }
    /// A coordinate, `Coord::NONE` packed when absent.
    pub const fn coord(json: &'static str, at: usize) -> Field {
        Field::new(json, at, FieldKind::Coord, crate::geom::Coord::NONE.pack())
    }
    /// An optional coordinate as [`sq_word`] holds it: `Coord::pack` + 1, 0 when absent (the
    /// word of a fresh entry).
    pub const fn square(json: &'static str, at: usize) -> Field {
        Field::new(json, at, FieldKind::Coord, 0).plus_one()
    }
}

/// An optional square as a payload word: 0 for none, else `Coord::pack` + 1 (square (0, 0)
/// packs to 0, the word of a fresh entry, which has to read as "none").
#[inline]
pub const fn sq_word(c: crate::geom::Coord) -> i16 {
    if c.is_none() {
        0
    } else {
        c.pack() + 1
    }
}

/// The square of a [`sq_word`]; `Coord::NONE` for 0.
#[inline]
pub const fn word_sq(w: i16) -> crate::geom::Coord {
    if w == 0 {
        crate::geom::Coord::NONE
    } else {
        crate::geom::Coord::unpack(w - 1)
    }
}

/// An optional square on the pitch or one step off it as nine bits: 0 for none, else
/// `1 + (x + 1) + 28 (y + 1)` (x from -1 to 26, y from -1 to 15; at most 476). `None`: a square
/// further off the pitch.
#[inline]
pub const fn sq9_word(c: crate::geom::Coord) -> Option<i16> {
    if c.is_none() {
        return Some(0);
    }
    if c.x < -1 || c.x > crate::geom::FIELD_WIDTH || c.y < -1 || c.y > crate::geom::FIELD_HEIGHT {
        return None;
    }
    Some(1 + (c.x as i16 + 1) + 28 * (c.y as i16 + 1))
}

/// The square of a [`sq9_word`]; `Coord::NONE` for 0.
#[inline]
pub const fn word_sq9(w: i16) -> crate::geom::Coord {
    if w <= 0 {
        crate::geom::Coord::NONE
    } else {
        let v = w - 1;
        crate::geom::Coord::new((v % 28 - 1) as i8, (v / 28 - 1) as i8)
    }
}

/// The payload and parameter value of "no player" (`NO_SLOT`).
pub const NO_PLAYER: i16 = crate::board::NO_SLOT as i16;
/// The payload and parameter value of "no value" for enums and numbers that have one
/// (`Option::None`).
pub const NONE: i16 = -1;

/// The JSON description of a ported step kind.
#[derive(Clone, Copy)]
pub struct StepDef {
    pub fields: &'static [Field],
    pub unset: &'static [&'static str],
}

/// The wired step modules: `kind => module`. Each has `FIELDS`, `UNSET`, `start`, `set_param`.
macro_rules! wired {
    ($($id:ident => $m:ident),* $(,)?) => {
        /// The ported kinds. A kind listed here may still report single paths unported.
        pub const fn def(step: StepId) -> Option<StepDef> {
            Some(match step {
                StepId::GotoLabel => StepDef { fields: goto_label::FIELDS, unset: &[] },
                StepId::InitSelecting => StepDef { fields: crate::init_selecting::FIELDS, unset: crate::init_selecting::UNSET },
                StepId::NextStepAndRepeat => StepDef { fields: &[], unset: &[] },
                $(StepId::$id => StepDef { fields: $m::FIELDS, unset: $m::UNSET },)*
                _ => return None,
            })
        }

        /// `Step::start`.
        pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
            match e.step {
                StepId::GotoLabel => goto_label::flow(e),
                StepId::InitSelecting => crate::init_selecting::start(ctx, e, fx),
                // step_next_step_and_repeat.rs: NEXT_STEP_AND_REPEAT (from `start` the machine
                // has no command to hand on: the next step).
                StepId::NextStepAndRepeat => Flow::NextAndRepeat,
                $(StepId::$id => $m::start(ctx, e, fx),)*
                _ => Flow::Unported,
            }
        }

        fn set_param_wired(e: &mut Entry, p: &Param) -> Option<Recv> {
            Some(match e.step {
                StepId::GotoLabel => goto_label::set_param(e, p),
                StepId::InitSelecting => crate::init_selecting::set_param(e, p),
                // `set_parameter` is `false`.
                StepId::NextStepAndRepeat => Recv::Pass,
                $(StepId::$id => $m::set_param(e, p),)*
                _ => return None,
            })
        }
    };
}

wired! {
    Pro => pro,
    PileDriver => pile_driver,
    DropActingPlayer => drop_acting_player,
    ResetFumblerooskie => reset_fumblerooskie,
    EndSelecting => end_selecting,
    JumpUp => jump_up,
    StandUp => stand_up,
    PlaceCarriedPlayer => place_carried_player,
    RemoveTargetSelectionState => remove_target_selection_state,
    InitFeeding => init_feeding,
    StallingPlayer => stalling_player,
    EndFeeding => end_feeding,
    ForgoneStalling => forgone_stalling,
    EndTurn => end_turn,
    InitInducement => init_inducement,
    EndInducement => end_inducement,
    PickMeUp => pick_me_up,
    InitMoving => init_moving,
    Move => move_,
    FoulAppearance => foul_appearance,
    DumpOff => dump_off,
    Trickster => trickster,
    HypnoticGaze => hypnotic_gaze,
    MoveBallAndChain => move_ball_and_chain,
    InitActivation => init_activation,
    AnimalSavagery => animal_savagery,
    BoneHead => bone_head,
    ReallyStupid => really_stupid,
    TakeRoot => take_root,
    UnchannelledFury => unchannelled_fury,
    BloodLust => blood_lust,
    SetDefender => set_defender,
    SteadyFooting => steady_footing,
    HandleDropPlayerContext => handle_drop_player_context,
    PlaceBall => place_ball,
    Apothecary => apothecary,
    GettingEven => getting_even,
    CatchScatterThrowIn => catch_scatter_throw_in,
    TrapDoor => trap_door,
    GoForIt => go_for_it,
    Tentacles => tentacles,
    Jump => jump,
    MoveDodge => move_dodge,
    DivingTackle => diving_tackle,
    DropDivingTackler => drop_diving_tackler,
    Shadowing => shadowing,
    PickUp => pick_up,
    FallDown => fall_down,
    EndMoving => end_moving,
    InitBlocking => init_blocking,
    BlockStatistics => block_statistics,
    Dauntless => dauntless,
    Stab => stab,
    BlockChainsaw => block_chainsaw,
    ProjectileVomit => projectile_vomit,
    BreatheFire => breathe_fire,
    Chomp => chomp,
    BlockBallAndChain => block_ball_and_chain,
    BlockRoll => block_roll,
    EndBlocking => end_blocking,
    HitAndRun => hit_and_run,
    BlockChoice => block_choice,
    BlockDodge => block_dodge,
    Pushback => pushback,
    Followup => followup,
    DropFallingPlayers => drop_falling_players,
    Juggernaut => juggernaut,
    BothDown => both_down,
    Wrestle => wrestle,
    SelectBlitzTarget => select_blitz_target,
    SelectBlitzTargetEnd => select_blitz_target_end,
    Horns => horns,
    Setup => setup,
    DwarfenWisdom => dwarfen_wisdom,
    Swarming => swarming,
    MasterChef => master_chef,
    InitKickoff => init_kickoff,
    Kickoff => kick,
    KickoffScatterRoll => scatter_roll,
    KickoffScatterRollAskAfter => scatter_roll_ask_after,
    KickoffReturn => kickoff_return,
    KickoffResultRoll => result_roll,
    ApplyKickoffResult => apply_kickoff_result,
    BlitzTurn => blitz_turn,
    KickoffAnimation => animation,
    Touchback => touchback,
    EndKickoff => end_kickoff,
    InitThrowTeamMate => init_throw_team_mate,
    CoinChoice => coin_choice,
    ReceiveChoice => receive_choice,
    InitEndGame => init_end_game,
    AssignTouchdowns => assign_touchdowns,
    PenaltyShootout => penalty_shootout,
    Mvp => mvp,
    Winnings => winnings,
    DedicatedFans => dedicated_fans,
    PlayerLoss => player_loss,
    EndGame => end_game_step,
    InitFouling => init_fouling,
    FoulChainsaw => foul_chainsaw,
    Foul => foul,
    Referee => referee,
    Bribes => bribes,
    EjectPlayer => eject_player,
    EndFouling => end_fouling,
    AlwaysHungry => always_hungry,
    ThrowTeamMate => throw_team_mate,
    ResetToMove => reset_to_move,
    EndThrowTeamMate => end_throw_team_mate,
    EatTeamMate => eat_team_mate,
    Swoop => swoop,
    DispatchScatterPlayer => dispatch_scatter_player,
    InitScatterPlayer => init_scatter_player,
    EndScatterPlayer => end_scatter_player,
    RightStuff => right_stuff,
    InitPassing => init_passing,
    Bombardier => bombardier,
    Animosity => animosity,
    PassBlock => pass_block,
    DispatchPassing => dispatch_passing,
    Pass => pass,
    HailMaryPass => hail_mary_pass,
    MissedPass => missed_pass,
    Intercept => intercept,
    ResolvePass => resolve_pass,
    HandOver => hand_over,
    EndPassing => end_passing,
    InitBomb => init_bomb,
    RecheckExplodeSkill => recheck_explode_skill,
    ResolveBomb => resolve_bomb,
    EndBomb => end_bomb,
    InitPunt => init_punt,
    PuntDirection => punt_direction,
    PuntDistance => punt_distance,
    EndPunt => end_punt,
    NextStep => next_step,
    ConsumeParameter => consume_parameter,
    SpecialEffect => special_effect,
    BuyInducements => buy_inducements,
    InitStartGame => init_start_game,
    Spectators => spectators,
    Weather => weather,
    PettyCash => petty_cash,
    RiotousRookies => riotous_rookies,
    Prayers => prayers,
    Prayer => prayer,
    WisdomOfTheWhiteDwarf => wisdom_of_the_white_dwarf,
    RaidingParty => raiding_party,
    WeatherMage => weather_mage,
    Wizard => wizard,
    ThrowARock => throw_a_rock,
    AutoGazeZoat => auto_gaze_zoat,
    BlackInk => black_ink,
    ThrowKeg => throw_keg,
    EndThrowKeg => end_throw_keg,
    ThenIStartedBlastin => blastin,
    EndThenIStartedBlastin => end_blastin,
    AllYouCanEat => all_you_can_eat,
    BalefulHex => baleful_hex,
    CatchOfTheDay => catch_of_the_day,
    InitLookIntoMyEyes => init_look_into_my_eyes,
    LookIntoMyEyes => look_into_my_eyes_step,
    Treacherous => treacherous,
    QuickBite => quick_bite,
    FoulAppearanceMultiple => foul_appearance_multiple,
    DauntlessMultiple => dauntless_multiple,
    DispatchDumpOff => dispatch_dump_off,
    DoubleStrength => double_strength,
    MultipleBlockFork => multiple_block_fork,
    BlockRollMultiple => block_roll_multiple,
    ApothecaryMultiple => apothecary_multiple,
    InitFuriousOutburst => init_furious_outburst,
    FirstMoveFuriousOutburst => first_move_furious_outburst,
    SecondMoveFuriousOutburst => second_move_furious_outburst,
    EndFuriousOutburst => end_furious_outburst,
}

pub const fn ported(step: StepId) -> bool {
    def(step).is_some()
}

/// `Step::handle_command`. Only the kinds that wait for an action on a ported path.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    // The empty player choice: only where the step's `command` was written for it.
    if a.kind == crate::rules::act::SELECT_NONE
        && !matches!(
            e.step,
            StepId::ApplyKickoffResult
                | StepId::InitFeeding
                | StepId::DivingTackle
                | StepId::Intercept
                | StepId::PickMeUp
                | StepId::MoveDodge
                | StepId::CatchScatterThrowIn
                | StepId::RaidingParty
                | StepId::AutoGazeZoat
                | StepId::BlackInk
                | StepId::BalefulHex
                | StepId::QuickBite
                // The Pile Driver choice declined (`select_player_empty_id_disables_pile_driver`).
                | StepId::EndBlocking
                // The agents' empty answer to the Dwarfen Wisdom choice: the step waits.
                | StepId::DwarfenWisdom
                // The Furious Outburst target declined (12-26).
                | StepId::InitFuriousOutburst
        )
    {
        return Flow::Unported;
    }
    // The Furious Outburst square: only the two moves read it.
    if a.kind == crate::rules::act::FURIOUS_OUTBURST_SQUARE
        && !matches!(e.step, StepId::FirstMoveFuriousOutburst | StepId::SecondMoveFuriousOutburst)
    {
        return Flow::Unported;
    }
    // The Raiding Party square: only StepRaidingParty reads it.
    if a.kind == crate::rules::act::RAIDING_PARTY_TARGET && e.step != StepId::RaidingParty {
        return Flow::Unported;
    }
    // The Solid Defence / Charge player choice: only StepApplyKickoffResult reads it.
    if a.kind == crate::rules::act::KICKOFF_CHOICE && e.step != StepId::ApplyKickoffResult {
        return Flow::Unported;
    }
    // The answer to the pick-me-up choice: only StepPickMeUp reads it.
    if a.kind == crate::rules::act::PICK_ME_UP && e.step != StepId::PickMeUp {
        return Flow::Unported;
    }
    // The answer to the Shadowing or Tentacles question: only its step reads it.
    if a.kind == crate::rules::act::SHADOW_CHOICE && !matches!(e.step, StepId::Shadowing | StepId::Tentacles) {
        return Flow::Unported;
    }
    // The bare answer to the interception question: only StepIntercept reads it.
    if a.kind == crate::rules::act::INTERCEPT && e.step != StepId::Intercept {
        return Flow::Unported;
    }
    // The interception answer with a skill: only StepIntercept reads it.
    if a.kind == crate::rules::act::INTERCEPT_WITH_SKILL && e.step != StepId::Intercept {
        return Flow::Unported;
    }
    // (m37 r11) The re-roll modifier choice: only StepJump reads it (Swift as the Breeze).
    if a.kind == crate::rules::act::RE_ROLL_MODIFIER_CHOICE && e.step != StepId::Jump {
        return Flow::Unported;
    }
    // The answers to the argue and bribe questions: only StepBribes and StepEndTurn read them.
    if matches!(a.kind, crate::rules::act::ARGUE_THE_CALL | crate::rules::act::USE_BRIBE)
        && !matches!(e.step, StepId::Bribes | StepId::EndTurn)
    {
        return Flow::Unported;
    }
    // The answers that name several players: only StepEndTurn reads them.
    if matches!(a.kind, crate::rules::act::ARGUE_PLAYERS | crate::rules::act::BRIBE_PLAYERS) && e.step != StepId::EndTurn {
        return Flow::Unported;
    }
    // The Hit and Run square: only StepHitAndRun reads it.
    if a.kind == crate::rules::act::HIT_AND_RUN && e.step != StepId::HitAndRun {
        return Flow::Unported;
    }
    // The Trickster square: only StepTrickster reads it; the pick-up answer StepTrickster and
    // StepPickUp.
    if a.kind == crate::rules::act::TRICKSTER_MOVE && e.step != StepId::Trickster
        || a.kind == crate::rules::act::PICK_UP_CHOICE && !matches!(e.step, StepId::Trickster | StepId::PickUp)
    {
        return Flow::Unported;
    }
    // The punt square and the punt-to-crowd answer: only StepInitPunt reads them.
    if matches!(a.kind, crate::rules::act::PUNT | crate::rules::act::PUNT_TO_CROWD) && e.step != StepId::InitPunt {
        return Flow::Unported;
    }
    // The Safe Pair of Hands square: only StepPlaceBall reads it.
    if a.kind == crate::rules::act::PLACE_BALL_SQUARE && e.step != StepId::PlaceBall {
        return Flow::Unported;
    }
    // The swoop square: only StepSwoop reads it.
    if a.kind == crate::rules::act::SWOOP && e.step != StepId::Swoop {
        return Flow::Unported;
    }
    // The block-die skill re-rolls: only StepBlockRoll reads them.
    if matches!(
        a.kind,
        crate::rules::act::USE_BRAWLER
            | crate::rules::act::USE_PRO_BLOCK
            | crate::rules::act::USE_SINGLE_BLOCK_DIE
            | crate::rules::act::USE_MULTI_BLOCK_DICE
            | crate::rules::act::USE_HATRED
    ) && e.step != StepId::BlockRoll
    {
        return Flow::Unported;
    }
    // The multiple block's targets: only StepInitSelecting reads them; a die for a named target
    // only StepBlockRollMultiple.
    if a.kind == crate::rules::act::MULTI_BLOCK && e.step != StepId::InitSelecting
        || a.kind == crate::rules::act::BLOCK_CHOICE_FOR_TARGET && e.step != StepId::BlockRollMultiple
        || a.kind == crate::rules::act::RE_ROLL_FOR_TARGET
            && !matches!(e.step, StepId::DauntlessMultiple | StepId::FoulAppearanceMultiple | StepId::BlockRollMultiple)
    {
        return Flow::Unported;
    }
    // The declarations with their skill command: only StepInitSelecting reads them.
    if a.kind == crate::rules::act::ACTIVATE_SKILL_MOVE && e.step != StepId::InitSelecting {
        return Flow::Unported;
    }
    // The jump declaration: only StepInitSelecting and StepInitMoving read it.
    if a.kind == crate::rules::act::DECLARE_JUMP && !matches!(e.step, StepId::InitSelecting | StepId::InitMoving) {
        return Flow::Unported;
    }
    // The skill choice: only StepWisdomOfTheWhiteDwarf and StepPrayer (Intensive Training) read
    // it; the prayer player choice only StepPrayer.
    if a.kind == crate::rules::act::SELECT_SKILL && !matches!(e.step, StepId::WisdomOfTheWhiteDwarf | StepId::Prayer)
        || a.kind == crate::rules::act::PRAYER_CHOICE && e.step != StepId::Prayer
    {
        return Flow::Unported;
    }
    // The empty purchase: only StepBuyInducements reads it.
    if matches!(a.kind, crate::rules::act::BUY_NOTHING | crate::rules::act::BUY_INDUCEMENTS) && e.step != StepId::BuyInducements {
        return Flow::Unported;
    }
    // The inducement answers (12-25 inducement round): each only where its step was written
    // for it (m37 r12: ApothecaryMultiple, the pastries in its dialog).
    if a.kind == crate::rules::act::USE_INDUCEMENT
        && !matches!(e.step, StepId::InitInducement | StepId::Apothecary | StepId::DwarfenWisdom | StepId::ApothecaryMultiple)
        || a.kind == crate::rules::act::ACKNOWLEDGE
            && !matches!(
                e.step,
                StepId::InitInducement
                    | StepId::DwarfenWisdom
                    | StepId::WeatherMage
                    | StepId::Wizard
                    | StepId::Apothecary
                    | StepId::DauntlessMultiple
                    | StepId::FoulAppearanceMultiple
                    | StepId::BlockRollMultiple
                    | StepId::ApothecaryMultiple
                    | StepId::PenaltyShootout
                    | StepId::LookIntoMyEyes
                    // (m37 r14) The confirm of a blitz's end in its second pass
                    // (`init_selecting::command`, CLIENT_CONFIRM).
                    | StepId::InitSelecting
                    // (m39 f17_cov_rare) StepTouchback reads CLIENT_TOUCHBACK only and runs
                    // again on any other command: the engine agents' Acknowledge at a touchback
                    // with no eligible receiver (a Java dead end) changes nothing.
                    | StepId::Touchback
            )
        || a.kind == crate::rules::act::SELECT_WEATHER && e.step != StepId::WeatherMage
        || a.kind == crate::rules::act::WIZARD_SPELL && e.step != StepId::Wizard
    {
        return Flow::Unported;
    }
    // The keyword to get even with and the RAISE_DEAD position: only StepApothecary and
    // StepApothecaryMultiple read them (StepGettingEven runs again on any command). (m37 r16,
    // m37s_r16g_probe raise: the multiple step's position answer, ported in r12, was refused
    // here, so it was never played natively.)
    if matches!(a.kind, crate::rules::act::KEYWORD_SELECTION | crate::rules::act::POSITION_SELECTION)
        && !matches!(e.step, StepId::Apothecary | StepId::GettingEven | StepId::ApothecaryMultiple)
    {
        return Flow::Unported;
    }
    // The overtime kick-off result: only StepKickoffResultRoll reads it.
    if a.kind == crate::rules::act::KICKOFF_RESULT_CHOICE && e.step != StepId::KickoffResultRoll {
        return Flow::Unported;
    }
    // The Dwarfen Wisdom player choice: only StepDwarfenWisdom reads it.
    if a.kind == crate::rules::act::DWARFEN_WISDOM_CHOICE && e.step != StepId::DwarfenWisdom {
        return Flow::Unported;
    }
    // The answer to the action-change dialog: only StepBloodLust reads it.
    if a.kind == crate::rules::act::BLOODLUST_ACTION && e.step != StepId::BloodLust {
        return Flow::Unported;
    }
    // The throw and the hand-over of a player that declared the MOVE form: only StepInitMoving
    // reads them here.
    // The throw also answers the wait of StepInitPassing, and StepInitSelecting's CLIENT_PASS
    // (the parked thrower's throw, `init_selecting::command`).
    if a.kind == crate::rules::act::HAND_OFF && e.step != StepId::InitMoving
        || a.kind == crate::rules::act::FOUL && !matches!(e.step, StepId::InitMoving | StepId::InitFouling)
        || a.kind == crate::rules::act::PASS
            && !matches!(e.step, StepId::InitMoving | StepId::InitPassing | StepId::Pass | StepId::InitSelecting)
    {
        return Flow::Unported;
    }
    // An accept that names its source (`reroll::named`): the driver parks the name on the game
    // for the one command (`Game::command_re_roll_source`) and the step runs its bare accept;
    // the first use of the command takes the name (`reroll::use_*`), and a name no use took is
    // dropped with the command, as the engine drops it.
    if a.kind == crate::rules::act::USE_RE_ROLL && a.a != 0 {
        let n = a.a as u16;
        if !crate::reroll::named::valid(n) {
            return Flow::Unported;
        }
        // Steps whose engine step records the command's source as its own
        // (`setReRollSource(command source)`): when they wait again, the step holds the named
        // source, which no payload does. StepBlockRoll reads the name itself. (StepApothecary
        // spends any source the command names, REGENERATION_RE_ROLL_SOURCES: its bare accept.
        // StepMoveDodge records the names its payload holds, `move_dodge::recorded_source`, and
        // hands the others back itself; so does StepJump since m37 r10, `jump::recorded_source`.)
        let records = matches!(
            e.step,
            StepId::PickUp | StepId::CatchScatterThrowIn | StepId::RightStuff | StepId::JumpUp | StepId::Intercept
        );
        if e.step == StepId::BlockRoll {
            return Flow::Unported;
        }
        ctx.pos.g.named_re_roll = n;
        let bare = Action::new(crate::rules::act::USE_RE_ROLL, 0, 0);
        let flow = command_bare(ctx, e, &bare, fx);
        ctx.pos.g.named_re_roll = crate::reroll::named::NONE;
        if records && flow == Flow::Continue {
            return Flow::Unported;
        }
        return flow;
    }
    command_bare(ctx, e, a, fx)
}

/// [`command`] past the checks of the action kinds: the step's own `handle_command`.
fn command_bare<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
    match e.step {
        StepId::BloodLust => blood_lust::command(ctx, e, a, fx),
        StepId::Bribes => bribes::command(ctx, e, a, fx),
        StepId::PickMeUp => pick_me_up::command(ctx, e, a, fx),
        StepId::Shadowing => shadowing::command(ctx, e, a, fx),
        StepId::Tentacles => tentacles::command(ctx, e, a, fx),
        // step_goto_label.rs `handle_command` = `start`.
        StepId::GotoLabel => goto_label::flow(e),
        StepId::InitSelecting => crate::init_selecting::command(ctx, e, a, fx),
        StepId::PlaceCarriedPlayer => place_carried_player::command(ctx, e, a, fx),
        StepId::RemoveTargetSelectionState => remove_target_selection_state::command(ctx, e, a, fx),
        StepId::InitFeeding => init_feeding::command(ctx, e, a, fx),
        StepId::StallingPlayer => stalling_player::command(ctx, e, a, fx),
        StepId::EndFeeding => end_feeding::command(ctx, e, a, fx),
        StepId::EndTurn => end_turn::command(ctx, e, a, fx),
        StepId::InitMoving => init_moving::command(ctx, e, a, fx),
        StepId::BlockRoll => block_roll::command(ctx, e, a, fx),
        StepId::Pushback => pushback::command(ctx, e, a, fx),
        StepId::Followup => followup::command(ctx, e, a, fx),
        StepId::EndBlocking => end_blocking::command(ctx, e, a, fx),
        StepId::InitBlocking => init_blocking::command(ctx, e, a, fx),
        StepId::HitAndRun => hit_and_run::command(ctx, e, a, fx),
        StepId::Trickster => trickster::command(ctx, e, a, fx),
        StepId::SelectBlitzTarget => select_blitz_target::command(ctx, e, a, fx),
        StepId::Setup => setup::command(ctx, e, a, fx),
        StepId::Kickoff => kick::command(ctx, e, a, fx),
        StepId::ApplyKickoffResult => apply_kickoff_result::command(ctx, e, a, fx),
        StepId::Swarming => swarming::command(ctx, e, a, fx),
        StepId::DwarfenWisdom => dwarfen_wisdom::command(ctx, e, a, fx),
        StepId::Touchback => touchback::command(ctx, e, a, fx),
        StepId::InitThrowTeamMate => init_throw_team_mate::command(ctx, e, a, fx),
        StepId::InitFouling => init_fouling::command(ctx, e, a, fx),
        StepId::CoinChoice => coin_choice::command(ctx, e, a, fx),
        StepId::ReceiveChoice => receive_choice::command(ctx, e, a, fx),
        StepId::Mvp => mvp::command(ctx, e, a, fx),
        StepId::PenaltyShootout => penalty_shootout::command(ctx, e, a, fx),
        StepId::BuyInducements => buy_inducements::command(ctx, e, a, fx),
        StepId::Prayer => prayer::command(ctx, e, a, fx),
        // The steps that wait for the answer to a re-roll offer (`reroll.rs`).
        StepId::ThrowTeamMate => throw_team_mate::command(ctx, e, a, fx),
        StepId::RightStuff => right_stuff::command(ctx, e, a, fx),
        StepId::AlwaysHungry => always_hungry::command(ctx, e, a, fx),
        StepId::CatchScatterThrowIn => catch_scatter_throw_in::command(ctx, e, a, fx),
        StepId::Pass => pass::command(ctx, e, a, fx),
        StepId::HailMaryPass => hail_mary_pass::command(ctx, e, a, fx),
        StepId::MissedPass => missed_pass::command(ctx, e, a, fx),
        StepId::Intercept => intercept::command(ctx, e, a, fx),
        StepId::BoneHead => bone_head::command(ctx, e, a, fx),
        StepId::FoulAppearance => foul_appearance::command(ctx, e, a, fx),
        StepId::ProjectileVomit => projectile_vomit::command(ctx, e, a, fx),
        StepId::Chomp => chomp::command(ctx, e, a, fx),
        StepId::BlockChainsaw => block_chainsaw::command(ctx, e, a, fx),
        StepId::FoulChainsaw => foul_chainsaw::command(ctx, e, a, fx),
        StepId::BreatheFire => breathe_fire::command(ctx, e, a, fx),
        StepId::HypnoticGaze => hypnotic_gaze::command(ctx, e, a, fx),
        StepId::Apothecary => apothecary::command(ctx, e, a, fx),
        StepId::PlaceBall => place_ball::command(ctx, e, a, fx),
        StepId::GettingEven => getting_even::command(ctx, e, a, fx),
        StepId::Animosity => animosity::command(ctx, e, a, fx),
        StepId::AnimalSavagery => animal_savagery::command(ctx, e, a, fx),
        StepId::GoForIt => go_for_it::command(ctx, e, a, fx),
        StepId::Jump => jump::command(ctx, e, a, fx),
        StepId::JumpUp => jump_up::command(ctx, e, a, fx),
        StepId::MoveDodge => move_dodge::command(ctx, e, a, fx),
        StepId::PickUp => pick_up::command(ctx, e, a, fx),
        StepId::ReallyStupid => really_stupid::command(ctx, e, a, fx),
        StepId::StandUp => stand_up::command(ctx, e, a, fx),
        StepId::TakeRoot => take_root::command(ctx, e, a, fx),
        StepId::UnchannelledFury => unchannelled_fury::command(ctx, e, a, fx),
        // The steps that wait for the answer to a skill-use question.
        StepId::SteadyFooting => steady_footing::command(ctx, e, a, fx),
        StepId::Swoop => swoop::command(ctx, e, a, fx),
        StepId::InitScatterPlayer => init_scatter_player::command(ctx, e, a, fx),
        StepId::Dauntless => dauntless::command(ctx, e, a, fx),
        StepId::Wrestle => wrestle::command(ctx, e, a, fx),
        StepId::BlockDodge => block_dodge::command(ctx, e, a, fx),
        StepId::Juggernaut => juggernaut::command(ctx, e, a, fx),
        StepId::DropFallingPlayers => drop_falling_players::command(ctx, e, a, fx),
        StepId::HandleDropPlayerContext => handle_drop_player_context::command(ctx, e, a, fx),
        StepId::DivingTackle => diving_tackle::command(ctx, e, a, fx),
        StepId::InitBomb => init_bomb::command(ctx, e, a, fx),
        StepId::InitPassing => init_passing::command(ctx, e, a, fx),
        StepId::RecheckExplodeSkill => recheck_explode_skill::command(ctx, e, a, fx),
        StepId::DumpOff => dump_off::command(ctx, e, a, fx),
        StepId::InitPunt => init_punt::command(ctx, e, a, fx),
        StepId::PuntDirection => punt_direction::command(ctx, e, a, fx),
        StepId::PuntDistance => punt_distance::command(ctx, e, a, fx),
        StepId::EndPunt => end_punt::command(ctx, e, a, fx),
        StepId::WisdomOfTheWhiteDwarf => wisdom_of_the_white_dwarf::command(ctx, e, a, fx),
        StepId::RaidingParty => raiding_party::command(ctx, e, a, fx),
        StepId::InitInducement => init_inducement::command(ctx, e, a, fx),
        StepId::WeatherMage => weather_mage::command(ctx, e, a, fx),
        StepId::Wizard => wizard::command(ctx, e, a, fx),
        StepId::AutoGazeZoat => auto_gaze_zoat::command(ctx, e, a, fx),
        StepId::BlackInk => black_ink::command(ctx, e, a, fx),
        StepId::ThrowKeg => throw_keg::command(ctx, e, a, fx),
        StepId::EndThrowKeg => end_throw_keg::command(ctx, e, a, fx),
        StepId::ThenIStartedBlastin => blastin::command(ctx, e, a, fx),
        StepId::EndThenIStartedBlastin => end_blastin::command(ctx, e, a, fx),
        StepId::AllYouCanEat => all_you_can_eat::command(ctx, e, a, fx),
        StepId::BalefulHex => baleful_hex::command(ctx, e, a, fx),
        StepId::CatchOfTheDay => catch_of_the_day::command(ctx, e, a, fx),
        StepId::InitLookIntoMyEyes => init_look_into_my_eyes::command(ctx, e, a, fx),
        StepId::LookIntoMyEyes => look_into_my_eyes_step::command(ctx, e, a, fx),
        StepId::Treacherous => treacherous::command(ctx, e, a, fx),
        StepId::QuickBite => quick_bite::command(ctx, e, a, fx),
        StepId::KickoffScatterRoll => scatter_roll::command(ctx, e, a, fx),
        StepId::KickoffScatterRollAskAfter => scatter_roll_ask_after::command(ctx, e, a, fx),
        StepId::PileDriver => pile_driver::command(ctx, e, a, fx),
        StepId::Pro => pro::command(ctx, e, a, fx),
        StepId::DropActingPlayer => drop_acting_player::command(ctx, e, a, fx),
        StepId::BlockRollMultiple => block_roll_multiple::command(ctx, e, a, fx),
        StepId::DauntlessMultiple => dauntless_multiple::command(ctx, e, a, fx),
        StepId::DoubleStrength => double_strength::command(ctx, e, a, fx),
        StepId::FoulAppearanceMultiple => foul_appearance_multiple::command(ctx, e, a, fx),
        StepId::MultipleBlockFork => multiple_block_fork::command(ctx, e, a, fx),
        StepId::ApothecaryMultiple => apothecary_multiple::command(ctx, e, a, fx),
        StepId::InitFuriousOutburst => init_furious_outburst::command(ctx, e, a, fx),
        StepId::FirstMoveFuriousOutburst => first_move_furious_outburst::command(ctx, e, a, fx),
        StepId::SecondMoveFuriousOutburst => second_move_furious_outburst::command(ctx, e, a, fx),
        StepId::EndFuriousOutburst => end_furious_outburst::command(ctx, e, a, fx),
        StepId::KickoffResultRoll => result_roll::command(ctx, e, a, fx),
        StepId::TrapDoor => trap_door::command(ctx, e, a, fx),
        // step_next_step_and_repeat.rs `handle_command` = `start`.
        StepId::NextStepAndRepeat => Flow::NextAndRepeat,
        _ => Flow::Unported,
    }
}

/// `Step::init_parameter`: a parameter a sequence gives its step when it is built. The engine's
/// default is `set_parameter`; a step that overrides `init_parameter` gets its own arm here.
pub fn init_param(e: &mut Entry, p: &Param) {
    crate::counters::add(crate::counters::INIT_PARAM, 1);
    match e.step {
        StepId::Trickster => trickster::init_param(e, p),
        StepId::RightStuff => right_stuff::init_param(e, p),
        StepId::MultipleBlockFork => multiple_block_fork::init_param(e, p),
        StepId::BlockRollMultiple => block_roll_multiple::init_param(e, p),
        _ => {
            let _ = set_param(e, p);
        }
    }
}

/// `Step::set_parameter` with `consumes_parameter`, for a published parameter.
///
/// A kind that is not ported cannot store the value. That is harmless (the machine halts before
/// such a step runs, and the entry is marked stale) unless the engine step may consume the
/// parameter or change the game on receiving it (`consumers::opaque_receiver`): then nobody
/// here knows where the delivery stops, and the answer is `Recv::Unknown`.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    if let Some(r) = set_param_wired(e, p) {
        return r;
    }
    match e.step {
        step if crate::consumers::opaque_receiver(step) => Recv::Unknown,
        _ => {
            e.flags |= crate::stack::F_STALE;
            Recv::Pass
        }
    }
}
