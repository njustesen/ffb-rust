#!/usr/bin/env python3
"""F2.2 inventory: every step-sequence generator a BB2025 game can run.

    python -I scripts/fast_inv_generators.py            write docs/fast/generators.md
    python -I scripts/fast_inv_generators.py --check    exit 1 when the file differs from the source
    python -I scripts/fast_inv_generators.py --summary  one line per generator on stdout

Reads only the Rust source below crates/. Runs nothing else.
"""
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "docs", "fast", "generators.md")
ENGINE = "crates/ffb-engine/src/"
STEP = ENGINE + "step/"
SCAN = [ENGINE, "crates/ffb-server/src/"]
DRIVER = STEP + "driver.rs"
TSV = STEP + "java_step_dispatch.tsv"
SKIP_FILES = {STEP + "generator/sequence.rs", STEP + "framework.rs"}
SKIP_IMPLS = {"Sequence", "SequenceStep", "StepOutcome", "StepStack", "DriverStepStack", "DriverGameState"}
SKIP_FNS = {"seq_step_to_driver_entry"}
STEP_METHODS = {"execute_step", "execute_step_inner", "handle_command", "start"}

# ── Rust source scanning (shared by the fast_inv_* scripts, copied, not imported) ──────────

_TOKEN = re.compile(
    r'//[^\n]*|/\*.*?\*/|b?"(?:\\.|[^"\\])*"|b?r(#*)".*?"\1|\'(?:\\.[^\']*|[^\\\'])\'', re.S)


def _blank(m):
    return "".join(c if c == "\n" else " " for c in m.group(0))


def strip_code(src):
    return _TOKEN.sub(_blank, src)


def strip_comments(src):
    return _TOKEN.sub(lambda m: _blank(m) if m.group(0).startswith(("//", "/*")) else m.group(0), src)


_TEST_HDR = re.compile(r"cfg\(\s*(?:test\b|all\(\s*test\b|any\(\s*test\b)|#\[\s*test\s*\]|#\[tokio::test")
_FN = re.compile(r"\bfn\s+(\w+)")
_IMPL = re.compile(r"(?:^|\s)impl\b\s*(?:<[^{]*?>\s*)?(?:[\w:]+(?:<[^{]*?>)?\s+for\s+)?(?:&\s*)?((?:\w+::)*)(\w+)", re.S)


class Block:
    __slots__ = ("start", "end", "header", "parent", "hs")

    def __init__(self, start, header, parent, hs):
        self.start, self.end, self.header, self.parent, self.hs = start, None, header, parent, hs


def parse_blocks(code):
    blocks, stack = [], []
    last, depth, saved = 0, 0, []
    for m in re.finditer(r"[{};()\[\]]", code):
        ch, i = m.group(0), m.start()
        if ch in "([":
            depth += 1
        elif ch in ")]":
            depth = max(0, depth - 1)
        elif ch == ";":
            if depth == 0:
                last = i + 1
        elif ch == "{":
            b = Block(i, code[last:i].strip(), stack[-1] if stack else None, last)
            blocks.append(b)
            stack.append(b)
            saved.append(depth)
            depth, last = 0, i + 1
        else:
            if stack:
                stack.pop().end = i
                depth = saved.pop()
            last = i + 1
    for b in blocks:
        if b.end is None:
            b.end = len(code)
    return blocks


def is_fn(b):
    return bool(_FN.search(b.header)) and not b.header.rstrip().endswith("=>")


class Source:
    def __init__(self, rel):
        self.rel = rel
        with open(os.path.join(ROOT, rel), encoding="utf-8") as f:
            self.text = f.read()
        self.code = strip_code(self.text)
        self.disp = strip_comments(self.text)
        self.blocks = parse_blocks(self.code)
        self.starts = [0]
        for m in re.finditer(r"\n", self.text):
            self.starts.append(m.end())
        self._inner = None

    def line_of(self, off):
        lo, hi = 0, len(self.starts) - 1
        while lo < hi:
            mid = (lo + hi + 1) // 2
            if self.starts[mid] <= off:
                lo = mid
            else:
                hi = mid - 1
        return lo + 1

    def chain(self, off):
        best = None
        for b in self.blocks:
            if b.start < off < b.end and (best is None or b.start > best.start):
                best = b
        out = []
        while best is not None:
            out.append(best)
            best = best.parent
        return out

    def in_test(self, off):
        return any(_TEST_HDR.search(b.header) for b in self.chain(off))

    def fn_block(self, off):
        for b in self.chain(off):
            if is_fn(b):
                return b
        return None

    def impl_of(self, b):
        p = b.parent
        while p is not None:
            if not is_fn(p):
                m = _IMPL.search(p.header)
                if m and re.match(r"\s*(?:unsafe\s+)?impl\b", p.header.split("]")[-1]):
                    return m.group(2)
            p = p.parent
        return None


def rust_files(prefixes):
    out = []
    for p in prefixes:
        for base, _dirs, files in os.walk(os.path.join(ROOT, p)):
            for f in files:
                if f.endswith(".rs"):
                    out.append(os.path.relpath(os.path.join(base, f), ROOT).replace("\\", "/"))
    return sorted(out)


def test_only_files(sources):
    out = set()
    decl = re.compile(r"#\[cfg\(test\)\]\s*(?:pub(?:\([a-z]+\))?\s+)?mod\s+(\w+)\s*;")
    for rel, src in sources.items():
        if "cfg(test)" not in src.text:
            continue
        d = os.path.dirname(rel)
        stem = os.path.basename(rel)[:-3]
        homes = [d] if stem in ("mod", "lib", "main") else [d + "/" + stem, d]
        for m in decl.finditer(src.code):
            for h in homes:
                for cand in (h + "/" + m.group(1) + ".rs", h + "/" + m.group(1) + "/mod.rs"):
                    if cand in sources:
                        out.add(cand)
    for rel in sources:
        if any(t.endswith("/mod.rs") and rel.startswith(os.path.dirname(t) + "/") for t in out):
            out.add(rel)
    return out


# ── BB2025 liveness of step files (same rule as fast_inv_dice.py) ─────────────────────────

def camel(screaming):
    return "".join(p[:1] + p[1:].lower() for p in screaming.split("_"))


def bb2025_step_ids():
    ids = set()
    with open(os.path.join(ROOT, TSV), encoding="utf-8") as f:
        for line in f:
            p = line.rstrip("\n").split("\t")
            if len(p) >= 3 and not line.startswith("#") and p[2] == "bb2025":
                ids.add(camel(p[0]))
    return ids


def live_step_files(sources):
    src = sources[DRIVER]
    m = re.search(r"pub fn make_step\(id: StepId\)[^{]*\{", src.code)
    body_block = next(b for b in src.blocks if b.start == m.end() - 1)
    body = src.code[body_block.start:body_block.end]
    globs, named = [], {}
    for u in re.finditer(r"use crate::step::([\w:]+)::(\*|\w+);", body):
        if u.group(2) == "*":
            globs.append(u.group(1).replace("::", "/"))
        else:
            named[u.group(2)] = u.group(1).replace("::", "/")
    struct_home = {}
    for rel, s in sources.items():
        if rel.startswith(STEP):
            for st in re.finditer(r"^pub struct (\w+)", s.text, re.M):
                struct_home.setdefault(st.group(1), []).append(rel)
    live_ids = bb2025_step_ids()
    live, unresolved = set(), []
    EXTRA.clear()
    for arm in re.finditer(r"StepId::(\w+)\s*=>\s*(.*)", body):
        sid, expr = arm.group(1), arm.group(2)
        in_tsv = sid in live_ids
        found = None
        u = re.search(r"use crate::step::([\w:]+)::(\w+);", expr)
        b = re.search(r"Box::new\(\s*((?:\w+::)*)(\w+)(?:::(?:new|default)\b|\s*\))", expr)
        if u:
            found = STEP + u.group(1).replace("::", "/") + ".rs"
        elif b:
            path, struct = b.group(1).rstrip(":"), b.group(2)
            if path.startswith("crate::step::"):
                found = STEP + path[len("crate::step::"):].replace("::", "/") + ".rs"
            elif path:
                for g in globs:
                    cand = STEP + g + "/" + path.replace("::", "/") + ".rs"
                    if cand in sources:
                        found = cand
                        break
            elif struct in named:
                found = STEP + named[struct] + ".rs"
            else:
                homes = [h for h in struct_home.get(struct, []) if any(h.startswith(STEP + g + "/") for g in globs)]
                if len(homes) == 1:
                    found = homes[0]
        if not in_tsv:
            # a StepId the tsv does not list (a step of a later upstream merge): live when
            # make_step builds it from a file below step/bb2025/
            if found in sources and found.startswith(STEP + "bb2025/"):
                live.add(found)
                EXTRA.append((sid, found))
            continue
        if found in sources:
            live.add(found)
        else:
            unresolved.append(sid)
    return live, sorted(set(unresolved))


EXTRA = []


def file_scope(rel, live):
    """'live', or why a file is outside the BB2025 scope."""
    if "/bb2016/" in rel or "/bb2020/" in rel:
        return "edition path"
    if rel.startswith(STEP) and re.search(r"/step_\w+\.rs$", rel) and "/generator/" not in rel and rel not in live:
        return "step file that make_step does not build for a BB2025 StepId"
    return "live"


# ── Small text helpers ────────────────────────────────────────────────────────────────────

def squash(s):
    return " ".join(s.split())


def close_of(code, open_i):
    depth = 0
    pairs = {"(": ")", "[": "]", "{": "}"}
    for i in range(open_i, len(code)):
        c = code[i]
        if c in pairs:
            depth += 1
        elif c in ")]}":
            depth -= 1
            if depth == 0:
                return i
    return len(code) - 1


def split_top(text, mask, sep=","):
    """Split `text` at top-level `sep`; `mask` is the same text with strings blanked."""
    out, depth, cur = [], 0, 0
    i = 0
    while i < len(mask):
        c = mask[i]
        if c in "([{":
            depth += 1
        elif c in ")]}":
            depth -= 1
        elif c == "|" and sep == ",":
            pass
        elif depth == 0 and mask.startswith(sep, i):
            out.append(text[cur:i])
            cur = i + len(sep)
            i += len(sep) - 1
        i += 1
    tail = text[cur:]
    if tail.strip():
        out.append(tail)
    return [squash(p) for p in out]


KEYWORDS = {"true", "false", "if", "else", "as", "let", "mut", "ref", "None", "Some", "Ok", "Err", "match", "return",
            "move", "in", "for", "while", "loop", "vec", "format", "matches", "Self", "crate", "super", "u8", "i32",
            "u32", "usize", "String", "Vec", "Box", "Default", "into", "clone", "to_string", "dyn", "Option"}
_IDENT = re.compile(r"(?<![\w.:])([a-z_]\w*)(?!\w)(?!\s*(?:::|!|\())")


def short(expr):
    e = squash(expr)
    e = re.sub(r"\.(?:into|to_string|to_owned|clone)\(\)", "", e)
    e = re.sub(r"(?:\w+::)+(\w+::\w+)", r"\1", e)
    e = e.replace("labels::", "")
    m = re.match(r"^\{\s*(.*?)\s*\}$", e)
    return m.group(1) if m else e


# ── Function model ────────────────────────────────────────────────────────────────────────

class Fn:
    def __init__(self, src, block):
        self.src, self.block = src, block
        self.name = _FN.search(block.header).group(1)
        self.impl = src.impl_of(block)
        self.line = src.line_of(block.hs + len(block.header) - len(block.header.lstrip()))
        hdr_code = src.code[block.hs:block.start]
        hdr_disp = src.disp[block.hs:block.start]
        m = re.search(r"\bfn\s+\w+\s*(?:<[^(]*>)?\s*\(", hdr_code)
        self.args, self.ret = [], ""
        if m:
            o = m.end() - 1
            c = close_of(hdr_code, o)
            for a in split_top(hdr_disp[o + 1:c], hdr_code[o + 1:c]):
                if ":" in a:
                    n, t = a.split(":", 1)
                    self.args.append((n.replace("mut ", "").strip(), t.strip()))
                elif "self" in a:
                    self.args.append(("self", a))
            r = hdr_disp[c + 1:]
            if "->" in r:
                self.ret = squash(r.split("->", 1)[1].split(" where ")[0])
        self.lets = self._lets()
        self._class = {}

    @property
    def qual(self):
        return (self.impl + "::" if self.impl else "") + self.name

    def body(self):
        return self.block.start, self.block.end

    def owns(self, off):
        b = self.src.fn_block(off)
        return b is self.block

    def _lets(self):
        """name -> list of init expressions (display text), from `let`, `if let`, `for .. in`."""
        code, disp = self.src.code, self.src.disp
        s, e = self.body()
        out = {}
        for m in re.finditer(r"\blet\b", code[s:e]):
            i = s + m.end()
            j, depth = i, 0
            while j < e:
                c = code[j]
                if c in "([{":
                    depth += 1
                elif c in ")]}":
                    depth -= 1
                elif c == "=" and depth == 0 and code[j + 1] not in "=>" and code[j - 1] not in "=!<>":
                    break
                elif c == ";" and depth == 0:
                    j = -1
                    break
                j += 1
            if j < 0 or j >= e:
                continue
            pat = code[i:j]
            pat = pat.split(":")[0] if "(" not in pat else pat
            before = code[max(s, s + m.start() - 12):s + m.start()]
            cond_let = re.search(r"\b(if|while)\s*$", before) is not None
            k, depth = j + 1, 0
            while k < e:
                c = code[k]
                if c == "{" and depth == 0 and cond_let:
                    break
                if c in "([{":
                    depth += 1
                elif c in ")]}":
                    depth -= 1
                    if depth < 0:
                        break
                elif c == ";" and depth == 0:
                    break
                k += 1
            init = squash(disp[j + 1:k])
            for n in re.findall(r"\b([a-z_]\w*)\b", pat):
                if n not in ("mut", "ref", "_"):
                    out.setdefault(n, []).append(init)
        for m in re.finditer(r"\bfor\s+([^{;]+?)\s+in\s+([^{;]+)\{", code[s:e]):
            for n in re.findall(r"\b([a-z_]\w*)\b", m.group(1)):
                if n not in ("mut", "ref", "_"):
                    out.setdefault(n, []).append("each of " + squash(disp[s + m.start(2):s + m.end(2)]))
        return out

    def classify(self, expr, depth=0):
        """'const', 'param', 'state' or 'run-time' for a display expression."""
        mask = strip_code(expr)
        kinds = set()
        for m in _IDENT.finditer(mask):
            n = m.group(1)
            if n in KEYWORDS:
                continue
            if n == "self":
                kinds.add("state")
                continue
            arg = next((t for a, t in self.args if a == n), None)
            if arg is not None:
                kinds.add("state" if re.search(r"\bGame\b|GameState", arg) else "param")
                continue
            if n in self.lets and depth < 4:
                for init in self.lets[n]:
                    kinds.add(self.classify(init, depth + 1))
                continue
            kinds.add("run-time")
        for k in ("state", "run-time", "param"):
            if k in kinds:
                return k
        return "const"

    def resolve(self, expr, depth=0):
        """Display text with constant locals replaced by their value."""
        def sub(m):
            n = m.group(1)
            if n in self.lets and len(self.lets[n]) == 1 and depth < 3 and self.classify(self.lets[n][0]) == "const":
                return self.resolve(self.lets[n][0], depth + 1)
            return n
        mask = strip_code(expr)
        out, last = [], 0
        for m in _IDENT.finditer(mask):
            out.append(expr[last:m.start(1)])
            out.append(sub(m))
            last = m.end(1)
        out.append(expr[last:])
        return short("".join(out))


# ── Conditions ────────────────────────────────────────────────────────────────────────────

_RULES = r"(?:\w+::)*Rules::(Bb2016|Bb2020|Bb2025|Common)"


def edition_truth(cond):
    """True / False when `cond` is decided by the edition being BB2025, else None."""
    c = squash(cond)
    while c.startswith("(") and close_of(c, 0) == len(c) - 1:
        c = c[1:-1].strip()
    mask = strip_code(c)
    parts = split_top(c, mask, "||")
    if len(parts) > 1:
        vals = [edition_truth(p) for p in parts]
        if any(v is True for v in vals):
            return True
        return False if all(v is False for v in vals) else None
    parts = split_top(c, mask, "&&")
    if len(parts) > 1:
        vals = [edition_truth(p) for p in parts]
        if any(v is False for v in vals):
            return False
        return True if all(v is True for v in vals) else None
    neg = False
    if c.startswith("!"):
        neg, c = True, c[1:].strip()
    m = re.match(r"^matches!\(\s*[\w.()&*]+\s*,\s*((?:%s\s*\|?\s*)+)\)$" % _RULES, c)
    if m:
        v = "Bb2025" in m.group(1)
        return (not v) if neg else v
    m = re.match(r"^[\w.()&*]+\s*(==|!=)\s*%s$" % _RULES, c) or re.match(r"^%s\s*(==|!=)\s*[\w.()&*]+$" % _RULES, c)
    if m:
        g = m.groups()
        op = g[0] if g[0] in ("==", "!=") else g[1]
        ed = g[1] if g[0] in ("==", "!=") else g[0]
        v = (ed == "Bb2025") == (op == "==")
        return (not v) if neg else v
    return None


class Atom:
    __slots__ = ("text", "neg", "kind", "arm_truth")

    def __init__(self, text, neg=False, kind="if"):
        self.text, self.neg, self.kind = squash(text), neg, kind
        self.arm_truth = None

    def show(self):
        t = self.text if len(self.text) <= 260 else self.text[:257] + "..."
        if self.kind == "loop":
            return "LOOP `%s`" % t
        if self.kind == "arm":
            return "match arm `%s`" % t
        return ("NOT (`%s`)" if self.neg else "`%s`") % t

    def truth(self):
        if self.kind == "loop":
            return None
        if self.kind == "arm":
            return self.arm_truth
        v = edition_truth(self.text)
        return None if v is None else (v != self.neg)

    def key(self):
        return (self.kind, self.neg, self.text)


def prev_sibling(src, b):
    best = None
    for o in src.blocks:
        if o.parent is b.parent and o.end is not None and o.end < b.start and (best is None or o.end > best.end):
            best = o
    if best is not None and src.code[best.end + 1:b.hs].strip() == "":
        return best
    return None


def if_cond(src, b):
    """(kind, condition display text) of a block header."""
    h = b.header
    hd = squash(src.disp[b.hs:b.start])
    if h.rstrip().endswith("=>"):
        return "arm", hd[:-2].strip()
    if re.match(r"^(?:'\w+:\s*)?(for|while|loop)\b", h):
        return "loop", hd
    m = None
    for m in re.finditer(r"\bif\b", h):
        pass
    if re.match(r"^else\b", h) and not re.search(r"\bif\b", h):
        return "else", ""
    if m is not None and not re.search(r"\bfn\b", h):
        cond = squash(src.disp[b.hs + (len(src.code[b.hs:b.start]) - len(src.code[b.hs:b.start].lstrip())) + m.end():b.start])
        return ("elif" if re.match(r"^else\b", h) else "if"), cond
    if re.match(r"^match\b", h) or re.search(r"=\s*match\b|\breturn\s+match\b", h):
        return "match", hd
    if "|" in h and re.search(r"\.(?:map|for_each|flat_map|filter_map|filter|fold|extend)\s*\(", h):
        return "loop", hd
    return "other", hd


def arm_truth(src, match_block, pattern):
    subj = src.code[match_block.hs:match_block.start]
    if "rules" not in subj.lower() and "Rules" not in pattern:
        return None
    if re.search(r"Rules::Bb\d+|Rules::Common", pattern):
        return "Bb2025" in pattern
    if pattern.strip() == "_":
        body = src.code[match_block.start:match_block.end]
        return not re.search(r"Rules::Bb2025[^=;{}]*=>", body)
    return None


def conditions(src, fn, off):
    """The atoms that guard offset `off` inside function `fn`, outermost first."""
    atoms = []
    chain = []
    for b in src.chain(off):
        if b is fn.block:
            break
        chain.append(b)
    inner_match = None
    for idx, b in enumerate(chain):
        kind, cond = if_cond(src, b)
        if kind in ("if", "elif"):
            mine = [Atom(cond)]
            cur = b
            while re.match(r"^else\b", cur.header):
                p = prev_sibling(src, cur)
                if p is None:
                    break
                k2, c2 = if_cond(src, p)
                if k2 in ("if", "elif"):
                    mine.append(Atom(c2, True))
                cur = p
            atoms.extend(mine)
        elif kind == "else":
            cur = b
            while True:
                p = prev_sibling(src, cur)
                if p is None:
                    break
                k2, c2 = if_cond(src, p)
                if k2 in ("if", "elif"):
                    atoms.append(Atom(c2, True))
                if not re.match(r"^else\b", p.header):
                    break
                cur = p
        elif kind == "loop":
            atoms.append(Atom(cond, kind="loop"))
        elif kind == "arm":
            a = Atom(cond + " =>", kind="arm")
            if b.parent is not None and if_cond(src, b.parent)[0] == "match":
                a.text = squash(src.disp[b.parent.hs:b.parent.start]) + " { " + cond + " => }"
                a.arm_truth = arm_truth(src, b.parent, cond)
            atoms.append(a)
        elif kind == "match":
            inner = chain[idx - 1] if idx > 0 else None
            if inner is None or if_cond(src, inner)[0] != "arm":
                # an arm without braces: find its pattern
                lim = inner.start if inner is not None else off
                seg = src.code[b.start + 1:lim]
                depth, j, arrow = 0, len(seg) - 1, -1
                while j > 0:
                    c = seg[j]
                    if c in ")]}":
                        depth += 1
                    elif c in "([{":
                        depth -= 1
                    elif depth == 0 and seg[j - 1:j + 1] == "=>":
                        arrow = j - 1
                        break
                    j -= 1
                if arrow >= 0:
                    k, depth = arrow - 1, 0
                    while k >= 0:
                        c = seg[k]
                        if c in ")]}":
                            depth += 1
                        elif c in "([{":
                            depth -= 1
                        elif depth == 0 and c == ",":
                            break
                        k -= 1
                    pat = squash(src.disp[b.start + 1 + k + 1:b.start + 1 + arrow])
                    a = Atom(squash(src.disp[b.hs:b.start]) + " { " + pat + " => }", kind="arm")
                    a.arm_truth = arm_truth(src, b, pat)
                    atoms.append(a)
    atoms.reverse()
    for a in atoms:
        if a.kind == "loop":
            continue
        # a local that only names a revision switch or an edition test is replaced by its definition
        mask = strip_code(a.text)
        out, last = [], 0
        for m in _IDENT.finditer(mask):
            n = m.group(1)
            inits = fn.lets.get(n, [])
            if len(inits) == 1 and re.search(r"is_on\(|Rules::Bb", inits[0]) and not re.search(r"\blet\s+(?:mut\s+)?%s\b" % n, mask):
                out.append(a.text[last:m.start(1)])
                out.append("(" + inits[0] + ")")
                last = m.end(1)
        out.append(a.text[last:])
        t = "".join(out)
        t = re.sub(r"(?:\w+::)+(sw::\w+)", r"\1", t)
        t = re.sub(r"(?:\w+::)+(Rules::\w+)", r"\1", t)
        if a.kind != "arm":
            parts = split_top(t, strip_code(t), "&&")
            if len(parts) > 1 and not a.neg:
                keep = [p for p in parts if edition_truth(p) is not True]
                if keep and len(keep) < len(parts):
                    t = " && ".join(keep)
        a.text = squash(t)
    return atoms


# ── Events of one generator function ──────────────────────────────────────────────────────

class Ev:
    def __init__(self, kind, off, **kw):
        self.kind, self.off = kind, off
        self.step = self.label = ""
        self.params = []
        self.text = ""
        self.atoms = []
        self.__dict__.update(kw)


def parse_params(fn, text, off_cond_atoms):
    """[(name, source, value, [atoms])] of a params argument."""
    t = squash(text)
    mask = strip_code(t)
    if re.match(r"^(vec!\s*\[\s*\]|Vec::new\(\)|vec!\[\]|Default::default\(\))$", t):
        return []
    m = re.match(r"^vec!\s*\[(.*)\]$", t, re.S)
    if m:
        out = []
        inner = m.group(1)
        for item in split_top(inner, strip_code(inner)):
            out.append(one_param(fn, item, []))
        return out
    m = re.match(r"^&?(?:mut\s+)?([a-z_]\w*)(?:\.clone\(\))?$", t)
    if m and m.group(1) in fn.lets:
        name = m.group(1)
        out = []
        for init in fn.lets[name]:
            if init.startswith("vec!") or init.startswith("Vec::new"):
                out.extend(parse_params(fn, init, []))
            else:
                out.append(("(" + short(init) + ")", fn.classify(init), "", []))
        src, code = fn.src, fn.src.code
        s, e = fn.body()
        for pm in re.finditer(r"\b%s\s*\.\s*(push|extend|insert)\s*\(" % re.escape(name), code[s:e]):
            o = s + pm.end() - 1
            c = close_of(code, o)
            arg = src.disp[o + 1:c]
            atoms = [a for a in conditions(src, fn, o) if a.key() not in {x.key() for x in off_cond_atoms}]
            if pm.group(1) == "push":
                out.append(one_param(fn, arg, atoms))
            else:
                out.append(("(%s %s)" % (pm.group(1), short(arg)), fn.classify(arg), "", atoms))
        return out
    return [("(" + short(t) + ")", fn.classify(t), "", [])]


def one_param(fn, item, atoms):
    m = re.match(r"^(?:\w+::)*StepParameter::(\w+)\s*(?:\((.*)\))?$", squash(item), re.S)
    if not m:
        return ("(" + short(item) + ")", fn.classify(item), "", atoms)
    inner = m.group(2) or ""
    return (m.group(1), fn.classify(inner) if inner else "const", fn.resolve(inner) if inner else "", atoms)


def seq_vars(fn):
    out = set()
    for a, t in fn.args:
        if re.search(r"\bSequence\b|SequenceStep", t):
            out.add(a)
    for n, inits in fn.lets.items():
        for init in inits:
            if re.search(r"Sequence::new|SequenceStep|\.build\(\)|build_sequence\(|_sequence\w*\(|\bseq\b", init):
                out.add(n)
    return out


def statement_at(src, off):
    code = src.code
    i, depth = off, 0
    while i > 0:
        c = code[i - 1]
        if c in ")]":
            depth += 1
        elif c in "([":
            if depth == 0:
                break
            depth -= 1
        elif c in ";{}" and depth == 0:
            break
        i -= 1
    j, depth = off, 0
    while j < len(code):
        c = code[j]
        if c in "([{":
            depth += 1
        elif c in ")]}":
            if depth == 0:
                break
            depth -= 1
        elif c == ";" and depth == 0:
            break
        j += 1
    return i, j


def events_of(fn, gen_refs):
    src, code, disp = fn.src, fn.src.code, fn.src.disp
    s, e = fn.body()
    evs = []
    svars = seq_vars(fn)

    def args_at(o):
        c = close_of(code, o)
        return split_top(disp[o + 1:c], code[o + 1:c]), c

    def step_of(a):
        m = re.match(r"^(?:\w+::)*StepId::(\w+)$", a)
        return m.group(1) if m else "(computed: %s)" % short(a)

    for m in re.finditer(r"\b(\w+)\s*\.\s*(add_labelled|add|jump|insert_hooks)\s*\(", code[s:e]):
        o = s + m.end() - 1
        if not fn.owns(o):
            continue
        args, _c = args_at(o)
        meth = m.group(2)
        if meth in ("add", "add_labelled") and not (args and "StepId" in args[0] or m.group(1) in svars):
            continue
        if meth in ("jump", "insert_hooks") and m.group(1) not in svars:
            continue
        atoms = conditions(src, fn, o)
        if meth == "add":
            evs.append(Ev("step", o, step=step_of(args[0]), params=parse_params(fn, args[1] if len(args) > 1 else "vec![]", atoms), atoms=atoms))
        elif meth == "add_labelled":
            evs.append(Ev("step", o, step=step_of(args[0]), label=fn.resolve(args[1]) if len(args) > 1 else "",
                          params=parse_params(fn, args[2] if len(args) > 2 else "vec![]", atoms), atoms=atoms))
        elif meth == "jump":
            a = args[0] if args else ""
            evs.append(Ev("step", o, step="GotoLabel", params=[("GotoLabel", fn.classify(a), fn.resolve(a), [])], atoms=atoms))
        else:
            evs.append(Ev("hooks", o, text="insert_hooks(%s): BB2025 registers no step for HookPoint::PassIntercept (step_hook.rs hooked_steps)" % ", ".join(short(a) for a in args[:2]), atoms=atoms))
    for m in re.finditer(r"\bSequenceStep::(new|with_params|labelled)\s*\(", code[s:e]):
        o = s + m.end() - 1
        if not fn.owns(o):
            continue
        args, _c = args_at(o)
        atoms = conditions(src, fn, o)
        k = m.group(1)
        lab = fn.resolve(args[1]) if k == "labelled" and len(args) > 1 else ""
        par = args[1] if k == "with_params" and len(args) > 1 else (args[2] if k == "labelled" and len(args) > 2 else "vec![]")
        evs.append(Ev("step", o, step=step_of(args[0]) if args else "?", label=lab, params=parse_params(fn, par, atoms), atoms=atoms))
    for m in re.finditer(r"(?<![\w:])SequenceStep\s*\{", code[s:e]):
        o = s + m.end() - 1
        if not fn.owns(o) or re.search(r"(struct|impl|for|->)\s*$", code[max(0, s + m.start() - 8):s + m.start()]):
            continue
        c = close_of(code, o)
        fields = {}
        for f in split_top(disp[o + 1:c], code[o + 1:c]):
            if ":" in f:
                n, v = f.split(":", 1)
                fields[n.strip()] = v.strip()
        if "step_id" not in fields:
            continue
        atoms = conditions(src, fn, o)
        lab = fields.get("label", "None")
        lab = "" if lab == "None" else fn.resolve(re.sub(r"^Some\((.*)\)$", r"\1", lab))
        evs.append(Ev("step", o, step=step_of(fields["step_id"]), label=lab,
                      params=parse_params(fn, fields.get("params", "vec![]"), atoms), atoms=atoms))
    for m in re.finditer(r"\.\s*add_to\s*\(", code[s:e]):
        o = s + m.end() - 1
        if not fn.owns(o):
            continue
        a, b = statement_at(src, o)
        st = squash(disp[a:b])
        if "ActivationSequenceBuilder" not in st:
            continue
        calls = re.findall(r"\.\s*(with_\w+|prevent_null_defender)\s*\(", code[a:b])
        detail = []
        for cm in re.finditer(r"\.\s*(with_\w+|prevent_null_defender)\s*\(", code[a:b]):
            oo = a + cm.end() - 1
            cc = close_of(code, oo)
            arg = squash(disp[oo + 1:cc])
            detail.append("%s(%s%s)" % (cm.group(1), fn.resolve(arg) if arg else "", " <-" + fn.classify(arg) if arg and fn.classify(arg) != "const" else ""))
        evs.append(Ev("include", o, text="ActivationSequenceBuilder::add_to [" + ", ".join(detail) + "]", atoms=conditions(src, fn, o), target="ActivationSequenceBuilder::add_to"))
    for ref, o in gen_refs:
        if s < o < e and fn.owns(o):
            evs.append(Ev("include", o, text=ref.label(), atoms=conditions(src, fn, o), target=ref.label()))
    # edits of a step list after it was built
    for m in re.finditer(r"\b(\w+)((?:\s*\.\s*\w+(?:\(\))?|\s*\[[^\]]*\])*)\s*\.\s*(retain|insert|remove|truncate|splice|swap|reverse|pop|drain|iter_mut|last_mut|first_mut|get_mut)\s*\(", code[s:e]):
        o = s + m.start(3)
        if not fn.owns(o) or m.group(1) not in svars:
            continue
        a, b = statement_at(src, o)
        evs.append(Ev("edit", o, text=squash(disp[a:b]), atoms=conditions(src, fn, o)))
    for m in re.finditer(r"\.\s*(label|step_id|push_log)\s*=(?!=)|\.\s*params\s*(?:=(?!=)|\.\s*(?:push|insert|retain|extend|clear)\s*\()", code[s:e]):
        o = s + m.start()
        if not fn.owns(o):
            continue
        a, b = statement_at(src, o)
        st = squash(disp[a:b])
        if any(ev.kind == "edit" and ev.text == st for ev in evs):
            continue
        evs.append(Ev("edit", o, text=st, atoms=conditions(src, fn, o)))
    for m in re.finditer(r"\breturn\b", code[s:e]):
        o = s + m.start()
        if not fn.owns(o):
            continue
        atoms = conditions(src, fn, o)
        if not atoms:
            continue
        a, b = statement_at(src, o)
        evs.append(Ev("return", o, text=squash(disp[o:b])[:160], atoms=atoms))
    evs.sort(key=lambda ev: ev.off)
    # an edit row that only wraps another edit row (the enclosing `if let` / `for` statement) is dropped
    edits = [ev for ev in evs if ev.kind == "edit"]
    drop = {id(a) for a in edits for b in edits if a is not b and len(a.text) > len(b.text) and b.text in a.text}
    return [ev for ev in evs if id(ev) not in drop]


# ── Generators and references to them ─────────────────────────────────────────────────────

class Ref:
    def __init__(self, fn):
        self.fn = fn

    def label(self):
        return "%s (%s)" % (self.fn.qual, self.fn.src.rel[len(ENGINE):])


COMMON_NAMES = {"new", "default", "build", "add", "push", "from", "into", "execute_step", "start", "handle_command",
                "execute_step_inner", "json_fields", "set_parameter", "id", "run", "apply"}


def find_fns(sources, tests, live):
    fns = []
    for rel, src in sources.items():
        if rel in tests or rel in SKIP_FILES or not rel.startswith(ENGINE):
            continue
        for b in src.blocks:
            if not is_fn(b) or src.in_test(b.start + 1) or _TEST_HDR.search(b.header):
                continue
            fns.append(Fn(src, b))
    return fns


def is_generator(fn):
    if fn.impl in SKIP_IMPLS or fn.name in SKIP_FNS:
        return False
    s, e = fn.body()
    code = fn.src.code
    own = lambda m: fn.owns(s + m.start())
    emits = any(own(m) for m in re.finditer(r"\.\s*add(?:_labelled)?\s*\(\s*(?:\w+::)*StepId::|\bSequenceStep::(?:new|with_params|labelled)\s*\(|(?<![\w:])SequenceStep\s*\{\s*(?:push_log|step_id)|\.\s*add_to\s*\(\s*&mut", code[s:e]))
    if emits:
        return True
    if re.search(r"SequenceStep", fn.ret):
        return True
    if any(re.search(r"SequenceStep|&mut\s+Sequence\b", t) for _a, t in fn.args):
        return bool(re.search(r"\.\s*(?:retain|insert|remove|truncate|iter_mut|push|label\s*=|params)", code[s:e]))
    return False


def edition_of_path(p):
    for ed in ("bb2016", "bb2020", "bb2025", "mixed", "common"):
        if ("/" + ed + "/") in p or ("::" + ed + "::") in p:
            return ed
    return ""


def find_refs(sources, tests, gens):
    """[(Ref, src, off)] for every call of a generator function outside its own definition."""
    by_name = {}
    for g in gens:
        by_name.setdefault(g.name, []).append(g)
    names = sorted(by_name, key=len, reverse=True)
    pat = re.compile(r"((?:\w+::)*)\b(%s)\s*\(" % "|".join(re.escape(n) for n in names))
    out = []
    for rel, src in sources.items():
        if rel in tests or rel in SKIP_FILES:
            continue
        uses = " ".join(re.findall(r"\buse\s+[^;]+;", src.code))
        aliases = {}
        for u in re.findall(r"\buse\s+[^;]+;", src.code):
            for am in re.finditer(r"([\w:]+)\s+as\s+(\w+)", u):
                head = u[:am.start()]
                aliases[am.group(2)] = (am.group(1).split("::")[-1], am.group(1), head)
        for m in pat.finditer(src.code):
            off = m.start(2)
            pre = src.code[max(0, m.start() - 6):m.start()]
            if re.search(r"\bfn\s+$", pre) or src.in_test(off):
                continue
            qual, name = m.group(1), m.group(2)
            method = src.code[:m.start()].rstrip().endswith(".")
            cands = by_name[name]
            segs = [x for x in qual.split("::") if x]
            ty = segs[-1] if segs and segs[-1][:1].isupper() else None
            alias_ed = ""
            if ty in aliases and not any(g.impl == ty for g in cands):
                ty, local, head = aliases[ty]
                alias_ed = edition_of_path("::" + local + "::") or edition_of_path(head)
                stem = local.split("::")[-2] if local.count("::") else ""
                pick = [g for g in cands if g.impl == ty and (not alias_ed or edition_of_path(g.src.rel) == alias_ed)]
                pick = [g for g in pick if os.path.basename(g.src.rel)[:-3] == stem] or pick
                for g in pick:
                    out.append((Ref(g), src, off, len(pick) > 1))
                continue
            if ty == "Self" or (method and re.search(r"\bself\s*\.\s*$", src.code[max(0, m.start() - 8):m.start()])):
                fb = src.fn_block(off)
                impl = src.impl_of(fb) if fb else None
                cands = [g for g in cands if g.src is src and g.impl == impl]
            elif ty:
                cands = [g for g in cands if g.impl == ty]
            elif method:
                continue
            else:
                cands = [g for g in cands if g.impl is None]
                if name in COMMON_NAMES:
                    continue
                if not segs:
                    same = [g for g in cands if g.src is src]
                    cands = same or [g for g in cands if re.search(r"\b%s\b" % re.escape(name), uses)]
            if len(cands) > 1:
                mods = [x for x in segs if not x[:1].isupper() and x not in ("crate", "super", "self")]
                narrowed = [g for g in cands if all(("/" + x + "/") in g.src.rel or g.src.rel.endswith("/" + x + ".rs") for x in mods)] if mods else []
                if not narrowed and ty:
                    um = re.findall(r"\buse\s+([^;]*\b%s\b[^;]*);" % re.escape(ty), src.code)
                    eds = {edition_of_path(u) for u in um} - {""}
                    narrowed = [g for g in cands if edition_of_path(g.src.rel) in eds]
                    # `use ...::block::Block` names the module file
                    stems = {s2 for u in um for s2 in re.findall(r"(\w+)::(?:\{[^}]*)?\b%s\b" % re.escape(ty), u)}
                    by_stem = [g for g in (narrowed or cands) if os.path.basename(g.src.rel)[:-3] in stems]
                    narrowed = by_stem or narrowed
                if not narrowed:
                    ed = edition_of_path(rel)
                    narrowed = [g for g in cands if edition_of_path(g.src.rel) == ed]
                cands = narrowed or cands
            for g in cands:
                if g.block.start < off < g.block.end and g.src is src:
                    continue  # recursion
                out.append((Ref(g), src, off, len(cands) > 1))
    return out


# ── Rendering ─────────────────────────────────────────────────────────────────────────────

def esc(s):
    return s.replace("|", "\\|").replace("\n", " ")


def show_atoms(atoms):
    return " AND ".join(a.show() for a in atoms) if atoms else ""


def truth_of(atoms):
    vals = [a.truth() for a in atoms]
    if any(v is False for v in vals):
        return False
    return True


def variable(atoms):
    return [a for a in atoms if a.truth() is None]


def show_param(p):
    name, kind, value, atoms = p
    if kind == "const":
        s = "%s=%s" % (name, value) if value else name
    else:
        s = "%s<-%s(%s)" % (name, kind, value) if value else "%s<-%s" % (name, kind)
    if atoms:
        v = variable(atoms)
        if not truth_of(atoms):
            return ""
        if v:
            s += " [only if " + show_atoms(v) + "]"
    return "`" + s + "`"


def struct_fields(sources, name, first):
    for rel in [first] + sorted(sources):
        if rel != first and (not rel.startswith(STEP + "generator/") or "/bb2016/" in rel or "/bb2020/" in rel):
            continue
        src = sources[rel]
        m = re.search(r"\bpub struct %s\s*(?:<[^>]*>)?\s*\{" % re.escape(name), src.code)
        if m:
            o = m.end() - 1
            c = close_of(src.code, o)
            out = []
            for f in split_top(src.disp[o + 1:c], src.code[o + 1:c]):
                f = re.sub(r"#\[[^\]]*\]\s*", "", f)
                f = re.sub(r"^pub(?:\([a-z]+\))?\s+", "", f)
                if ":" in f:
                    out.append(f)
            return rel, out
        if re.search(r"\bpub struct %s\s*;" % re.escape(name), src.code):
            return rel, []
    return None, None


def build(sources=None):
    sources = sources or {rel: Source(rel) for rel in rust_files(SCAN)}
    tests = test_only_files(sources)
    live, unresolved = live_step_files(sources)
    fns = find_fns(sources, tests, live)
    gens_all = [f for f in fns if is_generator(f)]
    gens = [g for g in gens_all if file_scope(g.src.rel, live) == "live"]
    not_live = [g for g in gens_all if file_scope(g.src.rel, live) != "live"]
    refs = find_refs(sources, tests, gens)
    by_fn = {}
    for ref, src, off, amb in refs:
        by_fn.setdefault(id(ref.fn), []).append((src, off, amb))
    data = []
    order = sorted(gens, key=lambda g: (kind_rank(g), g.src.rel, g.line))
    all_evs = {}
    for g in order:
        inner = [(ref, off) for ref, src, off, _a in refs if src is g.src]
        evs = events_of(g, inner)
        if kind_rank(g) == 3:
            evs = [ev for ev in evs if ev.kind != "return"]
        all_evs[id(g)] = evs
    for g in order:
        evs = all_evs[id(g)]
        sites = []
        if g.qual == "ActivationSequenceBuilder::add_to":
            for o in order:
                for ev in all_evs[id(o)]:
                    if ev.kind == "include" and getattr(ev, "target", "") == g.qual:
                        fname = o.name
                        sites.append((o.src.rel, o.src.line_of(ev.off), fname, "call", "live", False))
        for src, off, amb in by_fn.get(id(g), []):
            scope = file_scope(src.rel, live)
            fb = src.fn_block(off)
            fname = _FN.search(fb.header).group(1) if fb else "-"
            a, b = statement_at(src, off)
            st = src.code[a:b]
            how = next((k for k in ("push_seq", "then_push", "push_sequence") if re.search(r"\b%s\s*\(" % k, st)), "call")
            sites.append((src.rel, src.line_of(off), fname, how, scope, amb))
        data.append((g, evs, sorted(set(sites))))
    return sources, live, unresolved, data, not_live, refs, tests


def kind_rank(g):
    r = g.src.rel
    if r.startswith(STEP + "generator/bb2025/"):
        return 0
    if r == STEP + "sequences.rs":
        return 1
    if r.startswith(STEP + "generator/"):
        return 2
    return 3


def kind_name(g):
    return ["generator (bb2025)", "sequences.rs", "generator (shared)", "inline builder"][kind_rank(g)]


def classify_gen(g, evs):
    steps = [ev for ev in evs if ev.kind in ("step", "include") and truth_of(ev.atoms)]
    edits = [ev for ev in evs if ev.kind == "edit" and truth_of(ev.atoms)]
    rets_all = [ev for ev in evs if ev.kind == "return" and truth_of(ev.atoms) and variable(ev.atoms)]
    rets = [ev for ev in rets_all if not all("is_on(" in a.text for a in variable(ev.atoms))]
    atoms = {}
    for ev in steps + edits + rets_all:
        for a in variable(ev.atoms):
            atoms[a.text if a.kind != "loop" else "LOOP " + a.text] = a
    loops = [a for a in atoms.values() if a.kind == "loop"]
    computed = [ev for ev in steps if ev.kind == "step" and ev.step.startswith("(computed")]
    rev = [k for k, a in atoms.items() if "is_on(" in k and a.kind != "loop"]
    other = [k for k, a in atoms.items() if "is_on(" not in k and a.kind != "loop"]
    cond_steps = sorted({ev.step if ev.kind == "step" else "[" + ev.target.split(" (")[0] + "]" for ev in steps if variable(ev.atoms)})
    pcond = sum(1 for ev in steps if ev.kind == "step" for p in ev.params if p[3] and variable(p[3]) and truth_of(p[3]))
    notes = []
    if pcond:
        notes.append("%d parameter(s) attached conditionally" % pcond)
    if edits:
        notes.append("%d edit(s) of the built list" % len(edits))
    own = [ev for ev in steps if ev.kind == "step"]
    incs = [ev for ev in steps if ev.kind == "include"]
    if g.qual != "ActivationSequenceBuilder::add_to" and any(re.search(r"SequenceStep|&mut\s+Sequence\b", t) for _a, t in g.args):
        return ("list edit: fold into the caller's variants",
                "edits a list it is handed (%d edit(s), %d step(s) inserted); the variants belong to the generator that calls it" % (len(edits), len(own)), cond_steps)
    if kind_rank(g) == 3 and len(incs) >= 2 and len(incs) > len(own) and any(variable(ev.atoms) for ev in incs):
        return ("dispatcher: chooses among tables at run time",
                "pushes one of %d other generators depending on game state; each target is its own table%s" % (
                    len({ev.target for ev in incs}), "; %d step(s) of its own" % len(own) if own else ""), cond_steps)
    if not steps and not edits:
        return "composes nothing itself", "no step is added in this function body for BB2025" + ("; " + "; ".join(notes) if notes else ""), cond_steps
    if loops or computed:
        why = []
        if loops:
            why.append("steps are added inside %d loop(s) over run-time data" % len(loops))
        if computed:
            why.append("%d step(s) have a StepId that is not a literal" % len(computed))
        return "built from run-time data", "; ".join(why + notes), cond_steps
    if not other and not rets:
        if rev:
            return "constant table", "the only conditions are %d revision switch(es); at the default revision (all on) the list is fixed" % len(rev) + ("; " + "; ".join(notes) if notes else ""), cond_steps
        return "constant table", "no condition changes the step list" + ("; " + "; ".join(notes) if notes else ""), cond_steps
    k = len(other) + (1 if rets else 0)
    if k <= 3:
        names = ["`%s`" % (o if len(o) <= 120 else o[:117] + "...") for o in other] + (["early return"] if rets else [])
        return "%d variants chosen at push time" % (2 ** k), "at most 2^%d from: %s" % (k, "; ".join(names)) + (" (plus %d revision switch(es))" % len(rev) if rev else "") + ("; " + "; ".join(notes) if notes else ""), cond_steps
    return "needs a skip predicate", "%d independent conditions guard: %s" % (k, ", ".join(cond_steps)) + ("; " + "; ".join(notes) if notes else ""), cond_steps


def render(built):
    sources, live, unresolved, data, not_live, refs, tests = built
    L = []
    L.append("# F2.2 Sequence generators (BB2025)")
    L.append("")
    L.append("Generated by `scripts/fast_inv_generators.py`; `--check` fails when the source and this file differ.")
    L.append("")
    L.append("Scope: every non-test function of `ffb-engine/src` outside `bb2016/` and `bb2020/` paths, and outside step files that `make_step` does not build for a BB2025 StepId, "
             "that adds a step (`.add(StepId::..)`, `.add_labelled(..)`, `.jump(..)`, `SequenceStep::new / with_params / labelled`, a `SequenceStep { .. }` literal, "
             "`ActivationSequenceBuilder .. .add_to(..)`), returns `Vec<SequenceStep>`, or edits a step list it is handed. "
             "Kinds: the files of `step/generator/bb2025/`, `step/sequences.rs`, shared generators (`generator/common`, `generator/mixed`, `generator/*.rs`), and inline builders in live step files, the driver and utilities.")
    L.append("")
    L.append("How to read a step table. Rows are in source order, which is the order of the built list unless an edit row says otherwise. "
             "A numbered row is one step; `->` is another generator spliced in at that place (its steps are in its own section). "
             "Parameters: `Name=value` is a constant; `Name<-param(expr)` comes from the generator's arguments; `Name<-state(expr)` is read from the game or the step at push time; `Name<-run-time(expr)` could not be traced to either. "
             "The condition column quotes every enclosing `if` / `else` / `match` arm / loop from the source; a condition that only tests the edition is evaluated for BB2025 (true ones are dropped, rows under false ones are left out and counted).")
    L.append("")
    L.append("Revision switches: `ServerRevision::default()` is `ServerRevision::newest()` (`ffb-model/src/model/server_revision.rs`: `switches_on = SWITCHES.len()`), so `server_revision.is_on(sw::X)` is TRUE for every switch on the default path. "
             "A generator's params struct may default to `ServerRevision::base()` (all off): the push sites pass `game.server_revision`. `bb2025_revision(game)` in `generator/bb2025/mod.rs` gives the game's revision for a BB2025 game and the base otherwise.")
    L.append("")
    L.append("Parsing limits: source text only, no type checking. A step whose StepId is a variable is shown as `(computed: ..)`. "
             "A parameter vector built by a helper call is shown as the call. A `match` arm without braces is quoted by its pattern; conditions inside closures other than iterator adapters are not seen. "
             "An early `return` is listed as its own row and the rows after it are not re-marked. Calls of a generator are matched by name and path (`Type::fn`, module qualifier, `use` lines); a call that could be one of several same-named generators is marked `?`. "
             "Step lists built by `skill_behaviour` hooks through `StepOutcome` without a `SequenceStep` are not found.")
    L.append("")
    rows = []
    for g, evs, sites in data:
        cls, why, cond_steps = classify_gen(g, evs)
        n = sum(1 for ev in evs if ev.kind == "step" and truth_of(ev.atoms))
        inc = sum(1 for ev in evs if ev.kind == "include" and truth_of(ev.atoms))
        nc = sum(1 for ev in evs if ev.kind in ("step", "include") and truth_of(ev.atoms) and variable(ev.atoms))
        rows.append((g, evs, sites, cls, why, n, inc, nc))
    L.append("## Summary")
    L.append("")
    counts = {}
    for r in rows:
        key = re.sub(r"^\d+ variants", "N variants", r[3])
        counts[key] = counts.get(key, 0) + 1
    L.append("| classification | generators |")
    L.append("|---|---|")
    for k in sorted(counts):
        L.append("| %s | %d |" % (k, counts[k]))
    L.append("| total | %d |" % len(rows))
    L.append("")
    L.append("| # | generator | file | kind | steps | spliced | conditional | call sites | classification |")
    L.append("|---|---|---|---|---|---|---|---|---|")
    for i, (g, evs, sites, cls, why, n, inc, nc) in enumerate(rows, 1):
        L.append("| %d | `%s` | `%s:%d` | %s | %d | %d | %d | %d | %s |" % (
            i, g.qual, g.src.rel[len(ENGINE):], g.line, kind_name(g), n, inc, nc, sum(1 for s in sites if s[4] == "live"), cls))
    L.append("")
    # revision switches
    L.append("## Revision switches that change a step list")
    L.append("")
    L.append("| switch | generator | condition | default path (newest revision) |")
    L.append("|---|---|---|---|")
    seen = set()
    for g, evs, sites, cls, why, n, inc, nc in rows:
        for ev in evs:
            pools = [(ev.atoms, ev)] + [(p[3], ev) for p in ev.params]
            for atoms, _e in pools:
                for a in atoms:
                    if "is_on(" not in a.text or a.kind == "loop":
                        continue
                    for sm in re.finditer(r"(!?)[\s(]*[\w.:\s]*?is_on\(\s*(?:\w+::)*(\w+)\s*\)", a.text):
                        on = (sm.group(1) != "!") != a.neg
                        simple = "||" not in a.text
                        key = (sm.group(2), g.qual, g.src.rel, a.text, a.neg)
                        if key in seen:
                            continue
                        seen.add(key)
                        L.append("| `%s` | `%s` (`%s`) | %s | %s |" % (
                            sm.group(2), g.qual, os.path.basename(g.src.rel), esc(a.show()),
                            ("this branch is taken" if on else "this branch is skipped") if simple else "see the condition (`||`)"))
    L.append("")
    L.append("## Generators")
    for i, (g, evs, sites, cls, why, n, inc, nc) in enumerate(rows, 1):
        L.append("")
        L.append("### %d. `%s`" % (i, g.qual))
        L.append("")
        L.append("`%s:%d` (%s)" % (g.src.rel[len(ENGINE):], g.line, kind_name(g)))
        L.append("")
        L.append("Arguments: " + (", ".join("`%s: %s`" % a for a in g.args) if g.args else "none") + (". Returns `%s`." % g.ret if g.ret else "."))
        for a, t in g.args:
            m = re.search(r"\b(\w+Params)\b", t)
            if m:
                rel, fields = struct_fields(sources, m.group(1), g.src.rel)
                if rel:
                    L.append("")
                    L.append("`%s` (`%s`): %s" % (m.group(1), rel[len(ENGINE):], ", ".join("`%s`" % esc(f) for f in fields) if fields else "no fields"))
        L.append("")
        L.append("| # | step | label | parameters | condition |")
        L.append("|---|---|---|---|---|")
        idx, skipped = 0, 0
        for ev in evs:
            if not truth_of(ev.atoms):
                skipped += 1
                continue
            cond = esc(show_atoms(variable(ev.atoms))) or "-"
            if ev.kind == "step":
                idx += 1
                ps = [show_param(p) for p in ev.params]
                L.append("| %d | %s | %s | %s | %s |" % (idx, ev.step, esc(ev.label) or "-", esc(", ".join(p for p in ps if p)) or "-", cond))
            elif ev.kind == "include":
                L.append("| -> | %s | | | %s |" % (esc(ev.text), cond))
            elif ev.kind == "hooks":
                L.append("| (none) | %s | | | %s |" % (esc(ev.text), cond))
            elif ev.kind == "edit":
                L.append("| edit | `%s` | | | %s |" % (esc(ev.text if len(ev.text) <= 300 else ev.text[:297] + "..."), cond))
            elif ev.kind == "return":
                if variable(ev.atoms):
                    L.append("| return | `%s` (the rows below are not added when the condition holds) | | | %s |" % (esc(ev.text), cond))
        if skipped:
            L.append("")
            L.append("%d row(s) under a condition that is false for BB2025 left out." % skipped)
        L.append("")
        livesites = [s for s in sites if s[4] == "live"]
        if livesites:
            L.append("Call sites: " + ", ".join("`%s:%d` (`%s`, %s%s)" % (s[0][len("crates/"):], s[1], s[2], s[3], ", ?" if s[5] else "") for s in livesites))
        elif g.name in STEP_METHODS:
            L.append("Call sites: the driver runs it as the step's `%s`." % g.name)
        else:
            L.append("Call sites: none found in live BB2025 code by name" + (" (%d in other-edition or not-live files)" % len(sites) if sites else "") + ".")
        L.append("")
        L.append("Suggested: **%s**. %s." % (cls, why[:1].upper() + why[1:]))
    L.append("")
    L.append("## Push calls with no generator call in the statement")
    L.append("")
    L.append("`push_seq(` / `then_push(` / `push_sequence(` in live code whose argument is a local variable or an inline vector (the list is built in the same function, which is listed above when it adds steps).")
    L.append("")
    L.append("| file | line | function | call | argument |")
    L.append("|---|---|---|---|---|")
    ref_at = {(src.rel, off) for _r, src, off, _a in refs}
    n_push = 0
    for rel in sorted(sources):
        src = sources[rel]
        if rel in tests or rel in SKIP_FILES or file_scope(rel, live) != "live":
            continue
        for m in re.finditer(r"\b(push_seq|then_push|push_sequence)\s*\(", src.code):
            o = m.end() - 1
            if src.in_test(o) or re.search(r"\bfn\s+$", src.code[max(0, m.start() - 4):m.start()]):
                continue
            n_push += 1
            c = close_of(src.code, o)
            if any(r == rel and o < off < c for r, off in ref_at):
                continue
            fb = src.fn_block(o)
            arg = squash(src.disp[o + 1:c])
            L.append("| `%s` | %d | `%s` | %s | `%s` |" % (rel[len("crates/"):], src.line_of(o), _FN.search(fb.header).group(1) if fb else "-", m.group(1), esc(arg if len(arg) <= 140 else arg[:137] + "...")))
    L.append("")
    L.append("Push calls in live code in total: %d." % n_push)
    L.append("")
    L.append("## Step-building functions outside the BB2025 scope")
    L.append("")
    by_why = {}
    for g in not_live:
        by_why.setdefault(file_scope(g.src.rel, live), []).append(g)
    for why in sorted(by_why):
        L.append("%s: %d function(s) in %d file(s)." % (why[:1].upper() + why[1:], len(by_why[why]), len({g.src.rel for g in by_why[why]})))
        L.append("")
    L.append("Functions in step files that are not live for BB2025:")
    L.append("")
    for g in sorted(not_live, key=lambda g: (g.src.rel, g.line)):
        if file_scope(g.src.rel, live) != "edition path":
            L.append("- `%s` `%s:%d`" % (g.qual, g.src.rel[len(ENGINE):], g.line))
    L.append("")
    L.append("StepIds of `java_step_dispatch.tsv` (bb2025) whose step file could not be resolved from `make_step`: %s." % (", ".join(unresolved) if unresolved else "none"))
    L.append("")
    L.append("StepIds that `make_step` builds from a file below `step/bb2025/` but that the tsv does not list as bb2025 (steps of later upstream merges; counted as live here): %s." % (
        ", ".join("%s (`%s`)" % (s, f[len(STEP):]) for s, f in sorted(EXTRA)) if EXTRA else "none"))
    L.append("")
    return "\n".join(L), rows


def main():
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    text, rows = render(build())
    if "--summary" in sys.argv:
        for i, (g, evs, sites, cls, why, n, inc, nc) in enumerate(rows, 1):
            print("%3d %-44s %-58s st=%-3d inc=%-2d cond=%-2d sites=%-2d %s" % (
                i, g.qual[:44], g.src.rel[len(STEP):][:58], n, inc, nc, sum(1 for s in sites if s[4] == "live"), cls))
        return 0
    if "--check" in sys.argv:
        try:
            with open(OUT, encoding="utf-8") as f:
                old = f.read()
        except FileNotFoundError:
            print("missing " + OUT)
            return 1
        if old != text:
            a, b = old.split("\n"), text.split("\n")
            sa, sb = set(a), set(b)
            for line in a:
                if line not in sb:
                    print("- " + line[:300])
            for line in b:
                if line not in sa:
                    print("+ " + line[:300])
            print("generators.md differs from the source")
            return 1
        print("generators.md is up to date")
        return 0
    os.makedirs(os.path.dirname(OUT), exist_ok=True)
    with open(OUT, "w", encoding="utf-8", newline="\n") as f:
        f.write(text)
    print("wrote %s: %d generators" % (OUT, len(rows)))
    return 0


if __name__ == "__main__":
    sys.exit(main())
