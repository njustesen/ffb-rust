//! Who answers the current decision and what it asks, in a form that does not depend on the
//! step payloads' layout (`Game::decider`, `Game::prompt`; `docs/fast/SEARCH_API.md`).
//!
//! Both are computed on call from the waiting entry and the position: no state is kept, and a
//! game that never calls them pays nothing.
//!
//! The coach follows the existing engine's routing of its prompt (`ffb-server` `bot::addressee`,
//! after the Java client's `Dialog*Handler`s): a prompt without a dialog (activation, move,
//! set-up, pushback, kick-off placements) is the playing coach's (`home_playing`, which the
//! engine switches for set-up, kick-off events and pass blocks); a dialog goes to the coach of
//! the team or player it names. The differential check is in `ffb-fast-bridge` `legal_probe`
//! (`DECIDER` lines of a live `fast-bench --diff --legal` run).
//!
//! One fast wait can stand for two engine prompts in a row: StepBlockRoll's re-roll offer (the
//! attacker's) and its die choice (the defender's coach when the defender chooses). The decider
//! is the coach of the prompt the engine shows first: the attacker while a re-roll of the block
//! is still open to him, else the die chooser. The list at such a wait holds both coaches'
//! answers; [`Prompt::block`] says who chooses the die.

use crate::board::{is_home_slot, Slot, NO_SLOT, SLOTS};
use crate::dice::Dice;
use crate::enums::{SkillId, StepId};
use crate::machine::Machine;
use crate::rules::{Action, Ctx};
use crate::stack::Entry;
use crate::state::Position;
use crate::steps::FieldKind;

/// The kind of question a decision asks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PromptKind {
    /// No decision (the game is over, stopped or unported).
    None,
    /// Choose a player and declare his action (StepInitSelecting, nobody acting).
    Activation,
    /// The declared player's next command: a move, a target, the end of the action
    /// (StepInitSelecting with a player, StepInitMoving, StepInitBlocking, StepInitFouling,
    /// StepInitPassing, StepSelectBlitzTarget, StepHandOver, StepInitThrowTeamMate).
    Action,
    /// Set-up: place players, confirm (StepSetup, StepSwarming).
    Setup,
    /// The kick: the square to kick to (StepKickoff).
    Kick,
    /// A kick-off event that moves players (Quick Snap, Blitz, Solid Defence, Charge, High Kick:
    /// StepApplyKickoffResult) or the kick-off return.
    KickoffEvent,
    /// The touchback: the player who gets the ball.
    Touchback,
    /// The coin toss call.
    CoinChoice,
    /// Kick or receive.
    ReceiveChoice,
    /// The block dice: re-roll them, or choose the die (StepBlockRoll, StepBlockRollMultiple).
    BlockDice,
    /// The pushback square (StepPushback).
    Pushback,
    /// Follow up or not (StepFollowup).
    FollowUp,
    /// A failed roll: re-roll it or not (dodge, rush, pick-up, catch, pass, the negative traits,
    /// jump, stand-up and the others).
    ReRoll,
    /// A skill-use question that is not a re-roll (Diving Tackle, Shadowing, Tentacles, Wrestle,
    /// Juggernaut, Dodge in a block, Kick, the Saboteur question...).
    SkillUse,
    /// An interception: who intercepts, or nobody.
    Interception,
    /// The apothecary.
    Apothecary,
    /// Argue the call, use a bribe (StepBribes, StepEndTurn).
    Bribe,
    /// The most valuable player.
    Mvp,
    /// Any other question.
    Other,
}

/// The re-roll sources the rules offer the subject player for the failed roll (each `true` when
/// it can be used now). Computed from the position, not from the list: a source the list does
/// not hold (a mascot through a named team re-roll) shows here as the team re-roll.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ReRollSources {
    /// A team re-roll (`reroll::team_available`).
    pub team: bool,
    /// Pro (`reroll::pro_available`).
    pub pro: bool,
    /// The player's unused skill that re-rolls this action (Dodge, Sure Feet, Sure Hands, Catch,
    /// Pass...), if any.
    pub skill: Option<SkillId>,
}

/// The block dice of a block-dice decision.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BlockDice {
    /// How many dice are rolled.
    pub n: u8,
    /// The faces, `faces[..n]`, numbered as the engine's prompt numbers them (1 Skull, 2 Both
    /// Down, 3 and 4 Pushback, 5 Pow/Push, 6 Pow); 0 past `n`.
    pub faces: [u8; 5],
    /// The die is the home coach's choice (`false`: the away coach's).
    pub chooser_home: bool,
    /// The attacker chooses (more dice than the defender's).
    pub attacker_chooses: bool,
}

/// What the current decision asks. Plain data: no allocation, `Copy`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Prompt {
    pub kind: PromptKind,
    /// The waiting step (for finer distinctions than `kind`).
    pub step: StepId,
    /// [`decider`]: the home coach answers.
    pub home: bool,
    /// The player the question is about: the acting player, the defender who is asked, the
    /// thrower, the injured player; `NO_SLOT` when it is about no player.
    pub subject: Slot,
    /// The action the failed roll belongs to, by the engine's name ("Dodge", "Rush",
    /// "Pick Up", "Catch", "com.fumbbl.ffb.skill.common.Pass", "Block"...), when the step holds
    /// one.
    pub rerolled_action: Option<&'static str>,
    /// The re-roll sources on offer (meaningful for [`PromptKind::ReRoll`] and
    /// [`PromptKind::BlockDice`]).
    pub sources: ReRollSources,
    /// The die roll the decision follows, when the step holds it.
    pub roll: Option<i16>,
    /// The minimum roll needed, when the step holds it or the rules give it directly (pass,
    /// rush).
    pub minimum_roll: Option<i16>,
    /// A pass decision after a fumbled throw.
    pub fumble: bool,
    /// The block dice of a [`PromptKind::BlockDice`] decision.
    pub block: Option<BlockDice>,
}

/// The value of the step field named `json` (the engine's JSON key) in `e`: the payload word,
/// or its packed bits, less the field's bias. `None`: the step has no such field, or the field
/// has no value (a phase-gated field not written).
fn field(e: &Entry, json: &str) -> Option<(i32, FieldKind)> {
    let def = crate::steps::def(e.step)?;
    let f = def.fields.iter().find(|f| f.json == json)?;
    if f.phase != 0 && e.phase & f.phase == 0 {
        return None;
    }
    let w = e.p[f.at] as i32;
    let v = if f.bits == 0 {
        w
    } else {
        let mask = (1i32 << f.bits) - 1;
        let cut = (w >> f.shift) & mask;
        match f.kind {
            // Names are indexes: never negative.
            FieldKind::Names(_) => cut,
            _ if cut >> (f.bits - 1) != 0 => cut - (mask + 1),
            _ => cut,
        }
    };
    Some((v - f.bias as i32, f.kind))
}

/// The name a `Names` field holds (`None`: no field, or no value).
fn name_field(e: &Entry, json: &str) -> Option<&'static str> {
    match field(e, json)? {
        (v, FieldKind::Names(names)) if v >= 0 => names.get(v as usize).copied(),
        _ => None,
    }
}

#[inline]
fn owner(_pos: &Position, slot: Slot) -> Option<bool> {
    if slot == NO_SLOT || slot as usize >= SLOTS {
        None
    } else {
        Some(is_home_slot(slot))
    }
}

/// Whether StepFollowup waits on the defender's Fend or Taunt question (a skill he has and has
/// not answered) rather than on the attacker's follow-up choice.
pub(crate) fn followup_question(pos: &Position, e: &Entry) -> bool {
    use crate::steps::followup::{USING_FEND, USING_TAUNT};
    let d = pos.g.defender;
    d != NO_SLOT
        && (d as usize) < SLOTS
        && (pos.players[d as usize].has_skill(SkillId::Fend) && e.p[USING_FEND] == 0
            || pos.players[d as usize].has_skill(SkillId::Taunt) && e.p[USING_TAUNT] == 0)
}

/// StepMoveDodge waits on the Arm Bar choice (`fail_dodge` with several opposing Arm Bar
/// players next to the square left, the ARM_BAR player-choice dialog shown), not on the re-roll
/// offer: the step's `move_dodge::ARM_BAR_WAIT` bit.
pub(crate) fn arm_bar_wait(_pos: &Position, e: &Entry) -> bool {
    e.p[crate::steps::move_dodge::ROLL] & crate::steps::move_dodge::ARM_BAR_WAIT != 0
}

/// The coach who answers the current decision: `true` the home coach. With no decision, the
/// playing coach.
pub fn decider(m: &Machine<Action>, pos: &Position) -> bool {
    let home = pos.g.home_playing;
    let Some(e) = m.current() else { return home };
    match e.step {
        // The block dialog's choosing team: the other team's coach while the step waits for the
        // defender's die (`block_roll::PH_DEFENDER_DIE`), else the playing coach.
        StepId::BlockRoll => {
            if e.phase & crate::steps::block_roll::PH_DEFENDER_DIE != 0 {
                !home
            } else {
                home
            }
        }
        // DialogTouchbackHandler: the receiving coach, who does not play.
        StepId::Touchback => !home,
        // DialogInterceptionHandler: the coach who does not own the thrower.
        StepId::Intercept => owner(pos, pos.g.thrower).map_or(!home, |h| !h),
        // The injury modification question: the player the step asks (`playerId`: the
        // modification's attacker, or the acting player).
        StepId::HandleDropPlayerContext
            if e.phase & crate::steps::handle_drop_player_context::PH_ASKED != 0
                && e.p[crate::steps::handle_drop_player_context::PLAYER] > 0 =>
        {
            owner(pos, (e.p[crate::steps::handle_drop_player_context::PLAYER] - 1) as Slot).unwrap_or(home)
        }
        // The RAISE_DEAD position choice: the raising team, the dead player's opponents.
        StepId::Apothecary if e.phase & crate::steps::apothecary::PH_RAISE_ASKED != 0 => crate::steps::apothecary::result(e)
            .and_then(|i| owner(pos, i.defender))
            .map_or(home, |h| !h),
        // (m37 r12) The RAISE_DEAD position question of the multiple block: the raising team.
        StepId::ApothecaryMultiple if e.phase & crate::steps::multi_block::apothecary_multiple::PH_RAISE_ASKED != 0 => {
            crate::steps::multi_block::apothecary_multiple::raising_team(pos, e) == 0
        }
        // The keyword question of Getting Even in the multiple block: the named player's coach.
        StepId::ApothecaryMultiple if crate::steps::multi_block::apothecary_multiple::keyword_question(pos, e).is_some() => {
            crate::steps::multi_block::apothecary_multiple::keyword_question(pos, e)
                .and_then(|(s, _)| owner(pos, s))
                .unwrap_or(home)
        }
        // The apothecaries dialog of the multiple block: the step's team (the acting team's or
        // the other's).
        StepId::ApothecaryMultiple => crate::steps::multi_block::apothecary_multiple::team_home(pos, e),
        // The apothecary dialog names the injured player.
        StepId::Apothecary => crate::steps::apothecary::result(e)
            .and_then(|i| owner(pos, i.defender))
            .unwrap_or(home),
        // A prayer's player and skill dialogs: the praying team (the step's TEAM: 2 home,
        // 1 away), not the playing one (the pre-game prayers of both teams run in StartGame).
        StepId::Prayer => match e.p[crate::steps::prayer::TEAM] {
            2 => true,
            1 => false,
            _ => home,
        },
        // DialogReceiveChoice's choosingTeamId: the coin toss's winner.
        StepId::ReceiveChoice => match e.p[crate::steps::receive_choice::CHOOSING_TEAM] {
            2 => true,
            1 => false,
            _ => home,
        },
        // The MVP nomination (DialogPlayerChoice's teamId): the home team's while it has
        // nominations open, then the away team's (`end_game::mvp`).
        StepId::Mvp => {
            use crate::steps::end_game::mvp::{HOME_CHOICES, HOME_MVPS};
            e.p[HOME_MVPS] == 0 || e.p[HOME_CHOICES] < e.p[HOME_MVPS]
        }
        // The Tentacles player's re-roll offer: his coach (the dialog names him; he is the
        // game's defender while the step waits).
        StepId::Tentacles if crate::steps::tentacles::offer_waiting(e) => owner(pos, pos.g.defender).unwrap_or(!home),
        // The trap door's re-roll offer: the fallen player's coach (`show_dialog(..,
        // !acting_team.has_player(player))`; a player of the other team is offered his single-die
        // skill, m33).
        StepId::TrapDoor if e.p[crate::steps::trap_door::PLAYER] & crate::steps::trap_door::PLAYER_MASK > 0 => {
            owner(pos, ((e.p[crate::steps::trap_door::PLAYER] & crate::steps::trap_door::PLAYER_MASK) - 1) as Slot).unwrap_or(home)
        }
        // The other coach's player choices: the shadower, the tentacles player, the diving
        // tackler, Pick-me-up's players, and the Trickster question (the blocked player's
        // skill; his move and the pick-up choice after it are the playing coach's).
        StepId::Shadowing | StepId::Tentacles | StepId::DivingTackle | StepId::PickMeUp => !home,
        // (m37 r9) A leap's Diving Tackle player choice (`check_diving_tackle_1121`: the dialog
        // to the team that does not play).
        StepId::Jump if crate::steps::jump::waiting_for_diving_tackle(e) => !home,
        StepId::Trickster if (e.p[crate::steps::trickster::FLAGS] >> crate::steps::trickster::USING_SHIFT) & 3 == 0 => !home,
        // The defender's skills in a block: Fend and Taunt at the follow-up (asked before the
        // attacker's choice), Dodge, the dump-off.
        StepId::Followup => {
            let d = pos.g.defender;
            if followup_question(pos, e) {
                owner(pos, d).unwrap_or(home)
            } else {
                home
            }
        }
        StepId::BlockDodge | StepId::DumpOff => owner(pos, pos.g.defender).unwrap_or(home),
        StepId::InitPassing if pos.g.turn_mode == crate::enums::TurnMode::DumpOff => owner(pos, pos.g.thrower).unwrap_or(home),
        // (m37 r10, from the other lane) A dump-off thrower is asked his own Pass question (the
        // list arm already lists his skills).
        StepId::Pass if pos.g.thrower_action == Some(crate::enums::PlayerAction::DumpOff) => owner(pos, pos.g.thrower).unwrap_or(home),
        // Wrestle: the attacker is asked first (when he has it), then the defender.
        StepId::Wrestle => {
            use crate::steps::wrestle::USING_ATTACKER;
            let a = pos.acting.slot;
            let attacker_asks = e.p[USING_ATTACKER] == 0 && a != NO_SLOT && pos.players[a as usize].has_skill(SkillId::Wrestle);
            if attacker_asks {
                home
            } else {
                owner(pos, pos.g.defender).unwrap_or(home)
            }
        }
        // Saboteur: the side the step asks (`drop_falling_players::asked_side`).
        StepId::DropFallingPlayers => match crate::steps::drop_falling_players::asked_side(pos, e) {
            Some(true) => owner(pos, pos.g.defender).unwrap_or(home),
            Some(false) => owner(pos, pos.acting.slot).unwrap_or(home),
            None => home,
        },
        // The Diving Catch choice (`ask_for_diving_catch`): the acting team in ASK_ACTIVE, the
        // other team in ASK_PASSIVE (the step phase in the low three bits of its phase word).
        StepId::CatchScatterThrowIn
            if e.phase & crate::steps::catch_scatter_throw_in::PH_IDS != 0
                && e.p[crate::steps::catch_scatter_throw_in::CATCHER] == 0
                && e.p[crate::steps::catch_scatter_throw_in::PHASE] & 7 == crate::steps::catch_scatter_throw_in::phase::ASK_PASSIVE =>
        {
            !home
        }
        // The Arm Bar choice of a failed dodge with several Arm Bar players (`fail_dodge`): the
        // other coach (`move_dodge::ARM_BAR_WAIT`).
        StepId::MoveDodge if arm_bar_wait(pos, e) => !home,
        // A catch re-roll: the catcher's coach.
        StepId::CatchScatterThrowIn if kind_of(e, pos) == PromptKind::ReRoll && e.p[crate::steps::catch_scatter_throw_in::CATCHER] > 0 => {
            owner(pos, (e.p[crate::steps::catch_scatter_throw_in::CATCHER] - 1) as Slot).unwrap_or(home)
        }
        // The pushback: the pushed player's coach for his Stand Firm and Side Step questions
        // and for the square once he side-steps; the attacker's otherwise (Grab, the plain push).
        StepId::Pushback => pushback_decider(m, pos, e).unwrap_or(home),
        // The purchases: the team whose phase it is.
        StepId::BuyInducements => match e.p[crate::steps::buy_inducements::PHASE] {
            crate::steps::buy_inducements::HOME => true,
            crate::steps::buy_inducements::AWAY => false,
            _ => home,
        },
        // The Star of the Show question: the scorer's coach (DialogSkillUseParameter).
        StepId::EndTurn if crate::steps::end_turn::star_waiting(pos, e).is_some() => {
            crate::steps::end_turn::star_waiting(pos, e).and_then(|s| owner(pos, s)).unwrap_or(home)
        }
        // `secret_weapon_gates`: argue the call away, home, then the bribes away, home.
        StepId::EndTurn => {
            use crate::steps::end_turn::{PH_ARGUE_AWAY, PH_ARGUE_HOME, PH_BRIBES_AWAY};
            !(e.phase & PH_ARGUE_AWAY == 0 || e.phase & PH_ARGUE_HOME != 0 && e.phase & PH_BRIBES_AWAY == 0)
        }
        _ => home,
    }
}

/// StepPushback's coach: the pushed player's for his Stand Firm and Side Step questions and for
/// the square once he side-steps (`answer_of` true); `None` (the playing coach) otherwise: the
/// Grab question and the plain push.
fn pushback_decider(m: &Machine<Action>, pos: &Position, e: &Entry) -> Option<bool> {
    use crate::steps::pushback::{answer, chain_count, waiting_player, Held, SIDE_STEP, STAND_FIRM};
    // (m37 r14) With the step's continuation entries (a long chain, a third answer).
    let h = Held::of_stack(&m.stack);
    let (p, _) = waiting_player(pos, e, &h)?;
    let at = chain_count(e, &h);
    let side = answer(e, &h, SIDE_STEP, p, at);
    if side == Some(true) {
        return owner(pos, p);
    }
    let pd = &pos.players[p as usize];
    if pd.has_skill(SkillId::StandFirm) && answer(e, &h, STAND_FIRM, p, at).is_none() {
        return owner(pos, p);
    }
    if pd.has_prop(crate::props::prop::CAN_CHOOSE_OWN_PUSHED_BACK_SQUARE) && side.is_none() {
        // Grab cancels the game's defender's Side Step (the attacker is asked Grab instead).
        // (`resolve`'s `grab_cancels`: not in a blitz without the option, not for an attacker
        // whose properties void Grab.)
        let a = pos.acting.slot;
        let grab = a != NO_SLOT && p == pos.g.defender && {
            use crate::props::prop;
            let ad = &pos.players[a as usize];
            let blitz_grab = !crate::steps::pushback::is_blitzing(pos.acting.action)
                || pos.g.options & crate::state::opt::GRAB_CANCELS_SIDESTEP_DURING_BLITZ != 0;
            let grab_void = ad.has_prop(prop::FORCE_SECOND_BLOCK) || ad.has_prop(prop::MOVES_RANDOMLY);
            ad.has_skill(SkillId::Grab) && blitz_grab && !grab_void
        };
        if !grab {
            return owner(pos, p);
        }
    }
    None
}

/// The kind of the decision the waiting `e` stands for.
fn kind_of(e: &Entry, pos: &Position) -> PromptKind {
    use StepId as S;
    match e.step {
        S::InitSelecting if pos.acting.slot == NO_SLOT => PromptKind::Activation,
        S::InitSelecting
        | S::InitMoving
        | S::InitBlocking
        | S::InitFouling
        | S::InitPassing
        | S::SelectBlitzTarget
        | S::HandOver
        | S::InitThrowTeamMate
        | S::InitPunt => PromptKind::Action,
        S::Setup | S::Swarming => PromptKind::Setup,
        S::Kickoff => PromptKind::Kick,
        S::ApplyKickoffResult | S::KickoffReturn => PromptKind::KickoffEvent,
        S::Touchback => PromptKind::Touchback,
        S::CoinChoice => PromptKind::CoinChoice,
        S::ReceiveChoice => PromptKind::ReceiveChoice,
        S::BlockRoll | S::BlockRollMultiple => PromptKind::BlockDice,
        S::Pushback => PromptKind::Pushback,
        S::Followup => PromptKind::FollowUp,
        S::Intercept => PromptKind::Interception,
        S::Apothecary | S::ApothecaryMultiple => PromptKind::Apothecary,
        // The Tentacles re-roll offer and Look Into My Eyes' re-roll offer (its information
        // dialog is `Other`).
        S::Tentacles if crate::steps::tentacles::offer_waiting(e) => PromptKind::ReRoll,
        S::LookIntoMyEyes if e.phase & crate::steps::look_into_my_eyes::look_into_my_eyes::PH_ACK == 0 => PromptKind::ReRoll,
        S::EndTurn if crate::steps::end_turn::star_waiting(pos, e).is_some() => PromptKind::SkillUse,
        S::Bribes | S::EndTurn => PromptKind::Bribe,
        S::Mvp => PromptKind::Mvp,
        // (m37 r9) A leap's Diving Tackle player choice: the Diving Tackle step's kind.
        S::Jump if crate::steps::jump::waiting_for_diving_tackle(e) => PromptKind::SkillUse,
        S::GoForIt
        | S::MoveDodge
        | S::PickUp
        | S::CatchScatterThrowIn
        | S::Pass
        | S::HailMaryPass
        | S::StandUp
        | S::JumpUp
        | S::Jump
        | S::RightStuff
        | S::ThrowTeamMate
        | S::BoneHead
        | S::ReallyStupid
        | S::TakeRoot
        | S::UnchannelledFury
        | S::AnimalSavagery
        | S::AlwaysHungry
        | S::BloodLust
        | S::FoulAppearance
        | S::HypnoticGaze
        | S::Dauntless
        | S::GettingEven
        | S::SteadyFooting => PromptKind::ReRoll,
        S::DivingTackle
        | S::Shadowing
        | S::Tentacles
        | S::Wrestle
        | S::Juggernaut
        | S::BlockDodge
        | S::KickoffScatterRoll
        | S::DropFallingPlayers
        | S::EndBlocking
        | S::Trickster
        | S::DumpOff
        | S::HandleDropPlayerContext => PromptKind::SkillUse,
        _ => PromptKind::Other,
    }
}

/// The player a decision of kind `k` at `e` is about.
fn subject_of(e: &Entry, pos: &Position, k: PromptKind) -> Slot {
    match e.step {
        StepId::Apothecary => crate::steps::apothecary::result(e).map_or(NO_SLOT, |i| i.defender),
        StepId::Intercept => pos.g.thrower,
        // The apothecaries dialog may name several players: the first of the step's results.
        // The keyword question names the player it asks.
        StepId::ApothecaryMultiple => match crate::steps::multi_block::apothecary_multiple::keyword_question(pos, e) {
            Some((s, _)) => s,
            None => crate::steps::multi_block::apothecary_multiple::result(e, 0).map_or(NO_SLOT, |i| i.defender),
        },
        StepId::EndTurn if k == PromptKind::SkillUse => crate::steps::end_turn::star_waiting(pos, e).unwrap_or(NO_SLOT),
        // The Tentacles re-roll offer is about the Tentacles player (the game's defender).
        StepId::Tentacles if k == PromptKind::ReRoll => pos.g.defender,
        // The trap door's offer is about the fallen player.
        StepId::TrapDoor if e.p[crate::steps::trap_door::PLAYER] & crate::steps::trap_door::PLAYER_MASK > 0 => {
            ((e.p[crate::steps::trap_door::PLAYER] & crate::steps::trap_door::PLAYER_MASK) - 1) as Slot
        }
        StepId::Pass | StepId::HailMaryPass => {
            if pos.g.thrower != NO_SLOT {
                pos.g.thrower
            } else {
                pos.acting.slot
            }
        }
        _ => match k {
            PromptKind::None
            | PromptKind::Activation
            | PromptKind::Setup
            | PromptKind::Kick
            | PromptKind::KickoffEvent
            | PromptKind::Touchback
            | PromptKind::CoinChoice
            | PromptKind::ReceiveChoice
            | PromptKind::Mvp
            | PromptKind::Bribe => NO_SLOT,
            _ => pos.acting.slot,
        },
    }
}

/// The re-roll sources on offer to `slot` for the re-rolled action `a` ([`crate::reroll::action`]).
fn sources_for(pos: &Position, slot: Slot, a: i16) -> ReRollSources {
    if slot == NO_SLOT {
        return ReRollSources::default();
    }
    let skill = if slot == pos.acting.slot && a != crate::reroll::action::NONE { crate::reroll::unused_action_skill(pos, a) } else { None };
    ReRollSources {
        team: crate::reroll::team_available(pos, slot) == Some(true),
        pro: crate::reroll::pro_available(pos, slot) == Some(true),
        skill,
    }
}

/// What the current decision asks.
pub fn prompt<D: Dice>(m: &Machine<Action>, ctx: &Ctx<D>) -> Prompt {
    let pos = &ctx.pos;
    let home = decider(m, pos);
    let Some(e) = m.current() else {
        return Prompt {
            kind: PromptKind::None,
            step: StepId::GotoLabel,
            home,
            subject: NO_SLOT,
            rerolled_action: None,
            sources: ReRollSources::default(),
            roll: None,
            minimum_roll: None,
            fumble: false,
            block: None,
        };
    };
    let kind = kind_of(e, pos);
    let subject = subject_of(e, pos, kind);
    let rerolled_action = name_field(e, "reRolledAction");
    let roll = field(e, "roll").map(|(v, _)| v as i16).filter(|&r| r != 0);
    let mut minimum_roll = field(e, "minimumRoll").map(|(v, _)| v as i16).filter(|&r| r != 0);
    if e.step == StepId::GoForIt {
        minimum_roll = Some(crate::moves::minimum_roll_gfi(pos) as i16);
    }
    // The re-rolled action of the step for the sources (by the step, as the steps ask).
    let a = match e.step {
        StepId::MoveDodge => crate::reroll::action::DODGE,
        StepId::GoForIt => crate::reroll::action::RUSH,
        StepId::PickUp => crate::reroll::action::PICK_UP,
        StepId::CatchScatterThrowIn => crate::reroll::action::CATCH,
        StepId::Pass | StepId::HailMaryPass => crate::reroll::action::PASS,
        StepId::BlockRoll => crate::reroll::action::BLOCK,
        _ => crate::reroll::action::NONE,
    };
    let sources = match kind {
        PromptKind::ReRoll | PromptKind::BlockDice => sources_for(pos, subject, a),
        _ => ReRollSources::default(),
    };
    let fumble = matches!(e.step, StepId::Pass | StepId::HailMaryPass) && pos.g.pass_result == crate::state::pass_result::FUMBLE;
    let block = if e.step == StepId::BlockRoll {
        use crate::steps::block_roll::{BLOCK_ROLL, NR_OF_DICE};
        let nr = e.p[NR_OF_DICE];
        let n = (nr.unsigned_abs() as usize).min(5);
        let mut faces = [0u8; 5];
        for (i, f) in faces.iter_mut().enumerate().take(n) {
            *f = crate::steps::packed_die(e.p[BLOCK_ROLL], i) as u8;
        }
        let attacker = nr > 0;
        let chooser_home = if attacker { pos.g.home_playing } else { owner(pos, pos.g.defender).unwrap_or(!pos.g.home_playing) };
        if n == 0 || faces[0] == 0 {
            None
        } else {
            Some(BlockDice { n: n as u8, faces, chooser_home, attacker_chooses: attacker })
        }
    } else {
        None
    };
    Prompt { kind, step: e.step, home, subject, rerolled_action, sources, roll, minimum_roll, fumble, block }
}

/// The skill's name as the engine and Java name it (`Skill.getName()`, the bb2025 spelling:
/// "Block", "Sure Feet", "+AG"). Checked against the engine's table by the bridge test
/// `decider_ref::tests::the_skill_names_are_the_engines`.
pub fn skill_name(s: SkillId) -> &'static str {
    SKILL_NAMES[s as usize]
}

/// [`skill_name`]'s table, by discriminant (generated by the bridge's
/// `decider_ref::tests::print_the_skill_name_table`).
#[rustfmt::skip]
const SKILL_NAMES: [&str; SkillId::COUNT] = [
    "Block", "Catch", "Dauntless", "Disturbing Presence", "Diving Catch", "Dump-Off", "Extra Arms", "Fend",
    "Foul Appearance", "Hail Mary Pass", "Horns", "Jump Up", "+MA", "Pass", "Sprint", "Stand Firm",
    "Strip Ball", "Sure Hands", "Tackle", "Tentacles", "Thick Skull", "Two Heads", "Wrestle", "Animal Savagery",
    "Animosity", "Ball and Chain", "Bombardier", "Bone Head", "Brawler", "Break Tackle", "Breathe Fire", "Chainsaw",
    "Cloud Burster", "Defensive", "Dirty Player", "Fumblerooskie", "Hit And Run", "Hypnotic Gaze", "Leap", "Mighty Blow",
    "Monstrous Mouth", "No Hands", "+PA", "Pile Driver", "Piling On", "Pogo Stick", "Projectile Vomit", "Really Stupid",
    "Regeneration", "Right Stuff", "Running Pass", "Shadowing", "Side Step", "Sneaky Git", "Stab", "+ST",
    "Sure Feet", "Swarming", "Swoop", "Very Long Legs", "A Sneaky Pair", "Blast It!", "Brutal Block", "Burst of Speed",
    "Consummate Professional", "Dwarfen Scourge", "\"Excuse Me, Are You a Zoat?\"", "Frenzied Rush", "Ghostly Flames",
    "Incorporeal", "Lord of Chaos", "Master Assassin", "Mesmerizing Dance", "Pump Up The Crowd", "Putrid Regurgitation",
    "The Ballista", "\"Then I Started Blastin'!\"", "Two for One", "Whirling Dervish", "Wisdom of the White Dwarf",
    "Yoink!", "Arm Bar", "Baleful Hex", "Cannoneer", "Iron Hard Skin", "Look Into My Eyes", "My Ball", "Pick-me-up",
    "Safe Pass", "Safe Pair Of Hands", "Slayer", "Toxin Connoisseur", "Unchannelled Fury", "Accurate", "Always Hungry",
    "+AV", "Blood Lust", "Claw", "Decay", "Disposable", "Diving Tackle", "Fan Favourite", "Frenzy", "Grab", "Guard",
    "Kick-Off Return", "Kick Team-Mate", "Loner", "Multiple Block", "Nerves of Steel", "Nurgle's Rot", "Pass Block",
    "Prehensile Tail", "Safe Throw", "Secret Weapon", "Stakes", "Strong Arm", "Stunty", "Take Root", "Throw Team-Mate",
    "Timmm-ber!", "Titchy", "Weeping Dagger", "Wild Animal", "+AG", "Big Hand", "Bullseye", "Dodge", "Eye Gouge",
    "Fumblerooski", "Give and Go", "Hatred", "Insignificant", "Juggernaut", "Kick", "Leader", "Lethal Flight",
    "Lone Fouler", "No Ball", "On The Ball", "Pogo", "Pro", "Punt", "Put the Boot In", "Quick Foul", "Saboteur",
    "Sidestep", "\"Blastin' Solves Everything\"", "Dwarven Scourge", "Krump and Smash", "Mesmerising Dance",
    "Slashing Nails", "Steady Footing", "Team Captain", "Taunt", "Unsteady", "Violent Innovator", "Woodland Fury",
    "Working in Tandem", "All You Can Eat", "Beer Barrel Bash!", "Black Ink", "Blind Rage", "Bounding Leap",
    "Bugman's XXXXXX", "Catch of the Day", "Crushing Blow", "Drunkard", "Furious Outburst", "Fury of the Blood God",
    "Gored By The Bull", "Halfling Luck", "I'll be back!", "I'll Carry You", "Indomitable", "Kaboom!", "Keen Player",
    "Kick 'em while they're down!", "Maximum Carnage", "Old Pro", "Plague Ridden", "Primal Savagery", "Quick Bite",
    "Raiding Party", "Ram", "Reliable", "Savage Blow", "Savage Mauling", "Shot to Nothing", "Sneakiest of the Lot",
    "Star of the Show", "Strong Passing Game", "Swift As The Breeze", "Tasty Morsel", "The Flashing Blade",
    "Thinking Man's Troll", "Treacherous", "Trickster", "Unstoppable Momentum", "Vicious Vines", "Watch Out!",
    "Dwarfen Grit", "Squig Rage", "Squig Restraint",
];

impl<D: Dice> crate::game::Game<D> {
    /// The coach who answers the current decision: `true` the home coach ([`decider`]).
    pub fn decider(&self) -> bool {
        decider(self.machine(), self.pos())
    }

    /// What the current decision asks ([`prompt`]).
    pub fn prompt(&self) -> Prompt {
        prompt(self.machine(), self.ctx())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::geom::{Coord, Path};
    use crate::props::PropSet;
    use crate::pstate::{PState, BIT_ACTIVE, STANDING};
    use crate::stack::Stack;
    use crate::state::SkillSet;
    use crate::steps::block_roll::{BLOCK_ROLL, NR_OF_DICE};

    /// A home player at (10, 7) and an away player at (11, 7); `home` plays, nobody acts.
    fn two(home: bool) -> Position {
        let mut pos = Position::blank();
        for (slot, x) in [(0u8, 10i8), (32, 11)] {
            pos.board.set_coord(slot, Coord::new(x, 7));
            pos.board.set_state(slot, PState(STANDING | BIT_ACTIVE));
            pos.players[slot as usize] = crate::state::PlayerData::new([6, 3, 3, 4, 9], SkillSet([0; 4]), PropSet::EMPTY);
        }
        pos.g.home_playing = home;
        pos.acting.slot = NO_SLOT;
        pos
    }

    fn at(e: Entry, pos: Position) -> (Machine<Action>, Ctx<SeededDice>) {
        (Machine::at_decision(Stack::new(), e), Ctx { pos, dice: SeededDice::new(1), path: Path::EMPTY })
    }

    /// A decision without a dialog is the playing coach's, for either side; no decision too.
    #[test]
    fn a_prompt_without_a_dialog_is_the_playing_coachs() {
        for home in [true, false] {
            for step in [StepId::InitSelecting, StepId::Setup, StepId::Kickoff, StepId::Pushback, StepId::ApplyKickoffResult, StepId::MoveDodge] {
                let (m, c) = at(Entry::new(step), two(home));
                assert_eq!(decider(&m, &c.pos), home, "{step:?}");
                assert_eq!(prompt(&m, &c).home, home);
            }
            let m: Machine<Action> = Machine::new();
            assert_eq!(decider(&m, &two(home)), home);
        }
        let (m, c) = at(Entry::new(StepId::InitSelecting), two(true));
        let p = prompt(&m, &c);
        assert_eq!((p.kind, p.subject, p.block, p.fumble), (PromptKind::Activation, NO_SLOT, None, false));
        let m: Machine<Action> = Machine::new();
        assert_eq!(prompt(&m, &c).kind, PromptKind::None);
    }

    /// The block dice: the attacker's choice (positive count) is his coach's; the defender's
    /// (negative count) is the defender's coach's once the engine's prompt is the die, and the
    /// attacker's while it is a re-roll half (`block_roll::wait_half`).
    #[test]
    fn the_block_dice_go_to_the_chooser() {
        for home in [true, false] {
            let (att, def) = if home { (0u8, 32u8) } else { (32, 0) };
            let mut pos = two(home);
            pos.acting.slot = att;
            pos.acting.action = Some(crate::enums::PlayerAction::Block);
            pos.g.defender = def;
            let two_dice = Entry::new(StepId::BlockRoll).with(NR_OF_DICE, 2).with(BLOCK_ROLL, crate::steps::pack_dice(&[1, 6]));
            let (m, c) = at(two_dice, pos);
            assert_eq!(decider(&m, &c.pos), home);
            let p = prompt(&m, &c);
            assert_eq!(p.kind, PromptKind::BlockDice);
            assert_eq!(p.subject, att);
            assert_eq!(p.block, Some(BlockDice { n: 2, faces: [1, 6, 0, 0, 0], chooser_home: home, attacker_chooses: true }));
            use crate::steps::block_roll::{set_half, wait_half, Half, PH_DEFENDER_DIE};
            // The step's wait records the dialog's choosing team: the phase bits of its
            // `wait_half`, written by `set_half` (`PH_DEFENDER_DIE` for the die half with the dice
            // against), as the step writes them at a wait.
            let with_bit = |e: Entry, pos: &Position| {
                let mut e = e;
                if let Some(h) = wait_half(pos, &e) {
                    set_half(&mut e, h);
                }
                e
            };
            let defender_die = |e: &Entry, pos: &Position| with_bit(*e, pos).phase & PH_DEFENDER_DIE != 0 && wait_half(pos, e) == Some(Half::Die);
            let against = Entry::new(StepId::BlockRoll).with(NR_OF_DICE, -2).with(BLOCK_ROLL, crate::steps::pack_dice(&[3, 5]));
            assert_eq!(crate::reroll::team_available(&pos, att), Some(false), "a blank position holds no team re-roll");
            let (m, c) = at(with_bit(against, &pos), pos);
            assert_eq!(decider(&m, &c.pos), !home, "the defender's coach picks the die");
            let b = prompt(&m, &c).block.unwrap();
            assert_eq!((b.n, b.chooser_home, b.attacker_chooses), (2, !home, false));
            assert_eq!(&b.faces[..2], &[3, 5]);
            // Pro unused: the dialog lists it (SINGLE_DIE_PER_ACTIVATION), the attacker's coach.
            let mut skills = SkillSet([0; 4]);
            skills.insert(SkillId::Pro);
            let mut pro = pos;
            pro.players[att as usize].set_skills(skills);
            let (m, c) = at(with_bit(against, &pro), pro);
            assert_eq!(decider(&m, &c.pos), home);
            // Once the block is re-rolled (the source held), the dialog lists nothing: the
            // defender's coach.
            use crate::steps::block_roll::{src, RR_SHIFT, SOURCE_SHIFT, STATE};
            let held = (crate::reroll::action::BLOCK << RR_SHIFT) | (src::TEAM << SOURCE_SHIFT);
            let rerolled = against.with(STATE, held);
            let (m, c) = at(with_bit(rerolled, &pro), pro);
            assert_eq!(decider(&m, &c.pos), !home);
            // The re-show of a declined offer (re-rolled action, no source): the engine asks the
            // skill half again while Pro is unused, the attacker's coach.
            let reshown = against.with(STATE, crate::reroll::action::BLOCK << RR_SHIFT);
            let (m, c) = at(with_bit(reshown, &pro), pro);
            assert_eq!(decider(&m, &c.pos), home);
            // A team re-roll in the bank: the attacker's.
            let mut trr = pos;
            trr.turn[!home as usize].rerolls = 1;
            let (m, c) = at(with_bit(against, &trr), trr);
            assert_eq!(decider(&m, &c.pos), home);
            // Pro used this activation: no longer listed.
            let mut used = pro;
            used.acting.used_skills.insert(SkillId::Pro);
            assert!(defender_die(&against, &used));
        }
    }

    /// The dialogs that go to the other coach: the touchback (the receiving coach), the
    /// interception (the coach who does not own the thrower).
    #[test]
    fn the_touchback_and_the_interception_go_to_the_other_coach() {
        for home in [true, false] {
            let (m, c) = at(Entry::new(StepId::Touchback), two(home));
            assert_eq!(decider(&m, &c.pos), !home);
            assert_eq!(prompt(&m, &c).kind, PromptKind::Touchback);
            let mut pos = two(home);
            pos.g.thrower = if home { 0 } else { 32 };
            let (m, c) = at(Entry::new(StepId::Intercept), pos);
            assert_eq!(decider(&m, &c.pos), !home);
            let p = prompt(&m, &c);
            assert_eq!((p.kind, p.subject), (PromptKind::Interception, pos.g.thrower));
        }
    }

    /// The Diving Catch choice: the acting team's coach in ASK_ACTIVE, the other coach in
    /// ASK_PASSIVE.
    #[test]
    fn the_diving_catch_choice_goes_by_the_step_phase() {
        use crate::steps::catch_scatter_throw_in::{phase, DIVERS_SHIFT, PHASE, PH_IDS};
        for home in [true, false] {
            for (ph, want) in [(phase::ASK_ACTIVE, home), (phase::ASK_PASSIVE, !home)] {
                let mut e = Entry::new(StepId::CatchScatterThrowIn).with(PHASE, ph | 1 << DIVERS_SHIFT);
                e.phase = PH_IDS;
                let (m, c) = at(e, two(home));
                assert_eq!(decider(&m, &c.pos), want, "{ph} {home}");
            }
        }
    }

    /// The receive choice is the coin toss winner's; the MVP nomination the home coach's while
    /// he has nominations open, then the away coach's.
    #[test]
    fn the_receive_choice_and_the_mvp_go_to_their_team() {
        use crate::steps::end_game::mvp::{AWAY_MVPS, HOME_CHOICES, HOME_MVPS};
        use crate::steps::receive_choice::CHOOSING_TEAM;
        for home in [true, false] {
            for (team, want) in [(2, true), (1, false), (0, home)] {
                let (m, c) = at(Entry::new(StepId::ReceiveChoice).with(CHOOSING_TEAM, team), two(home));
                assert_eq!(decider(&m, &c.pos), want, "{team} {home}");
            }
            let (m, c) = at(Entry::new(StepId::Mvp).with(HOME_MVPS, 1).with(AWAY_MVPS, 1), two(home));
            assert!(decider(&m, &c.pos));
            let (m, c) = at(Entry::new(StepId::Mvp).with(HOME_MVPS, 1).with(AWAY_MVPS, 1).with(HOME_CHOICES, 1), two(home));
            assert!(!decider(&m, &c.pos));
            assert_eq!(prompt(&m, &c).kind, PromptKind::Mvp);
        }
    }

    /// The secret-weapon gates (argue the call away, home, then the bribes away, home), the
    /// purchases by phase, and the other coach's player choices.
    #[test]
    fn the_end_of_drive_questions_and_the_purchases_go_by_team() {
        use crate::steps::end_turn::{PH_ARGUE_AWAY, PH_ARGUE_HOME, PH_BRIBES_AWAY, PH_BRIBES_HOME};
        for home in [true, false] {
            for (phase, want) in [
                (0, false),
                (PH_ARGUE_AWAY, true),
                (PH_ARGUE_AWAY | PH_ARGUE_HOME, false),
                (PH_ARGUE_AWAY | PH_ARGUE_HOME | PH_BRIBES_AWAY, true),
                (PH_ARGUE_AWAY | PH_ARGUE_HOME | PH_BRIBES_AWAY | PH_BRIBES_HOME, true),
            ] {
                let mut e = Entry::new(StepId::EndTurn);
                e.phase = phase;
                let (m, c) = at(e, two(home));
                assert_eq!(decider(&m, &c.pos), want, "{phase:#x}");
            }
            use crate::steps::buy_inducements::{AWAY, HOME, PHASE};
            for (ph, want) in [(HOME, true), (AWAY, false)] {
                let (m, c) = at(Entry::new(StepId::BuyInducements).with(PHASE, ph), two(home));
                assert_eq!(decider(&m, &c.pos), want);
            }
            for step in [StepId::Shadowing, StepId::Tentacles, StepId::DivingTackle, StepId::PickMeUp, StepId::Trickster] {
                let (m, c) = at(Entry::new(step), two(home));
                assert_eq!(decider(&m, &c.pos), !home, "{step:?}");
            }
        }
    }

    /// The Tentacles player's re-roll offer (`tentacles::offer_waiting`) is his coach's, a
    /// re-roll about him; Look Into My Eyes' offer is a re-roll of the playing coach, its
    /// information dialog an `Other` of the playing coach.
    #[test]
    fn the_tentacles_and_look_into_my_eyes_offers_go_to_their_coach() {
        use crate::steps::look_into_my_eyes::look_into_my_eyes::PH_ACK;
        use crate::steps::tentacles::{RR, USING};
        for home in [true, false] {
            let mut pos = two(home);
            let (mover, holder) = if home { (0u8, 32u8) } else { (32, 0) };
            pos.acting.slot = mover;
            pos.g.defender = holder;
            let mut rr = 0i16;
            crate::reroll::set_action(&mut rr, 0, 1);
            crate::reroll::set_source(&mut rr, 0, crate::reroll::source::TEAM);
            let offer = Entry::new(StepId::Tentacles).with(USING, 1).with(RR, rr);
            assert!(crate::steps::tentacles::offer_waiting(&offer));
            let (m, c) = at(offer, pos);
            assert_eq!(decider(&m, &c.pos), !home);
            let p = prompt(&m, &c);
            assert_eq!((p.kind, p.subject), (PromptKind::ReRoll, holder));
            // The question itself: the other coach, a skill use.
            let (m, c) = at(Entry::new(StepId::Tentacles), pos);
            assert!(!crate::steps::tentacles::offer_waiting(&Entry::new(StepId::Tentacles)));
            assert_eq!((decider(&m, &c.pos), prompt(&m, &c).kind), (!home, PromptKind::SkillUse));
            let (m, c) = at(Entry::new(StepId::LookIntoMyEyes), pos);
            assert_eq!((decider(&m, &c.pos), prompt(&m, &c).kind), (home, PromptKind::ReRoll));
            let mut dialog = Entry::new(StepId::LookIntoMyEyes);
            dialog.phase = PH_ACK;
            let (m, c) = at(dialog, pos);
            assert_eq!((decider(&m, &c.pos), prompt(&m, &c).kind), (home, PromptKind::Other));
        }
    }

    /// The defender's questions in a block: Wrestle once the attacker has answered (or has no
    /// Wrestle), Dodge, and Fend at the follow-up.
    #[test]
    fn the_defenders_block_skills_go_to_his_coach() {
        let mut pos = two(true);
        pos.acting.slot = 0;
        pos.g.defender = 32;
        let (m, c) = at(Entry::new(StepId::Wrestle), pos);
        assert!(!decider(&m, &c.pos));
        let (m, c) = at(Entry::new(StepId::BlockDodge), pos);
        assert!(!decider(&m, &c.pos));
        let mut skills = SkillSet([0; 4]);
        skills.insert(SkillId::Wrestle);
        let mut wrestler = pos;
        wrestler.players[0].set_skills(skills);
        let (m, c) = at(Entry::new(StepId::Wrestle), wrestler);
        assert!(decider(&m, &c.pos), "the attacker is asked first");
        let (m, c) = at(Entry::new(StepId::Wrestle).with(crate::steps::wrestle::USING_ATTACKER, 1), wrestler);
        assert!(!decider(&m, &c.pos));
        let (m, c) = at(Entry::new(StepId::Followup), pos);
        assert!(decider(&m, &c.pos), "no Fend: the attacker's choice");
        let mut fend = SkillSet([0; 4]);
        fend.insert(SkillId::Fend);
        let mut fender = pos;
        fender.players[32].set_skills(fend);
        let (m, c) = at(Entry::new(StepId::Followup), fender);
        assert!(!decider(&m, &c.pos));
        // (m37 r10) The defender's dump-off: his own Pass question goes to his coach.
        let mut dump = pos;
        dump.g.thrower = 32;
        dump.g.thrower_action = Some(crate::enums::PlayerAction::DumpOff);
        let (m, c) = at(Entry::new(StepId::Pass), dump);
        assert!(!decider(&m, &c.pos));
    }

    /// A failed rush: the minimum roll from the rules, the sources from the position; a pass
    /// after a fumble carries the flag and the thrower.
    #[test]
    fn a_re_roll_names_its_roll_and_a_fumble_its_flag() {
        let mut pos = two(true);
        pos.acting.slot = 0;
        let mut skills = SkillSet([0; 4]);
        skills.insert(SkillId::SureFeet);
        pos.players[0].set_skills(skills);
        let (m, c) = at(Entry::new(StepId::GoForIt), pos);
        let p = prompt(&m, &c);
        assert_eq!(p.kind, PromptKind::ReRoll);
        assert_eq!(p.subject, 0);
        assert_eq!(p.minimum_roll, Some(crate::moves::minimum_roll_gfi(&c.pos) as i16));
        assert_eq!(p.sources.skill, crate::reroll::unused_action_skill(&c.pos, crate::reroll::action::RUSH));
        let mut pos = two(true);
        pos.acting.slot = 0;
        pos.g.thrower = 0;
        pos.g.pass_result = crate::state::pass_result::FUMBLE;
        let e = Entry::new(StepId::Pass).with(crate::steps::pass_steps::pass::ROLL, 1).with(crate::steps::pass_steps::pass::MINIMUM_ROLL, 4);
        let (m, c) = at(e, pos);
        let p = prompt(&m, &c);
        assert_eq!((p.kind, p.subject, p.fumble), (PromptKind::ReRoll, 0, true));
        assert_eq!((p.roll, p.minimum_roll), (Some(1), Some(4)));
    }

    /// `Game::decider` and `Game::prompt` are the free functions on the game's parts, and the
    /// game holds no state for them (its size is the parts').
    #[test]
    fn the_game_methods_read_the_parts() {
        let (m, c) = at(Entry::new(StepId::Touchback), two(true));
        let g = crate::game::Game::from_ctx(m, c);
        assert!(!g.decider());
        assert_eq!(g.prompt(), prompt(g.machine(), g.ctx()));
        assert!(core::mem::size_of::<Prompt>() <= 64, "{}", core::mem::size_of::<Prompt>());
    }

    /// No allocation outside the tests.
    #[test]
    fn the_prompt_does_not_allocate() {
        let text = include_str!("prompt.rs");
        let body = text.split("#[cfg(test)]").next().unwrap();
        for (i, line) in body.lines().enumerate() {
            let code = line.split("//").next().unwrap();
            for bad in ["String", "Vec", "Box", "HashMap", "BTreeMap", "format!", "to_string", "collect"] {
                assert!(!code.contains(bad), "prompt.rs:{}: {bad} in {line}", i + 1);
            }
        }
    }
}
