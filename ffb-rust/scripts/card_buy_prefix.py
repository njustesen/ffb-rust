"""R3.5e: per seed, check the report streams agree up to and including the last cardsBought report.

The bb2016 card draw cannot match Java (its deck is in identity-hash order, docs/JAVA_DEFECTS.md
JD-003), so a card-buying gate (FFB_BUY_CARDS=1 with FFB_INDUCEMENT_CASH) is red after the draw by
construction; what must agree is everything up to the purchase: the dice, the cost, the card type
and the cardsBought reports. "OK" = the first report difference comes after the last cardsBought.

usage: python -I scripts/card_buy_prefix.py <gate root holding seed_*_java_reports.jsonl>
"""
import glob
import json
import sys

KEYS = ("reportId", "nrOfCards", "gold", "weatherRoll", "roll", "rolls")


def norm(e):
    return tuple((k, json.dumps(e.get(k), sort_keys=True)) for k in KEYS if k in e)


for jpath in sorted(glob.glob(sys.argv[1] + "/**/seed_*_java_reports.jsonl", recursive=True)):
    rpath = jpath.replace("_java_reports", "_rust_reports")
    J = [json.loads(l) for l in open(jpath, encoding="utf-8")]
    R = [json.loads(l) for l in open(rpath, encoding="utf-8")]
    last = max((i for i, e in enumerate(J) if e.get("reportId") == "cardsBought"), default=-1)
    first_diff = next((i for i, (a, b) in enumerate(zip(J, R)) if norm(a) != norm(b)), None)
    bought = [e.get("nrOfCards") for e in J if e.get("reportId") == "cardsBought"]
    ok = last >= 0 and (first_diff is None or first_diff > last)
    print(jpath.split("seed_")[1][:7], "cardsBought", bought, "last", last, "firstdiff", first_diff, "OK" if ok else "BAD")
