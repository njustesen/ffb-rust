package com.fumbbl.ffb.ai.client;

import com.fumbbl.ffb.FieldCoordinate;
import com.fumbbl.ffb.PushbackSquare;

import java.util.ArrayList;
import java.util.List;
import java.util.function.Function;

/**
 * Which pushback squares the AI may answer and which player each one pushes, as the Java client
 * decides it ({@code PushbackLogicModule}).
 *
 * <p>A chain push leaves the first push's square in the field model, selected and locked
 * ({@code StepPushback} :136-144), next to the new squares for the player standing on it. The Java
 * client only answers an unlocked square that is the coach's choice ({@code findUnlockedPushbackSquare}
 * :78-89) and names the player one step back along the square's direction ({@code findPushback}
 * :108-147) -- the chain-pushed player, not {@code game.getDefender()}. Answering the locked square
 * with the original defender re-selects the same push forever (gui_check cert40gf game02: Kalimar
 * resent {@code ClientPushback HighElf12 (12,6)} for 7 minutes).
 */
final class PushbackChoice {

    private PushbackChoice() {
    }

    /**
     * The squares the coach may click: unlocked and the coach's choice (PushbackLogicModule :82-83;
     * the server flips homeChoice for the away coach, PushbackSquare.transform :68-72).
     */
    static PushbackSquare[] selectable(PushbackSquare[] squares) {
        List<PushbackSquare> out = new ArrayList<>();
        if (squares != null) {
            for (PushbackSquare sq : squares) {
                if (sq != null && !sq.isLocked() && sq.isHomeChoice()) {
                    out.add(sq);
                }
            }
        }
        return out.toArray(new PushbackSquare[0]);
    }

    /** PushbackLogicModule.findPushback :111-140: the square the pushed player stands on. */
    static FieldCoordinate fromSquare(PushbackSquare square) {
        FieldCoordinate to = square.getCoordinate();
        if (to == null || square.getDirection() == null) {
            return null;
        }
        switch (square.getDirection()) {
            case NORTH:
                return to.add(0, 1);
            case NORTHEAST:
                return to.add(-1, 1);
            case EAST:
                return to.add(-1, 0);
            case SOUTHEAST:
                return to.add(-1, -1);
            case SOUTH:
                return to.add(0, -1);
            case SOUTHWEST:
                return to.add(1, -1);
            case WEST:
                return to.add(1, 0);
            case NORTHWEST:
                return to.add(1, 1);
            default:
                return null;
        }
    }

    /**
     * The id of the player the square pushes (PushbackLogicModule :141-143), or {@code fallbackId}
     * when no player stands one step back along its direction.
     */
    static String pushedPlayerId(PushbackSquare square, Function<FieldCoordinate, String> playerIdAt,
                                 String fallbackId) {
        FieldCoordinate from = fromSquare(square);
        String id = (from != null) ? playerIdAt.apply(from) : null;
        return (id != null) ? id : fallbackId;
    }
}
