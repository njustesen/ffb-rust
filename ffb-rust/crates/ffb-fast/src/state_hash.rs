//! The transposition hash of a game (`docs/fast/SEARCH_API.md`, spec §4.6 "position hash").
//!
//! A search groups the dice outcomes of a chance node that lead to the same game. Two games
//! lead to the same future when every field a later rule reads is equal; the dice are drawn
//! afresh at every chance node (a search replaces them), so what only remembers the dice is
//! left out. [`state_hash`] is a 64-bit hash of exactly the fields a later rule reads.
//!
//! Rule of the list: a field is hashed unless it is (a) a random stream, (b) derived from hashed
//! fields (a cache kept by the setters), (c) read by no rule (kept for the comparison with the
//! existing engine or for its reports), or (d) fixed for the match (the search tree never mixes
//! matches: keep one table per match). Every skip names its class and its evidence below.
//!
//! | Field | Hash / skip | Why |
//! |---|---|---|
//! | `Ctx::dice` (`SeededDice`: xoshiro state, `calls`, Java stream, `java_calls`) | skip (a) | the random streams |
//! | `Ctx::path` | hash (length, squares in order) | the path of the last MOVE_STACK publish; the move steps read it |
//! | `Machine::current`, waiting | hash (the entry, whether it waits) | the step that runs next |
//! | `Machine::forwarded` | hash (kind, a, b, path) | a command on its way to the next step |
//! | `Machine::bad_gotos` | skip (c) | counts driver errors; no rule reads it |
//! | `Stack` entries (step, label, flags, phase, the six payload words) and the length | hash | every payload word belongs to its step; the flags (re-pushed, self on stack, stale, the step's own bit) are hashed whole |
//! | `Stack` slots above the length | skip (b) | never read (every reader goes through the length) |
//! | `Stack` runs (`seg`, `nseg`) and `mark` | skip (b) | caches of the publish walk and the fast paths, derived from the step kinds |
//! | `Position::target` (status, selected, committed, old state, used skills) | hash | |
//! | `Position::folded_blitz_target` | hash | |
//! | `Position::acting` (slot, action, current move, strength, old state, flags, used skills, Wisdom target) | hash | |
//! | `TurnData` (turn number, the five re-roll counts, the three apothecary counts, leader state, acted set, inducement bits, chefs, bribes, bribes used, argue bonus, bribery left, added cheerleaders and coaches, cheering fans assist, KO recovery bonus, wizard uses, rock uses, Biased Referees, Mortuary Assistant and Plague Doctor regeneration uses left) | hash | |
//! | `TurnData::flags` but `TURN_STARTED` | hash | |
//! | `TurnData::flags` bit `TURN_STARTED` | skip (c) | only written (`set_flag(TURN_STARTED, ..)`), never read; the engine's state string prints it |
//! | `TurnData::blitzing` | skip (c) | "no rule reads it; carried so the two engines can be compared" (`state.rs`); only written |
//! | `Board` per slot: coordinate, state (with whether there is one) | hash | |
//! | `Board::arrival` of a slot that shares its square (pitch square with more than one player, a box square two hold, or any other off-pitch square) | hash (its rank: how many on the square arrived before it) | `player_at` breaks the tie by the stamp; only the order matters |
//! | `Board::arrival` as a number, of every slot alone on its square, `Board::arrival_counter` | skip (b) | a stamp is read only to order players on one square (`player_at`, `scan_top`); a new stamp is always the largest, so a lone player's stamp, the size of a stamp and the counter decide nothing; they count moves, which differ between dice outcomes that end alike |
//! | `Board::id_rank` | skip (d) | fixed for the match; breaks equal stamps only |
//! | `Board::top`, `count`, `tz`, `occ`, `busy` | skip (b) | derived from coordinates, states and stamps by the setters (`Board::check`) |
//! | `Board::chomps` (the pairs in order, so the count) | hash | |
//! | `Position::players`: the position's own part (raise cells, raise slots, tracked grant, Wisdom grant; m37 r18 the key of every slot that reads another form than his own table player, behind a mask word, and the zap entries) | hash | a raise, a grant, a zap, a prayer's temporaries, a hire, a rookie or a removal changes the forms the slots read, never the table |
//! | `Position::players`: which table, by its address (`Players::identity`; 0 in a test build, whose positions own their tables) | hash | a game keeps its table from its start (m37 r18 step 7); tables live for the process, one per content |
//! | `Position::players`: the table's contents (every `PlayerData` field, `star` included), its raise candidates, hire candidates (`players::Hires`) and grants | skip (d) | a table is never written (`players.rs`); a changed table is another table, which its address tells apart |
//! | `Position::used` of a slot that holds a player (a square or a state) | hash (the slots with a skill used) | |
//! | `Position::used` of a slot with neither square nor state | skip (c) | no rule reaches such a slot: rules find players by square, by state, or by a slot another field names, and those slots hold players |
//! | `Position::move_squares` (the squares in order, with dodge and rush minima) | hash | read by `StepInitMoving`, `StepMove` and `StepTrickster` (the first square) |
//! | `Position::pass_block` (states, team, old acting state, old acting player, old defender, old target) | hash | restored when the pass-block window ends |
//! | `Scalars`, every field (status, turn modes, half, sides, defender, thrower, pass square, last defender, timeout / concession flags, stalling, assists, score, penalty scores, weather, ball, options, moles, player limits, swoop distance, team sizes, raised, kicking swarmers, swarming teams, leaders, fan factor, cheerleaders, coaches, team re-rolls and apothecaries, extra re-rolls / apothecaries / plague doctors, the unheld marks, MVP fields, chainsaw turnover, friends with the ref, fan interaction, Fouling Frenzy, Under Scrutiny, zapped, secret weapons, Masters of Undeath, trap doors, the pass state, the bomb state, shadowers and their counts, the named re-roll, the modified injury contexts, the overlay, the pregame fields with their flags (`pg::PRAYER_ROLL_8`, the Riotous Rookies marks) and the inducement costs `Pregame::costs`) | hash | fixed-for-the-game fields are hashed too (cheap, and some are rewritten by the pregame steps) |
//!
//! Counts: 1 class-(a) field (the dice), 4 class-(b) groups, 4 class-(c) fields, 2 class-(d)
//! groups skipped; every other field hashed (see `SEARCH_API.md` for the counts by struct).
//!
//! The hash may tell apart games that are the same (never the reverse, short of a 64-bit
//! collision): equal stamps on a shared square, a stale step's payload, the fixed-for-the-game
//! fields. A search then keeps two nodes for one game, which costs work, not correctness.
//!
//! The hash reads each field through its own type (no byte view, no `unsafe`), so padding and
//! unused array slots never enter it. It is a four-lane multiply-rotate accumulator over 64-bit
//! words, the lanes folded by the SplitMix64 finalizer: a change of one word always changes the
//! hash (each step and the fold are bijective in each input word).

use crate::board::{Slot, NO_SLOT, SLOTS};
use crate::geom::{Coord, Path, FIELD_HEIGHT, FIELD_WIDTH};
use crate::machine::Machine;
use crate::players::Grant;
use crate::pstate::PState;
use crate::rules::Action;
use crate::stack::Entry;
use crate::state::{td, Acting, Position, SkillSet, TargetSel, TurnData};

const K: u64 = 0x9E37_79B9_7F4A_7C15;

/// SplitMix64's finalizer.
#[inline]
pub const fn mix64(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Four lanes; word `i` goes to lane `i % 4` (the lanes rotate), so four multiplications are in
/// flight at once.
struct H {
    a: u64,
    b: u64,
    c: u64,
    d: u64,
}

impl H {
    #[inline(always)]
    fn new() -> H {
        H { a: 0x243F_6A88_85A3_08D3, b: 0x1319_8A2E_0370_7344, c: 0xA409_3822_299F_31D0, d: 0x082E_FA98_EC4E_6C89 }
    }

    #[inline(always)]
    fn w(&mut self, v: u64) {
        let n = (self.a ^ v).wrapping_mul(K).rotate_left(29);
        self.a = self.b;
        self.b = self.c;
        self.c = self.d;
        self.d = n;
    }

    #[inline(always)]
    fn finish(self) -> u64 {
        mix64(self.a ^ mix64(self.b ^ mix64(self.c ^ mix64(self.d))))
    }
}

#[inline(always)]
fn coord(c: Coord) -> u64 {
    c.x as u8 as u64 | (c.y as u8 as u64) << 8
}

/// 33 bits: presence, then the word.
#[inline(always)]
fn ostate(o: Option<PState>) -> u64 {
    match o {
        None => 0,
        Some(p) => 1 << 32 | p.0 as u64,
    }
}

#[inline(always)]
fn obyte<T: Copy>(o: Option<T>, f: impl Fn(T) -> u8) -> u64 {
    match o {
        None => 0,
        Some(v) => f(v) as u64 + 1,
    }
}

#[inline(always)]
fn grant(g: Option<Grant>) -> u64 {
    match g {
        None => 0,
        Some(g) => 1 | (g.slot as u64) << 1 | (g.skill as u8 as u64) << 8,
    }
}

#[inline(always)]
fn skills(h: &mut H, s: &SkillSet) {
    h.w(s.0[0]);
    h.w(s.0[1]);
    h.w(s.0[2]);
    h.w(s.0[3]);
}

#[inline(always)]
fn path(h: &mut H, p: &Path) {
    let sq = p.as_slice();
    let mut word = sq.len() as u64;
    let mut k = 1;
    for c in sq {
        word |= coord(*c) << (16 * k);
        k += 1;
        if k == 4 {
            h.w(word);
            word = 0;
            k = 0;
        }
    }
    h.w(word);
}

#[inline(always)]
fn entry(h: &mut H, e: &Entry) {
    let p = |i: usize| e.p[i] as u16 as u64;
    h.w(e.step as u8 as u64 | (e.label as u8 as u64) << 8 | (e.flags as u64) << 16 | (e.phase as u64) << 24 | p(0) << 32 | p(1) << 48);
    h.w(p(2) | p(3) << 16 | p(4) << 32 | p(5) << 48);
}

#[inline(always)]
fn action(h: &mut H, a: &Action) {
    h.w(a.kind as u64 | (a.a as u16 as u64) << 8 | (a.b as u16 as u64) << 24);
    path(h, &a.path);
}

#[inline(always)]
fn acting(h: &mut H, a: &Acting, folded: Slot) {
    h.w(a.slot as u64 | obyte(a.action, |x| x as u8) << 8 | (a.wisdom_target as u64) << 16 | (folded as u64) << 24 | (a.flags as u64) << 32);
    h.w(ostate(a.old_state) | (a.current_move as u16 as u64) << 40);
    h.w(a.strength as u16 as u64);
    skills(h, &a.used_skills);
}

#[inline(always)]
fn target(h: &mut H, t: &Option<TargetSel>) {
    match t {
        None => h.w(0),
        Some(t) => {
            h.w(ostate(t.old_state) | (t.status as u64) << 33 | (t.selected as u64) << 41 | (t.committed as u64) << 49 | 1 << 50);
            skills(h, &t.used_skills);
        }
    }
}

#[inline(always)]
fn turn(h: &mut H, t: &TurnData) {
    let b = |v: i8| v as u8 as u64;
    h.w(t.turn_nr as u16 as u64
        | b(t.rerolls) << 16
        | b(t.single_use_rerolls) << 24
        | b(t.rerolls_brilliant_coaching_one_drive) << 32
        | b(t.reroll_show_star_one_drive) << 40
        | b(t.rerolls_pump_up_the_crowd_one_drive) << 48
        | b(t.apothecaries) << 56);
    h.w(b(t.wandering_apothecaries)
        | b(t.plague_doctors) << 8
        | (t.leader_state as u8 as u64) << 16
        | (t.inducements as u64) << 24
        | ((t.flags & !td::TURN_STARTED) as u64) << 32
        | b(t.chefs) << 48
        | b(t.bribes) << 56);
    h.w(t.acted as u64 | b(t.bribes_used) << 32 | b(t.argue_bonus) << 40 | b(t.bribery_left) << 48 | b(t.add_cheerleaders) << 56);
    h.w(b(t.add_coaches)
        | b(t.cheering_fans_block_assist) << 8
        | b(t.ko_recovery_bonus) << 16
        | b(t.wizards) << 24
        | b(t.rocks) << 32
        | b(t.biased_refs) << 40
        | b(t.mortuary_left) << 48
        | b(t.plague_regen_left) << 56);
    h.w(b(t.pastries_left));
}

#[inline(always)]
fn scalars(h: &mut H, pos: &Position) {
    let g = &pos.g;
    let b = |v: i8| v as u8 as u64;
    let tm = |o: Option<crate::enums::TurnMode>| obyte(o, |x| x as u8);
    let pa = |o: Option<crate::enums::PlayerAction>| obyte(o, |x| x as u8);
    h.w(g.status as u8 as u64
        | (g.turn_mode as u8 as u64) << 8
        | tm(g.last_turn_mode) << 16
        | b(g.half) << 24
        | (g.defender as u64) << 32
        | (g.thrower as u64) << 40
        | (g.last_defender as u64) << 48
        | (g.interceptor as u64) << 56);
    h.w(pa(g.defender_action)
        | pa(g.thrower_action) << 8
        | (g.weather as u8 as u64) << 16
        | (g.pass_result as u64) << 24
        | (g.original_bombardier as u64) << 32
        | tm(g.pass_old_turn_mode) << 40
        | (g.chainsaw_turnover as u64) << 48
        | b(g.kicking_swarmers) << 56);
    let flags = [
        g.turn_mode_null,
        g.home_playing,
        g.home_first_offense,
        g.setup_offense,
        g.timeout_enforced,
        g.concession_possible,
        g.conceded_legally,
        g.stalling,
        g.ball_moving,
        g.ball_in_play,
        g.out_of_bounds,
        g.moles[0],
        g.moles[1],
        g.raised[0],
        g.raised[1],
        g.swarming_team[0],
        g.swarming_team[1],
        g.end_unheld,
        g.drive_end_unheld,
        g.foul_unheld,
        g.friends_with_ref[0],
        g.friends_with_ref[1],
        g.fan_interaction[0],
        g.fan_interaction[1],
        g.argue_unheld,
        g.masters_of_undeath[0],
        g.masters_of_undeath[1],
        g.trap_doors,
        g.pass_skill_used,
        g.interceptor_chosen,
        g.throw_two_bombs.is_some(),
        g.throw_two_bombs == Some(true),
        g.allow_move_after_bomb,
        g.bomb_moving,
        g.fouling_frenzy[0],
        g.fouling_frenzy[1],
        g.under_scrutiny[0],
        g.under_scrutiny[1],
        g.using_blast_it,
    ];
    let mut bits = 0u64;
    let mut i = 0;
    while i < flags.len() {
        bits |= (flags[i] as u64) << i;
        i += 1;
    }
    h.w(bits | (g.named_re_roll as u64) << 48);
    h.w(coord(g.pass_coordinate) | coord(g.ball) << 16 | coord(g.bomb) << 32 | (g.score[0] as u16 as u64) << 48);
    h.w(g.score[1] as u16 as u64
        | b(g.home_additional_assists) << 16
        | b(g.away_additional_assists) << 24
        | b(g.max_players_on_field) << 32
        | b(g.max_players_in_wide_zone) << 40
        | b(g.min_players_on_los) << 48
        | b(g.swoop_distance) << 56);
    // (The penalty scores are -1 to 5: four bits each.)
    h.w(g.options as u64
        | (g.team_players[0] as u64) << 32
        | (g.team_players[1] as u64) << 40
        | b(g.mvp_nominations) << 48
        | (b(g.penalty_score[0]) & 0xf) << 56
        | (b(g.penalty_score[1]) & 0xf) << 60);
    let pair = |x: [u32; 2]| x[0] as u64 | (x[1] as u64) << 32;
    h.w(pair(g.leaders));
    h.w(pair(g.mvp_ineligible));
    h.w(pair(g.zapped));
    h.w(pair(g.secret_weapon_used));
    let bytes8 = |x: [i8; 8]| {
        let mut v = 0u64;
        let mut i = 0;
        while i < 8 {
            v |= (x[i] as u8 as u64) << (8 * i);
            i += 1;
        }
        v
    };
    h.w(bytes8([
        g.fan_factor[0],
        g.fan_factor[1],
        g.cheerleaders[0],
        g.cheerleaders[1],
        g.assistant_coaches[0],
        g.assistant_coaches[1],
        g.team_rerolls[0],
        g.team_rerolls[1],
    ]));
    h.w(bytes8([
        g.team_apothecaries[0],
        g.team_apothecaries[1],
        g.extra_rerolls[0],
        g.extra_rerolls[1],
        g.extra_apothecaries[0],
        g.extra_apothecaries[1],
        g.extra_plague_doctors[0],
        g.extra_plague_doctors[1],
    ]));
    let s = &g.shadowers;
    let n = &g.shadow_counts;
    h.w(s[0] as u64
        | (s[1] as u64) << 8
        | (s[2] as u64) << 16
        | (s[3] as u64) << 24
        | (n[0] as u64) << 32
        | (n[1] as u64) << 40
        | (n[2] as u64) << 48
        | (n[3] as u64) << 56);
    h.w(g.modified[0] as u32 as u64 | (g.modified[1] as u32 as u64) << 32);
    let ov = g.overlay.entries();
    h.w(ov.len() as u64 | 0xA5 << 8);
    for e in ov {
        h.w(e.slot as u64 | (e.kind as u64) << 8 | (e.value as u64) << 16);
    }
    let p = &g.pregame;
    let ipair = |x: [i32; 2]| x[0] as u32 as u64 | (x[1] as u32 as u64) << 32;
    h.w(ipair(p.team_value));
    h.w(ipair(p.treasury));
    h.w(ipair(p.petty_cash_from_tv_diff));
    h.w(ipair(p.min_inducement_cost));
    h.w(ipair([p.free_cash, p.prayers_cost]));
    h.w(p.flags as u64);
    // The costs of the inducement types, four to a word.
    for team in &p.costs {
        let mut i = 0;
        while i < team.len() {
            let mut word = 0u64;
            let mut k = 0;
            while k < 4 && i + k < team.len() {
                word |= (team[i + k] as u64) << (16 * k);
                k += 1;
            }
            h.w(word);
            i += 4;
        }
    }
}

/// The box column of an off-pitch square and its row, when it is one a row bit can stand for.
#[inline(always)]
fn box_cell(c: Coord) -> Option<(usize, u32)> {
    let col = match c.x {
        -7..=-1 => (c.x + 7) as usize,
        30..=36 => (c.x - 30 + 7) as usize,
        _ => return None,
    };
    if c.y >= 0 && c.y < 64 {
        Some((col, c.y as u32))
    } else {
        None
    }
}

#[inline(always)]
fn board(h: &mut H, pos: &Position) {
    let b = &pos.board;
    // One branch-free pass: the slots with a square, and of them those off the pitch. Then
    // only the slots that are set are visited, in slot order.
    let mut placed = 0u64;
    let mut off = 0u64;
    // Eight slots at a time with constant shifts (the inner loop unrolls).
    let mut k = 0;
    while k < SLOTS / 8 {
        let (mut pm, mut om) = (0u64, 0u64);
        let mut j = 0;
        while j < 8 {
            // `Coord::is_some` and `!Coord::is_on_pitch` without branches.
            let c = b.coord((k * 8 + j) as Slot);
            let on = (c.x >= 0) & (c.x < FIELD_WIDTH) & (c.y >= 0) & (c.y < FIELD_HEIGHT);
            pm |= ((c.x != i8::MIN) as u64) << j;
            om |= ((!on) as u64) << j;
            j += 1;
        }
        placed |= pm << (8 * k);
        off |= om << (8 * k);
        k += 1;
    }
    off &= placed;
    // Which box squares two slots hold.
    let mut seen = [0u64; 14];
    let mut dup = [0u64; 14];
    let mut m = off;
    while m != 0 {
        let slot = m.trailing_zeros() as Slot;
        m &= m - 1;
        if let Some((col, row)) = box_cell(b.coord(slot)) {
            dup[col] |= seen[col] & 1 << row;
            seen[col] |= 1 << row;
        }
    }
    let mut m = placed | b.state_slots();
    while m != 0 {
        let slot = m.trailing_zeros() as Slot;
        m &= m - 1;
        let c = b.coord(slot);
        let st = b.state(slot);
        h.w(coord(c) | ostate(st) << 16 | (slot as u64) << 56);
        // The player's used skills (`Position::used`), when he used any.
        let u = &pos.used[slot as usize];
        if (u.0[0] | u.0[1]) != 0 {
            h.w(slot as u64 | 0x3C << 8);
            h.w(u.0[0]);
            h.w(u.0[1]);
        }
        let shared = if c.is_none() {
            false
        } else if (off >> slot) & 1 == 0 {
            b.count_at(c) > 1
        } else {
            match box_cell(c) {
                Some((col, row)) => dup[col] >> row & 1 == 1,
                None => true,
            }
        };
        if shared {
            // The slot's place among the players on its square: how many arrived before it
            // (equal stamps tie; the match's fixed `id_rank` orders a tie the same way in every
            // game of the match).
            let own = b.arrival(slot);
            let mut rank = 0u64;
            let mut o = 0;
            while o < SLOTS {
                if b.coord(o as Slot) == c && b.arrival(o as Slot) < own {
                    rank += 1;
                }
                o += 1;
            }
            h.w(rank | (slot as u64) << 32 | 0x5A << 40);
        }
    }
    let ch = b.chomps();
    let mut word = ch.len() as u64;
    let mut k = 1;
    for p in ch {
        word |= (*p as u64) << (16 * k);
        k += 1;
        if k == 4 {
            h.w(word);
            word = 0;
            k = 0;
        }
    }
    h.w(word);
}

/// Every slot reading his own table player (form `s` at slot `s`).
const OWN_FORMS: [u16; crate::board::SLOTS] = {
    let mut f = [0u16; crate::board::SLOTS];
    let mut s = 0;
    while s < crate::board::SLOTS {
        f[s] = s as u16;
        s += 1;
    }
    f
};

#[inline(always)]
fn players(h: &mut H, pos: &Position) {
    let p = &pos.players;
    let (cell, rslot, form, zq, zf) = p.canon();
    // (m37 r18 step 7) With the raise slots (a hire or a rookie moves them).
    h.w(cell[0] as u64 | (cell[1] as u64) << 8 | grant(p.grant()) << 16 | grant(p.wisdom()) << 32 | (rslot[0] as u64) << 48 | (rslot[1] as u64) << 56);
    // Which table (its address; 0 in a test build): a game keeps its table from its start.
    h.w(p.identity());
    // (m37 r18 step 3b) The form per slot and the zap entries (`Players::canon`, never an
    // address): one word while every slot reads his own player and no entry is held. (Step 4)
    // A form with a grant is a variant form: the grants are in the first word, the forms tell
    // the rest. (Step 5) Each slot's key (`Players::key`: base form, grant code, temporaries),
    // never the index of a form the pre-game appended (its place depends on the order other
    // games appended in). (Step 7) The slots that read another form than their own table
    // player's (a slot reads form `s` exactly when its key is `s`) as a mask word, then only
    // their keys, two to a word; the zap entries only when one is held.
    // (Step 8) The one-word case by a compare with the identity forms (a block compare, cheaper
    // than building the mask a slot at a time); the mask only when a slot differs.
    if zq[0] == crate::board::NO_SLOT && *form == OWN_FORMS {
        h.w(0xF0_F0);
    } else {
        let mut mask = 0u64;
        for (s, f) in form.iter().enumerate() {
            mask |= ((*f as usize != s) as u64) << s;
        }
        h.w(mask ^ 0x5A5A_0000_0000_0001);
        let mut m = mask;
        while m != 0 {
            let a = m.trailing_zeros() as usize;
            m &= m - 1;
            let mut word = p.key(a) as u64;
            if m != 0 {
                let b = m.trailing_zeros() as usize;
                m &= m - 1;
                word |= (p.key(b) as u64) << 32;
            }
            h.w(word);
        }
        if zq[0] != crate::board::NO_SLOT {
            h.w(u64::from_le_bytes(*zq));
            h.w(zf[0] as u64 | (zf[1] as u64) << 16 | (zf[2] as u64) << 32 | (zf[3] as u64) << 48);
            h.w(zf[4] as u64 | (zf[5] as u64) << 16 | (zf[6] as u64) << 32 | (zf[7] as u64) << 48);
        }
    }
    // (`Position::used`: per player, with his slot in `board`.)
}

#[inline(always)]
fn move_squares(h: &mut H, pos: &Position) {
    let sq = pos.move_squares.as_slice();
    h.w(sq.len() as u64 | 0xC3 << 8);
    let mut word = 0u64;
    let mut k = 0;
    for m in sq {
        word |= (coord(m.c) | (m.dodge as u64) << 16 | (m.gfi as u64) << 24) << (32 * k);
        k += 1;
        if k == 2 {
            h.w(word);
            word = 0;
            k = 0;
        }
    }
    if k != 0 {
        h.w(word);
    }
}

#[inline(always)]
fn pass_block(h: &mut H, pos: &Position) {
    let pb = &pos.pass_block;
    let mut any = 0i16;
    for s in &pb.states {
        any |= *s;
    }
    h.w(pb.home as u64 | ostate(pb.old_acting_state) << 1 | (pb.old_defender as u64) << 40 | ((any != 0) as u64) << 48);
    if any != 0 {
        let mut i = 0;
        while i < pb.states.len() {
            let q = |j: usize| pb.states[i + j] as u16 as u64;
            h.w(q(0) | q(1) << 16 | q(2) << 32 | q(3) << 48);
            i += 4;
        }
    }
    match &pb.old_acting {
        None => h.w(0x11),
        Some(a) => acting(h, a, NO_SLOT),
    }
    target(h, &pb.old_target);
}

#[inline(always)]
fn machine(h: &mut H, m: &Machine<Action>) {
    match m.current() {
        None => h.w(0x77),
        Some(e) => {
            h.w(0x78 | (m.is_waiting() as u64) << 8);
            entry(h, e);
        }
    }
    match m.forwarded() {
        None => h.w(0x99),
        Some(a) => {
            h.w(0x9A);
            action(h, a);
        }
    }
    let es = m.stack.entries();
    h.w(es.len() as u64 | 0xE1 << 16);
    for e in es {
        entry(h, e);
    }
}

/// The transposition hash of a game: the position, the step machine and the path of the last
/// MOVE_STACK publish (the field list is the module doc's). Allocation-free; reads every field
/// through its type.
pub fn state_hash(pos: &Position, m: &Machine<Action>, p: &Path) -> u64 {
    let mut h = H::new();
    scalars(&mut h, pos);
    target(&mut h, &pos.target);
    acting(&mut h, &pos.acting, pos.folded_blitz_target);
    turn(&mut h, &pos.turn[0]);
    turn(&mut h, &pos.turn[1]);
    board(&mut h, pos);
    players(&mut h, pos);
    move_squares(&mut h, pos);
    pass_block(&mut h, pos);
    machine(&mut h, m);
    path(&mut h, p);
    h.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enums::{GameStatus, Label, LeaderState, PlayerAction, SkillId, StepId, TurnMode, Weather};
    use crate::pstate::{BIT_ACTIVE, PRONE, STANDING};
    use crate::stack::Stack;
    use crate::state::{MoveSq, OvEntry, TargetSel};
    use std::vec::Vec;

    struct G {
        pos: Position,
        m: Machine<Action>,
        path: Path,
    }

    impl G {
        fn hash(&self) -> u64 {
            state_hash(&self.pos, &self.m, &self.path)
        }
    }

    /// A position with every optional part filled (so that a flip of each field is seen): two
    /// players on the pitch, one in a box, a target selection, a pass-block window, an overlay
    /// entry, move squares, used skills, chomps; a machine with a stack, a waiting step and a
    /// forwarded command; a path.
    fn full() -> G {
        let mut pos = Position::blank();
        pos.board.set_coord(3, Coord::new(10, 7));
        pos.board.set_state(3, PState(STANDING | BIT_ACTIVE));
        pos.board.set_coord(40, Coord::new(11, 7));
        pos.board.set_state(40, PState(STANDING | BIT_ACTIVE));
        pos.board.set_coord(5, Coord::new(crate::geom::RSV_HOME_X, 0));
        pos.board.set_state(5, PState(crate::pstate::RESERVE));
        assert!(pos.board.add_chomp(3, 40));
        pos.target = Some(TargetSel { status: crate::state::ts::SELECTED, selected: 40, committed: false, old_state: None, used_skills: SkillSet::EMPTY });
        pos.acting.slot = 3;
        pos.acting.action = Some(PlayerAction::Blitz);
        pos.move_squares.add(MoveSq { c: Coord::new(9, 7), dodge: 0, gfi: 0 });
        pos.move_squares.add(MoveSq { c: Coord::new(9, 6), dodge: 3, gfi: 2 });
        pos.move_squares.add(MoveSq { c: Coord::new(9, 8), dodge: 0, gfi: 2 });
        pos.used[3].insert(SkillId::Dodge);
        assert!(pos.g.overlay.add(40, crate::state::ov::SNACK, 0));
        pos.pass_block.states[2] = 5;
        pos.pass_block.old_acting = Some(Acting::NONE);
        pos.pass_block.old_target = Some(TargetSel::NEW);
        let mut stack = Stack::new();
        assert!(stack.push(Entry::new(StepId::EndTurn)));
        assert!(stack.push(Entry::labelled(StepId::EndMoving, Label::END_MOVING).with(1, 4)));
        // (A forwarded command: `the_forwarded_command_is_hashed`.)
        let m = Machine::at_decision(stack, Entry::new(StepId::InitSelecting).with(0, 2));
        let path = Path::from_slice(&[Coord::new(9, 7), Coord::new(8, 7)]).unwrap();
        G { pos, m, path }
    }

    #[test]
    fn equal_games_hash_equal_and_the_dice_do_not_count() {
        let a = full();
        let b = full();
        assert_eq!(a.hash(), b.hash());
        // The hash is a function of the fields: a copy hashes the same.
        let c = G { pos: a.pos, m: a.m, path: a.path };
        assert_eq!(c.hash(), a.hash());
    }

    /// Every hashed field: flipped alone, the hash changes. Every skipped field: flipped alone,
    /// it does not.
    #[test]
    fn a_flip_of_any_hashed_field_changes_the_hash_and_of_a_skipped_one_does_not() {
        type Flip = (&'static str, fn(&mut G));
        let hashed: Vec<Flip> = vec![
            ("path", |g| g.path = Path::from_slice(&[Coord::new(9, 7)]).unwrap()),
            ("path square", |g| g.path = Path::from_slice(&[Coord::new(9, 7), Coord::new(8, 8)]).unwrap()),
            ("current step", |g| g.m = Machine::at_decision(g.m.stack, Entry::new(StepId::InitMoving).with(0, 2))),
            ("current payload", |g| g.m = Machine::at_decision(g.m.stack, Entry::new(StepId::InitSelecting).with(0, 3))),
            ("current payload word 5", |g| g.m = Machine::at_decision(g.m.stack, Entry::new(StepId::InitSelecting).with(0, 2).with(5, 1))),
            ("current phase", |g| {
                let mut e = Entry::new(StepId::InitSelecting).with(0, 2);
                e.phase = 1;
                g.m = Machine::at_decision(g.m.stack, e)
            }),
            ("current flags", |g| {
                let mut e = Entry::new(StepId::InitSelecting).with(0, 2);
                e.flags = crate::machine::F_SELF_ON_STACK;
                g.m = Machine::at_decision(g.m.stack, e)
            }),
            ("current label", |g| g.m = Machine::at_decision(g.m.stack, Entry::labelled(StepId::InitSelecting, Label::END).with(0, 2))),
            ("no current step", |g| {
                let mut m = Machine::new();
                m.stack = g.m.stack;
                g.m = m
            }),
            ("stack entry payload", |g| g.m.stack.entries_mut()[1].p[1] = 5),
            ("stack entry label", |g| g.m.stack.entries_mut()[1].label = Label::END),
            ("stack entry step", |g| g.m.stack.entries_mut()[0].step = StepId::EndMoving),
            ("stack entry flags", |g| g.m.stack.entries_mut()[0].flags = crate::stack::F_RE_PUSHED),
            ("stack entry phase", |g| g.m.stack.entries_mut()[0].phase = 4),
            ("stack length", |g| assert!(g.m.stack.push(Entry::new(StepId::NoOp)))),
            ("target status", |g| g.pos.target.as_mut().unwrap().status = crate::state::ts::FAILED),
            ("target selected", |g| g.pos.target.as_mut().unwrap().selected = 41),
            ("target committed", |g| g.pos.target.as_mut().unwrap().committed = true),
            ("target old state", |g| g.pos.target.as_mut().unwrap().old_state = Some(PState(STANDING))),
            ("target used skills", |g| g.pos.target.as_mut().unwrap().used_skills.insert(SkillId::Block)),
            ("no target", |g| g.pos.target = None),
            ("folded blitz target", |g| g.pos.folded_blitz_target = 40),
            ("acting slot", |g| g.pos.acting.slot = 4),
            ("acting action", |g| g.pos.acting.action = Some(PlayerAction::Move)),
            ("acting current move", |g| g.pos.acting.current_move = 2),
            ("acting strength", |g| g.pos.acting.strength = 4),
            ("acting old state", |g| g.pos.acting.old_state = Some(PState(PRONE))),
            ("acting flags", |g| g.pos.acting.flags = crate::state::ap::HAS_MOVED),
            ("acting top flag", |g| g.pos.acting.flags = crate::state::ap::AWAITING_ACTION_DECLARATION),
            ("acting used skills", |g| g.pos.acting.used_skills.insert(SkillId::ALL[SkillId::COUNT - 1])),
            ("acting Wisdom target", |g| g.pos.acting.wisdom_target = 7),
            ("turn number", |g| g.pos.turn[0].turn_nr = 3),
            ("re-rolls", |g| g.pos.turn[1].rerolls = 2),
            ("single-use re-rolls", |g| g.pos.turn[0].single_use_rerolls = 1),
            ("brilliant coaching", |g| g.pos.turn[0].rerolls_brilliant_coaching_one_drive = 1),
            ("show star", |g| g.pos.turn[0].reroll_show_star_one_drive = 1),
            ("pump up the crowd", |g| g.pos.turn[0].rerolls_pump_up_the_crowd_one_drive = 1),
            ("apothecaries", |g| g.pos.turn[0].apothecaries = 1),
            ("wandering apothecaries", |g| g.pos.turn[0].wandering_apothecaries = 1),
            ("plague doctors", |g| g.pos.turn[0].plague_doctors = 1),
            ("leader state", |g| g.pos.turn[0].leader_state = LeaderState::ALL[1]),
            ("turn flags", |g| g.pos.turn[0].set_flag(td::BLITZ_USED, true)),
            ("turn flag coach banned", |g| g.pos.turn[1].set_flag(td::COACH_BANNED, true)),
            ("acted", |g| g.pos.turn[0].mark_acted(9)),
            ("inducement bits", |g| g.pos.turn[0].inducements = crate::state::ind::MASCOT),
            ("chefs", |g| g.pos.turn[0].chefs = 1),
            ("bribes", |g| g.pos.turn[0].bribes = 1),
            ("bribes used", |g| g.pos.turn[0].bribes_used = -1),
            ("argue bonus", |g| g.pos.turn[0].argue_bonus = 1),
            ("bribery left", |g| g.pos.turn[0].bribery_left = 1),
            ("added cheerleaders", |g| g.pos.turn[0].add_cheerleaders = 1),
            ("added coaches", |g| g.pos.turn[0].add_coaches = 1),
            ("cheering fans assist", |g| g.pos.turn[0].cheering_fans_block_assist = 1),
            ("KO recovery bonus", |g| g.pos.turn[1].ko_recovery_bonus = 1),
            ("wizard uses", |g| g.pos.turn[0].wizards = 1),
            ("rock uses", |g| g.pos.turn[1].rocks = 1),
            ("Biased Referees", |g| g.pos.turn[0].biased_refs = 1),
            ("Mortuary Assistant uses", |g| g.pos.turn[0].mortuary_left = 1),
            ("Plague Doctor regeneration uses", |g| g.pos.turn[1].plague_regen_left = 1),
            ("Bretonnian Pastries uses", |g| g.pos.turn[0].pastries_left = 1),
            ("player square", |g| g.pos.board.set_coord(3, Coord::new(12, 7))),
            ("player state", |g| g.pos.board.set_state(40, PState(PRONE | BIT_ACTIVE))),
            ("player state removed", |g| g.pos.board.remove(5)),
            ("player off the pitch, state kept", |g| g.pos.board.remove_coord(40)),
            ("a player placed", |g| g.pos.board.set_coord(20, Coord::new(1, 1))),
            ("chomp", |g| {
                g.pos.board.remove_chomps(3);
            }),
            ("raise cell", |g| {
                let raise = crate::players::Raise { held: [true, false], n: [1, 0], slot: [20, NO_SLOT], ..crate::players::Raise::NONE };
                g.pos.players.set_raise(raise);
                assert!(g.pos.players.add(0, 0));
                // The raised player's data is the table's (fixed per match in a real game):
                // only the cell tells the table apart, so put the slot back as it was.
                g.pos.players[20] = crate::state::PlayerData::EMPTY;
            }),
            ("tracked grant", |g| {
                let base = g.pos.players[3];
                g.pos.players.set_grant(Grant { slot: 3, skill: SkillId::Block }, base)
            }),
            ("used skills", |g| g.pos.used[40].insert(SkillId::Block)),
            ("used skills of another player", |g| {
                g.pos.used[3] = crate::state::UsedSet::EMPTY;
                g.pos.used[5].insert(SkillId::Dodge)
            }),
            ("move square order", |g| {
                let s: Vec<MoveSq> = g.pos.move_squares.as_slice().iter().rev().copied().collect();
                g.pos.move_squares.replace(&s)
            }),
            ("move square dodge", |g| {
                let mut s: Vec<MoveSq> = g.pos.move_squares.as_slice().to_vec();
                s[1].dodge = 4;
                g.pos.move_squares.replace(&s)
            }),
            ("move square rush", |g| {
                let mut s: Vec<MoveSq> = g.pos.move_squares.as_slice().to_vec();
                s[2].gfi = 3;
                g.pos.move_squares.replace(&s)
            }),
            ("move squares cleared", |g| g.pos.move_squares.clear()),
            ("pass block state", |g| g.pos.pass_block.states[31] = 1),
            ("pass block states cleared", |g| g.pos.pass_block.states = [0; 32]),
            ("pass block team", |g| g.pos.pass_block.home = true),
            ("pass block old acting state", |g| g.pos.pass_block.old_acting_state = Some(PState(STANDING))),
            ("pass block old acting", |g| g.pos.pass_block.old_acting = None),
            ("pass block old acting slot", |g| g.pos.pass_block.old_acting.as_mut().unwrap().slot = 1),
            ("pass block old defender", |g| g.pos.pass_block.old_defender = 2),
            ("pass block old target", |g| g.pos.pass_block.old_target = None),
            ("status", |g| g.pos.g.status = GameStatus::Finished),
            ("turn mode", |g| g.pos.g.turn_mode = TurnMode::Blitz),
            ("turn mode null", |g| g.pos.g.turn_mode_null = true),
            ("last turn mode", |g| g.pos.g.last_turn_mode = Some(TurnMode::Regular)),
            ("half", |g| g.pos.g.half = 2),
            ("home playing", |g| g.pos.g.home_playing = false),
            ("home first offense", |g| g.pos.g.home_first_offense = false),
            ("setup offense", |g| g.pos.g.setup_offense = true),
            ("defender", |g| g.pos.g.defender = 40),
            ("defender action", |g| g.pos.g.defender_action = Some(PlayerAction::Move)),
            ("thrower", |g| g.pos.g.thrower = 3),
            ("thrower action", |g| g.pos.g.thrower_action = Some(PlayerAction::Pass)),
            ("pass coordinate", |g| g.pos.g.pass_coordinate = Coord::new(1, 2)),
            ("last defender", |g| g.pos.g.last_defender = 40),
            ("timeout enforced", |g| g.pos.g.timeout_enforced = true),
            ("concession possible", |g| g.pos.g.concession_possible = true),
            ("conceded legally", |g| g.pos.g.conceded_legally = true),
            ("stalling", |g| g.pos.g.stalling = true),
            ("home assists", |g| g.pos.g.home_additional_assists = 1),
            ("away assists", |g| g.pos.g.away_additional_assists = 1),
            ("home score", |g| g.pos.g.score[0] = 1),
            ("away score", |g| g.pos.g.score[1] = 1),
            ("home penalty score", |g| g.pos.g.penalty_score[0] = 3),
            ("away penalty score", |g| g.pos.g.penalty_score[1] = 2),
            ("weather", |g| g.pos.g.weather = if g.pos.g.weather == Weather::ALL[0] { Weather::ALL[1] } else { Weather::ALL[0] }),
            ("ball", |g| g.pos.g.ball = Coord::new(10, 7)),
            ("ball moving", |g| g.pos.g.ball_moving = true),
            ("ball in play", |g| g.pos.g.ball_in_play = true),
            ("out of bounds", |g| g.pos.g.out_of_bounds = true),
            ("options", |g| g.pos.g.options ^= crate::state::opt::OVERTIME),
            ("home moles", |g| g.pos.g.moles[0] = true),
            ("away moles", |g| g.pos.g.moles[1] = true),
            ("max players on field", |g| g.pos.g.max_players_on_field = 10),
            ("max players in wide zone", |g| g.pos.g.max_players_in_wide_zone = 3),
            ("min players on LOS", |g| g.pos.g.min_players_on_los = 2),
            ("swoop distance", |g| g.pos.g.swoop_distance = 3),
            ("team players", |g| g.pos.g.team_players[1] = 12),
            ("raised", |g| g.pos.g.raised[0] = true),
            ("kicking swarmers", |g| g.pos.g.kicking_swarmers = 1),
            ("swarming team", |g| g.pos.g.swarming_team[1] = true),
            ("leaders", |g| g.pos.g.leaders[1] = 4),
            ("fan factor", |g| g.pos.g.fan_factor[0] = 2),
            ("cheerleaders", |g| g.pos.g.cheerleaders[1] = 2),
            ("assistant coaches", |g| g.pos.g.assistant_coaches[0] = 1),
            ("team re-rolls", |g| g.pos.g.team_rerolls[1] = 3),
            ("team apothecaries", |g| g.pos.g.team_apothecaries[0] = 1),
            ("extra re-rolls", |g| g.pos.g.extra_rerolls[1] = 1),
            ("extra apothecaries", |g| g.pos.g.extra_apothecaries[0] = 1),
            ("extra plague doctors", |g| g.pos.g.extra_plague_doctors[1] = 1),
            ("end unheld", |g| g.pos.g.end_unheld = true),
            ("MVP nominations", |g| g.pos.g.mvp_nominations = 1),
            ("MVP ineligible", |g| g.pos.g.mvp_ineligible[0] = 1),
            ("drive end unheld", |g| g.pos.g.drive_end_unheld = true),
            ("foul unheld", |g| g.pos.g.foul_unheld = true),
            ("chainsaw turnover", |g| g.pos.g.chainsaw_turnover = crate::state::chainsaw_turnover::NEVER),
            ("friends with the ref", |g| g.pos.g.friends_with_ref[1] = true),
            ("fan interaction", |g| g.pos.g.fan_interaction[0] = true),
            ("Fouling Frenzy", |g| g.pos.g.fouling_frenzy[1] = true),
            ("Under Scrutiny", |g| g.pos.g.under_scrutiny[0] = true),
            ("zapped", |g| g.pos.g.zapped[1] = 2),
            ("argue unheld", |g| g.pos.g.argue_unheld = true),
            ("secret weapon used", |g| g.pos.g.secret_weapon_used[0] = 8),
            ("Masters of Undeath", |g| g.pos.g.masters_of_undeath[1] = true),
            ("trap doors", |g| g.pos.g.trap_doors = true),
            ("pass skill used", |g| g.pos.g.pass_skill_used = true),
            ("pass result", |g| g.pos.g.pass_result = crate::state::pass_result::FUMBLE),
            ("interceptor", |g| g.pos.g.interceptor = 41),
            ("interceptor chosen", |g| g.pos.g.interceptor_chosen = true),
            ("using Blast It", |g| g.pos.g.using_blast_it = true),
            ("pass old turn mode", |g| g.pos.g.pass_old_turn_mode = Some(TurnMode::Regular)),
            ("original bombardier", |g| g.pos.g.original_bombardier = 3),
            ("throw two bombs", |g| g.pos.g.throw_two_bombs = Some(false)),
            ("throw two bombs true", |g| g.pos.g.throw_two_bombs = Some(true)),
            ("allow move after bomb", |g| g.pos.g.allow_move_after_bomb = true),
            ("bomb", |g| g.pos.g.bomb = Coord::new(3, 3)),
            ("bomb moving", |g| g.pos.g.bomb_moving = true),
            ("shadowers", |g| assert!(g.pos.add_shadower(3))),
            ("shadow count", |g| {
                g.pos.g.shadowers[0] = 3;
                g.pos.g.shadow_counts[0] = 2
            }),
            ("named re-roll", |g| g.pos.g.named_re_roll = 3),
            ("modified injury context", |g| g.pos.g.modified[1] = 77),
            ("overlay entry", |g| assert!(g.pos.g.overlay.add(3, crate::state::ov::HEX, 0))),
            ("overlay removed", |g| assert!(g.pos.g.overlay.remove_kind(crate::state::ov::SNACK))),
            ("team value", |g| g.pos.g.pregame.team_value[1] = 1_000_000),
            ("treasury", |g| g.pos.g.pregame.treasury[0] = 50_000),
            ("petty cash", |g| g.pos.g.pregame.petty_cash_from_tv_diff[1] = 50_000),
            ("minimum inducement cost", |g| g.pos.g.pregame.min_inducement_cost[0] = 10_000),
            ("free cash", |g| g.pos.g.pregame.free_cash = 1),
            ("prayers cost", |g| g.pos.g.pregame.prayers_cost = 1),
            ("pregame flags", |g| g.pos.g.pregame.flags ^= crate::state::pg::ALWAYS_USE_TREASURY),
            ("pregame flag prayer roll 8", |g| g.pos.g.pregame.flags ^= crate::state::pg::PRAYER_ROLL_8),
            ("pregame flag Blessing of Nuffle (bit 8)", |g| g.pos.g.pregame.flags ^= crate::state::pg::BLESSING_OF_NUFFLE),
            ("pregame flag more riotous rookies away (bit 10)", |g| g.pos.g.pregame.flags ^= crate::state::pg::ADD_LINEMEN_MORE_AWAY),
            ("inducement cost", |g| g.pos.g.pregame.costs[1][crate::state::ity::N - 1] = 5),
            ("inducement cost of the home team", |g| g.pos.g.pregame.costs[0][0] = 7),
            ("current phase high bit (the INIT_* bits of BuyInducements)", |g| {
                let mut e = Entry::new(StepId::InitSelecting).with(0, 2);
                e.phase = 1 << 7;
                g.m = Machine::at_decision(g.m.stack, e)
            }),
        ];
        let base = full();
        let h0 = base.hash();
        let mut seen = std::collections::HashMap::new();
        for (name, flip) in &hashed {
            let mut g = full();
            flip(&mut g);
            let h = g.hash();
            assert_ne!(h, h0, "flipping {name} does not change the hash");
            if let Some(other) = seen.insert(h, *name) {
                panic!("{name} and {other} give the same hash");
            }
        }
        let skipped: Vec<Flip> = vec![
            ("dice: nothing of them is an argument", |_| {}),
            ("bad gotos", |g| g.m.bad_gotos = 3),
            ("TURN_STARTED", |g| g.pos.turn[0].set_flag(td::TURN_STARTED, true)),
            ("blitzing player", |g| g.pos.turn[0].blitzing = 3),
            ("arrival stamps and counter of lone players", |g| {
                // A player who goes away and comes back has a new stamp; the counter moved.
                g.pos.board.set_coord(3, Coord::new(12, 7));
                g.pos.board.set_coord(3, Coord::new(10, 7));
            }),
            ("stack slots above the length", |g| {
                assert!(g.m.stack.push(Entry::new(StepId::Foul).with(3, 9)));
                let _ = g.m.stack.pop();
            }),
            ("stack mark", |g| g.m.stack.set_mark(5)),
            ("used skills of a slot that holds no player", |g| g.pos.used[4].insert(SkillId::Dodge)),
            ("move squares unused slots", |g| {
                g.pos.move_squares.add(MoveSq { c: Coord::new(1, 1), dodge: 1, gfi: 1 });
                let s: Vec<MoveSq> = g.pos.move_squares.as_slice()[..3].to_vec();
                g.pos.move_squares.replace(&s)
            }),
        ];
        for (name, flip) in &skipped {
            let mut g = full();
            flip(&mut g);
            assert_eq!(g.hash(), h0, "flipping {name} changes the hash");
        }
    }

    /// The stamp of a player who shares a square decides `player_at`: it is hashed.
    #[test]
    fn the_stamp_of_a_shared_square_counts() {
        let mut a = full();
        let mut b = full();
        // Two players on one square in different orders.
        a.pos.board.set_coord(20, Coord::new(5, 5));
        a.pos.board.set_coord(21, Coord::new(5, 5));
        b.pos.board.set_coord(21, Coord::new(5, 5));
        b.pos.board.set_coord(20, Coord::new(5, 5));
        assert_ne!(a.pos.board.player_at(Coord::new(5, 5)), b.pos.board.player_at(Coord::new(5, 5)));
        assert_ne!(a.hash(), b.hash());
        // The same order with other stamps (more moves before): the same game.
        let mut c = full();
        c.pos.board.set_coord(30, Coord::new(2, 2));
        c.pos.board.set_coord(30, Coord::new(2, 3));
        c.pos.board.remove_coord(30);
        c.pos.board.set_coord(20, Coord::new(5, 5));
        c.pos.board.set_coord(31, Coord::new(2, 2));
        c.pos.board.remove_coord(31);
        c.pos.board.set_coord(21, Coord::new(5, 5));
        assert_ne!(c.pos.board.arrival(21), a.pos.board.arrival(21));
        assert_eq!(c.pos.board.player_at(Coord::new(5, 5)), a.pos.board.player_at(Coord::new(5, 5)));
        assert_eq!(c.hash(), a.hash());
        // Two players in one box square, likewise.
        let mut a = full();
        let mut b = full();
        let sq = Coord::new(crate::geom::KO_AWAY_X, 2);
        a.pos.board.set_coord(44, sq);
        a.pos.board.set_coord(45, sq);
        b.pos.board.set_coord(45, sq);
        b.pos.board.set_coord(44, sq);
        assert_ne!(a.hash(), b.hash());
    }

    /// A forwarded command is part of the machine. The machine holds one only between two
    /// steps (never at a decision, where a search hashes), and keeps it private, so the arm is
    /// checked on its encoding: the command's words and its path count.
    #[test]
    fn the_forwarded_command_is_hashed() {
        let mut h1 = H::new();
        action(&mut h1, &Action::new(crate::rules::act::MOVE, 0, 0));
        let mut h2 = H::new();
        action(&mut h2, &Action { path: Path::from_slice(&[Coord::new(1, 1)]).unwrap(), ..Action::new(crate::rules::act::MOVE, 0, 0) });
        assert_ne!(h1.finish(), h2.finish());
    }

    /// The hash reads no byte view: two games built apart, with different garbage above the
    /// lengths of the stack, the move squares, the overlay and the path, hash the same.
    #[test]
    fn unused_slots_and_padding_do_not_count() {
        let a = full();
        let mut b = full();
        // Fill the stack above its length, then drop the extra entries.
        let n = b.m.stack.len();
        for i in 0..20 {
            assert!(b.m.stack.push(Entry::new(StepId::Foul).with(i % 6, i as i16)));
        }
        for _ in 0..20 {
            let _ = b.m.stack.pop();
        }
        assert_eq!(b.m.stack.len(), n);
        // A path truncated from a longer one.
        b.path = Path::from_slice(&[Coord::new(9, 7), Coord::new(8, 7), Coord::new(7, 7)]).unwrap().truncated(2);
        assert_eq!(a.hash(), b.hash());
        // A fork into a buffer that held another machine copies only the live entries.
        let mut m = Machine::<Action>::new();
        for _ in 0..50 {
            assert!(m.stack.push(Entry::new(StepId::Pass).with(2, 7)));
        }
        m.copy_from(&a.m);
        let c = G { pos: a.pos, m, path: a.path };
        assert_eq!(c.hash(), a.hash());
    }

    /// The hash is allocation-free and reads `Position`, `Machine` and `Path` only: its source
    /// (outside the tests) names no byte view and no `unsafe`.
    #[test]
    fn the_hash_reads_fields_not_bytes() {
        let text = include_str!("state_hash.rs");
        let code = &text[..text.find("#[cfg(test)]").unwrap()];
        let code: std::string::String = code.lines().map(|l| l.split("//").next().unwrap_or("")).collect::<Vec<_>>().join("\n");
        for word in ["unsafe", "transmute", "as_ptr", "from_raw_parts", "to_ne_bytes", "to_le_bytes"] {
            assert!(!code.contains(word), "{word} in the hash");
        }
    }

    /// A hash of a typical game is spread: games that differ in one player's square give
    /// different hashes over the whole pitch.
    #[test]
    fn the_hash_spreads_over_squares() {
        let mut seen = std::collections::HashSet::new();
        for x in 0..26 {
            for y in 0..15 {
                let mut g = full();
                if Coord::new(x, y) == Coord::new(11, 7) {
                    continue;
                }
                g.pos.board.set_coord(3, Coord::new(x, y));
                assert!(seen.insert(g.hash()), "({x}, {y})");
            }
        }
    }

    /// The cost of the hash and of its parts, in a release build:
    /// `cargo test --release -p ffb-fast state_hash::tests::parts_cost -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn parts_cost() {
        use std::hint::black_box;
        use std::time::Instant;
        let g = full();
        // The fastest of many short batches (a loaded machine preempts the long ones).
        let (batches, n) = (400, 5_000u32);
        let time = |name: &str, f: &dyn Fn(&mut H)| {
            let mut best = f64::MAX;
            let mut acc = 0;
            for _ in 0..batches {
                let t = Instant::now();
                for _ in 0..n {
                    let mut h = H::new();
                    f(&mut h);
                    acc ^= h.finish();
                }
                best = best.min(t.elapsed().as_nanos() as f64 / n as f64);
            }
            black_box(acc);
            eprintln!("PART {name:12} {best:.1} ns");
        };
        let p = black_box(&g.pos);
        let m = black_box(&g.m);
        time("scalars", &|h| scalars(h, p));
        time("target", &|h| target(h, &p.target));
        time("acting", &|h| acting(h, &p.acting, p.folded_blitz_target));
        time("turns", &|h| {
            turn(h, &p.turn[0]);
            turn(h, &p.turn[1])
        });
        time("board", &|h| board(h, p));
        time("players", &|h| players(h, p));
        // A game's board: 30 players on the pitch and in the boxes, a few with skills used.
        let mut busy = *p;
        for s in 0..30u8 {
            let c = if s < 22 { Coord::new(2 + s as i8, (s % 15) as i8) } else { Coord::new(crate::geom::RSV_HOME_X, (s - 22) as i8) };
            busy.board.set_coord(s, c);
            busy.board.set_state(s, PState(STANDING));
        }
        busy.used[7].insert(SkillId::Block);
        busy.used[9].insert(SkillId::Dodge);
        let busy = black_box(&busy);
        time("board 30", &|h| board(h, busy));
        time("move_squares", &|h| move_squares(h, p));
        time("pass_block", &|h| pass_block(h, p));
        time("machine", &|h| machine(h, m));
        let mut best = f64::MAX;
        let mut acc = 0;
        for _ in 0..batches {
            let t = Instant::now();
            for _ in 0..n {
                acc ^= state_hash(black_box(p), black_box(m), black_box(&g.path));
            }
            best = best.min(t.elapsed().as_nanos() as f64 / n as f64);
        }
        black_box(acc);
        eprintln!("PART {:12} {best:.1} ns", "whole");
    }

    #[test]
    fn a_game_hash_is_the_state_hash() {
        let g = full();
        let game = crate::game::Game::new(g.pos, g.m, g.path, crate::dice::SeededDice::new(3));
        assert_eq!(game.hash(), g.hash());
        let other = game.with_dice(crate::dice::SeededDice::new(4));
        assert_eq!(other.hash(), g.hash());
        let _ = (Weather::Nice, OvEntry { slot: 0, kind: 0, value: 0 }, LeaderState::ALL[0]);
    }
}
