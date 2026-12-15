"""R4.2c: does each Rust step accept and publish the step parameters its Java class does?

    python -I scripts/check_step_parameters.py [--edition bb2020] [--kind publish|accept] [STEP_ID ...]

For every row of `crates/ffb-engine/src/step/java_step_dispatch.tsv` (StepId x edition -> the
Java class the factory builds) this reads the Java class and the Rust file of the same folder and
name as SOURCE and compares two sets of StepParameterKey names:

    accept   Java: `case KEY:` in `setParameter` and `init`      Rust: `StepParameter::Key(` in `set_parameter`
    publish  Java: StepParameterKey.KEY inside `publishParameter(..)` / `publishParameters(..)`
             Rust: `StepParameter::Key(` inside `.publish(..)`

It is a first read, not a verdict:
  * Java skill behaviours publish from `StepModifier`s that live in other files; Rust steps often
    carry that code inline, so a key "only in Rust" may be a behaviour's publish.
  * Rust carries some state as parameters where Java shares an object (PassState): see RUST_ONLY.
  * a key a class inherits is not seen.
A key "only in Java" under `publish` is the kind worth opening the two files for.

Output: one block per Java class that differs (editions sharing a class are folded), then counts.
Exit code 0 always; this is a worklist generator, not a gate.
"""
import argparse
import re
import sys
from collections import defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
JAVA = ROOT.parent / "ffb-java/ffb/ffb-server/src/main/java/com/fumbbl/ffb/server/step"
RUST = ROOT / "crates/ffb-engine/src/step"
TABLE = RUST / "java_step_dispatch.tsv"

# Java key -> Rust variant (upper snake), where the camel-cased name differs.
ALIASES = {
    "BALL_AND_CHAIN_RE_ROLL_SETTING": "BALL_AND_CHAIN_RR_SETTING",
    "RETAIN_MODEL_DATA": "RETAIN",
    "SPECIAL_EFFECT": "SPECIAL_EFFECT_KEY",
    "CARD": "CARD_ID",
    "PASS_RESULT": "PASS_RESULT_PARAM",
    "INJURY_TYPE": "INJURY_TYPE_NAME",
    "BALL_KNOCKED_LOSE": "BALL_KNOCKED_LOOSE",
    "CONSUME_PARAMETER": "PARAMETERS_TO_CONSUME",
    "HAIL_MARY_PASS": "HAIL_MARY_PASS_FLAG",
}
# Rust variant -> the Java key it stands for (Java publishes the key with a null value).
RUST_ALIASES = {"CATCH_SCATTER_THROW_IN_MODE_CLEARED": "CATCH_SCATTER_THROW_IN_MODE"}
# Open work that is recorded elsewhere, so the list below stays a list of unread differences.
# (Java class path, kind, key) -> where it is tracked.
KNOWN = {
    ("StepInitSelecting", "publish", "BALL_AND_CHAIN_RR_SETTING"): "R5.1: the client's move command carries the setting; Action::Move does not",
    ("StepInitSelecting", "publish", "NR_OF_DICE"): "R5.1: bb2016 CLIENT_KICK_TEAM_MATE numDice",
    ("StepInitSelecting", "publish", "USING_STAB"): "R5.1: bb2016 CLIENT_BLOCK usingStab (Rust has a Stab action)",
    ("StepEndSelecting", "accept", "NR_OF_DICE"): "R5.1: follows the bb2016 INIT_SELECTING publish",
    ("StepApplyKickoffResult", "publish", "PLAYER_ENTERING_SQUARE"): "R3.3: Quick Snap player moves",
    ("StepBlockChoice", "accept", "BLOCK_ROLL_ID"): "R3.1: bb2016 Multiple Block",
    ("StepBlockChoice", "accept", "SHOW_NAME_IN_REPORT"): "R3.1: bb2016 Multiple Block",
    ("StepBlockChoice", "accept", "SUPPRESS_EXTRA_EFFECT_HANDLING"): "R3.1: bb2016 Multiple Block",
    ("StepKickoffAnimation", "accept", "KICKED_PLAYER_COORDINATE"): "animation only: Java reads the kicker's square from this key, Rust from KickingPlayerCoordinate",
    ("StepApothecary", "report", "REPORTINDUCEMENT"): "R3.4: the Igor / Plague Doctor use of CLIENT_USE_INDUCEMENT (Rust keeps a USE_IGOR status arm without the report)",
    ("StepApplyKickoffResult", "report", "REPORTKICKOFFSEQUENCEACTIVATIONSEXHAUSTED"): "R3.3: Quick Snap / Blitz activation counts",
    ("StepApplyKickoffResult", "report", "REPORTKICKOFFSEQUENCEACTIVATIONSCOUNT"): "R3.3: Quick Snap / Blitz activation counts",
    ("StepInitSelecting", "report", "REPORTFUMBLEROOSKIE"): "R5.1: the fumblerooskie flag of the client's move command",
    ("StepEndTurn", "report", "REPORTPRAYEREND"): "emitted by factory/mixed/prayer_handler_factory.rs (Java: inline)",
    ("StepBuyInducements", "report", "REPORTDOUBLEHIREDSTAFF"): "emitted by mechanic/state_mechanic.rs (Java: inline)",
    ("StepBuyCardsAndInducements", "report", "REPORTDOUBLEHIREDSTAFF"): "emitted by mechanic/state_mechanic.rs (Java: inline)",
    ("StepCatchScatterThrowIn", "report", "REPORTLIST"): "a container, not a report",
    ("StepQuickBite", "injury", "INJURYTYPEQUICKBITE"): "built by name: handle_injury_by_name(.., \"quickBite\", ..)",
}
# Rust-only transport of state that Java keeps in a shared object or a field of another class.
RUST_ONLY = {"HOOK_STATE"}
# Keys an upstream ServerRevision switch adds (§U1.5): the 3.2.0 Java read here has no such key.
# key -> switch.
UPSTREAM_KEYS = {"IS_CARRIED_PLAYER": "ILL_CARRY_YOU",
                 # §U1.5 group C (u15kc): bb2025 punt out of bounds ends the turn.
                 "BALL_OUT_OF_BOUNDS": "PUNT_OUT_OF_BOUNDS_TURNOVER",
                 # §U1.5 u15kd: bb2025 StepTrickster's init parameter (TricksterTrigger).
                 "TRICKSTER_TRIGGER": "TRICKSTER_GAZE"}
RUST_ONLY |= set(UPSTREAM_KEYS)
# §U1.5 groups 6-12: keys a switch adds to ONE class (3.2.0 has the key elsewhere, so it cannot
# join UPSTREAM_KEYS). (Java class, kind, key) -> switch.
UPSTREAM_CLASS_KEYS = {
    ("StepInitBomb", "publish", "SKIP"): "BOMB_RECHECK_EXPLODE_SKILL",
    ("StepSteadyFooting", "accept", "REVERT_END_TURN"): "BOMB_TURNOVER_WHEN_DOWN",
    # §U1.5 acceptance-driven: bb2025 StepInitEndGame feeds the new bb2025 ASSIGN_TOUCHDOWNS.
    ("StepInitEndGame", "publish", "TOUCHDOWNS"): "ASSIGN_TOUCHDOWNS",
    ("StepInitEndGame", "publish", "TEAM_ID"): "ASSIGN_TOUCHDOWNS",
    # §U1.5 dodge rework (u15h): bb2025 StepMoveDodge's optional modifiers, read by StepDivingTackle.
    ("StepMoveDodge", "accept", "MODIFIER_CHOICE_OFFERED"): "OPTIONAL_DODGE_MODIFIERS",
    ("StepMoveDodge", "accept", "SELECTED_DODGE_MODIFIER_SKILLS"): "OPTIONAL_DODGE_MODIFIERS",
    ("StepMoveDodge", "publish", "MODIFIER_CHOICE_OFFERED"): "OPTIONAL_DODGE_MODIFIERS",
    ("StepMoveDodge", "publish", "SELECTED_DODGE_MODIFIER_SKILLS"): "OPTIONAL_DODGE_MODIFIERS",
    ("StepDivingTackle", "accept", "SELECTED_DODGE_MODIFIER_SKILLS"): "OPTIONAL_DODGE_MODIFIERS",
    # §U1.5 group C (u15kc).
    ("StepPickUp", "accept", "SKIP"): "TENTACLES_HOLD_SKIPS_PICK_UP",
    ("StepDropFallingPlayers", "accept", "BALL_KNOCKED_LOOSE"): "STRIP_BALL_NO_SAFE_PAIR_OF_HANDS",
    ("StepInitScatterPlayer", "publish", "END_TURN"): "CROWD_TURNOVER_BB2025",
    ("StepMoveBallAndChain", "publish", "END_TURN"): "CROWD_TURNOVER_BB2025",
    ("StepApplyKickoffResult", "publish", "INJURY_RESULT"): "BALL_AND_CHAIN_PITCH_INVASION",
    ("StepThrowARock", "publish", "DROP_PLAYER_CONTEXT"): "STEADY_FOOTING_OWN_ACTIVATION",
    ("StepDispatchScatterPlayer", "publish", "PASS_RESULT_PARAM"): "BULLSEYE_SCATTER_CHOICE",
    ("StepInitScatterPlayer", "accept", "PASS_RESULT_PARAM"): "BULLSEYE_SCATTER_CHOICE",
    ("StepInitScatterPlayer", "report", "REPORTSCATTERPLAYER"): "BULLSEYE_SCATTER_CHOICE",
    ("StepInitScatterPlayer", "report", "REPORTSKILLUSE"): "BULLSEYE_SCATTER_CHOICE",
    ("StepSwoop", "accept", "PASS_RESULT_PARAM"): "BULLSEYE_SCATTER_CHOICE",
    ("StepSwoop", "publish", "USING_BULLSEYE"): "BULLSEYE_SCATTER_CHOICE",
    ("StepSwoop", "report", "REPORTSKILLUSE"): "BULLSEYE_SCATTER_CHOICE",
    ("StepTrickster", "accept", "OLD_DEFENDER_STATE"): "TRICKSTER_RELEASES_CHOMPS",
    ("StepTrickster", "publish", "OLD_DEFENDER_STATE"): "TRICKSTER_RELEASES_CHOMPS",
    ("StepTrickster", "report", "REPORTCHOMPREMOVED"): "TRICKSTER_RELEASES_CHOMPS",
    ("StepFirstMoveFuriousOutburst", "report", "REPORTCHOMPREMOVED"): "TRICKSTER_RELEASES_CHOMPS",
    # §U1.5 u15kd (n410): head StepTrickster.init reads TARGET_PLAYER_ID.
    ("StepTrickster", "accept", "TARGET_PLAYER_ID"): "TRICKSTER_GAZE",
    # pushPickUpSequence's PICK_UP(GOTO_LABEL_ON_FAILURE SCATTER_BALL): a sequence parameter the
    # scan reads as a publish.
    ("StepTrickster", "publish", "GOTO_LABEL_ON_FAILURE"): "TRICKSTER_GAZE",
    # §U1.5 u15ka-5 (n119, 0909 bb2025 StepFallDown.java:86-95): the fall is a DropPlayerContext.
    ("StepFallDown", "publish", "DROP_PLAYER_CONTEXT"): "DWARFEN_GRIT",
    # §U1.5 group B (u15kb): the 1121 pick-up rework reports ADD_AGILITY_MODIFIER.
    ("StepPickUp", "report", "REPORTSKILLUSE"): "OPTIONAL_DODGE_MODIFIERS",
    # §U1.5 group B (u15kb-6): the 1121 bb2025 StepJumpUp (n241/n245) holds failJumpUp
    # (END_PLAYER_ACTION) and the modifier choice (ADD_AGILITY_MODIFIER) in the step itself.
    ("StepJumpUp", "publish", "END_PLAYER_ACTION"): "OPTIONAL_DODGE_MODIFIERS",
    ("StepJumpUp", "report", "REPORTSKILLUSE"): "OPTIONAL_DODGE_MODIFIERS",
}


def snake(name):
    return re.sub(r"(?<=[a-z0-9])(?=[A-Z])", "_", name).upper()


def strip_comments(text):
    text = re.sub(r"/\*.*?\*/", "", text, flags=re.S)
    return re.sub(r"//[^\n]*", "", text)


def block_after(text, start):
    """Text of the brace block that opens at or after `start`."""
    i = text.find("{", start)
    if i < 0:
        return ""
    depth, j = 1, i + 1
    while j < len(text) and depth:
        depth += {"{": 1, "}": -1}.get(text[j], 0)
        j += 1
    return text[i + 1:j - 1]


def call_body(text, open_paren):
    depth = 0
    for i in range(open_paren, len(text)):
        if text[i] == "(":
            depth += 1
        elif text[i] == ")":
            depth -= 1
            if depth == 0:
                return text[open_paren + 1:i]
    return text[open_paren + 1:]


def java_sets(path):
    text = strip_comments(path.read_text(encoding="utf-8", errors="replace"))
    accept, publish = set(), set()
    for m in re.finditer(r"\b(?:boolean\s+setParameter|void\s+init)\s*\(", text):
        body = block_after(text, m.end())
        accept |= set(re.findall(r"\bcase\s+([A-Z][A-Z0-9_]+)\s*:", body))
        accept |= set(re.findall(r"StepParameterKey\.([A-Z][A-Z0-9_]+)\s*==", body))
        accept |= set(re.findall(r"==\s*StepParameterKey\.([A-Z][A-Z0-9_]+)", body))
    for m in re.finditer(r"\bpublishParameters?\s*\(", text):
        publish |= set(re.findall(r"StepParameterKey\.([A-Z][A-Z0-9_]+)", call_body(text, m.end() - 1)))
    norm = lambda s: {ALIASES.get(k, k) for k in s}
    return norm(accept), norm(publish)


def rust_sets(path):
    text = path.read_text(encoding="utf-8", errors="replace")
    cut = re.search(r"^#\[cfg\(test\)\]\s*\n\s*(?:pub\s+)?mod \w+", text, flags=re.M)
    if cut:
        text = text[:cut.start()]
    text = strip_comments(text)
    accept, publish = set(), set()
    accept_spans = []
    # A twin that wraps another edition's step (`pub struct StepX(bb2025::..::StepX)`) accepts and
    # publishes what the wrapped step does.
    w = re.search(r"Self\(\s*crate::step::((?:\w+::)+)Step\w+::(?:new|default)\s*\(", text)
    if w and len(text) < 6000:
        inner = RUST.joinpath(*w.group(1).rstrip(":").split("::")).with_suffix(".rs")
        if inner.exists() and inner != path:
            return rust_sets(inner)
    for m in re.finditer(r"\bfn\s+(?:set_parameter|init_parameter)\s*\(", text):
        body = block_after(text, m.end())
        start = text.find("{", m.end())
        accept_spans.append((start, start + len(body) + 2))
        accept |= {snake(k) for k in re.findall(r"StepParameter::(\w+)", body)}
    # A parameter is published when a `StepParameter::X(..)` VALUE is built outside set_parameter
    # (`.publish(..)`, `params.push(..)`, a vec literal). Patterns are not values: skip `X(..) =>`,
    # `X(..) |`, `let X(..) =`, and anything inside `matches!(..)`.
    for m in re.finditer(r"StepParameter::(\w+)(\s*\()?", text):
        if any(a <= m.start() < b for a, b in accept_spans):
            continue
        # a unit variant (`CatchScatterThrowInModeCleared`) has no argument list
        end = m.end() - 1 + len(call_body(text, m.end() - 1)) + 2 if m.group(2) else m.end()
        after = text[end:end + 12].lstrip()
        if after.startswith(("=>", "|", "if ")):
            continue
        before = text[max(0, m.start() - 12):m.start()]
        if re.search(r"\blet\s+$", before) or re.search(r"\|\s*$", before):
            continue
        back = text[max(0, m.start() - 400):m.start()]
        k = back.rfind("matches!(")
        if k >= 0:
            depth, closed = 0, False
            for ch in back[k + len("matches!"):]:
                depth += {"(": 1, ")": -1}.get(ch, 0)
                if depth == 0:
                    closed = True
                    break
            if not closed:
                continue
        publish.add(snake(m.group(1)))
    publish = {RUST_ALIASES.get(k, k) for k in publish}
    return accept - RUST_ONLY, publish - RUST_ONLY


def java_names(path):
    """Report and injury-type classes a Java step instantiates, sequence generators it pushes."""
    text = strip_comments(path.read_text(encoding="utf-8", errors="replace"))
    return (set(re.findall(r"\bnew\s+(Report\w+)\s*\(", text)),
            set(re.findall(r"\bnew\s+(InjuryType\w+)\s*\(", text)),
            set(re.findall(r"SequenceGenerator\.Type\.(\w+)", text)))


def rust_names(path):
    text = path.read_text(encoding="utf-8", errors="replace")
    cut = re.search(r"^#\[cfg\(test\)\]\s*\n\s*(?:pub\s+)?mod \w+", text, flags=re.M)
    if cut:
        text = text[:cut.start()]
    text = strip_comments(text)
    w = re.search(r"Self\(\s*crate::step::((?:\w+::)+)Step\w+::(?:new|default)\s*\(", text)
    if w and len(text) < 6000:
        inner = RUST.joinpath(*w.group(1).rstrip(":").split("::")).with_suffix(".rs")
        if inner.exists() and inner != path:
            return rust_names(inner)
    reports = set(re.findall(r"\b(Report[A-Z]\w+)\s*(?:::|\{)", text))
    injuries = set(re.findall(r"\b(InjuryType[A-Z]\w+)\b", text))
    gens = set(re.findall(r"\b([A-Z]\w+)(?:Gen)?::build_sequence", text))
    gens |= {re.sub(r"Gen$", "", g) for g in re.findall(r"\b([A-Z]\w+Gen)::build_sequence", text)}
    gens |= {"".join(p.capitalize() for p in g.rstrip("_").split("_"))
             for g in re.findall(r"generator::\w+::(\w+)::", text)}
    return reports, injuries, gens


def java_rolls(path):
    """Does the Java step roll dice itself (DiceRoller, an injury, a drop)?"""
    text = strip_comments(path.read_text(encoding="utf-8", errors="replace"))
    return bool(re.search(r"getDiceRoller\(\)|UtilServerInjury\.(handleInjury|dropPlayer|stunPlayer)\(", text))


def rust_rolls(path):
    """Does the Rust step use its rng (a draw, or handing it to a helper)?"""
    text = path.read_text(encoding="utf-8", errors="replace")
    cut = re.search(r"^#\[cfg\(test\)\]\s*\n\s*(?:pub\s+)?mod \w+", text, flags=re.M)
    if cut:
        text = text[:cut.start()]
    text = strip_comments(text)
    w = re.search(r"Self\(\s*crate::step::((?:\w+::)+)Step\w+::(?:new|default)\s*\(", text)
    if w and len(text) < 6000:
        inner = RUST.joinpath(*w.group(1).rstrip(":").split("::")).with_suffix(".rs")
        if inner.exists() and inner != path:
            return rust_rolls(inner)
    return bool(re.search(r"\brng\s*\.\s*\w+\(|[(,]\s*rng\s*[,)]|Some\(rng\)|&mut \*rng", text))


def rust_file(java_rel):
    parts = java_rel.split("/")
    name = re.sub(r"(?<=[a-z0-9])(?=[A-Z])", "_", parts[-1][:-5]).lower() + ".rs"
    top = RUST / parts[0] if len(parts) > 1 else RUST
    exact = top.joinpath(*[("move_" if p == "move" else p) for p in parts[1:-1]], name)
    if exact.exists():
        return exact
    # `StepThenIStartedBlastin` -> step_then_i_started_blastin.rs (a one-letter word)
    name2 = re.sub(r"(?<!^)(?=[A-Z])", "_", parts[-1][:-5]).lower() + ".rs"
    for n in (name, name2):
        hits = sorted(top.rglob(n)) if len(parts) > 1 else [RUST / n]
        hits = [h for h in hits if h.exists()]
        if hits:
            return hits[0]
    return None


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--edition")
    ap.add_argument("--kind", choices=["publish", "accept", "report", "injury", "pushes", "dice"])
    ap.add_argument("--java-only", action="store_true", help="list only keys Java has and Rust lacks")
    ap.add_argument("steps", nargs="*")
    a = ap.parse_args()

    classes = defaultdict(list)  # java rel path -> [(step id, edition)]
    for line in TABLE.read_text(encoding="utf-8").splitlines():
        if not line.strip() or line.startswith("#"):
            continue
        sid, _name, ed, rel = line.split("\t")
        if a.edition and ed != a.edition:
            continue
        if a.steps and sid not in a.steps:
            continue
        classes[rel].append((sid, ed))

    n = differ = missing_rust = 0
    totals = defaultdict(int)
    for rel in sorted(classes):
        jf = JAVA / rel
        rf = rust_file(rel)
        if not jf.exists():
            continue
        n += 1
        if rf is None:
            missing_rust += 1
            print(f"NO RUST FILE  {rel}")
            continue
        ja, jp = java_sets(jf)
        ra, rp = rust_sets(rf)
        jr, ji, jg = java_names(jf)
        rr, ri, rg = rust_names(rf)
        rows = []
        # class names are compared without case (InjuryTypeKTMCrowd / InjuryTypeKtmCrowd), and a
        # Rust alias such as `ReportCheeringFansBb2025` counts for its class
        up = lambda s: {x.upper() for x in s}
        jr, ji, jg = up(jr), up(ji), up(jg)
        rr = up(rr) | {re.sub(r"BB20\d\d$", "", x) for x in up(rr)}
        ri = up(ri) | {x.replace("_", "") for x in up(re.findall(r'"(InjuryType\w+)"', rf.read_text(encoding="utf-8", errors="replace")))}
        rg = up(rg)
        for kind, j, r in (("accept", ja, ra), ("publish", jp, rp),
                           ("report", jr, rr), ("injury", ji, ri), ("pushes", jg, rg)):
            if a.kind and kind != a.kind:
                continue
            if kind == "pushes" and a.kind != "pushes":
                continue  # the Rust side builds many sequences through step/sequences.rs helpers
            cls = rel.split("/")[-1][:-5]
            known = {k for k in j - r if (cls, kind, k) in KNOWN}
            totals["known (tracked elsewhere)"] += len(known)
            if j - r - known:
                rows.append(f"   {kind:7} only in Java: {', '.join(sorted(j - r - known))}")
                totals[kind + " only in Java"] += len(j - r - known)
            rust_only = {k for k in r - j if (cls, kind, k) not in UPSTREAM_CLASS_KEYS}
            if rust_only and not a.java_only:
                rows.append(f"   {kind:7} only in Rust: {', '.join(sorted(rust_only))}")
                totals[kind + " only in Rust"] += len(rust_only)
        if (not a.kind or a.kind == "dice") and java_rolls(jf) and not rust_rolls(rf):
            if ("%s" % rel.split("/")[-1][:-5], "dice", "") not in KNOWN:
                rows.append("   dice    Java rolls in this class (DiceRoller / handleInjury / dropPlayer); Rust never uses its rng")
                totals["dice only in Java"] += 1
        if rows:
            differ += 1
            eds = ",".join(sorted({e for _, e in classes[rel]}))
            print(f"{classes[rel][0][0]}  [{eds}]  {rel}  <->  {rf.relative_to(RUST).as_posix()}")
            print("\n".join(rows))
    print(f"\n{n} Java step classes, {differ} differ, {missing_rust} without a Rust file")
    for k in sorted(totals):
        print(f"   {totals[k]:4}  {k}")


if __name__ == "__main__":
    main()
