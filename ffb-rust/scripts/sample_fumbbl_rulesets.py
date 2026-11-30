"""Stratified sample of FUMBBL replay ids to estimate the ruleset mix over the site's history.

One replay per stratum of the id range, downloaded with the harness's FumbblReplayDownloader
(--rules ALL). >= 10 s between every contact with fumbbl.com, one at a time. A missing id is
retried once on a neighbour. Prints id, ruleset, start year and command count only (the replays
and their metadata hold coach and team names: they stay in the output folder, outside git).
"""
import json
import os
import subprocess
import sys
import time

# the downloader compiled from the current source first: the frozen jar's copy has no --rules ALL
JAR = "D:/ffb_replays/dl_classes" + os.pathsep + "D:/ffb_replays/ffb-ai-replay.jar"
MAIN = "com.fumbbl.ffb.ai.simulation.FumbblReplayDownloader"
OUT = "D:/ffb_replays/sample_strata"
MAX_ID, STRATA, DELAY = 1_966_000, int(sys.argv[1]) if len(sys.argv) > 1 else 120, 10.5

os.makedirs(OUT, exist_ok=True)
log = os.path.join(OUT, "sample_v2.jsonl")
done = set()
if os.path.exists(log):
    with open(log) as f:
        done = {json.loads(line)["stratum"] for line in f}
last = [0.0]


def fetch(rid):
    wait = DELAY - (time.time() - last[0])
    if wait > 0:
        time.sleep(wait)
    last[0] = time.time()
    path = os.path.join(OUT, f"{rid}.ffbr")
    try:
        p = subprocess.run(["java", "-cp", JAR, MAIN, str(rid), path, "--rules", "ALL"], capture_output=True,
                           text=True, timeout=300)
    except subprocess.TimeoutExpired:
        return 99, None
    meta = None
    for line in p.stdout.splitlines():
        if line.strip().startswith("{"):
            try:
                meta = json.loads(line)
            except ValueError:
                pass
    return p.returncode, meta


for s in range(STRATA):
    if s in done:
        continue
    width = MAX_ID / STRATA
    rid = int((s + 0.5) * width)
    row = {"stratum": s, "tries": []}
    for attempt in range(2):
        code, meta = fetch(rid + attempt * 7)
        row["tries"].append([rid + attempt * 7, code])
        if code == 3:
            print("the server refused the connection: stopping", flush=True)
            sys.exit(3)
        if code == 0 and meta:
            row.update(id=meta["id"], rules=meta.get("rules"), started=str(meta.get("started"))[:10],
                       commands=meta.get("commands"))
            break
    with open(log, "a") as f:
        f.write(json.dumps(row) + "\n")
    print(s, row.get("id", row["tries"]), row.get("rules"), row.get("started", "")[:4], row.get("commands"), flush=True)
print("done")
