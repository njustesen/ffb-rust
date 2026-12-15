package com.fumbbl.ffb.ai.simulation;

import com.eclipsesource.json.JsonArray;
import com.eclipsesource.json.JsonObject;
import com.eclipsesource.json.JsonValue;
import com.fumbbl.ffb.FieldCoordinate;
import com.fumbbl.ffb.GameStatus;
import com.fumbbl.ffb.PlayerAction;
import com.fumbbl.ffb.PlayerState;
import com.fumbbl.ffb.TurnMode;
import com.fumbbl.ffb.dialog.DialogCoinChoiceParameter;
import com.fumbbl.ffb.dialog.DialogReceiveChoiceParameter;
import com.fumbbl.ffb.model.Game;
import com.fumbbl.ffb.model.Player;
import com.fumbbl.ffb.model.Team;
import com.fumbbl.ffb.model.change.ModelChange;
import com.fumbbl.ffb.model.change.ModelChangeId;
import com.fumbbl.ffb.net.commands.ClientCommand;
import com.fumbbl.ffb.net.commands.ClientCommandCoinChoice;
import com.fumbbl.ffb.net.commands.ClientCommandEndTurn;
import com.fumbbl.ffb.net.commands.ClientCommandKickoff;
import com.fumbbl.ffb.net.commands.ClientCommandReceiveChoice;
import com.fumbbl.ffb.net.commands.ClientCommandSetupPlayer;
import com.fumbbl.ffb.net.commands.ServerCommandModelSync;
import com.fumbbl.ffb.server.GameState;
import com.fumbbl.ffb.server.util.UtilSkillBehaviours;
import com.fumbbl.ffb.server.util.rng.Fortuna;

import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/**
 * FINISH_BACKLOG R6.1c / R6.1d (REPLAY_PARITY_PLAN N2): Java follows a FUMBBL replay from its first
 * kick-off ({@link ReplayFollower}), sync by sync.
 *
 * <p>Java syncs once per step ({@code UtilServerGame.syncGameModel(IStep)}), and so did the FUMBBL
 * server that recorded the replay, so the replay's syncs are compared one by one with the syncs the
 * engine sends (model changes, reports, animation, sound; not the clocks). That makes the dice
 * window one step wide: a die the engine asks for belongs to the sync it is about to send, the
 * replay's next one, and is served from that sync's reports (the {@code *Roll} fields in report
 * order; the coin throw from {@code coinThrowHeads}, {@code DiceRoller.throwCoin} :175-177).
 *
 * <p>Decisions are tried, not inferred: each candidate command for the waiting state (built from
 * the dialog and the replay's next sync) runs on a copy of the GameState (the JSON round trip a
 * tape load uses), and the first one whose syncs equal the replay's is played. A candidate list
 * with no match, or a waiting state with no candidates, ends the followed prefix with a named
 * cause.
 */
final class ReplayFollow {

    /** The replay's syncs from the coin choice on, with their comparison text and dice. */
    final List<ServerCommandModelSync> syncs = new ArrayList<>();
    final List<String> texts = new ArrayList<>();
    /** Per replay sync: the dice its reports show, as (field, value), in report order. */
    final List<List<Object[]>> dice = new ArrayList<>();
    final HeadlessFantasyFootballServer server;
    GameState gameState;
    Attempt real;
    java.io.File outDir;
    /** The partial picks (R6.1g): "n=<tape n> sync=<replay sync> left=<items> <candidate>". */
    final StringBuilder partialLines = new StringBuilder();
    int decisions;
    /** The home team's id: a Cheering Fans report names re-rolling teams by id (dice()). */
    String homeTeamId;
    final Map<String, Integer> chosen = new java.util.TreeMap<>();

    ReplayFollow(HeadlessFantasyFootballServer server) {
        this.server = server;
    }

    void addSync(ServerCommandModelSync sync) {
        addSync(sync, java.util.Collections.emptyList());
    }

    static final String OLD_PLAYER_STATE = "\"actingPlayerSetOldPlayerState\"";

    /**
     * Drift D22: the 2011-era protocol has no actingPlayerSetOldPlayerState (bookkeeping
     * ActingPlayer.setOldPlayerState keeps for the client; 1105882 sync 62, 1204175 sync 38: the
     * only difference at the activation). A replay none of whose syncs carries one is compared
     * without this engine's; any replay that has one keeps the comparison.
     */
    boolean replaySendsOldPlayerState;

    /**
     * {@code noOps}: replay items that set a value the replay's game already had (drift D19,
     * computed by ReplayFollower from the game before the sync): this engine's model sends no
     * change for an equal set (FieldModel.setBallCoordinate :527-529), the 2011-era servers did.
     */
    void addSync(ServerCommandModelSync sync, List<String> noOps) {
        addSync(sync, noOps, java.util.Collections.emptyList());
    }

    /**
     * {@code resends}: items this engine sends that the replay's server did not, because they
     * re-send an unchanged value (drift D20, computed by ReplayFollower from the game before the
     * sync): UtilServerSetup.setupPlayer :149 forces the state of a player set up on the field.
     */
    void addSync(ServerCommandModelSync sync, List<String> noOps, List<String> resends) {
        String text = text(sync);
        if (text == null) {
            markerSyncs++;
            return; // player markers only
        }
        replaySendsOldPlayerState |= text.contains(OLD_PLAYER_STATE);
        List<String> syncItems = items(text);
        for (String noOp : noOps) {
            syncItems.remove(noOp);
        }
        syncItems.addAll(0, resends);
        // D8, the bit itself: the newer server's confusion of a player gone down PRONE, which this
        // engine never sets, is cleared again when he is next activated (StepInitActivation
        // recoverTacklezones); this engine has nothing to clear and sends no change
        // (FieldModel.setPlayerState :323 skips an equal state). 1964366 sync 774: 770 -> 258.
        // A confusion both engines set (a standing player failing) is cleared on both sides.
        // D8 is the 3.2.0 base's only: from b53c68235 on (the 0909, 1121 and head oracle points)
        // the engine confuses the player gone down PRONE itself (bb2025 BoneHeadBehaviour :149,
        // ReallyStupidBehaviour :166, AnimalSavageryBehaviour :173) and clears the bit again, so
        // the replay's change is compared (1963620 file 1264: 770 -> 258 before the Bone Head roll).
        List<Object[]> d8 = confusedBitOnly(sync);
        if (!"3.2.0".equals(ReplayFollower.ORACLE_REVISION)) {
            d8.clear();
        }
        for (Object[] change : d8) {
            syncItems.remove("{\"modelChangeId\":\"fieldModelSetPlayerState\",\"modelChangeKey\":\"" + change[0]
                + "\",\"modelChangeValue\":" + change[1] + "}");
        }
        if (syncItems.isEmpty()) {
            markerSyncs++;
            return;
        }
        syncs.add(sync);
        texts.add(text);
        items.add(syncItems);
        List<Object[]> syncDice = dice(sync, homeTeamId);
        syncDice.addAll(0, multiBlockFirstRolls(sync));
        dice.add(syncDice);
        steadyFootingSaved.add(steadyFootingSaved(sync));
    }

    /** The multiple-block re-roll dialog is open (its first roll already taken). */
    private boolean multiBlockDialogOpen;

    /**
     * bb2025 StepBlockRollMultiple.executeStep :222-235 rolls every target's block dice
     * (rollBlockDice) before any report; the replay shows these first rolls only in the
     * re-roll dialog it opens (reRollBlockForTargetsProperties blockRolls, one per target in
     * roll order; 1965521 file 72). The dialog's first appearance carries them; its repeats
     * after a re-roll carry the re-rolled dice, which the blockRoll report shows.
     */
    private List<Object[]> multiBlockFirstRolls(ServerCommandModelSync sync) {
        List<Object[]> out = new ArrayList<>();
        for (ModelChange change : sync.getModelChanges().getChanges()) {
            if (change.getChangeId() != ModelChangeId.GAME_SET_DIALOG_PARAMETER) {
                continue;
            }
            Object value = change.getValue();
            boolean isMulti = value instanceof com.fumbbl.ffb.dialog.DialogReRollBlockForTargetsPropertiesParameter;
            if (isMulti && !multiBlockDialogOpen) {
                int t = 0;
                // In blockRollId order: the command's target order, which Java rolls and
                // evaluates in (the newer server lists them otherwise; 1965521 file 72-76).
                List<com.fumbbl.ffb.model.BlockRollProperties> rolls = new ArrayList<>(
                    ((com.fumbbl.ffb.dialog.DialogReRollBlockForTargetsPropertiesParameter) value).getBlockRolls());
                rolls.sort(java.util.Comparator.comparingInt(com.fumbbl.ffb.model.BlockRollProperties::getId));
                for (com.fumbbl.ffb.model.BlockRollProperties roll : rolls) {
                    for (int v : roll.getBlockRoll()) {
                        out.add(new Object[]{"blockRoll", v, "multiBlock" + t});
                    }
                    t++;
                }
            }
            multiBlockDialogOpen = isMulti;
        }
        return out;
    }

    /**
     * Per replay sync: whether a Steady Footing roll in it succeeded. StepSteadyFooting receives
     * the knock-down's InjuryResult already rolled (:97) and reports it only from fail() (:264-266),
     * so the armour dice of a saved player are rolled and never shown (1964702).
     */
    final List<Boolean> steadyFootingSaved = new ArrayList<>();

    /** The sync's first report with this reportId, or null. */
    static JsonObject reportOf(ServerCommandModelSync sync, String reportId) {
        JsonValue reports = sync.toJsonValue().get("reportList");
        if (reports == null || !reports.isObject() || reports.asObject().get("reports") == null) {
            return null;
        }
        for (JsonValue r : reports.asObject().get("reports").asArray()) {
            if (r.isObject() && reportId.equals(r.asObject().getString("reportId", ""))) {
                return r.asObject();
            }
        }
        return null;
    }

    static boolean steadyFootingSaved(ServerCommandModelSync sync) {
        JsonValue reports = sync.toJsonValue().get("reportList");
        if (reports == null || !reports.isObject() || reports.asObject().get("reports") == null) {
            return false;
        }
        for (JsonValue r : reports.asObject().get("reports").asArray()) {
            if (r.isObject() && "steadyFootingRoll".equals(r.asObject().getString("reportId", ""))
                && r.asObject().getBoolean("successful", false)) {
                return true;
            }
        }
        return false;
    }

    /** Per replay sync: its model changes, reports, animation and sound, one string each. */
    final List<List<String>> items = new ArrayList<>();

    /**
     * How many replay syncs one command's syncs may span. A fumbled bomb that hits a crowd and
     * ends the turn spans 31 on the newer server, one sync per explosion roll and injury
     * (1964695 follower sync 274-304).
     */
    static final int SEGMENT = 48;

    int markerSyncs;

    /**
     * The tape of the followed part (the R6.1a format: commands.jsonl with the state hash and dice
     * count before each command, dice.tape with every die the real runs were served), written to
     * outDir when the follow ends. It ends before the first decision that is no client command
     * (a setup loaded from the database).
     */
    final List<String> tapeCommands = new ArrayList<>();
    final StringBuilder tapeDice = new StringBuilder();
    long diceServed;
    boolean tapeEnded;
    String tapeEndHash;
    long tapeEndDice;

    private void endTape(String hash, long dice) {
        tapeEnded = true;
        tapeEndHash = hash;
        tapeEndDice = dice;
    }

    void writeTape() {
        if (outDir == null || gameState == null) {
            return;
        }
        String hash = tapeEnded ? tapeEndHash : com.fumbbl.ffb.ai.parity.ParityRunner.stateHash(gameState.getGame());
        long dice = tapeEnded ? tapeEndDice : diceServed;
        // FFB_FOLLOW_DUMP_AT=<n> naming the end line: the state behind the end hash
        String dumpAt = System.getenv("FFB_FOLLOW_DUMP_AT");
        if (!tapeEnded && dumpAt != null && dumpAt.trim().equals(String.valueOf(tapeCommands.size()))) {
            try {
                java.nio.file.Files.write(new java.io.File(outDir, "follow_state_" + tapeCommands.size() + ".txt").toPath(),
                    com.fumbbl.ffb.ai.parity.ParityRunner.stateString(gameState.getGame())
                        .getBytes(java.nio.charset.StandardCharsets.UTF_8));
            } catch (java.io.IOException e) {
                // a debugging aid only
            }
        }
        JsonObject end = new JsonObject();
        end.add("end", true);
        end.add("hash", hash);
        end.add("dice", dice);
        try {
            java.nio.file.Files.write(new java.io.File(outDir, "partials.txt").toPath(),
                partialLines.toString().getBytes(java.nio.charset.StandardCharsets.UTF_8));
        } catch (java.io.IOException e) {
            // a debugging aid only
        }
        StringBuilder sb = new StringBuilder();
        tapeCommands.forEach(l -> sb.append(l).append('\n'));
        sb.append(end).append('\n');
        try {
            java.nio.file.Files.write(new java.io.File(outDir, "commands.jsonl").toPath(),
                sb.toString().getBytes(java.nio.charset.StandardCharsets.UTF_8));
            java.nio.file.Files.write(new java.io.File(outDir, "dice.tape").toPath(),
                tapeDice.toString().getBytes(java.nio.charset.StandardCharsets.UTF_8));
        } catch (java.io.IOException e) {
            throw new IllegalStateException(e);
        }
    }

    /** The second round's retries for the decision at hand: candidate and its dice alternatives. */
    final StringBuilder retryLog = new StringBuilder();

    /** The MVPs nominated so far, one per StepMvp dialog answered. */
    final List<String> mvpNominated = new ArrayList<>();
    /** The coaches (home = true) who confirmed the penalty shoot-out dialog. */
    final java.util.Set<Boolean> shootoutConfirmed = new java.util.HashSet<>();

    /** Shuffle seeds tried for a shuffle-picked outcome (a 1-in-11 pick misses 64 seeds ~0.2%). */
    static final int SHUFFLE_TRIES = 64;

    /** Shuffle seeds tried for a prayer: the prayer (1 in up to 16) and, for a random-player
     * prayer such as Stiletto, the player (1 in up to 11) come from the same shuffle stream.
     * U3.2: Bad Habits takes up to three players (1 in C(11,3) = 165 sets), with the prayer
     * 1 in ~2,600; 8,192 seeds find it ~95 % of the time. */
    static final int PRAYER_SHUFFLE_TRIES = 8192;

    /**
     * How many shuffle seeds to try when the replay's next syncs hold an outcome the engine picks
     * by Collections.shuffle (0: none ahead).
     */
    int shuffledPickAhead(int from) {
        for (int k = from; k < Math.min(from + 3, syncs.size()); k++) {
            if (reportOf(syncs.get(k), "throwAtPlayer") != null) {
                return SHUFFLE_TRIES;
            }
        }
        // bb2020 StepApplyKickoffResult :447-451 / :464-468 (Cheering Fans; the pre-game
        // StepPrayers :87 picks the same way): the prayer is the first of the shuffled available
        // prayer rolls, so the replay's prayerRoll is a shuffle outcome, and a random-player
        // prayer (RandomSelectionPrayerHandler :22, PlayerSelector :22-25) shuffles again. It
        // shows up to 4 syncs after the kick (scatter, kick-off result, cheering fans, prayer);
        // U3.2, 1875062 sync 50.
        for (int k = from; k < Math.min(from + 6, syncs.size()); k++) {
            if (reportOf(syncs.get(k), "prayerRoll") != null) {
                return PRAYER_SHUFFLE_TRIES;
            }
        }
        return 0;
    }

    /** How many replay syncs ahead a die's value may show. */
    static final int LOOKAHEAD = 30;

    /** DiceRoller method -> the report fields its dice show in (the field-mapped dice of the plan). */
    static final Map<String, java.util.Set<String>> DIE_FIELDS = new HashMap<>();
    /** Every field some method claims: other dice take these last. */
    static final java.util.Set<String> CLAIMED = new java.util.HashSet<>();
    static {
        dieFields("rollArmour", "armorRoll");
        dieFields("rollInjury", "injuryRoll");
        dieFields("rollCasualtyRenamed", "casualtyRoll");
        dieFields("RollMechanic.rollCasualty", "casualtyRoll");
        dieFields("rollBlockDice", "blockRoll");
        dieFields("rollKickoff", "kickoffRoll");
        dieFields("rollWeather", "weatherRoll");
        dieFields("rollKickScatterDistance", "rollScatterDistance");
        dieFields("rollScatterDistance", "rollScatterDistance");
        // the kick (kickoffScatter) and every bounce (scatterBall.rolls)
        dieFields("rollScatterDirection", "rollScatterDirection", "rolls");
        // a throw-in (throwIn.directionRoll) and a Ball & Chain step (StepMoveBallAndChain mixed
        // :176-189: scatterPlayer.rolls; 1964763)
        dieFields("rollThrowInDirection", "directionRoll", "rolls");
        // a corner throw-in (bb2025 StepCatchScatterThrowIn :793-794); unmapped it took the
        // following scatterBall die (1964311, ball out at corner (25,0))
        dieFields("rollCornerThrowInDirection", "directionRoll");
        dieFields("rollMasterChef", "masterChefRoll");
        dieFields("throwCoin", "coin");
        // the end-of-game fan rolls, home then away (StepDedicatedFans mixed :69-70); unmapped
        // they took dedicatedFansModifierHome as the home die (1965086). Not claimed: kick-off
        // events report rollHome / rollAway from their own bare rolls.
        DIE_FIELDS.put("StepDedicatedFans.start", new java.util.HashSet<>(java.util.Arrays.asList("rollHome", "rollAway")));
        // The end of a drive (bb2025 StepEndTurn): the secret-weapon ban's 2d6, inverted from the
        // reported total (dice(): secretWeaponDie), and each knock-out recovery (ReportTurnEnd
        // knockoutRecoveryArray[].roll). Unmapped, the ban die took the recovery's value (1964574
        // sync 603). "roll" is not claimed: other reports carry a bare "roll" too.
        dieFields("rollSecretWeapon", "secretWeaponDie");
        DIE_FIELDS.put("rollKnockoutRecovery", new java.util.HashSet<>(java.util.Collections.singletonList("roll")));
    }

    private static void dieFields(String method, String... fields) {
        DIE_FIELDS.put(method, new java.util.HashSet<>(java.util.Arrays.asList(fields)));
        CLAIMED.addAll(java.util.Arrays.asList(fields));
    }

    /**
     * The die's source: the DiceRoller method that rolls it, or, for a bare rollDice, the caller
     * as Class.method (RollMechanic.rollCasualty rolls the bb2020 / bb2025 d16 + d6 that way).
     */
    static String rollingMethod() {
        StackTraceElement[] stack = Thread.currentThread().getStackTrace();
        for (int i = 0; i < stack.length; i++) {
            StackTraceElement e = stack[i];
            if (!e.getClassName().endsWith(".DiceRoller")) {
                continue;
            }
            if (!"rollDice".equals(e.getMethodName())) {
                return e.getMethodName();
            }
            if (i + 1 < stack.length && !stack[i + 1].getClassName().endsWith(".DiceRoller")) {
                String c = stack[i + 1].getClassName();
                return c.substring(c.lastIndexOf('.') + 1) + "." + stack[i + 1].getMethodName();
            }
        }
        return "rollDice";
    }

    /** One run of the engine against the replay: where it is, and why it stopped. */
    final class Attempt implements Fortuna.IDiceRoller {
        int r;
        /** Dice values taken so far, as sync * 1000 + index into that sync's dice. */
        final java.util.Set<Integer> used = new java.util.HashSet<>();
        int served;
        String stop;
        String javaText;

        Attempt(int r) {
            this.r = r;
        }

        /** The Collections.shuffle seed this run of a command starts from; null = the sync index. */
        Long shuffleSeed;

        long shuffleSeed() {
            return shuffleSeed != null ? shuffleSeed : r;
        }

        Attempt(Attempt from) {
            this.r = from.r;
            this.used.addAll(from.used);
            this.carry.putAll(from.carry);
            this.carryFrom.putAll(from.carryFrom);
            this.vomitMovedOn = from.vomitMovedOn;            this.savesSpent.addAll(from.savesSpent);
            this.invasionsSpent.addAll(from.invasionsSpent);
            this.mvpsSpent.addAll(from.mvpsSpent);
            this.snacksSpent.addAll(from.snacksSpent);
            this.badHabitsSpent.addAll(from.badHabitsSpent);
            this.rockStartsSpent.addAll(from.rockStartsSpent);
            this.heatSpent.addAll(from.heatSpent);
        }

        /** The game this attempt's command runs on (set by run). */
        GameState gs;
        /**
         * Java's Sidestep question was open when this command started (set by run). Then the
         * replay's Sidestep round trip is Java's too and the coach's answer must be followed; the
         * K8 step-over (onlySidestepChoice) is only for a Sidestep Java never asked (Grab).
         * Without this the attacker's push answered the defender's question: Java takes it
         * (StepPushback :91-98), the squares matched, but the defender's choice was not followed
         * (1966055 tape command 512).
         */
        boolean javaAskedSidestep;
        /**
         * The last command was taken by the K2 step-over (onlyVomitBlitzMovesOn): Java's blitzer is
         * on blitzMove with move squares the replay never had, so the coach's next command may
         * end the activation against the replay's own deactivation sync (onlyVomitDeactivation).
         */
        boolean vomitMovedOn;        /** Replay syncs whose Pitch Invasion report has been inverted into dice. */
        final java.util.Set<Integer> invasionsSpent = new java.util.HashSet<>();
        /** The stunned players of the Pitch Invasion being inverted, in report order. */
        final java.util.ArrayDeque<String> invasionIds = new java.util.ArrayDeque<>();

        /**
         * Pitch Invasion (bb2025 StepApplyKickoffResult :782-826) reports only its outcome: the
         * stun count (d3 :795) and the player picked per stun (rollDice(standing.size()) :819 over
         * the team's STANDING players in roster order, the picked one leaving the list). The d3 is
         * the largest per-team count of the report's playerIds (both teams stun as many on a
         * tie); a pick is the next id's position in the team's standing list now.
         */
        private Integer pitchInvasion(String method, int sides) {
            if ("StepApplyKickoffResult.handlePitchInvasion".equals(method) && sides == 3) {
                JsonObject rep = null;
                for (int k = r; k < Math.min(r + LOOKAHEAD, syncs.size()) && rep == null; k++) {
                    if (invasionsSpent.contains(k)) {
                        continue;
                    }
                    rep = reportOf(syncs.get(k), "kickoffPitchInvasion");
                    if (rep != null) {
                        invasionsSpent.add(k);
                    }
                }
                if (rep == null || gs == null) {
                    return null;
                }
                invasionIds.clear();
                Map<Boolean, Integer> perTeam = new HashMap<>();
                JsonValue ids = rep.get("playerIds");
                if (ids != null && ids.isArray()) {
                    for (JsonValue id : ids.asArray()) {
                        invasionIds.add(id.asString());
                        Player<?> p = gs.getGame().getPlayerById(id.asString());
                        boolean home = p != null && gs.getGame().getTeamHome().hasPlayer(p);
                        perTeam.merge(home, 1, Integer::sum);
                    }
                }
                int stunned = Math.max(1, perTeam.values().stream().max(Integer::compare).orElse(1));
                return stunned <= 3 ? invented(method, sides, stunned, "pitch invasion count") : null;
            }
            if ("StepApplyKickoffResult.stunPlayers".equals(method) && !invasionIds.isEmpty() && gs != null) {
                Game game = gs.getGame();
                Player<?> picked = game.getPlayerById(invasionIds.poll());
                if (picked == null) {
                    return null;
                }
                Team team = game.getTeamHome().hasPlayer(picked) ? game.getTeamHome() : game.getTeamAway();
                List<Player<?>> standing = new ArrayList<>();
                for (Player<?> p : team.getPlayers()) {
                    PlayerState ps = game.getFieldModel().getPlayerState(p);
                    if (ps != null && ps.getBase() == PlayerState.STANDING) {
                        standing.add(p);
                    }
                }
                int index = standing.indexOf(picked);
                return index >= 0 && standing.size() == sides
                    ? invented(method, sides, index + 1, "pitch invasion pick " + picked.getId()) : null;
            }
            return null;
        }

        /** Replay syncs whose MVP report has been inverted into dice. */
        final java.util.Set<Integer> mvpsSpent = new java.util.HashSet<>();
        /** The MVPs being inverted, home then away, in report order. */
        final java.util.ArrayDeque<String> mvpIds = new java.util.ArrayDeque<>();

        /**
         * The MVP (bb2025 StepMvp :172-181, no nominations) is randomPlayerId over the team's
         * findPlayerIdsForMvp list (:209-224: no star, mercenary or infamous staff, not killed, not
         * MISSING; roster order), home MVPs first; DiceRoller.randomPlayerId :289 takes
         * playerIds[rollDice(n) - 1]. The replay reports only the picked ids
         * (mostValuablePlayers), so each die is the next id's position in that list.
         */
        private Integer mvp(int sides) {
            if (gs == null || !onStack(".StepMvp")) {
                return null;
            }
            if (mvpIds.isEmpty()) {
                JsonObject rep = null;
                for (int k = r; k < Math.min(r + LOOKAHEAD, syncs.size()) && rep == null; k++) {
                    if (!mvpsSpent.contains(k)) {
                        rep = reportOf(syncs.get(k), "mostValuablePlayers");
                        if (rep != null) {
                            mvpsSpent.add(k);
                        }
                    }
                }
                if (rep == null) {
                    return null;
                }
                for (String field : new String[]{"playerIdsHome", "playerIdsAway"}) {
                    JsonValue ids = rep.get(field);
                    if (ids != null && ids.isArray()) {
                        for (JsonValue id : ids.asArray()) {
                            mvpIds.add(id.asString());
                        }
                    }
                }
            }
            Game game = gs.getGame();
            Player<?> picked = mvpIds.isEmpty() ? null : game.getPlayerById(mvpIds.poll());
            if (picked == null) {
                return null;
            }
            Team team = game.getTeamHome().hasPlayer(picked) ? game.getTeamHome() : game.getTeamAway();
            List<Player<?>> eligible = new ArrayList<>();
            for (Player<?> p : team.getPlayers()) {
                com.fumbbl.ffb.PlayerType type = p.getPlayerType();
                if (type == com.fumbbl.ffb.PlayerType.STAR || type == com.fumbbl.ffb.PlayerType.MERCENARY
                    || type == com.fumbbl.ffb.PlayerType.INFAMOUS_STAFF) {
                    continue;
                }
                PlayerState ps = game.getFieldModel().getPlayerState(p);
                if (ps.isKilled() || ps.getBase() == PlayerState.MISSING) {
                    continue;
                }
                eligible.add(p);
            }
            int index = eligible.indexOf(picked);
            return index >= 0 && eligible.size() == sides
                ? invented("randomPlayerId", sides, index + 1, "mvp " + picked.getId()) : null;
        }

        /** Replay syncs whose Dodgy Snack report has been inverted into dice. */
        final java.util.Set<Integer> snacksSpent = new java.util.HashSet<>();
        /** The Dodgy Snack victims being inverted, home then away. */
        final java.util.ArrayDeque<String> snackIds = new java.util.ArrayDeque<>();

        /**
         * Dodgy Snack (bb2025 StepApplyKickoffResult.handleDodgySnack :728-768) picks the victim
         * with randomPlayer(playersOnField(team)) (:743, :749; playersOnField :828-841 = the
         * team's players in roster order whose square is in FIELD bounds), home first;
         * DiceRoller.randomPlayer :281 takes players[rollDice(n) - 1]. The report carries only
         * the picked ids (kickoffDodgySnack playerIds): each die is the next id's position.
         */
        private Integer dodgySnack(int sides) {
            if (gs == null || !onStack(".StepApplyKickoffResult", "handleDodgySnack")) {
                return null;
            }
            if (snackIds.isEmpty()) {
                JsonObject rep = null;
                for (int k = r; k < Math.min(r + LOOKAHEAD, syncs.size()) && rep == null; k++) {
                    if (!snacksSpent.contains(k)) {
                        rep = reportOf(syncs.get(k), "kickoffDodgySnack");
                        if (rep != null) {
                            snacksSpent.add(k);
                        }
                    }
                }
                JsonValue ids = rep != null ? rep.get("playerIds") : null;
                if (ids == null || !ids.isArray()) {
                    return null;
                }
                for (JsonValue id : ids.asArray()) {
                    snackIds.add(id.asString());
                }
            }
            Game game = gs.getGame();
            Player<?> picked = snackIds.isEmpty() ? null : game.getPlayerById(snackIds.poll());
            if (picked == null) {
                return null;
            }
            Team team = game.getTeamHome().hasPlayer(picked) ? game.getTeamHome() : game.getTeamAway();
            List<Player<?>> onField = new ArrayList<>();
            for (Player<?> p : team.getPlayers()) {
                if (com.fumbbl.ffb.FieldCoordinateBounds.FIELD.isInBounds(game.getFieldModel().getPlayerCoordinate(p))) {
                    onField.add(p);
                }
            }
            int index = onField.indexOf(picked);
            return index >= 0 && onField.size() == sides
                ? invented("randomPlayer", sides, index + 1, "dodgy snack " + picked.getId()) : null;
        }

        /** Replay syncs whose Bad Habits players have been inverted into a die. */
        final java.util.Set<Integer> badHabitsSpent = new java.util.HashSet<>();

        /**
         * U3.2: Bad Habits (mixed BadHabitsHandler :9-11) rolls how many players it takes as a bare
         * d3 no report shows; the replay shows the outcome as that many fieldModelAddPrayer
         * BAD_HABITS changes (RandomSelectionPrayerHandler :22-29) in the sync that adds the
         * prayer (1875680 sync 1497: three players). The count is the die.
         */
        private Integer badHabits(int sides) {
            if (sides != 3 || !onStack(".BadHabitsHandler", "affectedPlayers")) {
                return null;
            }
            for (int k = r; k < Math.min(r + 8, items.size()); k++) {
                if (badHabitsSpent.contains(k)) {
                    continue;
                }
                int n = 0;
                boolean added = false;
                for (String item : items.get(k)) {
                    if (item.startsWith("{\"modelChangeId\":\"fieldModelAddPrayer\"") && item.contains("\"BAD_HABITS\"")) {
                        n++;
                    }
                    if (item.startsWith("{\"modelChangeId\":\"inducementSetAddPrayer\"") && item.contains("\"Bad Habits\"")) {
                        added = true;
                    }
                }
                if (added) {
                    badHabitsSpent.add(k);
                    // fewer eligible players than the die take all of them: any face >= n fits
                    return n >= 1 && n <= 3 ? invented("BadHabitsHandler.affectedPlayers", sides, n, "bad habits " + n) : null;
                }
            }
            return null;
        }

        /** Replay syncs whose Officious Ref report has been inverted into dice. */
        final java.util.Set<Integer> refsSpent = new java.util.HashSet<>();
        /** The Officious Ref victims being inverted, home then away. */
        final java.util.ArrayDeque<String> refIds = new java.util.ArrayDeque<>();

        /**
         * Officious Ref (bb2020 StepApplyKickoffResult.handleOfficiousRef :648-705) picks the
         * victim per team with randomPlayer(playersOnField(team)) (:666, :673; playersOnField
         * :763-776 = the team's players in roster order whose square is in FIELD bounds), home
         * first; DiceRoller.randomPlayer takes players[rollDice(n) - 1]. The report carries only
         * the picked ids (kickoffOfficiousRef playerIdsHit), so each die is the next id's
         * position; the d6 per victim (insertSteps :708) is the officiousRefRoll's roll (U3.2,
         * 1875228: the d11 took the officiousRefRoll and the ref's d6 the next scatter).
         */
        private Integer officiousRef(int sides) {
            if (gs == null || !onStack(".StepApplyKickoffResult", "handleOfficiousRef")) {
                return null;
            }
            if (refIds.isEmpty()) {
                JsonObject rep = null;
                for (int k = r; k < Math.min(r + LOOKAHEAD, syncs.size()) && rep == null; k++) {
                    if (!refsSpent.contains(k)) {
                        rep = reportOf(syncs.get(k), "kickoffOfficiousRef");
                        if (rep != null) {
                            refsSpent.add(k);
                        }
                    }
                }
                JsonValue ids = rep != null ? rep.get("playerIdsHit") : null;
                if (ids == null || !ids.isArray()) {
                    return null;
                }
                for (JsonValue id : ids.asArray()) {
                    refIds.add(id.asString());
                }
            }
            Game game = gs.getGame();
            Player<?> picked = refIds.isEmpty() ? null : game.getPlayerById(refIds.poll());
            if (picked == null) {
                return null;
            }
            Team team = game.getTeamHome().hasPlayer(picked) ? game.getTeamHome() : game.getTeamAway();
            List<Player<?>> onField = new ArrayList<>();
            for (Player<?> p : team.getPlayers()) {
                if (com.fumbbl.ffb.FieldCoordinateBounds.FIELD.isInBounds(game.getFieldModel().getPlayerCoordinate(p))) {
                    onField.add(p);
                }
            }
            int index = onField.indexOf(picked);
            return index >= 0 && onField.size() == sides
                ? invented("randomPlayer", sides, index + 1, "officious ref " + picked.getId()) : null;
        }

        /** Replay syncs whose turnEnd heat exhaustions have been inverted into dice. */
        final java.util.Set<Integer> heatSpent = new java.util.HashSet<>();
        final java.util.ArrayDeque<String> heatIds = new java.util.ArrayDeque<>();
        boolean heatCountTaken;

        /**
         * Sweltering Heat: bb2025 StepEndTurn.getFaintingCount :617-630 rolls the count (a d3, the
         * report's heatRoll, served as any other die), then per team picks
         * {@code rollDice(onPitch.size()) - 1} from the players with a non-box coordinate, removing
         * each pick. The replay names the picks only (turnEnd heatExhaustionArray, in pick order),
         * so each pick is the reported player's place in his team's current on-pitch list
         * (1965266 sync 1385).
         */
        private Integer heatExhaustion(int sides) {
            if (gs == null) {
                return null;
            }
            if (!heatCountTaken) {
                heatCountTaken = true;
                JsonObject rep = null;
                for (int k = r; k < Math.min(r + LOOKAHEAD, syncs.size()) && rep == null; k++) {
                    if (!heatSpent.contains(k)) {
                        rep = reportOf(syncs.get(k), "turnEnd");
                        if (rep != null) {
                            heatSpent.add(k);
                        }
                    }
                }
                JsonValue arr = rep != null ? rep.get("heatExhaustionArray") : null;
                if (arr != null && arr.isArray()) {
                    for (JsonValue h : arr.asArray()) {
                        if (h.isObject() && h.asObject().get("playerId") != null) {
                            heatIds.add(h.asObject().get("playerId").asString());
                        }
                    }
                }
                return null; // the count itself: the report's heatRoll
            }
            Game game = gs.getGame();
            Player<?> picked = heatIds.isEmpty() ? null : game.getPlayerById(heatIds.poll());
            if (picked == null) {
                return null;
            }
            Team team = game.getTeamHome().hasPlayer(picked) ? game.getTeamHome() : game.getTeamAway();
            List<Player<?>> onPitch = new ArrayList<>();
            for (Player<?> p : team.getPlayers()) {
                FieldCoordinate c = game.getFieldModel().getPlayerCoordinate(p);
                if (c != null && !c.isBoxCoordinate()) {
                    onPitch.add(p);
                }
            }
            int index = onPitch.indexOf(picked);
            return index >= 0 && onPitch.size() == sides
                ? invented("StepEndTurn.getFaintingCount", sides, index + 1, "heat exhaustion " + picked.getId()) : null;
        }

        /** Replay syncs whose animation start square has been inverted into a die. */
        final java.util.Set<Integer> rockStartsSpent = new java.util.HashSet<>();

        /**
         * The square a rock is thrown from: bb2025 StallingExtension.handleStaller :87-96 takes
         * (rollXCoordinate(), 0 or 14), and DiceRoller.rollXCoordinate :262-264 is rollDice(26) - 1.
         * The replay shows it only as the THROW_A_ROCK animation's startCoordinate (1964247: the
         * die read the roll report and threw from x 1 where the replay threw from x 7).
         */
        private Integer rockStart(int sides) {
            if (sides != 26) {
                return null;
            }
            for (int k = r; k < Math.min(r + LOOKAHEAD, syncs.size()); k++) {
                if (rockStartsSpent.contains(k)) {
                    continue;
                }
                JsonValue anim = syncs.get(k).toJsonValue().get("animation");
                if (anim == null || !anim.isObject()
                    || !"throwARock".equals(anim.asObject().getString("animationType", ""))) {
                    continue;
                }
                JsonValue start = anim.asObject().get("startCoordinate");
                if (start == null || !start.isArray() || start.asArray().size() < 1) {
                    continue;
                }
                rockStartsSpent.add(k);
                int x = start.asArray().get(0).asInt();
                return invented("rollXCoordinate", sides, x + 1, "rock from x " + x);
            }
            return null;
        }

        private boolean onStack(String classSuffix, String methodName) {
            for (StackTraceElement e : Thread.currentThread().getStackTrace()) {
                if (e.getClassName().endsWith(classSuffix) && e.getMethodName().equals(methodName)) {
                    return true;
                }
            }
            return false;
        }

        private boolean onStack(String classSuffix) {
            for (StackTraceElement e : Thread.currentThread().getStackTrace()) {
                if (e.getClassName().endsWith(classSuffix)) {
                    return true;
                }
            }
            return false;
        }

        /** A die the replay shows only as an outcome: served as v, no replay value taken. */
        private int invented(String method, int sides, int v, String why) {
            lastMethod = method;
            lastPos = -1;
            log.add(method + " d" + sides + "=" + v + " (" + why + ")");
            if (record) {
                tapeDice.append(sides).append(' ').append(v).append('\n');
                diceServed++;
            }
            return v;
        }

        /** Replay syncs whose successful Steady Footing has taken its unreported armour roll. */
        final java.util.Set<Integer> savesSpent = new java.util.HashSet<>();
        /** Dice left of an unreported armour roll (the second d6 of the pair). */
        int unreportedLeft;

        /** An unreported die: served as 1, no replay value taken. */
        private int unreported(String method, int sides) {
            return invented(method, sides, 1, "unreported");
        }

        /** Replay items a previous command's partial match left for this one. */
        final Map<String, Integer> carry = new HashMap<>();
        /** Per carried item, the replay syncs it was first left from (for the stop message). */
        final Map<String, String> carryFrom = new HashMap<>();
        boolean allowPartial;
        int partialLeft = -1;
        /** A partial pick that took its items from the carry alone (settle). */
        boolean fromCarry;
        int partialM;

        /**
         * A value from the replay's next syncs on: a die mostly shows in the sync of the step that
         * rolls it, but some reports come later (a block's armour and injury dice show in the
         * apothecary step's sync), and roll order is not report order across syncs (Getting Even's
         * die is rolled before a both-down's armour, reported after it). So the die's source picks
         * the field: the DiceRoller method that rolls it (DIE_FIELDS), else any field no method
         * claims; the earliest unused value there that fits the die. A matched sync's rest is an echo.
         */
        @Override
        public int getDieRoll(int sides) {
            served++;
            // A forced die can send a step round without a sync, asking dice without end (1964165
            // on 12-13 filled an 8.5 GB heap in the retry round): refused like a sync runaway.
            if (++attemptDice > RUNAWAY_DICE) {
                throw new Runaway();
            }
            if (stop != null) {
                return 1;
            }
            String method = rollingMethod();
            int ordinal = served - 1;
            // K1, failed side: the blitz move's Foul Appearance roll the newer server never makes
            // gets a passing die of its own (on the tape, so the Rust replay rolls it too); the
            // replay's reported roll stays for Java's second roll at the block.
            if (faPass && moveCommand && "rollSkill".equals(method) && gs != null
                && gs.getGame().getActingPlayer() != null
                && gs.getGame().getActingPlayer().getPlayerAction() == PlayerAction.BLITZ_MOVE
                && askedByFoulAppearance()) {
                faPassServed = true;
                log.add(method + " d" + sides + "=" + sides + " (K1 pass)");
                if (record) {
                    tapeDice.append(sides).append(' ').append(sides).append('\n');
                    diceServed++;
                }
                return sides;
            }
            if ("randomPlayerId".equals(method)) {
                Integer inverted = mvp(sides);
                if (inverted != null) {
                    return inverted;
                }
            }
            if ("randomPlayer".equals(method)) {
                Integer inverted = dodgySnack(sides);
                if (inverted == null) {
                    inverted = officiousRef(sides);
                }
                if (inverted != null) {
                    return inverted;
                }
            }
            if ("BadHabitsHandler.affectedPlayers".equals(method) || "rollDice".equals(method)) {
                Integer inverted = badHabits(sides);
                if (inverted != null) {
                    return inverted;
                }
            }
            if ("StepEndTurn.getFaintingCount".equals(method)) {
                Integer inverted = heatExhaustion(sides);
                if (inverted != null) {
                    return inverted;
                }
            }
            if ("rollXCoordinate".equals(method)) {
                Integer inverted = rockStart(sides);
                if (inverted != null) {
                    return inverted;
                }
            }
            // A d1 has one face (randomPlayerId over a single nominee): no replay value to find.
            if (sides == 1) {
                log.add(method + " d1=1");
                if (record) {
                    tapeDice.append(1).append(' ').append(1).append('\n');
                    diceServed++;
                }
                return 1;
            }
            if (method.startsWith("StepApplyKickoffResult.")) {
                Integer inverted = pitchInvasion(method, sides);
                if (inverted != null) {
                    return inverted;
                }
            }
            if (unreportedLeft > 0 && method.equals(lastMethod)) {
                unreportedLeft--;
                return unreported(method, sides);
            }
            unreportedLeft = 0;
            // The next die of a multi-die roll continues its group (an armour 2d6 stays in one
            // injury report; a both-down has two).
            if (method.equals(lastMethod) && lastPos >= 0) {
                int k = lastPos / 1000;
                int i = lastPos % 1000 + 1;
                if (k < dice.size() && i < dice.get(k).size() && !used.contains(k * 1000 + i)
                    && dice.get(k).get(i)[2].equals(dice.get(k).get(i - 1)[2])
                    && (Integer) dice.get(k).get(i)[1] <= sides) {
                    return take(method, sides, k, i);
                }
            }
            java.util.Set<String> fields = DIE_FIELDS.get(method);
            // A method's own fields; else a field no method claims, then any field.
            List<Integer> eligible = new ArrayList<>();
            for (int pass = 0; pass < (fields != null ? 1 : 2) && eligible.isEmpty(); pass++) {
                for (int k = r; k < Math.min(r + LOOKAHEAD, dice.size()); k++) {
                    List<Object[]> values = dice.get(k);
                    for (int i = 0; i < values.size(); i++) {
                        String f = (String) values.get(i)[0];
                        int v = (Integer) values.get(i)[1];
                        boolean fieldFits = fields != null ? fields.contains(f) : (pass == 1 || !CLAIMED.contains(f));
                        // a group's first value only: a pair is entered at its start
                        boolean groupStart = i == 0 || !values.get(i - 1)[2].equals(values.get(i)[2])
                            || used.contains(k * 1000 + i - 1);
                        // v >= 1: a report's 0 is "not rolled" (ReportReRoll's roll for a team
                        // re-roll), never a die (1965586: a Mascot die took the 0)
                        if (fieldFits && v >= 1 && v <= sides && !used.contains(k * 1000 + i) && groupStart) {
                            eligible.add(k * 1000 + i);
                        }
                    }
                }
            }
            // An injury roll takes the injured player's report first (injuredPlayer).
            if (eligible.size() > 1 && gs != null
                && ("rollArmour".equals(method) || "rollInjury".equals(method) || "rollCasualty".equals(method))) {
                String injured = injuredPlayer(gs.getGame());
                if (injured != null) {
                    List<Integer> own = new ArrayList<>();
                    for (int e : eligible) {
                        Object[] d = dice.get(e / 1000).get(e % 1000);
                        if (d.length > 3 && injured.equals(d[3])) {
                            own.add(e);
                        }
                    }
                    if (!own.isEmpty()) {
                        eligible.removeAll(own);
                        eligible.addAll(0, own);
                    }
                }
            }
            // An armour roll a successful Steady Footing will discard before the next armour value
            // the replay shows: the replay never reports it (StepSteadyFooting :97, :264-266).
            if ("rollArmour".equals(method)) {
                int until = Math.min(eligible.isEmpty() ? r + LOOKAHEAD : eligible.get(0) / 1000, dice.size());
                for (int k = r; k < until; k++) {
                    if (steadyFootingSaved.get(k) && !savesSpent.contains(k)) {
                        savesSpent.add(k);
                        unreportedLeft = 1;
                        return unreported(method, sides);
                    }
                }
            }
            alternatives.put(ordinal, eligible.size());
            if (eligible.isEmpty()) {
                // Who asked: the first server frames (step, behaviour, injury type).
                StringBuilder asker = new StringBuilder();
                int frames = 0;
                for (StackTraceElement e : new Throwable().getStackTrace()) {
                    if (e.getClassName().startsWith("com.fumbbl.ffb.server") && !e.getClassName().contains("DiceRoller")
                            && frames++ < 8) {
                        asker.append(e.getClassName().substring(e.getClassName().lastIndexOf('.') + 1))
                            .append(':').append(e.getLineNumber()).append(' ');
                    }
                }
                // The window's values of the method's own fields and why each was passed over.
                StringBuilder passed = new StringBuilder();
                for (int k = r; fields != null && k < Math.min(r + LOOKAHEAD, dice.size()); k++) {
                    for (int i = 0; i < dice.get(k).size(); i++) {
                        Object[] d = dice.get(k).get(i);
                        if (fields.contains((String) d[0])) {
                            passed.append(' ').append(k).append('.').append(i).append('=').append(d[1])
                                .append(used.contains(k * 1000 + i) ? " used" : "")
                                .append((Integer) d[1] > sides ? " >sides" : "");
                        }
                    }
                }
                stop = "hidden die d" + sides + " (" + method + ") within syncs " + r + "-" + (r + LOOKAHEAD - 1)
                    + "; served " + log.subList(Math.max(0, log.size() - 6), log.size()) + "; asked by " + asker.toString().trim()
                    + (passed.length() > 0 ? "; own fields" + passed : "; no own field in the window");
                return 1;
            }
            int pick = eligible.get(Math.min(forced.getOrDefault(ordinal, 0), eligible.size() - 1));
            return take(method, sides, pick / 1000, pick % 1000);
        }

        /**
         * Known limit K1 (server version): this Java rolls Foul Appearance when a blitzer moves
         * against a Foul Appearance target (bb2025 Move sequence FOUL_APPEARANCE;
         * FoulAppearanceBehaviour :47-73 takes the defender from the target selection) and again at
         * the block (BlitzBlock :37); the newer replay server rolls once, at the block. A passed
         * roll changes no state: the move command then differs from the replay by exactly that
         * successful report, and its die was the block's reported roll. The command is taken and
         * the die released for Java's second roll at the block (1963622 follower sync 373). A
         * failed roll still differs (Java ends the blitz at the move).
         */
        boolean blitzMoveFoulAppearance(Map<String, Integer> balance) {
            boolean one = faPassServed ? foulAppearanceTaken.isEmpty() : foulAppearanceTaken.size() == 1;
            if (!one || gs == null || gs.getGame().getActingPlayer() == null
                || gs.getGame().getActingPlayer().getPlayerAction() != PlayerAction.BLITZ_MOVE) {
                return false;
            }
            String only = null;
            for (Map.Entry<String, Integer> e : balance.entrySet()) {
                if (e.getValue() == 0) {
                    continue;
                }
                if (e.getValue() != 1 || only != null) {
                    return false;
                }
                only = e.getKey();
            }
            return only != null && only.startsWith("{\"reportId\":\"foulAppearanceRoll\"")
                && only.contains("\"successful\":true") && only.contains("\"reRolled\":false");
        }

        /** Serve the blitz move's Foul Appearance roll a passing die (K1 retry round). */
        boolean faPass;
        /** This attempt runs a move command (set by run). */
        boolean moveCommand;
        /** A K1 passing die was served. */
        boolean faPassServed;

        private boolean askedByFoulAppearance() {
            for (StackTraceElement e : new Throwable().getStackTrace()) {
                if (e.getClassName().endsWith(".FoulAppearanceBehaviour$1")
                    || e.getClassName().endsWith(".FoulAppearanceBehaviour")) {
                    return true;
                }
            }
            return false;
        }

        /**
         * The only difference is the turn timer's flag in the replay (gameSetTimeoutPossible, set
         * by the wall clock, UtilServerTimer.syncTime :36-38), and Java's game already ends with
         * the replay's last value: true when the replay only sets it (1887699 sync 691: Java's
         * clock flag already up), false when it also takes it down (1964506 sync 335-339: up and
         * down around a turn end). The timer candidates take it when it leads a sync; this is
         * the flag inside a command's window.
         */
        boolean onlyTimeoutFlag(Map<String, Integer> balance) {
            boolean up = false;
            boolean down = false;
            for (Map.Entry<String, Integer> e : balance.entrySet()) {
                String item = e.getKey();
                int n = e.getValue();
                if (n == 0) {
                    continue;
                }
                if (n == -1 && item.equals("{\"modelChangeId\":\"gameSetTimeoutPossible\",\"modelChangeKey\":null,\"modelChangeValue\":true}")) {
                    up = true;
                } else if (n == -1 && item.equals("{\"modelChangeId\":\"gameSetTimeoutPossible\",\"modelChangeKey\":null,\"modelChangeValue\":false}")) {
                    down = true;
                } else {
                    return false;
                }
            }
            if (gs == null || !(up || down)) {
                return false;
            }
            return gs.getGame().isTimeoutPossible() == (up && !down);
        }

        /** Replay dice this command's Foul Appearance rolls took (K1: see blitzMoveFoulAppearance). */
        final List<Integer> foulAppearanceTaken = new ArrayList<>();

        private int take(String method, int sides, int k, int i) {
            used.add(k * 1000 + i);
            if ("rollSkill".equals(method)) {
                for (StackTraceElement e : new Throwable().getStackTrace()) {
                    if (e.getClassName().endsWith(".FoulAppearanceBehaviour$1")
                        || e.getClassName().endsWith(".FoulAppearanceBehaviour")) {
                        foulAppearanceTaken.add(k * 1000 + i);
                        break;
                    }
                }
            }
            lastMethod = method;
            lastPos = k * 1000 + i;
            int v = (Integer) dice.get(k).get(i)[1];
            log.add(method + " d" + sides + "=" + v + " @" + k + "." + dice.get(k).get(i)[0]);
            if (System.getenv("FFB_FOLLOW_DICE_TRACE") != null) {
                // Debugging aid: each die dealt and the server frames that asked for it.
                StringBuilder asker = new StringBuilder();
                int frames = 0;
                for (StackTraceElement e : new Throwable().getStackTrace()) {
                    if (e.getClassName().startsWith("com.fumbbl.ffb.server") && !e.getClassName().contains("DiceRoller")
                            && frames++ < 6) {
                        asker.append(e.getClassName().substring(e.getClassName().lastIndexOf('.') + 1))
                            .append(':').append(e.getLineNumber()).append(' ');
                    }
                }
                System.err.println("DICE r=" + r + " " + method + " d" + sides + "=" + v + " @" + k + "."
                    + dice.get(k).get(i)[0] + " by " + asker.toString().trim());
            }
            if (record) {
                tapeDice.append(sides).append(' ').append(v).append('\n');
                diceServed++;
            }
            return v;
        }

        /** A real run: the dice it is served go on the tape. */
        boolean record;

        String lastMethod;
        int lastPos = -1;
        /** die ordinal -> which eligible value to take (0 = the earliest): the second-round retries. */
        final Map<Integer, Integer> forced = new HashMap<>();
        /** per die (ordinal), how many values it could have taken; continuations record nothing. */
        final Map<Integer, Integer> alternatives = new java.util.TreeMap<>();

        /** The dice served, for a stop message. */
        final List<String> log = new ArrayList<>();

        @Override
        public int getCallCount() {
            return served;
        }

        /** What the engine sent during the command, item by item. */
        final List<String> javaItems = new ArrayList<>();
        String replayText;

        int syncCount;
        int attemptDice;

        void onSync(ServerCommandModelSync sync) {
            // A candidate that sends the step loop round without end (1964165, 1965382 on 12-13:
            // an 8.5 GB heap or a StackOverflowError) is refused, not followed to the crash.
            if (++syncCount > RUNAWAY_SYNCS) {
                throw new Runaway();
            }
            String t = text(sync);
            if (stop == null && t != null) {
                for (String item : items(t)) {
                    if (replaySendsOldPlayerState || !item.contains(OLD_PLAYER_STATE)) {
                        javaItems.add(item); // drift D22
                    }
                }
            }
        }

        /** The last dialog the replay showed before sync r (a closed dialog: null). */
        String lastReplayDialog(int r) {
            for (int k = Math.min(r, items.size()) - 1; k >= 0 && k >= r - 40; k--) {
                List<String> sync = items.get(k);
                for (int i = sync.size() - 1; i >= 0; i--) {
                    if (sync.get(i).startsWith("{\"modelChangeId\":\"gameSetDialogParameter\"")) {
                        return sync.get(i).equals(DIALOG_CLOSE) ? null : sync.get(i);
                    }
                }
            }
            return null;
        }

        /**
         * After a command: the syncs it made must hold the same model changes and reports as the
         * replay's next syncs, as a multiset. Not sync by sync: the newer server moves some changes
         * across step boundaries (a block's actingPlayerSetHasBlocked comes before
         * turnDataSetTurnStarted, in one sync, where this engine sends two).
         */
        void settle() {
            if (stop != null || javaItems.isEmpty()) {
                return;
            }
            Map<String, Integer> balance = new HashMap<>();
            for (String item : javaItems) {
                balance.merge(item, 1, Integer::sum);
            }
            // What an earlier command left of a replay sync it shared with this one.
            carry.forEach((item, n) -> balance.merge(item, -n, Integer::sum));
            if (balance.values().stream().allMatch(v -> v == 0)) {
                carry.clear();
                javaItems.clear();
                return;
            }
            // Partial from the carry alone: the command sent part of what an earlier sync left over
            // and nothing else (1963617 sync 1123: two placements and the end of the setup in one
            // sync; the second placement comes out of the carry, the end of the setup is next).
            if (allowPartial && !carry.isEmpty() && balance.values().stream().noneMatch(v -> v > 0)) {
                Map<String, Integer> before = new HashMap<>(carry);
                carry.clear();
                balance.forEach((item, n) -> {
                    if (n < 0) {
                        carry.put(item, -n);
                    }
                });
                carryFrom.keySet().retainAll(carry.keySet());
                int left = carry.values().stream().mapToInt(Integer::intValue).sum();
                if (partialLeft < 0) {
                    partialLeft = left;
                }
                fromCarry = !before.equals(carry);
                javaItems.clear();
                return;
            }
            int best = Integer.MAX_VALUE;
            int bestM = 0;
            for (int m = 1; m <= SEGMENT && r + m - 1 < items.size(); m++) {
                for (String item : items.get(r + m - 1)) {
                    balance.merge(item, -1, Integer::sum);
                }
                int off = offWithNetMoveSquares(balance);
                if (off == 0 || onlyDodgeDialogRoundTrip(balance) || !javaAskedSidestep && onlySidestepChoice(balance)
                    || onlyBreakTackleDodge(balance) || onlyVomitBlitzMovesOn(balance)
                    || vomitMovedOn && onlyVomitDeactivation(balance)
                    || carry.getOrDefault(DIALOG_CLOSE, 0) > 0 && onlyLateDialogClose(balance)
                    || onlyMoveSquareTargets(balance) || onlyTimeoutFlag(balance)) {
                    vomitMovedOn = off != 0 && onlyVomitBlitzMovesOn(balance);
                    r += m;
                    carry.clear();
                    javaItems.clear();
                    return;
                }
                if (blitzMoveFoulAppearance(balance)) {
                    // K1: the die goes back for the block's roll, which the replay reports
                    vomitMovedOn = false;
                    used.removeAll(foulAppearanceTaken);
                    foulAppearanceTaken.clear();
                    r += m;
                    carry.clear();
                    javaItems.clear();
                    return;
                }
                // Partial: the engine sent nothing the replay lacks, the replay's last sync holds
                // more -- a later command's part (a chain push: the newer server syncs both pushes
                // at once). Taken only when no candidate matches fully.
                boolean subset = balance.values().stream().noneMatch(v -> v > 0);
                if (allowPartial && subset && partialLeft < 0) {
                    partialLeft = off;
                    partialM = m;
                }
                if (off < best) {
                    best = off;
                    bestM = m;
                }
            }
            if (partialM > 0) {
                // the leftover of the replay's syncs r .. r+partialM-1 carries over
                Map<String, Integer> left = new HashMap<>();
                for (String item : javaItems) {
                    left.merge(item, -1, Integer::sum);
                }
                carry.forEach((item, n) -> left.merge(item, n, Integer::sum));
                for (int k = r; k < r + partialM; k++) {
                    for (String item : items.get(k)) {
                        left.merge(item, 1, Integer::sum);
                    }
                }
                Map<String, Integer> before = new HashMap<>(carry);
                carry.clear();
                String range = "syncs " + r + "-" + (r + partialM - 1);
                left.forEach((item, n) -> {
                    if (n > 0) {
                        carry.put(item, n);
                        if (!before.containsKey(item)) {
                            carryFrom.put(item, range);
                        }
                    }
                });
                cancelMoveSquareRefresh(carry);
                cancelDialogRoundTrip(carry);
                carryFrom.keySet().retainAll(carry.keySet());
                r += partialM;
                javaItems.clear();
                return;
            }
            // Java re-sends the multiple-block re-roll dialog after each die the coach keeps
            // (StepBlockRollMultiple.decideNextStep); the newer server had preselected that die
            // and sends nothing when only the selection changes (1965521 file 74-75). Compared
            // without the selection, the re-send equals the dialog the replay last showed: it
            // is dropped, once, and only when the command would otherwise stop.
            String resent = lastReplayDialog(r);
            if (resent != null && resent.contains("\"reRollBlockForTargetsProperties\"") && javaItems.remove(resent)) {
                settle();
                return;
            }
            StringBuilder replay = new StringBuilder();
            for (int k = r; k < r + Math.max(bestM, 1) && k < items.size(); k++) {
                replay.append("== sync ").append(k).append('\n');
                items.get(k).forEach(i -> replay.append(i).append('\n'));
            }
            javaText = String.join("\n", javaItems) + "\n";
            replayText = replay.toString();
            stop = "the command's syncs differ from replay syncs " + r + "-" + (r + Math.max(bestM, 1) - 1)
                + " by " + best + " items" + (carry.isEmpty() ? "" : " (carried in: " + carry + " from " + carryFrom.values() + ")");
        }
    }

    /** The attempt the kick-off is started under: its first sync is the replay's coin-choice sync. */
    Attempt begin() {
        return begin(0);
    }

    /**
     * UPSTREAM_BACKLOG U2.3: the attempt a re-cut segment's kick-off is started under; its first
     * sync is replay sync {@code r}, the first after the drive's end (ReplayFollower.recut).
     */
    Attempt begin(int r) {
        real = new Attempt(r);
        real.record = true;
        server.getFortuna().setDelegate(real);
        HeadlessFantasyFootballServer.SYNC_LISTENER = real::onSync;
        return real;
    }

    /** Follow from the started game until the replay ends or a cause stops it; write the tape. */
    String follow(GameState started) {
        gameState = started;
        try {
            return followSteps();
        } catch (Error e) {
            // The follow's own Error first: writeTape below may throw another and hide it.
            e.printStackTrace();
            throw e;
        } finally {
            writeTape();
        }
    }

    private String followSteps() {
        while (true) {
            if (real.stop != null) {
                return "STOP sync " + real.r + ": " + real.stop;
            }
            if (real.r >= syncs.size()) {
                return "END " + real.r + " syncs";
            }
            // The final whistle: StepEndGame set the game finished and cleared the stack. What the
            // replay has left is the server's FUMBBL result upload (FumbblRequestUploadResults'
            // report), no engine step's.
            if (gameState.getGame().getFinished() != null && gameState.getStepStack().size() == 0
                    && gameState.getCurrentStep() == null) {
                return "END game finished at sync " + real.r + " of " + syncs.size();
            }
            carriedNow = real.carry;
            List<Candidate> candidates = candidates(gameState.getGame(), real.r);
            // The game menu's concession (StandardGameMenu :52): the playing coach asks, the server
            // shows the confirm dialog (AbstractStep.handleConcedeGame :257-261). Tried last.
            Game current = gameState.getGame();
            if (current.isConcessionPossible() && current.getFinished() == null
                    && !(current.getDialogParameter() instanceof com.fumbbl.ffb.dialog.DialogConcedeGameParameter)) {
                candidates = new ArrayList<>(candidates);
                candidates.add(new Candidate("concede", "concede", new com.fumbbl.ffb.net.commands.ClientCommandConcedeGame(
                    com.fumbbl.ffb.ConcedeGameStatus.REQUESTED), current.isHomePlaying()));
            }
            if (candidates.isEmpty()) {
                dumpNext(real.r, 10);
                return "NO_DECISION sync " + real.r + ": " + waiting(gameState);
            }
            Candidate pick = null;
            Map<Integer, Integer> pickForced = new HashMap<>();
            boolean chainPush = false;
            boolean carryRest = false;
            boolean skipDialogClose = false;
            List<String> misses = new ArrayList<>();
            List<Object[]> failed = new ArrayList<>();
            for (Candidate c : candidates) {
                Attempt probe = new Attempt(real);
                GameState copy = copy(gameState);
                run(copy, probe, c);
                if (probe.stop == null && probe.r > real.r) {
                    pick = c;
                    break;
                }
                // The rest of a replay sync two commands share: the command sent exactly what the
                // previous one left over (1966030 sync 386: the last placement and the end of
                // setup in one sync).
                if (probe.stop == null && probe.r == real.r && !real.carry.isEmpty() && probe.carry.isEmpty()) {
                    pick = c;
                    carryRest = true;
                    break;
                }
                // The timer set unsynced: nothing was sent, the next command answers this sync.
                if (probe.stop == null && probe.r == real.r && "timerWithCommand".equals(c.kind)
                        && copy.getGame().isTimeoutPossible()) {
                    pick = c;
                    carryRest = true;
                    break;
                }
                // Blood Lust kept (U3.2): the 3.2.0 engine hides no dialog on CLIENT_BLOODLUST_ACTION
                // and, for a kept action, changes nothing (bb2020 StepBloodLust :74-79,
                // BloodLustBehaviour :49-63: no hideDialog), so the command sends no sync; the
                // replay's server closes the dialog in a sync of its own (1874932, 1875437). That
                // close is taken as the command's sync when it is all the sync holds.
                // The same for the Weather Mage's information dialog confirmed (StepWeatherMage
                // :61-64; 1875716 sync 160).
                if (probe.stop == null && probe.r == real.r && onlyDialogClose(real.r)
                        && ("infoConfirm".equals(c.kind) || "bloodlustAction".equals(c.kind)
                        && !((com.fumbbl.ffb.net.commands.ClientCommandBloodlustAction) c.command).isChange())) {
                    pick = c;
                    skipDialogClose = true;
                    break;
                }
                // The first push of a chain: StepPushback only puts the next player's squares up
                // (pushback squares are not compared, drift D2), and the newer server syncs both
                // pushes with the second command (1964366 sync 112). Taken when the copy now
                // pushes another player and nothing the replay lacks was sent.
                if (probe.stop == null && probe.r == real.r && "pushback".equals(c.kind)
                        && pushedNow(copy.getGame()) != null
                        && !pushedNow(copy.getGame()).equals(pushedNow(gameState.getGame()))) {
                    pick = c;
                    chainPush = true;
                    break;
                }
                // The first coach's shoot-out confirm: the step waits for the other's and sends
                // nothing (mixed StepPenaltyShootout :49-59; 1964165 sync 3645).
                if (probe.stop == null && probe.r == real.r && "confirmShootout".equals(c.kind)
                        && copy.getGame().getDialogParameter() instanceof com.fumbbl.ffb.dialog.DialogPenaltyShootoutParameter) {
                    pick = c;
                    chainPush = true;
                    break;
                }
                // A die kept for one target of a Multiple Block while another still waits: Java
                // re-sends the dialog, the newer server sends nothing (the re-send is dropped in
                // settle). Taken when the replay's coming blockChoice report for that target names
                // that die (1965521 file 76: 17990288 die 1).
                if (probe.stop == null && probe.r == real.r && c.command
                        instanceof com.fumbbl.ffb.net.commands.ClientCommandBlockOrReRollChoiceForTarget
                        && ((com.fumbbl.ffb.net.commands.ClientCommandBlockOrReRollChoiceForTarget) c.command).getReRollSource() == null
                        && copy.getGame().getDialogParameter()
                        instanceof com.fumbbl.ffb.dialog.DialogReRollBlockForTargetsPropertiesParameter) {
                    com.fumbbl.ffb.net.commands.ClientCommandBlockOrReRollChoiceForTarget kept =
                        (com.fumbbl.ffb.net.commands.ClientCommandBlockOrReRollChoiceForTarget) c.command;
                    if (replayKeeps(real.r, kept.getTargetId(), kept.getSelectedIndex())
                        && !dieKept(gameState.getGame(), kept.getTargetId())
                        && dieKept(copy.getGame(), kept.getTargetId())) {
                        pick = c;
                        carryRest = true;
                        break;
                    }
                    misses.add(c.label + " -> kept die not taken (replay " + replayKeeps(real.r, kept.getTargetId(), kept.getSelectedIndex())
                        + ", before " + dieKept(gameState.getGame(), kept.getTargetId())
                        + ", after " + dieKept(copy.getGame(), kept.getTargetId()) + ")");
                    dump("miss" + misses.size(), probe);
                    continue;
                }
                misses.add(c.label + " -> " + (probe.stop != null ? probe.stop : "no sync"));
                dump("miss" + misses.size(), probe);
                if (probe.stop != null && !probe.stop.startsWith("exception")) {
                    failed.add(new Object[]{c, probe.alternatives});
                }
            }
            // K1 round: a blitz move whose Foul Appearance roll (one the newer server never makes)
            // failed on the replay's block-time die: retried with a passing die of its own.
            boolean pickFaPass = false;
            for (int f = 0; pick == null && f < candidates.size(); f++) {
                Candidate c = candidates.get(f);
                if (!"move".equals(c.kind)) {
                    continue;
                }
                Attempt probe = new Attempt(real);
                probe.faPass = true;
                run(copy(gameState), probe, c);
                if (probe.stop == null && probe.r > real.r && probe.faPassServed) {
                    pick = c;
                    pickFaPass = true;
                }
            }
            // Second round: the dice may have been served from the wrong report (two injury
            // reports, each with an armour roll). Retry the candidates with one die moved to its
            // next possible value.
            for (int f = 0; pick == null && f < failed.size(); f++) {
                Candidate c = (Candidate) failed.get(f)[0];
                @SuppressWarnings("unchecked")
                Map<Integer, Integer> alts = (Map<Integer, Integer>) failed.get(f)[1];
                int tries = 0;
                retryLog.append(c.label).append(alts).append(' ');
                for (Map.Entry<Integer, Integer> e : alts.entrySet()) {
                    for (int skip = 1; skip < Math.min(e.getValue(), 4) && pick == null && tries < 24; skip++, tries++) {
                        Attempt probe = new Attempt(real);
                        probe.forced.put(e.getKey(), skip);
                        run(copy(gameState), probe, c);
                        if (probe.stop == null && probe.r > real.r) {
                            pick = c;
                            pickForced.putAll(probe.forced);
                        }
                    }
                }
            }
            // Shuffle round: a pick the engine makes with Collections.shuffle, not the dice (bb2025
            // StepThrowARock :103-104 shuffles the targets and takes the first; 1964896). The replay
            // shows only the outcome, so other shuffle seeds are tried; the tape carries the seed.
            Long pickSeed = null;
            int shuffleTries = pick == null ? shuffledPickAhead(real.r) : 0;
            if (shuffleTries > 0) {
                for (Candidate c : candidates) {
                    for (long s = 1; s <= shuffleTries && pick == null; s++) {
                        Attempt probe = new Attempt(real);
                        probe.shuffleSeed = real.r + s * 1_000_003L;
                        run(copy(gameState), probe, c);
                        if (probe.stop == null && probe.r > real.r) {
                            pick = c;
                            pickSeed = probe.shuffleSeed;
                        }
                    }
                    if (pick != null) {
                        break;
                    }
                }
            }
            // Third round: a command whose syncs are part of the replay's (the rest is the next
            // command's); the candidate leaving the least.
            boolean partial = false;
            int partialLeast = -1;
            // FFB_FOLLOW_NO_PARTIAL_AT=<decision n> (the tape command n while the tape runs): no
            // partial pick there, so the follower stops at that decision and dumps its misses (a
            // debugging aid).
            String noPartialAt = System.getenv("FFB_FOLLOW_NO_PARTIAL_AT");
            // "sync:<r>": no partial pick from replay sync r on (the first one there stops).
            boolean noPartial = noPartialAt != null && (noPartialAt.trim().startsWith("sync:")
                ? real.r >= Integer.parseInt(noPartialAt.trim().substring(5))
                : noPartialAt.trim().equals(String.valueOf(decisions)));
            if (pick == null && !noPartial) {
                int least = Integer.MAX_VALUE;
                for (Candidate c : candidates) {
                    Attempt probe = new Attempt(real);
                    probe.allowPartial = true;
                    run(copy(gameState), probe, c);
                    if (probe.stop == null && (probe.r > real.r || probe.fromCarry)) {
                        int left = probe.partialLeft < 0 ? 0 : probe.partialLeft;
                        if (left < least) {
                            least = left;
                            pick = c;
                            partial = true;
                            partialLeast = left;
                        }
                    }
                }
            }
            if (pick == null) {
                dumpNext(real.r, 8);
                return "NO_MATCH sync " + real.r + " (" + waiting(gameState) + "): " + String.join(" | ", misses)
                    + " || retried " + retryLog;
            }
            retryLog.setLength(0);
            // A partial pick leaves replay items for the next commands to carry; the first one
            // is where a later carried-in stop began (R6.1g). partials.txt: one line per pick.
            if (partial) {
                partialLines.append("n=").append(tapeCommands.size()).append(" sync=").append(real.r)
                    .append(" left=").append(partialLeast).append(' ').append(pick.label).append('\n');
            }
            int before = real.r;
            Attempt next = new Attempt(real);
            next.allowPartial = partial;
            next.forced.putAll(pickForced);
            next.faPass = pickFaPass;
            next.shuffleSeed = pickSeed;
            next.record = true;
            real = next;
            String hashBefore = com.fumbbl.ffb.ai.parity.ParityRunner.stateHash(gameState.getGame());
            long diceBefore = diceServed;
            int tapeDiceBefore = tapeDice.length();
            if (!tapeEnded) {
                if (pick.command == null && pick.event == null) {
                    endTape(hashBefore, diceBefore);
                } else {
                    JsonObject line = new JsonObject();
                    if (pick.command != null) {
                        line.add("cmd", pick.command.toJsonValue());
                    } else {
                        line.add("event", pick.event);
                        if (pick.eventData != null) {
                            line.merge(pick.eventData);
                        }
                    }
                    line.add("dice", diceBefore);
                    // every run of a command reseeds the shuffle stream (seedShuffle): the tape
                    // replays reseed it the same way before this command
                    line.add("shuffleSeed", next.shuffleSeed());
                    line.add("hash", hashBefore);
                    line.add("home", pick.home);
                    line.add("n", tapeCommands.size());
                    // FFB_FOLLOW_DUMP_AT=<n>: the state string behind tape line n's hash, to diff
                    // with TapeReplay's java_state_<n>.txt.
                    String dumpAt = System.getenv("FFB_FOLLOW_DUMP_AT");
                    if (outDir != null && dumpAt != null && dumpAt.trim().equals(String.valueOf(tapeCommands.size()))) {
                        try {
                            java.nio.file.Files.write(new java.io.File(outDir, "follow_state_" + tapeCommands.size() + ".txt").toPath(),
                                com.fumbbl.ffb.ai.parity.ParityRunner.stateString(gameState.getGame())
                                    .getBytes(java.nio.charset.StandardCharsets.UTF_8));
                        } catch (java.io.IOException e) {
                            // a debugging aid only
                        }
                    }
                    tapeCommands.add(line.toString());
                }
            }
            run(gameState, real, pick);
            if (real.stop != null && !tapeEnded) {
                // the tape ends before the command that failed for real
                tapeCommands.remove(tapeCommands.size() - 1);
                tapeDice.setLength(tapeDiceBefore);
                diceServed = diceBefore;
                endTape(hashBefore, diceBefore);
            }
            if (real.stop != null) {
                dump("real", real);
                return "STOP sync " + before + " after " + pick.label + " (partial " + partial + ", forced "
                    + pickForced + "): " + real.stop;
            }
            if (skipDialogClose && real.r == before) {
                real.r++; // the replay's own dialog-close sync (Blood Lust kept, above)
            }
            if (shadow != null && shadowFirst == null && real.carry.isEmpty()) {
                shadowCheck(gameState.getGame(), real.r, pick.label, tapeCommands.size());
            }
            decisions++;
            chosen.merge(pick.kind, 1, Integer::sum);
            if ("confirmShootout".equals(pick.kind)) {
                shootoutConfirmed.add(pick.home);
            }
            if (pick.label.startsWith("nominate MVP ")) {
                mvpNominated.add(pick.label.substring("nominate MVP ".length()));
            }
            if (real.stop == null && real.r == before && !chainPush && !carryRest && !real.fromCarry) {
                return "NO_PROGRESS sync " + real.r + " after " + pick.label;
            }
        }
    }

    /**
     * FFB_FOLLOW_SHADOW=1 (a debugging aid): the replay's game, advanced by its own syncs as the
     * replay client advances it. After each decision that leaves no carry, it is advanced to the
     * sync the follower reached, and the first player whose square or state base differs from
     * the followed game is printed once as a SHADOW line: where a wrong path passed the item
     * comparison (1963680: a block the replay never had).
     */
    Game shadow;
    private int shadowAt;
    private String shadowFirst;

    private void shadowCheck(Game game, int r, String label, int tapeLine) {
        while (shadowAt < r && shadowAt < syncs.size()) {
            syncs.get(shadowAt++).getModelChanges().applyTo(shadow, FumbblReplayParser.IGNORE_PLAYER_MARKER);
        }
        for (Player<?> player : game.getPlayers()) {
            Player<?> other = shadow.getPlayerById(player.getId());
            if (other == null) {
                continue;
            }
            FieldCoordinate mine = game.getFieldModel().getPlayerCoordinate(player);
            FieldCoordinate theirs = shadow.getFieldModel().getPlayerCoordinate(other);
            PlayerState myState = game.getFieldModel().getPlayerState(player);
            PlayerState theirState = shadow.getFieldModel().getPlayerState(other);
            int myBase = myState == null ? -1 : myState.getBase();
            int theirBase = theirState == null ? -1 : theirState.getBase();
            if (!java.util.Objects.equals(mine, theirs) || myBase != theirBase) {
                shadowFirst = "SHADOW sync " + r + " after " + label + " (tape line " + tapeLine + "): player "
                    + player.getId() + " followed " + mine + "/" + myBase + ", replay " + theirs + "/" + theirBase;
                System.out.println(shadowFirst);
                return;
            }
        }
    }

    /** What a differing command sent and what the replay has there, one item per line, beside the tape. */
    private void dump(String name, Attempt a) {
        if (outDir == null || a.javaText == null) {
            return;
        }
        try {
            java.nio.file.Files.write(new java.io.File(outDir, name + "_java.txt").toPath(),
                a.javaText.getBytes(java.nio.charset.StandardCharsets.UTF_8));
            java.nio.file.Files.write(new java.io.File(outDir, name + "_replay.txt").toPath(),
                a.replayText.getBytes(java.nio.charset.StandardCharsets.UTF_8));
        } catch (java.io.IOException e) {
            // a debugging aid only
        }
    }

    /**
     * A skill-use dialog's defaultValueKey is a client-setting hint ("dodgeBlockAlways", with a
     * menuProperty this engine's parser drops) the newer server sends; Java 3.2.0 builds the
     * Dodge dialog without one (AbstractDodgingBehaviour :47). Left out on both sides
     * (1966137 file 1413 / 1426; 22 stops of stops25, all from the newest replays).
     */
    static String withoutSkillUseDefaultKey(JsonValue mc) {
        if (!mc.isObject()) {
            return mc.toString();
        }
        JsonObject change = mc.asObject();
        JsonValue value = change.get("modelChangeValue");
        if ("gameSetDialogParameter".equals(change.getString("modelChangeId", null))
            && value != null && value.isObject()
            && "reRollBlockForTargetsProperties".equals(value.asObject().getString("dialogId", null))) {
            // The newer server fills the multiple-block re-roll dialog differently: it numbers
            // the rolls in marking order, preselects a die and leaves reRollProperties empty
            // while offering the re-roll (1965521 file 72-73: a Team ReRoll is used from a
            // dialog listing none). Java 3.2.0 numbers them in roll order with nothing
            // selected and the sources listed (StepBlockRollMultiple :222-235, addReRollData).
            // The dice, the targets and their order stay compared; the choices show in the
            // blockChoice and reRoll reports.
            JsonObject copy = JsonValue.readFrom(mc.toString()).asObject();
            JsonValue rolls = copy.get("modelChangeValue").asObject().get("blockRolls");
            if (rolls != null && rolls.isArray()) {
                // Listed in blockRollId order, the command's target order (the newer server
                // lists them otherwise, 1965521 file 72).
                List<JsonValue> sorted = new ArrayList<>();
                rolls.asArray().forEach(sorted::add);
                sorted.sort(java.util.Comparator.comparingInt(
                    v -> v.isObject() && v.asObject().get("blockRollId") != null && v.asObject().get("blockRollId").isNumber()
                        ? v.asObject().get("blockRollId").asInt() : 0));
                JsonArray ordered = new JsonArray();
                sorted.forEach(ordered::add);
                copy.get("modelChangeValue").asObject().set("blockRolls", ordered);
                rolls = ordered;
                for (JsonValue roll : rolls.asArray()) {
                    if (roll.isObject()) {
                        roll.asObject().set("blockRollId", JsonValue.NULL);
                        roll.asObject().set("selectedIndex", JsonValue.NULL);
                        roll.asObject().set("reRollProperties", JsonValue.NULL);
                    }
                }
            }
            return copy.toString();
        }
        if ("gameSetDialogParameter".equals(change.getString("modelChangeId", null))
            && value != null && value.isObject()
            && "useInducement".equals(value.asObject().getString("dialogId", null))
            && value.asObject().get("inducementTypeArray") != null
            && value.asObject().get("inducementTypeArray").isArray()) {
            // StepInitInducement.findUseableInducements collects the types in a HashSet of
            // InducementType objects (bb2025 :155, bb2020 / bb2016 alike): the array's order
            // follows identity hashes and changes from one JVM to the next (1964222 sync 514:
            // throwARock, wizard against the replay's wizard, throwARock). Compared as a set.
            JsonObject copy = JsonValue.readFrom(mc.toString()).asObject();
            List<String> types = new ArrayList<>();
            copy.get("modelChangeValue").asObject().get("inducementTypeArray").asArray()
                .forEach(v -> types.add(v.toString()));
            java.util.Collections.sort(types);
            JsonArray sorted = new JsonArray();
            types.forEach(t -> sorted.add(JsonValue.readFrom(t)));
            copy.get("modelChangeValue").asObject().set("inducementTypeArray", sorted);
            return copy.toString();
        }
        if (!"gameSetDialogParameter".equals(change.getString("modelChangeId", null))
            || value == null || !value.isObject()
            || !"skillUse".equals(value.asObject().getString("dialogId", null))
            || value.asObject().get("defaultValueKey") == null) {
            return mc.toString();
        }
        JsonObject copy = JsonValue.readFrom(mc.toString()).asObject();
        copy.get("modelChangeValue").asObject().set("defaultValueKey", JsonValue.NULL);
        return copy.toString();
    }

    /** A sync's comparison text as items: each model change, each report, the animation, the sound. */
    static List<String> items(String text) {
        List<String> out = new ArrayList<>();
        JsonObject t = JsonValue.readFrom(text).asObject();
        JsonValue mcl = t.get("modelChangeList");
        if (mcl != null && mcl.isObject() && mcl.asObject().get("modelChangeArray") != null) {
            for (JsonValue mc : mcl.asObject().get("modelChangeArray").asArray()) {
                out.add(withoutSkillUseDefaultKey(mc));
            }
        }
        JsonValue rl = t.get("reportList");
        if (rl != null && rl.isObject() && rl.asObject().get("reports") != null) {
            for (JsonValue rep : rl.asObject().get("reports").asArray()) {
                out.add(rep.toString());
            }
        }
        for (String key : new String[]{"animation", "sound"}) {
            JsonValue v = t.get(key);
            if (v != null && !v.isNull()) {
                out.add(key + ":" + v);
            }
        }
        return out;
    }

    /** The replay's next syncs, for a waiting state the follower has no candidates for. */
    private void dumpNext(int from, int n) {
        if (outDir == null) {
            return;
        }
        StringBuilder sb = new StringBuilder();
        for (int k = from; k < Math.min(from + n, texts.size()); k++) {
            sb.append("== sync ").append(k).append('\n').append(lines(texts.get(k)));
        }
        try {
            java.nio.file.Files.write(new java.io.File(outDir, "next.txt").toPath(),
                sb.toString().getBytes(java.nio.charset.StandardCharsets.UTF_8));
        } catch (java.io.IOException e) {
            // a debugging aid only
        }
    }

    /** The player the unlocked pushback squares on the field push (the occupant of their origin),
     *  or null when none are up. */
    private static String pushedNow(Game game) {
        if (game.getFieldModel().getPushbackSquares() == null) {
            return null;
        }
        for (com.fumbbl.ffb.PushbackSquare square : game.getFieldModel().getPushbackSquares()) {
            if (square.isLocked() || square.getCoordinate() == null) {
                continue;
            }
            FieldCoordinate origin = pushOrigin(square.getCoordinate(), square.getDirection());
            Player<?> pushed = origin != null ? game.getFieldModel().getPlayer(origin) : null;
            if (pushed != null) {
                return pushed.getId();
            }
        }
        return null;
    }

    /** The square a push onto `to` in `direction` comes from (as ParityRunner.pushOrigin). */
    private static FieldCoordinate pushOrigin(FieldCoordinate to, com.fumbbl.ffb.Direction direction) {
        if (to == null || direction == null) return null;
        switch (direction) {
            case NORTH:     return to.add(0, 1);
            case NORTHEAST: return to.add(-1, 1);
            case EAST:      return to.add(-1, 0);
            case SOUTHEAST: return to.add(-1, -1);
            case SOUTH:     return to.add(0, -1);
            case SOUTHWEST: return to.add(1, -1);
            case WEST:      return to.add(1, 0);
            case NORTHWEST: return to.add(1, 1);
            default:        return null;
        }
    }

    private static String lines(String text) {
        return text.replace("},{", "},\n{") + "\n";
    }

    /**
     * Collections.shuffle's static Random is shared by every run: probes moved it, so the real
     * run of a probed command could shuffle differently (1887698 sync 157 passed as a probe and
     * failed for real). Each run of a command starts it from the sync the command starts at.
     */
    private static void seedShuffle(long seed) {
        try {
            java.lang.reflect.Field f = java.util.Collections.class.getDeclaredField("r");
            f.setAccessible(true);
            f.set(null, new java.util.Random(seed ^ 0x5EEDC0113C7104L));
        } catch (ReflectiveOperationException | RuntimeException e) {
            throw new IllegalStateException("Collections shuffle RNG not reachable (--add-opens java.base/java.util=ALL-UNNAMED)", e);
        }
    }

    private void run(GameState gs, Attempt attempt, Candidate c) {
        seedShuffle(attempt.shuffleSeed());
        attempt.gs = gs;
        attempt.moveCommand = "move".equals(c.kind);
        attempt.javaAskedSidestep = gs.getGame().getDialogParameter() instanceof com.fumbbl.ffb.dialog.DialogSkillUseParameter
            && ((com.fumbbl.ffb.dialog.DialogSkillUseParameter) gs.getGame().getDialogParameter()).getSkill() != null
            && "Sidestep".equals(((com.fumbbl.ffb.dialog.DialogSkillUseParameter) gs.getGame().getDialogParameter()).getSkill().getName());
        server.getFortuna().setDelegate(attempt);
        HeadlessFantasyFootballServer.SYNC_LISTENER = attempt::onSync;
        try {
            if (c.action != null) {
                c.action.accept(gs);
            } else {
                MatchRunner.injectForTeam(gs, c.command, c.home);
            }
        } catch (RuntimeException e) {
            if (attempt.stop == null) {
                // the first frames name the throwing class (a debugging aid)
                StringBuilder at = new StringBuilder();
                StackTraceElement[] trace = e.getStackTrace();
                for (int i = 0; i < Math.min(4, trace.length); i++) {
                    at.append(i == 0 ? " at " : " < ").append(trace[i].getFileName()).append(':').append(trace[i].getLineNumber());
                }
                attempt.stop = "exception " + e + at;
            }
        } catch (Runaway | StackOverflowError e) {
            attempt.stop = "runaway: the step loop did not settle (" + e.getClass().getSimpleName() + ")";
            attempt.javaItems.clear();
        } finally {
            HeadlessFantasyFootballServer.SYNC_LISTENER = null;
        }
        attempt.settle();
    }

    /** More syncs than any one replay command produces: the step loop runs without end. */
    static final int RUNAWAY_SYNCS = 2000;
    /** More dice than any one replay command asks for. */
    static final int RUNAWAY_DICE = 5000;

    /** An Error, so no step or server catch of RuntimeException swallows it. */
    static final class Runaway extends Error {
        Runaway() {
            super("runaway", null, false, false);
        }
    }

    GameState copy(GameState gs) {
        GameState copy = new GameState(server);
        JsonObject json = gs.toJsonValue(false, 0);
        // Java cannot read back an InjuryTypeServer: InjuryTypeServerFactory.serverType (:72-74)
        // calls getTypeParameters()[0] on concrete classes that declare none, so initFrom of a
        // SteadyFootingContext or StepFallDown holding one throws (1887698: "Index 0 out of
        // bounds"). The key is dropped here and copyDeep carries the object across.
        stripInjuryTypeServer(json);
        copy.initFrom(gs.getGame().getRules(), json);
        copy.setStatus(GameStatus.ACTIVE);
        copySquareOrder(gs.getGame().getFieldModel(), copy.getGame().getFieldModel());
        mutableChomps(copy.getGame().getFieldModel());
        UtilSkillBehaviours.registerBehaviours(copy.getGame(), server.getDebugLog());
        copyUnserialized(gs.getGame().getActingPlayer(), copy.getGame().getActingPlayer());
        // Steps leave fields out of their JSON too (StepGoForIt.toJsonValue :288-296 has no
        // fBallandChainGfi, so a copied blitz charged its after-block GO_FOR_IT a square).
        com.fumbbl.ffb.server.step.IStep[] from = gs.getStepStack().toArray();
        com.fumbbl.ffb.server.step.IStep[] to = copy.getStepStack().toArray();
        if (from.length != to.length) {
            throw new IllegalStateException("step stack copy: " + from.length + " steps became " + to.length);
        }
        for (int i = 0; i < from.length; i++) {
            copyUnserialized(from[i], to[i]);
        }
        if (gs.getCurrentStep() != null && copy.getCurrentStep() != null) {
            copyUnserialized(gs.getCurrentStep(), copy.getCurrentStep());
        }
        return copy;
    }

    /**
     * FieldModel.fPlayerIdByCoordinate is transient: initFrom rebuilds it in player-data order
     * (:1236-1254), so on a square two players share getPlayer no longer returns the one who
     * arrived last, and the copy counts assists, tackle zones and targets differently (1887699:
     * a 2-die block rolled 1 die on the copy). The original's per-square order is restored.
     */
    /**
     * JsonStringListMapOption.getFrom (:28) reads FieldModel.chomped back as Arrays.asList, a
     * fixed-size list, so removeChomp (FieldModel :1001) on a copied game throws
     * UnsupportedOperationException (1965762 follower sync 2215: a push away from a chomper).
     * A live Java game never round-trips through JSON; the lists are made ArrayLists again.
     */
    @SuppressWarnings("unchecked")
    private static void mutableChomps(com.fumbbl.ffb.model.FieldModel to) {
        try {
            java.lang.reflect.Field f = com.fumbbl.ffb.model.FieldModel.class.getDeclaredField("chomped");
            f.setAccessible(true);
            Map<String, List<String>> m = (Map<String, List<String>>) f.get(to);
            m.replaceAll((k, v) -> v == null ? null : new java.util.ArrayList<>(v));
        } catch (ReflectiveOperationException e) {
            throw new IllegalStateException("FieldModel.chomped not reachable", e);
        }
    }

    @SuppressWarnings("unchecked")
    private static void copySquareOrder(com.fumbbl.ffb.model.FieldModel from, com.fumbbl.ffb.model.FieldModel to) {
        try {
            java.lang.reflect.Field f = com.fumbbl.ffb.model.FieldModel.class.getDeclaredField("fPlayerIdByCoordinate");
            f.setAccessible(true);
            Map<FieldCoordinate, List<String>> a = (Map<FieldCoordinate, List<String>>) f.get(from);
            Map<FieldCoordinate, List<String>> b = (Map<FieldCoordinate, List<String>>) f.get(to);
            for (Map.Entry<FieldCoordinate, List<String>> e : a.entrySet()) {
                List<String> target = b.get(e.getKey());
                if (e.getValue().size() > 1 && target != null && target.size() == e.getValue().size()) {
                    target.clear();
                    target.addAll(e.getValue());
                }
            }
        } catch (ReflectiveOperationException e) {
            throw new IllegalStateException("FieldModel.fPlayerIdByCoordinate not reachable", e);
        }
    }

    /**
     * The special block the replay's next syncs show, as ClientCommandBlock's flags (usingStab,
     * usingChainsaw, usingVomit, usingBreatheFire, usingChomp), or null for a plain block: read
     * from the sounds and the injury types / report ids of the next 6 syncs, up to a block roll.
     */
    boolean[] blockKind(int r) {
        // Up to this block's end: a Rush, its re-roll and a Dump-Off can come first (1965025: the
        // Stab shows 12 syncs on); a block roll or the next activation ends the search.
        for (int k = r; k < Math.min(r + 20, texts.size()); k++) {
            String t = texts.get(k);
            if (t == null) {
                continue;
            }
            if (t.contains("\"reportId\":\"blockRoll\"")) {
                return null;
            }
            if (k > r && t.contains("\"modelChangeId\":\"actingPlayerSetPlayerId\"")) {
                return null;
            }
            if (t.contains("\"sound\":\"stab\"") || t.contains("\"injuryType\":\"stab\"")) {
                return new boolean[]{true, false, false, false, false};
            }
            if (t.contains("\"injuryType\":\"chainsaw\"") || t.contains("\"reportId\":\"chainsawRoll\"")) {
                return new boolean[]{false, true, false, false, false};
            }
            if (t.contains("\"reportId\":\"projectileVomit\"") || t.contains("\"injuryType\":\"projectileVomit\"")) {
                return new boolean[]{false, false, true, false, false};
            }
            if (t.contains("\"reportId\":\"breatheFire\"") || t.contains("\"injuryType\":\"breatheFire\"")) {
                return new boolean[]{false, false, false, true, false};
            }
            if (t.contains("\"reportId\":\"chompRoll\"")) {
                return new boolean[]{false, false, false, false, true};
            }
        }
        return null;
    }

    /** Drops "injuryType" from SteadyFootingContext (it has "deferredCommands") and StepFallDown JSON. */
    private static void stripInjuryTypeServer(JsonValue value) {
        if (value == null) {
            return;
        }
        if (value.isArray()) {
            for (JsonValue v : value.asArray()) {
                stripInjuryTypeServer(v);
            }
            return;
        }
        if (!value.isObject()) {
            return;
        }
        JsonObject o = value.asObject();
        JsonValue stepId = o.get("stepId");
        boolean fallDown = stepId != null && stepId.isString() && "fallDown".equals(stepId.asString());
        if ((o.get("deferredCommands") != null || fallDown) && o.get("injuryType") != null && o.get("injuryType").isString()) {
            o.remove("injuryType");
        }
        for (JsonObject.Member m : o) {
            stripInjuryTypeServer(m.getValue());
        }
    }

    /** Value types shared safely between a game and its copy. */
    private static final java.util.Set<Class<?>> IMMUTABLE = new java.util.HashSet<>(java.util.Arrays.asList(
        Boolean.class, Integer.class, Long.class, Double.class, FieldCoordinate.class,
        com.fumbbl.ffb.PlayerState.class, com.fumbbl.ffb.PlayerAction.class, com.fumbbl.ffb.ReRolledAction.class,
        com.fumbbl.ffb.ReRollSource.class));

    /**
     * ActingPlayer.toJsonValue leaves out strength, dodging, jumping, hasJumped, wasProne, forgone and
     * more, so the JSON copy alone would not be the same game (a deselect on a copy sent no
     * actingPlayerSetStrength). The plain fields are copied as they are, without notifying.
     */
    private static void copyUnserialized(Object from, Object to) {
        if (from.getClass() != to.getClass()) {
            throw new IllegalStateException("copy: " + from.getClass().getSimpleName() + " became " + to.getClass().getSimpleName());
        }
        copyDeep(from, to, 0);
    }

    /**
     * Plain fields are copied; objects a step owns (InjuryResult, InjuryContext -- whose JSON has no
     * fSufferedInjury, so a copied apothecary step skipped InjuryResult.applyTo's stats and blood
     * spot -- and lists of them) are walked into, never replaced; shared model objects are left alone.
     */
    private static void copyDeep(Object from, Object to, int depth) {
        if (depth > 5) {
            return;
        }
        for (Class<?> c = from.getClass(); c != null && c != Object.class; c = c.getSuperclass()) {
            for (java.lang.reflect.Field f : c.getDeclaredFields()) {
                int mod = f.getModifiers();
                if (java.lang.reflect.Modifier.isStatic(mod)) {
                    continue;
                }
                Class<?> t = f.getType();
                try {
                    f.setAccessible(true);
                    boolean plain = t.isPrimitive() || t == String.class || t.isEnum() || IMMUTABLE.contains(t);
                    if (plain) {
                        if (!java.lang.reflect.Modifier.isFinal(mod)) {
                            f.set(to, f.get(from));
                        }
                        continue;
                    }
                    Object fv = f.get(from);
                    Object tv = f.get(to);
                    // An InjuryTypeServer the JSON could not carry (stripInjuryTypeServer): a clone,
                    // never the same object -- it owns an InjuryContext the injury rolls fill
                    // (InjuryTypeServer :23, :27), so a shared one let a probe's armour roll stand
                    // in the real game (1964114 cmd 1529: the tape rolled armour 3+2, the follow
                    // had the probe's 3+6).
                    if (fv instanceof com.fumbbl.ffb.server.injury.injuryType.InjuryTypeServer && tv == null
                        && !java.lang.reflect.Modifier.isFinal(mod)) {
                        f.set(to, shallowClone(fv));
                        continue;
                    }
                    if (fv == null || tv == null || fv == tv) {
                        continue;
                    }
                    if (fv instanceof List && tv instanceof List && ((List<?>) fv).size() == ((List<?>) tv).size()) {
                        for (int i = 0; i < ((List<?>) fv).size(); i++) {
                            Object a = ((List<?>) fv).get(i);
                            Object b = ((List<?>) tv).get(i);
                            if (a != null && b != null && a.getClass() == b.getClass() && owned(a.getClass())) {
                                copyDeep(a, b, depth + 1);
                            }
                        }
                    } else if (fv instanceof List && tv instanceof List && fv.getClass() == tv.getClass()
                        && valueList((List<?>) fv)) {
                        // A list the JSON leaves out entirely (StepPushback.StepState.pushbackStack: a
                        // chain push's first Pushback waits there for the second; 1887698 sync 407)
                        // comes back empty: refill it with the same value objects.
                        @SuppressWarnings("unchecked") List<Object> target = (List<Object>) tv;
                        target.clear();
                        target.addAll((List<?>) fv);
                    } else if (fv.getClass() == tv.getClass() && owned(fv.getClass())) {
                        copyDeep(fv, tv, depth + 1);
                    }
                } catch (IllegalAccessException | RuntimeException e) {
                    // a field the JVM keeps closed is left as the JSON copy has it
                }
            }
        }
    }

    /**
     * A field-by-field copy of an object no JSON carries: its InjuryContext cloned the same way,
     * its collections and maps copied (same class), everything else shared (types, model objects).
     */
    static Object shallowClone(Object o) {
        try {
            java.lang.reflect.Field uf = Class.forName("sun.misc.Unsafe").getDeclaredField("theUnsafe");
            uf.setAccessible(true);
            Object unsafe = uf.get(null);
            Object c = unsafe.getClass().getMethod("allocateInstance", Class.class).invoke(unsafe, o.getClass());
            for (Class<?> k = o.getClass(); k != null && k != Object.class; k = k.getSuperclass()) {
                for (java.lang.reflect.Field f : k.getDeclaredFields()) {
                    if (java.lang.reflect.Modifier.isStatic(f.getModifiers())) {
                        continue;
                    }
                    f.setAccessible(true);
                    Object v = f.get(o);
                    if (v instanceof com.fumbbl.ffb.injury.context.InjuryContext) {
                        v = shallowClone(v);
                    } else if (v instanceof java.util.Collection || v instanceof Map) {
                        try {
                            v = v.getClass().getConstructor(v instanceof Map ? Map.class : java.util.Collection.class)
                                .newInstance(v);
                        } catch (ReflectiveOperationException e) {
                            // an unmodifiable view has no copy constructor: nothing adds to it
                        }
                    }
                    f.set(c, v);
                }
            }
            return c;
        } catch (ReflectiveOperationException e) {
            throw new IllegalStateException("clone " + o.getClass().getSimpleName() + ": " + e, e);
        }
    }

    /** A list of values only (immutable values or step-owned value objects, never model objects). */
    private static boolean valueList(List<?> list) {
        for (Object o : list) {
            if (o != null && !IMMUTABLE.contains(o.getClass()) && !(o instanceof String) && !owned(o.getClass())) {
                return false;
            }
        }
        return true;
    }

    /** A value object of the engine a step may own; not the shared game, its players and teams. */
    private static boolean owned(Class<?> c) {
        String n = c.getName();
        return n.startsWith("com.fumbbl.ffb.") && !Game.class.isAssignableFrom(c) && !GameState.class.isAssignableFrom(c)
            && !Player.class.isAssignableFrom(c) && !Team.class.isAssignableFrom(c)
            && !com.fumbbl.ffb.model.FieldModel.class.isAssignableFrom(c)
            && !com.fumbbl.ffb.model.ActingPlayer.class.isAssignableFrom(c)
            && !n.startsWith("com.fumbbl.ffb.server.FantasyFootballServer") && !n.contains(".factory.")
            && !n.contains("Factory") && !n.contains("Mechanic") && !n.contains("Rules");
    }

    static final class Candidate {
        final String kind;
        final String label;
        final ClientCommand command;
        final boolean home;
        /** Instead of a command: what the server does for a command it answers from its database. */
        final java.util.function.Consumer<GameState> action;
        /** An action both tape replayers know by this name (a tape "event" line), else null. */
        final String event;
        /** The event's fields, written into its tape line next to "event", else null. */
        final JsonObject eventData;

        Candidate(String kind, String label, ClientCommand command, boolean home) {
            this.kind = kind;
            this.label = label + (home ? "@home" : "@away");
            this.command = command;
            this.home = home;
            this.action = null;
            this.event = null;
            this.eventData = null;
        }

        Candidate(String kind, String label, boolean home, java.util.function.Consumer<GameState> action) {
            this(kind, label, home, action, null);
        }

        Candidate(String kind, String label, boolean home, java.util.function.Consumer<GameState> action, String event) {
            this(kind, label, home, action, event, null);
        }

        Candidate(String kind, String label, boolean home, java.util.function.Consumer<GameState> action, String event,
                  JsonObject eventData) {
            this.kind = kind;
            this.label = label + (home ? "@home" : "@away");
            this.command = null;
            this.home = home;
            this.action = action;
            this.event = event;
            this.eventData = eventData;
        }
    }

    /** The tape event of the turn timer running out (TapeReplay.applyEvent, Rust tape::apply_event). */
    static final String EVENT_TIMEOUT_POSSIBLE = "timeoutPossible";

    /**
     * The tape event of a saved setup loaded (CLIENT_TEAM_SETUP_LOAD answered from the database):
     * the line carries the setup as TeamSetup.toJsonValue under "setup" (TapeReplay.applyEvent,
     * Rust tape::apply_event).
     */
    static final String EVENT_SETUP_LOAD = "setupLoad";

    /**
     * ServerGameTimeTask :25-30: the wall clock passes the turn time, UtilServerTimer.syncTime :36-38
     * sets the timeout possible, and the game model is synced with the whistle. No coach sends it.
     */
    static void timeoutPossible(GameState gs) {
        gs.getGame().setTimeoutPossible(true);
        com.fumbbl.ffb.server.util.UtilServerGame.syncGameModel(gs, null, null, com.fumbbl.ffb.SoundId.WHISTLE);
    }

    /**
     * The same without the whistle: the newer server's timer sync sometimes carries no sound
     * (1964635 sync 2788; 1964763 sync 209 has it). The sound is output only; the tape event is
     * the same.
     */
    static void timeoutPossibleSilent(GameState gs) {
        gs.getGame().setTimeoutPossible(true);
        com.fumbbl.ffb.server.util.UtilServerGame.syncGameModel(gs, null, null, null);
    }

    /**
     * The timer without a sync of its own: Game.setTimeoutPossible's model change waits in the
     * game's change list and goes out with the next command's sync. The tape event is the same.
     */
    static void timeoutPossibleUnsynced(GameState gs) {
        gs.getGame().setTimeoutPossible(true);
    }

    /**
     * CLIENT_TEAM_SETUP_LOAD (StepSetup, every edition: {@code UtilServerSetup.loadTeamSetup} then
     * SKIP_STEP, and GameState.executeStep syncs the step): the setup comes from the server's
     * database, which the headless server does not have, so it is the setup the replay shows,
     * applied as loadTeamSetup :40-43 applies it.
     */
    static void loadTeamSetup(GameState gs, com.fumbbl.ffb.TeamSetup setup) {
        setup.applyTo(gs.getGame());
        com.fumbbl.ffb.util.UtilBox.refreshBoxes(gs.getGame());
        com.fumbbl.ffb.server.util.UtilServerGame.syncGameModel(gs, null, null, null);
    }

    /** What the replay's syncs left over for the next command (the real attempt's carry). */
    Map<String, Integer> carriedNow = new HashMap<>();

    /** The commands that may have led to the replay's sync {@code r} from the waiting state. */
    List<Candidate> candidates(Game game, int r) {
        List<Candidate> out = new ArrayList<>();
        Object dialog = game.getDialogParameter();
        ServerCommandModelSync next = syncs.get(r);
        boolean owner = dialog != null && dialogOwnerIsHome(game, dialog);
        if (game.isTimeoutPossible() && items.get(r).stream().anyMatch(i -> i.contains("\"reportId\":\"timeoutEnforced\""))) {
            // A coach enforced the timeout (1965689 sync 54, the Blitz! turn): CLIENT_ILLEGAL_PROCEDURE,
            // which any step takes while the timeout is possible (AbstractStep.handleIllegalProcedure
            // :287-300: ReportTimeoutEnforced(coach), timeoutEnforced, not possible, whistle).
            for (boolean home : new boolean[]{!game.isHomePlaying(), game.isHomePlaying()}) {
                out.add(new Candidate("timer", "enforce timeout",
                    new com.fumbbl.ffb.net.commands.ClientCommandIllegalProcedure(), home));
            }
            return out;
        }
        if (!game.isTimeoutPossible()) {
            for (ModelChange change : next.getModelChanges().getChanges()) {
                if (change.getChangeId() == ModelChangeId.GAME_SET_TIMEOUT_POSSIBLE && Boolean.TRUE.equals(change.getValue())) {
                    // the turn timer ran out (1964763 sync 209): the clock, not a coach
                    out.add(new Candidate("timer", "turn time out", game.isHomePlaying(),
                        ReplayFollow::timeoutPossible, EVENT_TIMEOUT_POSSIBLE));
                    out.add(new Candidate("timer", "turn time out (no whistle)", game.isHomePlaying(),
                        ReplayFollow::timeoutPossibleSilent, EVENT_TIMEOUT_POSSIBLE));
                    // The timer's change flushed with a coach's command in one sync (1963990 sync
                    // 2958: a block selection and the timeout): set unsynced, the command answers
                    // the same sync next.
                    if (items.get(r).stream().anyMatch(i -> !i.startsWith("sound:") && !i.contains("gameSetTimeoutPossible"))) {
                        out.add(new Candidate("timerWithCommand", "turn time out (with the next command)", game.isHomePlaying(),
                            ReplayFollow::timeoutPossibleUnsynced, EVENT_TIMEOUT_POSSIBLE));
                    }
                    return out;
                }
            }
        }
        if (dialog instanceof DialogCoinChoiceParameter) {
            for (boolean home : new boolean[]{owner, !owner}) {
                out.add(new Candidate("coinChoice", "heads", new ClientCommandCoinChoice(true), home));
                out.add(new Candidate("coinChoice", "tails", new ClientCommandCoinChoice(false), home));
            }
            return out;
        }
        if (dialog instanceof DialogReceiveChoiceParameter) {
            for (boolean home : new boolean[]{owner, !owner}) {
                out.add(new Candidate("receiveChoice", "receive", new ClientCommandReceiveChoice(true), home));
                out.add(new Candidate("receiveChoice", "kick", new ClientCommandReceiveChoice(false), home));
            }
            return out;
        }
        if (dialog != null) {
            // A dialog's answers first; the turn mode's commands stay possible (Solid Defence keeps
            // its player-choice dialog up while the coach places players).
            dialogCandidates(game, dialog, out);
        }
        TurnMode turnMode = game.getTurnMode();
        // StepSetup and bb2025 StepApplyKickoffResult :168-190: players are placed one
        // CLIENT_SETUP_PLAYER at a time and CLIENT_END_TURN ends it (Solid Defence reads its map).
        // Swarming takes the same two commands (bb2025 StepSwarming :79-85; 1965689 sync 38).
        if (turnMode == TurnMode.SETUP || turnMode == TurnMode.QUICK_SNAP || turnMode == TurnMode.SOLID_DEFENCE
            || turnMode == TurnMode.HIGH_KICK || turnMode == TurnMode.SWARMING) {
            boolean home = game.isHomePlaying();
            // A placement a partial pick left over: the replay's server synced two placements and
            // the end of the setup at once (1963617 sync 1123), so the second is in the carry.
            for (String item : carriedNow.keySet()) {
                if (!item.contains("\"fieldModelSetPlayerCoordinate\"")) {
                    continue;
                }
                JsonObject mc = JsonValue.readFrom(item).asObject();
                JsonValue v = mc.get("modelChangeValue");
                if (v == null || !v.isArray() || v.asArray().size() != 2 || !mc.get("modelChangeKey").isString()) {
                    continue;
                }
                FieldCoordinate c = new FieldCoordinate(v.asArray().get(0).asInt(), v.asArray().get(1).asInt());
                String playerId = mc.get("modelChangeKey").asString();
                out.add(new Candidate("setupPlayer", "setup " + playerId + " " + c + " (carried)",
                    new ClientCommandSetupPlayer(playerId, home ? c : c.transform()), home));
            }
            List<ModelChange> resent = new ArrayList<>();
            for (ModelChange change : next.getModelChanges().getChanges()) {
                if (change.getChangeId() == ModelChangeId.FIELD_MODEL_SET_PLAYER_COORDINATE) {
                    FieldCoordinate c = (FieldCoordinate) change.getValue();
                    out.add(new Candidate("setupPlayer", "setup " + change.getKey() + " " + c,
                        new ClientCommandSetupPlayer(change.getKey(), home ? c : c.transform()), home));
                    resent.add(change);
                }
            }
            // A player dropped on an occupied square: UtilServerSetup.setupPlayer :135-141 moves
            // nothing and re-sends the dropped player's position, then the occupant's (1964833
            // sync 20). The command named the occupant's square.
            if (resent.size() == 2) {
                FieldCoordinate occupied = (FieldCoordinate) resent.get(1).getValue();
                out.add(new Candidate("setupPlayer", "setup " + resent.get(0).getKey() + " onto occupied " + occupied,
                    new ClientCommandSetupPlayer(resent.get(0).getKey(), home ? occupied : occupied.transform()), home));
            }
            // The team's squares once the replay's next sync is applied: the saved setup a
            // CLIENT_TEAM_SETUP_LOAD loaded (all players placed in one sync).
            Team team = home ? game.getTeamHome() : game.getTeamAway();
            Map<String, FieldCoordinate> after = new HashMap<>();
            for (Player<?> p : team.getPlayers()) {
                FieldCoordinate c = game.getFieldModel().getPlayerCoordinate(p);
                if (c != null) {
                    after.put(p.getId(), c);
                }
            }
            int placed = 0;
            for (ModelChange change : next.getModelChanges().getChanges()) {
                if (change.getChangeId() == ModelChangeId.FIELD_MODEL_SET_PLAYER_COORDINATE && after.containsKey(change.getKey())) {
                    after.put(change.getKey(), (FieldCoordinate) change.getValue());
                    placed++;
                }
            }
            // The coach's map is the squares as they are: a square changed in the end sync is the
            // server re-packing the box afterwards (refreshBoxes, after gameSetHomePlaying).
            Map<String, FieldCoordinate> at = new HashMap<>();
            for (Player<?> p : team.getPlayers()) {
                FieldCoordinate c = game.getFieldModel().getPlayerCoordinate(p);
                if (c != null) {
                    at.put(p.getId(), home ? c : c.transform());
                }
            }
            out.add(new Candidate("endSetup", "end " + turnMode.getName(), new ClientCommandEndTurn(turnMode, at), home));
            // The end command carries the client's squares and StepSetup applies them first
            // (bb2025 StepSetup :71-73 setPlayerCoordinates). A client whose view differs moves a
            // player in the end sync itself, also when the setup is then refused (1964306 file
            // sync 70: 18102183 to [16,7] beside a setupError dialog).
            Map<String, FieldCoordinate> client = new HashMap<>(at);
            boolean moved = false;
            for (Map.Entry<String, FieldCoordinate> e : after.entrySet()) {
                FieldCoordinate c = e.getValue();
                if (!c.isBoxCoordinate() && !c.equals(game.getFieldModel().getPlayerCoordinate(game.getPlayerById(e.getKey())))) {
                    client.put(e.getKey(), home ? c : c.transform());
                    moved = true;
                }
            }
            if (moved) {
                out.add(new Candidate("endSetup", "end " + turnMode.getName() + " (client squares)", new ClientCommandEndTurn(turnMode, client), home));
            }
            if (turnMode == TurnMode.SETUP && placed > 1) {
                com.fumbbl.ffb.TeamSetup setup = new com.fumbbl.ffb.TeamSetup();
                setup.setTeamId(team.getId());
                setup.setName("replay");
                for (Player<?> p : team.getPlayers()) {
                    FieldCoordinate c = after.get(p.getId());
                    if (c != null && com.fumbbl.ffb.FieldCoordinateBounds.FIELD.isInBounds(c)) {
                        setup.addCoordinate(home ? c : c.transform(), p.getNr());
                    }
                }
                out.add(new Candidate("setupLoad", "load setup", home, gs -> loadTeamSetup(gs, setup),
                    EVENT_SETUP_LOAD, new JsonObject().add("setup", setup.toJsonValue())));
            }
            return out;
        }
        if (turnMode == TurnMode.KICKOFF) {
            // The kick's own square is in no sync: the scatter step's sync carries the landing square
            // and its report the direction and distance, so the target is walked back from there.
            boolean home = game.isHomePlaying();
            for (int k = r; k < Math.min(r + 3, syncs.size()); k++) {
                for (JsonValue rv : reports(syncs.get(k))) {
                    JsonObject report = rv.asObject();
                    if (!"kickoffScatter".equals(report.getString("reportId", ""))) {
                        continue;
                    }
                    JsonArray end = report.get("ballCoordinateEnd").asArray();
                    int[] d = delta(report.getString("scatterDirection", ""));
                    int dist = report.getInt("rollScatterDistance", 0);
                    FieldCoordinate c = new FieldCoordinate(end.get(0).asInt() - d[0] * dist, end.get(1).asInt() - d[1] * dist);
                    out.add(new Candidate("kickoff", "kick " + c, new ClientCommandKickoff(home ? c : c.transform()), home));
                    return out;
                }
            }
            return out;
        }
        if (turnMode == TurnMode.TOUCHBACK) {
            // StepTouchback: the ball goes to the chosen player's square (the next sync shows it).
            for (ModelChange change : next.getModelChanges().getChanges()) {
                if (change.getChangeId() == ModelChangeId.FIELD_MODEL_SET_BALL_COORDINATE && change.getValue() != null) {
                    FieldCoordinate c = (FieldCoordinate) change.getValue();
                    for (boolean home : new boolean[]{!game.isHomePlaying(), game.isHomePlaying()}) {
                        out.add(new Candidate("touchback", "touchback " + c,
                            new com.fumbbl.ffb.net.commands.ClientCommandTouchback(home ? c : c.transform()), home));
                    }
                }
            }
            return out;
        }
        turnCandidates(game, r, out);
        return out;
    }

    /**
     * The coach a dialog addresses, by the client's dialog handlers (as the Rust server's
     * bot::addressee): follow-up -> the acting player's coach; touchback -> the receiving coach;
     * else the choosing team, the team, the named player's coach; else the acting team.
     */
    static boolean dialogOwnerIsHome(Game game, Object dialog) {
        if (dialog instanceof com.fumbbl.ffb.dialog.DialogFollowupChoiceParameter && game.getActingPlayer().getPlayer() != null) {
            return game.getTeamHome().hasPlayer(game.getActingPlayer().getPlayer());
        }
        if (dialog instanceof com.fumbbl.ffb.dialog.DialogTouchbackParameter) {
            return !game.isHomePlaying();
        }
        for (String getter : new String[]{"getChoosingTeamId", "getTeamId"}) {
            try {
                Object id = dialog.getClass().getMethod(getter).invoke(dialog);
                if (id != null) {
                    return id.equals(game.getTeamHome().getId());
                }
            } catch (ReflectiveOperationException e) {
                // no such getter
            }
        }
        try {
            Object id = dialog.getClass().getMethod("getPlayerId").invoke(dialog);
            if (id != null && game.getPlayerById((String) id) != null) {
                return game.getTeamHome().hasPlayer(game.getPlayerById((String) id));
            }
        } catch (ReflectiveOperationException e) {
            // no such getter
        }
        return game.isHomePlaying();
    }

    /** The answers a dialog allows; the probes keep the one the replay shows. */
    private void dialogCandidates(Game game, Object dialog, List<Candidate> out) {
        // The dialog's own coach first: many steps take an answer from either coach, the tape
        // should carry the one a client sends (the Rust server takes the addressee's only).
        boolean owner = dialogOwnerIsHome(game, dialog);
        boolean[] sides = {owner, !owner};
        // Bloodlust's action dialog (bb2025 BloodLustBehaviour :120): keep the action or change
        // it (StepBloodLust :69-74, CLIENT_BLOODLUST_ACTION; 1965971 sync 1577).
        if (dialog instanceof com.fumbbl.ffb.dialog.DialogBloodlustActionParameter) {
            for (boolean home : sides) {
                out.add(new Candidate("bloodlustAction", "bloodlust keep action",
                    new com.fumbbl.ffb.net.commands.ClientCommandBloodlustAction(false), home));
                out.add(new Candidate("bloodlustAction", "bloodlust change action",
                    new com.fumbbl.ffb.net.commands.ClientCommandBloodlustAction(true), home));
            }
        }
        // U3.2: the Intensive Training prayer's (and Wisdom of the White Dwarf's) skill choice
        // (IntensiveTrainingHandler :39-40, DialogSelectSkillHandler :52 sends
        // CLIENT_SKILL_SELECTION with the player and one skill): one candidate per offered skill
        // (1875252 sync 1555: "gains Guard").
        if (dialog instanceof com.fumbbl.ffb.dialog.DialogSelectSkillParameter) {
            com.fumbbl.ffb.dialog.DialogSelectSkillParameter ssp = (com.fumbbl.ffb.dialog.DialogSelectSkillParameter) dialog;
            if (ssp.getSkills() != null) {
                for (boolean home : sides) {
                    for (com.fumbbl.ffb.model.skill.Skill s : ssp.getSkills()) {
                        out.add(new Candidate("skillSelection", "select skill " + s.getName(),
                            new com.fumbbl.ffb.net.commands.ClientCommandSkillSelection(ssp.getPlayerId(), s), home));
                    }
                }
            }
        }
        if (dialog instanceof com.fumbbl.ffb.dialog.DialogReRollBlockForTargetsPropertiesParameter) {
            // bb2025 StepBlockRollMultiple.handleCommand :157-185: per target, a die
            // (CLIENT_BLOCK_OR_RE_ROLL_CHOICE_FOR_TARGET with selectedIndex, no source) or a
            // re-roll (the source, Pro's die as proIndex), Brawler and Hatred as their own
            // commands (1965521 file 73: a Team ReRoll on the second target).
            for (boolean home : sides) {
                for (com.fumbbl.ffb.model.BlockRollProperties roll
                    : ((com.fumbbl.ffb.dialog.DialogReRollBlockForTargetsPropertiesParameter) dialog).getBlockRolls()) {
                    String target = roll.getTargetId();
                    for (int i = 0; i < roll.getNrOfDice(); i++) {
                        // the die the replay's blockChoice report names, only: the dialog shows
                        // no selection (normalised), so any die would match its repeats
                        if (!replayKeepsAhead(real.r, target, i)) {
                            continue;
                        }
                        out.add(new Candidate("blockChoice", "target " + target + " die " + i,
                            new com.fumbbl.ffb.net.commands.ClientCommandBlockOrReRollChoiceForTarget(target, i, 0, null, new int[0]), home));
                        out.add(new Candidate("blockReRoll", "target " + target + " re-roll Pro die " + i,
                            new com.fumbbl.ffb.net.commands.ClientCommandBlockOrReRollChoiceForTarget(target, -1, i,
                                com.fumbbl.ffb.ReRollSources.PRO, new int[0]), home));
                    }
                    for (com.fumbbl.ffb.ReRollSource source : new com.fumbbl.ffb.ReRollSource[]{
                        com.fumbbl.ffb.ReRollSources.TEAM_RE_ROLL, com.fumbbl.ffb.ReRollSources.MASCOT,
                        com.fumbbl.ffb.ReRollSources.BRILLIANT_COACHING, com.fumbbl.ffb.ReRollSources.PUMP_UP_THE_CROWD,
                        com.fumbbl.ffb.ReRollSources.SHOW_STAR, com.fumbbl.ffb.ReRollSources.MASCOT_TRR,
                        com.fumbbl.ffb.ReRollSources.LORD_OF_CHAOS}) {
                        out.add(new Candidate("blockReRoll", "target " + target + " re-roll " + source.getName(game),
                            new com.fumbbl.ffb.net.commands.ClientCommandBlockOrReRollChoiceForTarget(target, -1, 0, source, new int[0]), home));
                    }
                    out.add(new Candidate("blockReRoll", "target " + target + " re-roll Brawler",
                        new com.fumbbl.ffb.net.commands.ClientCommandUseBrawler(target), home));
                    out.add(new Candidate("blockReRoll", "target " + target + " re-roll Hatred",
                        new com.fumbbl.ffb.net.commands.ClientCommandUseHatred(target), home));
                }
            }
            return;
        }
        if (dialog instanceof com.fumbbl.ffb.dialog.DialogBlockRollParameter
            || dialog instanceof com.fumbbl.ffb.dialog.DialogBlockRollPartialReRollParameter
            || dialog instanceof com.fumbbl.ffb.dialog.DialogBlockRollPropertiesParameter) {
            for (boolean home : sides) {
                for (int i = 0; i < 3; i++) {
                    out.add(new Candidate("blockChoice", "block die " + i,
                        new com.fumbbl.ffb.net.commands.ClientCommandBlockChoice(i), home));
                }
                // bb2025 StepBlockRoll :108-124: Brawler, Hatred and Pro (one die, by index) come
                // as their own commands; Pro sent as CLIENT_USE_RE_ROLL leaves dieIndex -1
                // (1964366, 1964957: "Index -1 out of bounds")
                for (int i = 0; i < 3; i++) {
                    out.add(new Candidate("blockReRoll", "block re-roll Pro die " + i,
                        new com.fumbbl.ffb.net.commands.ClientCommandUseProReRollForBlock(i), home));
                }
                // :137-144: a single-die re-roll skill (Unstoppable Momentum, 1964635) names its
                // die and its source, SINGLE_BLOCK_DIE
                Player<?> blocker = game.getActingPlayer().getPlayer();
                // :125-135: a once-per-half single-die skill (Thinking Man's Troll, 1964183) comes
                // as CLIENT_USE_CONSUMMATE_RE_ROLL_FOR_BLOCK with the die index
                if (blocker != null && blocker.hasSkillProperty(
                    com.fumbbl.ffb.model.property.NamedProperties.canRerollSingleDieOncePerPeriod)) {
                    for (int i = 0; i < 3; i++) {
                        out.add(new Candidate("blockReRoll", "block re-roll single die (consummate) die " + i,
                            new com.fumbbl.ffb.net.commands.ClientCommandUseConsummateReRollForBlock(i), home));
                    }
                }
                if (blocker != null) {
                    for (com.fumbbl.ffb.model.skill.Skill skill : blocker.getSkills()) {
                        com.fumbbl.ffb.ReRollSource single = skill.getRerollSource(com.fumbbl.ffb.ReRolledActions.SINGLE_BLOCK_DIE);
                        if (single == null) {
                            continue;
                        }
                        for (int i = 0; i < 3; i++) {
                            out.add(new Candidate("blockReRoll", "block re-roll " + skill.getName() + " die " + i,
                                new com.fumbbl.ffb.net.commands.ClientCommandUseSingleBlockDieReRoll(i, single), home));
                        }
                    }
                }
                out.add(new Candidate("blockReRoll", "block re-roll Brawler (command)",
                    new com.fumbbl.ffb.net.commands.ClientCommandUseBrawler(game.getDefenderId()), home));
                out.add(new Candidate("blockReRoll", "block re-roll Hatred",
                    new com.fumbbl.ffb.net.commands.ClientCommandUseHatred(game.getDefenderId()), home));
                for (com.fumbbl.ffb.ReRollSource source : new com.fumbbl.ffb.ReRollSource[]{
                    com.fumbbl.ffb.ReRollSources.TEAM_RE_ROLL, com.fumbbl.ffb.ReRollSources.PRO,
                    com.fumbbl.ffb.ReRollSources.BRAWLER, com.fumbbl.ffb.ReRollSources.MASCOT,
                    com.fumbbl.ffb.ReRollSources.BRILLIANT_COACHING, com.fumbbl.ffb.ReRollSources.PUMP_UP_THE_CROWD,
                    com.fumbbl.ffb.ReRollSources.SHOW_STAR,
                    // bb2025 RollMechanic.useReRoll's combined sources (1965586: a failed Mascot
                    // fell back to the team re-roll on a block)
                    com.fumbbl.ffb.ReRollSources.MASCOT_TRR, com.fumbbl.ffb.ReRollSources.PRO_TRR,
                    com.fumbbl.ffb.ReRollSources.PRO_MASCOT, com.fumbbl.ffb.ReRollSources.PRO_MASCOT_TRR}) {
                    out.add(new Candidate("blockReRoll", "block re-roll " + source.getName(game),
                        new com.fumbbl.ffb.net.commands.ClientCommandUseReRoll(com.fumbbl.ffb.ReRolledActions.BLOCK, source), home));
                }
            }
            return;
        }
        if (dialog instanceof com.fumbbl.ffb.dialog.DialogInformationOkayParameter) {
            // U3.2: the Weather Mage's no-choice information (StepWeatherMage :96-104) is
            // answered by CLIENT_CONFIRM (:61-64); the step hides no dialog, so the command may
            // send no sync where the replay's server closes the dialog (1875716 sync 160).
            for (boolean home : sides) {
                out.add(new Candidate("infoConfirm", "confirm information",
                    new com.fumbbl.ffb.net.commands.ClientCommandConfirm(), home));
            }
        }
        if (dialog instanceof com.fumbbl.ffb.dialog.DialogSelectWeatherParameter) {
            // StepWeatherMage (mixed) :54-64: CLIENT_SELECT_WEATHER with the weather and modifier
            // the coming weatherMageResult report names, or CLIENT_CONFIRM to keep it (1964763).
            for (int k = real.r; k < Math.min(real.r + 3, syncs.size()); k++) {
                for (com.fumbbl.ffb.report.IReport report : syncs.get(k).getReportList().getReports()) {
                    if (report instanceof com.fumbbl.ffb.report.mixed.ReportWeatherMageResult) {
                        com.fumbbl.ffb.report.mixed.ReportWeatherMageResult w = (com.fumbbl.ffb.report.mixed.ReportWeatherMageResult) report;
                        if (w.getNewWeather() != null) {
                            for (boolean home : new boolean[]{game.isHomePlaying(), !game.isHomePlaying()}) {
                                out.add(new Candidate("weatherMage", "weather " + w.getNewWeather().getName(),
                                    new com.fumbbl.ffb.net.commands.ClientCommandSelectWeather(w.getModifier(), w.getNewWeather().name()), home));
                            }
                        }
                    }
                }
            }
            for (boolean home : new boolean[]{game.isHomePlaying(), !game.isHomePlaying()}) {
                out.add(new Candidate("weatherMage", "keep the weather", new com.fumbbl.ffb.net.commands.ClientCommandConfirm(), home));
            }
            return;
        }
        if (dialog instanceof com.fumbbl.ffb.dialog.DialogInterceptionParameter) {
            // The interceptor the coming interceptionRoll report names (the thrower's opponent
            // chooses; 1965586), else none.
            com.fumbbl.ffb.dialog.DialogInterceptionParameter p = (com.fumbbl.ffb.dialog.DialogInterceptionParameter) dialog;
            String interceptor = null;
            for (int k = real.r; k < Math.min(real.r + 3, syncs.size()) && interceptor == null; k++) {
                for (com.fumbbl.ffb.report.IReport report : syncs.get(k).getReportList().getReports()) {
                    if (report instanceof com.fumbbl.ffb.report.ReportInterceptionRoll) {
                        interceptor = ((com.fumbbl.ffb.report.ReportInterceptionRoll) report).getPlayerId();
                    }
                }
            }
            for (boolean home : new boolean[]{!game.isHomePlaying(), game.isHomePlaying()}) {
                if (interceptor != null) {
                    out.add(new Candidate("interceptor", "intercept " + interceptor,
                        new com.fumbbl.ffb.net.commands.ClientCommandInterceptorChoice(interceptor, null), home));
                    if (p.getInterceptionSkill() != null) {
                        out.add(new Candidate("interceptor", "intercept " + interceptor + " " + p.getInterceptionSkill().getName(),
                            new com.fumbbl.ffb.net.commands.ClientCommandInterceptorChoice(interceptor, p.getInterceptionSkill()), home));
                    }
                }
                out.add(new Candidate("interceptor", "no interceptor",
                    new com.fumbbl.ffb.net.commands.ClientCommandInterceptorChoice(null, null), home));
            }
            return;
        }
        if (dialog instanceof com.fumbbl.ffb.dialog.DialogReRollParameter) {
            com.fumbbl.ffb.dialog.DialogReRollParameter p = (com.fumbbl.ffb.dialog.DialogReRollParameter) dialog;
            List<com.fumbbl.ffb.ReRollSource> sources = new ArrayList<>();
            if (p.isTeamReRollOption()) {
                sources.add(com.fumbbl.ffb.ReRollSources.TEAM_RE_ROLL);
            }
            if (p.isProReRollOption()) {
                sources.add(com.fumbbl.ffb.ReRollSources.PRO);
            }
            if (p.getReRollSkill() != null) {
                sources.add(p.getReRollSkill().getRerollSource(p.getReRolledAction()));
            }
            if (p.getSingleUseReRollSource() != null) {
                sources.add(p.getSingleUseReRollSource());
            }
            sources.add(null);
            for (boolean home : sides) {
                for (com.fumbbl.ffb.ReRollSource source : sources) {
                    out.add(new Candidate("reRoll", "re-roll " + (source != null ? source.getName(game) : "none"),
                        new com.fumbbl.ffb.net.commands.ClientCommandUseReRoll(p.getReRolledAction(), source), home));
                }
            }
            return;
        }
        if (dialog instanceof com.fumbbl.ffb.dialog.DialogReRollPropertiesParameter) {
            // bb2025's re-roll dialog: each listed property is a source (ParityRunner :2143-2158).
            com.fumbbl.ffb.dialog.DialogReRollPropertiesParameter p = (com.fumbbl.ffb.dialog.DialogReRollPropertiesParameter) dialog;
            Object[][] bySource = {
                {com.fumbbl.ffb.ReRollProperty.TRR, com.fumbbl.ffb.ReRollSources.TEAM_RE_ROLL},
                {com.fumbbl.ffb.ReRollProperty.BRILLIANT_COACHING, com.fumbbl.ffb.ReRollSources.BRILLIANT_COACHING},
                {com.fumbbl.ffb.ReRollProperty.MASCOT, com.fumbbl.ffb.ReRollSources.MASCOT},
                {com.fumbbl.ffb.ReRollProperty.PRO, com.fumbbl.ffb.ReRollSources.PRO},
                {com.fumbbl.ffb.ReRollProperty.PUMP_UP_THE_CROWD, com.fumbbl.ffb.ReRollSources.PUMP_UP_THE_CROWD},
                {com.fumbbl.ffb.ReRollProperty.SHOW_STAR, com.fumbbl.ffb.ReRollSources.SHOW_STAR}};
            for (boolean home : sides) {
                for (Object[] s : bySource) {
                    if (p.hasProperty((com.fumbbl.ffb.ReRollProperty) s[0])) {
                        com.fumbbl.ffb.ReRollSource source = (com.fumbbl.ffb.ReRollSource) s[1];
                        out.add(new Candidate("reRoll", "re-roll " + source.getName(game),
                            new com.fumbbl.ffb.net.commands.ClientCommandUseReRoll(p.getReRolledAction(), source), home));
                    }
                }
                // The combined sources of bb2025 RollMechanic.useReRoll (:306-381): a Mascot that
                // falls back to the team re-roll (1965266: mascotUsed failed, reRollUsed true),
                // Pro then Mascot / team re-roll.
                boolean trr = p.hasProperty(com.fumbbl.ffb.ReRollProperty.TRR);
                boolean mascot = p.hasProperty(com.fumbbl.ffb.ReRollProperty.MASCOT);
                boolean pro = p.hasProperty(com.fumbbl.ffb.ReRollProperty.PRO);
                Object[][] combined = {
                    {trr && mascot, com.fumbbl.ffb.ReRollSources.MASCOT_TRR},
                    {pro && trr, com.fumbbl.ffb.ReRollSources.PRO_TRR},
                    {pro && mascot, com.fumbbl.ffb.ReRollSources.PRO_MASCOT},
                    {pro && mascot && trr, com.fumbbl.ffb.ReRollSources.PRO_MASCOT_TRR}};
                for (Object[] c : combined) {
                    if ((Boolean) c[0]) {
                        com.fumbbl.ffb.ReRollSource source = (com.fumbbl.ffb.ReRollSource) c[1];
                        out.add(new Candidate("reRoll", "re-roll " + source.getName(game),
                            new com.fumbbl.ffb.net.commands.ClientCommandUseReRoll(p.getReRolledAction(), source), home));
                    }
                }
                if (p.getReRollSkill() != null) {
                    out.add(new Candidate("reRoll", "re-roll skill " + p.getReRollSkill().getName(),
                        new com.fumbbl.ffb.net.commands.ClientCommandUseSkill(p.getReRollSkill(), true, p.getPlayerId(), p.getReRolledAction(), false), home));
                }
                // The Ballista: the dialog names no skill (drift D16); Java takes it as a
                // CLIENT_USE_SKILL (bb2025 TheBallistaBehaviour handleCommandHook), once per game.
                Player<?> roller = p.getPlayerId() != null ? game.getPlayerById(p.getPlayerId()) : null;
                // Skill.rerollSources is keyed by the ReRolledActions constant; the dialog's action
                // is read back from JSON, so it is matched by name.
                com.fumbbl.ffb.ReRolledAction asConstant = null;
                for (com.fumbbl.ffb.ReRolledAction a : new com.fumbbl.ffb.ReRolledAction[]{
                    com.fumbbl.ffb.ReRolledActions.PASS, com.fumbbl.ffb.ReRolledActions.THROW_TEAM_MATE,
                    com.fumbbl.ffb.ReRolledActions.KICK_TEAM_MATE}) {
                    if (p.getReRolledAction() != null && a.getName().equals(p.getReRolledAction().getName())) {
                        asConstant = a;
                    }
                }
                if (p.getReRollSkill() == null && roller != null && asConstant != null) {
                    for (com.fumbbl.ffb.model.skill.Skill s : roller.getSkillsIncludingTemporaryOnes()) {
                        if (com.fumbbl.ffb.ReRollSources.THE_BALLISTA.equals(s.getRerollSource(asConstant))
                            && !roller.isUsed(s)) {
                            out.add(new Candidate("reRoll", "re-roll skill " + s.getName(),
                                new com.fumbbl.ffb.net.commands.ClientCommandUseSkill(s, true, p.getPlayerId(), p.getReRolledAction(), false), home));
                        }
                    }
                }
                out.add(new Candidate("reRoll", "re-roll none",
                    new com.fumbbl.ffb.net.commands.ClientCommandUseReRoll(p.getReRolledAction(), null), home));
            }
            return;
        }
        if (dialog instanceof com.fumbbl.ffb.dialog.DialogPlayerChoiceParameter) {
            // The chosen players: those the next sync takes off the pitch (Solid Defence / Charge
            // set them aside to place again); else none.
            com.fumbbl.ffb.dialog.DialogPlayerChoiceParameter p = (com.fumbbl.ffb.dialog.DialogPlayerChoiceParameter) dialog;
            List<Player<?>> chosen = new ArrayList<>();
            for (ModelChange change : syncs.get(real.r).getModelChanges().getChanges()) {
                if (change.getChangeId() == ModelChangeId.FIELD_MODEL_REMOVE_PLAYER && game.getPlayerById(change.getKey()) != null) {
                    chosen.add(game.getPlayerById(change.getKey()));
                }
            }
            // Else the dialog's players the next sync names (Pick-Me-Up rolls for each chosen
            // player, a report per player, and stands up the successful ones; nobody leaves the
            // pitch: 1887698 sync 584).
            List<Player<?>> named = new ArrayList<>();
            if (p.getPlayerIds() != null) {
                String next = syncs.get(real.r).toJsonValue().toString();
                for (String id : p.getPlayerIds()) {
                    if (id != null && next.contains("\"" + id + "\"") && game.getPlayerById(id) != null) {
                        named.add(game.getPlayerById(id));
                    }
                }
            }
            // The complement too: Charge deactivates the players NOT chosen (state 1 in the next
            // sync), so the chosen ones are the dialog's players the sync does not name (1964114).
            // When every offered player is chosen the sync names none of them and deactivates only
            // the team's others (StepApplyKickoffResult :714-723; 1963805 sync 1098).
            boolean deactivatesOthers = false;
            if (p.getPlayerIds() != null) {
                List<String> offered = java.util.Arrays.asList(p.getPlayerIds());
                for (ModelChange change : syncs.get(real.r).getModelChanges().getChanges()) {
                    Player<?> pl = game.getPlayerById(change.getKey());
                    if (change.getChangeId() == ModelChangeId.FIELD_MODEL_SET_PLAYER_STATE && pl != null
                        && pl.getTeam() != null && pl.getTeam().getId().equals(p.getTeamId()) && !offered.contains(pl.getId())) {
                        deactivatesOthers = true;
                    }
                }
            }
            List<Player<?>> unnamed = new ArrayList<>();
            if (p.getPlayerIds() != null && (!named.isEmpty() || deactivatesOthers)) {
                for (String id : p.getPlayerIds()) {
                    Player<?> pl = id != null ? game.getPlayerById(id) : null;
                    if (pl != null && !named.contains(pl)) {
                        unnamed.add(pl);
                    }
                }
            }
            // Arm Bar (bb2025 StepMoveDodge.failDodge :276-293, two or more Arm Bar players): the
            // choice shows only as the dodge injury's attacker (InjuryTypeDropDodgeForSpp), in the
            // report the next syncs carry (1965607 sync 168: dropDodgeForSpp by 18441432).
            if (p.getPlayerChoiceMode() == com.fumbbl.ffb.PlayerChoiceMode.ARM_BAR && p.getPlayerIds() != null) {
                List<String> offered = java.util.Arrays.asList(p.getPlayerIds());
                String armBar = null;
                for (int k = real.r; k < Math.min(real.r + LOOKAHEAD, syncs.size()) && armBar == null; k++) {
                    JsonObject rep = reportOf(syncs.get(k), "injury");
                    if (rep != null && rep.get("attackerId") != null && rep.get("attackerId").isString()
                        && offered.contains(rep.getString("attackerId", null))) {
                        armBar = rep.getString("attackerId", null);
                    }
                }
                if (armBar != null && game.getPlayerById(armBar) != null) {
                    for (boolean home : sides) {
                        out.add(new Candidate("playerChoice", "choose arm bar " + armBar,
                            new com.fumbbl.ffb.net.commands.ClientCommandPlayerChoice(p.getPlayerChoiceMode(),
                                new Player<?>[]{game.getPlayerById(armBar)}), home));
                    }
                }
            }
            // Raiding Party (bb2025 StepRaidingParty :178-193): the moved team-mate shows only as
            // the raidingParty report's playerIdOtherPlayer after the square choice (1964685
            // file 1506-1508).
            if (p.getPlayerChoiceMode() == com.fumbbl.ffb.PlayerChoiceMode.RAIDING_PARTY && p.getPlayerIds() != null) {
                List<String> offered = java.util.Arrays.asList(p.getPlayerIds());
                String raided = null;
                for (int k = real.r; k < Math.min(real.r + LOOKAHEAD, syncs.size()) && raided == null; k++) {
                    JsonObject rep = reportOf(syncs.get(k), "raidingParty");
                    JsonValue other = rep != null ? rep.get("playerIdOtherPlayer") : null;
                    if (other != null && other.isString() && offered.contains(other.asString())) {
                        raided = other.asString();
                    }
                }
                if (raided != null && game.getPlayerById(raided) != null) {
                    for (boolean home : sides) {
                        out.add(new Candidate("playerChoice", "choose raiding party " + raided,
                            new com.fumbbl.ffb.net.commands.ClientCommandPlayerChoice(p.getPlayerChoiceMode(),
                                new Player<?>[]{game.getPlayerById(raided)}), home));
                    }
                }
            }
            // The named choice first: a partial match of "nobody" carries the rest and passes.
            for (boolean home : sides) {
                if (!unnamed.isEmpty() && unnamed.size() <= Math.max(p.getMaxSelects(), 1)) {
                    out.add(new Candidate("playerChoice", "choose unnamed " + unnamed.size() + " " + p.getPlayerChoiceMode(),
                        new com.fumbbl.ffb.net.commands.ClientCommandPlayerChoice(p.getPlayerChoiceMode(), unnamed.toArray(new Player<?>[0])), home));
                }
                if (!named.isEmpty() && !named.equals(chosen)) {
                    out.add(new Candidate("playerChoice", "choose named " + named.size() + " " + p.getPlayerChoiceMode(),
                        new com.fumbbl.ffb.net.commands.ClientCommandPlayerChoice(p.getPlayerChoiceMode(), named.toArray(new Player<?>[0])), home));
                }
                out.add(new Candidate("playerChoice", "choose " + chosen.size() + " " + p.getPlayerChoiceMode(),
                    new com.fumbbl.ffb.net.commands.ClientCommandPlayerChoice(p.getPlayerChoiceMode(), chosen.toArray(new Player<?>[0])), home));
                // A diving catcher (bb2025 StepCatchScatterThrowIn :136-160): the declaration
                // sync names nobody, the catch roll comes later (1964334 file 2020-2022).
                if ((p.getPlayerChoiceMode() == com.fumbbl.ffb.PlayerChoiceMode.DECLARE_DIVING_CATCH
                    || p.getPlayerChoiceMode() == com.fumbbl.ffb.PlayerChoiceMode.DIVING_CATCH) && p.getPlayerIds() != null) {
                    for (String id : p.getPlayerIds()) {
                        Player<?> pl = id != null ? game.getPlayerById(id) : null;
                        if (pl != null) {
                            out.add(new Candidate("playerChoice", "choose diving catcher " + id,
                                new com.fumbbl.ffb.net.commands.ClientCommandPlayerChoice(p.getPlayerChoiceMode(), new Player<?>[]{pl}), home));
                        }
                    }
                }
            }
            // MVP (StepMvp): the coach nominates, randomPlayerId draws among the nominees, and the
            // replay shows only the winner (ReportMostValuablePlayers). Nominating the winner
            // alone draws him on a d1 (1963933 sync 2946).
            if (p.getPlayerChoiceMode() == com.fumbbl.ffb.PlayerChoiceMode.MVP) {
                boolean homeTeam = game.getTeamHome().getId().equals(p.getTeamId());
                for (int k = real.r; k < Math.min(real.r + LOOKAHEAD, syncs.size()); k++) {
                    for (JsonValue rep : reports(syncs.get(k))) {
                        if (!"mostValuablePlayers".equals(rep.asObject().getString("reportId", ""))) {
                            continue;
                        }
                        JsonValue ids = rep.asObject().get(homeTeam ? "playerIdsHome" : "playerIdsAway");
                        if (ids != null && ids.isArray()) {
                            // One dialog per MVP, the report in draw order (StepMvp :121-129,
                            // :187-199): the winners not nominated yet, the next one first
                            // (1964896: two away MVPs after a concession).
                            List<String> left = new ArrayList<>();
                            for (JsonValue id : ids.asArray()) {
                                if (id.isString()) {
                                    left.add(id.asString());
                                }
                            }
                            for (String done : mvpNominated) {
                                left.remove(done);
                            }
                            int at = 0;
                            for (String id : left) {
                                Player<?> mvp = game.getPlayerById(id);
                                if (mvp != null) {
                                    out.add(at++, new Candidate("playerChoice", "nominate MVP " + mvp.getId(),
                                        new com.fumbbl.ffb.net.commands.ClientCommandPlayerChoice(p.getPlayerChoiceMode(),
                                            new Player<?>[]{mvp}), homeTeam));
                                }
                            }
                        }
                        k = syncs.size();
                        break;
                    }
                }
            }
            return;
        }
        if (dialog instanceof com.fumbbl.ffb.dialog.DialogArgueTheCallParameter) {
            com.fumbbl.ffb.dialog.DialogArgueTheCallParameter p = (com.fumbbl.ffb.dialog.DialogArgueTheCallParameter) dialog;
            for (boolean home : sides) {
                if (p.getPlayerIds() != null) {
                    for (String id : p.getPlayerIds()) {
                        out.add(new Candidate("argueTheCall", "argue " + id,
                            new com.fumbbl.ffb.net.commands.ClientCommandArgueTheCall(id), home));
                    }
                    // The dialog lets the coach pick several players at once, sent as one command
                    // (ClientCommandArgueTheCall(String[]) :32; 1966030 argued both its ejected
                    // players together)
                    if (p.getPlayerIds().length > 1) {
                        out.add(new Candidate("argueTheCall", "argue all",
                            new com.fumbbl.ffb.net.commands.ClientCommandArgueTheCall(p.getPlayerIds()), home));
                    }
                }
                out.add(new Candidate("argueTheCall", "no argument",
                    new com.fumbbl.ffb.net.commands.ClientCommandArgueTheCall((String) null), home));
            }
            return;
        }
        if (dialog instanceof com.fumbbl.ffb.dialog.DialogWizardSpellParameter) {
            // The spell is in the wizardUse report, its target is the spell's blood spot (or the
            // zapped player's square) in the coming syncs.
            com.fumbbl.ffb.SpecialEffect spell = null;
            FieldCoordinate target = null;
            for (int k = real.r; k < Math.min(real.r + 4, syncs.size()); k++) {
                for (JsonValue rv : reports(syncs.get(k))) {
                    if ("wizardUse".equals(rv.asObject().getString("reportId", "")) && spell == null) {
                        String name = rv.asObject().getString("wizardSpell", "");
                        for (com.fumbbl.ffb.SpecialEffect e : com.fumbbl.ffb.SpecialEffect.values()) {
                            if (e.getName().equals(name)) {
                                spell = e;
                            }
                        }
                    }
                }
                for (ModelChange change : syncs.get(k).getModelChanges().getChanges()) {
                    if (change.getChangeId() == ModelChangeId.FIELD_MODEL_ADD_BLOOD_SPOT && target == null) {
                        target = ((com.fumbbl.ffb.BloodSpot) change.getValue()).getCoordinate();
                    }
                }
            }
            if (spell != null && target != null) {
                for (boolean home : sides) {
                    out.add(new Candidate("wizard", "wizard " + spell.getName() + " " + target,
                        new com.fumbbl.ffb.net.commands.ClientCommandWizardSpell(spell, home ? target : target.transform()), home));
                }
            }
            return;
        }
        if (dialog instanceof com.fumbbl.ffb.dialog.DialogPenaltyShootoutParameter) {
            // The shoot-out is rolled before the dialog; each coach confirms it and the step goes
            // on once both have (mixed StepPenaltyShootout :49-59; 1964165 sync 3645).
            for (boolean home : sides) {
                if (!shootoutConfirmed.contains(home)) {
                    out.add(new Candidate("confirmShootout", "confirm the shoot-out",
                        new com.fumbbl.ffb.net.commands.ClientCommandConfirm(), home));
                }
            }
        }
        if (dialog instanceof com.fumbbl.ffb.dialog.DialogConfirmEndActionParameter) {
            // A deselect of a committed blitz / gaze target asks first (bb2025 StepInitSelecting
            // :149-154); the coach's yes is CLIENT_CONFIRM, which ends the action (:103-106;
            // 1963807 sync 711). No return: the coach may also go on with the action.
            for (boolean home : sides) {
                out.add(new Candidate("confirmEndAction", "confirm the end of the action",
                    new com.fumbbl.ffb.net.commands.ClientCommandConfirm(), home));
            }
        }
        if (dialog instanceof com.fumbbl.ffb.dialog.DialogPuntToCrowdParameter) {
            // Punt to the crowd: bb2025 StepInitPunt :102-106 takes CLIENT_PUNT_TO_CROWD.
            for (boolean home : sides) {
                for (boolean crowd : new boolean[]{true, false}) {
                    out.add(new Candidate("puntToCrowd", "punt to crowd " + crowd,
                        new com.fumbbl.ffb.net.commands.ClientCommandPuntToCrowd(crowd), home));
                }
            }
        }
        if (dialog instanceof com.fumbbl.ffb.dialog.DialogPileDriverParameter) {
            // Pile Driver: bb2025 StepEndBlocking :78-81 takes CLIENT_PILE_DRIVER, a player of the
            // dialog's list to foul or none to decline (:370-377; 1964025 sync 1090: action foul,
            // then the foul's injury).
            for (boolean home : sides) {
                for (String target : ((com.fumbbl.ffb.dialog.DialogPileDriverParameter) dialog).getKnockedDownPlayers()) {
                    out.add(new Candidate("pileDriver", "pile driver " + target,
                        new com.fumbbl.ffb.net.commands.ClientCommandPileDriver(target), home));
                }
                out.add(new Candidate("pileDriver", "pile driver none",
                    new com.fumbbl.ffb.net.commands.ClientCommandPileDriver(null), home));
            }
        }
        if (dialog instanceof com.fumbbl.ffb.dialog.DialogConcedeGameParameter) {
            // DialogGameConcessionHandler :41-43: the coach confirms or takes back the concession
            // (AbstractStep.handleConcedeGame :263-273).
            for (boolean home : sides) {
                out.add(new Candidate("concede", "concede confirmed", new com.fumbbl.ffb.net.commands.ClientCommandConcedeGame(
                    com.fumbbl.ffb.ConcedeGameStatus.CONFIRMED), home));
                out.add(new Candidate("concede", "concede denied", new com.fumbbl.ffb.net.commands.ClientCommandConcedeGame(
                    com.fumbbl.ffb.ConcedeGameStatus.DENIED), home));
            }
            return;
        }
        if (dialog instanceof com.fumbbl.ffb.dialog.DialogSelectKeywordParameter) {
            // DialogSelectKeywordHandler :54 -> ClientCommunication.sendKeywordSelection :502-503:
            // CLIENT_KEYWORD_SELECTION with the player and the keywords picked (Getting Even names
            // one; 1964896, 1965266).
            com.fumbbl.ffb.dialog.DialogSelectKeywordParameter p = (com.fumbbl.ffb.dialog.DialogSelectKeywordParameter) dialog;
            for (boolean home : sides) {
                if (p.getKeywords() != null) {
                    for (com.fumbbl.ffb.model.Keyword keyword : p.getKeywords()) {
                        out.add(new Candidate("keyword", "keyword " + keyword.getName(),
                            new com.fumbbl.ffb.net.commands.ClientCommandKeywordSelection(p.getPlayerId(),
                                java.util.Collections.singletonList(keyword)), home));
                    }
                }
            }
            return;
        }
        if (dialog instanceof com.fumbbl.ffb.dialog.DialogSelectPositionParameter) {
            // Raise the dead with several Lineman positions (bb2025 StepApothecary :394-404):
            // CLIENT_POSITION_SELECTION with one position id and the raising team (:221-231;
            // 1965906). The raised player's position shows in the coming syncs only.
            com.fumbbl.ffb.dialog.DialogSelectPositionParameter p = (com.fumbbl.ffb.dialog.DialogSelectPositionParameter) dialog;
            for (boolean home : sides) {
                if (p.getPositions() != null) {
                    for (String position : p.getPositions()) {
                        out.add(new Candidate("position", "position " + position,
                            new com.fumbbl.ffb.net.commands.ClientCommandPositionSelection(new String[]{position}, p.getTeamId()), home));
                    }
                }
            }
            return;
        }
        if (dialog instanceof com.fumbbl.ffb.dialog.DialogBribesParameter) {
            // bb2025 StepBribes :107-113: CLIENT_USE_INDUCEMENT of the AVOID_BAN type, naming the
            // fouler to bribe for him, naming nobody to decline.
            com.fumbbl.ffb.dialog.DialogBribesParameter p = (com.fumbbl.ffb.dialog.DialogBribesParameter) dialog;
            // the bribing team's inducements, not the moving team's (1966030: the away team's
            // touchdown ends the turn, the home team bribes)
            com.fumbbl.ffb.model.TurnData turnData = game.getTeamHome().getId().equals(p.getTeamId())
                ? game.getTurnDataHome() : game.getTurnDataAway();
            com.fumbbl.ffb.inducement.InducementType bribes = turnData.getInducementSet()
                .forUsage(com.fumbbl.ffb.inducement.Usage.AVOID_BAN);
            if (bribes != null) {
                for (boolean home : sides) {
                    out.add(new Candidate("bribe", "bribe",
                        new com.fumbbl.ffb.net.commands.ClientCommandUseInducement(bribes,
                            p.getPlayerIds() != null ? p.getPlayerIds() : new String[0]), home));
                    // Fewer bribes than banned players: one bribe per player named (1964620
                    // file 908: maxNrOfBribes 1 for two secret weapons, the bribesRoll names one).
                    if (p.getPlayerIds() != null && p.getPlayerIds().length > 1) {
                        for (String id : p.getPlayerIds()) {
                            out.add(new Candidate("bribe", "bribe " + id,
                                new com.fumbbl.ffb.net.commands.ClientCommandUseInducement(bribes,
                                    new String[]{id}), home));
                        }
                    }
                    out.add(new Candidate("bribe", "no bribe",
                        new com.fumbbl.ffb.net.commands.ClientCommandUseInducement(bribes, new String[0]), home));
                }
            }
            return;
        }
        if (dialog instanceof com.fumbbl.ffb.dialog.DialogUseInducementParameter) {
            com.fumbbl.ffb.dialog.DialogUseInducementParameter p = (com.fumbbl.ffb.dialog.DialogUseInducementParameter) dialog;
            for (boolean home : sides) {
                if (p.getInducementTypes() != null) {
                    for (com.fumbbl.ffb.inducement.InducementType type : p.getInducementTypes()) {
                        out.add(new Candidate("inducement", "use " + type.getName(),
                            new com.fumbbl.ffb.net.commands.ClientCommandUseInducement(type, p.getPlayerId()), home));
                    }
                }
                out.add(new Candidate("inducement", "no inducement",
                    new com.fumbbl.ffb.net.commands.ClientCommandUseInducement((com.fumbbl.ffb.inducement.InducementType) null), home));
            }
            return;
        }
        if (dialog instanceof com.fumbbl.ffb.dialog.DialogFollowupChoiceParameter) {
            for (boolean home : sides) {
                out.add(new Candidate("followup", "follow up", new com.fumbbl.ffb.net.commands.ClientCommandFollowupChoice(true), home));
                out.add(new Candidate("followup", "stay", new com.fumbbl.ffb.net.commands.ClientCommandFollowupChoice(false), home));
            }
            return;
        }
        // Kick at kick-off: the client asks with the kicker's canReduceKickDistance skill and
        // sends CLIENT_USE_SKILL for the dialog's player (DialogKickSkillHandler :44, :79-81;
        // 1964479 sync 44).
        if (dialog instanceof com.fumbbl.ffb.dialog.DialogKickSkillParameter) {
            com.fumbbl.ffb.dialog.DialogKickSkillParameter p = (com.fumbbl.ffb.dialog.DialogKickSkillParameter) dialog;
            Player<?> kicker = game.getPlayerById(p.getPlayerId());
            com.fumbbl.ffb.model.skill.Skill kick = kicker == null ? null
                : kicker.getSkillWithProperty(com.fumbbl.ffb.model.property.NamedProperties.canReduceKickDistance);
            if (kick != null) {
                for (boolean home : sides) {
                    for (boolean use : new boolean[]{true, false}) {
                        out.add(new Candidate("skillUse", (use ? "use " : "decline ") + kick.getName(),
                            new com.fumbbl.ffb.net.commands.ClientCommandUseSkill(kick, use, p.getPlayerId(), null, false), home));
                    }
                }
            }
        }
        if (dialog instanceof com.fumbbl.ffb.dialog.DialogSkillUseParameter) {
            com.fumbbl.ffb.dialog.DialogSkillUseParameter p = (com.fumbbl.ffb.dialog.DialogSkillUseParameter) dialog;
            for (boolean home : sides) {
                for (boolean use : new boolean[]{true, false}) {
                    out.add(new Candidate("skillUse", (use ? "use " : "decline ") + p.getSkill().getName(),
                        new com.fumbbl.ffb.net.commands.ClientCommandUseSkill(p.getSkill(), use, p.getPlayerId(), null, false), home));
                }
            }
            return;
        }
        if (dialog instanceof com.fumbbl.ffb.dialog.DialogUseApothecaryParameter) {
            com.fumbbl.ffb.dialog.DialogUseApothecaryParameter p = (com.fumbbl.ffb.dialog.DialogUseApothecaryParameter) dialog;
            List<com.fumbbl.ffb.ApothecaryType> types = new ArrayList<>();
            if (p.getApothecaryTypes() != null) {
                types.addAll(p.getApothecaryTypes());
            }
            if (types.isEmpty()) {
                types.add(com.fumbbl.ffb.ApothecaryType.TEAM);
            }
            for (boolean home : sides) {
                for (com.fumbbl.ffb.ApothecaryType type : types) {
                    out.add(new Candidate("apothecary", "apothecary " + type,
                        new com.fumbbl.ffb.net.commands.ClientCommandUseApothecary(p.getPlayerId(), true, type, p.getSeriousInjury()), home));
                }
                out.add(new Candidate("apothecary", "no apothecary",
                    new com.fumbbl.ffb.net.commands.ClientCommandUseApothecary(p.getPlayerId(), false, types.get(0), p.getSeriousInjury()), home));
            }
        }
        if (dialog instanceof com.fumbbl.ffb.dialog.DialogApothecaryChoiceParameter) {
            // The two answers as the client sends them (DialogApothecaryChoiceHandler :46-54);
            // bb2025 StepApothecary :134-142 keeps the one chosen.
            com.fumbbl.ffb.dialog.DialogApothecaryChoiceParameter p = (com.fumbbl.ffb.dialog.DialogApothecaryChoiceParameter) dialog;
            for (boolean home : sides) {
                out.add(new Candidate("apothecary", "keep old injury",
                    new com.fumbbl.ffb.net.commands.ClientCommandApothecaryChoice(p.getPlayerId(),
                        p.getPlayerStateOld(), p.getSeriousInjuryOld(), p.getPlayerStateOld()), home));
                out.add(new Candidate("apothecary", "take new injury",
                    new com.fumbbl.ffb.net.commands.ClientCommandApothecaryChoice(p.getPlayerId(),
                        p.getPlayerStateNew(), p.getSeriousInjuryNew(), p.getPlayerStateOld()), home));
            }
        }
    }

    /**
     * A turn: select a player (the next sync names him and his action), move the acting player
     * (his squares in the coming syncs, every prefix, longest first: a coach may move in several
     * commands), end his action (deselect), end the turn.
     */
    private void turnCandidates(Game game, int r, List<Candidate> out) {
        boolean home = game.isHomePlaying();
        ServerCommandModelSync next = syncs.get(r);
        String selected = null;
        com.fumbbl.ffb.PlayerAction selectedAction = null;
        boolean leaping = false;
        for (ModelChange change : next.getModelChanges().getChanges()) {
            if (change.getChangeId() == ModelChangeId.ACTING_PLAYER_SET_PLAYER_ID && change.getValue() != null) {
                selected = (String) change.getValue();
            }
            if (change.getChangeId() == ModelChangeId.ACTING_PLAYER_SET_PLAYER_ACTION && change.getValue() != null) {
                selectedAction = (com.fumbbl.ffb.PlayerAction) change.getValue();
            }
            if (change.getChangeId() == ModelChangeId.ACTING_PLAYER_SET_JUMPING && Boolean.TRUE.equals(change.getValue())) {
                leaping = true;
            }
        }
        if (selected != null && selectedAction != null) {
            for (boolean side : new boolean[]{home, !home}) {
                out.add(new Candidate("select", "select " + selected + " " + selectedAction.getName() + (leaping ? " leaping" : ""),
                    new com.fumbbl.ffb.net.commands.ClientCommandActingPlayer(selected, selectedAction, leaping), side));
            }
        }
        boolean switchOnly = next.getReportList().getReports().length == 0;
        for (ModelChange change : next.getModelChanges().getChanges()) {
            ModelChangeId id = change.getChangeId();
            if (id != ModelChangeId.ACTING_PLAYER_SET_PLAYER_ACTION && id != ModelChangeId.FIELD_MODEL_ADD_MOVE_SQUARE
                && id != ModelChangeId.FIELD_MODEL_REMOVE_MOVE_SQUARE && id != ModelChangeId.FIELD_MODEL_ADD_DICE_DECORATION
                && id != ModelChangeId.FIELD_MODEL_REMOVE_DICE_DECORATION) {
                switchOnly = false;
            }
        }
        // Only from a plain Move: a blitz turns blitzMove into blitz by itself (1964366 sync 126).
        // A pass toggles Hail Mary the same way: the client sends the acting player again with
        // HAIL_MARY_PASS or PASS (bb2025 PassLogicModule :137-147; 1963617 sync 1382).
        com.fumbbl.ffb.PlayerAction current = game.getActingPlayer().getPlayerAction();
        // actionIsHmp ? PASS : HAIL_MARY_PASS -- nothing else.
        boolean passToggle = current == com.fumbbl.ffb.PlayerAction.HAIL_MARY_PASS
            ? selectedAction == com.fumbbl.ffb.PlayerAction.PASS
            : (current == com.fumbbl.ffb.PlayerAction.PASS || current == com.fumbbl.ffb.PlayerAction.PASS_MOVE)
                && selectedAction == com.fumbbl.ffb.PlayerAction.HAIL_MARY_PASS;
        if (selected == null && selectedAction != null && switchOnly && game.getActingPlayer().getPlayerId() != null
                && (current == com.fumbbl.ffb.PlayerAction.MOVE || passToggle)
                && selectedAction != current) {
            // The coach switches the acting player to another action before he does anything:
            // the client sends the acting player again with the new action (1964366 sync 747,
            // move -> block), which StepInitSelecting takes as a new selection.
            out.add(new Candidate("select", "switch " + game.getActingPlayer().getPlayerId() + " to " + selectedAction.getName(),
                new com.fumbbl.ffb.net.commands.ClientCommandActingPlayer(game.getActingPlayer().getPlayerId(),
                    selectedAction, leaping), home));
        }
        if (selected == null && leaping && game.getActingPlayer().getPlayerId() != null) {
            // The coach switches Leap on for the player already acting: the client sends the
            // acting player again with leaping set (1964635, file sync 1251).
            out.add(new Candidate("select", "leap " + game.getActingPlayer().getPlayerId(),
                new com.fumbbl.ffb.net.commands.ClientCommandActingPlayer(game.getActingPlayer().getPlayerId(),
                    game.getActingPlayer().getPlayerAction(), true), home));
        }
        if (selected == null && game.getActingPlayer().getPlayerId() != null && game.getActingPlayer().isJumping()) {
            for (ModelChange change : next.getModelChanges().getChanges()) {
                if (change.getChangeId() == ModelChangeId.ACTING_PLAYER_SET_JUMPING && Boolean.FALSE.equals(change.getValue())) {
                    // ... and off again before moving: the acting player re-sent with leaping unset
                    // and the plain move squares back (1966030 sync 123). A failed or finished
                    // leap unsets it in the engine, with a roll; this sync has none.
                    out.add(new Candidate("select", "no leap " + game.getActingPlayer().getPlayerId(),
                        new com.fumbbl.ffb.net.commands.ClientCommandActingPlayer(game.getActingPlayer().getPlayerId(),
                            game.getActingPlayer().getPlayerAction(), false), home));
                    break;
                }
            }
        }
        String acting = game.getActingPlayer().getPlayerId();
        for (ModelChange change : next.getModelChanges().getChanges()) {
            // A blitz target (StepSelectBlitzTarget CLIENT_TARGET_SELECTED): the next sync's
            // target selection state names him.
            if (change.getChangeId() == ModelChangeId.FIELD_MODEL_SET_TARGET_SELECTION_STATE && change.getValue() != null) {
                String target = ((com.fumbbl.ffb.model.TargetSelectionState) change.getValue()).getSelectedPlayerId();
                // A cancel is the acting player named as his own target (bb2025
                // StepSelectBlitzTarget :222-228 -> TargetSelectionState.cancel()).
                if (target == null && acting != null) {
                    target = acting;
                }
                if (target != null) {
                    out.add(new Candidate("blitzTarget", "blitz target " + target,
                        new com.fumbbl.ffb.net.commands.ClientCommandTargetSelected(target), home));
                }
            }
            // A pushback: the next sync puts a player on his new square. While StepPushback has
            // squares up, only the player they push can be named: a chain push moves the second
            // player in the same sync, and StepPushback takes a Pushback naming him, skipping
            // the first push (1964366 sync 115: the chain-pushed player went first, the blocked
            // defender never moved).
            if (change.getChangeId() == ModelChangeId.FIELD_MODEL_SET_PLAYER_COORDINATE && !change.getKey().equals(acting)
                    && (pushedNow(game) == null || pushedNow(game).equals(change.getKey()))) {
                FieldCoordinate c = (FieldCoordinate) change.getValue();
                // The coach whose squares they are sends it first (PushbackLogicModule clicks
                // only isHomeChoice() squares; Side Step hands them to the defender's coach).
                // StepPushback takes either side, so the playing side first named the wrong
                // coach for a Side Step push (1965452 cmd 74).
                boolean chooser = home;
                if (game.getFieldModel().getPushbackSquares() != null) {
                    for (com.fumbbl.ffb.PushbackSquare square : game.getFieldModel().getPushbackSquares()) {
                        if (!square.isLocked()) {
                            chooser = square.isHomeChoice();
                            break;
                        }
                    }
                }
                for (boolean side : new boolean[]{chooser, !chooser}) {
                    out.add(new Candidate("pushback", "push " + change.getKey() + " to " + c,
                        new com.fumbbl.ffb.net.commands.ClientCommandPushback(
                            new com.fumbbl.ffb.Pushback(change.getKey(), side ? c : c.transform())), side));
                }
            }
        }
        // A pushback on the squares StepPushback put on the field (the GUI's choice): a chain push
        // or one that opens a Stand Firm / Side Step question moves nobody in the next sync, so
        // the coordinate rule above finds nothing (1887698 sync 405). The pushed player is the
        // occupant of the square the push comes from (PushbackLogicModule.findPushback).
        if (game.getFieldModel().getPushbackSquares() != null) {
            // The chosen square: StepPushback re-adds it selected and locked (bb2025 StepPushback
            // :137-145), so the next sync names it; it goes first. A chain push into a Stand Firm
            // player moves nobody, and the first square in field order matched partly instead
            // (1963805 sync 2001: (13,4) taken for (12,3)).
            // Every square the sync re-adds selected and locked: a chain push locks the chosen
            // square and the next one in the same sync, so the last one is not the coach's choice
            // (1964649 file 1253: (14,4) chosen, (13,5) the chain push into a Stand Firm player).
            java.util.Set<FieldCoordinate> chosenSquares = new java.util.HashSet<>();
            for (ModelChange change : syncs.get(real.r).getModelChanges().getChanges()) {
                if (change.getChangeId() == ModelChangeId.FIELD_MODEL_ADD_PUSHBACK_SQUARE
                    && change.getValue() instanceof com.fumbbl.ffb.PushbackSquare) {
                    com.fumbbl.ffb.PushbackSquare added = (com.fumbbl.ffb.PushbackSquare) change.getValue();
                    if (added.isSelected() && added.isLocked()) {
                        chosenSquares.add(added.getCoordinate());
                    }
                }
            }
            int firstSquare = out.size();
            for (com.fumbbl.ffb.PushbackSquare square : game.getFieldModel().getPushbackSquares()) {
                if (square.isLocked() || square.getCoordinate() == null) {
                    continue;
                }
                FieldCoordinate origin = pushOrigin(square.getCoordinate(), square.getDirection());
                Player<?> pushed = origin != null ? game.getFieldModel().getPlayer(origin) : null;
                if (pushed == null) {
                    continue;
                }
                FieldCoordinate c = square.getCoordinate();
                boolean side = square.isHomeChoice();
                Candidate cand = new Candidate("pushback", "push " + pushed.getId() + " to " + c + " (square)",
                    new com.fumbbl.ffb.net.commands.ClientCommandPushback(
                        new com.fumbbl.ffb.Pushback(pushed.getId(), side ? c : c.transform())), side);
                if (chosenSquares.contains(c)) {
                    out.add(firstSquare, cand);
                } else {
                    out.add(cand);
                }
            }
        }
        // A block: the coming syncs name the defender (gameSetDefenderId carries him in its key;
        // Game.setDefenderId notifies (GAME_SET_DEFENDER_ID, id, null)); in a blitz one sync later,
        // after the action turns into BLITZ.
        // Multiple Block (bb2025 StepInitSelecting :322-336, :514-525): the coach marks targets
        // (CLIENT_SET_BLOCK_TARGET_SELECTION; the replay's next sync sets the target's selected
        // block / stab bit and the dice decorations), may unmark one, then starts the block with
        // the marked targets (CLIENT_SYNCHRONOUS_MULTI_BLOCK). 1964534 file 2394.
        if (acting != null && game.getActingPlayer().getPlayerAction() == com.fumbbl.ffb.PlayerAction.MULTIPLE_BLOCK) {
            for (ModelChange change : syncs.get(r).getModelChanges().getChanges()) {
                if (change.getChangeId() != ModelChangeId.FIELD_MODEL_SET_PLAYER_STATE || change.getKey() == null
                    || !(change.getValue() instanceof com.fumbbl.ffb.PlayerState)) {
                    continue;
                }
                com.fumbbl.ffb.PlayerState state = (com.fumbbl.ffb.PlayerState) change.getValue();
                if ((state.isSelectedBlockTarget() || state.isSelectedStabTarget())
                    && !game.getFieldModel().isMultiBlockTarget(change.getKey())) {
                    out.add(new Candidate("multiBlock", "set block target " + change.getKey(),
                        new com.fumbbl.ffb.net.commands.ClientCommandSetBlockTargetSelection(change.getKey(),
                            state.isSelectedStabTarget() ? com.fumbbl.ffb.model.BlockKind.STAB : com.fumbbl.ffb.model.BlockKind.BLOCK), home));
                }
            }
            List<com.fumbbl.ffb.model.BlockTarget> targets = new ArrayList<>();
            for (String id : new java.util.TreeSet<>(game.getFieldModel().getMultiBlockTargets())) {
                Player<?> target = game.getPlayerById(id);
                com.fumbbl.ffb.PlayerState state = game.getFieldModel().getPlayerState(target);
                out.add(new Candidate("multiBlock", "unset block target " + id,
                    new com.fumbbl.ffb.net.commands.ClientCommandUnsetBlockTargetSelection(id), home));
                targets.add(new com.fumbbl.ffb.model.BlockTarget(id,
                    state.isSelectedStabTarget() ? com.fumbbl.ffb.model.BlockKind.STAB : com.fumbbl.ffb.model.BlockKind.BLOCK,
                    state.changeSelectedStabTarget(false).changeSelectedBlockTarget(false)));
            }
            // The client sends the targets in the coach's order and StepBlockRollMultiple rolls
            // them in that order (:222); the replay does not show it, so each order is offered
            // (1965521 file 72: the second-marked target rolled first).
            if (targets.size() == 1) {
                out.add(new Candidate("multiBlock", "multi block " + targets.get(0).getPlayerId(),
                    new com.fumbbl.ffb.net.commands.ClientCommandSynchronousMultiBlock(targets), home));
            }
            for (int a = 0; targets.size() == 2 && a < 2; a++) {
                List<com.fumbbl.ffb.model.BlockTarget> order = java.util.Arrays.asList(targets.get(a), targets.get(1 - a));
                out.add(new Candidate("multiBlock", "multi block " + order.get(0).getPlayerId() + "," + order.get(1).getPlayerId(),
                    new com.fumbbl.ffb.net.commands.ClientCommandSynchronousMultiBlock(new ArrayList<>(order)), home));
            }
        }
        // A second block on the same defender (Frenzy, a blitz's next block) names nobody new.
        if (acting != null && game.getDefenderId() != null) {
            out.add(new Candidate("block", "block again " + game.getDefenderId(),
                new com.fumbbl.ffb.net.commands.ClientCommandBlock(acting, game.getDefenderId(), false, false, false, false, false), home));
        }
        // A block whose defender no model change names (the replay's server set him earlier, so
        // gameSetDefenderId is not sent again): the coming block report does (1897800 sync 993).
        if (acting != null) {
            for (int k = r; k < Math.min(r + 6, syncs.size()); k++) {
                String defender = null;
                for (com.fumbbl.ffb.report.IReport report : syncs.get(k).getReportList().getReports()) {
                    if (report instanceof com.fumbbl.ffb.report.ReportBlock) {
                        defender = ((com.fumbbl.ffb.report.ReportBlock) report).getDefenderId();
                    }
                }
                if (defender != null) {
                    if (!defender.equals(game.getDefenderId())) {
                        out.add(new Candidate("block", "block " + defender + " (report)",
                            new com.fumbbl.ffb.net.commands.ClientCommandBlock(acting, defender, false, false, false, false, false), home));
                    }
                    break;
                }
            }
        }
        if (acting != null) {
            // Two syncs wider for a re-roll dialog the replay server clears late, after a dice
            // decoration refresh (1965971 sync 743-746: declined Bloodlust re-roll, then a blitz
            // block without a move).
            for (int k = r; k < Math.min(r + 5, syncs.size()); k++) {
                String defender = null;
                for (ModelChange change : syncs.get(k).getModelChanges().getChanges()) {
                    if (change.getChangeId() == ModelChangeId.GAME_SET_DEFENDER_ID) {
                        defender = change.getKey() != null ? change.getKey() : (String) change.getValue();
                    }
                }
                if (defender != null && reportOf(syncs.get(k), "animalSavagery") != null) {
                    // An Animal Savagery lash-out names its victim the same way (bb2025
                    // AnimalSavageryBehaviour.lashOut :218-221), for any action: no block
                    // target. A block command there returns to the block after the lash-out
                    // (:269-275) and rolls block dice a moving player never rolls (1964053).
                    break;
                }
                if (defender != null) {
                    // A special block (the GUI's block-kind choice): the coming syncs show which
                    // (a Stab: no block roll, the "stab" sound and a stab armour roll; 1964957).
                    // Tried first: a block that stops at a Dump-Off matches either way until the
                    // throw is done (1965025).
                    boolean[] kind = blockKind(r);
                    if (kind != null) {
                        out.add(new Candidate("block", "block " + defender + " kind",
                            new com.fumbbl.ffb.net.commands.ClientCommandBlock(acting, defender,
                                kind[0], kind[1], kind[2], kind[3], kind[4]), home));
                    }
                    out.add(new Candidate("block", "block " + defender,
                        new com.fumbbl.ffb.net.commands.ClientCommandBlock(acting, defender, false, false, false, false, false), home));
                    // A foul names its victim the same way (the action turns into FOUL first),
                    // and Throw Team-Mate its thrown player; a hand-off its catcher.
                    out.add(new Candidate("foul", "foul " + defender,
                        new com.fumbbl.ffb.net.commands.ClientCommandFoul(acting, defender, false), home));
                    // A Chainsaw foul (ClientCommandFoul usingChainsaw; 1964620 file 540-546:
                    // chainsawRoll, then a foulWithChainsaw injury).
                    out.add(new Candidate("foul", "foul " + defender + " chainsaw",
                        new com.fumbbl.ffb.net.commands.ClientCommandFoul(acting, defender, true), home));
                    // Hypnotic Gaze names its victim too (bb2025 StepInitMoving :232-238; 1965773).
                    out.add(new Candidate("gaze", "gaze " + defender,
                        new com.fumbbl.ffb.net.commands.ClientCommandGaze(acting, defender), home));
                    out.add(new Candidate("throwTeamMate", "throw " + defender,
                        new com.fumbbl.ffb.net.commands.ClientCommandThrowTeamMate(acting, defender), home));
                    // Kick Team-Mate is the same command with kicked set (bb2025 StepInitMoving
                    // :226-229, StepInitSelecting :293-306; 1964394 file sync 1520-1525).
                    out.add(new Candidate("kickTeamMate", "kick " + defender,
                        new com.fumbbl.ffb.net.commands.ClientCommandThrowTeamMate(acting, defender, true), home));
                    out.add(new Candidate("handOver", "hand off to " + defender,
                        new com.fumbbl.ffb.net.commands.ClientCommandHandOver(acting, defender), home));
                    break;
                }
            }
            // A gaze or a throw whose negatrait fails names no victim: bb2025 StepInitSelecting
            // :247-253 passes the gaze victim as a step parameter, and the sequence rolls Blood
            // Lust / Bone Head / Really Stupid first (1964002 sync 1631: gazeMove, gaze, then a
            // failed bloodLustRoll). Each adjacent player the action can name.
            PlayerAction declared = game.getActingPlayer().getPlayerAction();
            Player<?> actor = game.getPlayerById(acting);
            FieldCoordinate at = actor != null ? game.getFieldModel().getPlayerCoordinate(actor) : null;
            if (at != null && (declared == PlayerAction.GAZE || declared == PlayerAction.THROW_TEAM_MATE
                || declared == PlayerAction.KICK_TEAM_MATE)) {
                Team own = actor.getTeam();
                Team named = declared == PlayerAction.GAZE ? (own == game.getTeamHome() ? game.getTeamAway() : game.getTeamHome()) : own;
                for (Player<?> p : com.fumbbl.ffb.util.UtilPlayer.findAdjacentPlayers(game, named, at)) {
                    if (declared == PlayerAction.GAZE) {
                        out.add(new Candidate("gaze", "gaze " + p.getId() + " (unnamed)",
                            new com.fumbbl.ffb.net.commands.ClientCommandGaze(acting, p.getId()), home));
                    } else {
                        out.add(new Candidate("throwTeamMate", "throw " + p.getId() + " (unnamed)",
                            new com.fumbbl.ffb.net.commands.ClientCommandThrowTeamMate(acting, p.getId(),
                                declared == PlayerAction.KICK_TEAM_MATE), home));
                    }
                }
            }
            // A pass or a throw: the coming syncs set the target (gameSetPassCoordinate).
            for (int k = r; k < Math.min(r + 3, syncs.size()); k++) {
                FieldCoordinate target = null;
                for (ModelChange change : syncs.get(k).getModelChanges().getChanges()) {
                    if (change.getChangeId() == ModelChangeId.GAME_SET_PASS_COORDINATE && change.getValue() != null) {
                        target = (FieldCoordinate) change.getValue();
                    }
                }
                if (target != null) {
                    FieldCoordinate t = home ? target : target.transform();
                    out.add(new Candidate("pass", "pass to " + target,
                        new com.fumbbl.ffb.net.commands.ClientCommandPass(acting, t), home));
                    out.add(new Candidate("throwTarget", "throw to " + target,
                        new com.fumbbl.ffb.net.commands.ClientCommandThrowTeamMate(acting, t), home));
                    // A hand-off whose catcher no defender change names: the newer server sets
                    // the pass coordinate to the catcher's square (1965586 sync 840).
                    Player<?> catcher = game.getFieldModel().getPlayer(target);
                    if (catcher != null) {
                        out.add(new Candidate("handOver", "hand off to " + catcher.getId() + " (square)",
                            new com.fumbbl.ffb.net.commands.ClientCommandHandOver(acting, catcher.getId()), home));
                    }
                    break;
                }
            }
        }
        // Hit and Run: bb2025 StepHitAndRun takes CLIENT_FIELD_COORDINATE, one of the squares it
        // put up, in the home coach's frame (:94-101); a move there is not its command
        // (1964114, 1965328, 1965838: "block again ... no sync").
        if (acting != null && game.getTurnMode() == com.fumbbl.ffb.TurnMode.HIT_AND_RUN) {
            for (com.fumbbl.ffb.MoveSquare square : game.getFieldModel().getMoveSquares()) {
                FieldCoordinate c = square.getCoordinate();
                out.add(new Candidate("hitAndRun", "hit and run to " + c,
                    new com.fumbbl.ffb.net.commands.ClientCommandFieldCoordinate(home ? c : c.transform()), home));
            }
        }
        // Raiding Party: bb2025 StepRaidingParty puts up the team-mate's free adjacent squares and
        // takes CLIENT_FIELD_COORDINATE, in the home coach's frame (:112-118, :250-259).
        if (acting != null && game.getTurnMode() == com.fumbbl.ffb.TurnMode.RAIDING_PARTY) {
            for (com.fumbbl.ffb.MoveSquare square : game.getFieldModel().getMoveSquares()) {
                FieldCoordinate c = square.getCoordinate();
                out.add(new Candidate("raidingParty", "raiding party to " + c,
                    new com.fumbbl.ffb.net.commands.ClientCommandFieldCoordinate(home ? c : c.transform()), home));
            }
        }
        // Punt: bb2025 StepInitPunt puts up the adjacent squares and takes CLIENT_FIELD_COORDINATE,
        // in the home coach's frame (:92-101, :159-163); a move there is not its command (1964845
        // sync 81: the punt was carried by a deselect).
        if (acting != null && game.getActingPlayer().getPlayerAction() == com.fumbbl.ffb.PlayerAction.PUNT) {
            for (com.fumbbl.ffb.MoveSquare square : game.getFieldModel().getMoveSquares()) {
                FieldCoordinate c = square.getCoordinate();
                out.add(new Candidate("punt", "punt to " + c,
                    new com.fumbbl.ffb.net.commands.ClientCommandFieldCoordinate(home ? c : c.transform()), home));
            }
        }
        // Safe Pair of Hands: bb2025 StepPlaceBall takes CLIENT_FIELD_COORDINATE, one of the
        // adjacent squares it put up, in the home coach's frame (:79-92), from the knocked-down
        // carrier's coach, who need not be the acting one (1965773 sync 2594).
        if (game.getTurnMode() == com.fumbbl.ffb.TurnMode.SAFE_PAIR_OF_HANDS) {
            for (boolean side : new boolean[]{home, !home}) {
                for (com.fumbbl.ffb.MoveSquare square : game.getFieldModel().getMoveSquares()) {
                    FieldCoordinate c = square.getCoordinate();
                    out.add(new Candidate("placeBall", "place ball at " + c,
                        new com.fumbbl.ffb.net.commands.ClientCommandFieldCoordinate(side ? c : c.transform()), side));
                }
            }
        }
        // Trickster: bb2025 StepTrickster puts up the eligible squares, flips homePlaying to the
        // defender's coach (:186-191) and takes CLIENT_FIELD_COORDINATE from him, transformed
        // when the away coach sends it (:128-139); the replay shows the choice as the trickster
        // animation (1965813 sync 661).
        if (game.getTurnMode() == com.fumbbl.ffb.TurnMode.TRICKSTER) {
            for (boolean side : new boolean[]{home, !home}) {
                for (com.fumbbl.ffb.MoveSquare square : game.getFieldModel().getMoveSquares()) {
                    FieldCoordinate c = square.getCoordinate();
                    out.add(new Candidate("trickster", "trickster to " + c,
                        new com.fumbbl.ffb.net.commands.ClientCommandFieldCoordinate(side ? c : c.transform()), side));
                }
            }
        }
        if (acting != null) {
            List<FieldCoordinate> path = new ArrayList<>();
            // How far the replay's server moved before it waited again: the first sync that
            // puts up move squares after a step (StepInitMoving waits with the squares shown).
            int waitedAt = 0;
            for (int k = r; k < Math.min(r + 40, syncs.size()); k++) {
                boolean activationChange = false;
                boolean squaresUp = false;
                for (ModelChange change : syncs.get(k).getModelChanges().getChanges()) {
                    if (change.getChangeId() == ModelChangeId.FIELD_MODEL_ADD_MOVE_SQUARE) {
                        squaresUp = true;
                    }
                    if (change.getChangeId() == ModelChangeId.ACTING_PLAYER_SET_PLAYER_ID) {
                        activationChange = true;
                    }
                    if (change.getChangeId() == ModelChangeId.FIELD_MODEL_SET_PLAYER_COORDINATE && acting.equals(change.getKey())) {
                        FieldCoordinate c = (FieldCoordinate) change.getValue();
                        if (path.isEmpty() || !path.get(path.size() - 1).equals(c)) {
                            path.add(c);
                        }
                    }
                }
                if (squaresUp && waitedAt == 0 && !path.isEmpty()) {
                    waitedAt = path.size();
                }
                if (activationChange) {
                    break;
                }
            }
            FieldCoordinate from = game.getFieldModel().getPlayerCoordinate(game.getPlayerById(acting));
            Player<?> mover = game.getPlayerById(acting);
            // A coach's move onto the square the player stands on: UtilServerPlayerMove.isValidMove
            // (:45-53) checks only the from-square, so the server takes a step there (a track number
            // on that square, the move count up, no coordinate change; 1964479 sync 196, a Bone
            // Head player who had just stood up and stepped).
            if (path.isEmpty() && from != null) {
                boolean ownSquareTrack = false;
                for (int k = r; k < Math.min(r + 3, syncs.size()) && !ownSquareTrack; k++) {
                    for (ModelChange change : syncs.get(k).getModelChanges().getChanges()) {
                        if (change.getChangeId() == ModelChangeId.ACTING_PLAYER_SET_PLAYER_ID) {
                            break;
                        }
                        if (change.getChangeId() == ModelChangeId.FIELD_MODEL_ADD_TRACK_NUMBER
                            && change.getValue() instanceof com.fumbbl.ffb.TrackNumber
                            && from.equals(((com.fumbbl.ffb.TrackNumber) change.getValue()).getCoordinate())) {
                            ownSquareTrack = true;
                            break;
                        }
                    }
                }
                if (ownSquareTrack) {
                    FieldCoordinate own = home ? from : from.transform();
                    out.add(new Candidate("move", "move " + acting + " onto its own square " + from,
                        new com.fumbbl.ffb.net.commands.ClientCommandMove(acting, own, new FieldCoordinate[]{own}, null), home));
                }
            }
            if (mover != null && mover.hasSkillProperty(com.fumbbl.ffb.model.property.NamedProperties.movesRandomly)) {
                // Ball & Chain: the coach clicks one offered square and StepMoveBallAndChain
                // (mixed :170-190) scatters from its direction; the squares he ends on are no path
                // (1964763 sync 42-44).
                for (com.fumbbl.ffb.MoveSquare square : game.getFieldModel().getMoveSquares()) {
                    FieldCoordinate c = square.getCoordinate();
                    out.add(new Candidate("move", "ball and chain " + acting + " toward " + c,
                        new com.fumbbl.ffb.net.commands.ClientCommandMove(acting, home ? from : from.transform(),
                            new FieldCoordinate[]{home ? c : c.transform()}, null), home));
                }
                path.clear();
            }
            if (path.isEmpty() && !(mover != null && mover.hasSkillProperty(com.fumbbl.ffb.model.property.NamedProperties.movesRandomly))) {
                // A move that fails before the first square (Really Stupid, Bone-head, ...) shows
                // no square: one step onto an offered move square stands for the coach's click.
                for (com.fumbbl.ffb.MoveSquare square : game.getFieldModel().getMoveSquares()) {
                    path.add(square.getCoordinate());
                    break;
                }
            }
            // The length where the replay waited is tried first: a move whose first syncs stop at a
            // dialog (an Animal Savagery lash-out, then Getting Even; 1964053 sync 2200) matches
            // at every length until the dialog is answered, and a longer one then runs on past
            // the replay's wait.
            List<Integer> lengths = new ArrayList<>();
            if (waitedAt > 0 && waitedAt < path.size()) {
                lengths.add(waitedAt);
            }
            for (int n = path.size(); n >= 1; n--) {
                if (n != waitedAt || lengths.isEmpty()) {
                    lengths.add(n);
                }
            }
            for (int n : lengths) {
                FieldCoordinate[] to = new FieldCoordinate[n];
                for (int i = 0; i < n; i++) {
                    to[i] = home ? path.get(i) : path.get(i).transform();
                }
                out.add(new Candidate("move", "move " + acting + " " + n + " to " + path.get(n - 1),
                    new com.fumbbl.ffb.net.commands.ClientCommandMove(acting, home ? from : from.transform(), to, null), home));
            }
            // The coach re-declares the acting player's action (the GUI's action menu on the
            // acting player): steps that take CLIENT_ACTING_PLAYER with a player run
            // UtilServerSteps.changePlayerAction (bb2025 StepInitThrowTeamMate :116-118, which
            // then re-picks the thrown team-mate: throwTeamMateMove, throwTeamMate; 1964011 sync 183).
            // A FOUL_MOVE player's foul click turns the action into FOUL in one sync and names
            // the victim in the next (bb2025 StepInitMoving :192-197 dispatchPlayerAction(FOUL);
            // 1963638 file 597-598): that is the foul command, not a re-declaration.
            boolean namesDefender = false;
            for (int k = r + 1; k < Math.min(r + 3, syncs.size()); k++) {
                for (ModelChange change : syncs.get(k).getModelChanges().getChanges()) {
                    if (change.getChangeId() == ModelChangeId.GAME_SET_DEFENDER_ID && change.getKey() != null) {
                        namesDefender = true;
                    }
                }
            }
            if (r < syncs.size() && !namesDefender) {
                for (ModelChange change : syncs.get(r).getModelChanges().getChanges()) {
                    if (change.getChangeId() == ModelChangeId.ACTING_PLAYER_SET_PLAYER_ID) {
                        break;
                    }
                    if (change.getChangeId() == ModelChangeId.ACTING_PLAYER_SET_PLAYER_ACTION
                        && change.getValue() instanceof PlayerAction
                        && change.getValue() != game.getActingPlayer().getPlayerAction()) {
                        out.add(new Candidate("select", "redeclare " + acting + " " + change.getValue(),
                            new com.fumbbl.ffb.net.commands.ClientCommandActingPlayer(acting, (PlayerAction) change.getValue(), false), home));
                        break;
                    }
                }
            }
            // Fumblerooskie: the acting ball carrier drops the ball in the square it is about to
            // leave (bb2025 StepInitSelecting :337-345, StepInitMoving :270-278: ballMoving,
            // ReportFumblerooskie, fumblerooskiePending). The replay shows the report in the
            // move's sync (1966129 file 382-393, 1964586).
            // Raiding Party: the acting player's skill use at INIT_SELECTING dispatches
            // RAIDING_PARTY (bb2025 StepInitSelecting :358-361); the replay reports the skillUse
            // with skillUse moveOpenTeamMate (1964685 file 1506).
            for (int k = r; k < Math.min(r + 3, syncs.size()); k++) {
                JsonObject su = reportOf(syncs.get(k), "skillUse");
                Player<?> raider = game.getPlayerById(acting);
                // skillUse / playerId may be JSON null (minimal-json getString throws on null).
                JsonValue suPlayer = su != null ? su.get("playerId") : null;
                JsonValue suKind = su != null ? su.get("skillUse") : null;
                if (suPlayer != null && suPlayer.isString() && acting.equals(suPlayer.asString())
                    && suKind != null && suKind.isString() && "moveOpenTeamMate".equals(suKind.asString()) && raider != null) {
                    com.fumbbl.ffb.model.skill.Skill raid = raider.getSkillWithProperty(com.fumbbl.ffb.model.property.NamedProperties.canMoveOpenTeamMate);
                    if (raid != null) {
                        out.add(new Candidate("skillUse", "use raiding party " + acting,
                            new com.fumbbl.ffb.net.commands.ClientCommandUseSkill(raid, true, acting, null, false), home));
                    }
                    break;
                }
            }
            for (int k = r; k < Math.min(r + 3, syncs.size()); k++) {
                JsonObject fr = reportOf(syncs.get(k), "fumblerooskie");
                JsonValue frPlayer = fr != null ? fr.get("playerId") : null;
                if (frPlayer != null && frPlayer.isString() && acting.equals(frPlayer.asString())) {
                    out.add(new Candidate("fumblerooskie", "use fumblerooskie " + acting,
                        new com.fumbbl.ffb.net.commands.ClientCommandUseFumblerooskie(), home));
                    break;
                }
            }
            out.add(new Candidate("deselect", "deselect " + acting,
                new com.fumbbl.ffb.net.commands.ClientCommandActingPlayer(null, null, false), home));
        }
        out.add(new Candidate("endTurn", "end turn", new ClientCommandEndTurn(game.getTurnMode(), new HashMap<>()), home));
    }

    static String waiting(GameState gs) {
        Game game = gs.getGame();
        Object dialog = game.getDialogParameter();
        return "step " + (gs.getCurrentStep() != null ? gs.getCurrentStep().getId() : null)
            + " turnMode " + game.getTurnMode()
            + " dialog " + (dialog != null ? dialog.getClass().getSimpleName() : null)
            + " acting " + game.getActingPlayer().getPlayerId();
    }

    /**
     * The parts of a sync both servers decide: model changes, reports, animation, sound. Player
     * markers are left out: the server sends each coach's marks from its database
     * (GameState.updatePlayerMarkings), not from a step, and the replay client ignores them
     * (ClientCommandHandlerModelSync.IGNORE_PLAYER_MARKER). Known drift D2: pushback squares are
     * left out too -- the newer server sends them once, already selected, after the coach's choice,
     * where this engine sends them when StepPushback starts; they only show the client its options
     * (the step checks the choice against its own squares). {@code null} for a sync with nothing else.
     */
    static String text(ServerCommandModelSync sync) {
        JsonObject o = sync.toJsonValue();
        if (fieldMarkersOnly(o)) {
            return null;
        }
        JsonObject t = new JsonObject();
        boolean content = false;
        for (String key : new String[]{"modelChangeList", "reportList", "animation", "sound"}) {
            JsonValue v = o.get(key);
            if (v == null || v.isNull()) {
                continue;
            }
            if ("modelChangeList".equals(key) && v.isObject() && v.asObject().get("modelChangeArray") != null) {
                JsonArray kept = new JsonArray();
                boolean passBlockEnd = endsPassBlock(v.asObject().get("modelChangeArray").asArray());
                for (JsonValue mc : v.asObject().get("modelChangeArray").asArray()) {
                    String id = mc.isObject() ? mc.asObject().getString("modelChangeId", "") : "";
                    if (passBlockEnd && "actingPlayerSetOldPlayerState".equals(id)) {
                        continue; // drift D9
                    }
                    if ("gameSetLastTurnMode".equals(id)) {
                        // drift D18: derived, Game.setTurnMode :183-186 sets it from the turn mode
                        // it replaces (its own gameSetTurnMode is compared); the 2011-era protocol
                        // has no such change.
                        continue;
                    }
                    if ("gameSetWaitingForOpponent".equals(id)) {
                        // drift D17 (ReplayFollower's start gate): turn-timer bookkeeping
                        // (UtilServerDialog.showDialog :16-18 / hideDialog :25); no rule reads it,
                        // and the 2011-era servers set it around dialogs 3.2.0 shows without it.
                        continue;
                    }
                    if (!"fieldModelAddPlayerMarker".equals(id) && !"fieldModelRemovePlayerMarker".equals(id)
                        && !leaderMark(id, mc) && !id.endsWith("PushbackSquare") && !impossibleSquare(id, mc)
                        && !goingForItUnset(id, mc)) {
                        // gameSetFinished carries the server's wall clock (Game.setFinished(new
                        // Date())): compared without its value.
                        kept.add("gameSetFinished".equals(id)
                            ? new JsonObject().add("modelChangeId", id).add("modelChangeKey", JsonValue.NULL)
                                .add("modelChangeValue", JsonValue.NULL)
                            : downNotConfused(id, withoutBrilliantCoaching(id, targetSelectionAsSent(id, mc))));
                    }
                }
                kept = withoutMoveSquareRefresh(kept);
                content |= !kept.isEmpty();
                v = new JsonObject().add("modelChangeArray", kept);
            } else if ("reportList".equals(key) && v.isObject() && v.asObject().get("reports") != null) {
                // Roll modifiers are kept in hash sets: their order follows object identity, not
                // the rules (a probe's copy listed "Dirty Player" first, the replay second).
                JsonArray reports = new JsonArray();
                for (JsonValue rep : v.asObject().get("reports").asArray()) {
                    if (!notStalledAfterAll(rep)) {
                        reports.add(rep.isObject() ? sortedModifiers(selfBreatheFireWithoutAttacker(mascotFallbackAsTeamReRoll(rep.asObject()))) : rep);
                    }
                }
                content |= !reports.isEmpty();
                v = new JsonObject().add("reports", reports);
            } else if ("animation".equals(key) && v.isObject() && v.asObject().get("animationType") != null
                && v.asObject().get("animationType").isString() && "kick".equals(v.asObject().get("animationType").asString())) {
                // drift D21: the kick animation's start is the kicker's square, display only.
                // StepKickoffAnimation :81-85 draws it from a fixed square (2,8) / (27,8) when no
                // kicking player was named (bb2016 names none); the 2011-era servers drew it from
                // a player (1105882 sync 59: [17,4] against [27,8]). Compared without it.
                JsonObject a = new JsonObject();
                for (JsonObject.Member m : v.asObject()) {
                    a.add(m.getName(), "startCoordinate".equals(m.getName()) ? JsonValue.NULL : m.getValue());
                }
                v = a;
                content = true;
            } else {
                content = true;
            }
            t.add(key, v);
        }
        return content ? t.toString() : null;
    }

    /**
     * Known drift D11: a move-square refresh. Both servers re-send the move squares once more than
     * a move needs (UtilServerPlayerMove.updateMoveSquares removes every square and adds the new
     * set), at different points: the newer server when the move command arrives (1966096 sync 63,
     * the old squares again), this engine when StepInitMoving waits again after the move (the new
     * squares again). Within one sync a square removed and added back with the identical value
     * changes nothing; such pairs are dropped on both sides. A square whose dodge or rush roll
     * changed is not identical and stays.
     */
    static JsonArray withoutMoveSquareRefresh(JsonArray changes) {
        List<JsonValue> list = new ArrayList<>();
        changes.forEach(list::add);
        boolean[] drop = new boolean[list.size()];
        for (int i = 0; i < list.size(); i++) {
            if (drop[i] || !isMoveSquare(list.get(i), "fieldModelRemoveMoveSquare")) {
                continue;
            }
            JsonValue value = list.get(i).asObject().get("modelChangeValue");
            for (int k = i + 1; k < list.size(); k++) {
                if (!drop[k] && isMoveSquare(list.get(k), "fieldModelAddMoveSquare")
                        && value != null && value.equals(list.get(k).asObject().get("modelChangeValue"))) {
                    drop[i] = true;
                    drop[k] = true;
                    break;
                }
            }
        }
        JsonArray out = new JsonArray();
        for (int i = 0; i < list.size(); i++) {
            if (!drop[i]) {
                out.add(list.get(i));
            }
        }
        return out;
    }

    /**
     * D11 across syncs: the newer server's move-square refresh can fall into two syncs (1964053
     * syncs 399-409), so the within-sync cancel misses it and the pair rides the carry to the end.
     * A carried remove and a carried add of the identical square are the same refresh and cancel.
     */
    /** The open multiple-block dialog holds a kept die for the target. */
    static boolean dieKept(Game game, String targetId) {
        if (!(game.getDialogParameter() instanceof com.fumbbl.ffb.dialog.DialogReRollBlockForTargetsPropertiesParameter)) {
            return false;
        }
        for (com.fumbbl.ffb.model.BlockRollProperties roll
            : ((com.fumbbl.ffb.dialog.DialogReRollBlockForTargetsPropertiesParameter) game.getDialogParameter()).getBlockRolls()) {
            if (targetId.equals(roll.getTargetId())) {
                return roll.getSelectedIndex() >= 0;
            }
        }
        return false;
    }

    /** The replay's next blockChoice report for the target (within 20 syncs) names this die. */
    boolean replayKeepsAhead(int r, String targetId, int dieIndex) {
        return replayKeeps(r, targetId, dieIndex, false);
    }

    /** As replayKeepsAhead, and the target is not re-rolled before that report. */
    boolean replayKeeps(int r, String targetId, int dieIndex) {
        return replayKeeps(r, targetId, dieIndex, true);
    }

    private boolean replayKeeps(int r, String targetId, int dieIndex, boolean notReRolledFirst) {
        for (int k = r; k < Math.min(r + 20, syncs.size()); k++) {
            for (com.fumbbl.ffb.report.IReport report : syncs.get(k).getReportList().getReports()) {
                // the target is re-rolled first (StepBlockRollMultiple :247: a ReportBlock opens
                // each re-roll): no die is kept yet (1965521 file 73)
                if (notReRolledFirst && report instanceof com.fumbbl.ffb.report.ReportBlock
                    && targetId.equals(((com.fumbbl.ffb.report.ReportBlock) report).getDefenderId())) {
                    return false;
                }
                if (report instanceof com.fumbbl.ffb.report.ReportBlockChoice
                    && targetId.equals(((com.fumbbl.ffb.report.ReportBlockChoice) report).getDefenderId())) {
                    return ((com.fumbbl.ffb.report.ReportBlockChoice) report).getDiceIndex() == dieIndex;
                }
            }
        }
        return false;
    }

    static final String DIALOG_CLOSE =
        "{\"modelChangeId\":\"gameSetDialogParameter\",\"modelChangeKey\":null,\"modelChangeValue\":null}";
    static final String WAITING_ON =
        "{\"modelChangeId\":\"gameSetWaitingForOpponent\",\"modelChangeKey\":null,\"modelChangeValue\":true}";
    static final String WAITING_OFF =
        "{\"modelChangeId\":\"gameSetWaitingForOpponent\",\"modelChangeKey\":null,\"modelChangeValue\":false}";

    /** Replay sync r holds a dialog close and nothing else (waiting flags aside). */
    boolean onlyDialogClose(int r) {
        if (r >= items.size() || !items.get(r).contains(DIALOG_CLOSE)) {
            return false;
        }
        for (String item : items.get(r)) {
            if (!item.equals(DIALOG_CLOSE) && !item.equals(WAITING_ON) && !item.equals(WAITING_OFF)) {
                return false;
            }
        }
        return true;
    }

    /**
     * The newer server asks a defender's coach about Dodge on every block; Java 3.2.0 asks only
     * when there is a choice (mixed StepBlockDodge :82-83 findDodgeChoice) and otherwise uses it
     * with the same report and state. The replay's question -- a skill-use dialog, its close and
     * the waiting flag on and off -- is left in the carry with nothing to match it and spoils a
     * later comparison (1966060 file 72-73, carried for hundreds of decisions). A complete round
     * trip in the carry cancels.
     */
    /**
     * The newest replays ask the defender about Dodge on every Stumble (a client setting,
     * defaultValueKey "dodgeBlockAlways"); Java asks only for a chain push, a sideline push or a
     * push over the half (mixed StepBlockDodge.findDodgeChoice :103-143) and otherwise uses Dodge
     * when the defender has tackle zones (AbstractDodgingBehaviour :43-55). When the coach chose
     * to use it the outcome is the same: the replay's syncs then hold exactly one Dodge dialog
     * round trip more (1966130 file 88-90). A coach who declined still differs: the skillUse
     * report's "used" does not match.
     */
    static boolean onlyDodgeDialogRoundTrip(Map<String, Integer> balance) {
        Map<String, Integer> extra = new HashMap<>();
        for (Map.Entry<String, Integer> e : balance.entrySet()) {
            if (e.getValue() > 0) {
                return false;
            }
            if (e.getValue() < 0) {
                extra.put(e.getKey(), -e.getValue());
            }
        }
        if (extra.size() != 4 || extra.values().stream().anyMatch(n -> n != 1)
            || !extra.containsKey(DIALOG_CLOSE) || !extra.containsKey(WAITING_ON) || !extra.containsKey(WAITING_OFF)) {
            return false;
        }
        return extra.keySet().stream().anyMatch(item -> item.startsWith("{\"modelChangeId\":\"gameSetDialogParameter\"")
            && item.contains("\"dialogId\":\"skillUse\"") && item.contains("\"skill\":\"Dodge\""));
    }

    /**
     * Known limit K8 (server version): this Java cancels Sidestep when the attacker has Grab
     * (bb2025 SidestepBehaviour :43-58, Grab's CancelSkillProperty canChooseOwnPushedBackSquare,
     * also for a chain push in the Grab player's block), so the attacker picks the square from the
     * normal ones; the newer server asks the defender's coach (skillUse Sidestep dialog, waiting
     * on/off, the sidestep squares, a pushback report with pushbackMode sideStep). When the
     * defender's square is one Java offers too, the follower's push names it and the players end
     * on the same squares. Then the two sides differ only in that dialog traffic and the pushback
     * squares shown (1964473 file 2140-2142). A square Java does not offer still differs: the
     * coordinates do not match.
     */
    static boolean onlySidestepChoice(Map<String, Integer> balance) {
        boolean sidestep = false;
        Map<String, Integer> rest = new HashMap<>();
        for (Map.Entry<String, Integer> e : balance.entrySet()) {
            String item = e.getKey();
            if (e.getValue() == 0) {
                continue;
            }
            if (e.getValue() < 0 && (item.startsWith("{\"modelChangeId\":\"gameSetDialogParameter\"")
                && item.contains("\"dialogId\":\"skillUse\"") && item.contains("\"skill\":\"Sidestep\"")
                || item.startsWith("{\"reportId\":\"pushback\"") && item.contains("\"pushbackMode\":\"sideStep\""))) {
                sidestep = true;
                continue;
            }
            if (item.startsWith("{\"modelChangeId\":\"fieldModelAddPushbackSquare\"")
                || item.startsWith("{\"modelChangeId\":\"fieldModelRemovePushbackSquare\"")
                || item.startsWith("{\"reportId\":\"pushback\"")) {
                continue;
            }
            if (e.getValue() < 0 && (item.equals(DIALOG_CLOSE) || item.equals(WAITING_ON) || item.equals(WAITING_OFF))) {
                continue;
            }
            rest.put(item, e.getValue());
        }
        return sidestep && rest.isEmpty();
    }

    /**
     * Known limit K7 (server version): this Java's bb2025 BreakTackle (ffb-common
     * skill/bb2025/BreakTackle.java :28-45) is a dodge modifier applied whenever the skill is
     * unused, so the dodgeRoll report carries "Break Tackle ST n" and the lower minimum and the
     * skill is marked used. The newer server rolls the dodge plain and, on a failure, offers the
     * modifier in a reRollModifierChoice dialog (1966116 file 386-388: dodgeRoll 2 vs 3 failed,
     * the dialog, skillUse Break Tackle used). Same die, same outcome: the two sides then differ
     * only in the dodge report and that dialog traffic. A plain success in the replay is taken
     * too (Java has marked the skill used where the replay has not; a later dodge in the same
     * action would differ and stop there).
     */
    static boolean onlyBreakTackleDodge(Map<String, Integer> balance) {
        String javaDodge = null;
        String replayDodge = null;
        boolean replaySkillUse = false;
        boolean replayDialog = false;
        for (Map.Entry<String, Integer> e : balance.entrySet()) {
            String item = e.getKey();
            int n = e.getValue();
            if (n == 0) {
                continue;
            }
            if (n == 1 && javaDodge == null && item.startsWith("{\"reportId\":\"dodgeRoll\"")
                && item.contains("\"successful\":true") && item.contains("Break Tackle")) {
                javaDodge = item;
            } else if (n == 1 && item.startsWith("{\"modelChangeId\":\"actingPlayerMarkSkillUsed\"")
                && item.contains("Break Tackle")) {
                // Java marked it; the replay did not (a plain success)
            } else if (n == -1 && replayDodge == null && item.startsWith("{\"reportId\":\"dodgeRoll\"")
                && !item.contains("Break Tackle")) {
                replayDodge = item;
            } else if (n == -1 && item.startsWith("{\"reportId\":\"skillUse\"")
                && item.contains("\"skill\":\"Break Tackle\"") && item.contains("\"used\":true")) {
                replaySkillUse = true;
            } else if (n == -1 && item.startsWith("{\"modelChangeId\":\"gameSetDialogParameter\"")
                && item.contains("\"dialogId\":\"reRollModifierChoice\"")) {
                replayDialog = true;
            } else if (n == -1 && item.equals(DIALOG_CLOSE)) {
                // the choice dialog closing
            } else {
                return false;
            }
        }
        if (javaDodge == null || replayDodge == null
            || !field(javaDodge, "playerId").equals(field(replayDodge, "playerId"))
            || !field(javaDodge, "roll").equals(field(replayDodge, "roll"))) {
            return false;
        }
        boolean replayPassed = replayDodge.contains("\"successful\":true");
        return replayPassed ? !replaySkillUse && !replayDialog : replaySkillUse;
    }

    /**
     * K2: a Projectile Vomit blitz. This engine's bb2025 StepEndBlocking :388 lets the blitzer
     * move on (`canMoveOn`, :398-405: blitzMove, the target selection cleared, new move squares);
     * the newer server ends the activation with its next sync (1965980 sync 206). The vomit and
     * its outcome match; Java alone adds the move-on items. Taken when those are the only
     * difference; the coach's next command (a deselect or the next player) ends the activation in
     * Java too.
     */
    static boolean onlyVomitBlitzMovesOn(Map<String, Integer> balance) {
        boolean vomit = false;
        boolean blitzMove = false;
        for (Map.Entry<String, Integer> e : balance.entrySet()) {
            String item = e.getKey();
            int n = e.getValue();
            if (item.startsWith("{\"reportId\":\"projectileVomit\"")) {
                vomit |= n == 0;
                if (n != 0) {
                    return false;
                }
                continue;
            }
            if (n == 0) {
                continue;
            }
            if (n < 0) {
                return false;
            }
            if (item.equals("{\"modelChangeId\":\"actingPlayerSetPlayerAction\",\"modelChangeKey\":null,\"modelChangeValue\":\"blitzMove\"}")) {
                blitzMove = n == 1;
            } else if (!item.equals("{\"modelChangeId\":\"fieldModelSetTargetSelectionState\",\"modelChangeKey\":null,\"modelChangeValue\":null}")
                && !item.startsWith("{\"modelChangeId\":\"fieldModelAddMoveSquare\"")) {
                return false;
            }
        }
        return vomit && blitzMove;
    }

    /**
     * K2, second half: the command after a vomit step-over ends the activation. Java takes back
     * the move squares it added; the replay's deactivation sync carries what the newer server
     * set when it ended the activation (actingPlayerSetHasTriggeredEffect, the target selection
     * cleared -- Java cleared it with the vomit; 1963649 sync 397-398).
     */
    static boolean onlyVomitDeactivation(Map<String, Integer> balance) {
        for (Map.Entry<String, Integer> e : balance.entrySet()) {
            String item = e.getKey();
            int n = e.getValue();
            if (n == 0) {
                continue;
            }
            boolean ok = n > 0
                ? item.startsWith("{\"modelChangeId\":\"fieldModelRemoveMoveSquare\"")
                : n == -1 && (item.equals("{\"modelChangeId\":\"actingPlayerSetHasTriggeredEffect\",\"modelChangeKey\":null,\"modelChangeValue\":true}")
                    || item.equals("{\"modelChangeId\":\"fieldModelSetTargetSelectionState\",\"modelChangeKey\":null,\"modelChangeValue\":null}"));
            if (!ok) {
                return false;
            }
        }
        return true;
    }

    /**
     * The only difference is one dialog close an earlier partial pick left in the carry, which
     * Java had already sent (1966055 sync 883-886: every replay dialog there closes in place).
     * Taken only when the close is the carry's; both end with no dialog open.
     */
    static boolean onlyLateDialogClose(Map<String, Integer> balance) {
        boolean close = false;
        for (Map.Entry<String, Integer> e : balance.entrySet()) {
            if (e.getValue() == 0) {
                continue;
            }
            if (e.getValue() == -1 && e.getKey().equals(DIALOG_CLOSE) && !close) {
                close = true;
            } else {
                return false;
            }
        }
        return close;
    }

    /**
     * K20: the newer server counts a possible Diving Tackle in a move square's minimumRollDodge;
     * Java builds it from the dodge modifiers only (UtilServerPlayerMove :161-166) and offers
     * Diving Tackle at the dodge (1966130 command 174: Java 4+, replay 6+). Move squares are the
     * client's hints; taken when only their roll targets differ: the same squares added and
     * removed on both sides.
     */
    static boolean onlyMoveSquareTargets(Map<String, Integer> balance) {
        Map<String, Integer> squares = new HashMap<>();
        boolean any = false;
        for (Map.Entry<String, Integer> e : balance.entrySet()) {
            String item = e.getKey();
            int n = e.getValue();
            if (n == 0) {
                continue;
            }
            String kind;
            if (item.startsWith("{\"modelChangeId\":\"fieldModelAddMoveSquare\"")) {
                kind = "add";
            } else if (item.startsWith("{\"modelChangeId\":\"fieldModelRemoveMoveSquare\"")) {
                kind = "remove";
            } else {
                return false;
            }
            any = true;
            squares.merge(kind + coordinateOf(item), n, Integer::sum);
        }
        return any && squares.values().stream().allMatch(v -> v == 0);
    }

    /** The "coordinate":[x,y] of an item, as text ("" when absent). */
    private static String coordinateOf(String item) {
        java.util.regex.Matcher m = java.util.regex.Pattern.compile("\"coordinate\":(\\[[-0-9]+,[-0-9]+\\])").matcher(item);
        return m.find() ? m.group(1) : "";
    }

    /** The raw value of a top-level "name": field of a JSON item ("" when absent). */
    private static String field(String item, String name) {
        java.util.regex.Matcher m = java.util.regex.Pattern.compile("\"" + name + "\":(\"[^\"]*\"|[-0-9]+)").matcher(item);
        return m.find() ? m.group(1) : "";
    }

    static void cancelDialogRoundTrip(Map<String, Integer> carry) {
        for (String item : new ArrayList<>(carry.keySet())) {
            if (!item.startsWith("{\"modelChangeId\":\"gameSetDialogParameter\"")
                || !item.contains("\"dialogId\":\"skillUse\"")) {
                continue;
            }
            if (!(carry.getOrDefault(DIALOG_CLOSE, 0) > 0 && carry.getOrDefault(WAITING_ON, 0) > 0
                && carry.getOrDefault(WAITING_OFF, 0) > 0)) {
                return;
            }
            for (String k : new String[]{item, DIALOG_CLOSE, WAITING_ON, WAITING_OFF}) {
                int n = carry.get(k) - 1;
                if (n == 0) {
                    carry.remove(k);
                } else {
                    carry.put(k, n);
                }
            }
        }
    }

    static void cancelMoveSquareRefresh(Map<String, Integer> carry) {
        for (String item : new ArrayList<>(carry.keySet())) {
            if (!item.contains("\"fieldModelRemoveMoveSquare\"")) {
                continue;
            }
            String add = item.replace("\"fieldModelRemoveMoveSquare\"", "\"fieldModelAddMoveSquare\"");
            Integer removes = carry.get(item);
            Integer adds = carry.get(add);
            if (removes == null || adds == null) {
                continue;
            }
            int n = Math.min(removes, adds);
            if (removes == n) {
                carry.remove(item);
            } else {
                carry.put(item, removes - n);
            }
            if (adds == n) {
                carry.remove(add);
            } else {
                carry.put(add, adds - n);
            }
        }
    }

    /**
     * Known drift D12: move squares shown and taken back within one command. After a move into the
     * end zone this engine adds the squares around the scorer and removes them when the activation
     * ends (StepInitMoving waits once more, then the touchdown ends the drive), where the newer
     * server sends neither (1963680 sync 2017-2024, five squares). Move squares are compared by
     * their net effect over the matched syncs: for each identical square, its adds less its
     * removes, the engine's against the replay's. Equal nets leave equal squares in both models.
     * Every other item counts one by one. Returns how many items the two sides differ by.
     */
    static int offWithNetMoveSquares(Map<String, Integer> balance) {
        int off = 0;
        Map<String, Integer> net = new HashMap<>();
        for (Map.Entry<String, Integer> e : balance.entrySet()) {
            String item = e.getKey();
            if (item.startsWith("{\"modelChangeId\":\"fieldModelAddMoveSquare\"")) {
                net.merge(item.substring(item.indexOf(",\"modelChangeKey\"")), e.getValue(), Integer::sum);
            } else if (item.startsWith("{\"modelChangeId\":\"fieldModelRemoveMoveSquare\"")) {
                net.merge(item.substring(item.indexOf(",\"modelChangeKey\"")), -e.getValue(), Integer::sum);
            } else {
                off += Math.abs(e.getValue());
            }
        }
        for (int v : net.values()) {
            off += Math.abs(v);
        }
        return off;
    }

    private static boolean isMoveSquare(JsonValue change, String id) {
        return change.isObject() && id.equals(change.asObject().getString("modelChangeId", ""));
    }

    /**
     * A coach's field marker: ServerCommandHandlerSetMarker (:54-67) answers CLIENT_SET_MARKER
     * outside the step stack with a sync holding only the marker's change; like player markers it
     * is no rules decision (1963990 sync after the end of a move). A sync that also holds anything
     * else (bb2020 StepApplyKickoffResult :287-309 marks players during a kick-off) is kept whole.
     */
    static boolean fieldMarkersOnly(JsonObject o) {
        for (String key : new String[]{"animation", "sound"}) {
            JsonValue v = o.get(key);
            if (v != null && !v.isNull()) {
                return false;
            }
        }
        JsonValue reports = o.get("reportList");
        if (reports != null && reports.isObject() && reports.asObject().get("reports") != null
            && !reports.asObject().get("reports").asArray().isEmpty()) {
            return false;
        }
        JsonValue list = o.get("modelChangeList");
        if (list == null || !list.isObject() || list.asObject().get("modelChangeArray") == null) {
            return false;
        }
        JsonArray changes = list.asObject().get("modelChangeArray").asArray();
        if (changes.isEmpty()) {
            return false;
        }
        for (JsonValue mc : changes) {
            String id = mc.isObject() ? mc.asObject().getString("modelChangeId", "") : "";
            if (!"fieldModelAddFieldMarker".equals(id) && !"fieldModelRemoveFieldMarker".equals(id)) {
                return false;
            }
        }
        return true;
    }

    /**
     * Known drift D6: this engine's StepStallingPlayer (:46-55) reports "did not stall after all"
     * whenever the acting player scores, staller detected or not; the newer FUMBBL server only after
     * a ReportStallerDetected (1965452: a touchdown with no detection carries no such report, syncs
     * 1150 -> 1156 carry both). Left out on both sides.
     */
    static boolean notStalledAfterAll(JsonValue rep) {
        return rep.isObject() && "playerEvent".equals(rep.asObject().getString("reportId", ""))
            && "did not stall after all".equals(rep.asObject().getString("message", ""));
    }

    /**
     * Known drift D7: a failed Mascot that falls back to the team re-roll. This engine's bb2025
     * RollMechanic.useTeamReRoll (:445) reports the source it was given, "Mascot TRR"; the newer
     * FUMBBL server reports "Team ReRoll" (1965586 sync 452: mascotUsed reRollUsed=true, then the
     * reRoll report). Compared as "Team ReRoll" on both sides.
     * Known drift D15: the newer FUMBBL server names a spent team re-roll "Leader" (the same
     * turnDataSetReRolls change as this engine's "Team ReRoll"; 1964459, 1963629, 1964809 sync
     * 533). Also compared as "Team ReRoll": a real Leader re-roll against a team re-roll still
     * differs in the team re-roll count.
     */
    static JsonObject mascotFallbackAsTeamReRoll(JsonObject rep) {
        JsonValue source = rep.get("reRollSource");
        String src = source != null && source.isString() ? source.asString() : "";
        if ("reRoll".equals(rep.getString("reportId", ""))
            && ("Mascot TRR".equals(src) || "Leader".equals(src))) {
            JsonObject copy = new JsonObject(rep);
            copy.set("reRollSource", "Team ReRoll");
            return copy;
        }
        return rep;
    }

    /**
     * Known drift D10: a Breathe Fire or Projectile Vomit that hits the player using it (a roll of
     * 1). This engine's injury report has no attacker; the newer FUMBBL server names that player
     * as the attacker of his own injury (1963679 sync 2767, 1965389 sync 941). Compared without the
     * attacker on both sides when it is the defender. The Chainsaw kickback too: bb2025
     * StepBlockChainsaw :179 and mixed StepFoulChainsaw :138 pass a null attacker, the newer
     * server the wielder (17 stops on 12-13, e.g. 1964089, 1965958, 1964531).
     */
    static JsonObject selfBreatheFireWithoutAttacker(JsonObject rep) {
        String injuryType = rep.getString("injuryType", "");
        if ("injury".equals(rep.getString("reportId", ""))
            && ("breatheFire".equals(injuryType) || "projectileVomit".equals(injuryType) || "chainsaw".equals(injuryType))
            && rep.get("attackerId") != null && rep.get("attackerId").isString()
            && rep.getString("attackerId", "").equals(rep.getString("defenderId", null))) {
            JsonObject copy = new JsonObject(rep);
            copy.set("attackerId", JsonValue.NULL);
            return copy;
        }
        return rep;
    }

    static List<JsonValue> reports(ServerCommandModelSync sync) {
        List<JsonValue> out = new ArrayList<>();
        JsonValue reports = sync.toJsonValue().get("reportList");
        if (reports != null && reports.isObject() && reports.asObject().get("reports") != null) {
            for (JsonValue r : reports.asObject().get("reports").asArray()) {
                if (r.isObject()) {
                    out.add(r);
                }
            }
        }
        return out;
    }

    /** Direction names as the reports write them (Direction.getName), as (dx, dy) on the field. */
    static int[] delta(String direction) {
        switch (direction) {
            case "North": return new int[]{0, -1};
            case "Northeast": return new int[]{1, -1};
            case "East": return new int[]{1, 0};
            case "Southeast": return new int[]{1, 1};
            case "South": return new int[]{0, 1};
            case "Southwest": return new int[]{-1, 1};
            case "West": return new int[]{-1, 0};
            case "Northwest": return new int[]{-1, -1};
            default: return new int[]{0, 0};
        }
    }

    /**
     * Known drift D4: this engine offers move squares that need a roll above 6 (a 7+ dodge), the
     * newer server leaves them out. Move squares only show the client where it can go.
     */
    static boolean impossibleSquare(String id, JsonValue mc) {
        if (!"fieldModelAddMoveSquare".equals(id) && !"fieldModelRemoveMoveSquare".equals(id)) {
            return false;
        }
        JsonValue v = mc.asObject().get("modelChangeValue");
        return v != null && v.isObject()
            && (v.asObject().getInt("minimumRollDodge", 0) > 6 || v.asObject().getInt("minimumRollGfi", 0) > 6);
    }

    /** A report with its "...Modifiers" string arrays sorted. */
    static JsonObject sortedModifiers(JsonObject report) {
        JsonObject out = new JsonObject();
        for (JsonObject.Member m : report) {
            JsonValue v = m.getValue();
            if (m.getName().endsWith("Modifiers") && v.isArray()) {
                List<String> names = new ArrayList<>();
                for (JsonValue x : v.asArray()) {
                    names.add(x.toString());
                }
                java.util.Collections.sort(names);
                JsonArray sorted = new JsonArray();
                for (String n : names) {
                    sorted.add(JsonValue.readFrom(n));
                }
                v = sorted;
            }
            out.add(m.getName(), v);
        }
        return out;
    }

    /**
     * FIELD_MODEL_SET_TARGET_SELECTION_STATE carries the FieldModel's TargetSelectionState object
     * itself, and the server serializes a sync when its send queue gets to it: the replay shows the
     * state as a later step left it (committed, with playerStateOld; that step sends
     * targetSelectionCommitted on its own). Those two fields are left out on both sides, and the
     * status as well: a blitzer failing to stand up shows FAILED already in the selection's sync
     * (1965086 sync 267, the failed stand-up roll in 269; 1964308 sync 990).
     */
    static JsonValue targetSelectionAsSent(String id, JsonValue mc) {
        if (!"fieldModelSetTargetSelectionState".equals(id)) {
            return mc;
        }
        JsonObject copy = JsonValue.readFrom(mc.toString()).asObject();
        JsonValue value = copy.get("modelChangeValue");
        if (value != null && value.isObject()) {
            value.asObject().remove("targetSelectionStatusIsCommitted");
            value.asObject().remove("playerStateOld");
            value.asObject().remove("targetSelectionStatus");
        }
        return copy;
    }

    /**
     * Known drift D5: the newer FUMBBL server folds a Brilliant Coaching re-roll into the team
     * re-rolls (turnDataSetReRolls and turnDataSetReRollsBrilliantCoachingOneDrive move together)
     * and its dialogs list TRR only; this engine lists ReRollProperty.BRILLIANT_COACHING as well
     * (bb2025 RollMechanic :530). The property is left out of the dialogs' reRollProperties on
     * both sides (1964834, 1966030: the first block after a Brilliant Coaching kick-off).
     */
    /**
     * Known drift D8: a Really Stupid player who fails while standing up. This engine's bb2025
     * ReallyStupidBehaviour (:164-166) makes him PRONE and inactive; the newer FUMBBL server also
     * sets the confused bit (1965586 sync 1319: 515 = PRONE | CONFUSED where this engine sends 3),
     * and the bit stays into his next activation (sync 1602: old state 771, standing 770). Player
     * states are compared without the confused bit; a confusion difference still shows in the
     * confusionRoll reports.
     */
    /**
     * Known drift D9: the end of a Pass Block. This engine's StepPassBlock (mixed :194-199) gives
     * the turn back to the thrower with ActingPlayer.setPlayer, setPlayerAction, setHasPassed and
     * the saved move, never setOldPlayerState; the newer FUMBBL server also sends
     * actingPlayerSetOldPlayerState (1964114 sync 3188: 257, in the sync whose
     * gameSetLastTurnMode is "passBlock"). That sync's old-state change is left out on both sides.
     */
    /**
     * Known drift D14: the newer FUMBBL server unsets the going-for-it flag before it lets go of
     * the acting player (1965813 file 1117: a failed Take Root, the re-roll declined, then
     * actingPlayerSetGoingForIt false and the acting player cleared); this engine sends no such
     * change. Nothing reads the flag of a released acting player. The unset is left out of the
     * comparison on both sides; it was carried on for 1,600 syncs and spoilt a later chain push
     * into a Sidestep player (sync 2720).
     */
    static boolean goingForItUnset(String id, JsonValue mc) {
        if (!"actingPlayerSetGoingForIt".equals(id) || !mc.isObject()) {
            return false;
        }
        JsonValue v = mc.asObject().get("modelChangeValue");
        return v != null && v.isBoolean() && !v.asBoolean();
    }

    static boolean endsPassBlock(JsonArray changes) {
        for (JsonValue mc : changes) {
            if (mc.isObject() && "gameSetLastTurnMode".equals(mc.asObject().getString("modelChangeId", ""))) {
                JsonValue value = mc.asObject().get("modelChangeValue");
                if (value != null && value.isString() && "passBlock".equals(value.asString())) {
                    return true;
                }
            }
        }
        return false;
    }

    /** The replay's last raw state per player, for confusedBitOnly. */
    final Map<String, Integer> replayStates = new HashMap<>();
    /** Players whose confused bit the replay set as they went down PRONE (D8; this engine has none). */
    final java.util.Set<String> proneConfused = new java.util.HashSet<>();

    /**
     * The replay sync's player-state changes that differ from the player's previous state in the
     * confused bit only, as (playerId, state without the bit); records every state it reads.
     */
    List<Object[]> confusedBitOnly(ServerCommandModelSync sync) {
        List<Object[]> out = new ArrayList<>();
        JsonValue mcl = sync.toJsonValue().get("modelChangeList");
        if (mcl == null || !mcl.isObject() || mcl.asObject().get("modelChangeArray") == null) {
            return out;
        }
        for (JsonValue mc : mcl.asObject().get("modelChangeArray").asArray()) {
            if (!mc.isObject() || !"fieldModelSetPlayerState".equals(mc.asObject().getString("modelChangeId", ""))) {
                continue;
            }
            JsonValue key = mc.asObject().get("modelChangeKey");
            JsonValue value = mc.asObject().get("modelChangeValue");
            if (key == null || !key.isString() || value == null || !value.isNumber()) {
                continue;
            }
            int state = value.asInt();
            Integer before = replayStates.put(key.asString(), state);
            boolean wasConfused = before != null && (before & 0x200) != 0;
            if ((state & 0x200) != 0 && !wasConfused) {
                // D8's origin: the bit set as the player goes down PRONE (this engine: PRONE alone).
                // A player already PRONE confused afterwards is not D8: a failed Blood Lust bite
                // confuses him in both engines (1963724 file 1794-1796: 3 -> 515).
                boolean goesDown = before == null || (before & 0xff) != com.fumbbl.ffb.PlayerState.PRONE;
                if ((state & 0xff) == com.fumbbl.ffb.PlayerState.PRONE && goesDown) {
                    proneConfused.add(key.asString());
                } else {
                    proneConfused.remove(key.asString());
                }
            }
            if (wasConfused && (state & 0x200) == 0 && proneConfused.remove(key.asString())
                    && (before ^ state) == 0x200) {
                out.add(new Object[]{key.asString(), state});
            }
        }
        return out;
    }

    static JsonValue downNotConfused(String id, JsonValue mc) {
        if (!("fieldModelSetPlayerState".equals(id) || "actingPlayerSetOldPlayerState".equals(id)) || !mc.isObject()) {
            return mc;
        }
        JsonValue v = mc.asObject().get("modelChangeValue");
        if (v == null || !v.isNumber()) {
            return mc;
        }
        int state = v.asInt();
        if ((state & 0x200) != 0) {
            JsonObject copy = new JsonObject(mc.asObject());
            copy.set("modelChangeValue", state & ~0x200);
            return copy;
        }
        return mc;
    }

    static JsonValue withoutBrilliantCoaching(String id, JsonValue mc) {
        if (!"gameSetDialogParameter".equals(id) || !mc.isObject()) {
            return mc;
        }
        JsonValue value = mc.asObject().get("modelChangeValue");
        if (value == null || !value.isObject()) {
            return mc;
        }
        JsonValue props = value.asObject().get("reRollProperties");
        if (props == null || !props.isArray()) {
            return mc;
        }
        // Known drift D13: the order of reRollProperties. This engine adds TRR before MASCOT
        // (bb2025 StepBlockRoll :333-345); the newer FUMBBL server lists MASCOT first (1966075
        // sync 85: [MASCOT, TRR]). The dialog offers a set either way, so the list is compared
        // sorted, on both sides.
        List<String> names = new ArrayList<>();
        List<String> original = new ArrayList<>();
        boolean dropped = false;
        for (JsonValue p : props.asArray()) {
            String name = p.isString() ? p.asString() : p.toString();
            original.add(name);
            if ("BRILLIANT_COACHING".equals(name)) {
                dropped = true;
            } else {
                names.add(name);
            }
        }
        java.util.Collections.sort(names);
        // Known drift D16: the newer FUMBBL server names The Ballista in a Throw Team-Mate re-roll
        // dialog; this engine asks with no skill (bb2025 ThrowTeamMateBehaviour :113,
        // askForReRollIfAvailable(..., null, ...)) and takes The Ballista as a CLIENT_USE_SKILL
        // (TheBallistaBehaviour). Compared without it on both sides (1965043 sync 115).
        JsonValue skill = value.asObject().get("skill");
        boolean ballista = skill != null && skill.isString() && "The Ballista".equals(skill.asString());
        if (!dropped && !ballista && names.equals(original)) {
            return mc;
        }
        JsonArray kept = new JsonArray();
        for (String name : names) {
            kept.add(name);
        }
        JsonObject newValue = JsonValue.readFrom(value.toString()).asObject();
        newValue.set("reRollProperties", kept);
        if (ballista) {
            newValue.set("skill", JsonValue.NULL);
        }
        JsonObject copy = JsonValue.readFrom(mc.toString()).asObject();
        copy.set("modelChangeValue", newValue);
        return copy;
    }

    /**
     * Known drift D1: the newer FUMBBL server marks the Leader skill used when the Leader re-roll is
     * not available (seen at the end of a setup and with Master Chef); this engine keeps that in
     * {@code TurnData.leaderState} (bb2025 RollMechanic :441-443) and never marks the skill. No
     * decision reads the mark, so it is left out of the comparison on both sides.
     */
    static boolean leaderMark(String id, JsonValue mc) {
        if (!"playerMarkSkillUsed".equals(id) && !"playerMarkSkillUnused".equals(id)) {
            return false;
        }
        JsonValue value = mc.asObject().get("modelChangeValue");
        return value != null && value.isString() && "Leader".equals(value.asString());
    }

    /** The dice a sync's reports show, as (field, value), in report order. */
    static List<Object[]> dice(ServerCommandModelSync sync, String homeTeamId) {
        List<Object[]> out = new ArrayList<>();
        JsonValue reports = sync.toJsonValue().get("reportList");
        if (reports != null && reports.isObject() && reports.asObject().get("reports") != null) {
            for (JsonValue r : reports.asObject().get("reports").asArray()) {
                if (!r.isObject()) {
                    continue;
                }
                JsonObject report = r.asObject();
                String reportId = report.getString("reportId", "");
                if ("blockChoice".equals(reportId)) {
                    continue; // repeats the blockRoll report's dice (ReportBlockChoice :89), rolls none
                }
                if ("injury".equals(reportId) && "EVERYTHING_BUT_CAS".equals(report.getString("skipInjuryParts", ""))) {
                    continue; // the second report of an injury pair (the CAS one carries the same dice)
                }
                if ("cheeringFans".equals(reportId) && homeTeamId != null) {
                    // bb2025 StepApplyKickoffResult.handleCheeringFans :478-487: home, then away,
                    // each re-rolled once on a 1 with a Team Mascot. The report shows only the
                    // final die and which teams re-rolled, so a re-rolled team's first die was a 1.
                    java.util.Set<String> reRolled = new java.util.HashSet<>();
                    JsonValue ids = report.get("teamIdsReRolledCheeringFangs");
                    if (ids != null && ids.isArray()) {
                        ids.asArray().forEach(x -> reRolled.add(x.isString() ? x.asString() : ""));
                    }
                    String group = "r" + out.size();
                    for (String side : new String[]{"rollHome", "rollAway"}) {
                        boolean home = "rollHome".equals(side);
                        boolean again = home ? reRolled.contains(homeTeamId)
                            : reRolled.stream().anyMatch(id -> !id.equals(homeTeamId));
                        if (again) {
                            out.add(new Object[]{side, 1, group + "." + side + "First"});
                        }
                        out.add(new Object[]{side, report.getInt(side, 0), group + "." + side});
                    }
                    continue;
                }
                if ("secretWeaponBan".equals(reportId)) {
                    // bb2025 StepEndTurn.reportSecretWeaponsUsed :716-719: a 2d6 per player, reported
                    // as its total (0 = an automatic ban, no roll). Inverted: two dice with that
                    // total (the ban reads only the total).
                    JsonValue rolls = report.get("rolls");
                    if (rolls != null && rolls.isArray()) {
                        for (JsonValue t : rolls.asArray()) {
                            int total = t.isNumber() ? t.asInt() : 0;
                            if (total >= 2) {
                                int first = Math.max(1, total - 6);
                                String group = "r" + out.size();
                                out.add(new Object[]{"secretWeaponDie", first, group});
                                out.add(new Object[]{"secretWeaponDie", total - first, group});
                            }
                        }
                    }
                    continue;
                }
                if ("coinThrow".equals(reportId)) {
                    JsonValue heads = report.get("coinThrowHeads");
                    if (heads != null && heads.isBoolean()) {
                        out.add(new Object[]{"coin", heads.asBoolean() ? 1 : 2, "coin"});
                    }
                    continue;
                }
                int start = out.size();
                walk(report, out, "r" + out.size());
                if ("injury".equals(reportId) && report.get("defenderId") != null && report.get("defenderId").isString()) {
                    // Tagged with the injured player (see injuredPlayer): Java rolls an injury
                    // when the player drops and reports it later, at the apothecary step.
                    String injured = report.getString("defenderId", null);
                    for (int i = start; i < out.size(); i++) {
                        Object[] d = out.get(i);
                        out.set(i, new Object[]{d[0], d[1], d[2], injured});
                    }
                }
            }
        }
        return out;
    }

    /**
     * The player a StepDropFallingPlayers injury roll is for, from the asking frame (bb2025
     * StepDropFallingPlayers: :156 the defender, :192 / :202 the acting player); null otherwise.
     * Java rolls the injury when the player drops and reports it at the apothecary step, where a
     * multiple block lists the defending team first (MultiBlock :40-41). So the attacker's roll in
     * one target's block comes before the other target's in time but after it in the reports
     * (1965521 follower syncs 66 and 71: the attacker took the target's 6,6 / 1,6).
     */
    static String injuredPlayer(Game game) {
        if (game == null || game.getActingPlayer() == null) {
            return null;
        }
        for (StackTraceElement e : new Throwable().getStackTrace()) {
            if (e.getClassName().equals("com.fumbbl.ffb.server.step.bb2025.shared.StepDropFallingPlayers")) {
                switch (e.getLineNumber()) {
                    case 156:
                        return game.getDefenderId();
                    case 192:
                    case 202:
                        return game.getActingPlayer().getPlayerId();
                    default:
                        return null;
                }
            }
        }
        return null;
    }

    /** (field, value, group): the group is the report and field path, one multi-die roll. */
    private static void walk(JsonObject o, List<Object[]> out, String group) {
        for (JsonObject.Member m : o) {
            String k = m.getName();
            JsonValue v = m.getValue();
            boolean rollKey = k.matches(".*[Rr]oll.*") && !"minimumRoll".equals(k) && !"reRolled".equals(k);
            // A 0 is no die: ReportReRoll's roll is the Loner / Pro die, 0 when none was thrown.
            if (v.isNumber() && rollKey) {
                if (v.asInt() != 0) {
                    out.add(new Object[]{k, v.asInt(), group + "." + k});
                }
            } else if (v.isArray()) {
                int n = 0;
                for (JsonValue x : v.asArray()) {
                    if (x.isNumber() && rollKey && x.asInt() != 0) {
                        out.add(new Object[]{k, x.asInt(), group + "." + k});
                    } else if (x.isObject()) {
                        walk(x.asObject(), out, group + "." + k + "[" + n + "]");
                    }
                    n++;
                }
            } else if (v.isObject()) {
                walk(v.asObject(), out, group + "." + k);
            }
        }
    }

    static String clip(String s) {
        return s.length() <= 400 ? s : s.substring(0, 400) + "...";
    }
}
