package com.fumbbl.ffb.ai.defects;

import com.fumbbl.ffb.FactoryType;
import com.fumbbl.ffb.FieldCoordinate;
import com.fumbbl.ffb.PlayerState;
import com.fumbbl.ffb.ReRolledActions;
import com.fumbbl.ffb.TurnMode;
import com.fumbbl.ffb.ai.simulation.CapturingClientCommunication;
import com.fumbbl.ffb.ai.strategy.RandomStrategy;
import com.fumbbl.ffb.dialog.DialogBriberyAndCorruptionParameter;
import com.fumbbl.ffb.factory.InducementTypeFactory;
import com.fumbbl.ffb.inducement.Inducement;
import com.fumbbl.ffb.inducement.InducementType;
import com.fumbbl.ffb.model.InducementSet;
import com.fumbbl.ffb.model.Player;
import com.fumbbl.ffb.model.property.NamedProperties;
import com.fumbbl.ffb.net.commands.ClientCommand;
import com.fumbbl.ffb.net.commands.ClientCommandArgueTheCall;
import com.fumbbl.ffb.net.commands.ClientCommandUseReRoll;
import com.fumbbl.ffb.server.step.IStep;
import com.fumbbl.ffb.server.step.StepId;
import com.fumbbl.ffb.skill.mixed.SecretWeapon;
import org.junit.jupiter.api.Test;

import static org.junit.jupiter.api.Assertions.*;

/**
 * The parity harness's answer to the Bribery and Corruption question (U5.1, 12-16, cert36
 * s1323272). ParityRunner answers DialogBriberyAndCorruptionParameter with
 * {@link RandomStrategy#respondToDialog}; the Rust RandomAgent / UniformAgent decline with
 * UseReRoll(false), which the wire sends as the Java client does
 * (DialogBriberyAndCorruptionHandler :40): CLIENT_USE_RE_ROLL(ARGUE_THE_CALL, null).
 *
 * <p>Stock Java (ffb-server unchanged) at the end of the first half: the away goblins argue for a
 * used Secret Weapon with a Biased Referee (+1) and a Bribery and Corruption re-roll; the argue is a
 * natural 1, kept from the ban by the +1, so StepEndTurn.reRollArgueFailures (bb2025 :561-565,
 * bb2020 :543-546) asks the question. bb2025 / bb2020 StepEndTurn.handleCommand only takes
 * CLIENT_USE_RE_ROLL with ARGUE_THE_CALL (bb2025 :172-184, bb2020 :178-190).
 */
class HarnessBriberyAndCorruptionTest {

	private static final class Half {
		final DefectFixture f;
		final Player<?> fanatic;
		final InducementSet away;
		final InducementType bribery;
		final IStep endTurn;

		Half(DefectFixture f, Player<?> fanatic, InducementSet away, InducementType bribery, IStep endTurn) {
			this.f = f;
			this.fanatic = fanatic;
			this.away = away;
			this.bribery = bribery;
			this.endTurn = endTurn;
		}
	}

	/** The away team's turn 8 of the first half ends; the argue is a natural 1; B&C is asked. */
	private static Half toTheQuestion(String edition) throws Exception {
		DefectFixture f = DefectFixture.create(edition, "goblin");
		f.game.setHalf(1);
		f.game.setHomePlaying(false);
		f.game.getTurnDataHome().setTurnNr(8);
		f.game.getTurnDataAway().setTurnNr(8);
		f.game.setTurnMode(TurnMode.REGULAR);
		f.game.getFieldModel().setBallCoordinate(new FieldCoordinate(12, 7));
		f.game.getFieldModel().setBallInPlay(true);

		Player<?> fanatic = f.away(6);
		if (!fanatic.hasSkillProperty(NamedProperties.getsSentOffAtEndOfDrive)) {
			f.give(fanatic, SecretWeapon.class);
		}
		assertTrue(fanatic.hasSkillProperty(NamedProperties.getsSentOffAtEndOfDrive), "a Secret Weapon");
		f.place(fanatic, 15, 7, PlayerState.STANDING);

		InducementTypeFactory types = f.game.getFactory(FactoryType.Factory.INDUCEMENT_TYPE);
		InducementSet away = f.game.getTurnDataAway().getInducementSet();
		away.addInducement(new Inducement(types.forName("biasedRef"), 1));
		InducementType bribery = types.forName("briberyAndCorruption");
		away.addInducement(new Inducement(bribery, 1));

		f.recorder(StepId.INIT_SELECTING);
		IStep endTurn = edition.equals("BB2025")
			? new com.fumbbl.ffb.server.step.bb2025.StepEndTurn(f.gameState)
			: new com.fumbbl.ffb.server.step.bb2020.StepEndTurn(f.gameState);
		f.pushStep(endTurn);

		f.dice(1);   // the argue: a natural 1, +1 Biased Referee = 2, not banned
		f.startNextStep();
		assertSame(endTurn, f.current());
		assertTrue(f.game.getDialogParameter() instanceof com.fumbbl.ffb.dialog.DialogArgueTheCallParameter,
			"the argue is offered for the Secret Weapon");
		f.send(new ClientCommandArgueTheCall(fanatic.getId()), false);
		assertEquals(java.util.Collections.singletonList("d6=1"), f.rolled());
		assertSame(endTurn, f.current(), "the step waits");
		assertTrue(f.game.getDialogParameter() instanceof DialogBriberyAndCorruptionParameter,
			"the natural 1 asks Bribery and Corruption");
		assertTrue(away.hasUsesLeft(bribery));
		return new Half(f, fanatic, away, bribery, endTurn);
	}

	private static ClientCommand harnessAnswer(Half h) {
		CapturingClientCommunication comm = new CapturingClientCommunication();
		RandomStrategy.respondToDialog(h.f.game.getDialogParameter(), h.f.game, comm);
		return comm.getCapturedCommand();
	}

	@Test
	void bb2025RandomStrategyDeclinesWithTheArgueReRollCommandJavaAccepts() throws Exception {
		declineIsAccepted("BB2025");
	}

	@Test
	void bb2020RandomStrategyDeclinesWithTheArgueReRollCommandJavaAccepts() throws Exception {
		declineIsAccepted("BB2020");
	}

	@Test
	void bb2025TheOldNullNullAnswerLeavesTheQuestionOpen() throws Exception {
		oldAnswerIsIgnored("BB2025");
	}

	@Test
	void bb2020TheOldNullNullAnswerLeavesTheQuestionOpen() throws Exception {
		oldAnswerIsIgnored("BB2020");
	}

	/** RandomStrategy declines with the Java client's command, and Java takes it: the half ends. */
	private static void declineIsAccepted(String edition) throws Exception {
		Half h = toTheQuestion(edition);
		ClientCommand answer = harnessAnswer(h);
		assertTrue(answer instanceof ClientCommandUseReRoll, "CLIENT_USE_RE_ROLL");
		assertEquals(ReRolledActions.ARGUE_THE_CALL, ((ClientCommandUseReRoll) answer).getReRolledAction());
		assertNull(((ClientCommandUseReRoll) answer).getReRollSource(), "no source: the decline");

		h.f.send(answer, false);
		assertEquals(java.util.Collections.singletonList("d6=1"), h.f.rolled(), "the decline rolls nothing");
		assertNotSame(h.endTurn, h.f.current(), "the end of the half went on");
		assertFalse(h.f.game.getDialogParameter() instanceof DialogBriberyAndCorruptionParameter);
		assertTrue(h.away.hasUsesLeft(h.bribery), "the re-roll is not spent");
		assertEquals(PlayerState.BANNED, h.f.game.getFieldModel().getPlayerState(h.fanatic).getBase(),
			"the Secret Weapon is sent off");
	}

	/** The old harness answer, CLIENT_USE_RE_ROLL(null, null), is ignored: the question stays. */
	private static void oldAnswerIsIgnored(String edition) throws Exception {
		Half h = toTheQuestion(edition);
		h.f.send(new ClientCommandUseReRoll(null, null), false);
		assertSame(h.endTurn, h.f.current(), "unhandled: the step still waits");
		assertTrue(h.f.game.getDialogParameter() instanceof DialogBriberyAndCorruptionParameter, "the dialog stays");
		assertEquals(java.util.Collections.singletonList("d6=1"), h.f.rolled());
	}
}
