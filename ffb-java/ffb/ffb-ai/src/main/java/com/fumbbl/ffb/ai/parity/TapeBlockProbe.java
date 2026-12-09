package com.fumbbl.ffb.ai.parity;

import com.eclipsesource.json.JsonObject;
import com.eclipsesource.json.JsonValue;
import com.fumbbl.ffb.FactoryType;
import com.fumbbl.ffb.FieldCoordinate;
import com.fumbbl.ffb.ai.simulation.HeadlessFantasyFootballServer;
import com.fumbbl.ffb.ai.simulation.MatchRunner;
import com.fumbbl.ffb.mechanics.Mechanic;
import com.fumbbl.ffb.model.Game;
import com.fumbbl.ffb.model.Player;
import com.fumbbl.ffb.net.NetCommandFactory;
import com.fumbbl.ffb.net.commands.ClientCommand;
import com.fumbbl.ffb.server.GameState;
import com.fumbbl.ffb.server.mechanic.RollMechanic;
import com.fumbbl.ffb.server.util.ServerUtilBlock;
import com.fumbbl.ffb.server.util.ServerUtilPlayer;
import com.fumbbl.ffb.server.util.UtilSkillBehaviours;

import java.io.File;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.util.List;

/**
 * Debugging aid (R6.1e): replay a tape up to command n and print how the block dice against the
 * player on a square come about -- the acting player's strength with modifiers, its block strength
 * with assists, the additional assists, the defender's, and findNrOfBlockDice.
 * Usage: {@code TapeBlockProbe <tape folder> <n> <x> <y>}.
 */
public final class TapeBlockProbe {

    private TapeBlockProbe() {
    }

    public static void main(String[] args) throws Exception {
        File dir = new File(args[0]);
        int stopAt = Integer.parseInt(args[1]);
        FieldCoordinate square = new FieldCoordinate(Integer.parseInt(args[2]), Integer.parseInt(args[3]));
        HeadlessFantasyFootballServer server = new HeadlessFantasyFootballServer();
        GameState gameState = new GameState(server);
        gameState.initFrom(gameState.getGame().getRules(),
            JsonValue.readFrom(new String(Files.readAllBytes(new File(dir, "init.json").toPath()), StandardCharsets.UTF_8)));
        Game game = gameState.getGame();
        UtilSkillBehaviours.registerBehaviours(game, server.getDebugLog());
        server.getFortuna().setDelegate(new TapeReplay.TapeDice(new File(dir, "dice.tape"), 0));
        NetCommandFactory factory = new NetCommandFactory(server);
        List<String> lines = Files.readAllLines(new File(dir, "commands.jsonl").toPath(), StandardCharsets.UTF_8);
        for (int i = 0; i < stopAt; i++) {
            JsonObject entry = JsonValue.readFrom(lines.get(i)).asObject();
            MatchRunner.injectForTeam(gameState, (ClientCommand) factory.forJsonValue(game.getRules(), entry.get("cmd")),
                entry.get("home").asBoolean());
            game = gameState.getGame();
        }
        Player<?> attacker = game.getActingPlayer().getPlayer();
        Player<?> defender = game.getFieldModel().getPlayer(square);
        RollMechanic mechanic = (RollMechanic) game.getFactory(FactoryType.Factory.MECHANIC).forName(Mechanic.Type.ROLL.name());
        int defenderStrength = defender.getStrengthWithModifiers();
        System.out.println("attacker " + attacker.getId() + " strengthWithModifiers " + attacker.getStrengthWithModifiers()
            + " actingStrength " + game.getActingPlayer().getStrength()
            + " base " + mechanic.getAttackerBaseStrength(game, attacker, defender, false)
            + " blockStrength " + ServerUtilPlayer.findBlockStrength(game, attacker, attacker.getStrengthWithModifiers(), defender, false)
            + " total " + mechanic.getTotalAttackerStrength(gameState, attacker, defender, false, false, false, defenderStrength)
            + " additionalAssists " + gameState.getAdditionalAssist(game.getActingTeam().getId()));
        System.out.println("defender " + defender.getId() + " strengthWithModifiers " + defenderStrength
            + " blockStrength " + ServerUtilPlayer.findBlockStrength(game, defender, defenderStrength, attacker, false)
            + " dice " + ServerUtilBlock.findNrOfBlockDice(gameState, attacker, defender, false, false));
    }
}
