"""FINISH_BACKLOG R5.4c: Java step JSON samples for the initFrom round-trip test.

From FFB_GAMESTATE_DIR dumps (every line: activations and dialogs), each step's JSON (current
step and stack entries) is collected per edition and step id; up to --keep distinct samples are
kept, the ones with the most set values first (so a sample exercises non-default fields). The
result is merged into crates/ffb-engine/src/step/java_step_json_samples.json, which the test
`step_json_reads_back_the_java_json` reads: each sample decoded into the Rust step and encoded
again must give the sample back.

    python -I scripts/gen_step_json_samples.py <edition> <dump dir> [...] [--keep 3]
"""
import argparse
import glob
import json
import os

OUT = os.path.join(os.path.dirname(__file__), "..", "crates", "ffb-engine", "src", "step", "java_step_json_samples.json")


def richness(v):
    if v is None or v is False or v == 0 or v == [] or v == {} or v == "":
        return 0
    if isinstance(v, dict):
        return sum(richness(x) for x in v.values()) + 1
    if isinstance(v, list):
        return sum(richness(x) for x in v) + 1
    return 1


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("edition")
    ap.add_argument("dirs", nargs="+")
    ap.add_argument("--keep", type=int, default=3)
    args = ap.parse_args()
    found = {}
    for d in args.dirs:
        for path in glob.glob(os.path.join(d, "seed_*_java_gamestate.jsonl")):
            with open(path, encoding="utf-8") as f:
                for line in f:
                    gs = json.loads(line)["gameState"]
                    steps = list((gs.get("stepStack") or {}).get("steps") or [])
                    if gs.get("currentStep"):
                        steps.append(gs["currentStep"])
                    for s in steps:
                        found.setdefault(s["stepId"], {})[json.dumps(s, sort_keys=True)] = s
    data = {}
    if os.path.exists(OUT):
        with open(OUT, encoding="utf-8") as f:
            data = json.load(f)
    table = data.setdefault(args.edition, {})
    for sid, samples in found.items():
        pool = {json.dumps(s, sort_keys=True): s for s in table.get(sid, [])}
        pool.update(samples)
        ranked = sorted(pool.values(), key=lambda s: (-richness(s), json.dumps(s, sort_keys=True)))
        table[sid] = ranked[:args.keep]
    with open(OUT, "w", encoding="utf-8", newline="\n") as f:
        json.dump(data, f, indent=0, sort_keys=True)
        f.write("\n")
    print(f"{args.edition}: {len(table)} step ids, {sum(len(v) for v in table.values())} samples")


if __name__ == "__main__":
    main()
