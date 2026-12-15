/// 1:1 translation of `com.fumbbl.ffb.server.util.UtilServerReRoll` (selected methods).
///
/// The Java version delegates most logic to `RollMechanic.askForReRollIfAvailable` /
/// `RollMechanic.useReRoll`. The Rust translation provides the minimal set needed to
/// complete the BB2025 step re-roll branches without the full mechanic factory hierarchy.
///
/// **Re-roll availability check** (Java `askForReRollIfAvailable`):
/// Returns `true` if a re-roll prompt was issued (step should return `StepOutcome::cont()`
/// to wait for the agent's `Action::UseReRoll` response).
///
/// **Re-roll consumption** (Java `useReRoll`):
/// Returns `true` on success (re-roll token consumed or skill marked used).
use ffb_model::enums::ReRollSource;
use ffb_model::model::game::Game;
use ffb_model::prompts::AgentPrompt;
use ffb_model::util::rng::GameRng;

/// Java: `UtilServerReRoll.askForReRollIfAvailable(gameState, actingPlayer, reRolledAction,
///         minimumRoll, fumble)`.
///
/// Returns `Some(prompt)` when a re-roll is available and the agent should be prompted.
/// Returns `None` when no re-roll is available.
///
/// Re-roll sources checked (in priority order, mirrors BB2025 RollMechanic):
///   1. Skill re-roll (e.g. Dodge, Sure Feet, Sprint) — single-use
///   2. Team Re-Roll token (TRR) — if not already used this half-turn
///
/// The returned `AgentPrompt` is a `ReRollOffer` that the step embeds in its
/// `StepOutcome::cont()`.  The agent then replies with `Action::UseReRoll { use_reroll }`.
/// Java `UtilServerReRoll.askForReRollIfAvailable(gameState, player, ...)` takes the PLAYER who
/// made the roll and reaches `RollMechanic.isTeamReRollAvailable`, whose first condition is
/// `actingTeam.hasPlayer(pPlayer)` — **a team re-roll is only ever offered for a roll made by the
/// team whose turn it is.**
///
/// Rust took no player and therefore skipped that condition. Most callers roll for the acting
/// player, where it is trivially satisfied, so this delegates to the acting player and is a no-op
/// for them. The exceptions are the rolls made by someone on the OTHER team — a catch by the
/// opponent after a scattered ball is the common one — and those must pass the real player through
/// [`ask_for_reroll_if_available_for`].
pub fn ask_for_reroll_if_available(
    game: &mut Game,
    rerolled_action: &str,
    minimum_roll: i32,
    fumble: bool,
) -> Option<AgentPrompt> {
    // Java `UtilServerReRoll.askForReRollIfAvailable(GameState, ActingPlayer, …)`:
    //   ReRollSource reRollSource = UtilCards.getUnusedRerollSource(actingPlayer, reRolledAction, …);
    //   Skill reRollSkill = reRollSource != null ? reRollSource.getSkill(game) : null;
    //   return askForReRollIfAvailable(gameState, actingPlayer.getPlayer(), …, reRollSkill);
    // The action-keyed skill lookup belongs to THIS overload only — it reads the ACTING player.
    // (UtilCards.getUnusedRerollSource has no turn-mode guard, unlike the step's
    // findSkillReRollSource.)
    let acting = game.acting_player.player_id.clone();
    let reroll_skill = crate::step::abstract_step_with_re_roll::get_unused_reroll_source_ignoring(
        game, rerolled_action, &[]);
    ask_for_reroll_if_available_inner(
        game, acting.as_deref(), rerolled_action, minimum_roll, fumble, reroll_skill)
}

/// Java: the ACTING-PLAYER overload with `ignoreSkills` (`StepJump` passes its unused Bounding
/// Leap): the action-keyed skill lookup skips those skills, so the dialog carries no `reRollSkill`
/// for them.
pub fn ask_for_reroll_if_available_ignoring(
    game: &mut Game,
    rerolled_action: &str,
    minimum_roll: i32,
    fumble: bool,
    ignore: &[ffb_model::enums::SkillId],
) -> Option<AgentPrompt> {
    let acting = game.acting_player.player_id.clone();
    let reroll_skill = crate::step::abstract_step_with_re_roll::get_unused_reroll_source_ignoring(
        game, rerolled_action, ignore);
    ask_for_reroll_if_available_inner(
        game, acting.as_deref(), rerolled_action, minimum_roll, fumble, reroll_skill)
}

/// As [`ask_for_reroll_if_available`], but for a roll made by `player_id` — which may be on the
/// NON-acting team. Mirrors Java's player argument and its `actingTeam.hasPlayer` gate.
///
/// `None` means "no particular player", which skips the membership gate; use it only where Java
/// itself has no player to pass.
pub fn ask_for_reroll_if_available_for(
    game: &mut Game,
    player_id: Option<&str>,
    rerolled_action: &str,
    minimum_roll: i32,
    fumble: bool,
) -> Option<AgentPrompt> {
    // Java's PLAYER overload does NOT look a re-roll source up by action. Only the ACTING-PLAYER
    // overload does that (`UtilCards.getUnusedRerollSource(actingPlayer, reRolledAction, …)`);
    // reaching `RollMechanic.askForReRollIfAvailable` with `reRollSkill == null` the mechanic
    // considers exactly one skill term, `getUnusedSkillWithProperty(player,
    // canRerollSingleDieOncePerPeriod)` — see `ask_for_reroll_if_available_inner`.
    ask_for_reroll_if_available_inner(game, player_id, rerolled_action, minimum_roll, fumble, None)
}

/// Java: `RollMechanic.askForReRollIfAvailable(GameState, Player, ReRolledAction, int, boolean,
///        Skill modificationSkill, Skill reRollSkill, …)` — the single method both public
/// overloads funnel into. `reroll_skill` is the caller-supplied source: `Some` only from the
/// ACTING-PLAYER overload, which resolves it from the acting player's skills by action.
///
/// Java `if (dialogShown) UtilServerDialog.showDialog(gameState, new
/// DialogReRollPropertiesParameter(...), !actingTeam.hasPlayer(player))` -- shown here (bb2025)
/// whenever the offer is raised; see [`show_re_roll_properties_dialog`].
fn ask_for_reroll_if_available_inner(
    game: &mut Game,
    player_id: Option<&str>,
    rerolled_action: &str,
    minimum_roll: i32,
    fumble: bool,
    reroll_skill: Option<ReRollSource>,
) -> Option<AgentPrompt> {
    ask_for_reroll_if_available_with_messages(
        game, player_id, rerolled_action, minimum_roll, fumble, reroll_skill, Vec::new())
}

/// Java bb2025 `UtilServerReRoll.askForReRollIfAvailable(GameState, Player, ReRolledAction, int,
/// boolean, Skill modificationSkill, Skill reRollSkill, MenuProperty, String defaultValueKey,
/// List<String> messages)` -- the overload that carries the dialog's `messages`
/// (`DialogReRollPropertiesParameter`, `if (messages != null) this.messages.addAll(messages)`).
/// `reroll_skill` is the caller's explicit re-roll skill (Java's `reRollSkill` argument).
pub fn ask_for_reroll_if_available_with_messages(
    game: &mut Game,
    player_id: Option<&str>,
    rerolled_action: &str,
    minimum_roll: i32,
    fumble: bool,
    reroll_skill: Option<ReRollSource>,
    messages: Vec<Option<String>>,
) -> Option<AgentPrompt> {
    // Java `if (messages != null)`: the callers of this overload pass a list (bb2020
    // DialogReRollParameter writes `messageArray` only for a non-null list); the plain overloads
    // reach here with an empty Vec for Java's null.
    let messages = if messages.is_empty() { None } else { Some(messages) };
    ask_for_reroll_if_available_full(
        game, player_id, rerolled_action, minimum_roll, fumble, reroll_skill, None, None, messages)
}

/// Java `UtilServerReRoll.askForReRollIfAvailable(GameState, Player, ReRolledAction, int, boolean,
/// Skill modificationSkill, Skill reRollSkill, CommonProperty menuProperty, String defaultValueKey,
/// List<String> messages)` (UtilServerReRoll.java:69-78) -> `RollMechanic.askForReRollIfAvailable`:
/// every argument reaches the dialog (bb2025 DialogReRollPropertiesParameter, RollMechanic.java:287;
/// bb2016/bb2020 DialogReRollParameter, bb2020 RollMechanic.java:262-264). `menu_property` is the
/// CommonProperty key, `messages` None is Java's null list.
#[allow(clippy::too_many_arguments)]
pub fn ask_for_reroll_if_available_full(
    game: &mut Game,
    player_id: Option<&str>,
    rerolled_action: &str,
    minimum_roll: i32,
    fumble: bool,
    reroll_skill: Option<ReRollSource>,
    menu_property: Option<&str>,
    default_value_key: Option<&str>,
    messages: Option<Vec<Option<String>>>,
) -> Option<AgentPrompt> {
    ask_core(game, player_id, rerolled_action, minimum_roll, fumble, reroll_skill, None,
        menu_property, default_value_key, messages)
}

/// Java `UtilServerReRoll.askForReRollIfAvailable(gameState, actingPlayer, reRolledAction,
/// minimumRoll, fumble, modifyingSkill, ignoreSkills)` (UtilServerReRoll.java:43-53): the
/// ACTING-PLAYER overload with a `modificationSkill` (bb2020 StepGoForIt :261-262 passes the
/// rush-modifier-ignoring skill, bb2020 StepJump / PassBehaviour theirs). The skill reaches the
/// dialog and, in bb2016 / bb2020, makes it shown on its own (`dialogShown = ... ||
/// modificationSkill != null`, bb2020 RollMechanic.java:256-257).
pub fn ask_for_reroll_if_available_modifying(
    game: &mut Game,
    rerolled_action: &str,
    minimum_roll: i32,
    fumble: bool,
    modification_skill: Option<ffb_model::enums::SkillId>,
    ignore: &[ffb_model::enums::SkillId],
) -> Option<AgentPrompt> {
    let acting = game.acting_player.player_id.clone();
    let reroll_skill = crate::step::abstract_step_with_re_roll::get_unused_reroll_source_ignoring(
        game, rerolled_action, ignore);
    ask_core(game, acting.as_deref(), rerolled_action, minimum_roll, fumble, reroll_skill,
        modification_skill, None, None, None)
}

/// §U1.5 RE_ROLL_SKILL_ALWAYS_RESOLVED (n195 89c9e67de 08-08, n216 d82393300 08-31, n217
/// d56f686bf 09-02; end state shipped at 0909): every player overload of
/// `UtilServerReRoll.askForReRollIfAvailable` goes through `ReRollService` (0909
/// UtilServerReRoll.java:80-91), which resolves a null re-roll skill (0909 ReRollService.java:37-44):
/// for the acting player `UtilCards.getUnusedRerollSource(actingPlayer, action, ignoreSkills)` (the
/// request's ignore set, empty on every player overload), for anyone else
/// `UtilCards.getRerollSource(player, action)` (no used check). 3.2.0 (UtilServerReRoll.java:55-89)
/// passes null on, and only the mechanic's canRerollSingleDieOncePerPeriod term remains.
fn resolve_re_roll_skill(game: &Game, player_id: Option<&str>, rerolled_action: &str) -> Option<ReRollSource> {
    let acting = game.acting_player.player_id.as_deref();
    match player_id {
        None => crate::step::abstract_step_with_re_roll::get_unused_reroll_source_ignoring(game, rerolled_action, &[]),
        Some(pid) if Some(pid) == acting =>
            crate::step::abstract_step_with_re_roll::get_unused_reroll_source_ignoring(game, rerolled_action, &[]),
        Some(pid) => game.player(pid)
            .and_then(|p| crate::step::abstract_step_with_re_roll::find_player_reroll_source(p, game.rules, rerolled_action)),
    }
}

/// Java's PLAYER overload with a `modificationSkill` and no `reRollSkill`
/// (`askForReRollIfAvailable(gameState, player, action, min, fumble, modificationSkill, null)`,
/// bb2020 StepPass).
pub fn ask_for_reroll_if_available_for_modifying(
    game: &mut Game,
    player_id: Option<&str>,
    rerolled_action: &str,
    minimum_roll: i32,
    fumble: bool,
    modification_skill: Option<ffb_model::enums::SkillId>,
) -> Option<AgentPrompt> {
    // §U1.5 RE_ROLL_SKILL_ALWAYS_RESOLVED: 0909 UtilServerReRoll.java:56-62, this overload
    // resolves `getReRollSkill(gameState, player, action)` = `UtilCards.getRerollSource(player,
    // action)` for any player, the acting one included (no used check).
    let reroll_skill = if game.server_revision.is_on(ffb_model::model::server_revision::sw::RE_ROLL_SKILL_ALWAYS_RESOLVED) {
        player_id.and_then(|pid| game.player(pid))
            .and_then(|p| crate::step::abstract_step_with_re_roll::find_player_reroll_source(p, game.rules, rerolled_action))
    } else {
        None
    };
    ask_core(game, player_id, rerolled_action, minimum_roll, fumble, reroll_skill, modification_skill,
        None, None, None)
}

/// Java's PLAYER overload `askForReRollIfAvailable(gameState, player, action, min, fumble,
/// modificationSkill, null)` resolved like [`ask_for_reroll_if_available_for`] (bb2025
/// StepMoveDodge.java:485-486): the modification skill (Swift As The Breeze, Incorporeal) rides on
/// the dialog as its `modifyingSkill` (cert27 star chaos_ogre v wood_elf 1230558: Rust's dialog
/// dropped Jordell's Swift As The Breeze).
pub fn ask_for_reroll_if_available_for_with_modification(
    game: &mut Game,
    player_id: Option<&str>,
    rerolled_action: &str,
    minimum_roll: i32,
    fumble: bool,
    modification_skill: Option<ffb_model::enums::SkillId>,
) -> Option<AgentPrompt> {
    ask_core(game, player_id, rerolled_action, minimum_roll, fumble, None, modification_skill,
        None, None, None)
}

#[allow(clippy::too_many_arguments)]
fn ask_core(
    game: &mut Game,
    player_id: Option<&str>,
    rerolled_action: &str,
    minimum_roll: i32,
    fumble: bool,
    reroll_skill: Option<ReRollSource>,
    modification_skill: Option<ffb_model::enums::SkillId>,
    menu_property: Option<&str>,
    default_value_key: Option<&str>,
    messages: Option<Vec<Option<String>>>,
) -> Option<AgentPrompt> {
    let reroll_skill = if reroll_skill.is_none()
        && game.server_revision.is_on(ffb_model::model::server_revision::sw::RE_ROLL_SKILL_ALWAYS_RESOLVED)
    {
        resolve_re_roll_skill(game, player_id, rerolled_action)
    } else {
        reroll_skill
    };
    ask_core_resolved(game, player_id, rerolled_action, minimum_roll, fumble, reroll_skill, modification_skill,
        menu_property, default_value_key, messages)
}

/// 1121 / head `ReRollService.askForReRollIfAvailable(ReRollRequest)` for a request with an
/// ignore set (`ReRollService.java:37-44`): a null skill resolves to the acting player's unused
/// source for the action minus `ignore`, or any other player's `UtilCards.getRerollSource`; the
/// resolved skill (or none) goes to the mechanic as is.
pub fn ask_for_reroll_if_available_request(
    game: &mut Game,
    player_id: &str,
    rerolled_action: &str,
    minimum_roll: i32,
    fumble: bool,
    ignore: &[ffb_model::enums::SkillId],
) -> Option<AgentPrompt> {
    ask_for_reroll_if_available_request_with_messages(game, player_id, rerolled_action, minimum_roll, fumble, ignore, None)
}

/// [`ask_for_reroll_if_available_request`] with the request's `messages` (1121
/// `ReRollRequest.Builder.messages`, shown in the re-roll dialog's `messageArray`; bb2025
/// StepJump's rescue dialog, n258/n264).
pub fn ask_for_reroll_if_available_request_with_messages(
    game: &mut Game,
    player_id: &str,
    rerolled_action: &str,
    minimum_roll: i32,
    fumble: bool,
    ignore: &[ffb_model::enums::SkillId],
    messages: Option<Vec<String>>,
) -> Option<AgentPrompt> {
    let reroll_skill = if game.acting_player.player_id.as_deref() == Some(player_id) {
        crate::step::abstract_step_with_re_roll::get_unused_reroll_source_ignoring(game, rerolled_action, ignore)
    } else {
        game.player(player_id)
            .and_then(|p| crate::step::abstract_step_with_re_roll::find_player_reroll_source(p, game.rules, rerolled_action))
    };
    ask_core_resolved(game, Some(player_id), rerolled_action, minimum_roll, fumble, reroll_skill, None,
        None, None, messages.map(|m| m.into_iter().map(Some).collect()))
}

#[allow(clippy::too_many_arguments)]
fn ask_core_resolved(
    game: &mut Game,
    player_id: Option<&str>,
    rerolled_action: &str,
    minimum_roll: i32,
    fumble: bool,
    reroll_skill: Option<ReRollSource>,
    modification_skill: Option<ffb_model::enums::SkillId>,
    menu_property: Option<&str>,
    default_value_key: Option<&str>,
    messages: Option<Vec<Option<String>>>,
) -> Option<AgentPrompt> {
    let mut prompt = re_roll_offer(game, player_id, rerolled_action, minimum_roll, fumble, reroll_skill.clone());
    // Java `reRollSkill`: the caller-supplied (action-keyed) skill, resolved to its Skill.
    let dialog_re_roll_skill = reroll_skill.as_ref().and_then(|src| {
        player_id.and_then(|pid| game.player(pid))
            .and_then(|p| p.all_skill_ids().find(|id| format!("{:?}", id) == src.name))
    });
    if game.rules != ffb_model::enums::Rules::Bb2025 {
        // bb2016 / bb2020: Java's DialogReRollParameter (R3.2g). A Pro-only offer is a real
        // question there too; it is raised with `team_re_roll_option: false`, which every agent
        // declines draw-free as ParityRunner's `reRollSourceFor` does -- unless the coverage bias
        // takes the listed Pro.
        // Java bb2016 / bb2020 `dialogShown = teamReRollOption || proOption || singleUseReRollOption
        // || reRollSkill != null || modificationSkill != null` (bb2020 RollMechanic.java:256-257):
        // a dialog offering only Lord of Chaos's single-use re-roll is a question too, answered
        // like the Pro-only one (cert25 star: Java asked, Rust went on). So is a dialog shown only
        // for its action-keyed `reRollSkill` (bb2020 ThrowTeamMateBehaviour :96-97 with Morg 'n'
        // Thorg's The Ballista, teamReRollOption false: cert26 star ogre v chaos_chaosogre
        // 1209790) or its `modificationSkill`: Java waits for the coach, whose ParityRunner
        // answers `sendUseReRoll(action, null)` draw-free; Rust went on without a question.
        let dialog_shown = show_re_roll_dialog_full_modifying(
            game, player_id, rerolled_action, minimum_roll, fumble, dialog_re_roll_skill,
            modification_skill, menu_property, default_value_key, messages);
        if prompt.is_none() && dialog_shown {
            let acting_team_id = if game.home_playing { game.team_home.id.clone() } else { game.team_away.id.clone() };
            prompt = Some(AgentPrompt::ReRollOffer {
                source: ReRollSource::new("TRR"),
                action: rerolled_action.to_owned(),
                team_id: acting_team_id,
                re_roll_skill: None,
                team_re_roll_option: false,
            });
        }
    } else if prompt.is_some() || modification_skill.is_some() {
        // bb2025 RollMechanic.java:280-288: `dialogShown = anyActualReRoll || reRollSkill != null
        // || modificationSkill != null` -- a modification skill alone shows the dialog too.
        show_re_roll_properties_dialog_full(
            game, player_id, rerolled_action, minimum_roll, fumble, dialog_re_roll_skill, modification_skill,
            messages.unwrap_or_default(), menu_property, default_value_key);
    }
    prompt
}

/// Java `ReRolledActions` constant name for a Rust re-roll action key (the keys the steps pass and
/// `SkillId::reroll_sources` registers). bb2025's Rush is keyed "GFI" in Rust.
pub fn java_re_rolled_action_name(rules: ffb_model::enums::Rules, key: &str) -> Option<&'static str> {
    Some(match key {
        // Java: bb2016 StepGoForIt asks with ReRolledActions.GO_FOR_IT ("Go For It"), bb2020 and
        // bb2025 StepGoForIt with RUSH ("Rush") (U6.2 found bb2020's dialog naming "Go For It").
        "GFI" | "GO_FOR_IT" if rules != ffb_model::enums::Rules::Bb2016 => "Rush",
        "GFI" | "GO_FOR_IT" => "Go For It",
        "RUSH" => "Rush",
        "DODGE" => "Dodge",
        "CATCH" => "Catch",
        "PICKUP" | "PICK_UP" => "Pick Up",
        "PASS" => "com.fumbbl.ffb.skill.common.Pass",
        "DAUNTLESS" => "com.fumbbl.ffb.skill.common.Dauntless",
        "JUMP" => "Jump",
        "FOUL_APPEARANCE" => "com.fumbbl.ffb.skill.common.FoulAppearance",
        "BLOCK" => "Block",
        "REALLY_STUPID" => "Really Stupid",
        // Java bb2016 BoneHeadBehaviour.java:53 asks with `new ReRolledActionFactory().forSkill(game,
        // skill)`, which returns the action whose `getSkill(skillFactory)` is the player's skill
        // (ReRolledActionFactory.java:31-38, ReRolledAction.java:29-35 `skillFactory.forName(name)`).
        // bb2016's skill is named "Bone-Head" (skill/bb2016/BoneHead.java:25), so the match is
        // ReRolledActions.BONEHEAD ("Bone-Head", ReRolledActions.java:33); bb2020/bb2025's "Bone
        // Head" skill matches BONE_HEAD (:32). Really Stupid, Take Root keep one name in every
        // edition; Wild Animal is keyed by its class.
        "BONE_HEAD" if rules == ffb_model::enums::Rules::Bb2016 => "Bone-Head",
        "BONE_HEAD" => "Bone Head",
        "BONEHEAD" => "Bone-Head",
        "WILD_ANIMAL" => "com.fumbbl.ffb.skill.bb2016.WildAnimal",
        "ANIMAL_SAVAGERY" => "com.fumbbl.ffb.skill.mixed.AnimalSavagery",
        "TAKE_ROOT" => "Take Root",
        "WINNINGS" => "Winnings",
        "ALWAYS_HUNGRY" => "Always Hungry",
        "THROW_TEAM_MATE" => "Throw Team-Mate",
        "KICK_TEAM_MATE" => "Kick Team-Mate",
        "RIGHT_STUFF" => "Right Stuff",
        "SHADOWING" => "Shadowing",
        "SHADOWING_ESCAPE" => "Shadowing Escape",
        "TENTACLES" => "Tentacles",
        "TENTACLES_ESCAPE" => "Tentacles Escape",
        "ESCAPE" => "Escape",
        "SAFE_THROW" => "Safe Throw",
        "INTERCEPTION" => "Interception",
        "JUMP_UP" => "com.fumbbl.ffb.skill.common.JumpUp",
        "STAND_UP" => "standUp",
        "CHAINSAW" => "Chainsaw",
        "CHOMP" => "Chomp",
        "BLOOD_LUST" | "BLOODLUST" => "Bloodlust",
        "HYPNOTIC_GAZE" => "Hypnotic Gaze",
        "ANIMOSITY" => "Animosity",
        "UNCHANNELLED_FURY" | "UNCHANNELED_FURY" => "com.fumbbl.ffb.skill.mixed.UnchannelledFury",
        "PROJECTILE_VOMIT" => "Projectile Vomit",
        "BREATHE_FIRE" => "Breathe Fire",
        "TRAP_DOOR" | "TRAPDOOR" => "Trapdoor",
        "ARGUE_THE_CALL" => "Argue the Call",
        "OLD_PRO" => "Old Pro",
        "THROW_KEG" => "Throw Keg",
        "DIRECTION" => "Direction",
        "LOOK_INTO_MY_EYES" => "Look Into My Eyes",
        "BALEFUL_HEX" => "Baleful Hex",
        "SINGLE_DIE" => "Single Die",
        "ALL_YOU_CAN_EAT" => "All You Can Eat",
        "CATCH_OF_THE_DAY" => "com.fumbbl.ffb.skill.mixed.special.CatchOfTheDay",
        "SINGLE_BLOCK_DIE" => "Single Block Die",
        "THEN_I_STARTED_BLASTIN" => "com.fumbbl.ffb.skill.bb2020.special.ThenIStartedBlastin",
        "MULTI_BLOCK_DICE" => "Multi Block Dice",
        "STEADY_FOOTING" => "Steady Footing",
        "SINGLE_BOTH_DOWN" => "Single BothDown",
        "SINGLE_DIE_PER_ACTIVATION" => "Single Die Per Activation",
        "GETTING_EVEN" => "Getting Even",
        "SINGLE_SKULL" => "Single Skull",
        "REGENERATION" => "Regeneration",
        "BLASTIN_SOLVES_EVERYTHING" => "com.fumbbl.ffb.skill.bb2025.special.BlastinSolvesEverything",
        "PUNT_DIRECTION" => "Punt Direction",
        "PUNT_DISTANCE" => "Punt Distance",
        "SWOOP_DIRECTION" => "Swoop Direction",
        "SWOOP_DISTANCE" => "Swoop Distance",
        // A step that keys its action by Java's own value (bb2025 StepGettingEven passes
        // "Getting Even"): that value (U6.2 found the Getting Even re-roll dialog without its
        // reRolledAction).
        _ => return ffb_model::model::re_rolled_actions::java_name(key),
    })
}

/// Java bb2025 `RollMechanic.askForReRollIfAvailable` (:250-289), the dialog half:
/// ```java
/// List<ReRollProperty> properties = new ArrayList<>();
/// if (isMascotAvailable(gameState, player)) properties.add(MASCOT);
/// if (isTeamReRollAvailable(gameState, player)) properties.add(TRR);
/// findAdditionalReRollProperty(game.getTurnData()).ifPresent(properties::add);
/// if (player.hasSkillProperty(hasToRollToUseTeamReroll)) properties.add(LONER);
/// if (!passiveReRollActions.contains(reRolledAction) && isProReRollAvailable(...)) properties.add(PRO);
/// if (reRollSkill == null) reRollSkill = getUnusedSkillWithProperty(player, canRerollSingleDieOncePerPeriod);
/// ...
/// UtilServerDialog.showDialog(gameState, new DialogReRollPropertiesParameter(playerId, reRolledAction,
///     minimumRoll, properties, fumble, reRollSkill, modificationSkill, menuProperty, defaultValueKey,
///     messages), !actingTeam.hasPlayer(player));
/// ```
/// Called only where the offer is raised (Rust's `dialogShown`). bb2025 only: bb2016/bb2020 show
/// `DialogReRollParameter`, which the GUI server (bb2025) never needs. Pure computation plus
/// `game.dialog_parameter`; no RNG, no state the engine reads.
#[allow(clippy::too_many_arguments)]
pub fn show_re_roll_properties_dialog(
    game: &mut Game,
    player_id: Option<&str>,
    rerolled_action: &str,
    minimum_roll: i32,
    fumble: bool,
    re_roll_skill: Option<ffb_model::enums::SkillId>,
    modification_skill: Option<ffb_model::enums::SkillId>,
    messages: Vec<Option<String>>,
) {
    show_re_roll_properties_dialog_full(
        game, player_id, rerolled_action, minimum_roll, fumble, re_roll_skill, modification_skill,
        messages, None, None);
}

/// [`show_re_roll_properties_dialog`] with Java's `menuProperty` (CommonProperty key) and
/// `defaultValueKey` (RollMechanic.java:287-288 passes both into the dialog).
#[allow(clippy::too_many_arguments)]
pub fn show_re_roll_properties_dialog_full(
    game: &mut Game,
    player_id: Option<&str>,
    rerolled_action: &str,
    minimum_roll: i32,
    fumble: bool,
    re_roll_skill: Option<ffb_model::enums::SkillId>,
    modification_skill: Option<ffb_model::enums::SkillId>,
    messages: Vec<Option<String>>,
    menu_property: Option<&str>,
    default_value_key: Option<&str>,
) {
    use ffb_model::enums::ReRollProperty;
    use ffb_model::model::property::named_properties::NamedProperties;
    if game.rules != ffb_model::enums::Rules::Bb2025 || minimum_roll < 0 {
        return;
    }
    let Some(player) = player_id.and_then(|pid| game.player(pid)) else { return };
    let on_acting_team = if game.home_playing {
        game.team_home.has_player(&player.id)
    } else {
        game.team_away.has_player(&player.id)
    };
    let properties = re_roll_properties(game, &player.id, rerolled_action);
    let re_roll_skill = re_roll_skill.or_else(|| {
        player.all_skill_ids()
            .filter(|id| !player.used_skills.contains(id))
            .find(|id| id.properties_for(game.rules).contains(&NamedProperties::CAN_REROLL_SINGLE_DIE_ONCE_PER_PERIOD))
    });
    let parameter = ffb_model::dialog::dialog_re_roll_properties_parameter::DialogReRollPropertiesParameter {
        player_id: Some(player.id.clone()),
        re_rolled_action: java_re_rolled_action_name(game.rules, rerolled_action).map(str::to_owned),
        minimum_roll,
        fumble,
        re_roll_skill,
        modifying_skill: modification_skill,
        re_roll_properties: properties,
        // Java `if (messages != null) this.messages.addAll(messages)`.
        messages,
        menu_property: menu_property.map(str::to_owned),
        default_value_key: default_value_key.map(str::to_owned),
    };
    crate::util::util_server_dialog::UtilServerDialog::show_dialog(
        game,
        ffb_model::dialog::dialog_parameter_factory::DialogParameter::ReRollProperties(parameter),
        !on_acting_team,
    );
}

/// The re-roll properties of bb2025 `RollMechanic.askForReRollIfAvailable` (3.2.0 :255-282; 1121
/// `findReRollOptions` :681-692): MASCOT, TRR (acting team only), the additional (drive bonus /
/// leader) property, LONER, PRO unless the action is passive.
fn re_roll_properties(game: &Game, player_id: &str, rerolled_action: &str) -> Vec<Option<ffb_model::enums::ReRollProperty>> {
    use ffb_model::enums::ReRollProperty;
    use ffb_model::model::property::named_properties::NamedProperties;
    let Some(player) = game.player(player_id) else { return Vec::new() };
    let mechanic = crate::mechanic::roll_mechanic_for(game.rules);
    let mut properties: Vec<Option<ReRollProperty>> = Vec::new();
    if explicit_team_re_roll_sources(game) {
        // 1121 findReRollOptions :657 `new ArrayList<>(findTeamReRollProperties(gameState, player))`
        properties.extend(find_team_re_roll_properties(game, &player.id).into_iter().map(Some));
    } else {
        if mechanic.is_mascot_available(game, player) {
            properties.push(Some(ReRollProperty::Mascot));
        }
        // Java isTeamReRollAvailable(gameState, player): actingTeam.hasPlayer(player) && ...
        // (1121 bb2025 :562, n317: findReRollTeam).
        if on_re_roll_team(game, &player.id) && team_re_roll_available(game, Some(&player.id)) {
            properties.push(Some(ReRollProperty::Trr));
        }
        if let Some(p) = mechanic.find_additional_re_roll_property(crate::mechanic::bb2025::roll_mechanic::re_roll_turn_data(game)) {
            properties.push(Some(p));
        }
    }
    if player.has_skill_property(NamedProperties::HAS_TO_ROLL_TO_USE_TEAM_REROLL) {
        properties.push(Some(ReRollProperty::Loner));
    }
    if !is_passive_re_roll_action(game, rerolled_action)
        && crate::util::util_server_re_roll::UtilServerReRoll::is_pro_re_roll_available(game, player)
    {
        properties.push(Some(ReRollProperty::Pro));
    }
    properties
}

/// §U1.5 EXPLICIT_TEAM_RE_ROLL_SOURCES, the dialog side (n321 / n322 / n325, PR #349, 11-04;
/// the intermediate per-source and SINGLE_USE properties never reach an oracle point): bb2025
/// dialogs list each team re-roll explicitly.
pub fn explicit_team_re_roll_sources(game: &Game) -> bool {
    game.rules == ffb_model::enums::Rules::Bb2025
        && game.server_revision.is_on(ffb_model::model::server_revision::sw::EXPLICIT_TEAM_RE_ROLL_SOURCES)
}

/// 1121 bb2025 `RollMechanic.findTeamReRollProperties` (:630-647): MASCOT when the mascot is
/// available; with a team re-roll available TRR, then DRIVE_BONUS when a drive bonus source has
/// re-rolls left, then LEADER when the Leader re-roll is available.
pub fn find_team_re_roll_properties(game: &Game, player_id: &str) -> Vec<ffb_model::enums::ReRollProperty> {
    use ffb_model::enums::ReRollProperty;
    let mut properties = Vec::new();
    let Some(player) = game.player(player_id) else { return properties };
    if crate::mechanic::roll_mechanic_for(game.rules).is_mascot_available(game, player) {
        properties.push(ReRollProperty::Mascot);
    }
    // 1121 :656-666 (n317): isTeamReRollAvailable and the turn data of the re-roll team.
    if on_re_roll_team(game, player_id) && team_re_roll_available(game, Some(player_id)) {
        properties.push(ReRollProperty::Trr);
        let td = crate::mechanic::bb2025::roll_mechanic::re_roll_turn_data(game);
        if find_drive_bonus_re_roll_source(td).is_some() {
            properties.push(ReRollProperty::DriveBonus);
        }
        if td.leader_state == ffb_model::enums::LeaderState::Available {
            properties.push(ReRollProperty::Leader);
        }
    }
    properties
}

/// bb2025 `RollMechanic.passiveReRollActions`: 3.2.0 `:68-71` SWOOP_DISTANCE / SWOOP_DIRECTION;
/// from REGENERATION_RE_ROLL_SOURCES (upstream 34a656a7e, 0909 `:68-77`) REGENERATION too, so Pro
/// is never offered for a Regeneration re-roll.
fn is_passive_re_roll_action(game: &Game, rerolled_action: &str) -> bool {
    matches!(rerolled_action, "SWOOP_DISTANCE" | "SWOOP_DIRECTION")
        || (rerolled_action == "REGENERATION"
            && game.server_revision.is_on(ffb_model::model::server_revision::sw::REGENERATION_RE_ROLL_SOURCES))
}

/// Upstream bb2025 `RollMechanic.findReRollOptions(gameState, player, reRolledAction, null)` (0909
/// `:615-645`): the dialog's re-roll properties (mascot, TRR, the additional property, Loner, Pro
/// unless passive) and the player's unused `canRerollSingleDieOncePerPeriod` skill.
pub fn find_re_roll_options(game: &Game, player_id: &str, rerolled_action: &str) -> ffb_model::enums::ReRollOptions {
    use ffb_model::model::property::named_properties::NamedProperties;
    let properties = re_roll_properties(game, player_id, rerolled_action).into_iter().flatten().collect();
    let re_roll_skill = game.player(player_id).and_then(|player| player.all_skill_ids()
        .filter(|id| !player.used_skills.contains(id))
        .find(|id| id.properties_for(game.rules).contains(&NamedProperties::CAN_REROLL_SINGLE_DIE_ONCE_PER_PERIOD)));
    ffb_model::enums::ReRollOptions::with_skill(properties, re_roll_skill)
}

/// Upstream bb2025 re-roll request with a `ReRollModifierChoiceDialogParameterFactory` (after 3.2.0,
/// §U1.5 OPTIONAL_DODGE_MODIFIERS; 1121 `ReRollService.askForReRollIfAvailable` :18-36 for the
/// acting player, `RollMechanic.askForReRollIfAvailable(ReRollRequest)` :266-287,
/// `findReRollOptions` :681-703, `ReRollModifierChoiceDialogParameterFactory.create` :41-63).
/// Shows the reRollModifierChoice dialog and returns the agent prompt when it is shown (Java
/// `true`): `team_re_roll_option` tells the agents whether a re-roll is on offer at all; without
/// one only the modifier options are (an agent declines them with `UseReRoll(false)`).
#[allow(clippy::too_many_arguments)]
pub fn ask_for_re_roll_modifier_choice(
    game: &mut Game,
    rerolled_action: &str,
    minimum_roll: i32,
    re_roll_skill: Option<ffb_model::enums::SkillId>,
    ignore_skills: &[ffb_model::enums::SkillId],
    messages: Option<Vec<String>>,
    roll: i32,
    options: Vec<ffb_model::model::modifier_choice_option::ModifierChoiceOption>,
    combinations: Vec<ffb_model::model::modifier_choice_option::ModifierChoiceOption>,
    re_roll_allowed: bool,
) -> Option<AgentPrompt> {
    let player_id = game.acting_player.player_id.clone()?;
    ask_for_re_roll_modifier_choice_for(game, &player_id, rerolled_action, minimum_roll, re_roll_skill, ignore_skills,
        messages, roll, options, combinations, re_roll_allowed)
}

/// `ask_for_re_roll_modifier_choice` for any player (1121 `ReRollRequest.forPlayer(gameState,
/// player, ..)`): `ReRollService.java:24-44` resolves a null re-roll skill from the acting player's
/// unused source for the action (minus the request's ignore set), or for any other player from
/// `UtilCards.getRerollSource(player, action)`. The dialog goes to the player's coach.
#[allow(clippy::too_many_arguments)]
pub fn ask_for_re_roll_modifier_choice_for(
    game: &mut Game,
    player_id: &str,
    rerolled_action: &str,
    minimum_roll: i32,
    re_roll_skill: Option<ffb_model::enums::SkillId>,
    ignore_skills: &[ffb_model::enums::SkillId],
    messages: Option<Vec<String>>,
    roll: i32,
    options: Vec<ffb_model::model::modifier_choice_option::ModifierChoiceOption>,
    combinations: Vec<ffb_model::model::modifier_choice_option::ModifierChoiceOption>,
    re_roll_allowed: bool,
) -> Option<AgentPrompt> {
    use ffb_model::enums::ReRollProperty;
    use ffb_model::model::property::named_properties::NamedProperties;
    let player_id = player_id.to_string();
    let is_acting = game.acting_player.player_id.as_deref() == Some(player_id.as_str());
    let re_roll_skill = re_roll_skill.or_else(|| {
        let src = if is_acting {
            crate::step::abstract_step_with_re_roll::get_unused_reroll_source_ignoring(game, rerolled_action, ignore_skills)
        } else {
            game.player(&player_id)
                .and_then(|p| crate::step::abstract_step_with_re_roll::find_player_reroll_source(p, game.rules, rerolled_action))
        };
        src.and_then(|src| game.player(&player_id)
            .and_then(|p| p.all_skill_ids().find(|id| format!("{:?}", id) == src.name)))
    });
    if minimum_roll < 0 {
        return None;
    }
    let player = game.player(&player_id)?;
    // findReRollOptions :694-700
    let re_roll_skill = re_roll_skill.or_else(|| player.all_skill_ids()
        .filter(|id| !player.used_skills.contains(id))
        .find(|id| id.properties_for(game.rules).contains(&NamedProperties::CAN_REROLL_SINGLE_DIE_ONCE_PER_PERIOD)));
    let on_acting_team = if game.home_playing { game.team_home.has_player(&player_id) } else { game.team_away.has_player(&player_id) };
    let mut properties: Vec<Option<ReRollProperty>> = Vec::new();
    let mut dialog_skill = None;
    if re_roll_allowed {
        dialog_skill = re_roll_skill;
        properties = re_roll_properties(game, &player_id, rerolled_action);
        if dialog_skill.is_some_and(|s| s.usage_type_for(game.rules).is_usable_every_turn()) {
            // TEAM_RE_ROLL_PROPERTIES: TRR, MASCOT, DRIVE_BONUS, LEADER, LONER
            properties.retain(|p| matches!(p, Some(ReRollProperty::Pro)));
        }
    }
    let actual_re_roll = properties.iter()
        .any(|p| matches!(p, Some(ReRollProperty::Trr | ReRollProperty::Mascot | ReRollProperty::Pro)));
    let can_re_roll = dialog_skill.is_some() || actual_re_roll;
    if options.is_empty() && !can_re_roll {
        return None;
    }
    let parameter = ffb_model::dialog::dialog_re_roll_modifier_choice_parameter::DialogReRollModifierChoiceParameter {
        player_id: Some(player_id.clone()),
        default_value_key: None,
        re_rolled_action: java_re_rolled_action_name(game.rules, rerolled_action).map(str::to_owned),
        minimum_roll,
        roll,
        fumble: false,
        re_roll_skill: dialog_skill,
        menu_property: None,
        messages: messages.unwrap_or_default().into_iter().map(Some).collect(),
        re_roll_properties: properties,
        modifier_options: options,
        modifier_combinations: combinations,
    };
    crate::util::util_server_dialog::UtilServerDialog::show_dialog(
        game,
        ffb_model::dialog::dialog_parameter_factory::DialogParameter::ReRollModifierChoice(parameter),
        !on_acting_team,
    );
    let acting_team_id = if game.home_playing { game.team_home.id.clone() } else { game.team_away.id.clone() };
    Some(AgentPrompt::ReRollOffer {
        source: ReRollSource::new("TRR"),
        action: rerolled_action.to_owned(),
        team_id: acting_team_id,
        re_roll_skill: dialog_skill,
        team_re_roll_option: actual_re_roll,
    })
}

/// Java bb2016 / bb2020 `RollMechanic.askForReRollIfAvailable` (bb2016 :219-249, bb2020
/// :239-269): `dialogShown = teamReRollOption || proOption || singleUseReRollOption ||
/// reRollSkill != null || modificationSkill != null`, then `showDialog(new
/// DialogReRollParameter(playerId, action, minimumRoll, teamReRollOption, proOption, fumble,
/// reRollSkill, singleUse ? LORD_OF_CHAOS : null, modificationSkill, ...),
/// !actingTeam.hasPlayer(player))`. Rust showed no dialog in these editions (R3.2g; the GUI saw
/// no re-roll question either). Returns whether the dialog offers Pro or Lord of Chaos's single
/// use (`proOption || singleUseReRollOption`), the options that make it a question of its own.
pub fn show_re_roll_dialog(
    game: &mut Game,
    player_id: Option<&str>,
    rerolled_action: &str,
    minimum_roll: i32,
    fumble: bool,
    re_roll_skill: Option<ffb_model::enums::SkillId>,
) -> bool {
    show_re_roll_dialog_full(game, player_id, rerolled_action, minimum_roll, fumble, re_roll_skill, None, None, None)
}

/// [`show_re_roll_dialog`] with Java's `menuProperty`, `defaultValueKey` and `messages` (bb2020
/// RollMechanic.java:262-264, bb2016 :242-244 pass them into DialogReRollParameter).
#[allow(clippy::too_many_arguments)]
pub fn show_re_roll_dialog_full(
    game: &mut Game,
    player_id: Option<&str>,
    rerolled_action: &str,
    minimum_roll: i32,
    fumble: bool,
    re_roll_skill: Option<ffb_model::enums::SkillId>,
    menu_property: Option<&str>,
    default_value_key: Option<&str>,
    messages: Option<Vec<Option<String>>>,
) -> bool {
    show_re_roll_dialog_full_modifying(game, player_id, rerolled_action, minimum_roll, fumble,
        re_roll_skill, None, menu_property, default_value_key, messages)
}

/// [`show_re_roll_dialog_full`] with Java's `modificationSkill` (DialogReRollParameter's
/// `modifyingSkill`, bb2020 RollMechanic.java:262-263). Returns Java's `dialogShown`.
#[allow(clippy::too_many_arguments)]
pub fn show_re_roll_dialog_full_modifying(
    game: &mut Game,
    player_id: Option<&str>,
    rerolled_action: &str,
    minimum_roll: i32,
    fumble: bool,
    re_roll_skill: Option<ffb_model::enums::SkillId>,
    modification_skill: Option<ffb_model::enums::SkillId>,
    menu_property: Option<&str>,
    default_value_key: Option<&str>,
    messages: Option<Vec<Option<String>>>,
) -> bool {
    use ffb_model::model::property::named_properties::NamedProperties;
    if game.rules == ffb_model::enums::Rules::Bb2025 || minimum_roll < 0 {
        return false;
    }
    let Some(player) = player_id.and_then(|pid| game.player(pid)).cloned() else { return false };
    let on_acting_team = if game.home_playing {
        game.team_home.has_player(&player.id)
    } else {
        game.team_away.has_player(&player.id)
    };
    let team_option = on_acting_team && team_re_roll_available(game, Some(&player.id));
    let single_use = crate::util::util_server_re_roll::UtilServerReRoll::is_single_use_re_roll_available(game, &player);
    let pro_option = crate::util::util_server_re_roll::UtilServerReRoll::is_pro_re_roll_available(game, &player);
    let re_roll_skill = re_roll_skill.or_else(|| {
        player.all_skill_ids()
            .filter(|id| !player.used_skills.contains(id))
            .find(|id| id.properties_for(game.rules).contains(&NamedProperties::CAN_REROLL_SINGLE_DIE_ONCE_PER_PERIOD))
    });
    // Java `dialogShown = teamReRollOption || proOption || singleUseReRollOption || reRollSkill !=
    // null || modificationSkill != null` (bb2020 RollMechanic.java:256-257).
    let dialog_shown = team_option || pro_option || single_use || re_roll_skill.is_some()
        || modification_skill.is_some();
    if !dialog_shown {
        return false;
    }
    let parameter = ffb_model::dialog::dialog_re_roll_parameter::DialogReRollParameter {
        player_id: Some(player.id.clone()),
        re_rolled_action: java_re_rolled_action_name(game.rules, rerolled_action).map(str::to_owned),
        minimum_roll,
        team_re_roll_option: team_option,
        pro_re_roll_option: pro_option,
        fumble,
        single_use_re_roll_source: single_use.then(|| ReRollSource::new("Lord of Chaos")),
        re_roll_skill,
        modifying_skill: modification_skill,
        menu_property: menu_property.map(str::to_owned),
        default_value_key: default_value_key.map(str::to_owned),
        messages,
        ..Default::default()
    };
    crate::util::util_server_dialog::UtilServerDialog::show_dialog(
        game,
        ffb_model::dialog::dialog_parameter_factory::DialogParameter::ReRoll(parameter),
        !on_acting_team,
    );
    dialog_shown
}

/// Java (bb2025 StepPuntDirection / StepPuntDistance): when
/// `UtilCards.getUnusedRerollSource(actingPlayer, action)` finds a skill source, the step shows
/// `new DialogSkillUseParameter(actingPlayerId, skillReRoll.getSkill(game), 0, skillUse)` (stop
/// timer false) INSTEAD of the re-roll dialog. Rust folds that skill into the `ReRollOffer`, so
/// this re-shows the dialog Java shows when such a source exists (no-op otherwise). Same lookup as
/// `find_skill_reroll_source`, minus its §M telemetry touch.
pub fn show_skill_re_roll_dialog(
    game: &mut Game,
    rerolled_action: &str,
    skill_use: ffb_model::model::skill_use::SkillUse,
) {
    if game.turn_mode != ffb_model::enums::TurnMode::Regular {
        return;
    }
    let Some(acting_id) = game.acting_player.player_id.clone() else { return };
    let Some(player) = game.player(&acting_id) else { return };
    let skill = player.all_skill_ids()
        // getUnusedRerollSource(actingPlayer, ..): ActingPlayer.isSkillUsed
        .filter(|id| !player.used_skills.contains(id) && !game.acting_player.used_skills.contains(id))
        .filter_map(|id| {
            id.reroll_sources_for(game.rules)
                .iter()
                .find(|(action, _)| *action == rerolled_action)
                .map(|(_, priority)| (id, *priority))
        })
        .min_by_key(|(id, priority)| (*priority, *id as i32))
        .map(|(id, _)| id);
    let Some(skill) = skill else { return };
    crate::util::util_server_dialog::UtilServerDialog::show_dialog(
        game,
        ffb_model::dialog::dialog_parameter_factory::DialogParameter::SkillUse(
            ffb_model::dialog::dialog_skill_use_parameter::DialogSkillUseParameter {
                player_id: Some(acting_id),
                skill: Some(skill),
                minimum_roll: 0,
                skill_use: Some(skill_use.get_name().to_string()),
                ..Default::default()
            },
        ),
        false,
    );
}

/// The offer half of [`ask_for_reroll_if_available_inner`] (pure: decides whether Java's
/// `dialogShown` holds and builds the agent prompt).
fn re_roll_offer(
    game: &Game,
    player_id: Option<&str>,
    rerolled_action: &str,
    _minimum_roll: i32,
    _fumble: bool,
    reroll_skill: Option<ReRollSource>,
) -> Option<AgentPrompt> {
    // Java `RollMechanic.isTeamReRollAvailable`: `actingTeam.hasPlayer(pPlayer) && ...`.
    // A catch by the opposing team is offered NO team re-roll — Rust offered one and spent it,
    // which showed up as `r1,3` (Java) against `r0,3` (Rust) with the dice otherwise identical
    // (lineman bb2025 seed 45 i=265). Only reachable once an agent accepts re-rolls at all.
    // The membership term gates ONLY the team re-roll (and, as before, Pro): Java's
    // `dialogShown = teamReRollOption || proOption || singleUse || reRollSkill != null || …`, so
    // a non-acting player with an unused single-die skill still gets the dialog (shown to the
    // other coach). Rust returned None for every non-acting roller (star tier: bb2025 Ripper
    // Bolgrot fails Getting Even on the opponent's turn, Java offers Thinking Man's Troll, the
    // bb2025 coach spends two draws; orc vs human seed 2).
    let on_acting_team = match player_id {
        Some(pid) => if game.home_playing {
            game.team_home.has_player(pid)
        } else {
            game.team_away.has_player(pid)
        },
        None => true,
    };
    let acting_team_id = if game.home_playing {
        game.team_home.id.clone()
    } else {
        game.team_away.id.clone()
    };

    // Java: `if (reRollSkill == null) { reRollSkill = getUnusedSkillWithProperty(player,
    //        canRerollSingleDieOncePerPeriod).orElse(null); }` — the ONLY skill term the mechanic
    // adds on its own, and it reads the PLAYER it was given, not the acting player.
    //
    // Rust instead called `find_skill_reroll_source` here unconditionally, and that helper reads
    // `game.acting_player` regardless of the `player_id` argument. So a step that correctly passed
    // a non-acting player still had the ACTING player's skills consulted: bb2020 halfling seed 24
    // @1e6 i=41, a Halfling Catcher throws a pass, the (Catch-less) receiver fluffs the catch and
    // Rust raised `ReRollOffer{source: Catch}` off the THROWER's Catch — Java offers nothing (the
    // catcher's own Catch is consumed by `CatchBehaviour`'s hook, and the bank was empty), bounces
    // the ball at d8 pos=104 and the two engines' dice split there.
    let single_die_skill: Option<ffb_model::enums::SkillId> = if reroll_skill.is_some() {
        None
    } else {
        player_id.and_then(|pid| game.player(pid)).and_then(|player| {
            player.all_skill_ids()
                .filter(|id| !player.used_skills.contains(id))
                .find(|id| id.properties_for(game.rules)
                    .contains(&ffb_model::model::property::named_properties::NamedProperties::CAN_REROLL_SINGLE_DIE_ONCE_PER_PERIOD))
        })
    };
    let skill_source = reroll_skill.clone().or_else(|| {
        single_die_skill.map(|id| {
            ffb_model::skill_touch::touch(id); // §M telemetry (observational only)
            ReRollSource::new(format!("{:?}", id))
        })
    });
    // Java shows ONE dialog carrying both the skill and `teamReRollOption`, and the parity coach
    // (`ParityRunner.reRollSourceFor`) answers it with `TEAM_RE_ROLL` or null — never with the
    // skill. bb2016/bb2020 raise `DialogReRollParameter` with the real `isTeamReRollOption()`, and
    // the harness returns null WITHOUT consulting the heuristic when it is false; bb2025 raises
    // `DialogReRollPropertiesParameter` and always consults. Rust offered the skill itself, so a
    // skill-only offer in the older editions cost two sampler draws Java never spends (star tier:
    // bb2020 Ripper Bolgrot's Thinking Man's Troll on a failed Rush, black_orc vs ogre seed 1 —
    // identical candidates at the next activation, 515 vs 513 draws, different pick), and an
    // accepted offer consumed the skill where Java consumes the team re-roll. Same harness-level
    // gate as the Pro offer below.
    //
    // BACKLOG §M phase 2b(a): the harness now answers a listed single-die skill (Halfling Luck,
    // Thinking Man's Troll) with CLIENT_USE_SKILL before it looks at `teamReRollOption`, so a
    // skill-only bb2016/bb2020 offer is raised when that skill is the one listed; `team_re_roll_
    // option: false` tells every agent that does NOT use the skill to decline without a draw.
    //
    // BACKLOG §M phase 2b(v): bb2020 + bb2025 `StepHypnoticGaze` handle CLIENT_USE_SKILL THEMSELVES
    // (`setReRollSource(skill.getRerollSource(HYPNOTIC_GAZE))`), so the dialog's action-keyed
    // skill -- Mesmerizing Dance, the only skill registering a HYPNOTIC_GAZE re-roll source -- is
    // answered with that skill too (ParityRunner.usesSingleDieSkillReRoll, same step + action
    // gate). Every other action-keyed skill stays harness-invisible: its step has no such arm and
    // Java would stall on the command. bb2016 StepHypnoticGaze has no arm either.
    let gaze_skill: Option<ffb_model::enums::SkillId> = if rerolled_action == "HYPNOTIC_GAZE"
        && game.rules != ffb_model::enums::Rules::Bb2016
    {
        reroll_skill.as_ref().and_then(|src| {
            player_id.and_then(|pid| game.player(pid))
                .and_then(|p| p.all_skill_ids().find(|id| format!("{:?}", id) == src.name))
        })
    } else {
        None
    };
    let dialog_skill = single_die_skill.or(gaze_skill);
    if skill_source.is_some() {
        let is_bb2025 = game.rules == ffb_model::enums::Rules::Bb2025;
        let team_option = on_re_roll_team_opt(game, player_id) && team_re_roll_available(game, player_id);
        if !is_bb2025 && !team_option && dialog_skill.is_none() {
            return None;
        }
        return Some(AgentPrompt::ReRollOffer {
            source: ReRollSource::new("TRR"),
            action: rerolled_action.to_owned(),
            team_id: acting_team_id,
            re_roll_skill: dialog_skill,
            team_re_roll_option: is_bb2025 || team_option,
        });
    }

    // Team re-roll check. Java RollMechanic.isTeamReRollAvailable additionally gates on
    // allowsTeamReRoll(turnMode): KICKOFF / PASS_BLOCK / DUMP_OFF (edition-specific set) prohibit
    // team re-rolls. Without this gate a failed catch of a scattered/bouncing ball DURING the
    // kickoff wrongly consumed a team re-roll (bb2016 amazon seed2 i=149: a receiving-team catch
    // on the kickoff — Java bounces the ball, Rust rerolled the catch → desync).
    // §U1.5 PASS_BLOCK_TEAM_RE_ROLL: the team re-roll (and the mascot) go by the re-roll team
    // (1121 bb2025 findReRollTeam); Pro still by the acting player. Both teams are the acting team
    // unless bb2025 PASS_BLOCK under the switch.
    if !on_acting_team && !on_re_roll_team_opt(game, player_id) {
        return None;
    }
    if on_re_roll_team_opt(game, player_id) && team_re_roll_available(game, player_id) {
        return Some(AgentPrompt::ReRollOffer {
            source: ReRollSource::new("TRR"),
            action: rerolled_action.to_owned(),
            team_id: acting_team_id,
            re_roll_skill: None,
            team_re_roll_option: true,
        });
    }
    // Java bb2025 `RollMechanic.askForReRollIfAvailable` :255-282: MASCOT is listed when
    // `isMascotAvailable` holds -- a Team Mascot with uses left and `isTeamReRollAvailable(player,
    // 1)`, a dummy amount, so it holds with no team re-roll left -- and MASCOT is an actual
    // re-roll, so the dialog is shown. Rust raised no offer without a team re-roll (R3.4d, human
    // v norse bb2025 seed 1004379: Java's mascotUsed on a failed Unchannelled Fury).
    if game.rules == ffb_model::enums::Rules::Bb2025 {
        if let Some(player) = player_id.and_then(|pid| game.player(pid)) {
            if crate::mechanic::roll_mechanic_for(game.rules).is_mascot_available(game, player) {
                return Some(AgentPrompt::ReRollOffer {
                    source: ReRollSource::new("TRR"),
                    action: rerolled_action.to_owned(),
                    team_id: acting_team_id,
                    re_roll_skill: None,
                    team_re_roll_option: true,
                });
            }
        }
    }
    pro_offer(game, player_id, rerolled_action, acting_team_id)
}

/// The membership term of `RollMechanic.isTeamReRollAvailable`: the acting team in 3.2.0, 1121
/// bb2025 `findReRollTeam(game).hasPlayer(player)` (:562, n317; §U1.5 PASS_BLOCK_TEAM_RE_ROLL).
fn on_re_roll_team(game: &Game, player_id: &str) -> bool {
    crate::mechanic::bb2025::roll_mechanic::re_roll_team(game).has_player(player_id)
}

/// [`on_re_roll_team`] for an optional player (no player: true, as before).
fn on_re_roll_team_opt(game: &Game, player_id: Option<&str>) -> bool {
    player_id.is_none_or(|pid| on_re_roll_team(game, pid))
}

/// Java `RollMechanic.isTeamReRollAvailable` (the acting-team membership term is checked by the
/// caller).
fn team_re_roll_available(game: &Game, player_id: Option<&str>) -> bool {
    // 1121 bb2025 :557-568 (n317): the re-roll team's turn data; PASS_BLOCK allows team re-rolls.
    let td = crate::mechanic::bb2025::roll_mechanic::re_roll_turn_data(game);
    let team_re_roll_allowed = crate::mechanic::roll_mechanic_for(game.rules)
        .allows_team_re_roll(game.turn_mode)
        || (game.turn_mode == ffb_model::enums::TurnMode::PassBlock && crate::mechanic::bb2025::roll_mechanic::pass_block_team_re_roll(game));
    // Java RollMechanic.isTeamReRollAvailable, the four bomb-mode terms:
    //   (turnMode != BOMB_HOME || homeHasPlayer) && (turnMode != BOMB_HOME_BLITZ || homeHasPlayer)
    //   && (turnMode != BOMB_AWAY || awayHasPlayer) && (turnMode != BOMB_AWAY_BLITZ || awayHasPlayer)
    // — during a bomb, only a roller on the bomb-OWNING team may be offered the team re-roll.
    // An intercepted-and-re-thrown bomb flips home_playing to the re-thrower, whose team's
    // re-roll Rust then offered for the inaccurate re-throw; Java offers nothing (goblin
    // bb2016 seed 39 k=12: Rust 2 extra sampler draws on a declined PASS TRR offer).
    let bomb_side_ok = {
        use ffb_model::enums::TurnMode;
        match (game.turn_mode, player_id) {
            (TurnMode::BombHome | TurnMode::BombHomeBlitz, Some(pid)) => game.team_home.has_player(pid),
            (TurnMode::BombAway | TurnMode::BombAwayBlitz, Some(pid)) => game.team_away.has_player(pid),
            _ => true,
        }
    };
    td.rerolls > 0 && !td.reroll_used && team_re_roll_allowed && bomb_side_ok
}

/// The Pro half of `RollMechanic.askForReRollIfAvailable` (see the comment inside).
fn pro_offer(
    game: &Game,
    player_id: Option<&str>,
    rerolled_action: &str,
    acting_team_id: String,
) -> Option<AgentPrompt> {

    // Java `RollMechanic.askForReRollIfAvailable` adds `ReRollProperty.PRO` to the SAME dialog
    // whenever `isProReRollAvailable` holds, and `dialogShown` is true if ANY listed property
    // `isActualReRoll()` — so Pro alone raises the offer even with the team re-roll gone. Rust
    // never consulted the Pro check here, so the offer was simply never raised, and the two
    // engines then disagreed about how many questions the turn contained.
    //
    // Only `imperial_nobility` carries Pro in any edition, so this was unreachable until that
    // roster was drafted: bb2025 seed 3, `Away8` rushes at the end of half 1, fails, spends the
    // team re-roll, fails the re-rolled Rush too, and Java raises a SECOND offer (Pro) which the
    // agent declines. Those two extra sampler draws shifted the half-2 setup pick by one square
    // (98 vs 97) and split the game. All three editions offer Pro; bb2025 alone excludes the two
    // passive Swoop actions (`passiveReRollActions`).
    //
    // The SOURCE recorded is the team re-roll, not Pro, and that is deliberate: Java's dialog
    // carries Pro as a *property*, but `ParityRunner.reRollSourceFor` answers every
    // RE_ROLL_PROPERTIES dialog with `ReRollSources.TEAM_RE_ROLL` whatever properties it listed.
    // Mirroring the answer means recording TRR here, so an accepted offer runs the same
    // team-re-roll consumption Java runs (and fails the same way when the bank is spent). Pro's
    // only parity-visible effect is whether the question is ASKED. A non-parity client would need
    // the Pro source plumbed through `use_reroll`; see BACKLOG §H.10.
    // EDITION-GATED, and the gate lives in the HARNESS, not the rules. Both dialog types are
    // shown by all three editions, but `ParityRunner.reRollSourceFor` opens with
    // `if (!teamReRollOption) return null;` — the heuristic is never consulted and NO sampler
    // draw is spent. bb2016/bb2020 raise `DialogReRollParameter` and pass the real
    // `rr.isTeamReRollOption()`, which is FALSE for a Pro-only offer; bb2025 raises
    // `DialogReRollPropertiesParameter` and passes a hardcoded `true`. So the same Pro-only
    // question costs two draws in bb2025 and zero in the older editions.
    //
    // Measured, not assumed: elf bb2020 seed 1, `Home1` holds Pro from the Blessed Statue of
    // Nuffle prayer, rushes with the team re-roll spent, and Java's own
    // `isProReRollAvailable` returns TRUE and shows the dialog (`JPROCHK ... pro=true trr=false`)
    // — yet the Java decision stream spends nothing there. Offering it unconditionally cost two
    // draws Java never spends and took elf bb2020 @1.0 from 100/100 to a seed-1 failure.
    if game.rules == ffb_model::enums::Rules::Bb2025 && !is_passive_re_roll_action(game, rerolled_action) {
        if let Some(player) = player_id.and_then(|pid| game.player(pid)) {
            if crate::util::util_server_re_roll::UtilServerReRoll::is_pro_re_roll_available(game, player) {
                return Some(AgentPrompt::ReRollOffer {
                    source: ReRollSource::new("TRR"),
                    action: rerolled_action.to_owned(),
                    team_id: acting_team_id,
                    re_roll_skill: None,
                    // bb2025's DialogReRollPropertiesParameter: the harness passes `true`.
                    team_re_roll_option: true,
                });
            }
        }
    }

    None
}

/// Java: `UtilServerReRoll.useReRoll(step, reRollSource, player)`.
///
/// Consumes the re-roll (decrements TRR count or marks skill used).
/// Returns `true` if the re-roll was successfully consumed, `false` otherwise.
///
/// The `re_roll_source` name is used to distinguish skill-based from team-based re-rolls.
/// Convention: TRR source name = "TRR"; skill sources = skill enum name.
/// Java `RollMechanic.useReRoll` (all three editions, same shape): a player with **Loner** has to
/// roll for a TEAM re-roll to work at all, and the re-roll is spent either way.
///
/// ```java
/// if (pPlayer.hasSkillProperty(NamedProperties.hasToRollToUseTeamReroll)) {
///     int roll = gameState.getDiceRoller().rollSkill();
///     int minimumRoll = minimumLonerRoll(pPlayer);          // the skill's own X+ value
///     successful = DiceInterpreter.getInstance().isSkillRollSuccessful(roll, minimumRoll);
///     stepResult.addReport(new ReportReRoll(pPlayer.getId(), ReRollSources.LONER, successful, roll));
/// } else {
///     successful = true;
/// }
/// ```
///
/// This was missing entirely: nothing in the engine ever rolled it, and `GameEvent::LonerRoll`
/// had no producer. Two things had to line up before it could be seen — the `reroll` prompt class
/// has to ACCEPT an offer (the random parity contract always declines), and someone has to HAVE
/// Loner, which in a lineman game only happens when a Prayer to Nuffle grants it. bb2020 seed 54
/// is that game: Java rolled the Loner die, Rust did not, and every roll afterwards was one
/// position out of step. The values happened to agree for ten more dice, so the dice-stream diff
/// pointed at a d8 scatter forty positions later.
fn loner_roll(game: &mut Game, player_id: &str, rng: &mut GameRng)
    -> (bool, Option<ffb_model::events::GameEvent>)
{
    use ffb_model::model::property::named_properties::NamedProperties;
    let Some(player) = game.player(player_id) else { return (true, None) };
    if !player.has_skill_property(NamedProperties::HAS_TO_ROLL_TO_USE_TEAM_REROLL) {
        return (true, None);
    }
    // Java: RollMechanic.minimumLonerRoll — bb2016 returns a FIXED 4 (`bb2016/RollMechanic.java:209`,
    // the LRB6 Loner has no printed value); bb2020/25 read the skill's value (Loner (4+) etc.).
    // Rust read the value everywhere, and a valueless bb2016 "Loner" yields 0 → every Loner check
    // auto-succeeded (is_skill_roll_successful(3, 0) = true where Java needs 4+). chaos bb2016
    // seed 10 i=8: the Minotaur's failed GFI re-roll — Java Loner 3 FAILS (min 4), re-roll lost,
    // player falls; Rust "passed", re-rolled the GFI and ran on.
    let minimum_roll = if game.rules == ffb_model::enums::Rules::Bb2016 {
        4
    } else {
        player.get_skill_int_value(NamedProperties::HAS_TO_ROLL_TO_USE_TEAM_REROLL)
    };
    let roll = rng.d6();
    let success = crate::dice_interpreter::DiceInterpreter::is_skill_roll_successful(roll, minimum_roll);
    if std::env::var_os("FFB_DRAWS").is_some() {
        eprintln!("RLONER pid={player_id} roll={roll} min={minimum_roll} success={success}");
    }
    game.report_list.add(ffb_model::report::report_re_roll::ReportReRoll::new(
        Some(player_id.to_string()),
        ReRollSource::new("Loner"),
        success,
        roll,
    ));
    // Coverage: `GameEvent::LonerRoll` had no producer anywhere in the engine -- the roll was
    // reported but never evented, so the checklist could not see it and `lonerRoll` read 0 across
    // the 2026-09-10 matrix even where a Loner did roll. Returned rather than pushed because
    // `use_reroll` has ~100 call sites; see `use_reroll_with_events`.
    (
        success,
        Some(ffb_model::events::GameEvent::LonerRoll {
            player_id: player_id.to_string(),
            roll,
            success,
        }),
    )
}

/// Java bb2025 `RollMechanic.TEAM_CAPTAIN_MINIMUM_ROLL` (:73).
const TEAM_CAPTAIN_MINIMUM_ROLL: i32 = 6;

/// 1:1 with Java bb2025 `RollMechanic.checkTeamCaptain` (:416-430):
/// ```java
/// if (Arrays.stream(game.getActingTeam().getPlayers())
///     .noneMatch(player -> player.hasSkillProperty(NamedProperties.canSaveReRolls) &&
///         FieldCoordinateBounds.FIELD.isInBounds(fieldModel.getPlayerCoordinate(player)))) {
///   return false;
/// }
/// int roll = gameState.getDiceRoller().rollDice(6);
/// boolean rrSaved = roll >= TEAM_CAPTAIN_MINIMUM_ROLL;
/// stepResult.addReport(new ReportTeamCaptainRoll(actingTeam.getId(), TEAM_CAPTAIN_MINIMUM_ROLL, roll, rrSaved));
/// return rrSaved;
/// ```
/// Rust had the report, the event and the skill but no caller, so a bb2025 team whose Team
/// Captain stood on the pitch spent every team re-roll without Java's d6 (§M 2b(l)).
fn check_team_captain(
    game: &mut Game,
    rng: &mut GameRng,
    events: &mut Vec<ffb_model::events::GameEvent>,
) -> bool {
    use ffb_model::model::property::named_properties::NamedProperties;
    use ffb_model::types::FieldCoordinateBounds;
    // §U1.5 TEAM_CAPTAIN_NO_RE_ROLL_SAVE (upstream 5f36d8db7, master 12-09): head bb2025
    // RollMechanic drops checkTeamCaptain (`useMascot` :408 always uses the mascot,
    // `useTeamReRoll` :416 always updates the turn data): no d6, no ReportTeamCaptainRoll, nothing
    // saved. 3.2.0 / 1121 roll it (this function's body).
    if game.server_revision.is_on(ffb_model::model::server_revision::sw::TEAM_CAPTAIN_NO_RE_ROLL_SAVE) {
        return false;
    }
    let rules = game.rules;
    // 1121 :420 (n317): findReRollTeam.
    let team = crate::mechanic::bb2025::roll_mechanic::re_roll_team(game);
    let captain_on_pitch = team.players.iter().any(|p| {
        p.has_skill_property_in(rules, NamedProperties::CAN_SAVE_RE_ROLLS)
            && game.field_model.player_coordinate(&p.id)
                .is_some_and(|c| FieldCoordinateBounds::FIELD.is_in_bounds(c))
    });
    if !captain_on_pitch {
        return false;
    }
    let team_id = team.id.clone();
    let roll = rng.d6();
    let rr_saved = roll >= TEAM_CAPTAIN_MINIMUM_ROLL;
    game.report_list.add(ffb_model::report::bb2025::report_team_captain_roll::ReportTeamCaptainRoll::new(
        team_id.clone(),
        TEAM_CAPTAIN_MINIMUM_ROLL,
        roll,
        rr_saved,
    ));
    events.push(ffb_model::events::GameEvent::TeamCaptainRoll { team_id, roll, reroll_saved: rr_saved });
    rr_saved
}

pub fn use_reroll(
    game: &mut Game,
    re_roll_source: &ReRollSource,
    player_id: &str,
    rng: &mut GameRng,
) -> bool {
    use_reroll_with_events(game, re_roll_source, player_id, rng).0
}

/// As [`use_reroll`], but also returns the coverage events the consumption produced (today: the
/// Loner roll). Identical behaviour otherwise — `use_reroll` is this function with the events
/// dropped, so no existing call site changes. Steps that want the telemetry call this one and
/// attach the events to their `StepOutcome`.
pub fn use_reroll_with_events(
    game: &mut Game,
    re_roll_source: &ReRollSource,
    player_id: &str,
    rng: &mut GameRng,
) -> (bool, Vec<ffb_model::events::GameEvent>) {
    // A CLIENT_USE_SKILL answer to the re-roll dialog chose a skill source (see
    // `Game::command_re_roll_source`); Java's step holds that source, Rust's holds "TRR".
    let chosen = game.command_re_roll_source.take();
    let re_roll_source = chosen.as_ref().unwrap_or(re_roll_source);
    let name = re_roll_source.name.clone();
    let mut events = Vec::new();
    // §U1.5 EXPLICIT_TEAM_RE_ROLL_SOURCES: 1121 bb2025 RollMechanic.useReRoll (:289-320) takes the
    // source apart with ReRollSourceComposer first; anything else is a skill re-roll.
    if game.rules == ffb_model::enums::Rules::Bb2025
        && game.server_revision.is_on(ffb_model::model::server_revision::sw::EXPLICIT_TEAM_RE_ROLL_SOURCES)
    {
        if let Some(composition) = decompose(&name) {
            return if composition.pro {
                use_pro_re_roll(game, composition, player_id, rng)
            } else {
                use_team_re_rolls(game, composition, player_id, rng)
            };
        }
        return use_pro_or_skill_re_roll(game, re_roll_source, player_id, rng, None);
    }
    // Java RollMechanic.useReRoll: `teamReRoll = TEAM_RE_ROLL == reRollSource` ("TRR" is Rust's
    // tag for TEAM_RE_ROLL). A step that keeps the client's source spells it as Java names it,
    // "Team ReRoll" (bb2025 StepBlockRollMultiple :157-171, :258: a Multiple Block's team
    // re-roll spent nothing before; replay 1965521 file 73).
    let mut team_re_roll = name == "TRR" || name == "Team ReRoll" || name == "BRILLIANT_COACHING";
    // Java bb2025 RollMechanic.useReRoll :306-326: the Team Mascot (sources MASCOT and
    // MASCOT_TRR exist only in bb2025's mechanic). A failed Mascot TRR falls back to the team
    // re-roll when the bank holds one.
    let mascot_type = mascot_inducement_type(game);
    if mascot_type.is_some() && (name == "Team Mascot" || name == "Mascot TRR") {
        let mascot_roll = rng.d6();
        let successful = mascot_roll >= MASCOT_MINIMUM_ROLL;
        let fallback = !successful && name == "Mascot TRR" && crate::mechanic::bb2025::roll_mechanic::re_roll_turn_data(game).rerolls > 0;
        use_mascot(game, rng, &mut events, mascot_roll, successful, fallback, mascot_type.as_deref().unwrap_or_default());
        if successful {
            let (ok, event) = loner_roll(game, player_id, rng);
            events.extend(event);
            return (ok, events);
        } else if !fallback {
            return (false, events);
        }
        team_re_roll = true;
    }
    if team_re_roll {
        let (ok, team_events) = use_team_re_roll(game, re_roll_source, player_id, rng);
        events.extend(team_events);
        return (ok, events);
    }
    // Java bb2016 / bb2020 `RollMechanic.useReRoll` (bb2016 :261, bb2020 :281): `lordOfChaos =
    // LORD_OF_CHAOS == source && step instanceof HasIdForSingleUseReRoll` (every
    // AbstractStepWithReRoll); bb2025's mechanic has no such branch.
    if name == "Lord of Chaos" && game.rules != ffb_model::enums::Rules::Bb2025 {
        let (ok, lord_events) = use_lord_of_chaos(game, player_id, rng);
        events.extend(lord_events);
        return (ok, events);
    }
    let (ok, other_events) = use_pro_or_skill_re_roll(game, re_roll_source, player_id, rng, mascot_type);
    events.extend(other_events);
    (ok, events)
}

/// The single-use team re-roll of a Lord of Chaos (R3.2g).
///
/// Java `AbstractStepWithReRoll.reRollSourceSuccessfully` (:107-127) picks the lord when the
/// command arrives: the acting team's players with an unused
/// `grantsSingleUseTeamRerollWhenOnPitch`; exactly one is `playerIdForSingleUseReRoll`, more
/// than one raises the LORD_OF_CHAOS player choice (unreachable here: a star is hired once per
/// team, and only bb2020 Lord of Chaos registers the property). The state does not change
/// between that command and the step's re-run, so the lord is found here.
///
/// Then bb2020 `RollMechanic.useReRoll` :297-312 (bb2016 :277-292): report the source with
/// `successful` still false and roll 0, mark the lord's skill used, recount the team's single-use
/// re-rolls into the turn data (`UtilServerGame.updateSingleUseReRolls(turnData,
/// player.getTeam(), fieldModel)`), then the Loner roll.
fn use_lord_of_chaos(game: &mut Game, player_id: &str, rng: &mut GameRng)
    -> (bool, Vec<ffb_model::events::GameEvent>)
{
    use ffb_model::model::property::named_properties::NamedProperties;
    use ffb_model::util::util_cards::UtilCards;
    let rules = game.rules;
    let property = NamedProperties::GRANTS_SINGLE_USE_TEAM_REROLL_WHEN_ON_PITCH;
    let acting = if game.home_playing { &game.team_home } else { &game.team_away };
    let lords: Vec<String> = acting.players.iter()
        .filter(|p| UtilCards::has_unused_skill_with_property_for(p, property, rules))
        .map(|p| p.id.clone())
        .collect();
    game.report_list.add(ffb_model::report::report_re_roll::ReportReRoll::new(
        Some(player_id.to_string()),
        ReRollSource::new("Lord of Chaos"),
        false,
        0,
    ));
    if let [lord] = lords.as_slice() {
        // `pReRollSource.getSkill(game)`: the Lord of Chaos skill.
        let skill = game.player(lord)
            .and_then(|p| p.all_skill_ids().find(|id| id.properties_for(rules).contains(&property)));
        if let Some(skill) = skill {
            game.mark_skill_used(lord, skill);
        }
    }
    let home = game.team_home.has_player(player_id);
    let team = if home { &game.team_home } else { &game.team_away };
    let count = team.players.iter()
        .filter(|p| UtilCards::has_unused_skill_with_property_for(p, property, rules))
        .filter(|p| game.field_model.player_state(&p.id)
            .map(|s| !s.is_casualty() && s.base() != ffb_model::enums::PS_BANNED)
            .unwrap_or(false))
        .count() as i32;
    game.turn_data_mut().single_use_rerolls = count;
    let (ok, event) = loner_roll(game, player_id, rng);
    (ok, event.into_iter().collect())
}

/// Java `RollMechanic.useReRoll`'s Pro roll: `proRoll = rollSkill(); successful =
/// isSkillRollSuccessful(proRoll, minimumProRoll()); addReport(ReportReRoll(PRO, successful,
/// proRoll))`.
fn pro_roll(game: &mut Game, player_id: &str, rng: &mut GameRng) -> bool {
    let roll = rng.d6();
    let minimum = crate::mechanic::roll_mechanic_for(game.rules).minimum_pro_roll();
    let successful = crate::dice_interpreter::DiceInterpreter::is_skill_roll_successful(roll, minimum);
    game.report_list.add(ffb_model::report::report_re_roll::ReportReRoll::new(
        Some(player_id.to_string()),
        ReRollSource::new("Pro"),
        successful,
        roll,
    ));
    successful
}

/// Java bb2025 `RollMechanic.MASCOT_MINIMUM_ROLL` (:72).
const MASCOT_MINIMUM_ROLL: i32 = 4;

/// Java bb2025 `useReRoll` :306-307: the acting team's CONDITIONAL_REROLL inducement (Team
/// Mascot) when it has uses left. Only bb2025's mechanic has it.
fn mascot_inducement_type(game: &Game) -> Option<String> {
    if game.rules != ffb_model::enums::Rules::Bb2025 {
        return None;
    }
    let set = &crate::mechanic::bb2025::roll_mechanic::re_roll_turn_data(game).inducement_set;
    let mascot_type = set.for_usage(ffb_model::inducement::usage::Usage::CONDITIONAL_REROLL)?.to_string();
    set.has_uses_left(&mascot_type).then_some(mascot_type)
}

/// Java bb2025 `RollMechanic.useMascot` (:404-414): report the roll; the use is spent unless
/// the roll succeeded and the Team Captain saved it.
fn use_mascot(
    game: &mut Game,
    rng: &mut GameRng,
    events: &mut Vec<ffb_model::events::GameEvent>,
    mascot_roll: i32,
    successful: bool,
    fallback: bool,
    mascot_type: &str,
) {
    // 1121 :409 (n317): findReRollTeam.
    let team_id = crate::mechanic::bb2025::roll_mechanic::re_roll_team(game).id.clone();
    game.report_list.add(ffb_model::report::bb2025::report_mascot_used::ReportMascotUsed::new(
        team_id, MASCOT_MINIMUM_ROLL, mascot_roll, successful, fallback,
    ));
    if !successful || !check_team_captain(game, rng, events) {
        crate::util::util_server_inducement_use::UtilServerInducementUse::use_inducement_in_set(
            mascot_type, 1, &mut crate::mechanic::bb2025::roll_mechanic::re_roll_turn_data_mut(game).inducement_set,
        );
    }
}

/// Java `RollMechanic.useTeamReRoll` (bb2025 :432-450) and the other editions' team re-roll:
/// spend from the bank, report the source, then the Loner roll.
fn use_team_re_roll(
    game: &mut Game,
    re_roll_source: &ReRollSource,
    player_id: &str,
    rng: &mut GameRng,
) -> (bool, Vec<ffb_model::events::GameEvent>) {
    {
        // `reroll_used` is set by Java in exactly ONE place -- `bb2016/RollMechanic`'s
        // `updateTurnDataAfterReRollUsage`, which is a two-line method whose whole body is
        // `setReRollUsed(true); setReRolls(reRolls - 1)`. BB2020 and BB2025 override that method
        // (`bb2025:464-488`) and never touch the flag, so in those editions it stays false and a
        // team may spend MORE THAN ONE team re-roll in a turn, bounded only by the bank.
        //
        // The availability CHECK is shared (Java's `RollMechanic.isTeamReRollAvailable` tests
        // `!isReRollUsed()` for every edition) -- it is only the SET that is bb2016-only. Rust set
        // it unconditionally, so BB2020/BB2025 refused the SECOND re-roll of a turn: lineman bb2025
        // seed 16, home fails a dodge (die 14), re-rolls it (15, success), fails the next dodge
        // (16) and Java re-rolls again (17, success) while Rust fell over and rolled armour+injury.
        // Structurally invisible while the parity contract declined every offer.
        let is_bb2016 = game.rules == ffb_model::enums::Rules::Bb2016;
        // Java bb2025 `RollMechanic.useTeamReRoll` :435 rolls `checkTeamCaptain` FIRST and passes
        // `!rrSaved` to `updateTurnDataAfterReRollUsage`: a saved re-roll decrements nothing, yet
        // the one-drive source is still chosen and reported. BB2016/BB2020 have no Team Captain.
        let mut events = Vec::new();
        let rr_saved = game.rules == ffb_model::enums::Rules::Bb2025
            && check_team_captain(game, rng, &mut events);
        if game.rules == ffb_model::enums::Rules::Bb2025
            && game.server_revision.is_on(ffb_model::model::server_revision::sw::TEAM_CAPTAIN_SAVES_LEADER)
        {
            // 0909 bb2025 RollMechanic.useTeamReRoll (upstream 5f87cd7f6 + 87b9fb036):
            //   rrSaved = checkTeamCaptain(..);
            //   usedReRollSource = findUsedTeamReRollSource(turnData, reRollSource);
            //   if (!rrSaved) updateTurnDataAfterReRollUsage(turnData, usedReRollSource);
            //   addReport(new ReportReRoll(playerId, usedReRollSource, successful, 0));
            //   successful = checkForLoner(..)
            let selected = match re_roll_source.name.as_str() {
                "TRR" => "Team ReRoll",
                "BRILLIANT_COACHING" => "Brilliant Coaching ReRoll",
                other => other,
            };
            let td = crate::mechanic::bb2025::roll_mechanic::re_roll_turn_data_mut(game);
            let used = find_used_team_re_roll_source(td, selected);
            if !rr_saved {
                update_turn_data_after_re_roll_usage(td, used);
            }
            game.report_list.add(ffb_model::report::report_re_roll::ReportReRoll::new(
                Some(player_id.to_string()),
                ReRollSource::new(used),
                false,
                0,
            ));
            let (success, event) = loner_roll(game, player_id, rng);
            events.extend(event);
            return (success, events);
        }
        let rr_actually_used = !rr_saved;
        let td = crate::mechanic::bb2025::roll_mechanic::re_roll_turn_data_mut(game);
        // Java `RollMechanic.useTeamReRoll` (all three editions) NEVER re-checks the bank: reaching
        // useReRoll means the OFFER was made (availability is an ask-time check), and
        // `updateTurnDataAfterReRollUsage` decrements unconditionally — the counter can go
        // NEGATIVE. The stale-reRollSource re-entry (ARM_BAR answer into StepMoveDodge) reaches
        // this with the bank already empty, and Java spends anyway and re-rolls (chaos bb2025
        // seed 40 @1e6 i=8: Java's second spend at bank 0 → Loner 6 → fresh dodge 6 → the move
        // continues; Rust's `if rerolls > 0` guard returned false → fall + turnover). The guard
        // was a Rust invention; `rerolls` is i32 and may go negative exactly as Java's does.
        {
            if rr_actually_used {
                td.rerolls -= 1;
            }
            if is_bb2016 {
                td.reroll_used = true;
            }
            // Java `RollMechanic.updateTurnDataAfterReRollUsage` (`bb2025:464-488`) spends the
            // ONE-DRIVE re-rolls FIRST: alongside the pool it decrements the first non-zero
            // one-drive counter, in this order, and returns that source for the report.
            //
            // Rust decremented only the pool. The counter therefore still read 1 at the end of the
            // drive, where `StepEndTurn::remove_rerolls_lasting_for_drive` subtracts the sum back
            // out again -- so a re-roll that had already been SPENT was clawed back a second time,
            // costing the team a PERMANENT re-roll. Measured on lineman bb2025 seed 1 with the
            // `reroll` rung on: home granted Brilliant Coaching at the half-2 kickoff (3 -> 4),
            // spent it (4 -> 3), then lost another at the final whistle (3 -> 2) where Java ends
            // on 3. Structurally invisible until an agent actually ACCEPTS a re-roll -- under the
            // random parity contract every offer is declined, so the counters never move and the
            // double-subtraction has nothing to bite.
            // Java `updateTurnDataAfterReRollUsage` returns the one-drive source it spent, and
            // `useTeamReRoll` reports THAT source, else Leader, else the team re-roll itself —
            // `new ReportReRoll(pid, source, successful=false, 0)` — BEFORE the Loner check. Rust
            // reported nothing here, so every team re-roll was missing from the stream (H.50).
            let spend = rr_actually_used as i32;
            let used_additional = if td.rerolls_brilliant_coaching_one_drive > 0 {
                td.rerolls_brilliant_coaching_one_drive -= spend;
                Some("Brilliant Coaching ReRoll")
            } else if td.rerolls_pump_up_the_crowd_one_drive > 0 {
                td.rerolls_pump_up_the_crowd_one_drive -= spend;
                Some("Pump up the Crowd")
            } else if td.reroll_show_star_one_drive > 0 {
                td.reroll_show_star_one_drive -= spend;
                Some("Star of the Show")
            } else {
                None
            };
            let leader_available = td.leader_state == ffb_model::enums::LeaderState::Available;
            let report_source = match used_additional {
                Some(name) => name.to_string(),
                None if leader_available => {
                    td.leader_state = ffb_model::enums::LeaderState::Used;
                    "Leader".to_string()
                }
                None => match re_roll_source.name.as_str() {
                    // Rust's internal tag for Java's `ReRollSources.TEAM_RE_ROLL`.
                    "TRR" => "Team ReRoll".to_string(),
                    other => other.to_string(),
                },
            };
            game.report_list.add(ffb_model::report::report_re_roll::ReportReRoll::new(
                Some(player_id.to_string()),
                ReRollSource::new(&report_source),
                false,
                0,
            ));
            let (success, event) = loner_roll(game, player_id, rng);
            events.extend(event);
            return (success, events);
        }
    }

}

/// 0909 bb2025 `RollMechanic.isSpecialReRollSourceAvailable` (upstream 87b9fb036): a one-drive
/// source with re-rolls left.
fn is_special_re_roll_source_available(td: &ffb_model::model::turn_data::TurnData, source: &str) -> bool {
    match source {
        "Brilliant Coaching ReRoll" => td.rerolls_brilliant_coaching_one_drive > 0,
        "Pump up the Crowd" => td.rerolls_pump_up_the_crowd_one_drive > 0,
        "Star of the Show" => td.reroll_show_star_one_drive > 0,
        _ => false,
    }
}

/// 0909 bb2025 `RollMechanic.findUsedTeamReRollSource` (upstream 87b9fb036): the selected
/// one-drive source if it has re-rolls left; LEADER if selected and available; else the first
/// one-drive source with re-rolls left (`firstAvailableSpecialReRollSource`: Brilliant Coaching,
/// Pump up the Crowd, Star of the Show); else LEADER if available; else TEAM_RE_ROLL.
fn find_used_team_re_roll_source(td: &ffb_model::model::turn_data::TurnData, selected: &str) -> &'static str {
    let leader_available = td.leader_state == ffb_model::enums::LeaderState::Available;
    for special in ["Brilliant Coaching ReRoll", "Pump up the Crowd", "Star of the Show"] {
        if special == selected && is_special_re_roll_source_available(td, special) {
            return special;
        }
    }
    if selected == "Leader" && leader_available {
        return "Leader";
    }
    for special in ["Brilliant Coaching ReRoll", "Pump up the Crowd", "Star of the Show"] {
        if is_special_re_roll_source_available(td, special) {
            return special;
        }
    }
    if leader_available {
        return "Leader";
    }
    "Team ReRoll"
}

/// 0909 bb2025 `RollMechanic.updateTurnDataAfterReRollUsage(turnData, usedReRollSource)`
/// (upstream 87b9fb036): the bank loses one; a one-drive source with re-rolls left loses one,
/// else a used LEADER that is available becomes USED.
fn update_turn_data_after_re_roll_usage(td: &mut ffb_model::model::turn_data::TurnData, used: &str) {
    td.rerolls -= 1;
    if is_special_re_roll_source_available(td, used) {
        match used {
            "Brilliant Coaching ReRoll" => td.rerolls_brilliant_coaching_one_drive -= 1,
            "Pump up the Crowd" => td.rerolls_pump_up_the_crowd_one_drive -= 1,
            _ => td.reroll_show_star_one_drive -= 1,
        }
        return;
    }
    if used == "Leader" && td.leader_state == ffb_model::enums::LeaderState::Available {
        td.leader_state = ffb_model::enums::LeaderState::Used;
    }
}

// ── §U1.5 EXPLICIT_TEAM_RE_ROLL_SOURCES (1121 bb2025 RollMechanic, ReRollSourceComposer) ──

/// Java `ReRollSources.TEAM_RE_ROLL` / `DRIVE_BONUS_RE_ROLL` by name.
const TEAM_RE_ROLL: &str = "Team ReRoll";
const DRIVE_BONUS_RE_ROLL: &str = "Drive Bonus ReRoll";

/// 1121 `ReRollSourceComposition`: whether the source rolls Pro, uses the mascot, and which team
/// re-roll (TEAM_RE_ROLL, DRIVE_BONUS_RE_ROLL or none) backs it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ReRollSourceComposition {
    pro: bool,
    mascot: bool,
    team_re_roll_source: Option<&'static str>,
}

/// 1121 `ReRollSourceComposer.decompose` (`ReRollSourceComposer.java:17-40`, the COMPOSITIONS
/// map): the parts of a composed source, None for every other source. Rust spells
/// TEAM_RE_ROLL "TRR".
fn decompose(name: &str) -> Option<ReRollSourceComposition> {
    let c = |pro, mascot, team_re_roll_source| Some(ReRollSourceComposition { pro, mascot, team_re_roll_source });
    match name {
        "TRR" | TEAM_RE_ROLL => c(false, false, Some(TEAM_RE_ROLL)),
        DRIVE_BONUS_RE_ROLL => c(false, false, Some(DRIVE_BONUS_RE_ROLL)),
        "Team Mascot" => c(false, true, None),
        "Mascot TRR" => c(false, true, Some(TEAM_RE_ROLL)),
        "Mascot Drive Bonus" => c(false, true, Some(DRIVE_BONUS_RE_ROLL)),
        "Pro" => c(true, false, None),
        "Pro TRR" => c(true, false, Some(TEAM_RE_ROLL)),
        "Pro Drive Bonus" => c(true, false, Some(DRIVE_BONUS_RE_ROLL)),
        "Pro Mascot" => c(true, true, None),
        "Pro Mascot TRR" => c(true, true, Some(TEAM_RE_ROLL)),
        "Pro Mascot Drive Bonus" => c(true, true, Some(DRIVE_BONUS_RE_ROLL)),
        _ => None,
    }
}

/// 1121 `new ReRollSourceComposer().decompose(source)` then `isPro()`: whether the source is Pro
/// or a Pro composition.
pub fn is_pro_composition(name: &str) -> bool {
    decompose(name).is_some_and(|c| c.pro)
}

/// 1121 bb2025 `RollMechanic.useProReRoll` (:336-353): no Pro or Pro used -> false; else mark Pro
/// used (usedPro, `markSkillUsed` for a tracked skill), roll it, and when it fails and the source
/// has a fallback that grants a re-roll, roll Pro again.
fn use_pro_re_roll(game: &mut Game, composition: ReRollSourceComposition, player_id: &str, rng: &mut GameRng)
    -> (bool, Vec<ffb_model::events::GameEvent>)
{
    use ffb_model::model::property::named_properties::NamedProperties;
    let mut events = Vec::new();
    let state = game.field_model.player_state(player_id).unwrap_or_default();
    let pro_skill = game.player(player_id)
        .and_then(|p| p.skill_id_with_property(NamedProperties::CAN_REROLL_ONCE_PER_TURN));
    let Some(pro_skill) = pro_skill else { return (false, events) };
    if state.has_used_pro() {
        return (false, events);
    }
    game.field_model.set_player_state(player_id, state.change_used_pro(true));
    mark_tracked_skill_used(game, player_id, pro_skill);
    let mut successful = pro_roll(game, player_id, rng);
    let has_fallback = composition.mascot || composition.team_re_roll_source.is_some();
    if !successful && has_fallback {
        let (granted, team_events) = use_team_re_rolls(game, composition, player_id, rng);
        events.extend(team_events);
        if granted {
            successful = pro_roll(game, player_id, rng);
        }
    }
    (successful, events)
}

/// 1121 bb2025 `RollMechanic.markSkillUsed` (:322-331): only a skill tracked outside the
/// activation, on the acting player when the roller is the acting player, else on the player.
fn mark_tracked_skill_used(game: &mut Game, player_id: &str, skill: ffb_model::enums::SkillId) {
    if skill.usage_type_for(game.rules).track_outside_activation() {
        crate::step::util_server_steps::mark_skill_used(game, player_id, skill);
    }
}

/// 1121 bb2025 `RollMechanic.useTeamReRolls` (:367-389): the mascot (when the source has it and
/// it is available), then the team re-roll part; a part that is not available counts as failed.
fn use_team_re_rolls(game: &mut Game, composition: ReRollSourceComposition, player_id: &str, rng: &mut GameRng)
    -> (bool, Vec<ffb_model::events::GameEvent>)
{
    let mut events = Vec::new();
    let mechanic = crate::mechanic::roll_mechanic_for(game.rules);
    let (team_available, mascot_available) = match game.player(player_id) {
        Some(player) => (
            composition.team_re_roll_source.is_some_and(|source|
                mechanic.is_team_re_roll_available(game, player)
                    && find_used_team_re_roll_source_by_selection(crate::mechanic::bb2025::roll_mechanic::re_roll_turn_data(game), source).is_some()),
            mechanic.is_mascot_available(game, player),
        ),
        None => (false, false),
    };
    if composition.mascot && mascot_available {
        let mascot_type = crate::mechanic::bb2025::roll_mechanic::re_roll_turn_data(game).inducement_set
            .for_usage(ffb_model::inducement::usage::Usage::CONDITIONAL_REROLL)
            .map(|s| s.to_string()).unwrap_or_default();
        let mascot_roll = rng.d6();
        let successful = mascot_roll >= MASCOT_MINIMUM_ROLL;
        use_mascot(game, rng, &mut events, mascot_roll, successful, !successful && team_available, &mascot_type);
        if successful {
            let (ok, event) = loner_roll(game, player_id, rng);
            events.extend(event);
            return (ok, events);
        }
    }
    if !team_available {
        return (false, events);
    }
    let source = composition.team_re_roll_source.unwrap_or(TEAM_RE_ROLL);
    // 1121 `useTeamReRoll` (:434-449): Team Captain first, then the source actually spent.
    let rr_saved = check_team_captain(game, rng, &mut events);
    let td = crate::mechanic::bb2025::roll_mechanic::re_roll_turn_data_mut(game);
    let used = find_used_team_re_roll_source_by_selection(td, source).unwrap_or(TEAM_RE_ROLL);
    if !rr_saved {
        update_turn_data_after_re_roll_usage(td, used);
    }
    game.report_list.add(ffb_model::report::report_re_roll::ReportReRoll::new(
        Some(player_id.to_string()), ReRollSource::new(used), false, 0));
    let (ok, event) = loner_roll(game, player_id, rng);
    events.extend(event);
    (ok, events)
}

/// 1121 bb2025 `RollMechanic.regularReRolls` (:396-404): the bank without the drive bonus
/// re-rolls and an available Leader.
fn regular_re_rolls(td: &ffb_model::model::turn_data::TurnData) -> i32 {
    let mut re_rolls = td.rerolls - td.rerolls_brilliant_coaching_one_drive
        - td.rerolls_pump_up_the_crowd_one_drive - td.reroll_show_star_one_drive;
    if td.leader_state == ffb_model::enums::LeaderState::Available {
        re_rolls -= 1;
    }
    re_rolls
}

/// 1121 bb2025 `RollMechanic.findDriveBonusReRollSource` (:490-495): the first drive bonus source
/// with re-rolls left (Brilliant Coaching, Pump up the Crowd, Star of the Show).
fn find_drive_bonus_re_roll_source(td: &ffb_model::model::turn_data::TurnData) -> Option<&'static str> {
    ["Brilliant Coaching ReRoll", "Pump up the Crowd", "Star of the Show"].into_iter()
        .find(|source| is_special_re_roll_source_available(td, source))
}

/// 1121 bb2025 `RollMechanic.findUsedTeamReRollSource` (:461-477): DRIVE_BONUS_RE_ROLL -> the
/// first drive bonus source; TEAM_RE_ROLL -> Leader, else a regular re-roll, else a drive bonus
/// source; any other selection -> none.
fn find_used_team_re_roll_source_by_selection(td: &ffb_model::model::turn_data::TurnData, selected: &str)
    -> Option<&'static str>
{
    if selected == DRIVE_BONUS_RE_ROLL {
        return find_drive_bonus_re_roll_source(td);
    }
    if selected != TEAM_RE_ROLL {
        return None;
    }
    if td.leader_state == ffb_model::enums::LeaderState::Available {
        return Some("Leader");
    }
    if regular_re_rolls(td) > 0 {
        return Some(TEAM_RE_ROLL);
    }
    find_drive_bonus_re_roll_source(td)
}

/// Java `RollMechanic.useReRoll` past the team re-roll: the Pro branch (a source whose skill is
/// Pro: PRO, and in bb2025 PRO_TRR / PRO_MASCOT / PRO_MASCOT_TRR, whose superior is PRO), then
/// any other skill source.
fn use_pro_or_skill_re_roll(
    game: &mut Game,
    re_roll_source: &ReRollSource,
    player_id: &str,
    rng: &mut GameRng,
    mascot_type: Option<String>,
) -> (bool, Vec<ffb_model::events::GameEvent>) {
    // Java `RollMechanic.useReRoll`, PRO branch (all three editions): spending Pro is itself a
    // roll. `successful = canRerollOncePerTurn && !playerState.hasUsedPro()`; only then mark
    // usedPro, roll the skill die against `minimumProRoll()` and report `ReportReRoll(PRO,
    // successful, roll)`. Afterwards the skill is marked used on the acting player. Rust sent Pro
    // down the generic skill branch below -- no die, no usedPro bit, a roll-less report -- which
    // stayed invisible until an agent first accepted a block Pro re-roll (BACKLOG §K item 6).
    let name = re_roll_source.name.as_str();
    let pro_combination = game.rules == ffb_model::enums::Rules::Bb2025
        && matches!(name, "Pro TRR" | "Pro Mascot" | "Pro Mascot TRR");
    if name == "Pro" || pro_combination {
        use ffb_model::model::property::named_properties::NamedProperties;
        let mut events = Vec::new();
        let state = game.field_model.player_state(player_id).unwrap_or_default();
        let pro_skill = game.player(player_id)
            .and_then(|p| p.skill_id_with_property(NamedProperties::CAN_REROLL_ONCE_PER_TURN));
        let mut successful = pro_skill.is_some() && !state.has_used_pro();
        if successful {
            game.field_model.set_player_state(player_id, state.change_used_pro(true));
            successful = pro_roll(game, player_id, rng);
            // Java bb2025 :343-381: a failed Pro roll on a combined source tries the Mascot,
            // then the team re-roll; each success re-rolls Pro. These paths return before the
            // skill is marked used.
            if !successful && pro_combination {
                let pro_mascot = matches!(name, "Pro Mascot" | "Pro Mascot TRR") && mascot_type.is_some();
                if pro_mascot {
                    let mascot_roll = rng.d6();
                    let mascot_ok = mascot_roll >= MASCOT_MINIMUM_ROLL;
                    let fallback = !mascot_ok && name == "Pro Mascot TRR" && crate::mechanic::bb2025::roll_mechanic::re_roll_turn_data(game).rerolls > 0;
                    use_mascot(game, rng, &mut events, mascot_roll, mascot_ok, fallback, mascot_type.as_deref().unwrap_or_default());
                    if mascot_ok {
                        let (loner_ok, event) = loner_roll(game, player_id, rng);
                        events.extend(event);
                        return (loner_ok && pro_roll(game, player_id, rng), events);
                    } else if !fallback {
                        return (false, events);
                    }
                }
                if matches!(name, "Pro TRR" | "Pro Mascot TRR") {
                    let (team_ok, team_events) = use_team_re_roll(game, &ReRollSource::new("TRR"), player_id, rng);
                    events.extend(team_events);
                    return (team_ok && pro_roll(game, player_id, rng), events);
                }
            }
        }
        if let Some(skill) = pro_skill {
            crate::step::util_server_steps::mark_skill_used(game, player_id, skill);
        }
        return (successful, events);
    }

    // Skill-based re-roll: mark the skill as used.
    use ffb_model::enums::SkillId;
    let skill_name = re_roll_source.name.clone();

    // Try to find the matching SkillId by name (via Debug name or skill id name()).
    let player_opt = game.team_home.player_mut(player_id)
        .or_else(|| game.team_away.player_mut(player_id));
    if let Some(player) = player_opt {
        let skill_ids: Vec<SkillId> = player.all_skill_ids().collect();
        for id in skill_ids {
            // Java's ReRollSource carries the skill's DISPLAY name ("Monstrous Mouth"); the bb2016/
            // bb2020 Monstrous Mouth catch hook records exactly that, which matched neither the
            // Debug nor the class name, so the re-roll was never consumed and the failed catch
            // bounced (star tier: Guffle Pussmaw, nurgle vs chaos_chaosogre bb2020 seed 1).
            if format!("{:?}", id) == skill_name || id.class_name() == skill_name.as_str()
                || id.category_and_name_for(game.rules).1 == skill_name.as_str()
            {
                // Java (bb2025 RollMechanic.useReRoll, skill branch): `successful` is
                // `!player.isUsed(skill)` for a skill tracked outside its activation, else
                // `hasSkill` (true here — the id came from the player); then
                // `addReport(new ReportReRoll(pid, reRollSource, successful, 0))`.
                let tracked = id.usage_type_for(game.rules).track_outside_activation();
                let successful = if tracked { !player.used_skills.contains(&id) } else { true };
                // Java bb2025 :391-397: only a tracked skill is marked -- `actingPlayer.markSkillUsed`
                // when the roller IS the acting player, else `player.markUsed`. bb2016/bb2020 mark the
                // acting player for EVERY skill (`markSkillUsed`) and a non-acting roller's skill only
                // when tracked. `markSkillUsed` reaches the Player only for a tracked skill, so an
                // untracked skill never lands in the client-visible `Player.usedSkills`.
                let acting = game.acting_player.player_id.as_deref() == Some(player_id);
                if acting && (tracked || game.rules != ffb_model::enums::Rules::Bb2025) {
                    game.acting_player.used_skills.insert(id);
                }
                if tracked {
                    player.used_skills.insert(id);
                }
                game.report_list.add(ffb_model::report::report_re_roll::ReportReRoll::new(
                    Some(player_id.to_string()),
                    ReRollSource::new(id.category_and_name_for(game.rules).1),
                    successful,
                    0,
                ));
                // Java `return successful` -- Rust returned true even for a spent skill, so the
                // stale-source re-entry (ARM_BAR answer into StepMoveDodge) re-rolled a dodge with
                // an already-used Dodge skill (star tier: Akhorne, nippon vs chaos_troll bb2025).
                return (successful, Vec::new());
            }
        }
    }

    (false, Vec::new())
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod mascot_tests {
    use super::*;
    use ffb_model::enums::{ReRollSource, Rules};
    use ffb_model::inducement::inducement::Inducement;
    use ffb_model::inducement::usage::Usage;
    use ffb_model::report::report_id::ReportId;
    use ffb_model::util::rng::GENERAL_DICE_CATEGORY;

    /// A bb2025 game, home acting, one Team Mascot use and `rerolls` team re-rolls, at the 3.2.0
    /// base (these tests cite the 3.2.0 RollMechanic; §U1.5's 1121 side has its own below).
    fn game(rerolls: i32) -> Game {
        let mut g = Game::new(
            crate::step::framework::test_team("home", 0),
            crate::step::framework::test_team("away", 0),
            Rules::Bb2025,
        );
        g.server_revision = ffb_model::model::server_revision::ServerRevision::base();
        g.home_playing = true;
        g.turn_data_home.rerolls = rerolls;
        g.turn_data_home.inducement_set.add_inducement(Inducement::new("teamMascot", 1, vec![Usage::CONDITIONAL_REROLL]));
        g
    }

    fn rng(dice: &[i32]) -> GameRng {
        let mut r = GameRng::new(0);
        dice.iter().for_each(|d| r.add_test_roll(GENERAL_DICE_CATEGORY, *d));
        r
    }

    fn mascot_uses(g: &Game) -> i32 {
        g.turn_data_home.inducement_set.get("teamMascot").map(|i| i.get_uses()).unwrap_or(-1)
    }

    /// `Game::command_re_roll_source` (Rust-only, not state) stands for the step field Java's
    /// `AbstractStepWithReRoll.handleCommand` CLIENT_USE_SKILL arm (:61-67) sets
    /// (`setReRollSource(skill.getRerollSource(SINGLE_DIE))`) before re-running the step: the
    /// source `RollMechanic.useReRoll` then spends. Rust steps record "TRR" at the offer, so the
    /// command's source must win over the step's, and is spent once.
    #[test]
    fn the_command_re_roll_source_wins_over_the_steps_and_is_taken() {
        let mut g = game(2);
        g.command_re_roll_source = Some(ReRollSource::new("Brilliant Coaching ReRoll"));
        let ok = use_reroll(&mut g, &ReRollSource::new("TRR"), "p1", &mut GameRng::new(0));
        assert!(!ok, "the command's source re-rolls nothing (see the test below)");
        assert_eq!(g.turn_data_home.rerolls, 2, "the step's TRR is not spent");
        assert!(g.command_re_roll_source.is_none(), "taken by the one use");
    }

    /// bb2025 RollMechanic.useReRoll :294-401: BRILLIANT_COACHING named as the source is neither
    /// TEAM_RE_ROLL nor a mascot nor a skill, so no branch runs and `successful` stays false: no
    /// die, nothing spent, no report (FUMBBL replay 1965389 cmd 92).
    #[test]
    fn a_brilliant_coaching_source_re_rolls_nothing() {
        let mut g = game(2);
        let mut r = GameRng::new(0);
        let ok = use_reroll(&mut g, &ReRollSource::new("Brilliant Coaching ReRoll"), "p1", &mut r);
        assert!(!ok);
        assert_eq!(g.turn_data_home.rerolls, 2);
        assert_eq!(mascot_uses(&g), 0, "the mascot is not spent");
        assert_eq!(r.call_count, 0);
        assert!(!g.report_list.has_report(ReportId::RE_ROLL));
    }

    /// RollMechanic.useReRoll :309-321: a Mascot roll of 4+ re-rolls (then Loner), the use is
    /// spent (no Team Captain), the bank untouched, ReportMascotUsed written.
    #[test]
    fn a_successful_mascot_re_rolls_and_spends_the_mascot() {
        let mut g = game(2);
        let ok = use_reroll(&mut g, &ReRollSource::new("Team Mascot"), "p1", &mut rng(&[4]));
        assert!(ok);
        assert_eq!(mascot_uses(&g), 1);
        assert_eq!(g.turn_data_home.rerolls, 2);
        assert!(g.report_list.has_report(ReportId::MASCOT_USED));
    }

    /// :315-322: a failed Team Mascot is no re-roll; a failed Mascot TRR with a re-roll in the
    /// bank falls back to the team re-roll.
    #[test]
    fn a_failed_mascot_trr_falls_back_to_the_team_re_roll() {
        let mut g = game(1);
        assert!(!use_reroll(&mut g, &ReRollSource::new("Team Mascot"), "p1", &mut rng(&[3])));
        assert_eq!((mascot_uses(&g), g.turn_data_home.rerolls), (1, 1));

        let mut g = game(1);
        assert!(use_reroll(&mut g, &ReRollSource::new("Mascot TRR"), "p1", &mut rng(&[3])));
        assert_eq!((mascot_uses(&g), g.turn_data_home.rerolls), (1, 0));
        assert!(g.report_list.has_report(ReportId::RE_ROLL));

        let mut g = game(0);
        assert!(!use_reroll(&mut g, &ReRollSource::new("Mascot TRR"), "p1", &mut rng(&[3])));
    }

    /// :334-381: Pro first; a failed Pro roll on PRO_TRR spends the team re-roll and rolls Pro
    /// again.
    #[test]
    fn pro_trr_spends_the_team_re_roll_after_a_failed_pro_roll() {
        use ffb_model::enums::{PlayerState, SkillId, PS_STANDING};
        use ffb_model::model::skill_def::SkillWithValue;
        let mut g = game(1);
        g.team_home.players.push(ffb_model::model::player::Player {
            id: "pro".into(), name: "pro".into(), nr: 1,
            starting_skills: vec![SkillWithValue { skill_id: SkillId::Pro, value: None }],
            ..Default::default()
        });
        g.field_model.set_player_state("pro", PlayerState::new(PS_STANDING));
        let ok = use_reroll(&mut g, &ReRollSource::new("Pro TRR"), "pro", &mut rng(&[1, 5]));
        assert!(ok);
        assert_eq!(g.turn_data_home.rerolls, 0);
        assert!(g.field_model.player_state("pro").unwrap().has_used_pro());
    }

    /// bb2020 `RollMechanic.useReRoll` :281, :297-312 with `AbstractStepWithReRoll`
    /// :107-127: a dodger re-rolls with his team's Lord of Chaos source. The bank is untouched,
    /// the report names "Lord of Chaos" with roll 0, the lord's skill is marked used and the
    /// single-use count drops to 0. Before R3.2g the source fell into the skill branch, where the
    /// dodger has no Lord of Chaos: no re-roll.
    #[test]
    fn a_lord_of_chaos_re_roll_spends_the_lords_single_use() {
        use ffb_model::enums::{PlayerState, SkillId, PS_STANDING};
        use ffb_model::model::skill_def::SkillWithValue;
        let mut g = game(2);
        g.rules = Rules::Bb2020;
        for (id, skills) in [("lord", vec![SkillId::LordOfChaos]), ("dodger", vec![])] {
            g.team_home.players.push(ffb_model::model::player::Player {
                id: id.into(), name: id.into(), nr: 1,
                starting_skills: skills.into_iter().map(|skill_id| SkillWithValue { skill_id, value: None }).collect(),
                ..Default::default()
            });
            g.field_model.set_player_state(id, PlayerState::new(PS_STANDING));
        }
        g.turn_data_home.single_use_rerolls = 1;
        let ok = use_reroll(&mut g, &ReRollSource::new("Lord of Chaos"), "dodger", &mut rng(&[]));
        assert!(ok);
        assert_eq!(g.turn_data_home.rerolls, 2);
        assert_eq!(g.turn_data_home.single_use_rerolls, 0);
        assert!(g.player("lord").unwrap().used_skills.contains(&SkillId::LordOfChaos));
        assert!(g.report_list.has_report(ReportId::RE_ROLL));

        // bb2025's mechanic has no Lord of Chaos branch (and its skill grants no single use).
        let mut g2 = game(2);
        g2.team_home.players.push(ffb_model::model::player::Player {
            id: "dodger".into(), name: "dodger".into(), nr: 1, ..Default::default()
        });
        assert!(!use_reroll(&mut g2, &ReRollSource::new("Lord of Chaos"), "dodger", &mut rng(&[])));
    }

    /// Java bb2020 RollMechanic.java:246 `singleUseReRollOption = isSingleUseReRollAvailable` and
    /// :256-257 `dialogShown = teamReRollOption || proOption || singleUseReRollOption || ...`: with
    /// the bank empty, Lord of Chaos's single use alone shows the DialogReRollParameter (naming
    /// LORD_OF_CHAOS, :263) and the step waits (cert25 star: Lord Borak's team, 16 bb2020 cells,
    /// e.g. elf_vs_chaos seed 1200621).
    #[test]
    fn a_lord_of_chaos_single_use_alone_raises_the_re_roll_dialog() {
        use ffb_model::dialog::dialog_parameter_factory::DialogParameter;
        use ffb_model::enums::{PlayerState, PS_STANDING, TurnMode};
        let mut g = game(0);
        g.rules = Rules::Bb2020;
        g.home_playing = true;
        g.set_turn_mode(TurnMode::Regular);
        g.team_home.players.push(ffb_model::model::player::Player {
            id: "dodger".into(), name: "dodger".into(), nr: 1, ..Default::default()
        });
        g.field_model.set_player_state("dodger", PlayerState::new(PS_STANDING));
        g.acting_player.player_id = Some("dodger".into());
        assert!(ask_for_reroll_if_available_for(&mut g, Some("dodger"), "DODGE", 4, false).is_none(),
            "nothing to offer without the single use");
        g.turn_data_home.single_use_rerolls = 1;
        let offer = ask_for_reroll_if_available_for(&mut g, Some("dodger"), "DODGE", 4, false);
        assert!(matches!(offer, Some(AgentPrompt::ReRollOffer { team_re_roll_option: false, .. })), "{offer:?}");
        match &g.dialog_parameter {
            Some(DialogParameter::ReRoll(p)) => {
                assert!(!p.team_re_roll_option);
                assert_eq!(p.single_use_re_roll_source.as_ref().map(|s| s.name.as_str()), Some("Lord of Chaos"));
            }
            other => panic!("expected DialogReRollParameter, got {other:?}"),
        }
    }

    /// bb2025 askForReRollIfAvailable :255-282: a Team Mascot with uses left raises the offer
    /// (and lists MASCOT) with no team re-roll in the bank.
    #[test]
    fn a_mascot_alone_raises_the_re_roll_offer() {
        use ffb_model::dialog::dialog_parameter_factory::DialogParameter;
        use ffb_model::enums::{PlayerState, ReRollProperty, PS_STANDING};
        let mut g = game(0);
        g.team_home.players.push(ffb_model::model::player::Player { id: "p1".into(), nr: 1, ..Default::default() });
        g.field_model.set_player_state("p1", PlayerState::new(PS_STANDING));
        let prompt = ask_for_reroll_if_available_for(&mut g, Some("p1"), "DODGE", 4, false);
        assert!(prompt.is_some(), "the mascot alone is an actual re-roll");
        let Some(DialogParameter::ReRollProperties(p)) = &g.dialog_parameter else { panic!("no dialog") };
        assert!(p.re_roll_properties.contains(&Some(ReRollProperty::Mascot)));
        assert!(!p.re_roll_properties.contains(&Some(ReRollProperty::Trr)));

        let mut g = game(0);
        g.turn_data_home.inducement_set = Default::default();
        g.team_home.players.push(ffb_model::model::player::Player { id: "p1".into(), nr: 1, ..Default::default() });
        assert!(ask_for_reroll_if_available_for(&mut g, Some("p1"), "DODGE", 4, false).is_none(),
            "no mascot, no team re-roll: no offer");
    }

    /// Only bb2025's mechanic knows the Mascot: elsewhere the source is no skill, no re-roll.
    #[test]
    fn no_mascot_outside_bb2025() {
        let mut g = game(1);
        g.rules = Rules::Bb2020;
        assert!(!use_reroll(&mut g, &ReRollSource::new("Team Mascot"), "p1", &mut rng(&[6])));
        assert_eq!(mascot_uses(&g), 0);
    }
}

#[cfg(test)]
mod tests {
    /// The re-rolled action a dialog names (Java `ReRolledActions`, ffb-common ReRolledActions.java
    /// :21-22): bb2016 StepGoForIt asks with GO_FOR_IT ("Go For It", bb2016/move/StepGoForIt.java
    /// :171-181), bb2020 and bb2025 StepGoForIt with RUSH ("Rush", bb2020/move/StepGoForIt.java
    /// :242); bb2025 StepGettingEven with GETTING_EVEN ("Getting Even"), keyed by that value here.
    #[test]
    fn the_dialog_names_java_s_re_rolled_action() {
        use ffb_model::enums::Rules;
        assert_eq!(super::java_re_rolled_action_name(Rules::Bb2016, "GO_FOR_IT"), Some("Go For It"));
        assert_eq!(super::java_re_rolled_action_name(Rules::Bb2020, "GFI"), Some("Rush"));
        assert_eq!(super::java_re_rolled_action_name(Rules::Bb2025, "GFI"), Some("Rush"));
        assert_eq!(super::java_re_rolled_action_name(Rules::Bb2025, "Getting Even"), Some("Getting Even"));
        assert_eq!(super::java_re_rolled_action_name(Rules::Bb2025, "NOT_AN_ACTION"), None);
    }

    /// Java bb2016 BoneHeadBehaviour.java:53 / ReallyStupidBehaviour.java:57 /
    /// TakeRootBehaviour.java:44 ask with `ReRolledActionFactory.forSkill(game, skill)`
    /// (ReRolledActionFactory.java:31-38): the action whose name resolves to the edition's skill
    /// (ReRolledAction.java:29-35). bb2016's skill is "Bone-Head" (skill/bb2016/BoneHead.java:25)
    /// so the dialog names BONEHEAD ("Bone-Head", ReRolledActions.java:33); bb2020/bb2025's
    /// "Bone Head" (skill/bb2020/BoneHead.java:25) names BONE_HEAD (ReRolledActions.java:32).
    /// Really Stupid and Take Root carry one name in every edition (skill/bb2016/ReallyStupid.java
    /// :30, TakeRoot.java:25).
    #[test]
    fn bb2016_bone_head_dialog_names_bone_hyphen_head() {
        use ffb_model::enums::Rules;
        assert_eq!(super::java_re_rolled_action_name(Rules::Bb2016, "BONE_HEAD"), Some("Bone-Head"));
        assert_eq!(super::java_re_rolled_action_name(Rules::Bb2020, "BONE_HEAD"), Some("Bone Head"));
        assert_eq!(super::java_re_rolled_action_name(Rules::Bb2025, "BONE_HEAD"), Some("Bone Head"));
        assert_eq!(super::java_re_rolled_action_name(Rules::Bb2016, "REALLY_STUPID"), Some("Really Stupid"));
        assert_eq!(super::java_re_rolled_action_name(Rules::Bb2016, "TAKE_ROOT"), Some("Take Root"));
    }

    /// The bb2020 Monstrous Mouth catch hook records `ReRollSource("Monstrous Mouth")` (Java's
    /// display name); `use_reroll` must resolve it to the skill and consume it.
    #[test]
    fn display_named_skill_source_is_consumed() {
        use ffb_model::enums::{ReRollSource, Rules, SkillId};
        use ffb_model::model::skill_def::SkillWithValue;
        let mut game = ffb_model::model::game::Game::new(
            crate::step::framework::test_team("home", 0),
            crate::step::framework::test_team("away", 0),
            Rules::Bb2020,
        );
        game.team_home.players.push(ffb_model::model::player::Player {
            id: "mm".into(), name: "mm".into(), nr: 1, position_id: "pos".into(),
            movement: 5, strength: 4, agility: 4, passing: 6, armour: 10,
            starting_skills: vec![SkillWithValue { skill_id: SkillId::MonstrousMouth, value: None }],
            ..Default::default()
        });
        let mut rng = ffb_model::util::rng::GameRng::new(0);
        assert!(use_reroll(&mut game, &ReRollSource::new("Monstrous Mouth"), "mm", &mut rng));
    }

    /// Java `RollMechanic.askForReRollIfAvailable` lists `ReRollProperty.PRO` alongside TRR and
    /// shows the dialog when ANY listed property `isActualReRoll()`. So a Pro carrier whose team
    /// re-roll is already spent is STILL asked. Rust never consulted the Pro check and simply
    /// stopped asking, which cost two sampler draws per missed question (imperial_nobility bb2025
    /// seed 3: `Away8` rushes, spends the TRR, fails again, and Java asks a second time).
    #[test]
    fn pro_raises_the_offer_when_the_team_reroll_bank_is_spent() {
        use ffb_model::enums::{Rules, SkillId};
        use ffb_model::model::skill_def::SkillWithValue;
        for rules in [Rules::Bb2016, Rules::Bb2020, Rules::Bb2025] {
            let mut game = ffb_model::model::game::Game::new(
                crate::step::framework::test_team("home", 0),
                crate::step::framework::test_team("away", 0),
                rules,
            );
            game.home_playing = true;
            game.team_home.players.push(ffb_model::model::player::Player {
                id: "pro1".into(), name: "pro1".into(), nr: 1, position_id: "pos".into(),
                movement: 6, strength: 3, agility: 3, passing: 3, armour: 8,
                starting_skills: vec![SkillWithValue { skill_id: SkillId::Pro, value: None }],
                ..Default::default()
            });
            game.turn_data_mut().rerolls = 0;
            // bb2020/bb2025 `eligibleForPro` additionally require the Pro carrier to BE the
            // acting player, upright, in a Regular/Blitz turn; bb2016's is unconditionally true.
            game.set_turn_mode(ffb_model::enums::TurnMode::Regular);
            game.acting_player.player_id = Some("pro1".into());
            game.acting_player.has_moved = true;

            let offer = ask_for_reroll_if_available_inner(
                &mut game, Some("pro1"), "GFI", 2, false, None);
            // Every edition asks (Java shows the dialog). bb2016 / bb2020 (R3.2g) raise it with
            // `team_re_roll_option: false` -- Java's DialogReRollParameter.isTeamReRollOption --
            // so the agents decline it draw-free as ParityRunner does; bb2025's
            // DialogReRollPropertiesParameter passes `true`. The bb2016 / bb2020 dialog lists Pro.
            match offer {
                Some(AgentPrompt::ReRollOffer { team_re_roll_option, .. }) =>
                    assert_eq!(team_re_roll_option, rules == Rules::Bb2025, "{rules:?}"),
                other => panic!("{rules:?}: expected a Pro-only offer, got {other:?}"),
            }
            if rules != Rules::Bb2025 {
                assert!(matches!(&game.dialog_parameter,
                    Some(ffb_model::dialog::dialog_parameter_factory::DialogParameter::ReRoll(p)) if p.pro_re_roll_option),
                    "{rules:?}: DialogReRollParameter with the Pro option");
            }

            // A player without Pro is asked nothing once the bank is empty.
            game.team_home.players.push(ffb_model::model::player::Player {
                id: "plain".into(), name: "plain".into(), nr: 2, position_id: "pos".into(),
                movement: 6, strength: 3, agility: 3, passing: 3, armour: 8,
                ..Default::default()
            });
            game.acting_player.player_id = Some("plain".into());
            assert!(ask_for_reroll_if_available_inner(
                &mut game, Some("plain"), "GFI", 2, false, None).is_none(),
                "{rules:?}: without Pro there is nothing left to offer");
        }
    }

    /// bb2025 alone carries `passiveReRollActions` (the two Swoop rolls); bb2016/bb2020 have no
    /// such exclusion, so Pro is offered for every action there.
    #[test]
    fn bb2025_excludes_the_passive_swoop_actions_from_the_pro_offer() {
        use ffb_model::enums::{Rules, SkillId};
        use ffb_model::model::skill_def::SkillWithValue;
        let mk = |rules| {
            let mut game = ffb_model::model::game::Game::new(
                crate::step::framework::test_team("home", 0),
                crate::step::framework::test_team("away", 0),
                rules,
            );
            game.home_playing = true;
            game.team_home.players.push(ffb_model::model::player::Player {
                id: "pro1".into(), name: "pro1".into(), nr: 1, position_id: "pos".into(),
                movement: 6, strength: 3, agility: 3, passing: 3, armour: 8,
                starting_skills: vec![SkillWithValue { skill_id: SkillId::Pro, value: None }],
                ..Default::default()
            });
            game.turn_data_mut().rerolls = 0;
            game.set_turn_mode(ffb_model::enums::TurnMode::Regular);
            game.acting_player.player_id = Some("pro1".into());
            game.acting_player.has_moved = true;
            game
        };
        for action in ["SWOOP_DISTANCE", "SWOOP_DIRECTION"] {
            assert!(ask_for_reroll_if_available_inner(
                &mut mk(Rules::Bb2025), Some("pro1"), action, 2, false, None).is_none(),
                "bb2025 must not offer Pro for the passive {action}");
            // bb2020 has no passive exclusion: Pro is listed (an offer the agents decline
            // draw-free, `team_re_roll_option: false`).
            assert!(matches!(ask_for_reroll_if_available_inner(
                &mut mk(Rules::Bb2020), Some("pro1"), action, 2, false, None),
                Some(AgentPrompt::ReRollOffer { team_re_roll_option: false, .. })),
                "bb2020 lists Pro for {action}");
        }
        // §U1.5 REGENERATION_RE_ROLL_SOURCES (upstream 34a656a7e, 0909 RollMechanic.java:68-77):
        // REGENERATION joins passiveReRollActions, so Pro is no longer offered for it.
        use ffb_model::model::server_revision::ServerRevision;
        let mut base = mk(Rules::Bb2025);
        base.server_revision = ServerRevision::base();
        assert!(ask_for_reroll_if_available_inner(&mut base, Some("pro1"), "REGENERATION", 4, false, None).is_some(),
            "3.2.0 offers Pro for a failed Regeneration");
        let mut on = mk(Rules::Bb2025);
        on.server_revision = ServerRevision::at("0909").unwrap();
        assert!(ask_for_reroll_if_available_inner(&mut on, Some("pro1"), "REGENERATION", 4, false, None).is_none(),
            "no Pro for REGENERATION from the switch on");
        assert!(!find_re_roll_options(&on, "pro1", "REGENERATION").properties.contains(&ffb_model::enums::ReRollProperty::Pro));
        assert!(find_re_roll_options(&base, "pro1", "REGENERATION").properties.contains(&ffb_model::enums::ReRollProperty::Pro));
    }

    /// Java `RollMechanic.useTeamReRoll` decrements the bank UNCONDITIONALLY — availability is an
    /// ask-time check only, and the stale-source re-entry (ARM_BAR → StepMoveDodge) legitimately
    /// spends from an empty bank, going negative (chaos bb2025 seed 40 @1e6).
    #[test]
    fn a_team_reroll_spend_at_bank_zero_still_consumes_and_goes_negative() {
        use ffb_model::enums::{Rules, ReRollSource};
        let mut game = ffb_model::model::game::Game::new(
            crate::step::framework::test_team("home", 0),
            crate::step::framework::test_team("away", 0),
            Rules::Bb2025,
        );
        game.server_revision = ffb_model::model::server_revision::ServerRevision::base();
        game.turn_data_mut().rerolls = 0;
        let mut rng = ffb_model::util::rng::GameRng::new(0);
        let consumed = use_reroll(&mut game, &ReRollSource::new("TRR"), "nobody", &mut rng);
        assert!(consumed, "the spend is unconditional once the offer was made");
        assert_eq!(game.turn_data_mut().rerolls, -1, "the counter goes negative, as Java's does");
    }

    /// §U1.5 EXPLICIT_TEAM_RE_ROLL_SOURCES, the other side of the test above: 1121
    /// `useTeamReRolls` (bb2025 `RollMechanic.java:371-372, 385-387`) spends only an available
    /// team re-roll (`isTeamReRollAvailable` needs a re-roll in the bank); from an empty bank the
    /// re-roll fails and nothing is spent.
    #[test]
    fn a_team_re_roll_from_an_empty_bank_fails_from_the_switch_on() {
        let mut game = make_game();
        game.server_revision = ffb_model::model::server_revision::ServerRevision::at("1121").unwrap();
        game.home_playing = true;
        game.turn_data_home.rerolls = 0;
        add_player_with_skill(&mut game, "p", SkillId::Block);
        assert!(!use_reroll(&mut game, &ReRollSource::new("TRR"), "p", &mut GameRng::new(0)));
        assert_eq!(game.turn_data_home.rerolls, 0);
    }

    /// 0909 `UtilServerReRoll.java:56-62` resolves `getReRollSkill(gameState, player, action)` =
    /// `UtilCards.getRerollSource(player, action)` (:153-157), which reads the EDITION's skill
    /// class. bb2025 `skill/bb2025/MonstrousMouth.java` registers no re-roll source (bb2016 /
    /// bb2020 register CATCH), so a failed kick-off catch by a non-acting bb2025 Monstrous Mouth
    /// player gets no dialog: `TurnMode.KICKOFF` forbids the team re-roll (bb2025
    /// `RollMechanic.java:59-65`) and no skill re-roll exists. Rust took the cross-edition table
    /// and offered one (U2.1 replay 1963683, Guffle Pusmaw).
    #[test]
    fn a_bb2025_monstrous_mouth_is_no_catch_re_roll_skill() {
        let mut game = make_game();
        game.server_revision = ffb_model::model::server_revision::ServerRevision::at("0909").unwrap();
        game.home_playing = false;
        game.set_turn_mode(ffb_model::enums::TurnMode::Kickoff);
        add_player_with_skill(&mut game, "mm", SkillId::MonstrousMouth);
        let p = game.player("mm").unwrap().clone();
        assert!(crate::step::abstract_step_with_re_roll::find_player_reroll_source(&p, Rules::Bb2025, "CATCH").is_none());
        assert!(crate::step::abstract_step_with_re_roll::find_player_reroll_source(&p, Rules::Bb2020, "CATCH").is_some());
        assert!(ask_for_reroll_if_available_for(&mut game, Some("mm"), "CATCH", 4, false).is_none(),
            "no team re-roll in KICKOFF and no bb2025 Monstrous Mouth re-roll: no dialog");
    }

    /// Consummate Professional is a single-die re-roll in bb2020 only
    /// (3.2.0 `skill/bb2020/special/ConsummateProfessional.java:26-27`). The bb2025 class
    /// (upstream 02ec68aa9, 1121 and head `skill/bb2025/special/ConsummateProfessional.java:36-79`)
    /// registers only optional -1 modifiers. So `findReRollOptions` (1121 bb2025
    /// `RollMechanic.java:681-703`, `getUnusedSkillWithProperty(canRerollSingleDieOncePerPeriod)`)
    /// and the bb2020 re-roll dialog differ: the first names no re-roll skill, the second names CP.
    #[test]
    fn consummate_professional_is_a_re_roll_skill_in_bb2020_only() {
        let mut game = make_game();
        game.server_revision = ffb_model::model::server_revision::ServerRevision::at("1121").unwrap();
        game.home_playing = true;
        game.turn_data_home.rerolls = 0;
        add_player_with_skill(&mut game, "cp", SkillId::ConsummateProfessional);
        assert_eq!(find_re_roll_options(&game, "cp", "PICK_UP").re_roll_skill, None,
            "a bb2025 CP is no re-roll skill");
        assert!(ask_for_reroll_if_available_for(&mut game, Some("cp"), "PICKUP", 4, false).is_none(),
            "bb2025: no team re-roll and no CP re-roll, so no dialog");

        let mut bb2020 = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2020);
        bb2020.home_playing = true;
        bb2020.turn_data_home.rerolls = 0;
        add_player_with_skill(&mut bb2020, "cp", SkillId::ConsummateProfessional);
        assert!(ask_for_reroll_if_available_for(&mut bb2020, Some("cp"), "PICKUP", 4, false).is_some(),
            "bb2020 offers CP's single-die re-roll");
    }

    /// Java bb2016 `RollMechanic.minimumLonerRoll` returns a FIXED 4 (the LRB6 Loner has no
    /// printed value); bb2020/25 read the skill value. A valueless bb2016 Loner must NOT
    /// auto-succeed (chaos bb2016 seed 10 i=8: Loner 3 fails min 4, the GFI re-roll is lost).
    #[test]
    fn bb2016_loner_minimum_is_a_fixed_four() {
        use ffb_model::enums::{Rules, SkillId};
        use ffb_model::model::skill_def::SkillWithValue;
        let mut game = ffb_model::model::game::Game::new(
            crate::step::framework::test_team("home", 0),
            crate::step::framework::test_team("away", 0),
            Rules::Bb2016,
        );
        game.team_home.players.push(ffb_model::model::player::Player {
            id: "p1".into(), name: "p1".into(), nr: 1, position_id: "pos".into(),
            movement: 5, strength: 5, agility: 2, passing: 1, armour: 8,
            starting_skills: vec![SkillWithValue { skill_id: SkillId::Loner, value: None }],
            ..Default::default()
        });
        game.turn_data_mut().rerolls = 1;
        // Seed chosen so the loner d6 is 3: passes a 0-minimum, fails the fixed 4.
        let mut seed = 0u64;
        loop {
            if ffb_model::util::rng::GameRng::new(seed).d6() == 3 { break; }
            seed += 1;
        }
        let mut rng = ffb_model::util::rng::GameRng::new(seed);
        let consumed = use_reroll(&mut game, &ffb_model::enums::ReRollSource::new("TRR"), "p1", &mut rng);
        assert!(!consumed, "a bb2016 Loner roll of 3 must FAIL the fixed minimum of 4");
    }

    use super::*;
    use crate::step::framework::test_team;
    use ffb_model::enums::{Rules, TurnMode};
    use ffb_model::model::player::Player;
    use ffb_model::model::skill_def::SkillWithValue;
    use ffb_model::enums::{SkillId, PlayerType, PlayerGender};
    use ffb_model::types::FieldCoordinate;
    use std::collections::HashSet;

    /// A bb2025 game at the 3.2.0 base: the tests below cite the 3.2.0 RollMechanic (from the
    /// switch EXPLICIT_TEAM_RE_ROLL_SOURCES on, an unavailable team re-roll is not spent).
    fn make_game() -> Game {
        let mut game = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025);
        game.server_revision = ffb_model::model::server_revision::ServerRevision::base();
        game
    }

    /// Java's `RollMechanic.isTeamReRollAvailable` opens with `actingTeam.hasPlayer(pPlayer)`: a
    /// team re-roll is only ever offered for a roll made by the team whose turn it is. Rust took no
    /// player and skipped the condition, so a roll by the OPPONENT -- a catch after a scattered
    /// ball is the common one -- was offered a team re-roll Java never offers.
    #[test]
    fn a_team_reroll_is_only_offered_for_the_acting_teams_own_roll() {
        let mut game = make_game();
        game.home_playing = true;
        game.turn_data_home.rerolls = 3;
        game.turn_data_away.rerolls = 3;
        add_player_with_skill(&mut game, "home_01", SkillId::Block);
        // add_player_with_skill pushes onto team_home; place an away player by hand.
        let away = game.team_home.players.last().cloned().expect("just pushed");
        game.team_away.players.push(Player { id: "away_01".into(), ..away });

        // The acting team's own roll is offered a re-roll…
        assert!(
            ask_for_reroll_if_available_for(&mut game, Some("home_01"), "CATCH", 4, false).is_some(),
            "the acting team's own roll must be offered its team re-roll"
        );
        // …the opponent's is not, even though the away team has re-rolls of its own: the offer is
        // always drawn from the ACTING team's bank, so Java refuses rather than dipping into it.
        assert!(
            ask_for_reroll_if_available_for(&mut game, Some("away_01"), "CATCH", 4, false).is_none(),
            "a roll by the non-acting team must NOT be offered the acting team's re-roll"
        );
        // `None` means "no particular player" and keeps the old unguarded behaviour.
        assert!(ask_for_reroll_if_available_for(&mut game, None, "CATCH", 4, false).is_some());
    }

    /// §U1.5 EXPLICIT_TEAM_RE_ROLL_SOURCES (n321 / n322 / n325): 3.2.0 bb2025
    /// `RollMechanic.findReRollOptions` lists TRR and the one additional property (here
    /// BRILLIANT_COACHING, `findAdditionalReRollProperty`); 1121 `findTeamReRollProperties`
    /// (RollMechanic.java:630-647) lists TRR, DRIVE_BONUS (a drive bonus source has re-rolls left)
    /// and LEADER (the Leader re-roll is available) instead.
    #[test]
    fn team_re_roll_properties_are_explicit_from_the_switch_on() {
        use ffb_model::enums::{LeaderState, ReRollProperty};
        use ffb_model::model::server_revision::ServerRevision;
        for (rev, want) in [
            (ServerRevision::base(), vec![ReRollProperty::Trr, ReRollProperty::BrilliantCoaching]),
            (ServerRevision::at("1121").unwrap(), vec![ReRollProperty::Trr, ReRollProperty::DriveBonus, ReRollProperty::Leader]),
        ] {
            let mut game = make_game();
            game.server_revision = rev;
            game.home_playing = true;
            game.turn_data_home.rerolls = 3;
            game.turn_data_home.rerolls_brilliant_coaching_one_drive = 1;
            game.turn_data_home.leader_state = LeaderState::Available;
            add_player_with_skill(&mut game, "home_01", SkillId::Block);
            game.acting_player.player_id = Some("home_01".into());
            let got: Vec<ReRollProperty> = re_roll_properties(&game, "home_01", "CATCH").into_iter().flatten().collect();
            assert_eq!(got, want, "{rev:?}");
        }
        // no drive bonus left, Leader used: TRR alone
        let mut game = make_game();
        game.server_revision = ServerRevision::at("1121").unwrap();
        game.home_playing = true;
        game.turn_data_home.rerolls = 1;
        add_player_with_skill(&mut game, "home_01", SkillId::Block);
        assert_eq!(find_team_re_roll_properties(&game, "home_01"), vec![ReRollProperty::Trr]);
        // without a team re-roll neither DRIVE_BONUS nor LEADER is listed (they sit under TRR)
        game.turn_data_home.rerolls = 0;
        game.turn_data_home.leader_state = LeaderState::Available;
        assert!(find_team_re_roll_properties(&game, "home_01").is_empty());
    }

    /// §U1.5 RE_ROLL_SKILL_ALWAYS_RESOLVED (n195 / n216 / n217): a catch by a non-acting Catch
    /// player. 3.2.0 UtilServerReRoll.java:80-83 passes reRollSkill null, the bb2025 mechanic adds
    /// only a canRerollSingleDieOncePerPeriod skill, so nothing is offered. From the switch on
    /// (0909 ReRollService.java:37-44) the null skill resolves to
    /// `UtilCards.getRerollSource(catcher, CATCH)` = Catch: the dialog is shown with Catch as its
    /// re-roll skill. An acting player's skill already used this activation is not resolved.
    #[test]
    fn a_null_re_roll_skill_is_resolved_from_the_player_from_the_switch_on() {
        use ffb_model::model::server_revision::ServerRevision;
        use ffb_model::dialog::dialog_parameter_factory::DialogParameter;
        for (rev, offered) in [(ServerRevision::base(), false), (ServerRevision::at("0909").unwrap(), true)] {
            let mut game = make_game();
            game.server_revision = rev;
            game.home_playing = true;
            add_player_with_skill(&mut game, "home_01", SkillId::Block);
            add_player_with_skill(&mut game, "c", SkillId::Catch);
            let c = game.team_home.players.pop().unwrap();
            game.team_away.players.push(c);
            game.acting_player.player_id = Some("home_01".into());
            let out = ask_for_reroll_if_available_for(&mut game, Some("c"), "CATCH", 4, false);
            assert_eq!(out.is_some(), offered, "{rev:?}");
            if offered {
                match &game.dialog_parameter {
                    Some(DialogParameter::ReRollProperties(p)) => assert_eq!(p.re_roll_skill, Some(SkillId::Catch)),
                    other => panic!("expected the re-roll properties dialog, got {other:?}"),
                }
            }
            // the acting player's own Catch, used this activation: getUnusedRerollSource finds none
            game.dialog_parameter = None;
            game.turn_data_home.rerolls = 0;
            add_player_with_skill(&mut game, "a", SkillId::Catch);
            game.acting_player.player_id = Some("a".into());
            game.acting_player.used_skills.insert(SkillId::Catch);
            assert!(ask_for_reroll_if_available_for(&mut game, Some("a"), "CATCH", 4, false).is_none(), "{rev:?}");
        }
    }

    /// `reroll_used` -- the "one team re-roll per turn" latch -- is set by Java in exactly ONE
    /// place, `bb2016/RollMechanic.updateTurnDataAfterReRollUsage`. BB2020 and BB2025 override that
    /// method and never touch the flag, so those editions allow MORE THAN ONE team re-roll per
    /// turn, bounded only by the bank. The availability CHECK is shared; only the SET is
    /// edition-specific.
    ///
    /// Rust set it for every edition, so BB2020/BB2025 refused the second re-roll of a turn
    /// (lineman bb2025 seed 16: Java re-rolls two failed dodges in one turn, Rust re-rolled the
    /// first and fell over on the second).
    /// A **Loner** spends the team re-roll and then has to roll for it to work.
    ///
    /// `RollMechanic.useReRoll` does this in all three editions and Rust did it in none — nothing
    /// in the engine rolled the die. It takes two coincidences to see: the agent has to ACCEPT a
    /// re-roll (the random parity contract always declines) and the player has to HAVE Loner,
    /// which no lineman does by roster. bb2020 seed 54 supplied both — a Cheering Fans kickoff
    /// rolled the BAD_HABITS prayer, which grants Loner to the opposing team, and the away
    /// lineman that re-rolled a dodge two turns later was one of them.
    #[test]
    fn a_loner_rolls_for_the_team_reroll_and_spends_it_either_way() {
        use ffb_model::model::property::named_properties::NamedProperties;
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::enums::SkillId;
        use ffb_model::model::player::Player;

        let src = ReRollSource::new("TRR");
        let build = || {
            let mut home = test_team("home", 0);
            home.players.push(Player {
                id: "loner_01".into(),
                nr: 1,
                movement: 6,
                strength: 3,
                agility: 3,
                armour: 8,
                extra_skills: vec![SkillWithValue {
                    skill_id: SkillId::Loner,
                    value: Some("4+".into()),
                }],
                ..Default::default()
            });
            let mut game = Game::new(home, test_team("away", 0), Rules::Bb2025);
            game.server_revision = ffb_model::model::server_revision::ServerRevision::base();
            game.turn_data_home.rerolls = 3;
            game
        };

        // Loner 4+ registers the property, and its int value IS the minimum roll.
        let g = build();
        let p = g.player("loner_01").expect("the loner");
        assert!(p.has_skill_property(NamedProperties::HAS_TO_ROLL_TO_USE_TEAM_REROLL));
        assert_eq!(p.get_skill_int_value(NamedProperties::HAS_TO_ROLL_TO_USE_TEAM_REROLL), 4);

        // Whatever the die says, the re-roll is GONE. That is the half a naive "return false"
        // would get wrong, and it is the half the bank tracks.
        let mut seen_success = false;
        let mut seen_failure = false;
        for seed in 0..40u64 {
            let mut game = build();
            let ok = use_reroll(&mut game, &src, "loner_01", &mut GameRng::new(seed));
            assert_eq!(game.turn_data_home.rerolls, 2, "seed {seed}: spent either way");
            if ok { seen_success = true } else { seen_failure = true }
        }
        assert!(seen_success && seen_failure, "Loner 4+ must be able to go both ways");

        // A player WITHOUT Loner never rolls, so every other re-roll in the game leaves the die
        // stream exactly where it was — which is what kept this invisible for so long.
        let mut game = build();
        let mut rng = GameRng::new(7);
        assert!(use_reroll(&mut game, &src, "nobody", &mut rng));
        assert_eq!(rng.d6(), GameRng::new(7).d6(), "a non-Loner re-roll must not consume a die");
    }

    #[test]
    fn reroll_used_latch_is_bb2016_only() {
        let src = ReRollSource::new("TRR");

        for (rules, expect_latch) in [
            (Rules::Bb2016, true),
            (Rules::Bb2020, false),
            (Rules::Bb2025, false),
        ] {
            let mut game = Game::new(test_team("home", 0), test_team("away", 0), rules);
            game.server_revision = ffb_model::model::server_revision::ServerRevision::base();
            game.turn_data_home.rerolls = 3;
            assert!(use_reroll(&mut game, &src, "nobody", &mut GameRng::new(0)));
            assert_eq!(game.turn_data_home.rerolls, 2, "{rules:?} always spends from the bank");
            assert_eq!(
                game.turn_data_home.reroll_used, expect_latch,
                "{rules:?}: only bb2016 latches reroll_used"
            );

            // …and the consequence: a SECOND team re-roll in the same turn is offered in
            // bb2020/bb2025 and refused in bb2016. `ask_for_reroll_if_available` is the caller
            // that matters, and it gates on `!reroll_used` for every edition.
            let offer = ask_for_reroll_if_available(&mut game, "DODGE", 4, false);
            assert_eq!(
                offer.is_some(), !expect_latch,
                "{rules:?}: a second team re-roll must be offered iff the latch is unset"
            );
        }
    }

    /// Java `RollMechanic.updateTurnDataAfterReRollUsage` spends the ONE-DRIVE re-rolls first:
    /// consuming a team re-roll decrements the pool AND the first non-zero one-drive counter, in
    /// the order Brilliant Coaching -> Pump Up The Crowd -> Show Star.
    ///
    /// Without that, the counter still reads 1 at the end of the drive, where
    /// `StepEndTurn::remove_rerolls_lasting_for_drive` subtracts it back out -- clawing back a
    /// re-roll that was already spent and costing the team a PERMANENT one (lineman bb2025 seed 1
    /// with the `reroll` rung on: Java ends `r3,3`, Rust ended `r2,3`).
    #[test]
    fn spending_a_team_reroll_also_spends_a_one_drive_reroll() {
        let src = ReRollSource::new("TRR");

        // Brilliant Coaching is spent first.
        let mut game = make_game();
        game.turn_data_home.rerolls = 4;
        game.turn_data_home.rerolls_brilliant_coaching_one_drive = 1;
        game.turn_data_home.rerolls_pump_up_the_crowd_one_drive = 1;
        assert!(use_reroll(&mut game, &src, "nobody", &mut GameRng::new(0)));
        assert_eq!(game.turn_data_home.rerolls, 3);
        assert_eq!(game.turn_data_home.rerolls_brilliant_coaching_one_drive, 0);
        assert_eq!(
            game.turn_data_home.rerolls_pump_up_the_crowd_one_drive, 1,
            "only the FIRST non-zero counter is spent, matching Java's if/else-if chain"
        );

        // Then Pump Up The Crowd, then Show Star.
        let mut game = make_game();
        game.turn_data_home.rerolls = 3;
        game.turn_data_home.rerolls_pump_up_the_crowd_one_drive = 1;
        game.turn_data_home.reroll_show_star_one_drive = 1;
        assert!(use_reroll(&mut game, &src, "nobody", &mut GameRng::new(0)));
        assert_eq!(game.turn_data_home.rerolls_pump_up_the_crowd_one_drive, 0);
        assert_eq!(game.turn_data_home.reroll_show_star_one_drive, 1);

        // A plain re-roll with no one-drive grant outstanding touches only the pool.
        let mut game = make_game();
        game.turn_data_home.rerolls = 3;
        assert!(use_reroll(&mut game, &src, "nobody", &mut GameRng::new(0)));
        assert_eq!(game.turn_data_home.rerolls, 2);
        assert_eq!(game.turn_data_home.rerolls_brilliant_coaching_one_drive, 0);

        // Java's updateTurnDataAfterReRollUsage never checks the pool: an "empty" pool still
        // spends (to -1) and still consumes the outstanding one-drive grant.
        let mut game = make_game();
        game.turn_data_home.rerolls = 0;
        game.turn_data_home.rerolls_brilliant_coaching_one_drive = 1;
        assert!(use_reroll(&mut game, &src, "nobody", &mut GameRng::new(0)));
        assert_eq!(game.turn_data_home.rerolls, -1);
        assert_eq!(game.turn_data_home.rerolls_brilliant_coaching_one_drive, 0);
    }

    fn add_player_with_skill(game: &mut Game, id: &str, skill: SkillId) {
        let coord = FieldCoordinate::new(5, 5);
        game.team_home.players.push(Player {
            id: id.into(), name: id.into(), nr: 1, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: vec![SkillWithValue { skill_id: skill, value: None }],
            extra_skills: vec![], temporary_skills: vec![],
            used_skills: HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
});
        game.field_model.set_player_coordinate(id, coord);
    }

    /// Java has TWO `askForReRollIfAvailable` families and they are not the same contract:
    ///
    /// ```java
    /// // ACTING-PLAYER overload (UtilServerReRoll:43-53)
    /// ReRollSource reRollSource = UtilCards.getUnusedRerollSource(actingPlayer, reRolledAction, ignoreSkills);
    /// Skill reRollSkill = reRollSource != null ? reRollSource.getSkill(game) : null;
    /// return askForReRollIfAvailable(gameState, actingPlayer.getPlayer(), …, reRollSkill);
    ///
    /// // PLAYER overload → RollMechanic:239-269 — no action-keyed lookup at all
    /// if (reRollSkill == null) {
    ///     Optional<Skill> reRollOnce = UtilCards.getUnusedSkillWithProperty(player, canRerollSingleDieOncePerPeriod);
    ///     if (reRollOnce.isPresent()) { reRollSkill = reRollOnce.get(); }
    /// }
    /// ```
    ///
    /// `StepCatchScatterThrowIn` calls the PLAYER overload with `state.catcher`. Rust collapsed
    /// both into one function whose skill lookup always read `game.acting_player`, so the THROWER's
    /// Catch was offered for a team-mate's failed catch (bb2020 halfling seed 24 @1e6).
    #[test]
    fn the_player_overload_does_not_read_the_acting_players_skill_reroll() {
        let mut game = make_game();
        game.home_playing = true;
        game.set_turn_mode(ffb_model::enums::TurnMode::Regular);
        game.turn_data_home.rerolls = 0; // empty bank: only a skill source could open a dialog
        add_player_with_skill(&mut game, "thrower", SkillId::Catch);
        add_player_with_skill(&mut game, "catcher", SkillId::Block); // no Catch
        game.acting_player.player_id = Some("thrower".into());

        // The ACTING-PLAYER overload still finds the acting player's Catch — unchanged.
        assert!(
            matches!(ask_for_reroll_if_available(&mut game, "CATCH", 4, false),
                     Some(AgentPrompt::ReRollOffer { .. })),
            "the acting-player overload must still resolve the acting player's own Catch"
        );
        // The PLAYER overload, asked about the CATCHER, must offer nothing: the catcher has no
        // Catch, there is no team re-roll left, and Java never consults the acting player here.
        assert!(
            ask_for_reroll_if_available_for(&mut game, Some("catcher"), "CATCH", 4, false).is_none(),
            "a Catch-less catcher with an empty bank must be offered no re-roll, \
             regardless of what the thrower holds"
        );
    }

    /// BACKLOG §M 2b(v): bb2020/bb2025 `StepHypnoticGaze` handle CLIENT_USE_SKILL themselves, so
    /// a failed gaze's dialog carries Mesmerizing Dance as the harness-usable `re_roll_skill`
    /// (ParityRunner.usesSingleDieSkillReRoll) and is raised even with an empty bank -- Java's
    /// `dialogShown` includes `reRollSkill != null`. bb2016 has no such arm (and no such skill in
    /// play), and any other action-keyed skill (Dodge) stays harness-invisible.
    #[test]
    fn failed_gaze_offers_mesmerizing_dance_as_dialog_skill() {
        let mut game = make_game();
        game.rules = ffb_model::enums::Rules::Bb2020;
        game.home_playing = true;
        game.set_turn_mode(ffb_model::enums::TurnMode::Regular);
        game.turn_data_home.rerolls = 0;
        add_player_with_skill(&mut game, "eldril", SkillId::MesmerizingDance);
        game.acting_player.player_id = Some("eldril".into());
        match ask_for_reroll_if_available(&mut game, "HYPNOTIC_GAZE", 4, false) {
            Some(AgentPrompt::ReRollOffer { re_roll_skill, team_re_roll_option, .. }) => {
                assert_eq!(re_roll_skill, Some(SkillId::MesmerizingDance));
                assert!(!team_re_roll_option);
            }
            other => panic!("expected a ReRollOffer carrying Mesmerizing Dance, got {:?}", other),
        }
        // Another action-keyed skill is NOT handed to the agent as a dialog skill. Java still SHOWS
        // the dialog (UtilServerReRoll :43-53 reads getUnusedRerollSource; bb2020 RollMechanic
        // :256 `dialogShown = ... || reRollSkill != null`), with teamReRollOption false, which
        // the harness answers null without a draw.
        add_player_with_skill(&mut game, "dodger", SkillId::Dodge);
        game.acting_player.player_id = Some("dodger".into());
        match ask_for_reroll_if_available(&mut game, "DODGE", 3, false) {
            Some(AgentPrompt::ReRollOffer { re_roll_skill, team_re_roll_option, .. }) => {
                assert_ne!(re_roll_skill, Some(SkillId::Dodge));
                assert!(!team_re_roll_option);
            }
            other => panic!("expected the skill-only dialog, got {other:?}"),
        }
    }

    /// Java UtilServerReRoll :43-53 (the acting-player overload reads
    /// UtilCards.getUnusedRerollSource) + bb2020 RollMechanic :255-266: `dialogShown` includes
    /// `reRollSkill != null`, so an unused The Ballista raises the re-roll dialog with an empty bank
    /// (teamReRollOption false) -- cert26 star ogre v chaos bb2020 1209790, Java's dialog that Rust
    /// never raised.
    #[test]
    fn an_unused_skill_re_roll_raises_the_dialog_with_an_empty_bank() {
        let mut game = make_game();
        game.rules = Rules::Bb2020;
        game.home_playing = true;
        game.set_turn_mode(TurnMode::Regular);
        game.turn_data_home.rerolls = 0;
        add_player_with_skill(&mut game, "thrower", SkillId::TheBallista);
        game.acting_player.player_id = Some("thrower".into());
        match ask_for_reroll_if_available(&mut game, "THROW_TEAM_MATE", 2, false) {
            Some(AgentPrompt::ReRollOffer { team_re_roll_option, .. }) => assert!(!team_re_roll_option),
            other => panic!("expected the re-roll dialog, got {other:?}"),
        }
        match &game.dialog_parameter {
            Some(ffb_model::dialog::dialog_parameter_factory::DialogParameter::ReRoll(d)) =>
                assert_eq!(d.re_roll_skill, Some(SkillId::TheBallista)),
            other => panic!("expected a DialogReRollParameter, got {other:?}"),
        }
    }

    /// Java bb2020 RollMechanic :256 `dialogShown = ... || modificationSkill != null` and :260
    /// `new DialogReRollParameter(..., modificationSkill, ...)`: a modifying skill alone raises the
    /// dialog and the dialog names it -- cert26 star khorne v dark elf bb2020 1208970 (GFI with
    /// Swift As The Breeze; bb2020 StepGoForIt :257-262).
    #[test]
    fn a_modifying_skill_alone_raises_the_dialog_and_is_named() {
        let mut game = make_game();
        game.rules = Rules::Bb2020;
        game.home_playing = true;
        game.set_turn_mode(TurnMode::Regular);
        game.turn_data_home.rerolls = 0;
        add_player_with_skill(&mut game, "runner", SkillId::Block);
        game.acting_player.player_id = Some("runner".into());
        assert!(ask_for_reroll_if_available_modifying(&mut game, "GFI", 2, false, None, &[]).is_none());
        let prompt = ask_for_reroll_if_available_modifying(&mut game, "GFI", 2, false,
            Some(SkillId::SwiftAsTheBreeze), &[]);
        assert!(matches!(prompt, Some(AgentPrompt::ReRollOffer { team_re_roll_option: false, .. })), "{prompt:?}");
        match &game.dialog_parameter {
            Some(ffb_model::dialog::dialog_parameter_factory::DialogParameter::ReRoll(d)) =>
                assert_eq!(d.modifying_skill, Some(SkillId::SwiftAsTheBreeze)),
            other => panic!("expected a DialogReRollParameter, got {other:?}"),
        }
    }

    /// Java bb2025 RollMechanic :280-288: `new DialogReRollPropertiesParameter(..., reRollSkill,
    /// modificationSkill, ...)` names the modification skill, and `dialogShown` counts it, so it
    /// alone raises the dialog. bb2025 StepMoveDodge :485-486 passes Swift As The Breeze (cert27
    /// star chaos_ogre v wood_elf 1230558: Rust's dialog left `modifyingSkill` out).
    #[test]
    fn a_bb2025_modifying_skill_rides_on_the_re_roll_properties_dialog() {
        use ffb_model::dialog::dialog_parameter_factory::DialogParameter;
        let mut game = make_game();
        game.home_playing = true;
        game.set_turn_mode(TurnMode::Regular);
        game.turn_data_home.rerolls = 1;
        add_player_with_skill(&mut game, "dodger", SkillId::Block);
        game.acting_player.player_id = Some("dodger".into());
        assert!(ask_for_reroll_if_available_for_with_modification(&mut game, Some("dodger"), "DODGE", 3, false,
            Some(SkillId::SwiftAsTheBreeze)).is_some());
        match &game.dialog_parameter {
            Some(DialogParameter::ReRollProperties(p)) => assert_eq!(p.modifying_skill, Some(SkillId::SwiftAsTheBreeze)),
            other => panic!("expected a DialogReRollPropertiesParameter, got {other:?}"),
        }
        // No team re-roll left: the modification skill alone still shows the dialog.
        let mut game = make_game();
        game.home_playing = true;
        game.set_turn_mode(TurnMode::Regular);
        game.turn_data_home.rerolls = 0;
        add_player_with_skill(&mut game, "dodger", SkillId::Block);
        game.acting_player.player_id = Some("dodger".into());
        ask_for_reroll_if_available_for_with_modification(&mut game, Some("dodger"), "DODGE", 3, false,
            Some(SkillId::SwiftAsTheBreeze));
        assert!(matches!(&game.dialog_parameter, Some(DialogParameter::ReRollProperties(p))
            if p.modifying_skill == Some(SkillId::SwiftAsTheBreeze)));
    }

    #[test]
    fn no_reroll_available_when_no_trr_and_no_skill() {
        let mut game = make_game();
        let result = ask_for_reroll_if_available(&mut game, "DODGE", 3, false);
        assert!(result.is_none());
    }

    #[test]
    fn trr_available_returns_prompt() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::Regular);
        game.home_playing = true;
        game.turn_data_home.rerolls = 1;
        let result = ask_for_reroll_if_available(&mut game, "DODGE", 3, false);
        assert!(result.is_some());
    }

    #[test]
    fn trr_not_offered_during_kickoff() {
        // A team re-roll must NOT be offered while turn_mode prohibits it (KICKOFF): Java
        // RollMechanic.isTeamReRollAvailable gates on allowsTeamReRoll(turnMode). Regression for
        // bb2016 seed2 i=149: a receiving-team catch on the kickoff wrongly used a team re-roll.
        let mut game = make_game();
        game.home_playing = true;
        game.turn_data_home.rerolls = 1;
        game.set_turn_mode(TurnMode::Kickoff);
        assert!(ask_for_reroll_if_available(&mut game, "CATCH", 3, false).is_none(),
            "no team re-roll may be offered during KICKOFF");
        // Sanity: the same TRR IS offered on a regular turn.
        game.set_turn_mode(TurnMode::Regular);
        assert!(ask_for_reroll_if_available(&mut game, "CATCH", 3, false).is_some(),
            "a team re-roll IS available on a regular turn");
    }

    #[test]
    fn trr_already_used_returns_none() {
        let mut game = make_game();
        game.home_playing = true;
        game.turn_data_home.rerolls = 1;
        game.turn_data_home.reroll_used = true;
        let result = ask_for_reroll_if_available(&mut game, "DODGE", 3, false);
        assert!(result.is_none());
    }

    #[test]
    fn use_reroll_trr_decrements_count() {
        let mut game = make_game();
        game.home_playing = true;
        game.turn_data_home.rerolls = 2;
        let source = ReRollSource::new("TRR");
        let ok = use_reroll(&mut game, &source, "p1", &mut GameRng::new(0));
        assert!(ok);
        assert_eq!(game.turn_data_home.rerolls, 1);
        // `make_game()` is BB2025, and BB2025 does NOT latch `reroll_used` -- Java sets it only in
        // `bb2016/RollMechanic`. This assertion used to require the latch, pinning a deviation that
        // refused the second team re-roll of a turn; see `reroll_used_latch_is_bb2016_only`.
        assert!(!game.turn_data_home.reroll_used);
    }

    /// Java bb2025 `useTeamReRoll` :435: with a Team Captain (canSaveReRolls) ON THE PITCH the team
    /// rolls a d6 before spending; a natural 6 keeps the re-roll (nothing decremented) and the
    /// roll is reported as ReportTeamCaptainRoll. Off the pitch, or in bb2020, nothing is rolled.
    #[test]
    fn team_captain_saves_the_team_reroll_on_a_six_bb2025_only() {
        use ffb_model::report::report_id::ReportId;
        let mut seen = [false, false];
        for seed in 0..64u64 {
            for rules in [Rules::Bb2025, Rules::Bb2020] {
                let mut game = Game::new(test_team("home", 0), test_team("away", 0), rules);
                // 3.2.0 checkTeamCaptain (TEAM_CAPTAIN_NO_RE_ROLL_SAVE removes it at the head).
                game.server_revision = ffb_model::model::server_revision::ServerRevision::base();
                game.home_playing = true;
                game.turn_data_home.rerolls = 2;
                add_player_with_skill(&mut game, "cap", SkillId::TeamCaptain);
                let first = GameRng::new(seed).d6();
                use_reroll(&mut game, &ReRollSource::new("TRR"), "cap", &mut GameRng::new(seed));
                let rolled = game.report_list.has_report(ReportId::TEAM_CAPTAIN_ROLL);
                if rules == Rules::Bb2025 {
                    assert!(rolled, "seed {seed}: bb2025 captain on the pitch must roll");
                    let saved = first >= 6;
                    seen[saved as usize] = true;
                    assert_eq!(game.turn_data_home.rerolls, if saved { 2 } else { 1 }, "seed {seed}");
                } else {
                    assert!(!rolled, "bb2020 has no Team Captain roll");
                    assert_eq!(game.turn_data_home.rerolls, 1);
                }
            }
        }
        assert!(seen[0] && seen[1], "64 seeds must cover a save and a spend");
        // Captain in the reserves box: no roll, re-roll spent.
        let mut game = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025);
        game.server_revision = ffb_model::model::server_revision::ServerRevision::base();
        game.home_playing = true;
        game.turn_data_home.rerolls = 2;
        add_player_with_skill(&mut game, "cap", SkillId::TeamCaptain);
        game.field_model.set_player_coordinate("cap", FieldCoordinate::new(-1, 3));
        use_reroll(&mut game, &ReRollSource::new("TRR"), "cap", &mut GameRng::new(1));
        assert!(!game.report_list.has_report(ReportId::TEAM_CAPTAIN_ROLL));
        assert_eq!(game.turn_data_home.rerolls, 1);
    }

    /// §U1.5 TEAM_CAPTAIN_NO_RE_ROLL_SAVE. A Team Captain on the pitch and a die of 6: 3.2.0 bb2025
    /// `RollMechanic.useTeamReRoll` :435 (`checkTeamCaptain` :416-430) saves the team re-roll and
    /// reports ReportTeamCaptainRoll; 1121 does the same; head :416 (upstream 5f36d8db7) always
    /// spends it, rolls no die and reports nothing.
    #[test]
    fn a_team_captain_saves_nothing_from_the_switch_on() {
        use ffb_model::model::server_revision::ServerRevision;
        use ffb_model::report::report_id::ReportId;
        use ffb_model::util::rng::GENERAL_DICE_CATEGORY;
        for (rev, saved) in [(ServerRevision::base(), true), (ServerRevision::at("1121").unwrap(), true),
                             (ServerRevision::at("u14head").unwrap(), false)] {
            let mut game = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025);
            game.server_revision = rev;
            game.home_playing = true;
            game.turn_data_home.rerolls = 2;
            add_player_with_skill(&mut game, "cap", SkillId::TeamCaptain);
            let mut rng = GameRng::new(0);
            rng.add_test_roll(GENERAL_DICE_CATEGORY, 6);
            use_reroll(&mut game, &ReRollSource::new("TRR"), "cap", &mut rng);
            assert_eq!(game.report_list.has_report(ReportId::TEAM_CAPTAIN_ROLL), saved, "{rev:?}");
            assert_eq!(game.turn_data_home.rerolls, if saved { 2 } else { 1 }, "{rev:?}");
        }
    }

    /// A Team Captain on the pitch saves a team re-roll (d6 = 6) while the Leader re-roll is
    /// available. 3.2.0 bb2025 `RollMechanic.useTeamReRoll` :432-450 / `updateTurnDataAfterReRollUsage`
    /// :464-488: no bank decrement, but the Leader branch still sets LeaderState.USED and reports
    /// LEADER. 0909 (switch TEAM_CAPTAIN_SAVES_LEADER, upstream 5f87cd7f6 + 87b9fb036):
    /// `findUsedTeamReRollSource` names LEADER for the report, and `updateTurnDataAfterReRollUsage`
    /// runs only `if (!rrSaved)`, so the Leader stays AVAILABLE. Without a save (d6 < 6) both
    /// spend the bank and use the Leader.
    #[test]
    fn a_saved_team_re_roll_keeps_the_leader_from_the_switch_on() {
        use ffb_model::enums::LeaderState;
        use ffb_model::model::server_revision::ServerRevision;
        use ffb_model::report::report_id::ReportId;
        use ffb_model::util::rng::GENERAL_DICE_CATEGORY;
        let run = |rev: ServerRevision, captain_die: i32| {
            let mut game = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025);
            game.server_revision = rev;
            game.home_playing = true;
            game.turn_data_home.rerolls = 2;
            game.turn_data_home.leader_state = LeaderState::Available;
            add_player_with_skill(&mut game, "cap", SkillId::TeamCaptain);
            let mut rng = GameRng::new(0);
            rng.add_test_roll(GENERAL_DICE_CATEGORY, captain_die);
            use_reroll(&mut game, &ReRollSource::new("TRR"), "cap", &mut rng);
            let reported = game.report_list.get_reports().iter()
                .filter_map(|r| r.to_json())
                .filter(|j| j["reportId"] == ReportId::RE_ROLL.get_name())
                .map(|j| j["reRollSource"].as_str().unwrap_or_default().to_string())
                .collect::<Vec<_>>();
            (game.turn_data_home.rerolls, game.turn_data_home.leader_state, reported)
        };
        let base = ServerRevision::base();
        let o909 = ServerRevision::at("0909").unwrap();
        // (0909 has no TEAM_CAPTAIN_NO_RE_ROLL_SAVE: the captain still rolls there.)
        assert_eq!(run(base, 6), (2, LeaderState::Used, vec!["Leader".to_string()]));
        assert_eq!(run(o909, 6), (2, LeaderState::Available, vec!["Leader".to_string()]));
        assert_eq!(run(base, 3), (1, LeaderState::Used, vec!["Leader".to_string()]));
        assert_eq!(run(o909, 3), (1, LeaderState::Used, vec!["Leader".to_string()]));
    }

    /// 0909 `findUsedTeamReRollSource` falls back to TEAM_RE_ROLL when no one-drive source and no
    /// Leader is left: a failed Team Mascot's fallback (source MASCOT_TRR, 3.2.0 reports that
    /// source, :447) is reported as the team re-roll from the switch on.
    #[test]
    fn a_mascot_fallback_reports_the_team_re_roll_from_the_switch_on() {
        use ffb_model::inducement::inducement::Inducement;
        use ffb_model::inducement::usage::Usage;
        use ffb_model::model::server_revision::ServerRevision;
        use ffb_model::report::report_id::ReportId;
        use ffb_model::util::rng::GENERAL_DICE_CATEGORY;
        let run = |rev: ServerRevision| {
            let mut game = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025);
            game.server_revision = rev;
            game.home_playing = true;
            game.turn_data_home.rerolls = 2;
            game.turn_data_home.inducement_set.add_inducement(Inducement::new("teamMascot", 1, vec![Usage::CONDITIONAL_REROLL]));
            let mut rng = GameRng::new(0);
            rng.add_test_roll(GENERAL_DICE_CATEGORY, 1); // the mascot fails
            use_reroll(&mut game, &ReRollSource::new("Mascot TRR"), "p1", &mut rng);
            let last = game.report_list.get_reports().iter()
                .filter_map(|r| r.to_json())
                .filter(|j| j["reportId"] == ReportId::RE_ROLL.get_name())
                .map(|j| j["reRollSource"].as_str().unwrap_or_default().to_string())
                .last();
            (game.turn_data_home.rerolls, last)
        };
        assert_eq!(run(ServerRevision::base()), (1, Some("Mascot TRR".to_string())));
        assert_eq!(run(ServerRevision::at("0909").unwrap()), (1, Some("Team ReRoll".to_string())));
    }

    /// §U1.5 EXPLICIT_TEAM_RE_ROLL_SOURCES. A bb2025 game with 3 re-rolls, one of them a
    /// Brilliant Coaching one-drive re-roll, and the Leader available; the step spends TEAM_RE_ROLL.
    /// 3.2.0 (and 0909) `findUsedTeamReRollSource` (3.2.0 bb2025 `RollMechanic.java:452-462`, 0909
    /// :455-470): the first available special source, Brilliant Coaching, before the Leader. 1121
    /// (`RollMechanic.java:461-477`): TEAM_RE_ROLL takes the Leader first, then a regular re-roll
    /// (`regularReRolls` :396-404), a drive bonus re-roll only when nothing else is left
    /// (FUMBBL 1966039).
    fn spent_source(rev: ffb_model::model::server_revision::ServerRevision, bc: i32, leader: bool, source: &str)
        -> (i32, i32, ffb_model::enums::LeaderState, Vec<String>, bool)
    {
        use ffb_model::enums::LeaderState;
        use ffb_model::report::report_id::ReportId;
        let mut game = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025);
        game.server_revision = rev;
        game.home_playing = true;
        game.turn_data_home.rerolls = 3;
        game.turn_data_home.rerolls_brilliant_coaching_one_drive = bc;
        game.turn_data_home.leader_state = if leader { LeaderState::Available } else { LeaderState::None };
        add_player_with_skill(&mut game, "p", SkillId::Block);
        let ok = use_reroll(&mut game, &ReRollSource::new(source), "p", &mut GameRng::new(0));
        let reported = game.report_list.get_reports().iter()
            .filter_map(|r| r.to_json())
            .filter(|j| j["reportId"] == ReportId::RE_ROLL.get_name())
            .map(|j| j["reRollSource"].as_str().unwrap_or_default().to_string())
            .collect::<Vec<_>>();
        (game.turn_data_home.rerolls, game.turn_data_home.rerolls_brilliant_coaching_one_drive,
            game.turn_data_home.leader_state, reported, ok)
    }

    #[test]
    fn a_team_re_roll_spends_the_leader_before_a_drive_bonus_re_roll_from_the_switch_on() {
        use ffb_model::enums::LeaderState;
        use ffb_model::model::server_revision::ServerRevision;
        let s = |v: &str| vec![v.to_string()];
        let base = ServerRevision::base();
        let o1121 = ServerRevision::at("1121").unwrap();
        assert_eq!(spent_source(base.clone(), 1, true, "TRR"),
            (2, 0, LeaderState::Available, s("Brilliant Coaching ReRoll"), true));
        assert_eq!(spent_source(ServerRevision::at("0909").unwrap(), 1, true, "TRR"),
            (2, 0, LeaderState::Available, s("Brilliant Coaching ReRoll"), true));
        assert_eq!(spent_source(o1121.clone(), 1, true, "TRR"), (2, 1, LeaderState::Used, s("Leader"), true));
        // No Leader: a regular re-roll (3 - 1 BC = 2 left) before the drive bonus one.
        assert_eq!(spent_source(o1121.clone(), 1, false, "TRR"), (2, 1, LeaderState::None, s("Team ReRoll"), true));
        // Only the drive bonus re-roll left: TEAM_RE_ROLL falls back to it.
        assert_eq!(spent_source(o1121, 3, false, "TRR"), (2, 2, LeaderState::None, s("Brilliant Coaching ReRoll"), true));
    }

    /// §U1.5 EXPLICIT_TEAM_RE_ROLL_SOURCES: DRIVE_BONUS_RE_ROLL ("Drive Bonus ReRoll") spends the
    /// first drive bonus source (1121 `RollMechanic.java:463-465`, `findDriveBonusReRollSource`
    /// :490-495), and a source that is not available counts as a failed re-roll with nothing spent
    /// (`useTeamReRolls` :379-381). 3.2.0 has no such source: ReRollSources.forName gives null, a
    /// decline at the command (`upstream_source_at_revision` in the server bridge), and named to
    /// the 3.2.0 useReRoll it is no branch (3.2.0 `RollMechanic.java:289-330`): nothing.
    #[test]
    fn a_drive_bonus_re_roll_spends_the_one_drive_re_roll_from_the_switch_on() {
        use ffb_model::enums::LeaderState;
        use ffb_model::model::server_revision::ServerRevision;
        let o1121 = ServerRevision::at("1121").unwrap();
        assert_eq!(spent_source(o1121.clone(), 1, true, "Drive Bonus ReRoll"),
            (2, 0, LeaderState::Available, vec!["Brilliant Coaching ReRoll".to_string()], true));
        assert_eq!(spent_source(o1121, 0, false, "Drive Bonus ReRoll"),
            (3, 0, LeaderState::None, vec![], false));
        assert_eq!(spent_source(ServerRevision::base(), 1, true, "Drive Bonus ReRoll"),
            (3, 1, LeaderState::Available, vec![], false));
    }

    /// Java `useTeamReRoll` has no bank check — availability gates the OFFER, never the spend
    /// (the stale-source ARM_BAR re-entry spends from an empty bank; chaos bb2025 seed 40 @1e6).
    #[test]
    fn use_reroll_trr_spends_even_when_empty() {
        let mut game = make_game();
        game.home_playing = true;
        game.turn_data_home.rerolls = 0;
        let source = ReRollSource::new("TRR");
        let ok = use_reroll(&mut game, &source, "p1", &mut GameRng::new(0));
        assert!(ok);
        assert_eq!(game.turn_data_home.rerolls, -1);
    }

    #[test]
    fn use_reroll_skill_marks_used() {
        let mut game = make_game();
        add_player_with_skill(&mut game, "p1", SkillId::Dodge);
        let source = ReRollSource::new("Dodge");
        let ok = use_reroll(&mut game, &source, "p1", &mut GameRng::new(0));
        assert!(ok);
        assert!(game.team_home.player("p1").unwrap().used_skills.contains(&SkillId::Dodge));
    }
}
