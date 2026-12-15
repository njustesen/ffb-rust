//! Step framework primitives — direct port of Java `server/step`.
//! See `docs/step_port/00_framework.md`. These types are behaviour-frozen against Java;
//! the Rust representations (Vec stack, typed param enum, flattened driver loop) are the
//! agreed perf/idiom choices that must NOT change observable semantics.

/// What a step's result tells the driver to do next. 1:1 with Java `StepAction`
/// (`00_framework.md` §2). Flags: (trigger_next_step, forward_command, trigger_goto,
/// trigger_repeat).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepAction {
    /// Stay current; wait for the next external command.
    Continue,
    /// Pop + `start()` the next step.
    NextStep,
    /// Re-invoke `repeat()` on this step until it stops requesting repeat.
    Repeat,
    /// Pop the stack down to a label, then start that step.
    GotoLabel,
    /// Pop (no `start()`) and re-deliver the same command to the new step.
    NextStepAndRepeat,
    /// Pop-to-label, then re-deliver the same command to the labelled step.
    GotoLabelAndRepeat,
}

impl StepAction {
    pub const fn trigger_next_step(self) -> bool {
        matches!(self, Self::NextStep | Self::GotoLabel | Self::NextStepAndRepeat | Self::GotoLabelAndRepeat)
    }
    pub const fn forward_command(self) -> bool {
        matches!(self, Self::NextStepAndRepeat | Self::GotoLabelAndRepeat)
    }
    pub const fn trigger_goto(self) -> bool {
        matches!(self, Self::GotoLabel | Self::GotoLabelAndRepeat)
    }
    pub const fn trigger_repeat(self) -> bool {
        matches!(self, Self::Repeat)
    }
}

/// Step-internal control flow for `handle_command` (1:1 Java `StepCommandStatus`).
/// NOTE: the driver IGNORES this — only `StepResult::next_action` advances the game
/// (`00_framework.md` §3). It exists so a step's own `handle_command` can branch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepCommandStatus {
    UnhandledCommand,
    ExecuteStep,
    SkipStep,
}

/// One result per step. `reset()` clears reports/animation/sound but NOT `next_action`
/// (matches Java `StepResult.reset`, called by sync_game_model after the action runs).
#[derive(Debug, Clone)]
pub struct StepResult {
    pub next_action: StepAction,
    /// Goto target label when `next_action` triggers a goto.
    pub next_action_param: Option<String>,
    /// Events accumulated this step (the Rust analogue of Java's ReportList).
    pub events: Vec<ffb_model::events::GameEvent>,
    /// Whether to flush a model-sync (kept for fidelity; always true in headless parity).
    pub synchronize: bool,
}

impl Default for StepResult {
    fn default() -> Self {
        StepResult { next_action: StepAction::Continue, next_action_param: None, events: Vec::new(), synchronize: true }
    }
}

impl StepResult {
    /// Flush point: clears reports (events), keeps `next_action`. Java `StepResult.reset`.
    pub fn reset(&mut self) {
        self.events.clear();
    }
}

/// Identifier per step kind. Subset = the BB2025 skill-less lineman set (see
/// `docs/step_port/20_steps/`); extended in Phase E. Mirrors Java `StepId`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StepId {
    // start / kickoff / setup
    InitStartGame, Spectators, Weather, Kickoff, Setup, KickoffScatterRoll,
    KickoffResultRoll, ApplyKickoffResult, EndKickoff, CoinChoice, ReceiveChoice, Touchback,
    // select / activation
    InitSelecting, EndSelecting, InitActivation, StandUp, JumpUp, ResetFumblerooskie,
    // move
    InitMoving, Move, GoForIt, MoveDodge, FallDown, EndMoving,
    // block
    InitBlocking, BlockRoll, BlockChoice, BlockDodge, Pushback, Followup, BothDown,
    EndBlocking, DropFallingPlayers, PlaceBall,
    // foul
    InitFouling, Foul, Referee, Bribes, EjectPlayer, EndFouling,
    // pass / hand-over / ball
    InitPassing, Pass, DispatchPassing, Intercept, ResolvePass, HandOver, MissedPass,
    EndPassing, PickUp, CatchScatterThrowIn,
    // common / end
    Apothecary, EndTurn, EndGame, Mvp,
    // common / misc
    NoOp,
    // control
    GotoLabel, NextStep, NextStepAndRepeat,
    // throw-team-mate (BB2020)
    AlwaysHungry, DispatchScatterPlayer, EndScatterPlayer, EndThrowTeamMate,
    InitScatterPlayer, InitThrowTeamMate, RightStuff, ThrowTeamMate, FumbleTtmPass,
    // kickoff / start (BB2020)
    InitKickoff, KickoffScatterRollAskAfter, KickoffAnimation, KickoffReturn,
    BuyCardsAndInducements, BuyInducements, BuyCards, PettyCash,
    // skills — movement / activation
    BlitzTurn, Jump, Swarming, HypnoticGaze, Shadowing,
    // skills — block
    BlockChainsaw, BreatheFire, Chomp, HitAndRun, Trickster, Juggernaut,
    BlockBallAndChain, MoveBallAndChain, DivingTackle, Dauntless, DauntlessMultiple,
    DoubleStrength, SetDefender, Stab, HandleDropPlayerContext,
    // skills — foul
    FoulChainsaw, FoulAppearance, FoulAppearanceMultiple,
    // skills — special
    AnimalSavagery, Animosity, BoneHead, ReallyStupid, WildAnimal, TakeRoot,
    ForgoneStalling, CheckStalling, StallingPlayer,
    AutoGazeZoat, BalefulHex, BlackInk, Bombardier, Horns, GettingEven,
    ProjectileVomit, QuickBite, RaidingParty, SafeThrow, Swoop, Tentacles,
    Treacherous, UnchannelledFury, WisdomOfTheWhiteDwarf, Wrestle,
    // pass / ball special
    HailMaryPass, PassBlock, DumpOff, DispatchDumpOff,
    // inducements / kickoff events
    InitInducement, EndInducement, WeatherMage, Wizard, ThrowARock,
    InitKickTeamMate, EndKickTeamMate, KickTeamMate, KickTeamMateDoubleRolled,
    // end of game / scoring
    AssignTouchdowns, InitEndGame, Winnings, PlayerLoss, FanFactor, DedicatedFans,
    MasterChef, RiotousRookies, Prayer, Prayers,
    // punt
    InitPunt, PuntDirection, PuntDistance, EndPunt,
    // bomb / special actions
    InitBomb, EndBomb, ResolveBomb, Bombardier2,
    // gaze
    SelectGazeTarget, SelectGazeTargetEnd, LookIntoMyEyes, InitLookIntoMyEyes,
    // multiblock
    ApothecaryMultiple, BlockRollMultiple, MultipleBlockFork, ReportStabInjury,
    // feeding / furiousoutburst
    InitFeeding, EndFeeding, EatTeamMate, AllYouCanEat,
    InitFuriousOutburst, FirstMoveFuriousOutburst, SecondMoveFuriousOutburst,
    EndFuriousOutburst,
    // misc special
    SpecialEffect, ConsumeParameter, SetActingPlayerAndTeam, SetActingTeam,
    StateMultipleRolls, SteadyFooting, PickMeUp, PileDriver, CatchOfTheDay,
    DropActingPlayer, DropDivingTackler,
    ThenIStartedBlastin, EndThenIStartedBlastin,
    ThrowKeg, EndThrowKeg,
    BlockStatistics, SelectBlitzTarget, SelectBlitzTargetEnd,
    RemoveTargetSelectionState, ResetToMove,
    PenaltyShootout, TrapDoor,
    // blitz
    Pro,
    // blood lust / cards
    BloodLust, PlayCard,
    // pass special (BB2020)
    CloudBurster,
    // upstream after 3.2.0 (§U1.5 ILL_CARRY_YOU, 0909 StepId.java): ILL_CARRY_YOU, PLACE_CARRIED_PLAYER
    IllCarryYou, PlaceCarriedPlayer,
    // ── §U1.5 groups 6-12: upstream steps after 3.2.0 ──
    /// upstream b7649000c `StepId.RECHECK_EXPLODE_SKILL("recheckExplodeSkill")` (bomb).
    RecheckExplodeSkill,
    // ── §U1.5 groups wisdom-prayers-grit ──
    /// upstream 6de4a3ebb `StepId.DWARFEN_WISDOM("dwarfenWisdom")` (bb2025 kick-off).
    DwarfenWisdom,
    // ── §U1.5 group squig rage: upstream d97d0232f StepId SQUIG_RAGE("squigRage"),
    // END_SQUIG_RAGE("endSquigRage") ──
    SquigRage, EndSquigRage,
}

/// Typed step parameter (Java `StepParameter`/`StepParameterKey`). The variant is the key;
/// `equals-by-key` in Java maps to matching on the variant. Lineman subset; extended later.
#[derive(Debug, Clone)]
pub enum StepParameter {
    /// Java `StepParameterKey.KEYWORD` -- the Getting Even keyword (`Keyword.getName()`).
    /// Carried as the name because `StepParameter` stays free of model enums elsewhere.
    Keyword(String),
    MoveStack(Vec<ffb_model::types::FieldCoordinate>),
    MoveStart(ffb_model::types::FieldCoordinate),
    /// Java `COORDINATE_FROM`; `None` is Java's published `null` (a declined follow-up, a
    /// failed GFI/Jump, a Tentacles hold), which consumers store as-is.
    CoordinateFrom(Option<ffb_model::types::FieldCoordinate>),
    CoordinateTo(ffb_model::types::FieldCoordinate),
    BlockDefenderId(String),
    FoulDefenderId(String),
    NrOfDice(i32),
    DiceIndex(usize),
    TargetCoordinate(ffb_model::types::FieldCoordinate),
    EndTurn(bool),
    EndPlayerAction(bool),
    GotoLabel(String),
    GotoLabelOnEnd(String),
    GotoLabelOnFailure(String),
    GotoLabelOnSuccess(String),
    UsingChainsaw(bool),
    /// The rolled kickoff event (StepKickoffResultRoll → StepApplyKickoffResult).
    KickoffResult(ffb_model::enums::KickoffResult),
    /// Whether a touchback must fire (StepKickoffScatterRoll → StepApplyKickoffResult → StepCatchScatterThrowIn → StepTouchback).
    Touchback(bool),
    // ── TTM parameters ──────────────────────────────────────────────────────────
    /// The ID of the thrown/kicked player (TTM sequence).
    ThrownPlayerId(Option<String>),
    /// The PlayerState of the thrown/kicked player at throw time (TTM sequence).
    ThrownPlayerState(ffb_model::enums::PlayerState),
    /// Whether the thrown/kicked player is carrying the ball (TTM sequence).
    ThrownPlayerHasBall(bool),
    /// The landing coordinate of the thrown/kicked player (None = clear it) (TTM sequence).
    ThrownPlayerCoordinate(Option<ffb_model::types::FieldCoordinate>),
    /// Whether the throw produces scatter rather than a straight path (TTM).
    ThrowScatter(bool),
    /// Whether the player being scattered was originally kicked (TTM sequence).
    IsKickedPlayer(bool),
    /// Upstream `StepParameterKey.IS_CARRIED_PLAYER` (after 3.2.0, §U1.5 ILL_CARRY_YOU): the
    /// scattered player is an I'll Carry You partner (no Lethal Flight SPP, CarriedPlayerScatter).
    IsCarriedPlayer(bool),
    /// Whether the thrown player should be dropped on landing (TTM RightStuff).
    DropThrownPlayer(bool),
    /// Result of a pass/throw roll (TTM, pass sequence).
    PassResultParam(ffb_model::enums::PassOutcome),
    /// Old defender state before the throw (StepInitThrowTeamMate → downstream).
    OldDefenderState(ffb_model::enums::PlayerState),
    /// Whether the thrown player should crash-land (BB2020 TTM sequence).
    CrashLanding(bool),
    /// Scatter/throw-in mode: "scatterBall" etc. (string form until enum is ported).
    CatchScatterThrowInMode(ffb_model::model::catch_scatter_throw_in_mode::CatchScatterThrowInMode),
    /// Java `publishParameter(CATCH_SCATTER_THROW_IN_MODE, null)` — the typed variant above cannot
    /// carry null, so a step that clears the mode (StepPlaceBall after Safe Pair of Hands) sends
    /// this and StepCatchScatterThrowIn resets its mode to None.
    CatchScatterThrowInModeCleared,
    /// The ID of the kicked player (KTM sequence alias for ThrownPlayerId).
    KickedPlayerId(Option<String>),
    /// PlayerState of the kicked player at kick time.
    KickedPlayerState(ffb_model::enums::PlayerState),
    /// Field coordinate of the kicked player (None = clear it) (KTM sequence).
    KickedPlayerCoordinate(Option<ffb_model::types::FieldCoordinate>),
    /// Whether the kicked player is carrying the ball (KTM sequence).
    KickedPlayerHasBall(bool),
    // ── foul parameters ──────────────────────────────────────────────────────
    FoulerHasBall(bool),
    ArgueTheCallSuccessful(bool),
    CheckForgo(bool),
    /// Java: `StepParameterKey.OFFICIOUS_REF` — set by the Officious Ref kickoff event
    /// when it pushes `StepEjectPlayer` directly (bypassing the normal foul sequence),
    /// so the SneakyGit step-modifier hook knows to use the "was banned by the officious
    /// ref" send-to-box reason instead of the foul-ban one.
    OfficiousRef(bool),
    // ── inducement parameters ────────────────────────────────────────────────
    InducementPhase(ffb_model::enums::InducementPhase),
    EndInducementPhase(bool),
    InducementGoldHome(i32),
    InducementGoldAway(i32),
    // ── scoring / end parameters ─────────────────────────────────────────────
    Touchdowns(i32),
    TeamId(String),
    HomeTeam(bool),
    TvHome(i32),
    TvAway(i32),
    // ── block parameters ─────────────────────────────────────────────────────
    BlockResult(ffb_model::enums::BlockResult),
    BlockRoll(Vec<i32>),
    /// Java: `StepParameterKey.BLOCK_TARGETS` carries `List<BlockTarget>` - each target has its
    /// own `BlockKind`. Modelling this as `Vec<String>` silently discarded the kind, which is
    /// what BB2020's multiple-block STAB group is grouped by (see docs/DEAD_STEP_INVENTORY.md).
    BlockTargets(Vec<ffb_model::model::block_target::BlockTarget>),
    NumDice(i32),
    AskForBlockKind(bool),
    FollowupChoice(bool),
    StartingPushbackSquare(Option<ffb_model::types::PushbackSquare>),
    DefenderPosition(ffb_model::types::FieldCoordinate),
    DefenderPushed(bool),
    AttackerAlreadyDown(bool),
    AttackerPoisoned(bool),
    DefenderPoisoned(bool),
    PublishDefender(bool),
    ResetForFailedBlock(bool),
    PushedOnBall(bool),
    PushSelect(bool),
    MultiBlockDefenderId(Option<String>),
    // ── injury / apothecary parameters ───────────────────────────────────────
    InjuryResult(Box<crate::injury::InjuryResult>),
    InjuryTypeName(String),
    ApothecaryMode(ffb_model::enums::ApothecaryMode),
    ActingTeam(bool),
    OldPlayerState(ffb_model::enums::PlayerState),
    DroppedBallCarrier(Option<String>),
    DropPlayerContext(Box<crate::drop_player_context::DropPlayerContext>),
    // ── multiblock parameters ─────────────────────────────────────────────────
    PlayerIdToRemove(String),
    PlayerIdDauntlessSuccess(String),
    DoubleTargetStrengthForPlayer(String),
    DoubleTargetStrength(bool),
    UsingStab(bool),
    PlayerOnBallId(String),
    /// Java: BLOCK_ROLL_ID — identifies which BlockRoll entry this evaluation sequence belongs to.
    BlockRollId(i32),
    /// Java: SUPPRESS_EXTRA_EFFECT_HANDLING — suppresses extra effect processing in StepBlockChoice.
    SuppressExtraEffectHandling(bool),
    /// Java: SHOW_NAME_IN_REPORT — show defender name in block report.
    ShowNameInReport(bool),
    // ── movement parameters ───────────────────────────────────────────────────
    AllowMoveAfterPass(bool),
    AllowSecondBlockAction(bool),
    BallAndChainGfi(bool),
    BallAndChainRrSetting(Option<String>),
    DodgeRoll(i32),
    DontDropFumble(bool),
    AttemptPickUp(bool),
    PickUpOptional(bool),
    Jumped(bool),
    KickingPlayerCoordinate(ffb_model::types::FieldCoordinate),
    RevertEndTurn(bool),
    // ── pass parameters ───────────────────────────────────────────────────────
    PassAccurate(bool),
    PassDeviates(bool),
    PassFumble(bool),
    PassingDistance(ffb_model::enums::PassingDistance),
    CatcherId(Option<String>),
    InterceptorId(Option<String>),
    HailMaryPassFlag(bool),
    // ── kickoff parameters ────────────────────────────────────────────────────
    KickoffBounds(ffb_model::types::FieldCoordinateBounds),
    KickoffStartCoordinate(ffb_model::types::FieldCoordinate),
    HandleReceivingTeam(bool),
    // ── gaze parameters ───────────────────────────────────────────────────────
    GazeVictimId(Option<String>),
    // ── skill / re-roll parameters ────────────────────────────────────────────
    ReRollUsed(bool),
    UsingBreakTackle(bool),
    /// Upstream `StepParameterKey.SELECTED_DODGE_MODIFIER_SKILLS` (after 3.2.0, §U1.5
    /// OPTIONAL_DODGE_MODIFIERS): the optional dodge modifier skills chosen in StepMoveDodge.
    SelectedDodgeModifierSkills(Vec<ffb_model::enums::SkillId>),
    /// Upstream `StepParameterKey.MODIFIER_CHOICE_OFFERED` (after 3.2.0, §U1.5
    /// OPTIONAL_DODGE_MODIFIERS): StepMoveDodge already offered its modifier choice for this die.
    ModifierChoiceOffered(bool),
    UsingBreatheFire(bool),
    UsingBullseye(bool),
    UsingChomp(bool),
    UsingDivingTackle(bool),
    UsingModifyingSkill(bool),
    UsingPilingOn(bool),
    UsingSwoop(bool),
    UsingVomit(bool),
    SuccessfulDauntless(bool),
    SuccessfulPro(bool),
    // ── card / inducement parameters ─────────────────────────────────────────
    /// Java: `StepParameterKey.CARD` — carries the full `Card` object (not just its name),
    /// matching Java's `fCard: Card` field on `StepPlayCard`.
    CardId(Option<ffb_model::inducement::card::Card>),
    BombExploded(bool),
    BombOutOfBounds(bool),
    // ── misc parameters ───────────────────────────────────────────────────────
    AdminMode(bool),
    AlternateGotoLabel(String),
    UseAlternateLabel(bool),
    ChoosingTeamId(Option<String>),
    Direction(ffb_model::enums::Direction),
    Increment(i32),
    IgnoreNullValue(bool),
    Retain(bool),
    InSelect(bool),
    PlayerEnteringSquare(String),
    PlayerWasPushed(bool),
    FeedingAllowed(bool),
    SpecialEffectKey(String),
    SteadyFootingContext(Box<crate::drop_player_context::SteadyFootingContext>),
    BloodLustAction(Option<ffb_model::enums::PlayerAction>),
    /// Java: RESET_PLAYER_ACTION — when set, StepResetToMove clears the stack and pushes
    /// a Move sequence with the given action. The parameter is consumed by the step.
    ResetPlayerAction(ffb_model::enums::PlayerAction),
    GotoLabelOnBlitz(String),
    GotoLabelOnDodge(String),
    GotoLabelOnFallDown(String),
    GotoLabelOnHailMaryPass(String),
    GotoLabelOnHandOver(String),
    GotoLabelOnJuggernaut(String),
    GotoLabelOnMissedPass(String),
    GotoLabelOnPushback(String),
    GotoLabelOnSavedFumble(String),
    TargetPlayerId(Option<String>),
    PlayerId(String),
    ThrowInCoordinate(ffb_model::types::FieldCoordinate),
    PrayerRoll(i32),
    PrayersBoughtHome(i32),
    PrayersBoughtAway(i32),
    UpdatePersistence(bool),
    ParametersToConsume(Vec<std::mem::Discriminant<StepParameter>>),
    DispatchPlayerAction(Option<ffb_model::enums::PlayerAction>),
    RollForEffect(bool),
    KtmModifier(ffb_model::model::kick_team_mate_range::KickTeamMateRange),
    BallKnockedLoose(bool),
    IgnoreActedFlag(bool),
    /// PassState.deflectionSuccessful — threaded to StepCloudBurster (Java `StepHook.HookPoint.PASS_INTERCEPT`).
    DeflectionSuccessful(bool),
    /// Java: `PassState.interceptionSuccessful` (BB2020) — set true only for a successful
    /// *easy* interception (`Yoink`-style skill); a normal successful interception only
    /// sets `DeflectionSuccessful` and still requires a catch roll. Published by
    /// `bb2020::pass::StepIntercept`, consumed by `bb2020::pass::StepResolvePass`.
    InterceptionSuccessful(bool),
    /// Resume state for the pass-block mini-turn (Java `StepPassBlock`'s instance fields
    /// `fOldTurnMode`/`fOldPlayerStates`/`currentMove`/`isGoingForIt`). Java keeps the SAME
    /// step instance on the stack via `pushCurrentStepOnStack()`; the Rust stack re-creates
    /// steps from `SequenceStep` descriptors, so the state travels as a construction param
    /// on the re-pushed PASS_BLOCK descriptor instead.
    PassBlockResume(PassBlockResumeState),
    // ── §U1.5 groups 6-12: upstream step parameter keys after 3.2.0 ──
    /// upstream b7649000c `StepParameterKey.SKIP` (Boolean): bb2025 StepInitBomb tells
    /// StepRecheckExplodeSkill to re-ask Kaboom! after a bounce onto a player.
    Skip(bool),
    // ── §U1.5 group C (u15kc) ──
    /// upstream 5e31bd67d `StepParameterKey.BALL_OUT_OF_BOUNDS` (Boolean): bb2025
    /// StepCatchScatterThrowIn, a scatter left the field (throw-in); bb2025 StepEndPunt ends the turn.
    BallOutOfBounds(bool),
    // ── §U1.5 u15kd ──
    /// upstream 3251a6f1f `StepParameterKey.TRICKSTER_TRIGGER` (TricksterTrigger): bb2025
    /// StepTrickster's init parameter, what the Trickster player is targeted by.
    TricksterTrigger(crate::step::bb2025::block::trickster_trigger::TricksterTrigger),
    // … grow per 20_steps entries as steps are ported.
}

/// Saved state carried across the pass-block mini-turn (see `StepParameter::PassBlockResume`).
#[derive(Debug, Clone)]
pub struct PassBlockResumeState {
    /// Java: `fOldTurnMode` — turn mode before entering PASS_BLOCK.
    pub old_turn_mode: ffb_model::enums::TurnMode,
    /// Java: `fOldPlayerStates` — pre-pass-block states of the pass-blocking team's
    /// on-pitch players (player id → saved state).
    pub old_player_states: Vec<(String, ffb_model::enums::PlayerState)>,
    /// Java: `currentMove` — thrower's saved actingPlayer.currentMove (-1 = not set).
    pub current_move: i32,
    /// Java: `isGoingForIt` — thrower's saved actingPlayer.isGoingForIt.
    pub going_for_it: bool,
    /// Java: `fEndTurn` / `fEndPlayerAction` survive `pushCurrentStepOnStack()` (same instance).
    /// The mixed step resets both before every push, so carrying them is a no-op there; bb2016's
    /// leaves `fEndPlayerAction` set on its "not acted yet" re-select push.
    pub end_turn: bool,
    pub end_player_action: bool,
}

/// A published parameter carries the consume flag used while walking the stack top→bottom.
pub struct Published {
    pub param: StepParameter,
    pub consumed: bool,
}

// ── Step trait (individual-file step pattern) ────────────────────────────────

/// Outcome returned by individual step implementations.
/// Mirrors `StepOutcome` in engine.rs but is self-contained for step unit tests.
#[derive(Debug)]
pub struct StepOutcome {
    pub action: StepAction,
    pub goto_label: Option<String>,
    pub published: Vec<StepParameter>,
    /// Sub-sequences to push onto the stack (authored order; driver reverses on push).
    pub pushes: Vec<Vec<SequenceStep>>,
    /// Events accumulated this step (mirrors Java's ReportList).
    pub events: Vec<ffb_model::events::GameEvent>,
    /// Prompt to display to the agent (set when action == Continue).
    pub prompt: Option<ffb_model::prompts::AgentPrompt>,
    /// When true, the driver must clear the entire step stack before processing
    /// `pushes`. Mirrors Java `GameState.getStepStack().clear()` called from within
    /// a step (e.g. `StepResetToMove`, `StepSelectGazeTarget`).
    pub clear_stack: bool,
    /// When true, the driver re-pushes the CURRENT step instance (state intact) onto the
    /// stack BELOW the sequences in `pushes`. Mirrors Java `pushCurrentStepOnStack()`
    /// followed by pushing a sub-sequence — the step re-runs after the sequence finishes.
    /// Only meaningful with `StepAction::NextStep`.
    pub push_self: bool,
    /// Java `GameState.cleanupStepStack(label)`, applied by the driver before `pushes` (after
    /// `clear_stack`): pop steps until one with this label is on top; if none has it, the stack
    /// is left as it was.
    pub cleanup_to_label: Option<String>,
    /// Pushes and publishes that must reach the stack in the order the Java step made them, after
    /// `pushes` and `published` (Java pushes and publishes act on the stack at once; a step that
    /// publishes between two pushes, e.g. upstream StepPlaceCarriedPlayer.scatterCarriedPlayer,
    /// needs the order kept). Applied by the driver in order.
    pub ordered: Vec<OrderedEffect>,
}

/// One entry of [`StepOutcome::ordered`].
#[derive(Debug)]
pub enum OrderedEffect {
    Push(Vec<SequenceStep>),
    Publish(StepParameter),
}

impl StepOutcome {
    /// An ordered `pushSequence` (see [`StepOutcome::ordered`]).
    pub fn then_push(mut self, seq: Vec<SequenceStep>) -> Self {
        self.ordered.push(OrderedEffect::Push(seq));
        self
    }
    /// An ordered `publishParameter` (see [`StepOutcome::ordered`]).
    pub fn then_publish(mut self, p: StepParameter) -> Self {
        self.ordered.push(OrderedEffect::Publish(p));
        self
    }
    pub fn next() -> Self {
        StepOutcome { action: StepAction::NextStep, goto_label: None, published: Vec::new(), pushes: Vec::new(), events: Vec::new(), prompt: None, clear_stack: false, push_self: false, cleanup_to_label: None, ordered: Vec::new() }
    }
    pub fn cont() -> Self {
        StepOutcome { action: StepAction::Continue, goto_label: None, published: Vec::new(), pushes: Vec::new(), events: Vec::new(), prompt: None, clear_stack: false, push_self: false, cleanup_to_label: None, ordered: Vec::new() }
    }
    /// Java `getResult().setNextAction(StepAction.NEXT_STEP_AND_REPEAT)`: advance to the next
    /// step in the sequence AND re-deliver the command that produced this outcome to it
    /// (Java's `StepCommandStatus.SKIP_STEP` leaves the received command unconsumed).
    pub fn next_and_repeat() -> Self {
        StepOutcome { action: StepAction::NextStepAndRepeat, goto_label: None, published: Vec::new(), pushes: Vec::new(), events: Vec::new(), prompt: None, clear_stack: false, push_self: false, cleanup_to_label: None, ordered: Vec::new() }
    }
    pub fn goto(label: &str) -> Self {
        StepOutcome { action: StepAction::GotoLabel, goto_label: Some(label.to_owned()), published: Vec::new(), pushes: Vec::new(), events: Vec::new(), prompt: None, clear_stack: false, push_self: false, cleanup_to_label: None, ordered: Vec::new() }
    }
    pub fn repeat() -> Self {
        StepOutcome { action: StepAction::Repeat, goto_label: None, published: Vec::new(), pushes: Vec::new(), events: Vec::new(), prompt: None, clear_stack: false, push_self: false, cleanup_to_label: None, ordered: Vec::new() }
    }
    /// Mark this outcome to clear the entire step stack before pushing sub-sequences.
    /// Java: `getGameState().getStepStack().clear()`.
    /// Java `getGameState().cleanupStepStack(label)`.
    pub fn with_cleanup_step_stack(mut self, label: &str) -> Self {
        self.cleanup_to_label = Some(label.to_owned());
        self
    }

    pub fn with_clear_stack(mut self) -> Self {
        self.clear_stack = true;
        self
    }
    /// Java `pushCurrentStepOnStack()`: re-push the current step INSTANCE below the
    /// sequences added via `push_seq`, so it resumes (fields intact) after they finish.
    pub fn push_self(mut self) -> Self {
        self.push_self = true;
        self
    }
    pub fn publish(mut self, p: StepParameter) -> Self {
        self.published.push(p);
        self
    }
    pub fn push_seq(mut self, seq: Vec<SequenceStep>) -> Self {
        self.pushes.push(seq);
        self
    }
    pub fn with_event(mut self, e: ffb_model::events::GameEvent) -> Self {
        self.events.push(e);
        self
    }
    pub fn with_events(mut self, evs: Vec<ffb_model::events::GameEvent>) -> Self {
        self.events.extend(evs);
        self
    }
    pub fn with_prompt(mut self, p: ffb_model::prompts::AgentPrompt) -> Self {
        self.prompt = Some(p);
        self
    }
}

/// Trait for individual step implementations (BB2016/BB2020 per-file pattern).
/// Steps receive `&mut Game` and `&mut GameRng` only — the driver owns the stack.
pub trait Step: Send {
    fn id(&self) -> StepId;
    /// The concrete step type with its module path (Java: `step.getClass().getName()`), e.g.
    /// `ffb_engine::step::bb2016::move_::step_move::StepMove`. It tells which edition's class the
    /// driver built; `make_step_for_matches_the_java_dispatch_table` compares it with Java's.
    fn type_name(&self) -> &'static str { std::any::type_name::<Self>() }
    fn start(&mut self, game: &mut ffb_model::model::game::Game, rng: &mut ffb_model::util::rng::GameRng) -> StepOutcome;
    fn handle_command(&mut self, action: &crate::action::Action, game: &mut ffb_model::model::game::Game, rng: &mut ffb_model::util::rng::GameRng) -> StepOutcome;
    fn set_parameter(&mut self, _param: &StepParameter) -> bool { false }
    /// Java: `IStep.init(StepParameterSet)` -- the parameters a sequence generator attaches to the
    /// step. Most Java steps' `init` loops the set through `setParameter`, which is the default
    /// here (Rust's historic behaviour); a step whose Java `init` reads a key that its `setParameter` does NOT
    /// accept overrides this, so a later PUBLISHED value of that key cannot overwrite it.
    fn init_parameter(&mut self, param: &StepParameter) -> bool { self.set_parameter(param) }
    /// Java: `AbstractStep.consume(parameter)` — a `setParameter` implementation that calls
    /// `consume()` stops `StepStack.publishStepParameter`'s delivery loop at this step; every
    /// step ABOVE it still receives the parameter, everything below does not. Most steps set
    /// their field without consuming (the parameter keeps propagating); a specific set of
    /// End*/Roll steps consume specific keys. Implementations must mirror exactly the keys
    /// their Java counterpart's setParameter consumes.
    fn consumes_parameter(&self, _param: &StepParameter) -> bool { false }
    /// The part of a Java `setParameter` that writes game state (Rust's `set_parameter` has no
    /// game), e.g. bb2025 StepPass's CATCHER_ID into the PassState (:121-123, R5.4d2). Called by
    /// the driver right after `set_parameter` for every step a parameter reaches.
    fn set_parameter_in_game(&mut self, _param: &StepParameter, _game: &mut ffb_model::model::game::Game) {}
    /// The INJURY_RESULT this step holds, for steps whose Java twin mutates the shared object
    /// another stack step also holds (see `DriverStepStack::sync_injury_result`).
    fn shared_injury_result_mut(&mut self) -> Option<&mut crate::injury::InjuryResult> { None }
    /// Every INJURY_RESULT this step holds by Java reference: the single one above by default; a
    /// step keeping a list (the multi-block StepApothecaryMultiple's `injuryResults`) returns
    /// each entry, so `DriverStepStack::sync_injury_result` reaches the list too.
    fn held_injury_results_mut(&mut self) -> Vec<&mut crate::injury::InjuryResult> {
        self.shared_injury_result_mut().into_iter().collect()
    }
    /// Java: the subclass part of `toJsonValue()` -- every key the step class adds after
    /// `super.toJsonValue()` (FINISH_BACKLOG R5.4). `DriverStepEntry::to_json_value` writes
    /// AbstractStep's own `stepId` / `label` / `stepResult` first. A step that has not been
    /// ported yet adds nothing. `rules` is the game's edition: Java writes a skill under the
    /// edition's name.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, _obj: &mut serde_json::Map<String, serde_json::Value>) {}
    /// Java `AbstractStep(GameState, StepAction defaultStepResult)`: the step result a step has
    /// before it runs (R5.4: `stepResult.nextAction` of a waiting step). CONTINUE for all but the
    /// classes constructed with `super(gameState, StepAction.NEXT_STEP)`.
    fn default_next_action(&self) -> &'static str { "continue" }
    /// Java: the subclass part of `initFrom(source, json)` -- each key `json_fields` writes read
    /// back into the step's fields (FINISH_BACKLOG R5.4c; `step_json::JsonIn` reads the values).
    /// `DriverStepEntry::from_json` has already read AbstractStep's own keys. A step that has not
    /// been ported yet reads nothing.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, _obj: &serde_json::Map<String, serde_json::Value>) {}
    /// R5.4e: fields the Java step holds but its `toJsonValue` does not write (a Java resume
    /// would lose them too). Never part of the Java-format JSON: `DriverGameState::
    /// reload_from_json` hands them from the live step to its reloaded twin, as it keeps the dice
    /// roller, so the resume check shows only what Rust's JSON loses that Java's keeps.
    fn unsaved_json(&self, _obj: &mut serde_json::Map<String, serde_json::Value>) {}
    /// R5.4e: the inverse of `unsaved_json`.
    fn init_unsaved_json(&mut self, _obj: &serde_json::Map<String, serde_json::Value>) {}
}

/// Test helper: create a minimal team for unit tests.
#[cfg(test)]
pub fn test_team(side: &str, dedicated_fans: i32) -> ffb_model::model::team::Team {
    ffb_model::model::team::Team {
        id: side.into(),
        name: side.into(),
        race: "human".into(),
        roster_id: "human".into(),
        coach: "coach".into(),
        rerolls: 0,
        apothecaries: 0,
        bribes: 0,
        master_chefs: 0,
        prayers_to_nuffle: 0,
        bloodweiser_kegs: 0,
        riotous_rookies: 0,
        cheerleaders: 0,
        assistant_coaches: 0,
        fan_factor: 0,
        dedicated_fans,
        team_value: 0,
        treasury: 0,
        special_rules: Vec::new(),
        players: Vec::new(),
        vampire_lord: false, roster: None, base_icon_path: None, logo_url: None,
        necromancer: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn step_action_flags_match_java_table() {
        assert!(StepAction::NextStep.trigger_next_step() && !StepAction::NextStep.forward_command());
        assert!(StepAction::GotoLabel.trigger_goto() && StepAction::GotoLabel.trigger_next_step());
        assert!(StepAction::Repeat.trigger_repeat() && !StepAction::Repeat.trigger_next_step());
        assert!(StepAction::NextStepAndRepeat.forward_command());
        assert!(StepAction::GotoLabelAndRepeat.forward_command() && StepAction::GotoLabelAndRepeat.trigger_goto());
        assert!(!StepAction::Continue.trigger_next_step() && !StepAction::Continue.trigger_repeat());
    }

    #[test]
    fn step_outcome_next_has_next_step_action() {
        let out = StepOutcome::next();
        assert!(matches!(out.action, StepAction::NextStep));
        assert!(out.published.is_empty());
    }

    #[test]
    fn step_outcome_cont_has_continue_action() {
        assert!(matches!(StepOutcome::cont().action, StepAction::Continue));
    }

    #[test]
    fn step_outcome_goto_stores_label() {
        let out = StepOutcome::goto("MY_LABEL");
        assert!(matches!(out.action, StepAction::GotoLabel));
        assert_eq!(out.goto_label.as_deref(), Some("MY_LABEL"));
    }

    #[test]
    fn step_outcome_publish_accumulates_params() {
        let out = StepOutcome::next()
            .publish(StepParameter::EndTurn(true))
            .publish(StepParameter::EndTurn(false));
        assert_eq!(out.published.len(), 2);
    }

    #[test]
    fn sequence_step_new_has_no_label_or_params() {
        let s = SequenceStep::new(StepId::Apothecary);
        assert_eq!(s.step_id, StepId::Apothecary);
        assert!(s.label.is_none());
        assert!(s.params.is_empty());
    }
}

// ── CatchScatterThrowInMode re-export ─────────────────────────────────────────
/// Re-exported from `ffb_model` for use by step implementations without an extra import.
pub use ffb_model::model::catch_scatter_throw_in_mode::CatchScatterThrowInMode;

// ── SequenceStep — one entry in a generator's step list ──────────────────────
/// One step entry in a generator's sequence (mirrors Java `IStep` container in `Sequence`).
/// Holds the step type id, an optional goto-label, and parameters to set on start.
#[derive(Debug, Clone)]
pub struct SequenceStep {
    pub step_id: StepId,
    pub label: Option<String>,
    pub params: Vec<StepParameter>,
    /// On the FIRST step of a generator's sequence: the DEBUG line Java's `pushSequence` writes
    /// ("push blockSequence onto stack"; `Sequence::build_logged`). The driver logs it when it
    /// pushes the sequence (R5.5b5d); diagnostics only.
    pub push_log: Option<String>,
}

impl SequenceStep {
    /// Create a step entry with no label and no parameters.
    pub fn new(step_id: StepId) -> Self {
        Self { step_id, label: None, params: Vec::new(), push_log: None }
    }
    /// Create a step entry with parameters but no label.
    pub fn with_params(step_id: StepId, params: Vec<StepParameter>) -> Self {
        Self { step_id, label: None, params, push_log: None }
    }
    /// Create a step entry with a label (goto-target) and parameters.
    pub fn labelled(step_id: StepId, label: impl Into<String>, params: Vec<StepParameter>) -> Self {
        Self { step_id, label: Some(label.into()), params, push_log: None }
    }
}

// ── DeferredCommand / DeferredCommandId ──────────────────────────────────────
/// Mirrors Java `com.fumbbl.ffb.server.step.IStep.DeferredCommand`.
/// Commands queued on a step to be executed when the step is revisited.
pub trait DeferredCommand: Send + Sync {
    fn id(&self) -> DeferredCommandId;
    /// `rng` is threaded so a command can roll dice (e.g. a Ball & Chain player dropped via
    /// `DropPlayerCommand` must roll its `InjuryTypeBallAndChain` — the Java `dropPlayer` does).
    fn execute(&self, game: &mut ffb_model::model::game::Game, rng: &mut ffb_model::util::rng::GameRng) -> Vec<StepParameter>;
}

/// Identifier for a DeferredCommand (mirrors Java `DeferredCommandId` enum).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DeferredCommandId {
    AnimalSavageryCancelAction,
    AnimalSavageryControl,
    DropPlayer,
    DropPlayerFromBomb,
    HitPlayerTurnOver,
    HitPlayer,
    RightStuff,
    StandUp,
}
