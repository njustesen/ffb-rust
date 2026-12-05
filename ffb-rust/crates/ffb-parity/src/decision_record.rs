//! The roster and state parts of a decision record (ml/game_bc). Shared by both binaries so the
//! training data (`ffb-replay decisions`, human decisions from replays) and the model agent's
//! requests (`ffb-parity --arena`) go through the same code and carry the same fields: one
//! feature path for training and play. Rust-only tooling: no Java counterpart.

use ffb_model::factory::skill_factory::SkillFactory;
use ffb_model::model::game::Game;
use ffb_model::model::player::Player;
use ffb_model::types::FieldCoordinate;
use serde_json::{json, Value};

pub fn on_pitch(c: FieldCoordinate) -> bool {
    c.x >= 0 && c.x < 26 && c.y >= 0 && c.y < 15
}

/// The legal set of a move decision: `[x, y, p_safest]`, or `[x, y, p_safest, p_shortest]` where
/// a shorter but riskier route exists (then "shortest route" is a second action on that square).
pub fn reach_json(legal: &[crate::mde::Reach]) -> Value {
    let round = |p: f64| (p * 1000.0).round() / 1000.0;
    Value::Array(
        legal
            .iter()
            .map(|r| match r.short {
                Some(s) => json!([r.at.x, r.at.y, round(r.safe.prob), round(s.prob)]),
                None => json!([r.at.x, r.at.y, round(r.safe.prob)]),
            })
            .collect(),
    )
}

pub fn adjacent(a: FieldCoordinate, b: FieldCoordinate) -> bool {
    (a.x - b.x).abs() <= 1 && (a.y - b.y).abs() <= 1 && a != b
}

pub fn skill_names(game: &Game, skills: impl Iterator<Item = ffb_model::enums::SkillId>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for id in skills {
        let name = SkillFactory::name_in(game.rules, id).map_or_else(|| format!("{id:?}"), str::to_string);
        if !out.contains(&name) {
            out.push(name);
        }
    }
    out.sort();
    out
}

/// The special activations the policy knows, by category: (category, the engine's declaration,
/// the Java action name in a replay's playerAction report).
pub const SPECIALS: [(&str, ffb_engine::action::PlayerActionChoice, &str); 6] = [
    ("GAZE", ffb_engine::action::PlayerActionChoice::HypnoticGaze, "GAZE_MOVE"),
    ("SECURE", ffb_engine::action::PlayerActionChoice::SecureTheBall, "SECURE_THE_BALL"),
    ("STAB", ffb_engine::action::PlayerActionChoice::Stab, "STAB"),
    ("VOMIT", ffb_engine::action::PlayerActionChoice::ProjectileVomit, "PROJECTILE_VOMIT"),
    ("FIRE", ffb_engine::action::PlayerActionChoice::BreatheFire, "BREATHE_FIRE"),
    ("CHAINSAW", ffb_engine::action::PlayerActionChoice::Chainsaw, "CHAINSAW"),
];

/// The special attacks on an adjacent opponent, which share one layer of the policy: no player
/// in the data has two of them. Should one have, the first in this order is the one offered.
pub const ATTACKS: [&str; 5] = ["GAZE", "STAB", "VOMIT", "FIRE", "CHAINSAW"];

/// Opponents of `id`'s team standing next to `at` that can be blocked.
pub fn adjacent_blockable(game: &Game, id: &str, at: FieldCoordinate) -> Vec<String> {
    let home = game.team_home.has_player(id);
    let fm = &game.field_model;
    ordered(game)
        .into_iter()
        .filter(|(p, p_home)| {
            *p_home != home
                && matches!((fm.player_coordinate(&p.id), fm.player_state(&p.id)),
                    (Some(c), Some(s)) if on_pitch(c) && adjacent(c, at) && matches!(s.base(), 0x01 | 0x02 | 0x0c))
        })
        .map(|(p, _)| p.id.clone())
        .collect()
}

/// The activations open to the side whose turn it is: (player id, action categories). ONE
/// definition for the training records and for the model agent's requests, so the legal marks
/// the network sees in play are the ones it was trained with.
///   MOVE                          every active player standing or prone on the pitch
///   BLOCK                         standing, next to an opponent that can be blocked
///   BLITZ / PASS / HANDOFF / FOUL while the turn has not used that action -- for every player:
///                                 the action is declared first and carried out during the move
///   GAZE, SECURE, STAB, VOMIT,    where the engine offers the special action
///   FIRE, CHAINSAW                (`legal_activate_player_actions`: skill, target, not used)
pub fn turn_options(game: &Game) -> Vec<(String, Vec<&'static str>)> {
    use ffb_engine::action::Action;
    use ffb_engine::legal_actions::{legal_activate_player_actions, TeamSide};
    use ffb_model::enums::{PS_PRONE, PS_STANDING};
    let home = game.home_playing;
    let td = game.turn_data();
    let offered = legal_activate_player_actions(game, if home { TeamSide::Home } else { TeamSide::Away });
    let mut out = Vec::new();
    for (p, p_home) in ordered(game) {
        if p_home != home {
            continue;
        }
        let (Some(c), Some(s)) = (game.field_model.player_coordinate(&p.id), game.field_model.player_state(&p.id)) else { continue };
        if !on_pitch(c) || !s.is_active() {
            continue;
        }
        let base = s.base();
        if base != PS_STANDING && base != PS_PRONE {
            continue;
        }
        let mut cats = vec!["MOVE"];
        // a prone player blocks only with Jump Up (the client's `isBlockActionAvailable`)
        let np = |prop| p.has_skill_property(prop);
        let jump_up = base == PS_PRONE
            && np(ffb_model::model::property::named_properties::NamedProperties::CAN_STAND_UP_FOR_FREE)
            && !np(ffb_model::model::property::named_properties::NamedProperties::PREVENT_REGULAR_BLOCK_ACTION)
            && game.turn_mode != ffb_model::enums::TurnMode::Blitz;
        if (base == PS_STANDING || jump_up) && !adjacent_blockable(game, &p.id, c).is_empty() {
            cats.push("BLOCK");
        }
        for (used, cat) in [(td.blitz_used, "BLITZ"), (td.pass_used, "PASS"), (td.hand_over_used, "HANDOFF"), (td.foul_used, "FOUL")] {
            if !used {
                cats.push(cat);
            }
        }
        // Secure the Ball (bb2025) is declared like a blitz, by a player who then walks to the loose
        // ball; the engine's own list offers it only on the ball's square (the parity harness)
        let fm = &game.field_model;
        if game.rules == ffb_model::enums::Rules::Bb2025
            && fm.ball_in_play
            && fm.ball_moving
            && fm.ball_coordinate.is_some_and(on_pitch)
            && !td.secure_the_ball_used
            && !p.has_skill_property(ffb_model::model::property::named_properties::NamedProperties::PREVENT_SECURE_THE_BALL_ACTION)
        {
            cats.push("SECURE");
        }
        for (cat, choice, _) in SPECIALS {
            if cat == "SECURE" {
                continue;
            }
            if offered.iter().any(|a| matches!(a, Action::ActivatePlayer { player_id, player_action, .. } if *player_id == p.id && *player_action == choice)) {
                cats.push(cat);
            }
        }
        // bb2020 (a few replays are): a prone player may declare a gaze and stands up first; the
        // engine's own list stops at standing players. bb2025 allows it only by game option.
        if base == PS_PRONE
            && (game.rules != ffb_model::enums::Rules::Bb2025 || game.options.is_enabled("allowSpecialActionsFromProne"))
            && !cats.contains(&"GAZE")
            && game.turn_mode != ffb_model::enums::TurnMode::Blitz
            && p.has_unused_skill_with_property(ffb_model::model::property::named_properties::NamedProperties::INFLICTS_CONFUSION)
        {
            cats.push("GAZE");
        }
        cats.extend(more_options(game, p, c, s));
        // the extra move at a kick-off or against a pass (On the Ball, Kick-Off Return, Pass
        // Block): the players the game left active may move, nothing else
        if matches!(game.turn_mode, ffb_model::enums::TurnMode::KickoffReturn | ffb_model::enums::TurnMode::PassBlock) {
            cats = vec!["MOVE"];
        }
        out.push((p.id.clone(), cats));
    }
    out
}

/// The rarer activations (bb2025), after the client's own rules (`SelectLogicModule.actionContext`
/// and the `LogicModule.is...ActionAvailable` it calls), for a player of the side whose turn it is:
///   TTM / KTM   Throw / Kick Team-Mate, declared in its move form
///   BOMB        throw a bomb                   MULTI   Multiple Block
///   PUNT        Punt, declared in its move form CHOMP   Chomp (Monstrous Mouth)
///   CONFUSION   "Recover": the activation alone, to roll off confusion or a gaze
///   FORGO       forgo the activation (only while the stalling check is on)
fn more_options(game: &Game, p: &Player, at: FieldCoordinate, s: ffb_model::enums::PlayerState) -> Vec<&'static str> {
    use ffb_mechanics::ttm_mechanic::TtmMechanic as _;
    use ffb_model::enums::TurnMode;
    use ffb_model::model::property::named_properties::NamedProperties as NP;
    use ffb_model::util::util_cards::UtilCards;
    use ffb_model::util::util_player::UtilPlayer;
    let mut cats = Vec::new();
    if game.rules != ffb_model::enums::Rules::Bb2025 {
        return cats;
    }
    let td = game.turn_data();
    let home = game.team_home.has_player(&p.id);
    let (team, foes) = if home { (&game.team_home, &game.team_away) } else { (&game.team_away, &game.team_home) };
    let fm = &game.field_model;
    let ttm = ffb_mechanics::bb2025::ttm_mechanic::TtmMechanic::new();
    let mate_on_pitch = |kick: bool| {
        team.players.iter().any(|m| {
            m.id != p.id && fm.player_coordinate(&m.id).is_some_and(on_pitch) && if kick { ttm.can_be_kicked(game, m) } else { ttm.can_be_thrown(game, m) }
        })
    };
    if ttm.is_ttm_available(td)
        && !p.has_skill_property_in(game.rules, NP::PREVENT_THROW_TEAM_MATE_ACTION)
        && ttm.can_throw(game, p)
        && mate_on_pitch(false)
        && (s.is_able_to_move() || !throwable_mates(game, &p.id, false).is_empty())
    {
        cats.push("TTM");
    }
    if ttm.is_ktm_available(td)
        && !p.has_skill_property_in(game.rules, NP::PREVENT_KICK_TEAM_MATE_ACTION)
        && p.has_skill_property_in(game.rules, NP::CAN_KICK_TEAM_MATES)
        && mate_on_pitch(true)
        && (s.is_able_to_move() || !throwable_mates(game, &p.id, true).is_empty())
    {
        cats.push("KTM");
    }
    if game.turn_mode != TurnMode::Blitz && !td.bomb_used && !s.is_prone_or_stunned() && p.has_skill_property_in(game.rules, NP::ENABLE_THROW_BOMB_ACTION) {
        cats.push("BOMB");
    }
    let blockable = UtilPlayer::find_adjacent_blockable_players(game, foes, at);
    let two_at_once = (UtilCards::has_skill_with_property(p, NP::CAN_BLOCK_MORE_THAN_ONCE) && !UtilCards::has_skill_to_cancel_property(p, NP::CAN_BLOCK_MORE_THAN_ONCE))
        || (UtilCards::has_skill_with_property(p, NP::CAN_BLOCK_TWO_AT_ONCE) && !UtilCards::has_skill_to_cancel_property(p, NP::CAN_BLOCK_TWO_AT_ONCE));
    if two_at_once
        && !p.has_skill_property_in(game.rules, NP::PREVENT_REGULAR_BLOCK_ACTION)
        && (!s.is_prone() || p.has_skill_property_in(game.rules, NP::CAN_STAND_UP_FOR_FREE))
        && blockable.len() > 1
    {
        cats.push("MULTI");
    }
    if !td.punt_used
        && p.has_skill_property_in(game.rules, NP::CAN_PUNT)
        && UtilPlayer::is_ball_available(game, &p.id)
        && (s.is_able_to_move() || UtilPlayer::has_ball(game, &p.id))
        && (!s.is_prone() || game.options.is_enabled("allowSpecialActionsFromProne"))
        && !p.has_skill_property_in(game.rules, NP::PREVENT_PUNT_ACTION)
    {
        cats.push("PUNT");
    }
    if !p.has_skill_property_in(game.rules, NP::PREVENT_REGULAR_BLOCK_ACTION) && game.turn_mode != TurnMode::Blitz && !s.is_prone() && !chomp_targets(game, &p.id, at).is_empty() {
        cats.push("CHOMP");
    }
    let recover = (s.is_confused() && !s.is_prone() && !p.has_skill_property_in(game.rules, NP::PREVENT_RECOVER_FROM_CONFUSION_ACTION))
        || (s.is_hypnotized() && !s.is_prone() && !p.has_skill_property_in(game.rules, NP::PREVENT_RECOVER_FROM_GAZE_ACTION))
        || (s.is_eye_gouged() && !s.is_prone());
    if recover {
        cats.push("CONFUSION");
    }
    // the stalling check is on unless the game switched it off (Java's default; the raw option
    // map of a replay does not list it)
    if game.options.get("enableStallingCheck") != Some("false") && !s.is_prone_or_stunned() {
        cats.push("FORGO");
    }
    cats
}

/// The team-mates next to `id` that it could throw (or kick) from where it stands (bb2025).
pub fn throwable_mates(game: &Game, id: &str, kick: bool) -> Vec<String> {
    use ffb_mechanics::ttm_mechanic::TtmMechanic as _;
    let Some(p) = game.player(id) else { return Vec::new() };
    let ttm = ffb_mechanics::bb2025::ttm_mechanic::TtmMechanic::new();
    let mates = if kick { ttm.find_kickable_team_mates(game, p) } else { ttm.find_throwable_team_mates(game, p) };
    let home = game.team_home.has_player(id);
    mates.into_iter().filter(|m| m.id != id && game.team_home.has_player(&m.id) == home).map(|m| m.id.clone()).collect()
}

/// The opponents next to `at` that `id` could chomp: blockable, and not chomped by it already.
pub fn chomp_targets(game: &Game, id: &str, at: FieldCoordinate) -> Vec<String> {
    use ffb_model::model::property::named_properties::NamedProperties as NP;
    let Some(p) = game.player(id) else { return Vec::new() };
    if !p.has_skill_property_in(game.rules, NP::CAN_PIN_PLAYERS) {
        return Vec::new();
    }
    let done = game.field_model.chomped.get(id);
    adjacent_blockable(game, id, at).into_iter().filter(|t| done.is_none_or(|c| !c.iter().any(|x| x == t))).collect()
}

/// The squares a team-mate (`team_mate`) or a bomb may be thrown at from `from`: every square of
/// the pitch within the range the engine accepts (`PassMechanic.findPassingDistance`).
pub fn throw_squares(game: &Game, from: FieldCoordinate, team_mate: bool) -> Vec<FieldCoordinate> {
    use ffb_mechanics::pass_mechanic::PassMechanic as _;
    let mechanic = ffb_mechanics::bb2025::pass_mechanic::PassMechanic::new();
    let mut out = Vec::new();
    for x in 0..26 {
        for y in 0..15 {
            let to = FieldCoordinate::new(x, y);
            if to != from && mechanic.find_passing_distance(game, Some(from), Some(to), team_mate).is_some() {
                out.push(to);
            }
        }
    }
    out
}

/// The squares `id` may step to with Hit and Run: free neighbours with no opponent next to them
/// (Java `StepHitAndRun.findSquares`, any opponent on the pitch counts, standing or not).
pub fn hit_run_squares(game: &Game, id: &str) -> Vec<FieldCoordinate> {
    let fm = &game.field_model;
    let Some(at) = fm.player_coordinate(id) else { return Vec::new() };
    let foes = if game.team_home.has_player(id) { &game.team_away } else { &game.team_home };
    let foe_at: Vec<FieldCoordinate> = foes.players.iter().filter_map(|o| fm.player_coordinate(&o.id).filter(|c| on_pitch(*c))).collect();
    let mut out = Vec::new();
    for dx in -1..=1 {
        for dy in -1..=1 {
            let c = FieldCoordinate::new(at.x + dx, at.y + dy);
            if c != at && on_pitch(c) && fm.player_at(c).is_none() && !foe_at.iter().any(|f| adjacent(*f, c)) {
                out.push(c);
            }
        }
    }
    out
}

/// The squares a player with Trickster may step to before it is blocked by the player at
/// `attacker_at`: the free squares next to the attacker (Java `StepTrickster`).
pub fn trickster_squares(game: &Game, attacker_at: FieldCoordinate) -> Vec<FieldCoordinate> {
    let fm = &game.field_model;
    fm.adjacent_on_pitch(attacker_at).into_iter().filter(|c| fm.player_at(*c).is_none() && !fm.is_blocked_for_trickster(*c)).collect()
}

/// The squares a punt may be aimed at from `at`: the four orthogonal neighbours on the pitch
/// (Java `StepInitPunt.findPuntSquares`).
pub fn punt_squares(at: FieldCoordinate) -> Vec<FieldCoordinate> {
    [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().map(|(dx, dy)| FieldCoordinate::new(at.x + dx, at.y + dy)).filter(|c| on_pitch(*c)).collect()
}

/// The players a touchback may be given to: those of the receiving side (`home`) on the pitch
/// with tackle zones (`StepTouchback`).
pub fn touchback_players(game: &Game, home: bool) -> Vec<String> {
    let fm = &game.field_model;
    ordered(game)
        .into_iter()
        .filter(|(p, p_home)| *p_home == home && fm.player_coordinate(&p.id).is_some_and(on_pitch) && fm.player_state(&p.id).is_some_and(|s| s.has_tacklezones()))
        .map(|(p, _)| p.id.clone())
        .collect()
}

/// What a "pick a player" dialog is about, from Java's `PlayerChoiceMode` name ("pickMeUp") or the
/// engine prompt's reason ("PICK_ME_UP"): (mode key, the skill it stands for when the dialog offers
/// one player and may be declined -- then it is a yes/no skill question --, may be declined).
pub fn choice_mode(name: &str) -> Option<(&'static str, Option<&'static str>, bool)> {
    let key: String = name.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
    Some(match key.as_str() {
        "shadowing" => ("shadowing", Some("Shadowing"), true),
        "tentacles" => ("tentacles", Some("Tentacles"), true),
        "divingtackle" => ("divingTackle", Some("Diving Tackle"), true),
        "pickmeup" => ("pickMeUp", Some("Pick-me-up"), true),
        "piledriver" => ("pileDriver", Some("Pile Driver"), true),
        "armbar" => ("armBar", Some("Arm Bar"), true),
        "feed" => ("feed", None, true),
        "animalsavagery" => ("animalSavagery", None, false),
        // the players who get an action in the extra turn of a kick-off Blitz: picked one by one
        "charge" => ("charge", None, true),
        // the players taken off to be set up again at a Solid Defence: picked one by one
        "soliddefence" => ("solidDefence", None, true),
        "declaredivingcatch" | "divingcatch" => ("divingCatch", Some("Diving Catch"), true),
        _ => return None,
    })
}

/// The "pick one of a list" dialogs whose players need not be on the pitch (kind `pick`): what is
/// picked, from Java's `PlayerChoiceMode` name or the engine prompt's reason.
pub fn pick_mode(name: &str) -> Option<&'static str> {
    let key: String = name.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
    Some(match key.as_str() {
        "mvp" => "mvp",
        "ironman" => "ironMan",
        "knuckledusters" => "knuckleDusters",
        "blessedstatueofnuffle" => "blessedStatueOfNuffle",
        "assigntouchdown" => "assignTouchdown",
        _ => return None,
    })
}

/// The squares a player of `home` may be put on while players are (re)placed at a kick-off (Solid
/// Defence, Swarming): the free squares of its half that keep the formation legal -- at most two
/// players in a wide zone, and, with `left` players still to place (this one included), the line of
/// scrimmage only once the three it needs can no longer be reached otherwise.
pub fn placement_squares(game: &Game, home: bool, left: usize) -> Vec<FieldCoordinate> {
    use ffb_model::types::FieldCoordinateBounds as B;
    let (half, los, upper, lower) = if home {
        (B::HALF_HOME, B::LOS_HOME, B::UPPER_WIDE_ZONE_HOME, B::LOWER_WIDE_ZONE_HOME)
    } else {
        (B::HALF_AWAY, B::LOS_AWAY, B::UPPER_WIDE_ZONE_AWAY, B::LOWER_WIDE_ZONE_AWAY)
    };
    let fm = &game.field_model;
    let team = if home { &game.team_home } else { &game.team_away };
    let at: Vec<FieldCoordinate> = team.players.iter().filter_map(|p| fm.player_coordinate(&p.id)).filter(|c| on_pitch(*c)).collect();
    let count = |b: B| at.iter().filter(|c| b.is_in_bounds(**c)).count();
    let need = 3usize.saturating_sub(count(los));
    let forced = need > 0 && need >= left;
    let (upper_full, lower_full) = (count(upper) >= 2, count(lower) >= 2);
    let mut out = Vec::new();
    for x in 0..26 {
        for y in 0..15 {
            let c = FieldCoordinate::new(x, y);
            if half.is_in_bounds(c)
                && fm.player_at(c).is_none()
                && !(upper_full && upper.is_in_bounds(c))
                && !(lower_full && lower.is_in_bounds(c))
                && (!forced || los.is_in_bounds(c))
            {
                out.push(c);
            }
        }
    }
    out
}

/// The players of `home` that may still move at a Quick Snap or be moved under a High Kick: on
/// the pitch and active (the game deactivates those in a tackle zone and those already moved).
pub fn kickoff_movers(game: &Game, home: bool) -> Vec<String> {
    let fm = &game.field_model;
    ordered(game)
        .into_iter()
        .filter(|(p, p_home)| *p_home == home && fm.player_coordinate(&p.id).is_some_and(on_pitch) && fm.player_state(&p.id).is_some_and(|s| s.is_active()))
        .map(|(p, _)| p.id.clone())
        .collect()
}

/// The free squares next to `at`: where a player may step at a Quick Snap.
pub fn free_neighbours(game: &Game, at: FieldCoordinate) -> Vec<FieldCoordinate> {
    let fm = &game.field_model;
    let mut out = Vec::new();
    for dx in -1..=1 {
        for dy in -1..=1 {
            let c = FieldCoordinate::new(at.x + dx, at.y + dy);
            if c != at && on_pitch(c) && fm.player_at(c).is_none() {
                out.push(c);
            }
        }
    }
    out
}

/// The reserves a team (`home`) may add at a Swarming kick-off: bb2025 its linemen, before that the
/// players with the Swarming skill (`StepSwarming` / `SwarmingBehaviour`), in the reserves box.
pub fn swarm_reserves(game: &Game, home: bool) -> Vec<String> {
    let bb2025 = game.rules == ffb_model::enums::Rules::Bb2025;
    ordered(game)
        .into_iter()
        .filter(|(p, p_home)| {
            *p_home == home
                && (if bb2025 { p.is_lineman } else { p.has_skill(ffb_model::enums::SkillId::Swarming) })
                && game.field_model.player_state(&p.id).is_some_and(|s| s.base() == ffb_model::enums::PS_RESERVE)
                && !game.field_model.player_coordinate(&p.id).is_some_and(on_pitch)
        })
        .map(|(p, _)| p.id.clone())
        .collect()
}

/// The squares a wizard's spell may be aimed at by the coach of `home`: a fireball anywhere it
/// reaches an opponent (the 3x3 around the square), lightning and zap at an opponent.
pub fn spell_squares(game: &Game, home: bool, spell: &str) -> Vec<FieldCoordinate> {
    let fm = &game.field_model;
    let foes = if home { &game.team_away } else { &game.team_home };
    let at: Vec<FieldCoordinate> = foes.players.iter().filter_map(|p| fm.player_coordinate(&p.id)).filter(|c| on_pitch(*c)).collect();
    if spell != "fireball" {
        return at;
    }
    let mut out = Vec::new();
    for x in 0..26 {
        for y in 0..15 {
            let c = FieldCoordinate::new(x, y);
            if at.iter().any(|f| (f.x - c.x).abs() <= 1 && (f.y - c.y).abs() <= 1) {
                out.push(c);
            }
        }
    }
    out
}

/// `[x, y, 1.0]` per square: the legal set of a move decision whose squares need no roll.
pub fn sure_squares_json(squares: &[FieldCoordinate]) -> Value {
    Value::Array(squares.iter().map(|c| json!([c.x, c.y, 1.0])).collect())
}

/// The spells of a wizard, by the name the game reports them with.
pub const SPELLS: [&str; 3] = ["fireball", "lightning", "zap"];

/// The chance that a roll needing `min`+ on one die succeeds (a 1 always fails, a 6 always works).
fn d6_chance(min: i32) -> f64 {
    f64::from((7 - min.clamp(2, 6)).clamp(1, 5)) / 6.0
}

/// Players of the other side than `of` with a tackle zone next to `at`, except `but`.
fn markers(game: &Game, at: FieldCoordinate, of_home: bool, but: &[&str]) -> Vec<String> {
    let fm = &game.field_model;
    let mut out = Vec::new();
    for dx in -1..=1 {
        for dy in -1..=1 {
            let c = FieldCoordinate::new(at.x + dx, at.y + dy);
            if (dx, dy) == (0, 0) || !on_pitch(c) {
                continue;
            }
            if let Some(id) = fm.player_at(c) {
                if game.team_home.has_player(id) != of_home && !but.contains(&id.as_str())
                    && fm.player_state(id).is_some_and(|s| s.has_tacklezones()) {
                    out.push(id.clone());
                }
            }
        }
    }
    out
}

fn has_skill(game: &Game, id: &str, name: &str) -> bool {
    game.player(id).is_some_and(|p| skill_names(game, p.starting_skills.iter().chain(&p.extra_skills).map(|s| s.skill_id)).iter().any(|s| s == name))
}

/// Assists for a foul by `fouler` on `target` (a block's assists, as the rules apply them to a
/// foul): team-mates marking the target that no other opponent marks (Guard: always), minus the
/// opponents marking the fouler that no other team-mate marks.
fn foul_assists(game: &Game, fouler: &str, at: FieldCoordinate, target: &str, target_at: FieldCoordinate) -> i32 {
    let home = game.team_home.has_player(fouler);
    let free = |id: &str, them: bool| {
        let c = game.field_model.player_coordinate(id).unwrap_or(at);
        has_skill(game, id, "Guard") || markers(game, c, !them == home, &[if them { fouler } else { target }]).is_empty()
    };
    let offensive = markers(game, target_at, !home, &[fouler]).iter().filter(|id| free(id, false)).count() as i32;
    let defensive = markers(game, at, home, &[target]).iter().filter(|id| free(id, true)).count() as i32;
    offensive - defensive
}

/// The odds behind the acting player's targets (ml/game_bc: the legal planes carry them instead
/// of 1, as the move squares carry their reach probability), written into every state as "tv":
///   block   [[player index, value]]: each adjacent standing opponent's block dice, as Java's
///           dice decoration counts them (-3 → 1/6, -2 → 2/6, 1 → 3/6, 2 → 4/6, 3 → 5/6);
///   foul    [[player index, chance]]: each adjacent prone or stunned opponent, the chance to
///           break its armour (2D6 + assists + Dirty Player against AV);
///   catch   [[player index, chance]]: each team-mate on the pitch, its chance to catch (agility,
///           opponents marking it) -- a hand-off target or a pass receiver;
///   pass    [quick, short, long, bomb]: the chance of an accurate pass at each range (passing
///           ability, opponents marking the thrower); null for a player without a passing ability.
/// Weather and rarer modifiers are left out. Null when nobody is acting.
pub fn target_values(game: &Game, roster: &[String]) -> Value {
    use ffb_engine::util::catch_calc::CatchCalc;
    use ffb_engine::util::pass_calc::PassCalc;
    use ffb_engine::util::server_util_block::ServerUtilBlock;
    use ffb_engine::util::server_util_player::ServerUtilPlayer;
    use ffb_model::enums::{PassingDistance, PS_PRONE, PS_STANDING, PS_STUNNED};
    let Some(me) = game.acting_player.player_id.clone() else { return Value::Null };
    let fm = &game.field_model;
    let (Some(at), Some(p)) = (fm.player_coordinate(&me).filter(|c| on_pitch(*c)), game.player(&me)) else { return Value::Null };
    let home = game.team_home.has_player(&me);
    let r3 = |v: f64| (v * 1000.0).round() / 1000.0;
    let (mut block, mut foul, mut catch) = (Vec::new(), Vec::new(), Vec::new());
    for (i, id) in roster.iter().enumerate() {
        let (Some(c), Some(st), Some(q)) = (fm.player_coordinate(id).filter(|c| on_pitch(*c)), fm.player_state(id), game.player(id)) else { continue };
        if id == &me {
            continue;
        }
        if game.team_home.has_player(id) == home {
            if st.base() == PS_STANDING {
                let marked = markers(game, c, home, &[]).len() as i32;
                catch.push(json!([i, r3(d6_chance(CatchCalc::minimum_roll_catch(q.agility_with_modifiers(), marked, game.rules)))]));
            }
            continue;
        }
        if !adjacent(at, c) {
            continue;
        }
        if st.base() == PS_STANDING {
            let att = ServerUtilPlayer::find_block_strength(game, at, p.strength_with_modifiers(), c);
            let def = ServerUtilPlayer::find_block_strength(game, c, q.strength_with_modifiers(), at);
            let v = match ServerUtilBlock::find_nr_of_block_dice(att, def, false, false, game.rules, false) {
                -3 => 1.0, -2 => 2.0, 1 => 3.0, 2 => 4.0, 3 => 5.0, _ => continue,
            } / 6.0;
            block.push(json!([i, r3(v)]));
        } else if st.base() == PS_PRONE || st.base() == PS_STUNNED {
            let m = foul_assists(game, &me, at, id, c) + i32::from(has_skill(game, &me, "Dirty Player"));
            let av = q.armour_with_modifiers();
            // bb2020/bb2025: a target number (AV+); bb2016: the roll must beat AV
            let need = if game.rules == ffb_model::enums::Rules::Bb2016 { av + 1 } else { av } - m;
            let ways = (1..=6).flat_map(|a| (1..=6).map(move |b| a + b)).filter(|s| *s >= need).count();
            foul.push(json!([i, r3(ways as f64 / 36.0)]));
        }
    }
    let marked = markers(game, at, home, &[]).len() as i32;
    let pass = (p.passing_with_modifiers() > 0).then(|| {
        [PassingDistance::QuickPass, PassingDistance::ShortPass, PassingDistance::LongPass, PassingDistance::LongBomb]
            .map(|d| r3(PassCalc::minimum_roll_pass_bb2020(p.passing_with_modifiers(), d, marked).map_or(1.0 / 6.0, d6_chance)))
    });
    json!({"block": block, "foul": foul, "catch": catch, "pass": pass})
}

/// What a coach weighs when buying inducements, besides the rosters and the prices (the inducement
/// head of ml/game_bc): both team values, the treasury (the part of the gold that is the team's own
/// savings; the rest of the budget is the underdog's free gold), the team's own staff and both
/// races. Written into every buy record by the extractor and sent by the model agent alike.
pub fn buy_context(game: &Game, home: bool) -> Value {
    let (me, them) = if home { (&game.team_home, &game.team_away) } else { (&game.team_away, &game.team_home) };
    json!({
        "tv": me.team_value, "opp_tv": them.team_value, "treasury": me.treasury, "rerolls": me.rerolls,
        "apothecaries": me.apothecaries, "cheerleaders": me.cheerleaders, "coaches": me.assistant_coaches,
        "fans": me.dedicated_fans.max(me.fan_factor), "race": me.race, "opp_race": them.race,
    })
}

/// The inducements a team (`home`) may still buy before the game with `gold` left, having bought
/// `bought` so far: (type id, price), by type id. bb2025's own types with a price, as its dialog
/// offers them; star players, mercenaries and staff are roster choices and are not listed.
pub fn buy_options(game: &Game, home: bool, bought: &std::collections::BTreeMap<String, i32>, gold: i32) -> Vec<(String, i32)> {
    let team = if home { &game.team_home } else { &game.team_away };
    let mut out: Vec<(String, i32)> = ffb_model::factory::inducement_type_factory::all_types_in(ffb_model::enums::Rules::Bb2025)
        .into_iter()
        .filter(|t| t.id != "card")
        .filter_map(|t| {
            let price = ffb_model::option::util_game_option::get_int_option(game, t.actual_cost_id(team)?);
            let room = t.availability(team, &game.options) - bought.get(&t.id).copied().unwrap_or(0);
            (room > 0 && price > 0 && price <= gold).then(|| (t.id.clone(), price))
        })
        .collect();
    out.sort();
    out.dedup_by(|a, b| a.0 == b.0);
    out
}

/// A player a team may hire at the buy prompt: a star player, or a mercenary of a roster position
/// (hired without an extra skill). `cost` is the gold the hire takes. Two star players that only
/// come together (the roster's `teamWithPositionId`) are ONE hire: `position_id` is the dearer of
/// the two, `partner` the other, `cost` what both cost.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hire {
    pub position_id: String,
    pub star: bool,
    pub cost: i32,
    pub partner: Option<String>,
}

/// The star position that only comes together with star position `id`, if the roster has it.
pub fn star_partner<'a>(roster: &'a ffb_model::model::roster::Roster, id: &str) -> Option<&'a ffb_model::model::roster_position::RosterPosition> {
    let partner = roster.position(id)?.team_with_position_id.as_deref().filter(|s| !s.is_empty())?;
    roster.position(partner).filter(|p| p.player_type == ffb_model::enums::PlayerType::Star && p.id != id)
}

/// Of a pair of stars, the one the pair is NOT offered as: the cheaper (the later id on a tie).
pub fn second_of_pair(roster: &ffb_model::model::roster::Roster, id: &str) -> bool {
    match (roster.position(id), star_partner(roster, id)) {
        (Some(p), Some(q)) => (p.cost, std::cmp::Reverse(p.id.as_str())) < (q.cost, std::cmp::Reverse(q.id.as_str())),
        _ => false,
    }
}

/// The players a team (`home`) may hire with `gold` left, as the buy prompt offers them
/// (`util_inducement_catalog::offered_players`, the engine's own list: the roster's star players
/// by cost, then its positions with a free slot by cost), read off the team as it stands -- the
/// players hired so far are on it (`hire`) -- and cut down as the Java dialog does when a row is
/// ticked (`StarPlayerTableModel` / `MercenaryTableModel.setValueAt`): a star already on the team
/// is not offered again, a pair of stars is one offer, a position is offered once however many
/// slots it has free, neither kind beyond the game's maximum (INDUCEMENT_STARS_MAX, a pair counts
/// once; INDUCEMENT_MERCENARIES_MAX), and nobody without a free place among the team's sixteen
/// (`getFreeSlotsInRoster`; a pair needs two). ONE definition for the training records and for the
/// model agent, like `buy_options`.
pub fn hire_options(game: &Game, home: bool, gold: i32) -> Vec<Hire> {
    use ffb_model::enums::PlayerType;
    use ffb_model::option::game_option_id::{INDUCEMENT_MERCENARIES_MAX, INDUCEMENT_STARS_MAX};
    use ffb_model::option::util_game_option::get_int_option;
    let team = if home { &game.team_home } else { &game.team_away };
    let Some(roster) = ffb_engine::step::game::start::util_inducement_catalog::roster_of(game, team) else { return Vec::new() };
    let (stars, mercenaries, _) = ffb_engine::step::game::start::util_inducement_catalog::offered_players(game, team);
    let has = |position: &str| team.players.iter().any(|p| p.position_id == position);
    let free = 16 - team.players.iter().filter(|p| p.recovering_injury.is_none()).count() as i32;
    // the stars on the team, a pair counted once
    let stars_on_team = team
        .players
        .iter()
        .filter(|p| p.player_type == PlayerType::Star)
        .filter(|p| !(second_of_pair(&roster, &p.position_id) && star_partner(&roster, &p.position_id).is_some_and(|q| has(&q.id))))
        .count() as i32;
    let mut out: Vec<Hire> = Vec::new();
    if stars_on_team < get_int_option(game, INDUCEMENT_STARS_MAX) {
        for (id, cost) in stars {
            if has(&id) || out.iter().any(|h| h.position_id == id) || second_of_pair(&roster, &id) {
                continue;
            }
            let partner = star_partner(&roster, &id).filter(|q| !has(&q.id));
            let (cost, places) = match partner {
                Some(q) => (cost + q.cost, 2),
                None => (cost, 1),
            };
            if cost > 0 && cost <= gold && free >= places {
                out.push(Hire { position_id: id, star: true, cost, partner: partner.map(|q| q.id.clone()) });
            }
        }
    }
    if free > 0 && (team.players.iter().filter(|p| p.player_type == PlayerType::Mercenary).count() as i32) < get_int_option(game, INDUCEMENT_MERCENARIES_MAX) {
        for (id, cost) in mercenaries {
            if cost > 0 && cost <= gold && !out.iter().any(|h| !h.star && h.position_id == id) {
                out.push(Hire { position_id: id, star: false, cost, partner: None });
            }
        }
    }
    out
}

/// The player a hire puts on the team, built as the engine's buy step builds it
/// (`addStarPlayers` / `addMercenaries`): off the roster position; a mercenary is of type
/// MERCENARY and a Loner.
fn hire_player(game: &Game, home: bool, h: &Hire, id: String, name_nr: i32, nr: i32) -> Option<Player> {
    let team = if home { &game.team_home } else { &game.team_away };
    let roster = ffb_engine::step::game::start::util_inducement_catalog::roster_of(game, team)?;
    let position = roster.position(&h.position_id)?;
    if h.star {
        return Some(Player::from_position(id, position.name.clone(), nr, position));
    }
    let mut p = Player::from_position(id, format!("Merc {} {}", position.name, name_nr), nr, position);
    p.player_type = ffb_model::enums::PlayerType::Mercenary;
    p.add_skill(ffb_model::enums::SkillId::Loner);
    Some(p)
}

/// Puts a hired player on the team of `home`, as the engine's buy step will when the purchase is
/// sent (ids `<team>S<n>` / `<team>M<n>`, the next shirt number, in the reserves box), so that the
/// next decision of the same buy prompt sees the team with that player. Returns the player's id;
/// None when nobody joins: a star the other team fields too, without ALLOW_STAR_ON_BOTH_TEAMS,
/// is hired by neither and leaves the other team (the gold is spent all the same). A pair of
/// stars joins one after the other; the id is the first one's.
pub fn hire(game: &mut Game, home: bool, h: &Hire) -> Option<String> {
    let first = hire_one(game, home, h);
    if let Some(partner) = h.partner.clone() {
        hire_one(game, home, &Hire { position_id: partner, star: true, cost: 0, partner: None });
    }
    first
}

fn hire_one(game: &mut Game, home: bool, h: &Hire) -> Option<String> {
    use ffb_model::enums::{PlayerState, PlayerType, PS_RESERVE};
    let team = if home { &game.team_home } else { &game.team_away };
    let letter = if h.star { 'S' } else { 'M' };
    let prefix = format!("{}{letter}", team.id);
    let n = team.players.iter().filter(|p| p.id.strip_prefix(prefix.as_str()).is_some_and(|rest| !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()))).count() + 1;
    let of_position = team.players.iter().filter(|p| p.player_type == PlayerType::Mercenary && p.position_id == h.position_id).count() as i32 + 1;
    let nr = team.players.iter().map(|p| p.nr).fold(0, i32::max) + 1;
    let player = hire_player(game, home, h, format!("{prefix}{n}"), of_position, nr)?;
    if h.star && !ffb_model::option::util_game_option::is_option_enabled(game, ffb_model::option::game_option_id::ALLOW_STAR_ON_BOTH_TEAMS) {
        let other = if home { &game.team_away } else { &game.team_home };
        if let Some(twin) = other.players.iter().find(|p| p.player_type == PlayerType::Star && p.name == player.name).map(|p| p.id.clone()) {
            let other = if home { &mut game.team_away } else { &mut game.team_home };
            other.players.retain(|p| p.id != twin);
            game.field_model.remove_player(&twin);
            return None;
        }
    }
    let id = player.id.clone();
    let team = if home { &mut game.team_home } else { &mut game.team_away };
    team.players.push(player);
    game.field_model.set_player_state(&id, PlayerState::new(PS_RESERVE));
    ffb_model::util::util_box::UtilBox::put_player_into_box(game, &id);
    Some(id)
}

/// The square candidate `j` of a buy decision is shown on (see `market`), in real pitch
/// coordinates: column by column from the buying team's own end zone.
pub fn hire_square(home: bool, j: usize) -> FieldCoordinate {
    let (cx, y) = ((j / 15) as i32, (j % 15) as i32);
    FieldCoordinate::new(if home { cx } else { 25 - cx }, y)
}

/// A buy decision that offers players for hire: (the roster line, its player ids, the state, the
/// record indexes of the candidates).
///
/// A candidate is offered to the policy as a PLAYER: one more sheet of the roster line (the sheet
/// the hired player will have, built by `hire_player`; plus `"hire"`: "star" | "mercenary" and
/// `"price"`, which the features do not read), on the buying team's side, and one more row of the
/// state, in reserve and standing on a square of its own (`hire_square`). The policy picks a
/// candidate as it picks any player it is offered (`choose_player`): by its square. Nothing but
/// the sheet tells one candidate from another.
pub fn market(game: &Game, home: bool, options: &[Hire]) -> (Value, Vec<String>, Value, Vec<usize>) {
    let mut line = roster_json(game);
    let mut ids = roster_ids(game);
    let mut state = state_json(game, &ids);
    let mut indexes = Vec::new();
    for (j, h) in options.iter().enumerate().take(26 * 15) {
        let Some(p) = hire_player(game, home, h, format!("hire:{}:{}", if h.star { "star" } else { "mercenary" }, h.position_id), 1, 0) else { continue };
        let mut sheet = sheet_json(game, &p, home);
        sheet["hire"] = json!(if h.star { "star" } else { "mercenary" });
        sheet["price"] = json!(h.cost);
        if let Some(partner) = &h.partner {
            sheet["partner"] = json!(partner); // the star that comes along (not shown as a player)
        }
        let at = hire_square(home, j);
        indexes.push(ids.len());
        ids.push(p.id.clone());
        if let Some(a) = line["players"].as_array_mut() {
            a.push(sheet);
        }
        if let Some(a) = state["p"].as_array_mut() {
            a.push(json!([
                at.x,
                at.y,
                ffb_model::enums::PS_RESERVE,
                p.movement_with_modifiers(),
                p.strength_with_modifiers(),
                p.agility_with_modifiers(),
                p.passing_with_modifiers(),
                p.armour_with_modifiers()
            ]));
        }
    }
    (line, ids, state, indexes)
}

/// The candidate a policy's answer to a buy decision names: its reply is a player's square
/// (`SPECIAL_TARGET`, real pitch coordinates) when it hires.
pub fn hire_of_reply<'a>(options: &'a [Hire], home: bool, reply: &Value) -> Option<&'a Hire> {
    if reply["type"].as_str()? != "SPECIAL_TARGET" {
        return None;
    }
    let at = FieldCoordinate::new(reply["x"].as_i64()? as i32, reply["y"].as_i64()? as i32);
    options.iter().enumerate().find(|(j, _)| hire_square(home, *j) == at).map(|(_, h)| h)
}

/// The buy action of a coach that bought `bought` (type id -> count) and hired `hired`, in that
/// order: the Java client's command (`AbstractBuyInducementsDialog.getSelectedInducements`) --
/// the star and mercenary position ids, no extra skill for a mercenary, and the star / mercenary
/// inducement counts next to the purchases (`selected_player_inducements`).
pub fn buy_action(rules: ffb_model::enums::Rules, home: bool, bought: &std::collections::BTreeMap<String, i32>, hired: &[Hire]) -> ffb_engine::action::Action {
    // (a pair of stars is two position ids and counts as two, as two ticked rows of the dialog)
    let pick = |star: bool| hired.iter().filter(|h| h.star == star).flat_map(|h| std::iter::once(h.position_id.clone()).chain(h.partner.clone())).collect::<Vec<_>>();
    let (stars, mercenaries) = (pick(true), pick(false));
    let mut purchases: Vec<ffb_engine::action::InducementPurchase> =
        bought.iter().map(|(id, n)| ffb_engine::action::InducementPurchase { id: id.clone(), count: *n as u32 }).collect();
    purchases.extend(ffb_engine::step::game::start::util_inducement_catalog::selected_player_inducements(rules, stars.len(), mercenaries.len()));
    ffb_engine::action::Action::BuyInducements {
        home,
        purchases,
        mercenary_skills: vec![None; mercenaries.len()],
        star_player_position_ids: stars,
        mercenary_position_ids: mercenaries,
        staff_position_ids: vec![],
    }
}

/// The squares of a move decision as the turn mode allows them: the extra move at a kick-off or
/// against a pass is three squares at most (Java `UtilServerPlayerMove`), by the safest route.
pub fn reach_in_mode(game: &Game, mut reach: Vec<crate::mde::Reach>) -> Vec<crate::mde::Reach> {
    if matches!(game.turn_mode, ffb_model::enums::TurnMode::KickoffReturn | ffb_model::enums::TurnMode::PassBlock) {
        let left = 3 - game.acting_player.current_move;
        reach.retain(|r| r.safe.steps <= left);
        for r in &mut reach {
            r.short = None;
        }
    }
    reach
}

pub fn squares_json(squares: &[FieldCoordinate]) -> Value {
    Value::Array(squares.iter().map(|c| json!([c.x, c.y])).collect())
}

/// The acting-player part of a state for a decision taken before the engine has the player
/// acting with that action (a target asked for at the declaration).
pub fn acting_json(p: usize, action: &str) -> Value {
    json!({"p": p, "action": action, "move": 0, "gfi": false, "standing_up": false,
        "jumping": false, "has_moved": false, "has_blocked": false, "has_passed": false, "has_fouled": false})
}

/// A yes/no question the server asks a coach, from the Java JSON `d` of the dialog it shows:
/// (decision kind, deciding side if known, what the question is about, the player concerned).
/// Kinds: reroll (a failed roll, or the block dice), skill, apothecary, argue, receive.
pub fn dialog_question(game: &Game, d: &Value) -> Option<(&'static str, Option<bool>, Value, Option<String>)> {
    let team_home = |team: Option<&str>| team.map(|t| t == game.team_home.id);
    let player = d["playerId"].as_str().map(str::to_string);
    let of_player = player.as_deref().filter(|p| game.player(p).is_some()).map(|p| game.team_home.has_player(p));
    let sources = |v: &Value| v.as_array().map(|a| a.iter().filter_map(|s| s.as_str().map(str::to_string)).collect::<Vec<_>>()).unwrap_or_default();
    // what a re-roll can be made with: the team's re-roll, and anything else (Pro, a mascot, a
    // skill that re-rolls block dice)
    let ways = |src: &[String]| {
        let team = src.iter().any(|s| s == "TRR");
        let alt = src.iter().any(|s| s != "TRR" && s != "LONER") || d["reRollActionToSourceMap"].as_object().is_some_and(|m| !m.is_empty());
        (team, alt)
    };
    let (kind, home, x): (&'static str, Option<bool>, Value) = match d["dialogId"].as_str().unwrap_or("") {
        "reRollProperties" => {
            let src = sources(&d["reRollProperties"]);
            if src.is_empty() {
                return None;
            }
            let (team, alt) = ways(&src);
            ("reroll", of_player, json!({"action": d["reRolledAction"], "min": d["minimumRoll"], "fumble": d["fumble"], "sources": src, "team": team, "alt": alt}))
        }
        "blockRollProperties" => {
            let src = sources(&d["reRollProperties"]);
            // "own" false: the defender's coach will pick the die; the attacker's coach (the team the
            // dialog names) may still re-roll first
            let own = d["nrOfDice"].as_i64().unwrap_or(0) >= 0;
            let (team, alt) = ways(&src);
            // (a skill that re-rolls block dice -- Pro, Brawler -- is offered in
            // `reRollActionToSourceMap` alone when the team has no re-roll to use)
            if !team && !alt {
                return None; // nothing to re-roll
            }
            ("reroll", team_home(d["choosingTeamId"].as_str()), json!({"action": "Block", "min": 0, "fumble": false, "sources": src, "team": team, "alt": alt, "dice": d["blockRoll"], "own": own}))
        }
        // the same two questions as older rule sets ask them: the ways to re-roll are flags
        "reRoll" => {
            let team = d["teamReRollOption"].as_bool().unwrap_or(false);
            let alt = d["proReRollOption"].as_bool().unwrap_or(false) || !d["reRollSourceSingleUse"].is_null() || !d["skill"].is_null();
            if !team && !alt {
                return None;
            }
            ("reroll", of_player, json!({"action": d["reRolledAction"], "min": d["minimumRoll"], "fumble": d["fumble"], "sources": [], "team": team, "alt": alt}))
        }
        "blockRollPartialReRoll" => {
            let team = d["teamReRollOption"].as_bool().unwrap_or(false);
            let flag = |k: &str| d[k].as_bool().unwrap_or(false);
            let alt = flag("proReRollOption") || flag("brawlerOption") || flag("consummateOption") || !d["reRollSourceSingleUse"].is_null() || d["skillArray"].as_array().is_some_and(|a| !a.is_empty());
            let own = d["nrOfDice"].as_i64().unwrap_or(0) >= 0;
            if !team && !alt {
                return None;
            }
            ("reroll", team_home(d["choosingTeamId"].as_str()), json!({"action": "Block", "min": 0, "fumble": false, "sources": [], "team": team, "alt": alt, "dice": d["blockRoll"], "own": own}))
        }
        "skillUse" => ("skill", of_player, json!({"skill": d["skill"], "min": d["minimumRoll"]})),
        "useApothecary" => ("apothecary", of_player, json!({"state": d["playerState"]})),
        "argueTheCall" => ("argue", team_home(d["teamId"].as_str()), json!({})),
        "receiveChoice" => ("receive", team_home(d["choosingTeamId"].as_str()), json!({})),
        _ => return None,
    };
    // the player concerned: the one rolling, the one hurt, or (block dice) the attacker
    let subject = player.or_else(|| if kind == "reroll" { game.acting_player.player_id.clone() } else { None });
    Some((kind, home, x, subject))
}

/// The players in record order: home by number, then away by number.
pub fn ordered(game: &Game) -> Vec<(&Player, bool)> {
    let mut out = Vec::new();
    for (team, home) in [(&game.team_home, true), (&game.team_away, false)] {
        let mut ps: Vec<&Player> = team.players.iter().collect();
        ps.sort_by_key(|p| p.nr);
        out.extend(ps.into_iter().map(|p| (p, home)));
    }
    out
}

pub fn roster_ids(game: &Game) -> Vec<String> {
    ordered(game).iter().map(|(p, _)| p.id.clone()).collect()
}

/// One player sheet of a roster line: what the static player encoder of the policy reads.
pub fn sheet_json(game: &Game, p: &Player, home: bool) -> Value {
    json!({
        "id": p.id,
        "side": if home { "home" } else { "away" },
        "nr": p.nr,
        "position_id": p.position_id,
        "ma": p.movement_with_modifiers(),
        "st": p.strength_with_modifiers(),
        "ag": p.agility_with_modifiers(),
        "pa": p.passing_with_modifiers(),
        "av": p.armour_with_modifiers(),
        "skills": skill_names(game, p.starting_skills.iter().chain(&p.extra_skills).map(|s| s.skill_id)),
        "cost": p.position_cost,
        "niggling": p.niggling_injuries,
        "injuries": p.stat_injuries.iter().map(|k| format!("{k:?}")).collect::<Vec<_>>(),
        "big_guy": p.is_big_guy,
        "lineman": p.is_lineman,
    })
}

/// The `{"t":"roster"}` line: the player sheets in the index order of every later record.
pub fn roster_json(game: &Game) -> Value {
    let sheets: Vec<Value> = ordered(game).iter().map(|(p, home)| sheet_json(game, p, *home)).collect();
    json!({
        "t": "roster",
        "edition": format!("{:?}", game.rules).to_lowercase(),
        "home": {"race": game.team_home.race, "team_value": game.team_home.team_value},
        "away": {"race": game.team_away.race, "team_value": game.team_away.team_value},
        "players": sheets,
    })
}

/// Everything about the game that changes from decision to decision. `roster` is `roster_ids`
/// of the roster line the record belongs to.
pub fn state_json(game: &Game, roster: &[String]) -> Value {
    let index = |id: &str| roster.iter().position(|r| r == id);
    let fm = &game.field_model;
    let mut rows: Vec<Value> = Vec::new();
    let mut used = serde_json::Map::new();
    let mut temp = serde_json::Map::new();
    for (i, (p, _)) in ordered(game).into_iter().enumerate() {
        let (x, y) = match fm.player_coordinate(&p.id) {
            Some(c) if on_pitch(c) => (c.x, c.y),
            _ => (-1, -1),
        };
        let st = fm.player_state(&p.id).map_or(0x09, |s| s.0);
        rows.push(json!([
            x,
            y,
            st,
            p.movement_with_modifiers(),
            p.strength_with_modifiers(),
            p.agility_with_modifiers(),
            p.passing_with_modifiers(),
            p.armour_with_modifiers()
        ]));
        if !p.used_skills.is_empty() {
            used.insert(i.to_string(), json!(skill_names(game, p.used_skills.iter().copied())));
        }
        if !p.temporary_skills.is_empty() {
            temp.insert(i.to_string(), json!(skill_names(game, p.temporary_skills.iter().map(|s| s.skill_id))));
        }
    }
    let acted = |ids: &[String]| ids.iter().filter_map(|id| index(id)).collect::<Vec<_>>();
    let (h, a) = (&game.turn_data_home, &game.turn_data_away);
    let ap = &game.acting_player;
    let act = ap.player_id.as_deref().and_then(index).map(|i| {
        json!({
            "p": i,
            "action": ap.player_action.map(|a| format!("{a:?}")),
            "move": ap.current_move,
            "gfi": ap.goes_for_it,
            "standing_up": ap.standing_up,
            "jumping": ap.jumping,
            "has_moved": ap.has_moved,
            "has_blocked": ap.has_blocked,
            "has_passed": ap.has_passed,
            "has_fouled": ap.has_fouled,
        })
    });
    let bribes = |td: &ffb_model::model::turn_data::TurnData| td.inducement_set.get("bribes").map_or(0, |i| (i.value - i.uses).max(0));
    json!({
        "tv": target_values(game, roster),
        // the square a pass, hand-off or throw in progress is aimed at (a pass re-roll's target)
        "pass_to": game.pass_coordinate.filter(|c| on_pitch(*c)).map(|c| json!([c.x, c.y])),
        "half": game.half,
        "mode": if game.turn_mode_null { "null" } else { game.turn_mode.name() },
        "home_playing": game.home_playing,
        "weather": fm.weather.name(),
        "turn": [h.turn_nr, a.turn_nr],
        "score": [game.game_result.home.score, game.game_result.away.score],
        "rerolls": [h.rerolls, a.rerolls],
        "reroll_used": [h.reroll_used, a.reroll_used],
        "apothecaries": [h.apothecaries + h.wandering_apothecaries, a.apothecaries + a.wandering_apothecaries],
        "bribes": [bribes(h), bribes(a)],
        "blitz_used": [h.blitz_used, a.blitz_used],
        "pass_used": [h.pass_used, a.pass_used],
        "handoff_used": [h.hand_over_used, a.hand_over_used],
        "foul_used": [h.foul_used, a.foul_used],
        "acted": [acted(&h.acted_player_ids), acted(&a.acted_player_ids)],
        "ball": fm.ball_coordinate.filter(|c| on_pitch(*c)).map(|c| json!([c.x, c.y])),
        "ball_in_play": fm.ball_in_play,
        "ball_moving": fm.ball_moving,
        "acting": act,
        // the defender of a block in progress, or the target a blitzer has named and not yet reached
        "defender": game
            .defender_id
            .as_deref()
            .or(fm.target_selection_state.as_ref().and_then(|s| s.selected_player_id.as_deref()))
            .and_then(index),
        "p": rows,
        "used_skills": used,
        "temp_skills": temp,
    })
}
