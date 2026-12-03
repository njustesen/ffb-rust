"""R4.3: is what each Java skill behaviour does to a step present on the Rust side?

    python -I scripts/check_skill_behaviours.py [--edition bb2020] [--all]

A Java `skillbehaviour/<edition>/XBehaviour.java` registers `StepModifier<StepY, ..>` hooks
that run inside step Y. Rust has a behaviour file for some (`skill_behaviour/<edition>/x_behaviour.rs`)
and carries the others inline in the step. So for every behaviour this compares what the Java
class publishes (step parameters), reports and injures with, and whether it rolls dice, against
the UNION of the Rust behaviour file (if any) and the Rust file(s) of the hooked step class in
that edition (`step/java_step_dispatch.tsv`).

Read from source, nothing is run. A key "only in Java" means: no Rust file that could hold this
behaviour mentions it. It is a worklist, not a verdict: a Rust port may reach the same effect
under another name (see ALIASES in check_step_parameters.py), and `--all` also lists behaviours
whose Rust side has no file of its own.
"""
import argparse
import importlib.util
import re
import sys
from collections import defaultdict
from pathlib import Path

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("csp", HERE / "check_step_parameters.py")
csp = importlib.util.module_from_spec(spec)
spec.loader.exec_module(csp)

ROOT = HERE.parent
JAVA_B = ROOT.parent / "ffb-java/ffb/ffb-server/src/main/java/com/fumbbl/ffb/server/skillbehaviour"
RUST_B = ROOT / "crates/ffb-engine/src/skill_behaviour"

# (behaviour class, kind, key) -> why it is not a difference / where it is tracked.
KNOWN = {
    ("PassBehaviour", "report", "REPORTMODIFIEDPASSRESULT"):
        "R4.3: the canAddStrengthToPass offer on a Hail Mary Pass (getModifyingSkill) is not ported; "
        "step_hail_mary_pass.rs says so at its two DEVIATION notes",
    ("PassBehaviour", "report", "REPORTSKILLUSE"):
        "R4.3: same thing, the ADD_STRENGTH_TO_ROLL report of the modifying skill on a bb2020 Hail Mary Pass",
    ("SwoopBehaviour", "publish", "CATCH_SCATTER_THROW_IN_MODE"): "R3.7: bb2016 Swoop, no roster fields it",
    ("SwoopBehaviour", "publish", "DROP_THROWN_PLAYER"): "R3.7: bb2016 Swoop",
    ("SwoopBehaviour", "publish", "END_TURN"): "R3.7: bb2016 Swoop",
    ("SwoopBehaviour", "publish", "INJURY_RESULT"): "R3.7: bb2016 Swoop",
    ("SwoopBehaviour", "publish", "THROW_IN_COORDINATE"): "R3.7: bb2016 Swoop",
    ("SwoopBehaviour", "report", "REPORTSWOOPPLAYER"): "R3.7: bb2016 Swoop",
    ("SwoopBehaviour", "injury", "INJURYTYPECROWDPUSH"): "R3.7: bb2016 Swoop",
    ("SwoopBehaviour", "injury", "INJURYTYPETTMHITPLAYER"): "R3.7: bb2016 Swoop",
}


def snake_file(name):
    return re.sub(r"(?<!^)(?=[A-Z])", "_", name).lower() + ".rs"


def java_side(path):
    text = csp.strip_comments(path.read_text(encoding="utf-8", errors="replace"))
    steps = set(re.findall(r"StepModifier\w*<\s*(?:[\w.]+\.)?(Step\w+)\s*,", text))
    publish = set()
    for m in re.finditer(r"\bpublishParameters?\s*\(", text):
        publish |= set(re.findall(r"StepParameterKey\.([A-Z][A-Z0-9_]+)", csp.call_body(text, m.end() - 1)))
    publish = {csp.ALIASES.get(k, k) for k in publish}
    reports = {x.upper() for x in re.findall(r"\bnew\s+(Report\w+)\s*\(", text)}
    injuries = {x.upper() for x in re.findall(r"\bnew\s+(InjuryType\w+)\s*\(", text)}
    rolls = bool(re.search(r"getDiceRoller\(\)|UtilServerInjury\.(handleInjury|dropPlayer|stunPlayer)\(", text))
    return steps, publish, reports, injuries, rolls


def rust_side(files):
    publish, reports, injuries, rolls = set(), set(), set(), False
    for f in files:
        _a, p = csp.rust_sets(f)
        r, i, _g = csp.rust_names(f)
        text = f.read_text(encoding="utf-8", errors="replace")
        publish |= p
        # a behaviour file publishes through its hook state: `state.published.push(StepParameter::X(..))`
        publish |= {csp.RUST_ALIASES.get(csp.snake(k), csp.snake(k))
                    for k in re.findall(r"StepParameter::(\w+)", csp.strip_comments(text.split("#[cfg(test)]")[0]))}
        reports |= {x.upper() for x in r} | {re.sub(r"BB20\d\d$", "", x.upper()) for x in r}
        injuries |= {x.upper() for x in i}
        injuries |= {x.upper().replace("_", "") for x in re.findall(r'"(\w+)"', text) if "njury" in x or x[:1].islower()}
        rolls = rolls or csp.rust_rolls(f)
    return publish, reports, injuries, rolls


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--edition")
    ap.add_argument("--all", action="store_true", help="also list behaviours with no Rust file of their own")
    a = ap.parse_args()

    by_class = defaultdict(list)  # (StepX, edition) -> [java rel path]
    for line in csp.TABLE.read_text(encoding="utf-8").splitlines():
        if not line.strip() or line.startswith("#"):
            continue
        _sid, _name, ed, rel = line.split("\t")
        by_class[(rel.split("/")[-1][:-5], ed)].append(rel)

    n = differ = no_file = 0
    totals = defaultdict(int)
    for pkg in sorted(p.name for p in JAVA_B.iterdir() if p.is_dir()):
        if a.edition and pkg != a.edition:
            continue
        editions = [pkg] if pkg.startswith("bb20") else ["bb2016", "bb2020", "bb2025"]
        for jf in sorted((JAVA_B / pkg).glob("*.java")):
            steps, jp, jr, ji, jroll = java_side(jf)
            if not steps:
                continue
            n += 1
            files = []
            own = RUST_B / pkg / snake_file(jf.stem)
            if own.exists():
                files.append(own)
            else:
                no_file += 1
                # Rust often serves an edition from another package's behaviour file (R4.3)
                for other in ("bb2025", "bb2020", "mixed", "bb2016"):
                    alt = RUST_B / other / snake_file(jf.stem)
                    if other != pkg and alt.exists():
                        files.append(alt)
            for step in sorted(steps):
                for ed in editions:
                    for rel in by_class.get((step, ed), []):
                        rf = csp.rust_file(rel)
                        if rf and rf not in files:
                            files.append(rf)
            rp, rr, ri, rroll = rust_side(files)
            rows = []
            for kind, j, r in (("publish", jp, rp), ("report", jr, rr), ("injury", ji, ri)):
                miss = {k for k in j - r if (jf.stem, kind, k) not in KNOWN}
                totals["known"] += len(j - r) - len(miss)
                if miss:
                    rows.append(f"   {kind:7} only in Java: {', '.join(sorted(miss))}")
                    totals[kind + " only in Java"] += len(miss)
            if jroll and not rroll and (jf.stem, "dice", "") not in KNOWN:
                rows.append("   dice    the Java behaviour rolls (DiceRoller / handleInjury / dropPlayer); no Rust file here uses an rng")
                totals["dice only in Java"] += 1
            if not files:
                rows.append("   NO RUST FILE at all: neither a behaviour file nor a file of the hooked step")
            if rows or (a.all and not own.exists()):
                differ += bool(rows)
                where = ", ".join(f.relative_to(ROOT / "crates/ffb-engine/src").as_posix() for f in files) or "-"
                print(f"{pkg}/{jf.stem}  hooks {', '.join(sorted(steps))}\n   rust: {where}")
                print("\n".join(rows) if rows else "   (no own Rust file; nothing only in Java)")
    print(f"\n{n} Java behaviours with step hooks, {differ} differ, {no_file} have no Rust behaviour file")
    for k in sorted(totals):
        if totals[k]:
            print(f"   {totals[k]:4}  {k}")


if __name__ == "__main__":
    main()
