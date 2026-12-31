//! The stalling rock (StepStallingPlayer at the end of an action, StepForgoneStalling at the end
//! of the turn) and what follows it, the fast core against the engine (oracle cert13 41edb3d1d),
//! one input at a time. At head (engine 0764211c5, head StallingExtension.java:138-141) the rock
//! publishes DROP_PLAYER_CONTEXT and bypasses Steady Footing, also for a Steady Footing staller in
//! his own activation (seed 9904092, the case that first showed the question).
//!
//! The scene is a played game's board at an activation prompt with one player of the acting
//! team moved, with the ball, to a square where the engine's `is_considered_stalling` holds.
//! Each test changes one input of that scene and runs both engines' steps on the same seed: the
//! d6 and the dice after it, the context published (its kind), and whether Steady Footing is
//! asked (only a STEADY_FOOTING_CONTEXT reaches the step).

use crate::convert::{position_of, SlotMap};
use crate::harness::{new_oracle_game, AgentKind, Player};
use ffb_engine::step::bb2025::shared::stalling_extension::StallingExtension;
use ffb_engine::step::bb2025::shared::step_forgone_stalling::StepForgoneStalling;
use ffb_engine::step::bb2025::shared::step_stalling_player::StepStallingPlayer;
use ffb_engine::step::bb2025::shared::step_steady_footing::StepSteadyFooting;
use ffb_engine::step::{Step, StepParameter};
use ffb_fast::board::Slot;
use ffb_fast::dice::{Dice, SeededDice};
use ffb_fast::enums::{ParamKey, StepId};
use ffb_fast::machine::{Flow, Fx, Param};
use ffb_fast::rules::Ctx;
use ffb_fast::stack::Entry;
use ffb_fast::steps::{forgone_stalling, stalling_player, steady_footing};
use ffb_model::enums::{ApothecaryMode, PlayerAction, PlayerState, SkillId, TurnMode, PS_MOVING, PS_PRONE, PS_STANDING, PS_STUNNED};
use ffb_model::model::game::Game;
use ffb_model::model::skill_def::SkillWithValue;
use ffb_model::types::FieldCoordinate;
use ffb_model::util::rng::GameRng;

/// A played game at an activation prompt of a regular turn, with a player of the acting team
/// (the staller) moved with the ball to a square where the engine says he is stalling. The
/// staller's id and the slot map.
fn scene() -> (Game, String, SlotMap) {
    thread_local! {
        static SCENE: std::cell::RefCell<Option<(Game, String, SlotMap)>> = const { std::cell::RefCell::new(None) };
    }
    SCENE.with(|s| s.borrow_mut().get_or_insert_with(played_scene).clone())
}

fn played_scene() -> (Game, String, SlotMap) {
    let mut g = new_oracle_game(5, "human", "orc");
    let mut p = Player::new(AgentKind::Random, 5);
    let mut seen = 0;
    while !g.is_finished() && g.current_prompt().is_some() {
        let at_activation = matches!(g.current_prompt(), Some(ffb_model::prompts::AgentPrompt::ActivatePlayer { .. }));
        if at_activation && g.game.turn_mode == TurnMode::Regular {
            seen += 1;
            if seen >= 3 {
                let game = &g.game;
                let home = game.home_playing;
                let team = if home { &game.team_home } else { &game.team_away };
                for pl in &team.players {
                    let standing = game.field_model.player_state(&pl.id).is_some_and(|s| s.base() == PS_STANDING && s.is_active());
                    if !standing || game.field_model.player_coordinate(&pl.id).is_none_or(|c| !c.is_on_pitch()) {
                        continue;
                    }
                    for y in 0..15 {
                        for d in 2..=5 {
                            let to = FieldCoordinate::new(if home { 25 - d } else { d }, y);
                            if game.field_model.player_at(to).is_some() {
                                continue;
                            }
                            let mut moved = game.clone();
                            moved.field_model.set_player_coordinate(&pl.id, to);
                            moved.field_model.ball_coordinate = Some(to);
                            moved.field_model.ball_in_play = true;
                            moved.field_model.ball_moving = false;
                            if StallingExtension::new().is_considered_stalling(&moved, &pl.id) {
                                let map = SlotMap::of(&moved).unwrap();
                                return (moved, pl.id.clone(), map);
                            }
                        }
                    }
                }
            }
        }
        let side = g.active_side();
        let action = p.act(&g);
        if g.apply(side, action).is_err() {
            break;
        }
    }
    panic!("no stalling scene");
}

/// One input of the scene.
#[derive(Clone, Copy, Debug)]
struct Case {
    /// The staller's state base (PS_*), active.
    base: u32,
    /// The action of the acting player; `None`: no acting player.
    action: Option<PlayerAction>,
    /// The staller is the acting player (else a team-mate is).
    staller_acts: bool,
    /// The ball is on the staller's square (else it lies two squares away).
    carries: bool,
    /// `game.stalling` (StepInitSelecting found him stalling at the activation).
    flagged: bool,
    steady_footing: bool,
    turn_nr: i32,
    turn_mode: TurnMode,
    /// The staller stands in the end zone he attacks (a touchdown).
    scored: bool,
}

const BASE: Case = Case {
    base: PS_MOVING,
    action: Some(PlayerAction::Move),
    staller_acts: true,
    carries: true,
    flagged: true,
    steady_footing: true,
    turn_nr: 1,
    turn_mode: TurnMode::Regular,
    scored: false,
};

/// The scene with `c` applied.
fn build(c: Case) -> (Game, String, SlotMap, Slot) {
    let (mut game, id, map) = scene();
    let home = game.home_playing;
    let at = game.field_model.player_coordinate(&id).unwrap();
    if c.scored {
        let end = FieldCoordinate::new(if home { 25 } else { 0 }, at.y);
        assert!(game.field_model.player_at(end).is_none());
        game.field_model.set_player_coordinate(&id, end);
        game.field_model.ball_coordinate = Some(end);
    }
    game.field_model.set_player_state(&id, PlayerState::new(c.base).change_active(true));
    if !c.carries {
        let away = FieldCoordinate::new(at.x, if at.y >= 2 { at.y - 2 } else { at.y + 2 });
        game.field_model.ball_coordinate = Some(away);
    }
    let team = if home { &mut game.team_home } else { &mut game.team_away };
    let mate = team.players.iter().find(|p| p.id != id).unwrap().id.clone();
    if c.steady_footing {
        team.players.iter_mut().find(|p| p.id == id).unwrap().extra_skills.push(SkillWithValue { skill_id: SkillId::SteadyFooting, value: None });
    }
    game.acting_player = Default::default();
    if let Some(a) = c.action {
        game.acting_player.set_player(if c.staller_acts { id.clone() } else { mate }, a);
    }
    game.stalling = c.flagged;
    game.turn_data_mut().turn_nr = c.turn_nr;
    game.turn_mode = c.turn_mode;
    let slot = map.slot(&id).unwrap() as Slot;
    (game, id, map, slot)
}

/// What one run of the stalling step and the Steady Footing step after it did.
#[derive(Debug, PartialEq, Eq)]
struct Outcome {
    /// The dice drawn by the stalling step.
    stalling_dice: u64,
    /// A context was published (the rock connected).
    rock: bool,
    /// It was a DROP_PLAYER_CONTEXT (head: the rock bypasses Steady Footing); else a
    /// STEADY_FOOTING_CONTEXT, run through StepSteadyFooting.
    drop: bool,
    /// Steady Footing asked the staller.
    asked: bool,
    /// The dice drawn by the Steady Footing step (0: no roll before the question).
    steady_dice: u64,
}

/// Both engines' StepStallingPlayer (`forgone`: StepForgoneStalling with CHECK_FORGO) then
/// StepSteadyFooting(HIT_PLAYER) with the published context, from `seed`.
fn run_both(c: Case, forgone: bool, seed: u64) -> (Outcome, Outcome) {
    let (game, _id, map, _slot) = build(c);
    let rev = &game.server_revision;
    assert!(rev.is_on(ffb_model::model::server_revision::sw::DWARFEN_GRIT));
    assert!(rev.is_on(ffb_model::model::server_revision::sw::STEADY_FOOTING_OWN_ACTIVATION));
    let pos = position_of(&game, &map).unwrap_or_else(|e| panic!("{c:?}: {e}"));

    // The engine.
    let mut eg = game.clone();
    let mut rng = GameRng::new(seed);
    let out = if forgone {
        let mut s = StepForgoneStalling::new();
        assert!(s.set_parameter(&StepParameter::CheckForgo(true)));
        s.start(&mut eg, &mut rng)
    } else {
        StepStallingPlayer::new().start(&mut eg, &mut rng)
    };
    let stalling_dice = rng.call_count;
    let ctx = out.published.iter().find_map(|p| match p {
        StepParameter::SteadyFootingContext(c) => Some(c.clone()),
        _ => None,
    });
    let dropped = out.published.iter().any(|p| matches!(p, StepParameter::DropPlayerContext(_)));
    let engine = match ctx {
        None => Outcome { stalling_dice, rock: dropped, drop: dropped, asked: false, steady_dice: 0 },
        Some(ctx) => {
            let mut s = StepSteadyFooting::new(String::new(), String::new());
            s.set_parameter(&StepParameter::ApothecaryMode(ApothecaryMode::HitPlayer));
            s.context = Some(ctx);
            let o = s.start(&mut eg, &mut rng);
            Outcome { stalling_dice, rock: true, drop: false, asked: o.prompt.is_some(), steady_dice: rng.call_count - stalling_dice }
        }
    };

    // The fast core.
    let mut fc = Ctx { pos, dice: SeededDice::new(seed), path: ffb_fast::geom::Path::EMPTY };
    let mut fx = Box::new(Fx::new());
    let flow = if forgone {
        let mut e = Entry::new(StepId::ForgoneStalling);
        forgone_stalling::set_param(&mut e, &Param { key: ParamKey::CheckForgo, v: 1 });
        forgone_stalling::start(&mut fc, &mut e, &mut fx)
    } else {
        stalling_player::start(&mut fc, &mut Entry::new(StepId::StallingPlayer), &mut fx)
    };
    assert_eq!(flow, Flow::Next, "{c:?}");
    assert!(!fc.pos.g.stalling || forgone);
    let stalling_dice = fc.dice.main_calls();
    let dropped = fx.last_published().is_some_and(|p| p.key == ParamKey::DropPlayerContext);
    let published = fx.last_published().filter(|p| p.key == ParamKey::SteadyFootingContext);
    let fast = match published {
        None => Outcome { stalling_dice, rock: dropped, drop: dropped, asked: false, steady_dice: 0 },
        Some(p) => {
            let mut e = Entry::new(StepId::SteadyFooting);
            steady_footing::set_param(&mut e, &Param { key: ParamKey::ApothecaryMode, v: ApothecaryMode::HitPlayer as i32 });
            steady_footing::set_param(&mut e, &Param { key: ParamKey::SteadyFootingContext, v: p.v });
            let flow = steady_footing::start(&mut fc, &mut e, &mut Box::new(Fx::new()));
            Outcome { stalling_dice, rock: true, drop: false, asked: flow == Flow::Continue, steady_dice: fc.dice.main_calls() - stalling_dice }
        }
    };
    (engine, fast)
}

/// The seeds of a case: enough that the d6 hits and misses (turn 1 always hits).
const SEEDS: std::ops::Range<u64> = 0..12;

/// Runs `c` on [`SEEDS`], asserts both engines agree, and returns how often the rock connected
/// and how often Steady Footing was asked.
fn agree(c: Case, forgone: bool) -> (u32, u32) {
    let (mut rocks, mut asked) = (0, 0);
    for seed in SEEDS {
        let (engine, fast) = run_both(c, forgone, seed);
        assert_eq!(fast, engine, "{c:?} forgone {forgone} seed {seed}");
        rocks += engine.rock as u32;
        asked += engine.asked as u32;
        // Head: every connecting rock is a DROP_PLAYER_CONTEXT (no STEADY_FOOTING_CONTEXT).
        assert_eq!(engine.rock, engine.drop, "{c:?} forgone {forgone} seed {seed}");
    }
    (rocks, asked)
}

/// The scene itself: a Steady Footing staller in his own (move) activation, turn 1: the rock
/// always connects (d6 >= 1) and is not asked (seed 9904092's case; head
/// StallingExtension.java:140-141 "getting hit by the rock is not part of the player's
/// activation").
#[test]
fn a_steady_footing_staller_in_his_own_activation_is_not_asked() {
    assert_eq!(agree(BASE, false), (SEEDS.end as u32, 0));
}

/// Input: the staller's state. Standing and moving: the rock, never a question; prone or
/// stunned: StepStallingPlayer handles no staller (no die).
#[test]
fn the_stallers_state() {
    for (base, rolls) in [(PS_STANDING, true), (PS_MOVING, true), (PS_PRONE, false), (PS_STUNNED, false)] {
        let (rocks, asked) = agree(Case { base, ..BASE }, false);
        assert_eq!((rocks > 0, asked), (rolls, 0), "base {base}");
    }
}

/// Input: the action kind. Move, pass, hand-off, their move forms, blitz and foul: the rule reads
/// no action, so each is handled alike.
#[test]
fn the_action_kind() {
    use PlayerAction as A;
    for a in [A::Move, A::Pass, A::PassMove, A::HandOver, A::HandOverMove, A::Blitz, A::BlitzMove, A::Foul, A::FoulMove] {
        let (rocks, asked) = agree(Case { action: Some(a), ..BASE }, false);
        assert_eq!((rocks, asked), (SEEDS.end as u32, 0), "{a:?}");
    }
}

/// Input: the acting player. A team-mate acting (the staller at the end of the turn,
/// StepForgoneStalling), or no acting player: the rock connects, no question.
#[test]
fn the_acting_player() {
    let (rocks, asked) = agree(Case { staller_acts: false, ..BASE }, true);
    assert_eq!((rocks, asked), (SEEDS.end as u32, 0));
    let (rocks, asked) = agree(Case { action: None, ..BASE }, true);
    assert_eq!((rocks, asked), (SEEDS.end as u32, 0));
    // StepStallingPlayer with no acting player handles nobody.
    assert_eq!(agree(Case { action: None, ..BASE }, false), (0, 0));
}

/// Input: StepForgoneStalling for the staller who is the acting player: not asked, as at the end
/// of his action.
#[test]
fn the_forgone_staller_who_acts() {
    assert_eq!(agree(BASE, true), (SEEDS.end as u32, 0));
}

/// Input: the ball. On the staller's square (he carries it) or two squares away (he got rid of
/// it): no die without it.
#[test]
fn the_ball() {
    assert_eq!(agree(Case { carries: false, ..BASE }, false), (0, 0));
    assert_eq!(agree(Case { carries: false, ..BASE }, true), (0, 0));
}

/// Input: the stalling flag (set at the activation). Without it StepStallingPlayer does
/// nothing; StepForgoneStalling does not read it.
#[test]
fn the_stalling_flag() {
    assert_eq!(agree(Case { flagged: false, ..BASE }, false), (0, 0));
    assert_eq!(agree(Case { flagged: false, ..BASE }, true), (SEEDS.end as u32, 0));
}

/// Input: Steady Footing. With or without the skill the rock drops him, no question.
#[test]
fn the_skill() {
    assert_eq!(agree(Case { steady_footing: false, ..BASE }, false), (SEEDS.end as u32, 0));
    assert_eq!(agree(BASE, false), (SEEDS.end as u32, 0));
}

/// Input: the turn number. The d6 hits on the turn number or more; after turn 6 no die.
#[test]
fn the_turn_number() {
    for turn_nr in 1..=8 {
        let (rocks, asked) = agree(Case { turn_nr, ..BASE }, false);
        assert_eq!(asked, 0, "turn {turn_nr}");
        if turn_nr > 6 {
            assert_eq!(rocks, 0);
        }
    }
}

/// Input: the turn mode. StepForgoneStalling needs a regular turn; in a blitz turn (Blitz!
/// kick-off) StepStallingPlayer throws as in a regular turn.
#[test]
fn the_turn_mode() {
    assert_eq!(agree(Case { turn_mode: TurnMode::Blitz, ..BASE }, true), (0, 0));
    assert_eq!(agree(Case { turn_mode: TurnMode::Blitz, ..BASE }, false), (SEEDS.end as u32, 0));
}

/// Input: a touchdown. A staller in the end zone he attacks is not handled.
#[test]
fn the_touchdown() {
    assert_eq!(agree(Case { scored: true, ..BASE }, false), (0, 0));
}
