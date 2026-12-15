package com.fumbbl.ffb.ai.parity;

import com.eclipsesource.json.JsonObject;
import com.eclipsesource.json.JsonValue;
import com.fumbbl.ffb.TeamSetup;
import com.fumbbl.ffb.ai.simulation.HeadlessFantasyFootballServer;
import com.fumbbl.ffb.ai.simulation.HeadlessGameSetup;
import com.fumbbl.ffb.ai.simulation.MatchRunner;
import com.fumbbl.ffb.model.Game;
import com.fumbbl.ffb.model.Team;
import com.fumbbl.ffb.net.NetCommand;
import com.fumbbl.ffb.net.NetCommandFactory;
import com.fumbbl.ffb.net.commands.ClientCommand;
import com.fumbbl.ffb.net.commands.ClientCommandTeamSetupLoad;
import com.fumbbl.ffb.server.GameState;
import com.fumbbl.ffb.server.util.UtilSkillBehaviours;
import com.fumbbl.ffb.server.util.rng.Fortuna;
import com.fumbbl.ffb.util.UtilBox;

import java.io.File;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.ArrayDeque;
import java.util.Deque;
import java.util.List;
import java.util.logging.Level;
import java.util.logging.Logger;

/**
 * FINISH_BACKLOG R6.1a: replay a game tape (recorded by the Rust server under FFB_TAPE_DIR:
 * {@code meta.json}, {@code init.json}, {@code commands.jsonl}, {@code dice.tape}) on the Java
 * engine -- the game from {@code init.json} ({@code GameState.initFrom}, as ServerRequestLoadReplay
 * loads a game), Fortuna serving the tape's dice, each command handed to the game for its coach
 * ({@code GameState.handleCommand}). Before every command the state hash ({@link
 * ParityRunner#stateHash}) and the dice served must be the tape's, which the Rust engine wrote:
 * a difference is a cross-engine divergence, named by command.
 *
 * <p>The headless server has no database: CLIENT_TEAM_SETUP_LOAD, which Java's StepSetup answers
 * from DbTeamSetupsQuery (UtilServerSetup.loadTeamSetup), is served from the same data, the
 * server's {@code setups/*.xml} (DbInitializer seeds the table from them): the team's setup of
 * that name, {@code applyTo(game)}, {@code UtilBox.refreshBoxes(game)}.
 *
 * <p>Usage: {@code TapeReplay <serverDir> <tape folder>...}; prints {@code OK <folder> <n>
 * commands[, ended]} or {@code DIVERGED <folder>: <what>}; exit 1 when any diverged. Needs
 * {@code --add-opens java.base/java.util=ALL-UNNAMED} (the shuffle stream, as ParityRunner).
 */
public final class TapeReplay {

    private TapeReplay() {
    }

    /** Fortuna serving a tape: a die of other sides, or one past the end, is a divergence. */
    static final class TapeDice implements Fortuna.IDiceRoller {
        private final Deque<int[]> dice = new ArrayDeque<>();
        int served;
        String divergence;

        TapeDice(File file, long skip) throws java.io.IOException {
            for (String line : Files.readAllLines(file.toPath(), StandardCharsets.UTF_8)) {
                String[] parts = line.trim().split("\\s+");
                if (parts.length == 2) {
                    dice.add(new int[]{Integer.parseInt(parts[0]), Integer.parseInt(parts[1])});
                }
            }
            for (long i = 0; i < skip && !dice.isEmpty(); i++) {
                dice.removeFirst();
            }
        }

        @Override
        public int getDieRoll(int sides) {
            served++;
            int[] die = dice.pollFirst();
            if (die == null) {
                if (divergence == null) {
                    divergence = "die " + served + ": the engine rolled a d" + sides + " past the end of the tape";
                }
                return 1;
            }
            if (die[0] != sides && divergence == null) {
                divergence = "die " + served + ": the engine rolled a d" + sides + ", the tape has a d" + die[0];
            }
            return die[1];
        }

        @Override
        public int getCallCount() {
            return served;
        }
    }

    public static void main(String[] args) throws Exception {
        Logger.getLogger("").setLevel(Level.WARNING);
        if (args.length < 2) {
            System.err.println("usage: TapeReplay <serverDir> <tape folder>...");
            System.exit(2);
        }
        File serverDir = new File(args[0]);
        HeadlessFantasyFootballServer server = new HeadlessFantasyFootballServer();
        boolean failed = false;
        for (int i = 1; i < args.length; i++) {
            String verdict;
            try {
                verdict = replay(server, serverDir, new File(args[i]));
            } catch (RuntimeException e) {
                verdict = "DIVERGED " + args[i] + ": " + e;
            }
            System.out.println(verdict);
            failed |= verdict.startsWith("DIVERGED");
        }
        System.exit(failed ? 1 : 0);
    }

    /**
     * R9.1: a tape taken at the game's start (a bot game's) holds the start sequence's steps
     * not yet run. bb2025 StepBuyInducements keeps its teams' gold as {@code Integer}s that are
     * null until computed, and {@code swapTeam} reads null as "this team has not been asked";
     * {@code toJsonValue} leaves a null out, but {@code initFrom} reads it back through
     * {@code JsonIntOption.getFrom}, which answers 0 -- after the round trip the second team is
     * never asked (the live server never round-trips the step). The harness puts the nulls back
     * where the tape's JSON has no value.
     */
    static void restoreUnsetInducementGold(GameState gameState, JsonObject init) throws Exception {
        JsonValue stack = init.get("stepStack");
        JsonValue steps = stack == null || !stack.isObject() ? null : stack.asObject().get("steps");
        if (steps == null || !steps.isArray()) {
            return;
        }
        com.fumbbl.ffb.server.step.IStep[] live = gameState.getStepStack().toArray();
        for (com.fumbbl.ffb.server.step.IStep step : live) {
            if (!(step instanceof com.fumbbl.ffb.server.step.bb2025.start.StepBuyInducements)) {
                continue;
            }
            for (JsonValue json : steps.asArray().values()) {
                if (!json.isObject() || !"buyInducements".equals(json.asObject().getString("stepId", ""))) {
                    continue;
                }
                for (String[] pair : new String[][] {{"inducementGoldHome", "availableInducementGoldHome"},
                                                     {"inducementGoldAway", "availableInducementGoldAway"}}) {
                    JsonValue value = json.asObject().get(pair[0]);
                    if (value == null || value.isNull()) {
                        java.lang.reflect.Field field = step.getClass().getDeclaredField(pair[1]);
                        field.setAccessible(true);
                        field.set(step, null);
                    }
                }
            }
        }
    }

    static String replay(HeadlessFantasyFootballServer server, File serverDir, File dir) throws Exception {
        JsonObject meta = JsonValue.readFrom(read(new File(dir, "meta.json"))).asObject();
        long seed = meta.get("seed").asLong();
        long diceAtInit = meta.get("diceAtInit") != null ? meta.get("diceAtInit").asLong() : 0;
        // the coaches of the two sessions, as tape.rs adds them (a timeout report names its coach)
        server.setCoaches(meta.getString("home", "home"), meta.getString("away", "away"));

        GameState gameState = new GameState(server);
        gameState.initFrom(gameState.getGame().getRules(), JsonValue.readFrom(read(new File(dir, "init.json"))));
        Game game = gameState.getGame();
        UtilSkillBehaviours.registerBehaviours(game, server.getDebugLog());
        restoreUnsetInducementGold(gameState, JsonValue.readFrom(read(new File(dir, "init.json"))).asObject());

        TapeDice dice = new TapeDice(new File(dir, "dice.tape"), diceAtInit);
        server.getFortuna().setDelegate(dice);
        seedCollectionsShuffle(seed);

        // U5.1: FFB_TAPE_STREAMS=<folder>: this replay's states and reports for the cross-engine
        // verdict (ffb-server tape.rs Streams writes the Rust twins; `tape_replay --compare`).
        String streamsDir = System.getenv("FFB_TAPE_STREAMS");
        java.io.PrintWriter states = null;
        if (streamsDir != null) {
            File out = new File(streamsDir);
            out.mkdirs();
            ReportSink.open(new File(out, "java_reports.jsonl").getPath());
            states = new java.io.PrintWriter(new java.io.OutputStreamWriter(
                new java.io.FileOutputStream(new File(out, "java_states.txt")), StandardCharsets.UTF_8));
        }
        try {
            return replayCommands(server, gameState, dir, serverDir, diceAtInit, dice, states);
        } finally {
            if (states != null) {
                states.close();
                ReportSink.close();
            }
        }
    }

    private static String replayCommands(HeadlessFantasyFootballServer server, GameState gameState, File dir,
                                         File serverDir, long diceAtInit, TapeDice dice,
                                         java.io.PrintWriter states) throws Exception {
        Game game = gameState.getGame();
        NetCommandFactory commandFactory = new NetCommandFactory(server);
        List<String> lines = Files.readAllLines(new File(dir, "commands.jsonl").toPath(), StandardCharsets.UTF_8);
        int commands = 0;
        for (String line : lines) {
            if (line.trim().isEmpty()) {
                continue;
            }
            JsonObject entry = JsonValue.readFrom(line).asObject();
            boolean end = entry.get("end") != null && entry.get("end").asBoolean();
            String what = end ? "the end" : "command " + commands;
            if (dice.divergence != null) {
                return "DIVERGED " + dir + ": before " + what + ": " + dice.divergence;
            }
            String hash = ParityRunner.stateHash(game);
            if (states != null) {
                states.println((end ? "end" : String.valueOf(commands)) + " " + hash + " " + dice.served + " "
                    + ParityRunner.stepStackDigest(gameState));
                states.flush();
            }
            // FFB_TAPE_DUMP_AT=<n>: the state string before command n (tape_replay has the same).
            String dumpAt = System.getenv("FFB_TAPE_DUMP_AT");
            if (dumpAt != null && dumpAt.trim().equals(String.valueOf(commands))) {
                Files.write(new File(dir, "java_state_" + commands + ".txt").toPath(),
                    ParityRunner.stateString(game).getBytes(StandardCharsets.UTF_8));
            }
            String expectedHash = entry.get("hash").asString();
            long expectedDice = entry.get("dice").asLong() - diceAtInit;
            // R9.1: a bot decision's later commands carry "check": false (no state between them).
            boolean checked = entry.get("check") == null || entry.get("check").asBoolean();
            if (checked && (!hash.equals(expectedHash) || dice.served != expectedDice)) {
                // The state string behind the hash, to diff with the Rust replay's
                // (`FFB_TAPE_DUMP_AT=<n> tape_replay` writes rust_state_<n>.txt).
                Files.write(new File(dir, "java_state_" + commands + ".txt").toPath(),
                    ParityRunner.stateString(game).getBytes(StandardCharsets.UTF_8));
                return "DIVERGED " + dir + ": before " + what + ": state " + hash + " after " + dice.served
                    + " dice, the tape has " + expectedHash + " after " + expectedDice;
            }
            if (end) {
                return "OK " + dir + " " + commands + " commands, ended";
            }
            if (entry.get("unencoded") != null) {
                return "DIVERGED " + dir + ": command " + commands + ": the bot's decision has no client command: "
                    + entry.get("unencoded").asString();
            }
            // The follower reseeds the shuffle stream before every command (ReplayFollow
            // seedShuffle; a shuffle-picked outcome chooses its seed); older tapes carry none.
            if (entry.get("shuffleSeed") != null) {
                seedCollectionsShuffle(entry.get("shuffleSeed").asLong());
            }
            // U5.1: the reports this command's syncs carry are stamped with its index.
            ReportSink.stepIndex = commands;
            if (entry.get("event") != null) {
                // Not a command: the turn timer ran out (ReplayFollow.timeoutPossible).
                applyEvent(gameState, entry.get("event").asString(), entry);
                game = gameState.getGame();
                commands++;
                continue;
            }
            NetCommand command = commandFactory.forJsonValue(game.getRules(), entry.get("cmd"));
            if (!(command instanceof ClientCommand)) {
                return "DIVERGED " + dir + ": command " + commands + ": not a client command: " + entry.get("cmd");
            }
            boolean home = entry.get("home").asBoolean();
            // FFB_TAPE_TRACE: which step takes each command and the dialog it waits on (tape_replay
            // prints the same).
            if (System.getenv("FFB_TAPE_TRACE") != null) {
                com.fumbbl.ffb.server.step.IStep current = gameState.getCurrentStep();
                System.err.println("JTAPE n=" + commands + " step=" + (current == null ? null : current.getId())
                    + " dialog=" + (game.getDialogParameter() == null ? null : game.getDialogParameter().toJsonValue())
                    + " cmd=" + entry.get("cmd").asObject().get("netCommandId"));
            }
            if (command instanceof ClientCommandTeamSetupLoad) {
                loadTeamSetup(game, serverDir, ((ClientCommandTeamSetupLoad) command).getSetupName());
            } else {
                MatchRunner.injectForTeam(gameState, (ClientCommand) command, home);
            }
            game = gameState.getGame();
            endTurnAtThrowerSetPassingPark(gameState);
            game = gameState.getGame();
            commands++;
        }
        return "OK " + dir + " " + commands + " commands";
    }

    /**
     * The INIT_PASSING contract (ParityRunner :851-864): a StepInitPassing park with the thrower
     * SET (an out-of-range pass, or a hand-over whose catcher is gone) is answered with
     * CLIENT_END_TURN, and the Rust engine's StepInitPassing refusal ends the turn itself
     * (step_init_passing.rs, the no-branch tail) -- so no tape ever carries that command.
     * Inject it the same way here (BC 1224322: a bloodlusted vampire fed on the hand-over's
     * catcher, the hand-over parked, and Java waited where Rust ended the turn). The Dump-Off
     * park is the defender's CLIENT_PASS (a DumpOffTarget prompt, recorded) and stays.
     */
    static void endTurnAtThrowerSetPassingPark(GameState gameState) {
        for (int guard = 0; guard < 4; guard++) {
            Game game = gameState.getGame();
            com.fumbbl.ffb.server.step.IStep current = gameState.getCurrentStep();
            if (current == null || current.getId() != com.fumbbl.ffb.server.step.StepId.INIT_PASSING
                || game.getThrower() == null || game.getTurnMode() == com.fumbbl.ffb.TurnMode.DUMP_OFF) {
                return;
            }
            MatchRunner.injectForTeam(gameState,
                new com.fumbbl.ffb.net.commands.ClientCommandEndTurn(game.getTurnMode(), null), game.isHomePlaying());
        }
    }

    /**
     * A tape event: "timeoutPossible" is ServerGameTimeTask :25-30 when the turn time has run out
     * (UtilServerTimer.syncTime :36-38 sets it; the whistle sync changes nothing else);
     * "setupLoad" a saved setup loaded, carried under "setup".
     */
    static void applyEvent(com.fumbbl.ffb.server.GameState gameState, String event, JsonObject entry) {
        if ("timeoutPossible".equals(event)) {
            gameState.getGame().setTimeoutPossible(true);
            return;
        }
        if ("setupLoad".equals(event)) {
            // UtilServerSetup.loadTeamSetup :40-43 with the setup the coach loaded, written by the
            // follower as TeamSetup.toJsonValue
            Game game = gameState.getGame();
            TeamSetup setup = new TeamSetup().initFrom(game.getRules(), entry.get("setup"));
            setup.applyTo(game);
            UtilBox.refreshBoxes(game);
            return;
        }
        throw new IllegalArgumentException("unknown tape event " + event);
    }

    /** UtilServerSetup.loadTeamSetup with the setup read from {@code setups/*.xml}. */
    static void loadTeamSetup(Game game, File serverDir, String setupName) {
        if (setupName == null || setupName.isEmpty()) {
            return; // the setup list answer is a send only; nothing changes in the game
        }
        Team team = game.isHomePlaying() ? game.getTeamHome() : game.getTeamAway();
        File[] files = new File(serverDir, "setups").listFiles((d, n) -> n.endsWith(".xml"));
        if (files == null) {
            return;
        }
        for (File file : files) {
            TeamSetup setup = HeadlessGameSetup.loadTeamSetup(game, file);
            if (team.getId().equals(setup.getTeamId()) && setupName.equals(setup.getName())) {
                setup.applyTo(game);
                UtilBox.refreshBoxes(game);
                return;
            }
        }
    }

    private static void seedCollectionsShuffle(long seed) {
        try {
            java.lang.reflect.Field f = java.util.Collections.class.getDeclaredField("r");
            f.setAccessible(true);
            f.set(null, new java.util.Random(seed ^ 0x5EEDC0113C7104L));
        } catch (ReflectiveOperationException e) {
            throw new IllegalStateException("Collections shuffle RNG not seeded (--add-opens java.base/java.util=ALL-UNNAMED)", e);
        }
    }

    private static String read(File f) throws java.io.IOException {
        return new String(Files.readAllBytes(f.toPath()), StandardCharsets.UTF_8);
    }
}
