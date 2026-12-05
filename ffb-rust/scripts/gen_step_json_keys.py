"""FINISH_BACKLOG R5.4b: the JSON keys Java writes for each step id, from FFB_GAMESTATE_DIR dumps.

For every step (current step and stack entries) of every line of the Java dumps, the keys of its
JSON are collected per edition and step id: `always` = the keys present in every instance (the
step class's unconditional `addTo` calls), `sometimes` = the keys present in some (written only when
non-null: Boolean options, contexts, injury results). The result is merged into
crates/ffb-engine/src/step/java_step_json_keys.json, which the test
`step_json_writes_the_java_keys` reads: a Rust step built by `make_step_for` must write every
`always` key and no key outside `always` + `sometimes`.

    python -I scripts/gen_step_json_keys.py <edition> <dump dir> [...]
"""
import glob
import json
import os
import sys

OUT = os.path.join(os.path.dirname(__file__), "..", "crates", "ffb-engine", "src", "step", "java_step_json_keys.json")


def main():
    edition, dirs = sys.argv[1], sys.argv[2:]
    seen = {}
    for d in dirs:
        for path in glob.glob(os.path.join(d, "seed_*_java_gamestate.jsonl")):
            with open(path, encoding="utf-8") as f:
                for line in f:
                    gs = json.loads(line)["gameState"]
                    steps = list((gs.get("stepStack") or {}).get("steps") or [])
                    if gs.get("currentStep"):
                        steps.append(gs["currentStep"])
                    for s in steps:
                        keys = set(s) - {"stepId", "label", "stepResult"}
                        entry = seen.setdefault(s["stepId"], [None, set()])
                        entry[0] = keys if entry[0] is None else entry[0] & keys
                        entry[1] |= keys
    data = {}
    if os.path.exists(OUT):
        with open(OUT, encoding="utf-8") as f:
            data = json.load(f)
    table = data.setdefault(edition, {})
    for sid, (always, union) in seen.items():
        old = table.get(sid)
        if old:
            always &= set(old["always"])
            union |= set(old["always"]) | set(old["sometimes"])
        table[sid] = {"always": sorted(always), "sometimes": sorted(union - always)}
    with open(OUT, "w", encoding="utf-8", newline="\n") as f:
        json.dump(data, f, indent=1, sort_keys=True)
        f.write("\n")
    print(f"{edition}: {len(table)} step ids in {os.path.normpath(OUT)}")


if __name__ == "__main__":
    main()
