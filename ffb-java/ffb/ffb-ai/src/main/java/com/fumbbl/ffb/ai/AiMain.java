package com.fumbbl.ffb.ai;

import com.fumbbl.ffb.ai.client.AiClient;
import com.fumbbl.ffb.ai.mcts.BbMctsSearch;
import com.fumbbl.ffb.ai.simulation.HeadlessFantasyFootballServer;
import com.fumbbl.ffb.ai.simulation.MatchRunner;
import com.fumbbl.ffb.client.ClientParameters;

/**
 * Entry point for the FFB AI agent.
 *
 * Usage:
 *   java -cp ... com.fumbbl.ffb.ai.AiMain [options]
 *
 * Options:
 *   -coach       &lt;name&gt;   Coach name (default: BattleLore)
 *   -password    &lt;pwd&gt;   Password in plain text (default: test)
 *   -server      &lt;host&gt;  Server host (default: localhost)
 *   -port        &lt;port&gt;  Server port (default: 22227)
 *   -home                 If present, create the game; otherwise join existing
 *   -mcts-budget &lt;N&gt;     Enable MCTS with N rollout iterations per activation
 *   -nosound              Play no sound (the sound setting reads "off")
 *   -gameId      &lt;id&gt;    Join the game with this id (resume, or the game to spectate)
 *   -spectator            Join as a spectator instead of a player
 *   -replay               Replay the game -gameId names (watch only)
 *   -talk        &lt;text&gt;  Send this chat line once the game has started (e.g. /option turntime 1)
 */
public class AiMain {

    public static void main(String[] args) {
        String coach = "BattleLore";
        String password = "test";
        String server = "localhost";
        int port = 22227;
        boolean home = false;
        boolean useRandom = false;
        String teamId = null;
        String teamName = null;
        int mctsBudget = 0;
        String gameId = null;
        boolean spectator = false;
        boolean replay = false;

        for (int i = 0; i < args.length; i++) {
            switch (args[i]) {
                case "-coach":
                    coach = args[++i];
                    break;
                case "-password":
                    password = args[++i];
                    break;
                case "-server":
                    server = args[++i];
                    break;
                case "-port":
                    port = Integer.parseInt(args[++i]);
                    break;
                case "-home":
                    home = true;
                    break;
                case "-random":
                    useRandom = true;
                    break;
                case "-teamId":
                    teamId = args[++i];
                    break;
                case "-teamName":
                    teamName = args[++i];
                    break;
                case "-mcts-budget":
                    mctsBudget = Integer.parseInt(args[++i]);
                    break;
                case "-nosound":
                    AiClient.setMuted(true);
                    break;
                case "-gameId":
                    gameId = args[++i];
                    break;
                case "-spectator":
                    spectator = true;
                    break;
                case "-replay":
                    replay = true;
                    break;
                case "-talk":
                    AiClient.setTalkOnStart(args[++i]);
                    break;
                default:
                    System.err.println("Unknown argument: " + args[i]);
                    break;
            }
        }

        // Build client args; include team if provided so LoginLogicModule includes it in the join.
        java.util.List<String> clientArgList = new java.util.ArrayList<>(java.util.Arrays.asList(
            replay ? "-replay" : spectator ? "-spectator" : "-player",
            "-coach", coach,
            "-server", server,
            "-port", String.valueOf(port)
        ));
        if (gameId != null) {
            // A game by its id: a resumed game (the server loads it from its database) or the
            // game a spectator watches.
            clientArgList.add("-gameId");
            clientArgList.add(gameId);
        }
        if (teamId != null) {
            clientArgList.add("-teamId");
            clientArgList.add(teamId);
        }
        if (teamName != null) {
            clientArgList.add("-teamName");
            clientArgList.add(teamName);
        }
        String[] clientArgs = clientArgList.toArray(new String[0]);

        ClientParameters parameters = ClientParameters.createValidParams(clientArgs);
        if (parameters == null) {
            System.err.println("Invalid client parameters.");
            System.err.println(ClientParameters.USAGE);
            System.exit(1);
        }

        // Build MCTS agent if requested.
        BbMctsSearch mctsSearch = null;
        if (mctsBudget > 0) {
            HeadlessFantasyFootballServer rolloutServer = new HeadlessFantasyFootballServer();
            MatchRunner rolloutRunner = new MatchRunner(null, null,
                MatchRunner.AgentMode.SCRIPTED_ARGMAX, MatchRunner.AgentMode.SCRIPTED_ARGMAX);
            mctsSearch = new BbMctsSearch(rolloutServer, rolloutRunner, mctsBudget);
            System.out.println("[AiMain] MCTS enabled: budget=" + mctsBudget);
        }

        try {
            AiClient client = new AiClient(parameters, password, home, useRandom, mctsSearch);
            client.startClient();
            // Block the main thread so the JVM does not exit
            synchronized (AiMain.class) {
                AiMain.class.wait();
            }
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
        } catch (Exception e) {
            e.printStackTrace(System.err);
            System.exit(1);
        }
    }
}
