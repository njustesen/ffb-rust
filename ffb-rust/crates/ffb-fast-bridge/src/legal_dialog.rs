//! What the existing engine's dialog offers at a decision, as fast-core action kinds: the
//! reference of the legal lists' dialog rule (`docs/fast/LEGAL_ACTIONS.md`, "The dialog rule").
//!
//! At every decision of a live game the engine names its prompt (`AgentPrompt`) and, for a
//! prompt with a dialog, Java's dialog parameter (`Game::dialog_parameter`, the parameter the
//! Java server sends to the client). The Java client's `Dialog*Handler` for that dialog, or its
//! client state for a prompt without a dialog (the activation, the move, set-up, the target
//! squares), is what a coach can answer. This module turns that into the set of fast-core
//! action kinds (`ffb_fast::rules::act`) a coach can send, and, where the dialog names the
//! players to choose from, those players.
//!
//! The prompts without a dialog (the player's own action: activation, move, the targets) take
//! the commands the client's action menu and pitch clicks send; they are kept broad on purpose
//! (the action phase is not what this audit is about). The dialogs are exact.

use ffb_engine::step::GameState;
use ffb_fast::board::{Slot, TEAM_SLOTS};
use ffb_fast::rules::act;
use ffb_model::dialog::dialog_id::DialogId;
use ffb_model::prompts::AgentPrompt;

/// A set of action kinds (all kinds are below 128).
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Kinds(pub u128);

impl Kinds {
    pub const fn of(list: &[u8]) -> Kinds {
        let mut m = 0u128;
        let mut i = 0;
        while i < list.len() {
            m |= 1u128 << list[i];
            i += 1;
        }
        Kinds(m)
    }
    pub fn has(self, k: u8) -> bool {
        k < 128 && self.0 >> k & 1 != 0
    }
    pub const fn or(self, o: Kinds) -> Kinds {
        Kinds(self.0 | o.0)
    }
}

/// What the dialog offers: the kinds, a short name of the dialog (for the report), and the
/// players it names for the player kinds (`None`: not restricted).
pub struct Offer {
    pub kinds: Kinds,
    pub name: String,
    /// The players a player-choice dialog lists (SELECT_PLAYER, SHADOW_CHOICE, SAVAGERY_TARGET
    /// name one of them).
    pub players: Option<Vec<Slot>>,
    /// The skills a re-roll dialog names (DialogReRollProperties' re-roll skill and modifying
    /// skill): the client's buttons send their use (`sendUseSkill(skill, true)`), so USE_SKILL
    /// is offered with `a` 1 and one of these skills only.
    pub skills_yes: Option<Vec<u8>>,
}

const ENDS: Kinds = Kinds::of(&[act::END_PLAYER_ACTION, act::END_TURN]);
const RE_ROLL: Kinds = Kinds::of(&[act::DECLINE_RE_ROLL, act::USE_RE_ROLL]);
const BLOCK_RE_ROLLS: Kinds = Kinds::of(&[
    act::DECLINE_RE_ROLL,
    act::USE_RE_ROLL,
    act::USE_BRAWLER,
    act::USE_PRO_BLOCK,
    act::USE_SINGLE_BLOCK_DIE,
    act::USE_MULTI_BLOCK_DICE,
]);
/// The player's own action (no dialog): the client's action menu and pitch clicks.
const ACTION: Kinds = Kinds::of(&[
    act::ACTIVATE,
    act::ACTIVATE_BLOCK,
    act::ACTIVATE_WITH_TARGET,
    act::ACTIVATE_SKILL_MOVE,
    act::MOVE,
    act::BLITZ_MOVE,
    act::END_PLAYER_ACTION,
    act::END_TURN,
    act::BLOCK,
    act::DECLARE_JUMP,
    act::USE_SKILL,
    act::PASS,
    act::HAND_OFF,
    act::FOUL,
    act::THROW_TEAM_MATE,
    act::MULTI_BLOCK,
    act::SELECT_PLAYER,
]);

/// The slot of a player id in the engine's game (home players from 0, away from 32).
pub fn slot_of(gs: &GameState, id: &str) -> Option<Slot> {
    let g = &gs.game;
    if let Some(i) = g.team_home.players.iter().position(|p| p.id == id) {
        return Some(i as Slot);
    }
    g.team_away.players.iter().position(|p| p.id == id).map(|i| (TEAM_SLOTS + i) as Slot)
}

fn slots(gs: &GameState, ids: &[String]) -> Vec<Slot> {
    ids.iter().filter_map(|id| slot_of(gs, id)).collect()
}

/// The offer of the engine's current prompt; `None` when there is no prompt.
pub fn offer(gs: &GameState) -> Option<Offer> {
    use AgentPrompt as P;
    let prompt = gs.current_prompt()?;
    let game = &gs.game;
    let dialog = game.dialog_parameter.as_ref();
    let json = dialog.and_then(|d| d.to_json_value(game.rules).ok()).unwrap_or(serde_json::Value::Null);
    let did = dialog.map(|d| d.get_id());
    let variant = crate::decider_ref::prompt_kind(gs);
    let mut name = match did {
        Some(d) => format!("{variant}/{}", d.get_name()),
        None => variant.to_string(),
    };
    let mut players = None;
    let mut skills_yes = None;
    let k = |l: &[u8]| Kinds::of(l);
    // The Java block roll dialog (bb2025 `DialogBlockRollPropertiesParameter`): the attacker's
    // dialog with the dice and the re-roll options when he chooses (positive dice count); when
    // the defender chooses, first the attacker's re-roll dialog (re-rolls only, no die), then the
    // defender's (the die only).
    //
    // m33: which of the two the decision is comes from the engine's prompt, not the dialog's
    // `choosingTeamId`: the engine shows no dialog after the attacker declines, so its dialog is
    // still the attacker's while its prompt (`BlockChoice`, `own_choice` false) is the
    // defender's die; and where the dialog lists the attacker only re-rolls the engine's prompts
    // do not offer (Hatred, a SINGLE_DIE skill, the Team Mascot), the engine asks the defender's
    // die at once. The prompt is what the engine takes.
    let defender_die = matches!(prompt, P::BlockChoice { own_choice: false, .. });
    let block_dialog = |name: &mut String| -> Kinds {
        let nr = json["nrOfDice"].as_i64().unwrap_or(0);
        if nr > 0 {
            BLOCK_RE_ROLLS.or(k(&[act::BLOCK_CHOICE]))
        } else if !defender_die {
            name.push_str(" (attacker re-roll)");
            BLOCK_RE_ROLLS
        } else {
            name.push_str(" (defender die)");
            k(&[act::BLOCK_CHOICE])
        }
    };
    // (12-30) The end of a committed, unmoved blitz: the client's deselect opens
    // DialogConfirmEndAction (bb2025 StepInitSelecting :149-154) and its yes sends
    // CLIENT_CONFIRM; the fast list holds the two as one ACKNOWLEDGE (listed only while
    // `init_selecting::confirm_open` holds; the bridge sends both, `legal_bridge::pre_command`).
    const CONFIRM: Kinds = Kinds::of(&[act::ACKNOWLEDGE]);
    let kinds = match prompt {
        P::ActivatePlayer { .. } => k(&[act::ACTIVATE, act::ACTIVATE_BLOCK, act::ACTIVATE_WITH_TARGET, act::ACTIVATE_SKILL_MOVE, act::END_TURN]),
        P::Move { .. } | P::KickoffReturn { .. } => ACTION.or(CONFIRM),
        P::BlockTarget { .. } | P::ReBlockTarget { .. } | P::BlockKind { .. } => {
            k(&[act::BLOCK, act::USE_SKILL, act::SELECT_PLAYER]).or(ENDS).or(CONFIRM)
        }
        // The Gored by the Bull question at a blitz: the client is still in its BLITZ state
        // (`BlitzLogicModule`, a MoveLogicModule): the blitzer may move on, jump, end, or block
        // with or without the skill (12-27; the moves were flagged before).
        P::BlitzBlockSkill { .. } => k(&[act::BLOCK, act::USE_SKILL, act::SELECT_PLAYER, act::MOVE, act::BLITZ_MOVE, act::DECLARE_JUMP]).or(ENDS).or(CONFIRM),
        // The engine's prompt names the opponents next to the blitzer only; the client's
        // `SelectBlitzTargetLogicModule` also sends a reachable one and the blitzer himself
        // (12-27: the "residue" of round m31 was this map, not the list). The players are not
        // restricted here; the list's own reach rule is checked by its unit tests.
        P::BlitzTarget { .. } => k(&[act::SELECT_PLAYER, act::USE_SKILL]).or(ENDS),
        P::GazeTarget { .. } => k(&[act::SELECT_PLAYER, act::USE_SKILL]).or(ENDS),
        // (ACTIVATE: the multiple blocker's own skill declarations, `SynchronousMultiBlockLogicModule`.)
        P::MultiBlockTargets { .. } => k(&[act::MULTI_BLOCK, act::ACTIVATE]).or(ENDS),
        P::ThrowTeamMateTarget { .. } => k(&[act::THROW_TEAM_MATE]).or(ENDS),
        P::PuntTarget { .. } => k(&[act::PUNT, act::PUNT_TO_CROWD]).or(ENDS),
        P::PuntToCrowd { .. } => k(&[act::PUNT_TO_CROWD]),
        P::SwoopTarget { .. } => k(&[act::SWOOP]),
        // (12-30) The decline: HitAndRunLogicModule :46-49 sends CLIENT_END_TURN.
        P::HitAndRun { .. } => k(&[act::HIT_AND_RUN, act::END_TURN]),
        P::FuriousOutburstSquare { .. } => k(&[act::FURIOUS_OUTBURST_SQUARE]).or(ENDS),
        P::RaidingParty { .. } => k(&[act::RAIDING_PARTY_TARGET]),
        P::BlastinTarget { candidates, .. } => {
            players = Some(slots(gs, candidates));
            k(&[act::SELECT_PLAYER, act::END_TURN])
        }
        // (12-30) END_MOVE: TricksterLogicModule :58-61 sends CLIENT_END_TURN (TRICKSTER).
        P::TricksterMove { .. } => k(&[act::TRICKSTER_MOVE, act::END_TURN]),
        P::PlaceBallSquare { .. } => k(&[act::PLACE_BALL_SQUARE]),
        P::PlaceCarriedPlayer { .. } => Kinds(0),
        P::Pushback { .. } => k(&[act::PUSH_TO]),
        P::FollowUp { .. } => k(&[act::FOLLOWUP]),
        P::BlockChoice { .. } | P::BlockSkillReRoll { .. } | P::BlockChoiceProperties { .. } => block_dialog(&mut name),
        P::ReRollOffer { .. } if did == Some(DialogId::BLOCK_ROLL_PROPERTIES) => block_dialog(&mut name),
        P::ReRollOffer { action, .. } => {
            name = format!("{name} {action}");
            // m34: the skills the re-roll dialog names (`skill`, `modifyingSkill`): the Java
            // client's DialogReRollPropertiesHandler sends USE_SKILL(skill, true) for them.
            let named: Vec<u8> = ["skill", "modifyingSkill"]
                .iter()
                .filter_map(|key| ffb_model::factory::skill_factory::SkillFactory::from_json_value_in(game.rules, json.get(*key)).ok().flatten())
                .map(|s| s as u8)
                .collect();
            // (m37 r11) The re-roll modifier choice with options: the client's option buttons
            // send CLIENT_RE_ROLL_MODIFIER_CHOICE.
            let options = did == Some(DialogId::RE_ROLL_MODIFIER_CHOICE)
                && json["modifierOptions"].as_array().is_some_and(|o| !o.is_empty());
            let base = if options { RE_ROLL.or(k(&[act::RE_ROLL_MODIFIER_CHOICE])) } else { RE_ROLL };
            if named.is_empty() {
                base
            } else {
                skills_yes = Some(named);
                base.or(k(&[act::USE_SKILL]))
            }
        }
        P::ReRollForTargets { .. } | P::BlockRollsForTargets { .. } => {
            k(&[act::RE_ROLL_FOR_TARGET, act::BLOCK_CHOICE_FOR_TARGET, act::BLOCK_CHOICE, act::ACKNOWLEDGE])
        }
        P::SkillUse { skill_name, .. } => {
            name = format!("{name} {skill_name}");
            k(&[act::USE_SKILL])
        }
        P::PilingOn { .. } | P::DefenderAction { .. } | P::KickSkill { .. } => k(&[act::USE_SKILL]),
        P::Interception { candidates, .. } => {
            players = Some(slots(gs, candidates));
            k(&[act::INTERCEPT, act::SELECT_PLAYER, act::SELECT_NONE, act::USE_SKILL])
        }
        P::ApothecaryChoice { .. } | P::UseApothecary { .. } => k(&[act::USE_APOTHECARY]),
        // (m37 r12) A description that offers the Bretonnian Pastries (`inducementType`): the
        // client's inducement button sends CLIENT_USE_INDUCEMENT for that player.
        P::UseApothecaries { .. } => {
            let pastries = json["injuryDescriptions"]
                .as_array()
                .is_some_and(|ds| ds.iter().any(|d| d.get("inducementType").is_some_and(|t| !t.is_null())));
            if pastries {
                k(&[act::USE_APOTHECARY, act::ACKNOWLEDGE, act::USE_INDUCEMENT])
            } else {
                k(&[act::USE_APOTHECARY, act::ACKNOWLEDGE])
            }
        }
        P::RegenerationReRolls { .. } => k(&[act::USE_INDUCEMENT, act::ACKNOWLEDGE]),
        P::SelectPosition { .. } => k(&[act::POSITION_SELECTION]),
        P::SelectKeyword { .. } => k(&[act::KEYWORD_SELECTION]),
        P::TeamSetup { .. } | P::SwarmingPlacement { .. } | P::SwarmingPlayers { .. } => k(&[act::PLACE_PLAYER, act::CONFIRM_SETUP]),
        P::SetupError { .. } => k(&[act::PLACE_PLAYER, act::CONFIRM_SETUP]),
        P::CoinChoice { .. } => k(&[act::COIN_CHOICE]),
        P::ReceiveChoice { .. } => k(&[act::RECEIVE_CHOICE]),
        P::Touchback { eligible_players } => {
            players = Some(eligible_players.iter().filter_map(|(id, _)| slot_of(gs, id)).collect());
            k(&[act::TOUCHBACK])
        }
        P::KickBall => k(&[act::KICK_BALL]),
        P::KickoffEventPlacement { .. } => k(&[act::PLACE_PLAYER, act::END_TURN, act::CONFIRM_SETUP, act::KICKOFF_CHOICE, act::SELECT_PLAYER]),
        P::BombRethrow { .. } | P::DumpOffTarget { .. } => k(&[act::PASS, act::ACTIVATE]).or(ENDS),
        P::BuyCards { .. } | P::BuyInducements { .. } | P::BuyPrayersAndInducements { .. } => k(&[act::BUY_NOTHING, act::BUY_INDUCEMENTS]),
        P::PettyCash { .. } | P::WinningsReRoll { .. } | P::Journeymen { .. } | P::IllegalSubstitution { .. } => Kinds(0),
        P::UseInducement { .. } => k(&[act::USE_INDUCEMENT, act::ACKNOWLEDGE]),
        P::WizardSpell { .. } => k(&[act::WIZARD_SPELL, act::ACKNOWLEDGE]),
        P::SelectSkill { .. } => k(&[act::SELECT_SKILL]),
        P::SelectWeather { .. } => k(&[act::SELECT_WEATHER, act::ACKNOWLEDGE]),
        P::ArgueTheCall { .. } => k(&[act::ARGUE_THE_CALL, act::ARGUE_PLAYERS]),
        P::Bribes { .. } | P::BriberyAndCorruption { .. } => k(&[act::USE_BRIBE, act::BRIBE_PLAYERS]),
        P::KickOffResult { .. } => k(&[act::KICKOFF_RESULT_CHOICE]),
        P::PickUpChoice { .. } => k(&[act::PICK_UP_CHOICE]),
        P::BloodlustAction { .. } => k(&[act::BLOODLUST_ACTION]),
        P::ConcedeGame { .. } | P::ConfirmEndAction { .. } | P::InformationOkay { .. } | P::GameStatistics => k(&[act::ACKNOWLEDGE]),
        P::StartGame => k(&[act::ACKNOWLEDGE]),
        P::PlayerChoice { eligible_players, reason, .. } => {
            name = format!("{name} {reason}");
            players = Some(slots(gs, eligible_players));
            let min = json["minSelects"].as_i64().unwrap_or(0);
            match reason.as_str() {
                "MVP" => k(&[act::MVP_NOMINATION]),
                "PICK_ME_UP" => k(&[act::PICK_ME_UP]),
                "SHADOWING" | "TENTACLES" => k(&[act::SHADOW_CHOICE]),
                "ANIMAL_SAVAGERY" => k(&[act::SAVAGERY_TARGET]),
                "IRON_MAN" | "KNUCKLE_DUSTERS" | "BLESSED_STATUE_OF_NUFFLE" => k(&[act::PRAYER_CHOICE]),
                // The multi-player choice: a set (KICKOFF_CHOICE), one player or nobody, as
                // the agents answer it; the step shares its state with the placement that
                // follows (END_TURN / CONFIRM_SETUP end it there), so those are the union.
                "SOLID_DEFENCE" | "CHARGE" => {
                    k(&[act::KICKOFF_CHOICE, act::SELECT_PLAYER, act::SELECT_NONE, act::END_TURN, act::CONFIRM_SETUP])
                }
                _ if min > 0 => k(&[act::SELECT_PLAYER]),
                _ => k(&[act::SELECT_PLAYER, act::SELECT_NONE]),
            }
        }
    };
    Some(Offer { kinds, name, players, skills_yes })
}

/// Whether the fast code's action `a` is an answer the dialog offers: its kind is offered, and
/// a player kind names one of the dialog's players.
pub fn offers(o: &Offer, a: &ffb_fast::rules::Action) -> bool {
    if !o.kinds.has(a.kind) {
        return false;
    }
    if let (Some(s), act::USE_SKILL) = (&o.skills_yes, a.kind) {
        return a.a == 1 && a.b >= 0 && s.contains(&(a.b as u8));
    }
    match (&o.players, a.kind) {
        (Some(p), act::SELECT_PLAYER | act::SAVAGERY_TARGET | act::TOUCHBACK) => p.contains(&(a.a as Slot)),
        (Some(p), act::SHADOW_CHOICE) => a.a == ffb_fast::steps::NO_PLAYER || p.contains(&(a.a as Slot)),
        _ => true,
    }
}
