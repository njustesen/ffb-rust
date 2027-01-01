"""Accepted against listable action kinds, per waiting step (12-30, docs/fast/ACCEPTED_CODES.md).

    python -I docs/fast/tools/accepted_codes.py           writes the table
    python -I docs/fast/tools/accepted_codes.py --check   exits 1 when the table is stale or a
                                                          kind has no row

The oracle is the lister run with trials, so a kind that a step's `command` takes but that no
lister ever emits is invisible to it (USE_HATRED at StepBlockRoll until 12-30). This tool reads
the source of `crates/ffb-fast/src` and, for every step kind that `steps::command_bare`
dispatches:

  accepted - the `act::` kinds named in the closure of the step's `command` (the call graph of
             unported_sites.py, the step's own module and the helpers it calls), less the kinds
             an arm turns away at once (`act::K => Flow::Unported` / `return Flow::Unported`),
             and less the kinds `steps::command` gates to other steps (`a.kind == act::K &&
             e.step != StepId::S` and the `matches!` forms);
  listable - the `act::` kinds named in the arms of `legal::legal`'s `match step` for that step
             (each arm whose pattern names it, guards ignored, else the `_` arm), closed over
             the lister methods and functions of legal.rs and legal/ they call.

Every accepted kind that is not listable needs a row in accepted_unlisted.tsv:
    step <TAB> kind <TAB> verdict <TAB> reason
verdict: `client_never_sends` (the Java dialog or client state cited), `not_reached` (the step
never waits where the kind is read; say why), `alias` (the step plays the code as a listed one,
the same game after it), `no_op` (the step takes it and nothing changes: never listed),
`overapprox` (the name is in the closure but the step does not take it; say where),
`client_sends_to_list` (an open hole: the client sends it and the lister must list it, fast-core
work not done yet; its reason starts "OPEN HOLE" and cites the client). A kind
fixed by listing it leaves the table (its row goes stale and --check says so). Over-approximations only: the accepted
set can be too large (a helper shared by several steps), never too small within what the
regular expressions see.
"""

import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import unported_sites as us  # noqa: E402

ROOT = us.ROOT
SRC = us.SRC
OUT = os.path.join(ROOT, "docs", "fast", "ACCEPTED_CODES.md")
ROWS = os.path.join(HERE, "accepted_unlisted.tsv")

ACT = re.compile(r"\bact::([A-Z][A-Z0-9_]*)\b")
REFUSED_ARM = re.compile(r"\bact::([A-Z][A-Z0-9_]*)((?:\s*\|\s*(?:crate::rules::)?act::[A-Z][A-Z0-9_]*)*)\s*=>\s*(?:\{\s*)?(?:return\s+)?Flow::Unported")


def kinds_in(text):
    return set(ACT.findall(text))


def refused_in(text):
    out = set()
    for m in REFUSED_ARM.finditer(text):
        out.add(m.group(1))
        out.update(ACT.findall(m.group(2)))
    return out


def read(rel):
    with open(os.path.join(SRC, rel), encoding="utf-8") as fh:
        return fh.read()


def dispatch():
    """(StepId, module, fn) of `command_bare`'s arms."""
    text = us.masked(us.code_of(read("steps/mod.rs")))
    i = text.index("fn command_bare")
    body = text[i : us.match_brace(text, text.index("{", i))]
    out = []
    for m in re.finditer(r"StepId::(\w+)\s*=>\s*((?:\w+::)*)(\w+)\s*\(\s*ctx", body):
        segs = [s for s in m.group(2).split("::") if s and s != "crate"]
        out.append((m.group(1), segs[-1] if segs else "steps", m.group(3)))
    return out


def gates():
    """kind -> set of StepIds it is allowed at (`steps::command`'s gates before `command_bare`)."""
    text = us.masked(us.code_of(read("steps/mod.rs")))
    i = text.index("pub fn command<")
    j = text.index("command_bare(ctx, e, a, fx)", i)
    body = text[i:j]
    allowed = {}
    for m in re.finditer(r"\bif\b(.*?)\{\s*return\s+Flow::Unported\s*;\s*\}", body, re.S):
        cond = m.group(1)
        # One clause per `||` at the top level of the condition.
        depth, start, clauses = 0, 0, []
        for k, c in enumerate(cond):
            if c in "([{":
                depth += 1
            elif c in ")]}":
                depth -= 1
            elif c == "|" and depth == 0 and cond[k : k + 2] == "||":
                clauses.append(cond[start:k])
                start = k + 2
        clauses.append(cond[start:])
        for cl in clauses:
            if "e.step" not in cl or ("!=" not in cl and "!matches!" not in cl):
                continue
            ks = kinds_in(cl)
            steps = set(re.findall(r"StepId::(\w+)", cl))
            for k in ks:
                allowed.setdefault(k, set()).update(steps)
    return allowed


def lister_kinds():
    """StepId -> listable kinds; and the `_` arm's kinds."""
    files = ["legal.rs"] + ["legal/" + f for f in sorted(os.listdir(os.path.join(SRC, "legal"))) if f.endswith(".rs")]
    fns = {}
    texts = {}
    for rel in files:
        m = us.masked(us.code_of(read(rel)))
        texts[rel] = m
        for fm in re.finditer(r"\bfn\s+(\w+)", m):
            o = us.body_open(m, fm.end())
            if o is None:
                continue
            fns.setdefault(fm.group(1), []).append(m[o : us.match_brace(m, o)])
    memo = {}

    def closed(name, seen):
        if name in memo:
            return memo[name]
        if name in seen:
            return set()
        seen = seen | {name}
        out = set()
        for body in fns.get(name, []):
            out |= kinds_in(body)
            for c in set(re.findall(r"(?:\bl|\bself)\s*\.\s*(\w+)\s*\(", body)) | set(re.findall(r"(?<![\w.:])(\w+)\s*\(", body)):
                if c in fns and c != name and c not in ("legal", "trial", "decode", "encode"):
                    out |= closed(c, seen)
        memo[name] = out
        return out

    m = texts["legal.rs"]
    i = m.index("pub fn legal<")
    body = m[i : us.match_brace(m, m.index("{", i))]
    j = body.index("match step {")
    arms_text = body[j + len("match step {") : us.match_brace(body, body.index("{", j)) - 1]
    # Split into arms at depth 0: a pattern up to `=>`, then a body (a block or an expression up
    # to the `,` at depth 0).
    arms = []
    k, n = 0, len(arms_text)
    while k < n:
        while k < n and arms_text[k] in " \t\r\n,":
            k += 1
        if k >= n:
            break
        depth, p = 0, k
        while p < n:
            c = arms_text[p]
            if c in "([{":
                depth += 1
            elif c in ")]}":
                depth -= 1
            elif depth == 0 and arms_text[p : p + 2] == "=>":
                break
            p += 1
        pattern = arms_text[k:p]
        q = p + 2
        while q < n and arms_text[q] in " \t\r\n":
            q += 1
        if q < n and arms_text[q] == "{":
            end = us.match_brace(arms_text, q)
        else:
            depth, end = 0, q
            while end < n:
                c = arms_text[end]
                if c in "([{":
                    depth += 1
                elif c in ")]}":
                    depth -= 1
                elif c == "," and depth == 0:
                    break
                end += 1
        arms.append((pattern, arms_text[q:end]))
        k = end + 1

    def arm_kinds(b):
        out = kinds_in(b)
        for c in set(re.findall(r"(?:\bl)\s*\.\s*(\w+)\s*\(", b)) | set(re.findall(r"(?<![\w.:])(\w+)\s*\(", b)):
            if c in fns and c not in ("legal", "trial", "decode", "encode"):
                out |= closed(c, frozenset())
        return out

    per = {}
    unguarded = set()
    fallback = set()
    for pattern, b in arms:
        head = pattern.split(" if ")[0]
        steps = re.findall(r"StepId::(\w+)", head)
        ks = arm_kinds(b)
        if pattern.strip().startswith("_"):
            fallback |= ks
        for s in steps:
            per.setdefault(s, set()).update(ks)
            if " if " not in pattern:
                unguarded.add(s)
    # A step whose every arm has a guard falls to the `_` arm when no guard holds.
    for s in per:
        if s not in unguarded:
            per[s] |= fallback
    return per, fallback


def kind_names():
    """The action kinds: `pub const NAME: u8` of `rules.rs`'s `act` module (not the flag bits)."""
    text = read("rules.rs")
    i = text.index("pub mod act")
    body = text[i : us.match_brace(text, text.index("{", i))]
    return set(re.findall(r"pub const ([A-Z][A-Z0-9_]*)\s*:\s*u8\s*=", body))


def read_rows():
    rows = {}
    if not os.path.exists(ROWS):
        return rows
    with open(ROWS, encoding="utf-8") as fh:
        for line in fh:
            line = line.rstrip("\n")
            if not line.strip() or line.startswith("#"):
                continue
            parts = line.split("\t")
            if len(parts) < 4:
                continue
            rows[(parts[0], parts[1])] = (parts[2], parts[3])
    return rows


def analyse():
    fns, _ = us.load()
    edges = us.resolve(fns)
    by_id = {id(f): f for f in fns}
    allowed = gates()
    per, fallback = lister_kinds()
    kinds = kind_names()
    out = []
    for step, module, name in dispatch():
        roots = us.module_fn(fns, module, name)
        if not roots:
            continue
        clo = us.closure(roots, edges, by_id)
        acc = set()
        refused = set()
        for f in clo:
            acc |= kinds_in(f.body)
            if f in roots:
                refused |= refused_in(f.body)
        acc -= refused
        acc = {k for k in acc if k in kinds and (k not in allowed or step in allowed[k])}
        listable = per.get(step, fallback) if step in per else fallback
        for k in sorted(acc - listable):
            out.append((step, k))
    return out


def render(missing, rows):
    lines = [
        "# Accepted but never listed: action kinds per waiting step",
        "",
        "Generated by `docs/fast/tools/accepted_codes.py` (do not edit; the rows live in",
        "`docs/fast/tools/accepted_unlisted.tsv`). For each step kind `steps::command_bare`",
        "dispatches: the `act::` kinds its `command` closure names (less the arms that turn a kind",
        "away at once and the kinds `steps::command` gates to other steps) that no arm of",
        "`legal::legal` for that step can emit. The oracle is the same lister with trials, so these",
        "are the codes it cannot see. Each needs a verdict.",
        "",
        "| step | kind | verdict | reason |",
        "|---|---|---|---|",
    ]
    unclassified = []
    for step, k in missing:
        v = rows.get((step, k))
        if v is None:
            unclassified.append((step, k))
            lines.append(f"| {step} | {k} | **unclassified** | |")
        else:
            lines.append(f"| {step} | {k} | {v[0]} | {v[1].replace('|', '/')} |")
    stale = sorted(set(rows) - set(missing))
    lines += ["", f"{len(missing)} accepted-unlisted kinds; {len(unclassified)} unclassified; {len(stale)} rows no longer needed."]
    for s in stale:
        lines.append(f"- stale row: {s[0]} {s[1]}")
    lines += ["", "## Fixed by this table's first run (12-30), each with a unit test", ""]
    lines += ["| step | kind | the client's command | test |", "|---|---|---|---|"]
    lines += [f"| {a} | {b} | {c} | `{d}` |" for a, b, c, d in FIXED]
    lines += ["", "## Listed, reached by no coverage set", ""] + [f"- {n}" for n in NOTES]
    return "\n".join(lines) + "\n", unclassified, stale


# The holes the first run found and fixed (the lister lists them now, so they are no longer
# rows); kept here as the record.
FIXED = [
    ("BlockRoll", "USE_HATRED", "the block dialog's Hatred button (DialogBlockRollPropertiesHandler :99-100), when offered", "a_block_roll_lists_the_hatred_re_roll"),
    ("InitSelecting", "ACKNOWLEDGE", "the end of a committed unmoved blitz: the deselect and DialogConfirmEndAction's yes as one code (StepInitSelecting :103-106, :149-154); the bridge sends the engine both (legal_bridge::pre_command)", "a_committed_blitz_lists_the_confirmed_end"),
    ("HitAndRun", "END_TURN", "the decline (HitAndRunLogicModule :46-49); SELECT_NONE, a wait that changed nothing, is no longer listed", "hit_and_run_lists_the_decline"),
    ("Trickster", "END_TURN", "END_MOVE at the square wait (TricksterLogicModule :58-61)", "the_square_wait_lists_the_end_of_the_move"),
    ("InitPunt", "END_TURN, END_PLAYER_ACTION", "the PUNT state's ends (PuntLogicModule, a MoveLogicModule) at the square wait", "init_punt_lists_the_ends_at_the_square_wait"),
    ("InitMoving", "BLITZ_MOVE, BLOCK", "the BLITZ state's move and block (BlitzLogicModule :77, BlockLogicExtension :202-208)", "a_blitzer_at_init_moving_lists_the_blitz_move_and_the_block"),
]

NOTES = [
    "92 RE_ROLL_MODIFIER_CHOICE at StepJump (Swift as the Breeze): listed by the generic arm "
    "(`jump::modifier_option`); only the star Jordell Freshbreeze holds the skill "
    "(`data/star_players/bb2025.json`, spelled \"Swift As The Breeze\"). Covered by the unit test `jump::tests::the_modifier_choice_is_listed` "
    "(list, oracle and trial at the 1121 leap's modifier choice) and the command tests "
    "`swift_as_the_breeze_is_a_modifier_option` from the Java class (StepJump :206-236, :398-415, :524-538).",
]


def main(argv):
    missing = analyse()
    rows = read_rows()
    text, unclassified, stale = render(missing, rows)
    if "--check" in argv:
        old = open(OUT, encoding="utf-8").read() if os.path.exists(OUT) else ""
        bad = False
        if old.replace("\r\n", "\n") != text:
            print("stale: docs/fast/ACCEPTED_CODES.md - run python -I docs/fast/tools/accepted_codes.py")
            bad = True
        if unclassified:
            print(f"unclassified: {len(unclassified)} " + " ".join(f"{s}:{k}" for s, k in unclassified))
            bad = True
        if stale:
            print(f"stale rows: {len(stale)} " + " ".join(f"{s}:{k}" for s, k in stale))
            bad = True
        if bad:
            return 1
        print(f"ACCEPTED_CODES.md up to date: {len(missing)} accepted-unlisted kinds, all classified")
        return 0
    with open(OUT, "w", encoding="utf-8", newline="\n") as fh:
        fh.write(text)
    print(f"wrote {OUT}: {len(missing)} accepted-unlisted kinds, {len(unclassified)} unclassified, {len(stale)} stale rows")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
