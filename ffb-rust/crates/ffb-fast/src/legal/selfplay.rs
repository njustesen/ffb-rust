//! The reference loop of a search agent on the legal lists (`docs/fast/SEARCH_API.md`,
//! `docs/fast/LEGAL_ACTIONS.md`): from a [`Game`] at a decision, `legal` → pick a listed code
//! with a seeded generator → `apply_code`, to the end of the game.
//!
//! [`play_random`] plays one game so and says how it ended ([`End`]). With `check` set every
//! apply is also compared with the game before it: a listed code the waiting step turned away
//! (same position, machine, dice calls and path: what [`super::trial`] calls refused) ends
//! the game as [`End::Refused`], which must never happen. Nothing here allocates.
//!
//! The purchase (StepBuyInducements) is a game-start input like the roster, not a listed
//! decision ([`Status::Unsupported`], 12-29): the loop gives the start's purchase list, empty
//! here (`act::BUY_NOTHING`, a valid input), and counts it ([`Played::fallbacks`]).

use super::{kind_of, Code, LegalBuf, Scratch, Status};
use crate::dice::{Dice, SeededDice};
use crate::enums::StepId;
use crate::fastpath::{same_machine, same_position};
use crate::game::{Game, Status as GameStatus, Stop};
use crate::machine::Fx;
use crate::rules::{act, Action};

/// How a played game ended.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum End {
    /// The game is over: the score, home then away.
    Over([i16; 2]),
    /// An applied code reached a rule the fast core does not play at this step.
    Unported(StepId),
    /// The legal list of this step is not enumerated (other than the purchase, answered by
    /// the fallback).
    Unsupported(StepId),
    /// A listed code was turned away by the step (with `check`): a defect of the lists.
    Refused(StepId),
    /// The list held no code.
    Empty(StepId),
    /// The list did not fit in [`super::CAP`].
    Overflow(StepId),
    /// The machine stopped without a decision ([`Stop`]).
    Stopped(Stop),
    /// The decision cap was reached.
    Capped,
}

/// How codes are picked from a list.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pick {
    /// Every listed code alike.
    Uniform,
    /// An action kind first (every kind in the list alike), then a code of that kind. The
    /// uniform pick spends most of a setup moving players (thousands of placements against one
    /// confirm) and seldom ends a turn; this one reaches the end of a game in far fewer
    /// decisions.
    ByKind,
    /// [`Pick::ByKind`], but at a setup (and at a kick-off result that waits for placements)
    /// the confirm / end when listed, else a listed placement that moves the formation towards
    /// a legal one (a reserve to the line of scrimmage while it holds fewer than three, a reserve
    /// to a central square of the half while fewer than eleven stand on the pitch, a player past
    /// eleven back to the reserve). Still only listed codes: the refusal check is the same; a
    /// random formation is reached only after thousands of placements (91 % of the decisions of
    /// lineman games with [`Pick::ByKind`]).
    Guided,
}

/// One played game.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Played {
    pub end: End,
    /// Decisions answered (legal lists made and a code applied).
    pub decisions: u32,
    /// Codes listed over all decisions.
    pub listed: u64,
    /// Purchases given as the start input (the empty purchase list), not listed decisions.
    pub fallbacks: u32,
    /// The last action applied (the refused one for [`End::Refused`]).
    pub last: Action,
    /// Decisions per waiting step kind (`StepId as usize`).
    pub per_step: [u32; STEP_KINDS],
    /// (12-29) Actions applied per action kind (`act`, a `u8`): the self-play's reach.
    pub per_kind: [u32; STEP_KINDS],
}

/// The size of [`Played::per_step`] (`StepId` is a `u8`).
pub const STEP_KINDS: usize = 256;

/// SplitMix64: the loop's generator (the pick and the dice seed of each apply).
#[derive(Clone, Copy, Debug)]
pub struct Rng(pub u64);

impl Rng {
    #[inline]
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// A number below `n` (`n` > 0).
    #[inline]
    pub fn below(&mut self, n: usize) -> usize {
        ((self.next() >> 32) * n as u64 >> 32) as usize
    }
}

/// The guided pick at a setup-like step: `None` when it has no preference (the kind pick
/// decides).
fn guided(codes: &[Code], pos: &crate::state::Position, step: StepId, rng: &mut Rng) -> Option<Code> {
    use crate::board::is_home_slot;
    if !matches!(step, StepId::Setup | StepId::ApplyKickoffResult | StepId::Swarming) {
        return None;
    }
    let confirm = |codes: &[Code]| codes.iter().copied().find(|&c| kind_of(c) == act::CONFIRM_SETUP);
    if step == StepId::ApplyKickoffResult {
        return confirm(codes).or_else(|| codes.iter().copied().find(|&c| kind_of(c) == act::END_TURN));
    }
    let home = pos.g.home_playing;
    let mut on_pitch = 0;
    let mut on_los = 0;
    for s in 0..crate::board::SLOTS as u8 {
        if is_home_slot(s) != home || pos.board.state(s).is_none() {
            continue;
        }
        let at = pos.board.coord(s);
        if at.is_on_pitch() {
            on_pitch += 1;
            let framed = if home { at } else { at.transform() };
            if framed.x == 12 && (4..=10).contains(&framed.y) {
                on_los += 1;
            }
        }
    }
    // The wanted move: (from the reserve?, to which squares). (m37 r21) Which players may move
    // is decided once a pick, per slot (`from`), so that the walk over the thousands of
    // placements reads a bit and the square only.
    let rule = if on_pitch > 11 {
        0
    } else if on_los < 3 {
        1
    } else if on_pitch < 11 {
        2
    } else {
        return confirm(codes);
    };
    let mut from = [false; crate::board::SLOTS];
    for (s, f) in from.iter_mut().enumerate() {
        let at = pos.board.coord(s as u8);
        let from_reserve = !at.is_on_pitch();
        *f = match rule {
            0 => !from_reserve,
            // (The frame of a square on the pitch only: an empty slot has no square.)
            1 => from_reserve || (if home { at } else { at.transform() }).x != 12,
            _ => from_reserve,
        };
    }
    let want = |c: Code| -> bool {
        if kind_of(c) != act::PLACE_PLAYER {
            return false;
        }
        let slot = super::slot_of(c) as usize;
        if slot >= from.len() || !from[slot] {
            return false;
        }
        // (A placement's square is in the home team's frame.)
        let to = super::square_or_reserve_of(super::sq_of(c));
        match rule {
            0 => !to.is_on_pitch(),
            1 => to.x == 12 && (4..=10).contains(&to.y),
            _ => to.is_on_pitch() && to.x < 12 && (4..=10).contains(&to.y),
        }
    };
    // One walk finds the confirm (which wins wherever it stands) and counts the wanted moves.
    let mut n = 0;
    for &c in codes {
        if kind_of(c) == act::CONFIRM_SETUP {
            return Some(c);
        }
        n += want(c) as usize;
    }
    if n == 0 {
        return None;
    }
    let j = rng.below(n);
    codes.iter().copied().filter(|&c| want(c)).nth(j)
}

/// The code [`play_random`] picks at `step` of `pos` from `codes` (not empty): the guided
/// hint when `pick` is [`Pick::Guided`] and it has one, else [`pick_code`].
pub fn pick_at(codes: &[Code], pos: &crate::state::Position, step: StepId, pick: Pick, rng: &mut Rng) -> Code {
    let hint = if pick == Pick::Guided { guided(codes, pos, step, rng) } else { None };
    match hint {
        Some(c) => c,
        None => pick_code(codes, pick, rng),
    }
}

/// A code of `codes` (not empty) by `pick`.
pub fn pick_code(codes: &[Code], pick: Pick, rng: &mut Rng) -> Code {
    match pick {
        Pick::Uniform => codes[rng.below(codes.len())],
        Pick::ByKind | Pick::Guided => {
            // (m37 r21) One walk: the codes of each kind and the kinds in code order of first
            // appearance.
            let mut count = [0u32; 256];
            let mut order = [0u8; 256];
            let mut kinds = 0;
            for &c in codes {
                let k = kind_of(c) as usize;
                if count[k] == 0 {
                    order[kinds] = k as u8;
                    kinds += 1;
                }
                count[k] += 1;
            }
            // The k-th kind in code order of first appearance, then the j-th code of it.
            let kind = order[rng.below(kinds)];
            let n = count[kind as usize] as usize;
            let j = rng.below(n);
            codes.iter().copied().filter(|&c| kind_of(c) == kind).nth(j).unwrap_or(codes[0])
        }
    }
}

/// Plays `g` from its decision to the end: at each decision [`Game::legal`], a code by `pick`
/// with the generator of `seed`, applied on the dice of a seed from the same generator (as
/// [`Game::apply_code`] does). At
/// most `max_decisions`. With `check`, every apply is compared with the game before it (a
/// copy per decision): a listed code the step turns away ends the game as [`End::Refused`].
/// `prev` is the caller's buffer for that copy.
#[allow(clippy::too_many_arguments)]
pub fn play_random(
    g: &mut Game,
    prev: &mut Game,
    buf: &mut LegalBuf,
    s: &mut Scratch,
    fx: &mut Fx,
    seed: u64,
    max_decisions: u32,
    pick: Pick,
    check: bool,
) -> Played {
    let mut rng = Rng(seed);
    let mut out =
        Played {
            end: End::Capped,
            decisions: 0,
            listed: 0,
            fallbacks: 0,
            last: Action::new(0, 0, 0),
            per_step: [0; STEP_KINDS],
            per_kind: [0; STEP_KINDS],
        };
    loop {
        let step = match g.status() {
            GameStatus::Decision(d) => d.step,
            GameStatus::Over { score } => {
                out.end = End::Over(score);
                return out;
            }
            GameStatus::Unported(step) => {
                out.end = End::Unported(step);
                return out;
            }
            GameStatus::Stopped(stop) => {
                out.end = End::Stopped(stop);
                return out;
            }
        };
        if out.decisions >= max_decisions {
            out.end = End::Capped;
            return out;
        }
        let dice_seed = rng.next();
        let action = match g.legal(buf, s) {
            Status::Listed if buf.n == 0 => {
                out.end = End::Empty(step);
                return out;
            }
            Status::Listed => {
                out.listed += buf.n as u64;
                let code = pick_at(buf.as_slice(), g.pos(), step, pick, &mut rng);
                super::decode(code, buf)
            }
            Status::Unsupported(StepId::BuyInducements) => {
                out.fallbacks += 1;
                Action::new(act::BUY_NOTHING, 0, 0)
            }
            Status::Unsupported(st) => {
                out.end = End::Unsupported(st);
                return out;
            }
            Status::Overflow => {
                out.end = End::Overflow(step);
                return out;
            }
            Status::NoDecision => {
                out.end = End::Stopped(Stop::Empty);
                return out;
            }
        };
        out.decisions += 1;
        out.per_step[step as usize] += 1;
        out.per_kind[action.kind as usize] += 1;
        out.last = action;
        *g.dice_mut() = SeededDice::new(dice_seed);
        if check {
            prev.copy_from(g);
        }
        let st = g.apply(action, fx);
        if check && st.is_decision() {
            let (a, b) = (g.ctx(), prev.ctx());
            if same_machine(g.machine(), prev.machine())
                && same_position(&a.pos, &b.pos)
                && a.dice.main_calls() == b.dice.main_calls()
                && a.path == b.path
            {
                out.end = End::Refused(step);
                return out;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_generator_stays_below_its_bound_and_spreads() {
        let mut r = Rng(1);
        let mut seen = [0u32; 7];
        for _ in 0..7000 {
            seen[r.below(7)] += 1;
        }
        assert!(seen.iter().all(|&n| (800..1200).contains(&n)), "{seen:?}");
    }

    /// The by-kind pick gives each kind its share whatever the kind's number of codes.
    #[test]
    fn the_kind_pick_weighs_kinds_alike() {
        let mut codes = [0 as Code; 101];
        for (i, c) in codes.iter_mut().enumerate() {
            *c = if i == 50 { (act::END_TURN as u32) << 24 } else { (act::PLACE_PLAYER as u32) << 24 | i as u32 };
        }
        let mut r = Rng(5);
        let ends = (0..2000).filter(|_| kind_of(pick_code(&codes, Pick::ByKind, &mut r)) == act::END_TURN).count();
        assert!((850..1150).contains(&ends), "{ends}");
        let ends = (0..2000).filter(|_| kind_of(pick_code(&codes, Pick::Uniform, &mut r)) == act::END_TURN).count();
        assert!(ends < 80, "{ends}");
    }
}
