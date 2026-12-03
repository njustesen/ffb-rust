"""Method census: for every Java class with a Rust file, which Java methods have a Rust fn?

    python -I scripts/method_census.py [--module ffb-server] [--package server/step] [--top 60] [--write]

CLAUDE.md: every Java method becomes one Rust function of the same name in snake_case. This
reads TRANSLATION_TRACKER.md (Java file -> Rust file, generated from the two trees) and, for each
pair, the method declarations of the Java class and the `fn` names of the Rust file.

Counted: methods with a body. Not counted, by design:
  * accessors (`getX` / `setX` / `isX` / `hasX` with at most one statement): Rust has the field;
  * JSON and identity plumbing (toJsonValue, initFrom, getId, getName, equals, hashCode, toString,
    getKey, createFrom, toString): serde and derives replace them;
  * constructors.
A method counts as PRESENT when the Rust file has `fn <snake_name>` (or `<snake_name>_`, the
keyword spelling). ABSENT does not prove the logic is missing -- a port may fold a private helper
into its caller or name it differently -- so the output is a worklist ordered by size (Java
statements), biggest first: read the top of it against the Rust file.

`--write` stores the per-package table and the top list in docs/METHOD_CENSUS.md.
"""
import argparse
import re
import sys
from collections import defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
REPO = ROOT.parent
TRACKER = ROOT / "TRANSLATION_TRACKER.md"
JAVA_BASE = REPO / "ffb-java" / "ffb"
RUST_BASE = ROOT / "crates"
OUT = ROOT / "docs" / "METHOD_CENSUS.md"

PLUMBING = {"toJsonValue", "initFrom", "getId", "getName", "equals", "hashCode", "toString", "getKey",
            "createFrom", "getFactoryType", "getType", "forName", "getNetCommandId", "getDescription",
            "transform", "clone", "compareTo", "main"}
# Java method -> the Rust name the port uses throughout (a convention, not a per-file exception).
RENAMED = {
    "pushSequence": ["build_sequence", "add_to"],          # sequence generators return the steps
    "handleExecuteStepHook": ["handle_execute_step"],      # skill behaviours (StepModifier)
    "handleCommandHook": ["handle_command"],
    "executeStep": ["execute_step", "start"],
    "postConstruct": ["properties", "register_into", "post_construct", "new"],   # skill registration is data
    "registerModifier": ["register_into"],
    "addToXml": ["add_to_xml", "to_xml"],
    "startXmlElement": ["start_xml_element", "from_xml"],
    "endXmlElement": ["end_xml_element", "from_xml"],
}
KEYWORDS = {"move", "loop", "match", "type", "mod", "use", "impl", "trait", "box", "ref", "in", "fn", "as"}
DECL = re.compile(
    r"(?:^|[;{}])\s*(?:@\w+(?:\([^)]*\))?\s*)*"
    r"(?:(?:public|protected|private|static|final|synchronized|abstract|default|native)\s+)*"
    r"(?:<[^>]+>\s+)?"                       # generic method
    r"([\w.<>\[\],? ]+?)\s+"                 # return type
    r"(\w+)\s*\(([^)]*)\)\s*(?:throws [\w., ]+)?\s*\{",
    re.M)
NOT_METHODS = {"if", "for", "while", "switch", "catch", "synchronized", "return", "new", "else", "try", "do"}


def strip(text):
    text = re.sub(r"/\*.*?\*/", "", text, flags=re.S)
    text = re.sub(r"//[^\n]*", "", text)
    return re.sub(r'"(?:\\.|[^"\\])*"', '""', text)


def body_at(text, open_brace):
    depth, i = 1, open_brace + 1
    while i < len(text) and depth:
        depth += {"{": 1, "}": -1}.get(text[i], 0)
        i += 1
    return text[open_brace + 1:i - 1]


def java_methods(path):
    text = strip(path.read_text(encoding="utf-8", errors="replace"))
    cls = path.stem
    out = {}
    for m in DECL.finditer(text):
        ret, name = m.group(1).strip(), m.group(2)
        words = ret.split()
        if not words or name in NOT_METHODS or words[-1] in NOT_METHODS or words[0] in ("new", "return", "else", "throw"):
            continue
        if name == cls:
            continue
        body = body_at(text, m.end() - 1)
        stmts = body.count(";")
        if name in PLUMBING:
            continue
        if re.match(r"(get|set|is|has)[A-Z]", name) and stmts <= 1:
            continue
        if stmts == 0:
            continue
        out[name] = max(out.get(name, 0), stmts)   # overloads: keep the largest
    return out


def snake(name):
    s = re.sub(r"(?<=[a-z0-9])(?=[A-Z])", "_", name)
    s = re.sub(r"(?<=[A-Z])(?=[A-Z][a-z])", "_", s).lower()
    return s


def rust_fns(path):
    text = path.read_text(encoding="utf-8", errors="replace")
    return set(re.findall(r"\bfn\s+(\w+)", text))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--module")
    ap.add_argument("--package", help="prefix of the Java path below com/fumbbl/ffb, e.g. server/step")
    ap.add_argument("--top", type=int, default=40)
    ap.add_argument("--write", action="store_true")
    a = ap.parse_args()

    module = None
    rows = []
    for line in TRACKER.read_text(encoding="utf-8").splitlines():
        h = re.match(r"## Module: (\S+)", line)
        if h:
            module = h.group(1)
            continue
        m = re.match(r"\|\s*`([^`]+\.java)`\s*\|\s*`([^`]+)`\s*\|\s*`([^`]+)`\s*\|\s*([~✓])", line)
        if m and module:
            rows.append((module, m.group(1), m.group(2), m.group(3)))

    per_pkg = defaultdict(lambda: [0, 0, 0, 0])   # methods, present, statements, statements present
    absent = []
    files = 0
    for module, rel, crate, rpath in rows:
        if a.module and module != a.module:
            continue
        if a.package and not rel.startswith(a.package):
            continue
        jf = JAVA_BASE / module / "src/main/java/com/fumbbl/ffb" / rel
        rf = RUST_BASE / crate / rpath
        if not jf.exists() or not rf.exists():
            continue
        files += 1
        methods = java_methods(jf)
        fns = rust_fns(rf)
        parts = rel.split("/")
        pkg = module + ": " + "/".join(parts[:2] if parts[0] in ("server", "client") else parts[:1])
        for name, stmts in methods.items():
            s = snake(name)
            ok = (s in fns or (s + "_") in fns or (s in KEYWORDS and ("r#" + s) in fns)
                  or any(alt in fns for alt in RENAMED.get(name, [])))
            c = per_pkg[pkg]
            c[0] += 1
            c[2] += stmts
            if ok:
                c[1] += 1
                c[3] += stmts
            else:
                absent.append((stmts, module, rel, name, f"{crate}/{rpath}"))

    tot = [sum(c[i] for c in per_pkg.values()) for i in range(4)]
    lines = []
    lines.append(f"{files} Java classes with a Rust file; {tot[0]} methods counted, {tot[1]} have a Rust fn of the "
                 f"same name ({100.0 * tot[1] / max(1, tot[0]):.1f} %); by Java statements "
                 f"{tot[3]} of {tot[2]} ({100.0 * tot[3] / max(1, tot[2]):.1f} %).")
    lines.append("")
    lines.append("| package | methods | with a Rust fn | % | statements | in present methods | % |")
    lines.append("|---|---:|---:|---:|---:|---:|---:|")
    for pkg in sorted(per_pkg):
        c = per_pkg[pkg]
        lines.append(f"| {pkg} | {c[0]} | {c[1]} | {100.0 * c[1] / max(1, c[0]):.0f} | {c[2]} | {c[3]} | "
                     f"{100.0 * c[3] / max(1, c[2]):.0f} |")
    lines.append("")
    lines.append(f"Largest Java methods with no Rust fn of that name (top {a.top} of {len(absent)}):")
    lines.append("")
    lines.append("| statements | Java method | Rust file |")
    lines.append("|---:|---|---|")
    for stmts, module, rel, name, rust in sorted(absent, reverse=True)[:a.top]:
        lines.append(f"| {stmts} | `{rel[:-5]}.{name}` | `{rust}` |")
    text = "\n".join(lines)
    print(text)
    if a.write:
        head = ("# Method census (generated)\n\n<!-- python -I scripts/method_census.py --write ; reads "
                "TRANSLATION_TRACKER.md and the two source trees -->\n\n"
                "For every Java class that has a Rust file: which of its methods have a Rust `fn` of the same\n"
                "name in snake_case. Accessors, constructors and JSON / identity plumbing are not counted. A\n"
                "method without a same-named `fn` is not proven missing (a port may fold a helper into its\n"
                "caller); the list is a worklist, largest first.\n\n")
        OUT.write_text(head + text + "\n", encoding="utf-8", newline="\n")
        print(f"\nwrote {OUT}")


if __name__ == "__main__":
    main()
