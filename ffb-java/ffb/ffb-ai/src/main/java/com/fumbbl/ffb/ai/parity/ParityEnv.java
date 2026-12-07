package com.fumbbl.ffb.ai.parity;

import java.util.Map;

/**
 * The harness's view of its `FFB_*` environment (FINISH_BACKLOG S1). In a one-shot run it is the
 * process environment. In `--serve` mode one JVM plays cell after cell, and each request carries
 * the `FFB_*` variables of the ffb-parity process that sent it (stars, coverage bias, cards, dump
 * dirs, ...): those replace the JVM's own `FFB_*` variables for the length of that request, so a
 * cell sees exactly what a fresh JVM started by that process would have seen.
 *
 * Only the harness (ffb-ai) reads through here; the engine's own `System.getenv` reads are debug
 * traces (FFB_TRACE, FFB_ET_TRACE) that suite runs never set.
 */
public final class ParityEnv {

    /** The request's FFB_* variables while a `--serve` request runs, else null. */
    private static volatile Map<String, String> request;

    private ParityEnv() {
    }

    /** `System.getenv(name)`, or the running request's value when one is set (absent = null). */
    public static String get(String name) {
        Map<String, String> r = request;
        if (r != null && name.startsWith("FFB_")) {
            return r.get(name);
        }
        return System.getenv(name);
    }

    /** Sets the request environment (null ends it). */
    static void setRequest(Map<String, String> env) {
        request = env;
    }
}
