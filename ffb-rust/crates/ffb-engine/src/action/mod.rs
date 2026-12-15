use serde::{Deserialize, Serialize};
use ffb_model::model::player::PlayerId;
use ffb_model::types::FieldCoordinate;
use ffb_model::enums::Weather;
use ffb_mechanics::skills::SkillId;

/// Every decision an agent can make in response to a game prompt.
///
/// The engine's `apply()` method accepts one of these per active side.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Action {
    // ── Pre-game ────────────────────────────────────────────────────────────
    /// Choose heads (true) or tails (false) for the coin flip.
    CoinChoice { heads: bool },
    /// Choose to receive (true) or kick (false).
    ReceiveChoice { receive: bool },
    /// Place a player on the field during setup.
    PlacePlayer { player_id: PlayerId, coord: FieldCoordinate },
    /// Signal that the team setup is complete.
    ConfirmSetup,

    // ── Kickoff ─────────────────────────────────────────────────────────────
    /// Kick the ball to this coordinate.
    KickBall { coord: FieldCoordinate },
    /// Declare which player receives the touchback.
    Touchback { player_id: PlayerId },

    // ── Activation ──────────────────────────────────────────────────────────
    /// Activate a player with the given action type. `block_defender_id` is set for Block/Blitz.
    ActivatePlayer { player_id: PlayerId, player_action: PlayerActionChoice, block_defender_id: Option<PlayerId> },
    /// End the acting player's activation without ending the turn.
    /// Java: `ClientCommandActingPlayer` with a null playerId (deselect) —
    /// `StepInitMoving.handleCommand` sets `fEndPlayerAction = true`.
    EndPlayerAction,
    /// End the current team's turn.
    EndTurn,

    // ── Movement ────────────────────────────────────────────────────────────
    /// Move the active player along the given path.
    Move { path: Vec<FieldCoordinate> },
    /// A CLIENT_MOVE that carries `ballAndChainRrSetting`: bb2025 / bb2020 StepInitMoving :172 /
    /// :169 store it (published to StepMoveBallAndChain), StepInitSelecting :202 / :184 publish
    /// it as BALL_AND_CHAIN_RE_ROLL_SETTING. Otherwise the move is `Move`. Emitted by the server
    /// bridge only (a CLIENT_MOVE without the setting stays `Move`); the agents never send it.
    MoveWithBallAndChainRr { path: Vec<FieldCoordinate>, setting: String },
    /// Java `ClientCommandBlitzMove` (CLIENT_BLITZ_MOVE): the move of a blitzer, which Java
    /// dispatches as BLITZ_MOVE where a CLIENT_MOVE dispatches MOVE (bb2016
    /// StepInitSelecting.java:132-141, bb2020 :189-198, bb2025 :207-216). The path may be empty:
    /// a blitz in place.
    BlitzMove { path: Vec<FieldCoordinate> },
    /// Declare that the NEXT step of the move is a JUMP (Leap).
    ///
    /// Java: `ClientCommandActingPlayer(playerId, <the action already declared>, jumping = true)`
    /// re-sent mid-move. `StepInitMoving`'s `CLIENT_ACTING_PLAYER` arm routes it through
    /// `UtilServerSteps.changePlayerAction(..., isJumping)`, which sets `ActingPlayer.jumping`
    /// and recomputes the move squares as the distance-2 jump squares
    /// (`UtilServerPlayerMove.updateMoveSquares(gameState, true)`). It is a SEPARATE command from
    /// the move that follows, so it is a separate `Action` here: the engine re-emits
    /// `AgentPrompt::Move` and the agent then answers with the jump destination.
    DeclareJump,
    /// Java: `ClientCommandActingPlayer(playerId, playerAction, jumping)` received by
    /// `StepInitMoving` while that player is already acting (bb2025 :239-258):
    /// `UtilServerSteps.changePlayerAction(this, id, action, isJumping())`. The GUI's Jump,
    /// Gaze, Punt, Pass / Hand-over / Throw Team-Mate toggles and the way back to `*_MOVE`.
    ChangePlayerAction { player_id: PlayerId, player_action: ffb_model::enums::PlayerAction, jumping: bool },
    /// Java `ClientCommandActingPlayer(playerId, playerAction, jumping)` from a GUI coach while
    /// `StepInitSelecting` waits: the declaration ALONE (bb2025 StepInitSelecting :107-142). The
    /// action changes, nothing dispatches (unless `forceDispatch`), and the step parks until the
    /// concrete command (CLIENT_MOVE, CLIENT_BLOCK, CLIENT_USE_SKILL, ...) arrives. Emitted by
    /// the server bridge only; the agents send the folded `ActivatePlayer`.
    DeclarePlayer { player_id: PlayerId, player_action: ffb_model::enums::PlayerAction, jumping: bool },
    /// Java `ClientCommandUseTeamMatesWisdom` (bb2025 StepInitSelecting :425-428): dispatch
    /// WISDOM_OF_THE_WHITE_DWARF for the parked player. Emitted by the server bridge only.
    UseTeamMatesWisdom,
    /// Java `InternalServerCommandFumbblGameCreated` (StepInitStartGame :60-63): FUMBBL created
    /// the gamestate. Emitted by the server in FUMBBL mode only.
    FumbblGameCreated,

    // ── Block ────────────────────────────────────────────────────────────────
    /// Declare a block against a target.
    Block { defender_id: PlayerId },
    /// Java `ClientCommandBlock` with one of its block-kind flags set (`isUsingStab()`,
    /// `isUsingChainsaw()`, `isUsingVomit()`, `isUsingBreatheFire()`, `isUsingChomp()`), as the
    /// GUI's block-kind menu sends it. `StepInitBlocking` takes all five; `StepInitMoving`
    /// (a blitz) dispatches and the command is replayed into the block sequence.
    BlockKind {
        defender_id: PlayerId,
        using_stab: bool,
        using_chainsaw: bool,
        using_vomit: bool,
        using_breathe_fire: bool,
        using_chomp: bool,
    },
    /// Java `ClientCommandThrowTeamMate` as the GUI sends it: the thrown player and the target
    /// square arrive in two commands, each with the other field null, and `isKicked()` says
    /// Kick Team-Mate. (`ThrowTeamMate` / `KickTeamMate` are the agents' folded forms.)
    ThrowTeamMateCommand {
        thrown_player_id: Option<PlayerId>,
        target_coordinate: Option<FieldCoordinate>,
        kicked: bool,
    },
    /// Stab an adjacent opponent (no block dice; direct armor/injury roll).
    Stab { defender_id: PlayerId },
    /// Declare Multiple Block against two adjacent targets (BB2020+, requires MultipleBlock skill).
    /// Java `ClientCommandSynchronousMultiBlock(List<BlockTarget>)` - each target carries its
    /// own `BlockKind` and the defender's ORIGINAL PlayerState, both of which BB2020's fork needs
    /// (it groups on the kind and republishes the state as OLD_DEFENDER_STATE).
    MultiBlock { targets: Vec<ffb_model::model::block_target::BlockTarget> },
    /// Choose which block die result to apply.
    /// `target_id` is `Some` in multi-block sequences (CLIENT_BLOCK_OR_RE_ROLL_CHOICE_FOR_TARGET).
    BlockChoice { die_index: usize, target_id: Option<String> },
    /// Use Brawler skill to re-roll a BothDown result (CLIENT_USE_BRAWLER).
    /// `target_id` is `Some` in multi-block sequences.
    UseBrawler { target_id: Option<String> },
    /// Use Hatred skill to re-roll a Skull result (CLIENT_USE_HATRED).
    UseHatred,
    /// Use Pro skill to re-roll a single block die (CLIENT_USE_PRO_RE_ROLL_FOR_BLOCK).
    UseProReRollForBlock { die_index: usize },
    /// §U1.5 EXPLICIT_TEAM_RE_ROLL_SOURCES (n321): a CLIENT_USE_PRO_RE_ROLL_FOR_BLOCK carrying a
    /// reRollSource (1121 ClientCommandUseProReRollForBlock.java:18-31, a Pro composition). The
    /// driver parks the source on the game and hands the step `UseProReRollForBlock`.
    UseNamedProReRollForBlock { die_index: usize, source: String },
    /// Use Consummate Professional skill to re-roll a single block die (CLIENT_USE_CONSUMMATE_RE_ROLL_FOR_BLOCK).
    UseConsummateReRollForBlock { die_index: usize },
    /// Use a single-die block re-roll skill (CLIENT_USE_SINGLE_BLOCK_DIE_RE_ROLL).
    UseSingleBlockDieReRoll { re_roll_source: String, die_index: usize },
    /// Use a multi-die block re-roll (Savage Blow, CLIENT_USE_MULTI_BLOCK_DICE_RE_ROLL).
    UseMultiBlockDiceReRoll { dice_indexes: Vec<usize> },
    /// Choose where to push the defender.
    PushTo { coord: FieldCoordinate },
    /// A GUI coach's CLIENT_PUSHBACK as Java receives it: the Pushback names the player and the
    /// square (already transformed for an away coach), and StepPushback pushes exactly that.
    Pushback { player_id: String, coord: FieldCoordinate },
    /// Declare whether the attacker follows up.
    FollowUp { follow_up: bool },
    /// Move to one adjacent safe square after a block (HitAndRun skill). None = decline.
    HitAndRun { coord: Option<FieldCoordinate> },
    /// Raiding Party: move the chosen open team-mate to this square (Java CLIENT_FIELD_COORDINATE).
    RaidingPartyTarget { coord: FieldCoordinate },
    /// Java: `ClientCommandFieldCoordinate` answering StepFirstMove/SecondMoveFuriousOutburst's
    /// MoveSquare wait (the star teleports next to her stab target, then away again).
    FuriousOutburstSquare { coord: FieldCoordinate },
    /// Upstream (after 3.2.0, §U1.5 ILL_CARRY_YOU): `ClientCommandFieldCoordinate` answering
    /// StepPlaceCarriedPlayer's square wait (real board coordinates).
    PlaceCarriedPlayerSquare { coord: FieldCoordinate },
    /// Move to one adjacent square before a block resolves (Trickster skill).
    TricksterMove { coord: FieldCoordinate },
    /// Java `ClientCommandFieldCoordinate` answering StepPlaceBall's Safe Pair of Hands square
    /// wait: place the dropped ball on this free adjacent square (real board coordinates).
    PlaceBallSquare { coord: FieldCoordinate },
    /// Java `ClientCommandSwoop` — the square a BB2016/BB2020 swooping player is steered toward.
    Swoop { coord: FieldCoordinate },

    // ── Pass ─────────────────────────────────────────────────────────────────
    /// Throw the ball (or team-mate) to this coordinate.
    Pass { coord: FieldCoordinate },
    /// Attempt to intercept the pass (declaring intent before the roll).
    Intercept { attempt: bool },
    /// Java `ClientCommandInterceptorChoice(interceptorId, interceptionSkill)` with a skill: the
    /// client's "Use Yoink!" button (`DialogInterceptionHandler` :81-107) picks an interceptor that
    /// `hasUnused(skill)` and sends it WITH the skill, which bb2020/bb2025 `StepIntercept` stores as
    /// `interceptionSkill` (easy intercept on 2+, marked used at the step's tail).
    InterceptWithSkill { player_id: PlayerId, skill_id: SkillId },

    // ── Hand-off ─────────────────────────────────────────────────────────────
    HandOff { receiver_id: PlayerId },

    // ── Foul ─────────────────────────────────────────────────────────────────
    Foul { target_id: PlayerId },
    /// Java `ClientCommandFoul(defenderId, usingChainsaw=true)` from the GUI: the foul's target
    /// and the chainsaw flag bb2025 StepInitFouling reads from the command (:97) / StepInitSelecting
    /// publishes as USING_CHAINSAW (:223). Emitted by the server bridge only (a CLIENT_FOUL without
    /// the flag stays `Foul`); the agents carry the flag as a step parameter.
    FoulWithChainsaw { target_id: PlayerId },

    // ── Special actions ───────────────────────────────────────────────────────
    /// Throw a team-mate to this coordinate.
    ThrowTeamMate { player_id: PlayerId, coord: FieldCoordinate },
    /// Kick a team-mate to this coordinate.
    KickTeamMate { player_id: PlayerId, coord: FieldCoordinate },
    /// Attempt Hypnotic Gaze on the target.
    HypnoticGaze { target_id: PlayerId },
    /// Use Breathe Fire against an adjacent opponent (BB2020+).
    BreatheFire { target_id: PlayerId },
    /// Use Projectile Vomit against an adjacent opponent (BB2020+, PutridRegurgitation).
    ProjectileVomit { target_id: PlayerId },
    /// Use Bombardier to throw a bomb.
    ThrowBomb { coord: FieldCoordinate },
    /// Punt the ball to a target coordinate (BB2025, Punt skill, half-action).
    Punt { coord: FieldCoordinate },
    /// Declare use of a wizard spell.
    WizardSpell { spell: WizardSpellChoice, coord: FieldCoordinate },

    // ── Skill usage ───────────────────────────────────────────────────────────
    /// Declare use / non-use of a skill when the engine prompts for it.
    UseSkill { skill_id: SkillId, use_skill: bool },
    /// Java `ClientCommandUseSkill(skill, false, playerId)` with `neverUse` set: declined, and
    /// "never ask again" ticked. Java reads `isNeverUse()` in one place only, StepMissedPass
    /// (bb2020 :100, bb2025 :98), for a `canReRollHmpScatter` skill (Blast It!): it sets
    /// `PassState.usingBlastIt = false`. The server emits it for such a skill only; the agents
    /// never send it (a decline is `UseSkill { use_skill: false }` for them).
    UseSkillNeverUse { skill_id: SkillId },
    /// Declare use / non-use of a re-roll.
    UseReRoll { use_reroll: bool },
    /// Java `ClientCommandUseSkill(skill, true, playerId, reRolledAction)` sent from a re-roll
    /// dialog's skill button (`DialogReRollHandler` :56-57) -- a `canRerollSingleDieOncePerPeriod`
    /// skill (Halfling Luck, Thinking Man's Troll). The driver applies it as an accepted re-roll
    /// whose source is that skill (`Game::command_re_roll_source`).
    UseSkillReRoll { skill_id: SkillId },
    /// Java `ClientCommandUseReRoll(reRolledAction, source)` with a source that is neither the
    /// team re-roll nor a skill: bb2025's Team Mascot, Mascot TRR, Pro TRR, Pro Mascot, Pro
    /// Mascot TRR (`ReRollSources`, by name). The driver applies it as an accepted re-roll whose
    /// source is that one (`Game::command_re_roll_source`).
    UseNamedReRoll { source: String },
    /// Upstream `ClientCommandReRollModifierChoice(playerId, skills, reRolledAction)` (after
    /// 3.2.0, §U1.5 OPTIONAL_DODGE_MODIFIERS): the optional roll modifier skills the coach picked
    /// in a reRollModifierChoice dialog. `re_rolled_action` is Java's name ("Dodge"), None for a
    /// command without one.
    ReRollModifierChoice {
        player_id: Option<PlayerId>,
        skills: Vec<SkillId>,
        re_rolled_action: Option<String>,
    },
    /// Use (or decline) the apothecary on an injured player. `apothecary_type`: Java
    /// `ClientCommandUseApothecary.apothecaryType` (bb2025 StepApothecary :151 keeps it); `None`
    /// is Java's null, resolved when the apothecary is used (:464-466). The agents send `None`.
    UseApothecary {
        player_id: PlayerId,
        use_apothecary: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        apothecary_type: Option<ffb_model::enums::ApothecaryType>,
    },
    /// Use a bribe to avoid ejection.
    UseBribe { use_bribe: bool },
    /// Java CLIENT_ARGUE_THE_CALL: the players the coach argues for (empty = decline). Answers
    /// `AgentPrompt::ArgueTheCall` (foul ejection, end-of-drive secret weapons).
    ArgueTheCall { player_ids: Vec<PlayerId> },

    /// Java CLIENT_BLOCK_OR_RE_ROLL_CHOICE_FOR_TARGET (Multiple Block): the die chosen for one
    /// target (`selected_index`, -1 while re-rolling), the Pro die, the re-roll source by Java
    /// name ("Team ReRoll", "Pro", ...) and the dice an any-dice re-roll replaces.
    BlockOrReRollChoiceForTarget {
        target_id: PlayerId,
        selected_index: i32,
        pro_index: i32,
        re_roll_source: Option<String>,
        any_dice_indexes: Vec<i32>,
    },
    /// Java CLIENT_PICK_UP_CHOICE: attempt the pick-up or not.
    PickUpChoice { pick_up: bool },
    /// Java CLIENT_PUNT_TO_CROWD: punt into the crowd (a touchback) or not.
    PuntToCrowd { punt_to_crowd: bool },
    /// Java CLIENT_KICK_OFF_RESULT_CHOICE: the overtime kick-off result the coach picked.
    KickOffResultChoice { result: ffb_model::enums::KickoffResult },
    /// Java CLIENT_KEYWORD_SELECTION: the Getting Even keyword(s) chosen for a player.
    KeywordSelection { player_id: PlayerId, keywords: Vec<String> },
    /// Java CLIENT_POSITION_SELECTION: the Raise Dead roster position(s) chosen by a team.
    PositionSelection { team_id: String, positions: Vec<String> },

    // ── Inducement ────────────────────────────────────────────────────────────
    /// Purchase inducements before the game.
    /// `home` identifies which team's coach sent it (needed since both coaches may be
    /// prompted for `AgentPrompt::BuyInducements`/`BuyPrayersAndInducements` before either
    /// responds) — mirrors `Action::PettyCash`'s `home` field for the same reason.
    ///
    /// The Java `ClientCommandBuyInducements` fields: `purchases` is its `InducementSet` (which
    /// the client fills with the `starPlayers` / `mercenaries` counts too, see
    /// `util_inducement_catalog::selected_player_inducements`), `star_player_position_ids` its
    /// `fStarPlayerPositionIds`, and `mercenary_position_ids` / `mercenary_skills` its parallel
    /// `fMercenaryPositionIds` / `fMercenarySkills` (`None` = no extra skill for that mercenary).
    /// Empty lists hire nobody.
    BuyInducements {
        home: bool,
        purchases: Vec<InducementPurchase>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        star_player_position_ids: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        mercenary_position_ids: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        mercenary_skills: Vec<Option<SkillId>>,
        /// Java `staffPositionIds` (bb2025 infamous coaching staff, `addStaff`).
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        staff_position_ids: Vec<String>,
    },
    /// Java: CLIENT_BUY_CARD (bb2016 `StepBuyCards`). `card_type` None = the team is done buying;
    /// `home` names the sending coach (StepBuyCards keys the team on the session).
    BuyCard { home: bool, card_type: Option<String> },
    /// Play a card from the hand, optionally targeting a player.
    PlayCard { card_id: String, target_player_id: Option<PlayerId> },
    /// Use a purchased inducement during the game (Java: CLIENT_USE_INDUCEMENT).
    /// `inducement_type` is the InducementType name (e.g. "WIZARD"); `card_id` is set for cards.
    UseInducement {
        inducement_type: Option<String>,
        card_id: Option<String>,
        player_ids: Vec<PlayerId>,
    },

    // ── Star-player special attacks ───────────────────────────────────────
    /// PrimalSavagery: lash out against an adjacent opponent (D6+ST vs D6+AV).
    LashOut { target_id: PlayerId },
    /// TastyMorsel: bite an adjacent opponent (similar to Stab with custom modifiers).
    Bite { target_id: PlayerId },
    /// FuriousOutburst / TheFlashingBlade: armor roll against adjacent opponent instead of a block.
    ArmourRollAttack { target_id: PlayerId },
    /// BeerBarrelBash: throw a keg at a target coordinate (once-per-drive).
    ThrowKeg { coord: FieldCoordinate },
    /// Java `ClientCommandThrowKeg(playerId)`, the GUI's second command after the THROW_KEG
    /// declaration (`PlayerActionChoice::ThrowKegDeclare`): bb2025 StepInitSelecting :430-434 /
    /// bb2020 :395-399 publish TARGET_PLAYER_ID and dispatch THROW_KEG. Emitted by the server
    /// bridge only; the agents fold the target into the declaration.
    ThrowKegAt { player_id: Option<PlayerId> },
    /// CatchOfTheDay: attempt to grab the ball off the ground at activation (D6 >= 3).
    CatchOfTheDay,

    // ── Apothecary ────────────────────────────────────────────────────────────
    /// Choose the injury result when the apothecary rolls an alternative (CLIENT_APOTHECARY_CHOICE).
    /// Java: `ClientCommandApothecaryChoice` — carries PlayerState bitmask and SeriousInjury name.
    /// `player_state`: Java PlayerState bitmask (0 = keep original, non-zero = use alternative).
    /// `serious_injury`: alternative serious injury name (None = no serious injury).
    ApothecaryChoice {
        player_state: u32,
        serious_injury: Option<String>,
        /// Java `ClientCommandApothecaryChoice.playerId`: StepApothecary takes the choice only
        /// for the injured defender (:137-138), StepApothecaryMultiple picks that player's
        /// injury (:197-202). `None` (the agents): the injury waiting for a choice.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        player_id: Option<String>,
    },

    // ── Misc ─────────────────────────────────────────────────────────────────
    /// Select a player from a list prompt.
    SelectPlayer { player_id: PlayerId },
    /// Select a skill when levelling up.
    SelectSkill { skill_id: SkillId },
    /// Change the weather (Weather Mage).
    SelectWeather { weather: Weather },
    /// Acknowledge an information-only dialog.
    Acknowledge,

    // ── Multi-block re-roll commands ──────────────────────────────────────────
    /// Use a re-roll for a specific target in a multi-block sequence.
    /// Java: `ClientCommandUseReRollForTarget`.
    UseReRollForTarget {
        re_rolled_action: Option<String>,
        re_roll_source: Option<String>,
        target_id: Option<String>,
    },
    /// Choose the Lord-of-Chaos player when using a single-use team re-roll.
    /// Java: `ClientCommandPlayerChoice(LORD_OF_CHAOS)`.
    LordOfChaosChoice { player_id: Option<String> },
    /// Choose the Indomitable target when multiple Dauntless targets exist.
    /// Java: `ClientCommandPlayerChoice(INDOMITABLE)`.
    IndomitableChoice { player_id: String },
    /// Player choice from a list dialog (generic — covers PlayerChoiceMode variants not yet specialised).
    /// Java: `ClientCommandPlayerChoice`.
    PlayerChoice { player_id: Option<String>, player_ids: Vec<String>, mode: String },

    // ── Blood lust ────────────────────────────────────────────────────────────
    /// BB2020: Vampire chose whether to change action after failing blood lust.
    /// Java: `ClientCommandBloodlustAction` — `change = true` means switch to alternate action to feed.
    BloodlustAction { change: bool },

    // ── Game lifecycle ────────────────────────────────────────────────────────
    /// Coach signals readiness to start the game.
    /// Java: `CLIENT_START_GAME` command. `home = true` → home coach, `false` → away coach.
    StartGame { home: bool },

    // ── Petty cash ────────────────────────────────────────────────────────────
    /// Coach chooses how much petty cash to spend on inducements.
    /// Java: `ClientCommandPettyCash` — `home` identifies which team's coach sent it.
    PettyCash { home: bool, amount: i32 },
}

/// Which action type the agent wants to perform when activating a player.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PlayerActionChoice {
    Move,
    Blitz,
    Block,
    Stab,
    /// Chainsaw (bb2025): a declared block alternative, like `Stab` — Java
    /// `SelectLogicModule` sends ActingPlayer(CHAINSAW), then a CLIENT_BLOCK with usingChainsaw.
    Chainsaw,
    Foul,
    /// Move first, THEN foul — Java `PlayerAction.FOUL_MOVE`, which is what the real client sends
    /// for a Foul (`SelectLogicModule`): the declaration alone, with the CLIENT_FOUL following
    /// during the move (`StepInitMoving`). `Foul` above folds both and fouls from where it stands.
    FoulMove,
    Pass,
    HandOff,
    /// Move first, THEN hand the ball over — Java `PlayerAction.HAND_OVER_MOVE`, which is what the
    /// real client sends for a Hand Over (`SelectLogicModule`). `HandOff` above is the harness's
    /// immediate give; both exist in Java and both are routed by `StepEndSelecting`.
    HandOffMove,
    /// Move first, THEN throw — Java `PlayerAction.PASS_MOVE`, likewise what the real client sends.
    PassMove,
    /// A `PASS_MOVE` declaration whose throw fires at once (empty run-up): Java sends TWO commands,
    /// `ActingPlayer(PASS_MOVE)` then `CLIENT_PASS`, which `StepInitSelecting` answers by
    /// re-declaring PASS. The select step treats this exactly as `Pass` after replaying the
    /// PASS_MOVE declaration, so the report stream carries Java's `playerAction: passMove`.
    PassMoveFired,
    /// The `HAND_OVER_MOVE` counterpart of `PassMoveFired` (an immediate give, declared in its MOVE
    /// form first).
    HandOffMoveFired,
    StandUp,
    StandUpBlitz,
    /// Move first, THEN gaze -- Java `PlayerAction.GAZE_MOVE` declared alone, the CLIENT_GAZE
    /// following during the move (`StepInitMoving`). `HypnoticGaze` folds the victim in.
    GazeMove,
    /// Move first, THEN throw / kick a team-mate -- Java `THROW_TEAM_MATE_MOVE` /
    /// `KICK_TEAM_MATE_MOVE` declared alone (what the client sends), the CLIENT_THROW_TEAM_MATE
    /// following during the move (`StepInitMoving`). `ThrowTeamMate` / `KickTeamMate` fold the
    /// team-mate in and throw from where the player stands.
    ThrowTeamMateMove,
    KickTeamMateMove,
    /// Move first, THEN punt -- Java `PlayerAction.PUNT_MOVE` declared alone (what the client
    /// sends); the punt itself follows during the move as `Action::Punt` (`StepInitMoving`,
    /// Java's CLIENT_ACTING_PLAYER(PUNT) arm). `Punt` below punts from where the player stands.
    PuntMove,
    /// Java `PlayerAction.REMOVE_CONFUSION` (the client's "Recover"): the activation alone, which
    /// runs the Select sequence's activation block and ends (`StepEndSelecting`).
    RemoveConfusion,
    /// Java `PlayerAction.FORGO` (bb2025): the player forgoes its activation.
    Forgo,
    /// The THROW_BOMB declaration alone -- Java CLIENT_ACTING_PLAYER(THROW_BOMB), after which
    /// `StepInitSelecting` waits for the CLIENT_PASS that names the square (`Action::Pass`).
    /// `ThrowBomb` below folds a target PLAYER into the declaration.
    ThrowBombDeclare,
    /// The HAIL_MARY_BOMB / HAIL_MARY_PASS declaration alone, as the GUI sends it (the Hail Mary
    /// toggle of a bomb or pass action): Java StepInitSelecting CLIENT_ACTING_PLAYER (bb2025
    /// :119-139) resets the PassState (neither is `isBomb`), changes the action and dispatches
    /// nothing; the CLIENT_PASS that follows (:268-271) dispatches the acting action itself.
    /// Emitted by the server bridge only; `HailMaryPass` below folds the receiver in.
    HailMaryBombDeclare,
    HailMaryPassDeclare,
    /// The THROW_KEG declaration alone, as the GUI sends it (SelectLogicModule :204): not
    /// forceDispatch, so StepInitSelecting changes the action and waits for CLIENT_THROW_KEG
    /// (`Action::ThrowKegAt`). Emitted by the server bridge only; `ThrowKeg` folds the target in.
    ThrowKegDeclare,
    ThrowTeamMate,
    KickTeamMate,
    HypnoticGaze,
    ThrowBomb,
    /// Hail Mary Pass — a DISTINCT declared action (Java PlayerAction.HAIL_MARY_PASS):
    /// StepDispatchPassing routes on it, so folding it into Pass can never reach the step.
    HailMaryPass,
    /// Multiple Block (bb2020/bb2025): declared action; the player then picks TWO targets via
    /// CLIENT_SYNCHRONOUS_MULTI_BLOCK (AgentPrompt::MultiBlockTargets / Action::MultiBlock).
    MultipleBlock,
    /// Raiding Party (bb2025 star special): move an open team-mate one square. Declared as
    /// the client's ActingPlayer(MOVE) + UseSkill(canMoveOpenTeamMate) pair; the mover
    /// continues the move afterwards.
    RaidingParty,
    FuriousOutburst,
    ThrowKeg,
    WisdomOfTheWhiteDwarf,
    AutoGazeZoat,
    /// Look Into My Eyes (bb2025 star special): steal the ball from an adjacent carrier.
    /// Declared as the client's ActingPlayer(MOVE) + UseSkill(canStealBallFromOpponent) pair.
    LookIntoMyEyes,
    /// Baleful Hex (bb2025 star special): distract an opponent within 5 squares on a 2+.
    /// Declared as the client's ActingPlayer(MOVE) + UseSkill(canMakeOpponentMissTurn) pair.
    BalefulHex,
    /// Catch of the Day (bb2025 star special): grab the loose ball within 3 squares on a 3+.
    /// Declared as the client's ActingPlayer(MOVE) + UseSkill(canGetBallOnGround) pair.
    CatchOfTheDay,
    /// "Blastin' Solves Everything" (bb2025 star special): shoot a standing opponent within
    /// 3 squares. Declared as ActingPlayer(MOVE) + UseSkill(canBlastRemotePlayer).
    ThenIStartedBlastin,
    /// All You Can Eat (bb2020+ star special): commit to TWO Throw Bomb actions. Declared as
    /// a plain ActingPlayer action; the acting player stores its DELEGATE (ThrowBomb).
    AllYouCanEat,
    /// Treacherous (bb2020+ star special): declared action; the step stabs an adjacent
    /// teammate carrying the ball, then the activation continues via a fresh Select sequence.
    Treacherous,
    /// Black Ink (bb2020+ star special): declared action; auto-gazes an adjacent opponent.
    BlackInk,
    Swoop,
    Punt,
    BreatheFire,
    ProjectileVomit,
    SecureTheBall,
    /// Shot to Nothing (bb2020+ star skill): the client's ActingPlayer(PASS_MOVE) +
    /// UseSkill(canGainHailMary) pair (SelectLogicModule SHOT_TO_NOTHING). Acts exactly like
    /// `PassMove` once StepInitSelecting's CLIENT_USE_SKILL arm has granted Hail Mary Pass.
    ShotToNothing,
    /// `ShotToNothing` whose throw fires at once — the `PassMoveFired` counterpart.
    ShotToNothingFired,
    /// Kick 'em while they're down! (bb2020+ star skill): Java PlayerAction.KICK_EM_BLOCK,
    /// declared then answered with CLIENT_BLOCK(usingChainsaw) on an adjacent DOWNED opponent
    /// (KickEmBlockLogicModule). Rust folds the target into the declaration.
    KickEmBlock,
    /// Java `ClientCommandActingPlayer(KICK_EM_BLITZ)` from the GUI: `PlayerAction.forceDispatch`
    /// (:71) holds for it, so bb2025 StepInitSelecting (:128-133) dispatches KICK_EM_BLITZ at
    /// once and StepEndSelecting (:384-391) pushes the BlitzMove sequence -- no blitz target
    /// selection. Emitted by the server bridge only; the agents never offer it.
    KickEmBlitz,
    /// Vicious Vines (bb2020+ star skill): Java PlayerAction.VICIOUS_VINES + CLIENT_BLOCK on an
    /// opponent TWO squares away (BlockLogicExtension). Rust folds the target in.
    ViciousVines,
    /// Chomp (bb2025 Monstrous Mouth, canPinPlayers): Java PlayerAction.CHOMP + CLIENT_BLOCK(usingChomp)
    /// on an adjacent not-yet-chomped opponent (SelectLogicModule CHOMP). Rust folds the target in.
    Chomp,
    /// The Flashing Blade (bb2020+ Jeremiah Kool, canStabAndMoveAfterwards): Java THE_FLASHING_BLADE
    /// + CLIENT_BLOCK(usingStab) on an adjacent opponent (client state STAB); StepEndBlocking then
    /// lets him move on. Rust folds the target in.
    TheFlashingBlade,
    /// Incorporeal (bb2025 Gretchen, canAvoidDodging): the client's ActingPlayer(MOVE) +
    /// UseSkill(incorporeal) at the start of the move (MoveLogicModule). Acts as `Move` once
    /// StepInitSelecting's canAvoidDodging arm has granted ignoreTacklezonesWhenMoving.
    IncorporealMove,
}

impl PlayerActionChoice {
    /// Split a Shot to Nothing declaration into the plain pass declaration it rides on and
    /// whether the CLIENT_USE_SKILL(canGainHailMary) follows it.
    pub fn split_shot_to_nothing(self) -> (PlayerActionChoice, bool) {
        match self {
            PlayerActionChoice::ShotToNothing => (PlayerActionChoice::PassMove, true),
            PlayerActionChoice::ShotToNothingFired => (PlayerActionChoice::PassMoveFired, true),
            other => (other, false),
        }
    }

    /// Split an Incorporeal move into the plain MOVE declaration and whether the
    /// CLIENT_USE_SKILL(canAvoidDodging) follows it.
    pub fn split_incorporeal(self) -> (PlayerActionChoice, bool) {
        match self {
            PlayerActionChoice::IncorporealMove => (PlayerActionChoice::Move, true),
            other => (other, false),
        }
    }

    /// Split a fired MOVE-form ball declaration into the choice the select step acts on and the
    /// declaration Java sent first. `PassMoveFired` → (`Pass`, PASS_MOVE), `HandOffMoveFired` →
    /// (`HandOff`, HAND_OVER_MOVE); every other choice is returned unchanged with nothing to replay.
    pub fn split_fired(self) -> (PlayerActionChoice, Option<ffb_model::enums::PlayerAction>) {
        use ffb_model::enums::PlayerAction;
        match self {
            PlayerActionChoice::PassMoveFired => (PlayerActionChoice::Pass, Some(PlayerAction::PassMove)),
            PlayerActionChoice::HandOffMoveFired => (PlayerActionChoice::HandOff, Some(PlayerAction::HandOverMove)),
            other => (other, None),
        }
    }
}

/// Wizard spell choices.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WizardSpellChoice {
    Lightning,
    Fireball,
    // Java: SpecialEffect.ZAP is also `isWizardSpell() == true` and is handled
    // identically to StepWizard's other two client-selectable spells.
    Zap,
}

/// A single inducement purchase (id + quantity).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InducementPurchase {
    pub id: String,
    pub count: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn action_coin_choice_serializes() {
        let a = Action::CoinChoice { heads: true };
        let json = serde_json::to_string(&a).unwrap();
        let back: Action = serde_json::from_str(&json).unwrap();
        assert_eq!(a, back);
    }

    #[test]
    fn action_end_turn_round_trips() {
        let a = Action::EndTurn;
        let json = serde_json::to_string(&a).unwrap();
        let back: Action = serde_json::from_str(&json).unwrap();
        assert_eq!(a, back);
    }

    fn rt(a: Action) {
        let json = serde_json::to_string(&a).unwrap();
        let back: Action = serde_json::from_str(&json).unwrap();
        assert_eq!(a, back, "round-trip failed for {:?}", a);
    }

    #[test]
    fn play_card_with_target_round_trips() {
        rt(Action::PlayCard { card_id: "distract".into(), target_player_id: Some("p1".into()) });
    }

    #[test]
    fn play_card_without_target_round_trips() {
        rt(Action::PlayCard { card_id: "any".into(), target_player_id: None });
    }

    #[test]
    fn lash_out_round_trips() {
        rt(Action::LashOut { target_id: "p2".into() });
    }

    #[test]
    fn bite_round_trips() {
        rt(Action::Bite { target_id: "victim".into() });
    }

    #[test]
    fn armour_roll_attack_round_trips() {
        rt(Action::ArmourRollAttack { target_id: "t".into() });
    }

    #[test]
    fn throw_keg_round_trips() {
        use ffb_model::types::FieldCoordinate;
        rt(Action::ThrowKeg { coord: FieldCoordinate::new(12, 7) });
    }

    #[test]
    fn trickster_move_round_trips() {
        use ffb_model::types::FieldCoordinate;
        rt(Action::TricksterMove { coord: FieldCoordinate::new(13, 8) });
    }

    #[test]
    fn apothecary_choice_round_trips() {
        rt(Action::ApothecaryChoice { player_state: 0x100, serious_injury: Some("BrokenRibs".into()), player_id: None });
    }

    #[test]
    fn apothecary_choice_no_si_round_trips() {
        rt(Action::ApothecaryChoice { player_state: 0, serious_injury: None, player_id: None });
    }

    #[test]
    fn use_inducement_with_type_round_trips() {
        rt(Action::UseInducement {
            inducement_type: Some("WIZARD".into()),
            card_id: None,
            player_ids: vec!["p1".into()],
        });
    }

    #[test]
    fn use_inducement_with_card_round_trips() {
        rt(Action::UseInducement {
            inducement_type: None,
            card_id: Some("distract".into()),
            player_ids: vec![],
        });
    }

    #[test]
    fn buy_inducements_round_trips_with_home_flag() {
        rt(Action::BuyInducements {
            home: true,
            purchases: vec![InducementPurchase { id: "bribes".into(), count: 2 }],
            star_player_position_ids: vec![],
            mercenary_position_ids: vec![],
            mercenary_skills: vec![], staff_position_ids: vec![],
        });
    }

    /// The hire lists (Java `fStarPlayerPositionIds` / `fMercenaryPositionIds` /
    /// `fMercenarySkills`) round-trip, and an action without them serialises exactly as before
    /// they existed.
    #[test]
    fn buy_inducements_hire_lists_round_trip_and_are_absent_when_empty() {
        rt(Action::BuyInducements {
            home: false,
            purchases: vec![InducementPurchase { id: "starPlayers".into(), count: 1 }],
            star_player_position_ids: vec!["griff".into()],
            mercenary_position_ids: vec!["lineman".into(), "blitzer".into()],
            mercenary_skills: vec![None, Some(SkillId::Block)], staff_position_ids: vec![],
        });
        let json = serde_json::to_string(&Action::BuyInducements {
            home: true,
            purchases: vec![],
            star_player_position_ids: vec![],
            mercenary_position_ids: vec![],
            mercenary_skills: vec![], staff_position_ids: vec![],
        }).unwrap();
        assert_eq!(json, r#"{"type":"buyInducements","home":true,"purchases":[]}"#);
        let old: Action = serde_json::from_str(&json).unwrap();
        assert!(matches!(old, Action::BuyInducements { star_player_position_ids, .. } if star_player_position_ids.is_empty()));
    }
}
