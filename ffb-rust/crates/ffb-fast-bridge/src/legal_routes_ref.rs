//! The reference of the route differential (F13, `docs/fast/LEGAL_ACTIONS.md`): the route
//! search of the full-game policy (`ffb-parity/src/replay/mde.rs` `find_routes`, which the
//! bridge may not name, `tests/bridge_source_checks.rs`) copied line for line onto the existing
//! engine's `Game`, with its hash maps and the rule factories of `ffb-mechanics`. The fast
//! core's array search (`ffb_fast::legal::routes`) must reach the same squares with
//! bit-identical probabilities on the same position.

use ffb_mechanics::modifiers::dodge_context::DodgeContext;
use ffb_mechanics::modifiers::dodge_modifier::DodgeModifier;
use ffb_mechanics::modifiers::dodge_modifier_factory::DodgeModifierFactory;
use ffb_mechanics::modifiers::go_for_it_context::GoForItContext;
use ffb_mechanics::modifiers::go_for_it_modifier_factory::GoForItModifierFactory;
use ffb_model::model::acting_player::ActingPlayer;
use ffb_model::model::game::Game;
use ffb_model::model::player::Player;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::types::FieldCoordinate;
use ffb_model::util::util_player::UtilPlayer;
use std::collections::HashMap;

const MAX_GFI: i32 = 2;
const DIRS: [(i32, i32); 8] = [(-1, -1), (-1, 0), (-1, 1), (0, -1), (0, 1), (1, -1), (1, 0), (1, 1)];

fn java_max(a: f64, b: f64) -> f64 {
    if a.is_nan() {
        return a;
    }
    if a == 0.0 && b == 0.0 && a.is_sign_positive() {
        return a;
    }
    if a >= b {
        a
    } else {
        b
    }
}

/// The layers of `find_routes`: per step count, square → (probability, previous square).
pub(crate) struct RefRoutes {
    pub start: FieldCoordinate,
    pub layers: Vec<HashMap<FieldCoordinate, (f64, FieldCoordinate)>>,
}

impl RefRoutes {
    /// Every (square, steps, probability) of the layers past the start, in (x, y, steps) order.
    pub fn cells(&self) -> Vec<(i32, i32, usize, f64)> {
        let mut out: Vec<(i32, i32, usize, f64)> = Vec::new();
        for (k, layer) in self.layers.iter().enumerate().skip(1) {
            for (c, (p, _)) in layer {
                out.push((c.x, c.y, k, *p));
            }
        }
        out.sort_by(|a, b| (a.0, a.1, a.2).cmp(&(b.0, b.1, b.2)));
        out
    }

    /// The squares of the route of `steps` steps to `c`, start excluded.
    pub fn path(&self, c: FieldCoordinate, steps: usize) -> Option<Vec<FieldCoordinate>> {
        let mut path = Vec::new();
        let mut at = c;
        for k in (1..=steps).rev() {
            path.push(at);
            at = self.layers.get(k)?.get(&at)?.1;
        }
        path.reverse();
        (at == self.start && !path.is_empty()).then_some(path)
    }
}

/// `mde::find_routes(game, acting, player)`.
pub(crate) fn find_routes(game: &Game, acting: &ActingPlayer, player: &Player) -> RefRoutes {
    let fm = &game.field_model;
    let Some(start) = fm.player_coordinate(&player.id) else {
        return RefRoutes { start: FieldCoordinate::new(-1, -1), layers: Vec::new() };
    };
    let opposing_team = UtilPlayer::find_other_team(game, &player.id);
    let movement_allowance = player.movement_with_modifiers();
    let current_move = acting.current_move;
    let max_steps = (movement_allowance - current_move + MAX_GFI).max(0);
    let dodge_factory = DodgeModifierFactory::for_rules(game.rules);
    let gfi_factory = GoForItModifierFactory::for_rules(game.rules);
    let ignores_tz = player.has_skill_property_in(game.rules, NamedProperties::IGNORE_TACKLEZONES_WHEN_MOVING);
    let gfi_ctx = GoForItContext::new(game, player);
    let gfi_applicable = gfi_factory.find_applicable(&gfi_ctx);
    let gfi_cards = gfi_factory.find_card_modifiers(&gfi_ctx);
    let gfi_skills = gfi_factory.find_skill_modifiers(&gfi_ctx);
    let mut gfi_mod_total = 0;
    for m in gfi_applicable.iter().copied().chain(gfi_cards.iter()).chain(gfi_skills.iter()) {
        gfi_mod_total += m.get_modifier();
    }
    let gfi_min_roll = 2.max(2 + gfi_mod_total);
    let gfi_prob = java_max(1.0 / 6.0, (7.0 - gfi_min_roll as f64) / 6.0);
    let loose_ball = (fm.ball_in_play && fm.ball_moving).then_some(fm.ball_coordinate).flatten();

    let mut layers: Vec<HashMap<FieldCoordinate, (f64, FieldCoordinate)>> = vec![HashMap::from([(start, (1.0, start))])];
    let mut best: HashMap<FieldCoordinate, f64> = HashMap::from([(start, 1.0)]);
    for k in 0..max_steps {
        let mut from: Vec<(FieldCoordinate, f64)> = layers[k as usize].iter().map(|(c, (p, _))| (*c, *p)).collect();
        from.sort_by_key(|(c, _)| (c.x, c.y));
        let mut next: HashMap<FieldCoordinate, (f64, FieldCoordinate)> = HashMap::new();
        for (at, prob) in from {
            if k > 0 && loose_ball == Some(at) {
                continue;
            }
            let needs_dodge =
                !ignores_tz && !UtilPlayer::find_adjacent_players_with_tacklezones(game, opposing_team, at, false).is_empty();
            for (dx, dy) in DIRS {
                let to = FieldCoordinate::new(at.x + dx, at.y + dy);
                if !to.is_on_pitch() || fm.player_at(to).is_some() {
                    continue;
                }
                let mut step_prob = 1.0;
                if needs_dodge {
                    let ctx = DodgeContext::new(game, acting, at, to);
                    let applicable = dodge_factory.find_applicable(&ctx);
                    let skill_mods = dodge_factory.find_skill_modifiers(&ctx);
                    let all: Vec<&DodgeModifier> = applicable.iter().copied().chain(skill_mods.iter()).collect();
                    let dodge_min_roll = DodgeModifierFactory::minimum_roll_edition(
                        player.strength_with_modifiers(),
                        player.agility_with_modifiers(),
                        &all,
                        game.rules,
                    );
                    step_prob *= java_max(1.0 / 6.0, (7.0 - dodge_min_roll as f64) / 6.0);
                }
                if current_move + k + 1 > movement_allowance {
                    step_prob *= gfi_prob;
                }
                let p = prob * step_prob;
                if best.get(&to).is_some_and(|b| p <= *b + 1e-12) {
                    continue;
                }
                if next.get(&to).is_none_or(|(q, _)| p > *q + 1e-12) {
                    next.insert(to, (p, at));
                }
            }
        }
        for (c, (p, _)) in &next {
            best.insert(*c, *p);
        }
        layers.push(next);
    }
    RefRoutes { start, layers }
}
