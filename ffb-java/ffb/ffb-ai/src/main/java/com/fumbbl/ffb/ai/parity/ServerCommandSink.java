package com.fumbbl.ffb.ai.parity;

import com.eclipsesource.json.JsonValue;
import com.fumbbl.ffb.net.NetCommand;

import java.io.FileOutputStream;
import java.io.OutputStreamWriter;
import java.io.PrintWriter;
import java.nio.charset.StandardCharsets;
import java.util.HashMap;
import java.util.Map;

/**
 * FINISH_BACKLOG R5.1, the server half of the protocol fixtures: with FFB_CAPTURE_SERVER_JSON=&lt;file&gt;
 * the headless server appends the JSON of each server command it would send (NetCommand.toJsonValue,
 * exactly what ServerCommunication.send writes to the socket) to that file, one per line, at most
 * {@link #PER_KIND} per command kind. Read-only: nothing in the game changes.
 */
public final class ServerCommandSink {
    private static final int PER_KIND = 200;
    private static PrintWriter out;
    private static String openPath;
    private static final Map<String, Integer> counts = new HashMap<>();

    private ServerCommandSink() {}

    public static synchronized void record(NetCommand command) {
        String path = ParityEnv.get("FFB_CAPTURE_SERVER_JSON");
        if (path == null || path.isEmpty() || command == null) {
            return;
        }
        try {
            if (out == null || !path.equals(openPath)) {
                if (out != null) {
                    out.close();
                }
                out = new PrintWriter(new OutputStreamWriter(new FileOutputStream(path, true), StandardCharsets.UTF_8), true);
                openPath = path;
                counts.clear();
            }
            JsonValue json = command.toJsonValue();
            if (json == null) {
                return;
            }
            String kind = command.getId() != null ? command.getId().getName() : "?";
            int n = counts.getOrDefault(kind, 0);
            if (n >= PER_KIND) {
                return;
            }
            counts.put(kind, n + 1);
            out.println(json.toString());
        } catch (java.io.IOException e) {
            System.err.println("SERVER_CAPTURE write failed: " + e.getMessage());
        }
    }
}
