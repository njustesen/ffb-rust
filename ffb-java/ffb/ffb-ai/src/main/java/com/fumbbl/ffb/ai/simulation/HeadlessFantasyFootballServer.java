package com.fumbbl.ffb.ai.simulation;

import com.fumbbl.ffb.server.DbUpdater;
import com.fumbbl.ffb.server.DebugLog;
import com.fumbbl.ffb.server.FantasyFootballServer;
import com.fumbbl.ffb.server.GameCache;
import com.fumbbl.ffb.server.GameState;
import com.fumbbl.ffb.server.IServerLogLevel;
import com.fumbbl.ffb.server.ServerMode;
import com.fumbbl.ffb.server.net.ServerCommunication;
import com.fumbbl.ffb.server.net.SessionManager;
import com.fumbbl.ffb.server.util.rng.Fortuna;

import org.eclipse.jetty.websocket.api.Session;

import java.io.File;
import java.lang.reflect.Proxy;
import java.util.Properties;

/**
 * A minimal {@link FantasyFootballServer} that runs without a database, Jetty,
 * or any network I/O. Designed for headless game simulation and benchmarking.
 *
 * <p>All network and persistence calls are no-ops. The step-stack game loop
 * can still be driven by injecting {@link com.fumbbl.ffb.server.net.ReceivedCommand}
 * objects directly into a {@link GameState}.
 */
public class HeadlessFantasyFootballServer extends FantasyFootballServer {

    /**
     * Sentinel session objects used by {@link HeadlessSessionManager} so that
     * {@code checkCommandIsFromHomePlayer()} / {@code ...AwayPlayer()} can
     * distinguish home vs away commands without real WebSocket sessions.
     */
    public static final Session HOME_SESSION = makeSession();
    public static final Session AWAY_SESSION = makeSession();

    private static Session makeSession() {
        return (Session) Proxy.newProxyInstance(
            Session.class.getClassLoader(),
            new Class<?>[]{Session.class},
            (proxy, method, args) -> {
                if ("isOpen".equals(method.getName())) return Boolean.TRUE;
                return null;
            });
    }

    private DebugLog debugLog;
    private final ServerCommunication communication;
    private final DbUpdater dbUpdater;
    private final GameCache gameCache;
    private final SessionManager sessionManager;
    private final Fortuna fortuna = new Fortuna();

    /** R6.1c: when set, receives every model sync the server would send (the replay follower). */
    public static volatile java.util.function.Consumer<com.fumbbl.ffb.net.commands.ServerCommandModelSync> SYNC_LISTENER;

    public HeadlessFantasyFootballServer() {
        super(ServerMode.STANDALONE, new Properties());
        // debugLog is lazily created on first getDebugLog() call
        this.communication = new ServerCommunication(this) {
            @Override
            public void send(Session pSession, com.fumbbl.ffb.net.NetCommand command, boolean pLog) {
                // No network in headless mode; FFB_CAPTURE_SERVER_JSON records the command (R5.1).
                com.fumbbl.ffb.ai.parity.ServerCommandSink.record(command);
            }
            @Override
            protected void send(Session[] pSessions, com.fumbbl.ffb.net.NetCommand command, boolean pLog) {
                com.fumbbl.ffb.ai.parity.ServerCommandSink.record(command);
            }
            @Override
            public void sendModelSync(GameState gameState,
                                      com.fumbbl.ffb.model.change.ModelChangeList pModelChanges,
                                      com.fumbbl.ffb.report.ReportList pReports,
                                      com.fumbbl.ffb.model.Animation pAnimation,
                                      com.fumbbl.ffb.SoundId pSound, long pGameTime, long pTurnTime) {
                // The one place the server hands a step's ReportList on (UtilServerGame.syncGameModel
                // fetches it, calls sendModelSync, then reset()s it). The parity harness records it
                // here — the untransformed home-side list, once per sync — so the Java report stream
                // can be compared with Rust's. Nothing is sent: the stock method would only build a
                // ServerCommandModelSync and call the two no-op send overloads above.
                com.fumbbl.ffb.ai.parity.ReportSink.record(pReports);
                // R6.1c: the replay follower compares every sync with the replay's.
                java.util.function.Consumer<com.fumbbl.ffb.net.commands.ServerCommandModelSync> listener = SYNC_LISTENER;
                if (listener != null) {
                    listener.accept(new com.fumbbl.ffb.net.commands.ServerCommandModelSync(
                        pModelChanges, pReports, pAnimation, pSound, pGameTime, pTurnTime));
                }
                // R5.1: the command the stock method builds (no generateCommandNr: the game's
                // command counter is left alone), recorded when FFB_CAPTURE_SERVER_JSON is set.
                if (com.fumbbl.ffb.ai.parity.ParityEnv.get("FFB_CAPTURE_SERVER_JSON") != null) {
                    com.fumbbl.ffb.ai.parity.ServerCommandSink.record(new com.fumbbl.ffb.net.commands.ServerCommandModelSync(
                        pModelChanges, pReports, pAnimation, pSound, pGameTime, pTurnTime));
                }
            }
        };
        this.dbUpdater = new DbUpdater(this);
        this.sessionManager = new HeadlessSessionManager();
        this.gameCache = new HeadlessGameCache(this);
    }

    @Override
    public DebugLog getDebugLog() {
        if (debugLog == null) {
            // Anonymous subclass: override isLogging() so nothing is ever written.
            // The DebugLog constructor is safe with a null logFile and /tmp as base path.
            //
            // FFB_SERVER_DEBUG=1 turns it back ON. `GameState.executeStep` already calls
            // `logCurrentStep(IServerLogLevel.DEBUG, this)` for EVERY step the server runs, which is
            // the only way to see the steps inside a single action — ParityRunner's own probes only
            // fire at loop tops (steps that wait for a client command), so internally-chained steps
            // are invisible to them.
            //
            // FFB_SERVER_TRACE=1 (implies FFB_SERVER_DEBUG) also prints the engine's TRACE lines to
            // stderr as "JTRACE ...": every `publishes` / `consumes` and the per-step parameter
            // offers of StepStack.publishStepParameter (UPSTREAM_BACKLOG U6.4, JD-011).
            final boolean serverTrace = com.fumbbl.ffb.ai.parity.ParityEnv.get("FFB_SERVER_TRACE") != null;
            final boolean serverDebug = serverTrace
                || com.fumbbl.ffb.ai.parity.ParityEnv.get("FFB_SERVER_DEBUG") != null;
            final int maxLevel = serverTrace ? IServerLogLevel.TRACE : IServerLogLevel.DEBUG;
            if (serverDebug) {
                System.err.println("JSTEPALL debugLog created");
            }
            // With logging on, DebugLog's constructor logs once (cleanLogsFromCrash) through its
            // writer before any game exists; a null log file made that an NPE, so FFB_SERVER_DEBUG
            // could never start. Give it a file in the temp directory.
            File tmp = new File(System.getProperty("java.io.tmpdir"));
            debugLog = new DebugLog(
                this,
                serverDebug ? new File(tmp, "ffb_parity_server_debug.log") : null,
                tmp,
                serverDebug ? maxLevel : IServerLogLevel.NO_LOGGING
            ) {
                @Override
                public boolean isLogging(int pLogLevel) {
                    return serverDebug && pLogLevel <= maxLevel;
                }

                @Override
                public void log(int pLogLevel, long pGameId, String pLogString) {
                    if (serverTrace && pLogLevel == IServerLogLevel.TRACE) {
                        System.err.println("JTRACE " + pLogString);
                        return;
                    }
                    super.log(pLogLevel, pGameId, pLogString);
                }

                // DebugLog's own writer needs a log FILE; with none configured its output goes
                // nowhere. Send just the per-step line to stderr, where the parity harness's other
                // probes already go, so it can be diffed against Rust's FFB_DRIVE_TRACE.
                @Override
                public void logCurrentStep(int pLogLevel, com.fumbbl.ffb.server.GameState pGameState) {
                    if (serverDebug && pGameState != null && pGameState.getCurrentStep() != null) {
                        System.err.println("JSTEPALL step=" + pGameState.getCurrentStep().getId()
                            + " dice=" + pGameState.getDiceRoller().getCallCount());
                    }
                }
            };
        }
        return debugLog;
    }

    @Override
    public ServerCommunication getCommunication() {
        return communication;
    }

    @Override
    public DbUpdater getDbUpdater() {
        return dbUpdater;
    }

    @Override
    public GameCache getGameCache() {
        return gameCache;
    }

    @Override
    public SessionManager getSessionManager() {
        return sessionManager;
    }

    /** The coaches the home and away sessions belong to (see HeadlessSessionManager.setCoaches). */
    public void setCoaches(String home, String away) {
        ((HeadlessSessionManager) sessionManager).setCoaches(home, away);
    }

    @Override
    public Fortuna getFortuna() {
        return fortuna;
    }

    /** Requests (StepEndGame's replay save / result upload) are dropped: a headless game ends in
     *  memory. The thread is never started. Without it a followed replay's last command threw a
     *  NullPointerException at the final whistle (ReplayFollow, 1963933). */
    private final com.fumbbl.ffb.server.request.ServerRequestProcessor requestProcessor =
        new com.fumbbl.ffb.server.request.ServerRequestProcessor(this) {
            @Override
            public boolean add(com.fumbbl.ffb.server.request.ServerRequest pServerRequest) {
                return true;
            }
        };

    @Override
    public com.fumbbl.ffb.server.request.ServerRequestProcessor getRequestProcessor() {
        return requestProcessor;
    }

    // Direct fDebugLog field accesses in FantasyFootballServer — override to be safe
    @Override
    public void logError(long gameId, String message) {}

    @Override
    public void logDebug(long gameId, String message) {}

    @Override
    public void logWithOutGameId(Throwable throwable) {}

    @Override
    public void closeResources(long id) {}

    /**
     * A {@link GameCache} that skips all database persistence. The in-memory
     * maps for game-name lookup still work; only DB writes are suppressed.
     */
    static class HeadlessGameCache extends GameCache {

        HeadlessGameCache(FantasyFootballServer server) {
            super(server);
        }

        @Override
        public void queueDbUpdate(GameState pGameState, boolean pWithSerialization) {
            // No-op: no database in headless mode
        }
    }

    /**
     * A {@link SessionManager} that returns the sentinel {@link #HOME_SESSION} and
     * {@link #AWAY_SESSION} objects for all games so that session-based ownership
     * checks in steps work correctly without real WebSocket connections.
     */
    static class HeadlessSessionManager extends SessionManager {
        private String homeCoach;
        private String awayCoach;

        /**
         * The coaches of the two sentinel sessions, for the steps that name the sender
         * (AbstractStep.handleIllegalProcedure :293: ReportTimeoutEnforced(coach of the session)).
         * Rust: tape.rs adds the two sessions with the coaches of meta.json.
         */
        void setCoaches(String home, String away) {
            homeCoach = home;
            awayCoach = away;
        }

        @Override
        public synchronized String getCoachForSession(Session session) {
            if (session == HOME_SESSION) {
                return homeCoach;
            }
            if (session == AWAY_SESSION) {
                return awayCoach;
            }
            return super.getCoachForSession(session);
        }

        @Override
        public synchronized Session getSessionOfHomeCoach(long gameId) {
            return HOME_SESSION;
        }

        @Override
        public synchronized Session getSessionOfAwayCoach(long gameId) {
            return AWAY_SESSION;
        }
    }
}
