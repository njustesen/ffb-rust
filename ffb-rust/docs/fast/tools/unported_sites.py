"""Inventory of the fast core's unported and refusal sites (m37, docs/fast/UNPORTED_SITES.md).

Run from anywhere with `python -I docs/fast/tools/unported_sites.py` (writes the table) or with
`--check` (exits 1 when the table is stale). Reads the source of `crates/ffb-fast/src` only.

A *site* is a place in the code (outside the unit-test module, outside comments) that stops
native play:
  - `flow`: a `Flow::Unported` that is produced (not one compared with `==` / `!=` or matched);
  - `recv`: a `Recv::Unknown` that is produced (a parameter the payload cannot hold);
  - `err`:  an `Unported("...")` built (the helpers' error, turned into `Flow::Unported` by the
    caller).

Each site gets:
  - its file, enclosing function (inline module path included) and line;
  - the condition: the statement that reaches it (the site's line, and the lines above it back to
    the `if` / `match` arm / `let ... else` that opens it);
  - its *phase*, from a call graph of the crate (names resolved as described at `resolve`):
      post-die  - reachable from a step's `start` or `set_param` (or the fast path's tail): it can
                  run after a trial's first die, so it decides whether `legal()` may stop there;
      decision  - reachable only from a step's `command` (or the fast path's shortcut): it runs on
                  the command a trial applies, before the machine moves on;
      other     - reachable from neither (helpers of legal.rs, the bridge's loaders, dead code);
  - its class, from `CLASS_RULES` (first match) or `unclassified`:
      a  impossible by construction (a bad argument, a state the steps never make);
      b  a rule that exists in the engine and can occur in bb2025 play, not ported;
      c  not bb2025 / not fielded (other edition, dead option, a step kind never reached);
      d  a command refused at the decision (the agent's action is not one the step takes as the
         fast core holds it; the legal lists do not list it).

Per step kind it also reports whether the step's `start` closure is free of sites (`clean`), and
the greatest set of kinds whose start closure is free and which push only such kinds (the
`early-stop` set): a trial whose remaining stack is all of that set cannot reach a site any more.
"""

import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, "..", "..", ".."))
SRC = os.path.join(ROOT, "crates", "ffb-fast", "src")
OUT = os.path.join(ROOT, "docs", "fast", "UNPORTED_SITES.md")

# ── Source reading (the same cuts as tests/unported_sites.rs) ───────────────────────────────


def code_of(text):
    """The text with each line cut at `//`, and every `#[cfg(test)]` item blanked (the attribute
    to the end of the item it is on: its matching `}`, or its `;` when no `{` comes first). The
    lines stay where they are. tests/unported_sites.rs does the same."""
    code = "\n".join(line.split("//", 1)[0] for line in text.split("\n"))
    out = list(code)
    start = 0
    while True:
        i = code.find("#[cfg(test)]", start)
        if i < 0:
            break
        j = i + len("#[cfg(test)]")
        n = len(code)
        while j < n and code[j] not in "{;":
            j += 1
        if j < n and code[j] == "{":
            depth = 0
            while j < n:
                if code[j] == "{":
                    depth += 1
                elif code[j] == "}":
                    depth -= 1
                    if depth == 0:
                        break
                j += 1
        end = min(j + 1, n)
        for k in range(i, end):
            if out[k] != "\n":
                out[k] = " "
        start = end
    return "".join(out)


def masked(code):
    """`code` with string and char literal contents blanked (same length, same lines)."""
    out = list(code)
    i, n = 0, len(code)
    while i < n:
        c = code[i]
        if c == '"':
            j = i + 1
            while j < n and code[j] != '"':
                if code[j] == "\\":
                    j += 1
                j += 1
            for k in range(i + 1, min(j, n)):
                if out[k] != "\n":
                    out[k] = " "
            i = j + 1
            continue
        if c == "'":
            m = re.match(r"'(?:\\.|[^\\'\n])'", code[i:])
            if m:
                for k in range(i + 1, i + len(m.group(0)) - 1):
                    out[k] = " "
                i += len(m.group(0))
                continue
        i += 1
    return "".join(out)


def is_ident(c):
    return c.isalnum() or c == "_"


TOKENS = (("flow", "Flow::Unported"), ("recv", "Recv::Unknown"), ("err", 'Unported("'))


def produced(code, start, end):
    """Whether the token at `start..end` is produced, not compared (`==`, `!=`) or matched
    (`=>`, `|` after it)."""
    j = start - 1
    while j >= 0 and code[j] in " \t\r\n":
        j -= 1
    if j >= 1 and code[j - 1 : j + 1] in ("==", "!="):
        return False
    k = end
    while k < len(code) and code[k] in " \t\r\n":
        k += 1
    if code[k : k + 2] == "=>" or (code[k : k + 1] == "|" and code[k : k + 2] != "||"):
        return False
    return True


def sites_in(code):
    """(kind, offset) of every site of `code` (comment-free, test-cut)."""
    out = []
    for kind, tok in TOKENS:
        start = 0
        while True:
            i = code.find(tok, start)
            if i < 0:
                break
            start = i + len(tok)
            before = code[i - 1] if i > 0 else " "
            if is_ident(before):
                continue
            if kind != "err" and i + len(tok) < len(code) and is_ident(code[i + len(tok)]):
                continue
            if kind == "err" or produced(code, i, i + len(tok)):
                out.append((kind, i))
    out.sort(key=lambda s: s[1])
    return out


# ── Items: modules, impls, functions ────────────────────────────────────────────────────────


def match_brace(m, i):
    """Offset after the `}` that closes the `{` at `i` of masked text `m`."""
    depth = 0
    n = len(m)
    while i < n:
        c = m[i]
        if c == "{":
            depth += 1
        elif c == "}":
            depth -= 1
            if depth == 0:
                return i + 1
        i += 1
    return n


def body_open(m, i):
    """The `{` that opens the item whose header starts at `i`, or None for a `;` item."""
    depth = 0
    n = len(m)
    while i < n:
        c = m[i]
        if c in "([<":
            depth += 1
        elif c in ")]>":
            if not (c == ">" and i > 0 and m[i - 1] == "-"):
                depth = max(0, depth - 1)
        elif c == "{" and depth == 0:
            return i
        elif c == ";" and depth == 0:
            return None
        i += 1
    return None


class Fn:
    def __init__(self, path, mods, name, start, end, line, impl):
        self.path, self.mods, self.name = path, mods, name
        self.start, self.end, self.line, self.impl = start, end, line, impl
        self.calls = []  # (qualifier or None, name, is_method)
        self.steps = set()  # StepId names on push lines / in sequence builders
        self.sites = []
        self.undecided = 0  # `None` / `?` answers of an undecided helper (see parse_file)

    @property
    def module(self):
        return self.mods[-1]

    @property
    def qual(self):
        return "::".join(self.mods[1:] + [self.name]) if len(self.mods) > 1 else self.name

    def key(self):
        return (self.path, self.qual, self.line)


def file_module(rel):
    base = os.path.splitext(os.path.basename(rel))[0]
    if base == "mod":
        return os.path.basename(os.path.dirname(rel))
    if base == "lib":
        return "crate"
    return base


# A call: the whole path before the name (its last segment is the qualifier). A path behind `$`
# (a macro's `$m::f(`) is not seen: the dispatch macros of steps/mod.rs call every step, and
# what they reach at run time is the stack's own steps, which the per-step closures cover.
CALL = re.compile(r"(?<![\w.$:])((?:\w+\s*::\s*)*)(\w+)\s*(?:::\s*<[^;{}()]*?>\s*)?\(")
METHOD = re.compile(r"\.\s*(\w+)\s*(?:::\s*<[^;{}()]*?>\s*)?\(")
STEPID = re.compile(r"\bStepId::(\w+)")
KEYWORDS = {"if", "while", "match", "for", "return", "loop", "fn", "Some", "Ok", "Err", "None", "as", "in", "let", "move"}


def parse_file(rel, text):
    code = code_of(text)
    m = masked(code)
    line_starts = [0]
    for i, c in enumerate(code):
        if c == "\n":
            line_starts.append(i + 1)

    def line_of(off):
        lo, hi = 0, len(line_starts) - 1
        while lo < hi:
            mid = (lo + hi + 1) // 2
            if line_starts[mid] <= off:
                lo = mid
            else:
                hi = mid - 1
        return lo + 1

    # Spans of inline modules and impl blocks.
    mods = []
    for mm in re.finditer(r"\bmod\s+(\w+)\s*\{", m):
        o = m.index("{", mm.start())
        mods.append((mm.start(), match_brace(m, o), mm.group(1)))
    impls = []
    for im in re.finditer(r"\bimpl\b", m):
        o = body_open(m, im.end())
        if o is None:
            continue
        header = m[im.end() : o]
        names = re.findall(r"(\w+)", header.split(" for ")[-1])
        ty = next((n for n in names if n[0].isupper() and n not in ("Self",)), names[0] if names else "?")
        impls.append((im.start(), match_brace(m, o), ty))
    fns = []
    top = file_module(rel)
    for fm in re.finditer(r"\bfn\s+(\w+)", m):
        o = body_open(m, fm.end())
        if o is None:
            continue
        end = match_brace(m, o)
        mpath = [top] + [name for (s, e, name) in sorted(mods) if s <= fm.start() < e]
        impl = None
        for s, e, ty in impls:
            if s <= fm.start() < e:
                impl = ty
        f = Fn(rel, mpath, fm.group(1), o, end, line_of(fm.start()), impl)
        fns.append(f)
    # Calls, and the step kinds a body pushes, per function (a nested function's calls count
    # for its parent too: an over-approximation).
    for f in fns:
        body = m[f.start : f.end]
        f.body = body
        # (12-29) The function draws a die itself (F17.1 close-out: a `dice` method other than
        # `report`, outside the report blocks; `draws_die`).
        f.rolls = draws_die(body)
        for cm in CALL.finditer(body):
            segs = [x for x in re.split(r"\s*::\s*", cm.group(1)) if x]
            q, name = (segs[-1] if segs else None), cm.group(2)
            if name in KEYWORDS or (q is None and name[0].isupper()):
                continue
            pre = body[max(0, cm.start() - 3) : cm.start()]
            if pre.endswith("fn "):
                continue
            f.calls.append((q, name, False))
        for mm2 in METHOD.finditer(body):
            f.calls.append((None, mm2.group(1), True))
        for line in body.split("\n"):
            if rel.endswith("seqs.rs") or "push" in line or "seq.add" in line:
                for sm in STEPID.finditer(line):
                    f.steps.add(sm.group(1))
    # Undecided helpers: a function whose doc comment says its `None` means "not decided" (or
    # unported / not held); its `None` answers are the origins of the `helper` sites of callers.
    raw = text.split("\n")
    for f in fns:
        doc = []
        j = f.line - 2
        while j >= 0 and raw[j].strip().startswith(("///", "#[")):
            doc.insert(0, raw[j].strip())
            j -= 1
        d = " ".join(doc)
        if re.search(r"`None`[^.]{0,40}(not decided|not ported|unported|not held|cannot|refus)", d):
            body = m[f.start : f.end]
            f.undecided = len(re.findall(r"\breturn\s+None\b|=>\s*None\b|\{\s*None\s*\}|\?", body))
    # Sites, each to its innermost function.
    sites = []
    raw_lines = text.split("\n")
    code_lines = code.split("\n")
    for kind, off in sites_in(code):
        owner = None
        for f in fns:
            if f.start <= off < f.end and (owner is None or f.start >= owner.start):
                owner = f
        ln = line_of(off)
        site = Site(rel, owner, kind, ln, condition(code_lines, ln), context_comment(raw_lines, ln))
        site.off = off
        # (m37) A class-c site the entry refuses (`entry::class_c`): a `debug_assert!` whose
        # message says "refused at entry" within the six lines above the site (or on its line).
        window = "\n".join(raw_lines[max(0, ln - 7) : ln])
        site.asserted = "debug_assert" in window and "refused at entry" in window
        sites.append(site)
        if owner is not None:
            owner.sites.append(site)
    return fns, sites


class Site:
    def __init__(self, path, fn, kind, line, cond, note):
        self.path, self.fn, self.kind, self.line, self.cond, self.note = path, fn, kind, line, cond, note
        self.phase = "other"
        self.cls = "unclassified"
        self.rule = ""
        self.key = None  # the parameter key a `recv` site guards
        self.asserted = False  # a class-c site behind a "refused at entry" debug_assert

    @property
    def fn_name(self):
        return self.fn.qual if self.fn else "(top level)"

    @property
    def form(self):
        """`helper`: the site answers a helper's "not decided" (`None`, `Err`, `Unknown`, a failed
        store); it goes when the helper's own sites go. `own`: the step's own condition."""
        if PROPAGATE.search(self.cond):
            return "helper"
        return "own"


PROPAGATE = re.compile(r"None\s*=>|Err\([^)]*\)\s*=>|\blet\s+(Some|Ok)\(.*\belse\b|\.is_err\(\)|\.is_none\(\)|Offer::Unknown|\?\s*\{|unpack\(")


def condition(code_lines, ln):
    """The statement that reaches line `ln`: its line, and the lines above back to the one that
    opens it (an `if`, `match` arm, `let ... else`, `else`), at most six lines."""
    i = ln - 1
    text = code_lines[i].strip()
    parts = [text]
    opener = re.compile(r"^(\}?\s*(else\s+)?if\b|let\b|match\b|.*=>|else\b|Some\(|None\b|Err\(|Ok\(|_\s*=>|while\b|for\b)")
    if not opener.match(text) and not re.match(r"^(\w+::)*\w+.*=>", text):
        j = i - 1
        while j >= 0 and len(parts) < 6:
            t = code_lines[j].strip()
            if not t:
                j -= 1
                continue
            parts.insert(0, t)
            if opener.match(t) or t.endswith("{") and not t.endswith("({"):
                break
            j -= 1
    s = " ".join(parts)
    s = re.sub(r"\s+", " ", s)
    return s[:220]


def context_comment(raw_lines, ln):
    """The `//` comment lines just above line `ln` (or on it), joined; up to 300 characters."""
    out = []
    j = ln - 1
    tail = raw_lines[j].split("//", 1)
    if len(tail) == 2 and tail[1].strip():
        out.append(tail[1].strip().lstrip("/! "))
    j -= 1
    seen = 0
    while j >= 0 and seen < 8:
        t = raw_lines[j].strip()
        if t.startswith("//"):
            out.insert(0, t.lstrip("/! "))
        elif re.match(r"^(if|\}|else|let|match|.*=>|&&|\|\|)", t) and seen < 4:
            pass
        else:
            break
        seen += 1
        j -= 1
    return re.sub(r"\s+", " ", " ".join(out))[:300]


# ── The crate ───────────────────────────────────────────────────────────────────────────────


def rust_files():
    out = []
    for d, _, files in os.walk(SRC):
        for f in files:
            if f.endswith(".rs"):
                out.append(os.path.join(d, f))
    return sorted(out)


PUBLISH = re.compile(r"\b(?:publish|then_publish)\(\s*(?:ParamKey|K)::(\w+)\s*,\s*(.*?)\)\s*;")
INIT = re.compile(r"\(\s*(?:ParamKey|K)::(\w+)\s*,\s*([^()]*(?:\([^()]*\)[^()]*)*)\)")
KEY = re.compile(r"\b(?:ParamKey|K)::(\w+)")
PUBLISHERS = {}  # key -> [(kind, file, line, expression)]


def load():
    fns, sites = [], []
    PUBLISHERS.clear()
    for p in rust_files():
        rel = os.path.relpath(p, os.path.join(ROOT, "crates", "ffb-fast")).replace("\\", "/")
        with open(p, encoding="utf-8") as fh:
            text = fh.read()
        f, s = parse_file(rel, text)
        fns += f
        sites += s
        # Who publishes which key (outside tests), and the sequences' build parameters.
        code_lines = code_of(text).split("\n")
        for i, line in enumerate(code_lines):
            for m in PUBLISH.finditer(line):
                PUBLISHERS.setdefault(m.group(1), []).append(("publish", rel, i + 1, m.group(2).strip()))
            if rel.endswith(("seqs.rs", "seq.rs")) or "seq.add" in line:
                for m in INIT.finditer(line):
                    PUBLISHERS.setdefault(m.group(1), []).append(("init", rel, i + 1, m.group(2).strip()))
        # The key a `recv` site guards: the nearest key named above it in its function.
        for site in s:
            if site.kind != "recv" or site.fn is None:
                continue
            first = site.fn.line
            for j in range(site.line - 1, first - 2, -1):
                ks = KEY.findall(code_lines[j]) if j >= 0 else []
                if ks:
                    site.key = ks[-1]
                    break
    return fns, sites


# The driver and the lists call steps generically (`R::start`); they are not step code. Their
# functions are kept out of name resolution so a generic call does not reach every step.
NOT_STEP_CODE = ("src/machine.rs", "src/legal.rs", "src/legal/", "src/counters.rs", "src/stack.rs")
DISPATCHERS = ("start", "command", "command_bare", "set_param", "set_param_wired", "init_param")


def resolve(fns):
    """Edges of the call graph. A call `q::f(` goes to the functions named `f` of module `q`
    (a file or an inline module; `self` the caller's module; an upper-case `q` the functions
    named `f` of `impl q` blocks; an unknown `q` every function named `f`); a bare `f(` to the
    caller's module, else its file, else every function named `f`; a method `.f(` to every
    function named `f` inside an `impl`. Over-approximations only (a reachable set may be too
    large, never too small, within what the regular expressions see)."""
    by_name = {}
    for f in fns:
        if f.path.startswith(NOT_STEP_CODE):
            continue
        # The dispatchers hand a call to the step kind of the entry they are given: from step
        # code that is an entry of a sequence being built or pushed, whose kind's own roots
        # (`start`, `set_param`, `init_param`) are in the per-step closures. Not resolved.
        if f.path == "src/steps/mod.rs" and f.impl is None and f.name in DISPATCHERS:
            continue
        by_name.setdefault(f.name, []).append(f)
    module_names = set()
    for f in fns:
        module_names.update(f.mods)
    edges = {}
    for f in fns:
        out = set()
        for q, name, method in f.calls:
            cands = by_name.get(name, [])
            if not cands:
                continue
            if method:
                chosen = [c for c in cands if c.impl is not None]
            elif q is None:
                chosen = [c for c in cands if c.mods == f.mods and c.impl is None]
                if not chosen:
                    chosen = [c for c in cands if c.path == f.path and c.impl is None]
                if not chosen:
                    chosen = [c for c in cands if c.impl is None]
            elif q == "self":
                chosen = [c for c in cands if c.mods == f.mods]
            elif q in ("super", "crate"):
                chosen = cands
            elif q in module_names:
                chosen = [c for c in cands if c.module == q and c.impl is None]
            elif q[0].isupper():
                chosen = [c for c in cands if c.impl == q] if q != "Self" else [c for c in cands if c.impl == f.impl]
            else:
                chosen = cands
            for c in chosen:
                if c is not f:
                    out.add(id(c))
        edges[id(f)] = out
    return edges


def closure(roots, edges, by_id):
    seen = set()
    stack = [id(r) for r in roots]
    while stack:
        x = stack.pop()
        if x in seen:
            continue
        seen.add(x)
        stack.extend(edges.get(x, ()))
    return [by_id[x] for x in seen]


def wired(fns):
    """(StepId, module) of the `wired!` list of steps/mod.rs, with the three kinds wired by hand."""
    with open(os.path.join(SRC, "steps", "mod.rs"), encoding="utf-8") as fh:
        text = fh.read()
    body = text[text.index("wired! {") :]
    body = body[: body.index("}")]
    pairs = re.findall(r"(\w+)\s*=>\s*(\w+)", body)
    aliases = dict(re.findall(r"(\w+)\s+as\s+(\w+)", text))
    inv = {v: k for k, v in aliases.items()}
    out = [(sid, inv.get(m, m)) for sid, m in pairs]
    out += [("InitSelecting", "init_selecting"), ("GotoLabel", "goto_label")]
    return out


def module_fn(fns, module, name):
    return [f for f in fns if f.module == module and f.name == name and f.impl is None]


# ── Classes ─────────────────────────────────────────────────────────────────────────────────

# (class, rule name, predicate on the site). First match wins. A predicate sees the site's
# file, function, condition and the comment above it.
def _has(s, *words):
    t = (s.cond + " " + s.note).lower()
    return any(w.lower() in t for w in words)


CLASS_RULES = [
    ("c", "a gate the entry refuses (`entry::class_c`), debug-asserted at the site",
     lambda s: s.asserted),
    # (m37 round 4) Class a by construction: the refusal's own branch opens with
    # `debug_assert!(false, ..)` (the comment above it says why it cannot happen).
    ("a", "impossible by construction, debug-asserted in the refusal's branch",
     lambda s: "debug_assert!(false" in s.cond),
    ("a", "dispatch: unported step kind (machine checks `ported` first)",
     lambda s: s.path == "src/steps/mod.rs" and s.fn_name in ("start", "command_bare") and s.cond.startswith("_ =>")),
    ("d", "dispatch: action kind another step reads",
     lambda s: s.path == "src/steps/mod.rs" and s.fn_name == "command"),
    ("a", "argument out of range / bad slot / bad code",
     lambda s: re.search(r"(>=|<)\s*(crate::board::)?(SLOTS|SkillId::COUNT|PlayerAction::COUNT|keyword::COUNT|TEAM_SLOTS)\b|\bNO_SLOT\b|is_none\(\)|valid\(|pair_valid|from_u8|to_word|NO_PLAYER", s.cond) is not None
     and re.search(r"has_(prop|skill)|Unported\(\"", s.cond) is None
     and s.phase == "decision"),
    # (m37 round 4) `moves::update_move_squares` never errs: its `Result` is kept for the callers.
    ("a", "`update_move_squares` never errs (moves.rs: nothing is unported)",
     lambda s: "update_move_squares(" in s.cond and ".is_err()" in s.cond),
    ("a", "a buffer or capacity of the fast state (`is_err` of a capped store)",
     lambda s: re.search(r"\.is_err\(\)|Err\(_\)|overflow|is_full|capacity", s.cond) is not None and not _has(s, "not ported", "unported")),
    ("c", "other edition / not bb2025 / never fielded (said so at the site)",
     lambda s: _has(s, "bb2016", "bb2020", "other edition", "not bb2025", "never fielded", "not fielded", "no bb2025", "dead option", "never reached", "no set reaches")),
    ("d", "command refused at the decision",
     lambda s: s.phase == "decision" and (s.fn and s.fn.name in ("command", "command_bare") or "a.kind" in s.cond or "a.a" in s.cond or "a.b" in s.cond)),
    ("b", "a rule of the engine not ported (said so at the site)",
     lambda s: _has(s, "not ported", "is not ported", "not there yet")),
    ("b", "a skill's rule not ported (the skill or property the condition names)",
     lambda s: s.form == "own" and s.kind == "flow" and re.search(r"(has_skill|has_prop|has_unused_skill_with|has\()\s*\(?\s*(SkillId::|prop::)", s.cond) is not None),
    ("b", "a re-roll offer or choice the fast core does not decide (`reroll.rs` `Offer::Unknown` / `Choice::Unknown`)",
     lambda s: re.search(r"(Offer|Choice)::Unknown", s.cond) is not None),
    # Everything else is left `unclassified`: a `Recv::Unknown` (a value the payload cannot hold:
    # (a) when every publisher's value fits, else (b)), a `None` / `Err` of a helper (the
    # helper's own sites decide), a skill or state condition the comment does not name. Each is
    # read against the engine step before it gets a class.
]


CLASSES_FILE = os.path.join(HERE, "unported_classes.tsv")


def read_overrides():
    """Hand classes: tab-separated `file  function  condition-substring  class  reason`, one site
    or group a line (`#` comments). The first row whose file and function equal the site's and
    whose substring occurs in its condition gives the class; rows come before CLASS_RULES."""
    rows = []
    if not os.path.exists(CLASSES_FILE):
        return rows
    with open(CLASSES_FILE, encoding="utf-8") as fh:
        for line in fh:
            line = line.rstrip("\n")
            if not line.strip() or line.startswith("#"):
                continue
            parts = line.split("\t")
            if len(parts) < 5:
                raise SystemExit(f"unported_classes.tsv: bad row {line!r}")
            rows.append(parts[:5])
    return rows


OVERRIDES = []


def classify(s):
    for path, fn, sub, cls, reason in OVERRIDES:
        if path == s.path and fn == s.fn_name and sub in s.cond:
            s.cls, s.rule = cls, "hand: " + reason
            return
    for cls, name, pred in CLASS_RULES:
        try:
            if pred(s):
                s.cls, s.rule = cls, name
                return
        except Exception:
            pass
    s.cls, s.rule = "unclassified", ""


# ── Report ──────────────────────────────────────────────────────────────────────────────────


def blocks_early_stop(s):
    """Whether a site in a step's start closure keeps the kind out of the early-stop set: every
    class but a (impossible by construction), c (asserted) (refused at entry, the gate proven by
    `entry::assert_refused_at_entry`) and (m37 r12) d (a command the legal lists never offer,
    proven by the legal oracle, which plays every early-stopped trial to its end)."""
    return not (s.cls == "a" or (s.cls == "c" and s.asserted) or s.cls == "d")


def analyse():
    OVERRIDES[:] = read_overrides()
    fns, sites = load()
    by_id = {id(f): f for f in fns}
    edges = resolve(fns)
    steps = wired(fns)
    post_roots, dec_roots = [], []
    step_start = {}
    for sid, mod in steps:
        st = module_fn(fns, mod, "start") + module_fn(fns, mod, "set_param") + module_fn(fns, mod, "init_param")
        if mod == "goto_label":
            st = module_fn(fns, "goto_label", "flow") + module_fn(fns, "goto_label", "set_param")
        step_start[sid] = st
        post_roots += st
        dec_roots += module_fn(fns, mod, "command")
    # The dispatchers and the fast path.
    post_roots += [f for f in fns if f.path == "src/steps/mod.rs" and f.name in ("start", "set_param", "init_param", "set_param_wired")]
    post_roots += [f for f in fns if f.path == "src/rules.rs" and f.name in ("start", "set_param")]
    post_roots += [f for f in fns if f.path == "src/fastpath.rs" and f.name == "tail"]
    dec_roots += [f for f in fns if f.path == "src/steps/mod.rs" and f.name in ("command", "command_bare")]
    dec_roots += [f for f in fns if f.path == "src/fastpath.rs" and f.name == "shortcut"]
    post = {id(f) for f in closure(post_roots, edges, by_id)}
    dec = {id(f) for f in closure(dec_roots, edges, by_id)}
    for f in fns:
        f.post = id(f) in post
    for s in sites:
        if s.fn is None:
            s.phase = "other"
        elif id(s.fn) in post:
            s.phase = "post-die"
        elif id(s.fn) in dec:
            s.phase = "decision"
        else:
            s.phase = "other"
        classify(s)
    # Per step kind: the start closure's sites and pushed kinds.
    per_step = {}
    for sid, roots in step_start.items():
        cl = closure(roots, edges, by_id)
        # (m37 r6) Only a site a release run of an entered game can reach blocks: not a class-a
        # site (impossible by construction: a debug assertion, or a parameter / state only the
        # fast core makes, with the engine's natural behaviour or the refusal kept), not a
        # class-c site the entry refuses (asserted). Debug builds and the legal oracle run every
        # early-stopped trial to its end and hold it to the same verdict.
        ss = [s for f in cl for s in f.sites if blocks_early_stop(s)]
        pushed = set()
        for f in cl:
            pushed |= f.steps
        per_step[sid] = (ss, pushed, len(cl), roots)
    ported = {sid for sid, _ in steps} | {"NextStepAndRepeat"}
    clean = {sid for sid, v in per_step.items() if not v[0]}
    clean.add("NextStepAndRepeat")
    early = set(clean)
    changed = True
    while changed:
        changed = False
        for sid in sorted(early):
            if sid == "NextStepAndRepeat":
                continue
            if any(p not in early for p in per_step[sid][1]):
                early.discard(sid)
                changed = True
    return fns, sites, per_step, clean, early, ported


def render(fns, sites, per_step, clean, early):
    L = []
    w = L.append
    w("# Fast core: the unported and refusal sites (m37)")
    w("")
    w("Generated by `python -I docs/fast/tools/unported_sites.py` from the source of")
    w("`crates/ffb-fast/src` (outside the unit tests and comments); do not edit by hand.")
    w("`tests/unported_sites.rs` fails when a file's site count differs from the table below")
    w("(\"Sites per file\"), so a new site cannot go in without the table being regenerated.")
    w("")
    w("A site is a produced `Flow::Unported` (`flow`), `Recv::Unknown` (`recv`) or")
    w("`Unported(\"..\")` error (`err`). Phase: `post-die` = reachable from a step's `start` /")
    w("`set_param` (it can run after a trial's first die); `decision` = only from a step's")
    w("`command` (the trial's own command); `other` = neither (helpers called from outside the")
    w("step machine, or dead). Classes: (a) impossible by construction, (b) an engine rule that")
    w("can occur in bb2025 and is not ported, (c) not bb2025 / not fielded, (d) a command refused")
    w("at the decision; `unclassified` = no rule of the script matched yet (to be read by hand).")
    w("The class is the script's rule (`CLASS_RULES`), named in the per-site table.")
    w("A class-c site marked `(asserted)` sits behind a `debug_assert!` that its gate was")
    w("\"refused at entry\" (`entry::class_c`, which every game start and every bridge entry")
    w("checks): no game reaches it, and it does not block the early-stop set.")
    w("Early-stop rule (m37 r6): a site blocks a kind's start closure unless it is class a")
    w("(impossible by construction), class c (asserted) or (m37 r12) class d (a command the legal")
    w("lists never offer); debug builds and the legal oracle run each early-stopped trial to its")
    w("end and hold it to the same verdict.")
    w("")
    tot = len(sites)
    w("## Totals")
    w("")
    w(f"{tot} sites; {sum(1 for s in sites if s.cls == 'c' and s.asserted)} class-c sites asserted at entry.")
    w("")
    classes = ["a", "b", "c", "d", "unclassified"]
    phases = ["post-die", "decision", "other"]
    w("| phase | " + " | ".join(classes) + " | total |")
    w("|---|" + "---|" * (len(classes) + 1))
    for ph in phases + ["all"]:
        row = [s for s in sites if ph == "all" or s.phase == ph]
        cells = [str(sum(1 for s in row if s.cls == c)) for c in classes]
        w(f"| {ph} | " + " | ".join(cells) + f" | {len(row)} |")
    w("")
    w("| kind | count |")
    w("|---|---|")
    for k in ("flow", "recv", "err"):
        w(f"| {k} | {sum(1 for s in sites if s.kind == k)} |")
    w("")
    w("Form (`helper`: the site answers a helper's `None` / `Err` / `Unknown` / failed store and")
    w("goes when the helper's own sites go; `own`: the step's own condition):")
    w("")
    w("| phase | own | helper |")
    w("|---|---|---|")
    for ph in phases:
        row = [s for s in sites if s.phase == ph]
        w(f"| {ph} | {sum(1 for s in row if s.form == 'own')} | {sum(1 for s in row if s.form == 'helper')} |")
    w("")
    bl = blocking_post_die(sites)
    w("## Blocking post-die sites")
    w("")
    w("(m37 r7) The post-die sites a release run of an entered game can reach (every class but a, d and")
    w("c asserted). While any is left, `legal/early_stop.rs` `EARLY_STOP_ALL` is false: a trial's")
    w(f"verdict is not settled at its first die. Left: {len(bl)}.")
    w("")
    w("| file | blocking post-die sites |")
    w("|---|---|")
    per = {}
    for s in bl:
        per[s.path] = per.get(s.path, 0) + 1
    for p in sorted(per, key=lambda p: (-per[p], p)):
        w(f"| {p} | {per[p]} |")
    w("")
    w("## Step kinds")
    w("")
    w(f"Clean start closure (no blocking site reachable from `start` / `set_param`): {len(clean)} of {len(per_step) + 1} kinds.")
    w(f"Early-stop set (clean, and every kind they push is in the set): {len(early)} kinds.")
    w("")
    w("Early-stop set: " + (", ".join(sorted(early)) if early else "(empty)") + ".")
    w("")
    ported = set(per_step) | {"NextStepAndRepeat"}
    unp = sorted({p for v in per_step.values() for p in v[1]} - ported)
    w("Unported step kinds a ported kind's start closure can push (each would halt the machine with")
    w("`Halt::Unported(kind)`): " + (", ".join(unp) if unp else "none") + ".")
    w("")
    problems, nr, n_live = live_step_problems(ported)
    w("### Live bb2025 step kinds (the existing engine's dispatch table)")
    w("")
    w(f"`crates/ffb-engine/src/step/java_step_dispatch.tsv` lists {n_live} bb2025 step classes. Each is")
    w("wired in the fast core or named in `NOT_REACHED` (this script) with the reason no bb2025")
    w("generator pushes it; `--check` fails on any other. Wired: "
      f"{n_live - len(nr) - len(problems)}; not reached: {len(nr)}; problems: {len(problems)}.")
    w("")
    if nr:
        w("| STEP_ID | fast kind | Java class | why no bb2025 game reaches it |")
        w("|---|---|---|---|")
        for sid, v, jc, why in nr:
            w(f"| `{sid}` | {v} | `{jc}` | {why} |")
        w("")
    for p in problems:
        w(f"- PROBLEM: {p}")
    if problems:
        w("")
    w("| step kind | sites in its start closure | functions | pushes kinds outside the early-stop set |")
    w("|---|---|---|---|")
    for sid in sorted(per_step, key=lambda k: (-len(per_step[k][0]), k)):
        ss, pushed, nf, _ = per_step[sid]
        out = sorted(p for p in pushed if p not in early)
        w(f"| {sid} | {len(ss)} | {nf} | {', '.join(out[:8])}{' ...' if len(out) > 8 else ''} |")
    w("")
    w("## Undecided helpers")
    w("")
    w("Functions whose doc comment says their `None` means \"not decided\" (or unported, not held):")
    w("their `None` / `?` answers are where most `helper` sites of the steps come from. Not sites")
    w("themselves (the step that receives the `None` decides), so not in the per-file counts.")
    w("")
    w("| file | function | `None` / `?` answers | post-die |")
    w("|---|---|---|---|")
    for f in sorted((f for f in fns if f.undecided), key=lambda f: (f.path, f.line)):
        w(f"| {f.path} | {f.qual} | {f.undecided} | {'yes' if f.post else 'no'} |")
    w("")
    w("## The parameter keys behind the `recv` sites")
    w("")
    w("Per key: the `recv` sites that guard it (a value the receiver's payload cannot hold) and the")
    w("fast core's publishers of the key (`publish` / `then_publish`, and the build parameters of")
    w("the sequences, `init`). In fast play only these values arrive, so a receiver whose check")
    w("every publisher's value passes is (a). Expressions are cut at 60 characters.")
    w("")
    w("| key | recv sites | publishers | published values |")
    w("|---|---|---|---|")
    keyed = {}
    for s in sites:
        if s.kind == "recv":
            keyed.setdefault(s.key or "(none found)", []).append(s)
    for k in sorted(keyed, key=lambda k: (-len(keyed[k]), k)):
        pubs = PUBLISHERS.get(k, [])
        vals = sorted({p[3][:60].replace("|", "/").replace("`", "'") for p in pubs})
        shown = "; ".join(f"`{v}`" for v in vals[:6]) + (f" (+{len(vals) - 6})" if len(vals) > 6 else "")
        w(f"| {k} | {len(keyed[k])} | {len(pubs)} | {shown} |")
    w("")
    w("## Sites per file")
    w("")
    w("| file | flow | recv | err | total | post-die | decision | other | a | b | c | d | unclassified |")
    w("|---|---|---|---|---|---|---|---|---|---|---|---|---|")
    files = sorted({s.path for s in sites}, key=lambda p: (-sum(1 for s in sites if s.path == p), p))
    for p in files:
        row = [s for s in sites if s.path == p]
        cnt = lambda pred: str(sum(1 for s in row if pred(s)))
        w(
            f"| {p} | {cnt(lambda s: s.kind == 'flow')} | {cnt(lambda s: s.kind == 'recv')} | {cnt(lambda s: s.kind == 'err')} | {len(row)} | "
            + " | ".join(cnt(lambda s, ph=ph: s.phase == ph) for ph in phases)
            + " | "
            + " | ".join(cnt(lambda s, c=c: s.cls == c) for c in classes)
            + " |"
        )
    w("")
    w("## Rules")
    w("")
    w("| class | rule | sites |")
    w("|---|---|---|")
    for cls, name, _ in CLASS_RULES:
        w(f"| {cls} | {name} | {sum(1 for s in sites if s.rule == name)} |")
    w(f"| (any) | by hand (`docs/fast/tools/unported_classes.tsv`) | {sum(1 for s in sites if s.rule.startswith('hand: '))} |")
    w(f"| unclassified | (none matched) | {sum(1 for s in sites if s.cls == 'unclassified')} |")
    w("")
    w("## Sites")
    w("")
    w("| file | function | line | kind | phase | form | class | condition | why |")
    w("|---|---|---|---|---|---|---|---|---|")
    for s in sorted(sites, key=lambda s: (s.path, s.line)):
        cond = s.cond.replace("|", "\\|").replace("`", "'")
        why = s.rule[6:] if s.rule.startswith("hand: ") else ""
        cls = s.cls + (" (asserted)" if s.cls == "c" and s.asserted else "")
        w(f"| {s.path} | {s.fn_name} | {s.line} | {s.kind} | {s.phase} | {s.form} | {cls} | `{cond}` | {why.replace('|', '/')} |")
    w("")
    return "\n".join(L)


TABLE_RS = os.path.join(SRC, "legal", "early_stop.rs")

# ── Live bb2025 step kinds the fast core does not wire ──────────────────────────────────────
#
# (m37, 12-30) The sites above are what the fast core's own code can reach; a step kind it never
# wires and never pushes is invisible to them. The existing engine's dispatch table
# (crates/ffb-engine/src/step/java_step_dispatch.tsv, edition bb2025) lists every step class Java
# can construct under bb2025. Each must be wired (`steps::def`) or named here with the reason no
# bb2025 generator pushes it; `--check` fails otherwise, and fails on a row here that is wired.

DISPATCH_TSV = os.path.join(ROOT, "crates", "ffb-engine", "src", "step", "java_step_dispatch.tsv")

_KTM = ("only the bb2016 generator pushes the KTM sequence (Java generator/bb2016/KickTeamMate.java; "
        "Rust step/generator/bb2016/kick_team_mate.rs, from the bb2016 StepEndSelecting / StepInitMoving / "
        "StepEndMoving); bb2025 dispatches the KICK_TEAM_MATE action through the ThrowTeamMate sequence "
        "with is_kicked (step/bb2025/shared/step_end_selecting.rs, ThrowTeamMate::build_sequence), and so "
        "does the fast core (steps/end_selecting.rs, a_dispatched_kick_team_mate_pushes_the_kicked_sequence). "
        "The class is listed under bb2025 because its @RulesCollection is COMMON")
NOT_REACHED = {
    "InitKickTeamMate": _KTM,
    "KickTeamMate": _KTM,
    "KickTeamMateDoubleRolled": _KTM,
    "EndKickTeamMate": _KTM,
}


def fast_step_variants():
    with open(os.path.join(SRC, "enums.rs"), encoding="utf-8") as fh:
        text = fh.read()
    body = re.search(r"pub enum StepId\s*\{(.*?)\n\}", text, re.S).group(1)
    body = "\n".join(line.split("//", 1)[0] for line in body.split("\n"))
    return set(re.findall(r"^\s*([A-Z]\w*)\s*,", body, re.M))


def live_bb2025_steps():
    """(STEP_ID, fast variant or None, Java class) of every bb2025 row of the dispatch table. The
    variant is the Java class name without `Step` when the fast enum has it (MULTI_BLOCK_FORK is
    StepMultipleBlockFork), else the camel-cased id."""
    variants = fast_step_variants()
    out = []
    with open(DISPATCH_TSV, encoding="utf-8") as fh:
        for line in fh:
            parts = line.rstrip("\n").split("\t")
            if line.startswith("#") or len(parts) < 4 or parts[2] != "bb2025":
                continue
            v = os.path.splitext(os.path.basename(parts[3]))[0]
            v = v[4:] if v.startswith("Step") else v
            if v not in variants:
                v = "".join(w.capitalize() for w in parts[0].lower().split("_"))
            out.append((parts[0], v if v in variants else None, parts[3]))
    return out


def live_step_problems(ported):
    """(problems, not_reached rows): a live bb2025 kind with no fast variant, a live kind neither
    wired nor in NOT_REACHED, a NOT_REACHED kind that is wired or is not a live kind."""
    rows = live_bb2025_steps()
    problems, nr = [], []
    live = set()
    for sid, v, jc in rows:
        if v is None:
            problems.append(f"{sid} ({jc}): no fast StepId variant")
            continue
        live.add(v)
        if v in ported:
            if v in NOT_REACHED:
                problems.append(f"{v}: in NOT_REACHED but wired; drop the row")
        elif v in NOT_REACHED:
            nr.append((sid, v, jc, NOT_REACHED[v]))
        else:
            problems.append(f"{sid} ({jc}): a live bb2025 step kind the fast core does not wire")
    for v in sorted(set(NOT_REACHED) - live):
        problems.append(f"{v}: in NOT_REACHED but not a bb2025 row of the dispatch table")
    return problems, nr, len(rows)


def blocking_post_die(sites):
    """(m37 r7) The post-die sites of the whole table that a release run of an entered game can
    reach (every class but a, d and c asserted): while any is left, a trial's verdict is not
    settled at its first die."""
    return [s for s in sites if s.phase == "post-die" and blocks_early_stop(s)]


def render_rs(early, n_blocking):
    kinds = sorted(k for k in early if k != "NextStepAndRepeat") + ["NextStepAndRepeat"]
    L = [
        "//! Generated by `python -I docs/fast/tools/unported_sites.py` (m37); do not edit by hand.",
        "//! `--check` fails when this file is stale.",
        "//!",
        "//! The early-stop set: the step kinds whose `start` / `set_param` / `init_param` reach no",
        "//! unported or refusal site a release run of an entered game can reach (every class but a,",
        "//! impossible by construction, and c (asserted), refused at entry;",
        "//! docs/fast/UNPORTED_SITES.md, \"Step kinds\"), and which push only kinds of the set. A",
        "//! trial whose remaining run is made of these kinds only, after its first die, ends",
        "//! accepted: nothing it can still reach turns it away.",
        "",
        "use crate::enums::StepId;",
        "",
        "/// (m37 r7) The post-die sites of the whole table a release run of an entered game can reach",
        "/// (every class but a, d and c asserted; docs/fast/UNPORTED_SITES.md, \"Blocking post-die sites\").",
        f"pub const BLOCKING_POST_DIE_SITES: u32 = {n_blocking};",
        "",
        "/// (m37 r7) No blocking post-die site is left anywhere: a trial that has drawn a die is",
        "/// accepted whatever runs after it, so `legal::trial` may stop at its first die.",
        "pub const EARLY_STOP_ALL: bool = BLOCKING_POST_DIE_SITES == 0;",
        "",
        "/// Whether `step` is in the early-stop set.",
        "#[inline]",
        "pub const fn early_stop(step: StepId) -> bool {",
        "    matches!(",
        "        step,",
    ]
    for i, k in enumerate(kinds):
        L.append(f"        {'| ' if i else ''}StepId::{k}")
    L += ["    )", "}", ""]
    L += [
        "#[cfg(test)]",
        "mod tests {",
        "    use super::*;",
        "",
        "    /// Every kind of the set is ported (an unported kind halts the machine before it runs).",
        "    #[test]",
        "    fn the_early_stop_kinds_are_ported() {",
        "        for step in StepId::ALL {",
        "            if early_stop(step) {",
        "                assert!(crate::rules::ported(step), \"{step:?}\");",
        "            }",
        "        }",
        "    }",
        "}",
        "",
    ]
    return "\n".join(L)


RECORDS_IF = re.compile(r"\bif\s+D::RECORDS\b")
DICE_DRAW = re.compile(r"\bdice\s*\.\s*(?!report\b)[A-Za-z_]")


def without_records(text):
    """(F17.1 close-out) The text without its `if D::RECORDS { .. }` blocks (report sites: they
    draw no die, `Dice::report` only records)."""
    out, at = [], 0
    for m in RECORDS_IF.finditer(text):
        if m.start() < at:
            continue
        open_at = text.find("{", m.end())
        if open_at < 0:
            break
        depth, i = 0, open_at
        while i < len(text):
            if text[i] == "{":
                depth += 1
            elif text[i] == "}":
                depth -= 1
                if depth == 0:
                    break
            i += 1
        out.append(text[at : m.start()])
        at = i + 1
    out.append(text[at:])
    return "".join(out)


def draws_die(text):
    """(F17.1 close-out) The text draws a die itself: a method of a `dice` value other than
    `report`, outside the report blocks. Passing `dice` on to a helper is not a draw here; the
    call graph carries the helper's own draws to its callers (`d_after_die`, `rolls`). Until
    F17.1 any use of `dice` counted, and the report sites' `dice` arguments (`check_for_staller_rec`,
    `declare_targetless`, ..) flagged 29 class-d sites whose helpers draw nothing."""
    return DICE_DRAW.search(without_records(text)) is not None


RETURN_TAIL = re.compile(r"(?:^|[;}])\s*return\b[^;]*;?\s*$", re.S)
RETURN_ARM = re.compile(r"=>\s*return\b[^,;{}]*(?:\([^;{}]*\))?[^,;{}]*,")


def drop_returning_blocks(text):
    """(12-29) The text before a site without the blocks closed before it that end in a
    `return` (no `break` / `continue` inside), and without the match arms `=> return f(..),`:
    a call there leaves the function, so no path through it reaches the site. Blocks still open
    at the site are kept (the site lies inside them)."""
    stack = [[]]
    for ch in text:
        if ch == "{":
            stack.append([])
        elif ch == "}" and len(stack) > 1:
            inner = "".join(stack.pop())
            flat = re.sub(r"\{[^{}]*\}", "{}", inner)
            if RETURN_TAIL.search(flat) and not re.search(r"\b(break|continue)\b", inner):
                stack[-1].append("{}")
            else:
                stack[-1].append("{" + inner + "}")
        else:
            stack[-1].append(ch)
    out = "".join("".join(level) + ("{" if i + 1 < len(stack) else "") for i, level in enumerate(stack))
    return RETURN_ARM.sub("=> {},", out)


def d_after_die(fns, sites):
    """(12-29) The class-d sites (refused at the decision, so not blocking the early stop) that a
    die may precede within the same apply: the site's function draws a die, or calls a function
    that may, in its text before the site; or the site lies in a helper of the decision closure
    that a die-drawing caller reaches. Such a site is post-die in truth when the die comes first
    (the MoveDodge site of m37: the re-roll's die inside `command`, then the refusal). A site is
    cleared by a hand row of unported_classes.tsv whose reason says "before any die" (read
    against the code). Over-approximate: the regular expressions see calls by name."""
    edges = resolve(fns)
    by_id = {id(f): f for f in fns}
    rolls = {id(f) for f in fns if getattr(f, "rolls", False)}
    callers = {}
    for a, outs in edges.items():
        for b in outs:
            callers.setdefault(b, set()).add(a)
    changed = True
    while changed:
        changed = False
        for a, outs in edges.items():
            if a not in rolls and outs & rolls:
                rolls.add(a)
                changed = True
    out = []
    for s in sites:
        if s.cls != "d" or s.phase != "decision" or s.fn is None or "before any die" in s.rule:
            continue
        # The names of the functions this one calls (resolved edges, so a constructor `X::new`
        # is not taken for another type's rolling `new`) that may draw a die.
        rolling_names = {by_id[b].name for b in edges.get(id(s.fn), ()) if b in rolls}
        prefix = drop_returning_blocks(s.fn.body[: max(0, s.off - s.fn.start)])
        why = None
        if draws_die(prefix):
            why = "draws a die before the site"
        else:
            for cm in list(CALL.finditer(prefix)) + list(METHOD.finditer(prefix)):
                name = cm.group(2) if cm.re is CALL else cm.group(1)
                if name in rolling_names and name not in KEYWORDS:
                    why = f"calls {name}() before the site, which may draw a die"
                    break
        if why is None and s.fn.name not in ("command", "command_bare"):
            up = [by_id[c] for c in callers.get(id(s.fn), ()) if c in rolls]
            if up:
                why = f"a helper; its caller {up[0].qual} may draw a die"
        if why:
            out.append((s, why))
    return out


def main(argv):
    fns, sites, per_step, clean, early, ported = analyse()
    if "--d-after-die" in argv:
        # --d-after-die: the class-d sites a die may precede (see d_after_die).
        found = d_after_die(fns, sites)
        n_d = sum(1 for s in sites if s.cls == "d" and s.phase == "decision")
        print(len(found), "of", n_d, "class-d decision sites may follow a die")
        for s, why in sorted(found, key=lambda x: (x[0].path, x[0].line)):
            print(f"{s.path}:{s.line} {s.fn_name}: {why} | {s.cond[:110]}")
        return 0
    text = render(fns, sites, per_step, clean, early)
    rs = render_rs(early, len(blocking_post_die(sites)))
    if "--blocking" in argv:
        # --blocking: the blocking post-die sites of the whole table, per file.
        bl = blocking_post_die(sites)
        print(len(bl), "blocking post-die sites")
        by_cls = {}
        for s in bl:
            by_cls[s.cls] = by_cls.get(s.cls, 0) + 1
        print("  by class:", ", ".join(f"{c} {n}" for c, n in sorted(by_cls.items())))
        # Post-die sites that do not block (a; c asserted; d), for the record.
        free = [s for s in sites if s.phase == "post-die" and not blocks_early_stop(s)]
        print("  not blocking post-die:", ", ".join(f"{c} {sum(1 for s in free if s.cls == c)}" for c in ("a", "c", "d")))
        per = {}
        for s in bl:
            per[s.path] = per.get(s.path, 0) + 1
        for p in sorted(per, key=lambda p: (-per[p], p)):
            print(f"{per[p]:6d} {p}")
        if "--list" in argv:
            # --blocking --list: every blocking site, one line each.
            for s in sorted(bl, key=lambda s: (s.path, s.line)):
                print(f"{s.path}:{s.line} {s.fn_name} [{s.kind} {s.form} {s.cls}] {s.cond[:120]}")
        return 0
    if "--check" in argv:
        stale = []
        for path, want in ((OUT, text), (TABLE_RS, rs)):
            try:
                with open(path, encoding="utf-8") as fh:
                    old = fh.read()
            except OSError:
                old = ""
            if old != want:
                stale.append(os.path.relpath(path, ROOT))
        problems, nr, n_live = live_step_problems(ported)
        if problems:
            print("live bb2025 step kinds:", len(problems), "problems")
            for p in problems:
                print("  " + p)
            return 1
        print(f"live bb2025 step kinds: {n_live}, {len(nr)} not reached (NOT_REACHED), the rest wired")
        if stale:
            print("stale:", ", ".join(stale), "- run python -I docs/fast/tools/unported_sites.py")
            return 1
        print("UNPORTED_SITES.md and legal/early_stop.rs up to date:", len(sites), "sites,", len(early), "early-stop kinds")
        # (12-29) The class-d sites a die may precede, not cleared by a "before any die" reason
        # (`--d-after-die` lists them). Flagged on every check; with --strict-d the check fails
        # while any is left (the runtime check is the debug assertion in Machine::apply_command).
        found = d_after_die(fns, sites)
        if found:
            print("FLAG", len(found), "class-d decision sites may follow a die (--d-after-die lists them)")
            if "--strict-d" in argv:
                return 1
        return 0
    if "--file" in argv:
        rel = argv[argv.index("--file") + 1]
        for f in fns:
            if f.path == rel:
                print(f.line, f.qual, f.mods, f.impl, len(f.calls), len(f.sites))
        return 0
    if "--path" in argv:
        # --path STEP FILE LINE: a call chain from the step's start roots to the site's function.
        i = argv.index("--path")
        sid, rel, line = argv[i + 1], argv[i + 2], int(argv[i + 3])
        target = next(s.fn for s in sites if s.path == rel and s.line == line)
        by_id = {id(f): f for f in fns}
        edges = resolve(fns)
        roots = per_step[sid][3]
        prev = {id(r): None for r in roots}
        queue = [id(r) for r in roots]
        while queue:
            x = queue.pop(0)
            if x == id(target):
                break
            for y in edges.get(x, ()):
                if y not in prev:
                    prev[y] = x
                    queue.append(y)
        chain = []
        x = id(target)
        while x is not None and x in prev:
            chain.append(by_id[x])
            x = prev[x]
        for f in reversed(chain):
            print(f"{f.path}:{f.line} {f.qual} impl={f.impl}")
        return 0
    if "--family" in argv:
        # --family K1,K2,..: the sites the kinds' start closures reach together, by form and kind.
        kinds = argv[argv.index("--family") + 1].split(",")
        seen = {}
        for k in kinds:
            for s in per_step[k][0]:
                seen[(s.path, s.line)] = s
        ss = list(seen.values())
        print(f"{len(ss)} sites: own {sum(s.form == 'own' for s in ss)}, helper {sum(s.form == 'helper' for s in ss)}; "
              f"flow {sum(s.kind == 'flow' for s in ss)}, recv {sum(s.kind == 'recv' for s in ss)}, err {sum(s.kind == 'err' for s in ss)}; "
              f"class b {sum(s.cls == 'b' for s in ss)}, unclassified {sum(s.cls == 'unclassified' for s in ss)}")
        files = {}
        for s in ss:
            files[s.path] = files.get(s.path, 0) + 1
        for p, n in sorted(files.items(), key=lambda x: -x[1]):
            print(f"  {n:4d} {p}")
        return 0
    if "--step" in argv:
        sid = argv[argv.index("--step") + 1]
        ss, pushed, nf, _ = per_step[sid]
        for s in ss:
            print(f"{s.path}:{s.line} {s.fn_name} [{s.kind} {s.cls}] {s.cond}")
        print("pushes:", sorted(pushed))
        return 0
    with open(OUT, "w", encoding="utf-8", newline="\n") as fh:
        fh.write(text)
    with open(TABLE_RS, "w", encoding="utf-8", newline="\n") as fh:
        fh.write(rs)
    print("wrote", OUT, len(sites), "sites;", TABLE_RS, len(early), "early-stop kinds")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
