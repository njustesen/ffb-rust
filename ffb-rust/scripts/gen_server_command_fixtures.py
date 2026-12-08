"""FINISH_BACKLOG R5.1: pick the committed Java server-command fixtures from a capture.

    python -I scripts/gen_server_command_fixtures.py <capture.jsonl> [<capture.jsonl> ...]

A capture comes from the parity harness's headless Java server with FFB_CAPTURE_SERVER_JSON=<file>
(ffb-ai ServerCommandSink). Lines are taken greedily while they add a report kind, a model-change
kind or a command kind not seen yet, so the fixture covers every kind the capture has in few
lines. Writes crates/ffb-protocol/src/commands/java_server_command_fixtures.jsonl.
"""
import json
import os
import sys

REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(REPO, "crates", "ffb-protocol", "src", "commands", "java_server_command_fixtures.jsonl")


def kinds(command):
    found = {"cmd:" + command.get("netCommandId", "?")}
    for report in (command.get("reportList") or {}).get("reports", []):
        found.add("report:" + str(report.get("reportId")))
    for change in (command.get("modelChangeList") or {}).get("modelChangeArray", []):
        found.add("change:" + str(change.get("modelChangeId")))
    if command.get("animation"):
        found.add("animation:" + str(command["animation"].get("animationType")))
    return found


seen, picked = set(), []
for path in sys.argv[1:]:
    for line in open(path, encoding="utf-8"):
        line = line.strip()
        if not line:
            continue
        new = kinds(json.loads(line)) - seen
        if new:
            seen |= new
            picked.append(line)
with open(OUT, "w", encoding="utf-8", newline="\n") as f:
    f.write("\n".join(picked) + "\n")
print(f"{len(picked)} lines cover {len(seen)} kinds -> {OUT}")
