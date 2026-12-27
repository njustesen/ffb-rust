//! The block roll as a search sees it: effect classes of the die's faces for one attacker and
//! one defender, and the outcomes of a roll of one to three dice in a canonical form.
//!
//! A layer beside the machine: nothing here is called by a step, and no step changes. The
//! machine keeps the dice as they were rolled; a search asks this module which rolls and which
//! choices lead to the same game, and may put the canonical roll in place of the sampled one
//! ([`set_roll`]).
//!
//! # Where faces are stored, and who reads them
//!
//! - `BlockRoll` (the waiting step, `steps/block_roll.rs`): `BLOCK_ROLL` holds the dice from
//!   the roll on; `DICE_INDEX` and `BLOCK_RESULT` are written by the BLOCK_CHOICE command. The
//!   command then runs `start`, which publishes NR_OF_DICE, BLOCK_ROLL, DICE_INDEX and
//!   BLOCK_RESULT and answers `Flow::Next`: the entry is dropped in the same run.
//! - `BlockChoice` (the stack top, `steps/block_choice.rs`) takes the four parameters:
//!   BLOCK_RESULT into its `BLOCK_RESULT` word, NR_OF_DICE and DICE_INDEX into its `REPORT`
//!   word (bits 0-2 and 3-5), BLOCK_ROLL into nothing. Its `start` reads `BLOCK_RESULT` (and
//!   the labels and the old defender state) and never `REPORT`; it answers Next or Goto, so
//!   this entry is dropped in the same run too.
//! - No other wired step kind takes DICE_INDEX, BLOCK_ROLL or BLOCK_RESULT (`interest.rs`; held
//!   by a test here) but `ConsumeParameter`, which consumes them at the end of a multiple
//!   block's evaluation and keeps nothing. NR_OF_DICE is also taken by `EndSelecting`, and is
//!   the same for every roll of one node. The multiple block's `BlockRollMultiple` keeps its
//!   dice in its own words while it waits: its rolls are not a node this module classes (the
//!   stack top there is not `BlockChoice`). A kind that is not ported marks its entry stale or halts the machine,
//!   whatever the value.
//! - `Position` holds no die and no block result.
//!
//! So after the BLOCK_CHOICE command no face is left anywhere, unless the machine halted
//! unported at `BlockChoice` itself (its entry then still holds `BLOCK_RESULT` and `REPORT`; a
//! halted machine is dropped by its caller). Two choices are the same game when `BlockChoice`
//! and what it jumps to do the same; that is what the classes below are read from.
//!
//! # The classes ([`face_classes`])
//!
//! 1. **The two Push faces (3, 4)**: always one class. `block_roll::result_for_roll` gives both
//!    PUSHBACK, and only the result is published as BLOCK_RESULT.
//! 2. **Defender Stumbles (5)** (`stumble_class`) goes with **Defender Down (6)** where the
//!    POW_PUSHBACK arm of `block_choice::start`, and the `BlockDodge` step it may jump to, do
//!    what the POW arm does (`init_pushback`, the defender FALLING, on to the entry with the
//!    pushback label), and with **Push Back (3, 4)** where they do what the PUSHBACK arm does
//!    (`init_pushback`, the defender back in his old state, on to the same entry):
//!    - Pow: the defender has no `ignoreDefenderStumblesResult` (Dodge) and no unused
//!      `ignoresDefenderStumblesResultForFirstBlock` (Watch Out); or he has the first and the
//!      attacker's `cancelsIgnoreDefenderStumblesResult` (Tackle) applies and the defender has
//!      no `ignoreTackleWhenBlocked` (Right Stuff);
//!    - through `BlockDodge` (Dodge, no Tackle that applies; the first entry with the dodge
//!      label is a fresh `BlockDodge`, the entry right under it is the first with the pushback
//!      label; the attacker has no Grab): Pow when the defender has neither the Dodge skill
//!      nor an unused Watch Out, or had no tackle zones before the block (the skill is not
//!      used); Push when he had them and `block_dodge::find_dodge_choice` asks nobody (the skill
//!      is used without a question) and `BlockDodge` holds the old state `BlockChoice` holds.
//!
//!    Kept apart: the Strip Ball pushback of a defender on the ball's square (`init_pushback`
//!    knocks the ball loose), Right Stuff against Tackle and an unused Watch Out without Dodge,
//!    Grab against Dodge (not read here), the Dodge question, and a stack whose top is not
//!    `BlockChoice`.
//! 3. **Both Down (2) with Attacker Down (1)** (`both_down_is_skull`) when the Both Down
//!    branch does exactly what the Attacker Down arm does (the defender gets his old state
//!    back, the attacker is FALLING, the stack is cut to the label of the jump under
//!    `BlockChoice`): the stack under the roll is `BlockChoice`, a jump, `Juggernaut`
//!    (carrying the label `BlockChoice` jumps to), `BothDown`, `Wrestle` and a jump to the same
//!    label as the first; the defender has `preventFallOnBothDown` (Block) and tackle zones,
//!    and `BothDown` holds the same old defender state as `BlockChoice`, not 0; the attacker
//!    has no `preventFallOnBothDown` and a state; nobody is asked: no blitzer with an unused
//!    Juggernaut (`juggernaut::start`), no attacker with Wrestle, no defender with Wrestle who
//!    had tackle zones before the block unless a blitzer's
//!    `cancelsCanTakeDownPlayersWithHimOnBothDown` stops him (`wrestle::start`); and the
//!    attacker has no partial re-roll (see below: those read the Both Down and Attacker Down
//!    faces themselves).
//!
//! Everything else stays apart: Both Down with a question (Juggernaut, Wrestle), Both Down
//! where both fall, only the defender falls or nobody falls (no other face does that), the
//! Dodge question. Known and not merged (the tests count them): the pushing faces when no
//! square behind the defender takes him (the push into the crowd may make Push, Stumble and
//! Pow one game; that needs the pushback hooks and `injury::handle_crowd_push` proven).
//!
//! # Multiplicity
//!
//! Without a re-roll of single dice only the set of classes showing matters: the chooser picks
//! one class, and the team re-roll rolls every die again. A re-roll of some of the dice makes
//! the count matter (two Both Down with Brawler leave one). The sources, all the attacker's
//! (`step_block_roll.rs` `show_block_roll_dialog`): Brawler (`canRerollSingleBothDown`), Hatred
//! (`canRerollSingleSkull`), Pro (`canRerollOncePerTurn`), the single-die skills
//! (`canRerollSingleDieOncePerPeriod`, the four `canRerollSingleBlockDie...`), Savage Blow
//! (`canReRollAnyNumberOfBlockDice`). An attacker who has one of them, used or not, gets
//! counted outcomes ([`FaceClasses::COUNTED`]): the multiset of classes. (The fast core plays
//! Brawler and Pro; `BlockRoll` answers the others unported. The rule is here so the
//! abstraction stays right when they are ported.)

use crate::board::{is_home_slot, NO_SLOT};
use crate::enums::{Label, PlayerAction, SkillId, StepId};
use crate::machine::{Flow, Machine};
use crate::props::prop;
use crate::rules::{act, goto_label, Action};
use crate::stack::{Entry, Stack};
use crate::state::{PlayerData, Position};
use crate::pstate::PState;
use crate::steps::{block_choice, block_dodge, block_roll, both_down, packed_die, wrestle};

/// The faces of the block die (`block_roll::result_for_roll`).
pub mod face {
    pub const SKULL: u8 = 1;
    pub const BOTH_DOWN: u8 = 2;
    pub const PUSH: u8 = 3;
    pub const PUSH_TWIN: u8 = 4;
    pub const STUMBLE: u8 = 5;
    pub const POW: u8 = 6;
}

/// The most dice of a block roll this module takes.
pub const MAX_DICE: usize = 3;
/// The most outcomes of a roll: the multisets of three out of five classes.
pub const MAX_OUTCOMES: usize = 35;

/// Which faces lead to the same game for one attacker and defender. A class is named by its
/// lowest face, so a class id is itself a face of the class.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct FaceClasses(u8);

impl FaceClasses {
    /// Defender Stumbles is Defender Down.
    pub const STUMBLE_IS_POW: u8 = 1 << 0;
    /// Both Down is Attacker Down.
    pub const BOTH_DOWN_IS_SKULL: u8 = 1 << 1;
    /// The number of dice showing a class matters (a re-roll of single dice).
    pub const COUNTED: u8 = 1 << 2;
    /// Defender Stumbles is Push Back (never with [`FaceClasses::STUMBLE_IS_POW`]).
    pub const STUMBLE_IS_PUSH: u8 = 1 << 3;
    /// The number of different tables ([`FaceClasses::bits`] is below it).
    pub const KINDS: usize = 16;
    /// Only the two Push faces are one class.
    pub const PLAIN: FaceClasses = FaceClasses(0);

    /// `stumble` is the class of Defender Stumbles: [`face::POW`], [`face::PUSH`], or anything
    /// else for its own. Counted outcomes never merge Both Down: the partial re-rolls read that
    /// face.
    pub const fn new(stumble: u8, both_down_is_skull: bool, counted: bool) -> FaceClasses {
        let mut bits = 0;
        if stumble == face::POW {
            bits |= Self::STUMBLE_IS_POW;
        } else if stumble == face::PUSH {
            bits |= Self::STUMBLE_IS_PUSH;
        }
        if counted {
            bits |= Self::COUNTED;
        } else if both_down_is_skull {
            bits |= Self::BOTH_DOWN_IS_SKULL;
        }
        FaceClasses(bits)
    }

    /// The class of Defender Stumbles as [`FaceClasses::new`] takes it: [`face::POW`],
    /// [`face::PUSH`] or [`face::STUMBLE`].
    #[inline]
    pub const fn stumble_as(self) -> u8 {
        if self.stumble_is_pow() {
            face::POW
        } else if self.stumble_is_push() {
            face::PUSH
        } else {
            face::STUMBLE
        }
    }

    #[inline]
    pub const fn stumble_is_push(self) -> bool {
        self.0 & Self::STUMBLE_IS_PUSH != 0
    }

    #[inline]
    pub const fn bits(self) -> u8 {
        self.0
    }

    #[inline]
    pub const fn stumble_is_pow(self) -> bool {
        self.0 & Self::STUMBLE_IS_POW != 0
    }

    #[inline]
    pub const fn both_down_is_skull(self) -> bool {
        self.0 & Self::BOTH_DOWN_IS_SKULL != 0
    }

    #[inline]
    pub const fn counted(self) -> bool {
        self.0 & Self::COUNTED != 0
    }

    /// The class of a face (1 to 6): the lowest face that leads to the same game. 0 for a
    /// value that is no face.
    #[inline]
    pub const fn class_of(self, face: i32) -> u8 {
        match face {
            1 => face::SKULL,
            2 => {
                if self.both_down_is_skull() {
                    face::SKULL
                } else {
                    face::BOTH_DOWN
                }
            }
            3 | 4 => face::PUSH,
            5 => {
                if self.stumble_is_push() {
                    face::PUSH
                } else {
                    face::STUMBLE
                }
            }
            6 => {
                if self.stumble_is_pow() {
                    face::STUMBLE
                } else {
                    face::POW
                }
            }
            _ => 0,
        }
    }

    /// How many classes the six faces fall into (3 to 5).
    pub const fn classes(self) -> usize {
        5 - (self.stumble_is_pow() || self.stumble_is_push()) as usize - self.both_down_is_skull() as usize
    }

    /// The canonical form of a roll (`steps::pack_dice`, one to three dice): the classes
    /// showing, lowest first; counted, every die; else each class once and the highest
    /// repeated up to the number of dice. Two rolls with the same outcome are the same node.
    pub const fn outcome_of(self, roll: i16) -> Outcome {
        let mut c = [0u8; MAX_DICE];
        let mut n = 0;
        while n < MAX_DICE {
            let class = self.class_of(packed_die(roll, n));
            if class == 0 {
                break;
            }
            c[n] = class;
            n += 1;
        }
        // The classes in order.
        let mut i = 1;
        while i < n {
            let mut j = i;
            while j > 0 && c[j - 1] > c[j] {
                let t = c[j];
                c[j] = c[j - 1];
                c[j - 1] = t;
                j -= 1;
            }
            i += 1;
        }
        if !self.counted() && n > 0 {
            let mut k = 1;
            let mut i = 1;
            while i < n {
                if c[i] != c[k - 1] {
                    c[k] = c[i];
                    k += 1;
                }
                i += 1;
            }
            while k < n {
                c[k] = c[k - 1];
                k += 1;
            }
        }
        let mut word = 0u16;
        let mut i = 0;
        while i < n {
            word |= (c[i] as u16) << (3 * i);
            i += 1;
        }
        Outcome(word)
    }

    /// What the chooser can pick on a roll: each class showing once, lowest first, with the
    /// first die that shows it.
    pub const fn choices(self, roll: i16) -> Choices {
        let mut out = Choices { len: 0, class: [0; MAX_DICE], index: [0; MAX_DICE] };
        let mut i = 0;
        while i < MAX_DICE {
            let class = self.class_of(packed_die(roll, i));
            if class == 0 {
                break;
            }
            let n = out.len as usize;
            let mut at = 0;
            while at < n && out.class[at] < class {
                at += 1;
            }
            if at == n || out.class[at] != class {
                let mut j = n;
                while j > at {
                    out.class[j] = out.class[j - 1];
                    out.index[j] = out.index[j - 1];
                    j -= 1;
                }
                out.class[at] = class;
                out.index[at] = i as u8;
                out.len += 1;
            }
            i += 1;
        }
        out
    }

    /// Every outcome of a roll of `dice` dice (1 to 3) with the number of raw rolls that give
    /// it; `None` for another number of dice.
    pub fn outcomes(self, dice: usize) -> Option<&'static Outcomes> {
        if dice == 0 || dice > MAX_DICE {
            return None;
        }
        Some(&tables()[self.0 as usize % Self::KINDS][dice - 1])
    }
}

/// The canonical form of a roll, and the roll that stands for it: a `steps::pack_dice` word
/// whose dice are class ids (each the lowest face of its class), lowest first. Usable as the
/// key of a tree node (under one chance node the number of dice and the classes are fixed).
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct Outcome(u16);

impl Outcome {
    /// The representative roll, as `BlockRoll` holds its dice.
    #[inline]
    pub const fn roll(self) -> i16 {
        self.0 as i16
    }

    #[inline]
    pub const fn key(self) -> u16 {
        self.0
    }

    /// The number of dice.
    pub const fn dice(self) -> usize {
        let mut n = 0;
        while n < MAX_DICE && packed_die(self.0 as i16, n) != 0 {
            n += 1;
        }
        n
    }

    /// Does a die show this class?
    pub const fn shows(self, class: u8) -> bool {
        let mut i = 0;
        while i < MAX_DICE {
            let d = packed_die(self.0 as i16, i);
            if d == 0 {
                return false;
            }
            if d == class as i32 {
                return true;
            }
            i += 1;
        }
        false
    }
}

/// The distinct classes of a roll, each with the die to name in the BLOCK_CHOICE command.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Choices {
    len: u8,
    class: [u8; MAX_DICE],
    index: [u8; MAX_DICE],
}

impl Choices {
    #[inline]
    pub const fn len(&self) -> usize {
        self.len as usize
    }

    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// The class of choice `i` (below [`Choices::len`]).
    #[inline]
    pub const fn class(&self, i: usize) -> u8 {
        self.class[i]
    }

    /// The die that shows it first.
    #[inline]
    pub const fn die_index(&self, i: usize) -> usize {
        self.index[i] as usize
    }

    /// The command that picks choice `i`.
    #[inline]
    pub const fn action(&self, i: usize) -> Action {
        Action::new(act::BLOCK_CHOICE, self.index[i] as i16, 0)
    }

    /// The choice that picks `class`, if a die shows it.
    pub const fn of_class(&self, class: u8) -> Option<usize> {
        let mut i = 0;
        while i < self.len as usize {
            if self.class[i] == class {
                return Some(i);
            }
            i += 1;
        }
        None
    }
}

/// The outcomes of a roll of `dice` dice, lowest key first, each with the number of the
/// `6^dice` raw rolls that give it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Outcomes {
    dice: u8,
    len: u8,
    key: [Outcome; MAX_OUTCOMES],
    ways: [u16; MAX_OUTCOMES],
}

impl Outcomes {
    #[inline]
    pub const fn len(&self) -> usize {
        self.len as usize
    }

    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    #[inline]
    pub const fn dice(&self) -> usize {
        self.dice as usize
    }

    /// `6^dice`: what the ways add up to.
    pub const fn total(&self) -> u16 {
        let mut t = 1;
        let mut i = 0;
        while i < self.dice {
            t *= 6;
            i += 1;
        }
        t
    }

    /// Outcome `i` (below [`Outcomes::len`]).
    #[inline]
    pub const fn outcome(&self, i: usize) -> Outcome {
        self.key[i]
    }

    /// The raw rolls that give outcome `i`; its probability is this over [`Outcomes::total`].
    #[inline]
    pub const fn ways(&self, i: usize) -> u16 {
        self.ways[i]
    }

    pub const fn index_of(&self, o: Outcome) -> Option<usize> {
        let mut i = 0;
        while i < self.len as usize {
            if self.key[i].0 == o.0 {
                return Some(i);
            }
            i += 1;
        }
        None
    }

    /// The outcome a uniform draw `x` of `0..total()` falls on.
    pub const fn pick(&self, x: u16) -> Outcome {
        let mut left = x;
        let mut i = 0;
        while i + 1 < self.len as usize {
            if left < self.ways[i] {
                break;
            }
            left -= self.ways[i];
            i += 1;
        }
        self.key[i]
    }
}

/// Counts the outcomes over every raw roll.
const fn enumerate(classes: FaceClasses, dice: usize) -> Outcomes {
    let mut out = Outcomes { dice: dice as u8, len: 0, key: [Outcome(0); MAX_OUTCOMES], ways: [0; MAX_OUTCOMES] };
    let mut total = 1;
    let mut i = 0;
    while i < dice {
        total *= 6;
        i += 1;
    }
    let mut raw = 0;
    while raw < total {
        // The roll: `raw` in base 6, a die a digit.
        let mut word = 0i16;
        let mut x = raw;
        let mut i = 0;
        while i < dice {
            word |= ((x % 6 + 1) as i16) << (3 * i);
            x /= 6;
            i += 1;
        }
        raw += 1;
        let key = classes.outcome_of(word);
        let n = out.len as usize;
        let mut at = 0;
        while at < n && out.key[at].0 < key.0 {
            at += 1;
        }
        if at < n && out.key[at].0 == key.0 {
            out.ways[at] += 1;
            continue;
        }
        if n == MAX_OUTCOMES {
            // Cannot be: at most five classes (the tests count every table).
            continue;
        }
        let mut j = n;
        while j > at {
            out.key[j] = out.key[j - 1];
            out.ways[j] = out.ways[j - 1];
            j -= 1;
        }
        out.key[at] = key;
        out.ways[at] = 1;
        out.len += 1;
    }
    out
}

/// Every table, built when the crate is compiled.
static TABLES: [[Outcomes; MAX_DICE]; FaceClasses::KINDS] = build_tables();

const fn build_tables() -> [[Outcomes; MAX_DICE]; FaceClasses::KINDS] {
    let empty = Outcomes { dice: 0, len: 0, key: [Outcome(0); MAX_OUTCOMES], ways: [0; MAX_OUTCOMES] };
    let mut all = [[empty; MAX_DICE]; FaceClasses::KINDS];
    let mut kind = 0;
    while kind < FaceClasses::KINDS {
        let mut dice = 1;
        while dice <= MAX_DICE {
            all[kind][dice - 1] = enumerate(FaceClasses(kind as u8), dice);
            dice += 1;
        }
        kind += 1;
    }
    all
}

#[inline]
fn tables() -> &'static [[Outcomes; MAX_DICE]; FaceClasses::KINDS] {
    &TABLES
}

/// The attacker has a re-roll of some of the block dice (module text, "Multiplicity"), used or
/// not.
pub fn has_partial_re_roll(a: &PlayerData) -> bool {
    const PROPS: [crate::props::Prop; 9] = [
        prop::CAN_REROLL_SINGLE_BOTH_DOWN,
        prop::CAN_REROLL_SINGLE_SKULL,
        prop::CAN_REROLL_ONCE_PER_TURN,
        prop::CAN_REROLL_SINGLE_DIE_ONCE_PER_PERIOD,
        prop::CAN_REROLL_SINGLE_BLOCK_DIE_DURING_BLITZ,
        prop::CAN_REROLL_SINGLE_BLOCK_DIE_ONCE_PER_PERIOD,
        prop::CAN_REROLL_SINGLE_BLOCK_DIE_WHEN_PARTNER_IS_MARKING,
        prop::CAN_REROLL_SINGLE_BLOCK_DIE_WHEN_WOULD_BE_KNOCKED_DOWN,
        prop::CAN_RE_ROLL_ANY_NUMBER_OF_BLOCK_DICE,
    ];
    // The skills that register a re-roll source of the block dialog (`SkillId::
    // reroll_sources_for`: SINGLE_BOTH_DOWN, SINGLE_SKULL, SINGLE_DIE_PER_ACTIVATION,
    // SINGLE_DIE, SINGLE_BLOCK_DIE, MULTI_BLOCK_DICE).
    const SKILLS: [SkillId; 11] = [
        SkillId::Brawler,
        SkillId::Hatred,
        SkillId::Pro,
        SkillId::ConsummateProfessional,
        SkillId::ThinkingMansTroll,
        SkillId::HalflingLuck,
        SkillId::UnstoppableMomentum,
        SkillId::WorkingInTandem,
        SkillId::WoodlandFury,
        SkillId::LordOfChaos,
        SkillId::SavageBlow,
    ];
    let mut i = 0;
    while i < PROPS.len() {
        if a.has_prop(PROPS[i]) {
            return true;
        }
        i += 1;
    }
    let mut i = 0;
    while i < SKILLS.len() {
        if a.has_skill(SKILLS[i]) {
            return true;
        }
        i += 1;
    }
    false
}

/// The first entry from the top of `entries` (the stack under the roll, its top last) that
/// carries `label`, as `Stack::goto_label` finds it.
fn landing(entries: &[Entry], label: u8) -> Option<usize> {
    if label == Label::None as u8 {
        return None;
    }
    let mut i = entries.len();
    while i > 0 {
        i -= 1;
        if entries[i].label as u8 == label {
            return Some(i);
        }
    }
    None
}

/// `block_choice::start`, POW_PUSHBACK, and the `BlockDodge` step it may jump to: the face
/// Defender Stumbles does here what this face does (module text, class 2): [`face::POW`],
/// [`face::PUSH`], or [`face::STUMBLE`] for neither. `entries` is the stack under the roll,
/// `BlockChoice` on top.
fn stumble_class(pos: &Position, entries: &[Entry]) -> u8 {
    let attacker = pos.acting.slot;
    let defender = pos.g.defender;
    let a = &pos.players[attacker as usize];
    let d = &pos.players[defender as usize];
    // The defender has a state (the POW arm sets one even for none; `BlockDodge` does not).
    if pos.board.state(defender).is_none() {
        return face::STUMBLE;
    }
    // The Strip Ball pushback of a defender on the ball's square (`block_choice::init_pushback`
    // knocks the ball loose): kept apart, not read here.
    let from = pos.board.coord(attacker);
    let to = pos.board.coord(defender);
    if from.is_some() && to.is_some() && a.has_prop(prop::FORCE_OPPONENT_TO_DROP_BALL_ON_PUSHBACK) && to == pos.g.ball {
        return face::STUMBLE;
    }
    if !d.has_prop(prop::IGNORE_DEFENDER_STUMBLES_RESULT) {
        // No Dodge: the fall and the pushback, as POW; an unused Watch Out (which dodges an
        // opponent's stumble) is kept apart.
        if d.has_unused_prop(&pos.used[defender as usize], prop::IGNORES_DEFENDER_STUMBLES_RESULT_FOR_FIRST_BLOCK) {
            return face::STUMBLE;
        }
        return face::POW;
    }
    let tackle = a.has_prop(prop::CANCELS_IGNORE_DEFENDER_STUMBLES_RESULT)
        && !(a.has_prop(prop::CAN_BLOCK_SAME_TEAM_PLAYER) && is_home_slot(attacker) == is_home_slot(defender));
    if tackle {
        // Tackle: the fall and the pushback, as POW; against Right Stuff (which dodges under
        // `rightStuffCancelsTackle`) kept apart.
        return if d.has_prop(prop::IGNORE_TACKLE_WHEN_BLOCKED) { face::STUMBLE } else { face::POW };
    }
    // The jump to the dodge label: `BlockDodge` runs at once and its Next lands on the entry the
    // POW and Push arms jump to, with nothing else run on the way. So the first entry with the
    // dodge label is a fresh `BlockDodge`, the entry under it is the first with the pushback
    // label, and no entry above carries that label.
    let Some(choice) = entries.last() else { return face::STUMBLE };
    let (to_dodge, to_push) = (choice.p[block_choice::GOTO_ON_DODGE] as u8, choice.p[block_choice::GOTO_ON_PUSHBACK] as u8);
    let (Some(j), Some(k)) = (landing(entries, to_dodge), landing(entries, to_push)) else { return face::STUMBLE };
    let dodge = &entries[j];
    if dodge.step != StepId::BlockDodge || k + 1 != j || dodge.p[block_dodge::USING_DODGE] != 0 || dodge.p[block_dodge::ASK_FOR_SKILL] != 0 {
        return face::STUMBLE;
    }
    // Grab (`block_dodge::find_dodge_choice` reads the grab squares on a block action): kept
    // apart.
    if a.has_prop(prop::CAN_PUSH_BACK_TO_ANY_SQUARE) || a.has_skill(SkillId::Grab) {
        return face::STUMBLE;
    }
    let dodging = d.has_skill(SkillId::Dodge) || (d.has_skill(SkillId::WatchOut) && !pos.used[defender as usize].has(SkillId::WatchOut));
    if !dodging {
        // The fall and the pushback, as POW.
        return face::POW;
    }
    let old = dodge.p[block_dodge::OLD_DEFENDER_STATE];
    if old == 0 {
        return face::STUMBLE;
    }
    // Stored state words are compact (`PState::to_word`).
    let old_state = PState::from_word(old);
    if !old_state.has_tacklezones() {
        // The skill is not used: the fall and the pushback, as POW.
        return face::POW;
    }
    if block_dodge::find_dodge_choice(pos) {
        // The defender's coach is asked.
        return face::STUMBLE;
    }
    // Used without a question: the defender gets the old state `BlockDodge` holds; the Push arm
    // gives him the one `BlockChoice` holds.
    if PState::from_word(choice.p[block_choice::OLD_DEFENDER_STATE]) == old_state {
        face::PUSH
    } else {
        face::STUMBLE
    }
}

/// The label a `GotoLabel` entry jumps to (`goto_label::flow`); `None` for no label.
fn jump_of(e: &Entry) -> Option<u8> {
    if e.step != StepId::GotoLabel {
        return None;
    }
    match goto_label::flow(e) {
        Flow::Goto(l) if l as u8 != Label::None as u8 => Some(l as u8),
        _ => None,
    }
}

/// Does the Both Down branch (`Juggernaut`, `BothDown`, `Wrestle`, the jump) do what the SKULL
/// arm of `block_choice::start` and the jump under it do? (Module text, class 3.) `entries` is
/// the stack under the roll, its top last.
fn both_down_is_skull(pos: &Position, entries: &[Entry]) -> bool {
    let n = entries.len();
    if n < 6 {
        return false;
    }
    let (choice, jump, juggernaut, both, wrestling, jump_out) =
        (&entries[n - 1], &entries[n - 2], &entries[n - 3], &entries[n - 4], &entries[n - 5], &entries[n - 6]);
    if juggernaut.step != StepId::Juggernaut || both.step != StepId::BothDown || wrestling.step != StepId::Wrestle {
        return false;
    }
    // The jump of Both Down ends at `Juggernaut`: the first entry from the top with the label.
    let to_juggernaut = choice.p[block_choice::GOTO_ON_JUGGERNAUT] as u8;
    if to_juggernaut == Label::None as u8 || jump.label as u8 == to_juggernaut || juggernaut.label as u8 != to_juggernaut {
        return false;
    }
    // Both ways leave by a jump to one label, which none of the entries between carries.
    let (Some(out), Some(out_too)) = (jump_of(jump), jump_of(jump_out)) else { return false };
    if out != out_too {
        return false;
    }
    let between = [juggernaut, both, wrestling, jump_out];
    let mut i = 0;
    while i < between.len() {
        if between[i].label as u8 == out {
            return false;
        }
        i += 1;
    }
    // `BothDown` gives the defender the state the SKULL arm gives him.
    let old = both.p[both_down::OLD_DEFENDER_STATE];
    if old == 0 || old != choice.p[block_choice::OLD_DEFENDER_STATE] {
        return false;
    }
    // `Wrestle` has asked nobody yet.
    if wrestling.p[wrestle::USING_ATTACKER] != 0 || wrestling.p[wrestle::USING_DEFENDER] != 0 {
        return false;
    }
    let attacker = pos.acting.slot;
    let defender = pos.g.defender;
    let a = &pos.players[attacker as usize];
    let d = &pos.players[defender as usize];
    let stands = d.has_prop(prop::PREVENT_FALL_ON_BOTH_DOWN) && pos.board.state(defender).is_some_and(|s| s.has_tacklezones());
    let falls = !a.has_prop(prop::PREVENT_FALL_ON_BOTH_DOWN) && pos.board.state(attacker).is_some();
    // `juggernaut::start` asks a blitzer with an unused Juggernaut; `wrestle::start` asks an
    // attacker with Wrestle, and a defender with Wrestle who had tackle zones before the block
    // when no blitzer cancels it.
    let blitz = pos.acting.action == Some(PlayerAction::Blitz);
    let juggernaut_asks = blitz && a.has_skill(SkillId::Juggernaut) && !pos.used[attacker as usize].has(SkillId::Juggernaut);
    let w_old = wrestling.p[wrestle::OLD_DEFENDER_STATE];
    let defender_wrestles = d.has_skill(SkillId::Wrestle)
        && w_old != 0
        && PState::from_word(w_old).has_tacklezones()
        && !(blitz && a.has_prop(prop::CANCELS_CAN_TAKE_DOWN_PLAYERS_WITH_HIM_ON_BOTH_DOWN));
    let asks = juggernaut_asks || a.has_skill(SkillId::Wrestle) || defender_wrestles;
    stands && falls && !asks
}

/// The classes of the faces for the acting player's block on the game's defender. `stack` is
/// the stack under the waiting `BlockRoll`.
pub fn face_classes(pos: &Position, stack: &Stack) -> FaceClasses {
    let attacker = pos.acting.slot;
    let defender = pos.g.defender;
    if attacker == NO_SLOT || defender == NO_SLOT {
        return FaceClasses::PLAIN;
    }
    let counted = has_partial_re_roll(&pos.players[attacker as usize]);
    let entries = stack.entries();
    // The result goes to `BlockChoice`, the next step to run.
    let chosen_next = entries.last().is_some_and(|e| e.step == StepId::BlockChoice);
    if !chosen_next {
        return FaceClasses::new(face::STUMBLE, false, counted);
    }
    FaceClasses::new(stumble_class(pos, entries), !counted && both_down_is_skull(pos, entries), counted)
}

/// A block roll that waits for the die choice.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BlockNode {
    pub classes: FaceClasses,
    /// 1 to 3.
    pub dice: u8,
    /// The dice are against the attacker: the coach of the defender picks.
    pub defender_chooses: bool,
    /// The dice as rolled (`steps::pack_dice`).
    pub roll: i16,
}

impl BlockNode {
    /// The canonical form of the roll the step holds.
    #[inline]
    pub const fn outcome(&self) -> Outcome {
        self.classes.outcome_of(self.roll)
    }

    /// Every outcome of the roll with its number of raw rolls.
    pub fn outcomes(&self) -> &'static Outcomes {
        &tables()[self.classes.bits() as usize % FaceClasses::KINDS][(self.dice as usize).clamp(1, MAX_DICE) - 1]
    }

    /// The classes the chooser can pick, each with its command.
    #[inline]
    pub const fn choices(&self) -> Choices {
        self.classes.choices(self.roll)
    }

    /// The team that picks the die.
    #[inline]
    pub const fn home_chooses(&self, pos: &Position) -> bool {
        pos.g.home_playing != self.defender_chooses
    }
}

/// The number of dice of a `steps::pack_dice` word when it holds one to three faces and
/// nothing else.
const fn dice_of(roll: i16) -> Option<usize> {
    let mut n = 0;
    while n < 5 {
        let d = packed_die(roll, n);
        if d == 0 {
            break;
        }
        if d > 6 {
            return None;
        }
        n += 1;
    }
    if n == 0 || n > MAX_DICE || roll >> (3 * n) != 0 {
        return None;
    }
    Some(n)
}

/// The block roll the machine waits at: `BlockRoll` with one to three dice rolled and no die
/// chosen. `None` anywhere else.
pub fn at(m: &Machine<Action>, pos: &Position) -> Option<BlockNode> {
    if !m.is_waiting() || m.forwarded().is_some() {
        return None;
    }
    let e = m.current()?;
    if e.step != StepId::BlockRoll || e.p[block_roll::BLOCK_RESULT] != 0 {
        return None;
    }
    let roll = e.p[block_roll::BLOCK_ROLL];
    let dice = dice_of(roll)?;
    let nr = e.p[block_roll::NR_OF_DICE];
    if nr.unsigned_abs() as usize != dice {
        return None;
    }
    Some(BlockNode { classes: face_classes(pos, &m.stack), dice: dice as u8, defender_chooses: nr < 0, roll })
}

/// Puts `roll` (for example [`Outcome::roll`]) in place of the dice the waiting `BlockRoll`
/// holds. `false`, and nothing changed, when the machine is at no block roll ([`at`]) or the
/// roll has another number of dice.
pub fn set_roll(m: &mut Machine<Action>, roll: i16) -> bool {
    if !m.is_waiting() || m.forwarded().is_some() {
        return false;
    }
    let Some(&cur) = m.current() else { return false };
    if cur.step != StepId::BlockRoll || cur.p[block_roll::BLOCK_RESULT] != 0 {
        return false;
    }
    let (Some(old), Some(new)) = (dice_of(cur.p[block_roll::BLOCK_ROLL]), dice_of(roll)) else { return false };
    if old != new {
        return false;
    }
    let mut e = cur;
    e.p[block_roll::BLOCK_ROLL] = roll;
    m.wait_at(e);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::{Slot, SLOTS, TEAM_SLOTS};
    use crate::dice::SeededDice;
    use crate::enums::{ParamKey, PlayerAction};
    use crate::fastpath::{same_machine, same_position};
    use crate::geom::{Coord, Path};
    use crate::machine::{Fx, Halt};
    use crate::props::PropSet;
    use crate::pstate::{PState, BIT_ACTIVE, BIT_CONFUSED, BIT_HYPNOTIZED, PRONE, STANDING};
    use crate::rules::{Bb25, Ctx};
    use crate::state::{td, SkillSet};
    use crate::steps::{followup, pack_dice, pushback};
    use std::collections::{BTreeMap, HashMap};

    type R = Bb25<SeededDice>;

    /// The steps of [`R`] with a bound on the steps one command may run: past it the next step
    /// answers Unported and the run counts as hung (`HUNG` names the step and the steps before
    /// it). Everything else is [`R`]'s.
    struct Guarded;

    /// The steps one command may run before it counts as hung.
    const STEP_BOUND: u32 = 20_000;

    thread_local! {
        static STEPS_LEFT: std::cell::Cell<u32> = const { std::cell::Cell::new(u32::MAX) };
        static LAST_STEPS: std::cell::Cell<[StepId; 8]> = const { std::cell::Cell::new([StepId::NoOp; 8]) };
        static HUNG: std::cell::Cell<Option<[StepId; 8]>> = const { std::cell::Cell::new(None) };
    }

    /// Counts a step; `true` when the bound is passed.
    fn tick(step: StepId) -> bool {
        let mut last = LAST_STEPS.get();
        last.rotate_left(1);
        last[7] = step;
        LAST_STEPS.set(last);
        let left = STEPS_LEFT.get();
        if left == 0 {
            HUNG.set(Some(last));
            return true;
        }
        STEPS_LEFT.set(left - 1);
        false
    }

    impl crate::machine::Steps for Guarded {
        type Ctx = Ctx<SeededDice>;
        type Action = Action;

        fn ported(step: StepId) -> bool {
            <R as crate::machine::Steps>::ported(step)
        }

        fn start(ctx: &mut Self::Ctx, e: &mut Entry, fx: &mut Fx) -> Flow {
            if tick(e.step) {
                return Flow::Unported;
            }
            <R as crate::machine::Steps>::start(ctx, e, fx)
        }

        fn command(ctx: &mut Self::Ctx, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
            if tick(e.step) {
                return Flow::Unported;
            }
            <R as crate::machine::Steps>::command(ctx, e, a, fx)
        }

        fn set_param(ctx: &mut Self::Ctx, e: &mut Entry, p: &crate::machine::Param) -> crate::machine::Recv {
            <R as crate::machine::Steps>::set_param(ctx, e, p)
        }

        fn takes(step: StepId, key: ParamKey) -> bool {
            <R as crate::machine::Steps>::takes(step, key)
        }

        fn on_push(ctx: &mut Self::Ctx, seq: &[Entry]) {
            <R as crate::machine::Steps>::on_push(ctx, seq)
        }

        fn finished(ctx: &Self::Ctx) -> bool {
            <R as crate::machine::Steps>::finished(ctx)
        }
    }

    /// `apply_generic` of [`R`] under the step bound: the halt, and the last steps when the
    /// command hung.
    fn apply(m: &mut Machine<Action>, c: &mut Ctx<SeededDice>, a: Action, fx: &mut Fx) -> (Halt, Option<[StepId; 8]>) {
        STEPS_LEFT.set(STEP_BOUND);
        HUNG.set(None);
        let h = m.apply_generic::<Guarded>(c, a, fx);
        STEPS_LEFT.set(u32::MAX);
        let hung = HUNG.get();
        if let Some(last) = hung {
            HANG_LOG.with(|log| *log.borrow_mut().entry(format!("{last:?}")).or_default() += 1);
        }
        (hung.map_or(h, |_| Halt::Unported(StepId::NoOp)), hung)
    }

    thread_local! {
        /// The commands that hung on this thread, by their last steps.
        static HANG_LOG: std::cell::RefCell<BTreeMap<String, u64>> = const { std::cell::RefCell::new(BTreeMap::new()) };
    }

    struct Rng(u64);

    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut z = self.0;
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            z ^ (z >> 31)
        }

        fn below(&mut self, n: u64) -> u64 {
            self.next() % n
        }
    }

    const NAMES: [&str; 7] = ["-", "Skull", "BothDown", "Push", "Push", "Stumble", "Pow"];

    fn raw_roll(dice: usize, raw: usize) -> ([i32; MAX_DICE], i16) {
        let mut faces = [0i32; MAX_DICE];
        let mut x = raw;
        for f in faces.iter_mut().take(dice) {
            *f = (x % 6) as i32 + 1;
            x /= 6;
        }
        (faces, pack_dice(&faces[..dice]))
    }

    fn all_kinds() -> Vec<FaceClasses> {
        let mut out = Vec::new();
        for stumble in [face::STUMBLE, face::POW, face::PUSH] {
            for both in [false, true] {
                for counted in [false, true] {
                    let c = FaceClasses::new(stumble, both, counted);
                    if !out.contains(&c) {
                        out.push(c);
                    }
                }
            }
        }
        out
    }

    /// (iii) and (v) of the tables: every table against a brute force written another way (the
    /// classes of a roll sorted and, uncounted, deduplicated, in a map), the ways adding up to
    /// 6^n, at most 35 outcomes, the representative a roll of its own outcome, and the number
    /// of outcomes of every table.
    #[test]
    fn the_outcome_tables_match_brute_force() {
        let kinds = all_kinds();
        assert_eq!(kinds.len(), 9, "counted tables never merge Both Down");
        for k in &kinds {
            assert!(!(k.stumble_is_pow() && k.stumble_is_push()));
            assert_eq!(FaceClasses::new(k.stumble_as(), k.both_down_is_skull(), k.counted()), *k);
        }
        // The numbers of outcomes: sets of up to n out of k classes, or multisets of n.
        let sets = |k: usize, n: usize| -> usize {
            let choose = |k: usize, r: usize| (0..r).fold(1usize, |acc, i| acc * (k - i) / (i + 1));
            (1..=n.min(k)).map(|r| choose(k, r)).sum()
        };
        let multisets = |k: usize, n: usize| -> usize { (0..n).fold(1usize, |acc, i| acc * (k + i) / (i + 1)) };
        for classes in kinds {
            // The two Push faces are one class in every table, and a class is its lowest face.
            assert_eq!(classes.class_of(3), classes.class_of(4));
            for f in 1..=6 {
                let c = classes.class_of(f);
                assert!(c >= 1 && c as i32 <= f && classes.class_of(c as i32) == c, "{classes:?} face {f}");
            }
            assert_eq!(classes.class_of(0), 0);
            assert_eq!(classes.class_of(7), 0);
            let distinct: std::collections::BTreeSet<u8> = (1..=6).map(|f| classes.class_of(f)).collect();
            assert_eq!(distinct.len(), classes.classes());
            for dice in 1..=MAX_DICE {
                let table = classes.outcomes(dice).unwrap();
                let total = 6usize.pow(dice as u32);
                let mut brute: BTreeMap<Vec<u8>, u16> = BTreeMap::new();
                for raw in 0..total {
                    let (faces, roll) = raw_roll(dice, raw);
                    let mut cs: Vec<u8> = faces[..dice].iter().map(|f| classes.class_of(*f)).collect();
                    cs.sort();
                    if !classes.counted() {
                        cs.dedup();
                    }
                    *brute.entry(cs.clone()).or_insert(0) += 1;
                    // The key of the roll says the same.
                    let o = classes.outcome_of(roll);
                    assert_eq!(o.dice(), dice);
                    let mut shown: Vec<u8> = (0..dice).map(|i| packed_die(o.roll(), i) as u8).collect();
                    if !classes.counted() {
                        shown.dedup();
                    }
                    assert_eq!(shown, cs, "{classes:?} {faces:?}");
                    // The representative is a roll of its own outcome with the same choices.
                    assert_eq!(classes.outcome_of(o.roll()), o);
                    let (ch, rep) = (classes.choices(roll), classes.choices(o.roll()));
                    assert_eq!(ch.len(), rep.len());
                    for k in 0..ch.len() {
                        assert_eq!(ch.class(k), rep.class(k));
                        assert_eq!(classes.class_of(faces[ch.die_index(k)]), ch.class(k));
                        assert!(o.shows(ch.class(k)));
                        assert_eq!(ch.of_class(ch.class(k)), Some(k));
                        // The first die of the class.
                        assert!(faces[..ch.die_index(k)].iter().all(|f| classes.class_of(*f) != ch.class(k)));
                        assert_eq!(ch.action(k), Action::new(act::BLOCK_CHOICE, ch.die_index(k) as i16, 0));
                    }
                    let mut picked: Vec<u8> = (0..ch.len()).map(|k| ch.class(k)).collect();
                    assert!(picked.windows(2).all(|w| w[0] < w[1]));
                    picked.dedup();
                    let mut want = cs.clone();
                    want.dedup();
                    assert_eq!(picked, want);
                    assert!(table.index_of(o).is_some());
                }
                assert_eq!(table.len(), brute.len(), "{classes:?} {dice} dice");
                assert!(table.len() <= MAX_OUTCOMES);
                assert_eq!(table.dice(), dice);
                assert_eq!(table.total() as usize, total);
                let mut sum = 0usize;
                let mut at = 0u16;
                for i in 0..table.len() {
                    let o = table.outcome(i);
                    let mut cs: Vec<u8> = (0..dice).map(|d| packed_die(o.roll(), d) as u8).collect();
                    if !classes.counted() {
                        cs.dedup();
                    }
                    assert_eq!(brute.get(&cs), Some(&table.ways(i)), "{classes:?} {dice} dice {o:?}");
                    assert!(i == 0 || table.outcome(i - 1) < o);
                    assert_eq!(table.index_of(o), Some(i));
                    // The draw: the first and the last raw roll of the outcome's share.
                    assert_eq!(table.pick(at), o);
                    at += table.ways(i);
                    assert_eq!(table.pick(at - 1), o);
                    sum += table.ways(i) as usize;
                }
                assert_eq!(sum, total, "{classes:?} {dice} dice");
                let k = classes.classes();
                let want = if classes.counted() { multisets(k, dice) } else { sets(k, dice) };
                assert_eq!(table.len(), want, "{classes:?} {dice} dice");
            }
            assert!(classes.outcomes(0).is_none() && classes.outcomes(4).is_none());
            println!(
                "BLOCK_CLASS table stumble as {} bothdown=skull {} counted {}: {} classes, outcomes for 1/2/3 dice {} / {} / {} (raw 6 / 36 / 216, unordered 6 / 21 / 56 faces, 5 / 15 / 35 results)",
                NAMES[classes.stumble_as() as usize],
                classes.both_down_is_skull(),
                classes.counted(),
                classes.classes(),
                classes.outcomes(1).unwrap().len(),
                classes.outcomes(2).unwrap().len(),
                classes.outcomes(3).unwrap().len()
            );
        }
        // A plain pair, two dice: the probabilities by hand.
        let t = FaceClasses::PLAIN.outcomes(2).unwrap();
        let ways = |a: i32, b: i32| t.ways(t.index_of(FaceClasses::PLAIN.outcome_of(pack_dice(&[a, b]))).unwrap());
        assert_eq!((ways(1, 1), ways(3, 4), ways(1, 2), ways(3, 6), ways(4, 1)), (1, 4, 2, 4, 4));
    }

    /// The readers of the stored faces: of the wired step kinds only `BlockChoice` takes
    /// DICE_INDEX, BLOCK_ROLL and BLOCK_RESULT (and NR_OF_DICE goes to it and to
    /// `EndSelecting` only), and `BlockChoice` keeps the dice nowhere and the index and the
    /// number only in its report word.
    #[test]
    fn only_block_choice_takes_the_faces() {
        for (step, keys) in crate::interest::TAKES {
            for key in [ParamKey::DiceIndex, ParamKey::BlockRoll, ParamKey::BlockResult] {
                assert_eq!(keys.contains(&key), matches!(step, StepId::BlockChoice | StepId::ConsumeParameter), "{step:?} {key:?}");
            }
            assert_eq!(
                keys.contains(&ParamKey::NrOfDice),
                matches!(step, StepId::BlockChoice | StepId::EndSelecting | StepId::ConsumeParameter),
                "{step:?}"
            );
        }
        use crate::machine::{Param, Recv};
        // ConsumeParameter consumes the faces of a multiple block's evaluation and keeps none.
        let mut c = Entry::new(StepId::ConsumeParameter);
        crate::steps::init_param(&mut c, &Param { key: ParamKey::ParametersToConsume, v: crate::steps::multi_block::BLOCK_KEY_SET });
        let held = c;
        for key in [ParamKey::DiceIndex, ParamKey::BlockRoll, ParamKey::BlockResult, ParamKey::NrOfDice] {
            assert_eq!(crate::steps::consume_parameter::set_param(&mut c, &Param { key, v: 2 }), Recv::Consumed);
        }
        assert_eq!(c, held);
        let fresh = Entry::new(StepId::BlockChoice);
        let mut e = fresh;
        assert_eq!(block_choice::set_param(&mut e, &Param { key: ParamKey::BlockRoll, v: pack_dice(&[5, 6, 1]) as i32 }), Recv::Pass);
        assert_eq!(e, fresh);
        assert_eq!(block_choice::set_param(&mut e, &Param { key: ParamKey::DiceIndex, v: 2 }), Recv::Pass);
        assert_eq!(block_choice::set_param(&mut e, &Param { key: ParamKey::NrOfDice, v: -3 }), Recv::Pass);
        let mut want = fresh;
        want.p[block_choice::REPORT] = e.p[block_choice::REPORT];
        assert!(e == want && e.p[block_choice::REPORT] != 0);
        assert_eq!(block_choice::set_param(&mut e, &Param { key: ParamKey::BlockResult, v: block_roll::result::POW }), Recv::Pass);
        want.p[block_choice::BLOCK_RESULT] = block_roll::result::POW as i16 + 1;
        assert_eq!(e, want);
    }

    /// InitSelecting of a Select sequence and the stack under it (as `fastpath.rs` builds it).
    fn select_wait() -> (Entry, Stack) {
        let mut fx = Box::new(Fx::new());
        crate::seqs::select(&mut fx, &crate::seqs::SelectParams { update_persistence: false, is_blitz_move: false });
        let mut stack = Stack::new();
        let (seq, masks) = fx.last_push().unwrap();
        assert!(match masks {
            Some(masks) => stack.push_masked(seq, masks),
            None => stack.push_sequence(seq),
        });
        let cur = stack.pop().unwrap();
        (cur, stack)
    }

    struct Scene {
        pos: Position,
        att: Slot,
        def: Slot,
        blitz: bool,
    }

    fn skills(r: &mut Rng, list: &[(SkillId, u64)]) -> SkillSet {
        let mut set = SkillSet::EMPTY;
        for (skill, one_in) in list {
            if r.below(*one_in) == 0 {
                set.insert(*skill);
            }
        }
        if r.below(14) == 0 {
            set.insert(SkillId::ALL[r.below(SkillId::COUNT as u64) as usize]);
        }
        set
    }

    /// A random block: an attacker of the playing team next to an opponent, anywhere on the
    /// pitch and often at its edges, with the skills the block steps read on both sides, more
    /// players of both teams around them (assists, Guard, chain pushes), strengths that give
    /// every number of dice, a ball on the attacker, on the defender, loose or away.
    fn scene(r: &mut Rng) -> Scene {
        let mut pos = Position::blank();
        pos.g.home_playing = r.below(2) == 0;
        let (own, other) = if pos.g.home_playing { (0, TEAM_SLOTS) } else { (TEAM_SLOTS, 0) };
        let att = (own + r.below(11) as usize) as Slot;
        let def = (other + r.below(11) as usize) as Slot;
        let at = if r.below(3) == 0 {
            Coord::new(r.below(26) as i8, r.below(15) as i8)
        } else {
            Coord::new([0, 1, 2, 11, 12, 13, 14, 23, 24, 25][r.below(10) as usize], [0, 1, 2, 7, 12, 13, 14][r.below(7) as usize])
        };
        let first = r.below(8) as usize;
        let to = (0..8).map(|k| at.neighbours()[(first + k) % 8]).find(|c| c.is_on_pitch()).unwrap();
        pos.board.set_coord(att, at);
        pos.board.set_state(att, PState(STANDING | BIT_ACTIVE));
        pos.board.set_coord(def, to);
        let lost = match r.below(14) {
            0 => BIT_CONFUSED,
            1 => BIT_HYPNOTIZED,
            _ => 0,
        };
        pos.board.set_state(def, PState(STANDING | BIT_ACTIVE | lost));
        let a_skills = skills(
            r,
            &[
                (SkillId::Block, 3),
                (SkillId::Tackle, 3),
                (SkillId::Wrestle, 7),
                (SkillId::Juggernaut, 5),
                (SkillId::Frenzy, 6),
                (SkillId::Brawler, 10),
                (SkillId::Pro, 14),
                (SkillId::Horns, 8),
                (SkillId::Dauntless, 8),
                (SkillId::Grab, 12),
                (SkillId::StripBall, 10),
                (SkillId::MightyBlow, 6),
                (SkillId::Guard, 8),
                (SkillId::Loner, 14),
                (SkillId::EyeGouge, 25),
                (SkillId::Hatred, 30),
                (SkillId::SavageBlow, 40),
                (SkillId::UnstoppableMomentum, 40),
            ],
        );
        let d_skills = skills(
            r,
            &[
                (SkillId::Block, 3),
                (SkillId::Dodge, 3),
                (SkillId::Wrestle, 7),
                (SkillId::StandFirm, 6),
                (SkillId::SideStep, 10),
                (SkillId::Sidestep, 10),
                (SkillId::Fend, 6),
                (SkillId::Taunt, 14),
                (SkillId::WatchOut, 14),
                (SkillId::RightStuff, 10),
                (SkillId::ThickSkull, 8),
                (SkillId::Guard, 8),
                (SkillId::Tackle, 10),
                (SkillId::Juggernaut, 20),
            ],
        );
        let a_st = [2, 3, 3, 4, 4, 5, 6, 7][r.below(8) as usize];
        let d_st = [1, 2, 2, 3, 3, 3, 4, 5][r.below(8) as usize];
        pos.players[att as usize] = PlayerData::new([4 + r.below(4) as i8, a_st, 3, 4, 7 + r.below(4) as i8], a_skills, PropSet::EMPTY);
        pos.players[att as usize].loner = 4;
        pos.players[def as usize] = PlayerData::new([6, d_st, 3, 4, 7 + r.below(4) as i8], d_skills, PropSet::EMPTY);
        for (slot, skill) in [(def, SkillId::WatchOut), (att, SkillId::Juggernaut), (att, SkillId::Frenzy), (att, SkillId::Brawler), (att, SkillId::Pro)] {
            if r.below(4) == 0 {
                pos.used[slot as usize].insert(skill);
            }
        }
        // The others: around the two, and now and then on the three squares behind the
        // defender (a chain push).
        let place = |pos: &mut Position, r: &mut Rng, c: Coord| {
            if !c.is_on_pitch() || pos.board.player_at(c) != NO_SLOT {
                return;
            }
            let slot = r.below(SLOTS as u64) as Slot;
            if pos.board.coord(slot).is_some() {
                return;
            }
            pos.board.set_coord(slot, c);
            let state = match r.below(10) {
                0 => PRONE | BIT_ACTIVE,
                1 => STANDING | BIT_ACTIVE | BIT_CONFUSED,
                _ => STANDING | BIT_ACTIVE,
            };
            pos.board.set_state(slot, PState(state));
            let set = skills(r, &[(SkillId::Guard, 4), (SkillId::Block, 4), (SkillId::StandFirm, 8), (SkillId::SideStep, 10), (SkillId::Defensive, 10)]);
            pos.players[slot as usize] = PlayerData::new([6, 3, 3, 4, 8], set, PropSet::EMPTY);
        };
        for _ in 0..r.below(9) {
            let c = to.add(r.below(5) as i8 - 2, r.below(5) as i8 - 2);
            place(&mut pos, r, c);
        }
        if r.below(5) == 0 {
            if let Some(dir) = at.direction_to(to) {
                let d = dir as usize;
                for side in [pushback::DIRS[(d + 7) % 8], dir, pushback::DIRS[(d + 1) % 8]] {
                    if r.below(5) != 0 {
                        place(&mut pos, r, to.step(side, 1));
                    }
                }
            }
        }
        match r.below(5) {
            0 => pos.g.ball = at,
            1 | 2 => pos.g.ball = to,
            3 => pos.g.ball = to.add(r.below(5) as i8 - 2, r.below(5) as i8 - 2),
            _ => pos.g.ball = Coord::new(13, 7),
        }
        if !pos.g.ball.is_on_pitch() {
            pos.g.ball = Coord::new(13, 8);
        }
        pos.g.ball_in_play = true;
        // The rosters: the players on the pitch (with none the kick-off setup never ends).
        for t in 0..2 {
            pos.g.team_players[t] = (0..TEAM_SLOTS).filter(|i| pos.board.coord((t * TEAM_SLOTS + i) as Slot).is_some()).count() as u8;
        }
        for t in 0..2 {
            pos.turn[t].rerolls = r.below(3) as _;
            pos.turn[t].apothecaries = r.below(2) as _;
            if r.below(6) == 0 {
                pos.turn[t].set_flag(td::FIRST_TURN_AFTER_KICKOFF, true);
            }
        }
        // (m37) Only positions the entry admits (the class-c sites are asserted).
        crate::entry::strip_unfielded(&mut pos);
        Scene { pos, att, def, blitz: r.below(2) == 0 }
    }

    fn fork(c: &Ctx<SeededDice>) -> Ctx<SeededDice> {
        Ctx { pos: c.pos, dice: c.dice, path: c.path }
    }

    /// An answer to the prompt the machine waits at that the machine takes: the first of the
    /// candidates of the waiting step (in an order `salt` picks) that does not halt unported.
    /// The same state and salt give the same answer.
    fn answer(m: &Machine<Action>, c: &Ctx<SeededDice>, salt: u64, fx: &mut Fx) -> Option<Action> {
        let e = m.current()?;
        let pos = &c.pos;
        let yes = (salt % 3 != 0) as i16;
        let mut list: Vec<Action> = Vec::new();
        let skill = |v: i16| Action::new(act::USE_SKILL, v, 0);
        match e.step {
            StepId::BlockRoll => list.push(Action::new(act::BLOCK_CHOICE, 0, 0)),
            StepId::Juggernaut => {
                list.push(Action::new(act::USE_SKILL, yes, SkillId::Juggernaut as i16));
                list.push(Action::new(act::USE_SKILL, 1 - yes, SkillId::Juggernaut as i16));
            }
            StepId::Pushback => {
                list.push(skill(yes));
                list.push(skill(1 - yes));
                let word = e.p[pushback::STARTING_SQUARE];
                let mut squares: Vec<Coord> = Vec::new();
                if word != 0 {
                    let (from, dir) = pushback::square_of(word);
                    let d = dir as usize;
                    for side in [pushback::DIRS[(d + 7) % 8], dir, pushback::DIRS[(d + 1) % 8]] {
                        squares.push(from.step(side, 1));
                    }
                } else if pos.g.defender != NO_SLOT {
                    squares.extend(pos.board.coord(pos.g.defender).neighbours());
                }
                squares.retain(|s| s.is_on_pitch());
                if !squares.is_empty() {
                    let turn = salt as usize % squares.len();
                    squares.rotate_left(turn);
                }
                // The free squares first.
                squares.sort_by_key(|s| pos.board.player_at(*s) != NO_SLOT);
                list.extend(squares.iter().map(|s| Action::new(act::PUSH_TO, s.pack(), 0)));
            }
            StepId::Followup => {
                // The Fend question, the Taunt question, then the coach's choice.
                if e.p[followup::USING_FEND] == 0 || e.p[followup::USING_TAUNT] == 0 {
                    list.push(skill(yes));
                    list.push(skill(1 - yes));
                }
                list.push(Action::new(act::FOLLOWUP, yes, 0));
                list.push(Action::new(act::FOLLOWUP, 1 - yes, 0));
            }
            StepId::InitSelecting | StepId::InitMoving => {
                if pos.acting.slot != NO_SLOT {
                    list.push(Action::new(act::END_PLAYER_ACTION, 0, 0));
                }
                list.push(Action::new(act::END_TURN, 0, 0));
            }
            _ => {}
        }
        list.push(skill(yes));
        list.push(skill(1 - yes));
        if salt % 2 == 0 {
            list.push(Action::new(act::DECLINE_RE_ROLL, 0, 0));
            list.push(Action::new(act::USE_RE_ROLL, 0, 0));
        } else {
            list.push(Action::new(act::USE_RE_ROLL, 0, 0));
            list.push(Action::new(act::DECLINE_RE_ROLL, 0, 0));
        }
        for slot in [pos.g.defender, pos.acting.slot] {
            if slot != NO_SLOT {
                list.push(Action::new(act::USE_APOTHECARY, slot as i16, yes));
                list.push(Action::new(act::USE_APOTHECARY, slot as i16, 1 - yes));
            }
        }
        for a in list {
            let mut m2 = *m;
            let mut c2 = fork(c);
            let (h, _) = apply(&mut m2, &mut c2, a, fx);
            if !matches!(h, Halt::Unported(_) | Halt::Overflow) {
                return Some(a);
            }
        }
        None
    }

    /// The machine at the block roll of the scene: the declared BLOCK, or a blitz with its
    /// target selection and the block of the second pass. Prompts on the way are answered.
    fn reach(s: &Scene, cur: Entry, rest: &Stack, seed: u64, fx: &mut Fx) -> Option<(Machine<Action>, Ctx<SeededDice>)> {
        let mut m: Machine<Action> = Machine::at_decision(*rest, cur);
        let mut c = Ctx { pos: s.pos, dice: SeededDice::new(seed), path: Path::EMPTY };
        let waits = |m: &Machine<Action>, h: Halt, step: StepId| h == Halt::Decision && m.current().is_some_and(|e| e.step == step);
        let mut h = if s.blitz {
            let (h, _) = apply(&mut m, &mut c, Action::new(act::ACTIVATE, s.att as i16, PlayerAction::Blitz as i16), fx);
            if !waits(&m, h, StepId::SelectBlitzTarget) {
                return None;
            }
            let (h, _) = apply(&mut m, &mut c, Action::new(act::SELECT_PLAYER, s.def as i16, 0), fx);
            if !waits(&m, h, StepId::InitSelecting) || c.pos.acting.action != Some(PlayerAction::BlitzMove) || c.pos.target.is_none() {
                return None;
            }
            apply(&mut m, &mut c, Action::new(act::BLOCK, s.def as i16, 0), fx).0
        } else {
            apply(&mut m, &mut c, Action::new(act::ACTIVATE_BLOCK, s.att as i16, s.def as i16), fx).0
        };
        for k in 0..6 {
            if h != Halt::Decision {
                return None;
            }
            if m.current().is_some_and(|e| e.step == StepId::BlockRoll) {
                return (c.pos.acting.slot == s.att && c.pos.g.defender == s.def).then_some((m, c));
            }
            let a = answer(&m, &c, seed + k, fx)?;
            h = apply(&mut m, &mut c, a, fx).0;
        }
        None
    }

    /// The whole state after a command.
    #[derive(Clone, Copy)]
    struct Snap {
        halt: Halt,
        m: Machine<Action>,
        pos: Position,
        dice: SeededDice,
        path: Path,
    }

    fn snap(halt: Halt, m: &Machine<Action>, c: &Ctx<SeededDice>) -> Snap {
        Snap { halt, m: *m, pos: c.pos, dice: c.dice, path: c.path }
    }

    /// An entry without the stored faces: the dice, the index and the result of `BlockRoll`;
    /// the result and the index of `BlockChoice` (bits 3 to 5 of its report word).
    fn faceless(e: &Entry) -> Entry {
        let mut e = *e;
        match e.step {
            StepId::BlockRoll => {
                e.p[block_roll::BLOCK_ROLL] = 0;
                e.p[block_roll::DICE_INDEX] = 0;
                e.p[block_roll::BLOCK_RESULT] = 0;
            }
            StepId::BlockChoice => {
                e.p[block_choice::BLOCK_RESULT] = 0;
                e.p[block_choice::REPORT] &= !(7 << 3);
            }
            _ => {}
        }
        e
    }

    /// Two states are the same: position, dice, path, halt and machine. The second answer:
    /// the same once the stored faces are left out of the machine's entries.
    fn same(a: &Snap, b: &Snap) -> (bool, bool) {
        let rest = a.halt == b.halt && a.dice == b.dice && a.path == b.path && same_position(&a.pos, &b.pos);
        let exact = rest && same_machine(&a.m, &b.m);
        let (ea, eb) = (a.m.stack.entries(), b.m.stack.entries());
        let masked = rest
            && ea.len() == eb.len()
            && ea.iter().zip(eb).all(|(x, y)| faceless(x) == faceless(y))
            && a.m.current().map(faceless) == b.m.current().map(faceless)
            && a.m.is_waiting() == b.m.is_waiting()
            && a.m.forwarded() == b.m.forwarded()
            && a.m.bad_gotos == b.m.bad_gotos;
        (exact, masked)
    }

    #[derive(Default)]
    struct Stats {
        scenes: u64,
        reached: u64,
        by_action: [u64; 2],
        after_team_re_roll: u64,
        /// Positions by number of dice (index 1: against the attacker, the defender picks).
        by_dice: [[u64; 2]; MAX_DICE + 1],
        outcomes_sum: [u64; MAX_DICE + 1],
        outcomes_max: [usize; MAX_DICE + 1],
        choice_runs: u64,
        /// (i): comparisons of a run with the first run of its outcome and class.
        compared: u64,
        /// Of them between two different raw rolls.
        compared_other_roll: u64,
        /// Comparisons that held only without the stored faces, by the halt.
        needed_mask: BTreeMap<String, u64>,
        /// The play on after two runs of one class: pairs, and of them exactly equal after the
        /// choice.
        followed_pairs: u64,
        followed_equal: u64,
        t_reach: std::time::Duration,
        t_choice: std::time::Duration,
        t_follow: std::time::Duration,
        t_all: std::time::Duration,
        /// Commands that passed the step bound, by their last steps.
        hangs: BTreeMap<String, u64>,
        /// (ii): pairs of different classes of one position; of them equal right after the
        /// choice; equal at the end (stored faces left out).
        class_pairs: BTreeMap<(u8, u8), [u64; 3]>,
        /// The pairs of (ii) that were equal, by a coarse reason.
        pair_reasons: BTreeMap<(u8, u8, &'static str), u64>,
        /// The pairs of (ii) equal for no reason of `pair_reasons`, by the situation of the two
        /// players.
        pair_situations: BTreeMap<(u8, u8, String), u64>,
        /// (iv)
        /// Stumble on its own, with Pow, with Push.
        stumble: [u64; 3],
        stumble_why: BTreeMap<(u8, &'static str), u64>,
        both_down: [u64; 2],
        both_down_merged_with_skill: u64,
        both_down_apart: BTreeMap<&'static str, u64>,
        counted: u64,
        /// How the choice command halted.
        halts: BTreeMap<String, u64>,
        follow_answers: u64,
        /// Runs that came to the next Select or Move wait and went one command beyond it.
        ended: u64,
        follow_stops: BTreeMap<String, u64>,
        second_block_rolls: u64,
    }

    impl Stats {
        fn add(&mut self, o: Stats) {
            self.scenes += o.scenes;
            self.reached += o.reached;
            self.after_team_re_roll += o.after_team_re_roll;
            self.choice_runs += o.choice_runs;
            self.compared += o.compared;
            self.compared_other_roll += o.compared_other_roll;
            self.both_down_merged_with_skill += o.both_down_merged_with_skill;
            self.counted += o.counted;
            self.follow_answers += o.follow_answers;
            self.ended += o.ended;
            self.second_block_rolls += o.second_block_rolls;
            for k in 0..2 {
                self.by_action[k] += o.by_action[k];
                self.both_down[k] += o.both_down[k];
            }
            for k in 0..3 {
                self.stumble[k] += o.stumble[k];
            }
            for n in 0..=MAX_DICE {
                self.by_dice[n][0] += o.by_dice[n][0];
                self.by_dice[n][1] += o.by_dice[n][1];
                self.outcomes_sum[n] += o.outcomes_sum[n];
                self.outcomes_max[n] = self.outcomes_max[n].max(o.outcomes_max[n]);
            }
            for (k, v) in o.needed_mask {
                *self.needed_mask.entry(k).or_default() += v;
            }
            for (k, v) in o.halts {
                *self.halts.entry(k).or_default() += v;
            }
            for (k, v) in o.follow_stops {
                *self.follow_stops.entry(k).or_default() += v;
            }
            for (k, v) in o.stumble_why {
                *self.stumble_why.entry(k).or_default() += v;
            }
            for (k, v) in o.both_down_apart {
                *self.both_down_apart.entry(k).or_default() += v;
            }
            self.t_reach += o.t_reach;
            self.t_choice += o.t_choice;
            self.t_follow += o.t_follow;
            self.t_all += o.t_all;
            for (k, v) in o.hangs {
                *self.hangs.entry(k).or_default() += v;
            }
            self.followed_pairs += o.followed_pairs;
            self.followed_equal += o.followed_equal;
            for (k, v) in o.class_pairs {
                let e = self.class_pairs.entry(k).or_default();
                for j in 0..3 {
                    e[j] += v[j];
                }
            }
            for (k, v) in o.pair_reasons {
                *self.pair_reasons.entry(k).or_default() += v;
            }
            for (k, v) in o.pair_situations {
                *self.pair_situations.entry(k).or_default() += v;
            }
        }
    }

    /// No square behind the defender takes him: none of the three is free on the pitch, and
    /// not all three are on it (`pushback::squares` gives the crowd).
    fn crowd(pos: &Position) -> bool {
        let (from, to) = (pos.board.coord(pos.acting.slot), pos.board.coord(pos.g.defender));
        let Some(dir) = from.direction_to(to) else { return false };
        let d = dir as usize;
        let three = [to.step(pushback::DIRS[(d + 7) % 8], 1), to.step(dir, 1), to.step(pushback::DIRS[(d + 1) % 8], 1)];
        let on_pitch = three.iter().filter(|c| c.is_on_pitch()).count();
        !three.iter().any(|c| c.is_on_pitch() && pos.board.player_at(*c) == NO_SLOT) && on_pitch < 3
    }

    /// The skills and states of the two players that the block steps read, as a short text.
    fn situation(pos: &Position, att: Slot, def: Slot) -> String {
        let (a, d) = (&pos.players[att as usize], &pos.players[def as usize]);
        let mut out = String::from("D:");
        let tz = pos.board.state(def).is_some_and(|s| s.has_tacklezones());
        out.push_str(if tz { "tz" } else { "no-tz" });
        for (skill, name) in [(SkillId::Dodge, "Dodge"), (SkillId::Block, "Block"), (SkillId::Wrestle, "Wrestle"), (SkillId::RightStuff, "RightStuff"), (SkillId::StandFirm, "StandFirm")] {
            if d.has_skill(skill) {
                out.push(' ');
                out.push_str(name);
            }
        }
        if d.has_skill(SkillId::WatchOut) && !pos.used[def as usize].has(SkillId::WatchOut) {
            out.push_str(" WatchOut");
        }
        if crate::steps::block_dodge::find_dodge_choice(pos) {
            out.push_str(" asked");
        }
        out.push_str(" A:");
        for (skill, name) in [(SkillId::Block, "Block"), (SkillId::Tackle, "Tackle"), (SkillId::Wrestle, "Wrestle"), (SkillId::Grab, "Grab")] {
            if a.has_skill(skill) {
                out.push(' ');
                out.push_str(name);
            }
        }
        if a.has_skill(SkillId::Juggernaut) && !pos.used[att as usize].has(SkillId::Juggernaut) {
            out.push_str(" Juggernaut");
        }
        if a.has_skill(SkillId::StripBall) && pos.g.ball == pos.board.coord(def) {
            out.push_str(" StripBall-on-ball");
        }
        if has_partial_re_roll(a) {
            out.push_str(" partial-re-roll");
        }
        if pos.g.ball == pos.board.coord(att) {
            out.push_str(" on-ball");
        }
        if crowd(pos) {
            out.push_str(" crowd");
        }
        out.push_str(&format!(" {:?}", pos.acting.action));
        out
    }

    /// Plays on from the state after the choice: every prompt is answered, to the next Select
    /// or Move wait (the block action is over) and one command beyond it.
    fn follow(m: &mut Machine<Action>, c: &mut Ctx<SeededDice>, mut h: Halt, salt: u64, fx: &mut Fx, st: &mut Stats) -> Halt {
        let mut answers = 0;
        loop {
            if h != Halt::Decision {
                *st.follow_stops.entry(format!("{h:?}")).or_default() += 1;
                return h;
            }
            if answers == 14 {
                *st.follow_stops.entry("14 answers".to_string()).or_default() += 1;
                return h;
            }
            let step = m.current().unwrap().step;
            let over = matches!(step, StepId::InitSelecting | StepId::InitMoving);
            let Some(a) = answer(m, c, salt.wrapping_add(answers), fx) else {
                *st.follow_stops.entry(format!("no answer at {step:?}")).or_default() += 1;
                return h;
            };
            st.second_block_rolls += (step == StepId::BlockRoll) as u64;
            h = apply(m, c, a, fx).0;
            answers += 1;
            st.follow_answers += 1;
            if over {
                st.ended += 1;
                return h;
            }
        }
    }

    fn work(seed: u64, scenes: u64) -> Stats {
        let (cur, rest) = select_wait();
        let mut r = Rng(seed);
        let mut fx = Box::new(Fx::new());
        let mut st = Stats::default();
        let started = std::time::Instant::now();
        for i in 0..scenes {
            let s = scene(&mut r);
            st.scenes += 1;
            let dice_seed = seed ^ i.wrapping_mul(0x9e37_79b9);
            let t0 = std::time::Instant::now();
            let reached = reach(&s, cur, &rest, dice_seed, &mut fx);
            st.t_reach += t0.elapsed();
            let Some((mut m, mut c)) = reached else { continue };
            // Now and then the roll after an accepted team re-roll.
            if r.below(6) == 0 {
                let mut m2 = m;
                let mut c2 = fork(&c);
                let (h, _) = apply(&mut m2, &mut c2, Action::new(act::USE_RE_ROLL, 0, 0), &mut fx);
                if h == Halt::Decision && at(&m2, &c2.pos).is_some() {
                    m = m2;
                    c = c2;
                    st.after_team_re_roll += 1;
                }
            }
            let node = at(&m, &c.pos).expect("a block roll");
            st.reached += 1;
            st.by_action[s.blitz as usize] += 1;
            let dice = node.dice as usize;
            st.by_dice[dice][node.defender_chooses as usize] += 1;
            assert_eq!(node.outcomes(), node.classes.outcomes(dice).unwrap());
            assert_eq!(node.home_chooses(&c.pos), c.pos.g.home_playing != node.defender_chooses);
            st.outcomes_sum[dice] += node.outcomes().len() as u64;
            st.outcomes_max[dice] = st.outcomes_max[dice].max(node.outcomes().len());
            // (iv) what merged, and why not.
            let (a, d) = (&c.pos.players[s.att as usize], &c.pos.players[s.def as usize]);
            st.counted += node.classes.counted() as u64;
            let stumble_as = node.classes.stumble_as();
            st.stumble[[face::STUMBLE, face::POW, face::PUSH].iter().position(|f| *f == stumble_as).unwrap()] += 1;
            let dodge = d.has_skill(SkillId::Dodge);
            let watch_out = d.has_skill(SkillId::WatchOut) && !c.pos.used[s.def as usize].has(SkillId::WatchOut);
            let def_tz = c.pos.board.state(s.def).is_some_and(|x| x.has_tacklezones());
            let why: &'static str = if a.has_skill(SkillId::StripBall) && c.pos.g.ball == c.pos.board.coord(s.def) {
                "Strip Ball on the ball's square"
            } else if dodge && a.has_skill(SkillId::Tackle) {
                if d.has_skill(SkillId::RightStuff) {
                    "Dodge with Right Stuff against Tackle"
                } else {
                    "Dodge cancelled by Tackle"
                }
            } else if dodge {
                if a.has_skill(SkillId::Grab) {
                    "Dodge against Grab"
                } else if !def_tz {
                    "Dodge without tackle zones"
                } else if crate::steps::block_dodge::find_dodge_choice(&c.pos) {
                    "Dodge, the coach is asked"
                } else {
                    "Dodge used without a question"
                }
            } else if watch_out {
                "an unused Watch Out without Dodge"
            } else {
                "no Dodge"
            };
            *st.stumble_why.entry((stumble_as, why)).or_default() += 1;
            st.both_down[node.classes.both_down_is_skull() as usize] += 1;
            let skilled = a.has_skill(SkillId::Juggernaut) || a.has_skill(SkillId::Wrestle) || d.has_skill(SkillId::Wrestle);
            if node.classes.both_down_is_skull() {
                st.both_down_merged_with_skill += skilled as u64;
            } else {
                let def_state = c.pos.board.state(s.def).unwrap();
                let why = if a.has_prop(prop::PREVENT_FALL_ON_BOTH_DOWN) {
                    "the attacker has Block"
                } else if !d.has_prop(prop::PREVENT_FALL_ON_BOTH_DOWN) {
                    "the defender has no Block"
                } else if !def_state.has_tacklezones() {
                    "the defender has Block and no tackle zones"
                } else if node.classes.counted() {
                    "the attacker has a partial re-roll"
                } else if skilled {
                    "a Juggernaut or Wrestle question"
                } else {
                    "the stack"
                };
                *st.both_down_apart.entry(why).or_default() += 1;
            }
            // (i) every raw roll, every class it shows: the run of the choice against the first
            // run of the same outcome and class. The machine is deterministic, so two equal
            // states after the choice stay equal; the play on to the end of the block action
            // and beyond is checked on the first two runs of each class.
            let mut firsts: HashMap<(Outcome, u8), (i16, Snap)> = HashMap::new();
            let mut by_class: BTreeMap<u8, (Snap, Snap)> = BTreeMap::new();
            let mut followed: BTreeMap<u8, u8> = BTreeMap::new();
            for raw in 0..6usize.pow(dice as u32) {
                let (faces, roll) = raw_roll(dice, raw);
                let key = node.classes.outcome_of(roll);
                assert!(node.outcomes().index_of(key).is_some());
                let choices = node.classes.choices(roll);
                for k in 0..choices.len() {
                    let mut m2 = m;
                    assert!(set_roll(&mut m2, roll));
                    assert_eq!(at(&m2, &c.pos).map(|n| (n.roll, n.classes, n.dice)), Some((roll, node.classes, node.dice)));
                    let mut c2 = fork(&c);
                    let t0 = std::time::Instant::now();
                    let (h, _) = apply(&mut m2, &mut c2, choices.action(k), &mut fx);
                    st.t_choice += t0.elapsed();
                    st.choice_runs += 1;
                    *st.halts.entry(format!("{h:?}")).or_default() += 1;
                    let chosen = snap(h, &m2, &c2);
                    // No face is left unless the machine halted unported at one of the two steps.
                    let holds_faces = m2.current().is_some_and(|e| matches!(e.step, StepId::BlockRoll | StepId::BlockChoice))
                        || m2.stack.entries().iter().any(|e| *e != faceless(e));
                    assert!(!holds_faces || matches!(h, Halt::Unported(StepId::BlockRoll) | Halt::Unported(StepId::BlockChoice)), "scene {i}: {h:?}");
                    let class = choices.class(k);
                    // The play on: the first two runs of each class (the first is the class's
                    // own run for (ii), the second is compared with it).
                    let runs = followed.entry(class).or_insert(0);
                    *runs += 1;
                    let t0 = std::time::Instant::now();
                    let end = (*runs <= 2).then(|| {
                        let h = follow(&mut m2, &mut c2, h, dice_seed, &mut fx, &mut st);
                        snap(h, &m2, &c2)
                    });
                    st.t_follow += t0.elapsed();
                    if *runs == 1 {
                        by_class.insert(class, (chosen, end.unwrap()));
                    } else if let Some(end) = end {
                        let (first_chosen, first_end) = &by_class[&class];
                        let (exact, masked) = same(first_chosen, &chosen);
                        let (exact_end, masked_end) = same(first_end, &end);
                        st.followed_pairs += 1;
                        st.followed_equal += exact as u64;
                        assert!(!exact || exact_end, "scene {i}: the same state after the choice and not at the end");
                        assert!(!masked || masked_end, "scene {i}: the same state after the choice (faces left out) and not at the end");
                    }
                    match firsts.get(&(key, class)) {
                        None => {
                            firsts.insert((key, class), (roll, chosen));
                        }
                        Some((first_roll, first_chosen)) => {
                            st.compared += 1;
                            st.compared_other_roll += (*first_roll != roll) as u64;
                            let what = || {
                                format!(
                                    "scene {i} ({} dice, {:?}, blitz {}): {:?} choosing {} against roll {:#o}: {:?} / {:?}",
                                    dice, node.classes, s.blitz, faces, NAMES[class as usize], first_roll, chosen.halt, first_chosen.halt
                                )
                            };
                            let (exact, masked) = same(first_chosen, &chosen);
                            assert!(masked, "after the choice: {}", what());
                            if !exact {
                                *st.needed_mask.entry(format!("{:?}", chosen.halt)).or_default() += 1;
                                assert!(matches!(chosen.halt, Halt::Unported(StepId::BlockRoll) | Halt::Unported(StepId::BlockChoice)), "{}", what());
                            }
                        }
                    }
                }
            }
            // (ii) different classes with the same result.
            let classes: Vec<u8> = by_class.keys().copied().collect();
            assert_eq!(classes.len(), node.classes.classes());
            for (x, a_class) in classes.iter().enumerate() {
                for b_class in &classes[x + 1..] {
                    let (a_run, b_run) = (&by_class[a_class], &by_class[b_class]);
                    let after_choice = same(&a_run.0, &b_run.0).0;
                    let at_end = same(&a_run.1, &b_run.1).1;
                    let e = st.class_pairs.entry((*a_class, *b_class)).or_default();
                    e[0] += 1;
                    e[1] += after_choice as u64;
                    e[2] += at_end as u64;
                    if after_choice || at_end {
                        let reason = if !after_choice {
                            "equal only at the end (an answer in between)"
                        } else if matches!(a_run.0.halt, Halt::Unported(_)) {
                            "both halted unported"
                        } else if node.classes.counted() && (*a_class, *b_class) == (face::SKULL, face::BOTH_DOWN) {
                            "a partial re-roll (kept apart: the re-roll reads the face)"
                        } else if *a_class >= face::PUSH && crowd(&c.pos) {
                            "the defender goes into the crowd"
                        } else {
                            "other"
                        };
                        *st.pair_reasons.entry((*a_class, *b_class, reason)).or_default() += 1;
                        if reason == "other" {
                            let what = format!("{} [{:?}/{:?}]", situation(&c.pos, s.att, s.def), a_run.0.halt, b_run.0.halt);
                            *st.pair_situations.entry((*a_class, *b_class, what)).or_default() += 1;
                        }
                    }
                }
            }
        }
        st.t_all = started.elapsed();
        st.hangs = HANG_LOG.take();
        st
    }

    /// The proof on random positions: (i) every two raw rolls with the same outcome, with every
    /// class chosen, give the same position, stack and dice after the choice, at the end of
    /// the block action and one command beyond; (ii) how often two different classes gave the
    /// same; (iv) how often each merge fired; (v) the number of outcomes.
    #[test]
    fn rolls_of_one_outcome_are_one_game() {
        prove(4, 1_000, false);
    }

    /// The same on 90,000 positions: run it with `--release -- --ignored`.
    #[test]
    #[ignore]
    fn rolls_of_one_outcome_are_one_game_large() {
        prove(6, 15_000, true);
    }

    #[allow(non_snake_case)]
    fn prove(WORKERS: u64, SCENES: u64, large: bool) {
        let mut st = Stats::default();
        std::thread::scope(|scope| {
            let handles: Vec<_> = (0..WORKERS)
                .map(|w| {
                    std::thread::Builder::new()
                        .stack_size(64 << 20)
                        .spawn_scoped(scope, move || work(0xB10C_C1A5_5E5 + w * 0x1_0000_0001, SCENES))
                        .unwrap()
                })
                .collect();
            for h in handles {
                st.add(h.join().unwrap());
            }
        });
        println!(
            "BLOCK_CLASS time over the workers: all {:?}, reaching the roll {:?}, the choice runs {:?}, the play on {:?}",
            st.t_all, st.t_reach, st.t_choice, st.t_follow
        );
        println!("BLOCK_CLASS commands past the bound of {STEP_BOUND} steps (the last steps): {:?}", st.hangs);
        println!(
            "BLOCK_CLASS scenes {} reached the block roll {} (declared BLOCK {}, blitz {}; after a team re-roll {})",
            st.scenes, st.reached, st.by_action[0], st.by_action[1], st.after_team_re_roll
        );
        println!("BLOCK_CLASS (i) choice runs {} compared with the first of their outcome and class {} ({} of them from another raw roll); needed the stored faces left out: {:?}", st.choice_runs, st.compared, st.compared_other_roll, st.needed_mask);
        println!("BLOCK_CLASS (i) halts of the choice command: {:?}", st.halts);
        println!(
            "BLOCK_CLASS (i) follow-up answers {} (second block rolls {}); runs past the end of the block action {}; where the runs stopped: {:?}",
            st.follow_answers, st.second_block_rolls, st.ended, st.follow_stops
        );
        println!(
            "BLOCK_CLASS (i) played on: {} second runs of a class against its first, {} of them equal after the choice (and so at the end)",
            st.followed_pairs, st.followed_equal
        );
        let pairs: Vec<String> = st
            .class_pairs
            .iter()
            .map(|((a, b), v)| format!("{}/{} {} after the choice, {} at the end, of {}", NAMES[*a as usize], NAMES[*b as usize], v[1], v[2], v[0]))
            .collect();
        println!("BLOCK_CLASS (ii) different classes with equal games: {}", pairs.join("; "));
        for ((a, b, reason), n) in &st.pair_reasons {
            println!("BLOCK_CLASS (ii)   {}/{} x{}: {}", NAMES[*a as usize], NAMES[*b as usize], n, reason);
        }
        println!("BLOCK_CLASS (ii) the pairs of reason \"other\", by situation:");
        let mut sits: Vec<(&(u8, u8, String), &u64)> = st.pair_situations.iter().collect();
        sits.sort_by(|x, y| y.1.cmp(x.1));
        for ((a, b, what), n) in sits.iter().take(40) {
            println!("BLOCK_CLASS (ii)   {}/{} x{}: {}", NAMES[*a as usize], NAMES[*b as usize], n, what);
        }
        let pct = |x: u64| 100.0 * x as f64 / st.reached as f64;
        println!(
            "BLOCK_CLASS (iv) Stumble=Pow {} ({:.1}%), Stumble=Push {} ({:.1}%), Stumble apart {} ({:.1}%)",
            st.stumble[1],
            pct(st.stumble[1]),
            st.stumble[2],
            pct(st.stumble[2]),
            st.stumble[0],
            pct(st.stumble[0])
        );
        for ((class, why), n) in &st.stumble_why {
            println!("BLOCK_CLASS (iv)   Stumble as {}: {} x{}", NAMES[*class as usize], why, n);
        }
        println!(
            "BLOCK_CLASS (iv) BothDown=Skull merged {} ({:.1}%; {} of them with Juggernaut or Wrestle that asks nothing), apart {} ({:.1}%): {:?}; counted (partial re-roll) {} ({:.1}%)",
            st.both_down[1],
            pct(st.both_down[1]),
            st.both_down_merged_with_skill,
            st.both_down[0],
            pct(st.both_down[0]),
            st.both_down_apart,
            st.counted,
            pct(st.counted)
        );
        for n in 1..=MAX_DICE {
            let positions = st.by_dice[n][0] + st.by_dice[n][1];
            println!(
                "BLOCK_CLASS (v) {} dice: positions {} ({} against), outcomes mean {:.2} max {} (raw {}, unordered {})",
                n,
                positions,
                st.by_dice[n][1],
                st.outcomes_sum[n] as f64 / positions.max(1) as f64,
                st.outcomes_max[n],
                6usize.pow(n as u32),
                [0, 5, 15, 35][n]
            );
        }
        // Not vacuous. The seeds are fixed, so the numbers are too: 4,000 scenes gave 3,991
        // block rolls (2,003 declared, 1,988 blitzes; 685 after a team re-roll), 575,101
        // comparisons, Stumble apart / as Pow / as Push 672 / 2,988 / 331, Both Down apart /
        // merged 3,623 / 368, 910 counted, 14,835 play-ons, 27,381 runs past the end of the
        // action, per number of dice (for / against) 645 / 0, 1,691 / 617, 983 / 55; 90,000
        // scenes gave 89,827 (45,026 / 44,801; 14,856), 13,158,883, 16,098 / 65,743 / 7,986,
        // 81,051 / 8,776, 20,827, 332,880, 609,947, 14,985 / 0, 37,379 / 13,494, 22,712 /
        // 1,257. The floors are about four fifths of these.
        let s = if large { 90_000.0 / 4_000.0 } else { 1.0 };
        let floor = |name: &str, got: u64, at_4000: f64| assert!(got as f64 >= 0.8 * s * at_4000, "{name}: {got}");
        floor("block rolls", st.reached, 3_991.0);
        floor("declared blocks", st.by_action[0], 2_003.0);
        floor("blitzes", st.by_action[1], 1_988.0);
        floor("after a team re-roll", st.after_team_re_roll, 685.0);
        floor("comparisons", st.compared_other_roll, 575_101.0);
        floor("Stumble apart", st.stumble[0], 672.0);
        floor("Stumble as Pow", st.stumble[1], 2_988.0);
        floor("Stumble as Push", st.stumble[2], 331.0);
        floor("Both Down apart", st.both_down[0], 3_623.0);
        floor("Both Down as Skull", st.both_down[1], 368.0);
        floor("counted", st.counted, 910.0);
        floor("play-ons", st.followed_pairs, 14_835.0);
        floor("past the end of the action", st.ended, 27_381.0);
        floor("1 die", st.by_dice[1][0], 645.0);
        floor("2 dice", st.by_dice[2][0], 1_691.0);
        floor("2 dice against", st.by_dice[2][1], 617.0);
        floor("3 dice", st.by_dice[3][0], 983.0);
        floor("3 dice against", st.by_dice[3][1], 50.0);
        assert_eq!(st.followed_pairs, st.followed_equal);
    }

    /// The classes of hand-built pairs, on the stack the declared BLOCK leaves.
    #[test]
    fn the_classes_follow_the_skills() {
        let (cur, rest) = select_wait();
        let mut fx = Box::new(Fx::new());
        let mut classes = |a: &[SkillId], d: &[SkillId], blitz: bool, change: &dyn Fn(&mut Position)| -> FaceClasses {
            let mut pos = Position::blank();
            let (att, def): (Slot, Slot) = (1, 40);
            pos.board.set_coord(att, Coord::new(5, 5));
            pos.board.set_state(att, PState(STANDING | BIT_ACTIVE));
            pos.board.set_coord(def, Coord::new(6, 5));
            pos.board.set_state(def, PState(STANDING | BIT_ACTIVE));
            for (slot, list) in [(att, a), (def, d)] {
                let mut set = SkillSet::EMPTY;
                for s in list {
                    set.insert(*s);
                }
                pos.players[slot as usize] = PlayerData::new([6, 3, 3, 4, 9], set, PropSet::EMPTY);
            }
            change(&mut pos);
            let s = Scene { pos, att, def, blitz };
            let (m, c) = reach(&s, cur, &rest, 1, &mut fx).expect("the block roll");
            let node = at(&m, &c.pos).unwrap();
            assert_eq!((node.dice, node.defender_chooses), (1, false));
            // Off the node there is nothing.
            let mut gone = m;
            let mut c2 = fork(&c);
            apply(&mut gone, &mut c2, node.choices().action(0), &mut fx);
            assert!(at(&gone, &c2.pos).is_none() || gone.current() != m.current());
            assert!(!set_roll(&mut gone.clone(), pack_dice(&[1, 2])) || at(&gone, &c2.pos).is_some_and(|n| n.dice == 2));
            let mut two = m;
            assert!(!set_roll(&mut two, pack_dice(&[1, 2])) && !set_roll(&mut two, 0) && !set_roll(&mut two, 7));
            assert!(same_machine(&two, &m));
            node.classes
        };
        use SkillId::*;
        let plain = &|_: &mut Position| {};
        let (s, p, b, n) = (FaceClasses::STUMBLE_IS_POW, FaceClasses::STUMBLE_IS_PUSH, FaceClasses::BOTH_DOWN_IS_SKULL, FaceClasses::COUNTED);
        let confused = &|p: &mut Position| p.board.set_state(40, PState(STANDING | BIT_ACTIVE | BIT_CONFUSED));
        let on_the_edge = &|p: &mut Position| {
            p.board.set_coord(1, Coord::new(5, 0));
            p.board.set_coord(40, Coord::new(6, 0));
        };
        for blitz in [false, true] {
            assert_eq!(classes(&[], &[], blitz, plain).bits(), s);
            // Dodge: used without a question in the open (Stumble is Push), not used without
            // tackle zones (Pow), asked on the edge, halted against Grab.
            assert_eq!(classes(&[], &[Dodge], blitz, plain).bits(), p);
            assert_eq!(classes(&[], &[Dodge], blitz, confused).bits(), s);
            assert_eq!(classes(&[], &[Dodge], blitz, on_the_edge).bits(), 0);
            assert_eq!(classes(&[Grab], &[Dodge], blitz, plain).bits(), 0);
            assert_eq!(classes(&[Grab], &[], blitz, plain).bits(), s);
            assert_eq!(classes(&[Tackle], &[Dodge], blitz, plain).bits(), s);
            assert_eq!(classes(&[Tackle], &[Dodge], blitz, on_the_edge).bits(), s);
            assert_eq!(classes(&[Tackle], &[Dodge, RightStuff], blitz, plain).bits(), 0);
            assert_eq!(classes(&[], &[Dodge, RightStuff], blitz, plain).bits(), p);
            assert_eq!(classes(&[], &[RightStuff], blitz, plain).bits(), s);
            assert_eq!(classes(&[], &[WatchOut], blitz, plain).bits(), 0);
            assert_eq!(classes(&[], &[WatchOut], blitz, &|p: &mut Position| p.used[40].insert(WatchOut)).bits(), s);
            assert_eq!(classes(&[], &[Dodge, WatchOut], blitz, plain).bits(), p);
            assert_eq!(classes(&[StripBall], &[], blitz, plain).bits(), s);
            assert_eq!(classes(&[StripBall], &[], blitz, &|p: &mut Position| p.g.ball = Coord::new(6, 5)).bits(), 0);
            assert_eq!(classes(&[StripBall], &[Dodge], blitz, &|p: &mut Position| p.g.ball = Coord::new(6, 5)).bits(), 0);
            // Both Down: the defender's Block against an attacker without an answer.
            assert_eq!(classes(&[], &[Block], blitz, plain).bits(), s | b);
            assert_eq!(classes(&[Tackle], &[Block, Dodge], blitz, plain).bits(), s | b);
            assert_eq!(classes(&[], &[Block, Dodge], blitz, plain).bits(), p | b);
            assert_eq!(classes(&[Block], &[Block], blitz, plain).bits(), s);
            assert_eq!(classes(&[Wrestle], &[Block], blitz, plain).bits(), s);
            // Juggernaut asks only on a blitz.
            assert_eq!(classes(&[Juggernaut], &[Block], blitz, plain).bits(), if blitz { s } else { s | b });
            // The defender's Wrestle asks while he had tackle zones (and is no Juggernaut's).
            assert_eq!(classes(&[], &[Block, Wrestle], blitz, plain).bits(), s);
            assert_eq!(classes(&[], &[Block], blitz, confused).bits(), s);
            // A partial re-roll: counted, and Both Down stays apart.
            for skill in [Brawler, Pro, Hatred, SavageBlow, UnstoppableMomentum, ConsummateProfessional] {
                assert_eq!(classes(&[skill], &[Block], blitz, plain).bits(), s | n, "{skill:?}");
            }
        }
        // Nobody acting, or no defender: only the Push faces.
        let pos = Position::blank();
        assert_eq!(face_classes(&pos, &rest), FaceClasses::PLAIN);
        assert!(at(&Machine::at_decision(rest, cur), &pos).is_none());
    }
}
