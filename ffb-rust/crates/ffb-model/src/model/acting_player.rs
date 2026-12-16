use std::collections::{HashMap, HashSet};
use serde::{Deserialize, Serialize};
use crate::enums::{PlayerAction, PlayerState, SkillId};
use crate::model::player::PlayerId;

/// Tracks the currently-acting player during a turn.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ActingPlayer {
    pub player_id: Option<PlayerId>,
    pub player_action: Option<PlayerAction>,
    pub current_move: i32,
    pub goes_for_it: bool,
    pub standing_up: bool,
    /// Rust-only bridge flag (no Java field): true once this activation POPPED a move square
    /// (`StepInitMoving`'s pop of `fMoveStack[0]` that ends in `setHasMoved(true)`:
    /// `bb2025/move/StepInitMoving.java` :340-355, bb2020 :319-334).
    ///
    /// Java gets the same fact from STEP ORDER. Its client (and `ParityRunner.java` :1204-1220,
    /// phase 2) delivers or withholds the first move path at `StepInitSelecting`, BEFORE the
    /// Select sequence's `JUMP_UP` / `STAND_UP` steps run; a deselect there
    /// (`bb2025/shared/StepInitSelecting.java` :144-189) finds `hasMoved()` false, and
    /// `UtilActingPlayer.changeActingPlayer` puts a prone stand-up back PRONE. Rust asks for the
    /// path one step later, after `StepStandUp` has marked `has_moved`, so the deselect in
    /// `StepInitMoving` uses this flag to undo exactly that mark when no square was ever taken.
    /// Reset per activation in `set_player`. Pinned by `step_init_moving.rs`
    /// `deselect_before_any_square_unmarks_the_standup_move` and
    /// `a_square_pop_marks_took_square` (both editions).
    pub took_square: bool,
    /// Java: ActingPlayer.fOldPlayerState — the player's PlayerState captured at the moment of
    /// activation (UtilActingPlayer.changeActingPlayer), STICKY (set once per activation, reset on
    /// player change). TakeRootBehaviour reads `getOldPlayerState().getBase() == STANDING` to decide
    /// whether a Treeman started the activation standing (only then does it roll Take Root).
    pub old_player_state: Option<PlayerState>,
    pub jumping: bool,
    /// Java: `jumpsWithoutModifiers` -- set by a Bounding Leap declaration
    /// (`CLIENT_USE_SKILL` with `canIgnoreJumpModifiers`). Write it through
    /// [`Self::set_jumps_without_modifiers`] / [`Self::set_jumping`], which carry Java's coupling:
    /// setting it true also sets `jumping`, clearing `jumping` also clears it.
    #[serde(default)]
    pub jumps_without_modifiers: bool,
    /// Java: `hasJumped` -- set by the bb2020 StepJump after a leap (success or failure); read by
    /// the bb2020 `JumpMechanic.canStillJump`. Not part of Java's `toJsonValue`.
    #[serde(default)]
    pub has_jumped: bool,
    /// Java: `wasProne` -- set by `setStandingUp(true)` (write it through [`Self::set_standing_up`]),
    /// cleared by `setPlayerId`; read by `justStoodUp()`. Not part of Java's `toJsonValue`.
    #[serde(default)]
    pub was_prone: bool,
    pub has_fouled: bool,
    pub held_in_place: bool,
    /// Java: fHasMoved — true once the player has taken at least one move step.
    pub has_moved: bool,
    /// Java: fHasBlocked — true once the player has executed a block (StepBlockStatistics).
    pub has_blocked: bool,
    /// Java: fSufferingBloodLust — Vampire player must feed this turn or go frenzy.
    pub suffering_blood_lust: bool,
    /// Rust-only bridge flag (no Java field): a failed Blood Lust roll owes ONE move-stack discard.
    ///
    /// Java gets the same fact from step ORDER. Its client delivers the activation's first move
    /// path at `StepInitSelecting` phase 2, BEFORE the activation's `StepBloodLust` runs, so
    /// `BloodLustBehaviour.handleExecuteStepHook`'s failure branch can throw that path away with
    /// `publishParameter(new StepParameter(MOVE_STACK, null))` + `GOTO_LABEL(goToLabelOnFailure)`.
    /// Rust asks for the path one step LATER (the empty-stack prompt in `StepInitMoving`), so when
    /// the roll fails there is no stack to discard yet; this flag defers the discard to the first
    /// path that arrives. Reset with the rest of the per-activation state in `set_player`.
    pub blood_lust_discards_move_stack: bool,
    /// Rust-only bridge flag (no Java field): the activation's first path WAS delivered at
    /// `StepInitSelecting` phase 2 (a GUI client's CLIENT_MOVE / CLIENT_BLITZ_MOVE, Java bb2020
    /// :177-198), as Java's client always does. A failed Blood Lust roll then discards that
    /// published stack itself and owes nothing (`blood_lust_discards_move_stack` stays false);
    /// owing it ate the coach's re-sent path (FUMBBL bb2020 1875123 cmd 174, 1875379, 1875534,
    /// 1875997). Reset with the rest of the per-activation state.
    #[serde(default)]
    pub move_stack_at_selection: bool,
    /// Rust-only bridge flag (no Java field) for a STEP-STACK position: bb2025
    /// `StepEndFouling.java` :97-102 (`!fEndTurn && isOnPitch && canMoveAfterFoul &&
    /// isNextMovePossible`) pushes the Select sequence, `changePlayerAction(MOVE)` and
    /// `setStandingUp(false)`, fouled or not. Java's `StepInitSelecting.start` (:446-452) then
    /// only waits, with him still acting, for the client's CLIENT_MOVE. Rust's `start` has a
    /// gate Java does not (`StepInitSelecting::start_after_blitz_continuation`, the `acted`
    /// gate) that hands an activation which has acted to the next player; this flag tells it
    /// that the Select sequence it runs in is StepEndFouling's, so it continues the MOVE as Java
    /// does (FUMBBL 1963638 command 243: a deselect before the foul, `has_fouled` false). Set
    /// and consumed within one `apply` (StepEndFouling's push is followed at once by that
    /// `start`), so it is never set at a decision and needs no reload carry. Reset per
    /// activation in `set_player`. Pinned by `step_end_fouling.rs`
    /// `move_after_foul_marks_the_select_continuation` and `step_init_selecting.rs`
    /// `the_move_after_foul_continuation_keeps_an_unfouled_player_acting`.
    pub move_after_foul: bool,
    /// Java: forgone — player chose to forgo their action (e.g. held by Take Root or flagged as stalling).
    pub forgone: bool,
    /// Java: fStrength — effective strength at block time (with modifiers; 0 = not set).
    pub strength: i32,
    /// Java: fellFromRush — true when a Ball & Chain player fell while going for it.
    pub fell_from_rush: bool,
    /// Java: hasTriggeredEffect — true once an out-of-activation effect (e.g. target-selection
    /// commitment) has been triggered for this player's turn.
    pub has_triggered_effect: bool,
    /// Java: fDodging — true while the player is in the middle of a dodge roll.
    pub dodging: bool,
    /// Java: fHasFed — Vampire has successfully fed this turn (BloodLust satisfied).
    pub has_fed: bool,
    /// Java: fHasPassed — true once the player has made a pass/hand-off this turn.
    pub has_passed: bool,
    /// Java: fSufferingAnimosity — true when the player failed an Animosity check
    /// and must re-select a passing target.
    pub suffering_animosity: bool,
    /// Java: mustCompleteAction — true once the player must complete their current
    /// action (e.g. `StepEndBomb` forces a second Ninja bomb throw) rather than being
    /// allowed to voluntarily end the turn.
    pub must_complete_action: bool,
    /// Java: fumblerooskiePending — true once CLIENT_USE_FUMBLEROOSKIE has been accepted
    /// (player action allows it and the player has the ball); cleared once the ball stops
    /// moving again. Consumed by `StepResetFumblerooskie`.
    pub fumblerooskie_pending: bool,
    /// Java: skillsGrantedBy — for each skill granted this turn (e.g. Wisdom of the White
    /// Dwarf), the list of player IDs that received it (keyed by skill instead of Java's
    /// `skill.getName()` since Rust identifies skills by `SkillId`).
    pub skills_granted_by: HashMap<SkillId, Vec<PlayerId>>,
    /// Java: `ActingPlayer.fUsedSkills` — per-activation skill-use tracking, CLEARED by
    /// `setPlayerId` when a different player is activated. Holds skills whose
    /// `SkillUsageType` is not "track outside activation" (e.g. Bone Head, Really Stupid):
    /// they may fire once per activation and reset for the next. Skills tracked across the
    /// whole turn live on `Player.used_skills` instead.
    pub used_skills: HashSet<SkillId>,
    /// Upstream `ActingPlayer.initialAdjacentPartnerIds` (a `HashSet<String>`; after 3.2.0, §U1.5
    /// ILL_CARRY_YOU): the I'll Carry You partners adjacent when the player was selected. Kept in
    /// insertion order; Java reads it with `contains` only (the JSON array order is not state).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub initial_adjacent_partner_ids: Vec<PlayerId>,
    /// Upstream `ActingPlayer.awaitingActionDeclaration` (d97d0232f, §U1.5 SQUIG_RAGE): a Squig
    /// Rage player has rolled and now waits for the coach to declare the real action. Reset by
    /// `setPlayerId`; set by StepEndSquigRage and DeclaredActionChange.withdraw.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub awaiting_action_declaration: bool,
}

impl ActingPlayer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Java `ActingPlayer.hasActed()`:
    ///   `hasMoved() || hasFouled() || hasBlocked() || hasPassed() || hasTriggeredEffect
    ///    || !fUsedSkills.isEmpty() || isForgone()`
    /// Java computes this on the fly from the sub-flags (`ActingPlayer.java` :461-464), and so
    /// does Rust: there is no stored "has acted" field (U6.3 removed the Rust-only `has_acted`,
    /// which no engine step ever set and which the client logic modules read in place of this
    /// getter).
    pub fn acted(&self) -> bool {
        self.has_moved
            || self.has_fouled
            || self.has_blocked
            || self.has_passed
            || self.has_triggered_effect
            || !self.used_skills.is_empty()
            || self.forgone
    }

    /// Java `ActingPlayer.setPlayer(Player)` → `setPlayerId(id)` followed by `setPlayerAction(action)`.
    /// `setPlayerId` returns early when the id is unchanged (`StringTool.isEqual`), so the per-activation
    /// field reset only fires when a *different* player is set; the action is always (re)assigned.
    /// Mirroring Java's early-return is essential: e.g. Move→Block on the same blitzer must NOT wipe
    /// `has_moved`, and a fresh activation must reset `has_moved` so StepStandUp isn't skipped by a
    /// stale flag left over from the player's previous turn.
    pub fn set_player(&mut self, id: PlayerId, action: PlayerAction) {
        let same_id = self.player_id.as_ref() == Some(&id);
        if !same_id {
            // Java setPlayerId field reset (only the fields modelled in Rust).
            self.player_id = Some(id);
            self.current_move = 0;
            self.goes_for_it = false;
            self.dodging = false;
            self.has_blocked = false;
            self.has_fouled = false;
            self.has_passed = false;
            self.has_moved = false;
            self.has_fed = false;
            self.standing_up = false;
            self.took_square = false;
            // Java UtilActingPlayer.changeActingPlayer resets oldPlayerState on a genuine player
            // change; change_player_action re-captures it (sticky) right after this.
            self.old_player_state = None;
            self.set_jumping(false);
            self.has_jumped = false;
            self.was_prone = false;
            self.suffering_blood_lust = false;
            self.blood_lust_discards_move_stack = false;
            self.move_stack_at_selection = false;
            self.move_after_foul = false;
            self.suffering_animosity = false;
            self.fumblerooskie_pending = false;
            // ActingPlayer.java:93.
            self.jumps_without_modifiers = false;
            self.held_in_place = false;
            self.must_complete_action = false;
            self.fell_from_rush = false;
            self.has_triggered_effect = false;
            self.forgone = false;
            // Java setPlayerId: fUsedSkills.clear() — per-activation skill-use resets so
            // negatraits like Bone Head roll fresh for each new activation.
            self.used_skills.clear();
            // Java setPlayerId: skillsGrantedBy.clear() — the granted-skill ledger is
            // per-activation; UtilActingPlayer's deselect cleanup reads it BEFORE this reset.
            self.skills_granted_by.clear();
            // Upstream setPlayerId (0909 ActingPlayer.java:101): initialAdjacentPartnerIds.clear().
            self.initial_adjacent_partner_ids.clear();
            // Upstream setPlayerId (head ActingPlayer.java:103): awaitingActionDeclaration = false.
            self.awaiting_action_declaration = false;
        }
        // Java setPlayerAction: always (re)assign the action.
        self.player_action = Some(action);
    }

    /// Java `ActingPlayer.setPlayerId(null)`: a no-op when no player is set; otherwise the same
    /// per-activation reset as a player change, plus `fPlayerAction = null` and `setStrength(0)`
    /// (no player). The client sees the cleared acting player (e.g. the pass-block window).
    pub fn clear_player_id(&mut self) {
        if self.player_id.is_none() {
            return;
        }
        let action = self.player_action.unwrap_or(PlayerAction::Move);
        self.set_player(String::new(), action);
        self.player_id = None;
        self.player_action = None;
        self.strength = 0;
    }

    /// Java `setStandingUp(boolean)`: a no-op when unchanged; setting it true also sets `wasProne`.
    pub fn set_standing_up(&mut self, standing_up: bool) {
        if standing_up == self.standing_up {
            return;
        }
        if standing_up {
            self.was_prone = true;
        }
        self.standing_up = standing_up;
    }

    /// Java `hasActedIgnoringNegativeTraits()`:
    /// `hasMoved() || hasFouled() || hasBlocked() || hasPassed()
    ///  || fUsedSkills.stream().anyMatch(skill -> !skill.isNegativeTrait() || isForgone())`.
    /// `isForgone()` sits inside the lambda, so it counts only when some skill was used.
    ///
    /// §U1.5 FORGONE_COUNTS_AS_ACTED (n361 51de049cf, master 12-02; head ActingPlayer.java:499-501):
    /// `... || hasPassed() || isForgone() || fUsedSkills.stream().anyMatch(skill ->
    /// !skill.isNegativeTrait())` -- forgoing counts without a used skill.
    pub fn has_acted_ignoring_negative_traits(&self, rules: crate::enums::Rules,
                                              revision: crate::model::server_revision::ServerRevision) -> bool {
        if revision.is_on(crate::model::server_revision::sw::FORGONE_COUNTS_AS_ACTED) {
            return self.has_moved || self.has_fouled || self.has_blocked || self.has_passed || self.forgone
                || self.used_skills.iter().any(|s| !s.is_negative_trait_in(rules));
        }
        self.has_moved
            || self.has_fouled
            || self.has_blocked
            || self.has_passed
            || self.used_skills.iter().any(|s| !s.is_negative_trait_in(rules) || self.forgone)
    }

    /// Java `justStoodUp()`. `player` is the acting player (Java `getPlayer()`), `jump_up` its
    /// `canStandUpForFree` skill and `jump_up_used` Java's `isSkillUsed(jumpUp)` (the activation's
    /// set or the player's). `Constant.MINIMUM_MOVE_TO_STAND_UP` is 3.
    pub fn just_stood_up(&self, jump_up: Option<SkillId>, jump_up_used: bool, movement_with_modifiers: i32) -> bool {
        let has_jump_up = jump_up.is_some();
        let jump_up_used_for_block = has_jump_up && jump_up_used
            && self.player_action.map(|a| a.is_block_action()).unwrap_or(false);
        let just_stood_up = (self.standing_up || self.was_prone) && !has_jump_up
            && self.current_move == 3.min(movement_with_modifiers);
        let just_stood_up_for_free = self.standing_up && has_jump_up && self.current_move == 0;
        jump_up_used_for_block || just_stood_up || just_stood_up_for_free
    }

    /// Java: `setJumping(boolean)` -- clearing the flag also clears `jumpsWithoutModifiers`.
    pub fn set_jumping(&mut self, jumping: bool) {
        if jumping == self.jumping {
            return;
        }
        self.jumping = jumping;
        if !self.jumping {
            self.set_jumps_without_modifiers(false);
        }
    }

    /// Java: `setJumpsWithoutModifiers(boolean)` -- setting it also sets `jumping`.
    pub fn set_jumps_without_modifiers(&mut self, jumps_without_modifiers: bool) {
        if self.jumps_without_modifiers == jumps_without_modifiers {
            return;
        }
        self.jumps_without_modifiers = jumps_without_modifiers;
        if self.jumps_without_modifiers {
            self.set_jumping(true);
        }
    }

    pub fn is_active(&self) -> bool {
        self.player_id.is_some()
    }

    /// Java: `hasOnlyStandingUpMove()` — `isStandingUp() && getCurrentMove() ==
    /// Constant.MINIMUM_MOVE_TO_STAND_UP` (3).
    pub fn has_only_standing_up_move(&self) -> bool {
        self.standing_up && self.current_move == 3
    }

    /// Upstream `hasActedIgnoring(Skill)` (head ActingPlayer.java:489-509): `hasActed()` where a use
    /// of `ignored` does not count.
    pub fn has_acted_ignoring(&self, ignored: SkillId) -> bool {
        self.has_triggered_effect
            || self.has_moved
            || self.has_fouled
            || self.has_blocked
            || self.has_passed
            || self.forgone
            || self.used_skills.iter().any(|s| *s != ignored)
    }

    /// Upstream `isAwaitingActionDeclaration()` (head ActingPlayer.java:188).
    pub fn is_awaiting_action_declaration(&self) -> bool {
        self.awaiting_action_declaration
    }

    /// Upstream `setAwaitingActionDeclaration(boolean)` (head ActingPlayer.java:192-198). Java also
    /// notifies ACTING_PLAYER_SET_AWAITING_ACTION_DECLARATION (a protocol addition, §U1.7).
    pub fn set_awaiting_action_declaration(&mut self, awaiting: bool) {
        self.awaiting_action_declaration = awaiting;
    }

    /// Java: `isMustCompleteAction()`.
    pub fn is_must_complete_action(&self) -> bool {
        self.must_complete_action
    }

    /// Java: `setMustCompleteAction(boolean)`.
    pub fn set_must_complete_action(&mut self, must_complete_action: bool) {
        self.must_complete_action = must_complete_action;
    }

    /// Java: `isFumblerooskiePending()`.
    pub fn is_fumblerooskie_pending(&self) -> bool {
        self.fumblerooskie_pending
    }

    /// Java: `setFumblerooskiePending(boolean)`.
    pub fn set_fumblerooskie_pending(&mut self, fumblerooskie_pending: bool) {
        self.fumblerooskie_pending = fumblerooskie_pending;
    }

    /// Upstream `isInitialAdjacentPartner(String)` (0909 ActingPlayer.java:513).
    pub fn is_initial_adjacent_partner(&self, player_id: &str) -> bool {
        self.initial_adjacent_partner_ids.iter().any(|p| p == player_id)
    }

    /// Upstream `getInitialAdjacentPartnerIds()` (0909 ActingPlayer.java:517).
    pub fn get_initial_adjacent_partner_ids(&self) -> &[PlayerId] {
        &self.initial_adjacent_partner_ids
    }

    /// Upstream `setInitialAdjacentPartnerIds(String[])` (0909 ActingPlayer.java:521-527): replaces
    /// the set (a set: a repeated id is kept once). Java also notifies
    /// ACTING_PLAYER_SET_INITIAL_ADJACENT_PARTNER_IDS; the Rust model changes come from the
    /// snapshot diff, so only a changed set reaches the client.
    pub fn set_initial_adjacent_partner_ids(&mut self, player_ids: &[PlayerId]) {
        self.initial_adjacent_partner_ids.clear();
        for id in player_ids {
            if !self.initial_adjacent_partner_ids.contains(id) {
                self.initial_adjacent_partner_ids.push(id.clone());
            }
        }
    }

    /// Java: `addGrantedSkill(Skill skill, Player<?> player)` — records that `player_id`
    /// (if any) was granted `skill_id` this turn.
    pub fn add_granted_skill(&mut self, skill_id: SkillId, player_id: Option<PlayerId>) {
        let players = self.skills_granted_by.entry(skill_id).or_default();
        if let Some(id) = player_id {
            players.push(id);
        }
    }

    /// Java: `ActingPlayer.toJsonValue()`. `rules` = the game's rules (`fGame.getRules()`), whose
    /// `SkillFactory` instance of each skill supplies `getName()`. `Err` for a skill the ruleset
    /// has no class for (Java could not hold such a skill object).
    pub fn to_json_value(&self, rules: crate::enums::Rules) -> Result<serde_json::Value, String> {
        use crate::factory::skill_factory::SkillFactory;
        use crate::util::java_json::{player_state_or_null, string_or_null};
        use serde_json::Value;
        let skill_name = |id: SkillId| {
            SkillFactory::name_in(rules, id).ok_or_else(|| format!("ActingPlayer: {id:?} is not a {} skill", rules.name()))
        };
        let mut o = serde_json::Map::new();
        o.insert("playerId".into(), string_or_null(self.player_id.as_deref()));
        o.insert("currentMove".into(), Value::from(self.current_move));
        o.insert("goingForIt".into(), Value::Bool(self.goes_for_it));
        o.insert("hasBlocked".into(), Value::Bool(self.has_blocked));
        o.insert("hasFed".into(), Value::Bool(self.has_fed));
        o.insert("hasFouled".into(), Value::Bool(self.has_fouled));
        o.insert("hasMoved".into(), Value::Bool(self.has_moved));
        o.insert("hasPassed".into(), Value::Bool(self.has_passed));
        o.insert("playerAction".into(), string_or_null(self.player_action.map(PlayerAction::name)));
        o.insert("standingUp".into(), Value::Bool(self.standing_up));
        o.insert("sufferingAnimosity".into(), Value::Bool(self.suffering_animosity));
        o.insert("sufferingBloodlust".into(), Value::Bool(self.suffering_blood_lust));
        o.insert("fumblerooskiePending".into(), Value::Bool(self.fumblerooskie_pending));
        o.insert("jumpsWithoutModifiers".into(), Value::Bool(self.jumps_without_modifiers));
        // Java iterates a HashSet: the order is not model state (canonical form sorts this array).
        let mut used: Vec<Value> = Vec::with_capacity(self.used_skills.len());
        for id in &self.used_skills {
            used.push(Value::String(skill_name(*id)?.to_string()));
        }
        o.insert("usedSkills".into(), Value::Array(used));
        // JsonStringListMapOption.addTo: one JsonStringArrayOption per entry.
        let mut granted = serde_json::Map::new();
        for (id, players) in &self.skills_granted_by {
            let list = players.iter().map(|p| Value::String(p.clone())).collect();
            granted.insert(skill_name(*id)?.to_string(), Value::Array(list));
        }
        o.insert("skillsGrantedBy".into(), Value::Object(granted));
        o.insert(
            "playerStateOld".into(),
            player_state_or_null(self.old_player_state.map(|s| s.0 as i32)),
        );
        o.insert("heldInPlace".into(), Value::Bool(self.held_in_place));
        o.insert("mustCompleteAction".into(), Value::Bool(self.must_complete_action));
        o.insert("fellFromRush".into(), Value::Bool(self.fell_from_rush));
        o.insert("hasTriggeredEffect".into(), Value::Bool(self.has_triggered_effect));
        // Upstream 0909 ActingPlayer.toJsonValue: INITIAL_ADJACENT_PARTNER_IDS, written from the
        // ILL_CARRY_YOU switch on (the 3.2.0 jar has no such key).
        if crate::model::server_revision::loading_revision().is_on(crate::model::server_revision::sw::ILL_CARRY_YOU) {
            let ids = self.initial_adjacent_partner_ids.iter().map(|p| Value::String(p.clone())).collect();
            o.insert("initialAdjacentPartnerIds".into(), Value::Array(ids));
        }
        // Upstream head ActingPlayer.toJsonValue :679: AWAITING_ACTION_DECLARATION, written from
        // the SQUIG_RAGE switch on (unknown to the 3.2.0 jar). Java writes it before
        // INITIAL_ADJACENT_PARTNER_IDS; key order is not state.
        if crate::model::server_revision::loading_revision().is_on(crate::model::server_revision::sw::SQUIG_RAGE) {
            o.insert("awaitingActionDeclaration".into(), Value::Bool(self.awaiting_action_declaration));
        }
        Ok(Value::Object(o))
    }

    /// Java: `ActingPlayer.initFrom(IFactorySource, JsonValue)`, 1:1 (fields Java only sets when
    /// the key `isDefinedIn` keep their value otherwise). `Err` where Java throws (a missing
    /// primitive boolean, a wrong JSON type) and where the Java result is not representable here:
    /// an unknown skill name (Java adds `null` to the set / keeps a raw string key) or a
    /// `skillsGrantedBy` entry whose list is absent or empty (Java stores `null`).
    pub fn init_from(&mut self, rules: crate::enums::Rules, json: &serde_json::Value) -> Result<(), String> {
        use crate::factory::skill_factory::SkillFactory;
        use crate::util::java_json as j;
        let o = j::to_json_object(json)?;
        let skill = |name: &str| {
            SkillFactory::for_name_in(rules, name)
                .ok_or_else(|| format!("ActingPlayer.initFrom: skill {name:?} unknown to {} (Java null)", rules.name()))
        };
        self.player_id = j::get_string(o, "playerId")?;
        self.current_move = j::get_int(o, "currentMove")?;
        self.goes_for_it = j::get_boolean(o, "goingForIt")?;
        self.has_blocked = j::get_boolean(o, "hasBlocked")?;
        self.has_fed = j::get_boolean(o, "hasFed")?;
        self.has_fouled = j::get_boolean(o, "hasFouled")?;
        self.has_moved = j::get_boolean(o, "hasMoved")?;
        self.has_passed = j::get_boolean(o, "hasPassed")?;
        self.player_action = j::get_enum_name(o, "playerAction")?.and_then(PlayerAction::for_name_loaded);
        self.standing_up = j::get_boolean(o, "standingUp")?;
        self.suffering_animosity = j::get_boolean(o, "sufferingAnimosity")?;
        self.suffering_blood_lust = j::get_boolean(o, "sufferingBloodlust")?;
        self.fumblerooskie_pending = j::get_boolean_object(o, "fumblerooskiePending")? == Some(true);
        if j::is_defined_in(o, "jumpsWithoutModifiers") {
            self.jumps_without_modifiers = j::get_boolean(o, "jumpsWithoutModifiers")?;
        }
        self.used_skills.clear();
        if let Some(used) = j::get_array(o, "usedSkills")? {
            for element in used {
                let name = element.as_str().ok_or_else(|| format!("usedSkills: element {element}"))?;
                self.used_skills.insert(skill(name)?);
            }
        }
        if j::is_defined_in(o, "skillsGrantedBy") {
            self.skills_granted_by.clear();
            // JsonStringListMapOption.getFrom: a non-object value yields an empty map.
            if let Some(map) = o.get("skillsGrantedBy").and_then(serde_json::Value::as_object) {
                for (name, list) in map {
                    let players = list
                        .as_array()
                        .filter(|a| !a.is_empty())
                        .ok_or_else(|| format!("skillsGrantedBy.{name}: {list} (Java stores null)"))?;
                    let players = players
                        .iter()
                        .map(|p| p.as_str().map(str::to_string).ok_or_else(|| format!("skillsGrantedBy.{name}: element {p}")))
                        .collect::<Result<Vec<_>, _>>()?;
                    self.skills_granted_by.insert(skill(name)?, players);
                }
            }
        }
        self.old_player_state = j::get_player_state_id(o, "playerStateOld")?
            .map(|id| u32::try_from(id).map(PlayerState).map_err(|_| format!("playerStateOld {id}")))
            .transpose()?;
        if j::is_defined_in(o, "heldInPlace") {
            self.held_in_place = j::get_boolean(o, "heldInPlace")?;
        }
        if j::is_defined_in(o, "mustCompleteAction") {
            self.must_complete_action = j::get_boolean(o, "mustCompleteAction")?;
        }
        if j::is_defined_in(o, "fellFromRush") {
            self.fell_from_rush = j::get_boolean(o, "fellFromRush")?;
        }
        if j::is_defined_in(o, "hasTriggeredEffect") {
            self.has_triggered_effect = j::get_boolean(o, "hasTriggeredEffect")?;
        }
        // Upstream head ActingPlayer.initFrom :727-729.
        if j::is_defined_in(o, "awaitingActionDeclaration") {
            self.awaiting_action_declaration = j::get_boolean(o, "awaitingActionDeclaration")?;
        }
        // Upstream 0909 ActingPlayer.initFrom :614-617.
        if j::is_defined_in(o, "initialAdjacentPartnerIds") {
            let ids = j::get_array(o, "initialAdjacentPartnerIds")?.cloned().unwrap_or_default();
            let ids = ids
                .iter()
                .map(|p| p.as_str().map(str::to_string).ok_or_else(|| format!("initialAdjacentPartnerIds: element {p}")))
                .collect::<Result<Vec<_>, _>>()?;
            self.set_initial_adjacent_partner_ids(&ids);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::enums::PlayerAction;

    /// Java ActingPlayer.setStandingUp: true sets wasProne; setPlayerId clears it.
    #[test]
    fn standing_up_sets_was_prone_until_the_player_changes() {
        let mut ap = ActingPlayer::new();
        ap.set_player("p1".into(), PlayerAction::Move);
        ap.set_standing_up(true);
        ap.set_standing_up(false);
        assert!(ap.was_prone);
        ap.set_player("p2".into(), PlayerAction::Move);
        assert!(!ap.was_prone);
    }

    /// Java ActingPlayer.justStoodUp, its three branches.
    #[test]
    fn just_stood_up_branches() {
        let mut ap = ActingPlayer::new();
        ap.set_player("p1".into(), PlayerAction::Move);
        ap.set_standing_up(true);
        // no Jump Up: current move == min(3, MA)
        ap.current_move = 3;
        assert!(ap.just_stood_up(None, false, 6));
        ap.current_move = 2;
        assert!(ap.just_stood_up(None, false, 2));
        assert!(!ap.just_stood_up(None, false, 6));
        // Jump Up: standing up for free at move 0
        ap.current_move = 0;
        assert!(ap.just_stood_up(Some(SkillId::JumpUp), false, 6));
        // Jump Up used for a block action
        ap.set_standing_up(false);
        ap.current_move = 4;
        ap.player_action = Some(PlayerAction::Block);
        assert!(ap.just_stood_up(Some(SkillId::JumpUp), true, 6));
        assert!(!ap.just_stood_up(Some(SkillId::JumpUp), false, 6));
    }

    /// Java hasActedIgnoringNegativeTraits: isForgone counts only inside the used-skill lambda.
    #[test]
    fn acted_ignoring_negative_traits() {
        use crate::enums::Rules;
        use crate::model::server_revision::ServerRevision;
        let base = ServerRevision::base();
        let mut ap = ActingPlayer::new();
        ap.forgone = true;
        assert!(!ap.has_acted_ignoring_negative_traits(Rules::Bb2025, base));
        ap.used_skills.insert(SkillId::BoneHead);
        assert!(ap.has_acted_ignoring_negative_traits(Rules::Bb2025, base));
        ap.forgone = false;
        assert!(!ap.has_acted_ignoring_negative_traits(Rules::Bb2025, base));
        assert!(ap.has_acted_ignoring_negative_traits(Rules::Bb2016, base));
    }

    /// §U1.5 FORGONE_COUNTS_AS_ACTED (n361): head ActingPlayerHasActedTest
    /// `forgoingCountsAsActingIgnoringNegativeTraitsWithoutUsedSkills`,
    /// `usingOnlyNegativeTraitsDoesNotCountAsActingIgnoringNegativeTraits`; off before 12-02.
    #[test]
    fn forgoing_counts_as_acted_without_used_skills_from_the_switch_on() {
        use crate::enums::Rules;
        use crate::model::server_revision::ServerRevision;
        let mut ap = ActingPlayer::new();
        assert!(!ap.has_acted_ignoring_negative_traits(Rules::Bb2025, ServerRevision::newest()));
        ap.forgone = true;
        assert!(ap.has_acted_ignoring_negative_traits(Rules::Bb2025, ServerRevision::at("u14head").unwrap()));
        assert!(!ap.has_acted_ignoring_negative_traits(Rules::Bb2025, ServerRevision::at("1121").unwrap()));
        ap.forgone = false;
        ap.used_skills.insert(SkillId::BoneHead);
        assert!(!ap.has_acted_ignoring_negative_traits(Rules::Bb2025, ServerRevision::newest()));
    }

    #[test]
    fn set_and_clear() {
        let mut ap = ActingPlayer::new();
        ap.set_player("p1".into(), PlayerAction::Move);
        assert!(ap.is_active());
        ap.clear();
        assert!(!ap.is_active());
    }

    #[test]
    fn serde_round_trip() {
        let mut ap = ActingPlayer::new();
        ap.set_player("p1".into(), PlayerAction::Blitz);
        let json = serde_json::to_string(&ap).unwrap();
        let back: ActingPlayer = serde_json::from_str(&json).unwrap();
        assert_eq!(ap.player_id, back.player_id);
    }

    #[test]
    fn set_player_resets_movement_counters() {
        let mut ap = ActingPlayer::new();
        ap.current_move = 5;
        ap.goes_for_it = true;
        ap.set_player("p1".into(), PlayerAction::Move);
        assert_eq!(ap.current_move, 0);
        assert!(!ap.goes_for_it);
    }

    #[test]
    fn set_player_resets_must_complete_action() {
        let mut ap = ActingPlayer::new();
        ap.set_must_complete_action(true);
        ap.set_player("p1".into(), PlayerAction::Move);
        assert!(!ap.is_must_complete_action());
    }

    #[test]
    fn set_player_new_id_resets_has_moved() {
        // Java setPlayerId resets fHasMoved on a fresh activation. A stale has_moved would make
        // StepStandUp's `isStandingUp() && !hasMoved()` guard skip the free stand-up.
        let mut ap = ActingPlayer::new();
        ap.set_player("p1".into(), PlayerAction::Move);
        ap.has_moved = true;
        ap.has_blocked = true;
        ap.dodging = true;
        // Activate a different player: everything resets.
        ap.set_player("p2".into(), PlayerAction::Move);
        assert!(!ap.has_moved);
        assert!(!ap.has_blocked);
        assert!(!ap.dodging);
    }

    #[test]
    fn set_player_same_id_preserves_has_moved_updates_action() {
        // Java setPlayerId early-returns on an unchanged id (StringTool.isEqual), so per-activation
        // flags survive; only the action is (re)assigned. E.g. Move→Block on the same blitzer.
        let mut ap = ActingPlayer::new();
        ap.set_player("p1".into(), PlayerAction::Move);
        ap.has_moved = true;
        ap.set_player("p1".into(), PlayerAction::Block);
        assert!(ap.has_moved, "same-id set_player must not wipe has_moved");
        assert_eq!(ap.player_action, Some(PlayerAction::Block), "action must update");
    }

    #[test]
    fn add_granted_skill_tracks_players() {
        use crate::enums::SkillId;
        let mut ap = ActingPlayer::new();
        ap.add_granted_skill(SkillId::WisdomOfTheWhiteDwarf, Some("p1".into()));
        ap.add_granted_skill(SkillId::WisdomOfTheWhiteDwarf, Some("p2".into()));
        assert_eq!(
            ap.skills_granted_by.get(&SkillId::WisdomOfTheWhiteDwarf).map(|v| v.as_slice()),
            Some(["p1".to_string(), "p2".to_string()].as_slice())
        );
    }

    #[test]
    fn init_from_to_json_value_round_trip_java_shape() {
        use crate::enums::{Rules, SkillId};
        // The shape of ActingPlayer.toJsonValue() in a real replay serverGameState (1965890-like),
        // with a used skill and a granted skill added.
        let java = serde_json::json!({
            "playerId": "18160488", "currentMove": 4, "goingForIt": true, "hasBlocked": false,
            "hasFed": false, "hasFouled": false, "hasMoved": true, "hasPassed": false,
            "playerAction": "blitzMove", "standingUp": false, "sufferingAnimosity": false,
            "sufferingBloodlust": false, "fumblerooskiePending": false, "jumpsWithoutModifiers": false,
            "usedSkills": ["Bone Head"], "skillsGrantedBy": { "Wisdom of the White Dwarf": ["p1", "p2"] },
            "playerStateOld": 257, "heldInPlace": false, "mustCompleteAction": false,
            "fellFromRush": false, "hasTriggeredEffect": false
        });
        let mut ap = ActingPlayer::new();
        ap.init_from(Rules::Bb2020, &java).unwrap();
        assert_eq!(ap.player_action, Some(PlayerAction::BlitzMove));
        assert!(ap.used_skills.contains(&SkillId::BoneHead));
        assert_eq!(ap.old_player_state, Some(PlayerState(257)));
        assert_eq!(ap.to_json_value(Rules::Bb2020).unwrap(), java);
        // bb2016 spells Bone Head "Bone-Head": Java's forName returns null for the bb2020 spelling.
        assert!(ActingPlayer::new().init_from(Rules::Bb2016, &java).is_err());
    }

    #[test]
    fn init_from_follows_java_option_rules() {
        use crate::enums::Rules;
        let mut java = serde_json::json!({
            "playerId": null, "currentMove": 0, "goingForIt": false, "hasBlocked": false,
            "hasFed": false, "hasFouled": false, "hasMoved": false, "hasPassed": false,
            "playerAction": "noSuchAction", "standingUp": false, "sufferingAnimosity": false,
            "sufferingBloodlust": false, "usedSkills": [], "playerStateOld": null
        });
        let mut ap = ActingPlayer::new();
        ap.held_in_place = true; // not defined in the JSON -> Java keeps the old value
        ap.init_from(Rules::Bb2025, &java).unwrap();
        assert_eq!(ap.player_action, None); // PlayerActionFactory.forName -> null
        assert!(ap.held_in_place);
        assert!(!ap.fumblerooskie_pending); // absent Boolean -> false
        java.as_object_mut().unwrap().remove("hasFed"); // primitive from a null Boolean -> NPE
        assert!(ActingPlayer::new().init_from(Rules::Bb2025, &java).is_err());
    }

    #[test]
    fn add_granted_skill_with_no_player_creates_empty_entry() {
        use crate::enums::SkillId;
        let mut ap = ActingPlayer::new();
        ap.add_granted_skill(SkillId::WisdomOfTheWhiteDwarf, None);
        assert!(ap.skills_granted_by.contains_key(&SkillId::WisdomOfTheWhiteDwarf));
        assert!(ap.skills_granted_by.get(&SkillId::WisdomOfTheWhiteDwarf).unwrap().is_empty());
    }
}
