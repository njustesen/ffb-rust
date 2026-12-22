package com.fumbbl.ffb.ai.client;

import com.fumbbl.ffb.CommonProperty;
import com.fumbbl.ffb.IClientPropertyValue;
import com.fumbbl.ffb.ai.mcts.BbMctsSearch;
import com.fumbbl.ffb.client.ClientParameters;
import com.fumbbl.ffb.client.FantasyFootballClientAwt;
import com.fumbbl.ffb.client.handler.ClientCommandHandlerFactory;

import java.io.IOException;
import java.util.concurrent.locks.ReentrantLock;

/**
 * Headless AI client that extends the standard AWT client.
 *
 * The window is hidden immediately after construction.  A daemon thread
 * running {@link AiDecisionEngine} drives all in-game decisions.
 */
public class AiClient extends FantasyFootballClientAwt {

    private final boolean home;

    public AiClient(ClientParameters parameters, String password, boolean home) throws IOException {
        this(parameters, password, home, false);
    }

    public AiClient(ClientParameters parameters, String password, boolean home, boolean useRandom) throws IOException {
        this(parameters, password, home, useRandom, null);
    }

    public AiClient(ClientParameters parameters, String password, boolean home,
                    boolean useRandom, BbMctsSearch mctsSearch) throws IOException {
        super(parameters);
        this.home = home;
        // Hide the Swing window — the AI does not need to render anything.
        getUserInterface().setVisible(false);
        // Start the decision loop as a daemon thread.
        AiDecisionEngine engine = new AiDecisionEngine(this, password, home, useRandom);
        if (mctsSearch != null) engine.setMctsSearch(mctsSearch);
        Thread engineThread = new Thread(engine, "AI-DecisionEngine");
        engineThread.setDaemon(true);
        engineThread.start();
    }

    public boolean isHome() {
        return home;
    }

    /** Created on first use: the superclass constructor may already ask for the factory, before
     *  this class's fields are initialised (so no initialiser here). */
    private volatile ModelLockingCommandHandlerFactory lockingFactory;

    /** Every server command runs through this factory, under {@link #modelLock()}. */
    @Override
    public ClientCommandHandlerFactory getCommandHandlerFactory() {
        ModelLockingCommandHandlerFactory factory = lockingFactory;
        if (factory == null) {
            synchronized (AiClient.class) {
                factory = lockingFactory;
                if (factory == null) {
                    factory = new ModelLockingCommandHandlerFactory(this);
                    lockingFactory = factory;
                }
            }
        }
        return factory;
    }

    /** Held by the network thread while it applies a server command to the model; the
     *  decision engine holds it while it reads the model and decides. */
    public ReentrantLock modelLock() {
        return ((ModelLockingCommandHandlerFactory) getCommandHandlerFactory()).modelLock();
    }

    /**
     * Connects and enters the login state under {@link #modelLock()}.
     *
     * {@code FantasyFootballClient.updateClientState} (:143-157) publishes the new state
     * ({@code fState = newState}) before it calls {@code enterState()}, whose
     * {@code ClientStateLogin.setUp} -> {@code LoginLogicModule.initCommunication} (:78-89) copies
     * {@code -teamId} into {@code teamHomeId} and sends the version request. Unlocked, the decision
     * engine could see the LOGIN state in that gap and send its join with no team id: the server
     * answers with a team list (a Swing team-choice dialog the AI never answers) and the client
     * stays in login for good (gui_check cert40g u14head replay, session 1 sent ClientJoin before
     * ClientRequestVersion). Held here, the engine's first login tick sees the state set up.
     * Server commands are applied on ClientCommunication's own thread, which only waits.
     */
    @Override
    public void startClient() {
        ReentrantLock lock = modelLock();
        lock.lock();
        try {
            super.startClient();
        } finally {
            lock.unlock();
        }
    }

    /** Set by AiMain's -nosound: the sound setting reads "off" whatever the ini or the server's user settings say. */
    private static volatile boolean muted;

    public static void setMuted(boolean value) {
        muted = value;
    }

    /** Set by AiMain's -talk: a chat line the client sends once the game has started (e.g. a
     *  test game's "/option turntime 1"). */
    private static volatile String talkOnStart;

    public static void setTalkOnStart(String talk) {
        talkOnStart = talk;
    }

    /** The pending -talk line, once; null when there is none or it was taken. */
    public static synchronized String takeTalkOnStart() {
        String talk = talkOnStart;
        talkOnStart = null;
        return talk;
    }

    @Override
    public String getProperty(CommonProperty property) {
        if (muted && property == CommonProperty.SETTING_SOUND_MODE) {
            return IClientPropertyValue.SETTING_SOUND_OFF;
        }
        return super.getProperty(property);
    }

    @Override
    public String getProperty(String pProperty) {
        if (muted && CommonProperty.SETTING_SOUND_MODE.getKey().equals(pProperty)) {
            return IClientPropertyValue.SETTING_SOUND_OFF;
        }
        return super.getProperty(pProperty);
    }
}
