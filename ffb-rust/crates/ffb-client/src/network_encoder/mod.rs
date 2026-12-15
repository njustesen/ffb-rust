use ffb_engine::action::{Action, PlayerActionChoice};
use ffb_model::enums::PlayerAction;
use ffb_protocol::client_commands::*;

/// Convert a headless engine `Action` to the corresponding `ClientCommand`
/// for transmission to the Java server.
///
/// Returns `None` if the action has no network equivalent (e.g. `Acknowledge`).
/// `active_player_action` is the acting player's current action, which the jump toggle resends.
pub fn encode(action: Action, active_player_id: Option<&str>, active_player_action: Option<PlayerAction>) -> Option<ClientCommand> {
    match action {
        Action::CoinChoice { heads } => Some(ClientCommand::ClientCoinChoice(ClientCoinChoice {
            home_choice: heads,
        })),

        Action::ReceiveChoice { receive } => {
            Some(ClientCommand::ClientReceiveChoice(ClientReceiveChoice { receive }))
        }

        Action::PlacePlayer { player_id, coord } => {
            Some(ClientCommand::ClientSetupPlayer(ClientSetupPlayer {
                player_id,
                coordinate: coord,
            }))
        }

        Action::ConfirmSetup => Some(ClientCommand::ClientConfirm(ClientConfirm)),

        Action::KickBall { coord } => {
            Some(ClientCommand::ClientKickoff(ClientKickoff { coordinate: coord }))
        }

        Action::Touchback { player_id } => {
            Some(ClientCommand::ClientTouchback(ClientTouchback { player_id }))
        }

        Action::ActivatePlayer { player_id, player_action, .. } => {
            let action = choice_to_player_action(player_action);
            Some(ClientCommand::ClientActingPlayer(ClientActingPlayer {
                player_id: Some(player_id),
                player_action: Some(action),
                jumping: false,
            }))
        }

        // Java: ClientCommandActingPlayer(null, null, false) — deselect, ending the activation.
        Action::EndPlayerAction => {
            Some(ClientCommand::ClientActingPlayer(ClientActingPlayer {
                player_id: None,
                player_action: None,
                jumping: false,
            }))
        }

        // Java MoveLogicModule:84 (BlitzLogicModule:106, PassBlockLogicModule:74): the Jump button
        // resends the acting player with its current action and the jump flag set.
        Action::DeclareJump => match (active_player_id, active_player_action) {
            (Some(pid), Some(action)) => Some(ClientCommand::ClientActingPlayer(ClientActingPlayer {
                player_id: Some(pid.to_string()),
                player_action: Some(action),
                jumping: true,
            })),
            _ => None,
        },
        Action::ChangePlayerAction { .. } => None,
        Action::BlockKind { .. } => None,
        Action::ThrowTeamMateCommand { .. } => None,

        Action::EndTurn => Some(ClientCommand::ClientEndTurn(ClientEndTurn)),

        Action::Move { path } => Some(ClientCommand::ClientMove(ClientMove {
            move_squares: path,
        })),
        // This encoder's command set has no blitz move; it sends the squares as a move, as it
        // did before `Action::BlitzMove` existed. The Java-shaped command is
        // `ClientCommunication::send_player_blitz_move` (R5.1 owns the encoder's gaps).
        Action::BlitzMove { path } => Some(ClientCommand::ClientMove(ClientMove {
            move_squares: path,
        })),

        Action::Block { defender_id } => {
            Some(ClientCommand::ClientBlock(ClientBlock { defender_id }))
        }

        Action::BlockChoice { die_index, .. } => {
            Some(ClientCommand::ClientBlockChoice(ClientBlockChoice {
                selected_die_index: die_index as i32,
            }))
        }

        Action::PushTo { coord } | Action::Pushback { coord, .. } => {
            Some(ClientCommand::ClientPushback(ClientPushback { pushback_square: coord }))
        }

        Action::FollowUp { follow_up } => {
            Some(ClientCommand::ClientFollowupChoice(ClientFollowupChoice { follow_up }))
        }

        Action::Pass { coord } => {
            Some(ClientCommand::ClientPass(ClientPass { target_coordinate: coord, hail_mary: false }))
        }

        Action::Intercept { attempt } => {
            Some(ClientCommand::ClientInterceptorChoice(ClientInterceptorChoice {
                attempt_interception: attempt,
            }))
        }

        // The protocol struct has no interceptor/skill fields yet (GUI tier); encode the attempt.
        Action::InterceptWithSkill { .. } => {
            Some(ClientCommand::ClientInterceptorChoice(ClientInterceptorChoice {
                attempt_interception: true,
            }))
        }

        Action::HandOff { receiver_id } => {
            Some(ClientCommand::ClientHandOver(ClientHandOver { target_player_id: receiver_id }))
        }

        Action::Foul { target_id } => {
            Some(ClientCommand::ClientFoul(ClientFoul { defender_id: target_id }))
        }

        Action::ThrowTeamMate { player_id, coord } => {
            Some(ClientCommand::ClientThrowTeamMate(ClientThrowTeamMate {
                player_id,
                target_coordinate: coord,
            }))
        }

        Action::KickTeamMate { player_id, coord } => {
            Some(ClientCommand::ClientKickTeamMate(ClientKickTeamMate {
                player_id,
                target_coordinate: coord,
            }))
        }

        Action::HypnoticGaze { target_id } => {
            Some(ClientCommand::ClientGaze(ClientGaze { target_id }))
        }

        Action::UseSkill { skill_id, use_skill } => {
            let pid = active_player_id.unwrap_or("").to_string();
            Some(ClientCommand::ClientUseSkill(ClientUseSkill {
                player_id: pid,
                skill: format!("{skill_id:?}"),
                use_skill,
            }))
        }
        // The simple ClientUseSkill of this encoder has no never-use field: a decline.
        Action::UseSkillNeverUse { skill_id } => {
            let pid = active_player_id.unwrap_or("").to_string();
            Some(ClientCommand::ClientUseSkill(ClientUseSkill {
                player_id: pid,
                skill: format!("{skill_id:?}"),
                use_skill: false,
            }))
        }

        Action::UseReRoll { use_reroll } => {
            Some(ClientCommand::ClientUseReRoll(ClientUseReRoll { use_reroll }))
        }

        // Java `DialogReRollHandler` :56-57: the skill button sends CLIENT_USE_SKILL.
        Action::UseSkillReRoll { skill_id } => {
            let pid = active_player_id.unwrap_or("").to_string();
            Some(ClientCommand::ClientUseSkill(ClientUseSkill {
                player_id: pid,
                skill: format!("{skill_id:?}"),
                use_skill: true,
            }))
        }

        Action::UseApothecary { player_id, use_apothecary, .. } => {
            Some(ClientCommand::ClientUseApothecary(ClientUseApothecary {
                player_id,
                use_apothecary,
            }))
        }

        Action::UseBribe { use_bribe: _ } => {
            // Bribe is handled via confirm / no-op in the Java protocol
            Some(ClientCommand::ClientConfirm(ClientConfirm))
        }

        Action::ArgueTheCall { .. } | Action::KickOffResultChoice { .. } | Action::PuntToCrowd { .. } | Action::PickUpChoice { .. } | Action::BlockOrReRollChoiceForTarget { .. }
        | Action::KeywordSelection { .. } | Action::PositionSelection { .. } => {
            Some(ClientCommand::ClientConfirm(ClientConfirm))
        }

        Action::BuyInducements { home: _, purchases, .. } => {
            let team_id = String::new(); // filled by caller if needed
            Some(ClientCommand::ClientBuyInducements(ClientBuyInducements {
                team_id,
                purchases: purchases
                    .into_iter()
                    .map(|p| (p.id, p.count as i32))
                    .collect(),
            }))
        }

        Action::SelectPlayer { player_id } => {
            Some(ClientCommand::ClientPlayerChoice(ClientPlayerChoice { player_id }))
        }

        Action::SelectWeather { weather } => {
            Some(ClientCommand::ClientSelectWeather(ClientSelectWeather {
                weather: format!("{weather:?}"),
            }))
        }

        Action::WizardSpell { spell, coord } => {
            Some(ClientCommand::ClientWizardSpell(ClientWizardSpell {
                team_id: String::new(),
                spell: format!("{spell:?}"),
                target_coordinate: Some(coord),
            }))
        }

        Action::ThrowBomb { coord } => {
            // Throw bomb is a pass-type action
            Some(ClientCommand::ClientPass(ClientPass { target_coordinate: coord, hail_mary: false }))
        }

        Action::Punt { coord } => {
            // Punt uses the kickoff command (server maps it based on player action context)
            Some(ClientCommand::ClientKickoff(ClientKickoff { coordinate: coord }))
        }

        Action::SelectSkill { .. } => Some(ClientCommand::ClientConfirm(ClientConfirm)),

        Action::PlayCard { card_id: _, target_player_id: _ } => Some(ClientCommand::ClientConfirm(ClientConfirm)),

        Action::UseInducement { inducement_type: _, card_id: _, player_ids: _ } => Some(ClientCommand::ClientConfirm(ClientConfirm)),

        Action::Acknowledge => None,

        Action::MultiBlock { targets } => {
            // Use first defender for the primary block command; server handles both
            let defender_id = targets.first().and_then(|t| t.get_player_id().cloned())?;
            Some(ClientCommand::ClientBlock(ClientBlock { defender_id }))
        }

        Action::Stab { defender_id } => {
            // Stab uses the same ClientBlock command as a regular block
            Some(ClientCommand::ClientBlock(ClientBlock { defender_id }))
        }

        Action::BreatheFire { target_id } => {
            // BreatheFire targets an adjacent opponent (maps to block command)
            Some(ClientCommand::ClientBlock(ClientBlock { defender_id: target_id }))
        }

        Action::ProjectileVomit { target_id } => {
            Some(ClientCommand::ClientBlock(ClientBlock { defender_id: target_id }))
        }

        // Raiding Party target square: Java CLIENT_FIELD_COORDINATE, carried as a 1-square move.
        Action::RaidingPartyTarget { coord } =>
            Some(ClientCommand::ClientMove(ClientMove { move_squares: vec![coord] })),

        // Furious Outburst teleport square (first and second move): Java
        // CLIENT_FIELD_COORDINATE, carried as a 1-square move like Raiding Party above.
        Action::FuriousOutburstSquare { coord } =>
            Some(ClientCommand::ClientMove(ClientMove { move_squares: vec![coord] })),
        Action::PlaceCarriedPlayerSquare { coord } =>
            Some(ClientCommand::ClientMove(ClientMove { move_squares: vec![coord] })),

        Action::HitAndRun { coord } => {
            // HitAndRun move uses the move command with the chosen square, or confirm if declining
            match coord {
                Some(c) => Some(ClientCommand::ClientMove(ClientMove { move_squares: vec![c] })),
                None => Some(ClientCommand::ClientConfirm(ClientConfirm)),
            }
        }

        // Star-player special attacks — map to closest existing protocol commands
        Action::LashOut { target_id } => Some(ClientCommand::ClientBlock(ClientBlock { defender_id: target_id })),
        Action::Bite { target_id } => Some(ClientCommand::ClientBlock(ClientBlock { defender_id: target_id })),
        Action::ArmourRollAttack { target_id } => Some(ClientCommand::ClientBlock(ClientBlock { defender_id: target_id })),
        Action::ThrowKeg { coord } => Some(ClientCommand::ClientPass(ClientPass { target_coordinate: coord, hail_mary: false })),
        // CLIENT_THROW_KEG has no `client_commands` form in this encoder (the server bridge
        // decodes the ffb-protocol command into this action); nothing to send.
        Action::ThrowKegAt { .. } => None,
        // Bridge-only (a decoded CLIENT_FOUL with usingChainsaw); nothing to send from here.
        Action::FoulWithChainsaw { .. } => None,
        // Bridge-only (a decoded CLIENT_MOVE with ballAndChainRrSetting); nothing to send from here.
        Action::MoveWithBallAndChainRr { .. } => None,
        // Bridge-only (a GUI CLIENT_ACTING_PLAYER parked in StepInitSelecting, and the decoded
        // CLIENT_USE_TEAM_MATES_WISDOM); nothing to send from here.
        Action::DeclarePlayer { .. } | Action::UseTeamMatesWisdom | Action::FumbblGameCreated => None,
        Action::CatchOfTheDay => Some(ClientCommand::ClientConfirm(ClientConfirm)),

        // Java's ClientCommandSwoop has no ffb-protocol port yet; the parity harness drives the
        // BB2016/BB2020 swoop in-process, so nothing needs to cross the wire for it.
        Action::Swoop { .. } => None,

        Action::TricksterMove { coord } => {
            Some(ClientCommand::ClientMove(ClientMove { move_squares: vec![coord] }))
        }
        // Safe Pair of Hands square: Java CLIENT_FIELD_COORDINATE, carried as a 1-square move
        // like Raiding Party.
        Action::PlaceBallSquare { coord } =>
            Some(ClientCommand::ClientMove(ClientMove { move_squares: vec![coord] })),

        // Block-specific re-roll actions and card purchase: Java's dedicated commands are ported
        // (`ffb_protocol::commands`: `AnyClientCommand::ClientUseBrawler`, `ClientUseHatred`,
        // `ClientUseProReRollForBlock`, `ClientUseConsummateReRollForBlock`,
        // `ClientUseSingleBlockDieReRoll`, `ClientUseMultiBlockDiceReRoll`, `ClientBuyCard`), but
        // this encoder's simplified `ClientCommand` enum has no variants for them (client wiring:
        // FINISH_BACKLOG R4.6e2 / R5.1).
        Action::UseBrawler { .. } => None,
        Action::UseHatred => None,
        Action::BuyCard { .. } => None,
        Action::UseProReRollForBlock { .. } => None,
        Action::UseNamedProReRollForBlock { .. } => None,
        Action::UseConsummateReRollForBlock { .. } => None,
        Action::UseSingleBlockDieReRoll { .. } => None,
        Action::UseMultiBlockDiceReRoll { .. } => None,

        // Mixed-edition multi-block / player-choice actions
        Action::UseReRollForTarget { .. } => None,
        // This encoder's `ClientUseReRoll` has no source field to name the Mascot / Pro source.
        Action::UseNamedReRoll { .. } => None,
        // Upstream (§U1.5 OPTIONAL_DODGE_MODIFIERS); the Rust client never sends it.
        Action::ReRollModifierChoice { .. } => None,
        Action::LordOfChaosChoice { player_id } => {
            player_id.map(|id| ClientCommand::ClientPlayerChoice(ClientPlayerChoice { player_id: id }))
        }
        Action::IndomitableChoice { player_id } => {
            Some(ClientCommand::ClientPlayerChoice(ClientPlayerChoice { player_id }))
        }
        Action::PlayerChoice { player_id, .. } => {
            player_id.map(|id| ClientCommand::ClientPlayerChoice(ClientPlayerChoice { player_id: id }))
        }

        // Apothecary choice: maps to ClientUseApothecary with no player_id (server resolves from context).
        // Java: ClientCommandApothecaryChoice — no direct protocol equivalent yet; use confirm as fallback.
        Action::ApothecaryChoice { .. } => Some(ClientCommand::ClientConfirm(ClientConfirm)),

        Action::StartGame { .. } => Some(ClientCommand::ClientStartGame(ClientStartGame)),

        // Java: ClientCommandBloodlustAction — maps to ClientConfirm as a fallback.
        Action::BloodlustAction { .. } => Some(ClientCommand::ClientConfirm(ClientConfirm)),

        // Java: ClientCommandPettyCash — team_id determined by home flag.
        Action::PettyCash { home, amount } => {
            let team_id = if active_player_id.is_some() {
                // Use the active player id as a proxy; caller knows which team
                active_player_id.unwrap_or("").to_string()
            } else {
                (if home { "home" } else { "away" }).to_string()
            };
            Some(ClientCommand::ClientPettyCash(ffb_protocol::client_commands::ClientPettyCash {
                team_id,
                amount,
            }))
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffb_engine::action::{Action, InducementPurchase, PlayerActionChoice};
    use ffb_model::types::FieldCoordinate;
    use ffb_protocol::client_commands::ClientCommand;

    fn enc(action: Action) -> ClientCommand {
        encode(action, None, None).expect("encode must return Some")
    }

    /// Java MoveLogicModule:84 `sendActingPlayer(player, actingPlayer.getPlayerAction(), !isJumping())`.
    #[test]
    fn encode_declare_jump_resends_the_acting_player_with_jumping() {
        let cmd = encode(Action::DeclareJump, Some("p1"), Some(ffb_model::enums::PlayerAction::Blitz));
        if let Some(ClientCommand::ClientActingPlayer(a)) = cmd {
            assert_eq!(a.player_id.as_deref(), Some("p1"));
            assert_eq!(a.player_action, Some(ffb_model::enums::PlayerAction::Blitz));
            assert!(a.jumping);
        } else { panic!("expected ClientActingPlayer, got {cmd:?}") }
    }

    #[test]
    fn encode_coin_choice_true() {
        assert!(matches!(enc(Action::CoinChoice { heads: true }), ClientCommand::ClientCoinChoice(c) if c.home_choice));
    }

    #[test]
    fn encode_end_turn() {
        assert!(matches!(enc(Action::EndTurn), ClientCommand::ClientEndTurn(_)));
    }

    #[test]
    fn encode_move() {
        let path = vec![FieldCoordinate::new(10, 7), FieldCoordinate::new(11, 7)];
        if let ClientCommand::ClientMove(m) = enc(Action::Move { path: path.clone() }) {
            assert_eq!(m.move_squares, path);
        } else { panic!("expected ClientMove") }
    }

    #[test]
    fn encode_block() {
        if let ClientCommand::ClientBlock(b) = enc(Action::Block { defender_id: "def".into() }) {
            assert_eq!(b.defender_id, "def");
        } else { panic!("expected ClientBlock") }
    }

    #[test]
    fn encode_pass() {
        let coord = FieldCoordinate::new(15, 7);
        assert!(matches!(enc(Action::Pass { coord }), ClientCommand::ClientPass(_)));
    }

    #[test]
    fn encode_follow_up_true() {
        if let ClientCommand::ClientFollowupChoice(f) = enc(Action::FollowUp { follow_up: true }) {
            assert!(f.follow_up);
        } else { panic!("expected ClientFollowupChoice") }
    }

    #[test]
    fn encode_use_reroll_true() {
        if let ClientCommand::ClientUseReRoll(r) = enc(Action::UseReRoll { use_reroll: true }) {
            assert!(r.use_reroll);
        } else { panic!("expected ClientUseReRoll") }
    }

    #[test]
    fn encode_foul() {
        if let ClientCommand::ClientFoul(f) = enc(Action::Foul { target_id: "victim".into() }) {
            assert_eq!(f.defender_id, "victim");
        } else { panic!("expected ClientFoul") }
    }

    #[test]
    fn encode_pushback() {
        let coord = FieldCoordinate::new(12, 8);
        if let ClientCommand::ClientPushback(p) = enc(Action::PushTo { coord }) {
            assert_eq!(p.pushback_square, coord);
        } else { panic!("expected ClientPushback") }
    }

    #[test]
    fn encode_hand_off() {
        if let ClientCommand::ClientHandOver(h) = enc(Action::HandOff { receiver_id: "recv".into() }) {
            assert_eq!(h.target_player_id, "recv");
        } else { panic!("expected ClientHandOver") }
    }

    #[test]
    fn encode_activate_player_move() {
        if let ClientCommand::ClientActingPlayer(a) = enc(Action::ActivatePlayer {
            player_id: "p1".into(),
            player_action: PlayerActionChoice::Move,
            block_defender_id: None,
        }) {
            assert_eq!(a.player_id.as_deref(), Some("p1"));
            assert_eq!(a.player_action, Some(ffb_model::enums::PlayerAction::Move));
        } else { panic!("expected ClientActingPlayer") }
    }

    #[test]
    fn encode_buy_inducements() {
        let action = Action::BuyInducements {
            home: true,
            purchases: vec![InducementPurchase { id: "wizard".into(), count: 1 }],
            star_player_position_ids: vec![], mercenary_position_ids: vec![], mercenary_skills: vec![],
            staff_position_ids: vec![],
        };
        if let ClientCommand::ClientBuyInducements(b) = enc(action) {
            assert_eq!(b.purchases.len(), 1);
            assert_eq!(b.purchases[0].0, "wizard");
        } else { panic!("expected ClientBuyInducements") }
    }

    #[test]
    fn encode_acknowledge_returns_none() {
        assert!(encode(Action::Acknowledge, None, None).is_none(), "Acknowledge must encode to None");
    }

    #[test]
    fn encode_block_choice() {
        if let ClientCommand::ClientBlockChoice(c) = enc(Action::BlockChoice { die_index: 2, target_id: None }) {
            assert_eq!(c.selected_die_index, 2);
        } else { panic!("expected ClientBlockChoice") }
    }

    #[test]
    fn encode_star_player_attacks_map_to_block() {
        // Star player special attacks map to ClientBlock as fallback protocol command
        assert!(matches!(enc(Action::LashOut { target_id: "t".into() }), ClientCommand::ClientBlock(_)));
        assert!(matches!(enc(Action::Bite { target_id: "t".into() }), ClientCommand::ClientBlock(_)));
        assert!(matches!(enc(Action::ArmourRollAttack { target_id: "t".into() }), ClientCommand::ClientBlock(_)));
    }

    #[test]
    fn encode_trickster_move() {
        let coord = FieldCoordinate::new(9, 6);
        if let ClientCommand::ClientMove(m) = enc(Action::TricksterMove { coord }) {
            assert_eq!(m.move_squares, vec![coord]);
        } else { panic!("expected ClientMove for TricksterMove") }
    }
}

fn choice_to_player_action(choice: PlayerActionChoice) -> PlayerAction {
    match choice {
        PlayerActionChoice::Move => PlayerAction::Move,
        PlayerActionChoice::Blitz => PlayerAction::Blitz,
        PlayerActionChoice::Block => PlayerAction::Block,
        PlayerActionChoice::Stab => PlayerAction::Stab,
        PlayerActionChoice::Chainsaw => PlayerAction::Chainsaw,
        PlayerActionChoice::Foul => PlayerAction::Foul,
        PlayerActionChoice::Pass => PlayerAction::Pass,
        PlayerActionChoice::HandOff => PlayerAction::HandOver,
        // The real client's own declarations (SelectLogicModule): move first, then give/throw.
        PlayerActionChoice::HandOffMove => PlayerAction::HandOverMove,
        PlayerActionChoice::FoulMove => PlayerAction::FoulMove,
        PlayerActionChoice::GazeMove => PlayerAction::GazeMove,
        PlayerActionChoice::ThrowTeamMateMove => PlayerAction::ThrowTeamMateMove,
        PlayerActionChoice::KickTeamMateMove => PlayerAction::KickTeamMateMove,
        PlayerActionChoice::PuntMove => PlayerAction::PuntMove,
        PlayerActionChoice::RemoveConfusion => PlayerAction::RemoveConfusion,
        PlayerActionChoice::Forgo => PlayerAction::Forgo,
        PlayerActionChoice::ThrowBombDeclare => PlayerAction::ThrowBomb,
        PlayerActionChoice::HailMaryBombDeclare => PlayerAction::HailMaryBomb,
        PlayerActionChoice::HailMaryPassDeclare => PlayerAction::HailMaryPass,
        PlayerActionChoice::ThrowKegDeclare => PlayerAction::ThrowKeg,
        PlayerActionChoice::PassMove => PlayerAction::PassMove,
        // A client declares the MOVE form; the throw / give follows as its own command.
        PlayerActionChoice::PassMoveFired => PlayerAction::PassMove,
        PlayerActionChoice::ShotToNothing | PlayerActionChoice::ShotToNothingFired => PlayerAction::PassMove,
        PlayerActionChoice::KickEmBlock => PlayerAction::KickEmBlock,
        PlayerActionChoice::KickEmBlitz => PlayerAction::KickEmBlitz,
        PlayerActionChoice::ViciousVines => PlayerAction::ViciousVines,
        PlayerActionChoice::Chomp => PlayerAction::Chomp,
        PlayerActionChoice::TheFlashingBlade => PlayerAction::TheFlashingBlade,
        PlayerActionChoice::IncorporealMove => PlayerAction::Move,
        PlayerActionChoice::HandOffMoveFired => PlayerAction::HandOverMove,
        PlayerActionChoice::ThrowTeamMate => PlayerAction::ThrowTeamMate,
        PlayerActionChoice::KickTeamMate => PlayerAction::KickTeamMate,
        PlayerActionChoice::HypnoticGaze => PlayerAction::Gaze,
        PlayerActionChoice::ThrowBomb => PlayerAction::ThrowBomb,
        PlayerActionChoice::HailMaryPass => PlayerAction::HailMaryPass,
        PlayerActionChoice::MultipleBlock => PlayerAction::MultipleBlock,
        PlayerActionChoice::RaidingParty => PlayerAction::RaidingParty,
        PlayerActionChoice::FuriousOutburst => PlayerAction::FuriousOutburst,
        PlayerActionChoice::ThrowKeg => PlayerAction::ThrowKeg,
        PlayerActionChoice::WisdomOfTheWhiteDwarf => PlayerAction::WisdomOfTheWhiteDwarf,
        PlayerActionChoice::AutoGazeZoat => PlayerAction::AutoGazeZoat,
        PlayerActionChoice::LookIntoMyEyes => PlayerAction::LookIntoMyEyes,
        PlayerActionChoice::BalefulHex => PlayerAction::BalefulHex,
        PlayerActionChoice::CatchOfTheDay => PlayerAction::CatchOfTheDay,
        PlayerActionChoice::ThenIStartedBlastin => PlayerAction::ThenIStartedBlastin,
        PlayerActionChoice::AllYouCanEat => PlayerAction::AllYouCanEat,
        PlayerActionChoice::Treacherous => PlayerAction::Treacherous,
        PlayerActionChoice::BlackInk => PlayerAction::BlackInk,
        PlayerActionChoice::Swoop => PlayerAction::Swoop,
        PlayerActionChoice::Punt => PlayerAction::Punt,
        PlayerActionChoice::StandUp => PlayerAction::StandUp,
        PlayerActionChoice::StandUpBlitz => PlayerAction::StandUpBlitz,
        PlayerActionChoice::BreatheFire => PlayerAction::BreatheFire,
        PlayerActionChoice::ProjectileVomit => PlayerAction::ProjectileVomit,
        PlayerActionChoice::SecureTheBall => PlayerAction::SecureTheBall,
    }
}
