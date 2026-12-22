package com.fumbbl.ffb.ai.client;

import com.fumbbl.ffb.client.FantasyFootballClient;
import com.fumbbl.ffb.client.handler.ClientCommandHandlerFactory;
import com.fumbbl.ffb.client.handler.ClientCommandHandlerMode;
import com.fumbbl.ffb.net.NetCommand;

import java.util.concurrent.locks.ReentrantLock;

/**
 * The AI client's command handler factory: it applies each server command under {@link #modelLock()}.
 *
 * The client applies server commands (model changes, client-state transitions) on its network
 * thread, while {@link AiDecisionEngine} reads the same {@code Game} on its own polling thread.
 * Unsynchronised, the AI could read a {@code HashSet} of the field model while the network thread
 * resized it (an {@code ArrayIndexOutOfBoundsException} in {@code FieldModel.getMoveSquares}).
 * The decision engine holds this lock for a whole tick, so it only ever sees the model between
 * two commands.
 *
 * The lock is held for the whole {@code handleNetCommand}, including the wait for an animation:
 * the animation's completion ({@code updateClientState}, on another thread) does not take the lock,
 * so the network thread stays the only writer while the AI is shut out.
 */
public class ModelLockingCommandHandlerFactory extends ClientCommandHandlerFactory {

    private final ReentrantLock modelLock = new ReentrantLock();

    public ModelLockingCommandHandlerFactory(FantasyFootballClient client) {
        super(client);
    }

    /** The lock the network thread holds while it applies a server command. */
    public ReentrantLock modelLock() {
        return modelLock;
    }

    @Override
    public void handleNetCommand(NetCommand pNetCommand, ClientCommandHandlerMode pMode) {
        modelLock.lock();
        try {
            super.handleNetCommand(pNetCommand, pMode);
        } finally {
            modelLock.unlock();
        }
    }
}
