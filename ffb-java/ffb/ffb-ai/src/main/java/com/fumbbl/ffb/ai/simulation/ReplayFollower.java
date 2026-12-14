package com.fumbbl.ffb.ai.simulation;

import com.eclipsesource.json.JsonArray;
import com.eclipsesource.json.JsonObject;
import com.eclipsesource.json.JsonValue;
import com.fumbbl.ffb.FactoryType;
import com.fumbbl.ffb.GameStatus;
import com.fumbbl.ffb.ai.parity.ParityRunner;
import com.fumbbl.ffb.dialog.DialogCoinChoiceParameter;
import com.fumbbl.ffb.json.UtilJson;
import com.fumbbl.ffb.model.Game;
import com.fumbbl.ffb.model.Team;
import com.fumbbl.ffb.model.change.ModelChange;
import com.fumbbl.ffb.model.change.ModelChangeId;
import com.fumbbl.ffb.net.NetCommandFactory;
import com.fumbbl.ffb.net.commands.ServerCommandModelSync;
import com.fumbbl.ffb.server.GameState;
import com.fumbbl.ffb.server.factory.SequenceGeneratorFactory;
import com.fumbbl.ffb.server.step.generator.Kickoff;
import com.fumbbl.ffb.server.step.generator.SequenceGenerator;
import com.fumbbl.ffb.server.util.UtilSkillBehaviours;

import java.io.File;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.ArrayList;
import java.util.List;
import java.util.logging.Level;
import java.util.logging.Logger;

/**
 * FINISH_BACKLOG R6.1b (REPLAY_PARITY_PLAN N1): the start of a FUMBBL replay as a game tape.
 *
 * <p>The replay's {@code serverGameState} is decoded and turned into the start-of-game position as
 * {@link FumbblReplayParser} does ({@code dropUnknownInducements}, {@code startOfGame}); its model
 * syncs are applied model-level, with the parser's clean-up of what this engine version does not
 * know, up to the sync that opens the coin choice. That sync is the first kick-off: in every
 * edition the last pregame step pushes {@code Kickoff(withCoinChoice = true)} onto a stack that
 * holds nothing else (bb2025 StepBuyInducements :583, bb2020 StepBuyCardsAndInducements :655,
 * bb2016 StepSpectators :60), and the pregame sequences it pushes above it have run once the
 * dialog shows. So the follower loads the game into a GameState ({@code GameState.initFrom}, the
 * way {@code TapeReplay} and the Rust {@code tape_replay} load a tape), pushes the edition's
 * Kickoff with the coin choice, and starts it.
 *
 * <p>Output per replay, the R6.1a tape format: {@code init.json} (the GameState JSON), {@code
 * meta.json}, an empty {@code dice.tape} and a {@code commands.jsonl} that holds only the end line
 * with the state hash, so both replayers check their loaded game against Java's.
 *
 * <p>Gate (printed): the followed game after the start must equal the replay's game after the
 * coin-choice sync, as canonical JSON ({@link FumbblReplayParser#canonicalGameJson}; the wall-clock
 * {@code gameTime} aside); the paths that
 * differ are listed and both texts written beside the tape.
 *
 * <p>Usage: {@code ReplayFollower <outRoot> <file.ffbr>...}; one line per replay.
 */
public final class ReplayFollower {

    /**
     * UPSTREAM_BACKLOG U1.3: the upstream server this jar's engine is (docs/UPSTREAM_MERGE.md:
     * base 1888d612, version 3.2.0). U1.4's merged jar names the merged head here.
     */
    static final String ORACLE_REVISION = "3.2.0";

    /** {@code --follow}: after the start, follow the replay (R6.1c / R6.1d, {@link ReplayFollow}). */
    static boolean FOLLOW;

    /**
     * {@code --recut} (UPSTREAM_BACKLOG U2.3; with {@code --follow}): after the follow stops, the
     * replay is followed again from its next kick-off, and so on to its end, so a limit costs a
     * drive, not the rest of the game. Each segment starts as R6.1b starts the game: the game
     * from the replay's syncs up to the end of the drive (the bb2025 StepEndTurn sync that
     * reports turnEnd and leaves the game in SETUP), the edition's Kickoff pushed onto an empty
     * stack (bb2025 StepEndTurn :376-405 pushes it onto a stack that holds nothing else). Its tape
     * is written to {@code <outRoot>/<id>_k<N>} (N: the game's N-th kick-off, the coin choice's
     * being 1) and reported on a {@code RECUT <id>_k<N> ...} line after the replay's line.
     * Off by default: the suites keep the single follow.
     */
    static boolean RECUT;

    /** The RECUT lines of the replay at hand, printed after its line. */
    static final StringBuilder RECUT_LINES = new StringBuilder();

    private ReplayFollower() {
    }

    public static void main(String[] args) throws Exception {
        Logger.getLogger("").setLevel(Level.WARNING);
        Logger.getLogger("org.eclipse.jetty").setLevel(Level.OFF);
        if (args.length < 2) {
            System.err.println("usage: ReplayFollower <outRoot> <file.ffbr>...");
            System.exit(2);
        }
        File outRoot = new File(args[0]);
        HeadlessFantasyFootballServer server = new HeadlessFantasyFootballServer();
        boolean failed = false;
        for (int i = 1; i < args.length; i++) {
            if ("--follow".equals(args[i])) {
                FOLLOW = true;
                continue;
            }
            if ("--recut".equals(args[i])) {
                RECUT = true;
                continue;
            }
            File file = new File(args[i]);
            String id = file.getName().replaceFirst("\\.ffbr$", "");
            String verdict;
            RECUT_LINES.setLength(0);
            try {
                verdict = start(server, file, new File(outRoot, id));
            } catch (Exception | LinkageError e) {
                verdict = "ERROR " + e;
                e.printStackTrace();
            }
            System.out.println(id + " " + verdict);
            // U2.3: the re-cut segments, after the replay's own line (which still ends with the
            // first stop); "RECUT " lines start with no replay id, so the stop parsers skip them.
            System.out.print(RECUT_LINES);
            System.out.flush();
            failed |= !verdict.startsWith("EQUAL");
        }
        System.exit(failed ? 1 : 0);
    }

    static String start(HeadlessFantasyFootballServer server, File file, File outDir) throws Exception {
        FumbblReplayParser.CUR = new FumbblReplayParser.PerReplay();
        JsonObject root = UtilJson.gunzip(Files.readAllBytes(file.toPath())).asObject();
        JsonArray commandArray = root.get("commandArray").asArray();
        Game endGame = ReplayStartDump.decodeGameState(file, server);
        if (endGame == null) {
            return "NO_GAME_STATE";
        }
        int startIdx = -1;
        for (int i = 0; i < commandArray.size(); i++) {
            if ("serverGameState".equals(commandArray.get(i).asObject().getString("netCommandId", ""))) {
                startIdx = i + 1;
                break;
            }
        }
        Game game = FumbblReplayParser.startOfGame(endGame);
        // startOfGame is the client replayer's start (ClientReplayer.createGame / addTeam); it keeps
        // the end-of-game used-skill marks, which a client never reads. A server's game starts with
        // none (the pregame syncs mark anything used before the kick-off), and the engine reads
        // them: a Leader still marked used made Java's half start send playerMarkSkillUnused.
        for (Team team : new Team[]{game.getTeamHome(), game.getTeamAway()}) {
            for (com.fumbbl.ffb.model.Player<?> player : team.getPlayers()) {
                for (com.fumbbl.ffb.model.skill.SkillUsageType type : com.fumbbl.ffb.model.skill.SkillUsageType.values()) {
                    player.resetUsedSkills(type, game);
                }
            }
        }
        // startOfGame drops only mercenaries and RAISED_FROM_DEAD (ClientReplayer.addTeam :468-473);
        // a Plague Ridden rotter (bb2025 UtilServerInjury.raisePlayer :278-310, id killedId + "R" +
        // n) stayed in from the end-of-game teams and Java packed it into the box at the end of the
        // first setup (1964555 file 710: serverAddPlayer 18481391R1). Every player a later
        // serverAddPlayer brings is left out: before the cut the add below puts it back, after it
        // the engine raises it itself.
        for (int i = startIdx; i < commandArray.size(); i++) {
            JsonObject cmdObj = commandArray.get(i).asObject();
            if ("serverAddPlayer".equals(cmdObj.getString("netCommandId", ""))) {
                JsonValue added = cmdObj.get("player");
                JsonValue addedId = added != null && added.isObject() ? added.asObject().get("playerId") : null;
                com.fumbbl.ffb.model.Player<?> present = addedId != null && addedId.isString()
                    ? game.getPlayerById(addedId.asString()) : null;
                if (present != null) {
                    game.getFieldModel().remove(present);
                    present.getTeam().removePlayer(present);
                }
            }
        }
        NetCommandFactory factory = new NetCommandFactory(server);

        ServerCommandModelSync coinChoiceSync = null;
        int cut = -1;
        String expected = null;
        long expectedGameTime = 0;
        boolean expectedWaiting = false;
        JsonObject stateJson = null;
        java.util.Set<String> unknownPrayers = new java.util.HashSet<>();
        ReplayFollow follow = new ReplayFollow(server);
        follow.outDir = outDir;
        follow.homeTeamId = game.getTeamHome().getId();
        boolean recut = FOLLOW && RECUT;
        // U2.3: every sync given to the follow ({cmd index, sync, noOps, resends}), the follow's
        // sync index -> cmd index, and the drive ends that may start a kick-off ({cmd index, game}).
        List<Object[]> fed = new ArrayList<>();
        List<Integer> followIdx = new ArrayList<>();
        List<Object[]> driveEnds = new ArrayList<>();
        // U2.3: each team's Leader state in the current half as the replay reports it (trackLeaders).
        java.util.Map<String, com.fumbbl.ffb.LeaderState> leaderStates = new java.util.HashMap<>();
        outDir.mkdirs();
        for (int i = startIdx; i < commandArray.size(); i++) {
            JsonObject cmdObj = commandArray.get(i).asObject();
            String netCommandId = cmdObj.getString("netCommandId", "");
            if (!"serverModelSync".equals(netCommandId)) {
                // FumbblReplayParser.parseFile :874-889: the commands that change the Game.
                switch (netCommandId) {
                    case "serverAddPlayer": {
                        com.fumbbl.ffb.net.commands.ServerCommandAddPlayer add = (com.fumbbl.ffb.net.commands.ServerCommandAddPlayer)
                            factory.forJsonValue(game.getRules(), commandArray.get(i));
                        FumbblReplayParser.handleAddPlayer(game, add);
                        // The added player comes with the end-of-game used-skill marks, as the
                        // start teams do (1965043 file 7: star 1271012S1 hired with The Ballista
                        // used, first used at follower sync 415); the same reset as above.
                        com.fumbbl.ffb.model.Player<?> added = game.getPlayerById(add.getPlayer().getId());
                        if (added != null && coinChoiceSync == null) {
                            for (com.fumbbl.ffb.model.skill.SkillUsageType type : com.fumbbl.ffb.model.skill.SkillUsageType.values()) {
                                added.resetUsedSkills(type, game);
                            }
                        }
                        break;
                    }
                    case "serverZapPlayer":
                        FumbblReplayParser.handleZapPlayer(game, (com.fumbbl.ffb.net.commands.ServerCommandZapPlayer)
                            factory.forJsonValue(game.getRules(), commandArray.get(i)));
                        break;
                    case "serverUnzapPlayer":
                        FumbblReplayParser.handleUnzapPlayer(game, (com.fumbbl.ffb.net.commands.ServerCommandUnzapPlayer)
                            factory.forJsonValue(game.getRules(), commandArray.get(i)));
                        break;
                    default:
                        break;
                }
                continue;
            }
            if (coinChoiceSync == null) {
                collectUnknownPrayers(game, cmdObj, unknownPrayers);
            }
            ServerCommandModelSync sync = decodeSync(game, factory, cmdObj, commandArray.get(i));
            if (sync == null) {
                if (coinChoiceSync == null) {
                    return "UNPARSABLE_SYNC " + i;
                }
                break; // the followed part ends before it
            }
            if (recut) {
                trackLeaders(sync, game, leaderStates);
            }
            if (coinChoiceSync == null && opensCoinChoice(sync)) {
                coinChoiceSync = sync;
                cut = i;
                addUnknownPrayerSkills(game, commandArray, unknownPrayers);
                // The GameState, loaded as a tape is loaded, from the game before this sync.
                stateJson = new JsonObject();
                stateJson.add("game", game.toJsonValue());
                sync.getModelChanges().applyTo(game, FumbblReplayParser.IGNORE_PLAYER_MARKER);
                expectedGameTime = game.getGameTime();
                expectedWaiting = game.isWaitingForOpponent();
                expected = FumbblReplayParser.canonicalGameJson(game);
            } else {
                List<String> noOps = coinChoiceSync != null ? ballNoOps(sync, game) : null;
                List<String> resends = coinChoiceSync != null ? setupResends(sync, game) : null;
                sync.getModelChanges().applyTo(game, FumbblReplayParser.IGNORE_PLAYER_MARKER);
                if (noOps != null) {
                    feed(follow, fed, followIdx, i, sync, noOps, resends);
                    if (recut && endsDrive(sync, game)) {
                        driveEnds.add(new Object[]{i, game.toJsonValue(), new java.util.HashMap<>(leaderStates)});
                    }
                }
                continue;
            }
            if (coinChoiceSync != null) {
                feed(follow, fed, followIdx, i, sync, java.util.Collections.emptyList(), java.util.Collections.emptyList());
            }
        }
        if (coinChoiceSync == null) {
            return "NO_KICKOFF";
        }

        GameState gameState = new GameState(server);
        gameState.initFrom(game.getRules(), stateJson);
        gameState.setStatus(GameStatus.ACTIVE);
        Game followed = gameState.getGame();
        restorePrayerState(gameState);
        UtilSkillBehaviours.registerBehaviours(followed, server.getDebugLog());
        server.setCoaches(followed.getTeamHome().getCoach(), followed.getTeamAway().getCoach());
        if (System.getenv("FFB_FOLLOW_SHADOW") != null) {
            // the replay's own game from the same start, advanced by its syncs (ReplayFollow.shadowCheck)
            GameState shadowState = new GameState(server);
            shadowState.initFrom(game.getRules(), stateJson);
            follow.shadow = shadowState.getGame();
        }
        SequenceGeneratorFactory seqFactory = followed.getFactory(FactoryType.Factory.SEQUENCE_GENERATOR);
        ((Kickoff) seqFactory.forName(SequenceGenerator.Type.Kickoff.name()))
            .pushSequence(new Kickoff.SequenceParams(gameState, true));
        // Started under the follower's eye: its first sync is the replay's coin-choice sync.
        ReplayFollow.Attempt first = follow.begin();
        gameState.startNextStep();
        HeadlessFantasyFootballServer.SYNC_LISTENER = null;
        first.settle();
        String startStop = first.stop;

        // The tape.
        writeStartTape(outDir, gameState, file, cut, null);

        // The gate: the replay's game after the coin-choice sync.
        // gameTime is the server's wall clock (UtilServerTimer.syncTime :33, now - started), not
        // game state: the replay's is FUMBBL's clock at that sync, the follower's today's.
        // Known drift D17 (UPSTREAM_BACKLOG U3.3): waitingForOpponent is turn-timer bookkeeping
        // (UtilServerDialog.showDialog :16-18 sets it with stopTurnTimer; read only by
        // UtilServerStartGame :156 for the timer and by the client's display). The 2011-era
        // servers of the bb2016 sample stopped the timer at the coin choice; 3.2.0's
        // StepCoinChoice :74 / :86 passes stopTurnTimer=false. No jar of those servers exists, so
        // no ServerRevision switch can carry it: compared as the replay has it, like gameTime.
        long gameTime = followed.getGameTime();
        boolean waiting = followed.isWaitingForOpponent();
        followed.setGameTime(expectedGameTime);
        followed.setWaitingForOpponent(expectedWaiting);
        String actual = FumbblReplayParser.canonicalGameJson(followed);
        followed.setGameTime(gameTime);
        followed.setWaitingForOpponent(waiting);
        if (expected.equals(actual)) {
            String verdict = "EQUAL sync " + cut;
            if (FOLLOW) {
                String followed_ = startStop != null ? "STOP start: " + startStop : follow.follow(gameState);
                verdict += " | " + followed_ + " | decisions " + follow.decisions + " " + follow.chosen
                    + " | " + follow.syncs.size() + " replay syncs";
                if (recut && !followed_.startsWith("END")) {
                    String id = file.getName().replaceFirst("\\.ffbr$", "");
                    recut(server, file, outDir.getParentFile(), id, game.getRules(), follow.homeTeamId, fed,
                        followIdx, kickoffs(driveEnds, fed), stopIndex(follow, followIdx, cut));
                }
            }
            return verdict;
        }
        write(new File(outDir, "replay_game.json"), expected);
        write(new File(outDir, "followed_game.json"), actual);
        List<String> paths = new ArrayList<>();
        diff("", JsonValue.readFrom(expected), JsonValue.readFrom(actual), paths);
        return "DIFF sync " + cut + " " + paths.size() + " paths: "
            + String.join(" ", paths.subList(0, Math.min(12, paths.size())));
    }

    /**
     * The R6.1a tape of a started game: {@code init.json} (the GameState JSON, the kick-off already
     * started), {@code meta.json}, an empty {@code dice.tape} and an end-only {@code commands.jsonl}
     * (a follow overwrites the last two with the followed part).
     */
    private static void writeStartTape(File outDir, GameState gameState, File file, int cut, String segment)
            throws java.io.IOException {
        Game followed = gameState.getGame();
        outDir.mkdirs();
        write(new File(outDir, "init.json"), gameState.toJsonValue(false, 0).toString());
        JsonObject meta = new JsonObject();
        meta.add("seed", 0L);
        meta.add("diceAtInit", 0L);
        meta.add("home", String.valueOf(followed.getTeamHome().getCoach()));
        meta.add("away", String.valueOf(followed.getTeamAway().getCoach()));
        meta.add("replay", file.getName());
        meta.add("cutSync", cut);
        if (segment != null) {
            meta.add("segment", segment);
        }
        // UPSTREAM_BACKLOG U1.3: the server revision (oracle point) this jar's engine is; Rust's
        // tape_replay replays the tape at it (crates/ffb-model/src/model/server_revision.rs).
        meta.add("revision", ORACLE_REVISION);
        write(new File(outDir, "meta.json"), meta.toString());
        write(new File(outDir, "dice.tape"), "");
        JsonObject end = new JsonObject();
        end.add("end", true);
        end.add("hash", ParityRunner.stateHash(followed));
        end.add("dice", 0L);
        write(new File(outDir, "commands.jsonl"), end + "\n");
    }

    /** A sync given to a follow; its cmd index recorded when the follow kept it (not markers only). */
    private static void feed(ReplayFollow follow, List<Object[]> fed, List<Integer> followIdx, int cmdIdx,
                             ServerCommandModelSync sync, List<String> noOps, List<String> resends) {
        fed.add(new Object[]{cmdIdx, sync, noOps, resends});
        int before = follow.syncs.size();
        follow.addSync(sync, noOps, resends);
        if (follow.syncs.size() > before) {
            followIdx.add(cmdIdx);
        }
    }

    /**
     * U2.3: a sync that ends a drive. bb2025 StepEndTurn reports turnEnd (:494-496) once the next
     * sequence is pushed; after a touchdown or at a new half it has set TurnMode.SETUP (:334,
     * :349) and pushed the Kickoff onto a stack that holds nothing else (:376, :382, :399, :405),
     * or EndGame (:397, :534; kickoffs() tells these apart). A turn's end within a drive leaves
     * REGULAR (:352), the kick-off's end REGULAR (:345).
     */
    static boolean endsDrive(ServerCommandModelSync sync, Game game) {
        return game.getTurnMode() == com.fumbbl.ffb.TurnMode.SETUP && game.getFinished() == null
            && sync.getReportList() != null && sync.getReportList().hasReport(com.fumbbl.ffb.report.ReportId.TURN_END);
    }

    /**
     * The drive ends after which the game kicks off: the replay sets TurnMode.KICKOFF before its
     * next turnEnd report or the game's end. {cmd index, game JSON, with coin choice}: the coin
     * choice is the overtime's (bb2025 StepEndTurn :376, Kickoff(true)).
     */
    static List<Object[]> kickoffs(List<Object[]> driveEnds, List<Object[]> fed) {
        List<Object[]> out = new ArrayList<>();
        for (Object[] end : driveEnds) {
            int at = (Integer) end[0];
            boolean coinChoice = false;
            Boolean kicks = null;
            for (Object[] rec : fed) {
                if ((Integer) rec[0] <= at) {
                    continue;
                }
                ServerCommandModelSync sync = (ServerCommandModelSync) rec[1];
                coinChoice |= opensCoinChoice(sync);
                for (ModelChange change : sync.getModelChanges().getChanges()) {
                    if (change.getChangeId() == ModelChangeId.GAME_SET_TURN_MODE
                        && change.getValue() == com.fumbbl.ffb.TurnMode.KICKOFF) {
                        kicks = true;
                    } else if (change.getChangeId() == ModelChangeId.GAME_SET_FINISHED && change.getValue() != null) {
                        kicks = false;
                    }
                }
                if (kicks == null && sync.getReportList() != null
                    && sync.getReportList().hasReport(com.fumbbl.ffb.report.ReportId.TURN_END)) {
                    kicks = false;
                }
                if (kicks != null) {
                    break;
                }
            }
            if (Boolean.TRUE.equals(kicks)) {
                out.add(new Object[]{at, end[1], coinChoice, end[2]});
            }
        }
        return out;
    }

    /**
     * U2.3: the Leader state no model change carries, followed through the replay's reports.
     * TurnData.setLeaderState sends no change; what shows is bb2025 StateMechanic
     * .updateLeaderReRollsForTeam's ReportLeader (:43, :49: the new state) and RollMechanic
     * .useTeamReRoll's ReportReRoll with source LEADER (:441-443: the state becomes USED). A new
     * half resets it (StateMechanic.resetLeaderState :85-92, in startHalf, which sets the half).
     */
    static void trackLeaders(ServerCommandModelSync sync, Game game,
                             java.util.Map<String, com.fumbbl.ffb.LeaderState> states) {
        for (ModelChange change : sync.getModelChanges().getChanges()) {
            if (change.getChangeId() == ModelChangeId.GAME_SET_HALF) {
                states.clear();
            }
        }
        if (sync.getReportList() == null) {
            return;
        }
        for (com.fumbbl.ffb.report.IReport report : sync.getReportList().getReports()) {
            if (report instanceof com.fumbbl.ffb.report.ReportLeader) {
                com.fumbbl.ffb.report.ReportLeader leader = (com.fumbbl.ffb.report.ReportLeader) report;
                states.put(leader.getTeamId(), leader.getLeaderState());
            } else if (report instanceof com.fumbbl.ffb.report.ReportReRoll) {
                com.fumbbl.ffb.report.ReportReRoll reRoll = (com.fumbbl.ffb.report.ReportReRoll) report;
                com.fumbbl.ffb.model.Player<?> player = reRoll.getPlayerId() != null ? game.getPlayerById(reRoll.getPlayerId()) : null;
                if (player != null && reRoll.getReRollSource() != null
                    && com.fumbbl.ffb.ReRollSources.LEADER.getName().equals(reRoll.getReRollSource().getName())) {
                    states.put(game.findTeam(player).getId(), com.fumbbl.ffb.LeaderState.USED);
                }
            }
        }
    }

    /**
     * U2.3: a segment's GameState gets the leaders the real game registered at the half's first
     * turn (bb2025 StepMasterChef :45-48, setLeaders :53-57: every player with
     * grantsTeamReRollWhenOnPitch; GameState.hasLeader :454-461 reads them), and each team's
     * Leader state as the replay last reported it in this half (trackLeaders; none reported:
     * NONE, as resetLeaderState left it). The re-roll count is the model's, synced.
     */
    static void restoreLeaders(GameState gameState, java.util.Map<String, com.fumbbl.ffb.LeaderState> states) {
        Game game = gameState.getGame();
        if (game.getOptions().getRulesVersion() != com.fumbbl.ffb.RulesCollection.Rules.BB2025) {
            return; // the mixed StateMechanic reads the skill (teamHasLeaderOnField), no registry
        }
        for (boolean home : new boolean[]{true, false}) {
            Team team = home ? game.getTeamHome() : game.getTeamAway();
            for (com.fumbbl.ffb.model.Player<?> player : team.getPlayers()) {
                if (player.hasSkillProperty(com.fumbbl.ffb.model.property.NamedProperties.grantsTeamReRollWhenOnPitch)) {
                    gameState.addLeader(player);
                }
            }
            com.fumbbl.ffb.LeaderState state = states.get(team.getId());
            (home ? game.getTurnDataHome() : game.getTurnDataAway())
                .setLeaderState(state != null ? state : com.fumbbl.ffb.LeaderState.NONE);
        }
    }

    /** The cmd index of the replay sync the follow stopped at (the cut's, if it never started). */
    private static int stopIndex(ReplayFollow follow, List<Integer> followIdx, int cut) {
        if (follow.real == null) {
            return cut;
        }
        return follow.real.r < followIdx.size() ? followIdx.get(follow.real.r) : Integer.MAX_VALUE;
    }

    /**
     * U2.3: after a stop at cmd index {@code stopIdx}, follow again from each next kick-off; one
     * segment per drive reached, to the replay's end. Every segment is a fresh follow given the
     * same syncs as the first (so its sync numbers are the first follow's) and started at the
     * first sync after the drive's end.
     */
    private static void recut(HeadlessFantasyFootballServer server, File file, File outRoot, String id,
                              com.fumbbl.ffb.model.GameRules rules, String homeTeamId, List<Object[]> fed,
                              List<Integer> followIdx, List<Object[]> kickoffs, int stopIdx) {
        int from = stopIdx;
        for (int k = 0; k < kickoffs.size(); k++) {
            Object[] kickoff = kickoffs.get(k);
            int at = (Integer) kickoff[0];
            if (at < from) {
                continue;
            }
            String name = id + "_k" + (k + 2);
            String verdict;
            int stop;
            try {
                ReplayFollow seg = new ReplayFollow(server);
                seg.outDir = new File(outRoot, name);
                seg.homeTeamId = homeTeamId;
                List<Integer> segIdx = new ArrayList<>();
                List<Object[]> segFed = new ArrayList<>();
                for (Object[] rec : fed) {
                    @SuppressWarnings("unchecked")
                    List<String> noOps = (List<String>) rec[2];
                    @SuppressWarnings("unchecked")
                    List<String> resends = (List<String>) rec[3];
                    feed(seg, segFed, segIdx, (Integer) rec[0], (ServerCommandModelSync) rec[1], noOps, resends);
                }
                int r0 = 0;
                while (r0 < segIdx.size() && segIdx.get(r0) <= at) {
                    r0++;
                }
                JsonObject stateJson = new JsonObject();
                stateJson.add("game", (JsonValue) kickoff[1]);
                GameState gameState = new GameState(server);
                gameState.initFrom(rules, stateJson);
                gameState.setStatus(GameStatus.ACTIVE);
                Game followed = gameState.getGame();
                restorePrayerState(gameState);
                @SuppressWarnings("unchecked")
                java.util.Map<String, com.fumbbl.ffb.LeaderState> leaders =
                    (java.util.Map<String, com.fumbbl.ffb.LeaderState>) kickoff[3];
                restoreLeaders(gameState, leaders);
                UtilSkillBehaviours.registerBehaviours(followed, server.getDebugLog());
                server.setCoaches(followed.getTeamHome().getCoach(), followed.getTeamAway().getCoach());
                SequenceGeneratorFactory seqFactory = followed.getFactory(FactoryType.Factory.SEQUENCE_GENERATOR);
                ((Kickoff) seqFactory.forName(SequenceGenerator.Type.Kickoff.name()))
                    .pushSequence(new Kickoff.SequenceParams(gameState, (Boolean) kickoff[2]));
                ReplayFollow.Attempt first = seg.begin(r0);
                gameState.startNextStep();
                HeadlessFantasyFootballServer.SYNC_LISTENER = null;
                first.settle();
                writeStartTape(seg.outDir, gameState, file, at, name);
                String followed_ = first.stop != null ? "STOP start: " + first.stop : seg.follow(gameState);
                verdict = followed_ + " | decisions " + seg.decisions + " " + seg.chosen + " | from sync " + r0
                    + " of " + seg.syncs.size() + " replay syncs";
                stop = followed_.startsWith("END") ? Integer.MAX_VALUE : stopIndex(seg, segIdx, at);
            } catch (Exception | LinkageError e) {
                verdict = "ERROR " + e;
                e.printStackTrace();
                stop = at + 1;
            }
            RECUT_LINES.append("RECUT ").append(name).append(" cutSync ").append(at).append(" | ").append(verdict)
                .append('\n');
            if (stop == Integer.MAX_VALUE) {
                return;
            }
            from = Math.max(stop, at + 1);
        }
    }

    /**
     * Drift D20: during setup, UtilServerSetup.setupPlayer :149 sets a player moved to a field
     * square STANDING and active with force=true, which notifies even an unchanged state
     * (FieldModel.setPlayerState :318-326). The 2011-era servers sent nothing for an unchanged
     * state (122875 sync 15: 8331429 moved (16,4) -> (16,2), coordinate only). For each such
     * move in the sync with no state change of that player, the state this engine re-sends, as
     * the follower's items spell it. Newer servers send it themselves: nothing is added then.
     * Only a CLIENT_SETUP_PLAYER's sync (one player moved) is setupPlayer's: a loaded formation
     * (UtilServerSetup.loadTeamSetup :42 -> TeamSetup.applyTo :113) sets the state WITHOUT
     * force, so no unchanged state is sent and nothing is added for it (1965727 sync 18: a
     * setupLoad moved the team, the six resends were never matched and stopped it at 2671).
     */
    static List<String> setupResends(ServerCommandModelSync sync, Game game) {
        List<String> out = new ArrayList<>();
        if (game.getTurnMode() != com.fumbbl.ffb.TurnMode.SETUP) {
            return out;
        }
        JsonValue list = sync.toJsonValue().get("modelChangeList");
        if (list == null || !list.isObject() || list.asObject().get("modelChangeArray") == null) {
            return out;
        }
        JsonArray changes = list.asObject().get("modelChangeArray").asArray();
        int moved = 0;
        for (JsonValue mc : changes) {
            if (mc.isObject() && "fieldModelSetPlayerCoordinate".equals(mc.asObject().getString("modelChangeId", ""))) {
                moved++;
            }
        }
        if (moved != 1) {
            return out;
        }
        java.util.Set<String> stated = new java.util.HashSet<>();
        for (JsonValue mc : changes) {
            if (mc.isObject() && "fieldModelSetPlayerState".equals(mc.asObject().getString("modelChangeId", ""))) {
                stated.add(mc.asObject().getString("modelChangeKey", ""));
            }
        }
        for (JsonValue mc : changes) {
            if (!mc.isObject() || !"fieldModelSetPlayerCoordinate".equals(mc.asObject().getString("modelChangeId", ""))) {
                continue;
            }
            String id = mc.asObject().getString("modelChangeKey", "");
            JsonValue v = mc.asObject().get("modelChangeValue");
            if (stated.contains(id) || v == null || !v.isArray() || v.asArray().size() != 2) {
                continue;
            }
            com.fumbbl.ffb.FieldCoordinate to = new com.fumbbl.ffb.FieldCoordinate(v.asArray().get(0).asInt(), v.asArray().get(1).asInt());
            com.fumbbl.ffb.model.Player<?> player = game.getPlayerById(id);
            if (player == null || to.isBoxCoordinate()) {
                continue;
            }
            com.fumbbl.ffb.PlayerState state = game.getFieldModel().getPlayerState(player);
            if (state == null) {
                continue;
            }
            com.fumbbl.ffb.PlayerState forced = state.changeBase(com.fumbbl.ffb.PlayerState.STANDING).changeActive(true);
            if (forced.getId() == state.getId()) {
                out.add("{\"modelChangeId\":\"fieldModelSetPlayerState\",\"modelChangeKey\":\"" + id
                    + "\",\"modelChangeValue\":" + state.getId() + "}");
                stated.add(id);
            }
        }
        return out;
    }

    /**
     * Drift D19: the sync's ball-coordinate changes that set the ball where the replay's game
     * already has it (before the sync is applied), as the follower's items spell them. This
     * engine sends nothing for an equal set (FieldModel.setBallCoordinate :527-529); the 2011-era
     * servers sent the change anyway (122875 sync 3: the ball set to null while null).
     */
    static List<String> ballNoOps(ServerCommandModelSync sync, Game game) {
        List<String> out = new ArrayList<>();
        JsonValue list = sync.toJsonValue().get("modelChangeList");
        if (list == null || !list.isObject() || list.asObject().get("modelChangeArray") == null) {
            return out;
        }
        com.fumbbl.ffb.FieldCoordinate ball = game.getFieldModel().getBallCoordinate();
        for (JsonValue mc : list.asObject().get("modelChangeArray").asArray()) {
            if (!mc.isObject() || !"fieldModelSetBallCoordinate".equals(mc.asObject().getString("modelChangeId", ""))) {
                continue;
            }
            JsonValue v = mc.asObject().get("modelChangeValue");
            boolean same;
            if (v == null || v.isNull()) {
                same = ball == null;
            } else if (v.isArray() && v.asArray().size() == 2 && ball != null) {
                same = v.asArray().get(0).asInt() == ball.getX() && v.asArray().get(1).asInt() == ball.getY();
            } else {
                same = false;
            }
            if (same) {
                out.add(mc.toString());
            }
            break; // only the first: a later one in the same sync follows a real move
        }
        return out;
    }

    /**
     * The team-wide part of the pregame prayers lives in GameState.prayerState, which no model
     * change carries: each handler's initEffect adds one entry (FanInteractionHandler :11,
     * MolesUnderThePitchHandler :10, ..., Under Scrutiny and Throw a Rock for the other team).
     * Rebuilt from the prayers each team's inducement set holds at the cut; the player-level
     * prayers came with the model (fieldModelAddPrayer adds the enhancements).
     */
    static void restorePrayerState(GameState gameState) {
        Game game = gameState.getGame();
        com.fumbbl.ffb.server.PrayerState state = gameState.getPrayerState();
        for (boolean home : new boolean[]{true, false}) {
            Team team = home ? game.getTeamHome() : game.getTeamAway();
            Team other = home ? game.getTeamAway() : game.getTeamHome();
            com.fumbbl.ffb.model.InducementSet set = home ? game.getTurnDataHome().getInducementSet()
                : game.getTurnDataAway().getInducementSet();
            for (Object prayer : set.getPrayers()) {
                switch (((Enum<?>) prayer).name()) {
                    case "FRIENDS_WITH_THE_REF": state.addFriendsWithRef(team); break;
                    case "PERFECT_PASSING": state.addGetAdditionalCompletionSpp(team); break;
                    case "DAZZLING_CATCHING": state.addGetAdditionalCatchesSpp(team); break;
                    case "FAN_INTERACTION": state.addFanInteraction(team); break;
                    case "FOULING_FRENZY": state.addFoulingFrenzy(team); break;
                    case "MOLES_UNDER_THE_PITCH": state.addMolesUnderThePitch(team); break;
                    case "NECESSARY_VIOLENCE": state.addGetAdditionalCasSpp(team); break;
                    case "UNDER_SCRUTINY": state.addUnderScrutiny(other); break;
                    case "THROW_A_ROCK":
                        if (game.getOptions().getRulesVersion() == com.fumbbl.ffb.RulesCollection.Rules.BB2020) {
                            state.addShouldNotStall(other);
                        }
                        break;
                    default:
                        break;
                }
            }
        }
    }

    /**
     * The pregame prayers this engine version has no constant for (FumbblReplayParser
     * .dropUnknownValues drops their inducementSetAddPrayer / fieldModelAddPrayer): a newer FUMBBL
     * server's Blessing of Nuffle gives a player Pro for the game, and without it the engine
     * offered no Pro re-roll the replay offers (1965328).
     */
    private static void collectUnknownPrayers(Game game, JsonObject cmdObj, java.util.Set<String> out) {
        com.fumbbl.ffb.factory.PrayerFactory prayers = game.getFactory(com.fumbbl.ffb.FactoryType.Factory.PRAYER);
        JsonValue mcl = cmdObj.get("modelChangeList");
        if (prayers == null || mcl == null || !mcl.isObject() || mcl.asObject().get("modelChangeArray") == null) {
            return;
        }
        for (JsonValue mc : mcl.asObject().get("modelChangeArray").asArray()) {
            if (!mc.isObject() || !"inducementSetAddPrayer".equals(mc.asObject().getString("modelChangeId", ""))) {
                continue;
            }
            JsonValue value = mc.asObject().get("modelChangeValue");
            if (value != null && value.isString() && prayers.forName(value.asString()) == null) {
                out.add(value.asString());
            }
        }
    }

    /**
     * What an unknown prayer gave, carried in from the replay's game state: the temporary skills
     * a player holds under that prayer's name (the replay's game state is the game's end; the
     * prayer's skills last the game). The prayer itself stays out: this engine cannot hold it.
     */
    private static void addUnknownPrayerSkills(Game game, JsonArray commandArray, java.util.Set<String> unknownPrayers) {
        if (unknownPrayers.isEmpty()) {
            return;
        }
        com.fumbbl.ffb.factory.SkillFactory skills = game.getFactory(com.fumbbl.ffb.FactoryType.Factory.SKILL);
        for (JsonValue c : commandArray) {
            if (!c.isObject() || !"serverGameState".equals(c.asObject().getString("netCommandId", ""))) {
                continue;
            }
            JsonValue g = c.asObject().get("game");
            if (g == null || !g.isObject()) {
                return;
            }
            for (String side : new String[]{"teamHome", "teamAway"}) {
                JsonValue team = g.asObject().get(side);
                JsonValue players = team != null && team.isObject() ? team.asObject().get("playerArray") : null;
                if (players == null || !players.isArray()) {
                    continue;
                }
                for (JsonValue p : players.asArray()) {
                    JsonValue temp = p.isObject() ? p.asObject().get("temporarySkillsMap") : null;
                    com.fumbbl.ffb.model.Player<?> player = p.isObject()
                        ? game.getPlayerById(p.asObject().getString("playerId", "")) : null;
                    if (temp == null || !temp.isObject() || player == null) {
                        continue;
                    }
                    for (String source : unknownPrayers) {
                        JsonValue names = temp.asObject().get(source);
                        if (names == null || !names.isArray() || names.asArray().isEmpty()) {
                            continue;
                        }
                        java.util.Set<com.fumbbl.ffb.model.skill.SkillWithValue> set = new java.util.HashSet<>();
                        for (JsonValue n : names.asArray()) {
                            com.fumbbl.ffb.model.skill.Skill skill = n.isString() ? skills.forName(n.asString()) : null;
                            if (skill != null) {
                                set.add(new com.fumbbl.ffb.model.skill.SkillWithValue(skill));
                            }
                        }
                        if (!set.isEmpty()) {
                            player.addTemporarySkills(source, set);
                        }
                    }
                }
            }
            return;
        }
    }

    /** FumbblReplayParser.parseFile :897-923: drop what this engine version does not know, decode. */
    /**
     * Known drift D3 (logged as a second "D12" until 2026-12-13; D12 is ReplayFollow's move squares
     * shown and taken back): the newest server asks a failed roll's re-roll with "reRollModifierChoice",
     * a dialog this engine does not have (it decodes to null): this engine's "reRollProperties"
     * plus the rolled die and the modifiers the coach could add instead (1966096 sync 1518, a Pick
     * Up offered only the team re-roll). With no modifier to choose it is the reRollProperties
     * dialog; one that offers modifiers stays unknown and stops the follow there.
     */
    static JsonValue reRollWithoutModifierChoice(JsonValue mc) {
        if (!mc.isObject() || !"gameSetDialogParameter".equals(mc.asObject().getString("modelChangeId", ""))) {
            return mc;
        }
        JsonValue value = mc.asObject().get("modelChangeValue");
        if (value == null || !value.isObject()
                || !"reRollModifierChoice".equals(value.asObject().getString("dialogId", ""))) {
            return mc;
        }
        for (String key : new String[]{"modifierOptions", "modifierCombinations"}) {
            JsonValue v = value.asObject().get(key);
            if (v != null && !(v.isArray() && v.asArray().isEmpty())) {
                return mc;
            }
        }
        JsonObject dialog = new JsonObject().merge(value.asObject());
        dialog.set("dialogId", "reRollProperties");
        dialog.remove("roll");
        dialog.remove("modifierOptions");
        dialog.remove("modifierCombinations");
        return new JsonObject().merge(mc.asObject()).set("modelChangeValue", dialog);
    }

    private static ServerCommandModelSync decodeSync(Game game, NetCommandFactory factory, JsonObject cmdObj,
                                                     JsonValue raw) {
        JsonValue mcl = cmdObj.get("modelChangeList");
        if (mcl != null && mcl.isObject() && mcl.asObject().get("modelChangeArray") != null) {
            JsonArray kept = new JsonArray();
            for (JsonValue mc : mcl.asObject().get("modelChangeArray").asArray()) {
                String id = mc.isObject() ? mc.asObject().getString("modelChangeId", "") : "";
                if (!FumbblReplayParser.KNOWN_MODEL_CHANGES.contains(id)) {
                    FumbblReplayParser.countUnknown(id);
                } else if (!FumbblReplayParser.dropUnknownValues(game, mc.asObject())) {
                    kept.add(reRollWithoutModifierChoice(mc));
                }
            }
            mcl.asObject().set("modelChangeArray", kept);
        }
        FumbblReplayParser.dropUnknownReports(cmdObj);
        try {
            return (ServerCommandModelSync) factory.forJsonValue(game.getRules(), raw);
        } catch (RuntimeException e) {
            return null;
        }
    }

    private static boolean opensCoinChoice(ServerCommandModelSync sync) {
        for (ModelChange change : sync.getModelChanges().getChanges()) {
            if (change.getChangeId() == ModelChangeId.GAME_SET_DIALOG_PARAMETER
                && change.getValue() instanceof DialogCoinChoiceParameter) {
                return true;
            }
        }
        return false;
    }

    private static void diff(String path, JsonValue a, JsonValue b, List<String> out) {
        if (a.isObject() && b.isObject()) {
            JsonObject oa = a.asObject();
            JsonObject ob = b.asObject();
            java.util.Set<String> names = new java.util.TreeSet<>(oa.names());
            names.addAll(ob.names());
            for (String n : names) {
                JsonValue va = oa.get(n);
                JsonValue vb = ob.get(n);
                if (va == null || vb == null) {
                    out.add(path + "/" + n + (va == null ? "(+)" : "(-)"));
                } else {
                    diff(path + "/" + n, va, vb, out);
                }
            }
        } else if (a.isArray() && b.isArray() && a.asArray().size() == b.asArray().size()) {
            for (int i = 0; i < a.asArray().size(); i++) {
                diff(path + "[" + i + "]", a.asArray().get(i), b.asArray().get(i), out);
            }
        } else if (!a.equals(b)) {
            out.add(path);
        }
    }

    private static void write(File f, String text) throws java.io.IOException {
        Files.write(f.toPath(), text.getBytes(StandardCharsets.UTF_8));
    }
}
