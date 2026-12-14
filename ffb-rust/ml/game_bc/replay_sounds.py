"""Give a replay written by the Rust recorder the sound cues the Java server would have sent.

    python replay_sounds.py game.json game.sound.json

The Java server attaches one sound to a model-sync command (StepResult.setSound) and the client
plays it; the Rust recorder writes `"sound": null`. This fills the field from what the command
holds, by the Java rules:

    injury report          rip / injury / ko / fall by the resulting state   (UtilServerInjury)
    blockRoll report       block                                             (StepBlockRoll)
    foul report            foul                                              (StepFoul)
    pickUpRoll, successful pickup                                            (StepPickUp)
    catchRoll, successful  catch                                             (StepCatchScatterThrowIn)
    scatterBall report     bounce                                            (StepCatchScatterThrowIn)
    selectBlitzTarget      click                                             (StepSelectBlitzTarget)
    turnEnd report         touchdown on a score, whistle at the end of a half, else ding (StepEndTurn)
    acting player moves    dodge if a dodge roll follows, else step          (StepMove, StepFollowup)

Two cues come from client animations that the recorder does not write either: kick at the kick-off
scatter and throw at a pass roll. Java sends the touchdown cheer as a command of its own next to
the whistle; a command holds one sound, so the cheer is kept. Spectator sounds are not rebuilt.
The number of commands does not change, so replay positions stay valid.
"""
from __future__ import annotations

import collections
import json
import sys

INJURY = {8: "rip", 7: "injury", 6: "injury", 5: "ko"}


def sounds(commands: list[dict]) -> list[str | None]:
    out, acting = [], None
    for i, c in enumerate(commands):
        reports = {r["reportId"]: r for r in c.get("reportList", {}).get("reports", [])}
        changes = c.get("modelChangeList", {}).get("modelChangeArray", [])
        moved = False
        for m in changes:
            if m["modelChangeId"] == "actingPlayerSetPlayerId":
                acting = m["modelChangeValue"]
            elif m["modelChangeId"] == "fieldModelSetPlayerCoordinate" and acting and m["modelChangeKey"] == acting:
                moved = True
        ids = {m["modelChangeId"] for m in changes}
        s = None
        if "injury" in reports:
            s = INJURY.get(reports["injury"].get("injury", 0) & 0xFF, "fall")
        elif "blockRoll" in reports:
            s = "block"
        elif "foul" in reports:
            s = "foul"
        elif reports.get("pickUpRoll", {}).get("successful"):
            s = "pickup"
        elif reports.get("catchRoll", {}).get("successful"):
            s = "catch"
        elif "passRoll" in reports:
            s = "throw"
        elif "kickoffScatter" in reports:
            s = "kick"
        elif "scatterBall" in reports:
            s = "bounce"
        elif "selectBlitzTarget" in reports:
            s = "click"
        elif "turnEnd" in reports:
            s = "touchdown" if "teamResultSetScore" in ids else "whistle" if "gameSetHalf" in ids or "startHalf" in reports else "ding"
        elif moved:
            nxt = commands[i + 1].get("reportList", {}).get("reports", []) if i + 1 < len(commands) else []
            dodge = "dodgeRoll" in reports or any(r["reportId"] == "dodgeRoll" for r in nxt)
            s = "dodge" if dodge else "step"
        out.append(s)
    return out


def main():
    src, dst = sys.argv[1], sys.argv[2]
    with open(src) as f:
        doc = json.load(f)
    commands = [c for c in doc["commands"] if c.get("netCommandId") == "serverModelSync"]
    for c, s in zip(commands, sounds(commands)):
        if c.get("sound") is None:
            c["sound"] = s
    with open(dst, "w") as f:
        json.dump(doc, f, separators=(",", ":"))
    print(dst, dict(collections.Counter(c["sound"] for c in commands if c.get("sound")).most_common()))


if __name__ == "__main__":
    main()
