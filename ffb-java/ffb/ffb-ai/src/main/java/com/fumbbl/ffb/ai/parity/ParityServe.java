package com.fumbbl.ffb.ai.parity;

import com.eclipsesource.json.Json;
import com.eclipsesource.json.JsonObject;
import com.eclipsesource.json.JsonValue;

import java.io.BufferedReader;
import java.io.ByteArrayOutputStream;
import java.io.InputStreamReader;
import java.io.OutputStream;
import java.io.PrintStream;
import java.net.InetAddress;
import java.net.ServerSocket;
import java.net.Socket;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/**
 * FINISH_BACKLOG S1: one JVM that plays cell after cell. About 80 % of a 2-seed cell used to be
 * JVM start, fat-jar class loading and the factories' reflection; a suite worker now starts this
 * server once and every ffb-parity cell sends its batch here (`FFB_JAVA_SERVER=<port>`).
 *
 * Protocol, one connection per cell on 127.0.0.1:
 *   request  one line of JSON: {"args": [the ParityRunner arguments], "env": {"FFB_*": "..."}}
 *   response lines "O <text>" (the batch's System.out), "E <text>" (System.err), then
 *            "DONE <rc>" (0 = the batch returned, 1 = it threw; the message follows as E lines).
 * The batch runs exactly as `ParityRunner.main` runs it in a fresh JVM: same arguments, the
 * request's FFB_* variables in place of the JVM's own (ParityEnv), a new server per batch. One
 * request at a time; a request's System.exit ends the server (the client then starts a JVM of
 * its own, as before).
 */
public final class ParityServe {

    private ParityServe() {
    }

    /**
     * @param portFile when set, the bound port is written there (atomically, via a temp file) for
     *                 the ffb-parity process that started this server (`FFB_JAVA_SERVE_DIR`)
     * @param idleMs   when above 0, the server exits after that long without a request, so a
     *                 finished suite leaves no JVM behind
     */
    static void serve(int port, String portFile, long idleMs) throws Exception {
        try (ServerSocket server = new ServerSocket(port, 4, InetAddress.getLoopbackAddress())) {
            System.out.println("PARITY_SERVE_PORT " + server.getLocalPort());
            System.out.flush();
            if (portFile != null) {
                java.nio.file.Path target = java.nio.file.Paths.get(portFile);
                java.nio.file.Path tmp = java.nio.file.Paths.get(portFile + ".tmp");
                java.nio.file.Files.write(tmp, Integer.toString(server.getLocalPort()).getBytes(StandardCharsets.UTF_8));
                java.nio.file.Files.move(tmp, target, java.nio.file.StandardCopyOption.REPLACE_EXISTING);
            }
            if (idleMs > 0) {
                server.setSoTimeout((int) Math.min(idleMs, Integer.MAX_VALUE));
            }
            PrintStream realOut = System.out;
            PrintStream realErr = System.err;
            while (true) {
                Socket socket;
                try {
                    socket = server.accept();
                } catch (java.net.SocketTimeoutException idle) {
                    realErr.println("PARITY_SERVE idle for " + idleMs + " ms, exiting");
                    if (portFile != null) {
                        java.nio.file.Files.deleteIfExists(java.nio.file.Paths.get(portFile));
                    }
                    return;
                }
                try (Socket s = socket) {
                    handle(s, realOut, realErr);
                } catch (Exception e) {
                    realErr.println("PARITY_SERVE connection failed: " + e);
                }
            }
        }
    }

    private static void handle(Socket socket, PrintStream realOut, PrintStream realErr) throws Exception {
        BufferedReader in = new BufferedReader(new InputStreamReader(socket.getInputStream(), StandardCharsets.UTF_8));
        String line = in.readLine();
        if (line == null) {
            return;
        }
        JsonObject request = Json.parse(line).asObject();
        List<String> args = new ArrayList<>();
        for (JsonValue v : request.get("args").asArray()) {
            args.add(v.asString());
        }
        Map<String, String> env = new HashMap<>();
        JsonValue envValue = request.get("env");
        if (envValue != null) {
            for (JsonObject.Member m : envValue.asObject()) {
                env.put(m.getName(), m.getValue().asString());
            }
        }
        OutputStream sink = socket.getOutputStream();
        LinePrefixStream outStream = new LinePrefixStream(sink, "O ");
        LinePrefixStream errStream = new LinePrefixStream(sink, "E ");
        PrintStream out = new PrintStream(outStream, true, "UTF-8");
        PrintStream err = new PrintStream(errStream, true, "UTF-8");
        int rc = 0;
        ParityEnv.setRequest(env);
        System.setOut(out);
        System.setErr(err);
        try {
            ParityRunner.runBatch(args.toArray(new String[0]));
        } catch (Throwable t) {
            rc = 1;
            t.printStackTrace(err);
        } finally {
            out.flush();
            err.flush();
            outStream.flushRest();
            errStream.flushRest();
            System.setOut(realOut);
            System.setErr(realErr);
            ParityEnv.setRequest(null);
        }
        synchronized (sink) {
            sink.write(("DONE " + rc + "\n").getBytes(StandardCharsets.UTF_8));
            sink.flush();
        }
    }

    /** Writes whole lines to the shared socket stream, each with a prefix. */
    private static final class LinePrefixStream extends OutputStream {
        private final OutputStream target;
        private final byte[] prefix;
        private final ByteArrayOutputStream line = new ByteArrayOutputStream();

        LinePrefixStream(OutputStream target, String prefix) {
            this.target = target;
            this.prefix = prefix.getBytes(StandardCharsets.UTF_8);
        }

        @Override
        public void write(int b) throws java.io.IOException {
            if (b == '\n') {
                emit();
            } else if (b != '\r') {
                line.write(b);
            }
        }

        private void emit() throws java.io.IOException {
            synchronized (target) {
                target.write(prefix);
                line.writeTo(target);
                target.write('\n');
            }
            line.reset();
        }

        void flushRest() throws java.io.IOException {
            if (line.size() > 0) {
                emit();
            }
            synchronized (target) {
                target.flush();
            }
        }
    }
}
