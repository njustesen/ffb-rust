//! Legal actions at every decision (F13, `docs/fast/LEGAL_ACTIONS_DESIGN.md`,
//! `docs/fast/LEGAL_ACTIONS.md`).
//!
//! [`legal`] fills a caller-owned [`LegalBuf`] with every action the waiting step takes, as
//! compact [`Code`]s; [`decode`] turns a code back into the [`Action`] the machine applies.
//! Nothing allocates: the buffer, the route table and the scratch space are fixed arrays the
//! caller keeps and reuses.
//!
//! Two ways a list is made, by the waiting step:
//!
//! - **direct**: the moves of the acting player come from the route search ([`routes`],
//!   the layered search of the parity crate's `mde::find_routes` rebuilt over arrays). One
//!   code per square and per route length that is strictly safer than every shorter one; the
//!   code's [`decode`] gives the route's squares, [`LegalBuf::prob`] the route's success
//!   probability.
//! - **verified**: every other action kind comes from a candidate set of the step (the kinds
//!   its command reads, over the argument domain they can take) that is filtered by applying
//!   each candidate to a copy of the machine ([`trial`]): a candidate the step turns away (it
//!   waits again on the same position, stack, dice and path) is not listed, nor one that
//!   reaches an unported branch of the fast core ([`Halt::Unported`]; counted in
//!   [`LegalBuf::unported`]). Sound by construction; the cost is one copy and one apply a
//!   candidate.
//!
//! A step whose prompt takes an action kind this module does not enumerate yet (setup
//! placements, the player-list answers, the team-mate throw squares, the purchases) returns
//! [`Status::Unsupported`], never a partial list.

use crate::board::{is_home_slot, Slot, NO_SLOT, SLOTS};
use crate::dice::Dice;
use crate::enums::{PlayerAction, SkillId, StepId};
use crate::fastpath::{same_machine, same_position};
use crate::geom::{Coord, SQUARES};
use crate::machine::{Fx, Halt, Machine};
use crate::props::{prop, SKILLS_USABLE_EVERY_TURN};
use crate::rules::{act, Action, Bb25, Ctx};
use crate::state::{stat, Position, SkillSet};

pub mod routes;

pub use routes::Routes;

/// One legal action: the action kind in the top byte, its arguments below
/// ([`encode`] / [`decode`]).
pub type Code = u32;

/// Codes a list holds at most. The largest list measured over the cached game sets is in
/// `docs/fast/LEGAL_ACTIONS.md` (Capacities); a list that would grow past this returns
/// [`Status::Overflow`].
pub const CAP: usize = 4096;

/// What [`legal`] found.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status {
    /// `buf.n` codes are listed.
    Listed,
    /// The waiting step's prompt takes an action kind this module does not enumerate.
    Unsupported(StepId),
    /// No step waits (the game is over or the machine holds no decision).
    NoDecision,
    /// The list does not fit in [`CAP`] codes.
    Overflow,
}

/// The caller-owned list: codes, the route table the move codes refer to, and counters.
pub struct LegalBuf {
    pub codes: [Code; CAP],
    pub n: usize,
    /// The routes of the acting player at the last list that held moves.
    pub routes: Routes,
    /// Candidates the last list tried and dropped because the fast core does not play the
    /// branch they reach ([`Halt::Unported`]).
    pub unported: u32,
    /// Candidates the last list tried (applies made).
    pub trials: u32,
}

impl LegalBuf {
    pub fn new() -> LegalBuf {
        LegalBuf { codes: [0; CAP], n: 0, routes: Routes::new(), unported: 0, trials: 0 }
    }

    /// The listed codes.
    pub fn as_slice(&self) -> &[Code] {
        &self.codes[..self.n]
    }

    #[inline]
    fn push(&mut self, c: Code) -> bool {
        if self.n == CAP {
            return false;
        }
        self.codes[self.n] = c;
        self.n += 1;
        true
    }

    /// The success probability of a move code's route (1.0 for any other code).
    pub fn prob(&self, c: Code) -> f64 {
        match kind_of(c) {
            act::MOVE | act::BLITZ_MOVE => self.routes.prob(sq_of(c) as usize, arg_of(c) as usize).unwrap_or(0.0),
            _ => 1.0,
        }
    }
}

impl Default for LegalBuf {
    fn default() -> Self {
        LegalBuf::new()
    }
}

/// The apply scratch of the verified lists.
pub struct Scratch {
    fx: Fx,
}

impl Scratch {
    pub const fn new() -> Scratch {
        Scratch { fx: Fx::new() }
    }
}

impl Default for Scratch {
    fn default() -> Self {
        Scratch::new()
    }
}

// ── The code ────────────────────────────────────────────────────────────────────────────

/// The square field's value for "no square" / "no player".
const NONE9: u32 = 0x1ff;

#[inline]
pub const fn kind_of(c: Code) -> u8 {
    (c >> 24) as u8
}
/// The player field (6 bits) of the slot form.
#[inline]
pub const fn slot_of(c: Code) -> u8 {
    ((c >> 18) & 0x3f) as u8
}
/// The square field (9 bits) of the slot form: a pitch index, a second player or "none".
#[inline]
pub const fn sq_of(c: Code) -> u32 {
    (c >> 9) & 0x1ff
}
/// The argument field (9 bits) of the slot form.
#[inline]
pub const fn arg_of(c: Code) -> u32 {
    c & 0x1ff
}
#[inline]
const fn slot_form(kind: u8, slot: u32, sq: u32, arg: u32) -> Code {
    (kind as u32) << 24 | (slot & 0x3f) << 18 | (sq & 0x1ff) << 9 | (arg & 0x1ff)
}
#[inline]
const fn small_form(kind: u8, a: u32, b: u32) -> Code {
    (kind as u32) << 24 | (a & 0xfff) << 12 | (b & 0xfff)
}

/// The form of a kind's code.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Form {
    /// The acting player, the target square, the route length (decoded through the routes).
    Route,
    /// `a` a pitch square (packed), `b` small.
    SquareA,
    /// `a` a player, `b` a pitch square (packed).
    SlotSquare,
    /// `a` a player, `b` small (or [`crate::steps::NO_PLAYER`] for ACTIVATE_BLOCK).
    SlotArg,
    /// `a` a player, `b` = low byte | second player << 8 | [`act::FIRED`].
    SlotTarget,
    /// `a` and `b` in 12 bits each.
    Small,
    /// The answer is a list of players (a path): not encoded.
    Players,
}

const fn form(kind: u8) -> Form {
    match kind {
        act::MOVE | act::BLITZ_MOVE => Form::Route,
        act::PUSH_TO
        | act::KICK_BALL
        | act::PASS
        | act::PUNT
        | act::PLACE_BALL_SQUARE
        | act::HIT_AND_RUN
        | act::TRICKSTER_MOVE
        | act::SWOOP
        | act::RAIDING_PARTY_TARGET => Form::SquareA,
        act::PLACE_PLAYER | act::THROW_TEAM_MATE => Form::SlotSquare,
        act::ACTIVATE
        | act::ACTIVATE_BLOCK
        | act::SELECT_PLAYER
        | act::BLOCK
        | act::TOUCHBACK
        | act::HAND_OFF
        | act::SAVAGERY_TARGET
        | act::USE_APOTHECARY
        | act::KEYWORD_SELECTION => Form::SlotArg,
        act::ACTIVATE_WITH_TARGET | act::ACTIVATE_SKILL_MOVE => Form::SlotTarget,
        act::MVP_NOMINATION | act::PICK_ME_UP | act::KICKOFF_CHOICE | act::ARGUE_PLAYERS | act::BRIBE_PLAYERS => {
            Form::Players
        }
        _ => Form::Small,
    }
}

#[inline]
fn pitch_index(packed: i16) -> Option<u32> {
    let c = Coord::unpack(packed);
    if c.is_on_pitch() {
        Some(c.index() as u32)
    } else {
        None
    }
}

#[inline]
fn player6(v: i16) -> Option<u32> {
    if (0..SLOTS as i16).contains(&v) {
        Some(v as u32)
    } else {
        None
    }
}

/// The code of an action without a path (a move's code is made by the route list). `None`
/// for an action the code cannot hold.
pub fn encode(a: &Action) -> Option<Code> {
    let c = match form(a.kind) {
        Form::Route => return None,
        // A list of at most one player (the player in the path's x, `pick_me_up::selection`).
        Form::Players => {
            if a.a != 0 || !(0..512).contains(&a.b) || a.path.len() > 1 {
                return None;
            }
            match a.path.as_slice().first() {
                None => slot_form(a.kind, 0, a.b as u32, 0),
                Some(c) => slot_form(a.kind, player6(c.x as i16)?, a.b as u32, 1),
            }
        }
        Form::SquareA => {
            if !(0..512).contains(&a.b) {
                return None;
            }
            slot_form(a.kind, 0, pitch_index(a.a)?, a.b as u32)
        }
        Form::SlotSquare => slot_form(a.kind, player6(a.a)?, pitch_index(a.b)?, 0),
        Form::SlotArg => {
            let arg = if a.kind == act::ACTIVATE_BLOCK && a.b == crate::steps::NO_PLAYER {
                NONE9
            } else if (0..NONE9 as i16).contains(&a.b) {
                a.b as u32
            } else {
                return None;
            };
            slot_form(a.kind, player6(a.a)?, 0, arg)
        }
        Form::SlotTarget => {
            let low = (a.b & 0xff) as u32;
            let target = ((a.b >> 8) & 0x3f) as u32;
            let fired = (a.b & act::FIRED != 0) as u32;
            if a.b < 0 || low >= 0x100 || a.b & !(0xff | 0x3f << 8 | act::FIRED) != 0 {
                return None;
            }
            slot_form(a.kind, player6(a.a)?, target, low | fired << 8)
        }
        Form::Small => {
            if !(0..0x1000).contains(&a.a) || !(0..0x1000).contains(&a.b) {
                return None;
            }
            small_form(a.kind, a.a as u32, a.b as u32)
        }
    };
    Some(c)
}

/// The action of a code from this buffer's last list.
pub fn decode(c: Code, buf: &LegalBuf) -> Action {
    let kind = kind_of(c);
    match form(kind) {
        Form::Route => {
            let mut a = Action::new(kind, 0, 0);
            a.path = buf.routes.path(sq_of(c) as usize, arg_of(c) as usize);
            a
        }
        Form::SquareA => Action::new(kind, Coord::from_index(sq_of(c) as usize).pack(), arg_of(c) as i16),
        Form::SlotSquare => Action::new(kind, slot_of(c) as i16, Coord::from_index(sq_of(c) as usize).pack()),
        Form::SlotArg => {
            let b = if kind == act::ACTIVATE_BLOCK && arg_of(c) == NONE9 { crate::steps::NO_PLAYER } else { arg_of(c) as i16 };
            Action::new(kind, slot_of(c) as i16, b)
        }
        Form::SlotTarget => {
            let arg = arg_of(c);
            let b = (arg & 0xff) as i16 | (sq_of(c) as i16) << 8 | if arg & 0x100 != 0 { act::FIRED } else { 0 };
            Action::new(kind, slot_of(c) as i16, b)
        }
        Form::Small => Action::new(kind, ((c >> 12) & 0xfff) as i16, (c & 0xfff) as i16),
        Form::Players => {
            let mut a = Action::new(kind, 0, sq_of(c) as i16);
            if arg_of(c) == 1 {
                a.path = crate::steps::pick_me_up::selection(&[slot_of(c)]).unwrap_or(crate::geom::Path::EMPTY);
            }
            a
        }
    }
}

// ── The verified candidates ─────────────────────────────────────────────────────────────

/// What a candidate does to a copy of the machine.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Trial {
    /// The machine moved on (a new decision, the end of the game).
    Accepted,
    /// The step waits again on the same position, stack, dice and path: turned away.
    Refused,
    /// The candidate reaches a branch the fast core does not play.
    Unported,
}

/// Applies `a` to copies of `m` and `ctx`.
pub fn trial<D: Dice + Clone>(m: &Machine<Action>, ctx: &Ctx<D>, a: Action, s: &mut Scratch) -> Trial {
    let mut m2 = *m;
    let mut c2 = Ctx { pos: ctx.pos, dice: ctx.dice.clone(), path: ctx.path };
    match m2.apply::<Bb25<D>>(&mut c2, a, &mut s.fx) {
        Halt::Unported(_) | Halt::Overflow => Trial::Unported,
        Halt::Decision => {
            if same_machine(&m2, m)
                && same_position(&c2.pos, &ctx.pos)
                && c2.dice.main_calls() == ctx.dice.main_calls()
                && c2.path == ctx.path
            {
                Trial::Refused
            } else {
                Trial::Accepted
            }
        }
        Halt::Empty | Halt::Finished => Trial::Accepted,
    }
}

/// The list being made: the buffer, the machine and the scratch.
struct Lister<'a, D: Dice + Clone> {
    m: &'a Machine<Action>,
    ctx: &'a Ctx<D>,
    buf: &'a mut LegalBuf,
    s: &'a mut Scratch,
    overflow: bool,
}

impl<D: Dice + Clone> Lister<'_, D> {
    /// Lists `a` when the step takes it.
    fn try_(&mut self, a: Action) -> Trial {
        let Some(c) = encode(&a) else { return Trial::Refused };
        self.buf.trials += 1;
        let t = trial(self.m, self.ctx, a, self.s);
        match t {
            Trial::Accepted => {
                if !self.buf.push(c) {
                    self.overflow = true;
                }
            }
            Trial::Refused => {}
            Trial::Unported => self.buf.unported += 1,
        }
        t
    }

    fn try_kind(&mut self, kind: u8, a: i16, b: i16) -> Trial {
        self.try_(Action::new(kind, a, b))
    }

    fn pos(&self) -> &Position {
        &self.ctx.pos
    }

    /// END_PLAYER_ACTION, END_TURN.
    fn ends(&mut self) {
        self.try_kind(act::END_PLAYER_ACTION, 0, 0);
        self.try_kind(act::END_TURN, 0, 0);
    }

    /// The players a prompt can be about: the acting player, the defender, the thrower.
    fn about(&self) -> [Slot; 3] {
        let p = self.pos();
        [p.acting.slot, p.g.defender, p.g.thrower]
    }

    /// The answers to a re-roll offer: decline, the plain accept and every named source.
    fn rerolls(&mut self) {
        use crate::reroll::named;
        self.try_kind(act::DECLINE_RE_ROLL, 0, 0);
        self.try_kind(act::USE_RE_ROLL, 0, 0);
        for n in [named::TEAM_RE_ROLL, named::DRIVE_BONUS, named::TEAM_MASCOT, named::PRO_ALONE, named::COMPOSED | named::PRO | named::PART_TEAM] {
            self.try_kind(act::USE_RE_ROLL, n as i16, 0);
        }
        // The skill sources of the players the step can be about.
        let mut seen = SkillSet([0; 4]);
        for slot in self.about() {
            if slot == NO_SLOT || slot as usize >= SLOTS {
                continue;
            }
            for &s in SkillId::ALL.iter() {
                let p = &self.pos().players[slot as usize];
                if p.has_skill(s) && !seen.has(s) {
                    seen.insert(s);
                    self.try_kind(act::USE_RE_ROLL, named::skill(s) as i16, 0);
                }
            }
        }
    }

    /// The answers to a skill-use question: no and yes, for every skill of the players it can
    /// be about.
    fn skill_uses(&mut self) {
        let mut seen = SkillSet([0; 4]);
        for slot in self.about() {
            if slot == NO_SLOT || slot as usize >= SLOTS {
                continue;
            }
            for &s in SkillId::ALL.iter() {
                if self.pos().players[slot as usize].has_skill(s) && !seen.has(s) {
                    seen.insert(s);
                    self.try_kind(act::USE_SKILL, 0, s as i16);
                    self.try_kind(act::USE_SKILL, 1, s as i16);
                }
            }
        }
    }

    /// The skill-use answers for every skill any player on the pitch has (for the prompts
    /// about a player [`Lister::about`] does not name: the thrown player, the ball's).
    fn skill_uses_all(&mut self) {
        let mut seen = SkillSet([0; 4]);
        for slot in 0..SLOTS as u8 {
            if !on_pitch(self.pos(), slot) {
                continue;
            }
            for &s in SkillId::ALL.iter() {
                if self.pos().players[slot as usize].has_skill(s) && !seen.has(s) {
                    seen.insert(s);
                    self.try_kind(act::USE_SKILL, 0, s as i16);
                    self.try_kind(act::USE_SKILL, 1, s as i16);
                }
            }
        }
    }

    /// A yes/no answer of `kind` (`a` 0 or 1).
    fn yes_no(&mut self, kind: u8) {
        self.try_kind(kind, 0, 0);
        self.try_kind(kind, 1, 0);
    }

    /// `kind` naming each player on the pitch (`a`).
    fn players(&mut self, kind: u8) {
        for slot in 0..SLOTS as u8 {
            if on_pitch(self.pos(), slot) {
                self.try_kind(kind, slot as i16, 0);
            }
        }
    }

    /// `kind` naming each pitch square (`a`, packed).
    fn squares(&mut self, kind: u8) {
        for i in 0..SQUARES {
            self.try_kind(kind, Coord::from_index(i).pack(), 0);
        }
    }

    /// `kind` naming each pitch square within `r` steps of `c`.
    fn squares_near(&mut self, kind: u8, c: Coord, r: i8) {
        if !c.is_on_pitch() {
            return;
        }
        for dx in -r..=r {
            for dy in -r..=r {
                let t = c.add(dx, dy);
                if t.is_on_pitch() && t != c {
                    self.try_kind(kind, t.pack(), 0);
                }
            }
        }
    }

    /// The move codes of the acting player (`kind` MOVE or BLITZ_MOVE). The first steps the
    /// step takes are found first: at StepInitMoving in a regular turn the move squares it
    /// computes (`moves::update_move_squares`; a rooted or held player has none), elsewhere
    /// (`check`, a declared player at StepInitSelecting) one trial of each one-square path.
    /// The search then starts with those steps only.
    fn moves(&mut self, kind: u8, check: bool) {
        let slot = self.pos().acting.slot;
        if slot == NO_SLOT || !on_pitch(self.pos(), slot) {
            return;
        }
        let pos = self.ctx.pos;
        let from = pos.board.coord(slot);
        let regular = matches!(pos.g.turn_mode, crate::enums::TurnMode::Regular | crate::enums::TurnMode::Blitz);
        let mut ok = [true; 8];
        let mut squares = pos;
        if regular && !check && crate::moves::update_move_squares(&mut squares, false).is_ok() {
            for (d, (dx, dy)) in routes::DIRS.into_iter().enumerate() {
                let t = from.add(dx, dy);
                ok[d] = squares.move_squares.as_slice().iter().any(|m| m.c == t);
            }
        } else if check {
            for (d, (dx, dy)) in routes::DIRS.into_iter().enumerate() {
                let t = from.add(dx, dy);
                if !t.is_on_pitch() || pos.board.player_at(t) != NO_SLOT {
                    ok[d] = false;
                    continue;
                }
                let mut a = Action::new(kind, 0, 0);
                a.path = crate::geom::Path::from_slice(&[t]).unwrap_or(crate::geom::Path::EMPTY);
                self.buf.trials += 1;
                let tr = trial(self.m, self.ctx, a, self.s);
                if tr == Trial::Unported {
                    self.buf.unported += 1;
                }
                ok[d] = tr == Trial::Accepted;
            }
        }
        if !ok.contains(&true) {
            return;
        }
        self.buf.routes.search_with(&pos, ok);
        let first = self.buf.n;
        for sq in 0..SQUARES {
            let mut at = self.buf.routes.first(sq);
            while let Some(i) = at {
                let (steps, next) = self.buf.routes.cell(i);
                if !self.buf.push(slot_form(kind, slot as u32, sq as u32, steps as u32)) {
                    self.overflow = true;
                    return;
                }
                at = next;
            }
        }
        // Outside a regular or blitz turn (a pass-block move, a kick-off return) the steps cap
        // the move further than the search: every route is tried.
        if !regular {
            let mut kept = first;
            for i in first..self.buf.n {
                let c = self.buf.codes[i];
                let a = decode(c, self.buf);
                self.buf.trials += 1;
                match trial(self.m, self.ctx, a, self.s) {
                    Trial::Accepted => {
                        self.buf.codes[kept] = c;
                        kept += 1;
                    }
                    Trial::Unported => self.buf.unported += 1,
                    Trial::Refused => {}
                }
            }
            self.buf.n = kept;
        }
    }

    /// The declarations of every player of the active team.
    fn activations(&mut self) {
        let pos = self.ctx.pos;
        for slot in 0..SLOTS as u8 {
            if !pos.is_active_team(slot) || !on_pitch(&pos, slot) || !pos.board.state(slot).is_some_and(|s| s.is_active()) {
                continue;
            }
            for &a in DECLARABLE {
                if !crate::limits::allows(&pos, slot, Some(a)) {
                    continue;
                }
                let bare = self.try_kind(act::ACTIVATE, slot as i16, a as i16);
                // A declaration the fast core takes only with its target (the composite
                // command; the bare declaration reaches the unported target selection): one
                // code per target player.
                let carrier = pos.g.ball == pos.board.coord(slot);
                let plausible = match a {
                    PlayerAction::Pass | PlayerAction::HailMaryPass | PlayerAction::HandOver | PlayerAction::PassMove | PlayerAction::HandOverMove => carrier,
                    PlayerAction::Foul => true,
                    PlayerAction::ThrowTeamMate => pos.players[slot as usize].has_skill(SkillId::ThrowTeamMate),
                    PlayerAction::KickTeamMate => pos.players[slot as usize].has_skill(SkillId::KickTeamMate),
                    PlayerAction::Gaze => pos.players[slot as usize].has_skill(SkillId::HypnoticGaze),
                    _ => bare == Trial::Unported,
                };
                if bare != Trial::Accepted && plausible {
                    if let Some(team_mates) = target_side(a) {
                        let fired = if matches!(a, PlayerAction::PassMove | PlayerAction::HandOverMove) { act::FIRED } else { 0 };
                        let declared = match a {
                            PlayerAction::PassMove => PlayerAction::Pass,
                            PlayerAction::HandOverMove => PlayerAction::HandOver,
                            _ => a,
                        };
                        for t in 0..SLOTS as u8 {
                            // A foul's target is down (a standing one is turned away).
                            let standing = pos.board.state(t).is_some_and(|s| s.is_standing());
                            if a == PlayerAction::Foul && standing {
                                continue;
                            }
                            if t != slot && on_pitch(&pos, t) && (is_home_slot(t) == is_home_slot(slot)) == team_mates {
                                self.try_kind(act::ACTIVATE_WITH_TARGET, slot as i16, declared as i16 | (t as i16) << 8 | fired);
                            }
                        }
                    }
                }
            }
            if crate::limits::allows(&pos, slot, Some(PlayerAction::Block)) {
                self.try_kind(act::ACTIVATE_BLOCK, slot as i16, crate::steps::NO_PLAYER);
            }
            if pos.players[slot as usize].has_skill(SkillId::Incorporeal) {
                self.try_kind(act::ACTIVATE_SKILL_MOVE, slot as i16, act::SKILL_MOVE_INCORPOREAL);
            }
            if pos.players[slot as usize].has_skill(SkillId::ShotToNothing) {
                self.try_kind(act::ACTIVATE_SKILL_MOVE, slot as i16, act::SKILL_MOVE_SHOT_TO_NOTHING);
            }
        }
    }
}

/// The declarations [`legal`] tries for a player (ACTIVATE): those the agents' commands name.
const DECLARABLE: &[PlayerAction] = &[
    PlayerAction::Move,
    PlayerAction::Blitz,
    PlayerAction::Pass,
    PlayerAction::HailMaryPass,
    PlayerAction::HandOver,
    PlayerAction::PassMove,
    PlayerAction::HandOverMove,
    PlayerAction::Foul,
    PlayerAction::ThrowTeamMate,
    PlayerAction::KickTeamMate,
    PlayerAction::ThrowBomb,
    PlayerAction::Gaze,
    PlayerAction::Punt,
    PlayerAction::SecureTheBall,
    PlayerAction::ThrowKeg,
    PlayerAction::WisdomOfTheWhiteDwarf,
    PlayerAction::RaidingParty,
    PlayerAction::AutoGazeZoat,
    PlayerAction::BalefulHex,
    PlayerAction::ThenIStartedBlastin,
    PlayerAction::Treacherous,
    PlayerAction::Stab,
    PlayerAction::BreatheFire,
    PlayerAction::Chainsaw,
    PlayerAction::Chomp,
    PlayerAction::ProjectileVomit,
];

/// The declarations that have a composite form with a target player: `Some(true)` when the
/// target is a team-mate, `Some(false)` an opponent.
const fn target_side(a: PlayerAction) -> Option<bool> {
    match a {
        PlayerAction::Pass
        | PlayerAction::HailMaryPass
        | PlayerAction::HandOver
        | PlayerAction::PassMove
        | PlayerAction::HandOverMove
        | PlayerAction::ThrowTeamMate
        | PlayerAction::KickTeamMate => Some(true),
        PlayerAction::Foul
        | PlayerAction::Gaze
        | PlayerAction::ThrowBomb
        | PlayerAction::ThrowKeg
        | PlayerAction::Stab
        | PlayerAction::BreatheFire
        | PlayerAction::Chainsaw
        | PlayerAction::Chomp
        | PlayerAction::ProjectileVomit => Some(false),
        _ => None,
    }
}

#[inline]
fn on_pitch(pos: &Position, slot: Slot) -> bool {
    pos.board.state(slot).is_some() && pos.board.coord(slot).is_on_pitch()
}

/// Every legal action at the decision `m` waits for, in `buf` (`buf.n` codes).
pub fn legal<D: Dice + Clone>(m: &Machine<Action>, ctx: &Ctx<D>, buf: &mut LegalBuf, s: &mut Scratch) -> Status {
    buf.n = 0;
    buf.unported = 0;
    buf.trials = 0;
    let Some(e) = m.current() else { return Status::NoDecision };
    let step = e.step;
    let mut l = Lister { m, ctx, buf, s, overflow: false };
    let acting = ctx.pos.acting.slot;
    let acting_at = if acting != NO_SLOT { ctx.pos.board.coord(acting) } else { Coord::NONE };
    match step {
        StepId::InitSelecting => {
            if acting == NO_SLOT {
                l.activations();
                l.try_kind(act::END_TURN, 0, 0);
            } else {
                // A declared player waits for his path, a block target or the end.
                l.moves(act::MOVE, true);
                l.moves(act::BLITZ_MOVE, true);
                for slot in 0..SLOTS as u8 {
                    if on_pitch(&ctx.pos, slot) && is_home_slot(slot) != is_home_slot(acting) {
                        l.try_kind(act::BLOCK, slot as i16, 0);
                    }
                }
                l.players(act::SELECT_PLAYER);
                l.try_kind(act::SELECT_NONE, 0, 0);
                l.try_kind(act::DECLARE_JUMP, 0, 0);
                l.ends();
                l.skill_uses();
                l.activations();
            }
        }
        StepId::InitMoving => {
            l.moves(act::MOVE, false);
            l.ends();
            l.try_kind(act::DECLARE_JUMP, 0, 0);
            if matches!(ctx.pos.acting.action, Some(PlayerAction::PassMove | PlayerAction::HailMaryPass)) {
                l.squares(act::PASS);
            }
            if ctx.pos.acting.action == Some(PlayerAction::HandOverMove) && acting != NO_SLOT {
                for slot in 0..SLOTS as u8 {
                    if slot != acting && on_pitch(&ctx.pos, slot) && ctx.pos.board.coord(slot).is_adjacent(acting_at) {
                        l.try_kind(act::HAND_OFF, slot as i16, 0);
                    }
                }
            }
            l.skill_uses();
        }
        StepId::BlockRoll => {
            for i in 0..3 {
                l.try_kind(act::BLOCK_CHOICE, i, 0);
                l.try_kind(act::USE_PRO_BLOCK, i, 0);
            }
            l.try_kind(act::USE_BRAWLER, 0, 0);
            l.rerolls();
            l.skill_uses();
        }
        StepId::Pushback => {
            l.squares_near(act::PUSH_TO, acting_at, 3);
            l.skill_uses();
        }
        StepId::Followup => {
            l.yes_no(act::FOLLOWUP);
            l.skill_uses();
        }
        StepId::Kickoff => l.squares(act::KICK_BALL),
        StepId::Touchback => l.players(act::TOUCHBACK),
        StepId::CoinChoice => l.yes_no(act::COIN_CHOICE),
        StepId::ReceiveChoice => l.yes_no(act::RECEIVE_CHOICE),
        StepId::SelectBlitzTarget | StepId::InitBlocking | StepId::InitFouling => {
            l.players(act::BLOCK);
            l.players(act::SELECT_PLAYER);
            l.try_kind(act::SELECT_NONE, 0, 0);
            l.ends();
        }
        StepId::InitPassing => {
            l.squares(act::PASS);
            l.ends();
        }
        StepId::Apothecary => {
            for slot in 0..SLOTS as i16 {
                for b in [0, 1, 1 | 1 << 1, 1 | 2 << 1, 1 | 3 << 1] {
                    l.try_kind(act::USE_APOTHECARY, slot, b);
                }
            }
            l.rerolls();
        }
        StepId::Intercept => {
            l.yes_no(act::INTERCEPT);
            l.players(act::SELECT_PLAYER);
            l.try_kind(act::SELECT_NONE, 0, 0);
            l.rerolls();
        }
        StepId::PickUp => {
            l.yes_no(act::PICK_UP_CHOICE);
            l.rerolls();
        }
        StepId::Trickster => {
            l.squares_near(act::TRICKSTER_MOVE, acting_at, 3);
            l.yes_no(act::PICK_UP_CHOICE);
            l.skill_uses_all();
        }
        StepId::HitAndRun => {
            l.squares_near(act::HIT_AND_RUN, acting_at, 1);
            l.try_kind(act::SELECT_NONE, 0, 0);
        }
        StepId::Swoop => {
            l.squares(act::SWOOP);
            l.skill_uses_all();
            l.rerolls();
        }
        StepId::PlaceBall => {
            l.squares(act::PLACE_BALL_SQUARE);
            l.skill_uses_all();
        }
        StepId::RaidingParty => {
            l.squares(act::RAIDING_PARTY_TARGET);
            l.try_kind(act::SELECT_NONE, 0, 0);
        }
        StepId::InitPunt => {
            l.squares(act::PUNT);
            l.yes_no(act::PUNT_TO_CROWD);
        }
        StepId::BloodLust => {
            for v in 0..4 {
                l.try_kind(act::BLOODLUST_ACTION, v, 0);
            }
            l.rerolls();
        }
        StepId::AnimalSavagery => {
            l.players(act::SAVAGERY_TARGET);
            l.skill_uses();
            l.rerolls();
        }
        // The purchases (an iterator in the design, L10), the setup placements (L11), the
        // answers that name a list of players, the team-mate throw squares, the keyword and
        // position choices: not enumerated.
        StepId::Setup => {
            // Direct: every player of the setting-up team in the reserve or on the pitch, to
            // every free square of the team's half (the command's square is in the home
            // team's frame, `setup_player`). The formation is checked at the confirm.
            let home = ctx.pos.g.home_playing;
            for slot in 0..SLOTS as u8 {
                if is_home_slot(slot) != home {
                    continue;
                }
                let Some(st) = ctx.pos.board.state(slot) else { continue };
                if !(st.base() == crate::pstate::RESERVE || ctx.pos.board.coord(slot).is_on_pitch()) {
                    continue;
                }
                for x in 0..13i8 {
                    for y in 0..15i8 {
                        let c = Coord::new(x, y);
                        let mapped = if home { c } else { c.transform() };
                        if ctx.pos.board.player_at(mapped) != NO_SLOT {
                            continue;
                        }
                        if !l.buf.push(slot_form(act::PLACE_PLAYER, slot as u32, c.index() as u32, 0)) {
                            l.overflow = true;
                        }
                    }
                }
            }
            l.try_kind(act::CONFIRM_SETUP, 0, 0);
        }
        StepId::Mvp => {
            // The single-player nominations (a list of several players is not enumerated).
            for slot in 0..SLOTS as u8 {
                if ctx.pos.board.state(slot).is_some() {
                    let mut a = Action::new(act::MVP_NOMINATION, 0, 0);
                    a.path = crate::steps::pick_me_up::selection(&[slot]).unwrap_or(crate::geom::Path::EMPTY);
                    l.try_(a);
                }
            }
        }
        StepId::Bribes => {
            // The argue / bribe answers naming nobody or one player (`slot + 1`).
            for kind in [act::ARGUE_THE_CALL, act::USE_BRIBE] {
                l.try_kind(kind, 0, 0);
                for slot in 0..SLOTS as i16 {
                    if ctx.pos.board.state(slot as u8).is_some() {
                        l.try_kind(kind, slot + 1, 0);
                    }
                }
            }
        }
        StepId::BuyInducements
        | StepId::PickMeUp
        | StepId::InitThrowTeamMate
        | StepId::ApplyKickoffResult
        | StepId::EndTurn
        | StepId::Shadowing
        | StepId::Tentacles
        | StepId::GettingEven
        | StepId::WisdomOfTheWhiteDwarf => return Status::Unsupported(step),
        // The re-roll and skill-use prompts and every other waiting step: the answers their
        // commands read.
        _ => {
            l.rerolls();
            l.skill_uses();
            l.players(act::SELECT_PLAYER);
            l.try_kind(act::SELECT_NONE, 0, 0);
            l.ends();
        }
    }
    if l.overflow {
        Status::Overflow
    } else {
        Status::Listed
    }
}

/// `bb2025 AgilityMechanic.minimumRollDodge` as the route search computes it
/// (`mde::find_routes`: the tackle zones on `to` unless the player ignores them when dodging,
/// Prehensile Tail markers on `from`, Two Heads, Titchy; no Diving Tackle and no Break Tackle,
/// which the search does not foresee).
pub(crate) fn route_dodge_minimum(pos: &Position, from: Coord, to: Coord) -> i32 {
    let slot = pos.acting.slot;
    let p = &pos.players[slot as usize];
    let opp_home = !is_home_slot(slot);
    let mut sum: i32 = 0;
    if !p.has_prop(prop::IGNORE_TACKLEZONES_WHEN_DODGING) {
        sum += opponents_next_to(pos, opp_home, to, |s| !pos.players[s as usize].has_prop(prop::HAS_NO_TACKLEZONE_FOR_DODGING));
    }
    if opponents_next_to(pos, opp_home, from, |s| pos.players[s as usize].has_prop(prop::MAKES_DODGING_HARDER)) > 0 {
        sum += 1;
    }
    let every_turn = |s: SkillId| SkillSet(SKILLS_USABLE_EVERY_TURN).has(s);
    for s in [SkillId::TwoHeads, SkillId::Titchy] {
        if p.has_skill(s) && every_turn(s) {
            sum -= 1;
        }
    }
    // Break Tackle: an optional modifier on the newest revision (OPTIONAL_DODGE_MODIFIERS, the
    // coach selects it at the dodge); the search, like the policy's, does not select it.
    (p.stats[stat::AG] as i32 + sum).max(2)
}

/// Players of the home (or away) team with tackle zones next to `c` for which `want` holds.
fn opponents_next_to(pos: &Position, home_team: bool, c: Coord, want: impl Fn(Slot) -> bool) -> i32 {
    let mut n = 0;
    for t in c.neighbours() {
        if !t.is_on_pitch() {
            continue;
        }
        let s = pos.board.player_at(t);
        if s != NO_SLOT && is_home_slot(s) == home_team && pos.board.state(s).is_some_and(|st| st.has_tacklezones()) && want(s) {
            n += 1;
        }
    }
    n
}

/// Whether a player of the home (or away) team with a tackle zone stands next to `c`.
pub(crate) fn marked(pos: &Position, home_team: bool, c: Coord) -> bool {
    opponents_next_to(pos, home_team, c, |_| true) > 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_round_trip() {
        let cases = [
            Action::new(act::ACTIVATE, 3, PlayerAction::Blitz as i16),
            Action::new(act::ACTIVATE_BLOCK, 40, crate::steps::NO_PLAYER),
            Action::new(act::ACTIVATE_BLOCK, 40, 7),
            Action::new(act::ACTIVATE_WITH_TARGET, 2, PlayerAction::Pass as i16 | 9 << 8 | act::FIRED),
            Action::new(act::PUSH_TO, Coord::new(25, 14).pack(), 0),
            Action::new(act::PLACE_PLAYER, 63, Coord::new(0, 0).pack()),
            Action::new(act::USE_RE_ROLL, crate::reroll::named::NO_SOURCE as i16, 0),
            Action::new(act::USE_SKILL, 1, SkillId::Dodge as i16),
            Action::new(act::END_TURN, 0, 0),
            Action::new(act::USE_APOTHECARY, 33, 1 | 2 << 1),
        ];
        let buf = LegalBuf::new();
        for a in cases {
            let c = encode(&a).expect("encodable");
            assert_eq!(decode(c, &buf), a, "{a:?}");
            assert_eq!(kind_of(c), a.kind);
        }
        assert_eq!(encode(&Action::new(act::MOVE, 0, 0)), None);
        let mut mvp = Action::new(act::MVP_NOMINATION, 0, 0);
        mvp.path = crate::steps::pick_me_up::selection(&[45]).unwrap();
        assert_eq!(decode(encode(&mvp).unwrap(), &buf), mvp);
    }

    /// No allocation outside the tests: the sources of the module name no heap type.
    #[test]
    fn the_lists_do_not_allocate() {
        for (name, text) in [("legal.rs", include_str!("legal.rs")), ("legal/routes.rs", include_str!("legal/routes.rs"))] {
            let body = text.split("#[cfg(test)]").next().unwrap();
            for (i, line) in body.lines().enumerate() {
                let code = line.split("//").next().unwrap();
                for bad in ["String", "Vec", "Box", "HashMap", "BTreeMap", "format!", "to_string", "collect"] {
                    assert!(!code.contains(bad), "{name}:{}: {bad} in {line}", i + 1);
                }
            }
        }
    }

    /// The list at a fresh selection of a blank-ish position: END_TURN and the declarations
    /// the step takes, every code sound.
    #[test]
    fn a_selection_lists_its_declarations_and_end_turn() {
        use crate::dice::SeededDice;
        use crate::props::PropSet;
        use crate::pstate::{PState, BIT_ACTIVE, STANDING};
        use crate::stack::{Entry, Stack};
        let mut pos = Position::blank();
        pos.board.set_coord(0, Coord::new(10, 7));
        pos.board.set_state(0, PState(STANDING | BIT_ACTIVE));
        pos.players[0] = crate::state::PlayerData::new([6, 3, 3, 4, 9], SkillSet([0; 4]), PropSet::EMPTY);
        pos.acting.slot = NO_SLOT;
        let ctx = Ctx { pos, dice: SeededDice::new(1), path: crate::geom::Path::EMPTY };
        let m: Machine<Action> = Machine::at_decision(Stack::new(), Entry::new(StepId::InitSelecting));
        let mut buf = Box::new(LegalBuf::new());
        let mut s = Box::new(Scratch::new());
        let st = legal(&m, &ctx, &mut buf, &mut s);
        assert!(matches!(st, Status::Listed | Status::Unsupported(_)), "{st:?}");
        for &c in buf.as_slice() {
            assert_eq!(trial(&m, &ctx, decode(c, &buf), &mut s), Trial::Accepted);
        }
    }
}
