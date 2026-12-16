//! Which upstream Java server the engine behaves as (backlog §U1.3; design: review 2026-12-13
//! section 4, `docs/PARITY_REVIEW_2026-12-13.md`).
//!
//! FUMBBL's server changed while the replays we follow were played, and the Java engine this port
//! copies is one point in that history: upstream christerk/ffb `1888d612` (2026-03-31, 3.2.0, see
//! `docs/UPSTREAM_MERGE.md`). Each behaviour-changing upstream commit ported after it becomes ONE
//! switch in [`SWITCHES`], in upstream's commit order, and its Rust code keeps the old branch:
//!
//! ```ignore
//! if game.server_revision.is_on(sw::SOME_CHANGE) { /* the newer Java */ } else { /* 3.2.0 */ }
//! ```
//!
//! A revision turns on every switch up to a point in time, so N switches give N + 1 profiles,
//! never 2^N. Parity is claimed only at an **oracle point**, an upstream commit we hold a Java jar
//! for (3.2.0 = the cert24 jar; later the merged head).
//!
//! Like [`JavaDefectFixes`](crate::model::java_defect_fixes::JavaDefectFixes) the revision lives on
//! `Game`, is `serde(default)` and is not part of the state hash. The default is the NEWEST merged
//! upstream (what the Rust server runs); a tape or a parity run against an older oracle names it.

/// One behaviour change of upstream, ported as a switch. Its doc in the table names the Java
/// class and lines on both sides of the commit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Switch {
    /// Short name, used in logs and `--server-revision` listings.
    pub name: &'static str,
    /// The upstream commit (full hash) that changed the behaviour.
    pub commit: &'static str,
    /// The date the commit reached upstream `master`, `YYYY-MM-DD` (`on_master` in
    /// `docs/upstream/upstream_delta.csv`). Branch work reaches master by merges, so the master
    /// date, not the author date, decides which [`ORACLE_POINTS`] contain the switch.
    pub date: &'static str,
}

/// An upstream commit we hold a Java jar for (`docs/UPSTREAM_BACKLOG.md` U1.4): a revision tag
/// naming it turns on every switch that reached master on or before its date. Checked per
/// switch with `git merge-base --is-ancestor <switch> <oracle>` when the switch is added.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OraclePoint {
    /// Short name (`0909`, `1121`, `head`).
    pub name: &'static str,
    /// The upstream commit, full hash.
    pub commit: &'static str,
    /// Its date on master, `YYYY-MM-DD`.
    pub date: &'static str,
    /// Its `FantasyFootballConstants.VERSION`: `common.properties` `version=${project.version}`,
    /// the `<version>` of the commit's root `pom.xml` (§U1.7: the version a server at this point
    /// sends in `serverVersion`, which the client of the same commit checks).
    pub version: &'static str,
}

/// The oracle points after the base (U1.4 jars `D:/ffb_star/bin/ffb-ai-u14-{0909,1121,head}-f2.jar`).
pub const ORACLE_POINTS: &[OraclePoint] = &[
    OraclePoint { name: "0909", commit: "b53c6823548fa69a09f0b24d8b942b687cec41d7", date: "2026-09-09", version: "3.4.0" },
    OraclePoint { name: "1121", commit: "e078d7989ff16f5369e128e3d8a8583393dfa9fd", date: "2026-11-21", version: "3.4.0" },
    OraclePoint { name: "u14head", commit: "25e2eec3ed1e8c49489ca6eff661d3532225498f", date: "2026-12-13", version: "3.6.1" },
];

/// The upstream commit our Java engine derives from (`docs/UPSTREAM_MERGE.md`, U1.1).
pub const BASE_COMMIT: &str = "1888d61294e7a0fe0efd3bf0154c413a2a91c6a7";
/// The base's version and date.
pub const BASE_VERSION: &str = "3.2.0";
pub const BASE_DATE: &str = "2026-03-31";

/// Every switch, ordered by master date (ties: upstream commit order). Index `i` is turned on by
/// any revision with more than `i` switches. Name an index with [`sw`], which looks it up by name,
/// so blocks of switches added by separate ports merge by inserting rows at their date.
pub const SWITCHES: &[Switch] = &[
    // ── §U1.5 groups 6-12 (bomb, dwarfen grit, pass block, catch, bretonnian pastries, jump,
    //    dwarfen wisdom); rows at their master date, each tagged "g6-12" ─────────────────────
    // ── §U1.5 ledger group u15ka-1 (04-01, PR #238 merged 22:48, before n16 at 23:10) ──
    // regeneration n1/n2/n11/n12/n15 (+ wire n6/n10), PR #238 "tmt" merged 192d950d3: a failed
    // bb2025 Regeneration is re-rolled with any offered source (Thinking Man's Troll, mascot,
    // team re-roll), the multi-block dialog lists per-player ReRollOptions and is answered with
    // CLIENT_USE_RE_ROLL_FOR_TARGET, and Pro is never offered (REGENERATION is passive).
    Switch { name: "REGENERATION_RE_ROLL_SOURCES", commit: "192d950d3b32c6fe801bff67a515db8b34b998fb", date: "2026-04-01" },
    // ── end §U1.5 ledger group u15ka-1 ──
    // ── §U1.5 groups wisdom-prayers-grit (04-01) ──
    // prayers n16: bb2025 prayer 8 renamed BLESSING_OF_NUFFLE ("Blessing of Nuffle"), its handler
    // a RandomSelectionPrayerHandler (one random player gains Pro, no dialog); StepPrayers also
    // gets a debug hard-coded roll 8 in front of every draw (removed again by n24).
    Switch { name: "PRAYER_BLESSING_OF_NUFFLE", commit: "44a4a49ff9bed119d4280c8707db550750b8651a", date: "2026-04-01" },
    // ── end §U1.5 groups wisdom-prayers-grit (04-01) ──
    // g6-12 bomb n17: bb2025 Bomb sequence re-asks Kaboom! after a bounce onto a player.
    Switch { name: "BOMB_RECHECK_EXPLODE_SKILL", commit: "b7649000c8d08e379001e3e2a6262bb7a775ebe1", date: "2026-04-02" },
    // u15kc n18 (0b530bc1d, master 04-02): bb2025 TentaclesBehaviour publishes SKIP for a held
    // mover; bb2025 StepPickUp skips the pick-up.
    Switch { name: "TENTACLES_HOLD_SKIPS_PICK_UP", commit: "0b530bc1d3c8ec2b995226f211a70052ac93b48d", date: "2026-04-02" },
    // ── §U1.5 kick-off, Bullseye and singles (u15i, 04-02, n19 after n17) ──
    // dodge n19 (1179e94be, master 04-02), one commit, one switch: bb2025 StepMoveDodge fails the
    // dodge on the ARM_BAR player choice instead of re-running the re-roll (upstream's fix of
    // JD-005, bb2025 only), and the Break Tackle + Diving Tackle what-if runs only for a player
    // with an unused canAddStrengthToDodge skill (`.isPresent()` for `!= null`; no bb2025 skill
    // has it).
    Switch { name: "DODGE_ARM_BAR_AND_BREAK_TACKLE_FIX", commit: "1179e94beae34a8938e359de301bff7f16bf1b6e", date: "2026-04-02" },
    // n20 (c095b1f71, master 04-02 23:50): GameOptionId TIMEOUT_ALLOWED ("timeoutAllowed", default
    // true). With the default nothing behaves differently; the switch says from when the id is
    // known, so model JSON loaded at an older revision drops it as 3.2.0 GameOptionId.forName does.
    Switch { name: "TIMEOUT_ALLOWED_OPTION", commit: "c095b1f7124f2b59b3a41b2f6de508c1cf72a131", date: "2026-04-02" },
    // u15kc n22 (e571c04ed, master 04-03): StepTouchback (all editions) leaves the ball on an
    // empty touchback square (no CATCH_KICKOFF) and sets TurnMode REGULAR (3.2.0: KICKOFF).
    Switch { name: "TOUCHBACK_NO_PLAYER_NO_BOUNCE", commit: "e571c04edf4928bed543e0335ae1251fb0581231", date: "2026-04-03" },
    // u15kc n23 (58555bf7e, master 04-03): bb2025 StepStallingPlayer reports "did not stall after
    // all" only for a player who was stalling.
    Switch { name: "STALLING_REPORT_ONLY_WHEN_STALLING", commit: "58555bf7e206e6669f7faf831116417fd5049d72", date: "2026-04-03" },
    // ── §U1.5 groups wisdom-prayers-grit (04-04) ──
    // prayers n24: the hard-coded prayer roll 8 of n16 removed (random bb2025 prayers again).
    Switch { name: "PRAYER_ROLL_NOT_HARD_CODED", commit: "c94dc4f2b8ae556bae013e4b9ade794966f5b222", date: "2026-04-04" },
    // ── end §U1.5 groups wisdom-prayers-grit (04-04) ──
    // ── §U1.5 acceptance-driven groups (u15f, 04-06) ──
    // weather mage (2a460b85d, master 04-06): bb2025 StepWeatherMage sets the weather for good;
    // bb2025 StepEndTurn no longer calls GameState.restoreWeather.
    Switch { name: "WEATHER_MAGE_STAYS", commit: "2a460b85d1460914294720d7161dec630820f68d", date: "2026-04-06" },
    // stand-up confusion (8d971ca81, master 04-06): a bb2025 Bone Head / Really Stupid / Animal
    // Savagery failure while standing up leaves the player Prone AND confused.
    Switch { name: "STAND_UP_CONFUSION", commit: "8d971ca8194f8ead3b2fb6e44e4270e448c9be8c", date: "2026-04-06" },
    // ── §U1.5 ledger groups (u15j, 04-07, n27 before n28) ──
    // bomb n27 (4ec456b65, master 04-07): AbstractInjuryTypeBombWithModifier passes the attacker
    // to findInjuryModifiers only when the injury type isCausedByOpponent: Bomb none (3.2.0: the
    // attacker), BombForSpp the attacker (3.2.0: none). bb2020 and bb2025.
    Switch { name: "BOMB_INJURY_ATTACKER_BY_CAUSE", commit: "4ec456b65ccd76e4c6c6b104ed22a1444b6b986e", date: "2026-04-07" },
    // g6-12 bomb n28: a Ball & Chain player hit by a bomb skips the armour roll (bb2020, bb2025).
    Switch { name: "BOMB_BALL_AND_CHAIN_NO_ARMOUR_ROLL", commit: "f668dfbff851f822acfd903a90ba8e900f24b61b", date: "2026-04-07" },
    // u15kc n29 (e94e50bd3, master 04-07): bb2025 Dodgy Snack applied (kickoff) or removed (end
    // of drive) calls gameState.updatePlayerMarkings().
    Switch { name: "DODGY_SNACK_MARKINGS", commit: "e94e50bd3f274c758e64e2780b53bb4a679259e6", date: "2026-04-07" },
    // ── §U1.5 acceptance-driven groups (u15f, 04-14) ──
    // apothecary n30 (55ffd9303, master 04-14): bb2025 StepApothecaryMultiple applies every
    // injury result with updateStats = true (casualty / SPP player results recorded).
    Switch { name: "APOTHECARY_MULTIPLE_UPDATES_STATS", commit: "55ffd9303daf6050ed6006c09318d9afc8a98d15", date: "2026-04-14" },
    // u15j n31 (cd255e12b, master 04-15): bb2025 StepPuntDirection / StepPuntDistance clear
    // FieldModel outOfBounds when the ball lands in bounds (upstream's JD-001 fix).
    Switch { name: "PUNT_CLEARS_OUT_OF_BOUNDS", commit: "cd255e12bd7b8441962052af41bb015f9be9a92d", date: "2026-04-15" },
    // u15kc n34 (8385b50d2, master 04-19): Keyword SPITE and ZOAT.
    Switch { name: "KEYWORDS_SPITE_AND_ZOAT", commit: "8385b50d2767488ed5eb28f4fec998460bc9789d", date: "2026-04-19" },
    // u15kc n36 (5d6d29003, master 06-06): bb2025 Cheering Fans block assist mirrored into
    // TurnData.cheeringFansBlockAssist (model JSON + TURN_DATA_SET_CHEERING_FANS_BLOCK_ASSIST).
    Switch { name: "CHEERING_FANS_IN_TURN_DATA", commit: "5d6d2900333c9f5f8d0512be704deb6592c222cd", date: "2026-06-06" },
    // u15kc n80 (ea3a52167, master 06-08): InjuryTypeStab(ForSpp).injuryRoll sets the injury on the
    // given context (a Master Assassin re-roll's alternate is interpreted on itself).
    Switch { name: "STAB_INJURY_IN_GIVEN_CONTEXT", commit: "ea3a5216733c7a5701b8288731055646ee376698", date: "2026-06-08" },
    // ── §U1.5 groups wisdom-prayers-grit, rows at their master date ──
    // wisdom n58/n59/n60/n68/n84 (PR #251, merged dd87f2817, master 06-09): bb2025 kick-off
    // StepDwarfenWisdom x2 after the two SETUPs; Josef Bugman bought as an infamous-staff
    // inducement is replaced by Bugman's XXXXXX + Dwarfen Wisdom (StepBuyInducements). End state
    // cddbe82fd (reserves set PRONE during the re-setup).
    Switch { name: "DWARFEN_WISDOM", commit: "cddbe82fdc69ebc15518fa309ee1ec94f4780ae3", date: "2026-06-09" },
    // ── end §U1.5 groups wisdom-prayers-grit (06-09) ──
    // ── §U1.5 ledger group u15ka-2 (06-09, same PR #251 merge as DWARFEN_WISDOM) ──
    // Josef Bugman n57 (f25ace7e0): bb2025 StepEndTurn.recoverKnockout adds the ADD_TO_KO_RECOVERY
    // value (Bugman's XXXXXX) to the keg modifier instead of re-rolling a 1 (REROLL_ONES_ON_KOS);
    // KnockoutRecovery JSON carries bugmansXXXXXXModifier (all editions).
    Switch { name: "BUGMANS_KO_RECOVERY_MODIFIER", commit: "f25ace7e0f3e0f72de11c1310f89b521316c8051", date: "2026-06-09" },
    // ── end §U1.5 ledger group u15ka-2 ──
    // n53 (b7f707453, master 06-13): GameOptionId INDUCEMENTS_ALLOW_UNDERDOG_SPENDING (default
    // true; off, bb2025 StepBuyInducements gives the underdog no treasury allowance). The switch
    // says from when the id is known (model JSON loaded at an older revision drops it).
    Switch { name: "UNDERDOG_SPENDING_OPTION", commit: "b7f707453d7cc95bfc2ea1f311c60153e151bf16", date: "2026-06-13" },
    // ── §U1.5 acceptance-driven groups (u15f, 06-19), in master merge order ──
    // projectile vomit n77 (778143d60, PR #256 merged 762e8ab06, master 06-19 18:49, K2): bb2025
    // StepEndBlocking: a Projectile Vomit blitz does not move on (canMoveOn excludes usingVomit).
    // n73 (476352626, Hit and Run after PV) is net zero at 0909: regularBlock already excludes
    // usingVomit.
    Switch { name: "PV_BLITZ_ENDS_ACTIVATION", commit: "778143d605a02431567e27c31338d878cd7eae9c", date: "2026-06-19" },
    // grab (53edd9e15 + ff9c4c237, PR #254 merged da065677a, master 06-19 19:34): game option
    // grabCancelsSidestepDuringBlitz (default false); bb2025 GrabBehaviour does not grab during a
    // blitz and SidestepBehaviour ignores a Grab cancel during a blitz unless the option is on.
    Switch { name: "GRAB_SIDESTEP_BLITZ_OPTION", commit: "53edd9e15a171b76e1ad102af389749ddd7e7160", date: "2026-06-19" },
    // foul n69 (c7d5669ea, PR #253 merged 61fbce103, master 06-19 19:44): bb2025 StepEndFouling
    // clears game.defenderId.
    Switch { name: "FOUL_CLEARS_DEFENDER", commit: "c7d5669ea7b31eefea1a5f5bf0312864c6425ed4", date: "2026-06-19" },
    // pass block (f6129738a, PR #243 merged 9dbf0e1a5, master 06-19 20:00): mixed StepPassBlock
    // saves the thrower's ActingPlayer.oldPlayerState when the window opens and restores it when
    // it closes.
    Switch { name: "PASS_BLOCK_KEEPS_OLD_PLAYER_STATE", commit: "f6129738af325c050f0ee6284486901bd750c02f", date: "2026-06-19" },
    // n35 blitz icon (d066a210b, PR #246 merged 5faae79bd, master 06-21 19:41, before n99):
    // TurnData.blitzingPlayerId, set by setBlitzUsed to the acting player, cleared by startTurn,
    // written in the TurnData JSON (no ModelChangeId). All editions. Found by the cert35h head
    // client-view suite (2026-12-16): every step differed on the missing key.
    Switch { name: "BLITZING_PLAYER_IN_TURN_DATA", commit: "d066a210ba5b7292db528234c0b93f95f3ce23a9", date: "2026-06-21" },
    // u15kc n99 (bc130db9d, master 06-21): bb2025 chainsaw kickback, Breathe Fire failure and
    // Projectile Vomit self-hit name the acting player as attacker of his own injury.
    Switch { name: "SELF_INJURY_HAS_ATTACKER", commit: "bc130db9d6ec8ee30d240b850f4927f658a13747", date: "2026-06-21" },
    // g6-12 dwarfen grit n54 + n120/n121: the bb2025 skill Dwarfen Grit (Josef Bugman), a
    // defender-side armour re-roll after a broken armour roll of any modification-aware injury
    // type (end state c4f069a34, master 07-06; first shipped dd6d5323f, master 06-11).
    Switch { name: "DWARFEN_GRIT", commit: "c4f069a348c5a7e5a81e74734be1cc3f83784a0a", date: "2026-07-06" },
    // ── §U1.5 acceptance-driven groups (u15f, 07-07) ──
    // leader / team captain n71 (5f87cd7f6) + n76 (87b9fb036), both master 07-07: bb2025
    // RollMechanic.useTeamReRoll reports and consumes findUsedTeamReRollSource (the selected
    // one-drive source, else Leader, else the first one-drive, else Leader, else TEAM_RE_ROLL);
    // a re-roll the Team Captain saves consumes nothing, the Leader included.
    Switch { name: "TEAM_CAPTAIN_SAVES_LEADER", commit: "87b9fb036250f4d139e2fc5861f5b6a4275d5a4d", date: "2026-07-07" },
    // ── §U1.5 kick-off, Bullseye and singles (u15i, 07-08) ──
    // diving tackle n106 (95f4deee4, master 07-08): bb2025 StepMoveDodge keeps the successful
    // dodge roll when the pre-Diving-Tackle re-roll cannot be used (a failed Loner roll) and goes on
    // to the Diving Tackle decision; 3.2.0 fails the dodge.
    Switch { name: "DT_RE_ROLL_FAILURE_KEEPS_ROLL", commit: "95f4deee4e48564985cd72834ad273ef9536a1be", date: "2026-07-08" },
    // ── §U1.5 groups 1-5 (ill carry you, command validation, squig rage, re-roll dialogs,
    //    optional roll modifiers), at its master date inside the g6-12 rows ──────────────────
    // "command validation" n137 (master 07-18): mixed StepInitPassing ignores a CLIENT_PASS to an
    // out-of-range target (PassRangeService); the refactors n138-n143 that follow it the same day
    // are equivalent.
    Switch { name: "PASS_RANGE_GUARD", commit: "1a45f7b3ecc9dc7a48189a8e3847e9e14b79d216", date: "2026-07-18" },
    // ── §U1.5 acceptance-driven groups (u15f, 07-18) ──
    // assign touchdowns (PR #279 merged ed017f81c, master 07-18 11:53): bb2025 EndGame runs
    // ASSIGN_TOUCHDOWNS after INIT_END_GAME, which publishes TOUCHDOWNS = max(0, 2 - winner score)
    // and TEAM_ID (winner) on a concession; the winning coach picks who scores them.
    Switch { name: "ASSIGN_TOUCHDOWNS", commit: "ed017f81c562da5acac135e8e9890d8f459e918b", date: "2026-07-18" },
    // getting even option (484de8a27 DISABLE_GETTING_EVEN, inverted by ee5cf6c52, master 07-18):
    // game option enableGettingEven (default true); bb2025 StepApothecary / StepApothecaryMultiple
    // only offer Getting Even when it is on.
    Switch { name: "ENABLE_GETTING_EVEN_OPTION", commit: "ee5cf6c52dc0ec09708ef16746020d6c183ec5e8", date: "2026-07-18" },
    // u15kc n147 + n150 (c82018424, 58e232d7b, master 07-18; n147's bb2020 part is undone by
    // n150 the same day): bb2025 an acting-team player into the crowd (pushback, Ball & Chain,
    // TTM) or through a trap door ends the turn with or without the ball.
    Switch { name: "CROWD_TURNOVER_BB2025", commit: "58e232d7b795663da989ed3ef03300b58cb6dbaf", date: "2026-07-18" },
    // u15kc n152 (ab2a9be87, master 07-18): bb2020 StepTrapDoor, the same without the ball.
    Switch { name: "TRAP_DOOR_TURNOVER_WITHOUT_BALL_BB2020", commit: "ab2a9be873862abf751a088bc2383b91c075d415", date: "2026-07-18" },
    // "ill carry you" (delta.csv n38-n154): the bb2025 trait I'll Carry You (Grak &
    // Crumbleberry) as it ships at the 0909 oracle point; the ICY files are unchanged from 0909
    // to the head. The WIP flips between (ONCE_PER_TURN / ONCE_PER_HALF, the skill toggle) never
    // reached an oracle point. Last commit of the group: 17ae749fd (master 07-19).
    Switch { name: "ILL_CARRY_YOU", commit: "17ae749fd94f331d5f6882ef2313fd30daf31abf", date: "2026-07-19" },
    // ── §U1.5 acceptance-driven groups (u15f) ──
    // leader n90 (581341a53, master 06-21) + n155 (ea244a6d7, master 07-19): bb2025
    // StepMasterChef.setLeaders marks every unused Leader used at the half's start and registers
    // only those on the pitch (end state ea244a6d7, shipped at 0909).
    Switch { name: "LEADER_MARKED_USED_ON_PITCH", commit: "ea244a6d78e08c9a21ec781aadd442ccbcd17182", date: "2026-07-19" },
    // jump up / foul appearance (ef74589d0, master 07-19 16:15): bb2025 Block runs JUMP_UP before
    // FOUL_APPEARANCE and drops STAND_UP; a failed Foul Appearance no longer knocks a
    // standing-up blocker Prone.
    Switch { name: "JUMP_UP_BEFORE_FOUL_APPEARANCE", commit: "ef74589d0b067646edbb9845b5c216b4fc7ddeef", date: "2026-07-19" },
    // concession spp (d0c1610be, master 07-19 22:33): bb2025 StepInitEndGame clears the SPP
    // tallies of every player of a conceding team (PlayerResult.clearSpp).
    Switch { name: "CONCESSION_CLEARS_SPP", commit: "d0c1610be58731642288043047f6c95d7c3c104e", date: "2026-07-19" },
    // ── §U1.5 kick-off, Bullseye and singles (u15i, 07-19, n158 after n157) ──
    // plague ridden n158 (2ef664d8c, master 07-19 23:46): bb2025 InjuryMechanic
    // .canRaiseInfectedPlayers only while the acting player's action is a Block, Blitz or Vicious
    // Vines (PlayerAction.isBlock); a foul or other casualty raises no Rotter.
    Switch { name: "PLAGUE_RIDDEN_BLOCK_ONLY", commit: "2ef664d8c7ba4e56bb2bbeedbf4d50556806aa74", date: "2026-07-19" },
    // getting even n144 (c090a6396, 07-18) + n159 (c512d46f4, 07-20): bb2025 StepGettingEven
    // skips stars, mercenaries and infamous staff (end state c512d46f4, shipped at 0909).
    Switch { name: "GETTING_EVEN_NOT_FOR_STARS", commit: "c512d46f4d0cf49916a888e92c768dae98422ec9", date: "2026-07-20" },
    // g6-12 bomb n161: a bomb turn sends to the box at the bombardier team's turn number.
    Switch { name: "BOMB_SEND_TO_BOX_TURN_OF_BOMBARDIER", commit: "54217e7bbca0621578ccc91f2e3d9aa63edc3c49", date: "2026-07-20" },
    // ── §U1.5 kick-off, Bullseye and singles (u15i, 07-22) ──
    // steady footing n162 (6285f48f7, master 07-22, before aacc69585): bb2025 StepSteadyFooting
    // fails straight away for a player who is already Prone or Stunned (no roll, no dialog).
    Switch { name: "STEADY_FOOTING_NOT_ON_GROUND", commit: "6285f48f7c764cecabb1cbf724d083326f292c31", date: "2026-07-22" },
    // chainsaw kickback (aacc69585, master 07-22): the bb2025 block / foul chainsaw kickback no
    // longer needs an armour break to knock the chainsaw player down (requiresArmourBreak false).
    Switch { name: "CHAINSAW_KICKBACK_KNOCKS_DOWN", commit: "aacc6958558e378c6bfa26e621906c3098f237f4", date: "2026-07-22" },
    // ttm to crowd (9dbc01c1f, master 07-23): bb2025 StepRightStuff publishes END_TURN true for a
    // thrown player who fell or left the pitch (was: END_TURN = thrown player had the ball).
    Switch { name: "TTM_OUT_OF_BOUNDS_ENDS_TURN", commit: "9dbc01c1f8b380f47116e38d0d19cbaa68967f62", date: "2026-07-23" },
    // u15kb n165 (c84a23c86, master 07-24, before 88a18c1c8): bb2025 StepMoveDodge writes
    // ReportModifiedDodgeResultSuccessful only with a canAddStrengthToDodge skill (no null skill).
    Switch { name: "DODGE_NO_NULL_SKILL_REPORT", commit: "c84a23c868f21e52f6846681620485ec385bb82d", date: "2026-07-24" },
    // u15j n166 (88a18c1c8, master 07-24): bb2025 TtmMechanic.canThrow without the ST >= 5 test.
    Switch { name: "TTM_NO_STRENGTH_REQUIREMENT", commit: "88a18c1c88e45d551770c0359d2965fa03cb7d81", date: "2026-07-24" },
    // ── §U1.5 kick-off, Bullseye and singles (u15i, 07-25, n167) ──
    // ballista n167 (61df45fe6, master 07-25): the bb2025 TTM / KTM re-roll dialog carries the
    // acting player's unused re-roll skill for the action (The Ballista is offered).
    Switch { name: "BALLISTA_RE_ROLL_OFFERED", commit: "61df45fe69ef484a631bfd9d31683c3bc94e1e7a", date: "2026-07-25" },
    // u15kc n168 (8f648efa4, master 07-25): StepTouchback split; the bb2025 copy sets KICKOFF again
    // (bb2016 / bb2020 keep n22's REGULAR).
    Switch { name: "TOUCHBACK_KICKOFF_BB2025", commit: "8f648efa4fd39e6f3da478e8e8904a87e4bb68d9", date: "2026-07-25" },
    // u15kc n169 (5e31bd67d, master 07-25): bb2025 bounceBall publishes BALL_OUT_OF_BOUNDS; bb2025
    // StepEndPunt ends the turn on it.
    Switch { name: "PUNT_OUT_OF_BOUNDS_TURNOVER", commit: "5e31bd67daeeab8e0bfc24167b145ec2fe7112b1", date: "2026-07-25" },
    // "command validation" n170 + n173 (master 07-25 / 07-26): bb2025 StepInitThrowTeamMate keeps
    // the chosen thrown player against a duplicate CLIENT_THROW_TEAM_MATE (a PICKED_UP player is
    // skipped); the end state at 0909 is 948263e57.
    Switch { name: "TTM_DUPLICATE_GUARD", commit: "948263e57ce534f28b536a359ede28c285103c23", date: "2026-07-26" },
    // ── §U1.5 acceptance-driven groups (u15f, 07-28) ──
    // player loss count (85d65415b, master 07-28 20:43; property from 3dc9070dc, 07-18): bb2025
    // StepPlayerLoss counts SkillMechanic.countAdvancements(player): gained non-STAT_DECREASE
    // skills without Hatred / Team Captain (doesNotCountAsAdvancement), minus one for
    // canSaveReRolls.
    Switch { name: "PLAYER_LOSS_SKILL_MECHANIC_COUNT", commit: "85d65415b5112060daea973a1270c8dcd77add46", date: "2026-07-28" },
    // g6-12 bomb n160 + n185/n186: StepEndBomb restores the original bomber's base (end state
    // 9de75bfba: bb2025 keeps the active flag, bb2020 re-activates).
    Switch { name: "BOMB_END_RESTORES_BOMBER_BASE", commit: "9de75bfba2ec1cb003e0efc23184b5c11d46a7e3", date: "2026-08-02" },
    // ── §U1.5 kick-off, Bullseye and singles (u15i, 08-02, n184 after n185/n186) ──
    // taunt n70 + n72 + n78 + n93 + n184 (bf8e33160..f441545ba, end state master 08-02): bb2025
    // StepFollowup asks Taunt (forceOpponentToFollowUp) only when the defender is not distracted
    // (Confused / Hypnotized); n184 dropped the interim standing check.
    Switch { name: "TAUNT_NOT_WHEN_DISTRACTED", commit: "f441545ba7b4646ec175a7becca04d67652db430", date: "2026-08-02" },
    // u15j n187 + n188 (30400b7fd, be46e5920; PR #294 merged 08-06 18:09, before #291): the new
    // bb2025 StepWizard hits prone and stunned players with a Fireball, and has no Lightning.
    Switch { name: "WIZARD_HITS_DOWN_PLAYERS", commit: "30400b7fd68bb7ce31145d8365b53683e4ca3fb8", date: "2026-08-06" },
    Switch { name: "WIZARD_NO_LIGHTNING", commit: "be46e5920fd5e0d39146a7871d719d9bdc6d6643", date: "2026-08-06" },
    // g6-12 bomb n179-n181: a bb2025 bomb hit raises the turnover only when the player goes
    // down (DropPlayerFromBombCommand), Steady Footing in the SpecialEffect sequence does not
    // revert it (end state 769f5eae1, master 08-06).
    Switch { name: "BOMB_TURNOVER_WHEN_DOWN", commit: "769f5eae16cd9c488b4fc38153bb96ab4ac219f5", date: "2026-08-06" },
    // u15ka-4 n177 (2b9c0a9ee, PR #295 merged 29e7b0cfd 08-06 19:23, after #291): Ball & Chain /
    // pitch invasion. InjuryTypeBallAndChain's injury roll is a fixed 5+5 (all editions); bb2025
    // StepApplyKickoffResult pitch invasion pushes APOTHECARY + CONSUME_PARAMETER for each stunned
    // player with that team's ApothecaryMode (was HOME); bb2025 StepApothecary DO_REQUEST with no
    // apothecary left is treated as declined (no dialog).
    Switch { name: "BALL_AND_CHAIN_PITCH_INVASION", commit: "2b9c0a9ee7c6f65a38d5d962a8d91b1c3790df41", date: "2026-08-06" },
    // u15kc n199 (4206851c2, master 08-08): bb2025 TentaclesBehaviour ends a held mover's action.
    Switch { name: "TENTACLES_HOLD_ENDS_ACTION", commit: "4206851c27b770420666088c63ed9d56b0c98fd1", date: "2026-08-08" },
    // u15kc n204 (08a7ec97d, master 08-14; net of n203 + n204): bb2025 StepHandleDropPlayerContext
    // offers an attacker-side modification to injuryContext.fAttackerId when provided.
    Switch { name: "INJURY_DIALOG_TO_ATTACKER", commit: "08a7ec97db6b8afb0b981b8c9566c6152b10f8c0", date: "2026-08-14" },
    // ── §U1.5 acceptance-driven groups (u15f, 08-23) ──
    // foul appearance n206 (9519cdc3f, master 08-23): bb2025 StepEndMoving clears game.defenderId
    // at every move end (a Shadowing defender no longer reaches the next sequence).
    Switch { name: "END_MOVING_CLEARS_DEFENDER", commit: "9519cdc3f1e2d73c88962fbc2a864f3a6479d08b", date: "2026-08-23" },
    // u15j n207 (c44abb0d5, master 08-23 00:35, after PR #304 at 00:31): the bb2025 Stunty no
    // longer registers passesAreInterceptedEasier (no "Thrower has Stunty" interception modifier).
    Switch { name: "STUNTY_NO_EASIER_INTERCEPTION", commit: "c44abb0d5fa370b89e0c6868247205ae4b3454d0", date: "2026-08-23" },
    // ── §U1.5 kick-off, Bullseye and singles (u15i, 08-28, n210 + n212 + n214) ──
    // catch n212 (c9f8dc6b4, master 08-28; with n210 722b34784 and n214 6e57db67b, as shipped at
    // 0909): bb2025 StepCatchScatterThrowIn asks the acting team, then the other team, to pick ONE
    // catcher among the direct catcher and the adjacent usable Diving Catch players
    // (PlayerChoiceMode CATCH) and moves the ball / bomb to him; the DECLARE_DIVING_CATCH /
    // DIVING_CATCH flow is gone.
    Switch { name: "DIVING_CATCH_CHOICE", commit: "c9f8dc6b47292ad8b2660b7a0d08f2d77cc128e6", date: "2026-08-28" },
    // u15kc n213 (fe318e2d8, master 08-29): bb2025 StepKickoffReturn (new class) no longer excludes
    // Kick-off Return players on the line of scrimmage; bb2016 / bb2020 keep the mixed copy.
    Switch { name: "KICKOFF_RETURN_FROM_LOS", commit: "fe318e2d83d2836341f16269dd5f66bfe6428ef9", date: "2026-08-29" },
    // u15kb n195 + n216 + n217 (89c9e67de 08-08, d82393300 08-31, end state d56f686bf 09-02; no
    // oracle point between them): ReRollService / UtilServerReRoll resolve a null re-roll skill,
    // the acting player's unused source for the action, any other player's
    // UtilCards.getRerollSource (all editions).
    Switch { name: "RE_ROLL_SKILL_ALWAYS_RESOLVED", commit: "d56f686bf4a31ef5306a4936be5c657aa4558e15", date: "2026-09-02" },
    // u15j n219 (dc7135988, PR #310 merged 09-04 17:20, before #311): InjuryTypeCrowd (all
    // editions) hands no attacker to findInjuryModifiers.
    Switch { name: "CROWD_INJURY_NO_ATTACKER_MODIFIERS", commit: "dc713598881dcaa4c11fc639ec0afda15de05541", date: "2026-09-04" },
    // "command validation" n209 + n221 (master 09-04): EndTurnCommandValidator in StepSetup,
    // StepApplyKickoffResult, StepDwarfenWisdom and StepSwarming of the three editions; the end
    // state is 546c2fbcc (expected turn modes per step).
    Switch { name: "END_TURN_COMMAND_VALIDATOR", commit: "546c2fbcc2e88c1fc495b07687701be93633a129", date: "2026-09-04" },
    // u15j n222 (6cdddc1c0, master 09-04 23:43, after #311): bb2025 StepDropFallingPlayers, an
    // attacker knocked down by his block takes InjuryTypeBlock(REGULAR, false): no defender Chainsaw.
    Switch { name: "BLOCK_FALL_NO_DEFENDER_CHAINSAW", commit: "6cdddc1c08786b618fcb729075967836a9a31566", date: "2026-09-04" },
    // "command validation" n218 + n228 + n229 (master 09-06): bb2025 StepInitMoving /
    // StepInitSelecting trim a client move path (UtilServerPlayerMove.trimUnsafeMoveStack, with
    // the first square's jump validation) and StepInitMoving ends the move on an emptied path.
    Switch { name: "TRIM_UNSAFE_MOVE_STACK", commit: "e9cb1348a35dda6137a229578a73086e78017872", date: "2026-09-06" },
    // ── §U1.5 dodge rework (u15h) ──
    // n226 02ec68aa9 .. n281 43a845f6c (PR #323, merged 33cf474b3 on master 10-23; the pass-block
    // turn mode n281 10-24): bb2025 optional dodge modifiers. Break Tackle is applied only when the
    // coach selects it; StepMoveDodge rolls plain and offers the minimal modifier combinations
    // together with the re-roll in a reRollModifierChoice dialog (CLIENT_RE_ROLL_MODIFIER_CHOICE),
    // also when a Diving Tackle could still make the dodge fail; the Dodge skill re-roll is not
    // automatic while options exist; DivingTackleBehaviour without the Break Tackle forcing; the
    // move-square minimumRollDodge is the preview with every-turn bonuses and a pending Diving
    // Tackle. End state 3dd1b7256 / d47bab219 as merged.
    Switch { name: "OPTIONAL_DODGE_MODIFIERS", commit: "33cf474b3dca27fceb2040efc801e46b6741bb9e", date: "2026-10-23" },
    // u15kb dump-off pass block n278 + n280 + n281 + n283 (b3664af23, 1cc47fa52, 43a845f6c,
    // 351cdeed9; PR #331 merged 922a3244d on master 10-24, one piece, so no oracle point sees an
    // intermediate state): bb2025 StepPassBlock opens On The Ball for the active team during an
    // opposing Dump-off in the new turn mode DUMP_OFF_PASS_BLOCK (team re-rolls yes, Pro no; no
    // Dump-off in it); the interrupted acting player is excluded, keeps its MOVING state and is
    // restored with the defender and the target selection afterwards. TurnMode.isPassBlock().
    Switch { name: "DUMP_OFF_PASS_BLOCK", commit: "922a3244d91cf79a5dfb9f581a4c867ef5e6e961", date: "2026-10-24" },
    // ── §U1.5 groups wisdom-prayers-grit (10-25) ──
    // prayers n284: bb2025 StepPrayers grants no underdog prayers at INDUCEMENT_PRAYERS_COST 0
    // (3.2.0 divides by zero).
    Switch { name: "PRAYER_COST_ZERO_SKIPS", commit: "5a4bee139e88cb81b94081e643bddaa3c00bde33", date: "2026-10-25" },
    // wisdom n286: StepDwarfenWisdom.leave reactivates the eligible players not chosen for the
    // re-setup (in 1121 and the head, not in 0909).
    Switch { name: "DWARFEN_WISDOM_REACTIVATE", commit: "edddf92a10835510257d9a11b9c070a8f6a25e19", date: "2026-10-25" },
    // prayers n287: the same for bb2020 StepPrayers.
    Switch { name: "PRAYER_COST_ZERO_SKIPS_BB2020", commit: "5ba9f662ba105b1db41da82b524006ad2633753f", date: "2026-10-25" },
    // ── end §U1.5 groups wisdom-prayers-grit (10-25) ──
    // u15kc n285 (5a74e346f, master 10-27): bb2025 StepDropFallingPlayers, a defender whose ball
    // was stripped during the pushback is not eligible for Safe Pair of Hands.
    Switch { name: "STRIP_BALL_NO_SAFE_PAIR_OF_HANDS", commit: "5a74e346f161946cc085198c5fee9e3143d750a9", date: "2026-10-27" },
    // "command validation" n288 (refactor row, master 10-27): bb2025 TurnActionLimitService checks
    // a declared or switched once-per-turn action in StepInitSelecting and the init steps of
    // moving, blocking, fouling, punting and throwing team-mates.
    Switch { name: "TURN_ACTION_LIMIT", commit: "49b73d029cfb6e4172b39c3ad4152825fca7cf9d", date: "2026-10-27" },
    // u15kc n292 (97d96e790, master 10-27; net of n289 + n292): bb2025 Lone Fouler is also offered
    // on a broken double or a stalling roll at the end of turn; assists still forbid it.
    Switch { name: "LONE_FOULER_DOUBLE_OR_STALLING", commit: "97d96e79065fde41033e9b033e334ffce27e0b6b", date: "2026-10-27" },
    // u15kc n291 (34f903640, master 10-27): bb2025 PassMechanic.passModifiers counts a stood-up
    // blocker's tackle zone against the dump-off thrower.
    Switch { name: "DUMP_OFF_COUNTS_STOOD_UP_BLOCKER", commit: "34f9036407746f8173f6de6a79a4255be0ba473f", date: "2026-10-27" },
    // ── §U1.5 re-roll service layer (u15g), found on the way ──
    // PR #325 (aa579730e + a02ae611c, merged 294f6a58e 10-27 19:32, after TURN_ACTION_LIMIT's
    // 18:32): CLIENT_APOTHECARY_CHOICE carries only `choiceNewInjury`; the apothecary steps take
    // the old or new injury from the shown DialogApothecaryChoiceParameter.
    Switch { name: "APOTHECARY_CHOICE_FROM_DIALOG", commit: "294f6a58e75091985eb81b78298b04970b013039", date: "2026-10-27" },
    // u15kc n302 (36ffc0521, master 10-27): Keyword becomes a value class; a name that is no
    // official keyword is a custom keyword keeping its spelling (was UNKNOWN), compared ignoring case.
    Switch { name: "CUSTOM_KEYWORDS", commit: "36ffc0521e522c8b8255ff21297649b6f3ce922e", date: "2026-10-27" },
    // u15kb n317 + n318 + n319 (a7f1bfe9a, e0cc1b05e, ea4c4c2da; PR #348 merged e8b09ee60 on
    // master 10-30, one piece): bb2025 RollMechanic no longer prohibits team re-rolls in
    // PASS_BLOCK and takes the re-roll team / turn data from the thrower's (not playing) side
    // there; bb2025 StepPassBlock clears the move squares when the pass block ends (and recomputes
    // them for an action interrupted by a dump-off). n318's pass-blocker drop change is reverted
    // by n319 inside the PR.
    Switch { name: "PASS_BLOCK_TEAM_RE_ROLL", commit: "e8b09ee6083e14faabfd855851936f7d7ca5afac", date: "2026-10-30" },
    // u15kc n320 (462645d09, master 10-31): bb2025 Dodgy Snack kickoff always updates the player
    // state dependent properties (Leader re-roll) and the markings.
    Switch { name: "DODGY_SNACK_UPDATES_STATE_PROPERTIES", commit: "462645d0987361149ec61e6fab9d97b219d70ee5", date: "2026-10-31" },
    // ── §U1.5 re-roll service layer (u15g) ──
    // re-roll dialogs n321-n330 (666d08759, 5ef01d4d1, e9f17d18a, b6fedf466, ..., PR #349 merged
    // 29c205e32, master 11-04): bb2025 RollMechanic.useReRoll decomposes the source
    // (ReRollSourceComposer: team re-roll, Drive Bonus ReRoll, mascot, Pro and their combinations);
    // a plain TEAM_RE_ROLL spends Leader first, then a regular re-roll, a drive bonus re-roll only
    // when nothing else is left; a source that is not available counts as a failed re-roll. End
    // state b6fedf466 (DRIVE_BONUS naming), shipped at 1121. u15kb-2 adds the dialog side of the
    // same PR (n321-n323, n325, n328, n329; the per-source and SINGLE_USE properties of n321 / n322
    // never reach an oracle point and share this switch): the dialogs list MASCOT, TRR,
    // DRIVE_BONUS, LEADER (findTeamReRollProperties), the legacy one-drive names read as
    // DRIVE_BONUS, CLIENT_USE_PRO_RE_ROLL_FOR_BLOCK carries a Pro composition, and the bb2025
    // multi-block Dauntless / Foul Appearance dialog is reRollForTargetsProperties.
    Switch { name: "EXPLICIT_TEAM_RE_ROLL_SOURCES", commit: "b6fedf46600a0cd25239d4c921ccfe09cce6b505", date: "2026-11-04" },
    // u15kc n326 n327 n337 n338 (fa3406ca3..a43be1b60, master 11-12): bb2025 Dodge / Watch Out! on a Stumble
    // asks per the defending coach's setting.dodgeBlock (per-side gameplay settings in GameState, from
    // the user-settings flow); a missing setting is Situational; Ball and Chain asks no re-roll without a setting.
    Switch { name: "DODGE_BLOCK_SETTING", commit: "a43be1b608c3a051e480d4e1d4777e864ac44921", date: "2026-11-12" },
    // u15kc n341 (e5bfba150, master 11-12): bb2025 StepInitMoving recomputes the move squares
    // before each step and ends the move on a target without one.
    Switch { name: "MOVE_NEEDS_SERVER_MOVE_SQUARE", commit: "e5bfba1503adf2aa6927bf2aa4d4862b959fa74f", date: "2026-11-12" },
    // "command validation" n342 (master 11-14): bb2025 StepInitFeeding takes only an offered bite
    // victim (FeedingVictimService).
    Switch { name: "FEEDING_VICTIM_SERVICE", commit: "44dd0f5b7b8168c2e697aff9ccafcc0acab65a28", date: "2026-11-14" },
    // ── §U1.5 groups wisdom-prayers-grit (11-14, after n342) ──
    // prayers n343: the bb2025 ThrowARock generator no longer pushes APOTHECARY(DEFENDER) +
    // CATCH_SCATTER_THROW_IN (the surrounding inducement sequence has them).
    Switch { name: "THROW_A_ROCK_SINGLE_INJURY", commit: "73a2da6420a74b1603ad7faf5b5e3d58e5db1274", date: "2026-11-14" },
    // ── end §U1.5 groups wisdom-prayers-grit (11-14) ──
    // u15h (master 11-15, PR #364 33cf26ae5): bb2025 SeriousInjury.BROKEN_SHOULDER, rolled on the
    // SI table's 6 in place of DISLOCATED_SHOULDER (kept as a legacy value).
    Switch { name: "BROKEN_SHOULDER", commit: "1c7a152b2e7e429c3ccb91e66776fe9a152a5df9", date: "2026-11-15" },
    // u15j n346 (5f95b1d62, master 11-18): bb2025 StepEndTurn Argue the Call bans the coach on a
    // natural 1 (3.2.0: on the roll modified by Biased Referee).
    Switch { name: "ARGUE_THE_CALL_NATURAL_BAN", commit: "5f95b1d62d086326b58dc0bd3bf98358c11c923a", date: "2026-11-18" },
    // u15j n347 (219e85348, master 11-19): bb2025 ReallyStupidBehaviour, a Distracted adjacent
    // team-mate gives no help.
    Switch { name: "REALLY_STUPID_DISTRACTED_NO_HELP", commit: "219e85348094d2ccf83c49fdd26d269c30a9baa1", date: "2026-11-19" },
    // u15kb n369 (ab1d426db, PR #375 merged 11-22 before PR #373): bb2025 StepPickUp's Secure the
    // Ball re-roll prompt ignores only Sure Hands (canRerollPickUp); n368 (658695091, all skills)
    // is superseded the same day.
    Switch { name: "SECURE_THE_BALL_IGNORES_SURE_HANDS", commit: "ab1d426db5ec976d14bdbe3d02cd56850086812a", date: "2026-11-22" },
    // u15kb n349 (b3d067bf7, master 11-22): bb2025 StepCatchScatterThrowIn catches
    // CATCH_MISSED_PASS in its own mode (no scatter -1).
    Switch { name: "CATCH_MISSED_PASS_KEEPS_MODE", commit: "b3d067bf70f79918607b09172b476ab4717eb182", date: "2026-11-22" },
    // u15kb n350 (ef7d6ddc8, master 11-22 after b3d067bf7): bb2025 StepResolvePass publishes the
    // new CATCH_MISSED_BOMB for an inaccurate bomb (no scatter -1 on its catch).
    Switch { name: "CATCH_MISSED_BOMB", commit: "ef7d6ddc89ab9e78337a80eb5b2aa3d95201cac1", date: "2026-11-22" },
    // u15kb n361 (51de049cf, master 12-02): ActingPlayer.hasActedIgnoringNegativeTraits counts
    // forgoing without a used skill.
    Switch { name: "FORGONE_COUNTS_AS_ACTED", commit: "51de049cf336fe7a94ac1d28da7ddcf75ec21bd0", date: "2026-12-02" },
    // u15kc n391 (a23d4af39, master 12-04): bb2025 StateMechanic.reportInjury, a declined
    // modification is handled specially only before regeneration.
    Switch { name: "DECLINED_MODIFICATION_REPORTED_ONCE", commit: "a23d4af39edeab35c741c711c583747cf70fd702", date: "2026-12-04" },
    // "command validation" n382 + n383 + n386 (master 12-05): bb2025 StepApothecary /
    // StepApothecaryMultiple take apothecary, inducement and regeneration re-roll answers only
    // from the injured team's coach; end state 22a925262.
    Switch { name: "APOTHECARY_SENDER", commit: "22a925262293efc7cf9f99381b7dd2740122b0d4", date: "2026-12-05" },
    // ── §U1.5 ledger group u15ka-3 (12-05, the same PR #381 merge af63f5f66 as APOTHECARY_SENDER) ──
    // Bretonnian Pastries n296/n311/n313/n335/n336/n380/n381/n384/n389: the bb2025
    // bretonnianPastries inducement (Usage KNOCKOUT_RESERVE), offered in the apothecary dialog(s)
    // of StepApothecary / StepApothecaryMultiple for a Knocked Out player (KnockoutReserveService:
    // d6 2+ puts him in Reserves), and the local-game default INDUCEMENT_BRETONNIAN_PASTRIES_MAX 5.
    // The whole branch reached master in one merge, so no oracle point sees an intermediate state.
    Switch { name: "BRETONNIAN_PASTRIES", commit: "40bd49f8391156e6a4da8f80862044b03c4882e8", date: "2026-12-05" },
    // ── end §U1.5 ledger group u15ka-3 ──
    // u15j n397 (5f36d8db7, PR #393, the first 12-09 merge): bb2025 RollMechanic drops
    // checkTeamCaptain; team re-rolls and the mascot are always spent (no d6, no report).
    Switch { name: "TEAM_CAPTAIN_NO_RE_ROLL_SAVE", commit: "5f36d8db7789d65639593f11f81728b4de25df47", date: "2026-12-09" },
    // u15j n396 (e707f646b, PR #392 merged 12-09 after #393, before #390): GameOptionFactory
    // grabCancelsSidestepDuringBlitz defaults to true (Nov 2026 FAQ).
    Switch { name: "GRAB_BLITZ_DEFAULT_ON", commit: "e707f646b0c904e0d1d7d26a3f930fc21d37d993", date: "2026-12-09" },
    // u15j n394 (1c5ceb093, PR #390 merged 12-09 before the Swoop PR): bb2025 PassMechanic, a
    // modified 1 is INACCURATE (only <= 0 or a natural 1 fumbles); Hail Mary minimum one lower.
    Switch { name: "PASS_MODIFIED_ONE_INACCURATE", commit: "1c5ceb0939c90a51ecdbee2ad8227ab27bd7645f", date: "2026-12-09" },
    // u15kc n395 (d2e1502ec, master 12-09): Steady Footing only in the player's own activation
    // (no pass block, kick-off return or bomb thrown back); a thrown rock bypasses it.
    Switch { name: "STEADY_FOOTING_OWN_ACTIVATION", commit: "d2e1502ec74fd15bffda3a6d890257c34a209edd", date: "2026-12-09" },
    // "command validation" n402 (master 12-09): bb2025 StepSwoop takes the skill answer once, for
    // an offered skill, from the active coach.
    Switch { name: "SWOOP_ANSWER", commit: "1a1594a2e7754498b3103902a09fde3c1ca8c0af", date: "2026-12-09" },
    // u15kc n398 + n400 + n401 + n404 (3d4a1f1db .. 93d2af347, master 12-09): Bullseye is a choice to
    // scatter a superb throw only twice (asked in StepInitScatterPlayer, or together with Swoop) and
    // re-rolls one throw scatter; the old land-on-target Bullseye dialog is gone.
    Switch { name: "BULLSEYE_SCATTER_CHOICE", commit: "93d2af347687e0286f127bafcfa1a934836a340f", date: "2026-12-09" },
    // u15j n405 (7cea3b6aa, PR #398 merged 12-12, before dbf7c0891 in it): UtilPlayer
    // findEligibleDivingTacklers (bb2025 callers) drops chomped or rooted tacklers.
    Switch { name: "DIVING_TACKLE_NOT_PINNED", commit: "7cea3b6aa0e79a359beefef97e1fd0537cc573ed", date: "2026-12-12" },
    // u15kd n393 + n410 (15a4fc06e, 3251a6f1f, master 12-12; end state 3251a6f1f): bb2025
    // Trickster is offered before a Hypnotic Gaze (StepTrickster(HYPNOTIC_GAZE) in the Move
    // sequence), before Black Ink and the Zoat gaze resolve (TricksterService) and before the Look
    // Into My Eyes steal roll (StepTrickster(STAR_PLAYER_RULE)); outside a block the step pushes
    // its own PICK_UP + CATCH_SCATTER_THROW_IN for a ball the player lands on.
    Switch { name: "TRICKSTER_GAZE", commit: "3251a6f1f352a3232c64f34ec8715422d7b77d9e", date: "2026-12-12" },
    // u15kc n406 + n413 (268a985bb, 3e260320d, master 12-12): bb2025 Trickster and Furious Outburst end
    // all chomps the player is involved in; a stored chomped OLD_DEFENDER_STATE is not restored.
    Switch { name: "TRICKSTER_RELEASES_CHOMPS", commit: "3e260320df8afc5bbb5e1c40b51d255635a85467", date: "2026-12-12" },
    // "command validation" n416 (master 12-12): BlockCommandValidator in StepInitSelecting /
    // StepInitMoving / StepInitBlocking of the three editions ignores a block of the acting player.
    Switch { name: "BLOCK_COMMAND_VALIDATOR", commit: "dbf7c089136c3702f0e46e75694444061e689e1a", date: "2026-12-12" },
    // u15kc n417 (ec2a9d6e8, master 12-12; net of n415 + n417): bb2025 StepChomp lets a player
    // who stood up chomp during a blitz.
    Switch { name: "CHOMP_AFTER_STAND_UP_IN_BLITZ", commit: "ec2a9d6e865d4b5180b3da6087cb118bee39f2f0", date: "2026-12-12" },
    // u15kb n418 (1545f53ae, PR #399 merged 12-12 after #398): bb2025 StepCatchScatterThrowIn
    // catches CATCH_ACCURATE_PASS_EMPTY_SQUARE in its own mode (no scatter -1).
    Switch { name: "CATCH_ACCURATE_EMPTY_SQUARE_KEEPS_MODE", commit: "1545f53ae98a85aee02dd882e231cfef0105413c", date: "2026-12-12" },
    // "squig rage" n351-n420 (master 12-02 .. 12-13; ships only at the head 25e2eec3e): the traits
    // Squig Rage / Squig Restraint, the SQUIG_RAGE activation (StepSquigRage, StepEndSquigRage),
    // DeclaredActionChange and the GameMechanic hooks. End-state commit 9946dfdfd (n420).
    Switch { name: "SQUIG_RAGE", commit: "9946dfdfd6f026468778d786fe52ecdd7f70e7c2", date: "2026-12-13" },
    // ── end §U1.5 groups 1-5 / groups 6-12 / groups wisdom-prayers-grit (rows of all blocks
    //    interleave by master date) ──
];

/// The index of the switch called `name` (compile-time; an unknown name fails the build).
pub const fn index_of(name: &str) -> usize {
    let mut i = 0;
    while i < SWITCHES.len() {
        let a = SWITCHES[i].name.as_bytes();
        let b = name.as_bytes();
        if a.len() == b.len() {
            let mut j = 0;
            while j < a.len() && a[j] == b[j] {
                j += 1;
            }
            if j == a.len() {
                return i;
            }
        }
        i += 1;
    }
    panic!("unknown server revision switch")
}

/// Indices into [`SWITCHES`], for `game.server_revision.is_on(sw::X)`.
pub mod sw {
    use super::index_of;
    // ── §U1.5 groups 6-12 ──
    // bomb
    /// bb2025 Bomb sequence: RECHECK_EXPLODE_SKILL after the bounce; StepInitBomb publishes SKIP.
    pub const BOMB_RECHECK_EXPLODE_SKILL: usize = index_of("BOMB_RECHECK_EXPLODE_SKILL");
    /// Bomb injury types: a placedProneCausesInjuryRoll defender skips the armour roll.
    pub const BOMB_BALL_AND_CHAIN_NO_ARMOUR_ROLL: usize = index_of("BOMB_BALL_AND_CHAIN_NO_ARMOUR_ROLL");
    /// UtilServerInjury: sendToBoxTurn of the original bombardier's team in a bomb turn.
    pub const BOMB_SEND_TO_BOX_TURN_OF_BOMBARDIER: usize = index_of("BOMB_SEND_TO_BOX_TURN_OF_BOMBARDIER");
    /// StepEndBomb (bb2020, bb2025): the original bomber's base restored on hand-back.
    pub const BOMB_END_RESTORES_BOMBER_BASE: usize = index_of("BOMB_END_RESTORES_BOMBER_BASE");
    /// bb2025 bomb turnover raised by DropPlayerFromBombCommand; SpecialEffect's Steady Footing
    /// gets REVERT_END_TURN = false.
    pub const BOMB_TURNOVER_WHEN_DOWN: usize = index_of("BOMB_TURNOVER_WHEN_DOWN");
    // dwarfen grit
    /// The skill Dwarfen Grit (bb2025) and its defender-side DwarfenGritModification.
    pub const DWARFEN_GRIT: usize = index_of("DWARFEN_GRIT");
    // ── end §U1.5 groups 6-12 ──
    // ── §U1.5 groups 1-5 ──
    /// I'll Carry You (bb2025): the skill, StepIllCarryYou / StepPlaceCarriedPlayer, the carried
    /// player on the game state, the EndPlayerAction head (PLACE_CARRIED_PLAYER, APOTHECARY
    /// CROWD_PUSH, CATCH_SCATTER_THROW_IN), IS_CARRIED_PLAYER on the scatter-player steps and the
    /// acting player's initial adjacent partners.
    pub const ILL_CARRY_YOU: usize = index_of("ILL_CARRY_YOU");
    /// Command validation (group 2): mixed StepInitPassing ignores an out-of-range CLIENT_PASS.
    pub const PASS_RANGE_GUARD: usize = index_of("PASS_RANGE_GUARD");
    /// bb2025 StepInitThrowTeamMate: a duplicate thrown-player command is ignored.
    pub const TTM_DUPLICATE_GUARD: usize = index_of("TTM_DUPLICATE_GUARD");
    /// CLIENT_END_TURN checked against the step's expected turn modes and the command's own.
    pub const END_TURN_COMMAND_VALIDATOR: usize = index_of("END_TURN_COMMAND_VALIDATOR");
    /// bb2025 move paths trimmed at the first later square that needs a roll.
    pub const TRIM_UNSAFE_MOVE_STACK: usize = index_of("TRIM_UNSAFE_MOVE_STACK");
    /// bb2025 optional dodge modifiers (Break Tackle on selection), the reRollModifierChoice
    /// dialog in StepMoveDodge, DivingTackleBehaviour without Break Tackle forcing, and the
    /// minimumRollDodgePreview of the move squares.
    pub const OPTIONAL_DODGE_MODIFIERS: usize = index_of("OPTIONAL_DODGE_MODIFIERS");
    /// bb2025 once-per-turn actions checked when declared or switched.
    pub const TURN_ACTION_LIMIT: usize = index_of("TURN_ACTION_LIMIT");
    /// bb2025 StepInitFeeding takes only an offered victim.
    pub const FEEDING_VICTIM_SERVICE: usize = index_of("FEEDING_VICTIM_SERVICE");
    /// bb2025 apothecary answers only from the injured team's coach.
    pub const APOTHECARY_SENDER: usize = index_of("APOTHECARY_SENDER");
    /// bb2025 StepSwoop takes one offered skill answer from the active coach.
    pub const SWOOP_ANSWER: usize = index_of("SWOOP_ANSWER");
    /// A block naming the acting player as defender is ignored (all editions).
    pub const BLOCK_COMMAND_VALIDATOR: usize = index_of("BLOCK_COMMAND_VALIDATOR");
    /// Squig Rage / Squig Restraint (bb2025): the roll-before-declaring activation and every hook
    /// that serves it (DeclaredActionChange, forced block, GameMechanic, followup, dice decoration).
    pub const SQUIG_RAGE: usize = index_of("SQUIG_RAGE");
    // ── end §U1.5 groups 1-5 ──
    // ── §U1.5 groups wisdom-prayers-grit ──
    /// bb2025 StepDwarfenWisdom in the kick-off sequence; the josefBugman / dwarfenWisdom
    /// inducement types and their replacement at the end of StepBuyInducements.
    pub const DWARFEN_WISDOM: usize = index_of("DWARFEN_WISDOM");
    /// StepDwarfenWisdom.leave reactivates the locked, unchosen players.
    pub const DWARFEN_WISDOM_REACTIVATE: usize = index_of("DWARFEN_WISDOM_REACTIVATE");
    /// bb2025 prayer 8 Blessing of Nuffle (renamed, random selection) + the debug roll 8.
    pub const PRAYER_BLESSING_OF_NUFFLE: usize = index_of("PRAYER_BLESSING_OF_NUFFLE");
    /// bb2025 StepPrayers without the hard-coded roll 8.
    pub const PRAYER_ROLL_NOT_HARD_CODED: usize = index_of("PRAYER_ROLL_NOT_HARD_CODED");
    /// bb2025 StepPrayers: INDUCEMENT_PRAYERS_COST 0 grants no underdog prayers.
    pub const PRAYER_COST_ZERO_SKIPS: usize = index_of("PRAYER_COST_ZERO_SKIPS");
    /// bb2020 StepPrayers: INDUCEMENT_PRAYERS_COST 0 grants no prayers.
    pub const PRAYER_COST_ZERO_SKIPS_BB2020: usize = index_of("PRAYER_COST_ZERO_SKIPS_BB2020");
    /// bb2025 ThrowARock generator without its own APOTHECARY + CATCH_SCATTER_THROW_IN.
    pub const THROW_A_ROCK_SINGLE_INJURY: usize = index_of("THROW_A_ROCK_SINGLE_INJURY");
    // ── end §U1.5 groups wisdom-prayers-grit ──
    /// bb2025 SeriousInjury.BROKEN_SHOULDER on the SI table's 6 (u15h).
    pub const BROKEN_SHOULDER: usize = index_of("BROKEN_SHOULDER");
    // ── §U1.5 acceptance-driven groups (u15f) ──
    /// bb2025 StepMasterChef: unused Leaders marked used, only on-pitch ones registered.
    pub const LEADER_MARKED_USED_ON_PITCH: usize = index_of("LEADER_MARKED_USED_ON_PITCH");
    /// bb2025 RollMechanic.useTeamReRoll: findUsedTeamReRollSource; a saved re-roll keeps Leader.
    pub const TEAM_CAPTAIN_SAVES_LEADER: usize = index_of("TEAM_CAPTAIN_SAVES_LEADER");
    /// bb2025 StepEndFouling clears the defender.
    pub const FOUL_CLEARS_DEFENDER: usize = index_of("FOUL_CLEARS_DEFENDER");
    /// bb2025 StepEndMoving clears the defender.
    pub const END_MOVING_CLEARS_DEFENDER: usize = index_of("END_MOVING_CLEARS_DEFENDER");
    /// bb2025 StepGettingEven: no roll for stars, mercenaries and infamous staff.
    pub const GETTING_EVEN_NOT_FOR_STARS: usize = index_of("GETTING_EVEN_NOT_FOR_STARS");
    /// bb2025 StepApothecaryMultiple: injuries applied with updateStats = true.
    pub const APOTHECARY_MULTIPLE_UPDATES_STATS: usize = index_of("APOTHECARY_MULTIPLE_UPDATES_STATS");
    /// bb2025 StepWeatherMage / StepEndTurn: a Weather Mage's weather is not restored.
    pub const WEATHER_MAGE_STAYS: usize = index_of("WEATHER_MAGE_STAYS");
    /// bb2025 Bone Head / Really Stupid / Animal Savagery: a standing-up failure is also confused.
    pub const STAND_UP_CONFUSION: usize = index_of("STAND_UP_CONFUSION");
    /// bb2025 StepBlockChainsaw / StepFoulChainsaw: the kickback knocks down without an armour break.
    pub const CHAINSAW_KICKBACK_KNOCKS_DOWN: usize = index_of("CHAINSAW_KICKBACK_KNOCKS_DOWN");
    /// bb2025 Block generator / FoulAppearanceBehaviour: Jump Up before Foul Appearance.
    pub const JUMP_UP_BEFORE_FOUL_APPEARANCE: usize = index_of("JUMP_UP_BEFORE_FOUL_APPEARANCE");
    /// bb2025 StepRightStuff: a thrown player out of bounds / falling always ends the turn.
    pub const TTM_OUT_OF_BOUNDS_ENDS_TURN: usize = index_of("TTM_OUT_OF_BOUNDS_ENDS_TURN");
    /// mixed StepPassBlock: the thrower's oldPlayerState survives the pass-block window.
    pub const PASS_BLOCK_KEEPS_OLD_PLAYER_STATE: usize = index_of("PASS_BLOCK_KEEPS_OLD_PLAYER_STATE");
    /// bb2025 StepInitEndGame: a conceding team's players lose their SPP tallies.
    pub const CONCESSION_CLEARS_SPP: usize = index_of("CONCESSION_CLEARS_SPP");
    /// bb2025 EndGame / StepInitEndGame: the conceded-game touchdowns are assigned.
    pub const ASSIGN_TOUCHDOWNS: usize = index_of("ASSIGN_TOUCHDOWNS");
    /// bb2025 StepPlayerLoss: advancements counted by SkillMechanic.countAdvancements.
    pub const PLAYER_LOSS_SKILL_MECHANIC_COUNT: usize = index_of("PLAYER_LOSS_SKILL_MECHANIC_COUNT");
    /// bb2025 StepApothecary / StepApothecaryMultiple: Getting Even only with enableGettingEven.
    pub const ENABLE_GETTING_EVEN_OPTION: usize = index_of("ENABLE_GETTING_EVEN_OPTION");
    /// bb2025 Grab / Sidestep: no Grab during a blitz unless grabCancelsSidestepDuringBlitz.
    pub const GRAB_SIDESTEP_BLITZ_OPTION: usize = index_of("GRAB_SIDESTEP_BLITZ_OPTION");
    /// bb2025 StepEndBlocking: a Projectile Vomit blitz does not move on.
    pub const PV_BLITZ_ENDS_ACTIVATION: usize = index_of("PV_BLITZ_ENDS_ACTIVATION");
    // ── end §U1.5 acceptance-driven groups ──
    // ── §U1.5 re-roll service layer (u15g) ──
    /// bb2025 RollMechanic.useReRoll by ReRollSourceComposer; Leader before a regular team re-roll,
    /// drive bonus re-rolls only explicitly or as the last one left.
    pub const EXPLICIT_TEAM_RE_ROLL_SOURCES: usize = index_of("EXPLICIT_TEAM_RE_ROLL_SOURCES");
    /// bb2025 On The Ball during an opposing Dump-off (TurnMode DUMP_OFF_PASS_BLOCK).
    pub const DUMP_OFF_PASS_BLOCK: usize = index_of("DUMP_OFF_PASS_BLOCK");
    /// bb2025 team re-rolls of the thrower's team in PASS_BLOCK; move squares cleared at its end.
    pub const PASS_BLOCK_TEAM_RE_ROLL: usize = index_of("PASS_BLOCK_TEAM_RE_ROLL");
    /// CLIENT_APOTHECARY_CHOICE names old or new; the injury comes from the shown dialog.
    pub const APOTHECARY_CHOICE_FROM_DIALOG: usize = index_of("APOTHECARY_CHOICE_FROM_DIALOG");
    // ── end §U1.5 re-roll service layer ──
    // ── §U1.5 kick-off, Bullseye and singles (u15i) ──
    /// bb2025 StepSteadyFooting: no roll or dialog for a player already Prone or Stunned.
    pub const STEADY_FOOTING_NOT_ON_GROUND: usize = index_of("STEADY_FOOTING_NOT_ON_GROUND");
    /// bb2025 StepMoveDodge: a pre-Diving-Tackle re-roll that cannot be used keeps the roll.
    pub const DT_RE_ROLL_FAILURE_KEEPS_ROLL: usize = index_of("DT_RE_ROLL_FAILURE_KEEPS_ROLL");
    /// bb2025 StepMoveDodge: the ARM_BAR answer fails the dodge (no second re-roll), and the
    /// BT + DT what-if runs only with a canAddStrengthToDodge skill.
    pub const DODGE_ARM_BAR_AND_BREAK_TACKLE_FIX: usize = index_of("DODGE_ARM_BAR_AND_BREAK_TACKLE_FIX");
    /// bb2025 InjuryMechanic.canRaiseInfectedPlayers: only during a Block / Blitz / Vicious Vines.
    pub const PLAGUE_RIDDEN_BLOCK_ONLY: usize = index_of("PLAGUE_RIDDEN_BLOCK_ONLY");
    /// bb2025 StepCatchScatterThrowIn: one catcher chosen (PlayerChoiceMode CATCH), ball moved.
    pub const DIVING_CATCH_CHOICE: usize = index_of("DIVING_CATCH_CHOICE");
    /// bb2025 StepFollowup: no Taunt dialog for a distracted defender.
    pub const TAUNT_NOT_WHEN_DISTRACTED: usize = index_of("TAUNT_NOT_WHEN_DISTRACTED");
    /// bb2025 ThrowTeamMateBehaviour: the TTM / KTM re-roll dialog names the unused re-roll skill.
    pub const BALLISTA_RE_ROLL_OFFERED: usize = index_of("BALLISTA_RE_ROLL_OFFERED");
    // ── end §U1.5 kick-off, Bullseye and singles ──
    // ── §U1.5 ledger groups (u15j) ──
    /// Bomb injury types: the attacker reaches findInjuryModifiers only if isCausedByOpponent.
    pub const BOMB_INJURY_ATTACKER_BY_CAUSE: usize = index_of("BOMB_INJURY_ATTACKER_BY_CAUSE");
    /// bb2025 StepEndTurn Argue the Call: the coach ban on the natural roll.
    pub const ARGUE_THE_CALL_NATURAL_BAN: usize = index_of("ARGUE_THE_CALL_NATURAL_BAN");
    /// bb2025 ReallyStupidBehaviour: a Distracted adjacent team-mate does not help.
    pub const REALLY_STUPID_DISTRACTED_NO_HELP: usize = index_of("REALLY_STUPID_DISTRACTED_NO_HELP");
    /// bb2025 PassMechanic: a modified 1 is INACCURATE; Hail Mary minimum `1 + ...`.
    pub const PASS_MODIFIED_ONE_INACCURATE: usize = index_of("PASS_MODIFIED_ONE_INACCURATE");
    /// InjuryTypeCrowd (all editions): no attacker reaches findInjuryModifiers.
    pub const CROWD_INJURY_NO_ATTACKER_MODIFIERS: usize = index_of("CROWD_INJURY_NO_ATTACKER_MODIFIERS");
    /// bb2025 StepDropFallingPlayers: a block's own knock-down ignores the defender's Chainsaw.
    pub const BLOCK_FALL_NO_DEFENDER_CHAINSAW: usize = index_of("BLOCK_FALL_NO_DEFENDER_CHAINSAW");
    /// UtilPlayer.findEligibleDivingTacklers: chomped or rooted tacklers are not eligible.
    pub const DIVING_TACKLE_NOT_PINNED: usize = index_of("DIVING_TACKLE_NOT_PINNED");
    /// bb2025 TtmMechanic.canThrow: no ST >= 5 requirement.
    pub const TTM_NO_STRENGTH_REQUIREMENT: usize = index_of("TTM_NO_STRENGTH_REQUIREMENT");
    /// bb2025 Stunty without passesAreInterceptedEasier.
    pub const STUNTY_NO_EASIER_INTERCEPTION: usize = index_of("STUNTY_NO_EASIER_INTERCEPTION");
    /// GameOptionFactory: grabCancelsSidestepDuringBlitz defaults to true.
    pub const GRAB_BLITZ_DEFAULT_ON: usize = index_of("GRAB_BLITZ_DEFAULT_ON");
    /// bb2025 RollMechanic: no Team Captain save roll.
    pub const TEAM_CAPTAIN_NO_RE_ROLL_SAVE: usize = index_of("TEAM_CAPTAIN_NO_RE_ROLL_SAVE");
    /// bb2025 StepWizard: Fireball hits prone and stunned players.
    pub const WIZARD_HITS_DOWN_PLAYERS: usize = index_of("WIZARD_HITS_DOWN_PLAYERS");
    /// bb2025 StepWizard: no Lightning branch.
    pub const WIZARD_NO_LIGHTNING: usize = index_of("WIZARD_NO_LIGHTNING");
    /// bb2025 StepPuntDirection / StepPuntDistance: an in-bounds ball clears outOfBounds.
    pub const PUNT_CLEARS_OUT_OF_BOUNDS: usize = index_of("PUNT_CLEARS_OUT_OF_BOUNDS");
    // ── end §U1.5 ledger groups (u15j) ──
    // ── §U1.5 ledger groups (u15ka: regeneration, Josef Bugman, Bretonnian Pastries) ──
    /// bb2025 StepApothecary / StepApothecaryMultiple: a failed Regeneration re-rolled with any
    /// source (TMT, mascot, TRR), per-player ReRollOptions, REGENERATION passive (no Pro).
    pub const REGENERATION_RE_ROLL_SOURCES: usize = index_of("REGENERATION_RE_ROLL_SOURCES");
    /// bb2025 StepEndTurn: Bugman's XXXXXX adds to KO recovery (no re-roll of ones); the
    /// KnockoutRecovery report carries `bugmansXXXXXXModifier`.
    pub const BUGMANS_KO_RECOVERY_MODIFIER: usize = index_of("BUGMANS_KO_RECOVERY_MODIFIER");
    /// bb2025 Bretonnian Pastries: inducement type, knockout-reserve offer in the apothecary
    /// dialog(s), the d6 2+ roll, the local-game MAX default 5.
    pub const BRETONNIAN_PASTRIES: usize = index_of("BRETONNIAN_PASTRIES");
    /// InjuryTypeBallAndChain fixed 5+5 injury roll; bb2025 pitch invasion apothecary steps with
    /// the team's ApothecaryMode; bb2025 StepApothecary DO_REQUEST without apothecaries declines.
    pub const BALL_AND_CHAIN_PITCH_INVASION: usize = index_of("BALL_AND_CHAIN_PITCH_INVASION");
    /// GameOptionId TIMEOUT_ALLOWED known (model JSON keeps a `timeoutAllowed` option).
    pub const TIMEOUT_ALLOWED_OPTION: usize = index_of("TIMEOUT_ALLOWED_OPTION");
    /// GameOptionId INDUCEMENTS_ALLOW_UNDERDOG_SPENDING known.
    pub const UNDERDOG_SPENDING_OPTION: usize = index_of("UNDERDOG_SPENDING_OPTION");
    // ── end §U1.5 ledger groups (u15ka) ──
    // ── §U1.5 group C (u15kc) ──
    /// StepTouchback: an empty touchback square keeps the ball; turn mode REGULAR.
    pub const TOUCHBACK_NO_PLAYER_NO_BOUNCE: usize = index_of("TOUCHBACK_NO_PLAYER_NO_BOUNCE");
    /// bb2025 StepTouchback: turn mode KICKOFF again (bb2016 / bb2020 stay REGULAR).
    pub const TOUCHBACK_KICKOFF_BB2025: usize = index_of("TOUCHBACK_KICKOFF_BB2025");
    /// bb2025 StepStallingPlayer: "did not stall after all" only for a stalling player.
    pub const STALLING_REPORT_ONLY_WHEN_STALLING: usize = index_of("STALLING_REPORT_ONLY_WHEN_STALLING");
    /// Keyword SPITE and ZOAT known by name.
    pub const KEYWORDS_SPITE_AND_ZOAT: usize = index_of("KEYWORDS_SPITE_AND_ZOAT");
    /// InjuryTypeStab(ForSpp): setInjury on the given (alternate) context.
    pub const STAB_INJURY_IN_GIVEN_CONTEXT: usize = index_of("STAB_INJURY_IN_GIVEN_CONTEXT");
    /// bb2025 self-inflicted chainsaw / Breathe Fire / vomit injuries name the acting player.
    pub const SELF_INJURY_HAS_ATTACKER: usize = index_of("SELF_INJURY_HAS_ATTACKER");
    /// bb2025: an acting-team player into the crowd or a trap door is a turnover without the ball.
    pub const CROWD_TURNOVER_BB2025: usize = index_of("CROWD_TURNOVER_BB2025");
    /// bb2020 StepTrapDoor: an acting-team player falling through is a turnover without the ball.
    pub const TRAP_DOOR_TURNOVER_WITHOUT_BALL_BB2020: usize = index_of("TRAP_DOOR_TURNOVER_WITHOUT_BALL_BB2020");
    /// bb2025 bounceBall out of the field: BALL_OUT_OF_BOUNDS; StepEndPunt ends the turn.
    pub const PUNT_OUT_OF_BOUNDS_TURNOVER: usize = index_of("PUNT_OUT_OF_BOUNDS_TURNOVER");
    /// bb2025 Tentacles hold: SKIP true (no pick-up).
    pub const TENTACLES_HOLD_SKIPS_PICK_UP: usize = index_of("TENTACLES_HOLD_SKIPS_PICK_UP");
    /// bb2025 Tentacles hold: END_PLAYER_ACTION true.
    pub const TENTACLES_HOLD_ENDS_ACTION: usize = index_of("TENTACLES_HOLD_ENDS_ACTION");
    /// bb2025 Dodgy Snack: updatePlayerMarkings on apply / removal.
    pub const DODGY_SNACK_MARKINGS: usize = index_of("DODGY_SNACK_MARKINGS");
    /// bb2025 Dodgy Snack kickoff: updatePlayerStateDependentProperties + markings, always.
    pub const DODGY_SNACK_UPDATES_STATE_PROPERTIES: usize = index_of("DODGY_SNACK_UPDATES_STATE_PROPERTIES");
    /// bb2025 Lone Fouler: offered on a broken double / stalling roll too.
    pub const LONE_FOULER_DOUBLE_OR_STALLING: usize = index_of("LONE_FOULER_DOUBLE_OR_STALLING");
    /// bb2025 StepChomp: a stood-up player chomps during a blitz.
    pub const CHOMP_AFTER_STAND_UP_IN_BLITZ: usize = index_of("CHOMP_AFTER_STAND_UP_IN_BLITZ");
    /// bb2025 PassMechanic: a stood-up blocker marks the dump-off thrower.
    pub const DUMP_OFF_COUNTS_STOOD_UP_BLOCKER: usize = index_of("DUMP_OFF_COUNTS_STOOD_UP_BLOCKER");
    /// bb2025 StepDropFallingPlayers: a stripped ball leaves no Safe Pair of Hands.
    pub const STRIP_BALL_NO_SAFE_PAIR_OF_HANDS: usize = index_of("STRIP_BALL_NO_SAFE_PAIR_OF_HANDS");
    /// bb2025 StateMechanic.reportInjury: a declined modification reports once (pre-regeneration).
    pub const DECLINED_MODIFICATION_REPORTED_ONCE: usize = index_of("DECLINED_MODIFICATION_REPORTED_ONCE");
    /// bb2025 StepHandleDropPlayerContext: attacker-side dialog to fAttackerId.
    pub const INJURY_DIALOG_TO_ATTACKER: usize = index_of("INJURY_DIALOG_TO_ATTACKER");
    /// bb2025 StepKickoffReturn: line of scrimmage players may return.
    pub const KICKOFF_RETURN_FROM_LOS: usize = index_of("KICKOFF_RETURN_FROM_LOS");
    /// bb2025 StepInitMoving: a target without a server move square ends the move.
    pub const MOVE_NEEDS_SERVER_MOVE_SQUARE: usize = index_of("MOVE_NEEDS_SERVER_MOVE_SQUARE");
    /// bb2025: TurnData.cheeringFansBlockAssist mirrors the Cheering Fans assist.
    pub const CHEERING_FANS_IN_TURN_DATA: usize = index_of("CHEERING_FANS_IN_TURN_DATA");
    /// d066a210b: TurnData.blitzingPlayerId in the TurnData JSON.
    pub const BLITZING_PLAYER_IN_TURN_DATA: usize = index_of("BLITZING_PLAYER_IN_TURN_DATA");
    /// n302: custom keywords (Keyword.forName at 1121).
    pub const CUSTOM_KEYWORDS: usize = index_of("CUSTOM_KEYWORDS");
    /// n395: Steady Footing during the player's own activation only.
    pub const STEADY_FOOTING_OWN_ACTIVATION: usize = index_of("STEADY_FOOTING_OWN_ACTIVATION");
    /// n398/n400/n401/n404: Bullseye reduces superb-throw scatters to two and re-rolls one scatter.
    pub const BULLSEYE_SCATTER_CHOICE: usize = index_of("BULLSEYE_SCATTER_CHOICE");
    /// n406/n413: Trickster / Furious Outburst release all chomps of the player.
    pub const TRICKSTER_RELEASES_CHOMPS: usize = index_of("TRICKSTER_RELEASES_CHOMPS");
    /// n393/n410: bb2025 Trickster against Hypnotic Gaze, Black Ink, the Zoat gaze and Look Into My Eyes.
    pub const TRICKSTER_GAZE: usize = index_of("TRICKSTER_GAZE");
    /// n326/n327/n337/n338: Dodge on Stumble follows the coach's setting; B&C re-roll needs a setting.
    pub const DODGE_BLOCK_SETTING: usize = index_of("DODGE_BLOCK_SETTING");
    // ── end §U1.5 group C (u15kc) ──
    // ── §U1.5 ledger group B (u15kb) ──
    /// bb2025 StepMoveDodge: no ReportModifiedDodgeResultSuccessful with a null skill.
    pub const DODGE_NO_NULL_SKILL_REPORT: usize = index_of("DODGE_NO_NULL_SKILL_REPORT");
    /// UtilServerReRoll / ReRollService: a null re-roll skill is resolved from the player.
    pub const RE_ROLL_SKILL_ALWAYS_RESOLVED: usize = index_of("RE_ROLL_SKILL_ALWAYS_RESOLVED");
    /// ActingPlayer.hasActedIgnoringNegativeTraits: forgoing counts on its own.
    pub const FORGONE_COUNTS_AS_ACTED: usize = index_of("FORGONE_COUNTS_AS_ACTED");
    /// bb2025 StepCatchScatterThrowIn: CATCH_MISSED_PASS is caught in its own mode.
    pub const CATCH_MISSED_PASS_KEEPS_MODE: usize = index_of("CATCH_MISSED_PASS_KEEPS_MODE");
    /// bb2025 StepCatchScatterThrowIn: CATCH_ACCURATE_PASS_EMPTY_SQUARE is caught in its own mode.
    pub const CATCH_ACCURATE_EMPTY_SQUARE_KEEPS_MODE: usize = index_of("CATCH_ACCURATE_EMPTY_SQUARE_KEEPS_MODE");
    /// bb2025 StepPickUp: the Secure the Ball re-roll prompt ignores Sure Hands.
    pub const SECURE_THE_BALL_IGNORES_SURE_HANDS: usize = index_of("SECURE_THE_BALL_IGNORES_SURE_HANDS");
    /// bb2025 StepResolvePass: an inaccurate bomb lands as CATCH_MISSED_BOMB.
    pub const CATCH_MISSED_BOMB: usize = index_of("CATCH_MISSED_BOMB");
    // ── end §U1.5 ledger group B (u15kb) ──
}

#[cfg(test)]
mod u15j_tests {
    use super::*;

    /// Each u15j switch is off before its oracle point and on from it: n27 ships in 0909, n346 and
    /// n347 in 1121, n394 only at the head.
    #[test]
    fn u15j_switches_by_oracle_point() {
        let at = |p: &str| ServerRevision::at(p).unwrap();
        for (s, first) in [(sw::TTM_NO_STRENGTH_REQUIREMENT, "0909"), (sw::STUNTY_NO_EASIER_INTERCEPTION, "0909"),
                           (sw::BOMB_INJURY_ATTACKER_BY_CAUSE, "0909"),
                           (sw::WIZARD_HITS_DOWN_PLAYERS, "0909"), (sw::WIZARD_NO_LIGHTNING, "0909"),
                           (sw::PUNT_CLEARS_OUT_OF_BOUNDS, "0909"),
                           (sw::CROWD_INJURY_NO_ATTACKER_MODIFIERS, "0909"), (sw::BLOCK_FALL_NO_DEFENDER_CHAINSAW, "0909"),
                           (sw::ARGUE_THE_CALL_NATURAL_BAN, "1121"),
                           (sw::REALLY_STUPID_DISTRACTED_NO_HELP, "1121"), (sw::PASS_MODIFIED_ONE_INACCURATE, "u14head"),
                           (sw::DIVING_TACKLE_NOT_PINNED, "u14head"), (sw::GRAB_BLITZ_DEFAULT_ON, "u14head"),
                           (sw::TEAM_CAPTAIN_NO_RE_ROLL_SAVE, "u14head"),
                           // u15ka
                           (sw::REGENERATION_RE_ROLL_SOURCES, "0909"), (sw::BUGMANS_KO_RECOVERY_MODIFIER, "0909"),
                           // u15kc (group C)
                           (sw::TOUCHBACK_NO_PLAYER_NO_BOUNCE, "0909"), (sw::TOUCHBACK_KICKOFF_BB2025, "0909"),
                           (sw::STALLING_REPORT_ONLY_WHEN_STALLING, "0909"), (sw::KEYWORDS_SPITE_AND_ZOAT, "0909"),
                           (sw::STAB_INJURY_IN_GIVEN_CONTEXT, "0909"), (sw::SELF_INJURY_HAS_ATTACKER, "0909"),
                           (sw::CROWD_TURNOVER_BB2025, "0909"), (sw::TRAP_DOOR_TURNOVER_WITHOUT_BALL_BB2020, "0909"),
                           (sw::PUNT_OUT_OF_BOUNDS_TURNOVER, "0909"), (sw::TENTACLES_HOLD_SKIPS_PICK_UP, "0909"),
                           (sw::TENTACLES_HOLD_ENDS_ACTION, "0909"),
                           (sw::DODGY_SNACK_MARKINGS, "0909"), (sw::DODGY_SNACK_UPDATES_STATE_PROPERTIES, "1121"),
                           (sw::LONE_FOULER_DOUBLE_OR_STALLING, "1121"), (sw::CHOMP_AFTER_STAND_UP_IN_BLITZ, "u14head"),
                           (sw::DUMP_OFF_COUNTS_STOOD_UP_BLOCKER, "1121"), (sw::STRIP_BALL_NO_SAFE_PAIR_OF_HANDS, "1121"),
                           (sw::DECLINED_MODIFICATION_REPORTED_ONCE, "u14head"), (sw::INJURY_DIALOG_TO_ATTACKER, "0909"),
                           (sw::KICKOFF_RETURN_FROM_LOS, "0909"), (sw::MOVE_NEEDS_SERVER_MOVE_SQUARE, "1121"),
                           (sw::DODGE_BLOCK_SETTING, "1121"),
                           (sw::TRICKSTER_RELEASES_CHOMPS, "u14head"),
                           (sw::TRICKSTER_GAZE, "u14head"),
                           (sw::BULLSEYE_SCATTER_CHOICE, "u14head"),
                           (sw::STEADY_FOOTING_OWN_ACTIVATION, "u14head"),
                           (sw::CUSTOM_KEYWORDS, "1121"),
                           (sw::CHEERING_FANS_IN_TURN_DATA, "0909"),
                           (sw::BLITZING_PLAYER_IN_TURN_DATA, "0909"),
                           // u15kb (group B)
                           (sw::DODGE_NO_NULL_SKILL_REPORT, "0909"), (sw::RE_ROLL_SKILL_ALWAYS_RESOLVED, "0909"),
                           (sw::FORGONE_COUNTS_AS_ACTED, "u14head"),
                           (sw::DUMP_OFF_PASS_BLOCK, "1121"), (sw::PASS_BLOCK_TEAM_RE_ROLL, "1121"),
                           (sw::CATCH_MISSED_PASS_KEEPS_MODE, "u14head"), (sw::CATCH_MISSED_BOMB, "u14head"),
                           (sw::CATCH_ACCURATE_EMPTY_SQUARE_KEEPS_MODE, "u14head"),
                           (sw::SECURE_THE_BALL_IGNORES_SURE_HANDS, "u14head"),
                           // u15ka-3b
                           (sw::BRETONNIAN_PASTRIES, "u14head"),
                           // u15ka-4
                           (sw::BALL_AND_CHAIN_PITCH_INVASION, "0909"),
                           // option ids
                           (sw::TIMEOUT_ALLOWED_OPTION, "0909"), (sw::UNDERDOG_SPENDING_OPTION, "0909")] {
            assert!(!ServerRevision::base().is_on(s), "{}", SWITCHES[s].name);
            let points = ["0909", "1121", "u14head"];
            let from = points.iter().position(|p| *p == first).unwrap();
            for (i, p) in points.iter().enumerate() {
                assert_eq!(at(p).is_on(s), i >= from, "{} at {p}", SWITCHES[s].name);
            }
        }
    }
}

thread_local! {
    static LOADING: std::cell::Cell<Option<ServerRevision>> = const { std::cell::Cell::new(None) };
}

/// The revision model data is LOADED at: which classes exist in the Java jar that wrote it. A
/// skill introduced upstream after 3.2.0 is unknown to the 3.2.0 jar (`SkillFactory.forName` ->
/// null) and known from its switch on, so `SkillFactory::for_name_in` asks this. Unset: the 3.2.0
/// base, the jar every corpus and suite before §U1.5 was recorded on. A loader that knows its
/// revision (a tape's `meta.json`) sets it for the load with [`LoadingRevision::set`].
pub fn loading_revision() -> ServerRevision {
    resolve_loading(LOADING.with(|c| c.get()), process_revision())
}

/// The thread's [`LoadingRevision`], else the process's ([`set_process_revision`]), else the base.
fn resolve_loading(thread: Option<ServerRevision>, process: Option<ServerRevision>) -> ServerRevision {
    thread.or(process).unwrap_or_else(ServerRevision::base)
}

/// §U1.7: the revision of a whole process, for a binary that plays as one Java server only (the
/// Rust ffb-server with `FFB_SERVER_REVISION`): every thread without a [`LoadingRevision`] reads
/// and writes model JSON as of it. Without it the server's own threads wrote a head game as
/// 3.2.0 JSON (no `turnDataX.cheeringFansBlockAssist`) while its self-check, inside a
/// `LoadingRevision`, read it as the head: the model sync fell back to the whole game.
static PROCESS_REVISION: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(u32::MAX);

/// Sets the process-wide revision of [`loading_revision`] (once, at a binary's start).
pub fn set_process_revision(revision: ServerRevision) {
    PROCESS_REVISION.store(revision.switches_on as u32, std::sync::atomic::Ordering::Relaxed);
}

fn process_revision() -> Option<ServerRevision> {
    match PROCESS_REVISION.load(std::sync::atomic::Ordering::Relaxed) {
        u32::MAX => None,
        n => Some(ServerRevision { switches_on: n as u16 }),
    }
}

/// Scope guard for [`loading_revision`]; the previous value comes back on drop.
pub struct LoadingRevision(Option<ServerRevision>);

impl LoadingRevision {
    pub fn set(revision: ServerRevision) -> Self {
        LoadingRevision(LOADING.with(|c| c.replace(Some(revision))))
    }
}

impl Drop for LoadingRevision {
    fn drop(&mut self) {
        let prev = self.0;
        LOADING.with(|c| c.set(prev));
    }
}

/// The upstream server a game behaves as: the number of [`SWITCHES`] that are on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct ServerRevision {
    switches_on: u16,
}

impl Default for ServerRevision {
    /// The newest merged upstream, as the Rust server runs it.
    fn default() -> Self { Self::newest() }
}

impl ServerRevision {
    /// Every switch on: the newest upstream ported.
    pub fn newest() -> Self { Self { switches_on: SWITCHES.len() as u16 } }

    /// No switch on: the base, 3.2.0 (the cert24 oracle).
    pub fn base() -> Self { Self { switches_on: 0 } }

    /// The revision for a tag: `head` / `newest`, `base` / `3.2.0` / the base commit, a switch's
    /// commit (7 or more hex digits; that switch and every older one on), or a date `YYYY-MM-DD`
    /// (every switch committed on or before it). A date before the base, or an unknown tag, is an
    /// error: there is no backward switch yet, and a silent fallback would mismeasure.
    pub fn at(tag: &str) -> Result<Self, String> {
        let t = tag.trim();
        match t {
            "head" | "newest" => return Ok(Self::newest()),
            "base" | BASE_VERSION => return Ok(Self::base()),
            _ => {}
        }
        if is_date(t) {
            if t < BASE_DATE {
                return Err(format!("server revision {t}: before the base {BASE_VERSION} ({BASE_DATE}); no backward switch exists"));
            }
            return Ok(Self::on_master_by(t));
        }
        if let Some(o) = ORACLE_POINTS.iter().find(|o| o.name == t) {
            return Ok(Self::on_master_by(o.date));
        }
        if t.len() >= 7 && t.chars().all(|c| c.is_ascii_hexdigit()) {
            if BASE_COMMIT.starts_with(t) {
                return Ok(Self::base());
            }
            // An oracle point's commit (a tape's `meta.json` "revision" is its short hash).
            if let Some(o) = ORACLE_POINTS.iter().find(|o| o.commit.starts_with(t)) {
                return Ok(Self::on_master_by(o.date));
            }
            if let Some(i) = SWITCHES.iter().position(|s| s.commit.starts_with(t)) {
                return Ok(Self { switches_on: i as u16 + 1 });
            }
        }
        Err(format!("unknown server revision {t:?} (head, base, {BASE_VERSION}, an oracle point 0909/1121/u14head or its commit, a switch's commit, or YYYY-MM-DD)"))
    }

    /// Every switch that reached master on or before `date` (`YYYY-MM-DD`).
    fn on_master_by(date: &str) -> Self {
        Self { switches_on: SWITCHES.iter().take_while(|s| s.date <= date).count() as u16 }
    }

    /// Whether switch `index` (a position in [`SWITCHES`]) is on.
    pub fn is_on(self, index: usize) -> bool { index < self.switches_on as usize }

    /// How many switches are on.
    pub fn switches_on(self) -> usize { self.switches_on as usize }

    /// §U1.7: the Java `FantasyFootballConstants.VERSION` of this revision, which the server sends
    /// as `serverVersion` / `clientVersion` (ServerCommandHandlerRequestVersion :35-36): the
    /// version of the newest oracle point whose switches are all on, else the base's 3.2.0. A
    /// head Swing client (3.6.1) refuses a 3.2.0 server (LoginLogicModule.checkVersion :174-176).
    pub fn version(self) -> &'static str {
        ORACLE_POINTS.iter().rev()
            .find(|o| Self::on_master_by(o.date).switches_on <= self.switches_on)
            .map_or(BASE_VERSION, |o| o.version)
    }

    /// A tag that [`ServerRevision::at`] turns back into this revision.
    pub fn tag(self) -> String {
        match self.switches_on as usize {
            0 => BASE_VERSION.to_string(),
            n => SWITCHES[n - 1].commit[..12].to_string(),
        }
    }
}

fn is_date(t: &str) -> bool {
    let b = t.as_bytes();
    b.len() == 10 && b[4] == b'-' && b[7] == b'-'
        && b.iter().enumerate().all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_is_the_newest_and_with_no_switch_that_is_the_base() {
        assert_eq!(ServerRevision::default(), ServerRevision::newest());
        assert_eq!(ServerRevision::newest().switches_on(), SWITCHES.len());
        assert_eq!(ServerRevision::base().switches_on(), 0);
    }

    #[test]
    fn tags_resolve() {
        assert_eq!(ServerRevision::at("3.2.0"), Ok(ServerRevision::base()));
        assert_eq!(ServerRevision::at("base"), Ok(ServerRevision::base()));
        assert_eq!(ServerRevision::at("1888d612"), Ok(ServerRevision::base()));
        assert_eq!(ServerRevision::at(BASE_COMMIT), Ok(ServerRevision::base()));
        assert_eq!(ServerRevision::at("head"), Ok(ServerRevision::newest()));
        assert_eq!(ServerRevision::at(BASE_DATE), Ok(ServerRevision { switches_on: SWITCHES.iter().take_while(|s| s.date <= BASE_DATE).count() as u16 }));
        assert_eq!(ServerRevision::at("2026-12-13"), Ok(ServerRevision::newest()));
    }

    #[test]
    fn oracle_points_resolve_by_name_and_commit_to_their_master_date() {
        for o in ORACLE_POINTS {
            let by_date = ServerRevision::at(o.date).unwrap();
            assert_eq!(ServerRevision::at(o.name), Ok(by_date), "{o:?}");
            assert_eq!(ServerRevision::at(&o.commit[..9]), Ok(by_date), "{o:?}");
            assert_eq!(ServerRevision::at(o.commit), Ok(by_date), "{o:?}");
            assert!(o.commit.len() == 40 && is_date(o.date) && o.date > BASE_DATE);
        }
        // the U1.4 tapes name their jar's short hash in meta.json
        assert!(ServerRevision::at("e078d7989").is_ok());
        assert!(ServerRevision::at("b53c68235").is_ok());
        assert!(ServerRevision::at("25e2eec3e").is_ok());
        for w in ORACLE_POINTS.windows(2) {
            assert!(w[0].date < w[1].date);
        }
    }

    #[test]
    fn a_date_before_the_base_or_an_unknown_tag_is_refused() {
        assert!(ServerRevision::at("2025-11-01").is_err());
        assert!(ServerRevision::at("3.1.9").is_err());
        assert!(ServerRevision::at("deadbeef").is_err());
        assert!(ServerRevision::at("").is_err());
    }

    #[test]
    fn the_tag_round_trips() {
        for n in 0..=SWITCHES.len() {
            let r = ServerRevision { switches_on: n as u16 };
            assert_eq!(ServerRevision::at(&r.tag()), Ok(r));
        }
    }

    #[test]
    fn switches_are_in_time_order_with_full_hashes() {
        for w in SWITCHES.windows(2) {
            assert!(w[0].date <= w[1].date, "{} after {}", w[0].name, w[1].name);
        }
        for s in SWITCHES {
            assert!(is_date(s.date) && s.date >= BASE_DATE && s.commit.len() == 40, "{s:?}");
        }
    }

    /// §U1.5 groups wisdom-prayers-grit, per oracle point: 0909 has Dwarfen Wisdom and the
    /// Blessing of Nuffle without the hard-coded roll, not the 10-25 / 11-14 rows; 1121 has all.
    #[test]
    fn wisdom_and_prayer_switches_by_oracle_point() {
        let at = |t| ServerRevision::at(t).unwrap();
        for s in [sw::DWARFEN_WISDOM, sw::PRAYER_BLESSING_OF_NUFFLE, sw::PRAYER_ROLL_NOT_HARD_CODED] {
            assert!(!ServerRevision::base().is_on(s) && at("0909").is_on(s) && at("1121").is_on(s));
        }
        for s in [sw::DWARFEN_WISDOM_REACTIVATE, sw::PRAYER_COST_ZERO_SKIPS, sw::PRAYER_COST_ZERO_SKIPS_BB2020,
                  sw::THROW_A_ROCK_SINGLE_INJURY] {
            assert!(!at("0909").is_on(s) && at("1121").is_on(s));
        }
        // 44a4a49ff alone: the debug roll 8 is live.
        let window = at("44a4a49ff");
        assert!(window.is_on(sw::PRAYER_BLESSING_OF_NUFFLE) && !window.is_on(sw::PRAYER_ROLL_NOT_HARD_CODED));
    }

    #[test]
    fn acceptance_driven_switches_by_oracle_point() {
        let at = |t| ServerRevision::at(t).unwrap();
        for s in [sw::APOTHECARY_MULTIPLE_UPDATES_STATS, sw::FOUL_CLEARS_DEFENDER, sw::PV_BLITZ_ENDS_ACTIVATION,
                  sw::TEAM_CAPTAIN_SAVES_LEADER, sw::LEADER_MARKED_USED_ON_PITCH, sw::GETTING_EVEN_NOT_FOR_STARS,
                  sw::END_MOVING_CLEARS_DEFENDER, sw::GRAB_SIDESTEP_BLITZ_OPTION, sw::ENABLE_GETTING_EVEN_OPTION,
                  sw::WEATHER_MAGE_STAYS, sw::STAND_UP_CONFUSION,
                  sw::CHAINSAW_KICKBACK_KNOCKS_DOWN, sw::JUMP_UP_BEFORE_FOUL_APPEARANCE,
                  sw::TTM_OUT_OF_BOUNDS_ENDS_TURN, sw::PASS_BLOCK_KEEPS_OLD_PLAYER_STATE,
                  sw::CONCESSION_CLEARS_SPP, sw::ASSIGN_TOUCHDOWNS, sw::PLAYER_LOSS_SKILL_MECHANIC_COUNT] {
            assert!(!ServerRevision::base().is_on(s) && at("0909").is_on(s) && at("1121").is_on(s));
        }
    }

    /// §U1.5 re-roll service layer: the 11-04 re-roll dialog rework is in 1121, not in 0909.
    #[test]
    fn re_roll_service_switches_by_oracle_point() {
        let at = |t| ServerRevision::at(t).unwrap();
        for s in [sw::EXPLICIT_TEAM_RE_ROLL_SOURCES, sw::APOTHECARY_CHOICE_FROM_DIALOG] {
            assert!(!ServerRevision::base().is_on(s) && !at("0909").is_on(s) && at("1121").is_on(s));
        }
    }

    /// §U1.5 dodge rework (u15h): PR #323 (master 10-23) is in 1121, not in 0909.
    #[test]
    fn dodge_rework_switch_by_oracle_point() {
        let at = |t| ServerRevision::at(t).unwrap();
        let s = sw::OPTIONAL_DODGE_MODIFIERS;
        assert!(!ServerRevision::base().is_on(s) && !at("0909").is_on(s) && at("1121").is_on(s));
        let s = sw::BROKEN_SHOULDER;
        assert!(!ServerRevision::base().is_on(s) && !at("0909").is_on(s) && at("1121").is_on(s));
    }

    /// §U1.7: the pom `<version>` per oracle point (3.2.0 base 1888d612, 3.4.0 at b53c68235 and
    /// e078d7989, 3.6.1 at 25e2eec3e); a revision between two points keeps the older one.
    #[test]
    fn the_version_is_the_newest_oracle_point_reached() {
        let at = |t| ServerRevision::at(t).unwrap();
        assert_eq!(ServerRevision::base().version(), "3.2.0");
        assert_eq!(at("0909").version(), "3.4.0");
        assert_eq!(at("1121").version(), "3.4.0");
        assert_eq!(at("u14head").version(), "3.6.1");
        assert_eq!(ServerRevision::newest().version(), "3.6.1");
        // one switch past the base, before 0909: still the base
        assert_eq!(ServerRevision { switches_on: 1 }.version(), "3.2.0");
        assert_eq!(BASE_VERSION, crate::types::constants::VERSION);
    }

    /// §U1.7: a thread's LoadingRevision wins, then the process's, then the 3.2.0 base.
    #[test]
    fn the_loading_revision_falls_back_to_the_process_then_the_base() {
        let head = ServerRevision::at("u14head").unwrap();
        let o909 = ServerRevision::at("0909").unwrap();
        assert_eq!(resolve_loading(None, None), ServerRevision::base());
        assert_eq!(resolve_loading(None, Some(head)), head);
        assert_eq!(resolve_loading(Some(o909), Some(head)), o909);
    }

    #[test]
    fn a_missing_field_reads_as_the_newest() {
        let r: ServerRevision = serde_json::from_str("{}").unwrap();
        assert_eq!(r, ServerRevision::newest());
    }
}
