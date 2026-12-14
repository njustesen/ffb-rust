"""R4.2g: is each Rust sequence generator the Java class, statement for statement?

    python -I scripts/check_generator_ports.py [bb2016 bb2020 mixed common ...]   (default: all)

Reads `generator/<pkg>/X.java` and `step/generator/<pkg>/x.rs` as SOURCE (nothing is built) and
compares, in order, every `sequence.add(..)` / `sequence.jump(..)` with every `seq.add(..)` /
`seq.add_labelled(..)` / `seq.jump(..)`: step id, label, and the SET of step-parameter keys.
Conditionals are not evaluated: an `if` around a statement appears on both sides in the same
place, so the two lists still line up. Parameter VALUES are not compared.

A Rust file that builds its activation block with `ActivationSequenceBuilder` (the bb2025
package, like Java's) is reported as `builder` and compared only when the Java class uses the
builder too (then the builder call counts as one statement).

The Java side is the 3.2.0 base. A Rust `if` whose condition asks a ServerRevision switch
(`...is_on(...sw::NAME)`, §U1.5) is upstream code the base does not have, so that block is
dropped before the comparison: the check stays the 3.2.0 shape.

Exit code 1 if any pair differs.
"""
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
JAVA = ROOT.parent / "ffb-java/ffb/ffb-server/src/main/java/com/fumbbl/ffb/server/step/generator"
RUST = ROOT / "crates/ffb-engine/src/step/generator"

# Java StepParameterKey -> Rust StepParameter variant, where the camel-cased name differs.
KEY_ALIASES = {"RETAIN_MODEL_DATA": "RETAIN", "BALL_AND_CHAIN_RE_ROLL_SETTING": "BALL_AND_CHAIN_RR_SETTING", "SPECIAL_EFFECT": "SPECIAL_EFFECT_KEY", "CARD": "CARD_ID"}

# Rust StepId variant (upper snake) -> Java StepId, where the names differ.
STEP_ALIASES = {"MULTIPLE_BLOCK_FORK": "MULTI_BLOCK_FORK", "KICK_TEAM_MATE_DOUBLE_ROLLED": "KICK_TM_DOUBLE_ROLLED"}


# Differences that are open work, not accidents. Empty this, do not grow it.
KNOWN = {}


def snake(name):
    return re.sub(r"(?<=[a-z0-9])(?=[A-Z])", "_", name).upper()


def strip_comments(text):
    text = re.sub(r"/\*.*?\*/", "", text, flags=re.S)
    return re.sub(r"//[^\n]*", "", text)


def call_end(text, start):
    """Index just past the `)` that closes the `(` at text[start]."""
    depth = 0
    for i in range(start, len(text)):
        if text[i] == "(":
            depth += 1
        elif text[i] == ")":
            depth -= 1
            if depth == 0:
                return i + 1
    return len(text)


def java_statements(path):
    text = strip_comments(path.read_text(encoding="utf-8"))
    out = []
    for m in re.finditer(r"\b(?:sequence|\w*[sS]equence\w*)\s*\.\s*(add|jump|insertHooks)\s*\(|ActivationSequenceBuilder\s*\.\s*create\s*\(", text):
        if m.group(1) is None:
            out.append("<ACTIVATION BUILDER>")
            continue
        end = call_end(text, m.end() - 1)
        body = text[m.end():end - 1]
        if m.group(1) == "jump":
            lab = re.search(r"IStepLabel\.(\w+)", body)
            out.append(f"GOTO_LABEL(GOTO_LABEL) -> {lab.group(1) if lab else body.strip()}")
            continue
        if m.group(1) == "insertHooks":
            out.append("<HOOKS>")
            continue
        sid = re.search(r"StepId\.(\w+)", body)
        if not sid:
            continue
        keys = sorted({KEY_ALIASES.get(k, k) for k in re.findall(r"StepParameterKey\.(\w+)", body)})
        # the label is a direct argument: drop every from(..) group, then look for IStepLabel
        bare, i = "", 0
        while i < len(body):
            f = re.compile(r"\bfrom\s*\(").search(body, i)
            if not f:
                bare += body[i:]
                break
            bare += body[i:f.start()]
            i = call_end(body, f.end() - 1)
        lab = re.search(r"IStepLabel\.(\w+)", bare)
        out.append(f"{sid.group(1)}{'[' + lab.group(1) + ']' if lab else ''}({','.join(keys)})")
    return out


def strip_switch_blocks(text):
    """Drop every `if <cond> { .. }` whose condition calls `is_on(..sw::..)` (an upstream
    ServerRevision switch, §U1.5): the 3.2.0 Java has none of it."""
    while True:
        m = re.search(r"\bif\s[^{;]*\bis_on\s*\([^)]*\bsw::\w+[^{;]*\{", text)
        if not m:
            return text
        depth, i = 1, m.end()
        while i < len(text) and depth:
            depth += {"{": 1, "}": -1}.get(text[i], 0)
            i += 1
        text = text[:m.start()] + text[i:]


def inline_helpers(text):
    """A private `fn add_x(seq: &mut Sequence, ..) { .. }` called as `Self::add_x(..)` is put
    where it is called, so the statements come out in execution order."""
    helpers = {}
    for m in re.finditer(r"\bfn (\w+)\s*\([^)]*&mut Sequence[^)]*\)[^{]*\{", text):
        if m.group(1) in ("build_sequence", "add_to"):
            continue
        depth, i = 1, m.end()
        while i < len(text) and depth:
            depth += {"{": 1, "}": -1}.get(text[i], 0)
            i += 1
        helpers[m.group(1)] = (m.start(), i, text[m.end():i - 1])
    for name, (a, b, _) in sorted(helpers.items(), key=lambda kv: -kv[1][0]):
        text = text[:a] + text[b:]
    for name, (_, _, body) in helpers.items():
        text = re.sub(r"\bSelf::" + name + r"\s*\([^;]*\);", lambda _m: body, text)
    return text


def rust_statements(path):
    text = path.read_text(encoding="utf-8")
    cut = re.search(r"^#\[cfg\(test\)\]\s*\n\s*mod \w+", text, flags=re.M)
    if cut:
        text = text[:cut.start()]
    text = inline_helpers(strip_switch_blocks(strip_comments(text)))
    # Only `build_sequence` is the Java `pushSequence`; other public builders are Rust's own.
    bs = re.search(r"\bfn (?:build_sequence|add_to)\s*\([^{]*\{", text)
    if bs:
        depth, i = 1, bs.end()
        while i < len(text) and depth:
            depth += {"{": 1, "}": -1}.get(text[i], 0)
            i += 1
        text = text[bs.end():i - 1]
    out, prev = [], 0
    for m in re.finditer(r"\b(?:seq|sequence)\s*\.\s*(add_labelled|add|jump)\s*\(|ActivationSequenceBuilder::new\s*\(|\binsert_hooks\s*\(", text):
        if m.group(1) is None:
            hooks = "insert_hooks" in m.group(0)
            out.append("<HOOKS>" if hooks else "<ACTIVATION BUILDER>")
            prev = call_end(text, m.end() - 1) if hooks else m.end()
            continue
        end = call_end(text, m.end() - 1)
        body = text[m.end():end - 1]
        if m.group(1) == "jump":
            lab = re.search(r"labels::(\w+)", body)
            out.append(f"GOTO_LABEL(GOTO_LABEL) -> {lab.group(1) if lab else body.strip()}")
            prev = end
            continue
        sid = re.search(r"StepId::(\w+)", body)
        if not sid:
            prev = end
            continue
        # parameters pushed into a local vector before the call belong to this statement
        keys = sorted({snake(k) for k in re.findall(r"StepParameter::(\w+)", text[prev:end])})
        lab = None
        if m.group(1) == "add_labelled":
            args = body.split(",", 2)
            lm = re.search(r"labels::(\w+)", args[1]) if len(args) > 1 else None
            lab = lm.group(1) if lm else (args[1].strip() if len(args) > 1 else "?")
        out.append(f"{snake(sid.group(1))}{'[' + lab + ']' if lab else ''}({','.join(keys)})")
        prev = end
    return out


def resolve_local_labels(stmts, path):
    """`let fl = labels::END_BLOCKING;` -> a label written `fl` means END_BLOCKING."""
    text = path.read_text(encoding="utf-8")
    local = dict(re.findall(r"let (\w+)(?:\s*:\s*&?'?\w*\s*\w*)?\s*=\s*labels::(\w+)\s*;", text))
    out = []
    for s in stmts:
        s = re.sub(r"\[(\w+)\]", lambda m: f"[{local.get(m.group(1), m.group(1))}]", s)
        s = re.sub(r"-> (\w+)$", lambda m: f"-> {local.get(m.group(1), m.group(1))}", s)
        out.append(STEP_ALIASES.get(s.split("(")[0].split("[")[0], None) and
                   s.replace(s.split("(")[0].split("[")[0], STEP_ALIASES[s.split("(")[0].split("[")[0]], 1) or s)
    return out


def main():
    pkgs = sys.argv[1:] or sorted(p.name for p in JAVA.iterdir() if p.is_dir())
    bad = same = skipped = 0
    for pkg in pkgs:
        for jf in sorted((JAVA / pkg).glob("*.java")):
            rf = RUST / pkg / (re.sub(r"(?<=[a-z0-9])(?=[A-Z])", "_", jf.stem).lower() + ".rs")
            if not rf.exists():
                alt = rf.with_name(rf.stem + "_.rs")
                if alt.exists():
                    rf = alt
                else:
                    continue
            j = java_statements(jf)
            if not j:
                continue
            r = resolve_local_labels(rust_statements(rf), rf)
            if not r:
                # `BlitzBlock::build_sequence` that hands the call to a sibling (`Block::build_sequence`)
                d = re.search(r"\b(\w+)::build_sequence\s*\(\s*params\s*\)", strip_comments(rf.read_text(encoding="utf-8")))
                sib = rf.with_name(re.sub(r"(?<=[a-z0-9])(?=[A-Z])", "_", d.group(1)).lower() + ".rs") if d else None
                if sib and sib.exists():
                    r = resolve_local_labels(rust_statements(sib), sib)
            if "<ACTIVATION BUILDER>" in r and "<ACTIVATION BUILDER>" not in j:
                print(f"builder  {pkg}/{jf.stem}: Rust uses ActivationSequenceBuilder, Java does not")
                skipped += 1
                continue
            if j == r:
                same += 1
                continue
            known = KNOWN.get(f"{pkg}/{jf.stem}")
            if known:
                print(f"known    {pkg}/{jf.stem}: {known}")
                skipped += 1
                continue
            bad += 1
            print(f"DIFFERS  {pkg}/{jf.stem}  (java {len(j)} statements, rust {len(r)})")
            shown = 0
            for i in range(max(len(j), len(r))):
                a = j[i] if i < len(j) else "-"
                b = r[i] if i < len(r) else "-"
                if a != b:
                    print(f"   {i + 1:3}  java {a}\n        rust {b}")
                    shown += 1
                    if shown == 4:
                        break
    print(f"{same} equal, {bad} differ, {skipped} not comparable")
    sys.exit(1 if bad else 0)


main()
