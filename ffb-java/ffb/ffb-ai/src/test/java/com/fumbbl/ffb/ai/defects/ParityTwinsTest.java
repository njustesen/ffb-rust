package com.fumbbl.ffb.ai.defects;

import com.fumbbl.ffb.PlayerAction;
import com.fumbbl.ffb.PlayerState;
import com.fumbbl.ffb.model.Player;
import com.fumbbl.ffb.model.TargetSelectionState;
import com.fumbbl.ffb.server.step.StepId;
import com.fumbbl.ffb.server.step.StepParameter;
import com.fumbbl.ffb.server.step.StepParameterKey;
import com.fumbbl.ffb.server.step.generator.Sequence;
import org.junit.jupiter.api.Test;

import static org.junit.jupiter.api.Assertions.*;

/**
 * The Java side of unit tests that exist on both sides (ffb-rust/docs/TEST_STRATEGY.md): each
 * test here has a Rust twin of the same name in snake_case, named in its comment, with the same
 * setup and the same assertions. These run against the stock Java engine, so they are the proof
 * of what Java does; the Rust twin proves Rust does the same.
 *
 * They are not defect tests. They sit in this package only to use {@link DefectFixture}.
 */
class ParityTwinsTest {

	private static Player<?> slowPlayer(DefectFixture f) {
		for (Player<?> p : f.game.getTeamHome().getPlayers()) {
			if (p.getMovementWithModifiers() < 3) {
				return p;
			}
		}
		throw new IllegalStateException("the home team has no player who must roll to stand up");
	}

	/**
	 * StepStandUp (bb2020 and bb2025, the same lines): {@code if (rollStandUp) { commitTargetSelection(); int roll = ...}}.
	 * A rolled stand-up commits the blitz's target selection whatever the roll shows.
	 * Rust twins: step/bb2020/move_/step_stand_up.rs and step/bb2025/move_/step_stand_up.rs,
	 * a_rolled_stand_up_commits_the_target_selection.
	 */
	@Test
	void aRolledStandUpCommitsTheTargetSelection() throws Exception {
		for (String edition : new String[] {"BB2020", "BB2025"}) {
			for (int roll : new int[] {1, 6}) {
				DefectFixture f = DefectFixture.create(edition, "halfling");
				Player<?> blitzer = slowPlayer(f);
				Player<?> target = f.away(1);
				f.place(blitzer, 10, 7, PlayerState.PRONE);
				f.place(target, 11, 7, PlayerState.STANDING);
				f.act(blitzer, PlayerAction.BLITZ_MOVE);
				f.game.getActingPlayer().setStandingUp(true);
				f.game.getTurnDataHome().setReRolls(0);
				f.game.getFieldModel().setTargetSelectionState(new TargetSelectionState(target.getId()));
				assertFalse(f.game.getFieldModel().getTargetSelectionState().isCommitted());

				f.recorder(StepId.END_MOVING);
				Sequence sequence = new Sequence(f.gameState);
				sequence.add(StepId.STAND_UP, StepParameter.from(StepParameterKey.GOTO_LABEL_ON_FAILURE, "end"));
				sequence.add(StepId.NEXT_STEP, "end");
				f.push(sequence.getSequence());
				f.dice(roll);
				f.startNextStep();

				assertEquals(1, f.rolled().size(), "the stand-up was rolled (roll " + roll + ")");
				assertTrue(f.game.getFieldModel().getTargetSelectionState().isCommitted(), edition + " roll " + roll);
			}

			// Not standing up: the step is a pass-through and commits nothing.
			DefectFixture f = DefectFixture.create(edition, "halfling");
			Player<?> blitzer = slowPlayer(f);
			f.place(blitzer, 10, 7, PlayerState.STANDING);
			f.act(blitzer, PlayerAction.BLITZ_MOVE);
			f.game.getActingPlayer().setStandingUp(false);
			f.game.getFieldModel().setTargetSelectionState(new TargetSelectionState(f.away(1).getId()));
			f.recorder(StepId.END_MOVING);
			Sequence sequence = new Sequence(f.gameState);
			sequence.add(StepId.STAND_UP, StepParameter.from(StepParameterKey.GOTO_LABEL_ON_FAILURE, "end"));
			sequence.add(StepId.NEXT_STEP, "end");
			f.push(sequence.getSequence());
			f.dice();
			f.startNextStep();
			assertFalse(f.game.getFieldModel().getTargetSelectionState().isCommitted());
		}
	}
}
