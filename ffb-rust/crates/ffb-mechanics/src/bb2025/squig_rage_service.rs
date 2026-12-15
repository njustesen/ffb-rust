//! Upstream `com.fumbbl.ffb.util.bb2025.SquigRageService` (ffb-common; d97d0232f..9946dfdfd,
//! §U1.5 switch SQUIG_RAGE; the head 25e2eec3e copy is quoted by line). Java keeps it in
//! ffb-common next to UtilPlayer; it lives here because `blockTargets` asks the game's
//! GameMechanic (`isBlockActionAllowed`), and ffb-model cannot reach the mechanics.
//!
//! Evaluates the Squig Rage trait which has to be rolled for on activation before an action is
//! declared, unless a team-mate with Squig Restraint is close enough.
use ffb_model::enums::{PlayerAction, SkillId, PS_PRONE};
use ffb_model::model::acting_player::ActingPlayer;
use ffb_model::model::game::Game;
use ffb_model::model::player::Player;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::model::team::Team;
use ffb_model::util::util_player::UtilPlayer;
use crate::game_mechanic::GameMechanic as _;

/// Java `RESTRAINT_RANGE`.
const RESTRAINT_RANGE: i32 = 3;

#[derive(Debug, Default, Clone, Copy)]
pub struct SquigRageService;

impl SquigRageService {
    pub fn new() -> Self { Self }

    /// Java `squigRageSkill(Player)` (:28-30).
    pub fn squig_rage_skill(&self, game: &Game, player: Option<&Player>) -> Option<SkillId> {
        player?.skill_id_with_property_in(game.rules, NamedProperties::REQUIRES_RAGE_ROLL_BEFORE_DECLARING_ACTION)
    }

    /// Java `requiresRoll(Game, Player)` (:32-50).
    pub fn requires_roll(&self, game: &Game, player: &Player) -> bool {
        let Some(skill) = self.squig_rage_skill(game, Some(player)) else { return false };
        // TurnMode is never null in Rust (Java's null check has no counterpart).
        if !game.turn_mode.check_negatraits() {
            return false;
        }
        let acting_player = &game.acting_player;
        if acting_player.player_id.as_deref() == Some(player.id.as_str()) {
            if is_skill_used(game, acting_player, skill) {
                return false;
            }
            // the roll is only made at the start of the activation, a player activated without it
            // keeps acting as normal
            if let Some(action) = acting_player.player_action {
                if action != PlayerAction::SquigRage {
                    return false;
                }
            }
        }
        !self.is_restrained(game, player)
    }

    /// Java `isRestrained(Game, Player)` (:55-63): a Standing team-mate with Squig Restraint within
    /// 3 squares of the player.
    pub fn is_restrained(&self, game: &Game, player: &Player) -> bool {
        let Some(team) = team_of(game, &player.id) else { return false };
        let Some(coordinate) = game.field_model.player_coordinate(&player.id).filter(|c| c.is_on_pitch()) else {
            return false;
        };
        find_standing_players(game, team, coordinate, RESTRAINT_RANGE).iter()
            .any(|team_mate| team_mate.has_skill_property_in(game.rules, NamedProperties::PREVENTS_RAGE_ROLL_OF_NEARBY_TEAM_MATES))
    }

    /// Java `hasRolled(ActingPlayer)` (:68-71): the acting player rolled for Squig Rage during this
    /// activation.
    pub fn has_rolled(&self, game: &Game) -> bool {
        let acting_player = &game.acting_player;
        let player = acting_player.player_id.as_deref().and_then(|id| game.player(id));
        match self.squig_rage_skill(game, player) {
            Some(skill) => is_skill_used(game, acting_player, skill),
            None => false,
        }
    }

    /// Java `isAwaitingActionDeclaration(ActingPlayer)` (:77-80).
    pub fn is_awaiting_action_declaration(&self, game: &Game) -> bool {
        let acting_player = &game.acting_player;
        acting_player.player_id.as_deref().and_then(|id| game.player(id)).is_some()
            && acting_player.player_action == Some(PlayerAction::SquigRage)
            && self.has_rolled(game)
            && acting_player.is_awaiting_action_declaration()
    }

    /// Java `isActivationBlocked(ActingPlayer, Player)` (:86-88): another player may not be
    /// activated while the acting player still has to declare an action after the roll.
    pub fn is_activation_blocked(&self, game: &Game, player_id: Option<&str>) -> bool {
        let Some(player_id) = player_id.filter(|id| game.player(id).is_some()) else { return false };
        game.acting_player.player_id.as_deref() != Some(player_id) && self.is_awaiting_action_declaration(game)
    }

    /// Java `hasActedApartFromRoll(ActingPlayer)` (:93-99).
    pub fn has_acted_apart_from_roll(&self, game: &Game) -> bool {
        let acting_player = &game.acting_player;
        let player = acting_player.player_id.as_deref().and_then(|id| game.player(id));
        match self.squig_rage_skill(game, player) {
            None => acting_player.acted(),
            Some(skill) => acting_player.has_acted_ignoring(skill),
        }
    }

    /// Java `canChangeDeclaredAction(ActingPlayer)` (:105-109).
    pub fn can_change_declared_action(&self, game: &Game) -> bool {
        let acting_player = &game.acting_player;
        acting_player.player_id.as_deref().and_then(|id| game.player(id)).is_some()
            && acting_player.player_action.is_some_and(|a| a != PlayerAction::SquigRage)
            && self.has_rolled(game)
            && !acting_player.is_must_complete_action()
            && !self.has_acted_apart_from_roll(game)
    }

    /// Java `isOnlyActivatedWhileProne(ActingPlayer)` (:114-116).
    pub fn is_only_activated_while_prone(&self, game: &Game) -> bool {
        self.has_rolled(game) && game.acting_player.standing_up
            && !game.acting_player.has_acted_ignoring_negative_traits(game.rules, game.server_revision)
    }

    /// Java `isBlockForced(ActingPlayer)` (:121-124).
    pub fn is_block_forced(&self, acting_player: &ActingPlayer) -> bool {
        acting_player.is_must_complete_action() && acting_player.player_action == Some(PlayerAction::Block)
            && !acting_player.has_blocked
    }

    /// Java `isBlockActionForcedBySquigRage(ActingPlayer)` (:130-133).
    pub fn is_block_action_forced_by_squig_rage(&self, game: &Game) -> bool {
        let acting_player = &game.acting_player;
        acting_player.is_must_complete_action() && acting_player.player_action == Some(PlayerAction::Block)
            && self.has_rolled(game)
    }

    /// Java `blockTargets(Game, Player)` (:138-156): opponents the player is able to block. Ball &
    /// Chain does not prevent this block.
    pub fn block_targets(&self, game: &Game, player: &Player) -> Vec<String> {
        let Some(player_state) = game.field_model.player_state(&player.id) else { return Vec::new() };
        if !player_state.is_active() {
            return Vec::new();
        }
        if !game_mechanic_allows_block(game) {
            return Vec::new();
        }
        let acting_player = &game.acting_player;
        let prone = player_state.base() == PS_PRONE
            || (acting_player.player_id.as_deref() == Some(player.id.as_str()) && acting_player.standing_up);
        if prone && !player.has_skill_property_in(game.rules, NamedProperties::CAN_STAND_UP_FOR_FREE) {
            return Vec::new();
        }
        let Some(coordinate) = game.field_model.player_coordinate(&player.id) else { return Vec::new() };
        let Some(other) = other_team_of(game, &player.id) else { return Vec::new() };
        UtilPlayer::find_adjacent_blockable_players(game, other, coordinate).into_iter().cloned().collect()
    }

    /// Java `teamMateTargets(Game, Player)` (:158-161).
    pub fn team_mate_targets(&self, game: &Game, player: &Player) -> Vec<String> {
        let Some(coordinate) = game.field_model.player_coordinate(&player.id) else { return Vec::new() };
        let Some(team) = team_of(game, &player.id) else { return Vec::new() };
        UtilPlayer::find_adjacent_blockable_players(game, team, coordinate).into_iter().cloned().collect()
    }
}

/// Java `ActingPlayer.isSkillUsed(skill)`: the activation's set (acting player only) or the
/// player's own used skills.
fn is_skill_used(game: &Game, acting_player: &ActingPlayer, skill: SkillId) -> bool {
    acting_player.used_skills.contains(&skill)
        || acting_player.player_id.as_deref().and_then(|id| game.player(id))
            .is_some_and(|p| p.used_skills.contains(&skill))
}

fn team_of<'a>(game: &'a Game, player_id: &str) -> Option<&'a Team> {
    if game.team_home.has_player(player_id) {
        Some(&game.team_home)
    } else if game.team_away.has_player(player_id) {
        Some(&game.team_away)
    } else {
        None
    }
}

fn other_team_of<'a>(game: &'a Game, player_id: &str) -> Option<&'a Team> {
    if game.team_home.has_player(player_id) {
        Some(&game.team_away)
    } else if game.team_away.has_player(player_id) {
        Some(&game.team_home)
    } else {
        None
    }
}

/// Java `game.getMechanic(GAME).isBlockActionAllowed(game.getTurnMode())` of the game's edition.
fn game_mechanic_allows_block(game: &Game) -> bool {
    use ffb_model::enums::Rules;
    match game.rules {
        Rules::Bb2025 | Rules::Common => crate::bb2025::game_mechanic::GameMechanic::new().is_block_action_allowed(game.turn_mode),
        Rules::Bb2020 => crate::bb2020::game_mechanic::GameMechanic::new().is_block_action_allowed(game.turn_mode),
        Rules::Bb2016 => crate::bb2016::game_mechanic::GameMechanic::new().is_block_action_allowed(game.turn_mode),
    }
}

/// Upstream `UtilPlayer.findStandingPlayers(Game, Team, FieldCoordinate, int)` (head
/// UtilPlayer.java:217-223, added with Squig Restraint 47f456de4): the team's Standing players
/// within `distance` squares (FIELD bounds, the centre excluded).
pub fn find_standing_players<'a>(game: &'a Game, team: &'a Team, coordinate: ffb_model::types::FieldCoordinate, distance: i32) -> Vec<&'a Player> {
    let field_model = &game.field_model;
    UtilPlayer::find_adjacent_coordinates(field_model, coordinate, distance).into_iter()
        .filter_map(|c| field_model.player_at(c))
        .filter(|id| team.has_player(id))
        .filter(|id| field_model.player_state(id).is_some_and(|s| s.is_standing()))
        .filter_map(|id| game.player(id))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffb_model::enums::{PlayerState, Rules, TurnMode, PS_STANDING};
    use ffb_model::model::skill_def::SkillWithValue;
    use ffb_model::types::FieldCoordinate;

    fn player(id: &str, skills: &[SkillId]) -> Player {
        let mut p = Player::default();
        p.id = id.into();
        for s in skills {
            p.starting_skills.push(SkillWithValue::new(*s));
        }
        p
    }

    fn team(id: &str, players: Vec<Player>) -> Team {
        let mut t = Team::default();
        t.id = id.into();
        t.players = players;
        t
    }

    /// Squig "sq" at (10,7) for home, opponent "op" adjacent at (11,7).
    fn game() -> Game {
        let home = team("home", vec![player("sq", &[SkillId::SquigRage]), player("mate", &[]), player("herder", &[SkillId::SquigRestraint])]);
        let away = team("away", vec![player("op", &[])]);
        let mut g = Game::new(home, away, Rules::Bb2025);
        g.home_playing = true;
        g.set_turn_mode(TurnMode::Regular);
        for (id, x, y) in [("sq", 10, 7), ("op", 11, 7), ("mate", 9, 7), ("herder", 20, 1)] {
            g.field_model.set_player_coordinate(id, FieldCoordinate::new(x, y));
            g.field_model.set_player_state(id, PlayerState::new(PS_STANDING).change_active(true));
        }
        g
    }

    /// requiresRoll :32-50 / isRestrained :55-63 (SquigRageServiceTest at the head): an
    /// unrestrained Squig Rage player rolls; a Standing Squig Restraint team-mate 3 squares away
    /// prevents it, 4 squares away does not, a Prone one does not.
    #[test]
    fn restraint_within_three_squares_prevents_the_roll() {
        let mut g = game();
        let svc = SquigRageService::new();
        assert!(svc.requires_roll(&g, g.player("sq").unwrap()));
        g.field_model.set_player_coordinate("herder", FieldCoordinate::new(13, 7));
        assert!(!svc.requires_roll(&g, g.player("sq").unwrap()));
        g.field_model.set_player_coordinate("herder", FieldCoordinate::new(14, 7));
        assert!(svc.requires_roll(&g, g.player("sq").unwrap()));
        g.field_model.set_player_coordinate("herder", FieldCoordinate::new(13, 7));
        g.field_model.set_player_state("herder", PlayerState::new(PS_PRONE));
        assert!(svc.requires_roll(&g, g.player("sq").unwrap()));
        assert!(!svc.requires_roll(&g, g.player("mate").unwrap()), "no skill, no roll");
    }

    /// requiresRoll :39-48: once the acting player rolled (skill used) or acts with a declared
    /// action, no further roll.
    #[test]
    fn acting_player_rolls_only_at_the_start() {
        let mut g = game();
        let svc = SquigRageService::new();
        g.acting_player.set_player("sq".into(), PlayerAction::Move);
        assert!(!svc.requires_roll(&g, g.player("sq").unwrap()));
        g.acting_player.player_action = Some(PlayerAction::SquigRage);
        assert!(svc.requires_roll(&g, g.player("sq").unwrap()));
        g.acting_player.used_skills.insert(SkillId::SquigRage);
        assert!(!svc.requires_roll(&g, g.player("sq").unwrap()));
        assert!(svc.has_rolled(&g));
    }

    /// blockTargets :138-156 / teamMateTargets :158-161.
    #[test]
    fn block_and_team_mate_targets() {
        let mut g = game();
        let svc = SquigRageService::new();
        assert_eq!(svc.block_targets(&g, g.player("sq").unwrap()), vec!["op".to_string()]);
        assert_eq!(svc.team_mate_targets(&g, g.player("sq").unwrap()), vec!["mate".to_string()]);
        // a blitz turn mode forbids the block (bb2025 isBlockActionAllowed)
        g.set_turn_mode(TurnMode::Blitz);
        assert!(svc.block_targets(&g, g.player("sq").unwrap()).is_empty());
        g.set_turn_mode(TurnMode::Regular);
        // a prone player without Jump Up cannot block
        g.field_model.set_player_state("sq", PlayerState::new(PS_PRONE).change_active(true));
        assert!(svc.block_targets(&g, g.player("sq").unwrap()).is_empty());
    }

    /// canChangeDeclaredAction :105-109, isAwaitingActionDeclaration :77-80,
    /// isActivationBlocked :86-88.
    #[test]
    fn declaration_state() {
        let mut g = game();
        let svc = SquigRageService::new();
        g.acting_player.set_player("sq".into(), PlayerAction::SquigRage);
        g.acting_player.used_skills.insert(SkillId::SquigRage);
        assert!(!svc.is_awaiting_action_declaration(&g));
        g.acting_player.set_awaiting_action_declaration(true);
        assert!(svc.is_awaiting_action_declaration(&g));
        assert!(svc.is_activation_blocked(&g, Some("mate")));
        assert!(!svc.is_activation_blocked(&g, Some("sq")));
        g.acting_player.player_action = Some(PlayerAction::Move);
        assert!(svc.can_change_declared_action(&g));
        g.acting_player.has_moved = true;
        assert!(!svc.can_change_declared_action(&g));
        g.acting_player.has_moved = false;
        g.acting_player.must_complete_action = true;
        assert!(!svc.can_change_declared_action(&g));
    }
}
