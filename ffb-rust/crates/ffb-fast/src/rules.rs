//! The BB2025 step kinds for the machine (F6.1 onward). A kind is ported when it is listed in
//! [`ported`]; every other kind halts the machine, and the differential runner hands the game
//! back to the existing engine there.
//!
//! Payload layouts (`Entry::p`) are documented at each kind.

use crate::dice::Dice;
use crate::enums::{GameStatus, StepId};
use crate::geom::Path;
use crate::machine::{Flow, Fx, Param, Recv, Steps};
use crate::stack::Entry;
use crate::steps;
use crate::state::Position;
use core::marker::PhantomData;

/// What the steps work on.
pub struct Ctx<D: Dice> {
    pub pos: Position,
    pub dice: D,
    /// The value of the last MOVE_STACK publish. The steps that keep the engine's `move_stack`
    /// field hold only whether they have one; the squares are here. (Every change of a step's
    /// copy in the engine is published, so the copies never differ; a position whose stack
    /// steps hold different paths is not entered.)
    pub path: Path,
}

/// A command from a coach. The kinds grow with the ported steps.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Action {
    pub kind: u8,
    pub a: i16,
    pub b: i16,
    pub path: Path,
}

impl Action {
    pub const fn new(kind: u8, a: i16, b: i16) -> Action {
        Action { kind, a, b, path: Path::EMPTY }
    }
}

/// `Action::kind` values.
pub mod act {
    /// `Action::ActivatePlayer` with a choice that declares one action and nothing else:
    /// `a` = the player's slot, `b` = the declared `PlayerAction` (MOVE, BLITZ, and PASS,
    /// HAND_OVER, THROW_TEAM_MATE, KICK_TEAM_MATE without a target).
    pub const ACTIVATE: u8 = 1;
    /// `Action::Move { path }`.
    pub const MOVE: u8 = 2;
    /// `Action::EndPlayerAction` (the deselect).
    pub const END_PLAYER_ACTION: u8 = 3;
    /// `Action::EndTurn`.
    pub const END_TURN: u8 = 4;
    /// `Action::ActivatePlayer` with `PlayerActionChoice::Block`: `a` = the player's slot,
    /// `b` = the folded defender's slot (`steps::NO_PLAYER` for none).
    pub const ACTIVATE_BLOCK: u8 = 5;
    /// `Action::BlockChoice`: `a` = the index of the chosen die.
    pub const BLOCK_CHOICE: u8 = 6;
    /// `Action::UseReRoll { use_reroll: false }`: the offer is declined.
    pub const DECLINE_RE_ROLL: u8 = 7;
    /// `Action::PushTo { coord }`: `a` = the square, packed.
    pub const PUSH_TO: u8 = 8;
    /// `Action::Followup { follow }`: `a` = 0 / 1.
    pub const FOLLOWUP: u8 = 9;
    /// `Action::SelectPlayer { player_id }`: `a` = the player's slot.
    pub const SELECT_PLAYER: u8 = 10;
    /// `Action::Block { defender_id }`: `a` = the defender's slot.
    pub const BLOCK: u8 = 11;
    /// `Action::BlitzMove { path }`.
    pub const BLITZ_MOVE: u8 = 12;
    /// `Action::PlacePlayer { player_id, coord }`: `a` = the player's slot, `b` = the square as
    /// the command names it (home side; the step mirrors it for the away team), packed.
    pub const PLACE_PLAYER: u8 = 13;
    /// `Action::ConfirmSetup`.
    pub const CONFIRM_SETUP: u8 = 14;
    /// `Action::UseReRoll { use_reroll: true }`: the offer is accepted with the source the step
    /// recorded (the team re-roll, or the offered skill where the step says so). `a` = 0, or
    /// the `reroll::named` value of the source `UseNamedReRoll` / `UseSkillReRoll` names, which
    /// the command's first re-roll use spends in place of the step's (`steps::command`).
    pub const USE_RE_ROLL: u8 = 15;
    /// `Action::KickBall { coord }`: `a` = the square as the command names it (home side; the
    /// step mirrors it when the away team kicks), packed.
    pub const KICK_BALL: u8 = 16;
    /// `Action::Touchback { player_id }`: `a` = the player's slot.
    pub const TOUCHBACK: u8 = 17;
    /// `Action::UseApothecary`: the answer to the apothecary prompt and to the choice between
    /// two casualty results. `a` = the injured player's slot; `b` bit 0 = use (or: take the
    /// second result), the bits above = the apothecary type named + 1 (0 = none; see
    /// `steps::apothecary::apo`).
    pub const USE_APOTHECARY: u8 = 18;
    /// `Action::ActivatePlayer` with a choice whose folded target rides along
    /// (`PlayerActionChoice::ThrowTeamMate` with the team-mate to throw,
    /// `PlayerActionChoice::Foul` with the player to foul): `a` = the player's slot, `b` = the
    /// declared `PlayerAction` in the low byte and the target's slot above it.
    pub const ACTIVATE_WITH_TARGET: u8 = 19;
    /// `Action::ThrowTeamMate { player_id, coord }`: `a` = the named player's slot, `b` = the
    /// square as the command names it (home side), packed.
    pub const THROW_TEAM_MATE: u8 = 20;
    /// `Action::CoinChoice { heads }`: `a` = 1 for heads.
    pub const COIN_CHOICE: u8 = 21;
    /// `Action::ReceiveChoice { receive }`: `a` = 1 to receive.
    pub const RECEIVE_CHOICE: u8 = 22;
    /// `Action::PlayerChoice` of mode MVP: the nominated players in their order, up to four,
    /// slot + 1 in seven bits each: two in `a`, two in `b`.
    pub const MVP_NOMINATION: u8 = 23;
    /// `Action::PlayerChoice` of mode ANIMAL_SAVAGERY with one player: `a` = the chosen
    /// player's slot.
    pub const SAVAGERY_TARGET: u8 = 24;
    /// `Action::UseSkill { skill_id, use_skill }`: the answer to a skill-use question. `a` =
    /// 0 / 1 (the skill is used), `b` = the skill the command names (`SkillId` discriminant;
    /// most steps do not read it: the agents name a placeholder).
    pub const USE_SKILL: u8 = 25;
    /// `Action::SelectPlayer` with an id no player has (the agents' empty answer to a player
    /// choice: nobody). Only the steps `steps::command` lists take it; at any other step it is
    /// unported.
    pub const SELECT_NONE: u8 = 26;
    /// `Action::ArgueTheCall { player_ids }` with at most one player: `a` = the player's slot
    /// + 1, 0 for the empty list. Only `StepBribes` takes it.
    pub const ARGUE_THE_CALL: u8 = 27;
    /// `Action::UseInducement` naming the inducement type "bribes" and no card, with at most
    /// one player: `a` = the player's slot + 1, 0 for the empty list. Only `StepBribes` takes it.
    pub const USE_BRIBE: u8 = 28;
    /// `Action::BloodlustAction`, the answer to the action-change dialog of a failed Blood
    /// Lust roll: `a` = 1 to change to the alternate action, 0 to keep the declared one. Only
    /// `StepBloodLust` takes it.
    pub const BLOODLUST_ACTION: u8 = 29;
    /// `Action::Pass { coord }`: `a` = the target square, packed. Only `StepInitMoving` takes
    /// it (the throw of a PASS_MOVE player).
    pub const PASS: u8 = 30;
    /// `Action::HandOff { receiver_id }`: `a` = the receiver's slot. Only `StepInitMoving`
    /// takes it (the hand-over of a HAND_OVER_MOVE player).
    pub const HAND_OFF: u8 = 31;
    /// `Action::Intercept { attempt }`, the bare answer to the interception question: `a` = 1
    /// to try with the first player who can, 0 for nobody. Only `StepIntercept` takes it.
    pub const INTERCEPT: u8 = 32;
    /// `Action::PlayerChoice` of mode PICK_ME_UP: the chosen players in the command's order in
    /// `Action::path` (`steps::pick_me_up::selection`), none for the empty choice. Only
    /// `StepPickMeUp` takes it.
    pub const PICK_ME_UP: u8 = 33;
    /// `Action::PlayerChoice` of mode SHADOWING (`b` = 0) or TENTACLES (`b` = 1): `a` = the
    /// chosen player's slot, `steps::NO_PLAYER` for nobody. Only `StepShadowing` and
    /// `StepTentacles` take it, each its own mode.
    pub const SHADOW_CHOICE: u8 = 34;
    /// `Action::KeywordSelection { player_id, keywords }` with one official keyword: `a` = the
    /// player's slot, `b` = the keyword (index of `state::keyword::NAMES`). Only
    /// `StepApothecary` takes it (the keyword to get even with).
    pub const KEYWORD_SELECTION: u8 = 35;
    /// `Action::ArgueTheCall { player_ids }` with several players: the players in the
    /// command's order in `Action::path` (`steps::pick_me_up::selection`). Only `StepEndTurn`
    /// takes it (the secret weapons to argue for).
    pub const ARGUE_PLAYERS: u8 = 36;
    /// `Action::UseInducement` naming the inducement type "bribes" and no card, with several
    /// players: the players in the command's order in `Action::path`. Only `StepEndTurn` takes
    /// it (the secret weapons to bribe for).
    pub const BRIBE_PLAYERS: u8 = 37;
    /// `Action::BuyInducements` that buys nothing and hires nobody (every list empty). Only
    /// `StepBuyInducements` takes it.
    pub const BUY_NOTHING: u8 = 38;
    /// `Action::HitAndRun` with a square: `a` its `Coord::pack`. Only `StepHitAndRun` takes it.
    pub const HIT_AND_RUN: u8 = 39;
    /// `Action::TricksterMove { coord }`: `a` its `Coord::pack`. Only `StepTrickster` takes it.
    pub const TRICKSTER_MOVE: u8 = 40;
    /// `Action::PickUpChoice { pick_up }`: `a` = 1 to pick up. Only `StepTrickster` takes it.
    pub const PICK_UP_CHOICE: u8 = 41;
    /// `Action::UseBrawler { .. }` (the target is not read by the bb2025 step). Only
    /// `StepBlockRoll` takes it.
    pub const USE_BRAWLER: u8 = 42;
    /// `Action::UseProReRollForBlock { die_index }`: `a` = the die index. Only `StepBlockRoll`
    /// takes it.
    pub const USE_PRO_BLOCK: u8 = 43;
    /// `Action::DeclareJump`: the acting player declares a jump. Only `StepInitSelecting` and
    /// `StepInitMoving` take it.
    pub const DECLARE_JUMP: u8 = 44;
    /// `Action::Swoop { coord }`: `a` its `Coord::pack` (as the command carries it, before the
    /// step's transform). Only `StepSwoop` takes it.
    pub const SWOOP: u8 = 45;
    /// `Action::PositionSelection { team_id, positions }` with one position: `a` = the index of
    /// the position among the raising team's raise positions (`Players::raise`, the engine's
    /// order), `b` = 1 for the home team, 0 for the away team. Only `StepApothecary` takes it
    /// (the RAISE_DEAD prompt).
    pub const POSITION_SELECTION: u8 = 46;
    /// `Action::Punt { coord }`: `a` its `Coord::pack` (as the command carries it, before the
    /// step's transform). Only `StepInitPunt` takes it.
    pub const PUNT: u8 = 47;
    /// `Action::PuntToCrowd { punt_to_crowd }`: `a` = 1 to punt into the crowd. Only
    /// `StepInitPunt` takes it.
    pub const PUNT_TO_CROWD: u8 = 48;
    /// `Action::PlaceBallSquare { coord }`: `a` its `Coord::pack`. Only `StepPlaceBall` takes
    /// it (the Safe Pair of Hands square).
    pub const PLACE_BALL_SQUARE: u8 = 49;
    /// `Action::SelectSkill { skill_id }`: `a` the skill's `SkillId`. Only
    /// `StepWisdomOfTheWhiteDwarf` and `StepPrayer` (Intensive Training) take it.
    pub const SELECT_SKILL: u8 = 50;
    /// `Action::RaidingPartyTarget { coord }`: `a` its `Coord::pack`. Only `StepRaidingParty`
    /// takes it.
    pub const RAIDING_PARTY_TARGET: u8 = 51;
    /// `Action::PlayerChoice` of mode SOLID_DEFENCE (`b` = 0) or CHARGE (`b` = 1): the listed
    /// players (`player_ids`, in order) as `pick_me_up::selection` puts them in `Action::path`.
    /// Only `StepApplyKickoffResult` takes it.
    pub const KICKOFF_CHOICE: u8 = 52;
    /// `Action::UseSingleBlockDieReRoll { re_roll_source, die_index }`: `a` = the die index,
    /// `b` = the source as `steps::block_roll::src` numbers it (one of the four single-die
    /// skills). Only `StepBlockRoll` takes it.
    pub const USE_SINGLE_BLOCK_DIE: u8 = 53;
    /// `Action::UseMultiBlockDiceReRoll { dice_indexes }`: `a` = the number of indexes, `b` =
    /// the indexes (`steps::block_roll::pack_indexes`). Only `StepBlockRoll` takes it.
    pub const USE_MULTI_BLOCK_DICE: u8 = 54;
    /// A declaration with its skill command (`PlayerActionChoice::IncorporealMove`,
    /// `ShotToNothing`, `ShotToNothingFired`): `a` = the player, `b` = [`SKILL_MOVE_INCORPOREAL`]
    /// (MOVE, then the `canAvoidDodging` skill), [`SKILL_MOVE_SHOT_TO_NOTHING`] (PASS_MOVE, then
    /// the `canGainHailMary` skill) or [`SKILL_MOVE_SHOT_TO_NOTHING_FIRED`] with the receiver
    /// << 8 (PASS_MOVE and PASS with the receiver, then the skill). Only StepInitSelecting takes
    /// it.
    pub const ACTIVATE_SKILL_MOVE: u8 = 55;
    pub const SKILL_MOVE_INCORPOREAL: i16 = 0;
    pub const SKILL_MOVE_SHOT_TO_NOTHING: i16 = 1;
    pub const SKILL_MOVE_SHOT_TO_NOTHING_FIRED: i16 = 2;
    /// `Action::Foul { target_id }`: `a` = the fouled player's slot. Only `StepInitMoving`
    /// takes it (the foul of a FOUL_MOVE player). The chainsaw foul is not mapped.
    pub const FOUL: u8 = 56;
    // (57-63: the star-player rounds; 64-79: the inducement branch; 80-: the multiple block.)
    /// `Action::UseInducement` without a card and with no players, naming no type or a type
    /// that is not "bribes": `a` = the type, one of `steps::init_inducement::ty` (0 for none).
    /// Only `StepInitInducement` takes it.
    pub const USE_INDUCEMENT: u8 = 64;
    /// `Action::Acknowledge`. Only `StepInitInducement`, `StepWeatherMage` and `StepWizard`
    /// take it.
    pub const ACKNOWLEDGE: u8 = 65;
    /// `Action::SelectWeather { weather }`: `a` = the `Weather` discriminant. Only
    /// `StepWeatherMage` takes it.
    pub const SELECT_WEATHER: u8 = 66;
    /// `Action::WizardSpell { spell, coord }`: `a` = the spell (`steps::wizard::spell`), `b` =
    /// the square as the command carries it (home side; the step mirrors it for the away
    /// team), packed. Only `StepWizard` takes it.
    pub const WIZARD_SPELL: u8 = 67;
    /// `Action::BuyInducements` that hires nobody (the star, mercenary, skill and staff lists
    /// empty) and buys something: `b` = 1 for the home team, 0 for the away team (`home`); the
    /// purchases in the command's order in `Action::path`, each as the square (x = the type,
    /// `state::ity`, y = the count). Only `StepBuyInducements` takes it.
    pub const BUY_INDUCEMENTS: u8 = 68;
    /// `Action::PlayerChoice` of a prayer's mode, IRON_MAN (`b` = 0), KNUCKLE_DUSTERS (`b` = 1)
    /// or BLESSED_STATUE_OF_NUFFLE (`b` = 2): `a` = the chosen player's slot,
    /// `steps::NO_PLAYER` for none. Only `StepPrayer` takes it (`steps::prayer::command`).
    pub const PRAYER_CHOICE: u8 = 69;
    // (80-82: the multiple block.)
    /// `Action::MultiBlock { targets }` with one or two targets, the second of kind BLOCK:
    /// `a` = the targets as `steps::multi_block::pair` packs them (slot + 1 in seven bits each,
    /// the first lowest, and the first target's STAB kind in bit 14). The targets' original
    /// states are the board's (the agents send `player_state`); the steps that keep them read
    /// the board. Only `StepInitSelecting` takes it.
    pub const MULTI_BLOCK: u8 = 80;
    /// `Action::BlockChoice { die_index, target_id: Some(target) }`: `a` = the die index, `b` =
    /// the target's slot. Only `StepBlockRollMultiple` takes it (which also takes the plain
    /// [`BLOCK_CHOICE`]: the first roll that needs a die).
    pub const BLOCK_CHOICE_FOR_TARGET: u8 = 81;
    /// `Action::UseReRollForTarget` with no source and no target (the re-roll dialog of a
    /// multiple block's Dauntless or Foul Appearance rolls declined): `a` = the re-rolled
    /// action, one of `steps::multi_block::re_rolled` (another action: past them). Only
    /// StepDauntlessMultiple, StepFoulAppearanceMultiple and StepBlockRollMultiple (a command it
    /// does not read: the step runs again) take it.
    pub const RE_ROLL_FOR_TARGET: u8 = 82;
    /// `Action::UseHatred` (CLIENT_USE_HATRED): no operands. Only `StepBlockRoll` takes it.
    pub const USE_HATRED: u8 = 83;
    // (90-99: the star set's hand-backs, 12-26.)
    /// `Action::FuriousOutburstSquare { coord }`: `a` its `Coord::pack`. Only
    /// StepFirstMoveFuriousOutburst and StepSecondMoveFuriousOutburst take it.
    pub const FURIOUS_OUTBURST_SQUARE: u8 = 90;
    /// `Action::InterceptWithSkill { player_id, skill_id }` (CLIENT_INTERCEPTOR_CHOICE with the
    /// skill): `a` = the interceptor's slot, `b` = the skill's `SkillId`. Only `StepIntercept`
    /// takes it.
    pub const INTERCEPT_WITH_SKILL: u8 = 91;
    /// (m37 r11) `Action::ReRollModifierChoice { player_id, skills: [skill], re_rolled_action:
    /// "JUMP" }` (CLIENT_RE_ROLL_MODIFIER_CHOICE) naming one modifier option of the acting
    /// player: `a` = the skill's `SkillId`, `b` = 0. Only `StepJump` takes it (the option of
    /// the after-roll modifier-ignoring skill, Swift as the Breeze).
    pub const RE_ROLL_MODIFIER_CHOICE: u8 = 92;
    // (100-109: the never-reached rules, 12-26.)
    /// `Action::KickOffResultChoice { result }`: `a` = the result as `steps::kickoff::result`
    /// numbers it (its 2d6 total). Only `StepKickoffResultRoll` takes it.
    pub const KICKOFF_RESULT_CHOICE: u8 = 100;
    /// `Action::PlayerChoice` of mode DWARFEN_WISDOM: the chosen players' slots in
    /// `Action::path` (x), in the command's order (`steps::pick_me_up::selection`). Only
    /// `StepDwarfenWisdom` takes it.
    pub const DWARFEN_WISDOM_CHOICE: u8 = 101;

    /// Bit of `b` of [`ACTIVATE_WITH_TARGET`]: the declaration is the fired MOVE form
    /// (`PlayerActionChoice::PassMoveFired` / `HandOffMoveFired`), which declares PASS_MOVE /
    /// HAND_OVER_MOVE first and then the PASS / HAND_OVER the low byte names.
    pub const FIRED: i16 = 1 << 14;
}

pub struct Bb25<D>(PhantomData<D>);

/// `StepGotoLabel` payload: the label, the alternate label (`Label::None` = none), and whether
/// the alternate is used.
pub mod goto_label {
    use crate::enums::ParamKey;
    use crate::machine::{Param, Recv};
    use crate::stack::Entry;
    use crate::steps::Field;

    pub const GOTO: usize = 0;
    pub const ALTERNATE: usize = 1;
    pub const USE_ALTERNATE: usize = 2;

    pub const FIELDS: &[Field] = &[
        Field::label("gotoLabel", GOTO),
        Field::label("gotoLabelOnBlock", ALTERNATE),
        Field::flag("useAlternateLabel", USE_ALTERNATE),
    ];

    /// step_goto_label.rs `set_parameter` / `consumes_parameter`.
    pub fn set_param(e: &mut Entry, p: &Param) -> Recv {
        match p.key {
            ParamKey::GotoLabel => e.p[GOTO] = p.v as i16,
            ParamKey::AlternateGotoLabel => e.p[ALTERNATE] = p.v as i16,
            ParamKey::UseAlternateLabel => {
                e.p[USE_ALTERNATE] = p.v as i16;
                return Recv::Consumed;
            }
            _ => {}
        }
        Recv::Pass
    }

    /// step_goto_label.rs `start`.
    pub fn flow(e: &crate::stack::Entry) -> crate::machine::Flow {
        let alt = e.p[ALTERNATE];
        let none = crate::enums::Label::None as i16;
        let l = if e.p[USE_ALTERNATE] != 0 && alt != none { alt } else { e.p[GOTO] };
        crate::machine::Flow::Goto(crate::enums::Label::from_u8(l as u8))
    }
}

/// The ported step kinds (`steps::def`).
pub const fn ported(step: StepId) -> bool {
    steps::ported(step)
}

impl<D: Dice> Steps for Bb25<D> {
    type Ctx = Ctx<D>;
    type Action = Action;

    fn ported(step: StepId) -> bool {
        steps::ported(step)
    }

    fn start(ctx: &mut Ctx<D>, e: &mut Entry, fx: &mut Fx) -> Flow {
        steps::start(ctx, e, fx)
    }

    fn command(ctx: &mut Ctx<D>, e: &mut Entry, a: &Action, fx: &mut Fx) -> Flow {
        steps::command(ctx, e, a, fx)
    }

    fn set_param(ctx: &mut Ctx<D>, e: &mut Entry, p: &Param) -> Recv {
        // `StepKickoffReturn::consumes_parameter`: END_TURN and END_PLAYER_ACTION while its
        // window is open, which is KICKOFF_RETURN mode.
        if e.step == StepId::KickoffReturn
            && ctx.pos.g.turn_mode == crate::enums::TurnMode::KickoffReturn
            && matches!(p.key, crate::enums::ParamKey::EndTurn | crate::enums::ParamKey::EndPlayerAction)
        {
            steps::set_param(e, p);
            return Recv::Consumed;
        }
        // `StepEndSelecting::set_parameter_in_game`.
        if e.step == StepId::EndSelecting {
            steps::end_selecting::in_game(&mut ctx.pos, e, p);
        }
        // (m37 r16) The trap door step reads where an entering player stands.
        if e.step == StepId::TrapDoor {
            return steps::trap_door::set_param_at(&ctx.pos, e, p);
        }
        steps::set_param(e, p)
    }

    /// (m37 r15) The results past ApothecaryMultiple's payload.
    fn set_param_cont(_ctx: &mut Ctx<D>, e: &mut Entry, cont: &mut Entry, p: &Param) -> Recv {
        match e.step {
            StepId::ApothecaryMultiple => steps::multi_block::apothecary_multiple::set_param_cont(e, cont, p),
            _ => Recv::Unknown,
        }
    }

    #[inline]
    fn takes(step: StepId, key: crate::enums::ParamKey) -> bool {
        crate::interest::takes(step, key)
    }

    /// (F17.1) Dice that record reports play on the step machine alone: the report sites are
    /// there, not in `fastpath.rs` (a constant branch for every other dice).
    #[inline]
    fn shortcut(m: &mut crate::machine::Machine<Action>, ctx: &mut Ctx<D>, a: &Action) -> Option<crate::machine::Halt> {
        if D::RECORDS {
            return None;
        }
        crate::fastpath::shortcut(m, ctx, a)
    }

    #[inline]
    fn tail(m: &mut crate::machine::Machine<Action>, ctx: &mut Ctx<D>, e: &Entry) -> crate::machine::Tail {
        if D::RECORDS {
            return crate::machine::Tail::No;
        }
        crate::fastpath::tail(m, ctx, e)
    }

    fn on_push(_ctx: &mut Ctx<D>, _seq: &[Entry]) {}

    fn finished(ctx: &Ctx<D>) -> bool {
        ctx.pos.g.status == GameStatus::Finished
    }

    #[inline]
    fn dice_drawn(ctx: &Ctx<D>) -> u64 {
        ctx.dice.main_calls()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::SeededDice;
    use crate::enums::{Label, ParamKey};
    use crate::machine::Param;

    type R = Bb25<SeededDice>;

    fn goto(label: Label, alt: Label) -> Entry {
        Entry::new(StepId::GotoLabel)
            .with(goto_label::GOTO, label as i16)
            .with(goto_label::ALTERNATE, alt as i16)
    }

    fn flow(e: &mut Entry) -> Flow {
        goto_label::flow(e)
    }

    /// Derived from step_goto_label.rs tests: the label is used; the alternate only once
    /// USE_ALTERNATE_LABEL arrived; without an alternate the label stays.
    #[test]
    fn goto_label_uses_the_alternate_only_when_told() {
        let mut e = goto(Label::NEXT, Label::END_SELECTING);
        assert_eq!(flow(&mut e), Flow::Goto(Label::NEXT));
        e.p[goto_label::USE_ALTERNATE] = 1;
        assert_eq!(flow(&mut e), Flow::Goto(Label::END_SELECTING));
        let mut e = goto(Label::NEXT, Label::None);
        e.p[goto_label::USE_ALTERNATE] = 1;
        assert_eq!(flow(&mut e), Flow::Goto(Label::NEXT));
    }

    #[test]
    fn the_ported_kinds_are_listed() {
        assert!(<R as Steps>::ported(StepId::GotoLabel));
        assert!(<R as Steps>::ported(StepId::InitSelecting));
        assert!(<R as Steps>::ported(StepId::Pass));
        assert!(<R as Steps>::ported(StepId::InitPunt));
        assert!(<R as Steps>::ported(StepId::HailMaryPass));
        assert!(<R as Steps>::ported(StepId::BalefulHex));
        assert!(<R as Steps>::ported(StepId::Treacherous));
        assert!(<R as Steps>::ported(StepId::LookIntoMyEyes));
        assert!(!<R as Steps>::ported(StepId::KickTeamMate));
    }

    /// step_init_selecting.rs `set_parameter`: the label, END_TURN and END_PLAYER_ACTION are
    /// stored, nothing is consumed.
    #[test]
    fn init_selecting_stores_its_parameters() {
        use crate::init_selecting as s;
        let mut e = Entry::new(StepId::InitSelecting);
        for (key, v, at) in [
            (ParamKey::GotoLabelOnEnd, Label::END_SELECTING as i32, s::GOTO_ON_END),
            (ParamKey::EndTurn, 1, s::END_TURN),
            (ParamKey::EndPlayerAction, 1, s::END_PLAYER_ACTION),
        ] {
            assert_eq!(s::set_param(&mut e, &Param { key, v }), Recv::Pass);
            assert_eq!(e.p[at] as i32, v);
        }
        let before = e;
        assert_eq!(s::set_param(&mut e, &Param { key: ParamKey::NrOfDice, v: 3 }), Recv::Pass);
        assert_eq!(e.p, before.p);
    }
}
