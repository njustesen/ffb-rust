package com.fumbbl.ffb.ai.simulation;

import com.eclipsesource.json.JsonArray;
import com.eclipsesource.json.JsonObject;
import com.eclipsesource.json.JsonValue;
import com.fumbbl.ffb.Direction;
import com.fumbbl.ffb.FieldCoordinate;
import com.fumbbl.ffb.PlayerAction;
import com.fumbbl.ffb.PlayerState;
import com.fumbbl.ffb.SeriousInjury;
import com.fumbbl.ffb.ai.MoveDecisionEngine;
import com.fumbbl.ffb.json.UtilJson;
import com.fumbbl.ffb.model.ActingPlayer;
import com.fumbbl.ffb.model.Game;
import com.fumbbl.ffb.model.Player;
import com.fumbbl.ffb.model.Team;
import com.fumbbl.ffb.model.TurnData;
import com.fumbbl.ffb.model.skill.Skill;
import com.fumbbl.ffb.net.NetCommandFactory;
import com.fumbbl.ffb.net.commands.ServerCommandGameState;
import com.fumbbl.ffb.net.commands.ServerCommandModelSync;
import com.fumbbl.ffb.report.IReport;
import com.fumbbl.ffb.report.ReportApothecaryChoice;
import com.fumbbl.ffb.report.ReportBlockChoice;
import com.fumbbl.ffb.report.ReportBribesRoll;
import com.fumbbl.ffb.report.ReportChainsawRoll;
import com.fumbbl.ffb.report.ReportCoinThrow;
import com.fumbbl.ffb.report.ReportFoul;
import com.fumbbl.ffb.report.ReportHandOver;
import com.fumbbl.ffb.report.ReportId;
import com.fumbbl.ffb.report.ReportInterceptionRoll;
import com.fumbbl.ffb.report.ReportKickoffScatter;
import com.fumbbl.ffb.report.ReportPassDeviate;
import com.fumbbl.ffb.report.ReportPilingOn;
import com.fumbbl.ffb.report.ReportPlayerAction;
import com.fumbbl.ffb.report.ReportPushback;
import com.fumbbl.ffb.report.ReportReceiveChoice;
import com.fumbbl.ffb.report.ReportReRoll;
import com.fumbbl.ffb.report.ReportSkillRoll;
import com.fumbbl.ffb.report.ReportPassBlock;
import com.fumbbl.ffb.report.ReportSkillUse;
import com.fumbbl.ffb.report.ReportWizardUse;
import com.fumbbl.ffb.report.mixed.ReportSelectGazeTarget;
import com.fumbbl.ffb.TurnMode;

import java.io.BufferedWriter;
import java.io.File;
import java.io.IOException;
import java.io.OutputStreamWriter;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.Random;
import java.util.logging.Level;
import java.util.logging.Logger;

/**
 * Parses FUMBBL replay files ({@code .ffbr}) and extracts human decision records
 * as JSONL in the same format as {@link JsonlTrainingDataCollector}.
 *
 * <h3>Record types produced</h3>
 * <ul>
 *   <li>{@code player_select}      — from PLAYER_ACTION + MDE (with fallback for non-MDE actions)</li>
 *   <li>{@code move_target}        — tracked across model syncs (all *_MOVE actions)</li>
 *   <li>{@code foul_target}        — from FOUL report (target player)</li>
 *   <li>{@code handoff_target}     — from HAND_OVER report (receiver player)</li>
 *   <li>{@code gaze_target}        — from SELECT_GAZE_TARGET report</li>
 *   <li>{@code pass_target}        — from pass coordinate or scatter-inverse</li>
 *   <li>{@code kickoff_target}     — from kickoff scatter inverse</li>
 *   <li>{@code dialog/BLOCK_ROLL_PROPERTIES} — from BLOCK_CHOICE (includes target_id)</li>
 *   <li>{@code dialog/SKILL_USE}             — from SKILL_USE report</li>
 *   <li>{@code dialog/RECEIVE_CHOICE}        — from RECEIVE_CHOICE report</li>
 *   <li>{@code dialog/COIN_CHOICE}           — from COIN_THROW report</li>
 *   <li>{@code dialog/RE_ROLL}               — from failed skill rolls + ReportReRoll</li>
 *   <li>{@code dialog/FOLLOWUP_CHOICE}       — from position changes after PUSHBACK</li>
 *   <li>{@code dialog/USE_APOTHECARY}        — from APOTHECARY_ROLL presence/absence</li>
 *   <li>{@code dialog/APOTHECARY_CHOICE}     — from APOTHECARY_CHOICE report</li>
 *   <li>{@code dialog/PILING_ON}             — from PILING_ON report</li>
 *   <li>{@code dialog/BLOODLUST_ACTION}      — from BLOOD_LUST_ROLL report (action=1: chose to roll)</li>
 *   <li>{@code dialog/USE_CHAINSAW}          — from CHAINSAW_ROLL + pending tracking</li>
 *   <li>{@code dialog/BRIBES}               — from BRIBES_ROLL report (action=0: used)</li>
 *   <li>{@code dialog/ARGUE_THE_CALL}       — from ARGUE_THE_CALL report (action=0: argued)</li>
 *   <li>{@code dialog/BRIBERY_AND_CORRUPTION_RE_ROLL} — from B&amp;C reroll report</li>
 *   <li>{@code dialog/INTERCEPTION}         — from INTERCEPTION_ROLL (action=0: attempted)</li>
 * </ul>
 */
public class FumbblReplayParser {

    private static final String AGENT_MODE = "fumbbl_replay";
    private static final Random RNG = new Random(0);

    // ── Entry point ───────────────────────────────────────────────────────────

    public static void main(String[] args) throws Exception {
        Logger.getLogger("").setLevel(Level.WARNING);
        Logger.getLogger("org.eclipse.jetty").setLevel(Level.OFF);

        File inputPath = null;
        File outputDir = null;
        int  shardNum  = -1;
        File perReplayDir = null;
        File tool = null;
        int from = 0, to = Integer.MAX_VALUE;
        List<File> positional = new ArrayList<>();

        for (int i = 0; i < args.length; i++) {
            switch (args[i]) {
                case "--shard": shardNum = Integer.parseInt(args[++i]); break;
                case "--per-replay": perReplayDir = new File(args[++i]); break;
                case "--tool": tool = new File(args[++i]); break;
                case "--from": from = Integer.parseInt(args[++i]); break;
                case "--to": to = Integer.parseInt(args[++i]); break;
                default:
                    if (!args[i].startsWith("-")) {
                        positional.add(new File(args[i]));
                        if (inputPath == null)      inputPath = new File(args[i]);
                        else if (outputDir == null) outputDir = new File(args[i]);
                    }
            }
        }

        if (perReplayDir != null) {
            if (positional.isEmpty()) {
                System.err.println("Usage: FumbblReplayParser --per-replay <outDir> [--tool <jar>] [--from N --to M] <dir|file.ffbr>...");
                System.exit(1);
            }
            runPerReplay(positional, perReplayDir, tool, from, to);
            return;
        }

        if (inputPath == null || outputDir == null) {
            System.err.println("Usage: FumbblReplayParser <inputDir|file.ffbr> <outputDir> [--shard N]");
            System.exit(1);
        }

        List<File> files = new ArrayList<>();
        if (inputPath.isDirectory()) {
            File[] found = inputPath.listFiles(f -> f.getName().endsWith(".ffbr"));
            if (found != null) Collections.addAll(files, found);
            files.sort(java.util.Comparator.comparing(File::getName));
        } else {
            files.add(inputPath);
        }

        if (files.isEmpty()) {
            System.err.println("No .ffbr files found in: " + inputPath);
            System.exit(1);
        }

        outputDir.mkdirs();

        if (shardNum < 0) {
            shardNum = 0;
            while (new File(outputDir, "shard_fumbbl_" + shardNum + ".jsonl").exists()) shardNum++;
        }

        File outFile = new File(outputDir, "shard_fumbbl_" + shardNum + ".jsonl");
        System.out.println("=== FumbblReplayParser ===");
        System.out.printf("  Input  : %s (%d file%s)%n", inputPath, files.size(), files.size() == 1 ? "" : "s");
        System.out.printf("  Output : %s%n", outFile.getAbsolutePath());

        HeadlessFantasyFootballServer server = new HeadlessFantasyFootballServer();
        int totalRecords = 0, parsedFiles = 0, failedFiles = 0;

        try (BufferedWriter writer = new BufferedWriter(
                new OutputStreamWriter(Files.newOutputStream(outFile.toPath()), StandardCharsets.UTF_8))) {
            for (File f : files) {
                try {
                    // Parse into a buffer, then tag every record with the replay it came from, its
                    // order inside that replay and the final score (records carried no game id, so a
                    // shard could not be split by game or weighted by outcome).
                    java.io.StringWriter buf = new java.io.StringWriter();
                    int count;
                    CUR = new PerReplay();
                    try (BufferedWriter bw = new BufferedWriter(buf)) {
                        count = parseFile(f, server, bw);
                    }
                    String replayId = f.getName().replaceFirst("\\.ffbr$", "");
                    int seq = 0;
                    for (String line : buf.toString().split("\n")) {
                        line = line.trim();
                        if (!line.startsWith("{")) continue;
                        writer.write("{\"replay_id\":\"" + replayId + "\",\"seq\":" + (seq++)
                            + ",\"final_score_home\":" + LAST_END_SCORE[0] + ",\"final_score_away\":" + LAST_END_SCORE[1]
                            + (line.length() > 2 ? "," : "") + line.substring(1));
                        writer.newLine();
                    }
                    totalRecords += count;
                    parsedFiles++;
                    if (parsedFiles % 10 == 0 || parsedFiles == files.size()) {
                        System.out.printf("  [%d/%d] records so far: %d%n", parsedFiles, files.size(), totalRecords);
                    }
                } catch (Exception e) {
                    failedFiles++;
                    System.err.printf("  WARN: failed to parse %s: %s%n", f.getName(), e.getMessage());
                }
            }
        }

        System.out.printf("Done. Parsed %d/%d files, %d decision records written to %s%n",
            parsedFiles, files.size(), totalRecords, outFile.getName());
        if (failedFiles > 0) System.out.printf("  (%d files failed)%n", failedFiles);
        System.out.printf("  model syncs parsed: %d, failed to parse (skipped): %d%n", SYNC_FAILURES[1], SYNC_FAILURES[0]);
        System.out.println("  record-building errors per report kind: " + REPORT_ERRORS);
        System.out.println("  unknown model changes dropped: " + UNKNOWN_MODEL_CHANGES);
    }

    /** [0] model syncs that failed to parse (skipped), [1] parsed -- over all files. */
    static final int[] SYNC_FAILURES = new int[2];
    /** Final score (home, away) of the replay parsed last; tags its records. */
    static final int[] LAST_END_SCORE = new int[2];
    /** Exceptions thrown while turning a report into a record, per report kind. */
    static final java.util.Map<String, Integer> REPORT_ERRORS = new java.util.TreeMap<>();
    /** Model-change ids unknown to this engine version, dropped from the syncs (counted). */
    static final java.util.Map<String, Integer> UNKNOWN_MODEL_CHANGES = new java.util.TreeMap<>();
    static final java.util.Set<String> KNOWN_MODEL_CHANGES = new java.util.HashSet<>();
    static {
        for (com.fumbbl.ffb.model.change.ModelChangeId id : com.fumbbl.ffb.model.change.ModelChangeId.values()) {
            KNOWN_MODEL_CHANGES.add(id.getName());
        }
    }

    // ── Per-replay outputs (BACKLOG §O, scripts/replay_parity_check.py) ───────

    /** What one replay produced: the counters the goal checker reads plus the state lines. */
    static final class PerReplay {
        int skippedSyncs;
        int appliedSyncs;
        int applyErrors;
        String firstApplyError;
        String endCheck = "not reached";
        final java.util.Map<String, Integer> recordErrors = new java.util.TreeMap<>();
        final java.util.Map<String, Integer> unknownModelChanges = new java.util.TreeMap<>();
        /** Commands the replay client would handle but this processor does not (must stay empty). */
        final java.util.Map<String, Integer> unhandledCommands = new java.util.TreeMap<>();
        /** "<commandArray index> <sha256 of canonical Game JSON>" per applied model sync. */
        final StringBuilder states = new StringBuilder();
    }

    static final File STATE_DUMP_DIR = System.getenv("FFB_REPLAY_STATE_DUMP") == null ? null
        : new File(System.getenv("FFB_REPLAY_STATE_DUMP"));
    static final int STATE_DUMP_MAX = System.getenv("FFB_REPLAY_STATE_DUMP_MAX") == null ? 3
        : Integer.parseInt(System.getenv("FFB_REPLAY_STATE_DUMP_MAX"));

    /** The replay being parsed (one per file; a fresh one even outside --per-replay mode). */
    static PerReplay CUR = new PerReplay();

    /**
     * A record could not be built. Counted per kind, globally and for the current replay
     * (these used to be swallowed silently by {@code catch (Exception ignored)}).
     */
    static void recordError(String kind, Exception e) {
        CUR.recordErrors.merge(kind, 1, Integer::sum);
        if (REPORT_ERRORS.merge(kind, 1, Integer::sum) == 1) {
            System.err.println("  first error on " + kind + ": " + e);
            StackTraceElement[] st = e.getStackTrace();
            for (int s = 0; s < Math.min(6, st.length); s++) System.err.println("      at " + st[s]);
        }
    }

    /**
     * Arrays of {@code Game.toJsonValue()} that serialise a HASH container (HashMap/HashSet). Their
     * order is either different on every JVM run (enum / identity-hash keys: gameOptionArray, cards,
     * prayers, skill categories, temporary skills/modifiers, inducements...) or a function of the
     * container's insertion/resize HISTORY (String / FieldCoordinate / Skill-name hashes). Neither
     * is model state, so the canonical form sorts them: elements ordered by their own canonical
     * text, compared as Java Strings (UTF-16 code units). Classified from the source 2026-11-22
     * (BACKLOG §O "canonical state form"); paths are object keys joined by '.', "[]" per array level.
     * Every OTHER array keeps its order (Lists, LinkedHashMap, Team.getPlayers() sorted by nr).
     */
    static final java.util.regex.Pattern UNORDERED_ARRAY = java.util.regex.Pattern.compile(String.join("|",
        "team(Home|Away)\\.specialRules",
        "team(Home|Away)\\.roster\\.positionArray",
        "team(Home|Away)\\.roster\\.positionArray\\[\\]\\.skillCategories(Normal|Double)",
        "team(Home|Away)\\.playerArray\\[\\](\\.player)?\\.temporary(Skills|Modifiers|Properties)Map\\..+",
        "team(Home|Away)\\.playerArray\\[\\](\\.player)?\\.usedSkills",
        "turnData(Home|Away)\\.inducementSet\\.(inducementArray|cardsAvailable|cardsActive|cardsDeactivated|starPlayerPositionIds|prayers)",
        "fieldModel\\.(pushbackSquareArray|moveSquareArray|trackNumberArray|diceDecorationArray|fieldMarkerArray|playerMarkerArray)",
        "fieldModel\\.playerDataArray\\[\\]\\.(cards|cardEffects)",
        "fieldModel\\.targetSelectionState\\.usedSkills",
        "actingPlayer\\.usedSkills",
        "gameOptions\\.gameOptionArray",
        "dialogParameter\\.nrOfCardsPerType"));

    /** {@code value} with every object's keys sorted (String order, stable for duplicates). */
    static JsonValue sortedCopy(JsonValue value) {
        return canonicalCopy(value, null);
    }

    /**
     * Keys sorted everywhere; when {@code path} is non-null, arrays matching {@link #UNORDERED_ARRAY}
     * are sorted by element text as well.
     */
    static JsonValue canonicalCopy(JsonValue value, String path) {
        if (value.isObject()) {
            JsonObject in = value.asObject();
            List<JsonObject.Member> members = new ArrayList<>();
            for (JsonObject.Member m : in) members.add(m);
            members.sort(java.util.Comparator.comparing(JsonObject.Member::getName));
            JsonObject out = new JsonObject();
            for (JsonObject.Member m : members) {
                String sub = path == null ? null : (path.isEmpty() ? m.getName() : path + "." + m.getName());
                out.add(m.getName(), canonicalCopy(m.getValue(), sub));
            }
            return out;
        }
        if (value.isArray()) {
            String sub = path == null ? null : path + "[]";
            List<JsonValue> elements = new ArrayList<>();
            for (JsonValue v : value.asArray()) elements.add(canonicalCopy(v, sub));
            if (path != null && UNORDERED_ARRAY.matcher(path).matches()) {
                elements.sort(java.util.Comparator.comparing(JsonValue::toString));
            }
            JsonArray out = new JsonArray();
            for (JsonValue v : elements) out.add(v);
            return out;
        }
        return value;
    }

    /** Canonical state text: {@code Game.toJsonValue()}, keys sorted, unordered arrays sorted. */
    static String canonicalGameJson(Game game) {
        return canonicalCopy(game.toJsonValue(), "").toString();
    }

    static String sha256Hex(byte[] data) {
        try {
            byte[] d = java.security.MessageDigest.getInstance("SHA-256").digest(data);
            StringBuilder sb = new StringBuilder(64);
            for (byte b : d) sb.append(String.format("%02x", b & 0xff));
            return sb.toString();
        } catch (java.security.NoSuchAlgorithmException e) {
            throw new IllegalStateException(e);
        }
    }

    static String sha256File(File f) throws IOException {
        try (java.io.InputStream in = Files.newInputStream(f.toPath())) {
            java.security.MessageDigest md = java.security.MessageDigest.getInstance("SHA-256");
            byte[] buf = new byte[1 << 20];
            int n;
            while ((n = in.read(buf)) > 0) md.update(buf, 0, n);
            StringBuilder sb = new StringBuilder(64);
            for (byte b : md.digest()) sb.append(String.format("%02x", b & 0xff));
            return sb.toString();
        } catch (java.security.NoSuchAlgorithmException e) {
            throw new IllegalStateException(e);
        }
    }

    static String jsonString(String s) {
        return s == null ? "null" : JsonValue.valueOf(s).toString();
    }

    static String jsonMap(java.util.Map<String, Integer> m) {
        StringBuilder sb = new StringBuilder("{");
        for (java.util.Map.Entry<String, Integer> e : m.entrySet()) {
            if (sb.length() > 1) sb.append(',');
            sb.append(jsonString(e.getKey())).append(':').append(e.getValue());
        }
        return sb.append('}').toString();
    }

    static void writeText(File f, String text) throws IOException {
        Files.write(f.toPath(), text.getBytes(StandardCharsets.UTF_8));
    }

    /**
     * --per-replay mode: every input (dirs and files, deduplicated by replay id, first wins) gets
     * {@code <id>.states}, {@code <id>.actions.jsonl}, {@code <id>.status.json} in {@code outDir},
     * plus {@code run_info.json} naming the tool (the jar) and its sha256.
     */
    static void runPerReplay(List<File> inputs, File outDir, File tool, int from, int to) throws Exception {
        java.util.LinkedHashMap<String, File> byId = new java.util.LinkedHashMap<>();
        for (File in : inputs) {
            List<File> files = new ArrayList<>();
            if (in.isDirectory()) {
                File[] found = in.listFiles(f -> f.isFile() && f.getName().endsWith(".ffbr"));
                if (found != null) Collections.addAll(files, found);
                files.sort(java.util.Comparator.comparing(File::getName));
            } else {
                files.add(in);
            }
            for (File f : files) byId.putIfAbsent(f.getName().replaceFirst("\\.ffbr$", ""), f);
        }
        outDir.mkdirs();
        if (tool == null) {
            tool = new File(FumbblReplayParser.class.getProtectionDomain().getCodeSource().getLocation().toURI());
        }
        String toolSha = tool.isFile() ? sha256File(tool) : "not-a-file:" + tool.getAbsolutePath();
        writeText(new File(outDir, "run_info.json"), "{\"tool\":" + jsonString(tool.getAbsolutePath().replace('\\', '/'))
            + ",\"tool_sha256\":" + jsonString(toolSha) + ",\"replays\":" + byId.size() + "}\n");
        System.out.printf("=== FumbblReplayParser --per-replay: %d replays -> %s (tool %s %s)%n",
            byId.size(), outDir, tool, toolSha.substring(0, Math.min(12, toolSha.length())));

        HeadlessFantasyFootballServer server = new HeadlessFantasyFootballServer();
        int n = 0, done = 0, bad = 0;
        long t0 = System.currentTimeMillis();
        for (java.util.Map.Entry<String, File> e : byId.entrySet()) {
            int idx = n++;
            if (idx < from || idx >= to) continue;
            String replayId = e.getKey();
            CUR = new PerReplay();
            String exception = null;
            java.io.StringWriter buf = new java.io.StringWriter();
            try (BufferedWriter bw = new BufferedWriter(buf)) {
                parseFile(e.getValue(), server, bw);
            } catch (Throwable t) {
                StringBuilder sb = new StringBuilder(t.toString());
                StackTraceElement[] st = t.getStackTrace();
                // The first frames are often JDK stream plumbing; show the first FFB frames too.
                int shown = 0;
                for (int s = 0; s < st.length && shown < 6; s++) {
                    if (s < 2 || st[s].getClassName().startsWith("com.fumbbl")) {
                        sb.append(" at ").append(st[s]);
                        shown++;
                    }
                }
                exception = sb.toString();
            }
            if (exception == null && CUR.applyErrors > 0) {
                exception = "model changes failed to apply in " + CUR.applyErrors + " syncs; first: " + CUR.firstApplyError;
            }
            if (exception == null && !CUR.unhandledCommands.isEmpty()) {
                exception = "unhandled commands " + CUR.unhandledCommands;
            }
            StringBuilder actions = new StringBuilder();
            int seq = 0;
            for (String line : buf.toString().split("\n")) {
                line = line.trim();
                if (!line.startsWith("{")) continue;
                actions.append("{\"replay_id\":\"").append(replayId).append("\",\"seq\":").append(seq++)
                    .append(",\"final_score_home\":").append(LAST_END_SCORE[0])
                    .append(",\"final_score_away\":").append(LAST_END_SCORE[1])
                    .append(line.length() > 2 ? "," : "").append(line.substring(1)).append('\n');
            }
            writeText(new File(outDir, replayId + ".states"), CUR.states.toString());
            writeText(new File(outDir, replayId + ".actions.jsonl"), actions.toString());
            writeText(new File(outDir, replayId + ".status.json"), "{\"exception\":" + jsonString(exception)
                + ",\"skipped_syncs\":" + CUR.skippedSyncs
                + ",\"applied_syncs\":" + CUR.appliedSyncs
                + ",\"apply_errors\":" + CUR.applyErrors
                + ",\"records\":" + seq
                + ",\"record_errors\":" + jsonMap(CUR.recordErrors)
                + ",\"end_check\":" + jsonString(CUR.endCheck)
                + ",\"unknown_model_changes\":" + jsonMap(CUR.unknownModelChanges)
                + ",\"unhandled_commands\":" + jsonMap(CUR.unhandledCommands) + "}\n");
            boolean clean = exception == null && CUR.skippedSyncs == 0 && CUR.recordErrors.isEmpty()
                && "OK".equals(CUR.endCheck);
            done++;
            if (!clean) bad++;
            if (done % 50 == 0) {
                System.out.printf("  [%d] %d incomplete, %.1f s%n", done, bad, (System.currentTimeMillis() - t0) / 1000.0);
            }
        }
        System.out.printf("Done. %d replays, %d incomplete, %.1f s%n", done, bad, (System.currentTimeMillis() - t0) / 1000.0);
        System.out.println("  record-building errors per kind: " + REPORT_ERRORS);
        System.out.println("  unknown model changes dropped: " + UNKNOWN_MODEL_CHANGES);
    }

    /**
     * Start-of-game position from the replay's END-of-game {@link Game}: a 1:1 copy of
     * {@code ClientReplayer.createGame} + {@code addTeam} (ffb-client-logic).
     */
    static Game startOfGame(Game oldGame) {
        Game game = new Game(oldGame.getApplicationSource(), oldGame.getRules().getFactoryManager());
        game.setId(oldGame.getId());
        game.setTurnTime(oldGame.getTurnTime());
        game.setGameTime(oldGame.getGameTime());
        game.setHomePlaying(true);
        game.setTurnMode(TurnMode.START_GAME);
        game.setDialogParameter(new com.fumbbl.ffb.dialog.DialogStartGameParameter());
        game.getFieldModel().setWeather(com.fumbbl.ffb.Weather.NICE);
        game.getOptions().init(oldGame.getOptions());
        com.fumbbl.ffb.model.GameResult oldGameResult = oldGame.getGameResult();
        addTeam(game, oldGame.getTeamHome(), oldGameResult.getTeamResultHome(), true);
        addTeam(game, oldGame.getTeamAway(), oldGameResult.getTeamResultAway(), false);
        com.fumbbl.ffb.factory.IFactorySource factorySource =
            oldGame.getRules().forContext(com.fumbbl.ffb.FactoryType.FactoryContext.GAME);
        game.getTurnDataHome().getInducementSet().initFrom(factorySource, new com.fumbbl.ffb.model.InducementSet().toJsonValue());
        game.getTurnDataAway().getInducementSet().initFrom(factorySource, new com.fumbbl.ffb.model.InducementSet().toJsonValue());
        game.initializeRules();
        return game;
    }

    private static void addTeam(Game pGame, Team pTeam, com.fumbbl.ffb.model.TeamResult pOldTeamResult, boolean pHomeTeam) {
        Player<?>[] players = pTeam.getPlayers();
        if (pHomeTeam) {
            pGame.getFieldModel().remove(pGame.getTeamHome());
            pGame.setTeamHome(pTeam);
        } else {
            pGame.getFieldModel().remove(pGame.getTeamAway());
            pGame.setTeamAway(pTeam);
        }
        com.fumbbl.ffb.model.FieldModel fieldModel = pGame.getFieldModel();
        for (Player<?> player : players) {
            // remove mercs, stars and raised players, they will be added via command later
            com.fumbbl.ffb.PlayerType playerType = player.getPlayerType();
            if ((playerType == null) || (playerType == com.fumbbl.ffb.PlayerType.MERCENARY)
                || (playerType == com.fumbbl.ffb.PlayerType.RAISED_FROM_DEAD)) {
                fieldModel.remove(player);
                pTeam.removePlayer(player);
            } else {
                com.fumbbl.ffb.model.PlayerResult playerResult = pGame.getGameResult().getPlayerResult(player);
                if (player.getRecoveringInjury() != null) {
                    fieldModel.setPlayerState(player, new PlayerState(PlayerState.MISSING));
                    playerResult.setSendToBoxReason(com.fumbbl.ffb.SendToBoxReason.MNG);
                } else {
                    fieldModel.setPlayerState(player, new PlayerState(PlayerState.RESERVE));
                }
                playerResult.setSeriousInjury(null);
                playerResult.setSeriousInjuryDecay(null);
                player.getEnhancementSources().forEach(player::removeEnhancements);
                playerResult.setCurrentSpps(pOldTeamResult.getPlayerResult(player).getCurrentSpps());
                com.fumbbl.ffb.util.UtilBox.putPlayerIntoBox(pGame, player);
            }
        }
    }

    static void countUnknown(String key) {
        UNKNOWN_MODEL_CHANGES.merge(key, 1, Integer::sum);
        CUR.unknownModelChanges.merge(key, 1, Integer::sum);
    }

    /**
     * A KNOWN model change can still carry a value only a newer FUMBBL server knows (a prayer or a
     * re-roll property this engine version has no constant for). Same rule as unknown model-change
     * ids: that content is dropped and reported ("<id>=<value>" / "reRollProperty=<name>"), never
     * added to the engine. Returns true when the whole change must be dropped; otherwise removes
     * the unknown elements in place.
     */
    static boolean dropUnknownValues(Game game, JsonObject mc) {
        String id = mc.getString("modelChangeId", "");
        JsonValue value = mc.get("modelChangeValue");
        com.fumbbl.ffb.factory.PrayerFactory prayers = game.getFactory(com.fumbbl.ffb.FactoryType.Factory.PRAYER);
        switch (id) {
            case "fieldModelAddPrayer":
            case "fieldModelRemovePrayer":
                if (prayers != null && value != null && value.isString()) {
                    try {
                        prayers.valueOf(value.asString());
                    } catch (IllegalArgumentException e) {
                        countUnknown(id + "=" + value.asString());
                        return true;
                    }
                }
                return false;
            case "inducementSetAddPrayer":
            case "inducementSetRemovePrayer":
                if (prayers != null && value != null && value.isString() && prayers.forName(value.asString()) == null) {
                    countUnknown(id + "=" + value.asString());
                    return true;
                }
                return false;
            case "inducementSetAddInducement":
            case "inducementSetRemoveInducement":
                // An inducement type this ruleset has no constant for decodes to a null map key in
                // InducementSet (every unknown type collides on it) and NPEs wherever the set is read.
                if (value != null && value.isObject()) {
                    String typeName = value.asObject().getString("inducementType", null);
                    if (typeName != null && !knownInducementType(game, typeName)) {
                        countUnknown(id + "=" + typeName);
                        return true;
                    }
                }
                return false;
            default:
                break;
        }
        if (value != null && value.isObject()) {
            // DialogUseInducementParameter: an inducement type this engine has no constant for
            // decodes to null and NPEs in toJsonValue (dwarfenWisdom, 2026-11-22).
            JsonValue types = value.asObject().get("inducementTypeArray");
            if (types != null && types.isArray()) {
                JsonArray keptTypes = new JsonArray();
                boolean changed = false;
                for (JsonValue t : types.asArray()) {
                    if (t.isString() && !knownInducementType(game, t.asString())) {
                        countUnknown("inducementType=" + t.asString());
                        changed = true;
                    } else {
                        keptTypes.add(t);
                    }
                }
                if (changed) value.asObject().set("inducementTypeArray", keptTypes);
            }
            JsonValue props = value.asObject().get("reRollProperties");
            if (props != null && props.isArray()) {
                com.fumbbl.ffb.factory.ReRollPropertyFactory rrp = new com.fumbbl.ffb.factory.ReRollPropertyFactory();
                JsonArray keptProps = new JsonArray();
                boolean changed = false;
                for (JsonValue p : props.asArray()) {
                    if (p.isString() && rrp.forName(p.asString()) == null) {
                        countUnknown("reRollProperty=" + p.asString());
                        changed = true;
                    } else {
                        keptProps.add(p);
                    }
                }
                if (changed) value.asObject().set("reRollProperties", keptProps);
            }
        }
        return false;
    }

    static boolean knownInducementType(Game game, String name) {
        com.fumbbl.ffb.factory.InducementTypeFactory itf =
            game.getFactory(com.fumbbl.ffb.FactoryType.Factory.INDUCEMENT_TYPE);
        return itf.forName(name) != null;
    }

    /**
     * The serverGameState's inducement sets can carry an inducement type this ruleset does not
     * know (dwarfenWisdom); InducementSet.initFrom would key it by null. Same rule as the model
     * changes: the entry is removed from the JSON and counted as "inducementArray=<name>"; an
     * unknown prayer name likewise ("prayers=<name>").
     * Returns true when something was removed (the caller then decodes the game again).
     */
    static boolean dropUnknownInducements(Game game, JsonObject gameJson) {
        boolean changed = false;
        for (String turnData : new String[]{"turnDataHome", "turnDataAway"}) {
            JsonValue td = gameJson.get(turnData);
            if (td == null || !td.isObject()) continue;
            JsonValue set = td.asObject().get("inducementSet");
            if (set == null || !set.isObject()) continue;
            JsonValue arr = set.asObject().get("inducementArray");
            if (arr == null || !arr.isArray()) continue;
            JsonArray kept = new JsonArray();
            boolean dropped = false;
            for (JsonValue ind : arr.asArray()) {
                String typeName = ind.isObject() ? ind.asObject().getString("inducementType", null) : null;
                if (typeName != null && !knownInducementType(game, typeName)) {
                    countUnknown("inducementArray=" + typeName);
                    dropped = true;
                } else {
                    kept.add(ind);
                }
            }
            if (dropped) {
                set.asObject().set("inducementArray", kept);
                changed = true;
            }
            // prayers: an unknown name becomes a null element of the prayer set and NPEs in
            // InducementSet.toJsonValue (Blessing of Nuffle; same key as inducementSetAddPrayer)
            JsonValue prayerArr = set.asObject().get("prayers");
            com.fumbbl.ffb.factory.PrayerFactory prayers = game.getFactory(com.fumbbl.ffb.FactoryType.Factory.PRAYER);
            if (prayerArr != null && prayerArr.isArray() && prayers != null) {
                JsonArray keptPrayers = new JsonArray();
                boolean droppedPrayer = false;
                for (JsonValue p : prayerArr.asArray()) {
                    if (p.isString() && prayers.forName(p.asString()) == null) {
                        countUnknown("prayers=" + p.asString());
                        droppedPrayer = true;
                    } else {
                        keptPrayers.add(p);
                    }
                }
                if (droppedPrayer) {
                    set.asObject().set("prayers", keptPrayers);
                    changed = true;
                }
            }
        }
        return changed;
    }

    /**
     * A report whose id this engine version does not know (a newer FUMBBL server, e.g.
     * dwarfenWisdomRoll) makes ReportList.initFrom throw, and the WHOLE sync -- model changes
     * included -- was skipped. Same rule as unknown model-change ids: the report is dropped and
     * counted as "report=<id>". Reports never enter the Game state.
     */
    static void dropUnknownReports(JsonObject cmdObj) {
        JsonValue rl = cmdObj.get("reportList");
        if (rl == null || !rl.isObject()) return;
        JsonValue reports = rl.asObject().get("reports");
        if (reports == null || !reports.isArray()) return;
        com.fumbbl.ffb.factory.ReportIdFactory ids = new com.fumbbl.ffb.factory.ReportIdFactory();
        JsonArray kept = new JsonArray();
        boolean changed = false;
        for (JsonValue r : reports.asArray()) {
            String rid = r.isObject() ? r.asObject().getString("reportId", null) : null;
            if (rid != null && ids.forName(rid) == null) {
                countUnknown("report=" + rid);
                changed = true;
            } else {
                kept.add(r);
            }
        }
        if (changed) rl.asObject().set("reports", kept);
    }

    /** ClientCommandHandlerModelSync.IGNORE_PLAYER_MARKER (used whenever the client is not a PLAYER). */
    static final java.util.Set<com.fumbbl.ffb.model.change.ModelChangeId> IGNORE_PLAYER_MARKER =
        new java.util.HashSet<>(java.util.Arrays.asList(
            com.fumbbl.ffb.model.change.ModelChangeId.FIELD_MODEL_ADD_PLAYER_MARKER,
            com.fumbbl.ffb.model.change.ModelChangeId.FIELD_MODEL_REMOVE_PLAYER_MARKER));

    /** ClientReplayer.reset: re-add every inducement with its current value (a fresh object, uses reset). */
    static void resetInducements(com.fumbbl.ffb.model.InducementSet inducementSet) {
        inducementSet.getInducementMapping().forEach((type, inducement) ->
            inducementSet.addInducement(new com.fumbbl.ffb.inducement.Inducement(type, inducement.getValue())));
    }

    /** 1:1 copy of ClientCommandHandlerAddPlayer.handleNetCommand (model part). */
    static void handleAddPlayer(Game game, com.fumbbl.ffb.net.commands.ServerCommandAddPlayer addPlayerCommand) {
        Team team = game.getTeamHome().getId().equals(addPlayerCommand.getTeamId()) ? game.getTeamHome()
            : game.getTeamAway();
        Player<?> oldPlayer = team.getPlayerById(addPlayerCommand.getPlayer().getId());
        if (oldPlayer == null) {
            team.addPlayer(addPlayerCommand.getPlayer());
            com.fumbbl.ffb.model.RosterPosition rosterPosition =
                team.getRoster().getPositionById(addPlayerCommand.getPlayer().getPositionId());
            addPlayerCommand.getPlayer().updatePosition(rosterPosition, game.getRules(), game.getId());
        } else if (oldPlayer instanceof com.fumbbl.ffb.model.RosterPlayer) {
            oldPlayer.init(addPlayerCommand.getPlayer(), game.getRules());
        } else {
            return;
        }
        game.getFieldModel().setPlayerState(addPlayerCommand.getPlayer(), addPlayerCommand.getPlayerState());
        com.fumbbl.ffb.util.UtilBox.putPlayerIntoBox(game, addPlayerCommand.getPlayer());
        com.fumbbl.ffb.model.PlayerResult playerResult = game.getGameResult().getPlayerResult(addPlayerCommand.getPlayer());
        playerResult.setSendToBoxReason(addPlayerCommand.getSendToBoxReason());
        playerResult.setSendToBoxTurn(addPlayerCommand.getSendToBoxTurn());
        playerResult.setSendToBoxHalf(addPlayerCommand.getSendToBoxHalf());
    }

    /** 1:1 copy of ClientCommandHandlerZapPlayer.handleNetCommand. */
    static void handleZapPlayer(Game game, com.fumbbl.ffb.net.commands.ServerCommandZapPlayer command) {
        Team team = game.getTeamById(command.getTeamId());
        Player<?> player = team.getPlayerById(command.getPlayerId());
        if (player instanceof com.fumbbl.ffb.model.RosterPlayer) {
            com.fumbbl.ffb.model.RosterPlayer rosterPlayer = (com.fumbbl.ffb.model.RosterPlayer) player;
            com.fumbbl.ffb.model.ZappedPlayer zappedPlayer = new com.fumbbl.ffb.model.ZappedPlayer();
            zappedPlayer.init(rosterPlayer, game.getRules());
            team.addPlayer(zappedPlayer);
            game.getFieldModel().sendPosition(player);
        }
    }

    /** 1:1 copy of ClientCommandHandlerUnzapPlayer.handleNetCommand. */
    static void handleUnzapPlayer(Game game, com.fumbbl.ffb.net.commands.ServerCommandUnzapPlayer command) {
        Team team = game.getTeamById(command.getTeamId());
        Player<?> player = team.getPlayerById(command.getPlayerId());
        if (player instanceof com.fumbbl.ffb.model.ZappedPlayer) {
            com.fumbbl.ffb.model.ZappedPlayer zappedPlayer = (com.fumbbl.ffb.model.ZappedPlayer) player;
            com.fumbbl.ffb.model.RosterPlayer rosterPlayer = zappedPlayer.getOriginalPlayer();
            team.addPlayer(rosterPlayer);
            game.getFieldModel().sendPosition(rosterPlayer);
        }
    }

    /** 1:1 copy of ClientCommandHandlerRemovePlayer.handleNetCommand (model part). */
    static void handleRemovePlayer(Game game, com.fumbbl.ffb.net.commands.ServerCommandRemovePlayer command) {
        com.fumbbl.ffb.model.GameResult gameResult = game.getGameResult();
        Player<?> player = game.getPlayerById(command.getPlayerId());
        game.getFieldModel().remove(player);
        game.getFieldModel().setPlayerState(player, null);
        if (game.getTeamHome().hasPlayer(player)) {
            game.getTeamHome().removePlayer(player);
            gameResult.getTeamResultHome().removePlayerResult(player);
        }
        if (game.getTeamAway().hasPlayer(player)) {
            game.getTeamAway().removePlayer(player);
            gameResult.getTeamResultAway().removePlayerResult(player);
        }
    }

    // ── File parsing ──────────────────────────────────────────────────────────

    static int parseFile(File file, HeadlessFantasyFootballServer server, BufferedWriter writer)
            throws IOException {

        // Every replay's records must depend on that replay alone, not on which files the run
        // parsed before it (the MDE scorers draw from this RNG).
        RNG.setSeed(0);
        byte[] raw = Files.readAllBytes(file.toPath());
        JsonObject root = UtilJson.gunzip(raw).asObject();

        JsonArray commandArray = root.get("commandArray").asArray();
        if (commandArray == null || commandArray.size() == 0) return 0;

        NetCommandFactory factory = new NetCommandFactory(server);

        Game game = null;
        int startIdx = 0;
        for (int i = 0; i < commandArray.size(); i++) {
            JsonObject cmdObj = commandArray.get(i).asObject();
            if ("serverGameState".equals(cmdObj.getString("netCommandId", ""))) {
                ServerCommandGameState gsCmd =
                    (ServerCommandGameState) factory.forJsonValue(server, commandArray.get(i));
                // The inducement types a game knows depend on its rules, so decode once, strip
                // the unknown ones from the JSON, and decode again.
                if (gsCmd != null && gsCmd.getGame() != null && cmdObj.get("game") != null
                    && dropUnknownInducements(gsCmd.getGame(), cmdObj.get("game").asObject())) {
                    gsCmd = (ServerCommandGameState) factory.forJsonValue(server, commandArray.get(i));
                }
                if (gsCmd != null) {
                    game = gsCmd.getGame();
                    startIdx = i + 1;
                }
                break;
            }
        }
        if (game == null) return 0;
        // The replay's serverGameState is the END-of-game state (half 2, endGame, final score).
        // Rebuild the start-of-game position exactly as the real client does before replaying
        // (ClientReplayer.createGame/addTeam); without this every record carries the final board.
        Game endGame = game;
        game = startOfGame(game);

        int recordCount = 0;

        // ── move_target tracking ──────────────────────────────────────────────
        String     pendingMovePlayerId      = null;
        String     pendingMoveActionType    = null;
        JsonObject pendingMoveState         = null;
        List<FieldCoordinate> pendingMoveCands = null;
        double[]   pendingMoveScores        = null;
        boolean    pendingMoveHasEnd        = false;
        boolean    pendingMoveBallCarrier   = false;
        boolean    pendingMoveBallRetriever = false;
        boolean    pendingMoveReceiver      = false;
        String     nextMovePlayerId         = null;
        PlayerAction nextMoveAction         = null;

        // ── RE_ROLL pending ───────────────────────────────────────────────────
        // Set when a skill roll fails (not rerolled). Cleared when RE_ROLL fires
        // (action=0) or when the next sync has no RE_ROLL (action=1).
        String     rrPlayerId   = null;
        String     rrActionName = null;
        int        rrMinRoll    = 0;
        boolean    rrIsFumble   = false;
        JsonObject rrState      = null;

        // ── FOLLOWUP_CHOICE pending ───────────────────────────────────────────
        String     fuAttackerId = null;
        int        fuAttackerX  = -1, fuAttackerY = -1;
        int        fuTargetX    = -1, fuTargetY   = -1;
        JsonObject fuState      = null;
        int        fuCheckSyncs = 0;

        // ── USE_APOTHECARY + APOTHECARY_CHOICE pending ────────────────────────
        String     apoPlayerId       = null;
        int        apoOldStateBase   = -1;
        String     apoOldSI          = null;
        JsonObject apoDeclineState   = null;
        int        apoCountdown      = 0;
        // For APOTHECARY_CHOICE cross-comparison:
        int        apoNewStateBase   = -1;
        String     apoNewSI          = null;
        String     apoChoicePlayerId = null;

        // ── Pass target pending ───────────────────────────────────────────────
        FieldCoordinate pendingPassCoord  = null;
        JsonObject      pendingPassState  = null;
        boolean         pendingPassDeviated = false;

        // ── USE_CHAINSAW pending ──────────────────────────────────────────────
        boolean    pendingChainsaw      = false;
        JsonObject pendingChainsawState = null;

        // ── PASS_BLOCK pending ────────────────────────────────────────────────
        // When ReportPassBlock fires with isPassBlockAvailable=true, track eligible players.
        // Post-change: if a PASS_BLOCK player moved → action=0; else → action=1.
        String     pbPlayerId    = null;
        JsonObject pbState       = null;
        int        pbOldX        = -1, pbOldY = -1;

        // ── TOUCHBACK pending ─────────────────────────────────────────────────
        // When TurnMode becomes TOUCHBACK pre-change, capture state.
        // Post-change: whoever now has the ball is the touchback receiver.
        JsonObject touchbackState = null;
        boolean    touchbackPending = false;

        // ─────────────────────────────────────────────────────────────────────

        for (int i = 0; i < startIdx - 1; i++) {
            // Anything ahead of the serverGameState is never replayed; it must not exist.
            CUR.unhandledCommands.merge("before-game-state:" + commandArray.get(i).asObject().getString("netCommandId", ""), 1, Integer::sum);
        }
        for (int i = startIdx; i < commandArray.size(); i++) {
            JsonObject cmdObj = commandArray.get(i).asObject();
            String netCommandId = cmdObj.getString("netCommandId", "");
            if (!"serverModelSync".equals(netCommandId)) {
                // The replay client (ClientReplayer.replayTo) hands EVERY replayable command to its
                // handler; these three change the Game (stars/mercs/raised players arrive this way).
                switch (netCommandId) {
                    case "serverAddPlayer":
                        handleAddPlayer(game, (com.fumbbl.ffb.net.commands.ServerCommandAddPlayer)
                            factory.forJsonValue(game.getRules(), commandArray.get(i)));
                        break;
                    case "serverZapPlayer":
                        handleZapPlayer(game, (com.fumbbl.ffb.net.commands.ServerCommandZapPlayer)
                            factory.forJsonValue(game.getRules(), commandArray.get(i)));
                        break;
                    case "serverUnzapPlayer":
                        handleUnzapPlayer(game, (com.fumbbl.ffb.net.commands.ServerCommandUnzapPlayer)
                            factory.forJsonValue(game.getRules(), commandArray.get(i)));
                        break;
                    case "serverRemovePlayer":
                        handleRemovePlayer(game, (com.fumbbl.ffb.net.commands.ServerCommandRemovePlayer)
                            factory.forJsonValue(game.getRules(), commandArray.get(i)));
                        break;
                    default:
                        CUR.unhandledCommands.merge(netCommandId, 1, Integer::sum);
                }
                continue;
            }

            // A newer FUMBBL server emits model changes this engine does not know (e.g. bb2025
            // actingPlayerSetInitialAdjacentPartnerIds on EVERY activation). One unknown entry
            // used to make the whole sync unparsable, dropping the activation with it. Drop only
            // the unknown entries (they carry state this engine version has no field for).
            JsonValue mcl = cmdObj.get("modelChangeList");
            if (mcl != null && mcl.isObject() && mcl.asObject().get("modelChangeArray") != null) {
                JsonArray kept = new JsonArray();
                for (JsonValue mc : mcl.asObject().get("modelChangeArray").asArray()) {
                    String id = mc.isObject() ? mc.asObject().getString("modelChangeId", "") : "";
                    if (!KNOWN_MODEL_CHANGES.contains(id)) {
                        countUnknown(id);
                    } else if (!dropUnknownValues(game, mc.asObject())) {
                        kept.add(mc);
                    }
                }
                mcl.asObject().set("modelChangeArray", kept);
            }
            dropUnknownReports(cmdObj);
            ServerCommandModelSync syncCmd;
            try {
                syncCmd = (ServerCommandModelSync) factory.forJsonValue(game.getRules(), commandArray.get(i));
            } catch (Exception e) {
                SYNC_FAILURES[0]++;
                if (CUR.skippedSyncs++ == 0) System.err.println("  " + file.getName() + " sync " + i + " unparsable: " + e);
                continue;
            }
            if (syncCmd == null) {
                SYNC_FAILURES[0]++;
                if (CUR.skippedSyncs++ == 0) System.err.println("  " + file.getName() + " sync " + i + " decoded to null");
                continue;
            }
            SYNC_FAILURES[1]++;

            IReport[] reports = syncCmd.getReportList().getReports();

            // ── PRE-SYNC CHECKS ────────────────────────────────────────────────
            // RE_ROLL decline: if pending from last sync and no RE_ROLL in this sync
            if (rrState != null) {
                boolean hasReRoll = false;
                for (IReport r : reports) {
                    if (r.getId() == ReportId.RE_ROLL) { hasReRoll = true; break; }
                }
                if (!hasReRoll) {
                    try {
                        JsonObject rec = buildReRollRecord(rrPlayerId, rrActionName, rrMinRoll, rrIsFumble, rrState, 1);
                        if (rec != null) { writer.write(rec.toString()); writer.newLine(); recordCount++; }
                    } catch (Exception e) { recordError("RE_ROLL_DECLINE", e); }
                    rrState = null; rrPlayerId = null;
                }
            }

            // USE_APOTHECARY decline: countdown
            if (apoPlayerId != null && apoCountdown > 0) {
                boolean hasApoRoll = false;
                for (IReport r : reports) {
                    if (r.getId() == ReportId.APOTHECARY_ROLL) { hasApoRoll = true; break; }
                }
                if (!hasApoRoll) {
                    apoCountdown--;
                    if (apoCountdown <= 0) {
                        try {
                            JsonObject rec = buildUseApothecaryRecord(apoPlayerId, apoOldStateBase, apoOldSI, apoDeclineState, 1);
                            if (rec != null) { writer.write(rec.toString()); writer.newLine(); recordCount++; }
                        } catch (Exception e) { recordError("USE_APOTHECARY_DECLINE", e); }
                        apoPlayerId = null; apoDeclineState = null;
                    }
                }
            }

            // ── PRE-CHANGE PASS ────────────────────────────────────────────────

            for (IReport report : reports) {
                JsonObject rec = null;
                try {
                    switch (report.getId()) {

                        // Block dice — includes target_id
                        case BLOCK_CHOICE:
                            rec = buildBlockRollPropertiesRecord(game, (ReportBlockChoice) report);
                            break;

                        // Skill use
                        case SKILL_USE:
                            rec = buildSkillUseRecord(game, (ReportSkillUse) report);
                            break;

                        // Receive/kick
                        case RECEIVE_CHOICE:
                            rec = buildReceiveChoiceRecord(game, (ReportReceiveChoice) report);
                            break;

                        // Coin toss
                        case COIN_THROW:
                            rec = buildCoinChoiceRecord(game, (ReportCoinThrow) report);
                            break;

                        // Foul target
                        case FOUL:
                            rec = buildFoulTargetRecord(game, (ReportFoul) report);
                            break;

                        // Handoff target
                        case HAND_OVER:
                            rec = buildHandoffTargetRecord(game, (ReportHandOver) report);
                            break;

                        // Gaze target
                        case SELECT_GAZE_TARGET:
                            rec = buildGazeTargetRecord(game, (ReportSelectGazeTarget) report);
                            break;

                        // Re-roll used (action=0)
                        case RE_ROLL: {
                            if (rrState != null) {
                                rec = buildReRollRecord(rrPlayerId, rrActionName, rrMinRoll, rrIsFumble, rrState, 0);
                                rrState = null; rrPlayerId = null;
                            }
                            break;
                        }

                        // Piling On
                        case PILING_ON:
                            rec = buildPilingOnRecord(game, (ReportPilingOn) report);
                            break;

                        // Injury — set up apothecary tracking
                        case INJURY: {
                            String defenderId = getInjuryDefenderId(report);
                            PlayerState injState = getInjuryPlayerState(report);
                            SeriousInjury injSI = getInjurySeriousInjury(report);
                            if (defenderId != null && injState != null) {
                                int base = injState.getBase();
                                if (base == PlayerState.BADLY_HURT
                                        || base == PlayerState.SERIOUS_INJURY
                                        || base == PlayerState.RIP) {
                                    Player<?> injPlayer = game.getPlayerById(defenderId);
                                    if (injPlayer != null) {
                                        boolean injIsHome = game.getTeamHome().hasPlayer(injPlayer);
                                        TurnData injTD = injIsHome
                                            ? game.getTurnDataHome() : game.getTurnDataAway();
                                        int apos = injTD != null
                                            ? (injTD.getApothecaries() + injTD.getWanderingApothecaries()) : 0;
                                        if (apos > 0) {
                                            apoPlayerId     = defenderId;
                                            apoOldStateBase = base;
                                            apoOldSI        = injSI != null ? injSI.getName() : null;
                                            apoDeclineState = GameStateSerializer.serialize(game);
                                            apoCountdown    = 3;
                                            apoNewStateBase = -1; apoNewSI = null;
                                            apoChoicePlayerId = defenderId;
                                        }
                                    }
                                }
                            }
                            break;
                        }

                        // Apothecary rolled (used → emit USE_APOTHECARY action=0)
                        case APOTHECARY_ROLL: {
                            String pid = getApothecaryRollPlayerId(report);
                            PlayerState newState = getApothecaryRollPlayerState(report);
                            SeriousInjury newSI = getApothecaryRollSeriousInjury(report);
                            if (pid != null && apoPlayerId != null && pid.equals(apoPlayerId)) {
                                rec = buildUseApothecaryRecord(apoPlayerId, apoOldStateBase, apoOldSI, apoDeclineState, 0);
                                apoCountdown = 0;
                                apoNewStateBase = newState != null ? newState.getBase() : -1;
                                apoNewSI = newSI != null ? newSI.getName() : null;
                                apoPlayerId = null; apoDeclineState = null;
                            }
                            break;
                        }

                        // Apothecary choice (keep old vs new)
                        case APOTHECARY_CHOICE: {
                            ReportApothecaryChoice acr = (ReportApothecaryChoice) report;
                            if (acr.getPlayerId() != null && apoOldStateBase != -1 && apoNewStateBase != -1) {
                                rec = buildApothecaryChoiceRecord(game, acr, apoOldStateBase, apoOldSI,
                                    apoNewStateBase, apoNewSI);
                            }
                            apoOldStateBase = -1; apoOldSI = null;
                            apoNewStateBase = -1; apoNewSI = null;
                            apoChoicePlayerId = null;
                            break;
                        }

                        // Pushback — set up followup choice tracking
                        case PUSHBACK: {
                            ReportPushback pr = (ReportPushback) report;
                            ActingPlayer ap = game.getActingPlayer();
                            String attackerId = ap != null ? ap.getPlayerId() : null;
                            if (attackerId != null && pr.getDefenderId() != null) {
                                Player<?> att = game.getPlayerById(attackerId);
                                Player<?> def = game.getPlayerById(pr.getDefenderId());
                                if (att != null && def != null) {
                                    FieldCoordinate ac = game.getFieldModel().getPlayerCoordinate(att);
                                    FieldCoordinate dc = game.getFieldModel().getPlayerCoordinate(def);
                                    if (ac != null && dc != null) {
                                        fuAttackerId = attackerId;
                                        fuAttackerX  = ac.getX(); fuAttackerY = ac.getY();
                                        fuTargetX    = dc.getX(); fuTargetY   = dc.getY();
                                        fuState      = GameStateSerializer.serialize(game);
                                        fuCheckSyncs = 3;
                                    }
                                }
                            }
                            break;
                        }

                        // Pass roll — capture intended target from game.getPassCoordinate()
                        case PASS_ROLL: {
                            pendingPassCoord   = game.getPassCoordinate();
                            pendingPassState   = GameStateSerializer.serialize(game);
                            pendingPassDeviated = false;
                            break;
                        }

                        // Pass deviate — compute target via scatter inverse
                        case PASS_DEVIATE: {
                            ReportPassDeviate pd = (ReportPassDeviate) report;
                            JsonObject stateForPass = pendingPassState != null
                                ? pendingPassState : GameStateSerializer.serialize(game);
                            if (!pd.isTtm()) {
                                rec = buildPassTargetRecord(pd, pendingPassCoord, stateForPass);
                            } else {
                                rec = buildTtmTargetRecord(pd, stateForPass);
                            }
                            pendingPassDeviated = true;
                            pendingPassCoord = null; pendingPassState = null;
                            break;
                        }

                        // Kickoff scatter — compute kickoff target via scatter inverse
                        case KICKOFF_SCATTER:
                            rec = buildKickoffTargetRecord(game, (ReportKickoffScatter) report);
                            break;

                        // Bloodlust roll fired → vampire CHOSE to roll (action=1)
                        case BLOOD_LUST_ROLL: {
                            // action=1: chose to roll bloodlust (not feed)
                            String pid = ((ReportSkillRoll) report).getPlayerId();
                            rec = buildSimpleDialogRecord(game, "BLOODLUST_ACTION", 1,
                                pidParam(pid));
                            break;
                        }

                        // Chainsaw roll fired → chainsaw was used (action=0)
                        case CHAINSAW_ROLL: {
                            ReportChainsawRoll cr = (ReportChainsawRoll) report;
                            rec = buildSimpleDialogRecord(game,
                                pendingChainsawState != null ? null : "USE_CHAINSAW", 0,
                                pidParam(cr.getPlayerId()));
                            if (pendingChainsawState != null) {
                                // Use the state captured at activation
                                rec = buildDialogRecordWithState("USE_CHAINSAW", 0,
                                    pidParam(cr.getPlayerId()), pendingChainsawState);
                                // Also emit chainsaw_target
                                JsonObject targetRec = buildChainsawTargetRecord(game, cr);
                                if (targetRec != null) {
                                    writer.write(targetRec.toString()); writer.newLine(); recordCount++;
                                }
                            }
                            pendingChainsaw = false; pendingChainsawState = null;
                            break;
                        }

                        // Bribe used (action=0)
                        case BRIBES_ROLL: {
                            ReportBribesRoll br = (ReportBribesRoll) report;
                            rec = buildSimpleDialogRecord(game, "BRIBES", 0, pidParam(br.getPlayerId()));
                            break;
                        }

                        // Argue the call (action=0)
                        case ARGUE_THE_CALL: {
                            String pid = getArgueTheCallPlayerId(report);
                            rec = buildSimpleDialogRecord(game, "ARGUE_THE_CALL", 0, pidParam(pid));
                            break;
                        }

                        // Bribery & corruption reroll used (action=0)
                        case BRIBERY_AND_CORRUPTION_RE_ROLL: {
                            rec = buildBriberyCorruptionRecord(game, report);
                            break;
                        }

                        // Interception attempted (action=0)
                        case INTERCEPTION_ROLL: {
                            ReportInterceptionRoll ir = (ReportInterceptionRoll) report;
                            rec = buildSimpleDialogRecord(game, "INTERCEPTION", 0, pidParam(ir.getPlayerId()));
                            break;
                        }

                        // Wizard spell cast (action=0, partial — only the used case is detectable)
                        case WIZARD_USE: {
                            ReportWizardUse wu = (ReportWizardUse) report;
                            JsonObject wp = new JsonObject();
                            wp.add("team_id", wu.getTeamId() != null ? wu.getTeamId() : "");
                            if (wu.getWizardSpell() != null) {
                                wp.add("spell_type", wu.getWizardSpell().getName());
                            }
                            rec = buildDialogRecordWithState("WIZARD_SPELL", 0, wp, GameStateSerializer.serialize(game));
                            break;
                        }

                        // Pass Block available — track eligible player for post-change detection
                        case PASS_BLOCK: {
                            ReportPassBlock pb = (ReportPassBlock) report;
                            if (pb.isPassBlockAvailable()) {
                                // Find a player on the team with Pass Block skill
                                Team pbTeam = pb.getTeamId() != null &&
                                    pb.getTeamId().equals(game.getTeamHome().getId())
                                    ? game.getTeamHome() : game.getTeamAway();
                                for (Player<?> p : pbTeam.getPlayers()) {
                                    for (Skill s : p.getSkills()) {
                                        if ("Pass Block".equals(s.getName())) {
                                            FieldCoordinate pc = game.getFieldModel().getPlayerCoordinate(p);
                                            if (pc != null) {
                                                pbPlayerId = p.getId();
                                                pbOldX = pc.getX();
                                                pbOldY = pc.getY();
                                                pbState = GameStateSerializer.serialize(game);
                                            }
                                            break;
                                        }
                                    }
                                    if (pbPlayerId != null) break;
                                }
                            }
                            break;
                        }

                        // Player activation
                        case PLAYER_ACTION: {
                            ReportPlayerAction pa = (ReportPlayerAction) report;

                            // Flush pending move_target
                            if (pendingMovePlayerId != null) {
                                JsonObject moveRec = flushMoveTarget(
                                    game, pendingMovePlayerId, pendingMoveActionType,
                                    pendingMoveState, pendingMoveCands, pendingMoveScores,
                                    pendingMoveHasEnd, pendingMoveBallCarrier,
                                    pendingMoveBallRetriever, pendingMoveReceiver);
                                if (moveRec != null) {
                                    writer.write(moveRec.toString()); writer.newLine(); recordCount++;
                                }
                                pendingMovePlayerId = null;
                            }

                            // Clear chainsaw pending if new player activates
                            // (chainsaw not used; but we need at least one block to detect decline)
                            if (pendingChainsaw) {
                                // Chainsaw player activated but no chainsaw roll yet
                                // The BLOCK_CHOICE should fire next if declined
                                // We keep pendingChainsaw=true until CHAINSAW_ROLL or BLOCK_CHOICE
                            }

                            // Set chainsaw pending if this activation is CHAINSAW
                            if (pa.getPlayerAction() == PlayerAction.CHAINSAW) {
                                pendingChainsaw      = true;
                                pendingChainsawState = GameStateSerializer.serialize(game);
                            } else {
                                pendingChainsaw      = false;
                                pendingChainsawState = null;
                            }

                            // Emit player_select
                            rec = buildPlayerSelectRecord(game, pa);

                            // Setup move tracking
                            if (isMovementAction(pa.getPlayerAction())) {
                                nextMovePlayerId = pa.getActingPlayerId();
                                nextMoveAction   = pa.getPlayerAction();
                            } else {
                                nextMovePlayerId = null;
                                nextMoveAction   = null;
                            }
                            break;
                        }

                        // Turn end — flush any pending move_target
                        case TURN_END: {
                            if (pendingMovePlayerId != null) {
                                JsonObject moveRec = flushMoveTarget(
                                    game, pendingMovePlayerId, pendingMoveActionType,
                                    pendingMoveState, pendingMoveCands, pendingMoveScores,
                                    pendingMoveHasEnd, pendingMoveBallCarrier,
                                    pendingMoveBallRetriever, pendingMoveReceiver);
                                if (moveRec != null) {
                                    writer.write(moveRec.toString()); writer.newLine(); recordCount++;
                                }
                                pendingMovePlayerId = null;
                            }
                            break;
                        }

                        default:
                            break;
                    }
                } catch (Exception e) {
                    // Previously swallowed silently; count per report kind, show the first of each.
                    recordError(String.valueOf(report.getId()), e);
                }

                if (rec != null) {
                    try { writer.write(rec.toString()); writer.newLine(); recordCount++; }
                    catch (Exception e) { recordError("WRITE", e); }
                }

                // ── Post-switch: detect RE_ROLL opportunity from failed skill rolls ──
                // Check after the switch so that if this report IS a RE_ROLL, it was
                // already consumed above (rrState cleared), and we don't re-set pending.
                if (rrState == null && report instanceof ReportSkillRoll
                        && report.getId() != ReportId.BLOOD_LUST_ROLL
                        && report.getId() != ReportId.INTERCEPTION_ROLL
                        && report.getId() != ReportId.CHAINSAW_ROLL) {
                    try {
                        ReportSkillRoll sr = (ReportSkillRoll) report;
                        if (!sr.isSuccessful() && !sr.isReRolled()) {
                            // Check if acting team has rerolls or player has Pro
                            boolean hasReroll = false;
                            TurnData td = game.getTurnData();
                            if (td != null && td.getReRolls() > 0) hasReroll = true;
                            if (!hasReroll) {
                                ActingPlayer ap = game.getActingPlayer();
                                if (ap != null) {
                                    Player<?> actP = game.getPlayerById(ap.getPlayerId());
                                    if (actP != null) {
                                        for (Skill s : actP.getSkills()) {
                                            if ("Pro".equals(s.getName())) { hasReroll = true; break; }
                                        }
                                    }
                                }
                            }
                            if (hasReroll) {
                                rrPlayerId   = sr.getPlayerId();
                                rrActionName = reportIdToReRollAction(report.getId());
                                rrMinRoll    = sr.getMinimumRoll();
                                rrIsFumble   = report.getId() == ReportId.PASS_ROLL
                                               && !sr.isSuccessful();
                                rrState      = GameStateSerializer.serialize(game);
                            }
                        }
                    } catch (Exception e) { recordError("RE_ROLL_OFFER", e); }
                }

                // ── Post-switch: detect USE_CHAINSAW decline (block happens without chainsaw) ──
                if (pendingChainsaw && report.getId() == ReportId.BLOCK_CHOICE) {
                    try {
                        // Block occurred but no CHAINSAW_ROLL → declined (action=1)
                        JsonObject rec2 = buildDialogRecordWithState("USE_CHAINSAW", 1,
                            new JsonObject(), pendingChainsawState);
                        if (rec2 != null) { writer.write(rec2.toString()); writer.newLine(); recordCount++; }
                    } catch (Exception e) { recordError("USE_CHAINSAW_DECLINE", e); }
                    pendingChainsaw = false; pendingChainsawState = null;
                }

                // ── Post-switch: emit pass_target for accurate pass (no deviate) ──
                if (report.getId() == ReportId.PASS_ROLL && !pendingPassDeviated
                        && pendingPassState != null) {
                    // Will be emitted in post-change below when we know the target.
                    // Keep pendingPassState alive.
                }
            }

            // ── APPLY MODEL CHANGES ────────────────────────────────────────────
            try {
                // ClientCommandHandlerModelSync in a REPLAY-mode client ignores player markers.
                syncCmd.getModelChanges().applyTo(game, IGNORE_PLAYER_MARKER);
                // ClientReplayer.replayTo: a sync that opens the coin choice resets both inducement sets.
                if (java.util.Arrays.stream(syncCmd.getModelChanges().getChanges())
                    .anyMatch(change -> change.getChangeId() == com.fumbbl.ffb.model.change.ModelChangeId.GAME_SET_DIALOG_PARAMETER
                        && change.getValue() instanceof com.fumbbl.ffb.dialog.DialogCoinChoiceParameter)) {
                    resetInducements(game.getTurnDataAway().getInducementSet());
                    resetInducements(game.getTurnDataHome().getInducementSet());
                }
            } catch (Exception e) {
                if (CUR.applyErrors++ == 0) CUR.firstApplyError = "sync " + i + ": " + e;
            }
            CUR.appliedSyncs++;
            // §O state line: the full Game JSON after this sync, keys sorted, hashed.
            String canonical = canonicalGameJson(game);
            CUR.states.append(i).append(' ')
                .append(sha256Hex(canonical.getBytes(StandardCharsets.UTF_8))).append('\n');
            // Debug: FFB_REPLAY_STATE_DUMP=<dir> writes the canonical JSON of the first
            // FFB_REPLAY_STATE_DUMP_MAX (default 3) applied syncs as <dir>/<replay>.<index>.json.
            if (STATE_DUMP_DIR != null && CUR.appliedSyncs <= STATE_DUMP_MAX) {
                writeText(new File(STATE_DUMP_DIR, file.getName().replaceFirst("\\.ffbr$", "") + "." + i + ".json"), canonical);
            }

            // ── POST-CHANGE PASS ───────────────────────────────────────────────

            // FOLLOWUP_CHOICE: check attacker position after pushback
            if (fuAttackerId != null && fuCheckSyncs > 0) {
                fuCheckSyncs--;
                try {
                    Player<?> att = game.getPlayerById(fuAttackerId);
                    if (att != null) {
                        FieldCoordinate ac = game.getFieldModel().getPlayerCoordinate(att);
                        if (ac != null) {
                            int action = -1;
                            if (ac.getX() == fuTargetX && ac.getY() == fuTargetY) {
                                action = 0; // followed up
                            } else if (ac.getX() == fuAttackerX && ac.getY() == fuAttackerY) {
                                action = 1; // stayed
                            }
                            if (action >= 0) {
                                JsonObject rec = buildFollowupRecord(fuState, action);
                                if (rec != null) {
                                    writer.write(rec.toString()); writer.newLine(); recordCount++;
                                }
                                fuAttackerId = null; fuState = null; fuCheckSyncs = 0;
                            }
                        }
                    }
                } catch (Exception e) { recordError("FOLLOWUP_CHOICE", e); }
                if (fuCheckSyncs <= 0 && fuAttackerId != null) {
                    fuAttackerId = null; fuState = null; // timeout
                }
            }

            // PASS target (accurate): after PASS_ROLL with no deviate, use passCoordinate
            // which should be set in the game model
            if (pendingPassState != null && !pendingPassDeviated) {
                try {
                    FieldCoordinate passTarget = game.getPassCoordinate();
                    if (passTarget == null) {
                        // Fallback: use pre-change pendingPassCoord if it was captured
                        passTarget = pendingPassCoord;
                    }
                    if (passTarget != null) {
                        JsonObject rec = buildCoordTargetRecord("pass_target", passTarget, pendingPassState, false);
                        if (rec != null) { writer.write(rec.toString()); writer.newLine(); recordCount++; }
                    }
                } catch (Exception e) { recordError("PASS_TARGET", e); }
                pendingPassState = null; pendingPassCoord = null;
            }

            // PASS_BLOCK: check if player moved after PassBlock was offered
            if (pbPlayerId != null) {
                try {
                    Player<?> pbP = game.getPlayerById(pbPlayerId);
                    if (pbP != null) {
                        FieldCoordinate nc = game.getFieldModel().getPlayerCoordinate(pbP);
                        if (nc != null) {
                            int action = (nc.getX() != pbOldX || nc.getY() != pbOldY) ? 0 : 1;
                            JsonObject rec = buildDialogRecordWithState("PASS_BLOCK", action, pidParam(pbPlayerId), pbState);
                            if (rec != null) { writer.write(rec.toString()); writer.newLine(); recordCount++; }
                        }
                    }
                } catch (Exception e) { recordError("PASS_BLOCK", e); }
                pbPlayerId = null; pbState = null;
            }

            // TOUCHBACK: when TurnMode is TOUCHBACK post-change, capture state
            // On the next sync where ball has a carrier, emit the touchback record
            if (game.getTurnMode() == TurnMode.TOUCHBACK && !touchbackPending) {
                try {
                    touchbackState   = GameStateSerializer.serialize(game);
                    touchbackPending = true;
                } catch (Exception e) { recordError("TOUCHBACK_STATE", e); }
            } else if (touchbackPending && game.getTurnMode() != TurnMode.TOUCHBACK) {
                // TurnMode left TOUCHBACK — ball carrier is now the chosen receiver
                try {
                    FieldCoordinate bc = game.getFieldModel().getBallCoordinate();
                    if (bc != null) {
                        Player<?> carrier = game.getFieldModel().getPlayer(bc);
                        if (carrier != null) {
                            JsonObject rec = buildDialogRecordWithState("TOUCHBACK", 0,
                                pidParam(carrier.getId()), touchbackState);
                            if (rec != null) { writer.write(rec.toString()); writer.newLine(); recordCount++; }
                        }
                    }
                } catch (Exception e) { recordError("TOUCHBACK", e); }
                touchbackPending = false; touchbackState = null;
            }

            // Move target setup (post-change)
            if (nextMovePlayerId != null) {
                try {
                    ActingPlayer ap = game.getActingPlayer();
                    if (ap != null && nextMovePlayerId.equals(ap.getPlayerId())) {
                        Player<?> p = game.getPlayerById(nextMovePlayerId);
                        if (p != null) {
                            boolean isHome = game.getTeamHome().hasPlayer(p);
                            Team myTeam  = isHome ? game.getTeamHome() : game.getTeamAway();
                            Team opTeam  = isHome ? game.getTeamAway() : game.getTeamHome();

                            MoveDecisionEngine.MoveResult mr = MoveDecisionEngine.selectMoveTarget(
                                game, ap, myTeam, opTeam, isHome, RNG, /*argmax=*/true);

                            if (mr != null && !mr.candidates.isEmpty()) {
                                pendingMovePlayerId      = nextMovePlayerId;
                                pendingMoveActionType    = nextMoveAction.name();
                                pendingMoveState         = GameStateSerializer.serialize(game);
                                // Canonical candidate order (x, then y): findAllPaths returns a HashMap
                                // filled from a ThreadLocal HashMap whose capacity depends on every earlier
                                // call, so its iteration order is history-dependent. The scores are permuted
                                // in parallel; the end option (if any) stays LAST.
                                List<FieldCoordinate> sortedCands = new ArrayList<>(mr.candidates);
                                sortedCands.sort((a, b) -> a.getX() != b.getX()
                                    ? Integer.compare(a.getX(), b.getX()) : Integer.compare(a.getY(), b.getY()));
                                double[] sortedScores = mr.rawScores.clone();
                                for (int si = 0; si < sortedCands.size(); si++) {
                                    sortedScores[si] = mr.rawScores[mr.candidates.indexOf(sortedCands.get(si))];
                                }
                                pendingMoveCands         = sortedCands;
                                pendingMoveScores        = sortedScores;
                                pendingMoveHasEnd        = mr.hasEndOption;
                                pendingMoveBallCarrier   = mr.isBallCarrier;
                                pendingMoveBallRetriever = mr.isBallRetriever;
                                pendingMoveReceiver      = mr.isReceiver;
                            }
                        }
                    }
                } catch (Exception e) { recordError("MOVE_TARGET_SETUP", e); }
                nextMovePlayerId = null;
                nextMoveAction   = null;
            }
        }

        // Flush remaining pending move
        if (pendingMovePlayerId != null) {
            try {
                JsonObject moveRec = flushMoveTarget(
                    game, pendingMovePlayerId, pendingMoveActionType,
                    pendingMoveState, pendingMoveCands, pendingMoveScores,
                    pendingMoveHasEnd, pendingMoveBallCarrier,
                    pendingMoveBallRetriever, pendingMoveReceiver);
                if (moveRec != null) {
                    writer.write(moveRec.toString()); writer.newLine(); recordCount++;
                }
            } catch (Exception e) { recordError("MOVE_TARGET_FLUSH", e); }
        }

        // End-of-replay check: the start-of-game rebuild plus every applied model change must land
        // on the replay's own end state (score, half, turn). A mismatch means lost/misapplied syncs.
        int[] got = {game.getGameResult().getTeamResultHome().getScore(), game.getGameResult().getTeamResultAway().getScore(),
            game.getHalf(), game.getTurnDataHome().getTurnNr(), game.getTurnDataAway().getTurnNr()};
        int[] want = {endGame.getGameResult().getTeamResultHome().getScore(), endGame.getGameResult().getTeamResultAway().getScore(),
            endGame.getHalf(), endGame.getTurnDataHome().getTurnNr(), endGame.getTurnDataAway().getTurnNr()};
        LAST_END_SCORE[0] = want[0];
        LAST_END_SCORE[1] = want[1];
        boolean endOk = java.util.Arrays.equals(got, want);
        String endText = String.format("replayed score %d-%d half %d turns %d/%d, replay end %d-%d half %d turns %d/%d",
            got[0], got[1], got[2], got[3], got[4], want[0], want[1], want[2], want[3], want[4]);
        CUR.endCheck = endOk ? "OK" : "MISMATCH: " + endText;
        System.out.printf("  %s end check %s: %s%n", file.getName(), endOk ? "OK" : "MISMATCH", endText);

        return recordCount;
    }

    // ── move_target flush ─────────────────────────────────────────────────────

    private static JsonObject flushMoveTarget(
            Game game, String playerId, String actionType,
            JsonObject stateSnapshot, List<FieldCoordinate> candidates, double[] rawScores,
            boolean hasEndOption, boolean isBallCarrier, boolean isBallRetriever, boolean isReceiver) {

        if (playerId == null || candidates == null || stateSnapshot == null) return null;
        Player<?> p = game.getPlayerById(playerId);
        if (p == null) return null;

        FieldCoordinate finalCoord = game.getFieldModel().getPlayerCoordinate(p);
        int chosenIdx = -1;
        if (finalCoord != null) {
            for (int i = 0; i < candidates.size(); i++) {
                if (candidates.get(i).equals(finalCoord)) { chosenIdx = i; break; }
            }
        }
        if (chosenIdx < 0) return null;

        JsonObject rec = new JsonObject();
        rec.add("type",         "move_target");
        rec.add("agent_mode",   AGENT_MODE);
        rec.add("player_id",    playerId);
        rec.add("action_type",  actionType != null ? actionType : JsonValue.NULL.toString());
        rec.add("has_end_option", hasEndOption);
        rec.add("action",       chosenIdx);
        rec.add("scores",       doubleArray(rawScores));

        JsonArray coords = new JsonArray();
        for (FieldCoordinate fc : candidates) {
            JsonArray xy = new JsonArray(); xy.add(fc.getX()); xy.add(fc.getY());
            coords.add(xy);
        }
        rec.add("candidates", coords);
        rec.add("state", stateSnapshot);
        return rec;
    }

    private static boolean isMovementAction(PlayerAction action) {
        if (action == null) return false;
        String n = action.name();
        // All *_MOVE actions
        if (n.endsWith("_MOVE")) return true;
        switch (action) {
            case MOVE: return true;
            default:   return false;
        }
    }

    // ── player_select ─────────────────────────────────────────────────────────

    private static JsonObject buildPlayerSelectRecord(Game game, ReportPlayerAction report) {
        String playerId  = report.getActingPlayerId();
        PlayerAction action = report.getPlayerAction();
        if (playerId == null || action == null) return null;

        Player<?> actingPlayer = game.getPlayerById(playerId);
        if (actingPlayer == null) return null;

        boolean isHome    = game.getTeamHome().hasPlayer(actingPlayer);
        Team myTeam       = isHome ? game.getTeamHome() : game.getTeamAway();
        Team opponentTeam = isHome ? game.getTeamAway() : game.getTeamHome();

        MoveDecisionEngine.PlayerSelection sel = null;
        try {
            sel = MoveDecisionEngine.selectPlayer(game, myTeam, opponentTeam,
                isHome, /*allowBlock=*/true, RNG, /*argmax=*/true);
        } catch (Exception e) { recordError("PLAYER_SELECT_MDE", e); }

        // Try to find the chosen action in MDE candidates
        if (sel != null) {
            List<Player<?>> cands = sel.candidatePlayers;
            List<PlayerAction> acts = sel.candidateActions;
            int chosenIdx = -1;
            for (int i = 0; i < cands.size(); i++) {
                Player<?> cp = cands.get(i);
                if (cp != null && cp.getId().equals(playerId) && acts.get(i) == action) {
                    chosenIdx = i; break;
                }
            }
            if (chosenIdx >= 0) {
                JsonObject rec = new JsonObject();
                rec.add("type",            "player_select");
                rec.add("agent_mode",      AGENT_MODE);
                rec.add("action",          chosenIdx);
                rec.add("scores",          doubleArray(sel.rawScores));
                rec.add("in_mde_candidates", true);
                JsonArray candidates = new JsonArray();
                for (int i = 0; i < cands.size(); i++) {
                    Player<?> cp = cands.get(i);
                    if (cp == null) continue;
                    JsonObject c = new JsonObject();
                    c.add("player_id", cp.getId());
                    PlayerAction pa = acts.get(i);
                    c.add("action", pa != null ? pa.name() : "END_TURN");
                    candidates.add(c);
                }
                rec.add("candidates",      candidates);
                rec.add("end_turn_option", true);
                rec.add("state", GameStateSerializer.serialize(game));
                return rec;
            }
        }

        // Fallback: action not in MDE candidates (PASS, HAND_OVER, TTM, STAB, etc.)
        JsonObject rec = new JsonObject();
        rec.add("type",            "player_select");
        rec.add("agent_mode",      AGENT_MODE);
        rec.add("action",          0);
        rec.add("scores",          new JsonArray());
        rec.add("in_mde_candidates", false);
        JsonArray candidates = new JsonArray();
        JsonObject c = new JsonObject();
        c.add("player_id", playerId);
        c.add("action",    action.name());
        candidates.add(c);
        rec.add("candidates",      candidates);
        rec.add("end_turn_option", false);
        rec.add("state", GameStateSerializer.serialize(game));
        return rec;
    }

    // ── Dialog record builders ────────────────────────────────────────────────

    private static JsonObject buildBlockRollPropertiesRecord(Game game, ReportBlockChoice report) {
        int[] roll  = report.getBlockRoll();
        int chosen  = report.getDiceIndex();
        if (roll == null || roll.length == 0) return null;
        if (chosen < 0 || chosen >= roll.length) return null;

        String choosingTeamId = "";
        try {
            if (report.getNrOfDice() < 0) {
                Player<?> defender = game.getPlayerById(report.getDefenderId());
                if (defender != null) {
                    boolean defHome = game.getTeamHome().hasPlayer(defender);
                    choosingTeamId = (defHome ? game.getTeamHome() : game.getTeamAway()).getId();
                }
            } else {
                ActingPlayer ap = game.getActingPlayer();
                if (ap != null && ap.getPlayerId() != null) {
                    Player<?> attacker = game.getPlayerById(ap.getPlayerId());
                    if (attacker != null) {
                        boolean attHome = game.getTeamHome().hasPlayer(attacker);
                        choosingTeamId = (attHome ? game.getTeamHome() : game.getTeamAway()).getId();
                    }
                }
            }
        } catch (Exception e) { recordError("BLOCK_CHOICE_TEAM", e); }

        JsonObject rec = new JsonObject();
        rec.add("type",       "dialog");
        rec.add("dialog_id",  "BLOCK_ROLL_PROPERTIES");
        rec.add("agent_mode", AGENT_MODE);
        rec.add("action",     chosen);
        rec.add("scores",     new JsonArray());
        JsonObject param = new JsonObject();
        param.add("num_dice",         report.getNrOfDice());
        param.add("choosing_team_id", choosingTeamId);
        if (report.getDefenderId() != null) param.add("target_id", report.getDefenderId());
        rec.add("dialog_param", param);
        rec.add("state", GameStateSerializer.serialize(game));
        return rec;
    }

    private static JsonObject buildSkillUseRecord(Game game, ReportSkillUse report) {
        if (report.getSkill() == null) return null;
        JsonObject rec = new JsonObject();
        rec.add("type",       "dialog");
        rec.add("dialog_id",  "SKILL_USE");
        rec.add("agent_mode", AGENT_MODE);
        rec.add("action",     report.isUsed() ? 0 : 1);
        rec.add("scores",     new JsonArray());
        JsonObject param = new JsonObject();
        if (report.getPlayerId() != null) param.add("player_id", report.getPlayerId());
        param.add("skill",    report.getSkill().getName());
        param.add("min_roll", 0);
        rec.add("dialog_param", param);
        rec.add("state", GameStateSerializer.serialize(game));
        return rec;
    }

    private static JsonObject buildReceiveChoiceRecord(Game game, ReportReceiveChoice report) {
        JsonObject rec = new JsonObject();
        rec.add("type",       "dialog");
        rec.add("dialog_id",  "RECEIVE_CHOICE");
        rec.add("agent_mode", AGENT_MODE);
        rec.add("action",     report.isReceiveChoice() ? 0 : 1);
        rec.add("scores",     new JsonArray());
        rec.add("dialog_param", new JsonObject());
        rec.add("state", GameStateSerializer.serialize(game));
        return rec;
    }

    private static JsonObject buildCoinChoiceRecord(Game game, ReportCoinThrow report) {
        JsonObject rec = new JsonObject();
        rec.add("type",       "dialog");
        rec.add("dialog_id",  "COIN_CHOICE");
        rec.add("agent_mode", AGENT_MODE);
        rec.add("action",     report.isCoinChoiceHeads() ? 0 : 1);
        rec.add("scores",     new JsonArray());
        rec.add("dialog_param", new JsonObject());
        rec.add("state", GameStateSerializer.serialize(game));
        return rec;
    }

    private static JsonObject buildReRollRecord(String playerId, String actionName,
            int minRoll, boolean isFumble, JsonObject state, int action) {
        if (state == null) return null;
        JsonObject rec = new JsonObject();
        rec.add("type",       "dialog");
        rec.add("dialog_id",  "RE_ROLL");
        rec.add("agent_mode", AGENT_MODE);
        rec.add("action",     action);
        rec.add("scores",     new JsonArray());
        JsonObject param = new JsonObject();
        if (playerId != null) param.add("player_id", playerId);
        param.add("rerolled_action", actionName != null ? actionName : "UNKNOWN");
        param.add("min_roll",        minRoll);
        param.add("is_team_reroll",  true);
        param.add("is_pro_reroll",   false);
        param.add("is_fumble",       isFumble);
        rec.add("dialog_param", param);
        rec.add("state", state);
        return rec;
    }

    private static JsonObject buildFollowupRecord(JsonObject state, int action) {
        if (state == null) return null;
        JsonObject rec = new JsonObject();
        rec.add("type",       "dialog");
        rec.add("dialog_id",  "FOLLOWUP_CHOICE");
        rec.add("agent_mode", AGENT_MODE);
        rec.add("action",     action);
        rec.add("scores",     new JsonArray());
        rec.add("dialog_param", new JsonObject());
        rec.add("state", state);
        return rec;
    }

    private static JsonObject buildUseApothecaryRecord(String playerId, int injStateBase,
            String seriousInjury, JsonObject state, int action) {
        if (state == null || playerId == null) return null;
        JsonObject rec = new JsonObject();
        rec.add("type",       "dialog");
        rec.add("dialog_id",  "USE_APOTHECARY");
        rec.add("agent_mode", AGENT_MODE);
        rec.add("action",     action);
        rec.add("scores",     new JsonArray());
        JsonObject param = new JsonObject();
        param.add("player_id",    playerId);
        param.add("injury_state", playerStateBaseToString(injStateBase));
        param.add("serious_injury", seriousInjury != null ? seriousInjury : JsonValue.NULL.toString());
        rec.add("dialog_param", param);
        rec.add("state", state);
        return rec;
    }

    private static JsonObject buildApothecaryChoiceRecord(Game game, ReportApothecaryChoice report,
            int oldBase, String oldSI, int newBase, String newSI) {
        if (report.getPlayerId() == null || report.getPlayerState() == null) return null;
        int chosenBase = report.getPlayerState().getBase();
        String chosenSI = report.getSeriousInjury() != null ? report.getSeriousInjury().getName() : null;
        // action=0: accepted new roll result; action=1: kept old result
        int action;
        if (chosenBase == newBase) {
            action = 0;
        } else if (chosenBase == oldBase) {
            action = 1;
        } else {
            return null; // can't determine
        }
        JsonObject rec = new JsonObject();
        rec.add("type",       "dialog");
        rec.add("dialog_id",  "APOTHECARY_CHOICE");
        rec.add("agent_mode", AGENT_MODE);
        rec.add("action",     action);
        rec.add("scores",     new JsonArray());
        JsonObject param = new JsonObject();
        param.add("player_id",          report.getPlayerId());
        param.add("old_player_state",   playerStateBaseToString(oldBase));
        param.add("old_serious_injury", oldSI != null ? oldSI : JsonValue.NULL.toString());
        param.add("new_player_state",   playerStateBaseToString(newBase));
        param.add("new_serious_injury", newSI != null ? newSI : JsonValue.NULL.toString());
        rec.add("dialog_param", param);
        rec.add("state", GameStateSerializer.serialize(game));
        return rec;
    }

    private static JsonObject buildPilingOnRecord(Game game, ReportPilingOn report) {
        if (report.getPlayerId() == null) return null;
        JsonObject rec = new JsonObject();
        rec.add("type",       "dialog");
        rec.add("dialog_id",  "PILING_ON");
        rec.add("agent_mode", AGENT_MODE);
        rec.add("action",     report.isUsed() ? 0 : 1);
        rec.add("scores",     new JsonArray());
        rec.add("dialog_param", pidParam(report.getPlayerId()));
        rec.add("state", GameStateSerializer.serialize(game));
        return rec;
    }

    // ── Target record builders ────────────────────────────────────────────────

    private static JsonObject buildFoulTargetRecord(Game game, ReportFoul report) {
        String defenderId = report.getDefenderId();
        if (defenderId == null) return null;

        ActingPlayer ap = game.getActingPlayer();
        if (ap == null) return null;
        Player<?> fouler = game.getPlayerById(ap.getPlayerId());
        if (fouler == null) return null;
        FieldCoordinate fc = game.getFieldModel().getPlayerCoordinate(fouler);
        if (fc == null) return null;

        boolean isHome = game.getTeamHome().hasPlayer(fouler);
        Team opTeam = isHome ? game.getTeamAway() : game.getTeamHome();

        // Collect adjacent prone/stunned targets
        List<String> targets = new ArrayList<>();
        for (Player<?> op : opTeam.getPlayers()) {
            FieldCoordinate oc = game.getFieldModel().getPlayerCoordinate(op);
            if (oc == null) continue;
            PlayerState ps = game.getFieldModel().getPlayerState(op);
            if (ps == null) continue;
            int base = ps.getBase();
            if (base != PlayerState.PRONE && base != PlayerState.STUNNED) continue;
            if (Math.abs(oc.getX() - fc.getX()) <= 1 && Math.abs(oc.getY() - fc.getY()) <= 1)
                targets.add(op.getId());
        }

        int chosenIdx = targets.indexOf(defenderId);
        if (chosenIdx < 0) { targets.clear(); targets.add(defenderId); chosenIdx = 0; }

        JsonObject rec = new JsonObject();
        rec.add("type",       "foul_target");
        rec.add("agent_mode", AGENT_MODE);
        rec.add("action",     chosenIdx);
        rec.add("target_id",  defenderId);
        JsonArray cands = new JsonArray(); for (String t : targets) cands.add(t);
        rec.add("candidates", cands);
        rec.add("state", GameStateSerializer.serialize(game));
        return rec;
    }

    private static JsonObject buildHandoffTargetRecord(Game game, ReportHandOver report) {
        String catcherId = report.getCatcherId();
        if (catcherId == null) return null;

        ActingPlayer ap = game.getActingPlayer();
        if (ap == null) return null;
        Player<?> passer = game.getPlayerById(ap.getPlayerId());
        if (passer == null) return null;
        FieldCoordinate fc = game.getFieldModel().getPlayerCoordinate(passer);
        if (fc == null) return null;

        boolean isHome = game.getTeamHome().hasPlayer(passer);
        Team myTeam = isHome ? game.getTeamHome() : game.getTeamAway();

        // Collect adjacent standing teammates
        List<String> targets = new ArrayList<>();
        for (Player<?> mate : myTeam.getPlayers()) {
            if (mate.getId().equals(ap.getPlayerId())) continue;
            FieldCoordinate mc = game.getFieldModel().getPlayerCoordinate(mate);
            if (mc == null) continue;
            PlayerState ps = game.getFieldModel().getPlayerState(mate);
            if (ps == null || ps.getBase() != PlayerState.STANDING) continue;
            if (Math.abs(mc.getX() - fc.getX()) <= 1 && Math.abs(mc.getY() - fc.getY()) <= 1)
                targets.add(mate.getId());
        }

        int chosenIdx = targets.indexOf(catcherId);
        if (chosenIdx < 0) { targets.clear(); targets.add(catcherId); chosenIdx = 0; }

        JsonObject rec = new JsonObject();
        rec.add("type",       "handoff_target");
        rec.add("agent_mode", AGENT_MODE);
        rec.add("action",     chosenIdx);
        rec.add("target_id",  catcherId);
        JsonArray cands = new JsonArray(); for (String t : targets) cands.add(t);
        rec.add("candidates", cands);
        rec.add("state", GameStateSerializer.serialize(game));
        return rec;
    }

    private static JsonObject buildGazeTargetRecord(Game game, ReportSelectGazeTarget report) {
        String defenderId = report.getDefender();
        if (defenderId == null) return null;

        String attackerId = report.getAttacker();
        Player<?> att = attackerId != null ? game.getPlayerById(attackerId) : null;
        FieldCoordinate fc = att != null ? game.getFieldModel().getPlayerCoordinate(att) : null;

        boolean isHome = att != null && game.getTeamHome().hasPlayer(att);
        Team opTeam = isHome ? game.getTeamAway() : game.getTeamHome();

        // Collect adjacent opponents
        List<String> targets = new ArrayList<>();
        if (fc != null) {
            for (Player<?> op : opTeam.getPlayers()) {
                FieldCoordinate oc = game.getFieldModel().getPlayerCoordinate(op);
                if (oc == null) continue;
                if (Math.abs(oc.getX() - fc.getX()) <= 1 && Math.abs(oc.getY() - fc.getY()) <= 1)
                    targets.add(op.getId());
            }
        }

        int chosenIdx = targets.indexOf(defenderId);
        if (chosenIdx < 0) { targets.clear(); targets.add(defenderId); chosenIdx = 0; }

        JsonObject rec = new JsonObject();
        rec.add("type",       "gaze_target");
        rec.add("agent_mode", AGENT_MODE);
        rec.add("action",     chosenIdx);
        rec.add("target_id",  defenderId);
        JsonArray cands = new JsonArray(); for (String t : targets) cands.add(t);
        rec.add("candidates", cands);
        rec.add("state", GameStateSerializer.serialize(game));
        return rec;
    }

    private static JsonObject buildPassTargetRecord(ReportPassDeviate report,
            FieldCoordinate capturedCoord, JsonObject state) {
        if (state == null) return null;
        FieldCoordinate target = capturedCoord;
        if (target == null && report != null && report.getBallCoordinateEnd() != null) {
            target = scatterInverse(report.getBallCoordinateEnd(),
                report.getScatterDirection(), report.getRollScatterDistance());
        }
        if (target == null) return null;
        return buildCoordTargetRecord("pass_target", target, state, false);
    }

    private static JsonObject buildTtmTargetRecord(ReportPassDeviate report, JsonObject state) {
        if (report == null || state == null) return null;
        FieldCoordinate target = report.getBallCoordinateEnd() != null
            ? scatterInverse(report.getBallCoordinateEnd(),
                report.getScatterDirection(), report.getRollScatterDistance())
            : null;
        if (target == null) return null;
        return buildCoordTargetRecord("ttm_target", target, state, false);
    }

    private static JsonObject buildKickoffTargetRecord(Game game, ReportKickoffScatter report) {
        if (report == null || report.getBallCoordinateEnd() == null) return null;
        FieldCoordinate target = scatterInverse(report.getBallCoordinateEnd(),
            report.getScatterDirection(), report.getRollScatterDistance());
        if (target == null) return null;
        return buildCoordTargetRecord("kickoff_target", target, GameStateSerializer.serialize(game), false);
    }

    private static JsonObject buildCoordTargetRecord(String type, FieldCoordinate target,
            JsonObject state, boolean partial) {
        if (target == null || state == null) return null;
        JsonObject rec = new JsonObject();
        rec.add("type",       type);
        rec.add("agent_mode", AGENT_MODE);
        // action encoded as flat board index: x*15 + y (26×15 field)
        rec.add("action",     target.getX() * 15 + target.getY());
        rec.add("target_x",   target.getX());
        rec.add("target_y",   target.getY());
        if (partial) rec.add("partial", true);
        rec.add("state", state);
        return rec;
    }

    private static JsonObject buildChainsawTargetRecord(Game game, ReportChainsawRoll report) {
        if (report.getDefenderId() == null) return null;
        JsonObject rec = new JsonObject();
        rec.add("type",       "chainsaw_target");
        rec.add("agent_mode", AGENT_MODE);
        rec.add("target_id",  report.getDefenderId());
        rec.add("action",     0);
        rec.add("state", GameStateSerializer.serialize(game));
        return rec;
    }

    private static JsonObject buildBriberyCorruptionRecord(Game game, IReport report) {
        JsonObject rec = new JsonObject();
        rec.add("type",       "dialog");
        rec.add("dialog_id",  "BRIBERY_AND_CORRUPTION_RE_ROLL");
        rec.add("agent_mode", AGENT_MODE);
        rec.add("action",     0);
        rec.add("scores",     new JsonArray());
        rec.add("dialog_param", new JsonObject());
        rec.add("state", GameStateSerializer.serialize(game));
        return rec;
    }

    // ── Generic dialog helpers ────────────────────────────────────────────────

    private static JsonObject buildSimpleDialogRecord(Game game, String dialogId,
            int action, JsonObject param) {
        if (dialogId == null) return null;
        return buildDialogRecordWithState(dialogId, action, param,
            GameStateSerializer.serialize(game));
    }

    private static JsonObject buildDialogRecordWithState(String dialogId, int action,
            JsonObject param, JsonObject state) {
        if (dialogId == null || state == null) return null;
        JsonObject rec = new JsonObject();
        rec.add("type",         "dialog");
        rec.add("dialog_id",    dialogId);
        rec.add("agent_mode",   AGENT_MODE);
        rec.add("action",       action);
        rec.add("scores",       new JsonArray());
        rec.add("dialog_param", param != null ? param : new JsonObject());
        rec.add("state",        state);
        return rec;
    }

    // ── Injury / apothecary accessors (handle bb2016 and mixed variants) ──────

    private static String getInjuryDefenderId(IReport report) {
        try {
            if (report instanceof com.fumbbl.ffb.report.mixed.ReportInjury)
                return ((com.fumbbl.ffb.report.mixed.ReportInjury) report).getDefenderId();
            if (report instanceof com.fumbbl.ffb.report.bb2016.ReportInjury)
                return ((com.fumbbl.ffb.report.bb2016.ReportInjury) report).getDefenderId();
        } catch (Exception ignored) {}
        return null;
    }

    private static PlayerState getInjuryPlayerState(IReport report) {
        try {
            if (report instanceof com.fumbbl.ffb.report.mixed.ReportInjury)
                return ((com.fumbbl.ffb.report.mixed.ReportInjury) report).getInjury();
            if (report instanceof com.fumbbl.ffb.report.bb2016.ReportInjury)
                return ((com.fumbbl.ffb.report.bb2016.ReportInjury) report).getInjury();
        } catch (Exception ignored) {}
        return null;
    }

    private static SeriousInjury getInjurySeriousInjury(IReport report) {
        try {
            if (report instanceof com.fumbbl.ffb.report.mixed.ReportInjury)
                return ((com.fumbbl.ffb.report.mixed.ReportInjury) report).getSeriousInjury();
            if (report instanceof com.fumbbl.ffb.report.bb2016.ReportInjury)
                return ((com.fumbbl.ffb.report.bb2016.ReportInjury) report).getSeriousInjury();
        } catch (Exception ignored) {}
        return null;
    }

    private static String getApothecaryRollPlayerId(IReport report) {
        try {
            if (report instanceof com.fumbbl.ffb.report.mixed.ReportApothecaryRoll)
                return ((com.fumbbl.ffb.report.mixed.ReportApothecaryRoll) report).getPlayerId();
            if (report instanceof com.fumbbl.ffb.report.bb2016.ReportApothecaryRoll)
                return ((com.fumbbl.ffb.report.bb2016.ReportApothecaryRoll) report).getPlayerId();
        } catch (Exception ignored) {}
        return null;
    }

    private static PlayerState getApothecaryRollPlayerState(IReport report) {
        try {
            if (report instanceof com.fumbbl.ffb.report.mixed.ReportApothecaryRoll)
                return ((com.fumbbl.ffb.report.mixed.ReportApothecaryRoll) report).getPlayerState();
            if (report instanceof com.fumbbl.ffb.report.bb2016.ReportApothecaryRoll)
                return ((com.fumbbl.ffb.report.bb2016.ReportApothecaryRoll) report).getPlayerState();
        } catch (Exception ignored) {}
        return null;
    }

    private static SeriousInjury getApothecaryRollSeriousInjury(IReport report) {
        try {
            if (report instanceof com.fumbbl.ffb.report.mixed.ReportApothecaryRoll)
                return ((com.fumbbl.ffb.report.mixed.ReportApothecaryRoll) report).getSeriousInjury();
            if (report instanceof com.fumbbl.ffb.report.bb2016.ReportApothecaryRoll)
                return ((com.fumbbl.ffb.report.bb2016.ReportApothecaryRoll) report).getSeriousInjury();
        } catch (Exception ignored) {}
        return null;
    }

    private static String getArgueTheCallPlayerId(IReport report) {
        try {
            if (report instanceof com.fumbbl.ffb.report.mixed.ReportArgueTheCallRoll)
                return ((com.fumbbl.ffb.report.mixed.ReportArgueTheCallRoll) report).getPlayerId();
            if (report instanceof com.fumbbl.ffb.report.bb2016.ReportArgueTheCallRoll)
                return ((com.fumbbl.ffb.report.bb2016.ReportArgueTheCallRoll) report).getPlayerId();
        } catch (Exception ignored) {}
        return null;
    }

    // ── Scatter inverse ───────────────────────────────────────────────────────

    /**
     * Reconstruct the origin of a scatter given the end coordinate, direction, and distance.
     * Direction mapping (from UtilServerPushback): NORTH=y-1, SOUTH=y+1, EAST=x+1, WEST=x-1.
     */
    private static FieldCoordinate scatterInverse(FieldCoordinate end, Direction dir, int distance) {
        if (end == null || dir == null || distance <= 0) return end;
        int dx = 0, dy = 0;
        switch (dir) {
            case NORTH:     dx =  0; dy = -1; break;
            case NORTHEAST: dx =  1; dy = -1; break;
            case EAST:      dx =  1; dy =  0; break;
            case SOUTHEAST: dx =  1; dy =  1; break;
            case SOUTH:     dx =  0; dy =  1; break;
            case SOUTHWEST: dx = -1; dy =  1; break;
            case WEST:      dx = -1; dy =  0; break;
            case NORTHWEST: dx = -1; dy = -1; break;
        }
        return new FieldCoordinate(end.getX() - dx * distance, end.getY() - dy * distance);
    }

    // ── Mapping helpers ───────────────────────────────────────────────────────

    private static String reportIdToReRollAction(ReportId id) {
        if (id == null) return "UNKNOWN";
        switch (id) {
            case DODGE_ROLL:   return "DODGE";
            case GO_FOR_IT_ROLL: return "GO_FOR_IT";
            case PASS_ROLL:    return "PASS";
            case CATCH_ROLL:   return "CATCH";
            default:
                String name = id.name();
                if (name.endsWith("_ROLL")) return name.substring(0, name.length() - 5);
                return name;
        }
    }

    private static String playerStateBaseToString(int base) {
        switch (base) {
            case PlayerState.BADLY_HURT:     return "BH";
            case PlayerState.SERIOUS_INJURY: return "SI";
            case PlayerState.RIP:            return "RIP";
            case PlayerState.KNOCKED_OUT:    return "KO";
            default:                         return "UNKNOWN";
        }
    }

    private static JsonObject pidParam(String playerId) {
        JsonObject p = new JsonObject();
        if (playerId != null) p.add("player_id", playerId);
        return p;
    }

    // ── Misc helpers ──────────────────────────────────────────────────────────

    private static JsonArray doubleArray(double[] arr) {
        JsonArray ja = new JsonArray();
        if (arr != null) for (double v : arr) ja.add(v);
        return ja;
    }
}
