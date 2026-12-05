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
}


def impls_by_type():
    """Type name -> the skill_behaviour files with an `impl <Type> {` block."""
    out = defaultdict(list)
    for f in RUST_B.rglob("*.rs"):
        body = f.read_text(encoding="utf-8", errors="replace").split("#[cfg(test)]")[0]
        for t in set(re.findall(r"(?m)^impl (\w+) \{", body)):
            out[t].append(f)
    return out


IMPLS = impls_by_type()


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
            # An edition's class often runs a body shared with another edition's file (the bb2020
            # class calling the bb2025 body with its edition flag): follow those references.
            # A thin class may instead call a method of the step's state type that another file
            # implements (`impl StepXState { fn execute_hook .. }`): follow those too.
            for f in list(files):
                body = f.read_text(encoding="utf-8", errors="replace").split("#[cfg(test)]")[0]
                for ed_dir, mod in re.findall(r"crate::skill_behaviour::(bb2016|bb2020|bb2025|mixed)::(\w+_behaviour)\b", body):
                    shared = RUST_B / ed_dir / f"{mod}.rs"
                    if shared.exists() and shared not in files:
                        files.append(shared)
                if f.is_relative_to(RUST_B):
                    types = set()
                    for group in re.findall(r"use crate::step::[\w:]+::\{?([\w, ]+)\}?;", body):
                        types |= {t.strip() for t in group.split(",") if t.strip()}
                    # a hook state carries the step's state: `StepXHookState { state: StepXState }`
                    types |= {t.replace("HookState", "State") for t in types if t.endswith("HookState")}
                    for t in types:
                        for impl_file in IMPLS.get(t, []):
                            if impl_file not in files:
                                files.append(impl_file)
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
