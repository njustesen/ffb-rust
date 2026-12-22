package com.fumbbl.ffb.ai.client;

import com.fumbbl.ffb.Direction;
import com.fumbbl.ffb.FieldCoordinate;
import com.fumbbl.ffb.PushbackSquare;
import org.junit.jupiter.api.Test;

import java.util.HashMap;
import java.util.Map;

import static org.junit.jupiter.api.Assertions.assertEquals;

/**
 * gui_check cert40gf game02 (u14head, teamElfKalimar v teamHighElfBattleLore): Kalimar12 blocks
 * HighElf12, Kalimar pushes HighElf12 NW onto (12,6), where his own Kalimar2 stands. The server
 * keeps (12,6) selected and locked (StepPushback :136-144) and adds (11,6) for Kalimar2
 * (:159-161). The AI answered the locked (12,6) with game.getDefender() = HighElf12 for 7 minutes.
 * The Java client answers only unlocked home-choice squares and pushes the player one step back
 * along the square's direction (PushbackLogicModule :78-147).
 */
class PushbackChoiceTest {

    private static PushbackSquare square(int x, int y, Direction d, boolean locked) {
        PushbackSquare sq = new PushbackSquare(new FieldCoordinate(x, y), d, true);
        sq.setSelected(locked);
        sq.setLocked(locked);
        return sq;
    }

    @Test
    void chainPushAnswersTheNewSquareWithTheChainPushedPlayer() {
        PushbackSquare first = square(12, 6, Direction.NORTHWEST, true);
        PushbackSquare chain = square(11, 6, Direction.WEST, false);
        PushbackSquare[] selectable = PushbackChoice.selectable(new PushbackSquare[]{first, chain});
        assertEquals(1, selectable.length);
        assertEquals(new FieldCoordinate(11, 6), selectable[0].getCoordinate());

        Map<FieldCoordinate, String> board = new HashMap<>();
        board.put(new FieldCoordinate(12, 6), "teamElfKalimar2");
        board.put(new FieldCoordinate(13, 7), "teamHighElfBattleLore12");
        assertEquals("teamElfKalimar2",
            PushbackChoice.pushedPlayerId(selectable[0], board::get, "teamHighElfBattleLore12"));
    }

    @Test
    void squaresOfTheOtherCoachAreNotAnswered() {
        PushbackSquare theirs = new PushbackSquare(new FieldCoordinate(5, 5), Direction.EAST, false);
        assertEquals(0, PushbackChoice.selectable(new PushbackSquare[]{theirs}).length);
        assertEquals(0, PushbackChoice.selectable(null).length);
    }

    @Test
    void fromSquareStepsBackAlongEachDirection() {
        FieldCoordinate to = new FieldCoordinate(10, 7);
        assertEquals(new FieldCoordinate(10, 8), PushbackChoice.fromSquare(square(10, 7, Direction.NORTH, false)));
        assertEquals(new FieldCoordinate(9, 8), PushbackChoice.fromSquare(square(10, 7, Direction.NORTHEAST, false)));
        assertEquals(new FieldCoordinate(9, 7), PushbackChoice.fromSquare(square(10, 7, Direction.EAST, false)));
        assertEquals(new FieldCoordinate(9, 6), PushbackChoice.fromSquare(square(10, 7, Direction.SOUTHEAST, false)));
        assertEquals(new FieldCoordinate(10, 6), PushbackChoice.fromSquare(square(10, 7, Direction.SOUTH, false)));
        assertEquals(new FieldCoordinate(11, 6), PushbackChoice.fromSquare(square(10, 7, Direction.SOUTHWEST, false)));
        assertEquals(new FieldCoordinate(11, 7), PushbackChoice.fromSquare(square(10, 7, Direction.WEST, false)));
        assertEquals(new FieldCoordinate(11, 8), PushbackChoice.fromSquare(square(10, 7, Direction.NORTHWEST, false)));
        assertEquals(to, square(10, 7, Direction.NORTH, false).getCoordinate());
    }

    @Test
    void noPlayerBehindTheSquareFallsBackToTheDefender() {
        assertEquals("def",
            PushbackChoice.pushedPlayerId(square(3, 3, Direction.EAST, false), c -> null, "def"));
    }
}
