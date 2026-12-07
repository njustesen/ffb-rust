package com.fumbbl.ffb.ai.simulation;

import com.fumbbl.ffb.RulesCollection;
import com.fumbbl.ffb.TeamSetup;
import com.fumbbl.ffb.TurnMode;
import com.fumbbl.ffb.Weather;
import com.fumbbl.ffb.factory.GameOptionFactory;
import com.fumbbl.ffb.option.GameOptionId;
import com.fumbbl.ffb.option.GameOptionString;
import com.fumbbl.ffb.model.Game;
import com.fumbbl.ffb.model.Team;
import com.fumbbl.ffb.server.GameState;
import com.fumbbl.ffb.server.RosterCache;
import com.fumbbl.ffb.server.TeamCache;
import com.fumbbl.ffb.FactoryType;
import com.fumbbl.ffb.server.factory.SequenceGeneratorFactory;
import com.fumbbl.ffb.server.step.generator.SequenceGenerator;
import com.fumbbl.ffb.server.step.generator.StartGame;
import com.fumbbl.ffb.server.util.UtilServerStartGame;
import com.fumbbl.ffb.server.util.UtilSkillBehaviours;
import com.fumbbl.ffb.util.UtilTeamValue;
import com.fumbbl.ffb.xml.XmlHandler;

import org.xml.sax.InputSource;

import java.io.File;
import java.io.IOException;

/**
 * Factory that creates a fully-initialized {@link GameState} ready for
 * headless simulation — no database, no WebSocket, no Swing.
 *
 * <p>Initialization order mirrors {@code ServerCommandHandlerJoinApproved}
 * (STANDALONE path): options → rules → skill behaviours → teams → StartGame sequence.
 */
public class HeadlessGameSetup {

    /**
     * Create a fresh {@link GameState} with two loaded teams and the StartGame
     * step sequence pushed onto the stack.  Call
     * {@link com.fumbbl.ffb.server.GameState#handleCommand} with a
     * {@code ClientCommandStartGame} to boot the simulation.
     *
     * @param server      pre-constructed headless server (may be reused across games)
     * @param homeTeamId  team ID for the home side (e.g. {@code "teamLizardmanKalimar"})
     * @param awayTeamId  team ID for the away side
     * @param serverDir   root of the {@code ffb-server} module (for {@code rosters/} and {@code teams/})
     */
    public static GameState create(
            HeadlessFantasyFootballServer server,
            String homeTeamId,
            String awayTeamId,
            File serverDir) throws IOException {
        return create(server, homeTeamId, awayTeamId, serverDir, null);
    }

    /**
     * Variant with an explicit ruleset override (e.g. {@code "BB2016"}).
     * {@code addDefaultGameOptions} hardcodes RULESVERSION=BB2025; the override is applied
     * after it and BEFORE {@code initRulesDependentMembers()}/{@code initializeRules()},
     * which is the point where the ruleset takes effect. {@code null} keeps BB2025.
     */
    public static GameState create(
            HeadlessFantasyFootballServer server,
            String homeTeamId,
            String awayTeamId,
            File serverDir,
            String ruleset) throws IOException {

        GameState gameState = new GameState(server);

        // 1. Default game options (BB2025 ruleset, etc.)
        UtilServerStartGame.addDefaultGameOptions(gameState);
        if (ruleset != null) {
            GameOptionFactory optionFactory = new GameOptionFactory();
            GameOptionString ruleSet = (GameOptionString) optionFactory.createGameOption(GameOptionId.RULESVERSION);
            ruleSet.setValue(RulesCollection.Rules.valueOf(ruleset).name());
            gameState.getGame().getOptions().addOption(ruleSet);
        }
        // §Q3.1: FFB_OVERTIME switches OVERTIME on (UtilServerStartGame's addOption line for it is
        // commented out); the Rust parity runner reads the same variable.
        if (com.fumbbl.ffb.ai.parity.ParityEnv.get("FFB_OVERTIME") != null) {
            GameOptionFactory otFactory = new GameOptionFactory();
            com.fumbbl.ffb.option.GameOptionBoolean overtime =
                (com.fumbbl.ffb.option.GameOptionBoolean) otFactory.createGameOption(GameOptionId.OVERTIME);
            overtime.setValue(true);
            gameState.getGame().getOptions().addOption(overtime);
        }
        // FFB_GOLDEN_GOAL: OVERTIME_GOLDEN_GOAL on (first half-3 touchdown ends the game); the Rust
        // parity runner reads the same variable.
        if (com.fumbbl.ffb.ai.parity.ParityEnv.get("FFB_GOLDEN_GOAL") != null) {
            GameOptionFactory ggFactory = new GameOptionFactory();
            com.fumbbl.ffb.option.GameOptionBoolean goldenGoal =
                (com.fumbbl.ffb.option.GameOptionBoolean) ggFactory.createGameOption(GameOptionId.OVERTIME_GOLDEN_GOAL);
            goldenGoal.setValue(true);
            gameState.getGame().getOptions().addOption(goldenGoal);
        }
        // §Q2.8 FFB_INDUCEMENT_CASH=<gold>: FREE_INDUCEMENT_CASH for both teams (parallel inducement
        // phase even on equal CTV); the Rust parity runner reads the same variable.
        String inducementCash = com.fumbbl.ffb.ai.parity.ParityEnv.get("FFB_INDUCEMENT_CASH");
        if (inducementCash != null) {
            GameOptionFactory icFactory = new GameOptionFactory();
            com.fumbbl.ffb.option.GameOptionInt cash =
                (com.fumbbl.ffb.option.GameOptionInt) icFactory.createGameOption(GameOptionId.FREE_INDUCEMENT_CASH);
            cash.setValue(Integer.parseInt(inducementCash.trim()));
            gameState.getGame().getOptions().addOption(cash);
        }

        // R3.6a FFB_GAME_OPTIONS=<name>=<value>,...: any game option by its GameOptionId name (the
        // options suite, R3.6 / R3.8); unknown names are skipped. The Rust parity runner reads the
        // same variable (game_option_overrides).
        String gameOptions = com.fumbbl.ffb.ai.parity.ParityEnv.get("FFB_GAME_OPTIONS");
        if (gameOptions != null) {
            com.fumbbl.ffb.factory.GameOptionIdFactory idFactory = new com.fumbbl.ffb.factory.GameOptionIdFactory();
            GameOptionFactory optionFactory = new GameOptionFactory();
            for (String entry : gameOptions.split(",")) {
                String[] kv = entry.split("=", 2);
                if (kv.length < 2) {
                    continue;
                }
                GameOptionId id = idFactory.forName(kv[0].trim());
                if (id == null) {
                    continue;
                }
                com.fumbbl.ffb.option.IGameOption option = optionFactory.createGameOption(id);
                if (option == null) {
                    continue;
                }
                option.setValue(kv[1].trim());
                gameState.getGame().getOptions().addOption(option);
            }
        }

        // 2. Initialize rule-dependent members and rules
        Game game = gameState.getGame();
        game.setHomePlaying(true);
        game.setTurnMode(TurnMode.START_GAME);
        game.setTesting(true);   // skips replay-save in StepEndGame
        game.getFieldModel().setWeather(Weather.NICE);
        gameState.initRulesDependentMembers();
        game.initializeRules();
        UtilSkillBehaviours.registerBehaviours(game, server.getDebugLog());

        // 3. Load teams and rosters from XML (no DB)
        TeamCache teamCache = new TeamCache();
        teamCache.init(new File(serverDir, "teams"), server);
        RosterCache rosterCache = new RosterCache();
        rosterCache.init(new File(serverDir, "rosters"));

        Team homeTeam = teamCache.getTeamById(homeTeamId, game);
        homeTeam.updateRoster(rosterCache.getRosterForTeam(homeTeam, game), game.getRules());
        homeTeam.setTeamValue(UtilTeamValue.findTeamValue(homeTeam));

        Team awayTeam = teamCache.getTeamById(awayTeamId, game);
        awayTeam.updateRoster(rosterCache.getRosterForTeam(awayTeam, game), game.getRules());
        awayTeam.setTeamValue(UtilTeamValue.findTeamValue(awayTeam));

        // 5. Register teams on the game (sets game.fTeamHome / fTeamAway)
        server.getGameCache().addTeamToGame(gameState, homeTeam, true);
        server.getGameCache().addTeamToGame(gameState, awayTeam, false);

        // R3.5d FFB_CARDS=<home cards>;<away cards>: the named cards (CardFactory.forName, comma-
        // separated) are available to that team before the start sequence, so card play is gated
        // on fixed hands (JD-003). Unknown names and rulesets without cards add nothing; the Rust
        // parity runner (fixed_card_hands) reads the same variable.
        String cardSpec = com.fumbbl.ffb.ai.parity.ParityEnv.get("FFB_CARDS");
        // (BB2025 has no Cards: CardFactory.forName would throw; ruleset null = BB2025.)
        if (cardSpec != null && ruleset != null && !"BB2025".equals(ruleset)) {
            com.fumbbl.ffb.factory.CardFactory cardFactory = game.getFactory(FactoryType.Factory.CARD);
            String[] parts = cardSpec.split(";", 2);
            for (int side = 0; side < parts.length; side++) {
                com.fumbbl.ffb.model.InducementSet set = (side == 0)
                    ? game.getTurnDataHome().getInducementSet() : game.getTurnDataAway().getInducementSet();
                for (String name : parts[side].split(",")) {
                    if (name.trim().isEmpty()) {
                        continue;
                    }
                    com.fumbbl.ffb.inducement.Card card = cardFactory.forName(name.trim());
                    if (card != null) {
                        set.addAvailableCard(card);
                    }
                }
            }
        }

        // 6. Push StartGame sequence directly (bypassing ownership checks and DB
        //    marker loading that UtilServerStartGame.startGame() would otherwise do)
        SequenceGeneratorFactory seqFactory = game.getFactory(FactoryType.Factory.SEQUENCE_GENERATOR);
        ((StartGame) seqFactory.forName(SequenceGenerator.Type.StartGame.name()))
            .pushSequence(new SequenceGenerator.SequenceParams(gameState));

        return gameState;
    }

    /**
     * Parse a team setup XML file into a {@link TeamSetup}.
     *
     * @param game      any {@link Game} whose rules are initialized (used for XML context)
     * @param setupFile the XML file, e.g. {@code ffb-server/setups/setup_lizardman_Kalimar.xml}
     */
    public static TeamSetup loadTeamSetup(Game game, File setupFile) {
        TeamSetup setup = new TeamSetup();
        XmlHandler.parse(game, new InputSource(setupFile.toURI().toString()), setup);
        return setup;
    }
}
