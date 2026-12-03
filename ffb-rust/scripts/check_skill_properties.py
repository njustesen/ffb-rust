"""Does `SkillId::properties_for(rules)` hold what each Java skill class registers?

    python -I scripts/check_skill_properties.py [--edition bb2020] [--rust-only]

Java builds a skill in `ffb-common/.../skill/<pkg>/X.java`: `registerProperty(NamedProperties.x)`
and `registerProperty(new CancelSkillProperty(NamedProperties.y))`, for the editions of its
`@RulesCollection` annotations. Rust keeps the same as one table,
`ffb-model/src/enums/skill_id.rs`: `properties_for(rules)` (per edition) falling back to
`properties()`; a cancelled property is spelled `cancelsY`.

For every Java skill class and each of its editions this compares the two sets, from source.
"only in Java": the Rust table lacks a property the class registers (a skill effect that cannot
fire). "only in Rust" (with --rust-only): Rust grants a property the class does not register.
Exit code 1 if anything is only in Java.
"""
import argparse
import re
import sys
from collections import defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
REPO = ROOT.parent
JAVA = REPO / "ffb-java/ffb/ffb-common/src/main/java/com/fumbbl/ffb/skill"
TABLE = ROOT / "crates/ffb-model/src/enums/skill_id.rs"
EDS = {"BB2016": "Bb2016", "BB2020": "Bb2020", "BB2025": "Bb2025"}
# Java class name -> SkillId variant, where Rust has one variant for two spellings.
RENAMED = {"Bloodlust": "BloodLust", "Claws": "Claw"}


def strip(text):
    text = re.sub(r"/\*.*?\*/", "", text, flags=re.S)
    return re.sub(r"//[^\n]*", "", text)


def fn_body(text, name):
    m = re.search(r"pub fn " + name + r"\s*\([^)]*\)[^{]*\{", text)
    depth, i = 1, m.end()
    while depth:
        depth += {"{": 1, "}": -1}.get(text[i], 0)
        i += 1
    return text[m.end():i - 1]


def rust_tables():
    text = strip(TABLE.read_text(encoding="utf-8"))
    per_ed = {}      # (skill, edition) -> set
    for m in re.finditer(r"\(\s*SkillId::(\w+)\s*,\s*([^)]*?)\)\s*=>\s*&\[([^\]]*)\]", fn_body(text, "properties_for")):
        props = set(re.findall(r'"(\w+)"', m.group(3)))
        for ed in re.findall(r"Rules::(\w+)", m.group(2)):
            per_ed.setdefault((m.group(1), ed), props)
    base = {}
    for m in re.finditer(r"((?:SkillId::\w+\s*\|?\s*)+)=>\s*&\[([^\]]*)\]", fn_body(text, "properties")):
        props = set(re.findall(r'"(\w+)"', m.group(2)))
        for s in re.findall(r"SkillId::(\w+)", m.group(1)):
            base.setdefault(s, props)
    variants = set(re.findall(r"SkillId::(\w+)", text))
    return per_ed, base, variants


def java_class(path):
    text = strip(path.read_text(encoding="utf-8", errors="replace"))
    if "registerProperty" not in text and "extends Skill" not in text:
        return None
    eds = [EDS[e] for e in re.findall(r"@RulesCollection\((?:RulesCollection\.)?Rules\.(BB20\d\d)\)", text)]
    if re.search(r"Rules\.COMMON", text) or not eds:
        eds = list(EDS.values())
    props = set()
    for m in re.finditer(r"registerProperty\s*\(", text):
        depth, i = 0, m.end() - 1
        while True:
            depth += {"(": 1, ")": -1}.get(text[i], 0)
            i += 1
            if depth == 0:
                break
        body = text[m.end():i - 1]
        cancel = "CancelSkillProperty" in body
        for p in re.findall(r"NamedProperties\.(\w+)", body):
            props.add("cancels" + p[0].upper() + p[1:] if cancel else p)
    return eds, props


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--edition")
    ap.add_argument("--rust-only", action="store_true")
    a = ap.parse_args()
    per_ed, base, variants = rust_tables()
    n = bad = 0
    totals = defaultdict(int)
    unknown = []
    for jf in sorted(JAVA.rglob("*.java")):
        got = java_class(jf)
        if got is None:
            continue
        eds, jprops = got
        skill = RENAMED.get(jf.stem, jf.stem)
        rel = jf.relative_to(JAVA).as_posix()
        if skill not in variants:
            if jprops:
                unknown.append(rel)
            continue
        for ed in eds:
            if a.edition and ed.lower() != a.edition:
                continue
            n += 1
            rprops = per_ed.get((skill, ed), base.get(skill, set()))
            only_j, only_r = sorted(jprops - rprops), sorted(rprops - jprops)
            rows = []
            if only_j:
                rows.append("   only in Java: " + ", ".join(only_j))
                totals["only in Java"] += len(only_j)
            if only_r and a.rust_only:
                rows.append("   only in Rust: " + ", ".join(only_r))
            totals["only in Rust"] += len(only_r)
            if rows:
                bad += bool(only_j)
                print(f"{skill} [{ed.lower()}]  {rel}")
                print("\n".join(rows))
    if unknown:
        print("Java skill classes with properties and no SkillId variant: " + ", ".join(unknown))
    print(f"\n{n} (skill class, edition) pairs compared; {totals['only in Java']} properties only in Java, "
          f"{totals['only in Rust']} only in Rust")
    sys.exit(1 if totals["only in Java"] or unknown else 0)


if __name__ == "__main__":
    main()
