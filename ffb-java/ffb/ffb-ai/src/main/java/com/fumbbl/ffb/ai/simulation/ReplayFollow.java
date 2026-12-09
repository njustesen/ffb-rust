package com.fumbbl.ffb.ai.simulation;

import com.eclipsesource.json.JsonArray;
import com.eclipsesource.json.JsonObject;
import com.eclipsesource.json.JsonValue;
import com.fumbbl.ffb.FieldCoordinate;
import com.fumbbl.ffb.GameStatus;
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
    final List<int[]> dice = new ArrayList<>();
    final HeadlessFantasyFootballServer server;
    GameState gameState;
    Attempt real;
    java.io.File outDir;
    int decisions;
    final Map<String, Integer> chosen = new java.util.TreeMap<>();

    ReplayFollow(HeadlessFantasyFootballServer server) {
        this.server = server;
    }

    void addSync(ServerCommandModelSync sync) {
        String text = text(sync);
        if (text == null) {
            markerSyncs++;
            return; // player markers only
        }
        syncs.add(sync);
        texts.add(text);
        dice.add(dice(sync));
    }

    int markerSyncs;

    /** One run of the engine against the replay: where it is, and why it stopped. */
    final class Attempt implements Fortuna.IDiceRoller {
        int r;
        int used;
        int served;
        String stop;
        String javaText;

        Attempt(int r) {
            this.r = r;
        }

        @Override
        public int getDieRoll(int sides) {
            served++;
            if (stop != null) {
                return 1;
            }
            if (r >= dice.size()) {
                stop = "die d" + sides + " after the replay's last sync";
                return 1;
            }
            int[] values = dice.get(r);
            if (used >= values.length) {
                stop = "hidden die d" + sides + " (#" + (used + 1) + ") for sync " + r;
                return 1;
            }
            int v = values[used++];
            if (v < 1 || v > sides) {
                stop = "die " + v + " of sync " + r + " is no d" + sides;
                return 1;
            }
            return v;
        }

        @Override
        public int getCallCount() {
            return served;
        }

        void onSync(ServerCommandModelSync sync) {
            if (stop != null) {
                return;
            }
            if (r >= texts.size()) {
                stop = "a sync after the replay's last";
                return;
            }
            String t = text(sync);
            if (t == null) {
                return; // player markers only
            }
            if (!t.equals(texts.get(r))) {
                stop = "sync " + r + " differs: java " + clip(t) + " replay " + clip(texts.get(r));
                javaText = t;
                return;
            }
            r++;
            used = 0;
        }
    }

    /** The attempt the kick-off is started under: its first sync is the replay's coin-choice sync. */
    Attempt begin() {
        real = new Attempt(0);
        server.getFortuna().setDelegate(real);
        HeadlessFantasyFootballServer.SYNC_LISTENER = real::onSync;
        return real;
    }

    /** Follow from the started game until the replay ends or a cause stops it. */
    String follow(GameState started) {
        gameState = started;
        while (true) {
            if (real.stop != null) {
                return "STOP sync " + real.r + ": " + real.stop;
            }
            if (real.r >= syncs.size()) {
                return "END " + real.r + " syncs";
            }
            List<Candidate> candidates = candidates(gameState.getGame(), real.r);
            if (candidates.isEmpty()) {
                return "NO_DECISION sync " + real.r + ": " + waiting(gameState);
            }
            Candidate pick = null;
            List<String> misses = new ArrayList<>();
            for (Candidate c : candidates) {
                Attempt probe = new Attempt(real.r);
                GameState copy = copy(gameState);
                run(copy, probe, c);
                if (probe.stop == null && probe.r > real.r) {
                    pick = c;
                    break;
                }
                misses.add(c.label + " -> " + (probe.stop != null ? probe.stop : "no sync"));
                dump("miss" + misses.size(), probe);
            }
            if (pick == null) {
                return "NO_MATCH sync " + real.r + " (" + waiting(gameState) + "): " + String.join(" | ", misses);
            }
            int before = real.r;
            run(gameState, real, pick);
            decisions++;
            chosen.merge(pick.kind, 1, Integer::sum);
            if (real.stop == null && real.r == before) {
                return "NO_PROGRESS sync " + real.r + " after " + pick.label;
            }
        }
    }

    /** The two texts of a differing sync, one model change or report per line, beside the tape. */
    private void dump(String name, Attempt a) {
        if (outDir == null || a.javaText == null || a.r >= texts.size()) {
            return;
        }
        try {
            java.nio.file.Files.write(new java.io.File(outDir, name + "_java.txt").toPath(),
                lines(a.javaText).getBytes(java.nio.charset.StandardCharsets.UTF_8));
            java.nio.file.Files.write(new java.io.File(outDir, name + "_replay.txt").toPath(),
                lines(texts.get(a.r)).getBytes(java.nio.charset.StandardCharsets.UTF_8));
        } catch (java.io.IOException e) {
            // a debugging aid only
        }
    }

    private static String lines(String text) {
        return text.replace("},{", "},\n{") + "\n";
    }

    private void run(GameState gs, Attempt attempt, Candidate c) {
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
                attempt.stop = "exception " + e;
            }
        } finally {
            HeadlessFantasyFootballServer.SYNC_LISTENER = null;
        }
    }

    GameState copy(GameState gs) {
        GameState copy = new GameState(server);
        copy.initFrom(gs.getGame().getRules(), gs.toJsonValue(false, 0));
        copy.setStatus(GameStatus.ACTIVE);
        UtilSkillBehaviours.registerBehaviours(copy.getGame(), server.getDebugLog());
        return copy;
    }

    static final class Candidate {
        final String kind;
        final String label;
        final ClientCommand command;
        final boolean home;
        /** Instead of a command: what the server does for a command it answers from its database. */
        final java.util.function.Consumer<GameState> action;

        Candidate(String kind, String label, ClientCommand command, boolean home) {
            this.kind = kind;
            this.label = label + (home ? "@home" : "@away");
            this.command = command;
            this.home = home;
            this.action = null;
        }

        Candidate(String kind, String label, boolean home, java.util.function.Consumer<GameState> action) {
            this.kind = kind;
            this.label = label + (home ? "@home" : "@away");
            this.command = null;
            this.home = home;
            this.action = action;
        }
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

    /** The commands that may have led to the replay's sync {@code r} from the waiting state. */
    List<Candidate> candidates(Game game, int r) {
        List<Candidate> out = new ArrayList<>();
        Object dialog = game.getDialogParameter();
        ServerCommandModelSync next = syncs.get(r);
        if (dialog instanceof DialogCoinChoiceParameter) {
            for (boolean home : new boolean[]{false, true}) {
                out.add(new Candidate("coinChoice", "heads", new ClientCommandCoinChoice(true), home));
                out.add(new Candidate("coinChoice", "tails", new ClientCommandCoinChoice(false), home));
            }
            return out;
        }
        if (dialog instanceof DialogReceiveChoiceParameter) {
            for (boolean home : new boolean[]{false, true}) {
                out.add(new Candidate("receiveChoice", "receive", new ClientCommandReceiveChoice(true), home));
                out.add(new Candidate("receiveChoice", "kick", new ClientCommandReceiveChoice(false), home));
            }
            return out;
        }
        TurnMode turnMode = game.getTurnMode();
        // StepSetup and bb2025 StepApplyKickoffResult :168-190: players are placed one
        // CLIENT_SETUP_PLAYER at a time and CLIENT_END_TURN ends it (Solid Defence reads its map).
        if (turnMode == TurnMode.SETUP || turnMode == TurnMode.QUICK_SNAP || turnMode == TurnMode.SOLID_DEFENCE) {
            boolean home = game.isHomePlaying();
            for (ModelChange change : next.getModelChanges().getChanges()) {
                if (change.getChangeId() == ModelChangeId.FIELD_MODEL_SET_PLAYER_COORDINATE) {
                    FieldCoordinate c = (FieldCoordinate) change.getValue();
                    out.add(new Candidate("setupPlayer", "setup " + change.getKey() + " " + c,
                        new ClientCommandSetupPlayer(change.getKey(), home ? c : c.transform()), home));
                }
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
                out.add(new Candidate("setupLoad", "load setup", home, gs -> loadTeamSetup(gs, setup)));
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
        return out;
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
     * (ClientCommandHandlerModelSync.IGNORE_PLAYER_MARKER). {@code null} for a sync with nothing else.
     */
    static String text(ServerCommandModelSync sync) {
        JsonObject o = sync.toJsonValue();
        JsonObject t = new JsonObject();
        boolean content = false;
        for (String key : new String[]{"modelChangeList", "reportList", "animation", "sound"}) {
            JsonValue v = o.get(key);
            if (v == null || v.isNull()) {
                continue;
            }
            if ("modelChangeList".equals(key) && v.isObject() && v.asObject().get("modelChangeArray") != null) {
                JsonArray kept = new JsonArray();
                for (JsonValue mc : v.asObject().get("modelChangeArray").asArray()) {
                    String id = mc.isObject() ? mc.asObject().getString("modelChangeId", "") : "";
                    if (!"fieldModelAddPlayerMarker".equals(id) && !"fieldModelRemovePlayerMarker".equals(id)
                        && !leaderMark(id, mc)) {
                        kept.add(mc);
                    }
                }
                content |= !kept.isEmpty();
                v = new JsonObject().add("modelChangeArray", kept);
            } else if ("reportList".equals(key) && v.isObject() && v.asObject().get("reports") != null) {
                content |= !v.asObject().get("reports").asArray().isEmpty();
            } else {
                content = true;
            }
            t.add(key, v);
        }
        return content ? t.toString() : null;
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

    /** The dice a sync's reports show, in report order. */
    static int[] dice(ServerCommandModelSync sync) {
        List<Integer> out = new ArrayList<>();
        JsonValue reports = sync.toJsonValue().get("reportList");
        if (reports != null && reports.isObject() && reports.asObject().get("reports") != null) {
            for (JsonValue r : reports.asObject().get("reports").asArray()) {
                if (!r.isObject()) {
                    continue;
                }
                JsonObject report = r.asObject();
                if ("coinThrow".equals(report.getString("reportId", ""))) {
                    JsonValue heads = report.get("coinThrowHeads");
                    if (heads != null && heads.isBoolean()) {
                        out.add(heads.asBoolean() ? 1 : 2);
                    }
                    continue;
                }
                walk(report, out);
            }
        }
        int[] a = new int[out.size()];
        for (int i = 0; i < a.length; i++) {
            a[i] = out.get(i);
        }
        return a;
    }

    private static void walk(JsonObject o, List<Integer> out) {
        for (JsonObject.Member m : o) {
            String k = m.getName();
            JsonValue v = m.getValue();
            boolean rollKey = k.matches(".*[Rr]oll.*") && !"minimumRoll".equals(k) && !"reRolled".equals(k);
            if (v.isNumber() && rollKey) {
                out.add(v.asInt());
            } else if (v.isArray()) {
                for (JsonValue x : v.asArray()) {
                    if (x.isNumber() && rollKey) {
                        out.add(x.asInt());
                    } else if (x.isObject()) {
                        walk(x.asObject(), out);
                    }
                }
            } else if (v.isObject()) {
                walk(v.asObject(), out);
            }
        }
    }

    static String clip(String s) {
        return s.length() <= 400 ? s : s.substring(0, 400) + "...";
    }
}
