//! bb2025 `StepPrayer`: `ffb-engine/src/step/bb2025/step_prayer.rs`, with the bb2025 prayer
//! handlers (`ffb-engine/src/inducements/bb2025/prayers/`).
//!
//! The step applies the prayer of its roll (`PrayerFactory::for_roll`, the bb2025 table of
//! rolls 1 to 16) for its team. Ported, on the first run: a roll without a prayer (no handler:
//! NEXT_STEP), and the prayers whose effect is a flag of the game:
//! - 1 Treacherous Trapdoor: the two trap doors (`g.trap_doors`);
//! - 2 Friends with the Ref (`g.friends_with_ref` of the team);
//! - 9 Moles under the Pitch (`g.moles` of the team);
//! - 10 Perfect Passing and 11 Dazzling Catching: the team's additional completion / catch
//!   SPP, which no ported rule reads and `Position` does not hold (entering never reads them);
//!   on recording dice a `Res::PrayerSpp` record for the bridge's host carry (F17.2 item 2);
//! - 12 Fan Interaction (`g.fan_interaction` of the team);
//! - 13 Fouling Frenzy (`g.fouling_frenzy` of the team);
//! - 14 Throw a Rock: the team's `throwARock` inducement one value more (`TurnData::rocks`,
//!   `ind::SPELL_OR_ROCK`);
//! - 15 Under Scrutiny (`g.under_scrutiny` of the OPPONENT).
//!
//!
//! The prayers that change a player (the player enhancements of `apply_prayer_player_effect`;
//! m37 r18 step 5: the position's temporaries, `Players::add_temp`, the table stays):
//! - 3 Stiletto (one own player, Stab), 6 Bad Habits (a **D3**, then that many opponents, Loner
//!   "2"), 7 Greasy Cleats (one opponent, MA - 1), 8 Blessing of Nuffle (from the server
//!   revision PRAYER_BLESSING_OF_NUFFLE, `pg::BLESSING_OF_NUFFLE`: one own player, Pro): the
//!   random draw of `RandomSelectionPrayerHandler` with the bb2025 `PlayerSelector` (own or
//!   opposing reserves that are no star and lack the added skill), one collections shuffle of
//!   the remaining list a pick;
//! - 4 Iron Man (AV + 1, base armour below 11), 5 Knuckle Dusters (Mighty Blow without a
//!   value) and 8 Blessed Statue of Nuffle (Pro, the older revisions): the player dialog of
//!   `SelectPlayerPrayerHandler` (`act::PRAYER_CHOICE`), wasted without an eligible player;
//! - 16 Intensive Training: one own player drawn as above, wasted without one or when he has
//!   nothing to learn; else the skill dialog (`act::SELECT_SKILL`) with the player stored. The
//!   count is made from the player as he is (`players::trainable_count_with`, m37 lane T r16:
//!   his categories always known, the count maker always registered, no temporary property
//!   before the kick-off; each asserted). Unported: a chosen skill whose value a rule reads
//!   that the fast core does not hold for a temporary skill.
//! - the second run (`handle_command`, or `start` on a step loaded after its first run): the
//!   chosen player (`playerId`) gets the dialog prayer's enhancement, or the chosen skill
//!   (`skill`) for Intensive Training; the other handlers do nothing (`apply_selection` and
//!   `apply_skill_selection` default to nothing); then NEXT_STEP.
//!
//! Unported: a step without a team; a stat change on a player whose stat has a modifier already
//! is read as one without (no player of a pre-game has one); temporaries the position cannot
//! hold (a tracked skill enhancement, a raised player: none in a pre-game).
//!
//! Not carried: the prayer roll event, the animation, the prayer added to the team's inducement
//! set (`add_prayer`: no rule reads it; on recording dice a `Res::Prayer` record for the bridge's
//! host carry), the prayer enhancements of the field
//! model and the enhancement sources of the players (the BB2025 prayers last for the game:
//! nothing removes them), the player markings update. (F17.1) The prayer roll, the wasted prayer
//! and the players' events are records (`Rep::PrayerRoll`, `Rep::PrayerWasted`,
//! `Rep::PlayerEvent`), on recording dice only.
//!
//! Payload: the roll, the team (0 none, 1 away, 2 home), 1 while it is the first run, the chosen
//! player (slot + 1, 0 none) and the chosen skill (`SkillId` + 1, 0 none).

use crate::board::{Slot, SLOTS, TEAM_SLOTS};
use crate::dice::{collections_shuffle, Dice, RollKind};
use crate::enums::{ParamKey, SkillId};
use crate::machine::{Flow, Fx, Param, Recv};
use crate::pstate::RESERVE;
use crate::rules::{act, Action, Ctx};
use crate::stack::Entry;
use crate::players::temp;
use crate::state::{ind, pg, stat, PlayerData, Position};
use crate::steps::{Field, FieldKind, NO_PLAYER};

pub const ROLL: usize = 0;
/// 0: no team; 1: the away team; 2: the home team.
pub const TEAM: usize = 1;
/// 1 on the first run (`firstRun`).
pub const FIRST_RUN: usize = 2;
/// The chosen player (`playerId`): slot + 1, 0 for none.
pub const PLAYER: usize = 3;
/// The chosen skill (`skill`): `SkillId` + 1, 0 for none.
pub const SKILL: usize = 4;

pub const FIELDS: &[Field] = &[
    Field::new("roll", ROLL, FieldKind::Int, 0),
    Field::new("teamId", TEAM, FieldKind::HomeTeam, 0).plus_one(),
    Field::new("firstRun", FIRST_RUN, FieldKind::Bool, 0),
    Field::new("playerId", PLAYER, FieldKind::Player, 0).plus_one(),
    Field::new("skill", SKILL, FieldKind::Skill, 0).plus_one(),
];
pub const UNSET: &[&str] = &[];

/// `b` of `act::PRAYER_CHOICE`: the dialog's `PlayerChoiceMode`.
pub mod mode {
    pub const IRON_MAN: i16 = 0;
    pub const KNUCKLE_DUSTERS: i16 = 1;
    pub const BLESSED_STATUE_OF_NUFFLE: i16 = 2;
}

/// The bb2025 prayer rolls.
pub mod roll {
    pub const TREACHEROUS_TRAPDOOR: i16 = 1;
    pub const FRIENDS_WITH_THE_REF: i16 = 2;
    pub const STILETTO: i16 = 3;
    pub const IRON_MAN: i16 = 4;
    pub const KNUCKLE_DUSTERS: i16 = 5;
    pub const BAD_HABITS: i16 = 6;
    pub const GREASY_CLEATS: i16 = 7;
    pub const BLESSED_STATUE_OF_NUFFLE: i16 = 8;
    pub const MOLES_UNDER_THE_PITCH: i16 = 9;
    pub const PERFECT_PASSING: i16 = 10;
    pub const DAZZLING_CATCHING: i16 = 11;
    pub const FAN_INTERACTION: i16 = 12;
    pub const FOULING_FRENZY: i16 = 13;
    pub const THROW_A_ROCK: i16 = 14;
    pub const UNDER_SCRUTINY: i16 = 15;
    pub const INTENSIVE_TRAINING: i16 = 16;
}

/// A fresh step of `StepPrayers::add_prayer_sequence_entries`: `roll` for the home team or not.
pub const fn entry(roll: i16, home: bool) -> Entry {
    let mut e = Entry::new(crate::enums::StepId::Prayer);
    e.p[ROLL] = roll;
    e.p[TEAM] = 1 + home as i16;
    e.p[FIRST_RUN] = 1;
    e
}

/// `start` (`execute_step`).
pub fn start<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, _fx: &mut Fx) -> Flow {
    if e.p[TEAM] == 0 {
        // (a) `StepPrayers` pushes the step with its team (`entry`).
        debug_assert!(false, "a prayer step without its team");
        return Flow::Unported;
    }
    // `hideDialog` first, on every run.
    if D::RECORDS {
        crate::report::hide_dialog(&mut ctx.dice);
    }
    // The second run: the dialog's answer as the step holds it.
    if e.p[FIRST_RUN] == 0 {
        return second_run(&mut ctx.pos, &mut ctx.dice, e);
    }
    let t = (e.p[TEAM] == 1) as usize;
    let blessing = ctx.pos.g.pregame.flags & pg::BLESSING_OF_NUFFLE != 0;
    if D::RECORDS {
        // `ReportPrayerRoll(teamName, roll, homeTeam)`, before the handler.
        ctx.dice.report(crate::report::Rep::PrayerRoll { roll: e.p[ROLL] as u8, home: t == 0 });
        // A roll with a handler (1 to 16): `add_prayer(handled_prayer_name)` before the effect;
        // roll 8 is the Blessing of Nuffle from its revision on.
        if (1..=16).contains(&e.p[ROLL]) {
            let prayer = if e.p[ROLL] == roll::BLESSED_STATUE_OF_NUFFLE && blessing {
                crate::report::PRAYER_BLESSING_OF_NUFFLE
            } else {
                (e.p[ROLL] - 1) as u8
            };
            ctx.dice.report(crate::report::Rep::Res(crate::report::Res::Prayer { home: t == 0, prayer, add: true }));
        }
    }
    // `ReportPrayerWasted(prayer name, player)`.
    let r = e.p[ROLL] as u8;
    let wasted = move |dice: &mut D, slot: Slot| {
        if D::RECORDS {
            dice.report(crate::report::Rep::PrayerWasted { roll: r, blessing, slot });
        }
    };
    match e.p[ROLL] {
        // `RandomSelectionPrayerHandler`: the players drawn get the enhancement, NEXT_STEP.
        roll::STILETTO | roll::GREASY_CLEATS | roll::BAD_HABITS => {
            let (team, added, n) = match e.p[ROLL] {
                roll::STILETTO => (t, None, 1),
                roll::GREASY_CLEATS => (1 - t, None, 1),
                _ => (1 - t, Some(SkillId::Loner), ctx.dice.d3(RollKind::Other) as usize),
            };
            let (picked, k) = draw(ctx, team, added, n);
            if !enhance_all(&mut ctx.pos, &picked[..k], e.p[ROLL]) {
                // (a) The draw's selector leaves out a player who has the added skill, and a
                // pre-game table has no grant, no Wisdom and nobody raised (`Players::remade`).
                debug_assert!(false, "a drawn prayer the fast core cannot apply");
                return Flow::Unported;
            }
            if k == 0 {
                wasted(&mut ctx.dice, crate::board::NO_SLOT);
            }
            report_events(&mut ctx.dice, &picked[..k], e.p[ROLL]);
        }
        roll::BLESSED_STATUE_OF_NUFFLE if blessing => {
            let (picked, k) = draw(ctx, t, None, 1);
            if !enhance_all(&mut ctx.pos, &picked[..k], e.p[ROLL]) {
                debug_assert!(false, "a drawn prayer the fast core cannot apply");
                return Flow::Unported;
            }
            if k == 0 {
                wasted(&mut ctx.dice, crate::board::NO_SLOT);
            }
            report_events(&mut ctx.dice, &picked[..k], e.p[ROLL]);
        }
        // `SelectPlayerPrayerHandler`: the dialog when a player is eligible, else wasted.
        roll::IRON_MAN | roll::KNUCKLE_DUSTERS | roll::BLESSED_STATUE_OF_NUFFLE => {
            e.p[FIRST_RUN] = 0;
            let mut s = t * TEAM_SLOTS;
            while s < t * TEAM_SLOTS + ctx.pos.g.team_players[t] as usize {
                if dialog_eligible(&ctx.pos, s as Slot, e.p[ROLL]) {
                    // `DialogPlayerChoiceParameter(team, mode, players, null, 1, 1)`, no timer stop.
                    if D::RECORDS {
                        crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::PLAYER_CHOICE, false);
                    }
                    return Flow::Continue;
                }
                s += 1;
            }
            wasted(&mut ctx.dice, crate::board::NO_SLOT);
            return Flow::Next;
        }
        roll::INTENSIVE_TRAINING => {
            let (picked, k) = draw(ctx, t, None, 1);
            if k == 1 {
                // (m37 round 10) The count made from the player as he is, where his categories
                // are known: exact with temporary skills and for a mercenary hired with an
                // extra skill, and (m37 r14) for a frog.
                // (m37 r14) The overlay's entries: the Dodgy Snack changes stats only, a gained
                // Hatred is the skill Hatred (counted with it); the Baleful Hex grants the
                // property `hasToMissTurn` only, which neither `can_be_assigned_to` nor any
                // skill's conflicting properties read (not counted).
                let mut hatred = None;
                for x in ctx.pos.g.overlay.entries().iter().filter(|x| x.slot == picked[0]) {
                    if x.kind == crate::state::ov::HATRED {
                        hatred = Some(SkillId::Hatred);
                    }
                }
                // (m37 lane T r16) The count is always made from the player as he is. Each way
                // `trainable_count_with` has to fail is impossible here (class a, asserted):
                // - his categories not known: the drawn player is one of the team's players
                //   (`draw` reads `team_players`), and every maker of a team slot sets them from
                //   the roster data: `game_start` (each position's `categories`), the conversion
                //   (`categories_of`, known for every player, 0 for a star) and `add_player` (a
                //   hire or a rookie from a held candidate, whose categories the start or the
                //   conversion made: a team whose candidates are not held cannot hire, and
                //   `add_player` asserts a known value); `CATEGORIES_UNKNOWN` is left only on
                //   free slots (`Hires::NONE`, `remove_player`'s emptied last slot);
                // - no count maker: the makers of a table with known categories register it
                //   (`players::set_trainable_count`: `game_start`, the conversion, and the
                //   bridge's table decoder);
                // - a temporary property: the table holds one only for a tracked grant's
                //   Incorporeal (`ignoreTacklezonesWhenMoving`, `players::tracked_enhancement`,
                //   given at an activation) or for an engine source the conversion carries as
                //   is; the Baleful Hex's `hasToMissTurn` is the overlay's (`ov::HEX`). The
                //   bb2025 prayers run in the pre-game only (`StepBuyInducements`), before any
                //   activation, and nothing of the engine gives a temporary property before the
                //   kick-off, so the drawn player has none.
                let Some(n) = crate::players::trainable_count_with(&ctx.pos.players, picked[0], hatred) else {
                    debug_assert!(false, "Intensive Training: a drawn player whose count cannot be made");
                    return Flow::Unported;
                };
                if n != 0 {
                    e.p[FIRST_RUN] = 0;
                    e.p[PLAYER] = picked[0] as i16 + 1;
                    // `DialogSelectSkillParameter(player, skills, INTENSIVE_TRAINING)`, no timer stop.
                    if D::RECORDS {
                        crate::report::show_dialog(&mut ctx.dice, crate::report::dialog_id::SELECT_SKILL, false);
                    }
                    return Flow::Continue;
                }
                // Nothing to learn: wasted, naming him.
                wasted(&mut ctx.dice, picked[0]);
            } else {
                // Nobody drawn: wasted.
                wasted(&mut ctx.dice, crate::board::NO_SLOT);
            }
        }
        _ => return flag_prayer(ctx, e, t),
    }
    e.p[FIRST_RUN] = 0;
    Flow::Next
}

/// `handle_command`: a player choice of the step's dialog (`act::PRAYER_CHOICE` of its mode)
/// sets the chosen player, a skill choice (`act::SELECT_SKILL`) the chosen skill; then the
/// step runs (its second run). Any other command is unported.
pub fn command<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, _fx: &mut Fx) -> Flow {
    if e.p[TEAM] == 0 || e.p[FIRST_RUN] != 0 {
        return Flow::Unported;
    }
    let before = *e;
    match a.kind {
        act::PRAYER_CHOICE => {
            let want = match e.p[ROLL] {
                roll::IRON_MAN => mode::IRON_MAN,
                roll::KNUCKLE_DUSTERS => mode::KNUCKLE_DUSTERS,
                roll::BLESSED_STATUE_OF_NUFFLE => mode::BLESSED_STATUE_OF_NUFFLE,
                _ => return Flow::Unported,
            };
            if a.b != want {
                return Flow::Unported;
            }
            e.p[PLAYER] = if a.a == NO_PLAYER {
                0
            } else if (0..SLOTS as i16).contains(&a.a) {
                a.a + 1
            } else {
                return Flow::Unported;
            };
        }
        act::SELECT_SKILL if (0..SkillId::COUNT as i16).contains(&a.a) => e.p[SKILL] = a.a + 1,
        _ => return Flow::Unported,
    }
    // `execute_step`: `hideDialog` first.
    if D::RECORDS {
        crate::report::hide_dialog(&mut ctx.dice);
    }
    let flow = second_run(&mut ctx.pos, &mut ctx.dice, e);
    if flow == Flow::Unported {
        *e = before;
    }
    flow
}

/// The second run of `execute_step`: `apply_skill_selection` with a chosen skill (Intensive
/// Training adds it to the chosen player), else `apply_selection` (a dialog prayer's
/// enhancement for the chosen player); nothing for no player or another handler. NEXT_STEP.
fn second_run<D: Dice>(pos: &mut Position, dice: &mut D, e: &mut Entry) -> Flow {
    let player = e.p[PLAYER] - 1;
    let blessing = pos.g.pregame.flags & pg::BLESSING_OF_NUFFLE != 0;
    let held = |pos: &Position| (0..SLOTS as i16).contains(&player) && in_team(pos, player as Slot);
    if e.p[SKILL] != 0 {
        if e.p[ROLL] == roll::INTENSIVE_TRAINING && held(pos) {
            let skill = SkillId::from_u8((e.p[SKILL] - 1) as u8);
            let mut want = pos.players[player as usize];
            if !learn(&mut want, skill) {
                // (d, m38) A skill the player has: the dialog offers only skills he lacks
                // (Java mixed/prayers/IntensiveTrainingHandler.createDialog :32-37,
                // `!Arrays.asList(player.getSkills()).contains(skill)`), so no client sends it
                // and no list offers it; `legal()`'s trials (the debug oracle tries every skill)
                // reach it and are refused here, before any die.
                return Flow::Unported;
            }
            // (m37 r18 step 5) The learned skill is one of the position's temporaries
            // (`Players::add_temp`: the trained skill of the code; a Wisdom grant on him kept),
            // listed last: a free jump skill's place follows from it (`Players::jump`), so a
            // Leap learned next to Very Long Legs stands after it, as the engine lists them.
            // The player as `learn` makes him, checked.
            let mut players = pos.players;
            if !players.add_temp(player as Slot, (skill as u16 + 1) << temp::TRAINED_SHIFT) || players[player as usize] != want {
                // (a) A tracked skill enhancement lasts for an activation; no player acts during
                // the prayers (pre-game and kick-off), and `learn` gives what `temp::apply` gives.
                debug_assert!(false, "Intensive Training: a skill the position cannot hold");
                return Flow::Unported;
            }
            pos.players = players;
            // `ReportPlayerEvent(player, "gains " + skill name)`.
            if D::RECORDS {
                dice.report(crate::report::Rep::PlayerEvent { slot: player as Slot, code: crate::report::player_event::TRAINED, skill: skill as u8 });
            }
        } else if e.p[ROLL] == roll::INTENSIVE_TRAINING && player >= 0 {
            // (a) The Intensive Training player is the step's own draw (no command sets it).
            debug_assert!(false, "an Intensive Training player off his team");
            return Flow::Unported;
        }
    } else if matches!(e.p[ROLL], roll::IRON_MAN | roll::KNUCKLE_DUSTERS)
        || e.p[ROLL] == roll::BLESSED_STATUE_OF_NUFFLE && !blessing
    {
        if held(pos) {
            if !enhance_all(pos, &[player as Slot], e.p[ROLL]) {
                return Flow::Unported;
            }
            report_events(dice, &[player as Slot], e.p[ROLL]);
        } else if player >= 0 {
            return Flow::Unported;
        }
    }
    Flow::Next
}

/// `ReportPlayerEvent(player, prayer.eventMessage())` for each enhanced player, in order (the
/// handlers add one per player after his enhancement; nothing else is reported between).
fn report_events<D: Dice>(dice: &mut D, players: &[Slot], r: i16) {
    if D::RECORDS {
        for &slot in players {
            dice.report(crate::report::Rep::PlayerEvent { slot, code: crate::report::player_event::PRAYER, skill: r as u8 });
        }
    }
}

/// The slot holds a player of his team.
fn in_team(pos: &Position, s: Slot) -> bool {
    let t = s as usize / TEAM_SLOTS;
    (s as usize % TEAM_SLOTS) < pos.g.team_players[t] as usize
}

/// The bb2025 `PlayerSelector::eligible_players` for one player: a reserve, no star, and
/// without the added skill.
fn eligible(pos: &Position, s: Slot, added: Option<SkillId>) -> bool {
    let p = &pos.players[s as usize];
    pos.board.state(s).is_some_and(|st| st.base() == RESERVE) && !p.star && added.map_or(true, |k| !p.has_skill(k))
}

/// The players a dialog prayer offers (`eligible_dialog_players`): Iron Man's
/// `IronManPlayerSelector` (base armour below 11), Knuckle Dusters' and the Blessed Statue's
/// selector with the added skill (Mighty Blow, Pro).
fn dialog_eligible(pos: &Position, s: Slot, r: i16) -> bool {
    match r {
        roll::IRON_MAN => eligible(pos, s, None) && pos.players[s as usize].stats[stat::AV] < 11,
        roll::KNUCKLE_DUSTERS => eligible(pos, s, Some(SkillId::MightyBlow)),
        _ => eligible(pos, s, Some(SkillId::Pro)),
    }
}

/// `PlayerSelector::select_players`: from the team's eligible players in team order, while
/// fewer than `min(n, remaining)` are picked, one collections shuffle of the remaining list and
/// its first player. The picks and their number.
fn draw<D: Dice>(ctx: &mut Ctx<D>, team: usize, added: Option<SkillId>, n: usize) -> ([Slot; TEAM_SLOTS], usize) {
    let mut list = [0 as Slot; TEAM_SLOTS];
    let mut len = 0;
    let mut s = team * TEAM_SLOTS;
    while s < team * TEAM_SLOTS + ctx.pos.g.team_players[team] as usize {
        if eligible(&ctx.pos, s as Slot, added) {
            list[len] = s as Slot;
            len += 1;
        }
        s += 1;
    }
    let mut picked = [0 as Slot; TEAM_SLOTS];
    let mut k = 0;
    while k < n.min(len) {
        collections_shuffle(&mut list[..len], &mut ctx.dice);
        picked[k] = list[0];
        list.copy_within(1..len, 0);
        len -= 1;
        k += 1;
    }
    (picked, k)
}

/// The prayer's enhancement (`apply_prayer_player_effect`) for each of the players: (m37 r18
/// step 5) the position's temporaries (`Players::add_temp`, the table stays), each player as
/// `enhance` makes him, checked. `false`: one the fast core does not hold (nothing changed).
fn enhance_all(pos: &mut Position, players: &[Slot], r: i16) -> bool {
    let code = match r {
        roll::STILETTO => temp::STAB,
        roll::IRON_MAN => temp::AV_UP,
        roll::GREASY_CLEATS => temp::MA_DOWN,
        roll::KNUCKLE_DUSTERS => temp::MIGHTY_BLOW,
        roll::BAD_HABITS => temp::LONER,
        _ => temp::PRO,
    };
    let mut p = pos.players;
    for &s in players {
        let mut want = p[s as usize];
        if !enhance(&mut want, r) || !p.add_temp(s, code) || p[s as usize] != want {
            return false;
        }
    }
    pos.players = p;
    true
}

/// `TemporaryStatIncrementer` / `Decrementer` with the bb2025 limit (`stat_limit`) on a stat
/// without modifiers: `stat_with_modifiers` of the one modifier.
fn limited(v: i8, delta: i8, min: i8, max: i8) -> i8 {
    let sum = (v + delta).min(max);
    sum.max(if v == 0 { 0 } else { min })
}

/// `Prayer.enhancements` of the prayer of roll `r` on one player. `false`: what the fast core
/// does not hold (a skill whose value would stand next to one the player has).
fn enhance(p: &mut PlayerData, r: i16) -> bool {
    let mut skills = *p.skills();
    match r {
        roll::STILETTO => skills.insert(SkillId::Stab),
        roll::IRON_MAN => p.stats[stat::AV] = limited(p.stats[stat::AV], 1, 3, 11),
        roll::GREASY_CLEATS => p.stats[stat::MA] = limited(p.stats[stat::MA], -1, 1, 9),
        roll::KNUCKLE_DUSTERS => {
            // Mighty Blow without a value: `get_skill_value_int(MightyBlow, 1)` is 1.
            if p.has_skill(SkillId::MightyBlow) {
                return false;
            }
            skills.insert(SkillId::MightyBlow);
        }
        roll::BAD_HABITS => {
            // Loner "2": the Loner roll's minimum (`get_skill_int_value`).
            if p.loner != 0 || p.has_skill(SkillId::Loner) {
                return false;
            }
            skills.insert(SkillId::Loner);
            p.loner = 2;
        }
        roll::BLESSED_STATUE_OF_NUFFLE => skills.insert(SkillId::Pro),
        _ => return false,
    }
    p.set_skills(skills);
    true
}

/// `IntensiveTrainingHandler::apply_skill_selection`: the skill with its default value
/// (`SkillFactory::default_skill_value_in`: Mighty Blow 1, Loner 4, Blood Lust 2, else 0).
/// `false`: a skill the player has, or one whose value a rule reads that the fast core does not
/// hold for it (Animosity, Hatred, Working in Tandem). Dirty Player is learned: its "0" is never
/// read in bb2025 (`bb2025/DirtyPlayer.java` registers a static +1 on armour and on injury,
/// `armor_modifier_factory.rs` / `injury_modifier_factory.rs`), which is what the fast core's
/// foul reads from the skill alone.
fn learn(p: &mut PlayerData, k: SkillId) -> bool {
    // (m37 round 11) A learned Leap stands after a Very Long Legs he holds (a mercenary hired
    // with it; the Slann and the frog have Leap already): `Players::skill_before` ranks the
    // trained skill of `Raise::temps` last, as the engine lists its temporary skills.
    if p.has_skill(k) {
        return false;
    }
    match k {
        // (m37 round 10) The temporary skill's value is "0" (`default_skill_value_in`); what the
        // rules read of these three skips the temporary values or finds no keyword "0":
        // Animosity reads the player's own value without the temporary ones, "all" when he has
        // none (`animosity_values`: he had no Animosity), so every catcher; Hatred's attacker
        // half reads the value without the temporary ones ("", no hatred, as before) and its
        // defender half the keyword "0" (none); Working in Tandem's partner value is read without
        // the temporary ones (none, as before).
        SkillId::Animosity => p.animosity_all = true,
        SkillId::Hatred | SkillId::WorkingInTandem => {}
        SkillId::MightyBlow => p.mighty_blow = 1,
        SkillId::BloodLust => p.blood_lust = 2,
        SkillId::Loner => {
            if p.loner != 0 {
                return false;
            }
            p.loner = 4;
        }
        _ => {}
    }
    let mut skills = *p.skills();
    skills.insert(k);
    p.set_skills(skills);
    true
}

/// The prayers whose effect is a flag of the game, and a roll without a prayer.
fn flag_prayer<D: Dice>(ctx: &mut Ctx<D>, e: &mut Entry, t: usize) -> Flow {
    let g = &mut ctx.pos.g;
    match e.p[ROLL] {
        roll::TREACHEROUS_TRAPDOOR => g.trap_doors = true,
        roll::FRIENDS_WITH_THE_REF => g.friends_with_ref[t] = true,
        roll::MOLES_UNDER_THE_PITCH => g.moles[t] = true,
        // The team's additional completion / catch SPP: not held (see the module doc); on
        // recording dice a record for the host carry's prayer sets.
        roll::PERFECT_PASSING | roll::DAZZLING_CATCHING => {
            if D::RECORDS {
                let catches = e.p[ROLL] == roll::DAZZLING_CATCHING;
                ctx.dice.report(crate::report::Rep::Res(crate::report::Res::PrayerSpp { home: t == 0, catches }));
            }
        }
        roll::FAN_INTERACTION => g.fan_interaction[t] = true,
        roll::FOULING_FRENZY => g.fouling_frenzy[t] = true,
        roll::THROW_A_ROCK => {
            let td = &mut ctx.pos.turn[t];
            if td.rocks == i8::MAX {
                return Flow::Unported;
            }
            td.rocks += 1;
            td.inducements |= ind::SPELL_OR_ROCK;
            if D::RECORDS {
                // (F17.2 W2) `ThrowARockHandler::init_effect`: the rock's value one more in the set.
                crate::report::inducement(&mut ctx.dice, t == 0, crate::state::ity::THROW_A_ROCK, crate::report::ind_op::ADD_VALUE, 1, 0);
            }
        }
        roll::UNDER_SCRUTINY => g.under_scrutiny[1 - t] = true,
        // (The player prayers are `start`'s.)
        roll::STILETTO..=roll::BLESSED_STATUE_OF_NUFFLE | roll::INTENSIVE_TRAINING => {
            debug_assert!(false, "a player prayer that start does not handle");
            return Flow::Unported;
        }
        // No prayer for the roll: no handler, the report only.
        _ => {}
    }
    e.p[FIRST_RUN] = 0;
    Flow::Next
}

/// `set_parameter`: PRAYER_ROLL is stored (the step has no `consumes_parameter`: the parameter
/// goes on); TEAM_ID (a team id the parameter value does not carry) is not known.
pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
    match p.key {
        ParamKey::PrayerRoll => match i16::try_from(p.v) {
            Ok(v) => {
                e.p[ROLL] = v;
                Recv::Pass
            }
            Err(_) => Recv::Unknown,
        },
        ParamKey::TeamId => {
            // (a) No fast step publishes TEAM_ID.
            debug_assert!(false, "a TEAM_ID parameter");
            Recv::Unknown
        }
        _ => Recv::Pass,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::StepId;
    use crate::geom::Path;
    use crate::state::Position;

    fn ctx() -> Ctx<SeededDice> {
        Ctx { pos: Position::blank(), dice: SeededDice::new(0), path: Path::EMPTY }
    }

    fn run(c: &mut Ctx<SeededDice>, roll: i16, home: bool) -> Flow {
        start(c, &mut entry(roll, home), &mut Fx::new())
    }

    /// `step_prayer.rs` `init_reads_prayer_roll_and_team_id` (the roll stored; the team id is
    /// a string the fast parameter does not carry).
    #[test]
    fn the_roll_is_stored() {
        let mut e = Entry::new(StepId::Prayer);
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::PrayerRoll, v: 5 }), Recv::Pass);
        assert_eq!(e.p[ROLL], 5);
        crate::entry::assert_impossible(Recv::Unknown, || set_param(&mut e.clone(), &Param { key: ParamKey::TeamId, v: 0 }));
        assert_eq!(set_param(&mut e, &Param { key: ParamKey::EndTurn, v: 1 }), Recv::Pass);
        let e = entry(12, true);
        assert_eq!(e.p[..FIRST_RUN + 1], [12, 2, 1]);
        assert_eq!(entry(1, false).p[TEAM], 1);
    }

    /// The flag prayers: `treacherous_trapdoor_handler.rs`, `friends_with_the_ref_handler.rs`,
    /// `moles_under_the_pitch_handler.rs` `init_effect_adds_moles`,
    /// `fan_interaction_handler.rs`, `fouling_frenzy_handler.rs`
    /// `init_effect_adds_fouling_frenzy`, `under_scrutiny_handler.rs`
    /// `init_effect_scrutinises_opponent` (the opponent, not the praying team).
    #[test]
    fn the_flag_prayers_set_their_flag() {
        for home in [true, false] {
            let (t, o) = if home { (0, 1) } else { (1, 0) };
            let mut c = ctx();
            assert_eq!(run(&mut c, roll::TREACHEROUS_TRAPDOOR, home), Flow::Next);
            assert!(c.pos.g.trap_doors);
            assert_eq!(run(&mut c, roll::FRIENDS_WITH_THE_REF, home), Flow::Next);
            assert!(c.pos.g.friends_with_ref[t] && !c.pos.g.friends_with_ref[o]);
            assert_eq!(run(&mut c, roll::MOLES_UNDER_THE_PITCH, home), Flow::Next);
            assert!(c.pos.g.moles[t] && !c.pos.g.moles[o]);
            assert_eq!(run(&mut c, roll::FAN_INTERACTION, home), Flow::Next);
            assert!(c.pos.g.fan_interaction[t] && !c.pos.g.fan_interaction[o]);
            assert_eq!(run(&mut c, roll::FOULING_FRENZY, home), Flow::Next);
            assert!(c.pos.g.fouling_frenzy[t] && !c.pos.g.fouling_frenzy[o]);
            assert_eq!(run(&mut c, roll::UNDER_SCRUTINY, home), Flow::Next);
            assert!(c.pos.g.under_scrutiny[o] && !c.pos.g.under_scrutiny[t]);
        }
    }

    /// `throw_a_rock_handler.rs` `init_effect_returns_true`: a `throwARock` of value 1, or one
    /// value more on the one the team holds.
    #[test]
    fn throw_a_rock_adds_a_rock() {
        let mut c = ctx();
        assert_eq!(run(&mut c, roll::THROW_A_ROCK, false), Flow::Next);
        assert_eq!((c.pos.turn[1].rocks, c.pos.turn[1].inducements & ind::SPELL_OR_ROCK), (1, ind::SPELL_OR_ROCK));
        assert_eq!((c.pos.turn[0].rocks, c.pos.turn[0].inducements), (0, 0));
        assert_eq!(run(&mut c, roll::THROW_A_ROCK, false), Flow::Next);
        assert_eq!(c.pos.turn[1].rocks, 2);
    }

    /// `dazzling_catching_handler.rs` `init_effect_adds_catches_spp_teams`,
    /// `perfect_passing_handler.rs` `init_effect_adds_completion_spp_teams` (not held), and
    /// `step_prayer.rs` `a_roll_with_no_prayer_goes_to_the_next_step`: nothing held changes.
    #[test]
    fn the_spp_prayers_and_a_roll_without_a_prayer_change_nothing_held() {
        for r in [roll::PERFECT_PASSING, roll::DAZZLING_CATCHING, 0, 17] {
            let mut c = ctx();
            let before = c.pos.g;
            assert_eq!(run(&mut c, r, true), Flow::Next);
            assert!(c.pos.g == before && c.pos.turn == ctx().pos.turn, "{r}");
        }
    }

    /// A step without a team is unported; a second run of a prayer without a dialog does
    /// nothing (`apply_selection` defaults to nothing) and goes to the next step.
    #[test]
    fn a_step_without_a_team_is_unported_and_a_second_run_without_a_dialog_does_nothing() {
        let mut e = entry(roll::MOLES_UNDER_THE_PITCH, true);
        e.p[TEAM] = 0;
        crate::entry::assert_impossible(Flow::Unported, || start(&mut ctx(), &mut e, &mut Fx::new()));
        let mut e = entry(roll::MOLES_UNDER_THE_PITCH, true);
        e.p[FIRST_RUN] = 0;
        let mut c = ctx();
        assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Next);
        assert!(!c.pos.g.moles[0]);
    }

    use crate::pstate::{PState, STANDING};
    use crate::state::SkillSet;

    fn player(ma: i8, av: i8) -> PlayerData {
        PlayerData::new([ma, 3, 3, 4, av], SkillSet::EMPTY, crate::props::PropSet::EMPTY)
    }

    /// Player `s`'s count of skills he can learn (`Hires::trainable_slots`).
    /// (m37 lane T r16) The slot's Intensive Training count is `n`: his categories are the test
    /// code `0xB000 | n`, which [`test_count`] (the count maker of these tests) reads back.
    fn set_trainable<D: Dice>(c: &mut Ctx<D>, s: usize, n: u8) {
        crate::players::set_trainable_count(test_count);
        let mut r = *c.pos.players.raise();
        r.hires.trainable_slots[s] = n;
        r.hires.categories_slots[s] = 0xB000 | n as u16;
        c.pos.players.set_raise(r);
    }

    /// The count maker of these tests (one for the process: `set_trainable_count` takes the
    /// first): the categories `0xB000 | n` count `n`; 0x0A01 counts 3, 0x0A02 1 without Block.
    fn test_count(s: &SkillSet, c: u16) -> u8 {
        match c {
            0x0A01 => 3,
            0x0A02 => u8::from(!s.has(SkillId::Block)),
            c if c & 0xFF00 == 0xB000 => (c & 0xFF) as u8,
            _ => 99,
        }
    }

    /// A pre-game: `n` players a team, all reserves with MA 6 and AV 8.
    fn pregame(n: u8) -> Ctx<SeededDice> {
        let mut c = ctx();
        c.pos.g.team_players = [n, n];
        for t in 0..2 {
            for i in 0..n as usize {
                let s = t * TEAM_SLOTS + i;
                c.pos.players[s] = player(6, 8);
                c.pos.board.set_state(s as Slot, PState(RESERVE));
            }
        }
        c
    }

    /// The engine's `PlayerSelector::select_players` on the same collections stream.
    fn reference_draw(dice: &mut SeededDice, mut list: std::vec::Vec<Slot>, n: usize) -> std::vec::Vec<Slot> {
        let mut out = std::vec::Vec::new();
        let mut i = 0;
        while i < n.min(list.len()) {
            collections_shuffle(&mut list[..], dice);
            out.push(list.remove(0));
            i += 1;
        }
        out
    }

    fn with_skill(p: &PlayerData, k: SkillId) -> bool {
        p.has_skill(k)
    }

    /// bb2025 `player_selector.rs` `selects_reserve_regular_player`, `excludes_non_reserve_player`,
    /// `excludes_star_players`; `stiletto_handler.rs` `init_effect_selects_from_own_team`;
    /// `prayer_player_effect.rs` `stiletto_grants_stab_skill`: one reserve of the praying team
    /// that is no star gains Stab, drawn as the engine draws him.
    #[test]
    fn stiletto_gives_stab_to_one_drawn_own_reserve() {
        let mut c = pregame(5);
        c.pos.board.set_state(1, PState(STANDING));
        c.pos.players[2].star = true;
        let mut dice = c.dice;
        let want = reference_draw(&mut dice, std::vec![0, 3, 4], 1);
        assert_eq!(run(&mut c, roll::STILETTO, true), Flow::Next);
        let stabbed: std::vec::Vec<Slot> = (0..SLOTS as Slot).filter(|s| with_skill(&c.pos.players[*s as usize], SkillId::Stab)).collect();
        assert_eq!(stabbed, want);
        assert_eq!(c.dice, dice);
        // Nobody eligible: wasted, nothing changes.
        let mut c = pregame(1);
        c.pos.players[0].star = true;
        let before = c.pos.players[0];
        assert_eq!(run(&mut c, roll::STILETTO, true), Flow::Next);
        assert_eq!(c.pos.players[0], before);
    }

    /// `greasy_cleats_handler.rs` `init_effect_selects_from_opponent_team`,
    /// `prayer_player_effect.rs` `greasy_cleats_reduces_movement_by_one` (the bb2025 limit 1 to
    /// 9 of `stat_limit`).
    #[test]
    fn greasy_cleats_takes_one_movement_from_one_opponent() {
        let mut c = pregame(3);
        assert_eq!(run(&mut c, roll::GREASY_CLEATS, true), Flow::Next);
        let slowed: std::vec::Vec<usize> = (0..SLOTS).filter(|s| c.pos.players[*s].stats[stat::MA] == 5).collect();
        assert_eq!(slowed.len(), 1);
        assert!(slowed[0] >= TEAM_SLOTS);
        assert_eq!(c.pos.players[slowed[0]].stats[stat::AV], 8);
        assert_eq!((limited(1, -1, 1, 9), limited(0, -1, 1, 9), limited(11, 1, 3, 11), limited(10, 1, 3, 11)), (1, 0, 11, 11));
    }

    /// bb2025 `bad_habits_handler.rs` `init_effect_selects_from_opponent_team`,
    /// `prayer_player_effect.rs` `bad_habits_grants_loner_with_2_value`: a **D3** on the main
    /// stream, then that many opponents without Loner gain Loner (2+).
    #[test]
    fn bad_habits_gives_loner_two_to_a_d3_of_opponents() {
        let mut c = pregame(6);
        let mut loner = *c.pos.players[TEAM_SLOTS].skills();
        loner.insert(SkillId::Loner);
        c.pos.players[TEAM_SLOTS].set_skills(loner);
        c.pos.players[TEAM_SLOTS].loner = 4;
        let mut dice = c.dice;
        let n = dice.d3(RollKind::Other) as usize;
        let want = reference_draw(&mut dice, (TEAM_SLOTS as Slot + 1..TEAM_SLOTS as Slot + 6).collect(), n);
        assert_eq!(run(&mut c, roll::BAD_HABITS, true), Flow::Next);
        let mut got: std::vec::Vec<Slot> = (0..SLOTS as Slot).filter(|s| c.pos.players[*s as usize].loner == 2).collect();
        let mut want_sorted = want.clone();
        want_sorted.sort();
        got.sort();
        assert_eq!(got, want_sorted);
        assert!(got.iter().all(|s| with_skill(&c.pos.players[*s as usize], SkillId::Loner)));
        assert_eq!(c.pos.players[TEAM_SLOTS].loner, 4);
    }

    /// bb2025 `iron_man_handler.rs` `init_effect_excludes_players_with_armour_already_at_11`,
    /// `init_effect_selects_only_eligible_armour_player_from_mixed_pool`,
    /// `init_effect_grants_av_bonus_to_reserve_player`; `step_prayer.rs`
    /// `player_choice_is_stored_and_the_second_run_ends_the_step`: the dialog when a player
    /// qualifies, wasted otherwise; the chosen player gains AV + 1.
    #[test]
    fn iron_man_asks_for_a_player_and_gives_him_armour() {
        let mut c = pregame(1);
        c.pos.players[0].stats[stat::AV] = 11;
        assert_eq!(run(&mut c, roll::IRON_MAN, true), Flow::Next);
        let mut c = pregame(2);
        c.pos.players[0].stats[stat::AV] = 11;
        let mut e = entry(roll::IRON_MAN, true);
        assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert_eq!(e.p[FIRST_RUN], 0);
        // Another dialog's answer, or one for another mode, is not this step's.
        assert_eq!(command(&mut c, &mut e, &Action::new(act::PRAYER_CHOICE, 1, mode::KNUCKLE_DUSTERS), &mut Fx::new()), Flow::Unported);
        assert_eq!(command(&mut c, &mut e, &Action::new(act::PRAYER_CHOICE, 1, mode::IRON_MAN), &mut Fx::new()), Flow::Next);
        assert_eq!((c.pos.players[1].stats[stat::AV], e.p[PLAYER]), (9, 2));
        // No player chosen: nothing.
        let mut c = pregame(2);
        let mut e = entry(roll::IRON_MAN, true);
        assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        let before = *c.pos.players;
        assert_eq!(command(&mut c, &mut e, &Action::new(act::PRAYER_CHOICE, NO_PLAYER, mode::IRON_MAN), &mut Fx::new()), Flow::Next);
        assert!(*c.pos.players == before);
    }

    /// bb2025 `knuckle_dusters_handler.rs` `init_effect_grants_mighty_blow_to_reserve_player`
    /// (the dialog offers the players without Mighty Blow).
    #[test]
    fn knuckle_dusters_gives_mighty_blow_to_the_chosen_player() {
        let mut c = pregame(1);
        let mut mb = SkillSet::EMPTY;
        mb.insert(SkillId::MightyBlow);
        c.pos.players[0].set_skills(mb);
        assert_eq!(run(&mut c, roll::KNUCKLE_DUSTERS, true), Flow::Next);
        let mut c = pregame(2);
        let mut e = entry(roll::KNUCKLE_DUSTERS, false);
        assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        let s = TEAM_SLOTS as i16 + 1;
        assert_eq!(command(&mut c, &mut e, &Action::new(act::PRAYER_CHOICE, s, mode::KNUCKLE_DUSTERS), &mut Fx::new()), Flow::Next);
        let p = &c.pos.players[s as usize];
        assert!(p.has_skill(SkillId::MightyBlow) && p.mighty_blow == 1);
    }

    /// bb2025 `blessed_statue_of_nuffle_handler.rs`
    /// `init_effect_opens_a_dialog_and_apply_selection_grants_pro`,
    /// `with_nobody_eligible_the_prayer_is_wasted`, and
    /// `blessing_of_nuffle_grants_pro_to_a_random_player_without_a_dialog` (from the revision
    /// PRAYER_BLESSING_OF_NUFFLE).
    #[test]
    fn roll_eight_is_the_statue_dialog_or_the_blessing_by_revision() {
        let mut c = pregame(2);
        let mut e = entry(roll::BLESSED_STATUE_OF_NUFFLE, true);
        assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert_eq!(command(&mut c, &mut e, &Action::new(act::PRAYER_CHOICE, 0, mode::BLESSED_STATUE_OF_NUFFLE), &mut Fx::new()), Flow::Next);
        assert!(c.pos.players[0].has_skill(SkillId::Pro) && !c.pos.players[1].has_skill(SkillId::Pro));
        let mut c = pregame(1);
        let mut pro = SkillSet::EMPTY;
        pro.insert(SkillId::Pro);
        c.pos.players[0].set_skills(pro);
        assert_eq!(run(&mut c, roll::BLESSED_STATUE_OF_NUFFLE, true), Flow::Next);
        let mut c = pregame(3);
        c.pos.g.pregame.flags |= pg::BLESSING_OF_NUFFLE;
        assert_eq!(run(&mut c, roll::BLESSED_STATUE_OF_NUFFLE, true), Flow::Next);
        assert_eq!((0..SLOTS).filter(|s| c.pos.players[*s].has_skill(SkillId::Pro)).count(), 1);
        // The blessing shows no dialog: a player choice at its second run is not its.
        let mut e = entry(roll::BLESSED_STATUE_OF_NUFFLE, true);
        e.p[FIRST_RUN] = 0;
        assert_eq!(command(&mut c, &mut e, &Action::new(act::PRAYER_CHOICE, 0, mode::BLESSED_STATUE_OF_NUFFLE), &mut Fx::new()), Flow::Next);
    }

    /// mixed `intensive_training_handler.rs` `a_player_with_nothing_to_learn_reports_the_prayer_wasted`,
    /// `the_dialog_names_the_player_this_prayer_picked`, `apply_skill_selection_grants_the_chosen_skill`:
    /// the drawn player is kept and the chosen skill added; nothing to learn wastes the prayer;
    /// (m37 lane T r16) a short list is the dialog (the count is made from the player).
    #[test]
    fn intensive_training_asks_the_drawn_player_for_a_skill() {
        let mut c = pregame(1);
        set_trainable(&mut c, 0, 0);
        let mut e = entry(roll::INTENSIVE_TRAINING, true);
        assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Next);
        assert_eq!(e.p[PLAYER], 0);
        let mut c = pregame(1);
        set_trainable(&mut c, 0, 3);
        let mut e = entry(roll::INTENSIVE_TRAINING, true);
        assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert_eq!(e.p[PLAYER], 1);
        let mut c = pregame(3);
        for s in 0..3 {
            set_trainable(&mut c, s, 20);
        }
        let mut dice = c.dice;
        let want = reference_draw(&mut dice, std::vec![0, 1, 2], 1)[0];
        let mut e = entry(roll::INTENSIVE_TRAINING, true);
        assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert_eq!(e.p[PLAYER], want as i16 + 1);
        assert_eq!(command(&mut c, &mut e, &Action::new(act::SELECT_SKILL, SkillId::Block as i16, 0), &mut Fx::new()), Flow::Next);
        assert!(c.pos.players[want as usize].has_skill(SkillId::Block));
        assert_eq!(e.p[SKILL], SkillId::Block as i16 + 1);
        // (m37 round 11) Leap for a player with Very Long Legs (a mercenary hired with it): the
        // trained skill is recorded and ranks last in the free jump skills' order (engine
        // `Player::all_skill_ids`: the temporary skills last). Unknown temporaries: unported,
        // nothing changes.
        for known in [true, false] {
            let mut c = pregame(1);
            set_trainable(&mut c, 0, 20);
            let mut e = entry(roll::INTENSIVE_TRAINING, true);
            assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
            let s = (e.p[PLAYER] - 1) as usize;
            let mut vll = c.pos.players[s];
            let mut ks = *vll.skills();
            ks.insert(SkillId::VeryLongLegs);
            vll.set_skills(ks);
            c.pos.players[s] = vll;
            let mut r = *c.pos.players.raise();
            if known {
                r.zap_plain |= 1 << s;
            } else {
                r.zap_plain &= !(1 << s);
                r.temps[s] = 0;
            }
            c.pos.players.set_raise(r);
            let held = e;
            let flow = command(&mut c, &mut e, &Action::new(act::SELECT_SKILL, SkillId::Leap as i16, 0), &mut Fx::new());
            // (m37 r14) Known temporaries or not, the order is held (`Raise::jump`).
            let _ = (known, held);
            assert_eq!(flow, Flow::Next);
            assert!(c.pos.players[s].has_skill(SkillId::Leap));
            assert_eq!(c.pos.players.skill_before(s as Slot, SkillId::VeryLongLegs, SkillId::Leap), Some(true));
        }
        // (m37 round 10) Animosity, Hatred and Working in Tandem with their "0": Animosity rolls
        // for every catcher (his own value is "all"), the others read nothing new.
        for (k, all) in [(SkillId::Animosity, true), (SkillId::Hatred, false), (SkillId::WorkingInTandem, false)] {
            let mut c = pregame(1);
            set_trainable(&mut c, 0, 20);
            let mut e = entry(roll::INTENSIVE_TRAINING, true);
            assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
            let s = (e.p[PLAYER] - 1) as usize;
            let before = c.pos.players[s];
            assert_eq!(command(&mut c, &mut e, &Action::new(act::SELECT_SKILL, k as i16, 0), &mut Fx::new()), Flow::Next);
            let p = c.pos.players[s];
            assert!(p.has_skill(k));
            assert_eq!((p.animosity_all, p.animosity, p.hatred, p.hates, p.tandem), (all, before.animosity, before.hatred, before.hates, before.tandem));
        }
        let mut c = pregame(1);
        set_trainable(&mut c, 0, 20);
        let mut e = entry(roll::INTENSIVE_TRAINING, true);
        assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        // Mighty Blow learnt has its default value.
        assert_eq!(command(&mut c, &mut e, &Action::new(act::SELECT_SKILL, SkillId::MightyBlow as i16, 0), &mut Fx::new()), Flow::Next);
        assert_eq!(c.pos.players[0].mighty_blow, 1);
    }

    /// (m38) A SELECT_SKILL at Intensive Training naming a skill the drawn player has: the Java
    /// dialog never offers it (mixed/prayers/IntensiveTrainingHandler.createDialog :32-37), the
    /// step refuses it (class d, no debug assert: `legal()` and the oracle try every skill, and
    /// the m38 debug sets panicked on the old assert), and neither list holds it. Every other
    /// skill is answered without a panic, in debug and in release.
    #[test]
    fn intensive_training_refuses_a_skill_the_player_has() {
        let mut c = pregame(1);
        set_trainable(&mut c, 0, 20);
        let mut e = entry(roll::INTENSIVE_TRAINING, true);
        assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        let s = (e.p[PLAYER] - 1) as usize;
        let mut p = c.pos.players[s];
        let mut ks = *p.skills();
        ks.insert(SkillId::Block);
        p.set_skills(ks);
        c.pos.players[s] = p;
        for k in SkillId::ALL {
            let mut c2 = Ctx { pos: c.pos, dice: c.dice.clone(), path: c.path };
            let mut e2 = e;
            let flow = command(&mut c2, &mut e2, &Action::new(act::SELECT_SKILL, k as i16, 0), &mut Fx::new());
            if k == SkillId::Block {
                assert_eq!(flow, Flow::Unported);
            } else {
                assert!(matches!(flow, Flow::Next | Flow::Unported), "{k:?} {flow:?}");
            }
        }
        let block = Action::new(act::SELECT_SKILL, SkillId::Block as i16, 0);
        let m = crate::machine::Machine::at_decision(crate::stack::Stack::new(), e);
        let lists = std::thread::scope(|sc| {
            std::thread::Builder::new()
                .stack_size(64 << 20)
                .spawn_scoped(sc, || {
                    let mut out = std::vec::Vec::new();
                    for oracle in [false, true] {
                        let mut buf = std::boxed::Box::new(crate::legal::LegalBuf::new());
                        let mut sc = std::boxed::Box::new(crate::legal::Scratch::new());
                        sc.oracle = oracle;
                        assert_eq!(crate::legal::legal(&m, &c, &mut buf, &mut sc), crate::legal::Status::Listed);
                        let l: std::vec::Vec<Action> = buf.as_slice().iter().map(|&x| crate::legal::decode(x, &buf)).collect();
                        out.push(l);
                    }
                    out
                })
                .unwrap()
                .join()
                .unwrap()
        });
        for l in &lists {
            assert!(!l.contains(&block), "{l:?}");
            assert!(l.iter().any(|a| a.kind == act::SELECT_SKILL), "{l:?}");
        }
    }

    /// m37 round 10: with the player's categories known and a count maker, the Intensive
    /// Training count is made from him as he is (`eligible_skills` reads his temporary skills):
    /// a short list with something temporary is the dialog, an empty one wastes the prayer.
    /// (m37 lane T r16) Categories not known or a temporary property: impossible (class a).
    #[test]
    fn intensive_training_counts_the_player_as_he_is() {
        use crate::players::CATEGORIES_UNKNOWN;
        crate::players::set_trainable_count(test_count);
        let cats = |c: &mut Ctx<SeededDice>, v: u16| {
            let mut r = *c.pos.players.raise();
            r.hires.categories_slots = [v; SLOTS];
            c.pos.players.set_raise(r);
        };
        // The live count 3 (whatever the stored count): the dialog.
        let mut c = pregame(1);
        set_trainable(&mut c, 0, 3);
        cats(&mut c, 0x0A01);
        let mut e = entry(roll::INTENSIVE_TRAINING, true);
        assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        assert_eq!(e.p[PLAYER], 1);
        // The live count 0 (he holds Block now): wasted, whatever the stored count says.
        let mut c = pregame(1);
        set_trainable(&mut c, 0, 20);
        cats(&mut c, 0x0A02);
        let mut b = c.pos.players[0];
        let mut ks = *b.skills();
        ks.insert(SkillId::Block);
        b.set_skills(ks);
        c.pos.players[0] = b;
        let mut e = entry(roll::INTENSIVE_TRAINING, true);
        assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Next);
        assert_eq!(e.p[PLAYER], 0);
        // (m37 r14) A Dodgy Snack or the Baleful Hex of his: the live count (stats, a property
        // no eligibility reads).
        for kind in [crate::state::ov::SNACK, crate::state::ov::HEX] {
            let mut c = pregame(1);
            set_trainable(&mut c, 0, 3);
            cats(&mut c, 0x0A01);
            assert!(c.pos.g.overlay.add(0, kind, 0));
            assert_eq!(run(&mut c, roll::INTENSIVE_TRAINING, true), Flow::Continue);
        }
        // Categories not known, or a temporary property (Incorporeal's grant): impossible.
        let mut c = pregame(1);
        set_trainable(&mut c, 0, 3);
        cats(&mut c, CATEGORIES_UNKNOWN);
        crate::entry::assert_impossible(Flow::Unported, || run(&mut c, roll::INTENSIVE_TRAINING, true));
        let mut c = pregame(1);
        set_trainable(&mut c, 0, 3);
        let p = c.pos.players[0];
        c.pos.players[0] = crate::players::tracked_enhancement(&p, SkillId::Incorporeal).unwrap();
        crate::entry::assert_impossible(Flow::Unported, || run(&mut c, roll::INTENSIVE_TRAINING, true));
    }

    /// `IntensiveTrainingHandler::apply_skill_selection` with Dirty Player (m37s_argue seeds
    /// 78437, 78477): the grant carries "0", which bb2025 never reads (`bb2025/DirtyPlayer.java`:
    /// static +1 on armour and injury), so the player simply has the skill.
    #[test]
    fn intensive_training_teaches_dirty_player() {
        let mut c = pregame(1);
        set_trainable(&mut c, 0, 20);
        let mut e = entry(roll::INTENSIVE_TRAINING, true);
        assert_eq!(start(&mut c, &mut e, &mut Fx::new()), Flow::Continue);
        let s = (e.p[PLAYER] - 1) as usize;
        assert!(!c.pos.players[s].has_skill(SkillId::DirtyPlayer));
        assert_eq!(command(&mut c, &mut e, &Action::new(act::SELECT_SKILL, SkillId::DirtyPlayer as i16, 0), &mut Fx::new()), Flow::Next);
        assert!(c.pos.players[s].has_skill(SkillId::DirtyPlayer));
        assert_eq!(e.p[SKILL], SkillId::DirtyPlayer as i16 + 1);
    }
}
