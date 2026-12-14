package com.fumbbl.ffb.ai.parity;

import com.fumbbl.ffb.FieldCoordinate;
import com.fumbbl.ffb.FieldCoordinateBounds;
import com.fumbbl.ffb.IDialogParameter;
import com.fumbbl.ffb.PlayerAction;
import com.fumbbl.ffb.PlayerState;
import com.fumbbl.ffb.TurnMode;
import com.fumbbl.ffb.ai.simulation.CapturingClientCommunication;
import com.fumbbl.ffb.ai.simulation.HeadlessFantasyFootballServer;
import com.fumbbl.ffb.ai.simulation.HeadlessGameSetup;
import com.fumbbl.ffb.ai.simulation.MatchRunner;
import com.fumbbl.ffb.ai.strategy.RandomStrategy;
import com.fumbbl.ffb.model.ActingPlayer;
import com.fumbbl.ffb.model.FieldModel;
import com.fumbbl.ffb.model.Game;
import com.fumbbl.ffb.model.Player;
import com.fumbbl.ffb.model.Team;
import com.fumbbl.ffb.model.TurnData;
import com.fumbbl.ffb.PlayerChoiceMode;
import com.fumbbl.ffb.dialog.DialogPlayerChoiceParameter;
import com.fumbbl.ffb.dialog.DialogReceiveChoiceParameter;
import com.fumbbl.ffb.net.commands.ClientCommandActingPlayer;
import com.fumbbl.ffb.net.commands.ClientCommandBlock;
import com.fumbbl.ffb.net.commands.ClientCommandFoul;
import com.fumbbl.ffb.net.commands.ClientCommandHandOver;
import com.fumbbl.ffb.ai.parity.heuristic.ClassMask;
import com.fumbbl.ffb.ai.parity.heuristic.HeuristicDriver;
import com.fumbbl.ffb.net.commands.ClientCommandMove;
import com.fumbbl.ffb.net.commands.ClientCommandPass;
import com.fumbbl.ffb.model.Team;
import com.fumbbl.ffb.net.commands.ClientCommandCoinChoice;
import com.fumbbl.ffb.net.commands.ClientCommandPlayerChoice;
import com.fumbbl.ffb.net.commands.ClientCommandEndTurn;
import com.fumbbl.ffb.net.commands.ClientCommandKickoff;
import com.fumbbl.ffb.net.commands.ClientCommandReceiveChoice;
import com.fumbbl.ffb.net.commands.ClientCommandStartGame;
import com.fumbbl.ffb.net.commands.ClientCommandTouchback;
import com.fumbbl.ffb.server.GameState;
import com.fumbbl.ffb.server.step.IStep;
import com.fumbbl.ffb.server.step.StepId;
import com.fumbbl.ffb.server.util.UtilServerSetup;
import com.fumbbl.ffb.util.UtilBox;
import com.fumbbl.ffb.util.UtilPassing;
import com.fumbbl.ffb.net.commands.ClientCommandInterceptorChoice;

import java.io.File;
import java.io.FileOutputStream;
import java.io.PrintWriter;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Comparator;
import java.util.HashSet;
import java.util.Set;
import java.util.List;
import java.util.logging.Level;
import java.util.logging.Logger;

/**
 * Runs a single seeded game and emits a full JSONL decision log.
 *
 * <p>Usage: ParityRunner [serverDir] homeTeamId awayTeamId seed [output.jsonl]
 *
 * <p>The output matches the format emitted by ffb-rust's parity_runner binary.
 * Log lines: game_start, one step per INIT_SELECTING phase-1 decision, game_end.
 *
 * <p>Uses {@link Xoshiro256StarStar} seeded from the given seed so dice rolls
 * are deterministic and can be compared against the Rust engine.
 *
 * <p>ALL random decisions use decisionRng (seeded) to match Rust's ParityAgent exactly.
 * Every dialog type that previously used Java's non-seeded RANDOM now uses decisionRng
 * with the same number of nextLong() calls as the Rust parity agent.
 */
public class ParityRunner {

    private static final int MAX_ITERATIONS = 2_000_000;

    /** Verbose stderr diagnostics, enabled with -Dffb.parityDebug=true. */
    private static final boolean DEBUG = Boolean.getBoolean("ffb.parityDebug");
    private static final boolean DEBUG_ACT = com.fumbbl.ffb.ai.parity.ParityEnv.get("FFB_ACT_TRACE") != null;

    /**
     * Parity tier (see ffb-rust AGENT_CONTRACT.md):
     *   2 — T2 regression behavior: one decisionRng pick per turn, then immediate
     *       deselect + EndTurn (no concrete actions). This is the 26-race suite.
     *   3 — T3 Phase 2: real activations; after each pick the acting player performs
     *       a concrete action (move, later block/blitz/pass/hand-over/foul).
     */
    private int tier = 2;

    /**
     * Non-null when `--agent heuristic` is in force. Answers only the prompt classes in its
     * ClassMask; everything else falls through to the random policy below, whose RNG consumption
     * is byte-matched against Rust's RandomAgent.
     */
    private HeuristicDriver heuristic;

    /**
     * Owns an activation from declaration until its plan is spent. Non-null exactly when the
     * heuristic owns the `activate` class; `activate` and `move` are switched on together because
     * the plan is created by one and consumed by the other.
     */
    private com.fumbbl.ffb.ai.parity.heuristic.ActivationDriver activation;

    /**
     * Where the defender stood when the block was declared.
     *
     * <p>Rust's follow-up arm reads the DEFENDER_POSITION step parameter that StepInitBlocking
     * publishes; DialogFollowupChoiceParameter carries NOTHING, so the harness reconstructs it.
     * The block-dice dialog is the right moment: it is after the defender is fixed and before the
     * push moves him, and it fires exactly once per block in every edition.
     */
    private FieldCoordinate defenderPositionAtBlock;

    /**
     * `--multimove N` (default 0 = off). Submit a planned path of up to N one-step squares in a
     * single CLIENT_MOVE instead of one. Mirrors RandomAgent::multimove; see
     * docs/PARITY_HEURISTIC_CAMPAIGN.md -- it exists to test multi-square move-stack consumption in
     * both engines without first porting the heuristic agent's scorer.
     */
    private int multimove = 0;

    private final PrintWriter out;
    private final CapturingClientCommunication comm = new CapturingClientCommunication();
    private final List<PendingStep> pending = new ArrayList<>();
    private int stepIndex = 1;
    // Decision RNG: seeded with game seed ^ 0xDEADBEEFCAFE0001 to match Rust.
    // Used for: CoinChoice, ReceiveChoice, KickBall, player selection at activation.
    private Xoshiro256StarStar decisionRng;
    private int decisionRngAdvances = 0;

    // Action diversity RNG: seeded with game seed ^ 0xC0FFEE_ACE0_0001 to match Rust's action_rng.
    // Used for: move target selection (adjacent square pick).
    private Xoshiro256StarStar actionRng;
    private long currentSeed = 0;

    // Per-turn activation tracking (matches Rust's eligible_this_turn and used_this_turn).
    private List<Object[]> eligibleThisTurn = new ArrayList<>();
    private Set<String> usedThisTurn = new HashSet<>();
    private String lastTurnKey = "";

    // True when the previous INIT_SELECTING phase 2 sent a deselect (non-Regular mode).
    private boolean justDeselected = false;

    // True once the blitz block command was sent for the current activation —
    // prevents re-sending CLIENT_BLOCK when INIT_SELECTING re-enters after the block.
    private boolean blitzBlockSent = false;
    // BB2016 blitz is a 3-command dance: CLIENT_ACTING_PLAYER(BLITZ_MOVE) → CLIENT_BLITZ_MOVE(path)
    // → CLIENT_BLOCK(target). This tracks whether the CLIENT_BLITZ_MOVE half has been sent for the
    // current activation (reset at each new phase-1 pick, alongside blitzBlockSent).
    private boolean bb2016BlitzMoveSent = false;

    private static final class PendingStep {
        int i;
        int turn;
        int half;
        String active;
        String stateHash;
        String chosen;
        String postHash = "";
        /** FINISH_BACKLOG R2.3: the step-stack digest at this decision (stepStackDigest). */
        String stack = "";
        /** U6.2: the activation set at this decision (activationSet), as a JSON array. */
        String actions = "null";

        PendingStep(int i, int turn, int half, String active, String stateHash, String chosen) {
            this.i = i;
            this.turn = turn;
            this.half = half;
            this.active = active;
            this.stateHash = stateHash;
            this.chosen = chosen;
        }
    }

    public ParityRunner(PrintWriter out) {
        this.out = out;
    }

    // ── U6.2: legal-choice sets ───────────────────────────────────────────────
    // The Java twin of ffb-parity's legal_set.rs: the same vocabulary, sorted the same way. Any
    // change here is made there too.

    /** Dialog ids logged with "actions": null (legal_set::NULL_DIALOGS): their toJsonValue is not
     *  yet written alike by the two engines. */
    private static final Set<String> NULL_DIALOGS = new HashSet<>(java.util.Arrays.asList(
    ));

    /** One dialog decision (legal_set::DecisionLog line). */
    private static final class Decision {
        final int i;
        final String dialog;
        final List<String> actions;
        Decision(int i, String dialog, List<String> actions) {
            this.i = i; this.dialog = dialog; this.actions = actions;
        }
    }
    private final List<Decision> decisions = new ArrayList<>();

    /** H<nr> / A<nr> for a player id, null for an unknown id (legal_set::jersey). */
    private static String jersey(Game game, String id) {
        if (id == null) return null;
        for (Player<?> p : game.getTeamHome().getPlayers()) {
            if (id.equals(p.getId())) return "H" + p.getNr();
        }
        for (Player<?> p : game.getTeamAway().getPlayers()) {
            if (id.equals(p.getId())) return "A" + p.getNr();
        }
        return null;
    }

    /** The activation set (legal_set::activation_set): "<jersey>:<PlayerAction.getName()>" for
     *  every (player, action) of computeEligiblePlayers, sorted, as a JSON array. */
    private String activationSet(Game game) {
        java.util.TreeSet<String> set = new java.util.TreeSet<>();
        for (Object[] entry : computeEligiblePlayers(game)) {
            String id = (String) entry[0];
            String who = jersey(game, id);
            if (who == null) who = id;
            for (PlayerAction a : (PlayerAction[]) entry[1]) {
                set.add(who + ":" + a.getName());
            }
        }
        return jsonArray(new ArrayList<>(set));
    }

    /** A team id as home / away, a player id as its jersey, anything else as it is. */
    private static String leafName(Game game, String s) {
        if (s.equals(game.getTeamHome().getId())) return "home";
        if (s.equals(game.getTeamAway().getId())) return "away";
        String j = jersey(game, s);
        return j != null ? j : s;
    }

    /** A dialog's JSON flattened to "<path>=<value>" leaves (legal_set::json_leaves). */
    private static void jsonLeaves(Game game, String path, com.eclipsesource.json.JsonValue v, List<String> out) {
        if (v == null || v.isNull()) return;
        if (v.isObject()) {
            com.eclipsesource.json.JsonObject o = v.asObject();
            for (String k : o.names()) {
                if (path.isEmpty() && "dialogId".equals(k)) continue;
                // A map keyed by player (DialogReRollForTargetsParameter's minimumRolls) names the
                // player by jersey too (legal_set::json_leaves): the two engines' ids differ.
                String key = leafName(game, k);
                jsonLeaves(game, path.isEmpty() ? key : path + "." + key, o.get(k), out);
            }
        } else if (v.isArray()) {
            for (com.eclipsesource.json.JsonValue e : v.asArray()) {
                jsonLeaves(game, path + "[]", e, out);
            }
        } else if (v.isString()) {
            out.add(path + "=" + leafName(game, v.asString()));
        } else {
            out.add(path + "=" + v.toString());
        }
    }

    /** U6.2: log the dialog the game carries under the next step index, once per (index, id,
     *  set) (legal_set::DecisionLog::observe). */
    private void observeDialog(Game game) {
        IDialogParameter d = game.getDialogParameter();
        if (d == null) return;
        String id = d.getId().getName();
        List<String> set = null;
        if (!NULL_DIALOGS.contains(id)) {
            try {
                set = new ArrayList<>();
                jsonLeaves(game, "", d.toJsonValue(), set);
                java.util.Collections.sort(set);
            } catch (RuntimeException e) {
                set = null;
            }
        }
        for (int k = decisions.size() - 1; k >= 0 && decisions.get(k).i == stepIndex; k--) {
            Decision prev = decisions.get(k);
            if (prev.dialog.equals(id) && java.util.Objects.equals(prev.actions, set)) return;
        }
        decisions.add(new Decision(stepIndex, id, set));
    }

    private static String jsonArray(List<String> values) {
        if (values == null) return "null";
        StringBuilder sb = new StringBuilder("[");
        for (int k = 0; k < values.size(); k++) {
            if (k > 0) sb.append(',');
            sb.append(com.eclipsesource.json.Json.value(values.get(k)).toString());
        }
        return sb.append(']').toString();
    }

    // ── Entry point ───────────────────────────────────────────────────────────

    public static void main(String[] args) throws Exception {
        Logger.getLogger("").setLevel(Level.WARNING);
        Logger.getLogger("org.eclipse.jetty").setLevel(Level.OFF);
        if (args.length >= 2 && "--serve-port".equals(args[0])) {
            // --serve-port N [--port-file F] [--idle-exit-ms M] (FINISH_BACKLOG S1)
            String portFile = null;
            long idleMs = 0;
            for (int i = 2; i + 1 < args.length; i += 2) {
                if ("--port-file".equals(args[i])) portFile = args[i + 1];
                else if ("--idle-exit-ms".equals(args[i])) idleMs = Long.parseLong(args[i + 1]);
            }
            ParityServe.serve(Integer.parseInt(args[1]), portFile, idleMs);
            return;
        }
        runBatch(args);
    }

    /**
     * One batch: the seeds of one cell (FINISH_BACKLOG S1 calls it once per request in `--serve`
     * mode, so a JVM plays cell after cell without starting again).
     */
    static void runBatch(String[] args) throws Exception {
        // Extract --tier N and --seed-end M (anywhere in the arg list); remaining args stay positional.
        // --seed-end enables BATCH mode: run [seed .. seedEnd] in this single JVM, amortizing JVM
        // start-up, fat-jar class-loading and server construction across all seeds. The output path
        // is then a template containing "{seed}", substituted per seed.
        int tierArg = 2;
        long seedEndArg = -1;
        String rulesetArg = null;   // e.g. "BB2016"; null keeps the BB2025 default
        // Heuristic-agent ladder (AGENT_CONTRACT_HEURISTIC.md, docs/PARITY_HEURISTIC_CAMPAIGN.md).
        // `--agent heuristic` swaps the driver for the prompt classes named by `--heur-classes`;
        // every other class keeps the random contract untouched, so tier 2 and tier 3 stay
        // byte-identical to their historical behaviour when the flag is absent.
        String agentArg = "random";
        int multimoveArg = 0;
        float heurScaleArg = 0.0f;
        String heurClassesArg = "none";
        // `--reports <path-template>`: write the engine's report stream per seed (ReportSink);
        // "{seed}" is substituted like the step-log template. Absent = no report file, as before.
        String reportsArg = null;
        List<String> positional = new ArrayList<>();
        for (int i = 0; i < args.length; i++) {
            if ("--tier".equals(args[i]) && i + 1 < args.length) {
                tierArg = Integer.parseInt(args[++i]);
            } else if ("--seed-end".equals(args[i]) && i + 1 < args.length) {
                seedEndArg = Long.parseUnsignedLong(args[++i]);
            } else if ("--ruleset".equals(args[i]) && i + 1 < args.length) {
                rulesetArg = args[++i];
            } else if ("--agent".equals(args[i]) && i + 1 < args.length) {
                agentArg = args[++i];
            } else if ("--multimove".equals(args[i]) && i + 1 < args.length) {
                multimoveArg = Integer.parseInt(args[++i]);
            } else if ("--heur-scale".equals(args[i]) && i + 1 < args.length) {
                heurScaleArg = Float.parseFloat(args[++i]);
            } else if ("--heur-classes".equals(args[i]) && i + 1 < args.length) {
                heurClassesArg = args[++i];
            } else if ("--reports".equals(args[i]) && i + 1 < args.length) {
                reportsArg = args[++i];
            } else {
                positional.add(args[i]);
            }
        }
        args = positional.toArray(new String[0]);

        if (args.length < 3) {
            System.err.println("Usage: ParityRunner [serverDir] homeTeamId awayTeamId seed [output.jsonl] [--tier N]");
            System.exit(1);
        }

        File serverDir;
        String homeTeamId, awayTeamId;
        long seed;
        String outputPath = null;

        File possibleDir = new File(args[0]);
        if (args.length >= 4 && possibleDir.isDirectory()) {
            serverDir = possibleDir;
            homeTeamId = resolveTeamId(args[1]);
            awayTeamId = resolveTeamId(args[2]);
            seed = Long.parseUnsignedLong(args[3]);
            if (args.length > 4) outputPath = args[4];
        } else {
            File cwd = new File(System.getProperty("user.dir"));
            File candidate = new File(cwd.getParentFile(), "ffb-server");
            serverDir = candidate.exists() ? candidate : new File(cwd, "ffb-server");
            homeTeamId = resolveTeamId(args[0]);
            awayTeamId = resolveTeamId(args[1]);
            seed = Long.parseUnsignedLong(args[2]);
            if (args.length > 3) outputPath = args[3];
        }

        long seedEnd = (seedEndArg >= 0) ? seedEndArg : seed;

        // Build the server (and, with it, load classes / warm the JVM) ONCE, then reuse it for
        // every seed — this is what amortizes JVM start-up + fat-jar class-loading + server
        // construction across the whole batch. Each seed still gets a fresh GameState via
        // HeadlessGameSetup.create and re-seeds its own RNGs in run().
        HeadlessFantasyFootballServer server = new HeadlessFantasyFootballServer();
        Xoshiro256StarStar.traceEnabled = Boolean.getBoolean("ffb.diceTrace");

        for (long s = seed; s <= seedEnd; s++) {
            GameState gameState = HeadlessGameSetup.create(server, homeTeamId, awayTeamId, serverDir, rulesetArg);
            Xoshiro256StarStar rng = new Xoshiro256StarStar(s);
            server.getFortuna().setDelegate(rng);

            String path = outputPath;
            PrintWriter out;
            if (path != null) {
                if (path.contains("{seed}")) path = path.replace("{seed}", Long.toUnsignedString(s));
                out = new PrintWriter(new FileOutputStream(path), true);
            } else {
                out = new PrintWriter(new java.io.BufferedWriter(
                    new java.io.OutputStreamWriter(System.out, StandardCharsets.UTF_8)), true);
            }

            if (reportsArg != null) {
                ReportSink.open(reportsArg.replace("{seed}", Long.toUnsignedString(s)));
            }
            ReportSink.stepIndex = 0;

            ParityRunner runner = new ParityRunner(out);
            runner.tier = tierArg;
            runner.multimove = multimoveArg;
            if ("heuristic".equals(agentArg)) {
                // Seeded from the game seed, exactly as the Rust side does: the heuristic stream is
                // `seed ^ "HEURISTI"`, independent of the game dice and of decisionRng/actionRng.
                runner.heuristic = new HeuristicDriver(
                    s, heurScaleArg, ClassMask.parse(heurClassesArg));
                // `activate` and `move` are one unit: the plan is created by the activation and
                // consumed by the movement, so the driver exists exactly when both are owned.
                if (runner.heuristic.handles(com.fumbbl.ffb.ai.parity.heuristic.PromptClass.ACTIVATE_PLAYER)
                    && runner.heuristic.handles(com.fumbbl.ffb.ai.parity.heuristic.PromptClass.MOVE)) {
                    runner.activation = new com.fumbbl.ffb.ai.parity.heuristic.ActivationDriver(
                        runner.heuristic.sampler());
                } else if (runner.heuristic.handles(com.fumbbl.ffb.ai.parity.heuristic.PromptClass.ACTIVATE_PLAYER)
                    || runner.heuristic.handles(com.fumbbl.ffb.ai.parity.heuristic.PromptClass.MOVE)) {
                    System.err.println("--heur-classes: 'activate' and 'move' must be switched on "
                        + "together; the plan is created by one and consumed by the other.");
                    System.exit(2);
                }
            } else if (!"random".equals(agentArg)) {
                System.err.println("--agent must be 'random' or 'heuristic', got: " + agentArg);
                System.exit(2);
            }
            try {
                runner.run(gameState, homeTeamId, awayTeamId, s);
            } catch (RuntimeException e) {
                // A stock-engine exception used to escape main and kill the JVM, and with it every
                // seed still queued behind this one: goblin bb2025 @1.0 seed 67 threw
                // NullPointerException from bb2025 SneakyGitBehaviour (a foul on a Ball & Chain
                // player has no armour roll to read — docs/JAVA_DEFECTS.md JD-002) and the gate
                // reported 35 failures for ONE defect. Log it loudly and go on to the next seed;
                // the crashed seed still has no verdict of its own.
                System.err.println("JAVA_CRASH seed=" + Long.toUnsignedString(s) + " " + e);
                e.printStackTrace(System.err);
            } finally {
                out.flush();
                if (path != null) out.close();
                ReportSink.close();
            }
        }
    }

    // ── Game loop ─────────────────────────────────────────────────────────────

    /**
     * `java.util.Collections.shuffle(List)` (the ONE-ARG overload) draws from a private static
     * `Random` inside `java.util.Collections`, seeded from system entropy — so it is
     * non-deterministic WITHIN JAVA: the same parity seed can produce a different result on two
     * runs, and no Rust port could mirror it.
     *
     * The engine reaches it in BB2020 via
     * `StepApplyKickoffResult.handleCheeringFans` -> `Collections.shuffle(availablePrayerRolls)`,
     * which picks which Prayer to Nuffle the winning team receives. That path fires in a MIRROR
     * match because it compares two D6 rolls, not team values. (Same call in bb2020/bb2025
     * `StepPrayers`, `bb2025/StepThrowARock`, `bb2020/StepAssignTouchdowns` — currently
     * unreachable here, but the same hazard.)
     *
     * Rather than disable the feature, make Java reproducible: seed that shared field per game
     * from the parity seed. The engine is NOT modified — this is reflection from the harness, and
     * needs `--add-opens java.base/java.util=ALL-UNNAMED` (added by ffb-parity's runner.rs).
     * Rust reproduces the identical permutation with
     * `ffb_model::util::java_random::{JavaRandom, collections_shuffle}`, which are 1:1 ports of
     * `java.util.Random` and `Collections.shuffle` pinned in tests against real JVM output.
     *
     * NOTE: this is a SHARED stream for the whole game, like the dice stream — every shuffle call
     * draws from it in order, so Rust must shuffle at the same points and in the same sequence.
     */
    private static void seedCollectionsShuffleRng(long seed) {
        try {
            java.lang.reflect.Field f = java.util.Collections.class.getDeclaredField("r");
            f.setAccessible(true);
            f.set(null, new java.util.Random(seed ^ 0x5EEDC0113C7104L));
        } catch (ReflectiveOperationException | RuntimeException e) {
            // Loud, not silent: without this the run is non-deterministic and any "green" result
            // for a matchup that reaches a shuffle site is meaningless.
            System.err.println("FATAL: could not seed java.util.Collections' shuffle RNG: " + e
                + " — run the JVM with --add-opens java.base/java.util=ALL-UNNAMED");
            throw new IllegalStateException("Collections shuffle RNG not seeded", e);
        }
    }

    public void run(GameState gameState, String homeTeamId, String awayTeamId, long seed) {
        Game game = gameState.getGame();

        this.currentSeed = seed;
        this.decisionRng = new Xoshiro256StarStar(seed ^ 0xDEADBEEFCAFE0001L);
        this.actionRng = new Xoshiro256StarStar(seed ^ 0xC0FFEE_ACE0_0001L);
        seedCollectionsShuffleRng(seed);
        String initialHash = stateHash(game);
        out.println(String.format(
            "{\"i\":0,\"type\":\"game_start\",\"home\":\"%s\",\"away\":\"%s\",\"seed\":%d,\"state_hash\":\"%s\"}",
            escJson(homeTeamId), escJson(awayTeamId), seed, initialHash));
        // BACKLOG §M phase 2: the state hash carries no skill lists, so a skill one engine failed
        // to load would stay invisible until it mattered. FFB_SKILL_DUMP prints every player's
        // skills (side, shirt nr, sorted class names); Rust's RSKILLS line is the twin to diff.
        if (com.fumbbl.ffb.ai.parity.ParityEnv.get("FFB_SKILL_DUMP") != null) {
            for (boolean home : new boolean[] {true, false}) {
                com.fumbbl.ffb.model.Team t = home ? game.getTeamHome() : game.getTeamAway();
                for (com.fumbbl.ffb.model.Player<?> p : t.getPlayers()) {
                    java.util.List<String> names = new java.util.ArrayList<>();
                    for (com.fumbbl.ffb.model.skill.Skill s : p.getSkills()) {
                        names.add(s.getClass().getSimpleName());
                    }
                    java.util.Collections.sort(names);
                    System.err.println("JSKILLS " + (home ? "home" : "away") + " " + p.getNr() + " "
                        + String.join(",", names));
                }
            }
        }

        MatchRunner.injectForTeam(gameState, new ClientCommandStartGame(), true);
        MatchRunner.injectForTeam(gameState, new ClientCommandStartGame(), false);

        int iter = 0;
        // Track same-dialog repetitions to detect and break infinite loops
        // (e.g., a dialog re-fires after its handler fails to properly advance the state)
        com.fumbbl.ffb.dialog.DialogId lastDialogId = null;
        int sameDialogCount = 0;
        // Track a step that stays current without advancing (no dialog) — an UNHANDLED_STEP whose
        // default EndTurn can't advance it (e.g. ANIMAL_SAVAGERY) otherwise spins to MAX_ITERATIONS
        // (2,000,000), which reads as a hang. Break out fast so the run yields a definitive result
        // instead of stalling the whole parity report.
        StepId lastStepId = null;
        int sameStepNoDialogCount = 0;
        String endReason = "finished";
        // §Q1.2: written to the game_end line; a cleared dialog loop makes the game an abort.
        int loopsCleared = 0;
        while (game.getFinished() == null && ++iter < MAX_ITERATIONS) {
            IStep step = gameState.getCurrentStep();
            if (step == null) { endReason = "step_stack_empty"; break; }

            IDialogParameter dialog = game.getDialogParameter();
            StepId stepId = step.getId();
            // U6.2: the dialog this iteration hands to handleDialog, under the next step index
            // (runner.rs looks at a prompt that answers a dialog, legal_set::prompt_answers_a_dialog).
            if (dialog != null && stepId != StepId.INIT_SELECTING) {
                observeDialog(game);
            }

            if (iter > 100000 && iter % 100000 < 8) {
                System.err.println("SPIN: iter=" + iter + " step=" + stepId
                    + " dialog=" + (dialog == null ? "null" : dialog.getId())
                    + " mode=" + game.getTurnMode() + " homePlaying=" + game.isHomePlaying());
            }

            // Safety: if the same dialog fires > 500 times consecutively, clear it
            if (dialog != null) {
                if (dialog.getId() == lastDialogId) {
                    if (++sameDialogCount > 500) {
                        System.err.println("DIALOG_LOOP_CLEARED: " + dialog.getId()
                            + " at step " + stepId + " half=" + game.getHalf());
                        game.setDialogParameter(null);
                        loopsCleared++;
                        sameDialogCount = 0; lastDialogId = null; continue;
                    }
                } else { lastDialogId = dialog.getId(); sameDialogCount = 1; }
            } else { lastDialogId = null; sameDialogCount = 0; }

            // Safety: a no-dialog step that never advances = stuck (unhandled step). Break early.
            if (dialog == null && stepId == lastStepId) {
                if (++sameStepNoDialogCount > 500) {
                    System.err.println("STUCK_STEP: " + stepId + " unadvanced for "
                        + sameStepNoDialogCount + " iters — ending game to avoid a MAX_ITERATIONS spin");
                    // `endReason` is initialised to "finished" and was NOT overwritten here, so a
                    // game the harness GAVE UP on reported END_REASON: finished — which read as
                    // "Java ended normally" and sent two iterations (BACKLOG §H.20, §H.33) after the
                    // wrong cause. The STUCK_STEP line above was always printed, but `grep
                    // END_REASON` alone gave the opposite answer.
                    endReason = "stuck_step";
                    // JAVA_DEFECTS.md JD-001: a re-rolled punt distance leaves the stale
                    // outOfBounds flag on, StepCatchScatterThrowIn throws an IllegalStateException
                    // for the interior throw-in square, and the engine swallows it -- so the crash
                    // only ever surfaces here, as a stuck CATCH_SCATTER_THROW_IN. Name it like any
                    // other stock-Java crash (§Q1.2: reported separately, not a pass).
                    com.fumbbl.ffb.FieldCoordinate ballAt = game.getFieldModel().getBallCoordinate();
                    if (stepId == StepId.CATCH_SCATTER_THROW_IN && game.getFieldModel().isOutOfBounds()
                            && ballAt != null && ballAt.getX() >= 1 && ballAt.getX() <= 24
                            && ballAt.getY() >= 1 && ballAt.getY() <= 13) {
                        System.err.println("JAVA_CRASH seed=" + Long.toUnsignedString(currentSeed)
                            + " step=" + stepId + " JD-001 (swallowed IllegalStateException: Unable to"
                            + " determine throwInDirection, interior throw-in at " + ballAt + ")");
                        endReason = "java_crash";
                    }
                    break;
                }
            } else {
                lastStepId = (dialog == null) ? stepId : null;
                sameStepNoDialogCount = (dialog == null) ? 1 : 0;
            }

            probeState(stepId, dialog, game);
            try {
                if (dialog != null && stepId != StepId.INIT_SELECTING) {
                    handleDialog(dialog, game, gameState);
                } else {
                    handleStep(stepId, game, gameState);
                }
            } catch (RuntimeException e) {
                // A stock-engine exception (docs/JAVA_DEFECTS.md JD-002: bb2025 SneakyGitBehaviour
                // reads a null armour roll on a foul against a Ball & Chain player) ends the game
                // right here, in the state it had before the throwing step ran. Finalise the log
                // like a STUCK_STEP so the steps up to the crash still compare: Rust ports the
                // defect as "the step does nothing" and its no-progress guard ends the game at
                // the same point. The seed is a `java_crash`, never a `finished` game.
                System.err.println("JAVA_CRASH seed=" + Long.toUnsignedString(currentSeed)
                    + " step=" + stepId + " " + e);
                e.printStackTrace(System.err);
                endReason = "java_crash";
                break;
            }
        }

        if (iter >= MAX_ITERATIONS) endReason = "max_iterations";
        System.err.println("END_REASON: " + endReason + " iter=" + iter
            + " half=" + game.getHalf() + " turnHome=" + game.getTurnDataHome().getTurnNr()
            + " turnAway=" + game.getTurnDataAway().getTurnNr());

        // §Q1.4: the client view AFTER the game (SPP, MVP, winnings, fan factor) -- the per-step dumps
        // stop before the last activation. Same `i` as the game_end line; Rust writes its twin.
        String endViewDir = com.fumbbl.ffb.ai.parity.ParityEnv.get("FFB_CLIENT_VIEW_DIR");
        if (endViewDir != null) {
            java.io.File file = new java.io.File(endViewDir, "seed_" + currentSeed + "_java_view.jsonl");
            try (java.io.Writer w = new java.io.OutputStreamWriter(
                new java.io.FileOutputStream(file, true), java.nio.charset.StandardCharsets.UTF_8)) {
                w.write("{\"i\":" + stepIndex + ",\"game\":" + game.toJsonValue().toString() + "}\n");
            } catch (java.io.IOException e) {
                System.err.println("CLIENT_VIEW write failed: " + e.getMessage());
            }
        }

        // Finalize: fill post_hashes and flush all pending steps
        String endHash = stateHash(game);
        for (int i = 0; i < pending.size(); i++) {
            pending.get(i).postHash = (i + 1 < pending.size())
                ? pending.get(i + 1).stateHash
                : endHash;
        }
        for (PendingStep s : pending) {
            out.println(String.format(
                "{\"i\":%d,\"type\":\"step\",\"turn\":%d,\"half\":%d,\"active\":\"%s\","
                + "\"dialog\":\"None\",\"state_hash\":\"%s\","
                + "\"actions\":%s,\"chosen\":\"%s\","
                + "\"dice\":[],\"post_hash\":\"%s\",\"stack\":\"%s\"}",
                s.i, s.turn, s.half, s.active, s.stateHash, s.actions, s.chosen, s.postHash, s.stack));
        }
        // U6.2: the dialog decisions, after the steps (runner.rs writes them in the same place).
        for (Decision d : decisions) {
            out.println("{\"i\":" + d.i + ",\"type\":\"decision\",\"dialog\":"
                + com.eclipsesource.json.Json.value(d.dialog).toString()
                + ",\"actions\":" + jsonArray(d.actions) + "}");
        }

        int scoreHome = game.getGameResult().getScoreHome();
        int scoreAway = game.getGameResult().getScoreAway();
        if (com.fumbbl.ffb.ai.parity.ParityEnv.get("FFB_TRACE") != null) { System.err.println("JAVA_END state=" + stateString(game)); }
        out.println(String.format(
            "{\"i\":%d,\"type\":\"game_end\",\"home_score\":%d,\"away_score\":%d,\"state_hash\":\"%s\","
            + "\"end_reason\":\"%s\",\"loops_cleared\":%d}",
            stepIndex, scoreHome, scoreAway, endHash, endReason, loopsCleared));
    }

    /**
     * `FFB_STEPTRACE` mirror of the Rust driver's `RSTATE`: the state the per-step hash cannot
     * see, printed at every harness iteration. Same field order and encoding as Rust
     * (jersey ids `H6`/`A3`, base:active as `<base>:a|i`), so the two traces diff by eye at the
     * activation where the recorded hashes first disagree.
     */
    private void probeState(StepId stepId, IDialogParameter dialog, Game game) {
        if (com.fumbbl.ffb.ai.parity.ParityEnv.get("FFB_STEPTRACE") == null) return;
        FieldModel fm = game.getFieldModel();
        ActingPlayer ap = game.getActingPlayer();
        StringBuilder pl = new StringBuilder();
        for (boolean home : new boolean[] {true, false}) {
            for (Player<?> p : (home ? game.getTeamHome() : game.getTeamAway()).getPlayers()) {
                FieldCoordinate c = fm.getPlayerCoordinate(p);
                if (c == null || c.isBoxCoordinate()) continue;
                PlayerState st = fm.getPlayerState(p);
                if (pl.length() > 0) pl.append(',');
                pl.append(home ? 'H' : 'A').append(p.getNr()).append(':')
                  .append(st == null ? 0 : st.getBase()).append(':')
                  .append(st == null ? "?" : (st.isActive() ? "a" : "i"));
            }
        }
        String apId = "null";
        if (ap != null && ap.getPlayerId() != null) {
            Player<?> p = game.getPlayerById(ap.getPlayerId());
            apId = (p == null) ? ap.getPlayerId()
                : (game.getTeamHome().hasPlayer(p) ? "H" : "A") + p.getNr();
        }
        System.err.println("JSTATE i=" + stepIndex + " step=" + stepId
            + " dialog=" + (dialog == null ? "-" : dialog.getId())
            + " mode=" + game.getTurnMode() + " home=" + game.isHomePlaying()
            + " tH=" + game.getTurnDataHome().getTurnNr() + " tA=" + game.getTurnDataAway().getTurnNr()
            + " ap=" + apId
            + " act=" + (ap == null ? "null" : ap.getPlayerAction())
            + " acted=" + (ap != null && ap.hasActed())
            + " moved=" + (ap != null && ap.hasMoved())
            + " cm=" + (ap == null ? 0 : ap.getCurrentMove())
            + " pl=[" + pl + "]");
    }

    // ── Step handling ─────────────────────────────────────────────────────────

    private void handleStep(StepId stepId, Game game, GameState gameState) {
        switch (stepId) {

            case SETUP:
                resetCurrentTeam(game);
                // The heuristic agent SCORES the setup one placement at a time (Rust
                // `AgentPrompt::TeamSetup`, T = 0.30) when the `setup` class is on; Rust's engine
                // re-prompts after every PlacePlayer, and this loop is that prompt sequence.
                if (heuristic != null
                    && heuristic.handles(com.fumbbl.ffb.ai.parity.heuristic.PromptClass.TEAM_SETUP)) {
                    for (int guard = 0; guard < 64; guard++) {
                        com.fumbbl.ffb.ai.parity.heuristic.SetupPlacement.Placement pl =
                            heuristic.setupPlacement(game);
                        if (pl == null) {
                            break;
                        }
                        UtilServerSetup.setupPlayer(gameState, pl.playerId, new FieldCoordinate(pl.x, pl.y));
                    }
                } else {
                    placeReserves(game, gameState);
                }
                MatchRunner.inject(gameState, new ClientCommandEndTurn(TurnMode.SETUP, null));
                break;

            case KICKOFF: {
                // Deterministic random kick coord — matches Rust ParityAgent.
                // Home kicks to away's half (x 13..25), away kicks to home's half (x 0..12).
                boolean home = game.isHomePlaying();
                // The heuristic agent SCORES every square of the receiving half (Rust
                // `AgentPrompt::KickBall`, T = 0.10) when the `kick` class is on, and spends NO
                // decisionRng doing it — one sampler draw replaces the two uniform draws below.
                if (heuristic != null
                    && heuristic.handles(com.fumbbl.ffb.ai.parity.heuristic.PromptClass.KICK_BALL)) {
                    FieldCoordinate hk = heuristic.kickBall(game);
                    MatchRunner.inject(gameState,
                        new ClientCommandKickoff(home ? hk : hk.transform()));
                    break;
                }
                decisionRngAdvances++;
                int xRaw = (int) Long.remainderUnsigned(decisionRng.nextLong(), 13L);
                decisionRngAdvances++;
                int yRaw = (int) Long.remainderUnsigned(decisionRng.nextLong(), 13L);
                int x = home ? xRaw + 13 : xRaw;
                int y = yRaw + 1;
                FieldCoordinate kickCoord = new FieldCoordinate(x, y);
                MatchRunner.inject(gameState, new ClientCommandKickoff(home ? kickCoord : kickCoord.transform()));
                break;
            }

            case APPLY_KICKOFF_RESULT: {
                // R3.3d: under --coverage-bias a Quick Snap moves players one square each
                // (quickSnapMove, mirrored by random_agent.rs quick_snap_move); otherwise END_TURN.
                if (com.fumbbl.ffb.ai.parity.heuristic.HeuristicDriver.COVERAGE_BIAS > 0.0f
                        && game.getTurnMode() == TurnMode.QUICK_SNAP) {
                    Object[] qs = quickSnapMove(game);
                    if (qs != null) {
                        MatchRunner.inject(gameState, new com.fumbbl.ffb.net.commands.ClientCommandSetupPlayer(
                            (String) qs[0], (FieldCoordinate) qs[1]));
                        break;
                    }
                }
                // R3.3f: a coverage-bias High Kick moves the first active on-pitch player under the
                // ball when its square is free (highKickMove; random_agent.rs high_kick_move).
                if (com.fumbbl.ffb.ai.parity.heuristic.HeuristicDriver.COVERAGE_BIAS > 0.0f
                        && game.getTurnMode() == TurnMode.HIGH_KICK) {
                    Object[] hk = highKickMove(game);
                    if (hk != null) {
                        MatchRunner.inject(gameState, new com.fumbbl.ffb.net.commands.ClientCommandSetupPlayer(
                            (String) hk[0], (FieldCoordinate) hk[1]));
                        break;
                    }
                }
                // R3.3b: a coverage-bias Solid Defence sets each chosen player up again on the
                // square he left (coach's view), in choice order, then ends the turn.
                if (com.fumbbl.ffb.ai.parity.heuristic.HeuristicDriver.COVERAGE_BIAS > 0.0f
                        && game.getTurnMode() == TurnMode.SOLID_DEFENCE) {
                    Object[] next = null;
                    for (Object[] e : solidDefenceSquares) {
                        Player<?> p = game.getPlayerById((String) e[0]);
                        if (p != null && !e[1].equals(game.getFieldModel().getPlayerCoordinate(p))) {
                            next = e;
                            break;
                        }
                    }
                    if (next != null) {
                        FieldCoordinate at = (FieldCoordinate) next[1];
                        MatchRunner.inject(gameState, new com.fumbbl.ffb.net.commands.ClientCommandSetupPlayer(
                            (String) next[0], game.isHomePlaying() ? at : at.transform()));
                        break;
                    }
                    solidDefenceSquares.clear();
                }
                // R3.3g: a coverage-bias bb2016 Perfect Defence / bb2020 Solid Defence moves one
                // open player one square (defenceResetMove), then ends the turn.
                if (com.fumbbl.ffb.ai.parity.heuristic.HeuristicDriver.COVERAGE_BIAS > 0.0f
                        && (game.getTurnMode() == TurnMode.PERFECT_DEFENCE
                            || game.getTurnMode() == TurnMode.SOLID_DEFENCE)
                        && !isBb2025(game) && !defenceMoved) {
                    defenceMoved = true;
                    Object[] dm = defenceResetMove(game);
                    if (dm != null) {
                        MatchRunner.inject(gameState, new com.fumbbl.ffb.net.commands.ClientCommandSetupPlayer(
                            (String) dm[0], (FieldCoordinate) dm[1]));
                        break;
                    }
                } else {
                    defenceMoved = false;
                }
                MatchRunner.inject(gameState, new ClientCommandEndTurn(game.getTurnMode(), null));
                break;
            }

            case SWOOP:
                sendSwoopTarget(game, gameState);
                break;

            case INIT_PUNT:
                sendPuntTarget(game, gameState);
                break;

            // Bomb re-throw window (TurnMode BOMB_HOME / BOMB_AWAY): after a bomb is caught the
            // catcher becomes the acting player with THROW_BOMB and StepInitPassing PARKS with a
            // null thrower, waiting for a client command naming the new target. NOTHING DECLARED
            // this action -- the engine set it -- so the phase-1/phase-2 activation loop is never
            // entered for it, and the step spun forever as UNHANDLED_STEP. That is the whole reason
            // "phase 2 is never reached for THROW_BOMB": the re-throw has no declaration at all.
            case INIT_PASSING: {
                // StepInitPassing.executeStep RETURNS IMMEDIATELY while the thrower is unset, so a
                // decline is impossible here: neither CLIENT_END_TURN nor a deselect can advance the
                // step (both set their flag and are then swallowed by that early return). The only
                // command that advances it is CLIENT_PASS, which sets thrower = acting player. So the
                // bomb must actually be thrown, using the SAME candidate rule and the SAME single
                // actionRng draw as an ordinary pass -- Rust's agent mirrors it on the BombRethrow
                // prompt via legal_pass_receivers.
                // Gate on thrower==null: that is the RE-THROW park (no CLIENT_PASS seen yet).
                // A park with the thrower SET is an OUT-OF-RANGE declared pass/bomb --
                // InitPassing's CLIENT_PASS/TARGET_COORDINATE handlers set the thrower before the
                // range check refuses to advance -- and the established contract for that park is
                // END_TURN (zero dice), which Rust's InitPassing refusal also produces (underworld
                // seed 72). Redrawing unconditionally made Java re-pick an out-of-range target
                // until it landed in range (goblin bb2016 seed 21: two rejected picks, then a
                // full bomb chain Rust never ran).
                ActingPlayer bombAp = game.getActingPlayer();
                if (game.getThrower() == null && bombAp != null && bombAp.getPlayerId() != null) {
                    sendPassAction(game, gameState, bombAp.getPlayerId());
                } else {
                    MatchRunner.inject(gameState, new ClientCommandEndTurn(game.getTurnMode(), null));
                }
                break;
            }

            case HIT_AND_RUN:
                sendHitAndRunTarget(game, gameState);
                break;

            case THEN_I_STARTED_BLASTIN:
                // Turn-mode wait, no dialog: the coach answers with CLIENT_TARGET_SELECTED.
                // Fires for BOTH waits — the initial pick (source = the acting star,
                // opponents only) and the roll-2 replacement pick (source = the ORIGINAL
                // target, either team, star excluded; the opposing coach chooses). Candidate
                // rule mirrors the client's ThenIStartedBlastinLogicModule.isValidTarget;
                // answer contract mirrors the Rust agent: coordinate-sorted, single
                // actionRng pick, EndTurn when empty.
                sendBlastinTarget(game, gameState);
                break;

            case RAIDING_PARTY:
                // Square wait (no dialog): StepRaidingParty published the eligible squares as
                // MoveSquares and waits for CLIENT_FIELD_COORDINATE. Same contract as
                // sendPuntTarget/sendHitAndRunTarget: coordinate-sorted, single actionRng pick,
                // mirrored for the away coach (the server un-mirrors).
                sendRaidingPartyTarget(game, gameState);
                break;

            case FIRST_MOVE_FURIOUS_OUTBURST:
            case SECOND_MOVE_FURIOUS_OUTBURST:
                // Square waits (no dialog), exactly like RAIDING_PARTY above:
                // StepFirstMoveFuriousOutburst publishes the empty squares adjacent to the stab
                // target as MoveSquares and waits for CLIENT_FIELD_COORDINATE; the second move
                // publishes the squares within 3 of the new position and waits again. Same
                // contract: coordinate-sorted, single actionRng pick, mirrored for the away coach.
                sendFuriousOutburstSquare(game, gameState);
                break;

            case INIT_SELECTING: {
                ActingPlayer ap = game.getActingPlayer();
                if (ap == null || ap.getPlayerId() == null) {
                    boolean homePlaying = game.isHomePlaying();
                    int turn = homePlaying ? game.getTurnDataHome().getTurnNr()
                                          : game.getTurnDataAway().getTurnNr();
                    // R3.3c: under --coverage-bias a kick-off Blitz turn (TurnMode.BLITZ: Blitz! /
                    // Charge!) is played -- neither turn guard closes it; agent/mod.rs
                    // kickoff_blitz_open mirrors this.
                    boolean kickoffBlitzOpen =
                        com.fumbbl.ffb.ai.parity.heuristic.HeuristicDriver.COVERAGE_BIAS > 0.0f
                            && game.getTurnMode() == TurnMode.BLITZ;
                    // ... and the Kick-off Return window too, which keeps its single activation
                    // (agent/mod.rs kickoff_window_played).
                    boolean kickoffWindowPlayed = kickoffBlitzOpen
                        || (com.fumbbl.ffb.ai.parity.heuristic.HeuristicDriver.COVERAGE_BIAS > 0.0f
                            && (game.getTurnMode() == TurnMode.KICKOFF_RETURN
                                || game.getTurnMode() == TurnMode.PASS_BLOCK));
                    if (turn < 1 && !kickoffWindowPlayed) {
                        probeEndTurn(game, "turn<1");
                        MatchRunner.inject(gameState, new ClientCommandEndTurn(game.getTurnMode(), null));
                        break;
                    }
                    // Build turn key to detect new turns (same as Rust's last_turn_key).
                    String turnKey = game.getHalf() + ":" + turn + ":" + homePlaying;
                    if (!turnKey.equals(lastTurnKey)) {
                        // New turn: compute and save full eligible list in roster order.
                        lastTurnKey = turnKey;
                        eligibleThisTurn = computeEligiblePlayers(game);
                        usedThisTurn.clear();
                    }
                    // R3.6b FFB_CONCEDE=<half>:<turn>:<home|away>: at that team's activation choice
                    // of that turn (REGULAR mode, nobody acting) the coach concedes
                    // (CLIENT_CONCEDE_GAME CONFIRMED), logged as a "Concede" step; runner.rs mirrors
                    // it. Needs allowConcessions (FFB_GAME_OPTIONS).
                    if (tier >= 3 && !concedeSent && game.getTurnMode() == TurnMode.REGULAR
                            && concedeNow(game.getHalf(), turn, homePlaying)) {
                        concedeSent = true;
                        recordStep(game, gameState, "Concede", gameState.getDiceRoller().getCallCount());
                        MatchRunner.injectForTeam(gameState,
                            new com.fumbbl.ffb.net.commands.ClientCommandConcedeGame(
                                com.fumbbl.ffb.ConcedeGameStatus.CONFIRMED),
                            homePlaying);
                        break;
                    }
                    // Non-Regular modes (kickoff Blitz!, QuickSnap): one activation then EndTurn.
                    if (game.getTurnMode() != TurnMode.REGULAR && !kickoffBlitzOpen && !usedThisTurn.isEmpty()) {
                        justDeselected = true;
                        probeEndTurn(game, "window-closed");
                        MatchRunner.inject(gameState, new ClientCommandEndTurn(game.getTurnMode(), null));
                        break;
                    }
                    // Build remaining eligible (roster order, same as Rust's eligible_this_turn Vec).
                    List<Object[]> remaining = new ArrayList<>();
                    for (Object[] entry : eligibleThisTurn) {
                        String pid = (String) entry[0];
                        if (!usedThisTurn.contains(pid)) {
                            remaining.add(entry);
                        }
                    }
                    // Pick with inactive-skip loop (AGENT_CONTRACT.md §2.4): a pick that
                    // lands on a just-unstunned player (PlayerState.isActive() == false)
                    // consumes its decisionRng call but is rejected; re-pick from the
                    // shrunk remaining list. Tier 2 never rejects (no action is ever
                    // started, so the server-side SKIP never triggers) — the loop runs
                    // once there, preserving the historical T2 RNG pattern.
                    while (true) {
                        if (remaining.isEmpty() || justDeselected) {
                            // All players used for this turn, or non-Regular mode reset: EndTurn.
                            probeEndTurn(game, justDeselected ? "latch" : "all-used");
                            justDeselected = false;
                            usedThisTurn.clear();
                            MatchRunner.inject(gameState, new ClientCommandEndTurn(game.getTurnMode(), null));
                            break;
                        }
                        // The heuristic agent picks the player AND the action together: they are
                        // one decision (the two-level draw groups by declaration), so the two
                        // separate RNG picks below are replaced wholesale rather than one at a
                        // time. Neither decisionRng nor actionRng is consumed here, and the Rust
                        // side skips both the same way.
                        if (activation != null) {
                            activation.refreshTurn(game);
                            if (com.fumbbl.ffb.ai.parity.ParityEnv.get("FFB_CANDSUM") != null) {
                                com.fumbbl.ffb.model.TurnData ptd = game.isHomePlaying()
                                    ? game.getTurnDataHome() : game.getTurnDataAway();
                                System.err.println("JFLAGS turn=" + ptd.getTurnNr()
                                    + " home=" + game.isHomePlaying()
                                    + " blitz=" + ptd.isBlitzUsed() + " pass=" + ptd.isPassUsed()
                                    + " hand=" + ptd.isHandOverUsed() + " foul=" + ptd.isFoulUsed());
                            }
                            // LIVE, not the turn-start snapshot. Rust reads `eligible_players` off
                            // the engine's prompt, which the engine recomputes for every
                            // activation; the snapshot above is a harness convenience that the
                            // random path needs because its `idx % N` alignment depends on the list
                            // never changing size mid-turn. The heuristic consumes no RNG here, so
                            // it can afford the truth -- and it needs it: a victim knocked down
                            // during the acting team's OWN turn makes FOUL legal for his
                            // neighbours, which the engine allows and a turn-start snapshot cannot
                            // see. `computeEligiblePlayers` is a pure function of the current game
                            // state, so recomputing it is exactly what the engine would report.
                            List<Object[]> liveRemaining = new ArrayList<>();
                            for (Object[] entry : computeEligiblePlayers(game)) {
                                if (!usedThisTurn.contains((String) entry[0])) {
                                    liveRemaining.add(entry);
                                }
                            }
                            if (liveRemaining.isEmpty()) {
                                justDeselected = false;
                                usedThisTurn.clear();
                                MatchRunner.inject(gameState,
                                    new ClientCommandEndTurn(game.getTurnMode(), null));
                                break;
                            }
                            com.fumbbl.ffb.ai.parity.heuristic.ActivationChoice.Decision hd =
                                activation.chooseActivation(game, eligibleFor(game, liveRemaining));
                            if (hd.player == null) {
                                justDeselected = false;
                                usedThisTurn.clear();
                                MatchRunner.inject(gameState,
                                    new ClientCommandEndTurn(game.getTurnMode(), null));
                                break;
                            }
                            String hPlayerId = hd.player;
                            PlayerAction hAction = actionFromName(hd.action);
                            for (int ri = 0; ri < remaining.size(); ri++) {
                                if (hPlayerId.equals(remaining.get(ri)[0])) {
                                    remaining.remove(ri);
                                    break;
                                }
                            }
                            usedThisTurn.add(hPlayerId);
                            heuristicTarget = hd.target;
                            if (!isHandledActingAction(hAction)) {
                                System.err.println("UNHANDLED_ACTING_ACTION_AT_PICK: " + hAction
                                    + " pid=" + hPlayerId + " -- deselecting, no step logged");
                                continue;
                            }
                            recordStep(game, gameState, "Activate(" + hPlayerId + "," + hAction + ")",
                                gameState.getDiceRoller().getCallCount());
                            blitzBlockSent = false;
                            bb2016BlitzMoveSent = false;
                            // Declared exactly as the random path declares it; phase 2 then reads
                            // the acting player back out of the game and dispatches. A star
                            // special is a COMMAND PAIR and never a bare declaration -- see
                            // sendStarSpecialDeclaration.
                            if (!sendStarSpecialDeclaration(game, gameState, hPlayerId, hAction)) {
                                MatchRunner.inject(gameState,
                                    new ClientCommandActingPlayer(hPlayerId, hAction, false));
                            }
                            break;
                        }
                        // Pick random player using decisionRng (matches Rust's decision_rng.pick()).
                        int pi = (int) Long.remainderUnsigned(decisionRng.nextLong(), remaining.size());
                        decisionRngAdvances++;
                        Object[] entry = remaining.remove(pi);
                        String playerId = (String) entry[0];
                        if (DEBUG_ACT) System.err.println("JAVA_PPICK pid=" + playerId + " pick=" + pi
                            + " N=" + (remaining.size() + 1));
                        PlayerAction[] actions = (PlayerAction[]) entry[1];
                        usedThisTurn.add(playerId);
                        if (tier >= 3) {
                            Player<?> picked = game.getPlayerById(playerId);
                            PlayerState pickedState = (picked != null)
                                ? game.getFieldModel().getPlayerState(picked) : null;
                            if (pickedState != null && !pickedState.isActive()) {
                                if (DEBUG) System.err.println("SKIP_INACTIVE pid=" + playerId);
                                continue; // rejected pick — decisionRng call consumed, no step logged
                            }
                        }
                        // Action pick (AGENT_CONTRACT.md §5): tier 3 first drops snapshot
                        // actions consumed earlier this turn (the eligible list is captured
                        // at turn start), then consumes exactly 1 actionRng call over the
                        // remaining list (even when length 1). Tier 2 keeps actions[0]
                        // (historical T2 RNG pattern).
                        PlayerAction action;
                        if (tier >= 3) {
                            PlayerAction[] live = filterStaleActions(game, playerId, actions);
                            int ai = (int) Long.remainderUnsigned(actionRng.nextLong(), live.length);
                            action = live[ai];
                            if (DEBUG_ACT) {
                                StringBuilder sb = new StringBuilder();
                                for (PlayerAction a : live) { if (sb.length() > 0) sb.append(','); sb.append(a); }
                                System.err.println("JAVA_ACT_PICK pid=" + playerId + " N=" + live.length
                                    + " idx=" + ai + " action=" + action + " live=[" + sb + "]"
                                    + " snapshot=" + actions.length);
                            }
                        } else {
                            action = actions[0];
                        }
                        // sendConcreteAction handles only MOVE/STAND_UP/BLOCK/BLITZ*/FOUL*/PASS*/
                        // HAND_OVER*/THROW_TEAM_MATE*; everything else hits its `default:` arm and is
                        // immediately DESELECTED without touching the game state. Recording a step for
                        // such an activation logged a phantom no-op step (identical pre/post hash) that
                        // the Rust agent, which re-picks inside its own loop, never produces -- shifting
                        // every later step index by one (goblin bb2016 seed 1 i=2: the Bombardier's
                        // THROW_BOMB). Skip it the same way an inactive pick is skipped above: the
                        // decisionRng/actionRng calls are already consumed and the player is already in
                        // usedThisTurn, so the next iteration simply picks someone else.
                        if (!isHandledActingAction(action)) {
                            System.err.println("UNHANDLED_ACTING_ACTION_AT_PICK: " + action + " pid=" + playerId
                                + " -- deselecting, no step logged");
                            continue;
                        }
                        // §Q1.2c: a FOUL picked from the turn-start snapshot whose victims have all
                        // stood up or moved away. sendFoulAction would deselect it in phase 2 -- but
                        // only AFTER recordStep logged a phantom no-op step that Rust's agent (which
                        // folds the foul target into the pick and re-picks in its own loop:
                        // random_agent.rs RUST_FOUL_DESELECT) never produces, shifting every later
                        // step index by one (ogre bb2016 scale 0 classes none, seed 7 i=52). Skip it
                        // like an unhandled action: same target rule as sendFoulAction, no draw.
                        if (action == PlayerAction.FOUL && !hasRandomFoulTarget(game, playerId)) {
                            if (DEBUG_ACT) System.err.println("JAVA_FOUL_DESELECT pid=" + playerId
                                + " -- no foul target, no step logged");
                            continue;
                        }
                        String chosen = "Activate(" + playerId + "," + action.toString() + ")";
                        recordStep(game, gameState, chosen, gameState.getDiceRoller().getCallCount());
                        blitzBlockSent = false;
                        bb2016BlitzMoveSent = false;
                        // BLITZ is declared as BLITZ_MOVE: StepInitSelecting dispatches it to
                        // BLITZ_SELECT (target selection sets blitzUsed), then the block is
                        // sent from phase 2 once the target selection state exists.
                        // TREACHEROUS declares as the client's command pair: the acting player
                        // is set with PASS_MOVE (a ball action Treacherous itself adds to the
                        // menu), then CLIENT_USE_SKILL(treacherous) — StepInitSelecting's skill
                        // chain turns that into fDispatchPlayerAction=TREACHEROUS+forceGoto.
                        // BLACK_INK declares as ActingPlayer(MOVE) + UseSkill(blackInk); the
                        // engine dispatches BLACK_INK via the InitSelecting skill chain, and the
                        // player continues the MOVE afterwards (phase 2 sendMoveAction).
                        if (action == PlayerAction.BLACK_INK) {
                            Player<?> bPlayer = game.getPlayerById(playerId);
                            com.fumbbl.ffb.model.skill.Skill blackInk =
                                bPlayer.getSkillWithProperty(com.fumbbl.ffb.model.property.NamedProperties.canGazeAutomatically);
                            MatchRunner.inject(gameState, new ClientCommandActingPlayer(playerId, PlayerAction.MOVE, false));
                            MatchRunner.inject(gameState, new com.fumbbl.ffb.net.commands.ClientCommandUseSkill(
                                blackInk, true, playerId, null, false));
                            break;
                        }
                        if (action == PlayerAction.THEN_I_STARTED_BLASTIN) {
                            Player<?> zPlayer = game.getPlayerById(playerId);
                            java.util.Optional<com.fumbbl.ffb.model.skill.Skill> blastin =
                                com.fumbbl.ffb.util.UtilCards.getUnusedSkillWithProperty(zPlayer,
                                    com.fumbbl.ffb.model.property.NamedProperties.canBlastRemotePlayer);
                            MatchRunner.inject(gameState, new ClientCommandActingPlayer(playerId, PlayerAction.MOVE, false));
                            if (blastin.isPresent()) {
                                MatchRunner.inject(gameState, new com.fumbbl.ffb.net.commands.ClientCommandUseSkill(
                                    blastin.get(), true, playerId, null, false));
                            }
                            break;
                        }
                        if (action == PlayerAction.CATCH_OF_THE_DAY) {
                            Player<?> cPlayer = game.getPlayerById(playerId);
                            java.util.Optional<com.fumbbl.ffb.model.skill.Skill> cotd =
                                com.fumbbl.ffb.util.UtilCards.getUnusedSkillWithProperty(cPlayer,
                                    com.fumbbl.ffb.model.property.NamedProperties.canGetBallOnGround);
                            MatchRunner.inject(gameState, new ClientCommandActingPlayer(playerId, PlayerAction.MOVE, false));
                            if (cotd.isPresent()) {
                                MatchRunner.inject(gameState, new com.fumbbl.ffb.net.commands.ClientCommandUseSkill(
                                    cotd.get(), true, playerId, null, false));
                            }
                            break;
                        }
                        if (action == PlayerAction.BALEFUL_HEX) {
                            Player<?> bPlayer = game.getPlayerById(playerId);
                            java.util.Optional<com.fumbbl.ffb.model.skill.Skill> hex =
                                com.fumbbl.ffb.util.UtilCards.getUnusedSkillWithProperty(bPlayer,
                                    com.fumbbl.ffb.model.property.NamedProperties.canMakeOpponentMissTurn);
                            MatchRunner.inject(gameState, new ClientCommandActingPlayer(playerId, PlayerAction.MOVE, false));
                            if (hex.isPresent()) {
                                MatchRunner.inject(gameState, new com.fumbbl.ffb.net.commands.ClientCommandUseSkill(
                                    hex.get(), true, playerId, null, false));
                            }
                            break;
                        }
                        if (action == PlayerAction.LOOK_INTO_MY_EYES) {
                            Player<?> lPlayer = game.getPlayerById(playerId);
                            // getUnusedSkillWithProperty(Player,..) returns Optional — never null-check it.
                            java.util.Optional<com.fumbbl.ffb.model.skill.Skill> lime =
                                com.fumbbl.ffb.util.UtilCards.getUnusedSkillWithProperty(lPlayer,
                                    com.fumbbl.ffb.model.property.NamedProperties.canStealBallFromOpponent);
                            MatchRunner.inject(gameState, new ClientCommandActingPlayer(playerId, PlayerAction.MOVE, false));
                            if (lime.isPresent()) {
                                MatchRunner.inject(gameState, new com.fumbbl.ffb.net.commands.ClientCommandUseSkill(
                                    lime.get(), true, playerId, null, false));
                            }
                            break;
                        }
                        if (action == PlayerAction.AUTO_GAZE_ZOAT) {
                            // Declared exactly like BLACK_INK: ActingPlayer(MOVE) then
                            // ClientCommandUseSkill(zoat). Java's CLIENT_USE_SKILL chain keys on
                            // canGazeAutomaticallyThreeSquaresAway and dispatches AUTO_GAZE_ZOAT
                            // with forceGotoOnDispatch, never calling changeActingPlayer.
                            Player<?> zPlayer = game.getPlayerById(playerId);
                            java.util.Optional<com.fumbbl.ffb.model.skill.Skill> zoat =
                                com.fumbbl.ffb.util.UtilCards.getUnusedSkillWithProperty(zPlayer,
                                    com.fumbbl.ffb.model.property.NamedProperties.canGazeAutomaticallyThreeSquaresAway);
                            MatchRunner.inject(gameState, new ClientCommandActingPlayer(playerId, PlayerAction.MOVE, false));
                            if (zoat.isPresent()) {
                                MatchRunner.inject(gameState, new com.fumbbl.ffb.net.commands.ClientCommandUseSkill(
                                    zoat.get(), true, playerId, null, false));
                            }
                            break;
                        }
                        if (action == PlayerAction.WISDOM_OF_THE_WHITE_DWARF) {
                            // The client offers WISDOM from the ordinary action modules and sends
                            // sendUseWisdom() -> ClientCommandUseTeamMatesWisdom. Java's
                            // StepInitSelecting handles it by setting ONLY the dispatch action
                            // (fDispatchPlayerAction = WISDOM_OF_THE_WHITE_DWARF,
                            // forceGotoOnDispatch = true) and never calls changeActingPlayer, so
                            // the declared action stays MOVE. Same command pair as BLACK_INK;
                            // Rust folds it into one ActivatePlayer and bridges identically.
                            MatchRunner.inject(gameState,
                                new ClientCommandActingPlayer(playerId, PlayerAction.MOVE, false));
                            MatchRunner.inject(gameState,
                                new com.fumbbl.ffb.net.commands.ClientCommandUseTeamMatesWisdom());
                            break;
                        }
                        if (action == PlayerAction.THROW_KEG) {
                            // The client declares a keg in TWO commands: sendActingPlayer(player,
                            // THROW_KEG) puts it in ClientStateId.THROW_KEG, then the coach clicks a
                            // target and sendThrowKeg(target) follows. Both are handled by
                            // StepInitSelecting, the second publishing TARGET_PLAYER_ID.
                            // Targets are ThrowKegLogicModule.isValidTarget: distance <= 3, base
                            // STANDING, opposing team. Coordinate-sorted, single actionRng pick —
                            // Rust's agent folds the same pair into one ActivatePlayer carrying the
                            // target and draws identically.
                            FieldModel kegFm = game.getFieldModel();
                            FieldCoordinate kegCoord = playerCoordinate(game, playerId);
                            Team kegOpponent = game.isHomePlaying() ? game.getTeamAway() : game.getTeamHome();
                            List<Player<?>> kegTargets = new ArrayList<>();
                            if (kegCoord != null) {
                                for (Player<?> op : kegOpponent.getPlayers()) {
                                    FieldCoordinate oc = kegFm.getPlayerCoordinate(op);
                                    PlayerState ops = kegFm.getPlayerState(op);
                                    if (oc == null || ops == null) continue;
                                    if (oc.distanceInSteps(kegCoord) <= 3
                                            && ops.getBase() == PlayerState.STANDING) {
                                        kegTargets.add(op);
                                    }
                                }
                            }
                            sortPlayersByCoordinate(kegTargets, kegFm);
                            if (kegTargets.isEmpty()) {
                                // No square the coach could click — the declaration never completes.
                                if (DEBUG) System.err.println("JAVA_KEG_DESELECT pid=" + playerId
                                    + " (no valid keg target)");
                                MatchRunner.inject(gameState, new ClientCommandActingPlayer(null, null, false));
                                break;
                            }
                            int kegIdx = (int) Long.remainderUnsigned(actionRng.nextLong(), kegTargets.size());
                            Player<?> kegTarget = kegTargets.get(kegIdx);
                            if (DEBUG) System.err.println("JAVA_KEG_PICK pid=" + playerId + " N="
                                + kegTargets.size() + " idx=" + kegIdx + " target=" + kegTarget.getId());
                            MatchRunner.inject(gameState,
                                new ClientCommandActingPlayer(playerId, PlayerAction.THROW_KEG, false));
                            MatchRunner.inject(gameState,
                                new com.fumbbl.ffb.net.commands.ClientCommandThrowKeg(kegTarget.getId()));
                            break;
                        }
                        if (action == PlayerAction.FURIOUS_OUTPBURST) {
                            // The turn-start eligible snapshot goes STALE: the team's blitz can be
                            // spent, or the star's targets can walk out of range, between the
                            // snapshot and this declaration. Declaring it anyway makes the STOCK
                            // ENGINE THROW — every abort path in the bb2025 FuriousOutburst
                            // sequence jumps to the `END` label, which IS StepEndFuriousOutburst,
                            // and that step dereferences
                            // fieldModel.getTargetSelectionState().getSelectedPlayerId()
                            // unconditionally (NPE at StepEndFuriousOutburst:71; it killed the
                            // batched JVM at wood_elf bb2025 seed 65 i=190, state `f1000,0000`).
                            // The real client never gets there because SelectLogicModule
                            // re-evaluates isFuriousOutburstAvailable at click time. Re-check it
                            // here and DESELECT when it no longer holds — the same treatment
                            // sendFoulAction gives a foul whose victim has moved. Rust's agent
                            // mirrors this in random_agent's 'reselect loop.
                            Player<?> foPlayer = game.getPlayerById(playerId);
                            FieldModel foFm = game.getFieldModel();
                            PlayerState foPs = (foPlayer == null) ? null : foFm.getPlayerState(foPlayer);
                            FieldCoordinate foCoord = (foPlayer == null) ? null : foFm.getPlayerCoordinate(foPlayer);
                            Team foOpponent = game.isHomePlaying() ? game.getTeamAway() : game.getTeamHome();
                            boolean stillAvailable = foPlayer != null && foPs != null && foCoord != null
                                && foPs.isActive() && foPs.getBase() == PlayerState.STANDING
                                && !game.getTurnData().isBlitzUsed()
                                && com.fumbbl.ffb.util.UtilCards.hasUnusedSkillWithProperty(foPlayer,
                                    com.fumbbl.ffb.model.property.NamedProperties.canTeleportBeforeAndAfterAvRollAttack)
                                && com.fumbbl.ffb.util.ArrayTool.isProvided(
                                    com.fumbbl.ffb.util.UtilPlayer.findBlockablePlayers(game, foOpponent, foCoord, 3));
                            if (!stillAvailable) {
                                if (DEBUG) System.err.println("JAVA_FO_DESELECT pid=" + playerId
                                    + " (stale turn-start offer)");
                                MatchRunner.inject(gameState, new ClientCommandActingPlayer(null, null, false));
                                break;
                            }
                            MatchRunner.inject(gameState,
                                new ClientCommandActingPlayer(playerId, PlayerAction.FURIOUS_OUTPBURST, false));
                            break;
                        }
                        if (action == PlayerAction.RAIDING_PARTY) {
                            Player<?> rPlayer = game.getPlayerById(playerId);
                            com.fumbbl.ffb.model.skill.Skill raiding =
                                rPlayer.getSkillWithProperty(com.fumbbl.ffb.model.property.NamedProperties.canMoveOpenTeamMate);
                            MatchRunner.inject(gameState, new ClientCommandActingPlayer(playerId, PlayerAction.MOVE, false));
                            MatchRunner.inject(gameState, new com.fumbbl.ffb.net.commands.ClientCommandUseSkill(
                                raiding, true, playerId, null, false));
                            break;
                        }
                        if (action == PlayerAction.TREACHEROUS) {
                            Player<?> tPlayer = game.getPlayerById(playerId);
                            com.fumbbl.ffb.model.skill.Skill treacherous =
                                tPlayer.getSkillWithProperty(com.fumbbl.ffb.model.property.NamedProperties.canStabTeamMateForBall);
                            MatchRunner.inject(gameState, new ClientCommandActingPlayer(playerId, PlayerAction.PASS_MOVE, false));
                            MatchRunner.inject(gameState, new com.fumbbl.ffb.net.commands.ClientCommandUseSkill(
                                treacherous, true, playerId, null, false));
                            break;
                        }
                        PlayerAction declared = (action == PlayerAction.BLITZ) ? PlayerAction.BLITZ_MOVE : action;
                        // The real client declares a foul as FOUL_MOVE in every edition
                        // (SelectLogicModule), as the heuristic path already does
                        // (actionFromName); CLIENT_FOUL then changes it to FOUL. Declaring bare FOUL
                        // here made the random contract's playerAction report read "foul" where
                        // Rust's fold (and the client) report "foulMove" -- steps identical, report
                        // stream not (BACKLOG §K, found on bb2020 random gates).
                        if (action == PlayerAction.FOUL) {
                            declared = PlayerAction.FOUL_MOVE;
                        }
                        MatchRunner.inject(gameState, new ClientCommandActingPlayer(playerId, declared, false));
                        break;
                    }
                } else {
                    // Player is activated (phase 2).
                    // Tier 2 and non-Regular modes (Blitz!, QuickSnap): immediately deselect;
                    // justDeselected makes the next phase-1 visit EndTurn (one pick per turn).
                    // R3.3c: under --coverage-bias a kick-off Blitz turn is played (the mover acts);
                    // heuristic_agent.rs's Move-prompt deselect has the same exception.
                    boolean kickoffBlitzPlayed =
                        com.fumbbl.ffb.ai.parity.heuristic.HeuristicDriver.COVERAGE_BIAS > 0.0f
                            && (game.getTurnMode() == TurnMode.BLITZ
                                || game.getTurnMode() == TurnMode.KICKOFF_RETURN
                                || game.getTurnMode() == TurnMode.PASS_BLOCK);
                    if (tier <= 2 || (game.getTurnMode() != TurnMode.REGULAR && !kickoffBlitzPlayed)) {
                        justDeselected = true;
                        MatchRunner.inject(gameState, new ClientCommandActingPlayer(null, null, false));
                    } else {
                        sendConcreteAction(game, gameState);
                    }
                }
                break;
            }

            case KICKOFF_RETURN:
                probeEndTurn(game, "kickoff-return-arm"); MatchRunner.inject(gameState, new ClientCommandEndTurn(game.getTurnMode(), null));
                break;

            case INIT_MOVING: {
                // After StepInitSelecting dispatched CLIENT_MOVE, the move sequence stops here
                // waiting for the end-of-move signal. Send deselect to end the player's
                // activation and return INIT_SELECTING to the next player (same team turn).
                ActingPlayer imAp = game.getActingPlayer();
                String imPid = (imAp != null) ? imAp.getPlayerId() : "null";
                if (DEBUG) System.err.println("JAVA_IM pid=" + imPid + " si=" + stepIndex);
                // The random contract ends the activation here unconditionally, which is why it can
                // never move more than one square. The heuristic owns a PLAN that outlives the
                // engine's first move prompt -- post-block blitz movement, a give whose run-up has
                // not finished, a re-plan after the board moved -- so it gets the same second look
                // Rust's StepInitMoving gives it, and answers with MoveReplay rather than a
                // reflexive deselect. `replayMove` still returns END_PLAYER_ACTION for the plain
                // delivered move, so the random behaviour is what a spent plan reduces to.
                if (activation != null && imAp != null && imAp.getPlayerId() != null) {
                    sendMoveAction(game, gameState, imAp.getPlayerId());
                    break;
                }
                MatchRunner.inject(gameState, new ClientCommandActingPlayer(null, null, false));
                break;
            }

            case INIT_BLOCKING: {
                // StepInitBlocking parks WITHOUT setting a next action when it was pushed with
                // ASK_FOR_BLOCK_KIND -- bb2020/bb2025 StepInitBlocking:199 sets
                // TurnMode.SELECT_BLOCK_KIND and waits for a CLIENT_BLOCK naming the block kind.
                // StepEndBlocking:282 turns that flag on for a FORCED SECOND BLOCK (Frenzy) when
                // the attacker still has an unused `providesBlockAlternative` skill -- which a
                // plain Ulfwerener acquires the moment the Stiletto prayer hands him a temporary
                // Stab (norse bb2020 seed 90 i=87). There was no handler, so the runner fell
                // through to the UNHANDLED_STEP default and ENDED THE TURN in the middle of a
                // frenzy follow-up, while Rust -- which never asks -- threw the second block.
                // Answer the way the plain block is chosen everywhere else in this runner: same
                // defender, no stab/chainsaw/vomit/fire/chomp. That leaves the step exactly where
                // an askForBlockKind=false push would have left it, which is Rust's behaviour.
                ActingPlayer ibAp = game.getActingPlayer();
                String ibDefenderId = game.getDefenderId();
                if (game.getTurnMode() == TurnMode.SELECT_BLOCK_KIND && ibAp != null
                    && ibAp.getPlayerId() != null && ibDefenderId != null) {
                    if (DEBUG) System.err.println("JAVA_BLOCKKIND pid=" + ibAp.getPlayerId()
                        + " def=" + ibDefenderId);
                    MatchRunner.inject(gameState, new ClientCommandBlock(
                        ibAp.getPlayerId(), ibDefenderId, false, false, false, false, false));
                } else if (isBb2016(game) && ibAp != null && ibAp.getPlayerId() != null
                    && ibAp.getPlayerAction() == PlayerAction.MULTIPLE_BLOCK && ibDefenderId == null
                    && multiBlockFirstDefenderId != null) {
                    // R3.1: bb2016 StepEndBlocking :127-143 re-pushed the Block sequence with the
                    // first target as MULTI_BLOCK_DEFENDER_ID; StepInitBlocking waits for the
                    // second CLIENT_BLOCK.
                    sendSecondMultiBlockTarget(game, gameState, ibAp.getPlayerId());
                } else {
                    System.err.println("UNHANDLED_STEP: " + stepId + " turnMode=" + game.getTurnMode());
                    MatchRunner.inject(gameState, new ClientCommandEndTurn(game.getTurnMode(), null));
                }
                break;
            }

            case PUSHBACK:
                sendPushback(game, gameState);
                break;

            case SELECT_BLITZ_TARGET:
                sendBlitzTargetSelection(game, gameState);
                break;

            case SELECT_GAZE_TARGET:
                sendGazeTargetSelection(game, gameState);
                break;

            case END_TURN:
                // Send deselect for StepEndTurn — matches the original default handler
                // behavior that T1/T2 seeds 1-10 were verified against. Do NOT send EndTurn
                // here (EndTurn causes goblin SW ejection to loop), and do NOT omit the
                // injection (omitting causes T1b halftime divergence).
                MatchRunner.inject(gameState, new ClientCommandActingPlayer(null, null, false));
                break;

            case INIT_THROW_TEAM_MATE: {
                // The thrown player was picked up (phase 2 sent it at INIT_SELECTING) and the step is
                // now waiting for the throw target — send the deterministic target square.
                ActingPlayer ttmAp = game.getActingPlayer();
                String ttmPid = (ttmAp != null) ? ttmAp.getPlayerId() : null;
                if (ttmPid == null) {
                    MatchRunner.inject(gameState, new ClientCommandActingPlayer(null, null, false));
                } else {
                    sendThrowTeamMateTarget(game, gameState, ttmPid);
                }
                break;
            }

            case TRICKSTER:
                // BACKLOG section K item 6: an ACCEPTED Trickster switches the turn mode to
                // TRICKSTER, flips homePlaying to the defender's team, publishes the eligible
                // squares as MoveSquares and waits for CLIENT_FIELD_COORDINATE. Coordinate-sort
                // them and spend ONE actionRng draw -- identical to random_agent.rs's
                // TricksterMove arm.
                if (game.getTurnMode() == TurnMode.TRICKSTER) {
                    sendTricksterTarget(game, gameState);
                } else {
                    System.err.println("UNHANDLED_STEP: " + stepId + " turnMode=" + game.getTurnMode());
                    MatchRunner.inject(gameState, new ClientCommandEndTurn(game.getTurnMode(), null));
                }
                break;

            case PLACE_BALL:
                // BACKLOG §M: an ACCEPTED Safe Pair of Hands (StepPlaceBall Phase.SELECT) switches
                // to TurnMode SAFE_PAIR_OF_HANDS, publishes the free squares next to the ball as
                // MoveSquares (homePlaying already flipped to the carrier) and waits for
                // CLIENT_FIELD_COORDINATE. Same contract as TRICKSTER: coordinate-sorted, ONE
                // actionRng draw -- random_agent.rs's PlaceBallSquare arm.
                if (game.getTurnMode() == TurnMode.SAFE_PAIR_OF_HANDS) {
                    sendTricksterTarget(game, gameState);
                } else {
                    System.err.println("UNHANDLED_STEP: " + stepId + " turnMode=" + game.getTurnMode());
                    MatchRunner.inject(gameState, new ClientCommandEndTurn(game.getTurnMode(), null));
                }
                break;

            case PLAY_CARD:
                // R3.5d Illegal Substitution (TurnMode ILLEGAL_SUBSTITUTION): set up one reserve in
                // the coach's end zone (illegalSubstitutionSetup), then end the turn; random_agent.rs
                // IllegalSubstitution arm, same rule, zero draws. CLIENT_SETUP_PLAYER is SKIP_STEP in
                // StepPlayCard, so the harness remembers that it placed.
                if (game.getTurnMode() == TurnMode.ILLEGAL_SUBSTITUTION && !illegalSubstitutionPlaced) {
                    Object[] sub = illegalSubstitutionSetup(game);
                    if (sub != null) {
                        illegalSubstitutionPlaced = true;
                        MatchRunner.inject(gameState, new com.fumbbl.ffb.net.commands.ClientCommandSetupPlayer(
                            (String) sub[0], (FieldCoordinate) sub[1]));
                        break;
                    }
                }
                illegalSubstitutionPlaced = false;
                MatchRunner.inject(gameState, new ClientCommandEndTurn(game.getTurnMode(), null));
                break;

            default:
                System.err.println("UNHANDLED_STEP: " + stepId + " turnMode=" + game.getTurnMode());
                MatchRunner.inject(gameState, new ClientCommandEndTurn(game.getTurnMode(), null));
                break;
        }
    }

    /** R3.5d: true once this Illegal Substitution turn has set up its player. */
    private boolean illegalSubstitutionPlaced;

    /** R3.6b: true once the FFB_CONCEDE concession has been sent. */
    private boolean concedeSent;

    /** R3.6b: FFB_CONCEDE=<half>:<turn>:<home|away> names this half, turn and playing team. */
    private static boolean concedeNow(int half, int turn, boolean homePlaying) {
        String spec = com.fumbbl.ffb.ai.parity.ParityEnv.get("FFB_CONCEDE");
        if (spec == null) {
            return false;
        }
        String[] p = spec.split(":");
        if (p.length < 3) {
            return false;
        }
        try {
            return Integer.parseInt(p[0].trim()) == half && Integer.parseInt(p[1].trim()) == turn
                && ("home".equals(p[2].trim()) == homePlaying) && ("home".equals(p[2].trim()) || "away".equals(p[2].trim()));
        } catch (NumberFormatException e) {
            return false;
        }
    }

    /**
     * R3.5d: the Illegal Substitution set-up -- the first acting-team player in roster order who is
     * a RESERVE, to the first free square of the coach's own end zone (home x 0, away x 25) in y
     * order; the coach's view (mirrored for away). random_agent.rs illegal_substitution_setup.
     */
    private Object[] illegalSubstitutionSetup(Game game) {
        FieldModel fm = game.getFieldModel();
        boolean home = game.isHomePlaying();
        Team team = home ? game.getTeamHome() : game.getTeamAway();
        Player<?> reserve = null;
        for (Player<?> p : team.getPlayers()) {
            PlayerState ps = fm.getPlayerState(p);
            if (ps != null && ps.getBase() == PlayerState.RESERVE) {
                reserve = p;
                break;
            }
        }
        if (reserve == null) {
            return null;
        }
        int x = home ? 0 : 25;
        for (int y = 0; y < 15; y++) {
            FieldCoordinate c = new FieldCoordinate(x, y);
            if (fm.getPlayer(c) == null) {
                return new Object[] { reserve.getId(), home ? c : c.transform() };
            }
        }
        return null;
    }

    /**
     * §Q2.5b Swarming placement, 1:1 with random_agent.rs `swarming_placement_action`, no draws:
     * while fewer than {@code amount} of the swarming team's players stand ACTIVE on the pitch
     * (StepSwarming deactivated the eleven already there), place the lowest-numbered LINEMAN still
     * in RESERVE on the first free square of the team's own half off the LoS and outside the wide
     * zones (x 1..11 home / 24..14 away, y 4..10), deepest column first, then by row.
     */
    private void placeSwarmers(Game game, GameState gameState, int amount) {
        boolean home = game.isHomePlaying();
        com.fumbbl.ffb.model.Team team = home ? game.getTeamHome() : game.getTeamAway();
        com.fumbbl.ffb.model.FieldModel fm = game.getFieldModel();
        for (int guard = 0; guard < 32; guard++) {
            int placed = 0;
            for (Player<?> p : team.getPlayers()) {
                FieldCoordinate c = fm.getPlayerCoordinate(p);
                PlayerState s = fm.getPlayerState(p);
                if (c != null && com.fumbbl.ffb.FieldCoordinateBounds.FIELD.isInBounds(c) && s != null && s.isActive()) {
                    placed++;
                }
            }
            if (placed >= amount) {
                return;
            }
            // The swarmers: bb2025 the LINEMAN keyword (StepSwarming), bb2016/bb2020 the Swarming
            // skill (SwarmingBehaviour).
            boolean bb2025 = isBb2025(game);
            Player<?> next = null;
            for (Player<?> p : team.getPlayers()) {
                PlayerState s = fm.getPlayerState(p);
                boolean swarmer = bb2025
                    ? p.getPosition().getKeywords().contains(com.fumbbl.ffb.model.Keyword.LINEMAN)
                    : p.getSkillsIncludingTemporaryOnes().stream()
                        .anyMatch(sk -> "Swarming".equals(sk.getName()));
                if (s != null && s.getBase() == PlayerState.RESERVE && swarmer
                    && (next == null || p.getNr() < next.getNr())) {
                    next = p;
                }
            }
            if (next == null) {
                return;
            }
            FieldCoordinate square = null;
            for (int i = 0; i < 11 && square == null; i++) {
                int x = home ? 1 + i : 24 - i;
                for (int y = 4; y <= 10; y++) {
                    FieldCoordinate c = new FieldCoordinate(x, y);
                    if (fm.getPlayer(c) == null) {
                        square = c;
                        break;
                    }
                }
            }
            if (square == null) {
                return;
            }
            // setupPlayer takes the coach's view: the away coach's square mirrored.
            UtilServerSetup.setupPlayer(gameState, next.getId(), home ? square : square.transform());
        }
    }

    /** Trickster square: sorted MoveSquares, one actionRng draw, sent as the (flipped) current team. */
    private void sendTricksterTarget(Game game, GameState gameState) {
        FieldModel fm = game.getFieldModel();
        List<FieldCoordinate> squares = new ArrayList<>();
        for (com.fumbbl.ffb.MoveSquare ms : fm.getMoveSquares()) {
            squares.add(ms.getCoordinate());
        }
        squares.sort(Comparator.comparingInt(FieldCoordinate::getX).thenComparingInt(FieldCoordinate::getY));
        if (squares.isEmpty()) {
            MatchRunner.inject(gameState, new ClientCommandEndTurn(game.getTurnMode(), null));
            return;
        }
        int idx = (int) Long.remainderUnsigned(actionRng.nextLong(), squares.size());
        FieldCoordinate target = squares.get(idx);
        if (DEBUG) System.err.println("JAVA_TRICKSTER_SQ N=" + squares.size() + " idx=" + idx + " target=" + target);
        boolean home = game.isHomePlaying();
        MatchRunner.inject(gameState, new com.fumbbl.ffb.net.commands.ClientCommandFieldCoordinate(
            home ? target : target.transform()));
    }

    // ── Dialog handling ───────────────────────────────────────────────────────

    private void handleDialog(IDialogParameter dialog, Game game, GameState gameState) {
        dumpGameState("dlg:" + dialog.getId().getName(), gameState);
        // The heuristic agent gets first refusal on every dialog. It answers only the classes in
        // its mask and returns false otherwise, so an unported class keeps the random contract --
        // which is what makes the ladder gateable one class at a time.
        if (heuristic != null && heuristic.tryDialog(dialog, game, gameState)) {
            return;
        }
        if (com.fumbbl.ffb.ai.parity.ParityEnv.get("FFB_DLG_TRACE") != null) System.err.println("JAVA_DLG " + dialog.getId()
            + " mode=" + game.getTurnMode());
        switch (dialog.getId()) {

            // ── Informational / clear-only dialogs ──────────────────────────
            // INFORMATION_OKAY (e.g. Look Into My Eyes failure notice) is purely
            // informational — the step has already NEXT_STEPped. Rust's agent
            // acknowledges it without an RNG draw; clearing mirrors that exactly.
            case INFORMATION_OKAY:
                // §Q3.2: StepWeatherMage's no-choice notice is the one INFORMATION_OKAY whose step
                // still WAITS -- for CLIENT_CONFIRM. Rust's agent acknowledges, which advances it.
                if (gameState.getCurrentStep() != null
                        && gameState.getCurrentStep().getId() == StepId.WEATHER_MAGE) {
                    game.setDialogParameter(null);
                    MatchRunner.inject(gameState, new com.fumbbl.ffb.net.commands.ClientCommandConfirm());
                    break;
                }
                game.setDialogParameter(null);
                break;
            case KICKOFF_RETURN:
            case SETUP_ERROR:
            case SWARMING_ERROR:
            case INVALID_SOLID_DEFENCE:
                game.setDialogParameter(null);
                break;

            // §Q2.5: SWARMING (DialogSwarmingPlayersParameter) used to fall to the default arm,
            // whose RandomStrategy answer is a CONFIRM that StepSwarming ignores, so the dialog
            // re-fired 500 times until DIALOG_LOOP_CLEARED. Clearing it at once reaches the same
            // state: the next iteration sees SWARMING with no dialog and the UNHANDLED_STEP default
            // ends the turn with zero swarmers placed, exactly what Rust's step_swarming does.
            case SWARMING:
                // §Q2.5b: StepSwarming (bb2025) / SwarmingBehaviour (bb2016, bb2020) waits for
                // CLIENT_SETUP_PLAYER(s) + CLIENT_END_TURN. Place swarmers by random_agent.rs's
                // `swarming_placement_action` rule (no draws); the UNHANDLED_STEP default then ends
                // the turn. The dialog's amount is the allowance (bb2020: min(on pitch, roll)).
                placeSwarmers(game, gameState,
                    ((com.fumbbl.ffb.dialog.DialogSwarmingPlayersParameter) dialog).getAmount());
                game.setDialogParameter(null);
                break;

            // §Q3.1: the penalty shootout after a drawn OVERTIME waits for CLIENT_CONFIRM from BOTH
            // coaches (StepPenaltyShootout: homeConfirmed && awayConfirmed). The default arm confirmed
            // for one side only, so the dialog looped and the game stuck. Rust's step needs no answer.
            case PENALTY_SHOOTOUT:
                MatchRunner.injectForTeam(gameState, new com.fumbbl.ffb.net.commands.ClientCommandConfirm(), true);
                MatchRunner.injectForTeam(gameState, new com.fumbbl.ffb.net.commands.ClientCommandConfirm(), false);
                break;

            // §Q3.2: StepInitInducement's dialog. Under --coverage-bias use the type whose name sorts
            // first (random_agent.rs, same rule); otherwise RandomStrategy's decline (null type).
            case USE_INDUCEMENT: {
                com.fumbbl.ffb.dialog.DialogUseInducementParameter ui =
                    (com.fumbbl.ffb.dialog.DialogUseInducementParameter) dialog;
                com.fumbbl.ffb.inducement.InducementType pick = null;
                if (com.fumbbl.ffb.ai.parity.heuristic.HeuristicDriver.COVERAGE_BIAS > 0.0f
                        && ui.getInducementTypes() != null) {
                    for (com.fumbbl.ffb.inducement.InducementType t : ui.getInducementTypes()) {
                        if (t != null && (pick == null || t.getName().compareTo(pick.getName()) < 0)) {
                            pick = t;
                        }
                    }
                }
                // R3.5d: with no inducement picked, play the playable card whose name sorts first
                // (cards exist only under FFB_CARDS); random_agent.rs, same rule. Zero draws.
                com.fumbbl.ffb.inducement.Card cardPick = null;
                if (pick == null && ui.getCards() != null) {
                    for (com.fumbbl.ffb.inducement.Card c : ui.getCards()) {
                        if (c != null && (cardPick == null || c.getName().compareTo(cardPick.getName()) < 0)) {
                            cardPick = c;
                        }
                    }
                }
                comm.clearCaptured();
                if (cardPick != null) {
                    comm.sendUseInducement(cardPick);
                } else {
                    comm.sendUseInducement(pick);
                }
                injectCaptured(dialog, game, gameState);
                break;
            }

            // §Q3.2 StepWizard. Under --coverage-bias: a Fireball on the opposing player on the pitch
            // with the smallest (x, y) in server coordinates, sent in the coach's frame (StepWizard
            // transforms an away coach's target). Otherwise cancel (null spell -> fEndInducement);
            // RandomStrategy's sendConfirm was unhandled and looped. random_agent.rs, same rule.
            case WIZARD_SPELL: {
                com.fumbbl.ffb.dialog.DialogWizardSpellParameter ws =
                    (com.fumbbl.ffb.dialog.DialogWizardSpellParameter) dialog;
                boolean casterHome = ws.getTeamId().equals(game.getTeamHome().getId());
                FieldCoordinate target = null;
                if (com.fumbbl.ffb.ai.parity.heuristic.HeuristicDriver.COVERAGE_BIAS > 0.0f) {
                    Team opponents = casterHome ? game.getTeamAway() : game.getTeamHome();
                    for (Player<?> p : opponents.getPlayers()) {
                        FieldCoordinate c = game.getFieldModel().getPlayerCoordinate(p);
                        if (c == null || !com.fumbbl.ffb.FieldCoordinateBounds.FIELD.isInBounds(c)) continue;
                        if (target == null || c.getX() < target.getX()
                                || (c.getX() == target.getX() && c.getY() < target.getY())) {
                            target = c;
                        }
                    }
                }
                com.fumbbl.ffb.net.commands.ClientCommandWizardSpell spell = (target == null)
                    ? new com.fumbbl.ffb.net.commands.ClientCommandWizardSpell(null, null)
                    : new com.fumbbl.ffb.net.commands.ClientCommandWizardSpell(com.fumbbl.ffb.SpecialEffect.FIREBALL,
                        casterHome ? target : target.transform());
                MatchRunner.injectForTeam(gameState, spell, casterHome);
                break;
            }

            // §Q3.2 Weather Mage: the option whose Weather constant name sorts first, with the
            // modifier the dialog lists for it (random_agent.rs, same rule). Zero draws.
            case SELECT_WEATHER: {
                com.fumbbl.ffb.dialog.DialogSelectWeatherParameter sw =
                    (com.fumbbl.ffb.dialog.DialogSelectWeatherParameter) dialog;
                String name = null;
                for (String key : sw.getOptions().keySet()) {
                    if (name == null || key.compareTo(name) < 0) {
                        name = key;
                    }
                }
                if (name == null) {
                    game.setDialogParameter(null);
                    break;
                }
                MatchRunner.inject(gameState, new com.fumbbl.ffb.net.commands.ClientCommandSelectWeather(
                    sw.getOptions().get(name), name));
                break;
            }

            // §Q2.8: under --coverage-bias the coach buys one of each COVERAGE_INDUCEMENTS entry, in
            // list order, while its cost fits the remaining gold and availability > 0 (random_agent.rs
            // mirrors it). Without the bias: RandomStrategy's empty purchase (default arm).
            // §Q2.8 bb2016 StepBuyInducements: the client sends the gold it has LEFT
            // (fGoldUsed = fInducementGold - command.getAvailableGold()), so the coverage purchase
            // reports its gold minus the cost of what it bought. random_agent.rs, same rule.
            case BUY_INDUCEMENTS:
                if (com.fumbbl.ffb.ai.parity.heuristic.HeuristicDriver.COVERAGE_BIAS > 0.0f
                        && dialog instanceof com.fumbbl.ffb.dialog.DialogBuyInducementsParameter) {
                    com.fumbbl.ffb.dialog.DialogBuyInducementsParameter bi =
                        (com.fumbbl.ffb.dialog.DialogBuyInducementsParameter) dialog;
                    Team buyer = game.getTeamById(bi.getTeamId());
                    // §Q2.8 part 7: one star and one mercenary first (coverageHires), then the
                    // inducements with the gold left. The gold sent is what the client has left
                    // after ALL of it (AbstractBuyInducementsDialog.recalculateGold).
                    CoverageHires hires = coverageHires(game, buyer, bi.getAvailableGold());
                    com.fumbbl.ffb.model.InducementSet set = coverageInducements(game, buyer, hires.left);
                    int cost = 0;
                    for (com.fumbbl.ffb.inducement.Inducement ind : set.getInducements()) {
                        cost += ind.getValue() * com.fumbbl.ffb.option.UtilGameOption.getIntOption(game,
                            ind.getType().getActualCostId(buyer));
                    }
                    addSelectedPlayerInducements(game, set, hires);
                    comm.clearCaptured();
                    comm.sendBuyInducements(bi.getTeamId(), hires.left - cost, set,
                        hires.starPlayerPositionIds, hires.mercenaryPositionIds, hires.mercenarySkills, new String[0]);
                    injectCaptured(dialog, game, gameState);
                } else {
                    comm.clearCaptured();
                    RandomStrategy.respondToDialog(dialog, game, comm);
                    injectCaptured(dialog, game, gameState);
                }
                break;

            case BUY_CARDS_AND_INDUCEMENTS:
                if (com.fumbbl.ffb.ai.parity.heuristic.HeuristicDriver.COVERAGE_BIAS > 0.0f
                        && dialog instanceof com.fumbbl.ffb.dialog.DialogBuyCardsAndInducementsParameter) {
                    com.fumbbl.ffb.dialog.DialogBuyCardsAndInducementsParameter bc =
                        (com.fumbbl.ffb.dialog.DialogBuyCardsAndInducementsParameter) dialog;
                    Team buyer = game.getTeamById(bc.getTeamId());
                    CoverageHires hires = coverageHires(game, buyer, bc.getAvailableGold());
                    coverageStaff(game, buyer, hires);
                    com.fumbbl.ffb.model.InducementSet set = coverageInducements(game, buyer, hires.left);
                    addSelectedPlayerInducements(game, set, hires);
                    comm.clearCaptured();
                    comm.sendBuyInducements(bc.getTeamId(), bc.getAvailableGold(), set,
                        hires.starPlayerPositionIds, hires.mercenaryPositionIds, hires.mercenarySkills,
                        hires.staffPositionIds);
                    injectCaptured(dialog, game, gameState);
                } else {
                    comm.clearCaptured();
                    RandomStrategy.respondToDialog(dialog, game, comm);
                    injectCaptured(dialog, game, gameState);
                }
                break;

            case BUY_PRAYERS_AND_INDUCEMENTS:
                if (com.fumbbl.ffb.ai.parity.heuristic.HeuristicDriver.COVERAGE_BIAS > 0.0f
                        && dialog instanceof com.fumbbl.ffb.dialog.DialogBuyPrayersAndInducementsParameter) {
                    com.fumbbl.ffb.dialog.DialogBuyPrayersAndInducementsParameter bp =
                        (com.fumbbl.ffb.dialog.DialogBuyPrayersAndInducementsParameter) dialog;
                    Team buyer = game.getTeamById(bp.getTeamId());
                    CoverageHires hires = coverageHires(game, buyer, bp.getAvailableGold());
                    coverageStaff(game, buyer, hires);
                    com.fumbbl.ffb.model.InducementSet set = coverageInducements(game, buyer, hires.left);
                    addSelectedPlayerInducements(game, set, hires);
                    comm.clearCaptured();
                    comm.sendBuyInducements(bp.getTeamId(), bp.getAvailableGold(), set,
                        hires.starPlayerPositionIds, hires.mercenaryPositionIds, hires.mercenarySkills,
                        hires.staffPositionIds);
                    injectCaptured(dialog, game, gameState);
                } else {
                    comm.clearCaptured();
                    RandomStrategy.respondToDialog(dialog, game, comm);
                    injectCaptured(dialog, game, gameState);
                }
                break;

            // ── Blitz target selection dialog: same handling as the step ─────
            // (the server shows a dialog while StepSelectBlitzTarget waits; falling
            // to RandomStrategy here would be non-seeded nondeterminism)
            case SELECT_BLITZ_TARGET:
                sendBlitzTargetSelection(game, gameState);
                break;

            // bb2020 gaze target dialog (StepSelectGazeTarget): same handling as the step.
            case SELECT_GAZE_TARGET:
                sendGazeTargetSelection(game, gameState);
                break;

            // ── Seeded coin / receive (original parity behavior) ────────────
            case COIN_CHOICE:
                decisionRngAdvances++;
                MatchRunner.inject(gameState, new ClientCommandCoinChoice(
                    Long.remainderUnsigned(decisionRng.nextLong(), 2L) == 0));
                break;

            case RECEIVE_CHOICE: {
                decisionRngAdvances++;
                boolean receive = Long.remainderUnsigned(decisionRng.nextLong(), 2L) == 0;
                MatchRunner.inject(gameState, new ClientCommandReceiveChoice(receive));
                break;
            }

            // -- Interception: pick a candidate, coordinate-sorted, 1 actionRng pick --
            // Mirrors Rust's AgentPrompt::Interception arm exactly. The candidate set comes from the
            // ENGINE's own UtilPassing.findInterceptors - the same call StepIntercept makes - so the
            // harness cannot drift from the engine it is testing. Sorted by COORDINATE, never by id:
            // the two engines' player ids differ.
            case INTERCEPTION: {
                sendInterceptorChoice(game, gameState);
                break;
            }

            // ── Touchback: nearest player to kick-from (13,8) ───────────────
            case TOUCHBACK: {
                boolean homeReceives = !game.isHomePlaying();
                // The heuristic agent SCORES the receiver (Rust `AgentPrompt::Touchback`,
                // T = 0.20) when the `touchback` class is on. Note it enumerates a DIFFERENT
                // eligible set than the nearest-to-kick-from rule below -- on-pitch players WITH
                // TACKLE ZONES, which is what StepTouchback builds -- so it must not share this
                // block's candidate loop.
                if (heuristic != null
                    && heuristic.handles(com.fumbbl.ffb.ai.parity.heuristic.PromptClass.TOUCHBACK)) {
                    Player<?> chosen = heuristic.touchback(game);
                    if (chosen == null) {
                        game.setDialogParameter(null);
                    } else {
                        FieldCoordinate hc = game.getFieldModel().getPlayerCoordinate(chosen);
                        MatchRunner.injectForTeam(gameState,
                            new ClientCommandTouchback(homeReceives ? hc : hc.transform()),
                            homeReceives);
                    }
                    break;
                }
                Team recvTeam = homeReceives ? game.getTeamHome() : game.getTeamAway();
                FieldCoordinate kickFrom = new FieldCoordinate(13, 8);
                FieldCoordinate bestCoord = null;
                int bestDist = Integer.MAX_VALUE;
                for (Player<?> p : recvTeam.getPlayers()) {
                    PlayerState ps = game.getFieldModel().getPlayerState(p);
                    FieldCoordinate coord = game.getFieldModel().getPlayerCoordinate(p);
                    boolean onPitch = coord != null && coord.getX() >= 0 && coord.getX() <= 25
                                                     && coord.getY() >= 0 && coord.getY() <= 14;
                    if (ps != null && ps.isStanding() && onPitch) {
                        int dx = coord.getX() - kickFrom.getX();
                        int dy = coord.getY() - kickFrom.getY();
                        int dist = dx * dx + dy * dy;
                        if (dist < bestDist) { bestDist = dist; bestCoord = coord; }
                    }
                }
                if (bestCoord != null) {
                    FieldCoordinate cmdCoord = homeReceives ? bestCoord : bestCoord.transform();
                    MatchRunner.injectForTeam(gameState, new ClientCommandTouchback(cmdCoord), homeReceives);
                } else {
                    game.setDialogParameter(null);
                }
                break;
            }

            // ── All in-game choice dialogs: deterministic, no decisionRng ──────
            // T1/T2 parity requires zero decisionRng consumption for any event that
            // fires only on some seeds (skill-use, rerolls, block dice, apothecary).
            // One mismatched call shifts every subsequent decision, causing failure on
            // ~8-16% of seeds depending on team composition.
            //
            // Rules: always decline rerolls/skills/apothecary; always pick die 0;
            // always no follow-up; always argue with first available player.
            // These choices are consistent with Rust's deterministic Confirm behavior.
            //
            // For T3 (full game play) these would become seeded-random decisions once
            // both engines handle the complete in-turn sequence identically.

            case BLOCK_ROLL: {
                // The heuristic agent SCORES the block dice (Rust `AgentPrompt::BlockChoice`,
                // T = 0.12) when the `blockchoice` class is on; otherwise die index 0, which is
                // what the byte-matched random contract picks.
                com.fumbbl.ffb.dialog.DialogBlockRollParameter br =
                    (com.fumbbl.ffb.dialog.DialogBlockRollParameter) dialog;
                if (answerBlockReRoll(br.hasTeamReRollOption(), dialog, game, gameState)) {
                    break;
                }
                // BACKLOG §M: bb2016's "Pro Re-Roll" button re-rolls the WHOLE block roll -- the
                // client answers this dialog with sendUseReRoll(BLOCK, PRO) (DialogBlockRoll
                // :149-150, DialogBlockRollHandler :83). Same zero-draw rule as the later editions'
                // skill half (answerBlockSkillReRoll); Rust raises AgentPrompt::BlockSkillReRoll
                // { pro } after the TRR half.
                if (br.hasProReRollOption() && blockSkillReRollWanted(br.getNrOfDice(), br.getBlockRoll(), game)) {
                    comm.clearCaptured();
                    comm.sendUseReRoll(com.fumbbl.ffb.ReRolledActions.BLOCK, com.fumbbl.ffb.ReRollSources.PRO);
                    injectCaptured(dialog, game, gameState);
                    break;
                }
                int brIdx = heuristicBlockChoice(game, br.getNrOfDice(), br.getBlockRoll());
                comm.clearCaptured();
                comm.sendBlockChoice(brIdx);
                injectCaptured(dialog, game, gameState);
                break;
            }

            case BLOCK_ROLL_PARTIAL_RE_ROLL: {
                // This is BB2020's block-roll dialog (bb2020 StepBlockRoll shows
                // DialogBlockRollPartialReRollParameter where bb2016 shows DialogBlockRollParameter
                // and bb2025 shows DialogBlockRollPropertiesParameter). All three map to the SAME
                // Rust prompt -- the shared step's `AgentPrompt::BlockChoice` -- so all three take
                // the die index from the heuristic agent, or 0 when the class is off.
                com.fumbbl.ffb.dialog.DialogBlockRollPartialReRollParameter bpr =
                    (com.fumbbl.ffb.dialog.DialogBlockRollPartialReRollParameter) dialog;
                if (answerBlockReRoll(bpr.hasTeamReRollOption(), dialog, game, gameState)) {
                    break;
                }
                {
                    // BACKLOG §M: the dialog's explicit-die skills (bb2020 StepBlockRoll lists
                    // singleBlockDieRrSkill / anyBlockDiceRrSkill); the client takes the source
                    // from the skill (Rust `explicit_die_options`).
                    String bprSingle = null;
                    boolean bprMulti = false;
                    if (bpr.getReRollExplicitDieSkills() != null) {
                        for (com.fumbbl.ffb.model.skill.Skill s : bpr.getReRollExplicitDieSkills()) {
                            if (s.hasSkillProperty(com.fumbbl.ffb.model.property.NamedProperties.canRerollSingleBlockDieDuringBlitz)) {
                                com.fumbbl.ffb.ReRollSource rs = s.getRerollSource(com.fumbbl.ffb.ReRolledActions.SINGLE_BLOCK_DIE);
                                if (rs != null) bprSingle = rs.getName(game);
                            }
                            if (s.hasSkillProperty(com.fumbbl.ffb.model.property.NamedProperties.canReRollAnyNumberOfBlockDice)) {
                                bprMulti = true;
                            }
                        }
                    }
                    if (answerBlockSkillReRoll(bpr.getNrOfDice(), bpr.getBlockRoll(),
                            bpr.hasBrawlerOption(), bpr.hasProReRollOption(), bprSingle, bprMulti,
                            dialog, game, gameState)) {
                        break;
                    }
                }
                int bprIdx = heuristicBlockChoice(game, bpr.getNrOfDice(), bpr.getBlockRoll());
                comm.clearCaptured();
                comm.sendBlockChoice(bprIdx);
                injectCaptured(dialog, game, gameState);
                break;
            }

            case BLOCK_ROLL_PROPERTIES: {
                // BB2025 block roll. The ONE dialog carries the dice and the re-roll options, so
                // it is answered in two steps: `answerBlockReRoll` first (the TRR question), then
                // the die choice. There is no decline COMMAND -- answering with a null-source
                // re-roll drives doRoll=false -> showBlockRollDialog(true) -> the same dialog
                // forever -- so a decline is expressed as the die choice, which is exactly what
                // this arm did unconditionally until BACKLOG §H.14. Rust raises
                // `AgentPrompt::ReRollOffer{action:"BLOCK"}` then `AgentPrompt::BlockChoice`, in
                // the same order and with the same two sampler draws.
                com.fumbbl.ffb.dialog.DialogBlockRollPropertiesParameter brp =
                    (com.fumbbl.ffb.dialog.DialogBlockRollPropertiesParameter) dialog;
                if (answerBlockReRoll(brp.hasProperty(com.fumbbl.ffb.ReRollProperty.TRR),
                        dialog, game, gameState)) {
                    break;
                }
                {
                    // The skill half: the dialog's rrActionToSource map, keyed by ReRolledAction
                    // name. Brawler = SINGLE_BOTH_DOWN; Pro = SINGLE_DIE_PER_ACTIVATION -> "Pro".
                    java.util.Map<String, String> a2s = brp.getRrActionToSource();
                    boolean brpBrawler = a2s != null
                        && a2s.containsKey(com.fumbbl.ffb.ReRolledActions.SINGLE_BOTH_DOWN.getName());
                    boolean brpPro = a2s != null && com.fumbbl.ffb.ReRollSources.PRO.getName(game).equals(
                        a2s.get(com.fumbbl.ffb.ReRolledActions.SINGLE_DIE_PER_ACTIVATION.getName()));
                    // BACKLOG §M: SINGLE_BLOCK_DIE -> its source name; MULTI_BLOCK_DICE listed.
                    String brpSingle = a2s == null ? null
                        : a2s.get(com.fumbbl.ffb.ReRolledActions.SINGLE_BLOCK_DIE.getName());
                    boolean brpMulti = a2s != null
                        && a2s.containsKey(com.fumbbl.ffb.ReRolledActions.MULTI_BLOCK_DICE.getName());
                    if (answerBlockSkillReRoll(brp.getNrOfDice(), brp.getBlockRoll(), brpBrawler, brpPro,
                            brpSingle, brpMulti, dialog, game, gameState)) {
                        break;
                    }
                }
                int brpIdx = heuristicBlockChoice(game, brp.getNrOfDice(), brp.getBlockRoll());
                comm.clearCaptured();
                comm.sendBlockChoice(brpIdx);
                injectCaptured(dialog, game, gameState);
                break;
            }

            case FOLLOWUP_CHOICE: {
                // The heuristic agent SCORES the follow-up (Rust `AgentPrompt::FollowUp`,
                // T = 0.30) when the `followup` class is on; otherwise always decline, which is
                // what the byte-matched random contract does.
                boolean follow = false;
                if (heuristic != null
                    && heuristic.handles(com.fumbbl.ffb.ai.parity.heuristic.PromptClass.FOLLOW_UP)) {
                    String fuAttacker = (game.getActingPlayer() != null)
                        ? game.getActingPlayer().getPlayerId() : null;
                    follow = heuristic.followUp(game, fuAttacker, defenderPositionAtBlock);
                }
                comm.clearCaptured();
                comm.sendFollowupChoice(follow);
                injectCaptured(dialog, game, gameState);
                break;
            }

            case BLOODLUST_ACTION: {
                // Vampire failed Blood Lust. Deterministic parity: keep the declared action
                // (change=false), matching the Rust agent. FFB's RandomStrategy would answer this
                // with an UNSEEDED Random (RANDOM.nextBoolean()) — not reproducible — so drive it
                // explicitly here instead of falling through to the default dialog handler.
                String bltTeamId = getDialogTeamId(dialog);
                com.fumbbl.ffb.net.commands.ClientCommandBloodlustAction bltCmd =
                    // R3.2b: under --coverage-bias CHANGE to the alternate action (feed); the Rust
                    // agent mirrors it. Zero draws either way.
                    new com.fumbbl.ffb.net.commands.ClientCommandBloodlustAction(
                        com.fumbbl.ffb.ai.parity.heuristic.HeuristicDriver.COVERAGE_BIAS > 0.0f);
                if (bltTeamId != null) {
                    MatchRunner.injectForTeam(gameState, bltCmd, bltTeamId.equals(game.getTeamHome().getId()));
                } else {
                    MatchRunner.inject(gameState, bltCmd);
                }
                // Neither edition's BloodLustBehaviour hides this dialog once answered. A CHANGED
                // bb2020 blitz reaches INIT_MOVING with it still set, and the runner re-answered it
                // until DIALOG_LOOP_CLEARED (R3.2b, vampire bb2020 seeds 1000797-1000803; states
                // identical). A client closes its own dialog after answering; do the same.
                if (game.getDialogParameter() == dialog) {
                    game.setDialogParameter(null);
                }
                break;
            }

            case WINNINGS_RE_ROLL: {
                // bb2016 StepWinnings shows DialogWinningsReRollParameter to the WINNING team after
                // the winnings roll. Unhandled, the dialog re-fired until the sameDialog abort and
                // the step re-rolled winnings ~500 times (BACKLOG §J: Java 859 / Rust 360 reports).
                // DECLINE: CLIENT_USE_RE_ROLL(WINNINGS, null) -> reRolledAction WINNINGS with no
                // source -> no re-roll, dialog stays null -> concedeWinnings + NEXT_STEP. Inject
                // as the dialog's team (StepWinnings is answered by the winner).
                comm.clearCaptured();
                comm.sendUseReRoll(com.fumbbl.ffb.ReRolledActions.WINNINGS, null);
                injectCaptured(dialog, game, gameState);
                if (game.getDialogParameter() == dialog) {
                    game.setDialogParameter(null);
                }
                break;
            }

            case PETTY_CASH: {
                // bb2016 StepPettyCash blocks on a ClientCommandPettyCash whenever a team's
                // treasury is >= 50k and FORCE_TREASURY_TO_PETTY_CASH is off (goblin 80k,
                // halfling 180k). Transfer 0 — deterministic, no RNG, and matches
                // RandomStrategy.respondToDialog(PETTY_CASH). The step raises the dialog once
                // per team, so it MUST be injected for the team named in the dialog parameter,
                // otherwise UtilServerSteps.checkCommandIsFromHomePlayer keeps crediting the
                // home team and the other team's dialog re-fires forever.
                String pcTeamId = getDialogTeamId(dialog);
                com.fumbbl.ffb.net.commands.ClientCommandPettyCash pcCmd =
                    new com.fumbbl.ffb.net.commands.ClientCommandPettyCash(0);
                if (pcTeamId != null) {
                    MatchRunner.injectForTeam(gameState, pcCmd, pcTeamId.equals(game.getTeamHome().getId()));
                } else {
                    MatchRunner.inject(gameState, pcCmd);
                }
                break;
            }

            case OPPONENT_BLOCK_SELECTION:
            case OPPONENT_BLOCK_SELECTION_PROPERTIES: {
                // Multi-block DEFENDER die selection (DialogOpponentBlockSelectionParameter /
                // its bb2025 PROPERTIES twin, shown by StepBlockRollMultiple when a roll is not
                // ownChoice): pick DIE INDEX 0 for the first still-unselected target, no pro,
                // no reroll - mirroring Rust's headless auto-select-0. Unhandled, it fell to
                // the NON-SEEDED RandomStrategy which has no case either, so the dialog
                // re-fired until the sameDialog abort truncated the game (dark_elf bb2020 @1e6
                // seed 24: Java 48 records vs Rust 127). BlockRollProperties shares no
                // supertype with BlockRoll, so each dialog class is walked in its own branch.
                String obsTargetId = null;
                String obsTeamId = null;
                int obsDie = 0;
                if (dialog instanceof com.fumbbl.ffb.dialog.DialogOpponentBlockSelectionParameter) {
                    com.fumbbl.ffb.dialog.DialogOpponentBlockSelectionParameter ob =
                        (com.fumbbl.ffb.dialog.DialogOpponentBlockSelectionParameter) dialog;
                    obsTeamId = ob.getTeamId();
                    for (com.fumbbl.ffb.model.BlockRoll roll : ob.getBlockRolls()) {
                        if (roll.needsSelection()) { obsTargetId = roll.getTargetId(); break; }
                    }
                } else if (dialog instanceof com.fumbbl.ffb.dialog.DialogOpponentBlockSelectionPropertiesParameter) {
                    com.fumbbl.ffb.dialog.DialogOpponentBlockSelectionPropertiesParameter ob =
                        (com.fumbbl.ffb.dialog.DialogOpponentBlockSelectionPropertiesParameter) dialog;
                    obsTeamId = ob.getTeamId();
                    for (com.fumbbl.ffb.model.BlockRollProperties roll : ob.getBlockRolls()) {
                        if (roll.needsSelection()) {
                            obsTargetId = roll.getTargetId();
                            obsDie = lastDieUnderCoverageBias(roll.getBlockRoll());
                            break;
                        }
                    }
                }
                if (obsTargetId != null) {
                    com.fumbbl.ffb.net.commands.ClientCommandBlockOrReRollChoiceForTarget obsCmd =
                        new com.fumbbl.ffb.net.commands.ClientCommandBlockOrReRollChoiceForTarget(
                            obsTargetId, obsDie, -1, null);
                    if (obsTeamId != null) {
                        MatchRunner.injectForTeam(gameState, obsCmd,
                            obsTeamId.equals(game.getTeamHome().getId()));
                    } else {
                        MatchRunner.inject(gameState, obsCmd);
                    }
                } else {
                    game.setDialogParameter(null);
                }
                break;
            }

            // DialogReRollForTargetsParameter reports DialogId.RE_ROLL_FOR_TARGETS, not
            // RE_ROLL_BLOCK_FOR_TARGETS: without this label its decline branch below was dead and
            // the dialog fell to the non-seeded RandomStrategy default, which never advanced it --
            // every multi-block Dauntless/Foul Appearance re-roll offer ended the game at
            // DIALOG_LOOP_CLEARED (star tier: Grim Ironjaw, dwarf vs slann_fumbbl bb2025 seed 1).
            case RE_ROLL_FOR_TARGETS:
            case RE_ROLL_BLOCK_FOR_TARGETS_PROPERTIES:
            case RE_ROLL_BLOCK_FOR_TARGETS: {
                // Multi-block die selection (DialogReRollBlockForTargetsParameter, shown by
                // StepBlockRollMultiple): pick DIE INDEX 0 for the first still-unselected
                // target, no pro (-1), no reroll — mirrors Rust's headless auto-select-0.
                // The Dauntless/FoulAppearance variant (DialogReRollForTargetsParameter)
                // declines with a null-source UseReRollForTarget — mirrors Rust's
                // ReRollForTargets arm.
                if (dialog instanceof com.fumbbl.ffb.dialog.DialogReRollBlockForTargetsParameter) {
                    com.fumbbl.ffb.dialog.DialogReRollBlockForTargetsParameter bt =
                        (com.fumbbl.ffb.dialog.DialogReRollBlockForTargetsParameter) dialog;
                    com.fumbbl.ffb.model.BlockRoll pick = null;
                    for (com.fumbbl.ffb.model.BlockRoll roll : bt.getBlockRolls()) {
                        if (roll.needsSelection()) { pick = roll; break; }
                    }
                    if (pick != null) {
                        MatchRunner.inject(gameState,
                            new com.fumbbl.ffb.net.commands.ClientCommandBlockOrReRollChoiceForTarget(
                                pick.getTargetId(), 0, -1, null));
                    } else {
                        game.setDialogParameter(null);
                    }
                } else if (dialog instanceof com.fumbbl.ffb.dialog.DialogReRollBlockForTargetsPropertiesParameter) {
                    // bb2025 StepBlockRollMultiple's attacker dialog (BlockRollProperties, no
                    // shared supertype with BlockRoll): the same die-0 pick for the first
                    // unselected target, no pro, no re-roll — Rust's headless auto-select-0.
                    // Unlabelled, it fell to RandomStrategy and the game ended at
                    // DIALOG_LOOP_CLEARED (Grim Ironjaw, dwarf vs slann_fumbbl bb2025 seed 1).
                    com.fumbbl.ffb.dialog.DialogReRollBlockForTargetsPropertiesParameter bp =
                        (com.fumbbl.ffb.dialog.DialogReRollBlockForTargetsPropertiesParameter) dialog;
                    String pickTarget = null;
                    int pickDie = 0;
                    for (com.fumbbl.ffb.model.BlockRollProperties roll : bp.getBlockRolls()) {
                        if (roll.needsSelection()) {
                            pickTarget = roll.getTargetId();
                            pickDie = lastDieUnderCoverageBias(roll.getBlockRoll());
                            break;
                        }
                    }
                    if (pickTarget != null) {
                        MatchRunner.inject(gameState,
                            new com.fumbbl.ffb.net.commands.ClientCommandBlockOrReRollChoiceForTarget(
                                pickTarget, pickDie, -1, null));
                    } else {
                        game.setDialogParameter(null);
                    }
                } else if (dialog instanceof com.fumbbl.ffb.dialog.DialogReRollForTargetsParameter) {
                    com.fumbbl.ffb.dialog.DialogReRollForTargetsParameter rt =
                        (com.fumbbl.ffb.dialog.DialogReRollForTargetsParameter) dialog;
                    MatchRunner.inject(gameState,
                        new com.fumbbl.ffb.net.commands.ClientCommandUseReRollForTarget(
                            rt.getReRolledAction(), null, null));
                } else {
                    game.setDialogParameter(null);
                }
                break;
            }
            case RE_ROLL:
            case RE_ROLL_PROPERTIES: {
                // Always decline — deterministic. No game RNG consumed for the declined roll.
                comm.clearCaptured();
                if (dialog instanceof com.fumbbl.ffb.dialog.DialogReRollParameter) {
                    com.fumbbl.ffb.dialog.DialogReRollParameter rr =
                        (com.fumbbl.ffb.dialog.DialogReRollParameter) dialog;
                    if (com.fumbbl.ffb.ai.parity.ParityEnv.get("FFB_DRAWS") != null) {
                        System.err.println("JRR action=" + rr.getReRolledAction() + " pid=" + rr.getPlayerId()
                            + " trr=" + rr.isTeamReRollOption());
                    }
                    if (usesSingleDieSkillReRoll(rr.getReRollSkill(), rr.getReRolledAction(), gameState)) {
                        comm.sendUseSkill(rr.getReRollSkill(), true, rr.getPlayerId(), rr.getReRolledAction());
                    } else if (com.fumbbl.ffb.ai.parity.heuristic.HeuristicDriver.COVERAGE_BIAS > 0.0f
                            && rr.isProReRollOption()) {
                        // R3.2g: under --coverage-bias a listed Pro option is taken, zero draws
                        // (agent/mod.rs bias_re_roll_source mirrors it).
                        comm.sendUseReRoll(rr.getReRolledAction(), com.fumbbl.ffb.ReRollSources.PRO);
                    } else if (com.fumbbl.ffb.ai.parity.heuristic.HeuristicDriver.COVERAGE_BIAS > 0.0f
                            && rr.getSingleUseReRollSource() != null) {
                        // R3.2g: ... else the listed single-use source (Lord of Chaos).
                        comm.sendUseReRoll(rr.getReRolledAction(), rr.getSingleUseReRollSource());
                    } else {
                        comm.sendUseReRoll(rr.getReRolledAction(),
                            reRollSourceFor(game, rr.getReRolledAction(), rr.isTeamReRollOption()));
                    }
                } else if (dialog instanceof com.fumbbl.ffb.dialog.DialogReRollPropertiesParameter) {
                    com.fumbbl.ffb.dialog.DialogReRollPropertiesParameter rp =
                        (com.fumbbl.ffb.dialog.DialogReRollPropertiesParameter) dialog;
                    boolean biasRr = com.fumbbl.ffb.ai.parity.heuristic.HeuristicDriver.COVERAGE_BIAS > 0.0f
                        && isBb2025(game);
                    if (usesSingleDieSkillReRoll(rp.getReRollSkill(), rp.getReRolledAction(), gameState)) {
                        comm.sendUseSkill(rp.getReRollSkill(), true, rp.getPlayerId(), rp.getReRolledAction());
                    } else if (biasRr && rp.hasProperty(com.fumbbl.ffb.ReRollProperty.PRO)) {
                        // R3.2g: under --coverage-bias a listed Pro / Team Mascot source is taken,
                        // zero draws (agent/mod.rs bias_re_roll_source mirrors it).
                        comm.sendUseReRoll(rp.getReRolledAction(), com.fumbbl.ffb.ReRollSources.PRO);
                    } else if (biasRr && rp.hasProperty(com.fumbbl.ffb.ReRollProperty.MASCOT)) {
                        comm.sendUseReRoll(rp.getReRolledAction(), com.fumbbl.ffb.ReRollSources.MASCOT);
                    } else {
                        comm.sendUseReRoll(rp.getReRolledAction(),
                            reRollSourceFor(game, rp.getReRolledAction(), true));
                    }
                } else {
                    game.setDialogParameter(null);
                    break;
                }
                injectCaptured(dialog, game, gameState);
                // Clear the answered dialog ONLY if it is still the same object: a step that
                // stays on CONTINUE after the decline (StepThenIStartedBlastin.fail() roll=2
                // -> flip + CONTINUE) never hides it, so the stale RE_ROLL_PROPERTIES re-fired
                // 500x (chaos_dwarf bb2025 seed 6 i=90). But the injection can synchronously
                // run the WHOLE turn end and show a NEW dialog (the half-boundary
                // ARGUE_THE_CALL) - clearing unconditionally wiped that and stuck END_TURN
                // for 501 iters (seed 2). Same lesson as RAIDING_PARTY, plus the same-object
                // guard.
                if (game.getDialogParameter() == dialog) {
                    game.setDialogParameter(null);
                }
                break;
            }

            case PILING_ON: {
                // BACKLOG §M phase 2: Piling On was never fielded until the skill-advancement
                // squads, so this dialog fell to the `default:` RandomStrategy arm, which DECLINES
                // -- while Rust's parity agent (random_agent `AgentPrompt::PilingOn`) has always
                // USED it, draw-free, and the heuristic defers to that. Answer it here the same
                // way: use the attacker's canPileOnOpponent skill, no decisionRng / sampler draw.
                // (skill sweep: khorne_sk / norse_sk / slann_fumbbl_sk bb2020, chaos_dwarf_sk /
                // amazon_sk / khemri_fumbbl_sk bb2016 -- Rust reported pilingOn used, Java moved on.)
                com.fumbbl.ffb.dialog.DialogPilingOnParameter pilingOn =
                    (com.fumbbl.ffb.dialog.DialogPilingOnParameter) dialog;
                com.fumbbl.ffb.model.Player<?> piler = game.getPlayerById(pilingOn.getPlayerId());
                java.util.Optional<com.fumbbl.ffb.model.skill.Skill> pileSkill = piler == null
                    ? java.util.Optional.empty()
                    : com.fumbbl.ffb.util.UtilCards.getSkillWithProperty(piler,
                        com.fumbbl.ffb.model.property.NamedProperties.canPileOnOpponent);
                if (pileSkill.isPresent()) {
                    comm.clearCaptured();
                    // R3.2i: under --coverage-bias it is DECLINED (random_agent.rs PilingOn arm).
                    comm.sendUseSkill(pileSkill.get(),
                        com.fumbbl.ffb.ai.parity.heuristic.HeuristicDriver.COVERAGE_BIAS <= 0.0f,
                        pilingOn.getPlayerId());
                    injectCaptured(dialog, game, gameState);
                }
                if (game.getDialogParameter() == dialog) {
                    game.setDialogParameter(null);
                }
                break;
            }

            case PILE_DRIVER: {
                // BACKLOG §M phase 2: no arm until Pile Driver was fielded -- the `default:`
                // RandomStrategy accepted knockedDown.get(0) while Rust's parity agent declined.
                // Both now ACCEPT on the min-(x,y) knocked-down player, ZERO draws (Rust
                // random_agent `PlayerChoice { reason: "pileDriver" }`).
                com.fumbbl.ffb.dialog.DialogPileDriverParameter pd =
                    (com.fumbbl.ffb.dialog.DialogPileDriverParameter) dialog;
                List<Player<?>> pdCands = new ArrayList<>();
                if (pd.getKnockedDownPlayers() != null) {
                    for (String pid : pd.getKnockedDownPlayers()) {
                        Player<?> cand = game.getPlayerById(pid);
                        if (cand != null) pdCands.add(cand);
                    }
                }
                sortPlayersByCoordinate(pdCands, game.getFieldModel());
                // R3.2b: under --coverage-bias DECLINE (null), zero draws: StepEndBlocking :81 sets
                // usePileDriver = false and pushes no Pile Driver foul; random_agent.rs mirrors it.
                if (com.fumbbl.ffb.ai.parity.heuristic.HeuristicDriver.COVERAGE_BIAS > 0.0f) {
                    pdCands.clear();
                }
                comm.clearCaptured();
                comm.sendPileDriver(pdCands.isEmpty() ? null : pdCands.get(0).getId());
                injectCaptured(dialog, game, gameState);
                if (game.getDialogParameter() == dialog) {
                    game.setDialogParameter(null);
                }
                break;
            }

            case SKILL_USE: {
                // Always USE the skill — matches Rust engine which auto-uses Sure Hands/Catch
                // during catch/pickup attempts without emitting a SkillUse prompt.
                // Declining caused divergence: Java skips the reroll die, Rust consumes it.
                // Using on both sides: both consume the extra die → states match.
                // EXCEPTION: Dump Off is optional and DECLINED (the blocked ball-carrier does NOT
                // throw a Quick Pass). Using it enters TurnMode.DUMP_OFF → DEFENDER_ACTION dialog →
                // INIT_PASSING, which the ParityRunner cannot drive → the stock engine NPEs in
                // StepBlockStatistics (dark_elf seed 55: java=None). The Rust agent likewise declines
                // the DumpOff SkillUse prompt, so both engines keep the ball and let the block proceed.
                if (dialog instanceof com.fumbbl.ffb.dialog.DialogSkillUseParameter) {
                    com.fumbbl.ffb.dialog.DialogSkillUseParameter su =
                        (com.fumbbl.ffb.dialog.DialogSkillUseParameter) dialog;
                    // PrimalSavagery = Animal Savagery's optional "lash out at an adjacent OPPONENT"
                    // offer. Decline it (like DumpOff) so both engines fall through to the mandatory
                    // lash-out-at-a-team-mate PlayerChoice, keeping the block target identical.
                    // SafePairOfHands: optional "place the ball in an adjacent square instead of it
                    // scattering" when the carrier is knocked down. Using it enters TurnMode.
                    // SAFE_PAIR_OF_HANDS → a PLACE_BALL coach dialog the ParityRunner cannot drive
                    // (renegades seed 81: STUCK_STEP PLACE_BALL → java=None). Rust's StepPlaceBall
                    // auto-declines it (dialog not ported), so decline here too → the ball scatters
                    // in both engines and no PLACE_BALL dialog is entered.
                    // Swoop: optional TTM deflection. Using it enters a CLIENT_SWOOP target dialog
                    // the ParityRunner cannot drive → the SWOOP step gets STUCK and the game
                    // force-ends (goblin seed 3 i=194: a thrown Doom Diver). Decline (like
                    // SafePairOfHands) so the thrown player lands normally in both engines.
                    String skillName = (su.getSkill() == null) ? null : su.getSkill().getClass().getSimpleName();
                    boolean useSkill = (skillName == null)
                        || (!"DumpOff".equals(skillName) && !"PrimalSavagery".equals(skillName)
                            && !"SafePairOfHands".equals(skillName) && !"Swoop".equals(skillName));
                    // The heuristic SCORES this prompt where the random contract answers it with
                    // the fixed rule above. It must reach the agent, not just the engine: Rust
                    // spends two sampler draws here, so answering it for free desynchronises the
                    // two random streams for the rest of the game -- invisible on a lineman roster
                    // that is never offered a skill, and the first thing an amazon hits.
                    if (skillName != null && heuristic != null
                        && heuristic.handles(com.fumbbl.ffb.ai.parity.heuristic.PromptClass.SKILL_USE)) {
                        useSkill = heuristic.useSkill(skillName, game, su.getPlayerId());
                    }
                    comm.clearCaptured();
                    comm.sendUseSkill(su.getSkill(), useSkill, su.getPlayerId());
                    injectCaptured(dialog, game, gameState);
                    // A step that consumes the answer without hiding the dialog (StepInitBomb's
                    // Kaboom! offer) leaves the SAME object set, and the loop re-answered it ~500
                    // times -- one heuristic.useSkill draw pair each -- until DIALOG_LOOP_CLEARED
                    // (star tier: Bomber Dribblesnot, underworld vs goblin bb2020). Rust answers the
                    // prompt once. Clear only that object: a step that re-shows the dialog sets a
                    // NEW one (the RE_ROLL_PROPERTIES precedent).
                    if (game.getDialogParameter() == dialog) {
                        game.setDialogParameter(null);
                    }
                } else {
                    game.setDialogParameter(null);
                }
                break;
            }

            case SELECT_SKILL: {
                // DialogSelectSkillParameter — shared by the Intensive Training prayer and
                // Wisdom of the White Dwarf. WITHOUT this arm the dialog fell through to the
                // default, i.e. the NON-SEEDED RandomStrategy: silent nondeterminism for parity.
                // Both Java call sites hand over a FLAT list already sorted by skill name
                // (Comparator.comparing(Skill::getName)), so answer the lowest name with ZERO rng
                // — the same contract both Rust agents use (min-by-name over the prompt's ids).
                if (dialog instanceof com.fumbbl.ffb.dialog.DialogSelectSkillParameter) {
                    com.fumbbl.ffb.dialog.DialogSelectSkillParameter ssp =
                        (com.fumbbl.ffb.dialog.DialogSelectSkillParameter) dialog;
                    com.fumbbl.ffb.model.skill.Skill best = null;
                    if (ssp.getSkills() != null) {
                        for (com.fumbbl.ffb.model.skill.Skill s : ssp.getSkills()) {
                            if (s == null) continue;
                            if (best == null || s.getName().compareTo(best.getName()) < 0) {
                                best = s;
                            }
                        }
                    }
                    if (best == null) {
                        game.setDialogParameter(null);
                        break;
                    }
                    if (DEBUG) System.err.println("JAVA_SELECT_SKILL pick=" + best.getName());
                    comm.clearCaptured();
                    comm.sendSkillSelection(ssp.getPlayerId(), best);
                    injectCaptured(dialog, game, gameState);
                } else {
                    game.setDialogParameter(null);
                }
                break;
            }

            case APOTHECARY_CHOICE: {
                // Always keep old injury state — deterministic, no RNG.
                if (dialog instanceof com.fumbbl.ffb.dialog.DialogApothecaryChoiceParameter) {
                    com.fumbbl.ffb.dialog.DialogApothecaryChoiceParameter ac =
                        (com.fumbbl.ffb.dialog.DialogApothecaryChoiceParameter) dialog;
                    comm.clearCaptured();
                    // §Q2.1: under --coverage-bias take the NEW result (random_agent.rs mirrors it).
                    boolean takeNew = com.fumbbl.ffb.ai.parity.heuristic.HeuristicDriver.COVERAGE_BIAS > 0.0f;
                    comm.sendApothecaryChoice(ac.getPlayerId(),
                        takeNew ? ac.getPlayerStateNew() : ac.getPlayerStateOld(),
                        takeNew ? ac.getSeriousInjuryNew() : ac.getSeriousInjuryOld(),
                        ac.getPlayerStateOld());
                    injectCaptured(dialog, game, gameState);
                } else {
                    game.setDialogParameter(null);
                }
                break;
            }

            case USE_APOTHECARY: {
                // Always decline — deterministic, no RNG.
                if (dialog instanceof com.fumbbl.ffb.dialog.DialogUseApothecaryParameter) {
                    com.fumbbl.ffb.dialog.DialogUseApothecaryParameter apo =
                        (com.fumbbl.ffb.dialog.DialogUseApothecaryParameter) dialog;
                    List<com.fumbbl.ffb.ApothecaryType> types = apo.getApothecaryTypes();
                    com.fumbbl.ffb.ApothecaryType apoType = (types != null && !types.isEmpty())
                        ? types.get(0) : com.fumbbl.ffb.ApothecaryType.TEAM;
                    comm.clearCaptured();
                    comm.sendUseApothecary(apo.getPlayerId(), com.fumbbl.ffb.ai.parity.heuristic.HeuristicDriver.COVERAGE_BIAS > 0.0f, apoType, apo.getSeriousInjury()); // §Q2.1: use it under --coverage-bias
                    injectCaptured(dialog, game, gameState);
                } else {
                    game.setDialogParameter(null);
                }
                break;
            }

            case ARGUE_THE_CALL: {
                // Always argue with first eligible player (original behavior).
                // Declining by clearing the dialog causes an infinite END_TURN loop for
                // goblin SW teams. Arguing properly advances StepEndTurn.
                // Note: the argue roll (d6) consumes game RNG in Java; Rust declines (0 dice).
                // This causes halftime divergence for SW races — addressed separately.
                if (dialog instanceof com.fumbbl.ffb.dialog.DialogArgueTheCallParameter) {
                    com.fumbbl.ffb.dialog.DialogArgueTheCallParameter argueParam =
                        (com.fumbbl.ffb.dialog.DialogArgueTheCallParameter) dialog;
                    String[] playerIds = argueParam.getPlayerIds();
                    String teamId = getDialogTeamId(dialog);
                    // §Q2.3: under --coverage-bias decline (no player); random_agent.rs mirrors it.
                    boolean declineArgue = com.fumbbl.ffb.ai.parity.heuristic.HeuristicDriver.COVERAGE_BIAS > 0.0f;
                    String firstPlayer = (!declineArgue && playerIds != null && playerIds.length > 0) ? playerIds[0] : null;
                    if (DEBUG) System.err.println("JAVA_ARGUE_DIALOG team=" + teamId
                        + " ids=" + java.util.Arrays.toString(playerIds));
                    com.fumbbl.ffb.net.commands.ClientCommandArgueTheCall argueCmd =
                        firstPlayer != null
                            ? new com.fumbbl.ffb.net.commands.ClientCommandArgueTheCall(firstPlayer)
                            : new com.fumbbl.ffb.net.commands.ClientCommandArgueTheCall();
                    try {
                        if (teamId != null) {
                            MatchRunner.injectForTeam(gameState, argueCmd,
                                teamId.equals(game.getTeamHome().getId()));
                        } else {
                            MatchRunner.inject(gameState, argueCmd);
                        }
                    } catch (RuntimeException e) {
                        game.setDialogParameter(null);
                    }
                } else {
                    game.setDialogParameter(null);
                }
                break;
            }

            // ── Pick-up choice (bb2025 StepTrickster: the defender lands on a loose ball) ──
            // Without an arm this fell to RandomStrategy's UNSEEDED coin flip. Decline, no draw
            // -- Rust's StepTrickster mirrors the decline branch (BACKLOG section K item 6).
            case PICK_UP_CHOICE: {
                try {
                    // §Q2.9: pick up under --coverage-bias (random_agent.rs mirrors it).
                    MatchRunner.inject(gameState, new com.fumbbl.ffb.net.commands.ClientCommandPickUpChoice(
                        com.fumbbl.ffb.ai.parity.heuristic.HeuristicDriver.COVERAGE_BIAS > 0.0f));
                } catch (RuntimeException e) {
                    game.setDialogParameter(null);
                }
                break;
            }

            // ── Player choice: always decline (empty selection) ──────────────
            // All PlayerChoice modes are declined deterministically — no player is
            // selected for High Kick, Solid Defence, Diving Catch, Kick Skill, etc.
            // This matches Rust's AgentResponse::PlayerChoice { player_id: "" } for all
            // PlayerChoice prompts. RandomStrategy used non-seeded RANDOM here, causing
            // 1-6% divergence per race when optional player selections were made.
            case PUNT_TO_CROWD: {
                // A boundary punter (sideline/endzone) is asked whether to punt into the crowd.
                // Without this case the dialog fell to the NON-SEEDED RandomStrategy
                // (comm.sendPuntToCrowd(RANDOM.nextBoolean())) - silent nondeterminism, live for
                // the first time now that PUNT is a handled acting action. DECLINE
                // deterministically, zero draws; the Rust InitPunt auto-declines identically.
                comm.clearCaptured();
                // §Q2.9: punt into the crowd under --coverage-bias (random_agent.rs mirrors it).
                comm.sendPuntToCrowd(com.fumbbl.ffb.ai.parity.heuristic.HeuristicDriver.COVERAGE_BIAS > 0.0f);
                injectCaptured(dialog, game, gameState);
                // StepInitPunt never hides the dialog: after a decline it publishes the punt squares
                // and waits for CLIENT_FIELD_COORDINATE with DialogPuntToCrowdParameter still set, so
                // this arm re-answered it until DIALOG_LOOP_CLEARED (dark_elf bb2025, mirror q1b:
                // seeds 49 @0, 74/95 @1.0, 14 @1e6). A client closes the dialog once answered;
                // clearing it here reaches the INIT_PUNT square pick (sendPuntTarget) at once -- the
                // state the loop guard reached after 500 identical, draw-free re-answers. The Rust
                // agent answers AgentPrompt::PuntToCrowd once.
                game.setDialogParameter(null);
                break;
            }

            // ── Kick skill (all editions' StepKickoffScatterRoll): always DECLINE, zero RNG ──
            // It shared the PLAYER_CHOICE arm, whose non-PlayerChoice branch only cleared the
            // dialog locally, so the step never got its CLIENT_USE_SKILL and spun as
            // UNHANDLED_STEP KICKOFF_SCATTER_ROLL (star tier: Dolfar Longstride kicking from the
            // centre field). The Rust agents answer AgentPrompt::KickSkill the same way.
            case KICK_SKILL: {
                com.fumbbl.ffb.dialog.DialogKickSkillParameter ks =
                    (com.fumbbl.ffb.dialog.DialogKickSkillParameter) dialog;
                Player<?> kicker = game.getPlayerById(ks.getPlayerId());
                com.fumbbl.ffb.model.skill.Skill kick = (kicker == null) ? null
                    : kicker.getSkillWithProperty(com.fumbbl.ffb.model.property.NamedProperties.canReduceKickDistance);
                game.setDialogParameter(null);
                if (kick != null) {
                    MatchRunner.injectForTeam(gameState,
                        // §Q2.9: use Kick under --coverage-bias (random_agent.rs mirrors it).
                        new com.fumbbl.ffb.net.commands.ClientCommandUseSkill(kick,
                            com.fumbbl.ffb.ai.parity.heuristic.HeuristicDriver.COVERAGE_BIAS > 0.0f,
                            kicker.getId(), null, false),
                        game.getTeamHome().hasPlayer(kicker));
                }
                break;
            }

            case PLAYER_CHOICE: {
                // Most PlayerChoice modes: decline with empty selection.
                // Exception: MVP must have a non-empty selection (server loops otherwise).
                if (dialog instanceof DialogPlayerChoiceParameter) {
                    DialogPlayerChoiceParameter pcp = (DialogPlayerChoiceParameter) dialog;
                    PlayerChoiceMode mode = pcp.getPlayerChoiceMode();
                    String teamId = getDialogTeamId(dialog);
                    Player[] selection;
                    String[] pids = pcp.getPlayerIds();
                    if (mode == PlayerChoiceMode.MVP && pids != null && pids.length > 0) {
                        // Must pick at least one player for MVP — pick the first available player object.
                        // §Q2.7: under --coverage-bias nominate the dialog's full maxSelects (first N in
                        // list order) so the randomPlayerId MVP roll has a real choice; random_agent.rs
                        // mirrors it.
                        int n = 1;
                        if (com.fumbbl.ffb.ai.parity.heuristic.HeuristicDriver.COVERAGE_BIAS > 0.0f) {
                            n = Math.min(Math.max(1, pcp.getMaxSelects()), pids.length);
                        }
                        java.util.List<Player<?>> picks = new java.util.ArrayList<>();
                        for (int k = 0; k < n; k++) {
                            Player<?> p = game.getPlayerById(pids[k]);
                            if (p != null) picks.add(p);
                        }
                        selection = picks.toArray(new Player[0]);
                    } else if (mode == PlayerChoiceMode.SOLID_DEFENCE
                            && com.fumbbl.ffb.ai.parity.heuristic.HeuristicDriver.COVERAGE_BIAS > 0.0f
                            && pids != null && pids.length > 0) {
                        // R3.3b: under --coverage-bias the dialog's maxSelects players, first in list
                        // order (StepApplyKickoffResult :323-331), zero draws; their squares are kept so
                        // each is set up there again (APPLY_KICKOFF_RESULT arm). random_agent.rs mirrors.
                        // handleSolidDefense never hides this dialog: answering it again re-recorded the
                        // chosen players' (box) squares and the game hit max_iterations (bb2025 human
                        // seed 1001787). The answer is given once and the dialog cleared below, as a
                        // client closes it.
                        clearPlayerChoiceAfterAnswer = true;
                        int n = Math.min(Math.max(0, pcp.getMaxSelects()), pids.length);
                        java.util.List<Player<?>> sd = new java.util.ArrayList<>();
                        solidDefenceSquares.clear();
                        for (int k = 0; k < n; k++) {
                            Player<?> p = game.getPlayerById(pids[k]);
                            if (p != null) {
                                sd.add(p);
                                FieldCoordinate at = game.getFieldModel().getPlayerCoordinate(p);
                                if (at != null) solidDefenceSquares.add(new Object[] { p.getId(), at });
                            }
                        }
                        selection = sd.toArray(new Player[0]);
                    } else if (mode == PlayerChoiceMode.CHARGE
                            && com.fumbbl.ffb.ai.parity.heuristic.HeuristicDriver.COVERAGE_BIAS > 0.0f
                            && pids != null && pids.length > 0) {
                        // R3.3: under --coverage-bias charge with the dialog's maxSelects players, the
                        // first in list order (StepApplyKickoffResult :686-695), zero draws, so the
                        // kick-off Blitz turn runs; random_agent.rs CHARGE arm mirrors it.
                        int n = Math.min(Math.max(0, pcp.getMaxSelects()), pids.length);
                        java.util.List<Player<?>> charge = new java.util.ArrayList<>();
                        for (int k = 0; k < n; k++) {
                            Player<?> p = game.getPlayerById(pids[k]);
                            if (p != null) charge.add(p);
                        }
                        selection = charge.toArray(new Player[0]);
                    } else if ((mode == PlayerChoiceMode.DECLARE_DIVING_CATCH
                            || mode == PlayerChoiceMode.DIVING_CATCH)
                            && com.fumbbl.ffb.ai.parity.heuristic.HeuristicDriver.COVERAGE_BIAS > 0.0f
                            && pids != null && pids.length > 0) {
                        // R3.2b: under --coverage-bias declare (and then pick) the first diver in the
                        // dialog's order (findDivingCatchers sorts by player nr), zero draws, so Diving
                        // Catch runs; random_agent.rs SwarmingPlayers / divingCatch arms mirror it.
                        Player<?> diver = game.getPlayerById(pids[0]);
                        selection = (diver != null) ? new Player[]{ diver } : new Player[0];
                    } else if ((mode == PlayerChoiceMode.ANIMAL_SAVAGERY
                            || mode == PlayerChoiceMode.BLACK_INK) && pids != null && pids.length > 0) {
                        // Animal Savagery is MANDATORY (min=1, max=1): a confused player with ≥2
                        // adjacent team-mates MUST lash out at exactly one. Declining with an empty
                        // selection re-fires the dialog → STUCK_STEP. Pick the team-mate with the MIN
                        // (x,y) board coordinate — identical rule to the Rust agent's ANIMAL_SAVAGERY
                        // arm; board coords are engine-agnostic so both engines lash out at the SAME
                        // team-mate and their shared block dice align.
                        Player<?> best = null;
                        FieldCoordinate bestCoord = null;
                        for (String pid : pids) {
                            Player<?> cand = game.getPlayerById(pid);
                            if (cand == null) continue;
                            FieldCoordinate cc = game.getFieldModel().getPlayerCoordinate(cand);
                            if (cc == null) continue;
                            if (bestCoord == null
                                    || cc.getX() < bestCoord.getX()
                                    || (cc.getX() == bestCoord.getX() && cc.getY() < bestCoord.getY())) {
                                best = cand;
                                bestCoord = cc;
                            }
                        }
                        selection = (best != null) ? new Player[]{ best } : new Player[0];
                    } else if (mode == PlayerChoiceMode.BALEFUL_HEX && pids != null && pids.length > 0) {
                        // Baleful Hex target choice: single actionRng pick over the dialog's
                        // list in its given order (the step's findPlayers = opponent team nr
                        // order) — identical contract to the Rust agent's BALEFUL_HEX arm.
                        int bhIdx = (int) Long.remainderUnsigned(actionRng.nextLong(), pids.length);
                        Player<?> bhPick = game.getPlayerById(pids[bhIdx]);
                        selection = (bhPick != null) ? new Player[]{ bhPick } : new Player[0];
                    } else if (mode == PlayerChoiceMode.RAIDING_PARTY && pids != null && pids.length > 0) {
                        // Raiding Party team-mate choice: single actionRng pick over the dialog's
                        // list in its given order (the step's findPlayers = team nr order) —
                        // identical contract to the Rust agent's RAIDING_PARTY PlayerChoice arm.
                        // The step's square phase sets NO new dialog (it publishes MoveSquares and
                        // CONTINUEs), so the answered PLAYER_CHOICE stays set server-side; clear it
                        // locally or the runner re-answers the stale dialog forever.
                        int rpIdx = (int) Long.remainderUnsigned(actionRng.nextLong(), pids.length);
                        Player<?> rpPick = game.getPlayerById(pids[rpIdx]);
                        if (DEBUG) System.err.println("JAVA_RP_PICK N=" + pids.length + " idx=" + rpIdx
                            + " pid=" + pids[rpIdx]);
                        Player[] rpSelection = (rpPick != null) ? new Player[]{ rpPick } : new Player[0];
                        ClientCommandPlayerChoice rpCmd = new ClientCommandPlayerChoice(mode, rpSelection);
                        try {
                            if (teamId != null) {
                                MatchRunner.injectForTeam(gameState, rpCmd,
                                    teamId.equals(game.getTeamHome().getId()));
                            } else {
                                MatchRunner.inject(gameState, rpCmd);
                            }
                        } catch (RuntimeException e) {
                            // fall through to clearing the dialog below
                        }
                        game.setDialogParameter(null);
                        break;
                    } else if (mode == PlayerChoiceMode.AUTO_GAZE_ZOAT && pids != null && pids.length > 0) {
                        // Zoat gaze-target choice. Without an arm this fell to the default, i.e.
                        // the NON-SEEDED RandomStrategy. Coordinate-sort then a single actionRng
                        // pick — identical contract to the Rust agent's AUTO_GAZE_ZOAT arm.
                        List<Player<?>> zCands = new ArrayList<>();
                        for (String pid : pids) {
                            Player<?> cand = game.getPlayerById(pid);
                            if (cand != null) zCands.add(cand);
                        }
                        sortPlayersByCoordinate(zCands, game.getFieldModel());
                        Player[] zSelection = new Player[0];
                        if (!zCands.isEmpty()) {
                            int zIdx = (int) Long.remainderUnsigned(actionRng.nextLong(), zCands.size());
                            if (DEBUG) System.err.println("JAVA_ZOAT_PICK N=" + zCands.size()
                                + " idx=" + zIdx + " pid=" + zCands.get(zIdx).getId());
                            zSelection = new Player[]{ zCands.get(zIdx) };
                        }
                        ClientCommandPlayerChoice zCmd = new ClientCommandPlayerChoice(mode, zSelection);
                        try {
                            if (teamId != null) {
                                MatchRunner.injectForTeam(gameState, zCmd,
                                    teamId.equals(game.getTeamHome().getId()));
                            } else {
                                MatchRunner.inject(gameState, zCmd);
                            }
                        } catch (RuntimeException e) {
                            game.setDialogParameter(null);
                        }
                        break;
                    } else if (mode == PlayerChoiceMode.WISDOM && pids != null && pids.length > 0) {
                        // Wisdom of the White Dwarf team-mate choice (minSelects = 1, so an empty
                        // selection re-fires the dialog forever). StepWisdomOfTheWhiteDwarf builds
                        // wisePlayers from UtilPlayer.findStandingOrPronePlayers, whose order is
                        // not a documented contract, so COORDINATE-SORT before the single
                        // actionRng pick — board coordinates are engine-agnostic, and Rust's
                        // WISDOM arm sorts identically.
                        List<Player<?>> wiseCands = new ArrayList<>();
                        for (String pid : pids) {
                            Player<?> cand = game.getPlayerById(pid);
                            if (cand != null) wiseCands.add(cand);
                        }
                        sortPlayersByCoordinate(wiseCands, game.getFieldModel());
                        Player[] wiseSelection = new Player[0];
                        if (!wiseCands.isEmpty()) {
                            int wIdx = (int) Long.remainderUnsigned(actionRng.nextLong(), wiseCands.size());
                            if (DEBUG) System.err.println("JAVA_WISDOM_PICK N=" + wiseCands.size()
                                + " idx=" + wIdx + " pid=" + wiseCands.get(wIdx).getId());
                            wiseSelection = new Player[]{ wiseCands.get(wIdx) };
                        }
                        ClientCommandPlayerChoice wCmd = new ClientCommandPlayerChoice(mode, wiseSelection);
                        try {
                            if (teamId != null) {
                                MatchRunner.injectForTeam(gameState, wCmd,
                                    teamId.equals(game.getTeamHome().getId()));
                            } else {
                                MatchRunner.inject(gameState, wCmd);
                            }
                        } catch (RuntimeException e) {
                            game.setDialogParameter(null);
                        }
                        break;
                    } else if (mode == PlayerChoiceMode.FURIOUS_OUTBURST && pids != null && pids.length > 0) {
                        // Furious Outburst stab-target choice. UNLIKE the other star dialogs the
                        // list order here is NOT a contract: StepInitFuriousOutburst builds
                        // `eligiblePlayers` as a HashSet and hands `foundPlayers.toArray(..)` to the
                        // dialog, so the order is identity-hash order. COORDINATE-SORT first, then a
                        // single actionRng pick — board coordinates are engine-agnostic, so Rust's
                        // FURIOUS_OUTBURST arm lands on the same target. Like RAIDING_PARTY, the
                        // step's square phase sets NO new dialog (it publishes MoveSquares and
                        // CONTINUEs), so the answered PLAYER_CHOICE stays set server-side; clear it
                        // locally or the runner re-answers the stale dialog forever.
                        List<Player<?>> foCands = new ArrayList<>();
                        for (String pid : pids) {
                            Player<?> cand = game.getPlayerById(pid);
                            if (cand != null) foCands.add(cand);
                        }
                        sortPlayersByCoordinate(foCands, game.getFieldModel());
                        Player[] foSelection = new Player[0];
                        if (!foCands.isEmpty()) {
                            int foIdx = (int) Long.remainderUnsigned(actionRng.nextLong(), foCands.size());
                            if (DEBUG) System.err.println("JAVA_FO_PICK N=" + foCands.size() + " idx=" + foIdx
                                + " pid=" + foCands.get(foIdx).getId());
                            foSelection = new Player[]{ foCands.get(foIdx) };
                        }
                        ClientCommandPlayerChoice foCmd = new ClientCommandPlayerChoice(mode, foSelection);
                        try {
                            if (teamId != null) {
                                MatchRunner.injectForTeam(gameState, foCmd,
                                    teamId.equals(game.getTeamHome().getId()));
                            } else {
                                MatchRunner.inject(gameState, foCmd);
                            }
                        } catch (RuntimeException e) {
                            // fall through to clearing the dialog below
                        }
                        // §Q1.2d: clear only the ANSWERED dialog. The target injection can run the
                        // sequence on synchronously into FOUL_APPEARANCE, whose failed roll shows a
                        // NEW re-roll dialog; clearing unconditionally wiped it and the step waited
                        // forever (wood_elf+Swiftvine vs nurgle bb2020 seed 12: STUCK_STEP
                        // FOUL_APPEARANCE). Same same-object guard as the RE_ROLL arm.
                        if (game.getDialogParameter() == dialog) {
                            game.setDialogParameter(null);
                        }
                        break;
                    } else if ((mode == PlayerChoiceMode.IRON_MAN
                            || mode == PlayerChoiceMode.KNUCKLE_DUSTERS
                            || mode == PlayerChoiceMode.BLESSED_STATUE_OF_NUFFLE)
                            && pids != null && pids.length > 0) {
                        // Prayers to Nuffle that pick a player (Iron Man, Knuckle Dusters, Blessed
                        // Statue of Nuffle) show a MANDATORY DialogPlayerChoiceParameter (minSelects=1):
                        // declining with an empty selection re-fires the dialog forever, so the step
                        // never completes and every loop top reports UNHANDLED_STEP: PRAYER until the
                        // 500-iteration cap - the Java game is then garbage and the comparison fails at
                        // step 0 (lineman bb2020 seed 26, and the same seed in human/ogre).
                        // Pick the LOWEST PLAYER NUMBER: these prayers choose among RESERVES, which have
                        // no board coordinates, so the min-(x,y) rule used for Animal Savagery cannot
                        // apply. Player numbers are engine-agnostic (both teams are built from the same
                        // spec), so Rust's agent picks the same player.
                        Player<?> lowest = null;
                        for (String pid : pids) {
                            Player<?> p = game.getPlayerById(pid);
                            if (p == null) continue;
                            if (lowest == null || p.getNr() < lowest.getNr()) {
                                lowest = p;
                            }
                        }
                        selection = (lowest != null) ? new Player[]{ lowest } : new Player[0];
                    } else if ((mode == PlayerChoiceMode.SHADOWING || mode == PlayerChoiceMode.TENTACLES
                            || mode == PlayerChoiceMode.DIVING_TACKLE)
                            && pids != null && pids.length > 0) {
                        // BACKLOG section K item 5: ACCEPT Shadowing / Tentacles with the min-(x,y)
                        // candidate and NO actionRng draw -- identical to random_agent.rs's
                        // SHADOWING/TENTACLES arm. Board coordinates are engine-agnostic.
                        List<Player<?>> shCands = new ArrayList<>();
                        for (String pid : pids) {
                            Player<?> cand = game.getPlayerById(pid);
                            if (cand != null) shCands.add(cand);
                        }
                        sortPlayersByCoordinate(shCands, game.getFieldModel());
                        selection = shCands.isEmpty() ? new Player[0] : new Player[]{ shCands.get(0) };
                    } else if (mode == PlayerChoiceMode.ASSIGN_TOUCHDOWN && pids != null && pids.length > 0) {
                        // R3.6b bb2020 StepAssignTouchdowns after a concession (min = max = 1): the
                        // eligible player with the lowest shirt number, no draw; random_agent.rs
                        // ASSIGN_TOUCHDOWN arm.
                        Player<?> best = null;
                        for (String pid : pids) {
                            Player<?> cand = game.getPlayerById(pid);
                            if (cand != null && (best == null || cand.getNr() < best.getNr())) {
                                best = cand;
                            }
                        }
                        selection = (best == null) ? new Player[0] : new Player[]{ best };
                    } else if ((mode == PlayerChoiceMode.CARD || mode == PlayerChoiceMode.BLOCK)
                            && pids != null && pids.length > 0) {
                        // R3.5d StepPlayCard: the card's target (CARD) and Chop Block's stunned
                        // opponent (BLOCK) -- the min-(x,y) candidate, no actionRng draw; random_agent.rs
                        // "card" / "cardBlockablePlayer" arms mirror it. Cards exist only under FFB_CARDS.
                        List<Player<?>> cardCands = new ArrayList<>();
                        for (String pid : pids) {
                            Player<?> cand = game.getPlayerById(pid);
                            if (cand != null) cardCands.add(cand);
                        }
                        sortPlayersByCoordinate(cardCands, game.getFieldModel());
                        selection = cardCands.isEmpty() ? new Player[0] : new Player[]{ cardCands.get(0) };
                    } else if (mode == PlayerChoiceMode.PICK_ME_UP && pids != null && pids.length > 0) {
                        // BACKLOG section K item 5: select ALL candidates in one command, sorted
                        // by (x,y), no actionRng draw. StepPickMeUp rolls in SELECTION order and
                        // its dialog list is HashSet order (Collectors.toSet()), so sort first --
                        // identical to random_agent.rs's PICK_ME_UP arm.
                        List<Player<?>> pmuCands = new ArrayList<>();
                        for (String pid : pids) {
                            Player<?> cand = game.getPlayerById(pid);
                            if (cand != null) pmuCands.add(cand);
                        }
                        sortPlayersByCoordinate(pmuCands, game.getFieldModel());
                        selection = pmuCands.toArray(new Player[0]);
                    } else {
                        selection = new Player[0];
                    }
                    ClientCommandPlayerChoice cmd = new ClientCommandPlayerChoice(mode, selection);
                    try {
                        if (teamId != null) {
                            MatchRunner.injectForTeam(gameState, cmd,
                                teamId.equals(game.getTeamHome().getId()));
                        } else {
                            MatchRunner.inject(gameState, cmd);
                        }
                    } catch (RuntimeException e) {
                        game.setDialogParameter(null);
                    }
                    if (clearPlayerChoiceAfterAnswer) {
                        clearPlayerChoiceAfterAnswer = false;
                        if (game.getDialogParameter() == dialog) {
                            game.setDialogParameter(null);
                        }
                    }
                } else {
                    game.setDialogParameter(null);
                }
                break;
            }

            // ── BRIBES dialog: always decline ──────────────────────────────────
            // Fires when a SW player was ejected and team has AVOID_BAN inducements.
            // Decline by sending CLIENT_USE_INDUCEMENT with AVOID_BAN inducement type
            // and empty player list. RandomStrategy sends null inducement type which
            // the server can't process, leaving fBribesChoiceAway/Home=null forever.
            case BRIBES: {
                String bribesTeamId = getDialogTeamId(dialog);
                // Find the AVOID_BAN inducement type
                com.fumbbl.ffb.inducement.InducementType avoidBanType = null;
                com.fumbbl.ffb.model.TurnData td = (bribesTeamId != null && bribesTeamId.equals(game.getTeamHome().getId()))
                    ? game.getTurnDataHome() : game.getTurnDataAway();
                for (com.fumbbl.ffb.inducement.InducementType t : td.getInducementSet().getInducementTypes()) {
                    if (t.hasUsage(com.fumbbl.ffb.inducement.Usage.AVOID_BAN)) { avoidBanType = t; break; }
                }
                // U4.3: under the coverage bias bribe the first maxNrOfBribes offered players
                // (Rust random_agent.rs Bribes arm, identical), so bribesRoll is fielded.
                String[] bribed = new String[0];
                if (com.fumbbl.ffb.ai.parity.heuristic.HeuristicDriver.COVERAGE_BIAS > 0.0f
                        && dialog instanceof com.fumbbl.ffb.dialog.DialogBribesParameter) {
                    com.fumbbl.ffb.dialog.DialogBribesParameter bp = (com.fumbbl.ffb.dialog.DialogBribesParameter) dialog;
                    String[] offered = bp.getPlayerIds();
                    int n = Math.min(offered == null ? 0 : offered.length, Math.max(0, bp.getMaxNrOfBribes()));
                    bribed = java.util.Arrays.copyOf(offered == null ? new String[0] : offered, n);
                }
                com.fumbbl.ffb.net.commands.ClientCommandUseInducement declineBribe =
                    new com.fumbbl.ffb.net.commands.ClientCommandUseInducement(avoidBanType, bribed);
                try {
                    if (bribesTeamId != null) {
                        MatchRunner.injectForTeam(gameState, declineBribe,
                            bribesTeamId.equals(game.getTeamHome().getId()));
                    } else {
                        MatchRunner.inject(gameState, declineBribe);
                    }
                } catch (RuntimeException e) {
                    game.setDialogParameter(null);
                }
                break;
            }

            // ── Bribery/Corruption reroll: always decline ─────────────────────
            // Fires when a SW player was ejected and the team is offered a bribe
            // reroll. Use RandomStrategy to send a valid decline command; just clearing
            // the dialog causes the server to re-fire it 100,000 times (MAX_ITERATIONS).
            // ── bb2016 card purchase: always decline (the pregame "purchases declined" policy) ──
            // Reached once a team-value gap reaches the cheapest card (the star tier, BACKLOG §L:
            // a hired star's cost is in Java's recomputed TV). The default arm's RandomStrategy
            // sent sendCardSelection(null) -- a different command StepBuyCards never handles --
            // so the dialog re-fired until MAX_ITERATIONS. CLIENT_BUY_CARD with a null type marks
            // that team done; it must come from the dialog's team (StepBuyCards checks the
            // session). Zero RNG; the Rust agents answer AgentPrompt::BuyCards the same way.
            case BUY_CARDS: {
                com.fumbbl.ffb.dialog.DialogBuyCardsParameter bc =
                    (com.fumbbl.ffb.dialog.DialogBuyCardsParameter) dialog;
                // R3.5e FFB_BUY_CARDS: a team holding no card that can afford a Magic Item buys one
                // (StepBuyCards keeps its dialog open after the draw, so the arm declines next);
                // random_agent.rs, same rule. The drawn card differs between the engines (JD-003).
                boolean buyerHome = bc.getTeamId().equals(game.getTeamHome().getId());
                com.fumbbl.ffb.model.InducementSet buyerSet = buyerHome
                    ? game.getTurnDataHome().getInducementSet() : game.getTurnDataAway().getInducementSet();
                int magicPrice = com.fumbbl.ffb.option.UtilGameOption.getIntOption(game,
                    com.fumbbl.ffb.option.GameOptionId.CARDS_MAGIC_ITEM_COST);
                if (com.fumbbl.ffb.ai.parity.ParityEnv.get("FFB_BUY_CARDS") != null && buyerSet.getAvailableCards().length == 0
                        && bc.getAvailableGold() >= magicPrice) {
                    MatchRunner.injectForTeam(gameState,
                        new com.fumbbl.ffb.net.commands.ClientCommandBuyCard(
                            com.fumbbl.ffb.inducement.bb2016.CardType.MAGIC_ITEM),
                        buyerHome);
                    break;
                }
                game.setDialogParameter(null);
                MatchRunner.injectForTeam(gameState,
                    new com.fumbbl.ffb.net.commands.ClientCommandBuyCard(null),
                    bc.getTeamId().equals(game.getTeamHome().getId()));
                break;
            }

            case BRIBERY_AND_CORRUPTION_RE_ROLL: {
                comm.clearCaptured();
                RandomStrategy.respondToDialog(dialog, game, comm);
                com.fumbbl.ffb.net.commands.ClientCommand brCaptured = comm.getCapturedCommand();
                if (brCaptured != null) {
                    String brTeamId = getDialogTeamId(dialog);
                    try {
                        if (brTeamId != null) {
                            MatchRunner.injectForTeam(gameState, brCaptured,
                                brTeamId.equals(game.getTeamHome().getId()));
                        } else {
                            MatchRunner.inject(gameState, brCaptured);
                        }
                    } catch (RuntimeException e) {
                        game.setDialogParameter(null);
                    }
                } else {
                    game.setDialogParameter(null);
                }
                break;
            }

            // ── Dump-Off pass window (BACKLOG §M) ────────────────────────────
            // StepDumpOff (every edition) shows DialogDefenderActionParameter, pushes itself and
            // the Pass sequence. StepInitPassing then either passes at once (the stale
            // passCoordinate is in range) or PARKS until the DEFENDING coach sends CLIENT_PASS.
            // Only the park is answered: the thrower's in-range team-mates, coordinate-sorted,
            // ONE actionRng draw; none → CLIENT_ACTING_PLAYER(null) (fEndPlayerAction). Rust:
            // AgentPrompt::DumpOffTarget, RandomAgent's arm. Anywhere else the dialog is a
            // leftover display: clear it, zero draws.
            // bb2025 StepApothecaryMultiple: several failed Regenerations that could be re-rolled.
            // RandomStrategy has no arm for it (the step would wait forever); decline like the
            // client's dialog closed without a target: CLIENT_USE_INDUCEMENT with no player, every
            // failed Regeneration stands. Zero draws. Rust: AgentPrompt::RegenerationReRolls.
            case RE_ROLL_REGENERATION_MULTIPLE: {
                com.fumbbl.ffb.dialog.DialogReRollRegenerationMultipleParameter rm =
                    (com.fumbbl.ffb.dialog.DialogReRollRegenerationMultipleParameter) dialog;
                comm.clearCaptured();
                comm.sendUseInducement(rm.getInducementType(), (String) null);
                injectCaptured(dialog, game, gameState);
                if (game.getDialogParameter() == dialog) {
                    game.setDialogParameter(null);
                }
                break;
            }

            // R3.4e1: bb2016 StepApothecary :245-255 asks a team with an Igor after a failed
            // Regeneration (DialogUseIgorParameter); the client answers CLIENT_USE_INDUCEMENT with
            // the Igor type and the player to use it, no player to decline (:125-137). Under
            // --coverage-bias it is used, otherwise declined, zero draws. random_agent.rs
            // RegenerationReRolls arm mirrors it.
            case USE_IGOR: {
                com.fumbbl.ffb.dialog.DialogUseIgorParameter ig = (com.fumbbl.ffb.dialog.DialogUseIgorParameter) dialog;
                com.fumbbl.ffb.factory.InducementTypeFactory igFactory =
                    game.getFactory(com.fumbbl.ffb.FactoryType.Factory.INDUCEMENT_TYPE);
                com.fumbbl.ffb.inducement.InducementType igor = igFactory.allTypes().stream()
                    .filter(t -> t.hasSingleUsage(com.fumbbl.ffb.inducement.Usage.REGENERATION))
                    .findFirst().orElse(null);
                comm.clearCaptured();
                comm.sendUseInducement(igor,
                    com.fumbbl.ffb.ai.parity.heuristic.HeuristicDriver.COVERAGE_BIAS > 0.0f ? ig.getPlayerId() : (String) null);
                injectCaptured(dialog, game, gameState);
                if (game.getDialogParameter() == dialog) {
                    game.setDialogParameter(null);
                }
                break;
            }

            // R3.4e2: bb2020 StepApothecary :260-270, the same question for a Mortuary Assistant /
            // Plague Doctor (DialogUseMortuaryAssistantParameter); the server takes any REGENERATION
            // type and applies the lowest-priority one it holds (:241-242). Used under
            // --coverage-bias, declined otherwise; random_agent.rs mirrors it.
            case USE_MORTUARY_ASSISTANT: {
                com.fumbbl.ffb.dialog.DialogUseMortuaryAssistantParameter ma =
                    (com.fumbbl.ffb.dialog.DialogUseMortuaryAssistantParameter) dialog;
                com.fumbbl.ffb.factory.InducementTypeFactory maFactory =
                    game.getFactory(com.fumbbl.ffb.FactoryType.Factory.INDUCEMENT_TYPE);
                com.fumbbl.ffb.inducement.InducementType regen = maFactory.allTypes().stream()
                    .filter(t -> t.hasUsage(com.fumbbl.ffb.inducement.Usage.REGENERATION))
                    .findFirst().orElse(null);
                comm.clearCaptured();
                comm.sendUseInducement(regen,
                    com.fumbbl.ffb.ai.parity.heuristic.HeuristicDriver.COVERAGE_BIAS > 0.0f ? ma.getPlayerId() : (String) null);
                injectCaptured(dialog, game, gameState);
                if (game.getDialogParameter() == dialog) {
                    game.setDialogParameter(null);
                }
                break;
            }

            case DEFENDER_ACTION:
                game.setDialogParameter(null);
                if (game.getTurnMode() == TurnMode.DUMP_OFF
                    && gameState.getCurrentStep() != null
                    && gameState.getCurrentStep().getId() == StepId.INIT_PASSING
                    && game.getThrowerId() != null) {
                    sendDumpOffPass(game, gameState, game.getThrowerId());
                }
                break;

            // FINISH_BACKLOG R1.2: explicit deterministic answers, no longer UNHANDLED. They are
            // RandomStrategy's own, which draw no random number: the first position (Raise
            // Dead), the first keyword (Getting Even), every apothecary declined (multi-block).
            // The Rust agents answer the same (random_agent / uniform_agent SelectPosition,
            // SelectKeyword, UseApothecaries).
            case SELECT_POSITION:
            case SELECT_KEYWORD:
            case USE_APOTHECARIES:
                respondWithRandomStrategy(dialog, game, gameState);
                break;

            // ── Default: fall back to RandomStrategy for truly rare dialogs ────
            // DEBUG: print dialog IDs to diagnose any remaining loops
            // Use RandomStrategy (non-seeded RANDOM) rather than simply clearing,
            // to ensure the server receives a valid response and doesn't re-fire
            // the same dialog → MAX_ITERATIONS loop.  RandomStrategy declines most
            // optional dialogs with a safe response.  Only decisionRng-consuming
            // dialogs can affect parity; RandomStrategy uses java.util.Random.
            default:
                // Any dialog landing here is handled by the NON-SEEDED RandomStrategy —
                // silent nondeterminism for parity. Always log it so the discovery pass
                // can promote it to an explicit deterministic case.
                System.err.println("UNHANDLED_DIALOG: " + dialog.getId() + " turnMode=" + game.getTurnMode());
                respondWithRandomStrategy(dialog, game, gameState);
                break;
        }
    }

    /** RandomStrategy's answer to a dialog, injected for the dialog's team (or cleared). */
    private void respondWithRandomStrategy(IDialogParameter dialog, Game game, GameState gameState) {
        comm.clearCaptured();
        RandomStrategy.respondToDialog(dialog, game, comm);
        com.fumbbl.ffb.net.commands.ClientCommand captured = comm.getCapturedCommand();
        if (captured != null) {
            String teamId = getDialogTeamId(dialog);
            try {
                if (teamId != null) {
                    MatchRunner.injectForTeam(gameState, captured,
                        teamId.equals(game.getTeamHome().getId()));
                } else {
                    MatchRunner.inject(gameState, captured);
                }
            } catch (RuntimeException e) {
                game.setDialogParameter(null);
            }
        } else {
            game.setDialogParameter(null);
        }
    }

    // ── Step recording ────────────────────────────────────────────────────────

    private void recordStep(Game game, GameState gameState, String chosen, int callCount) {
        // Reports produced while this step is handled are stamped with its index (ReportSink).
        ReportSink.stepIndex = stepIndex;
        boolean homePlaying = game.isHomePlaying();
        int turn = homePlaying
            ? game.getTurnDataHome().getTurnNr()
            : game.getTurnDataAway().getTurnNr();
        int half = game.getHalf();
        String active = homePlaying ? "home" : "away";
        String canonicalStr = stateString(game);
        long hashLong = fnv1a64(canonicalStr.getBytes(java.nio.charset.StandardCharsets.UTF_8));
        String hash = String.format("%016x", hashLong);
        if (DEBUG) {
            System.err.println("JSTEP i=" + stepIndex + " rng_calls=" + callCount + " mode=" + game.getTurnMode()
                + " mv=" + (game.getFieldModel().isBallMoving() ? "1" : "0")
                + " chosen=" + chosen + " state=" + canonicalStr);
        }
        if (com.fumbbl.ffb.ai.parity.ParityEnv.get("FFB_IDSTATE") != null) {
            StringBuilder sb = new StringBuilder("JIDSTATE i=" + stepIndex + " ");
            for (com.fumbbl.ffb.model.Player<?> p : game.getPlayers()) {
                com.fumbbl.ffb.FieldCoordinate c = game.getFieldModel().getPlayerCoordinate(p);
                PlayerState ps = game.getFieldModel().getPlayerState(p);
                sb.append(p.getId()).append("=")
                  .append(c == null ? "?" : (c.getX() + "," + c.getY())).append("/")
                  .append(ps == null ? "?" : Integer.toHexString(ps.getBase())).append(" ");
            }
            System.err.println(sb.toString());
        }
        // BACKLOG §P P2 gate: the whole client-visible game before the step (Game.toJsonValue, what
        // a client holds), next to Rust's twin when FFB_CLIENT_VIEW_DIR is set.
        String viewDir = com.fumbbl.ffb.ai.parity.ParityEnv.get("FFB_CLIENT_VIEW_DIR");
        if (viewDir != null) {
            java.io.File file = new java.io.File(viewDir, "seed_" + currentSeed + "_java_view.jsonl");
            try (java.io.Writer w = new java.io.OutputStreamWriter(
                new java.io.FileOutputStream(file, true), java.nio.charset.StandardCharsets.UTF_8)) {
                w.write("{\"i\":" + stepIndex + ",\"game\":" + game.toJsonValue().toString() + "}\n");
            } catch (java.io.IOException e) {
                System.err.println("CLIENT_VIEW write failed: " + e.getMessage());
            }
        }
        dumpGameState("act", gameState);
        PendingStep ps = new PendingStep(stepIndex++, turn, half, active, hash, chosen);
        ps.stack = stepStackDigest(gameState);
        // U6.2: the activation set offered at this decision (legal_set::activation_set).
        ps.actions = activationSet(game);
        pending.add(ps);
    }

    /** FINISH_BACKLOG R5.4a: the whole server game state (GameState.toJsonValue without the game
     *  log: game, current step, step stack, pass / blitz / prayer state, active effects) at each
     *  activation ("act") and each dialog ("dlg:<id>"), one line per point, when FFB_GAMESTATE_DIR
     *  is set. The Rust runner writes its twin; the lines are the fixtures of the step JSON port. */
    private void dumpGameState(String at, GameState gameState) {
        String dir = com.fumbbl.ffb.ai.parity.ParityEnv.get("FFB_GAMESTATE_DIR");
        if (dir == null) return;
        java.io.File file = new java.io.File(dir, "seed_" + currentSeed + "_java_gamestate.jsonl");
        try (java.io.Writer w = new java.io.OutputStreamWriter(
            new java.io.FileOutputStream(file, true), java.nio.charset.StandardCharsets.UTF_8)) {
            com.eclipsesource.json.JsonObject line = new com.eclipsesource.json.JsonObject();
            line.add("i", stepIndex);
            line.add("at", at);
            line.add("gameState", gameState.toJsonValue(false, 0));
            w.write(line.toString() + "\n");
        } catch (java.io.IOException e) {
            System.err.println("GAMESTATE write failed: " + e.getMessage());
        }
    }

    /** FINISH_BACKLOG R2.3: the current step, then the step stack top first, as `id:label` entries,
     *  both lowercased without underscores (StepId name; label `-` when none), `;`-joined. Must
     *  stay byte-identical with ffb-rust `DriverGameState::step_stack_digest`. */
    static String stepStackDigest(GameState gs) {
        java.util.function.Function<String, String> norm = x -> x.replace("_", "").toLowerCase();
        java.util.function.Function<IStep, String> entry = s -> norm.apply(s.getId().name())
            + ":" + (s.getLabel() != null ? norm.apply(s.getLabel()) : "-");
        StringBuilder sb = new StringBuilder();
        IStep cur = gs.getCurrentStep();
        sb.append(cur != null ? entry.apply(cur) : "-");
        for (IStep s : gs.getStepStack().toArray()) {
            sb.append(';').append(entry.apply(s));
        }
        return sb.toString();
    }

    /** FINISH_BACKLOG R2.1a: the rest of a team's TurnData, as
     *  `ttm ktm bomb secureTheBall punt reRollUsed coachBanned turnStarted firstTurnAfterKickoff`
     *  bits, then `:singleUse:brilliantCoaching:pumpUpTheCrowd:showStar:wandering:plagueDoctors:leader`.
     *  Must stay byte-identical with ffb-rust `state_hash.rs` `turn_data_part`. */
    private static String turnDataPart(com.fumbbl.ffb.model.TurnData td) {
        if (td == null) return "-";
        StringBuilder sb = new StringBuilder();
        for (boolean b : new boolean[] {td.isTtmUsed(), td.isKtmUsed(), td.isBombUsed(), td.isSecureTheBallUsed(),
            td.isPuntUsed(), td.isReRollUsed(), td.isCoachBanned(), td.isTurnStarted(), td.isFirstTurnAfterKickoff()}) {
            sb.append(b ? '1' : '0');
        }
        sb.append(':').append(td.getSingleUseReRolls())
          .append(':').append(td.getReRollsBrilliantCoachingOneDrive())
          .append(':').append(td.getReRollsPumpUpTheCrowdOneDrive())
          .append(':').append(td.getReRollShowStarOneDrive())
          .append(':').append(td.getWanderingApothecaries())
          .append(':').append(td.getPlagueDoctors())
          .append(':').append(td.getLeaderState() != null ? td.getLeaderState().getName() : "-");
        return sb.toString();
    }

    /** R2.1e: `h03` / `a11` -- a player's index in the order the player parts use (squad number,
     *  whole roster); `-` for none, `?` for an id on neither roster. Matches state_hash.rs player_index. */
    private static String playerIndex(Game game, String pid) {
        if (pid == null || pid.isEmpty()) return "-";
        Team[] teams = { game.getTeamHome(), game.getTeamAway() };
        String[] prefixes = { "h", "a" };
        for (int t = 0; t < 2; t++) {
            if (teams[t] == null) continue;
            List<Player<?>> players = new ArrayList<>(java.util.Arrays.asList(teams[t].getPlayers()));
            players.sort(java.util.Comparator.comparingInt(Player::getNr));
            for (int i = 0; i < players.size(); i++) {
                if (pid.equals(players.get(i).getId())) return String.format("%s%02d", prefixes[t], i);
            }
        }
        return "?";
    }

    /** FINISH_BACKLOG R2.1e: pass coordinate, defender index and action, thrower index and action,
     *  last turn mode, then homeFirstOffense setupOffense concededLegally timeoutPossible timeoutEnforced
     *  bits, `/`-joined. Must stay byte-identical with ffb-rust `state_hash.rs` `game_part`. */
    private static String gamePart(Game game) {
        FieldCoordinate pc = game.getPassCoordinate();
        return (pc != null ? pc.getX() + "," + pc.getY() : "-")
            + "/" + playerIndex(game, game.getDefenderId())
            + "/" + (game.getDefenderAction() != null ? game.getDefenderAction().getName() : "-")
            + "/" + playerIndex(game, game.getThrowerId())
            + "/" + (game.getThrowerAction() != null ? game.getThrowerAction().getName() : "-")
            + "/" + (game.getLastTurnMode() != null ? game.getLastTurnMode().getName() : "-")
            + "/" + (game.isHomeFirstOffense() ? 1 : 0) + (game.isSetupOffense() ? 1 : 0)
            + (game.isConcededLegally() ? 1 : 0) + (game.isTimeoutPossible() ? 1 : 0) + (game.isTimeoutEnforced() ? 1 : 0);
    }

    /** FINISH_BACKLOG R2.1f: the ActingPlayer fields actingDetail leaves out, emitted whether or not a
     *  player is activated: strength, then the dodging hasJumped wasProne heldInPlace mustCompleteAction
     *  fellFromRush forgone fumblerooskiePending jumpsWithoutModifiers bits, the old PlayerState id
     *  (`-` for none) and the used skills by name, sorted and `;`-joined (`-` when empty), `/`-joined.
     *  Must stay byte-identical with ffb-rust `state_hash.rs` `acting_rest_part`. */
    private static String actingRestPart(ActingPlayer ap) {
        if (ap == null) return "0/000000000/-/-";
        boolean[] f = { ap.isDodging(), ap.hasJumped(), ap.wasProne(), ap.isHeldInPlace(), ap.isMustCompleteAction(),
            ap.isFellFromRush(), ap.isForgone(), ap.isFumblerooskiePending(), ap.isJumpsWithoutModifiers() };
        StringBuilder bits = new StringBuilder();
        for (boolean b : f) bits.append(b ? '1' : '0');
        String skills = java.util.Arrays.stream(ap.getUsedSkills()).map(s -> s.getName()).sorted()
            .collect(java.util.stream.Collectors.joining(";"));
        return ap.getStrength() + "/" + bits + "/"
            + (ap.getOldPlayerState() != null ? String.valueOf(ap.getOldPlayerState().getId()) : "-")
            + "/" + (skills.isEmpty() ? "-" : skills);
    }

    /** A private engine field, read without changing the engine (FieldModel has no getter for it). */
    @SuppressWarnings("unchecked")
    private static <T> T privateField(Object o, Class<?> cls, String name) {
        try {
            java.lang.reflect.Field f = cls.getDeclaredField(name);
            f.setAccessible(true);
            return (T) f.get(o);
        } catch (ReflectiveOperationException e) {
            throw new IllegalStateException(e);
        }
    }

    private static String sortedOrDash(java.util.stream.Stream<String> st) {
        String r = st.sorted().collect(java.util.stream.Collectors.joining(";"));
        return r.isEmpty() ? "-" : r;
    }

    /** FINISH_BACKLOG R2.1g1: FieldModel rules state, `/`-joined: ballMoving outOfBounds bits; trap
     *  doors, multi-block target indices, multi-block target squares, Trickster-blocked squares (each
     *  sorted, `;`-joined, `-` when empty); chomped as `chomper>chompee,chompee` (non-empty lists,
     *  chompees in list order, sorted by entry); per player with any, `index:cards+.../effects+...`.
     *  Must stay byte-identical with ffb-rust `state_hash.rs` `field_model_part`. */
    private static String fieldModelPart(Game game) {
        FieldModel fm = game.getFieldModel();
        java.util.function.Function<FieldCoordinate, String> xy = c -> c.getX() + "," + c.getY();
        Set<FieldCoordinate> mbc = privateField(fm, FieldModel.class, "multiBlockTargetCoordinates");
        Set<FieldCoordinate> tricks = privateField(fm, FieldModel.class, "blockedForTricksterCoordinates");
        java.util.Map<String, List<String>> chomped = privateField(fm, FieldModel.class, "chomped");
        String chomp = sortedOrDash(chomped.entrySet().stream().filter(e -> e.getValue() != null && !e.getValue().isEmpty())
            .map(e -> playerIndex(game, e.getKey()) + ">" + e.getValue().stream().map(id -> playerIndex(game, id))
                .collect(java.util.stream.Collectors.joining(","))));
        List<String> perPlayer = new ArrayList<>();
        for (Team team : new Team[] { game.getTeamHome(), game.getTeamAway() }) {
            if (team == null) continue;
            for (Player<?> p : team.getPlayers()) {
                String cards = java.util.Arrays.stream(fm.getCards(p)).map(c -> c.getName()).sorted()
                    .collect(java.util.stream.Collectors.joining("+"));
                String effects = java.util.Arrays.stream(fm.getCardEffects(p)).map(c -> c.getName()).sorted()
                    .collect(java.util.stream.Collectors.joining("+"));
                if (!cards.isEmpty() || !effects.isEmpty()) perPlayer.add(playerIndex(game, p.getId()) + ":" + cards + "/" + effects);
            }
        }
        return (fm.isBallMoving() ? "1" : "0") + (fm.isOutOfBounds() ? "1" : "0")
            + "/" + sortedOrDash(fm.getTrapDoors().stream().map(t -> xy.apply(t.getCoordinate())))
            + "/" + sortedOrDash(fm.getMultiBlockTargets().stream().map(id -> playerIndex(game, id)))
            + "/" + sortedOrDash(mbc.stream().filter(java.util.Objects::nonNull).map(xy))
            + "/" + sortedOrDash(tricks.stream().filter(java.util.Objects::nonNull).map(xy))
            + "/" + chomp
            + "/" + sortedOrDash(perPlayer.stream());
    }

    /** FINISH_BACKLOG R2.1g2: the FieldModel markers the client draws, `/`-joined, each list sorted and
     *  `;`-joined (`-` when empty): move squares `x,y:dodge:gfi`, pushback squares
     *  `x,y:Direction:selected locked homeChoice bits`, track numbers `x,y:n`, dice decorations
     *  `x,y:nrOfDice:BLOCKKIND` (`-` for no kind). Must stay byte-identical with ffb-rust
     *  `state_hash.rs` `field_markers_part`. */
    private static String fieldMarkersPart(FieldModel fm) {
        java.util.function.Function<FieldCoordinate, String> xy = c -> c == null ? "-" : c.getX() + "," + c.getY();
        return sortedOrDash(java.util.Arrays.stream(fm.getMoveSquares())
                .map(m -> xy.apply(m.getCoordinate()) + ":" + m.getMinimumRollDodge() + ":" + m.getMinimumRollGoForIt()))
            + "/" + sortedOrDash(java.util.Arrays.stream(fm.getPushbackSquares())
                .map(p -> xy.apply(p.getCoordinate()) + ":" + (p.getDirection() != null ? p.getDirection().getName() : "-") + ":"
                    + (p.isSelected() ? 1 : 0) + (p.isLocked() ? 1 : 0) + (p.isHomeChoice() ? 1 : 0)))
            + "/" + sortedOrDash(java.util.Arrays.stream(fm.getTrackNumbers())
                .map(t -> xy.apply(t.getCoordinate()) + ":" + t.getNumber()))
            + "/" + sortedOrDash(java.util.Arrays.stream(fm.getDiceDecorations())
                .map(d -> xy.apply(d.getCoordinate()) + ":" + d.getNrOfDice() + ":" + (d.getBlockKind() != null ? d.getBlockKind().name() : "-")));
    }

    /** FINISH_BACKLOG R2.1d: a team's cards (available / active / deactivated, by name), star-player
     *  position ids and prayers (by constant name), each sorted and `;`-joined (`-` when empty),
     *  the five lists `/`-joined. Must stay byte-identical with ffb-rust `state_hash.rs` `card_part`. */
    private static String cardPart(com.fumbbl.ffb.model.InducementSet set) {
        if (set == null) return "-/-/-/-/-";
        java.util.function.Function<java.util.stream.Stream<String>, String> join = st -> {
            String r = st.sorted().collect(java.util.stream.Collectors.joining(";"));
            return r.isEmpty() ? "-" : r;
        };
        return join.apply(java.util.Arrays.stream(set.getAvailableCards()).map(c -> c.getName()))
            + "/" + join.apply(java.util.Arrays.stream(set.getActiveCards()).map(c -> c.getName()))
            + "/" + join.apply(java.util.Arrays.stream(set.getDeactivatedCards()).map(c -> c.getName()))
            + "/" + join.apply(java.util.Arrays.stream(set.getStarPlayerPositionIds()))
            + "/" + join.apply(set.getPrayers().stream().map(p -> p.name()));
    }

    /** FINISH_BACKLOG R2.1b: a team's TeamResult, `:`-joined: score, fame, spectators, winnings,
     *  fanFactorModifier, dedicatedFansModifier, fanFactor, conceded, stalled, raisedDead, teamValue,
     *  pettyCashFromTvDiff, penaltyScore, pettyCashTransferred, pettyCashUsed, spirallingExpenses,
     *  badlyHurtSuffered, seriousInjurySuffered, ripSuffered, treasurySpentOnInducements.
     *  Must stay byte-identical with ffb-rust `state_hash.rs` `team_result_part`. */
    private static String teamResultPart(com.fumbbl.ffb.model.TeamResult tr) {
        if (tr == null) return "-";
        return tr.getScore() + ":" + tr.getFame() + ":" + tr.getSpectators() + ":" + tr.getWinnings()
            + ":" + tr.getFanFactorModifier() + ":" + tr.getDedicatedFansModifier() + ":" + tr.getFanFactor()
            + ":" + (tr.hasConceded() ? 1 : 0) + ":" + (tr.hasStalled() ? 1 : 0) + ":" + tr.getRaisedDead()
            + ":" + tr.getTeamValue() + ":" + tr.getPettyCashFromTvDiff() + ":" + tr.getPenaltyScore()
            + ":" + tr.getPettyCashTransferred() + ":" + tr.getPettyCashUsed() + ":" + tr.getSpirallingExpenses()
            + ":" + tr.getBadlyHurtSuffered() + ":" + tr.getSeriousInjurySuffered() + ":" + tr.getRipSuffered()
            + ":" + tr.getTreasurySpentOnInducements();
    }

    /** Per-team once-per-turn flags, fixed order: blitz, foul, hand-over, pass (the other TurnData
     *  flags are in `turnDataPart`). Must stay byte-identical with ffb-rust `state_hash.rs`. */
    private static String turnFlags(com.fumbbl.ffb.model.TurnData td) {
        if (td == null) return "0000";
        return (td.isBlitzUsed() ? "1" : "0")
             + (td.isFoulUsed() ? "1" : "0")
             + (td.isHandOverUsed() ? "1" : "0")
             + (td.isPassUsed() ? "1" : "0");
    }

    public static String stateString(Game game) {
        boolean homePlaying = game.isHomePlaying();
        int half = Math.max(1, game.getHalf());
        int turnHome = game.getTurnDataHome().getTurnNr();
        int turnAway = game.getTurnDataAway().getTurnNr();
        String active = homePlaying ? "home" : "away";
        int scoreHome = game.getGameResult().getScoreHome();
        int scoreAway = game.getGameResult().getScoreAway();
        FieldModel fm = game.getFieldModel();
        FieldCoordinate ball = fm.getBallCoordinate();
        int bx = ball != null ? ball.getX() : -1;
        int by = ball != null ? ball.getY() : -1;
        boolean inPlay = fm.isBallInPlay();
        List<String> playerParts = new ArrayList<>();
        addPlayersFromTeam(game, game.getTeamHome(), fm, playerParts, "h");
        addPlayersFromTeam(game, game.getTeamAway(), fm, playerParts, "a");
        playerParts.sort(null);
        StringBuilder sb = new StringBuilder();
        sb.append('h').append(half);
        sb.append('t').append(turnHome).append(turnAway);
        sb.append('a').append(active);
        sb.append('s').append(scoreHome).append(',').append(scoreAway);
        sb.append(" b").append(bx).append(',').append(by).append(',').append(inPlay ? "true" : "false");
        sb.append(" f").append(turnFlags(game.getTurnDataHome())).append(',').append(turnFlags(game.getTurnDataAway()));
        sb.append(" r").append(game.getTurnDataHome().getReRolls()).append(',').append(game.getTurnDataAway().getReRolls());
        // §Q1.3: apothecaries left (home,away) and the bomb square + moving flag. Must match state_hash.rs.
        sb.append(" o").append(game.getTurnDataHome().getApothecaries()).append(',').append(game.getTurnDataAway().getApothecaries());
        // R2.1a: the rest of each team's TurnData. Must match state_hash.rs turn_data_part.
        sb.append(" td").append(turnDataPart(game.getTurnDataHome())).append(',').append(turnDataPart(game.getTurnDataAway()));
        // R2.1b: each team's TeamResult. Must match state_hash.rs team_result_part.
        sb.append(" tr").append(teamResultPart(game.getGameResult().getTeamResultHome())).append(',').append(teamResultPart(game.getGameResult().getTeamResultAway()));
        // R2.1d: cards, star players, prayers. Must match state_hash.rs card_part.
        sb.append(" ic").append(cardPart(game.getTurnDataHome().getInducementSet())).append(',').append(cardPart(game.getTurnDataAway().getInducementSet()));
        // R2.1e: Game fields. Must match state_hash.rs game_part.
        sb.append(" g").append(gamePart(game));
        // R2.1f: the rest of the ActingPlayer. Must match state_hash.rs acting_rest_part.
        sb.append(" aq").append(actingRestPart(game.getActingPlayer()));
        // R2.1g1: FieldModel rules state. Must match state_hash.rs field_model_part.
        sb.append(" fm").append(fieldModelPart(game));
        // R2.1g2: FieldModel markers. Must match state_hash.rs field_markers_part.
        sb.append(" fx").append(fieldMarkersPart(fm));
        sb.append(" k").append(bombPart(fm));
        // §Q2.8: each team's turn InducementSet. Must match state_hash.rs inducement_part.
        sb.append(" i").append(inducementPart(game.getTurnDataHome().getInducementSet())).append(',').append(inducementPart(game.getTurnDataAway().getInducementSet()));
        sb.append(" ap").append(actingPlayerPart(game));
        sb.append(" w").append(game.getFieldModel().getWeather() != null ? game.getFieldModel().getWeather().getName() : "-");
        sb.append(" tm").append(game.getTurnMode() != null ? game.getTurnMode().getName() : "-");
        sb.append(" p");
        for (int i = 0; i < playerParts.size(); i++) {
            if (i > 0) sb.append('|');
            sb.append(playerParts.get(i));
        }
        return sb.toString();
    }

    // ── State hash (FNV-1a 64-bit — must match ffb-rust/crates/ffb-sim/src/parity_log.rs) ──

    public static String stateHash(Game game) {
        boolean homePlaying = game.isHomePlaying();
        int half = Math.max(1, game.getHalf());
        int turnHome = game.getTurnDataHome().getTurnNr();
        int turnAway = game.getTurnDataAway().getTurnNr();
        String active = homePlaying ? "home" : "away";
        int scoreHome = game.getGameResult().getScoreHome();
        int scoreAway = game.getGameResult().getScoreAway();

        FieldModel fm = game.getFieldModel();
        FieldCoordinate ball = fm.getBallCoordinate();
        int bx = ball != null ? ball.getX() : -1;
        int by = ball != null ? ball.getY() : -1;
        int inPlay = fm.isBallInPlay() ? 1 : 0;

        List<String> playerParts = new ArrayList<>();
        addPlayersFromTeam(game, game.getTeamHome(), fm, playerParts, "h");
        addPlayersFromTeam(game, game.getTeamAway(), fm, playerParts, "a");
        playerParts.sort(null);

        StringBuilder sb = new StringBuilder();
        sb.append('h').append(half);
        sb.append('t').append(turnHome).append(turnAway);
        sb.append('a').append(active);
        sb.append('s').append(scoreHome).append(',').append(scoreAway);
        sb.append(" b").append(bx).append(',').append(by).append(',').append(inPlay == 1 ? "true" : "false");
        sb.append(" f").append(turnFlags(game.getTurnDataHome())).append(',').append(turnFlags(game.getTurnDataAway()));
        sb.append(" r").append(game.getTurnDataHome().getReRolls()).append(',').append(game.getTurnDataAway().getReRolls());
        // §Q1.3: apothecaries left (home,away) and the bomb square + moving flag. Must match state_hash.rs.
        sb.append(" o").append(game.getTurnDataHome().getApothecaries()).append(',').append(game.getTurnDataAway().getApothecaries());
        // R2.1a: the rest of each team's TurnData. Must match state_hash.rs turn_data_part.
        sb.append(" td").append(turnDataPart(game.getTurnDataHome())).append(',').append(turnDataPart(game.getTurnDataAway()));
        // R2.1b: each team's TeamResult. Must match state_hash.rs team_result_part.
        sb.append(" tr").append(teamResultPart(game.getGameResult().getTeamResultHome())).append(',').append(teamResultPart(game.getGameResult().getTeamResultAway()));
        // R2.1d: cards, star players, prayers. Must match state_hash.rs card_part.
        sb.append(" ic").append(cardPart(game.getTurnDataHome().getInducementSet())).append(',').append(cardPart(game.getTurnDataAway().getInducementSet()));
        // R2.1e: Game fields. Must match state_hash.rs game_part.
        sb.append(" g").append(gamePart(game));
        // R2.1f: the rest of the ActingPlayer. Must match state_hash.rs acting_rest_part.
        sb.append(" aq").append(actingRestPart(game.getActingPlayer()));
        // R2.1g1: FieldModel rules state. Must match state_hash.rs field_model_part.
        sb.append(" fm").append(fieldModelPart(game));
        // R2.1g2: FieldModel markers. Must match state_hash.rs field_markers_part.
        sb.append(" fx").append(fieldMarkersPart(fm));
        sb.append(" k").append(bombPart(fm));
        // §Q2.8: each team's turn InducementSet. Must match state_hash.rs inducement_part.
        sb.append(" i").append(inducementPart(game.getTurnDataHome().getInducementSet())).append(',').append(inducementPart(game.getTurnDataAway().getInducementSet()));
        sb.append(" ap").append(actingPlayerPart(game));
        sb.append(" w").append(game.getFieldModel().getWeather() != null ? game.getFieldModel().getWeather().getName() : "-");
        sb.append(" tm").append(game.getTurnMode() != null ? game.getTurnMode().getName() : "-");
        sb.append(" p");
        for (int i = 0; i < playerParts.size(); i++) {
            if (i > 0) sb.append('|');
            sb.append(playerParts.get(i));
        }

        String canonical = sb.toString();
        long hash = fnv1a64(canonical.getBytes(StandardCharsets.UTF_8));
        return String.format("%016x", hash);
    }

    /** `h03,2` — the acting player's index in the same ordering addPlayersFromTeam uses (sorted by
     *  squad number, the whole roster) plus its spent movement; `-` when nobody is activated.
     *  Must stay byte-identical with ffb-rust `state_hash.rs::acting_player_part`. */
    private static String actingPlayerPart(Game game) {
        ActingPlayer actingPlayer = game.getActingPlayer();
        String pid = (actingPlayer != null) ? actingPlayer.getPlayerId() : null;
        if (pid == null || pid.isEmpty()) return "-";
        int currentMove = actingPlayer.getCurrentMove();
        Team[] teams = { game.getTeamHome(), game.getTeamAway() };
        String[] prefixes = { "h", "a" };
        for (int t = 0; t < 2; t++) {
            if (teams[t] == null) continue;
            List<Player<?>> players = new ArrayList<>(java.util.Arrays.asList(teams[t].getPlayers()));
            players.sort(java.util.Comparator.comparingInt(Player::getNr));
            for (int i = 0; i < players.size(); i++) {
                if (pid.equals(players.get(i).getId())) {
                    return String.format("%s%02d,%d", prefixes[t], i, currentMove) + actingDetail(actingPlayer);
                }
            }
        }
        return "?," + currentMove + actingDetail(actingPlayer);
    }

    /** §Q2.6: under --coverage-bias the multi-block die is the LAST one rolled (bb2025 Properties
     *  dialogs only -- Rust auto-selects die 0 where it shows no dialog); 0 otherwise.
     *  Mirrors random_agent.rs::last_block_die_index. */
    private static int lastDieUnderCoverageBias(int[] blockRoll) {
        if (com.fumbbl.ffb.ai.parity.heuristic.HeuristicDriver.COVERAGE_BIAS <= 0.0f || blockRoll == null) return 0;
        return Math.max(0, blockRoll.length - 1);
    }

    /** §Q1.3: `x,y,moving` of the bomb, `-` when there is none. Must match state_hash.rs::bomb_part. */
    private static String bombPart(FieldModel fm) {
        FieldCoordinate bomb = fm.getBombCoordinate();
        if (bomb == null) return "-";
        return bomb.getX() + "," + bomb.getY() + "," + (fm.isBombMoving() ? "true" : "false");
    }

    /** §Q1.3: `,<action>,<flags>` — the declared PlayerAction name (or `-`) and ten activation flags as
     *  0/1: blocked, passed, fouled, moved, fed, goingForIt, standingUp, bloodLust, animosity, jumping.
     *  Must stay byte-identical with ffb-rust `state_hash.rs::acting_detail`. */
    private static String actingDetail(ActingPlayer ap) {
        PlayerAction action = ap.getPlayerAction();
        boolean[] f = { ap.hasBlocked(), ap.hasPassed(), ap.hasFouled(), ap.hasMoved(), ap.hasFed(),
            ap.isGoingForIt(), ap.isStandingUp(), ap.isSufferingBloodLust(), ap.isSufferingAnimosity(),
            ap.isJumping() };
        StringBuilder sb = new StringBuilder(",").append(action != null ? action.getName() : "-").append(',');
        for (boolean b : f) sb.append(b ? '1' : '0');
        return sb.toString();
    }

    private static void addPlayersFromTeam(Game game, Team team, FieldModel fm, List<String> out, String prefix) {
        if (team == null) return;
        List<Player<?>> players = new ArrayList<>(java.util.Arrays.asList(team.getPlayers()));
        players.sort(java.util.Comparator.comparingInt(Player::getNr));
        // EVERY player on the roster (the hash used to stop at the first 11 and was blind to a
        // 16-player squad's bench -- see ffb-rust state_hash.rs::collect_player_parts).
        for (int i = 0; i < players.size(); i++) {
            Player<?> p = players.get(i);
            PlayerState ps = fm.getPlayerState(p);
            FieldCoordinate coord = fm.getPlayerCoordinate(p);
            boolean onPitch = coord != null && coord.getX() >= 0 && coord.getX() <= 25
                                             && coord.getY() >= 0 && coord.getY() <= 14;
            int x = onPitch ? coord.getX() : -1;
            int y = onPitch ? coord.getY() : -1;
            String state = playerStateStr(ps);
            // Effective stats (base + temporary modifiers). Must stay byte-identical with
            // ffb-rust `state_hash.rs::collect_player_parts`.
            // Trailing ACTIVE bit: the hash was blind to it, and it decides whether a player can
            // be activated at all — several re-activation/lost-deactivation bugs stayed invisible
            // for whole games (thrown players re-acting, bomb catchers retired for the half).
            int activeBit = (ps != null && ps.isActive()) ? 1 : 0;
            // §Q1.3: the full PlayerState id (every flag -- rooted, confused, hypnotised, used Pro,
            // ... -- and the exact off-pitch state, which the label folds into "Reserve") and the
            // effective PA. Must stay byte-identical with state_hash.rs::collect_player_parts.
            int psId = (ps != null) ? ps.getId() : 0;
            // §Q1.3: the player's game-result counters (td/cmp/cas/int/defl/land/blk/foul/rush/pass/awards).
            // TeamResult.getPlayerResult creates a zero result when absent -- harmless, toJsonValue
            // already does the same for every rostered player. Rust reads a missing result as zeros.
            com.fumbbl.ffb.model.PlayerResult pr = (game != null) ? game.getGameResult().getPlayerResult(p) : null;
            String res = (pr == null) ? "0/0/0/0/0/0/0/0/0/0/0" : String.format("%d/%d/%d/%d/%d/%d/%d/%d/%d/%d/%d",
                pr.getTouchdowns(), pr.getCompletions(), pr.getCasualties(), pr.getInterceptions(),
                pr.getDeflections(), pr.getLandings(), pr.getBlocks(), pr.getFouls(), pr.getRushing(),
                pr.getPassing(), pr.getPlayerAwards());
            // §Q1.3: number of temporarily granted skills (prayers, Wisdom, cards, ...). Java exposes
            // only the merged list publicly: with-duplicates size minus the permanent skills.
            int tempSkills = p.getSkillsIncludingTemporaryOnesWithDuplicates().size() - p.getSkills().length;
            // R2.1c: the rest of the PlayerResult (turns played, current SPP, serious injury and its
            // decay by name, send-to-box reason / turn / half, defecting, used secret weapon).
            // sendToBoxByPlayerId is left out: player ids differ between the engines.
            String more = (pr == null) ? "0/0/-/-/-/0/0/0/0" : pr.getTurnsPlayed() + "/" + pr.getCurrentSpps()
                + "/" + (pr.getSeriousInjury() != null ? pr.getSeriousInjury().getName() : "-")
                + "/" + (pr.getSeriousInjuryDecay() != null ? pr.getSeriousInjuryDecay().getName() : "-")
                + "/" + (pr.getSendToBoxReason() != null ? pr.getSendToBoxReason().getName() : "-")
                + "/" + pr.getSendToBoxTurn() + "/" + pr.getSendToBoxHalf()
                + "/" + (pr.isDefecting() ? 1 : 0) + "/" + (pr.hasUsedSecretWeapon() ? 1 : 0);
            out.add(String.format("%s%02d:%d,%d,%s,%d/%d/%d/%d,%d,%d,%d,%s,t%d,r%s,k%s", prefix, i, x, y, state,
                p.getMovementWithModifiers(), p.getStrengthWithModifiers(),
                p.getAgilityWithModifiers(), p.getArmourWithModifiers(), activeBit,
                psId, p.getPassingWithModifiers(), res, tempSkills, more, playerSkillPart(p)));
        }
    }

    /** FINISH_BACKLOG R2.1h: a player's permanent skills (getSkills, duplicates kept), used skills
     *  (RosterPlayer.usedSkills, no getter: read by reflection), lasting injuries, recovering injury
     *  and enhancement sources, each by name, sorted, `;`-joined (`-` when empty), `/`-joined.
     *  Must stay byte-identical with ffb-rust `state_hash.rs` `player_skill_part`. */
    private static String playerSkillPart(Player<?> p) {
        java.util.function.Function<java.util.stream.Stream<String>, String> join = st -> {
            String r = st.sorted().collect(java.util.stream.Collectors.joining(";"));
            return r.isEmpty() ? "-" : r;
        };
        Set<com.fumbbl.ffb.model.skill.Skill> used = (p instanceof com.fumbbl.ffb.model.RosterPlayer)
            ? privateField(p, com.fumbbl.ffb.model.RosterPlayer.class, "usedSkills") : new HashSet<>();
        return join.apply(java.util.Arrays.stream(p.getSkills()).map(s -> s.getName()))
            + "/" + join.apply(used.stream().map(s -> s.getName()))
            + "/" + join.apply(java.util.Arrays.stream(p.getLastingInjuries()).map(s -> s == null ? "null" : s.getName()))
            + "/" + (p.getRecoveringInjury() != null ? p.getRecoveringInjury().getName() : "-")
            + "/" + join.apply(p.getEnhancementSources().stream());
    }

    private static String playerStateStr(PlayerState ps) {
        if (ps == null) return "Reserve";
        switch (ps.getBase()) {
            case PlayerState.STANDING:       return "Standing";
            case PlayerState.MOVING:         return "Moving";
            case PlayerState.PRONE:          return "Prone";
            case PlayerState.STUNNED:        return "Stunned";
            case PlayerState.KNOCKED_OUT:    return "Ko";
            // The three casualty states used to collapse to one "Injured" label, so the compared
            // hash could not tell a DEAD player from a bruised one. Must stay in lockstep with
            // ffb-rust `crates/ffb-model/src/util/state_hash.rs::player_state_str`.
            case PlayerState.BADLY_HURT:     return "Bh";
            case PlayerState.SERIOUS_INJURY: return "Si";
            case PlayerState.RIP:            return "Rip";
            case PlayerState.RESERVE:        return "Reserve";
            default:                         return "Reserve";
        }
    }

    /** §Q2.8: {@code name:value:uses;...} of an InducementSet, sorted by name; {@code -} when empty. */
    static String inducementPart(com.fumbbl.ffb.model.InducementSet set) {
        List<String> parts = new ArrayList<>();
        if (set != null) {
            for (com.fumbbl.ffb.inducement.Inducement ind : set.getInducements()) {
                parts.add(ind.getType().getName() + ":" + ind.getValue() + ":" + ind.getUses());
            }
        }
        if (parts.isEmpty()) {
            return "-";
        }
        parts.sort(null);
        return String.join(";", parts);
    }

    static long fnv1a64(byte[] data) {
        long hash = 0xcbf29ce484222325L;
        for (byte b : data) {
            hash ^= Byte.toUnsignedLong(b);
            hash *= 1099511628211L;
        }
        return hash;
    }

    // ── Concrete action dispatch ─────────────────────────────────────────────────

    /**
     * Tier 3, phase 2: the acting player was selected with a declared action; send the
     * concrete command for it (AGENT_CONTRACT.md §8). Stage A covers Move/stand-up only;
     * Stage B adds Block, Blitz, Pass, HandOver, Foul.
     */
    private void sendConcreteAction(Game game, GameState gameState) {
        ActingPlayer ap = game.getActingPlayer();
        String pid = ap.getPlayerId();
        PlayerAction pa = ap.getPlayerAction();
        if (DEBUG) System.err.println("JAVA_P2 pid=" + pid + " action=" + pa + " si=" + stepIndex);
        if (pa == null) {
            MatchRunner.inject(gameState, new ClientCommandActingPlayer(null, null, false));
            return;
        }
        switch (pa) {
            case MOVE:
            case STAND_UP:
                sendMoveAction(game, gameState, pid);
                break;
            case BLOCK:
            // bb2025 declared block alternatives: the same block command, with the flag the
            // declared action names (sendBlockAction -> blockCommand). BACKLOG §K.
            case STAB:
            case CHAINSAW:
            case PROJECTILE_VOMIT:
            case BREATHE_FIRE:
                sendBlockAction(game, gameState, pid);
                break;
            // bb2016 GAZE (BACKLOG §K / E17): the client's ActingPlayer(GAZE) + CLIENT_GAZE.
            case GAZE:
            case GAZE_MOVE:
                sendGazeAction(game, gameState, pid);
                break;
            case BLITZ:
            case BLITZ_MOVE:
            case BLITZ_SELECT:
            case STAND_UP_BLITZ: {
                // BB2016 has no SELECT_BLITZ_TARGET step. Drive the bb2016 3-command blitz: the
                // folded Rust agent blitzes an ADJACENT target (no pre-move), so send a 0-square
                // CLIENT_BLITZ_MOVE (enter the blitz in place) then CLIENT_BLOCK(target). The target
                // is picked with the SAME adjacent/coord-sorted/actionRng logic as the folded agent
                // (pickBlockTarget), matching the RNG order (player, action, target).
                if (isBb2016(game)) {
                    FieldCoordinate bcoord = playerCoordinate(game, pid);
                    if (!bb2016BlitzMoveSent) {
                        bb2016BlitzMoveSent = true;
                        FieldCoordinate cmdFrom = game.isHomePlaying() ? bcoord : bcoord.transform();
                        MatchRunner.inject(gameState, new com.fumbbl.ffb.net.commands.ClientCommandBlitzMove(
                            pid, cmdFrom, new FieldCoordinate[]{}));
                    } else if (activation != null && heuristicTarget != null) {
                        // Same reason as sendBlockAction: the heuristic CHOSE this victim when it
                        // declared the blitz. Re-picking here both ignores that choice and spends
                        // an actionRng draw the Rust side does not spend -- bb2016 was the one
                        // edition still doing it, because its blitz is the 3-command form and goes
                        // through this arm rather than SELECT_BLITZ_TARGET.
                        MatchRunner.inject(gameState, new ClientCommandBlock(
                            pid, heuristicTarget, false, false, false, false, false));
                    } else {
                        Player<?> btarget = pickBlockTarget(game, pid);
                        if (btarget == null) {
                            MatchRunner.inject(gameState, new ClientCommandActingPlayer(null, null, false));
                        } else {
                            MatchRunner.inject(gameState, new ClientCommandBlock(
                                pid, btarget.getId(), false, false, false, false, false));
                        }
                    }
                    break;
                }
                // Blitz block: the target was already chosen at SELECT_BLITZ_TARGET (which
                // consumed the actionRng pick); CLIENT_BLOCK with a targetSelectionState
                // dispatches as BLITZ. After the block, end the activation with CONFIRM.
                com.fumbbl.ffb.model.TargetSelectionState tss = game.getFieldModel().getTargetSelectionState();
                // The selected victim must still be ON THE PITCH -- Rust's BlitzTarget arm checks
                // `on_pitch` the same way. A Primal Savagery lash-out can knock the blitz target
                // out after it was selected (chaos_dwarf v slann_fumbbl bb2020 seed 2: Glotl Stop KOs
                // home9, the selection stays), and the block was then sent at a player in the KO
                // box -- the engine pushed him from the dugout and crowd-surfed him to a casualty.
                FieldCoordinate tssCoord = (tss != null && tss.getSelectedPlayerId() != null)
                    ? playerCoordinate(game, tss.getSelectedPlayerId()) : null;
                boolean tssOnPitch = tssCoord != null && !tssCoord.isBoxCoordinate();
                if (!blitzBlockSent && tss != null && tss.getSelectedPlayerId() != null && tssOnPitch) {
                    blitzBlockSent = true;
                    if (activation != null && activation.plan() != null) {
                        activation.markFired();
                    }
                    if (DEBUG) System.err.println("JAVA_BLITZ_BLOCK pid=" + pid + " def=" + tss.getSelectedPlayerId());
                    // BACKLOG §M 2b(e), zero draws, every agent mode, mirrored by
                    // legal_actions::gored_blitz_block_action (answer to Rust's BlitzBlockSkill
                    // prompt): an unused canAddBlockDie skill (Gored by the Bull) goes out as the
                    // client's CLIENT_USE_SKILL (BlitzLogicModule) exactly when it adds the die.
                    com.fumbbl.ffb.model.skill.Skill gored = goredBlitzBlockSkill(game, ap, tss);
                    if (gored != null) {
                        MatchRunner.inject(gameState, new com.fumbbl.ffb.net.commands.ClientCommandUseSkill(
                            gored, true, pid, null, false));
                        break;
                    }
                    MatchRunner.inject(gameState, new ClientCommandBlock(
                        pid, tss.getSelectedPlayerId(), false, false, false, false, false));
                } else if (activation != null) {
                    // A blitz is the ONE plan with something legitimate left after its terminal
                    // action: `replay_plan` returns Replan for a fired blitz precisely so the
                    // blitzer spends his remaining movement. Confirming here ends the activation a
                    // move early, which is what seed 1 step 11 was.
                    sendMoveAction(game, gameState, pid);
                } else {
                    if (DEBUG) System.err.println("JAVA_BLITZ_END pid=" + pid + " sent=" + blitzBlockSent);
                    MatchRunner.inject(gameState, new com.fumbbl.ffb.net.commands.ClientCommandConfirm());
                }
                break;
            }
            case FOUL:
            case FOUL_MOVE:
                sendFoulAction(game, gameState, pid);
                break;
            case PASS_MOVE:
            case HAND_OVER_MOVE:
                // The MOVE variant of a ball action exists to buy a MOVEMENT PHASE before the
                // throw or the give -- that is the whole reason `moveVariant` declares it. Sending
                // the ball straight away here threw that phase away: the heuristic ran its carrier
                // up to a chosen square, and the harness gave the ball from wherever he already
                // stood (bb2025 seed 2 step 49: the plan was byte-identical to Rust's, path
                // [(12,5), (13,6), (13,7)] from (11,4), and Rust walked it while Java gave from
                // (11,4) and never moved). The move path replays that plan and `MoveReplay` fires
                // the terminal itself once the run-up is spent.
                //
                // Only for the heuristic: the random contract declares the IMMEDIATE forms
                // (HAND_OVER / PASS), which still land in the arms below, so its byte-matched
                // stream is untouched.
                if (activation != null) {
                    sendMoveAction(game, gameState, pid);
                    break;
                }
                sendBallAction(game, gameState, pid, pa);
                break;
            case PASS:
            case THROW_BOMB:
            case HAIL_MARY_PASS:
                sendPassAction(game, gameState, pid);
                break;
            case MULTIPLE_BLOCK:
                // bb2016 (R3.1): the declaration is followed by an ordinary CLIENT_BLOCK
                // (StepInitSelecting.java:152-160 dispatches BLOCK); the second target comes at
                // the INIT_BLOCKING arm. bb2020 / bb2025 send both targets at once.
                if (isBb2016(game)) {
                    sendBlockAction(game, gameState, pid);
                } else {
                    sendSynchronousMultiBlock(game, gameState, pid);
                }
                break;
            case HAND_OVER:
                sendHandOverAction(game, gameState, pid);
                break;
            case SECURE_THE_BALL: {
                // R3.2h (only reached under --coverage-bias, see isHandledActingAction): walk to the
                // ball; random_agent.rs / heuristic_agent.rs answer the first Move prompt the same.
                List<FieldCoordinate> stb = secureTheBallPath(game, pid);
                if (stb.isEmpty()) {
                    MatchRunner.inject(gameState, new ClientCommandActingPlayer(null, null, false));
                } else {
                    sendPath(game, gameState, pid, playerCoordinate(game, pid), stb);
                }
                break;
            }
            case THROW_TEAM_MATE:
            case THROW_TEAM_MATE_MOVE:
            // A kick uses the same declaration command and the same candidate rule: every
            // edition's TtmMechanic.canBeKicked is canBeThrown() plus STANDING (plus not-rooted and
            // own-team), which is exactly what sendThrowTeamMateAction already computes.
            case KICK_TEAM_MATE:
            case KICK_TEAM_MATE_MOVE:
                sendThrowTeamMateAction(game, gameState, pid);
                break;
            default:
                System.err.println("UNHANDLED_ACTING_ACTION: " + pa + " pid=" + pid + " — deselecting");
                MatchRunner.inject(gameState, new ClientCommandActingPlayer(null, null, false));
                break;
        }
    }

    /**
     * Blitz target selection (SELECT_BLITZ_TARGET step): same candidate computation and
     * actionRng pick as a block target — this is where Rust's compute_follow_up(Blitz)
     * BLOCK_PICK call maps to. Injects CLIENT_TARGET_SELECTED, which makes
     * StepSelectBlitzTargetEnd consume the team blitz (setBlitzUsed).
     */
    /**
     * BACKLOG §M — Frenzied Rush / Slashing Nails. The client offers FRENZIED_RUSH /
     * SLASHING_NAILS from the blitz-target dialog as a CLIENT_USE_SKILL sent BEFORE the target;
     * StepSelectBlitzTarget stores it as usedSkill (SKIP_STEP, the dialog stays up) and applies it
     * on the selection. Mirrors Rust's `AgentPrompt::BlitzTarget.gain_skill` rule exactly: when a
     * target is about to be selected, the waiting step has no usedSkill yet, and the acting player
     * has an unused canGainFrenzyForBlitz (else canGainClawsForBlitz) skill, send it and return.
     * Zero draws; the harness comes straight back to this dialog and sends the target.
     */
    private boolean sendBlitzGainSkill(Game game, GameState gameState, String pid) {
        IStep cur = gameState.getCurrentStep();
        if (!(cur instanceof com.fumbbl.ffb.server.step.AbstractStep)) {
            return false;
        }
        com.eclipsesource.json.JsonValue used =
            ((com.fumbbl.ffb.server.step.AbstractStep) cur).toJsonValue().get("skill");
        if (used != null && !used.isNull()) {
            return false;
        }
        Player<?> p = game.getPlayerById(pid);
        if (p == null) {
            return false;
        }
        java.util.Optional<com.fumbbl.ffb.model.skill.Skill> skill =
            com.fumbbl.ffb.util.UtilCards.getUnusedSkillWithProperty(p,
                com.fumbbl.ffb.model.property.NamedProperties.canGainFrenzyForBlitz);
        if (!skill.isPresent()) {
            skill = com.fumbbl.ffb.util.UtilCards.getUnusedSkillWithProperty(p,
                com.fumbbl.ffb.model.property.NamedProperties.canGainClawsForBlitz);
        }
        if (!skill.isPresent()) {
            return false;
        }
        if (DEBUG) System.err.println("JAVA_BLITZ_GAIN_SKILL pid=" + pid + " skill="
            + skill.get().getName());
        MatchRunner.inject(gameState, new com.fumbbl.ffb.net.commands.ClientCommandUseSkill(
            skill.get(), true, pid, null, false));
        return true;
    }

    /**
     * BACKLOG §M 2b(e): the blitzer's unused canAddBlockDie skill (Gored by the Bull) when using
     * it at the blitz block ADDS the die -- the engine's own condition in StepInitSelecting's
     * CLIENT_USE_SKILL arm (decoration 1|2 dice, or 3 when the defender has an unused
     * canMoveBeforeBeingBlocked skill, on an adjacent target) -- and the blitzer is not standing
     * up; else null (the plain CLIENT_BLOCK). Zero draws. Mirrors
     * legal_actions::gored_blitz_block_action.
     */
    private static com.fumbbl.ffb.model.skill.Skill goredBlitzBlockSkill(Game game, ActingPlayer ap,
            com.fumbbl.ffb.model.TargetSelectionState tss) {
        if (isBb2016(game) || ap == null || ap.getPlayer() == null || ap.isStandingUp()) {
            return null;
        }
        com.fumbbl.ffb.model.skill.Skill gored = com.fumbbl.ffb.util.UtilCards.getUnusedSkillWithProperty(ap,
            com.fumbbl.ffb.model.property.NamedProperties.canAddBlockDie);
        if (gored == null) {
            return null;
        }
        Player<?> defender = game.getPlayerById(tss.getSelectedPlayerId());
        FieldCoordinate tc = defender == null ? null : game.getFieldModel().getPlayerCoordinate(defender);
        FieldCoordinate pc = game.getFieldModel().getPlayerCoordinate(ap.getPlayer());
        if (tc == null || pc == null || !tc.isAdjacent(pc)) {
            return null;
        }
        com.fumbbl.ffb.DiceDecoration dd = game.getFieldModel().getDiceDecoration(tc);
        boolean opponentCanMove = com.fumbbl.ffb.util.UtilCards.hasUnusedSkillWithProperty(defender,
            com.fumbbl.ffb.model.property.NamedProperties.canMoveBeforeBeingBlocked);
        if (dd == null) {
            return null;
        }
        int n = dd.getNrOfDice();
        return (n == 1 || n == 2 || (n == 3 && opponentCanMove)) ? gored : null;
    }

    private void sendBlitzTargetSelection(Game game, GameState gameState) {
        ActingPlayer ap = game.getActingPlayer();
        String pid = (ap != null) ? ap.getPlayerId() : null;
        // A blitz declared by the ACTIVATION already chose its victim: Rust's BlitzTarget arm
        // consults the plan first and returns that victim WITHOUT sampling. Re-scoring here would
        // both risk a different victim and spend a sampler draw the Rust side does not spend --
        // which desynchronises everything downstream, not just this choice.
        if (pid != null && activation != null && activation.plan() != null
            && activation.plan().kind
                == com.fumbbl.ffb.ai.parity.heuristic.MoveReplay.Kind.BLITZ
            && pid.equals(activation.plan().player)
            && activation.plan().target != null) {
            Player<?> victim = game.getPlayerById(activation.plan().target);
            FieldCoordinate vc = (victim != null)
                ? game.getFieldModel().getPlayerCoordinate(victim) : null;
            // Rust checks the victim is still ON THE PITCH before replaying him; if he is gone the
            // arm falls through to its scored enumeration.
            if (vc != null && com.fumbbl.ffb.ai.parity.heuristic.Features.onPitch(vc.getX(),
                    vc.getY())) {
                if (sendBlitzGainSkill(game, gameState, pid)) {
                    return;
                }
                MatchRunner.inject(gameState,
                    new com.fumbbl.ffb.net.commands.ClientCommandTargetSelected(
                        activation.plan().target));
                return;
            }
        }
        // The heuristic agent SCORES the blitz target (Rust `AgentPrompt::BlitzTarget`, T = 0.15)
        // when the `blitztarget` class is on. It must NOT fall through to pickBlockTarget, which
        // would spend an actionRng draw the Rust side does not spend in that configuration.
        if (pid != null && heuristic != null
            && heuristic.handles(com.fumbbl.ffb.ai.parity.heuristic.PromptClass.BLITZ_TARGET)) {
            java.util.List<String> candidates = new ArrayList<>();
            for (Player<?> op : blockTargetCandidates(game, pid)) {
                candidates.add(op.getId());
            }
            if (!candidates.isEmpty() && sendBlitzGainSkill(game, gameState, pid)) {
                return;
            }
            String chosen = heuristic.blitzTarget(game, pid, candidates);
            if (chosen == null) {
                MatchRunner.inject(gameState, new ClientCommandEndTurn(game.getTurnMode(), null));
            } else {
                MatchRunner.inject(gameState,
                    new com.fumbbl.ffb.net.commands.ClientCommandTargetSelected(chosen));
            }
            return;
        }
        Player<?> blockTarget = (pid != null) ? pickBlockTarget(game, pid) : null;
        if (blockTarget == null) {
            System.err.println("BLITZ_TARGET_NONE pid=" + pid + " — ending turn for acting player");
            MatchRunner.inject(gameState, new ClientCommandEndTurn(game.getTurnMode(), null));
            return;
        }
        if (DEBUG) System.err.println("JAVA_BLITZ_TARGET pid=" + pid + " target=" + blockTarget.getId());
        MatchRunner.inject(gameState,
            new com.fumbbl.ffb.net.commands.ClientCommandTargetSelected(blockTarget.getId()));
    }

    /**
     * Block / blitz-block target: adjacent opponents whose state base is STANDING or
     * MOVING (mirrors Rust PlayerState::can_be_blocked — note: NOT hasTackleZones, no
     * confused check), coordinate-sorted, 1 actionRng pick (AGENT_CONTRACT.md §3/§6).
     */
    /**
     * The candidate list {@link #pickBlockTarget} draws from, WITHOUT drawing: adjacent opponents
     * whose state base is STANDING or MOVING, in coordinate order. Extracted so the heuristic
     * agent can score the same list without spending an actionRng draw on it.
     */
    private List<Player<?>> blockTargetCandidates(Game game, String playerId) {
        FieldModel fm = game.getFieldModel();
        FieldCoordinate coord = playerCoordinate(game, playerId);
        List<Player<?>> targets = new ArrayList<>();
        if (coord == null) {
            return targets;
        }
        Team opponent = game.isHomePlaying() ? game.getTeamAway() : game.getTeamHome();
        for (Player<?> op : opponent.getPlayers()) {
            FieldCoordinate oc = fm.getPlayerCoordinate(op);
            PlayerState ops = fm.getPlayerState(op);
            if (oc == null || ops == null) continue;
            int base = ops.getBase();
            if ((base == PlayerState.STANDING || base == PlayerState.MOVING)
                    && isAdjacentCoord(coord, oc)) {
                targets.add(op);
            }
        }
        sortPlayersByCoordinate(targets, fm);
        return targets;
    }

    private Player<?> pickBlockTarget(Game game, String playerId) {
        FieldModel fm = game.getFieldModel();
        List<Player<?>> targets = blockTargetCandidates(game, playerId);
        if (targets.isEmpty()) return null;
        int idx = (int) Long.remainderUnsigned(actionRng.nextLong(), targets.size());
        if (DEBUG) System.err.println("JAVA_BLOCK_PICK pid=" + playerId + " N=" + targets.size() + " idx=" + idx + " def=" + targets.get(idx).getId());
        return targets.get(idx);
    }

    private void sendBlockAction(Game game, GameState gameState, String playerId) {
        // The heuristic already CHOSE the victim when it declared the block; re-picking here would
        // both ignore that choice and spend an actionRng draw the Rust side does not spend. This
        // is what step 8 of seed 1 was: the same declaration on both sides, a different defender.
        if (activation != null && heuristicTarget != null) {
            multiBlockFirstDefenderId = heuristicTarget;
            MatchRunner.inject(gameState, blockCommand(game, playerId, heuristicTarget));
            return;
        }
        Player<?> target = pickBlockTarget(game, playerId);
        if (target == null) {
            MatchRunner.inject(gameState, new ClientCommandActingPlayer(null, null, false));
            return;
        }
        multiBlockFirstDefenderId = target.getId();
        MatchRunner.inject(gameState, blockCommand(game, playerId, target.getId()));
    }

    /**
     * R3.1: the first defender of the last block this harness sent, read by the INIT_BLOCKING arm
     * when a bb2016 Multiple Block asks for its second target (StepEndBlocking clears the game's
     * defender before re-pushing the Block sequence). Rust: AgentPrompt::BlockTarget's
     * multi_block_defender_id, set by the step.
     */
    private String multiBlockFirstDefenderId;

    /**
     * R3.3b: the players chosen for a coverage-bias Solid Defence and the squares they stood on
     * ({playerId, FieldCoordinate}, server coordinates); each is set up there again before the
     * turn ends. Mirrors random_agent.rs solid_defence_squares.
     */
    private final List<Object[]> solidDefenceSquares = new ArrayList<>();
    /** R3.3g: the coverage-bias Perfect Defence / bb2020 Solid Defence move was made this kick-off. */
    private boolean defenceMoved = false;

    /** Clear the PLAYER_CHOICE dialog once this answer is injected (R3.3b, Solid Defence). */
    private boolean clearPlayerChoiceAfterAnswer;

    /**
     * R3.1: a bb2016 Multiple Block's second target -- the first coordinate-sorted block candidate
     * other than the first defender, NO actionRng draw; none deselects. Rust:
     * RandomAgent::second_multi_block_target (all three Rust agents).
     */
    private void sendSecondMultiBlockTarget(Game game, GameState gameState, String playerId) {
        for (Player<?> candidate : blockTargetCandidates(game, playerId)) {
            if (!candidate.getId().equals(multiBlockFirstDefenderId)) {
                MatchRunner.inject(gameState, blockCommand(game, playerId, candidate.getId()));
                return;
            }
        }
        MatchRunner.inject(gameState, new ClientCommandActingPlayer(null, null, false));
    }

    /**
     * Hypnotic Gaze victim (BACKLOG §K / E17): the client's GazeLogicModule.canBeGazed rule -- an
     * ADJACENT opponent whose state has tackle zones -- coordinate-sorted, ONE actionRng draw, then
     * CLIENT_GAZE. No victim deselects without a draw. Rust: RandomAgent::fold_gaze_target.
     */
    private void sendGazeAction(Game game, GameState gameState, String playerId) {
        FieldModel fm = game.getFieldModel();
        // bb2020 second pass: the victim was chosen (and its actionRng pick spent) at
        // SELECT_GAZE_TARGET, so the CLIENT_GAZE names the selected target with NO draw. Rust's
        // StepInitSelecting continues the same way from the target selection state.
        if (!isBb2025(game) && !isBb2016(game) && fm.getTargetSelectionState() != null
                && fm.getTargetSelectionState().isSelected()
                && fm.getTargetSelectionState().getSelectedPlayerId() != null) {
            MatchRunner.inject(gameState, new com.fumbbl.ffb.net.commands.ClientCommandGaze(playerId,
                fm.getTargetSelectionState().getSelectedPlayerId()));
            return;
        }
        FieldCoordinate coord = playerCoordinate(game, playerId);
        Team opponent = game.isHomePlaying() ? game.getTeamAway() : game.getTeamHome();
        List<Player<?>> targets = new ArrayList<>();
        if (coord != null) {
            for (Player<?> op : opponent.getPlayers()) {
                FieldCoordinate oc = fm.getPlayerCoordinate(op);
                PlayerState ops = fm.getPlayerState(op);
                if (oc == null || ops == null) continue;
                boolean onPitch = oc.getX() >= 0 && oc.getX() <= 25 && oc.getY() >= 0 && oc.getY() <= 14;
                if (onPitch && isAdjacentCoord(coord, oc) && ops.hasTacklezones()) {
                    targets.add(op);
                }
            }
        }
        if (targets.isEmpty()) {
            MatchRunner.inject(gameState, new ClientCommandActingPlayer(null, null, false));
            return;
        }
        sortPlayersByCoordinate(targets, fm);
        int idx = (int) Long.remainderUnsigned(actionRng.nextLong(), targets.size());
        MatchRunner.inject(gameState,
            new com.fumbbl.ffb.net.commands.ClientCommandGaze(playerId, targets.get(idx).getId()));
    }

    /**
     * bb2020 gaze target selection (SELECT_GAZE_TARGET step / dialog, BACKLOG §K): the same
     * candidates and ONE actionRng pick as {@link #sendGazeAction} -- adjacent opposing players
     * with tackle zones, coordinate-sorted. With none, the acting player selects HIMSELF, which
     * cancels the gaze (StepSelectGazeTarget -> END_SELECTING -> changePlayerAction(null)) with no
     * draw. Rust draws the same pick when the gaze is declared and answers
     * {@code AgentPrompt::GazeTarget} with it.
     */
    private void sendGazeTargetSelection(Game game, GameState gameState) {
        ActingPlayer ap = game.getActingPlayer();
        String pid = (ap != null) ? ap.getPlayerId() : null;
        if (pid == null) {
            MatchRunner.inject(gameState, new ClientCommandEndTurn(game.getTurnMode(), null));
            return;
        }
        // §M GAZE_ZOAT: the bb2020 Zoat client sends UseSkill(canGainGaze skill) right after the
        // GAZE_MOVE declaration; StepSelectGazeTarget stores it and grants Hypnotic Gaze when the
        // victim is picked. Sent once (the step's "skill" JSON), 0 rng -- mirrors the Rust agents'
        // GazeTarget.gain_skill answer.
        IStep gazeStep = gameState.getCurrentStep();
        if (gazeStep instanceof com.fumbbl.ffb.server.step.AbstractStep) {
            com.eclipsesource.json.JsonValue gazeUsed =
                ((com.fumbbl.ffb.server.step.AbstractStep) gazeStep).toJsonValue().get("skill");
            Player<?> gazer = game.getPlayerById(pid);
            if ((gazeUsed == null || gazeUsed.isNull()) && gazer != null) {
                java.util.Optional<com.fumbbl.ffb.model.skill.Skill> zoat =
                    com.fumbbl.ffb.util.UtilCards.getUnusedSkillWithProperty(gazer,
                        com.fumbbl.ffb.model.property.NamedProperties.canGainGaze);
                if (zoat.isPresent()) {
                    MatchRunner.inject(gameState, new com.fumbbl.ffb.net.commands.ClientCommandUseSkill(
                        zoat.get(), true, pid, null, false));
                }
            }
        }
        FieldModel fm = game.getFieldModel();
        FieldCoordinate coord = playerCoordinate(game, pid);
        Team opponent = game.isHomePlaying() ? game.getTeamAway() : game.getTeamHome();
        List<Player<?>> targets = new ArrayList<>();
        if (coord != null) {
            for (Player<?> op : opponent.getPlayers()) {
                FieldCoordinate oc = fm.getPlayerCoordinate(op);
                PlayerState ops = fm.getPlayerState(op);
                if (oc == null || ops == null) continue;
                boolean onPitch = oc.getX() >= 0 && oc.getX() <= 25 && oc.getY() >= 0 && oc.getY() <= 14;
                if (onPitch && isAdjacentCoord(coord, oc) && ops.hasTacklezones()) {
                    targets.add(op);
                }
            }
        }
        String chosen = pid;
        if (!targets.isEmpty()) {
            sortPlayersByCoordinate(targets, fm);
            int idx = (int) Long.remainderUnsigned(actionRng.nextLong(), targets.size());
            chosen = targets.get(idx).getId();
        }
        MatchRunner.inject(gameState, new com.fumbbl.ffb.net.commands.ClientCommandTargetSelected(chosen));
    }

    /**
     * The CLIENT_BLOCK the real client sends: bb2025 BlockLogicModule.block sets the flag that the
     * DECLARED acting action names (STAB / CHAINSAW / PROJECTILE_VOMIT / BREATHE_FIRE / CHOMP).
     * A plain BLOCK declares none of them, so this is the old all-false command for it. Rust folds
     * the same flags in StepInitSelecting from the acting action (BACKLOG §K).
     */
    private static ClientCommandBlock blockCommand(Game game, String playerId, String defenderId) {
        PlayerAction action = game.getActingPlayer().getPlayerAction();
        if (!isBb2025(game)) {
            // bb2016/bb2020 choose the kind AT THE BLOCK: the client's
            // BlockLogicExtension.blockActionContext menu, shown when the attacker has an unused
            // providesBlockAlternative skill. Agent policy (Rust legal_actions::client_block_alternative):
            // a declared BLOCK takes the FIRST menu entry it qualifies for -- STAB, CHAINSAW,
            // PROJECTILE_VOMIT, BREATHE_FIRE (multiBlock = false); blitz / frenzy blocks stay plain.
            Player<?> p = game.getPlayerById(playerId);
            boolean stab = false, chainsaw = false, vomit = false, fire = false;
            if (action == PlayerAction.BLOCK && p != null
                    && com.fumbbl.ffb.util.UtilCards.hasUnusedSkillWithProperty(p,
                        com.fumbbl.ffb.model.property.NamedProperties.providesBlockAlternative)) {
                if (p.hasSkillProperty(com.fumbbl.ffb.model.property.NamedProperties.providesStabBlockAlternative)) {
                    stab = true;
                } else if (p.hasSkillProperty(com.fumbbl.ffb.model.property.NamedProperties.providesChainsawBlockAlternative)) {
                    chainsaw = true;
                } else if (com.fumbbl.ffb.util.UtilCards.getUnusedSkillWithProperty(p,
                        com.fumbbl.ffb.model.property.NamedProperties.canPerformArmourRollInsteadOfBlockThatMightFail).isPresent()) {
                    vomit = true;
                } else if (com.fumbbl.ffb.util.UtilCards.getUnusedSkillWithProperty(p,
                        com.fumbbl.ffb.model.property.NamedProperties.canPerformArmourRollInsteadOfBlockThatMightFailWithTurnover).isPresent()) {
                    fire = true;
                }
            }
            return new ClientCommandBlock(playerId, defenderId, stab, chainsaw, vomit, fire, false);
        }
        return new ClientCommandBlock(playerId, defenderId,
            action == PlayerAction.STAB, action == PlayerAction.CHAINSAW,
            action == PlayerAction.PROJECTILE_VOMIT, action == PlayerAction.BREATHE_FIRE,
            action == PlayerAction.CHOMP);
    }

    /**
     * Foul target: adjacent opponents whose state base is PRONE or STUNNED (mirrors
     * Rust PlayerState::can_be_fouled), coordinate-sorted, 1 actionRng pick.
     */
    /** sendFoulAction's random-path target rule, without the draw: any adjacent prone/stunned opponent. */
    private boolean hasRandomFoulTarget(Game game, String playerId) {
        FieldModel fm = game.getFieldModel();
        FieldCoordinate coord = playerCoordinate(game, playerId);
        if (coord == null) {
            return false;
        }
        Team opponent = game.isHomePlaying() ? game.getTeamAway() : game.getTeamHome();
        for (Player<?> op : opponent.getPlayers()) {
            FieldCoordinate oc = fm.getPlayerCoordinate(op);
            PlayerState ops = fm.getPlayerState(op);
            if (oc == null || ops == null) continue;
            int base = ops.getBase();
            if ((base == PlayerState.PRONE || base == PlayerState.STUNNED) && isAdjacentCoord(coord, oc)) {
                return true;
            }
        }
        return false;
    }

    private void sendFoulAction(Game game, GameState gameState, String playerId) {
        // The heuristic already CHOSE the victim when it declared the foul -- exactly as for a
        // block, and `sendBlockAction` has honoured that since ITER45. This arm was missed, so it
        // re-picked with `actionRng` from its own coordinate-sorted list and fouled a different
        // player than the agent scored. The two candidate lists were IDENTICAL at the diverging
        // decision, which is what pointed here rather than at the weights (bb2025 seed 14 step
        // 178: Java KO'd home_11 and Rust home_03, from the same foul).
        //
        // `sendPassAction` / `sendHandOverAction` re-pick too, but ITER49 routed the heuristic's
        // ball actions through `sendMoveAction` and `sendPlanTerminal`, so it never reaches them;
        // the blitz has its own plan replay in `sendBlitzTargetSelection`.
        if (activation != null && heuristicTarget != null) {
            MatchRunner.inject(gameState, new ClientCommandFoul(playerId, heuristicTarget, false));
            return;
        }
        FieldModel fm = game.getFieldModel();
        FieldCoordinate coord = playerCoordinate(game, playerId);
        if (coord == null) {
            MatchRunner.inject(gameState, new ClientCommandActingPlayer(null, null, false));
            return;
        }
        Team opponent = game.isHomePlaying() ? game.getTeamAway() : game.getTeamHome();
        List<Player<?>> targets = new ArrayList<>();
        for (Player<?> op : opponent.getPlayers()) {
            FieldCoordinate oc = fm.getPlayerCoordinate(op);
            PlayerState ops = fm.getPlayerState(op);
            if (oc == null || ops == null) continue;
            int base = ops.getBase();
            if ((base == PlayerState.PRONE || base == PlayerState.STUNNED)
                    && isAdjacentCoord(coord, oc)) {
                targets.add(op);
            }
        }
        sortPlayersByCoordinate(targets, fm);
        if (targets.isEmpty()) {
            MatchRunner.inject(gameState, new ClientCommandActingPlayer(null, null, false));
            return;
        }
        int idx = (int) Long.remainderUnsigned(actionRng.nextLong(), targets.size());
        String targetId = targets.get(idx).getId();
        if (DEBUG) System.err.println("JAVA_FOUL pid=" + playerId + " N=" + targets.size() + " idx=" + idx + " target=" + targetId);
        MatchRunner.inject(gameState, new ClientCommandFoul(playerId, targetId, false));
    }

    /**
     * Pass target: teammate coordinates on pitch, coordinate-sorted, 1 actionRng pick.
     * With no teammates on pitch: 2 decisionRng calls for a random coordinate
     * (AGENT_CONTRACT.md §2.6 quirk). Away-side coordinates are mirrored for the command.
     */
    /**
     * Dump-Off receivers (BACKLOG §M), mirror of Rust {@code legal_actions::dump_off_receivers}:
     * the thrower's on-pitch team-mates that the edition's {@code PassMechanic.findPassingDistance}
     * accepts from the thrower's square (StepInitPassing's own gate), sorted by x then y.
     */
    public static List<Player<?>> dumpOffReceivers(Game game, String throwerId) {
        List<Player<?>> out = new ArrayList<>();
        Player<?> thrower = game.getPlayerById(throwerId);
        FieldModel fm = game.getFieldModel();
        FieldCoordinate from = thrower == null ? null : fm.getPlayerCoordinate(thrower);
        if (from == null) {
            return out;
        }
        Team team = game.getTeamHome().hasPlayer(thrower) ? game.getTeamHome() : game.getTeamAway();
        com.fumbbl.ffb.mechanics.PassMechanic mechanic = (com.fumbbl.ffb.mechanics.PassMechanic)
            game.getFactory(com.fumbbl.ffb.FactoryType.Factory.MECHANIC)
                .forName(com.fumbbl.ffb.mechanics.Mechanic.Type.PASS.name());
        for (Player<?> tp : team.getPlayers()) {
            if (tp.getId().equals(throwerId)) continue;
            FieldCoordinate tc = fm.getPlayerCoordinate(tp);
            if (tc != null && tc.getX() >= 0 && tc.getX() <= 25 && tc.getY() >= 0 && tc.getY() <= 14
                && mechanic.findPassingDistance(game, from, tc, false) != null) {
                out.add(tp);
            }
        }
        out.sort(Comparator.comparingInt((Player<?> p) -> fm.getPlayerCoordinate(p).getX())
            .thenComparingInt(p -> fm.getPlayerCoordinate(p).getY()));
        return out;
    }

    /**
     * R3.2j: the first free on-pitch square in (x, y) order, not the thrower's, at Quick Pass
     * distance (the edition's PassMechanic.findPassingDistance). Mirrors legal_actions
     * dump_off_empty_square.
     */
    public static FieldCoordinate dumpOffEmptySquare(Game game, String throwerId) {
        Player<?> thrower = game.getPlayerById(throwerId);
        FieldModel fm = game.getFieldModel();
        FieldCoordinate from = thrower == null ? null : fm.getPlayerCoordinate(thrower);
        if (from == null) {
            return null;
        }
        com.fumbbl.ffb.mechanics.PassMechanic mechanic = (com.fumbbl.ffb.mechanics.PassMechanic)
            game.getFactory(com.fumbbl.ffb.FactoryType.Factory.MECHANIC)
                .forName(com.fumbbl.ffb.mechanics.Mechanic.Type.PASS.name());
        for (int x = 0; x <= 25; x++) {
            for (int y = 0; y <= 14; y++) {
                FieldCoordinate to = new FieldCoordinate(x, y);
                if (!to.equals(from) && fm.getPlayer(to) == null
                        && mechanic.findPassingDistance(game, from, to, false) == com.fumbbl.ffb.PassingDistance.QUICK_PASS) {
                    return to;
                }
            }
        }
        return null;
    }

    /** The Dump-Off throw: see the DEFENDER_ACTION arm. Injected for the THROWER's team. */
    private void sendDumpOffPass(Game game, GameState gameState, String throwerId) {
        Player<?> thrower = game.getPlayerById(throwerId);
        boolean throwerHome = game.getTeamHome().hasPlayer(thrower);
        List<Player<?>> receivers = dumpOffReceivers(game, throwerId);
        if (receivers.isEmpty()) {
            // R3.2j: the client cannot deselect here (DumpOffLogicModule only passes); it throws a
            // Quick Pass at any square in range, an empty one included. Zero draws; only with no
            // such square at all the old deselect. random_agent.rs DumpOffTarget mirrors it.
            FieldCoordinate empty = dumpOffEmptySquare(game, throwerId);
            if (empty != null) {
                MatchRunner.injectForTeam(gameState,
                    new ClientCommandPass(throwerId, throwerHome ? empty : empty.transform()), throwerHome);
                return;
            }
            MatchRunner.injectForTeam(gameState, new ClientCommandActingPlayer(null, null, false), throwerHome);
            return;
        }
        int idx = (int) Long.remainderUnsigned(actionRng.nextLong(), receivers.size());
        FieldCoordinate coord = game.getFieldModel().getPlayerCoordinate(receivers.get(idx));
        if (DEBUG) System.err.println("JAVA_DUMPOFF pid=" + throwerId + " coord=(" + coord.getX() + "," + coord.getY() + ")");
        FieldCoordinate cmdCoord = throwerHome ? coord : coord.transform();
        MatchRunner.injectForTeam(gameState, new ClientCommandPass(throwerId, cmdCoord), throwerHome);
    }

    private void sendPassAction(Game game, GameState gameState, String playerId) {
        FieldModel fm = game.getFieldModel();
        boolean isHome = game.isHomePlaying();
        Team team = isHome ? game.getTeamHome() : game.getTeamAway();
        List<FieldCoordinate> teammates = new ArrayList<>();
        for (Player<?> tp : team.getPlayers()) {
            if (tp.getId().equals(playerId)) continue;
            FieldCoordinate tc = fm.getPlayerCoordinate(tp);
            if (tc != null && tc.getX() >= 0 && tc.getX() <= 25 && tc.getY() >= 0 && tc.getY() <= 14) {
                teammates.add(tc);
            }
        }
        teammates.sort(Comparator.comparingInt(FieldCoordinate::getX).thenComparingInt(FieldCoordinate::getY));
        FieldCoordinate coord;
        if (!teammates.isEmpty()) {
            int idx = (int) Long.remainderUnsigned(actionRng.nextLong(), teammates.size());
            coord = teammates.get(idx);
        } else {
            decisionRngAdvances += 2;
            int x = (int) Long.remainderUnsigned(decisionRng.nextLong(), 26L);
            int y = (int) Long.remainderUnsigned(decisionRng.nextLong(), 14L) + 1;
            coord = new FieldCoordinate(x, y);
        }
        if (DEBUG) System.err.println("JAVA_PASS pid=" + playerId + " coord=(" + coord.getX() + "," + coord.getY() + ")");
        FieldCoordinate cmdCoord = isHome ? coord : coord.transform();
        MatchRunner.inject(gameState, new ClientCommandPass(playerId, cmdCoord));
    }

    /**
     * Multiple Block targets: TWO distinct picks from the coordinate-sorted adjacent blockable
     * opponents (first idx % N, second idx % (N-1)) — mirrors Rust's MultiBlockTargets arm.
     * With fewer than two targets left (both KO'd since the turn-start snapshot) deselect like
     * any stale declaration.
     */
    private void sendSynchronousMultiBlock(Game game, GameState gameState, String playerId) {
        FieldModel fm = game.getFieldModel();
        FieldCoordinate coord = playerCoordinate(game, playerId);
        Team opponent = game.isHomePlaying() ? game.getTeamAway() : game.getTeamHome();
        java.util.List<Player<?>> targets = new java.util.ArrayList<>();
        if (coord != null) {
            targets.addAll(java.util.Arrays.asList(
                com.fumbbl.ffb.util.UtilPlayer.findAdjacentBlockablePlayers(game, opponent, coord)));
        }
        sortPlayersByCoordinate(targets, fm);
        if (targets.size() < 2) {
            MatchRunner.inject(gameState, new ClientCommandActingPlayer(null, null, false));
            return;
        }
        int i1 = (int) Long.remainderUnsigned(actionRng.nextLong(), targets.size());
        Player<?> d1 = targets.remove(i1);
        int i2 = (int) Long.remainderUnsigned(actionRng.nextLong(), targets.size());
        Player<?> d2 = targets.remove(i2);
        // SynchronousMultiBlockLogicModule offers the STAB alternative exactly when the acting
        // player has providesMultipleBlockAlternative (registered by Stab in every edition);
        // otherwise it auto-selects BlockKind.BLOCK. Mirror that ENGINE property rather than an
        // invented rule, and take the alternative for the FIRST-drawn target only, so one
        // multiblock exercises BOTH the block group and the stab group. Deterministic: NO extra
        // actionRng draw - two are already spent above and a third would desync the stream.
        // Rust mirror: RandomAgent's MultiBlockTargets arm.
        // The BLOCKER is this method's own playerId parameter, not game.getActingPlayer() -
        // the acting player is not yet committed at this point. Rust mirrors it by reading the
        // MultiBlockTargets prompt's player_id.
        com.fumbbl.ffb.model.Player<?> mbActor = game.getPlayerById(playerId);
        boolean canStab = mbActor != null && mbActor.hasSkillProperty(
            com.fumbbl.ffb.model.property.NamedProperties.providesMultipleBlockAlternative);
        com.fumbbl.ffb.model.BlockKind kind1 = canStab
            ? com.fumbbl.ffb.model.BlockKind.STAB
            : com.fumbbl.ffb.model.BlockKind.BLOCK;
        java.util.List<com.fumbbl.ffb.model.BlockTarget> blockTargets = new java.util.ArrayList<>();
        blockTargets.add(new com.fumbbl.ffb.model.BlockTarget(d1.getId(), kind1, fm.getPlayerState(d1)));
        blockTargets.add(new com.fumbbl.ffb.model.BlockTarget(d2.getId(), com.fumbbl.ffb.model.BlockKind.BLOCK, fm.getPlayerState(d2)));
        if (DEBUG) System.err.println("JAVA_MB pid=" + playerId + " d1=" + d1.getId() + " d2=" + d2.getId());
        MatchRunner.inject(gameState, new com.fumbbl.ffb.net.commands.ClientCommandSynchronousMultiBlock(blockTargets));
    }

    /**
     * Hand-over receiver: adjacent teammates (any state — mirrors Rust's HandOver
     * branch which has no state filter), coordinate-sorted, 1 actionRng pick.
     */
    private void sendHandOverAction(Game game, GameState gameState, String playerId) {
        FieldModel fm = game.getFieldModel();
        FieldCoordinate coord = playerCoordinate(game, playerId);
        if (coord == null) {
            MatchRunner.inject(gameState, new ClientCommandActingPlayer(null, null, false));
            return;
        }
        Team team = game.isHomePlaying() ? game.getTeamHome() : game.getTeamAway();
        List<Player<?>> receivers = new ArrayList<>();
        for (Player<?> tp : team.getPlayers()) {
            if (tp.getId().equals(playerId)) continue;
            FieldCoordinate tc = fm.getPlayerCoordinate(tp);
            if (tc != null && isAdjacentCoord(coord, tc)) {
                receivers.add(tp);
            }
        }
        sortPlayersByCoordinate(receivers, fm);
        if (receivers.isEmpty()) {
            MatchRunner.inject(gameState, new ClientCommandActingPlayer(null, null, false));
            return;
        }
        int idx = (int) Long.remainderUnsigned(actionRng.nextLong(), receivers.size());
        String receiverId = receivers.get(idx).getId();
        if (DEBUG) System.err.println("JAVA_HANDOVER pid=" + playerId + " N=" + receivers.size() + " idx=" + idx + " recv=" + receiverId);
        MatchRunner.inject(gameState, new ClientCommandHandOver(playerId, receiverId));
    }

    /**
     * Throw Team-Mate — pick the thrown player (phase 1). Candidate set mirrors Rust's
     * legal_throw_team_mate_targets: adjacent STANDING teammates for whom Player.canBeThrown()
     * holds (Right Stuff; in BB2020 only at ST<=3), coordinate-sorted, 1 actionRng pick. Empty → deselect (the human-Ogre / no
     * throwable-teammate case). The target square is chosen later, at the INIT_THROW_TEAM_MATE
     * waiting state (sendThrowTeamMateTarget).
     */
    /**
     * Swoop target (BB2016/BB2020 SWOOP step). Java's mixed StepSwoop ends its execute with
     * UtilServerPlayerSwoop.updateSwoopSquares and WAITS for a CLIENT_SWOOP naming one of the (at
     * most four) orthogonally adjacent squares — there is no decline, unlike BB2025's optional skill
     * offer. Without a handler here the step never advanced and the game was abandoned on
     * STUCK_STEP: SWOOP, which is exactly what a thrown BB2020 goblin Doom Diver produced once
     * BB2020 could throw at all.
     *
     * Candidate set + order + the single actionRng pick mirror Rust's SwoopTarget prompt handling in
     * random_agent.rs: the swoop squares the engine itself published, coordinate-sorted.
     */
    /**
     * Punt target (BB2025 INIT_PUNT step). StepInitPunt publishes the legal punt squares as
     * MoveSquares and then WAITS for a CLIENT_FIELD_COORDINATE naming one. There was no handler at
     * all, so the runner fell through to the UNHANDLED_STEP default (inject END_TURN) and the punt
     * was aborted — which, with the Rust agent aborting in lockstep, is why the entire Punt step
     * family (InitPunt, PuntDirection, PuntDistance, EndPunt) never executed while the matrices
     * stayed green.
     *
     * Candidate set + order + the single actionRng pick mirror Rust's PuntTarget prompt handling in
     * random_agent.rs: the punt squares the engine itself published, coordinate-sorted.
     */
    private void sendRaidingPartyTarget(Game game, GameState gameState) {
        ActingPlayer actingPlayer = game.getActingPlayer();
        String pid = (actingPlayer == null) ? null : actingPlayer.getPlayerId();
        FieldModel fm = game.getFieldModel();
        List<FieldCoordinate> squares = new ArrayList<>();
        for (com.fumbbl.ffb.MoveSquare ms : fm.getMoveSquares()) {
            squares.add(ms.getCoordinate());
        }
        squares.sort(Comparator.comparingInt(FieldCoordinate::getX).thenComparingInt(FieldCoordinate::getY));
        if (squares.isEmpty()) {
            MatchRunner.inject(gameState, new ClientCommandEndTurn(game.getTurnMode(), null));
            return;
        }
        int idx = (int) Long.remainderUnsigned(actionRng.nextLong(), squares.size());
        FieldCoordinate target = squares.get(idx);
        if (DEBUG) System.err.println("JAVA_RP_SQ pid=" + pid + " N=" + squares.size() + " idx=" + idx
            + " target=" + target);
        boolean isHome = pid != null && game.getTeamHome().getPlayerById(pid) != null;
        MatchRunner.inject(gameState, new com.fumbbl.ffb.net.commands.ClientCommandFieldCoordinate(
            isHome ? target : target.transform()));
    }

    /**
     * Furious Outburst square waits (FIRST_MOVE / SECOND_MOVE). Identical contract to
     * sendRaidingPartyTarget: the step publishes its eligible squares as MoveSquares and waits
     * for CLIENT_FIELD_COORDINATE, so the answer is a coordinate-sorted single actionRng pick,
     * mirrored for the away coach (the server un-mirrors).
     */
    private void sendFuriousOutburstSquare(Game game, GameState gameState) {
        ActingPlayer actingPlayer = game.getActingPlayer();
        String pid = (actingPlayer == null) ? null : actingPlayer.getPlayerId();
        FieldModel fm = game.getFieldModel();
        List<FieldCoordinate> squares = new ArrayList<>();
        for (com.fumbbl.ffb.MoveSquare ms : fm.getMoveSquares()) {
            squares.add(ms.getCoordinate());
        }
        squares.sort(Comparator.comparingInt(FieldCoordinate::getX).thenComparingInt(FieldCoordinate::getY));
        if (squares.isEmpty()) {
            // Java's step accepts a null-action CLIENT_ACTING_PLAYER as "end the player action",
            // which is what the Rust agent's empty-square answer maps to.
            MatchRunner.inject(gameState, new ClientCommandActingPlayer(null, null, false));
            return;
        }
        int idx = (int) Long.remainderUnsigned(actionRng.nextLong(), squares.size());
        FieldCoordinate target = squares.get(idx);
        if (DEBUG) System.err.println("JAVA_FO_SQ pid=" + pid + " N=" + squares.size() + " idx=" + idx
            + " target=" + target);
        boolean isHome = pid != null && game.getTeamHome().getPlayerById(pid) != null;
        MatchRunner.inject(gameState, new com.fumbbl.ffb.net.commands.ClientCommandFieldCoordinate(
            isHome ? target : target.transform()));
    }

    private void sendBlastinTarget(Game game, GameState gameState) {
        ActingPlayer actingPlayer = game.getActingPlayer();
        Player<?> actor = (actingPlayer == null) ? null : actingPlayer.getPlayer();
        if (actor == null) {
            MatchRunner.inject(gameState, new ClientCommandEndTurn(game.getTurnMode(), null));
            return;
        }
        FieldModel fm = game.getFieldModel();
        boolean playingHasActor = game.playingTeamHasActingPLayer();
        FieldCoordinate source = playingHasActor
            ? fm.getPlayerCoordinate(actor)
            : fm.getPlayerCoordinate(game.getDefender());
        List<Player<?>> candidates = new ArrayList<>();
        for (Player<?> cand : game.getPlayers()) {
            if (cand == actor) continue;
            FieldCoordinate cc = fm.getPlayerCoordinate(cand);
            if (cc == null || source == null || cc.distanceInSteps(source) > 3) continue;
            com.fumbbl.ffb.PlayerState ps = fm.getPlayerState(cand);
            if (ps == null || ps.getBase() != com.fumbbl.ffb.PlayerState.STANDING) continue;
            if (cand.getTeam() == game.getActingTeam() && playingHasActor) continue;
            candidates.add(cand);
        }
        if (candidates.isEmpty()) {
            MatchRunner.inject(gameState, new ClientCommandEndTurn(game.getTurnMode(), null));
            return;
        }
        candidates.sort(Comparator
            .comparingInt((Player<?> cand) -> fm.getPlayerCoordinate(cand).getX())
            .thenComparingInt(cand -> fm.getPlayerCoordinate(cand).getY()));
        int idx = (int) Long.remainderUnsigned(actionRng.nextLong(), candidates.size());
        Player<?> target = candidates.get(idx);
        if (DEBUG) System.err.println("JAVA_BLASTIN_TARGET N=" + candidates.size() + " idx=" + idx
            + " pid=" + target.getId() + " phase=" + (playingHasActor ? "initial" : "replacement"));
        // The command must come from the PLAYING coach (initial: acting team; replacement:
        // the opposing coach after the home_playing flip).
        MatchRunner.injectForTeam(gameState,
            new com.fumbbl.ffb.net.commands.ClientCommandTargetSelected(target.getId()),
            game.isHomePlaying());
        return;
    }

    private void sendPuntTarget(Game game, GameState gameState) {
        ActingPlayer actingPlayer = game.getActingPlayer();
        String pid = (actingPlayer == null) ? null : actingPlayer.getPlayerId();
        FieldModel fm = game.getFieldModel();
        List<FieldCoordinate> squares = new ArrayList<>();
        for (com.fumbbl.ffb.MoveSquare ms : fm.getMoveSquares()) {
            squares.add(ms.getCoordinate());
        }
        squares.sort(Comparator.comparingInt(FieldCoordinate::getX).thenComparingInt(FieldCoordinate::getY));
        if (squares.isEmpty()) {
            MatchRunner.inject(gameState, new ClientCommandEndTurn(game.getTurnMode(), null));
            return;
        }
        int idx = (int) Long.remainderUnsigned(actionRng.nextLong(), squares.size());
        FieldCoordinate target = squares.get(idx);
        if (DEBUG) System.err.println("JAVA_PUNT pid=" + pid + " N=" + squares.size() + " idx=" + idx
            + " target=" + target);
        boolean isHome = pid != null && game.getTeamHome().getPlayerById(pid) != null;
        MatchRunner.inject(gameState, new com.fumbbl.ffb.net.commands.ClientCommandFieldCoordinate(
            isHome ? target : target.transform()));
    }

    /**
     * Hit And Run move window (BB2020/BB2025 HIT_AND_RUN step). StepHitAndRun publishes the eligible
     * squares as MoveSquares and WAITS for a CLIENT_FIELD_COORDINATE naming one (CLIENT_END_TURN is
     * its abort). There was no handler, so the runner fell through to the UNHANDLED_STEP default and
     * aborted the move — and with the Rust agent aborting in lockstep, the `HitAndRun` step never
     * executed while the matrices stayed green.
     *
     * Same candidate/order/single-actionRng-pick contract as sendPuntTarget and sendSwoopTarget.
     */
    private void sendHitAndRunTarget(Game game, GameState gameState) {
        ActingPlayer actingPlayer = game.getActingPlayer();
        String pid = (actingPlayer == null) ? null : actingPlayer.getPlayerId();
        FieldModel fm = game.getFieldModel();
        List<FieldCoordinate> squares = new ArrayList<>();
        for (com.fumbbl.ffb.MoveSquare ms : fm.getMoveSquares()) {
            squares.add(ms.getCoordinate());
        }
        squares.sort(Comparator.comparingInt(FieldCoordinate::getX).thenComparingInt(FieldCoordinate::getY));
        if (squares.isEmpty()) {
            MatchRunner.inject(gameState, new ClientCommandEndTurn(game.getTurnMode(), null));
            return;
        }
        int idx = (int) Long.remainderUnsigned(actionRng.nextLong(), squares.size());
        FieldCoordinate target = squares.get(idx);
        if (DEBUG) System.err.println("JAVA_HITRUN pid=" + pid + " N=" + squares.size() + " idx=" + idx
            + " target=" + target);
        boolean isHome = pid != null && game.getTeamHome().getPlayerById(pid) != null;
        MatchRunner.inject(gameState, new com.fumbbl.ffb.net.commands.ClientCommandFieldCoordinate(
            isHome ? target : target.transform()));
    }

    private void sendSwoopTarget(Game game, GameState gameState) {
        ActingPlayer actingPlayer = game.getActingPlayer();
        String pid = (actingPlayer == null) ? null : actingPlayer.getPlayerId();
        FieldModel fm = game.getFieldModel();
        List<FieldCoordinate> squares = new ArrayList<>();
        for (com.fumbbl.ffb.MoveSquare ms : fm.getMoveSquares()) {
            squares.add(ms.getCoordinate());
        }
        squares.sort(Comparator.comparingInt(FieldCoordinate::getX).thenComparingInt(FieldCoordinate::getY));
        if (squares.isEmpty()) {
            // Nothing legal to send; end the turn rather than spin (the Rust agent does the same).
            MatchRunner.inject(gameState, new ClientCommandEndTurn(game.getTurnMode(), null));
            return;
        }
        int idx = (int) Long.remainderUnsigned(actionRng.nextLong(), squares.size());
        FieldCoordinate target = squares.get(idx);
        if (DEBUG) System.err.println("JAVA_SWOOP pid=" + pid + " N=" + squares.size() + " idx=" + idx
            + " target=" + target);
        boolean isHome = pid != null && game.getTeamHome().getPlayerById(pid) != null;
        MatchRunner.inject(gameState, new com.fumbbl.ffb.net.commands.ClientCommandSwoop(
            pid, isHome ? target : target.transform()));
    }

    private void sendThrowTeamMateAction(Game game, GameState gameState, String playerId) {
        FieldModel fm = game.getFieldModel();
        FieldCoordinate coord = playerCoordinate(game, playerId);
        if (coord == null) {
            MatchRunner.inject(gameState, new ClientCommandActingPlayer(null, null, false));
            return;
        }
        List<Player<?>> targets = throwTeamMateTargets(game, playerId, coord);
        if (targets.isEmpty()) {
            MatchRunner.inject(gameState, new ClientCommandActingPlayer(null, null, false));
            return;
        }
        int idx = (int) Long.remainderUnsigned(actionRng.nextLong(), targets.size());
        String thrownId = targets.get(idx).getId();
        sendThrowTeamMateCommand(game, gameState, playerId, thrownId, targets.size(), idx);
    }

    /**
     * R3.3f: the coverage-bias High Kick move -- when the ball lies on the pitch on a free square,
     * the first acting-team player (roster order) on the pitch and active goes there (coach's view).
     * Null once the square is taken or with nobody to move. Mirrors random_agent.rs high_kick_move.
     */
    private Object[] highKickMove(Game game) {
        FieldModel fm = game.getFieldModel();
        FieldCoordinate ball = fm.getBallCoordinate();
        if (ball == null || !com.fumbbl.ffb.FieldCoordinateBounds.FIELD.isInBounds(ball) || fm.getPlayer(ball) != null) {
            return null;
        }
        Team team = game.isHomePlaying() ? game.getTeamHome() : game.getTeamAway();
        for (Player<?> p : team.getPlayers()) {
            FieldCoordinate at = fm.getPlayerCoordinate(p);
            PlayerState ps = fm.getPlayerState(p);
            if (at != null && com.fumbbl.ffb.FieldCoordinateBounds.FIELD.isInBounds(at)
                    && ps != null && ps.isActive()) {
                return new Object[] { p.getId(), game.isHomePlaying() ? ball : ball.transform() };
            }
        }
        return null;
    }

    /**
     * R3.3d: the coverage-bias Quick Snap move -- the first acting-team player (roster order) who
     * is on the pitch, active and has a free adjacent square in his own half (x <= 12 or x >= 13),
     * to the first such square in (x, y) order; the coordinate goes out in the coach's view
     * (transformed for away). Null ends the Quick Snap. Mirrors random_agent.rs quick_snap_move.
     */
    private Object[] quickSnapMove(Game game) {
        FieldModel fm = game.getFieldModel();
        Team team = game.isHomePlaying() ? game.getTeamHome() : game.getTeamAway();
        for (Player<?> p : team.getPlayers()) {
            FieldCoordinate at = fm.getPlayerCoordinate(p);
            if (at == null || !com.fumbbl.ffb.FieldCoordinateBounds.FIELD.isInBounds(at)) {
                continue;
            }
            PlayerState ps = fm.getPlayerState(p);
            if (ps == null || !ps.isActive()) {
                continue;
            }
            boolean homeHalf = at.getX() <= 12;
            List<FieldCoordinate> squares = new ArrayList<>();
            for (int dx = -1; dx <= 1; dx++) {
                for (int dy = -1; dy <= 1; dy++) {
                    if (dx == 0 && dy == 0) {
                        continue;
                    }
                    FieldCoordinate c = new FieldCoordinate(at.getX() + dx, at.getY() + dy);
                    if (com.fumbbl.ffb.FieldCoordinateBounds.FIELD.isInBounds(c)
                            && (c.getX() <= 12) == homeHalf && fm.getPlayer(c) == null) {
                        squares.add(c);
                    }
                }
            }
            squares.sort(Comparator.comparingInt(FieldCoordinate::getX).thenComparingInt(FieldCoordinate::getY));
            if (!squares.isEmpty()) {
                FieldCoordinate c = squares.get(0);
                return new Object[] { p.getId(), game.isHomePlaying() ? c : c.transform() };
            }
        }
        return null;
    }

    /**
     * R3.3g: the coverage-bias re-set-up move of a bb2016 Perfect Defence / bb2020 Solid Defence:
     * the first acting-team player (roster order) on the pitch, active and off the line of
     * scrimmage, to the first free adjacent square in (x, y) order that stays off the line, in his
     * setup half and in his wide-zone band (y 0-3 / 4-10 / 11-14), so SetupMechanic.checkSetup
     * keeps passing. Coach's view. Mirrors random_agent.rs defence_reset_move.
     */
    private Object[] defenceResetMove(Game game) {
        FieldModel fm = game.getFieldModel();
        boolean home = game.isHomePlaying();
        int lo = home ? 1 : 14;
        int hi = home ? 11 : 24;
        int los = home ? 12 : 13;
        Team team = home ? game.getTeamHome() : game.getTeamAway();
        for (Player<?> p : team.getPlayers()) {
            FieldCoordinate at = fm.getPlayerCoordinate(p);
            if (at == null || at.getX() < lo || at.getX() > hi || at.getY() < 0 || at.getY() > 14
                    || at.getX() == los) {
                continue;
            }
            PlayerState ps = fm.getPlayerState(p);
            if (ps == null || !ps.isActive()) {
                continue;
            }
            List<FieldCoordinate> squares = new ArrayList<>();
            for (int dx = -1; dx <= 1; dx++) {
                for (int dy = -1; dy <= 1; dy++) {
                    if (dx == 0 && dy == 0) {
                        continue;
                    }
                    FieldCoordinate c = new FieldCoordinate(at.getX() + dx, at.getY() + dy);
                    if (c.getX() >= lo && c.getX() <= hi && c.getY() >= 0 && c.getY() <= 14
                            && wideZoneBand(c.getY()) == wideZoneBand(at.getY()) && fm.getPlayer(c) == null) {
                        squares.add(c);
                    }
                }
            }
            squares.sort(Comparator.comparingInt(FieldCoordinate::getX).thenComparingInt(FieldCoordinate::getY));
            if (!squares.isEmpty()) {
                FieldCoordinate c = squares.get(0);
                return new Object[] { p.getId(), home ? c : c.transform() };
            }
        }
        return null;
    }

    private static int wideZoneBand(int y) {
        return y <= 3 ? 0 : (y <= 10 ? 1 : 2);
    }

    /**
     * The players {@link #sendThrowTeamMateAction} may throw (or kick): standing, adjacent team-mates
     * that {@code canBeThrown()}, coordinate-sorted. The heuristic's eligible list drops a Throw /
     * Kick Team-Mate declaration when this is empty (R3.2b / BACKLOG E13), as Rust's does.
     */
    private List<Player<?>> throwTeamMateTargets(Game game, String playerId, FieldCoordinate coord) {
        FieldModel fm = game.getFieldModel();
        Team team = game.isHomePlaying() ? game.getTeamHome() : game.getTeamAway();
        List<Player<?>> targets = new ArrayList<>();
        for (Player<?> tp : team.getPlayers()) {
            if (tp.getId().equals(playerId)) continue;
            // Player.canBeThrown() — the engine's own predicate, the one every edition's TtmMechanic
            // uses. Testing the raw canBeThrown PROPERTY instead (as this did) silently disabled
            // Throw Team-Mate for the whole BB2020 ruleset: bb2020's RightStuff registers
            // canBeThrownIfStrengthIs3orLess, not canBeThrown, so the candidate list was always
            // empty and StepThrowTeamMate never ran in a BB2020 game.
            if (!tp.canBeThrown()) continue;
            FieldCoordinate tc = fm.getPlayerCoordinate(tp);
            PlayerState ts = fm.getPlayerState(tp);
            if (tc == null || ts == null) continue;
            if (ts.getBase() == PlayerState.STANDING && isAdjacentCoord(coord, tc)) {
                targets.add(tp);
            }
        }
        sortPlayersByCoordinate(targets, fm);
        return targets;
    }

    private void sendThrowTeamMateCommand(Game game, GameState gameState, String playerId,
            String thrownId, int n, int idx) {
        // A KICK declares through this same command — StepInitSelecting reads
        // ClientCommandThrowTeamMate.isKicked() and publishes IS_KICKED_PLAYER, which is how
        // StepEndSelecting learns to build the TTM sequence as a kick. Sending the command without
        // the flag made the engine resolve a declared KICK_TEAM_MATE as a plain throw: it spent the
        // team's PASS instead of its ktmUsed slot, so Java and Rust offered different actions for
        // the rest of the turn (ogre bb2020 seed 7 i=111).
        ActingPlayer ap = game.getActingPlayer();
        PlayerAction declared = (ap == null) ? null : ap.getPlayerAction();
        boolean kicked = declared == PlayerAction.KICK_TEAM_MATE
            || declared == PlayerAction.KICK_TEAM_MATE_MOVE;
        if (DEBUG) System.err.println("JAVA_TTM pid=" + playerId + " N=" + n + " idx=" + idx
            + " thrown=" + thrownId + " kicked=" + kicked);
        // bb2016 kicks with its own command: bb2016 StepInitSelecting handles CLIENT_THROW_TEAM_MATE
        // as a throw whatever the flag, and CLIENT_KICK_TEAM_MATE (:228-241, gated on the unused
        // blitz) as the kick. Two dice, the GUI's PASS_LONG (bb2016 KtmLogicModule.java:101), so a
        // double reaches StepKickTeamMateDoubleRolled. Rust: bb2016 step_init_selecting.rs folded
        // KickTeamMate arm, identical.
        if (kicked && isBb2016(game)) {
            MatchRunner.inject(gameState,
                new com.fumbbl.ffb.net.commands.ClientCommandKickTeamMate(playerId, thrownId, 2));
            return;
        }
        MatchRunner.inject(gameState,
            new com.fumbbl.ffb.net.commands.ClientCommandThrowTeamMate(playerId, thrownId, kicked));
    }

    /**
     * Throw Team-Mate — pick the target square (phase 2), sent once the thrown player is picked up
     * (StepInitThrowTeamMate is waiting). Deterministic, 0 actionRng, mirroring Rust's
     * ThrowTeamMateTarget handler: 3 squares toward the opponent end zone, clamped to the pitch,
     * sent in the acting client's view (canonical for home, mirrored for away).
     */
    private void sendThrowTeamMateTarget(Game game, GameState gameState, String playerId) {
        FieldCoordinate coord = playerCoordinate(game, playerId);
        if (coord == null) {
            MatchRunner.inject(gameState, new ClientCommandActingPlayer(null, null, false));
            return;
        }
        boolean isHome = game.isHomePlaying(); // the thrower is the acting player, on the playing team
        int dir = isHome ? 1 : -1;
        int tx = Math.max(0, Math.min(25, coord.getX() + dir * 3));
        int ty = Math.max(0, Math.min(14, coord.getY()));
        FieldCoordinate target = new FieldCoordinate(tx, ty);
        FieldCoordinate cmd = isHome ? target : target.transform();
        if (DEBUG) System.err.println("JAVA_TTM_TARGET pid=" + playerId + " target=(" + tx + "," + ty + ")");
        // §Q1.2a: a target with no legal TTM passing distance leaves StepInitThrowTeamMate waiting
        // (createRangeRuler == null), and re-sending it spun to STUCK_STEP (ogre bb2016 seed 73).
        // Deselect instead -- CLIENT_ACTING_PLAYER(null) ends the player action, zero draws.
        // random_agent.rs's ThrowTeamMateTarget arm makes the same check.
        com.fumbbl.ffb.mechanics.PassMechanic passMechanic = (com.fumbbl.ffb.mechanics.PassMechanic)
            game.getRules().getFactory(com.fumbbl.ffb.FactoryType.Factory.MECHANIC)
                .forName(com.fumbbl.ffb.mechanics.Mechanic.Type.PASS.name());
        if (passMechanic.findPassingDistance(game, coord, target, true) == null) {
            MatchRunner.inject(gameState, new ClientCommandActingPlayer(null, null, false));
            return;
        }
        MatchRunner.inject(gameState,
            new com.fumbbl.ffb.net.commands.ClientCommandThrowTeamMate(playerId, cmd));
    }

    /**
     * Pushback choice (AGENT_CONTRACT.md §7): the min-(x, y) square in canonical
     * (server/home-view) coordinates among the unlocked pushback squares — matching
     * Rust's AgentPrompt::Pushback min_by_key((x, y)) response. Deterministic, 0 RNG.
     * The pushed player is the occupant of the square the push direction originates
     * from (same derivation as the real client's PushbackLogicModule.findPushback).
     */
    private void sendPushback(Game game, GameState gameState) {
        com.fumbbl.ffb.PushbackSquare[] squares = game.getFieldModel().getPushbackSquares();
        com.fumbbl.ffb.PushbackSquare best = null;
        // The heuristic agent SCORES the pushback (Rust `AgentPrompt::Pushback`, T = 0.15) over the
        // unlocked squares. Without it, AGENT_CONTRACT.md section 7's deterministic min-(x,y) pick
        // stands, so tier 2/3 and the lower rungs are untouched.
        if (heuristic != null
            && heuristic.handles(com.fumbbl.ffb.ai.parity.heuristic.PromptClass.PUSHBACK)
            && squares != null) {
            java.util.List<FieldCoordinate> unlocked = new ArrayList<>();
            for (com.fumbbl.ffb.PushbackSquare sq : squares) {
                if (sq == null || sq.isLocked() || sq.getCoordinate() == null) continue;
                unlocked.add(sq.getCoordinate());
            }
            if (!unlocked.isEmpty()) {
                ActingPlayer pbAp = game.getActingPlayer();
                String attackerId = (pbAp != null) ? pbAp.getPlayerId() : null;
                // Rust's prompt carries the step-local defender, i.e. the OCCUPANT being pushed --
                // which for every candidate square is the same player, so deriving it from any of
                // them agrees. Use the first square's push origin.
                FieldCoordinate probeFrom = null;
                for (com.fumbbl.ffb.PushbackSquare sq : squares) {
                    if (sq == null || sq.isLocked() || sq.getCoordinate() == null) continue;
                    probeFrom = pushOrigin(sq.getCoordinate(), sq.getDirection());
                    break;
                }
                Player<?> pushedProbe = (probeFrom != null) ? game.getFieldModel().getPlayer(probeFrom) : null;
                String defenderId = (pushedProbe != null) ? pushedProbe.getId() : null;
                FieldCoordinate chosen =
                    heuristic.pushbackChoice(game, attackerId, defenderId, unlocked);
                for (com.fumbbl.ffb.PushbackSquare sq : squares) {
                    if (sq == null || sq.isLocked() || sq.getCoordinate() == null) continue;
                    if (sq.getCoordinate().equals(chosen)) { best = sq; break; }
                }
            }
        }
        if (best == null && squares != null) {
            for (com.fumbbl.ffb.PushbackSquare sq : squares) {
                if (sq == null || sq.isLocked() || sq.getCoordinate() == null) continue;
                if (best == null
                        || sq.getCoordinate().getX() < best.getCoordinate().getX()
                        || (sq.getCoordinate().getX() == best.getCoordinate().getX()
                            && sq.getCoordinate().getY() < best.getCoordinate().getY())) {
                    best = sq;
                }
            }
        }
        if (best == null) {
            System.err.println("PUSHBACK_NO_SQUARES — deselecting");
            MatchRunner.inject(gameState, new ClientCommandActingPlayer(null, null, false));
            return;
        }
        FieldCoordinate to = best.getCoordinate();
        FieldCoordinate from = pushOrigin(to, best.getDirection());
        Player<?> pushed = (from != null) ? game.getFieldModel().getPlayer(from) : null;
        if (pushed == null) {
            System.err.println("PUSHBACK_NO_PUSHED_PLAYER to=" + to + " dir=" + best.getDirection());
            game.setDialogParameter(null);
            return;
        }
        boolean homeChoice = best.isHomeChoice();
        com.fumbbl.ffb.Pushback pushback = new com.fumbbl.ffb.Pushback(pushed.getId(), to);
        // StepPushback transforms commands from the away side back to canonical, so the
        // away choice must be sent in the away team's mirrored view.
        if (!homeChoice) pushback = pushback.transform();
        if (DEBUG) System.err.println("JAVA_PUSHBACK pushed=" + pushed.getId() + " to=(" + to.getX() + "," + to.getY() + ") homeChoice=" + homeChoice);
        MatchRunner.injectForTeam(gameState,
            new com.fumbbl.ffb.net.commands.ClientCommandPushback(pushback), homeChoice);
    }

    /** The square a push into `to` along `direction` originates from. */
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

    /**
     * Drop snapshot actions no longer legal this turn (AGENT_CONTRACT.md §5) — the
     * eligible list is captured at turn start, so Blitz/Block/Pass/HandOver/Foul
     * entries may have been consumed by an earlier activation. Mirrors Rust's
     * RandomAgent::filter_stale_actions exactly; both sides must keep the action
     * pick's N identical. Move/StandUp always survive, so the result is never empty.
     *
     * FOUL survives a spent team foul for an allowsAdditionalFoul player (Sneakiest of the Lot,
     * BACKLOG §M 2b(t)): the engine accepts it -- StepInitSelecting (bb2020 :203, bb2025 :221)
     * `!isFoulUsed() || hasSkillProperty(allowsAdditionalFoul)`, the client's LogicModule :363.
     */
    private static PlayerAction[] filterStaleActions(Game game, String playerId, PlayerAction[] actions) {
        Player<?> actor = game.getPlayerById(playerId);
        boolean additionalFoul = actor != null
            && actor.hasSkillProperty(com.fumbbl.ffb.model.property.NamedProperties.allowsAdditionalFoul);
        TurnData td = game.isHomePlaying() ? game.getTurnDataHome() : game.getTurnDataAway();
        List<PlayerAction> live = new ArrayList<>();
        // Non-REGULAR window modes (PASS_BLOCK): the harness contract shrinks the list to
        // MOVE + the UseSkill specials. A window Block/Blitz/Foul was always a
        // declare-then-deselect no-op, and a window BLITZ against the SUSPENDED THROWER
        // re-fires CONFIRM_END_ACTION forever (dark_elf bb2020 seed 61: this harness hit its
        // 2M-iteration cap). Rust's RandomAgent applies the identical filter so idx % N stays
        // aligned.
        if (game.getTurnMode() == com.fumbbl.ffb.TurnMode.PASS_BLOCK) {
            for (PlayerAction a : actions) {
                if (a == PlayerAction.MOVE || a == PlayerAction.TREACHEROUS || a == PlayerAction.BLACK_INK) {
                    live.add(a);
                }
            }
            return live.toArray(new PlayerAction[0]);
        }
        for (PlayerAction a : actions) {
            boolean keep;
            switch (a) {
                case BLOCK:
                case BLITZ:
                case STAND_UP_BLITZ:
                    keep = !td.isBlitzUsed();
                    break;
                case PASS:
                case HAIL_MARY_PASS:
                    keep = !td.isPassUsed();
                    break;
                case HAND_OVER:
                    keep = !td.isHandOverUsed();
                    break;
                case FOUL:
                    keep = !td.isFoulUsed() || additionalFoul;
                    break;
                case THROW_TEAM_MATE:
                    // BB2016 spends the team's PASS action on a Throw Team-Mate: bb2016
                    // ThrowTeamMateBehaviour does turnData.setPassUsed(true), and bb2016
                    // StepInitSelecting REJECTS CLIENT_THROW_TEAM_MATE while
                    // `!game.getTurnData().isPassUsed()` is false. Filtering only on isTtmUsed() let
                    // this runner re-declare a second TTM in the same turn forever - the step never
                    // advanced and the game died on STUCK_STEP: INIT_SELECTING (ogre bb2016 seed 1:
                    // TTMs declared at i=2 and i=6, then ~500 spins). Later editions keep the
                    // separate ttmUsed flag.
                    //
                    // BB2020 does the same as BB2016: `bb2020/ThrowTeamMateBehaviour` calls
                    // setPassUsed(true), and `bb2020/TtmMechanic.isTtmAvailable` is literally
                    // `!turnData.isPassUsed()`. Only BB2025 tracks TTM on its own flag. Excluding
                    // BB2020 here reproduced the bb2016 symptom exactly, once BB2020 could throw at
                    // all: the runner re-declared a TTM whose command StepInitSelecting then
                    // refused, and 9 of 10 ogre bb2020 seeds died on
                    // `STUCK_STEP: INIT_SELECTING unadvanced for 501 iters`.
                    keep = isBb2025(game) ? !td.isTtmUsed() : (!td.isTtmUsed() && !td.isPassUsed());
                    break;
                case KICK_TEAM_MATE:
                    // BB2016 spends the team's BLITZ on a Kick Team-Mate
                    // (bb2016/TtmMechanic.isKtmAvailable is !turnData.isBlitzUsed()); BB2020 and
                    // BB2025 track it on their own flag.
                    keep = isBb2016(game) ? !td.isBlitzUsed() : !td.isKtmUsed();
                    break;
                default:
                    keep = true;
                    break;
            }
            if (keep) live.add(a);
        }
        return live.toArray(new PlayerAction[0]);
    }

    /**
     * The TRR half of a block-roll dialog. All three editions show ONE dialog carrying the dice
     * AND the re-roll options; the client answers it with either a die choice or a re-roll
     * command. This asks the re-roll question first and, on an acceptance, answers with
     * {@code ReRollSources.TEAM_RE_ROLL} -- Java's {@code AbstractStepWithReRoll} then sets
     * BLOCK/TEAM_RE_ROLL, {@code useReRoll} spends the re-roll (rolling Loner for a carrier who
     * has it) and the step rolls the block dice again and re-shows the dialog, this time with an
     * empty property list.
     *
     * <p>There is no decline command: {@code sendUseReRoll(BLOCK, null)} drives
     * {@code doRoll = false} -> {@code showBlockRollDialog(true)} -> the same dialog forever. A
     * decline is therefore expressed as the DIE CHOICE, which is what the caller falls through to.
     *
     * <p>Rust mirrors the pair as two prompts -- {@code AgentPrompt::ReRollOffer{action:"BLOCK"}}
     * then {@code AgentPrompt::BlockChoice} -- in this order, so both engines spend the same two
     * sampler draws on a decline and the same one on an acceptance.
     * {@code reRollSourceFor} returns null without consulting the heuristic when the option is
     * absent or the {@code reroll} class is off, so every lower rung keeps its byte-matched stream.
     *
     * @return true when a re-roll was requested and the dialog answered; false to fall through to
     *         the die choice.
     */
    private boolean answerBlockReRoll(boolean teamReRollOption, IDialogParameter dialog,
            Game game, GameState gameState) {
        com.fumbbl.ffb.ReRollSource source =
            reRollSourceFor(game, com.fumbbl.ffb.ReRolledActions.BLOCK, teamReRollOption);
        if (source == null) {
            return false;
        }
        comm.clearCaptured();
        comm.sendUseReRoll(com.fumbbl.ffb.ReRolledActions.BLOCK, source);
        injectCaptured(dialog, game, gameState);
        return true;
    }

    /**
     * The SKILL half of a block-roll dialog (BACKLOG §K item 6): Brawler and Pro, asked after the
     * TRR half and before the die choice. A fixed rule with ZERO sampler draws, mirrored by Rust's
     * {@code heuristic_agent::block_skill_reroll_answer} on {@code AgentPrompt::BlockSkillReRoll}:
     * only on the attacker's own choice and only when every die is a Skull or Both Down; Brawler
     * first (when offered and a Both Down shows), else Pro on the first Skull (else the first Both
     * Down). Off unless the heuristic owns the {@code reroll} class, so the random contract and the
     * lower rungs keep their streams.
     *
     * @return true when a skill re-roll was sent; false to fall through to the die choice.
     */
    /**
     * The gate of {@link #answerBlockSkillReRoll} without the answer: the heuristic owns the
     * {@code reroll} class, the attacker chooses, and every die is a Skull or Both Down (Rust
     * {@code heuristic_agent::block_skill_reroll_answer}).
     */
    private boolean blockSkillReRollWanted(int nrOfDice, int[] blockRoll, Game game) {
        if (heuristic == null
            || !heuristic.handles(com.fumbbl.ffb.ai.parity.heuristic.PromptClass.RE_ROLL_OFFER)
            || nrOfDice < 0 || blockRoll == null || blockRoll.length == 0) {
            return false;
        }
        com.fumbbl.ffb.factory.BlockResultFactory brf =
            game.getFactory(com.fumbbl.ffb.FactoryType.Factory.BLOCK_RESULT);
        for (int roll : blockRoll) {
            com.fumbbl.ffb.BlockResult r = brf.forRoll(roll);
            if (r != com.fumbbl.ffb.BlockResult.SKULL && r != com.fumbbl.ffb.BlockResult.BOTH_DOWN) {
                return false;
            }
        }
        return true;
    }

    private boolean answerBlockSkillReRoll(int nrOfDice, int[] blockRoll, boolean brawler, boolean pro,
            String singleBlockDie, boolean multiBlockDice,
            IDialogParameter dialog, Game game, GameState gameState) {
        if (heuristic == null
            || !heuristic.handles(com.fumbbl.ffb.ai.parity.heuristic.PromptClass.RE_ROLL_OFFER)
            || (!brawler && !pro && singleBlockDie == null && !multiBlockDice)
            || nrOfDice < 0 || blockRoll == null || blockRoll.length == 0) {
            return false;
        }
        com.fumbbl.ffb.factory.BlockResultFactory brf =
            game.getFactory(com.fumbbl.ffb.FactoryType.Factory.BLOCK_RESULT);
        int firstSkull = -1, firstBothDown = -1;
        for (int i = 0; i < blockRoll.length; i++) {
            com.fumbbl.ffb.BlockResult r = brf.forRoll(blockRoll[i]);
            if (r == com.fumbbl.ffb.BlockResult.SKULL) {
                if (firstSkull < 0) firstSkull = i;
            } else if (r == com.fumbbl.ffb.BlockResult.BOTH_DOWN) {
                if (firstBothDown < 0) firstBothDown = i;
            } else {
                return false;
            }
        }
        comm.clearCaptured();
        if (brawler && firstBothDown >= 0) {
            comm.sendUseBrawler(null);
        } else if (pro) {
            comm.sendUseProReRollForBlock(firstSkull >= 0 ? firstSkull : (firstBothDown >= 0 ? firstBothDown : 0));
        } else if (singleBlockDie != null) {
            // BACKLOG §M: Unstoppable Momentum / Woodland Fury / Lord of Chaos / Working in Tandem.
            com.fumbbl.ffb.factory.ReRollSourceFactory rsf =
                game.getFactory(com.fumbbl.ffb.FactoryType.Factory.RE_ROLL_SOURCE);
            comm.sendUseSingleBlockDieReRollForBlock(
                firstSkull >= 0 ? firstSkull : (firstBothDown >= 0 ? firstBothDown : 0),
                rsf.forName(singleBlockDie));
        } else if (multiBlockDice) {
            // BACKLOG §M: Savage Blow on every die (all of them are Skull / Both Down here).
            int[] all = new int[blockRoll.length];
            for (int i = 0; i < all.length; i++) all[i] = i;
            comm.sendUseMultiBlockDiceReRoll(all);
        } else {
            return false;
        }
        injectCaptured(dialog, game, gameState);
        return true;
    }

    /**
     * The block-die index to send. Delegates to the heuristic agent when the {@code blockchoice}
     * class is switched on, and otherwise answers 0 — the value the byte-matched random parity
     * contract picks, so switching the class off leaves the existing gate untouched.
     *
     * <p>{@code nrOfDice < 0} means the dice are "against" the attacker and the DEFENDING coach
     * chooses; Rust carries that as {@code own_choice = nr_of_dice >= 0} and flips every weight.
     */
    private int heuristicBlockChoice(Game game, int nrOfDice, int[] blockRoll) {
        // Snapshot the defender's square BEFORE the push, for the follow-up arm. Unconditional:
        // the two classes are switched on independently.
        Player<?> preDefender = game.getPlayerById(game.getDefenderId());
        defenderPositionAtBlock = (preDefender != null)
            ? game.getFieldModel().getPlayerCoordinate(preDefender) : null;
        if (heuristic == null
            || !heuristic.handles(com.fumbbl.ffb.ai.parity.heuristic.PromptClass.BLOCK_CHOICE)
            || blockRoll == null
            || blockRoll.length == 0) {
            return 0;
        }
        String attackerId = (game.getActingPlayer() != null)
            ? game.getActingPlayer().getPlayerId() : null;
        return heuristic.blockChoice(game, attackerId, game.getDefenderId(), blockRoll,
            nrOfDice >= 0);
    }

    /**
     * The re-roll source to answer a re-roll offer with, or null to DECLINE.
     *
     * <p>The random parity contract always declines (AGENT_CONTRACT.md section 7) and that is still
     * what happens whenever the heuristic driver is absent or does not own the `reroll` class --
     * so tier 2, tier 3 and every lower rung keep their existing byte-matched streams.
     *
     * <p>When it DOES own the class, the decision comes from the mirrored scorer and an acceptance
     * is answered with the team re-roll, which is the source Rust's engine consumes for the
     * "TRR" ReRollSource its ask_for_reroll_if_available publishes.
     */
    /**
     * BACKLOG §M phase 2b(a): a re-roll dialog that lists a {@code canRerollSingleDieOncePerPeriod}
     * skill (Halfling Luck, Thinking Man's Troll, bb2020 Consummate Professional) is answered with
     * that skill -- CLIENT_USE_SKILL, as {@code DialogReRollHandler} sends it -- ahead of the team
     * re-roll, with ZERO sampler draws. Only when the heuristic owns the re-roll class, exactly like
     * {@link #reRollSourceFor}, so the random contract and lower rungs keep their streams. Mirrored
     * by Rust {@code heuristic_agent} (ReRollOffer.re_roll_skill -> Action::UseSkillReRoll).
     */
    private boolean usesSingleDieSkillReRoll(com.fumbbl.ffb.model.skill.Skill skill,
            com.fumbbl.ffb.ReRolledAction action, GameState gameState) {
        if (heuristic == null
            || !heuristic.handles(com.fumbbl.ffb.ai.parity.heuristic.PromptClass.RE_ROLL_OFFER)
            || skill == null) {
            return false;
        }
        com.fumbbl.ffb.server.step.IStep step = gameState.getCurrentStep();
        if (skill.hasSkillProperty(com.fumbbl.ffb.model.property.NamedProperties.canRerollSingleDieOncePerPeriod)
            // Only AbstractStepWithReRoll has the CLIENT_USE_SKILL arm that turns the skill into a
            // re-roll source; bb2025 StepApothecary / StepApothecaryMultiple extend AbstractStep and
            // would ignore it and stall (STUCK_STEP APOTHECARY). Rust strips the skill there.
            && step instanceof com.fumbbl.ffb.server.step.AbstractStepWithReRoll) {
            return true;
        }
        // BACKLOG §M phase 2b(v): bb2020 + bb2025 StepHypnoticGaze handle CLIENT_USE_SKILL
        // themselves (setReRollSource(skill.getRerollSource(HYPNOTIC_GAZE))), so the listed
        // action-keyed skill (Mesmerizing Dance) is used too, draw-free. No other step has such an
        // arm for an action-keyed skill (Java would stall); bb2016 StepHypnoticGaze has none.
        // Mirrored by Rust util_server_re_roll (gaze_skill -> ReRollOffer.re_roll_skill).
        return action == com.fumbbl.ffb.ReRolledActions.HYPNOTIC_GAZE
            && skill.getRerollSource(action) != null
            && (step instanceof com.fumbbl.ffb.server.step.bb2020.move.StepHypnoticGaze
                || step instanceof com.fumbbl.ffb.server.step.bb2025.move.StepHypnoticGaze);
    }

    private com.fumbbl.ffb.ReRollSource reRollSourceFor(
            Game game, com.fumbbl.ffb.ReRolledAction action, boolean teamReRollOption) {
        if (heuristic == null
            || !heuristic.handles(com.fumbbl.ffb.ai.parity.heuristic.PromptClass.RE_ROLL_OFFER)) {
            return null;
        }
        if (!teamReRollOption) {
            return null;
        }
        return heuristic.useReRoll(game, action) ? com.fumbbl.ffb.ReRollSources.TEAM_RE_ROLL : null;
    }

    /** Sort players by their coordinate (x, y) ascending — AGENT_CONTRACT.md §6. */
    private static void sortPlayersByCoordinate(List<Player<?>> players, FieldModel fm) {
        players.sort(Comparator.comparingInt((Player<?> p) -> {
            FieldCoordinate c = fm.getPlayerCoordinate(p);
            return c != null ? c.getX() : Integer.MAX_VALUE;
        }).thenComparingInt((Player<?> p) -> {
            FieldCoordinate c = fm.getPlayerCoordinate(p);
            return c != null ? c.getY() : Integer.MAX_VALUE;
        }));
    }

    /** The acting team's player coordinate, or null when off-pitch/unknown. */
    private static FieldCoordinate playerCoordinate(Game game, String playerId) {
        Player<?> p = game.getPlayerById(playerId);
        return (p != null) ? game.getFieldModel().getPlayerCoordinate(p) : null;
    }

    /**
     * After a player is activated for Move, send a concrete 1-step move command.
     * Uses actionRng to pick an adjacent empty square, matching Rust's
     * RandomAgent::compute_follow_up() which uses action_rng for legal_move_targets().
     *
     * Field: x in [0, 25], y in [0, 14] (same as Rust's FIELD_WIDTH=26, FIELD_HEIGHT=15).
     * Occupancy: any player (home or away) at the target square makes it illegal.
     * Sort: by (x, y) before picking — matches Rust's sorted target list.
     */
    /**
     * The eight neighbours of {@code from} that are on pitch, unoccupied by ANY player, and not
     * already on the planned path — coordinate-sorted.
     *
     * <p>Byte-mirror of Rust's {@code random_agent::free_neighbours}. This was the inline loop
     * inside {@link #sendMoveAction}; it is factored out so the {@code --multimove} spike walks by
     * exactly the same rule at every step rather than a second, subtly different one.
     *
     * <p>Sorted by {@code (x, y)} and never by player id — AGENT_CONTRACT.md section 6.
     */
    private static List<FieldCoordinate> freeNeighbours(
            Game game, FieldCoordinate from, List<FieldCoordinate> exclude) {
        com.fumbbl.ffb.model.FieldModel fm = game.getFieldModel();
        int[] dx = {0, 1, 1, 1, 0, -1, -1, -1};  // N, NE, E, SE, S, SW, W, NW
        int[] dy = {-1, -1, 0, 1, 1, 1, 0, -1};
        List<FieldCoordinate> targets = new ArrayList<>();
        for (int i = 0; i < 8; i++) {
            int nx = from.getX() + dx[i];
            int ny = from.getY() + dy[i];
            if (nx < 0 || nx > 25 || ny < 0 || ny > 14) { continue; }
            FieldCoordinate nc = new FieldCoordinate(nx, ny);
            boolean occupied = false;
            for (com.fumbbl.ffb.model.Player<?> p : game.getTeamHome().getPlayers()) {
                if (nc.equals(fm.getPlayerCoordinate(p))) { occupied = true; break; }
            }
            if (!occupied) {
                for (com.fumbbl.ffb.model.Player<?> p : game.getTeamAway().getPlayers()) {
                    if (nc.equals(fm.getPlayerCoordinate(p))) { occupied = true; break; }
                }
            }
            if (occupied || exclude.contains(nc)) { continue; }
            targets.add(nc);
        }
        // Sort by (x, y) — matches Rust's .sort_by_key(|c| (c.x, c.y))
        targets.sort(Comparator.comparingInt(FieldCoordinate::getX).thenComparingInt(FieldCoordinate::getY));
        return targets;
    }

    /**
     * The squares a player who has DECLARED a jump may land on: empty, on pitch, within two steps,
     * and accepted by the edition's {@code JumpMechanic.isValidJump}.
     *
     * <p>Java: the {@code steps = jumping ? 2 : 1} arm of
     * {@code UtilServerPlayerMove.updateMoveSquares} plus {@code addMoveSquare}'s
     * {@code if (jumping && !jumpMechanic.isValidJump(...)) return;} guard. Rust
     * {@code legal_actions::jump_move_targets}, which the Rust engine offers at the same prompt.
     */
    private static List<FieldCoordinate> jumpTargets(Game game, String playerId,
            FieldCoordinate start) {
        com.fumbbl.ffb.model.Player<?> player = game.getPlayerById(playerId);
        List<FieldCoordinate> targets = new ArrayList<>();
        if (player == null) {
            return targets;
        }
        com.fumbbl.ffb.mechanics.JumpMechanic mechanic =
            (com.fumbbl.ffb.mechanics.JumpMechanic) game
                .getFactory(com.fumbbl.ffb.FactoryType.Factory.MECHANIC)
                .forName(com.fumbbl.ffb.mechanics.Mechanic.Type.JUMP.name());
        if (mechanic == null) {
            return targets;
        }
        com.fumbbl.ffb.model.FieldModel fm = game.getFieldModel();
        for (int dy = -2; dy <= 2; dy++) {
            for (int dx = -2; dx <= 2; dx++) {
                if (dx == 0 && dy == 0) {
                    continue;
                }
                int nx = start.getX() + dx;
                int ny = start.getY() + dy;
                if (nx < 0 || nx > 25 || ny < 0 || ny > 14) {
                    continue;
                }
                FieldCoordinate c = new FieldCoordinate(nx, ny);
                if (fm.getPlayer(c) != null) {
                    continue;
                }
                if (mechanic.isValidJump(game, player, start, c)) {
                    targets.add(c);
                }
            }
        }
        targets.sort(Comparator.comparingInt(FieldCoordinate::getX)
            .thenComparingInt(FieldCoordinate::getY));
        return targets;
    }

    /** The block/foul target the heuristic chose, for the phase-2 dispatch. */
    private String heuristicTarget;

    /**
     * Turn the agent's action name back into the engine's enum.
     *
     * <p>Rust names its choices after `PlayerActionChoice`; the engine names them after
     * `PlayerAction`, and a ball action is declared in its MOVE form because that is what gives a
     * movement phase before the give or throw.
     */
    private static PlayerAction actionFromName(String name) {
        switch (name) {
            case "Move":
                return PlayerAction.MOVE;
            case "StandUp":
                return PlayerAction.STAND_UP;
            case "Block":
                return PlayerAction.BLOCK;
            case "Blitz":
            case "StandUpBlitz":
                return PlayerAction.BLITZ_MOVE;
            case "Foul":
                return PlayerAction.FOUL_MOVE;
            case "HandOffMove":
                return PlayerAction.HAND_OVER_MOVE;
            case "PassMove":
                return PlayerAction.PASS_MOVE;
            case "HailMaryPass":
                return PlayerAction.HAIL_MARY_PASS;
            default:
                // The cases above are the DELIBERATE renames -- the ones where the agent's
                // vocabulary and the engine's differ on purpose. Everything else round-trips
                // through the enum's own name, because that is exactly what `nameForAgent` emits
                // for it (`default: return a.name()`).
                //
                // This used to `return PlayerAction.MOVE`, which silently turned every action
                // outside the nine into a plain move. The heuristic reaches them: the bb2025
                // amazon roster fields the star Estelle la Veneaux, whose BALEFUL_HEX the agent
                // picked and the harness declared as MOVE. Rust declared the real action, so the
                // two engines took different branches out of an IDENTICAL decision -- the same
                // shape as the HandOver bug recorded in `ActivationChoice.moveVariant`, where the
                // agent is right and the harness mistranslates it.
                try {
                    return PlayerAction.valueOf(name);
                } catch (IllegalArgumentException e) {
                    // Loud rather than silent: a name neither branch knows is a porting gap, and
                    // defaulting it to MOVE is what hid this one for three iterations.
                    System.err.println("UNMAPPED_AGENT_ACTION: " + name + " -- declaring MOVE");
                    return PlayerAction.MOVE;
                }
        }
    }

    /**
     * The star specials are declared as a COMMAND PAIR, not as an acting action.
     *
     * <p>Java's `StepInitSelecting` dispatches them only from `CLIENT_USE_SKILL`: the client sends
     * `ActingPlayer(MOVE)` and then `ClientCommandUseSkill(<the skill>)`, and the skill's property
     * is what sets `fDispatchPlayerAction`. Sending `ActingPlayer(BALEFUL_HEX)` on its own is
     * accepted and then does NOTHING -- measured on amazon bb2025 seed 5, where Java's pre- and
     * post-hash for the hex activation are identical while Rust's board changed.
     *
     * <p>The random path has always sent the pair (its own inline chain, a few hundred lines up);
     * the heuristic branch sent the bare declaration. This is that chain as a helper so the two
     * cannot drift again.
     *
     * @return true when the action was declared here, false to fall through to the plain
     *     `ActingPlayer(action)` declaration.
     */
    private boolean sendStarSpecialDeclaration(Game game, GameState gameState, String playerId,
            PlayerAction action) {
        com.fumbbl.ffb.model.property.ISkillProperty property;
        switch (action) {
            case BALEFUL_HEX:
                property = com.fumbbl.ffb.model.property.NamedProperties.canMakeOpponentMissTurn;
                break;
            case LOOK_INTO_MY_EYES:
                property = com.fumbbl.ffb.model.property.NamedProperties.canStealBallFromOpponent;
                break;
            case CATCH_OF_THE_DAY:
                property = com.fumbbl.ffb.model.property.NamedProperties.canGetBallOnGround;
                break;
            case THEN_I_STARTED_BLASTIN:
                property = com.fumbbl.ffb.model.property.NamedProperties.canBlastRemotePlayer;
                break;
            case RAIDING_PARTY:
                property = com.fumbbl.ffb.model.property.NamedProperties.canMoveOpenTeamMate;
                break;
            case BLACK_INK:
                // Kiroth's gaze. The heuristic declared it BARE (ActingPlayer(BLACK_INK)) and
                // phase 2's sendConcreteAction switch has no BLACK_INK case, so its default arm
                // DESELECTED the activation: the gaze silently never happened (dark_elf bb2020
                // seed 1 i=6 - probes in StepBlackInk and the phase-2 arm both never fired).
                // The RANDOM path already declares it as the command pair below; route the
                // heuristic through the same pair.
                property = com.fumbbl.ffb.model.property.NamedProperties.canGazeAutomatically;
                break;
            case AUTO_GAZE_ZOAT:
                // Zolcath's gaze - same shape as BLACK_INK (dark_elf bb2025 seed 1 i=9).
                property = com.fumbbl.ffb.model.property.NamedProperties.canGazeAutomaticallyThreeSquaresAway;
                break;
            case WISDOM_OF_THE_WHITE_DWARF: {
                // Grombrindal. Same command pair the RANDOM path's handleStep arm sends: the
                // client offers WISDOM from the ordinary action modules and sends
                // ClientCommandUseTeamMatesWisdom; the declared action stays MOVE. The heuristic
                // declared it BARE (ActingPlayer(WISDOM..)) and phase 2's sendConcreteAction has
                // no case, so the default arm DESELECTED it while Rust executed it (dwarf bb2025
                // seeds 3/19/20 at the first Wisdom declaration).
                MatchRunner.inject(gameState,
                    new ClientCommandActingPlayer(playerId, PlayerAction.MOVE, false));
                MatchRunner.inject(gameState,
                    new com.fumbbl.ffb.net.commands.ClientCommandUseTeamMatesWisdom());
                return true;
            }
            case THROW_KEG: {
                // Thorsson's Beer Barrel Bash. Same pair + target pick as the RANDOM path's
                // handleStep arm: targets are ThrowKegLogicModule.isValidTarget (distance <= 3,
                // base STANDING, opposing team), coordinate-sorted, ONE actionRng draw. The bare
                // heuristic declaration fell to phase 2's default DESELECT while Rust threw the
                // keg (dwarf bb2025 seed 2 i=2: Java no-ops the activation, Rust fumbles a keg).
                FieldModel kegFm = game.getFieldModel();
                FieldCoordinate kegCoord = playerCoordinate(game, playerId);
                Team kegOpponent = game.isHomePlaying() ? game.getTeamAway() : game.getTeamHome();
                List<Player<?>> kegTargets = new ArrayList<>();
                if (kegCoord != null) {
                    for (Player<?> op : kegOpponent.getPlayers()) {
                        FieldCoordinate oc = kegFm.getPlayerCoordinate(op);
                        PlayerState ops = kegFm.getPlayerState(op);
                        if (oc == null || ops == null) continue;
                        if (oc.distanceInSteps(kegCoord) <= 3
                            && ops.getBase() == PlayerState.STANDING) {
                            kegTargets.add(op);
                        }
                    }
                }
                sortPlayersByCoordinate(kegTargets, kegFm);
                if (kegTargets.isEmpty()) {
                    // No valid click for the coach: the declaration never completes. Deselect
                    // with NO kegIdx draw, exactly like the random path.
                    if (DEBUG) System.err.println("JAVA_KEG_DESELECT pid=" + playerId
                        + " (no valid keg target, heuristic)");
                    MatchRunner.inject(gameState, new ClientCommandActingPlayer(null, null, false));
                    return true;
                }
                int kegIdx = (int) Long.remainderUnsigned(actionRng.nextLong(), kegTargets.size());
                Player<?> kegTarget = kegTargets.get(kegIdx);
                if (DEBUG) System.err.println("JAVA_KEG_PICK pid=" + playerId + " N="
                    + kegTargets.size() + " idx=" + kegIdx + " target=" + kegTarget.getId()
                    + " (heuristic)");
                MatchRunner.inject(gameState,
                    new ClientCommandActingPlayer(playerId, PlayerAction.THROW_KEG, false));
                MatchRunner.inject(gameState,
                    new com.fumbbl.ffb.net.commands.ClientCommandThrowKeg(kegTarget.getId()));
                return true;
            }
            case TREACHEROUS: {
                // Hakflem's Treacherous (renegades bb2020 seed 97 i=1). Unlike every other star
                // special in this switch, the client declares Treacherous as a BALL action: it is
                // Treacherous itself that adds the pass entries to a non-carrier's menu, so the
                // command pair is ActingPlayer(PASS_MOVE) + UseSkill(treacherous) -- exactly what
                // the RANDOM path's handleStep arm sends. Declaring it with MOVE (the generic tail
                // below) would leave StepTreacherous.markActionUsed with a MOVE action and never
                // set turnData.passUsed. There was no case at all, so the heuristic path fell to
                // `default: return false` and declared TREACHEROUS BARE: StepInitSelecting never
                // saw a CLIENT_USE_SKILL, never dispatched, and phase 2 deselected the activation,
                // so Java no-opped it while Rust stabbed the ball carrier. Same family as
                // BLACK_INK / WISDOM_OF_THE_WHITE_DWARF / THROW_KEG above.
                Player<?> tp = game.getPlayerById(playerId);
                java.util.Optional<com.fumbbl.ffb.model.skill.Skill> tSkill =
                    com.fumbbl.ffb.util.UtilCards.getUnusedSkillWithProperty(tp,
                        com.fumbbl.ffb.model.property.NamedProperties.canStabTeamMateForBall);
                MatchRunner.inject(gameState,
                    new ClientCommandActingPlayer(playerId, PlayerAction.PASS_MOVE, false));
                if (tSkill.isPresent()) {
                    MatchRunner.inject(gameState, new com.fumbbl.ffb.net.commands.ClientCommandUseSkill(
                        tSkill.get(), true, playerId, null, false));
                }
                return true;
            }
            case PASS_MOVE: {
                // Shot to Nothing (§M): a pass declared by a player holding an unused
                // canGainHailMary skill goes out as the client's SHOT_TO_NOTHING pair
                // (SelectLogicModule): ActingPlayer(PASS_MOVE) + UseSkill(skill). The step
                // answers SKIP_STEP and keeps waiting, so phase 2 runs the pass exactly as for a
                // plain PASS_MOVE. Zero draws; mirrors heuristic_agent.rs with_shot_to_nothing.
                Player<?> sp = game.getPlayerById(playerId);
                java.util.Optional<com.fumbbl.ffb.model.skill.Skill> stn =
                    com.fumbbl.ffb.util.UtilCards.getUnusedSkillWithProperty(sp,
                        com.fumbbl.ffb.model.property.NamedProperties.canGainHailMary);
                if (!stn.isPresent()) {
                    return false;
                }
                MatchRunner.inject(gameState,
                    new ClientCommandActingPlayer(playerId, PlayerAction.PASS_MOVE, false));
                MatchRunner.inject(gameState, new com.fumbbl.ffb.net.commands.ClientCommandUseSkill(
                    stn.get(), true, playerId, null, false));
                return true;
            }
            case BLOCK: {
                // Chomp (§M): a Block by a player the bb2025 client would offer CHOMP to
                // (isSpecialBlockActionAvailable && canChomp, Monstrous Mouth) on a target he has
                // not chomped yet goes out as CHOMP + CLIENT_BLOCK(usingChomp). Zero draws;
                // mirrors heuristic_agent.rs chomp_applies.
                if (isBb2016(game) || heuristicTarget == null) {
                    return false;
                }
                Player<?> cp = game.getPlayerById(playerId);
                Player<?> ct = game.getPlayerById(heuristicTarget);
                PlayerState cps = cp == null ? null : game.getFieldModel().getPlayerState(cp);
                if (cp == null || ct == null || cps == null || cps.getBase() == PlayerState.PRONE
                    || game.getTurnMode() == com.fumbbl.ffb.TurnMode.BLITZ) {
                    return false;
                }
                if (isBb2025(game)
                    && cp.hasSkillProperty(com.fumbbl.ffb.model.property.NamedProperties.canPinPlayers)
                    && game.getFieldModel().notChomped(cp, ct)) {
                    MatchRunner.inject(gameState, new ClientCommandActingPlayer(playerId, PlayerAction.CHOMP, false));
                    MatchRunner.inject(gameState, new ClientCommandBlock(
                        playerId, heuristicTarget, false, false, false, false, true));
                    return true;
                }
                // The Flashing Blade (§M): isFlashingBladeAvailable (active, block allowed, not
                // prone, unused canStabAndMoveAfterwards) -> THE_FLASHING_BLADE + CLIENT_BLOCK with
                // usingStab (its client state is STAB). Mirrors heuristic_agent.rs flashing_blade_applies.
                if (cps.isActive()
                    && cp.hasUnusedSkillProperty(com.fumbbl.ffb.model.property.NamedProperties.canStabAndMoveAfterwards)) {
                    MatchRunner.inject(gameState,
                        new ClientCommandActingPlayer(playerId, PlayerAction.THE_FLASHING_BLADE, false));
                    MatchRunner.inject(gameState, new ClientCommandBlock(
                        playerId, heuristicTarget, true, false, false, false, false));
                    return true;
                }
                return false;
            }
            case MOVE: {
                // Vicious Vines (§M): a Move by a player the client would offer VICIOUS_VINES to
                // (LogicModule.isViciousVinesAvailable) goes out as VICIOUS_VINES + CLIENT_BLOCK on
                // the first coordinate-sorted opponent two squares away. Zero draws; mirrors
                // heuristic_agent.rs vicious_vines_target.
                Player<?> vp = game.getPlayerById(playerId);
                FieldModel vfm = game.getFieldModel();
                PlayerState vps = vp == null ? null : vfm.getPlayerState(vp);
                FieldCoordinate vpc = vp == null ? null : vfm.getPlayerCoordinate(vp);
                Player<?>[] vTargets = (vps == null || vpc == null || !vps.isActive()
                    || vps.getBase() != PlayerState.STANDING
                    || game.getTurnMode() == com.fumbbl.ffb.TurnMode.BLITZ
                    || !vp.hasUnusedSkillProperty(com.fumbbl.ffb.model.property.NamedProperties.canBlockOverDistance))
                    ? null
                    : com.fumbbl.ffb.util.UtilPlayer.findBlockablePlayersTwoSquaresAway(game,
                        game.getOtherTeam(vp.getTeam()), vpc);
                if (vTargets == null || vTargets.length == 0) {
                    // Incorporeal (§M): a Move by a player with an unused canAvoidDodging skill who
                    // starts in an opponent's tackle zone goes out as the client's MOVE +
                    // UseSkill(incorporeal) pair (MoveLogicModule). Zero draws; mirrors
                    // heuristic_agent.rs incorporeal_applies.
                    java.util.Optional<com.fumbbl.ffb.model.skill.Skill> inc = vp == null
                        ? java.util.Optional.empty()
                        : com.fumbbl.ffb.util.UtilCards.getUnusedSkillWithProperty(vp,
                            com.fumbbl.ffb.model.property.NamedProperties.canAvoidDodging);
                    if (inc.isPresent()
                        && com.fumbbl.ffb.util.UtilPlayer.findTacklezonePlayers(game, vp).length > 0) {
                        MatchRunner.inject(gameState, new ClientCommandActingPlayer(playerId, PlayerAction.MOVE, false));
                        MatchRunner.inject(gameState, new com.fumbbl.ffb.net.commands.ClientCommandUseSkill(
                            inc.get(), true, playerId, null, false));
                        return true;
                    }
                    return false;
                }
                List<Player<?>> vList = new ArrayList<>(java.util.Arrays.asList(vTargets));
                sortPlayersByCoordinate(vList, vfm);
                MatchRunner.inject(gameState,
                    new ClientCommandActingPlayer(playerId, PlayerAction.VICIOUS_VINES, false));
                MatchRunner.inject(gameState, new com.fumbbl.ffb.net.commands.ClientCommandBlock(
                    playerId, vList.get(0).getId(), false, false, false, false, false));
                return true;
            }
            case FOUL_MOVE: {
                // Kick 'em while they're down! (§M): a foul on an opponent ALREADY adjacent, by a
                // standing player whose Kick 'em is unused and who blocks like a chainsaw, goes
                // out as the client's KICK_EM_BLOCK declaration + CLIENT_BLOCK(usingChainsaw) on
                // that opponent (LogicModule.isKickEmAvailable, KickEmBlockLogicModule). Zero
                // draws; mirrors heuristic_agent.rs kick_em_applies.
                if (heuristicTarget == null) {
                    return false;
                }
                Player<?> kp = game.getPlayerById(playerId);
                Player<?> kt = game.getPlayerById(heuristicTarget);
                if (kp == null || kt == null) {
                    return false;
                }
                FieldModel kfm = game.getFieldModel();
                FieldCoordinate kpc = kfm.getPlayerCoordinate(kp);
                FieldCoordinate ktc = kfm.getPlayerCoordinate(kt);
                PlayerState kps = kfm.getPlayerState(kp);
                PlayerState kts = kfm.getPlayerState(kt);
                boolean kickEm = kpc != null && ktc != null && kps != null && kts != null
                    && kps.getBase() == PlayerState.STANDING
                    && kts.canBeFouled()
                    && kpc.isAdjacent(ktc)
                    && com.fumbbl.ffb.util.UtilCards.getUnusedSkillWithProperty(kp,
                        com.fumbbl.ffb.model.property.NamedProperties.canUseChainsawOnDownedOpponents).isPresent()
                    && kp.hasSkillProperty(com.fumbbl.ffb.model.property.NamedProperties.blocksLikeChainsaw);
                if (!kickEm) {
                    return false;
                }
                MatchRunner.inject(gameState,
                    new ClientCommandActingPlayer(playerId, PlayerAction.KICK_EM_BLOCK, false));
                MatchRunner.inject(gameState, new com.fumbbl.ffb.net.commands.ClientCommandBlock(
                    playerId, heuristicTarget, false, true, false, false, false));
                return true;
            }
            default:
                return false;
        }
        Player<?> p = game.getPlayerById(playerId);
        java.util.Optional<com.fumbbl.ffb.model.skill.Skill> skill =
            com.fumbbl.ffb.util.UtilCards.getUnusedSkillWithProperty(p, property);
        MatchRunner.inject(gameState, new ClientCommandActingPlayer(playerId, PlayerAction.MOVE, false));
        if (skill.isPresent()) {
            MatchRunner.inject(gameState, new com.fumbbl.ffb.net.commands.ClientCommandUseSkill(
                skill.get(), true, playerId, null, false));
        }
        return true;
    }

    /** Adapt the harness's eligible list to what the heuristic's chooser expects. */
    private List<com.fumbbl.ffb.ai.parity.heuristic.ActivationChoice.Eligible> eligibleFor(
            Game game, List<Object[]> remaining) {
        List<com.fumbbl.ffb.ai.parity.heuristic.ActivationChoice.Eligible> out = new ArrayList<>();
        FieldModel fm = game.getFieldModel();
        for (Object[] entry : remaining) {
            String pid = (String) entry[0];
            Player<?> p = game.getPlayerById(pid);
            if (p == null) {
                continue;
            }
            FieldCoordinate c = fm.getPlayerCoordinate(p);
            PlayerState st = fm.getPlayerState(p);
            if (c == null || st == null) {
                continue;
            }
            // SKIP_INACTIVE (AGENT_CONTRACT.md 2.4). StepInitSelecting only accepts a
            // CLIENT_ACTING_PLAYER whose `playerState.isActive()`; for anyone else the command is
            // ignored outright and the acting player stays null, so the activation is a silent
            // no-op. The random path picks such a player, burns its decisionRng call and re-picks;
            // the heuristic replaces that pick loop entirely, so it has to drop them here instead.
            if (!st.isActive()) {
                continue;
            }
            // The live actions, filtered exactly as the random path filters them: the eligible list
            // is a TURN-START snapshot, so a blitz or pass another player already spent has to be
            // dropped before the agent scores it.
            // A PRONE player's MOVE is really a STAND_UP. The engine keys the stand-up on
            // `playerAction.isStandingUp()`, which is true only for STAND_UP and STAND_UP_BLITZ,
            // so declaring a plain MOVE for a player on the ground never sets `setStandingUp(true)`
            // and the activation ends without him rising -- silently, which is why the random gate
            // never noticed that every prone player wastes his turn. Rust's eligible list names
            // them `StandUp` / `StandUpBlitz` and its scorer treats both as the standing action;
            // only the declaration differs, and it is the declaration the engine reads.
            boolean prone = st.getBase() == PlayerState.PRONE;
            List<String> actions = new ArrayList<>();
            for (PlayerAction a : filterStaleActions(game, pid, (PlayerAction[]) entry[1])) {
                // R3.2b / BACKLOG E13: a Throw / Kick Team-Mate with no throwable team-mate next
                // to him would be deselected the moment sendThrowTeamMateAction finds no target;
                // it is not a declaration the agent can make. Rust's heuristic drops it the same.
                if ((a == PlayerAction.THROW_TEAM_MATE || a == PlayerAction.THROW_TEAM_MATE_MOVE
                        || a == PlayerAction.KICK_TEAM_MATE || a == PlayerAction.KICK_TEAM_MATE_MOVE)
                        && throwTeamMateTargets(game, pid, c).isEmpty()) {
                    continue;
                }
                actions.add(nameForAgent(a));
            }
            if (actions.isEmpty()) {
                continue;
            }
            // The player's OWN attributes, not defaults: the mover model reads every one of them,
            // and the reach search reads Dodge and Sure Feet.
            out.add(new com.fumbbl.ffb.ai.parity.heuristic.ActivationChoice.Eligible(pid, p.getNr(),
                c, !st.isProneOrStunned() || st.isStunned(), hasNegatrait(p), actions,
                p.getMovementWithModifiers(), p.getAgilityWithModifiers(),
                p.getStrengthWithModifiers(),
                namedSkill(p, "Sure Hands"), namedSkill(p, "Side Step"), namedSkill(p, "Catch"),
                namedSkill(p, "Dodge"), namedSkill(p, "Sure Feet")));
        }
        return out;
    }

    /** The engine's enum, under the name the agent's enumeration switches on. */
    private static String nameForAgent(PlayerAction a) {
        switch (a) {
            case MOVE: return "Move";
            case STAND_UP: return "StandUp";
            case BLOCK: return "Block";
            case BLITZ: case BLITZ_MOVE: return "Blitz";
            case STAND_UP_BLITZ: return "StandUpBlitz";
            case FOUL: case FOUL_MOVE: return "Foul";
            case HAND_OVER: case HAND_OVER_MOVE: return "HandOver";
            case PASS: case PASS_MOVE: return "Pass";
            case HAIL_MARY_PASS: return "HailMaryPass";
            default: return a.name();
        }
    }

    /** Does this player have the named skill, temporary grants included? */
    private static boolean namedSkill(Player<?> p, String name) {
        for (com.fumbbl.ffb.model.skill.Skill s : p.getSkillsIncludingTemporaryOnes()) {
            if (s != null && name.equals(s.getName())) {
                return true;
            }
        }
        return false;
    }

    /**
     * {@link #nameForAgent} for a player who is on the ground, mirroring Rust's own eligible list
     * for a prone player: {@code [StandUp, StandUpBlitz]}.
     */
    private static String standUpNameForAgent(PlayerAction a) {
        switch (a) {
            case MOVE: case STAND_UP: return "StandUp";
            case BLITZ: case BLITZ_MOVE: case STAND_UP_BLITZ: return "StandUpBlitz";
            default: return nameForAgent(a);
        }
    }

    /**
     * Rust {@code has_negatrait}: the traits that make an activation likely to be wasted.
     *
     * <p>Rust matches on {@code SkillId}, which is edition-independent; this side matches on the
     * skill's DISPLAY NAME, and several of these traits are spelled differently per edition:
     * {@code Bone-Head}/{@code Bone Head} and {@code Blood Lust} (bb2016
     * {@code skill/bb2016/BloodLust}) vs {@code Bloodlust} (bb2020+ {@code skill/mixed/Bloodlust}).
     * Missing one spelling silently drops the 0.55 negatrait discount on that edition only: every
     * vampire on the pitch was priced 0.402 here and 0.2571 in Rust, and vampire bb2020/bb2025 was
     * 0/100 from the FIRST activation of every seed.
     */
    private static boolean hasNegatrait(Player<?> p) {
        for (com.fumbbl.ffb.model.skill.Skill s : p.getSkillsIncludingTemporaryOnes()) {
            if (s == null) {
                continue;
            }
            String n = s.getName();
            if ("Bone Head".equals(n) || "Bone-Head".equals(n) || "Really Stupid".equals(n)
                || "Wild Animal".equals(n) || "Take Root".equals(n) || "Blood Lust".equals(n)
                || "Bloodlust".equals(n)) {
                return true;
            }
        }
        return false;
    }

    /**
     * The immediate form of a ball action, for the paths that declared a MOVE variant but have no
     * plan to run up with. Keeps the two arms above from duplicating the routing.
     */
    private void sendBallAction(Game game, GameState gameState, String playerId, PlayerAction pa) {
        if (pa == PlayerAction.HAND_OVER_MOVE) {
            sendHandOverAction(game, gameState, playerId);
        } else {
            sendPassAction(game, gameState, playerId);
        }
    }

    private void sendMoveAction(Game game, GameState gameState, String playerId) {
        com.fumbbl.ffb.model.FieldModel fm = game.getFieldModel();
        // Find the player's current coordinate
        FieldCoordinate coord = null;
        Team team = game.isHomePlaying() ? game.getTeamHome() : game.getTeamAway();
        for (com.fumbbl.ffb.model.Player<?> p : team.getPlayers()) {
            if (p.getId().equals(playerId)) {
                coord = fm.getPlayerCoordinate(p);
                break;
            }
        }
        if (coord == null) {
            // No coordinate: deselect instead
            MatchRunner.inject(gameState, new ClientCommandActingPlayer(null, null, false));
            return;
        }

        List<FieldCoordinate> targets = game.getActingPlayer() != null
            && game.getActingPlayer().isJumping()
            ? jumpTargets(game, playerId, coord)
            : freeNeighbours(game, coord, java.util.Collections.emptyList());

        // The heuristic replays the plan its activation made, rather than picking a neighbour.
        if (activation != null) {
            com.fumbbl.ffb.ai.parity.heuristic.MoveReplay.Verdict v =
                activation.replayMove(game, playerId, targets);
            List<FieldCoordinate> path;
            switch (v) {
                case DELIVER_PATH:
                    path = activation.takePath();
                    break;
                case DECLARE_JUMP:
                    // BACKLOG E12. The jump declaration IS a ClientCommandActingPlayer re-sent for
                    // the player who is already acting, with jumping = true and the SAME
                    // PlayerAction (sending MOVE here would downgrade a BLITZ_MOVE).
                    // `StepInitMoving`'s CLIENT_ACTING_PLAYER arm routes it through
                    // `UtilServerSteps.changePlayerAction`, which sets `ActingPlayer.jumping` and
                    // recomputes the move squares as the distance-2 jump squares. The step then
                    // waits with an empty move stack, so the harness comes straight back here and
                    // the path is delivered on the next iteration.
                    probeMoveVerdict(playerId, coord, "DECLARE_JUMP", targets);
                    // BACKLOG §M 2b(f), zero draws, mirrored in heuristic_agent.rs: an unused
                    // Bounding Leap (canIgnoreJumpModifiers) is declared WITH the jump -- the
                    // client's BOUNDING_LEAP action (MoveLogicModule), CLIENT_USE_SKILL, whose
                    // StepInitMoving arm sets jumping + jumpsWithoutModifiers.
                    com.fumbbl.ffb.model.skill.Skill boundingLeap =
                        com.fumbbl.ffb.util.UtilCards.getUnusedSkillWithProperty(game.getActingPlayer(),
                            com.fumbbl.ffb.model.property.NamedProperties.canIgnoreJumpModifiers);
                    if (boundingLeap != null) {
                        MatchRunner.inject(gameState, new com.fumbbl.ffb.net.commands.ClientCommandUseSkill(
                            boundingLeap, true, playerId, null, false));
                        return;
                    }
                    MatchRunner.inject(gameState, new ClientCommandActingPlayer(playerId,
                        game.getActingPlayer().getPlayerAction(), true));
                    return;
                case USE_FUMBLEROOSKIE:
                    // BACKLOG §K item 6. CLIENT_USE_FUMBLEROOSKIE leaves StepInitSelecting /
                    // StepInitMoving waiting (UNHANDLED_COMMAND), so the harness comes straight
                    // back here with the pending flag set and delivers the path.
                    probeMoveVerdict(playerId, coord, "USE_FUMBLEROOSKIE", targets);
                    MatchRunner.inject(gameState,
                        new com.fumbbl.ffb.net.commands.ClientCommandUseFumblerooskie());
                    return;
                case FIRE_TERMINAL:
                    probeMoveVerdict(playerId, coord, "FIRE_TERMINAL", targets);
                    activation.markFired();
                    sendPlanTerminal(game, gameState, playerId);
                    return;
                case END_PLAYER_ACTION:
                    probeMoveVerdict(playerId, coord, "EndPlayerAction", targets);
                    MatchRunner.inject(gameState,
                        new ClientCommandActingPlayer(null, null, false));
                    return;
                default:
                    path = activation.replan(game, playerId, targets);
                    break;
            }
            if (path.isEmpty()) {
                probeMovePath(playerId, coord, null, targets);
                MatchRunner.inject(gameState, new ClientCommandActingPlayer(null, null, false));
                return;
            }
            probeMovePath(playerId, coord, path, targets);
            sendPath(game, gameState, playerId, coord, path);
            return;
        }

        if (DEBUG) System.err.println("JAVA_SMA pid=" + playerId + " coord=" + coord.getX() + "," + coord.getY() + " targets=" + targets.size() + " isHome=" + game.isHomePlaying());

        if (targets.isEmpty()) {
            // No adjacent empty square: deselect (player stays, activation counted but no move)
            MatchRunner.inject(gameState, new ClientCommandActingPlayer(null, null, false));
            return;
        }

        // Pick random target using actionRng (matches Rust's action_rng.pick_action(targets.len()))
        int idx = (int) Long.remainderUnsigned(actionRng.nextLong(), targets.size());
        FieldCoordinate target = targets.get(idx);
        if (DEBUG) System.err.println("JAVA_PICK pid=" + playerId + " N=" + targets.size() + " idx=" + idx + " t=(" + target.getX() + "," + target.getY() + ")");

        // The planned path. One square unless the --multimove spike is on, in which case keep
        // walking by the SAME candidate rule, one actionRng draw per extra square, capped at the
        // player's MA + 2 (the two rushes) so we never propose a path the engine must refuse.
        // Byte-mirror of RandomAgent::extend_multimove.
        List<FieldCoordinate> path = new ArrayList<>();
        path.add(target);
        if (multimove > 1) {
            com.fumbbl.ffb.model.Player<?> mover = game.getPlayerById(playerId);
            int ma = (mover != null) ? mover.getMovementWithModifiers() : 0;
            ActingPlayer ap = game.getActingPlayer();
            int spent = (ap != null) ? ap.getCurrentMove() : 0;
            int budget = Math.max(0, ma + 2 - spent);
            int want = Math.min(multimove, budget);
            while (path.size() < want) {
                FieldCoordinate from = path.get(path.size() - 1);
                List<FieldCoordinate> cands = freeNeighbours(game, from, path);
                if (cands.isEmpty()) { break; }
                int k = (int) Long.remainderUnsigned(actionRng.nextLong(), cands.size());
                path.add(cands.get(k));
            }
        }
        sendPath(game, gameState, playerId, coord, path);
    }

    /**
     * Send the terminal action the plan was made FOR.
     *
     * <p>The plan's target is the victim or receiver chosen at activation, so nothing is re-decided
     * here — that is the whole point of carrying a plan. The pass coordinate is framed for the
     * away coach exactly as the random path frames it.
     */
    private void sendPlanTerminal(Game game, GameState gameState, String playerId) {
        com.fumbbl.ffb.ai.parity.heuristic.ActivationDriver.Plan p = activation.plan();
        if (p == null || p.target == null) {
            MatchRunner.inject(gameState, new ClientCommandActingPlayer(null, null, false));
            return;
        }
        switch (p.kind) {
            case BLITZ:
                MatchRunner.inject(gameState, new ClientCommandBlock(playerId, p.target,
                    false, false, false, false, false));
                break;
            case FOUL:
                MatchRunner.inject(gameState, new ClientCommandFoul(playerId, p.target, false));
                break;
            case PASS: {
                Player<?> rcv = game.getPlayerById(p.target);
                FieldCoordinate rc = (rcv != null)
                    ? game.getFieldModel().getPlayerCoordinate(rcv) : null;
                if (rc == null) {
                    MatchRunner.inject(gameState, new ClientCommandActingPlayer(null, null, false));
                    return;
                }
                boolean isHome = game.isHomePlaying();
                MatchRunner.inject(gameState,
                    new ClientCommandPass(playerId, isHome ? rc : rc.transform()));
                break;
            }
            case HAND_OFF:
                MatchRunner.inject(gameState, new ClientCommandHandOver(playerId, p.target));
                break;
            default:
                MatchRunner.inject(gameState, new ClientCommandActingPlayer(null, null, false));
                break;
        }
    }

    /**
     * Build and inject the move command.
     *
     * <p>Coordinates from {@code getPlayerCoordinate} are in server-canonical (home-relative)
     * space; an AWAY command must be in the away coach's view so the server can un-mirror it, which
     * is what {@code UtilServerPlayerMove.fetchMoveStack} does on the far side. Factored out so the
     * random and heuristic paths cannot disagree about the frame — the same mistake the kick
     * placement made in ITER20.
     */
    private void sendPath(Game game, GameState gameState, String playerId, FieldCoordinate coord,
            List<FieldCoordinate> path) {
        // StepInitSelecting.fetchMoveStack/fetchFromSquare mirrors coords when homeCommand=false.
        // Coordinates from getPlayerCoordinate are in server-canonical (home-relative) space.
        // Away team commands must be in the away team's view (mirrored), so the server can
        // un-mirror them back to canonical. Home team commands are passed through as-is.
        boolean isHome = game.isHomePlaying();
        FieldCoordinate cmdFrom = isHome ? coord : coord.transform();

        // Send move command: ClientCommandMove(actingPlayerId, fromCoord, path[], null).
        // Every element of the path is mirrored for the away coach, exactly as
        // UtilServerPlayerMove.fetchMoveStack un-mirrors it server-side.
        FieldCoordinate[] cmdPath = new FieldCoordinate[path.size()];
        for (int pi = 0; pi < path.size(); pi++) {
            FieldCoordinate c = path.get(pi);
            cmdPath[pi] = isHome ? c : c.transform();
        }
        if (DEBUG) System.err.println("JAVA_PATH pid=" + playerId + " len=" + path.size()
            + " currentMove=" + (game.getActingPlayer() != null ? game.getActingPlayer().getCurrentMove() : -1)
            + " multimove=" + multimove + " path=" + path);
        ClientCommandMove moveCmd = new ClientCommandMove(playerId, cmdFrom, cmdPath, null);
        MatchRunner.inject(gameState, moveCmd);
    }

    /**
     * `FFB_ENDTURN` mirror of Rust's `probe_endturn`. Which BRANCH ends a turn is the one fact the
     * state hash cannot show, and the amazon reds are all turn-boundary divergences.
     */
    private void probeEndTurn(Game game, String why) {
        if (com.fumbbl.ffb.ai.parity.ParityEnv.get("FFB_ENDTURN") == null) return;
        int t = game.isHomePlaying() ? game.getTurnDataHome().getTurnNr()
                                     : game.getTurnDataAway().getTurnNr();
        System.err.println("JET k=" + (com.fumbbl.ffb.ai.parity.heuristic.ActivationChoice.PROBE_ACT + 1)
            + " turn=" + t + " side=" + (game.isHomePlaying() ? "home" : "away")
            + " mode=" + game.getTurnMode() + " why=" + why
            + " used=" + usedThisTurn.size() + " latch=" + justDeselected);
    }

    /** Companion to {@link #probeMovePath}: the non-path verdicts, so the two sides' move-prompt
     * sequences line up one-for-one instead of silently dropping entries. */
    private void probeMoveVerdict(String pid, FieldCoordinate at, String verdict,
            List<FieldCoordinate> targets) {
        if (com.fumbbl.ffb.ai.parity.ParityEnv.get("FFB_MOVEP") == null) return;
        System.err.println("JMOVEP k=" + (com.fumbbl.ffb.ai.parity.heuristic.ActivationChoice.PROBE_ACT)
            + " pid=" + pid + " at=" + at.getX() + "," + at.getY()
            + " n=" + targets.size() + " offered=[]" + " ans=" + verdict);
    }

    /** `FFB_MOVEP` mirror of Rust's `RMOVEP`: what the mover is offered and the path it answers. */
    private void probeMovePath(String pid, FieldCoordinate at, List<FieldCoordinate> path,
            List<FieldCoordinate> targets) {
        if (com.fumbbl.ffb.ai.parity.ParityEnv.get("FFB_MOVEP") == null) return;
        StringBuilder off = new StringBuilder();
        for (FieldCoordinate c : targets) {
            off.append(off.length() == 0 ? "" : " ").append(c.getX()).append(',').append(c.getY());
        }
        StringBuilder pb = new StringBuilder();
        if (path != null) {
            for (FieldCoordinate c : path) {
                pb.append(pb.length() == 0 ? "" : " ").append(c.getX()).append(',').append(c.getY());
            }
        }
        System.err.println("JMOVEP k=" + (com.fumbbl.ffb.ai.parity.heuristic.ActivationChoice.PROBE_ACT)
            + " pid=" + pid + " at=" + at.getX() + "," + at.getY()
            + " n=" + targets.size() + " offered=[" + off + "]"
            + " ans=" + (path == null ? "EndPlayerAction" : "[" + pb + "]"));
    }

    // ── Eligible player computation (mirrors Rust's eligible_players_for_activation) ──

    /**
     * Computes the list of players eligible for activation and their available actions,
     * matching Rust's eligible_players_for_activation() exactly.
     *
     * Returns a list of [playerId (String), actions (PlayerAction[])] pairs,
     * in team roster order (no sorting — same as Rust's team.players.iter()).
     */
    private List<Object[]> computeEligiblePlayers(Game game) {
        boolean homePlaying = game.isHomePlaying();
        Team team = homePlaying ? game.getTeamHome() : game.getTeamAway();
        Team opponent = homePlaying ? game.getTeamAway() : game.getTeamHome();
        FieldModel fm = game.getFieldModel();
        TurnData td = homePlaying ? game.getTurnDataHome() : game.getTurnDataAway();
        FieldCoordinate ballCoord = fm.getBallCoordinate();

        List<Object[]> eligible = new ArrayList<>();

        for (Player<?> p : team.getPlayers()) {
            PlayerState ps = fm.getPlayerState(p);
            FieldCoordinate coord = fm.getPlayerCoordinate(p);
            if (ps == null || coord == null) continue;

            boolean onPitch = coord.getX() >= 0 && coord.getX() <= 25
                           && coord.getY() >= 0 && coord.getY() <= 14;
            if (!onPitch) continue;

            // Only STANDING (includes MOVING, BLOCKED) or PRONE players can be activated.
            // EXHAUSTED players are excluded by isStanding() returning false for base=14.
            boolean isStanding = ps.isStanding();
            boolean isProne = (ps.getBase() == PlayerState.PRONE);
            if (!isStanding && !isProne) { continue; }

            List<PlayerAction> actions = new ArrayList<>();

            if (isProne) {
                // Prone players: MOVE (= stand up and move), optionally BLITZ (= stand up and blitz)
                // Mirrors Rust: [StandUp (→PlayerActionChoice::Move), StandUpBlitz (→Blitz)]
                actions.add(PlayerAction.MOVE);
                // Jump Up (BACKLOG §K): the client's LogicModule.isBlockActionAvailable lets a PRONE
                // canStandUpForFree player declare BLOCK (no preventRegularBlockAction, block allowed
                // in this turn mode, an adjacent blockable opponent). Between MOVE and BLITZ; Rust
                // legal_activate_player_actions inserts it at the same slot.
                if (p.hasSkillProperty(com.fumbbl.ffb.model.property.NamedProperties.canStandUpForFree)
                        && !p.hasSkillProperty(com.fumbbl.ffb.model.property.NamedProperties.preventRegularBlockAction)
                        && (isBb2016(game) || game.getTurnMode() != TurnMode.BLITZ)
                        && com.fumbbl.ffb.util.UtilPlayer.findAdjacentBlockablePlayers(game, opponent, coord).length > 0) {
                    actions.add(PlayerAction.BLOCK);
                }
                if (!td.isBlitzUsed()) {
                    if (hasAdjacentPlayerWithTackleZones(coord, opponent.getPlayers(), fm)) {
                        actions.add(PlayerAction.BLITZ);
                    }
                }
            } else {
                // Standing player — actions in same order as Rust's eligible_players_for_activation
                actions.add(PlayerAction.MOVE);

                // Block + Blitz: mirrors Rust eligible_players_for_activation — BOTH are
                // offered together, and only when adjacent to an opponent with tackle
                // zones and no blitz used yet (no standalone move-into-contact Blitz).
                if (!td.isBlitzUsed()) {
                    if (hasAdjacentBlockTarget(coord, opponent.getPlayers(), fm)) {
                        actions.add(PlayerAction.BLOCK);
                        actions.add(PlayerAction.BLITZ);
                    }
                }

                // Pass: player carries the ball. Mirrors Rust eligible_players_for_activation:
                // a player whose skills prevent a regular pass (My Ball / No Ball →
                // preventRegularPassAction) is NOT offered PASS — the engine forbids it, so the
                // eligible list must exclude it or the two agents' turn-start snapshots diverge in
                // size, shifting the shared actionRng modulo (high_elf seed 14 i=46: the My Ball
                // Dragon Prince carrier got a 5-action snapshot here vs Rust's 4, so idx%N picked
                // BLOCK in Rust but MOVE in Java).
                if (!td.isPassUsed() && ballCoord != null && ballCoord.equals(coord)
                        && !p.hasSkillProperty(com.fumbbl.ffb.model.property.NamedProperties.preventRegularPassAction)) {
                    actions.add(PlayerAction.PASS);
                }

                // Hail Mary Pass: a canPassToAnySquare carrier declares HAIL_MARY_PASS as its
                // own action. Offered DIRECTLY AFTER PASS — Rust's
                // eligible_players_for_activation inserts it at the same slot, and the two
                // turn-start snapshots must match in length and order.
                if (!td.isPassUsed() && ballCoord != null && ballCoord.equals(coord)
                        && p.hasSkillProperty(com.fumbbl.ffb.model.property.NamedProperties.canPassToAnySquare)) {
                    actions.add(PlayerAction.HAIL_MARY_PASS);
                }

                // Hand-off: player carries ball and adjacent teammate
                if (!td.isHandOverUsed() && ballCoord != null && ballCoord.equals(coord)) {
                    if (hasAdjacentTeammate(p, coord, team.getPlayers(), fm)) {
                        actions.add(PlayerAction.HAND_OVER);
                    }
                }

                // Foul: adjacent to prone/stunned opponent, foul not used -- or an
                // allowsAdditionalFoul player (Sneakiest of the Lot, BACKLOG §M 2b(t)), whom
                // StepInitSelecting (bb2020 :203, bb2025 :221) lets foul after the team's foul.
                if (!td.isFoulUsed()
                        || p.hasSkillProperty(com.fumbbl.ffb.model.property.NamedProperties.allowsAdditionalFoul)) {
                    if (hasAdjacentFoulTarget(coord, opponent.getPlayers(), fm)) {
                        actions.add(PlayerAction.FOUL);
                    }
                }

                // ThrowBomb (Bombardier): shares the pass-action slot
                if (!td.isBombUsed()
                        && p.hasSkillProperty(com.fumbbl.ffb.model.property.NamedProperties.enableThrowBombAction)) {
                    actions.add(PlayerAction.THROW_BOMB);

                    // All You Can Eat (bb2020+ star special): the client's
                    // isAllYouCanEatAvailable rule — Throw Bomb available + REGULAR turn mode
                    // + unused canUseThrowBombActionTwice. Offered DIRECTLY AFTER THROW_BOMB
                    // — Rust matches the slot.
                    if (game.getTurnMode() == TurnMode.REGULAR
                            && com.fumbbl.ffb.util.UtilCards.hasUnusedSkillWithProperty(p,
                                com.fumbbl.ffb.model.property.NamedProperties.canUseThrowBombActionTwice)) {
                        actions.add(PlayerAction.ALL_YOU_CAN_EAT);
                    }
                }

                // ThrowTeamMate: TTM skill + adjacent teammate. Availability is the edition's
                // TtmMechanic.isTtmAvailable (bb2025 :95 !ttmUsed; bb2020 :94 and bb2016 :84
                // !passUsed -- the throw spends the team's pass), as the client's
                // LogicModule.isThrowTeamMateActionAvailable (:431) asks it. U6.2 found this list
                // offering a bb2020 throw after the pass (orc vs skaven), which Rust's
                // legal_actions (and Java's engine) refuse.
                if ((isBb2025(game) ? !td.isTtmUsed() : !td.isPassUsed())
                        && p.hasSkillProperty(com.fumbbl.ffb.model.property.NamedProperties.canThrowTeamMates)) {
                    if (hasAdjacentTeammate(p, coord, team.getPlayers(), fm)) {
                        actions.add(PlayerAction.THROW_TEAM_MATE);
                    }
                }

                // KickTeamMate: KTM skill + adjacent teammate. Available in EVERY edition —
                // skill/mixed/KickTeamMate is registered for BB2020 and BB2025, skill/bb2016 for
                // BB2016, and all three TtmMechanics implement isKtmAvailable. Restricting this to
                // BB2025 left the mechanic unreachable in BB2020 even though the BB2020 ogre roster
                // carries the skill — the same shape of harness-side blind spot that kept BB2020
                // Throw Team-Mate dead. BB2016 spends the blitz instead of a ktmUsed flag.
                boolean ktmAvailable = isBb2016(game) ? !td.isBlitzUsed() : !td.isKtmUsed();
                if (ktmAvailable
                        && p.hasSkillProperty(com.fumbbl.ffb.model.property.NamedProperties.canKickTeamMates)) {
                    if (hasAdjacentTeammate(p, coord, team.getPlayers(), fm)) {
                        actions.add(PlayerAction.KICK_TEAM_MATE);
                    }
                }

                // Multiple Block (bb2020/bb2025): the client's isMultiBlockActionAvailable rule
                // — canBlockTwoAtOnce (uncancelled) + standing + MORE THAN ONE adjacent
                // blockable opponent. bb2016's multi-block is a different mechanism, so the
                // offer is bb2020/bb2025-only. Rust inserts it at the same slot.
                // bb2016 (R3.1): the same client rule with bb2016 Multiple Block's
                // canBlockMoreThanOnce (LogicModule.isMultiBlockActionAvailable :302-316); its
                // blocks run one after the other (sendBlockAction, then the INIT_BLOCKING arm).
                if (com.fumbbl.ffb.util.UtilCards.hasSkillWithProperty(p, isBb2016(game)
                            ? com.fumbbl.ffb.model.property.NamedProperties.canBlockMoreThanOnce
                            : com.fumbbl.ffb.model.property.NamedProperties.canBlockTwoAtOnce)
                        && !p.hasSkillProperty(com.fumbbl.ffb.model.property.NamedProperties.preventRegularBlockAction)
                        && com.fumbbl.ffb.util.UtilPlayer.findAdjacentBlockablePlayers(game, opponent, coord).length > 1) {
                    actions.add(PlayerAction.MULTIPLE_BLOCK);
                }

                // bb2025 declared block alternatives: the client's SelectLogicModule.actionContext
                // rule -- isSpecialBlockActionAvailable (no preventRegularBlockAction, block allowed
                // in this turn mode, not PRONE, an adjacent blockable opponent) AND
                // canDeclareSkillAction(property, state) (an unused skill with the property whose
                // declare condition -- STANDING for all four bb2025 skills -- holds). Client order
                // STAB, CHAINSAW, PROJECTILE_VOMIT, BREATHE_FIRE, after MULTIPLE_BLOCK; Rust
                // legal_activate_player_actions inserts them at the same slot (BACKLOG §K).
                if (isBb2025(game)
                        && !p.hasSkillProperty(com.fumbbl.ffb.model.property.NamedProperties.preventRegularBlockAction)
                        && game.getTurnMode() != TurnMode.BLITZ
                        && ps.getBase() == PlayerState.STANDING
                        && com.fumbbl.ffb.util.UtilPlayer.findAdjacentBlockablePlayers(game, opponent, coord).length > 0) {
                    if (p.canDeclareSkillAction(com.fumbbl.ffb.model.property.NamedProperties.providesStabBlockAlternative, ps)) {
                        actions.add(PlayerAction.STAB);
                    }
                    if (p.canDeclareSkillAction(com.fumbbl.ffb.model.property.NamedProperties.providesChainsawBlockAlternative, ps)) {
                        actions.add(PlayerAction.CHAINSAW);
                    }
                    if (p.canDeclareSkillAction(com.fumbbl.ffb.model.property.NamedProperties.canPerformArmourRollInsteadOfBlockThatMightFail, ps)) {
                        actions.add(PlayerAction.PROJECTILE_VOMIT);
                    }
                    if (p.canDeclareSkillAction(com.fumbbl.ffb.model.property.NamedProperties.canPerformArmourRollInsteadOfBlockThatMightFailWithTurnover, ps)) {
                        actions.add(PlayerAction.BREATHE_FIRE);
                    }
                }

                // bb2020/bb2025 GAZE (BACKLOG §K): the client's isHypnoticGazeActionAvailable(true,
                // player, inflictsConfusion) -- both editions declare the gaze at the start, so canGaze
                // is an unused inflictsConfusion skill on an active player, plus isGazeActionAllowed
                // (not the kick-off Blitz turn). The client declares GAZE_MOVE. Same slot as Rust.
                // bb2020 routes GAZE_MOVE through SELECT_GAZE_TARGET (sendGazeTargetSelection), then
                // CLIENT_GAZE on the selected target (sendGazeAction). BACKLOG §K.
                if (!isBb2016(game) && game.getTurnMode() != TurnMode.BLITZ && ps.isActive()) {
                    com.fumbbl.ffb.model.skill.Skill gazeSkill =
                        p.getSkillWithProperty(com.fumbbl.ffb.model.property.NamedProperties.inflictsConfusion);
                    // §M: GAZE_ZOAT -- isHypnoticGazeActionAvailable(true, player, canGainGaze), the
                    // bb2020 Zoat; also declared GAZE_MOVE (UseSkill sent at SELECT_GAZE_TARGET).
                    com.fumbbl.ffb.model.skill.Skill zoatSkill =
                        p.getSkillWithProperty(com.fumbbl.ffb.model.property.NamedProperties.canGainGaze);
                    if ((gazeSkill != null && !p.isUsed(gazeSkill)) || (zoatSkill != null && !p.isUsed(zoatSkill))) {
                        actions.add(PlayerAction.GAZE_MOVE);
                    }
                }

                // Treacherous (bb2020+ star special): the client's isTreacherousAvailable rule —
                // unused canStabTeamMateForBall skill + an adjacent BLOCKABLE teammate carrying
                // the ball (bb2025 SelectLogicModule). Declared as the client's command pair:
                // ClientCommandActingPlayer(PASS_MOVE) + ClientCommandUseSkill(treacherous).
                // Offered DIRECTLY AFTER KICK_TEAM_MATE — Rust inserts it at the same slot.
                if (com.fumbbl.ffb.util.UtilCards.hasUnusedSkillWithProperty(p,
                        com.fumbbl.ffb.model.property.NamedProperties.canStabTeamMateForBall)
                        && java.util.Arrays.stream(com.fumbbl.ffb.util.UtilPlayer.findAdjacentBlockablePlayers(
                                game, team, coord))
                            .anyMatch(tp -> com.fumbbl.ffb.util.UtilPlayer.hasBall(game, tp))) {
                    actions.add(PlayerAction.TREACHEROUS);
                }

                // Raiding Party (bb2025 star special): the client's isRaidingPartyAvailable
                // rule (LogicModule) — unused canMoveOpenTeamMate + an acting-team mate that is
                // STANDING, within 5 steps, OPEN (no adjacent opponents with tacklezones) and
                // has an adjacent EMPTY in-field square that itself neighbours an opponent.
                // Offered DIRECTLY AFTER TREACHEROUS — Rust inserts it at the same slot.
                if (com.fumbbl.ffb.util.UtilCards.hasUnusedSkillWithProperty(p,
                        com.fumbbl.ffb.model.property.NamedProperties.canMoveOpenTeamMate)
                        && java.util.Arrays.stream(team.getPlayers()).anyMatch(tm -> {
                            FieldCoordinate tc = fm.getPlayerCoordinate(tm);
                            if (tc == null) return false;
                            com.fumbbl.ffb.PlayerState ts = fm.getPlayerState(tm);
                            if (ts == null || ts.getBase() != com.fumbbl.ffb.PlayerState.STANDING) return false;
                            if (tc.distanceInSteps(coord) > 5) return false;
                            if (com.fumbbl.ffb.util.ArrayTool.isProvided(
                                    com.fumbbl.ffb.util.UtilPlayer.findAdjacentPlayersWithTacklezones(
                                        game, opponent, tc, false))) return false;
                            return java.util.Arrays.stream(fm.findAdjacentCoordinates(tc,
                                    com.fumbbl.ffb.FieldCoordinateBounds.FIELD, 1, false))
                                .anyMatch(sq -> {
                                    java.util.List<Player<?>> onSq = fm.getPlayers(sq);
                                    if (onSq != null && !onSq.isEmpty()) return false;
                                    return java.util.Arrays.stream(fm.findAdjacentCoordinates(sq,
                                            com.fumbbl.ffb.FieldCoordinateBounds.FIELD, 1, false))
                                        .anyMatch(adj -> {
                                            java.util.List<Player<?>> occ = fm.getPlayers(adj);
                                            return occ != null && !occ.isEmpty()
                                                && !team.hasPlayer(occ.get(0));
                                        });
                                });
                        })) {
                    actions.add(PlayerAction.RAIDING_PARTY);
                }

                // Look Into My Eyes (bb2025 star special): the client's
                // isLookIntoMyEyesAvailable rule — unused canStealBallFromOpponent + an
                // adjacent BLOCKABLE opponent carrying the ball. Offered DIRECTLY AFTER
                // RAIDING_PARTY — Rust inserts it at the same slot.
                if (com.fumbbl.ffb.util.UtilCards.hasUnusedSkillWithProperty(p,
                        com.fumbbl.ffb.model.property.NamedProperties.canStealBallFromOpponent)
                        && java.util.Arrays.stream(com.fumbbl.ffb.util.UtilPlayer.findAdjacentBlockablePlayers(
                                game, opponent, coord))
                            .anyMatch(op -> com.fumbbl.ffb.util.UtilPlayer.hasBall(game, op))) {
                    actions.add(PlayerAction.LOOK_INTO_MY_EYES);
                }

                // Baleful Hex (bb2025 star special): the client's isBalefulHexAvailable
                // rule — unused canMakeOpponentMissTurn + any opponent within 5 Chebyshev
                // steps. Offered DIRECTLY AFTER LOOK_INTO_MY_EYES — Rust matches the slot.
                if (com.fumbbl.ffb.util.UtilCards.hasUnusedSkillWithProperty(p,
                        com.fumbbl.ffb.model.property.NamedProperties.canMakeOpponentMissTurn)
                        && java.util.Arrays.stream(opponent.getPlayers()).anyMatch(op -> {
                            FieldCoordinate oc = fm.getPlayerCoordinate(op);
                            return oc != null && oc.distanceInSteps(coord) <= 5;
                        })) {
                    actions.add(PlayerAction.BALEFUL_HEX);
                }

                // Catch of the Day (bb2025 star special): the client's
                // isCatchOfTheDayAvailable rule — unused canGetBallOnGround + loose ball
                // (isBallMoving) within 3 steps. Offered DIRECTLY AFTER BALEFUL_HEX — Rust
                // matches the slot.
                if (com.fumbbl.ffb.util.UtilCards.hasUnusedSkillWithProperty(p,
                        com.fumbbl.ffb.model.property.NamedProperties.canGetBallOnGround)
                        && fm.isBallMoving() && fm.getBallCoordinate() != null
                        && fm.getBallCoordinate().distanceInSteps(coord) <= 3) {
                    actions.add(PlayerAction.CATCH_OF_THE_DAY);
                }

                // "Blastin' Solves Everything" (bb2025 star special): the client's
                // isThenIStartedBlastinAvailable rule — unused canBlastRemotePlayer + any
                // opponent within 3 steps. Offered DIRECTLY AFTER CATCH_OF_THE_DAY — Rust
                // matches the slot.
                if (com.fumbbl.ffb.util.UtilCards.hasUnusedSkillWithProperty(p,
                        com.fumbbl.ffb.model.property.NamedProperties.canBlastRemotePlayer)
                        && java.util.Arrays.stream(opponent.getPlayers()).anyMatch(op -> {
                            FieldCoordinate oc = fm.getPlayerCoordinate(op);
                            return oc != null && oc.distanceInSteps(coord) <= 3;
                        })) {
                    actions.add(PlayerAction.THEN_I_STARTED_BLASTIN);
                }

                // Furious Outburst (bb2025 star special): the client's
                // isFuriousOutburstAvailable rule — ACTIVE + STANDING, the team blitz not yet
                // used, unused canTeleportBeforeAndAfterAvRollAttack, and a blockable opponent
                // within 3 steps. Offered DIRECTLY AFTER THEN_I_STARTED_BLASTIN — Rust inserts
                // it at the same slot.
                if (ps.isActive() && ps.getBase() == PlayerState.STANDING
                        && !td.isBlitzUsed()
                        && com.fumbbl.ffb.util.UtilCards.hasUnusedSkillWithProperty(p,
                            com.fumbbl.ffb.model.property.NamedProperties.canTeleportBeforeAndAfterAvRollAttack)
                        && com.fumbbl.ffb.util.ArrayTool.isProvided(
                            com.fumbbl.ffb.util.UtilPlayer.findBlockablePlayers(game, opponent, coord, 3))) {
                    actions.add(PlayerAction.FURIOUS_OUTPBURST);
                }

                // Beer Barrel Bash! (bb2020+ star special): the client's isThrowKegAvailable rule
                // — REGULAR turn mode, base STANDING, unused canThrowKeg. The rule itself has NO
                // target clause (the target is clicked afterwards in the client's THROW_KEG
                // state), so sendConcreteAction below deselects when no valid target exists.
                // Offered DIRECTLY AFTER FURIOUS_OUTPBURST — Rust inserts it at the same slot.
                if (game.getTurnMode() == TurnMode.REGULAR
                        && ps.getBase() == PlayerState.STANDING
                        && com.fumbbl.ffb.util.UtilCards.hasUnusedSkillWithProperty(p,
                            com.fumbbl.ffb.model.property.NamedProperties.canThrowKeg)) {
                    actions.add(PlayerAction.THROW_KEG);
                }

                // Wisdom of the White Dwarf (bb2020+ star special): the client's
                // isWisdomAvailable rule, which delegates to GameMechanic.isWisdomAvailable —
                // unused canGrantSkillsToTeamMates plus a STANDING-or-PRONE, ACTIVE team-mate
                // within 2 squares that is missing at least one grantable skill. Offered
                // DIRECTLY AFTER THROW_KEG — Rust inserts it at the same slot.
                if (coord != null
                        && ((com.fumbbl.ffb.mechanics.GameMechanic) game.getMechanic(
                                com.fumbbl.ffb.mechanics.Mechanic.Type.GAME))
                            .isWisdomAvailable(game, p)) {
                    if (DEBUG) System.err.println("JAVA_WISDOM_OFFER pid=" + p.getId()
                        + " usedProp=" + p.isUsed(com.fumbbl.ffb.model.property.NamedProperties.canGrantSkillsToTeamMates));
                    actions.add(PlayerAction.WISDOM_OF_THE_WHITE_DWARF);
                }

                // "Excuse Me, Are You a Zoat?" (bb2025 star special): the client's
                // isAutoGazeZoatAvailable rule — unused canGazeAutomaticallyThreeSquaresAway
                // plus an opponent WITH TACKLE ZONES within 3 that is not already distracted.
                // Note the property is NOT canGazeAutomatically (that is Black Ink's); both sit
                // on the same CLIENT_USE_SKILL dispatch chain in StepInitSelecting.
                // Offered DIRECTLY AFTER WISDOM_OF_THE_WHITE_DWARF — Rust matches the slot.
                if (coord != null
                        && com.fumbbl.ffb.util.UtilCards.hasUnusedSkillWithProperty(p,
                            com.fumbbl.ffb.model.property.NamedProperties.canGazeAutomaticallyThreeSquaresAway)
                        && java.util.Arrays.stream(com.fumbbl.ffb.util.UtilPlayer.findPlayersWithTackleZones(
                                game, opponent, coord, 3))
                            .anyMatch(op -> !fm.getPlayerState(op).isDistracted())) {
                    actions.add(PlayerAction.AUTO_GAZE_ZOAT);
                }

                // Black Ink (bb2020+ star special): the client's isBlackInkAvailable rule —
                // unused canGazeAutomatically skill + an adjacent standing-or-prone,
                // NOT-distracted opponent. Declared as ActingPlayer(MOVE) +
                // ClientCommandUseSkill; the player continues the move after the gaze.
                // Offered DIRECTLY AFTER TREACHEROUS — Rust inserts it at the same slot.
                if (com.fumbbl.ffb.util.UtilCards.hasUnusedSkillWithProperty(p,
                        com.fumbbl.ffb.model.property.NamedProperties.canGazeAutomatically)
                        && java.util.Arrays.stream(com.fumbbl.ffb.util.UtilPlayer.findAdjacentStandingOrPronePlayers(
                                game, opponent, coord))
                            .anyMatch(op -> !fm.getPlayerState(op).isDistracted())) {
                    actions.add(PlayerAction.BLACK_INK);
                }

                // Punt (BB2025 only): Punt skill, ball carrier, ball in play
                if (isBb2025(game) && !td.isPuntUsed()
                        && p.hasSkillProperty(com.fumbbl.ffb.model.property.NamedProperties.canPunt)
                        && fm.isBallInPlay() && ballCoord != null && ballCoord.equals(coord)) {
                    actions.add(PlayerAction.PUNT);
                }

                // SecureTheBall (BB2025 only): ball moving through this player's square.
                // Mirror Rust eligible_players_for_activation: a player with the Unsteady trait
                // (NamedProperties.preventSecureTheBallAction) may NOT Secure the Ball. Without this
                // the harness offered SecureTheBall to an Unsteady Flesh Golem that Rust omits, so
                // the two agents' eligible lists differed in size and the shared actionRng picked a
                // different action (necromantic seed 83 i=142: home_03 SECURE_THE_BALL vs HandOff).
                // R3.2h: under --coverage-bias the CLIENT's rule (LogicModule
                // .isSecureTheBallActionAvailable :332-343): not a Big Guy, no opponent with tackle
                // zones within two squares of the ball, wherever the player stands. legal_actions
                // mirrors the switch.
                boolean secureSquareOk;
                if (com.fumbbl.ffb.ai.parity.heuristic.HeuristicDriver.COVERAGE_BIAS > 0.0f) {
                    secureSquareOk = ballCoord != null
                        && !p.getPosition().getKeywords().contains(com.fumbbl.ffb.model.Keyword.BIG_GUY)
                        && !com.fumbbl.ffb.util.ArrayTool.isProvided(
                            com.fumbbl.ffb.util.UtilPlayer.findPlayersWithTackleZonesTwoSquaresAway(game,
                                game.getOtherTeam(p.getTeam()), ballCoord))
                        // only with a first square to walk (legal_actions agrees)
                        && !secureTheBallPath(game, p.getId()).isEmpty();
                } else {
                    secureSquareOk = ballCoord != null && ballCoord.equals(coord);
                }
                if (isBb2025(game) && fm.isBallInPlay() && fm.isBallMoving()
                        && secureSquareOk
                        && !td.isSecureTheBallUsed()
                        && !p.hasSkillProperty(com.fumbbl.ffb.model.property.NamedProperties.preventSecureTheBallAction)) {
                    actions.add(PlayerAction.SECURE_THE_BALL);
                }

                // HypnoticGaze: player moves and gazes an adjacent opponent (canGazeDuringMove)
                if (p.hasSkillProperty(com.fumbbl.ffb.model.property.NamedProperties.canGazeDuringMove)) {
                    actions.add(PlayerAction.GAZE);
                }
            }

            // Mirror of Rust's RNBR probe: every adjacent OPPONENT with coordinate and state.
            // The foul and block predicates are pure functions of exactly this, so a disagreement
            // in the action lists must be visible here. Off unless FFB_CAND is set.
            String nbrWant = com.fumbbl.ffb.ai.parity.ParityEnv.get("FFB_CAND");
            if (nbrWant != null && Integer.parseInt(nbrWant)
                    == com.fumbbl.ffb.ai.parity.heuristic.ActivationChoice.PROBE_ACT + 1) {
                for (Player<?> op : opponent.getPlayers()) {
                    FieldCoordinate oc = fm.getPlayerCoordinate(op);
                    PlayerState ops = fm.getPlayerState(op);
                    if (oc == null || ops == null || !isAdjacentCoord(coord, oc)) continue;
                    System.err.println("JNBR k=" + (com.fumbbl.ffb.ai.parity.heuristic.ActivationChoice.PROBE_ACT + 1) + " pid=" + p.getId() + " opp=" + op.getId()
                        + " nr=" + op.getNr() + " at=" + oc.getX() + "," + oc.getY()
                        + " base=" + ops.getBase() + " active=" + ops.isActive()
                        + " tz=" + hasTackleZones(ops)
                        + " foulUsed=" + td.isFoulUsed() + " blitzUsed=" + td.isBlitzUsed()
                        + " acts=" + actions);
                }
            }

            eligible.add(new Object[] { p.getId(), actions.toArray(new PlayerAction[0]) });
        }

        return eligible;
    }

    private static boolean hasAdjacentPlayerWithTackleZones(
            FieldCoordinate coord, Player<?>[] players, FieldModel fm) {
        for (Player<?> op : players) {
            PlayerState ops = fm.getPlayerState(op);
            FieldCoordinate oc = fm.getPlayerCoordinate(op);
            if (oc == null || ops == null) continue;
            if (isAdjacentCoord(coord, oc) && hasTackleZones(ops)) return true;
        }
        return false;
    }

    private static boolean hasAdjacentBlockTarget(
            FieldCoordinate coord, Player<?>[] opponents, FieldModel fm) {
        // Mirrors Rust: adjacent to opponent with tackle zones (range 1; ViciousVines/etc. ignored)
        for (Player<?> op : opponents) {
            PlayerState ops = fm.getPlayerState(op);
            FieldCoordinate oc = fm.getPlayerCoordinate(op);
            if (oc == null || ops == null) continue;
            if (isAdjacentCoord(coord, oc) && hasTackleZones(ops)) return true;
        }
        return false;
    }

    private static boolean hasAdjacentTeammate(
            Player<?> self, FieldCoordinate coord, Player<?>[] teammates, FieldModel fm) {
        for (Player<?> tp : teammates) {
            if (tp.getId().equals(self.getId())) continue;
            FieldCoordinate tc = fm.getPlayerCoordinate(tp);
            // Boxed players keep a DUGOUT coordinate, and some box slots are within Chebyshev-1
            // of the pitch corners: a seriously-injured teammate "adjacent" to a carrier on (0,0)
            // granted a phantom HAND_OVER (chaos bb2016 seed 23 @1e6, k=134 — Rust's box encoding
            // is farther out, so only the Java side offered it). Only ON-PITCH teammates count.
            if (tc != null && FieldCoordinateBounds.FIELD.isInBounds(tc)
                && isAdjacentCoord(coord, tc)) return true;
        }
        return false;
    }

    private static boolean hasAdjacentFoulTarget(
            FieldCoordinate coord, Player<?>[] opponents, FieldModel fm) {
        for (Player<?> op : opponents) {
            PlayerState ops = fm.getPlayerState(op);
            FieldCoordinate oc = fm.getPlayerCoordinate(op);
            if (oc == null || ops == null) continue;
            int base = ops.getBase();
            if ((base == PlayerState.PRONE || base == PlayerState.STUNNED)
                    && isAdjacentCoord(coord, oc)) return true;
        }
        return false;
    }

    private static boolean isBb2025(Game game) {
        return game.getOptions().getRulesVersion() == com.fumbbl.ffb.RulesCollection.Rules.BB2025;
    }

    private static boolean isBb2016(Game game) {
        return game.getOptions().getRulesVersion() == com.fumbbl.ffb.RulesCollection.Rules.BB2016;
    }

    /** True if two coordinates are 8-directionally adjacent (distance ≤ 1, not same square). */
    private static boolean isAdjacentCoord(FieldCoordinate a, FieldCoordinate b) {
        int dx = Math.abs(a.getX() - b.getX());
        int dy = Math.abs(a.getY() - b.getY());
        return dx <= 1 && dy <= 1 && (dx + dy > 0);
    }

    /**
     * True if the player projects tackle zones.
     * Mirrors Rust: base == STANDING|MOVING|BLOCKED and not confused/hypnotized/eye-gouged.
     */
    private static boolean hasTackleZones(PlayerState ps) {
        int base = ps.getBase();
        if (base != PlayerState.STANDING && base != PlayerState.MOVING && base != 12 /*BLOCKED*/) {
            return false;
        }
        try {
            // Confused or hypnotized players don't project tackle zones
            if (ps.isConfused() || ps.isHypnotized()) return false;
        } catch (Exception ignored) {
            // If these methods don't exist, treat as not distracted
        }
        return true;
    }

    // ── Captured-command injection helper ─────────────────────────────────────

    /** Inject the command captured by comm into the game state, routing by team if known. */
    /**
     * §Q2.8 coverage purchase order (Rust: random_agent.rs COVERAGE_INDUCEMENTS, same list). One
     * star and one mercenary are hired BEFORE these (coverageHires); infamous staff and Riotous
     * Rookies are left out.
     */
    static final String[] COVERAGE_INDUCEMENTS = {
        "prayers", "throwARock", "weatherMage", "wizard", "halflingMasterChef", "bribes", "bloodweiserBabes",
        "extraTeamTraining", "wanderingApothecaries", "partTimeCoach", "tempCheerleader", "teamMascot",
        "biasedRef", "bugmansXXXXXX", "mortuaryAssistant", "plagueDoctor",
        // R3.4e1: bb2016's Igor, last (random_agent.rs, same list).
        "igor",
        // R3.4e4: Bribery and Corruption, after it.
        "briberyAndCorruption",
        // R3.4e5: Riotous Rookies, last.
        "riotousRookies",
    };

    /**
     * One of each {@link #COVERAGE_INDUCEMENTS} type the team may buy (availability > 0, a cost
     * option) whose cost ({@code getActualCostId(team)}, as StepBuyInducements.inducementCosts reads
     * it) fits the gold left, in list order.
     */
    private static com.fumbbl.ffb.model.InducementSet coverageInducements(Game game, Team team, int gold) {
        com.fumbbl.ffb.factory.InducementTypeFactory factory =
            game.getFactory(com.fumbbl.ffb.FactoryType.Factory.INDUCEMENT_TYPE);
        com.fumbbl.ffb.model.InducementSet set = new com.fumbbl.ffb.model.InducementSet();
        int left = gold;
        StringBuilder trace = new StringBuilder();
        for (String name : COVERAGE_INDUCEMENTS) {
            com.fumbbl.ffb.inducement.InducementType type = factory.forName(name);
            if (type == null || type.getActualCostId(team) == null
                    || type.availability(team, game.getOptions()) <= 0) {
                trace.append(' ').append(name).append(":n/a");
                continue;
            }
            int cost = com.fumbbl.ffb.option.UtilGameOption.getIntOption(game, type.getActualCostId(team));
            trace.append(' ').append(name).append(':').append(cost);
            if (cost <= left) {
                set.addInducement(new com.fumbbl.ffb.inducement.Inducement(type, 1));
                left -= cost;
                trace.append('*');
            }
        }
        if (DEBUG) System.err.println("JAVA_BUY team=" + team.getId() + " gold=" + gold + " left=" + left + trace);
        return set;
    }

    /** What {@link #coverageHires} hires, and the gold it leaves for the inducements. */
    static final class CoverageHires {
        String[] starPlayerPositionIds = new String[0];
        String[] mercenaryPositionIds = new String[0];
        com.fumbbl.ffb.model.skill.Skill[] mercenarySkills = new com.fumbbl.ffb.model.skill.Skill[0];
        /** R3.4d: the Infamous Coaching Staff hired (coverageStaff). */
        String[] staffPositionIds = new String[0];
        int left;
    }

    /**
     * §Q2.8 part 7 -- the coverage hire rule (Rust: random_agent.rs coverage_hires, same rule). Only
     * with FFB_INDUCEMENT_CASH set (the purchase gate) and only called under --coverage-bias:
     * <ol>
     * <li>one star player: of the roster's STAR positions (the client's StarPlayerTableModel rows,
     * shown with INDUCEMENT_STARS_MAX &gt; 0), in position-id order (the away team: in reverse
     * position-id order, unless FFB_HIRE_SAME_STAR is set), the first that is not half of a pair
     * (teamWithPositionId), costs no more than the gold and finds a free roster slot;</li>
     * <li>one mercenary without an extra skill: of the client's MercenaryTableModel rows (shown with
     * INDUCEMENT_MERCENARIES_MAX &gt; 0; gold = position cost + INDUCEMENT_MERCENARIES_EXTRA_COST), in
     * position-id order, the first that costs no more than the gold left and finds a free roster
     * slot.</li>
     * </ol>
     * Free roster slots are AbstractBuyInducementsDialog.getFreeSlotsInRoster: 16 minus the team's
     * available players minus the rows ticked so far. The mercenary's skill is null, as the client
     * sends it for an empty skill cell (getSelectedMercenarySkills: forName("")).
     */
    /**
     * R3.4a: the coverage mercenary's extra skill -- the first of Block (General), Dodge (Agility),
     * Guard (Strength), Accurate (Passing) whose category is one of the position's normal-roll
     * categories and which the position lacks: a skill MercenaryTable :31-40 offers. Mirrors
     * random_agent.rs coverage_merc_skill.
     */
    private static com.fumbbl.ffb.model.skill.Skill coverageMercSkill(Game game,
            com.fumbbl.ffb.model.RosterPosition pos) {
        com.fumbbl.ffb.factory.SkillFactory factory = game.getFactory(com.fumbbl.ffb.FactoryType.Factory.SKILL);
        List<com.fumbbl.ffb.SkillCategory> cats = java.util.Arrays.asList(pos.getSkillCategories(false));
        String[][] preference = {
            { "Block", "GENERAL" }, { "Dodge", "AGILITY" }, { "Guard", "STRENGTH" }, { "Accurate", "PASSING" } };
        for (String[] pref : preference) {
            com.fumbbl.ffb.model.skill.Skill skill = factory.forName(pref[0]);
            if (skill != null && cats.contains(com.fumbbl.ffb.SkillCategory.valueOf(pref[1]))
                    && !pos.hasSkill(skill)) {
                return skill;
            }
        }
        return null;
    }

    private static CoverageHires coverageHires(Game game, Team team, int gold) {
        CoverageHires hires = new CoverageHires();
        hires.left = gold;
        if (com.fumbbl.ffb.ai.parity.ParityEnv.get("FFB_INDUCEMENT_CASH") == null) {
            return hires;
        }
        com.fumbbl.ffb.model.Roster roster = team.getRoster();
        int freeSlots = 16 - team.getNrOfAvailablePlayers();

        if (com.fumbbl.ffb.option.UtilGameOption.getIntOption(game,
                com.fumbbl.ffb.option.GameOptionId.INDUCEMENT_STARS_MAX) > 0) {
            List<com.fumbbl.ffb.model.RosterPosition> stars = new ArrayList<>();
            for (com.fumbbl.ffb.model.RosterPosition pos : roster.getPositions()) {
                if (com.fumbbl.ffb.PlayerType.STAR == pos.getType()) {
                    stars.add(pos);
                }
            }
            stars.sort((a, b) -> a.getId().compareTo(b.getId()));
            if (team != game.getTeamHome() && com.fumbbl.ffb.ai.parity.ParityEnv.get("FFB_HIRE_SAME_STAR") == null) {
                java.util.Collections.reverse(stars);
            }
            List<String> hiredStars = new ArrayList<>();
            for (com.fumbbl.ffb.model.RosterPosition pos : stars) {
                boolean pair = com.fumbbl.ffb.util.StringTool.isProvided(pos.getTeamWithPositionId());
                if (!pair && pos.getCost() <= hires.left && freeSlots > 0) {
                    hiredStars.add(pos.getId());
                    hires.left -= pos.getCost();
                    freeSlots--;
                    break;
                }
            }
            // R3.4b: then one star PAIR, the client's pair rule (StarPlayerTableModel :75-98): both
            // rows together, summed gold within the gold left, more than one free slot, room under
            // the star maximum (a pair counts once). Same order. random_agent.rs mirrors it.
            int starsMax = com.fumbbl.ffb.option.UtilGameOption.getIntOption(game,
                com.fumbbl.ffb.option.GameOptionId.INDUCEMENT_STARS_MAX);
            int units = hiredStars.size();
            for (com.fumbbl.ffb.model.RosterPosition pos : stars) {
                String partnerId = pos.getTeamWithPositionId();
                if (!com.fumbbl.ffb.util.StringTool.isProvided(partnerId)) {
                    continue;
                }
                com.fumbbl.ffb.model.RosterPosition partner = null;
                for (com.fumbbl.ffb.model.RosterPosition p : stars) {
                    if (partnerId.equals(p.getId())) {
                        partner = p;
                        break;
                    }
                }
                if (partner == null) {
                    continue;
                }
                int pairCost = pos.getCost() + partner.getCost();
                if (pairCost <= hires.left && freeSlots > 1 && units < starsMax) {
                    hiredStars.add(pos.getId());
                    hiredStars.add(partner.getId());
                    hires.left -= pairCost;
                    freeSlots -= 2;
                    units++;
                    break;
                }
            }
            // R3.4c: then a second single star while the maximum has room, same order and checks.
            for (com.fumbbl.ffb.model.RosterPosition pos : stars) {
                boolean pair = com.fumbbl.ffb.util.StringTool.isProvided(pos.getTeamWithPositionId());
                if (units < starsMax && !pair && pos.getCost() <= hires.left && freeSlots > 0
                        && !hiredStars.contains(pos.getId())) {
                    hiredStars.add(pos.getId());
                    hires.left -= pos.getCost();
                    freeSlots--;
                    break;
                }
            }
            if (!hiredStars.isEmpty()) {
                hires.starPlayerPositionIds = hiredStars.toArray(new String[0]);
            }
        }

        if (com.fumbbl.ffb.option.UtilGameOption.getIntOption(game,
                com.fumbbl.ffb.option.GameOptionId.INDUCEMENT_MERCENARIES_MAX) > 0) {
            int mercExtraCost = com.fumbbl.ffb.option.UtilGameOption.getIntOption(game,
                com.fumbbl.ffb.option.GameOptionId.INDUCEMENT_MERCENARIES_EXTRA_COST);
            // MercenaryTableModel: bigGuysOnTeam and buildRowData.
            int bigGuysOnTeam = 0;
            for (Player<?> p : team.getPlayers()) {
                if (p.getRecoveringInjury() == null && p.getPlayerType() == com.fumbbl.ffb.PlayerType.BIG_GUY) {
                    bigGuysOnTeam++;
                }
            }
            List<com.fumbbl.ffb.model.RosterPosition> rows = new ArrayList<>();
            for (com.fumbbl.ffb.model.RosterPosition pos : roster.getPositions()) {
                if (com.fumbbl.ffb.PlayerType.STAR != pos.getType()
                        && com.fumbbl.ffb.PlayerType.INFAMOUS_STAFF != pos.getType()
                        && com.fumbbl.ffb.PlayerType.IRREGULAR != pos.getType()) {
                    int playerInReplacedPosition = 0;
                    if (com.fumbbl.ffb.util.StringTool.isProvided(pos.getReplacesPosition())) {
                        com.fumbbl.ffb.model.RosterPosition replaced = roster.getPositionById(pos.getReplacesPosition());
                        if (replaced != null) {
                            playerInReplacedPosition = team.getNrOfAvailablePlayersInPosition(replaced);
                        }
                    }
                    int playerInPosition = team.getNrOfAvailablePlayersInPosition(pos) + playerInReplacedPosition;
                    if (pos.getQuantity() - playerInPosition > 0
                            && (pos.getType() != com.fumbbl.ffb.PlayerType.BIG_GUY
                                || roster.getMaxBigGuys() > bigGuysOnTeam)) {
                        rows.add(pos);
                    }
                }
            }
            rows.sort((a, b) -> a.getId().compareTo(b.getId()));
            int mercSkillCost = com.fumbbl.ffb.option.UtilGameOption.getIntOption(game,
                com.fumbbl.ffb.option.GameOptionId.INDUCEMENT_MERCENARIES_SKILL_COST);
            int mercsMax = com.fumbbl.ffb.option.UtilGameOption.getIntOption(game,
                com.fumbbl.ffb.option.GameOptionId.INDUCEMENT_MERCENARIES_MAX);
            List<String> mercIds = new ArrayList<>();
            List<com.fumbbl.ffb.model.skill.Skill> mercSkills = new ArrayList<>();
            // R3.4c: up to two mercenaries -- the first row that fits, then the first row of ANOTHER
            // position that is no Big Guy; random_agent.rs mirrors it.
            for (int round = 0; round < 2; round++) {
                for (com.fumbbl.ffb.model.RosterPosition pos : rows) {
                    int rowGold = pos.getCost() + mercExtraCost;
                    boolean bigGuy = pos.getType() == com.fumbbl.ffb.PlayerType.BIG_GUY;
                    boolean secondOk = round == 0 || (!bigGuy && !mercIds.contains(pos.getId()));
                    if (secondOk && mercIds.size() < mercsMax && rowGold <= hires.left && freeSlots > 0) {
                        mercIds.add(pos.getId());
                        hires.left -= rowGold;
                        freeSlots--;
                        // R3.4a: the extra skill, when one is offered and its cost fits the gold left.
                        com.fumbbl.ffb.model.skill.Skill skill = coverageMercSkill(game, pos);
                        if (skill != null && mercSkillCost > hires.left) {
                            skill = null;
                        }
                        if (skill != null) {
                            hires.left -= mercSkillCost;
                        }
                        mercSkills.add(skill);
                        break;
                    }
                }
            }
            if (!mercIds.isEmpty()) {
                hires.mercenaryPositionIds = mercIds.toArray(new String[0]);
                hires.mercenarySkills = mercSkills.toArray(new com.fumbbl.ffb.model.skill.Skill[0]);
            }
        }
        if (DEBUG || com.fumbbl.ffb.ai.parity.ParityEnv.get("FFB_TRACE") != null) {
            System.err.println("JAVA_HIRE team=" + team.getId() + " gold=" + gold + " left=" + hires.left
                + " stars=" + java.util.Arrays.toString(hires.starPlayerPositionIds)
                + " mercs=" + java.util.Arrays.toString(hires.mercenaryPositionIds));
        }
        return hires;
    }

    /**
     * AbstractBuyInducementsDialog.getSelectedInducements, the hired-player part: the client adds
     * the STAR-usage type with the number of ticked stars and the LONER-usage type with the number
     * of ticked mercenaries to the command's InducementSet (Rust: selected_player_inducements).
     */
    private static void addSelectedPlayerInducements(Game game, com.fumbbl.ffb.model.InducementSet set,
            CoverageHires hires) {
        com.fumbbl.ffb.factory.InducementTypeFactory factory =
            game.getFactory(com.fumbbl.ffb.FactoryType.Factory.INDUCEMENT_TYPE);
        if (hires.starPlayerPositionIds.length > 0) {
            factory.allTypes().stream().filter(type -> type.hasUsage(com.fumbbl.ffb.inducement.Usage.STAR)).findFirst()
                .ifPresent(type -> set.addInducement(
                    new com.fumbbl.ffb.inducement.Inducement(type, hires.starPlayerPositionIds.length)));
        }
        if (hires.mercenaryPositionIds.length > 0) {
            factory.allTypes().stream().filter(type -> type.hasUsage(com.fumbbl.ffb.inducement.Usage.LONER)).findFirst()
                .ifPresent(type -> set.addInducement(
                    new com.fumbbl.ffb.inducement.Inducement(type, hires.mercenaryPositionIds.length)));
        }
        // R3.4d: getSelectedInducements :430-435, the STAFF-usage type with the staff count.
        if (hires.staffPositionIds.length > 0) {
            factory.allTypes().stream().filter(type -> type.hasUsage(com.fumbbl.ffb.inducement.Usage.STAFF)).findFirst()
                .ifPresent(type -> set.addInducement(
                    new com.fumbbl.ffb.inducement.Inducement(type, hires.staffPositionIds.length)));
        }
    }

    /**
     * R3.4d: one Infamous Coaching Staff member under the hire gate (FFB_INDUCEMENT_CASH), from the
     * gold the hires left: of the roster's INFAMOUS_STAFF positions (InfamousStaffTableModel rows,
     * shown with INDUCEMENT_STAFF_MAX &gt; 0), in position-id order (the away team from the end,
     * unless FFB_HIRE_SAME_STAR is set), the first whose cost fits. random_agent.rs coverage_staff.
     */
    private static void coverageStaff(Game game, Team team, CoverageHires hires) {
        if (com.fumbbl.ffb.ai.parity.ParityEnv.get("FFB_INDUCEMENT_CASH") == null
                || com.fumbbl.ffb.option.UtilGameOption.getIntOption(game,
                    com.fumbbl.ffb.option.GameOptionId.INDUCEMENT_STAFF_MAX) <= 0) {
            return;
        }
        List<com.fumbbl.ffb.model.RosterPosition> staff = new ArrayList<>();
        for (com.fumbbl.ffb.model.RosterPosition pos : team.getRoster().getPositions()) {
            if (com.fumbbl.ffb.PlayerType.INFAMOUS_STAFF == pos.getType()) {
                staff.add(pos);
            }
        }
        staff.sort((a, b) -> a.getId().compareTo(b.getId()));
        if (team != game.getTeamHome() && com.fumbbl.ffb.ai.parity.ParityEnv.get("FFB_HIRE_SAME_STAR") == null) {
            java.util.Collections.reverse(staff);
        }
        for (com.fumbbl.ffb.model.RosterPosition pos : staff) {
            if (pos.getCost() <= hires.left) {
                hires.staffPositionIds = new String[] { pos.getId() };
                hires.left -= pos.getCost();
                return;
            }
        }
    }

    private void injectCaptured(IDialogParameter dialog, Game game, GameState gameState) {
        com.fumbbl.ffb.net.commands.ClientCommand captured = comm.getCapturedCommand();
        if (captured != null) {
            String teamId = getDialogTeamId(dialog);
            // HARNESS FIX. A skill-use answer must be injected AS THE TEAM THAT OWNS THE PLAYER
            // the dialog names, not as the current team. `StepTrickster.handleCommand` accepts
            // CLIENT_USE_SKILL only behind `checkCommandIsFromPassivePlayer`, and Trickster is
            // offered to the DEFENDER while the blocker's team is current -- so the answer was
            // rejected, the dialog was never hidden, and the step re-showed it forever: gnome
            // bb2020 seed 2 asked Trickster 500 times and ran 1965 agent events against Rust's
            // 536. For every other skill-use dialog the named player IS on the current team, so
            // this resolves to the same side and changes nothing.
            if (teamId == null && dialog instanceof com.fumbbl.ffb.dialog.DialogSkillUseParameter) {
                String pid = ((com.fumbbl.ffb.dialog.DialogSkillUseParameter) dialog).getPlayerId();
                com.fumbbl.ffb.model.Player<?> owner = (pid == null) ? null : game.getPlayerById(pid);
                if (owner != null && owner.getTeam() != null) {
                    teamId = owner.getTeam().getId();
                }
            }
            try {
                if (teamId != null) {
                    MatchRunner.injectForTeam(gameState, captured,
                        teamId.equals(game.getTeamHome().getId()));
                } else {
                    MatchRunner.inject(gameState, captured);
                }
            } catch (RuntimeException e) {
                game.setDialogParameter(null);
            }
        } else {
            game.setDialogParameter(null);
        }
    }

    // ── Setup helpers (mirrors MatchRunner) ───────────────────────────────────

    private static void resetCurrentTeam(Game game) {
        boolean homePlaying = game.isHomePlaying();
        Team team = homePlaying ? game.getTeamHome() : game.getTeamAway();
        FieldModel fm = game.getFieldModel();
        for (Player<?> p : team.getPlayers()) {
            PlayerState ps = fm.getPlayerState(p);
            if (ps.canBeSetUpNextDrive()) {
                fm.setPlayerState(p, ps.changeBase(PlayerState.RESERVE));
                UtilBox.putPlayerIntoBox(game, p);
            } else {
                // ...and box the ones that CANNOT be set up, too. `SetupMechanic.checkSetup`
                // counts `playersOnField` purely by COORDINATE -- there is no state filter on
                // that branch -- so an injured player still standing on the pitch counts as
                // fielded. A BADLY_HURT player is not `canBeSetUpNextDrive()`, so it was neither
                // reset nor moved, and the 11 the harness then placed made 12: the server
                // answered SETUP_ERROR "You placed 12 Players on the field. Maximum are 11" and
                // the harness re-submitted the same setup forever (khorne bb2020 seed 93 @0 --
                // Java force-ended at max_iterations while Rust played on to step 234).
                // `putPlayerIntoBox` picks the box column FROM the state (BH/KO/SI/RIP/RSV) and
                // leaves the state alone, so this is exactly what a real client's box shows.
                UtilBox.putPlayerIntoBox(game, p);
            }
        }
    }

    private static void placeReserves(Game game, GameState gameState) {
        boolean homePlaying = game.isHomePlaying();
        Team team = homePlaying ? game.getTeamHome() : game.getTeamAway();

        FieldModel fm = game.getFieldModel();

        List<Player<?>> players = new ArrayList<>(java.util.Arrays.asList(team.getPlayers()));
        players.sort(java.util.Comparator.comparingInt(Player::getNr));

        // Only place players in RESERVE state — injured (BADLY_HURT/SI/RIP) and
        // still-KO'd players must not be placed. Filter availability FIRST, then cap at 11:
        // with 12+-man drafted teams, a KO'd jersey 1-11 must be replaced from the reserves
        // (jersey 12+), else fewer than min(11, available) players are fielded and the setup
        // validation loops on SETUP_ERROR forever (half-2 setup, human seed 2). Matches
        // Rust's canonical_setup_action().
        List<Player<?>> available = new ArrayList<>();
        for (Player<?> p : players) {
            PlayerState ps = fm.getPlayerState(p);
            if (ps != null && ps.getBase() == PlayerState.RESERVE) {
                available.add(p);
            }
        }
        if (available.size() > 11) available = available.subList(0, 11);

        int[][] losSquares = {{12,7},{12,6},{12,8},{12,5},{12,9},{12,4},{12,10}};
        int[][] overflowSq = {{5,5},{5,7},{5,9},{6,6},{6,8},{4,6},{4,8},{3,6},{3,8},{2,5},{2,9},{1,7}};
        int li = 0, oi = 0;
        int placed = 0;
        int n = available.size();
        int losNeeded = n >= 3 ? 3 : n;

        for (Player<?> p : available) {
            if (placed >= n) break;

            if (losNeeded > 0) {
                while (li < losSquares.length) {
                    int ox = losSquares[li][0], oy = losSquares[li++][1];
                    FieldCoordinate gc = homePlaying
                        ? new FieldCoordinate(ox, oy)
                        : new FieldCoordinate(ox, oy).transform();
                    if (fm.getPlayer(gc) == null) {
                        UtilServerSetup.setupPlayer(gameState, p.getId(), new FieldCoordinate(ox, oy));
                        losNeeded--;
                        placed++;
                        break;
                    }
                }
            } else {
                while (oi < overflowSq.length) {
                    int ox = overflowSq[oi][0], oy = overflowSq[oi++][1];
                    FieldCoordinate gc = homePlaying
                        ? new FieldCoordinate(ox, oy)
                        : new FieldCoordinate(ox, oy).transform();
                    if (fm.getPlayer(gc) == null) {
                        UtilServerSetup.setupPlayer(gameState, p.getId(), new FieldCoordinate(ox, oy));
                        placed++;
                        break;
                    }
                }
            }
        }
    }

    // ── Dialog team resolution ────────────────────────────────────────────────

    /**
     * The PlayerActions sendConcreteAction actually carries out. Anything else falls through to its
     * `default:` arm, which deselects without changing the game state.
     */
    private static boolean isHandledActingAction(PlayerAction pa) {
        switch (pa) {
            case MOVE:
            case STAND_UP:
            case BLOCK:
            case STAB:
            case CHAINSAW:
            case PROJECTILE_VOMIT:
            case BREATHE_FIRE:
            case GAZE:
            case GAZE_MOVE:
            case BLITZ:
            case BLITZ_MOVE:
            case BLITZ_SELECT:
            case STAND_UP_BLITZ:
            case FOUL:
            case FOUL_MOVE:
            case PASS:
            case PASS_MOVE:
            case HAND_OVER:
            case HAND_OVER_MOVE:
            case THROW_TEAM_MATE:
            case THROW_TEAM_MATE_MOVE:
            case KICK_TEAM_MATE:
            case KICK_TEAM_MATE_MOVE:
            case THROW_BOMB:
            case HAIL_MARY_PASS:
            case TREACHEROUS:
            case BLACK_INK:
            case MULTIPLE_BLOCK:
            case RAIDING_PARTY:
            // PUNT is forceDispatch(): the bare ActingPlayer(pid, PUNT) declaration pushes the
            // punt sequence at once, and the INIT_PUNT square wait is already driven by
            // sendPuntTarget. The missing case sent every heuristic punt through the
            // UNHANDLED_ACTING_ACTION deselect, while the Rust agent DECLARED it -- the whole
            // Punt family ran on one side only (dark_elf bb2025 seed 1 k=67).
            case PUNT:
            case PUNT_MOVE:
            case LOOK_INTO_MY_EYES:
            case BALEFUL_HEX:
            case CATCH_OF_THE_DAY:
            case THEN_I_STARTED_BLASTIN:
            case ALL_YOU_CAN_EAT:
            case FURIOUS_OUTPBURST:
            case THROW_KEG:
            case WISDOM_OF_THE_WHITE_DWARF:
            case AUTO_GAZE_ZOAT:
                return true;
            // R3.2h: carried out under --coverage-bias (sendConcreteAction walks secureTheBallPath);
            // random_agent.rs is_handled_acting_action mirrors it.
            case SECURE_THE_BALL:
                return com.fumbbl.ffb.ai.parity.heuristic.HeuristicDriver.COVERAGE_BIAS > 0.0f;
            default:
                return false;
        }
    }

    /**
     * R3.2h: the coverage-bias Secure the Ball walk -- from the player's square, each step to the
     * free on-pitch neighbour closest to the ball (Chebyshev distance), ties by (x, y), until on
     * the ball, no neighbour is closer, or the player's MA is spent. Server coordinates. Mirrors
     * random_agent.rs secure_the_ball_path.
     */
    private static List<FieldCoordinate> secureTheBallPath(Game game, String playerId) {
        List<FieldCoordinate> path = new ArrayList<>();
        FieldModel fm = game.getFieldModel();
        Player<?> p = game.getPlayerById(playerId);
        FieldCoordinate at = p == null ? null : fm.getPlayerCoordinate(p);
        FieldCoordinate ball = fm.getBallCoordinate();
        if (at == null || ball == null) {
            return path;
        }
        int ma = Math.max(0, p.getMovementWithModifiers());
        while (!at.equals(ball) && path.size() < ma) {
            FieldCoordinate best = null;
            int bestDist = Integer.MAX_VALUE;
            int atDist = Math.max(Math.abs(at.getX() - ball.getX()), Math.abs(at.getY() - ball.getY()));
            for (int dx = -1; dx <= 1; dx++) {
                for (int dy = -1; dy <= 1; dy++) {
                    if (dx == 0 && dy == 0) {
                        continue;
                    }
                    FieldCoordinate c = new FieldCoordinate(at.getX() + dx, at.getY() + dy);
                    if (!com.fumbbl.ffb.FieldCoordinateBounds.FIELD.isInBounds(c) || fm.getPlayer(c) != null) {
                        continue;
                    }
                    int d = Math.max(Math.abs(c.getX() - ball.getX()), Math.abs(c.getY() - ball.getY()));
                    if (d >= atDist) {
                        continue;
                    }
                    if (best == null || d < bestDist
                            || (d == bestDist && (c.getX() < best.getX()
                                || (c.getX() == best.getX() && c.getY() < best.getY())))) {
                        best = c;
                        bestDist = d;
                    }
                }
            }
            if (best == null) {
                break;
            }
            path.add(best);
            at = best;
        }
        return path;
    }

    private static String getDialogTeamId(IDialogParameter dialog) {
        if (dialog instanceof com.fumbbl.ffb.dialog.DialogBlockRollPropertiesParameter) {
            return ((com.fumbbl.ffb.dialog.DialogBlockRollPropertiesParameter) dialog).getChoosingTeamId();
        }
        if (dialog instanceof com.fumbbl.ffb.dialog.DialogArgueTheCallParameter) {
            return ((com.fumbbl.ffb.dialog.DialogArgueTheCallParameter) dialog).getTeamId();
        }
        if (dialog instanceof com.fumbbl.ffb.dialog.DialogBriberyAndCorruptionParameter) {
            return ((com.fumbbl.ffb.dialog.DialogBriberyAndCorruptionParameter) dialog).getTeamId();
        }
        if (dialog instanceof com.fumbbl.ffb.dialog.DialogPlayerChoiceParameter) {
            return ((com.fumbbl.ffb.dialog.DialogPlayerChoiceParameter) dialog).getTeamId();
        }
        if (dialog instanceof com.fumbbl.ffb.dialog.DialogBribesParameter) {
            return ((com.fumbbl.ffb.dialog.DialogBribesParameter) dialog).getTeamId();
        }
        if (dialog instanceof com.fumbbl.ffb.dialog.DialogPettyCashParameter) {
            return ((com.fumbbl.ffb.dialog.DialogPettyCashParameter) dialog).getTeamId();
        }
        if (dialog instanceof com.fumbbl.ffb.dialog.DialogWinningsReRollParameter) {
            return ((com.fumbbl.ffb.dialog.DialogWinningsReRollParameter) dialog).getTeamId();
        }
        return null;
    }

    private static String resolveTeamId(String name) {
        switch (name.toLowerCase()) {
            case "human":    return "teamHumanKalimar";
            case "orc":      return "teamOrcBattleLore";
            case "darkelves":
            case "darkelf":
            case "dark_elf": return "teamDarkElfKalimar";
            default:         return name;
        }
    }

    private static String escJson(String s) {
        return s.replace("\\", "\\\\").replace("\"", "\\\"");
    }

    /**
     * Interception target: every player UtilPassing.findInterceptors returns (the ENGINE's own
     * predicate, the same call StepIntercept makes), coordinate-sorted, 1 actionRng pick.
     * Mirrors Rust's AgentPrompt::Interception handling in random_agent.rs.
     */
    private void sendInterceptorChoice(Game game, GameState gameState) {
        Player<?>[] found = UtilPassing.findInterceptors(game,
            game.getPlayerById(game.getThrowerId()), game.getPassCoordinate());
        java.util.List<Player<?>> candidates = new java.util.ArrayList<>();
        if (found != null) {
            for (Player<?> p : found) {
                if (p != null) {
                    candidates.add(p);
                }
            }
        }
        if (candidates.isEmpty()) {
            MatchRunner.inject(gameState, new ClientCommandInterceptorChoice(null, null));
            return;
        }
        // The heuristic agent decides only WHETHER to intercept (Rust `AgentPrompt::Interception`,
        // T = 0.20); accepting takes `find_interceptors().first()` -- the ENGINE's own first
        // candidate, deliberately NOT the coordinate-sorted one the random pick below draws from.
        if (heuristic != null
            && heuristic.handles(com.fumbbl.ffb.ai.parity.heuristic.PromptClass.INTERCEPTION)) {
            String chosen = heuristic.intercept() ? candidates.get(0).getId() : null;
            // §M 2b(s) Yoink! (zero draws, mirrors Rust heuristic_agent's Interception arm): an
            // accepted interception with an offered skill uses it -- the client's "Use <skill>"
            // button takes the first interceptor that hasUnused(skill)
            // (DialogInterceptionHandler :81-84; with several it asks for a click, we take the first).
            com.fumbbl.ffb.model.skill.Skill offered = null;
            if (game.getDialogParameter() instanceof com.fumbbl.ffb.dialog.DialogInterceptionParameter) {
                offered = ((com.fumbbl.ffb.dialog.DialogInterceptionParameter) game.getDialogParameter())
                    .getInterceptionSkill();
            }
            if (chosen != null && offered != null) {
                for (Player<?> p : candidates) {
                    if (p.hasUnused(offered)) {
                        MatchRunner.inject(gameState, new ClientCommandInterceptorChoice(p.getId(), offered));
                        return;
                    }
                }
            }
            MatchRunner.inject(gameState, new ClientCommandInterceptorChoice(chosen, null));
            return;
        }
        candidates.sort((a, b) -> {
            FieldCoordinate ca = game.getFieldModel().getPlayerCoordinate(a);
            FieldCoordinate cb = game.getFieldModel().getPlayerCoordinate(b);
            int ax = ca != null ? ca.getX() : Integer.MAX_VALUE;
            int bx = cb != null ? cb.getX() : Integer.MAX_VALUE;
            if (ax != bx) {
                return Integer.compare(ax, bx);
            }
            int ay = ca != null ? ca.getY() : Integer.MAX_VALUE;
            int by = cb != null ? cb.getY() : Integer.MAX_VALUE;
            return Integer.compare(ay, by);
        });
        int idx = (int) Long.remainderUnsigned(actionRng.nextLong(), candidates.size());
        MatchRunner.inject(gameState, new ClientCommandInterceptorChoice(candidates.get(idx).getId(), null));
    }

}
