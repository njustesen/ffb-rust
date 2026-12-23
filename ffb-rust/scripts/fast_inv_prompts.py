#!/usr/bin/env python3
"""F2.9 inventory: prompts and actions live under BB2025 -> docs/fast/prompts.md.

    python -I scripts/fast_inv_prompts.py            regenerate the table
    python -I scripts/fast_inv_prompts.py --check    exit 1 when the source no longer matches it

This file also holds the source model shared by the other scripts/fast_inv_*.py (lexer,
test stripping, module tree, BB2025 liveness); they load it by path.
"""
import bisect
import math
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
CRATES = ROOT / "crates"
LIVE_CRATES = ["ffb-engine", "ffb-model", "ffb-mechanics"]
OTHER_CRATES = ["ffb-server", "ffb-parity", "ffb-protocol", "ffb-client", "ffb-fast", "ffb-fast-bridge"]
EDITION_DIRS = {"bb2016", "bb2020"}

# ───────────────────────────── lexer ─────────────────────────────

_TOK = re.compile(r'//|/\*|(?<![A-Za-z0-9_])b?r(#*)"|"|\'')
_STR = re.compile(r'"(?:[^"\\]|\\.)*"', re.S)
_CHAR = re.compile(r"'(?:\\(?:x[0-9a-fA-F]{2}|u\{[0-9a-fA-F_]{1,6}\}|.)|[^\\'\n])'")
_NOT_NL = re.compile(r"[^\n]")


def _blank(s):
    return _NOT_NL.sub(" ", s)


def mask(src):
    """Return (code, noc): `code` has comments, string and char contents blanked; `noc` has
    only comments blanked. Both keep every offset and newline of `src`."""
    code, noc = [], []
    pos, n = 0, len(src)
    while True:
        m = _TOK.search(src, pos)
        if not m:
            code.append(src[pos:])
            noc.append(src[pos:])
            break
        s = m.start()
        code.append(src[pos:s])
        noc.append(src[pos:s])
        t = m.group(0)
        if t == "//":
            e = src.find("\n", s)
            e = n if e < 0 else e
            b = _blank(src[s:e])
            code.append(b)
            noc.append(b)
        elif t == "/*":
            depth, j = 1, s + 2
            while depth and j < n:
                a, b2 = src.find("/*", j), src.find("*/", j)
                if b2 < 0:
                    j = n
                    break
                if 0 <= a < b2:
                    depth, j = depth + 1, a + 2
                else:
                    depth, j = depth - 1, b2 + 2
            e = j
            b = _blank(src[s:e])
            code.append(b)
            noc.append(b)
        elif t == "'":
            m2 = _CHAR.match(src, s)
            if m2:
                e = m2.end()
                code.append("'" + " " * (e - s - 2) + "'")
                noc.append(src[s:e])
            else:
                e = s + 1
                code.append("'")
                noc.append("'")
        elif t == '"':
            m2 = _STR.match(src, s)
            e = m2.end() if m2 else n
            code.append('"' + _blank(src[s + 1:e - 1]) + '"')
            noc.append(src[s:e])
        else:  # raw string
            close = '"' + m.group(1)
            k = src.find(close, m.end())
            e = n if k < 0 else k + len(close)
            code.append(" " * (m.end() - s - 1) + '"' + _blank(src[m.end():e - len(close)]) + '"' + " " * len(m.group(1)))
            noc.append(src[s:e])
        pos = e
    return "".join(code), "".join(noc)


_OPEN = {"{": "}", "(": ")", "[": "]"}
_BR = {c: re.compile("[" + re.escape(c) + re.escape(d) + "]") for c, d in _OPEN.items()}


def match_close(code, i):
    """Offset just past the bracket that closes the opener at code[i]."""
    op = code[i]
    depth = 0
    for m in _BR[op].finditer(code, i):
        if m.group(0) == op:
            depth += 1
        else:
            depth -= 1
            if depth == 0:
                return m.end()
    return len(code)


def blank_ranges(s, ranges):
    if not ranges:
        return s
    out, pos = [], 0
    for a, b in sorted(ranges):
        if a < pos:
            a = pos
        if b <= a:
            continue
        out.append(s[pos:a])
        out.append(_blank(s[a:b]))
        pos = b
    out.append(s[pos:])
    return "".join(out)


_CFGTEST = re.compile(r"#\[cfg\(\s*(?:test|all\(\s*test\b[^\]]*)\s*\)\]")
_ATTR = re.compile(r"\s*#\[")
_MODDECL = re.compile(r"\bmod\s+(\w+)\s*;")


def test_ranges(code):
    """Ranges of `#[cfg(test)]` items and the names of `#[cfg(test)] mod x;` children."""
    ranges, mods, pos = [], set(), 0
    while True:
        m = _CFGTEST.search(code, pos)
        if not m:
            break
        j = m.end()
        while True:
            a = _ATTR.match(code, j)
            if not a:
                break
            j = match_close(code, a.end() - 1)
        b, c = code.find("{", j), code.find(";", j)
        if b < 0 and c < 0:
            end = len(code)
        elif c >= 0 and (b < 0 or c < b):
            end = c + 1
            d = _MODDECL.search(code, j, end)
            if d:
                mods.add(d.group(1))
        else:
            end = match_close(code, b)
        ranges.append((m.start(), end))
        pos = end
    return ranges, mods


_RULE = r"(?:\b\w+::)*Rules::Bb20(?:16|20)"
_ARM = re.compile(r"(" + _RULE + r"\s*(?:\|\s*" + _RULE + r"\s*)*)=>")
_TUPLE_ARM = re.compile(r"\(([^()=;{}]*Rules::Bb20(?:16|20)\b[^()=;{}]*)\)\s*=>")
_IFRULE = re.compile(r"\bif\s+([^{};]*?)==\s*" + _RULE + r"\s*\{")
_IF25 = re.compile(r"\bif\s+([^{};]*?)([!=]=)\s*(?:\b\w+::)*Rules::Bb2025\s*\{")
_EDFN = re.compile(r"\bfn\s+build_bb20(?:16|20)\b[^{;]*\{")


def edition_ranges(code):
    """Ranges that run only for BB2016 / BB2020: match arms whose pattern is only those rules
    (alone or in a tuple without Bb2025), `if .. == Rules::Bb2016|Bb2020 { }` blocks (no `||`),
    the `else { }` of a plain `if x == Rules::Bb2025`, the block of a plain
    `if x != Rules::Bb2025`, and `fn build_bb2016|build_bb2020`."""
    ranges = []
    arms = [(m.start(), m.end()) for m in _ARM.finditer(code)]
    arms += [(m.start(), m.end()) for m in _TUPLE_ARM.finditer(code) if "Bb2025" not in m.group(1)]
    for a_start, a_end in arms:
        k = a_start - 1
        while k >= 0 and code[k].isspace():
            k -= 1
        if k >= 0 and code[k] == "|":
            continue
        j = a_end
        while j < len(code) and code[j].isspace():
            j += 1
        if j < len(code) and code[j] == "{":
            end = match_close(code, j)
        else:
            depth, end = 0, j
            while end < len(code):
                ch = code[end]
                if ch in "([{":
                    depth += 1
                elif ch in ")]}":
                    if depth == 0:
                        break
                    depth -= 1
                elif ch == "," and depth == 0:
                    break
                end += 1
        ranges.append((j, end))
    for m in _IFRULE.finditer(code):
        if "||" in m.group(1):
            continue
        ranges.append((m.end() - 1, match_close(code, m.end() - 1)))
    for m in _IF25.finditer(code):
        cond = m.group(1)
        if "||" in cond or "&&" in cond or re.search(r"\bif\b|\blet\b", cond):
            continue
        b = m.end() - 1
        e = match_close(code, b)
        if m.group(2) == "!=":
            ranges.append((b, e))
            continue
        em = re.compile(r"\s*else\s*\{").match(code, e)
        if em:
            ranges.append((em.end() - 1, match_close(code, em.end() - 1)))
    for m in _EDFN.finditer(code):
        ranges.append((m.end() - 1, match_close(code, m.end() - 1)))
    return ranges


# ───────────────────────────── source model ─────────────────────────────


class SrcFile:
    __slots__ = ("crate", "rel", "path", "raw", "code", "noc", "_nl", "test_mods", "cls", "ref_by", "gated")

    def __init__(self, crate, rel, path):
        self.crate, self.rel, self.path = crate, rel, path
        self.raw = path.read_text(encoding="utf-8", errors="replace")
        code, noc = mask(self.raw)
        tr, self.test_mods = test_ranges(code)
        code, noc = blank_ranges(code, tr), blank_ranges(noc, tr)
        er = edition_ranges(code)
        self.gated = len(er)
        self.code, self.noc = blank_ranges(code, er), blank_ranges(noc, er)
        self._nl = None
        self.cls = None
        self.ref_by = []

    def line(self, pos):
        if self._nl is None:
            self._nl = [m.start() for m in re.finditer("\n", self.raw)]
        return bisect.bisect_left(self._nl, pos) + 1

    @property
    def key(self):
        return self.crate + "/" + self.rel

    def segs(self):
        parts = self.rel[:-3].split("/")
        if parts[-1] in ("mod", "lib", "main"):
            parts = parts[:-1]
        return parts

    def in_edition_dir(self):
        return any(p in EDITION_DIRS for p in self.rel.split("/")[:-1])


CRATE_IDENT = {"ffb_engine": "ffb-engine", "ffb_model": "ffb-model", "ffb_mechanics": "ffb-mechanics"}
_STEP_IMPL = re.compile(r"\bimpl\s+(?:\w+::)*Step\s+for\s+(\w+)")
_MOD = re.compile(r"(?:^|[\s;}])(?:pub(?:\([^)]*\))?\s+)?mod\s+(\w+)\s*;")
_PATHTOK = re.compile(r"(?<![\w:])(?:\w+::)+\w+")
_USE = re.compile(r"\buse\s+([^;]+);")


def camel_to_upper_snake(name):
    return re.sub(r"(?<=[a-z0-9])(?=[A-Z])|(?<=[A-Z])(?=[A-Z][a-z])", "_", name).upper()


def expand_use(text):
    """Flat `a::b::c` paths of one `use` tree (aliases dropped)."""
    text = re.sub(r"\s+", " ", text.strip())
    out = []

    def rec(prefix, t):
        t = t.strip()
        if not t:
            return
        b = t.find("{")
        if b < 0:
            t = re.sub(r"\s+as\s+\w+$", "", t)
            out.append(prefix + t)
            return
        head = t[:b]
        end = match_close(t, b)
        inner = t[b + 1:end - 1]
        depth, start = 0, 0
        for i, ch in enumerate(inner):
            if ch == "{":
                depth += 1
            elif ch == "}":
                depth -= 1
            elif ch == "," and depth == 0:
                rec(prefix + head, inner[start:i])
                start = i + 1
        rec(prefix + head, inner[start:])

    rec("", text)
    return [p.replace(" ", "") for p in out]


class Model:
    """Every .rs file of the scanned crates, with its BB2025 liveness class:

    step      a step file `make_step_for(id, Rules::Bb2025)` builds
    shared    compiled, outside bb2016/ and bb2020/ directories, not an undispatched step
    ref       a bb2016/ or bb2020/ file, or an undispatched step file, that a live file names
    edition   a bb2016/ or bb2020/ file nothing live names
    deadstep  a `step_*.rs` step file the BB2025 dispatch never builds
    test      compiled for tests only;  uncompiled  no `mod` declaration reaches it
    other     a crate outside the engine (server, parity, client, ...)
    """

    def __init__(self, with_other=False):
        self.files = {}
        self.notes = []
        for crate in LIVE_CRATES + (OTHER_CRATES if with_other else []):
            src = CRATES / crate / "src"
            if not src.is_dir():
                continue
            for p in sorted(src.rglob("*.rs")):
                rel = p.relative_to(src).as_posix()
                self.files[crate + "/" + rel] = SrcFile(crate, rel, p)
        self._classify()

    # ── module tree ──
    def _walk_modules(self, crate):
        compiled, test_only = set(), set()
        root = self.files.get(crate + "/lib.rs")
        if root is None:
            return compiled, test_only
        stack = [(root, False)]
        while stack:
            f, is_test = stack.pop()
            if f.key in compiled or f.key in test_only:
                continue
            (test_only if is_test else compiled).add(f.key)
            parts = f.rel.split("/")
            base = parts[:-1] if parts[-1] in ("lib.rs", "mod.rs", "main.rs") else parts[:-1] + [parts[-1][:-3]]
            names = [(m.group(1), is_test) for m in _MOD.finditer(f.code)] + [(n, True) for n in f.test_mods]
            for name, t in names:
                for cand in ("/".join(base + [name]) + ".rs", "/".join(base + [name, "mod.rs"])):
                    child = self.files.get(crate + "/" + cand)
                    if child is not None:
                        stack.append((child, t))
                        break
        return compiled, test_only

    # ── dispatch ──
    def _resolve_type(self, crate, segs, name, depth=0):
        """File of `crate::<segs>::<name>` following `pub use` re-exports."""
        if depth > 6:
            return None
        f = self.files.get(crate + "/" + "/".join(segs) + ".rs") or self.files.get(crate + "/" + "/".join(segs + ["mod.rs"]))
        if f is None:
            return None
        if re.search(r"\b(?:struct|enum)\s+" + re.escape(name) + r"\b", f.code):
            return f
        own = f.segs()
        for m in _USE.finditer(f.code):
            for p in expand_use(m.group(1)):
                ps = p.split("::")
                if ps[-1] != name and ps[-1] != "*":
                    continue
                tgt = ps[:-1]
                if tgt and tgt[0] == "crate":
                    tgt = tgt[1:]
                elif tgt and tgt[0] in ("self", "super"):
                    base = list(own)
                    while tgt and tgt[0] in ("self", "super"):
                        if tgt[0] == "super":
                            base = base[:-1]
                        tgt = tgt[1:]
                    tgt = base + tgt
                else:
                    tgt = own + tgt
                r = self._resolve_type(crate, tgt, name, depth + 1)
                if r is not None:
                    return r
        return None

    def _dispatch(self):
        """StepId -> (struct name, SrcFile) for `make_step` (BB2025 has no arm of its own in
        `make_step_for`, so it gets exactly this table)."""
        drv = self.files["ffb-engine/step/driver.rs"]
        m = re.search(r"\bpub fn make_step\s*\(", drv.code)
        b = drv.code.find("{", m.end())
        e = match_close(drv.code, b)
        body = drv.code[b:e]
        mm = re.search(r"\bmatch\s+id\s*\{", body)
        globs, names = [], {}
        for u in _USE.finditer(body[:mm.start()]):
            for p in expand_use(u.group(1)):
                ps = p.split("::")
                if ps[-1] == "*":
                    globs.append(ps[1:-1])
                else:
                    names[ps[-1]] = ps
        mb = mm.end() - 1
        arms_txt = body[mb + 1:match_close(body, mb) - 1]
        arm_re = re.compile(r"(?:^|\n)\s*(StepId::\w+|other)\s*=>")
        hits = list(arm_re.finditer(arms_txt))
        table, noop = {}, []
        for i, h in enumerate(hits):
            if h.group(1) == "other":
                continue
            sid = h.group(1).split("::")[1]
            txt = arms_txt[h.end():hits[i + 1].start() if i + 1 < len(hits) else len(arms_txt)]
            local = dict(names)
            for u in _USE.finditer(txt):
                for p in expand_use(u.group(1)):
                    local[p.split("::")[-1]] = p.split("::")
            bm = re.search(r"Box::new\(\s*((?:\w+::)*\w+)", txt)
            if not bm:
                self.notes.append(f"make_step arm {sid}: no Box::new")
                continue
            ps = bm.group(1).split("::")
            if ps[-1][0].islower():
                ps = ps[:-1]
            name = ps[-1]
            if name == "NoOpStep":
                noop.append(sid)
                continue
            cands = []
            if ps[0] == "crate":
                cands = [ps[1:]]
            elif ps[0] in local:
                cands = [local[ps[0]][1:] + ps[1:]]
            else:
                cands = [g + ps for g in globs]
            found = []
            for c in cands:
                r = self._resolve_type("ffb-engine", c[:-1], name)
                if r is not None and r not in found:
                    found.append(r)
            if len(found) != 1:
                self.notes.append(f"make_step arm {sid}: {len(found)} files for {bm.group(1)}")
                if not found:
                    continue
            table[sid] = (name, found[0])
        return table, noop

    def _tsv_bb2025(self):
        ids = {}
        for ln in (CRATES / "ffb-engine/src/step/java_step_dispatch.tsv").read_text(encoding="utf-8").splitlines():
            if ln.startswith("#") or not ln.strip():
                continue
            c = ln.split("\t")
            if len(c) >= 4 and c[2] == "bb2025":
                ids[c[0]] = c[1]
        return ids

    # ── classes ──
    def _classify(self):
        compiled, test_only = set(), set()
        for crate in LIVE_CRATES:
            c, t = self._walk_modules(crate)
            compiled |= c
            test_only |= t
        self.dispatch, self.noop_ids = self._dispatch()
        self.tsv = self._tsv_bb2025()
        # StepId -> Java name, from StepIdFactory::name_for; the TSV's second column is that name
        fac = self.files["ffb-engine/factory/step_id_factory.rs"]
        java_name = dict(re.findall(r"StepId::(\w+)\s*=>\s*\"(\w+)\"", fac.noc))
        tsv_names = set(self.tsv.values())
        self.live_steps = {}        # file key -> [StepId]
        self.excluded_dispatch = [] # (StepId, file) built by make_step but not a Java BB2025 step, in an edition dir
        self.kept_dispatch = []     # (StepId, file) not a Java BB2025 step, kept: file outside bb2016/ and bb2020/
        self.arm_without_tsv = []
        for sid, (_name, f) in sorted(self.dispatch.items()):
            in_tsv = java_name.get(sid) in tsv_names
            if not in_tsv:
                self.arm_without_tsv.append(sid)
            if in_tsv:
                self.live_steps.setdefault(f.key, []).append(sid)
            elif not f.in_edition_dir():
                self.live_steps.setdefault(f.key, []).append(sid)
                self.kept_dispatch.append((sid, f.key))
            else:
                self.excluded_dispatch.append((sid, f.key))
        disp_names = {java_name.get(s) for s in self.dispatch}
        self.tsv_without_arm = sorted(tsv_names - disp_names)
        self.pushed_excluded = {}   # StepId -> [files that name it], filled by _propagate
        for f in self.files.values():
            if f.crate not in LIVE_CRATES:
                f.cls = "other"
            elif f.key in test_only or "/tests/" in "/" + f.rel or f.rel.endswith("/tests.rs") or f.rel.startswith("java_defects/"):
                f.cls = "test"
            elif f.key not in compiled:
                f.cls = "uncompiled"
            elif f.key in self.live_steps:
                f.cls = "step"
            elif (f.crate == "ffb-engine" and f.rel.startswith("step/") and f.rel.split("/")[-1].startswith("step_")
                  and _STEP_IMPL.search(f.code) and f.rel.count("/") >= 2):
                f.cls = "deadstep"
            elif f.in_edition_dir():
                f.cls = "edition"
            else:
                f.cls = "shared"
        self._propagate()

    def _tokens(self, f):
        toks = set()
        for u in _USE.finditer(f.code):
            toks.update(expand_use(u.group(1)))
        toks.update(m.group(0) for m in _PATHTOK.finditer(f.code))
        own = [f.crate] + f.segs()
        out = set()
        for t in toks:
            ps = t.split("::")
            if ps[0] == "crate":
                out.add((True, tuple([f.crate] + ps[1:])))
            elif ps[0] in CRATE_IDENT:
                out.add((True, tuple([CRATE_IDENT[ps[0]]] + ps[1:])))
            elif ps[0] in ("self", "super"):
                base = list(own)
                while ps and ps[0] in ("self", "super"):
                    if ps[0] == "super":
                        base = base[:-1]
                    ps = ps[1:]
                out.add((True, tuple(base + ps)))
            else:
                out.add((False, tuple(ps)))
        return out

    def _propagate(self):
        targets = {}
        for f in self.files.values():
            if f.cls in ("edition", "deadstep"):
                full = [f.crate] + f.segs()
                targets.setdefault(full[-1], []).append((f, full))
        no_source = {"ffb-engine/step/driver.rs", "ffb-engine/factory/step_id_factory.rs",
                     "ffb-engine/step/framework.rs", "ffb-engine/step/step_id.rs",
                     "ffb-model/report/report_factory_table.rs", "ffb-model/report/report_factory.rs"}
        excluded = {sid: self.files[k] for sid, k in self.excluded_dispatch}
        queue = [f for f in self.files.values() if f.cls in ("step", "shared") and f.key not in no_source]
        while queue:
            src = queue.pop()
            if src.rel.endswith("mod.rs") and src.cls == "ref":
                continue
            for is_abs, ps in self._tokens(src):
                # a live file that names the StepId of an excluded arm (pushes it): the step is reachable
                if len(ps) >= 2 and ps[-2] == "StepId" and ps[-1] in excluded and src.cls != "ref":
                    tf = excluded[ps[-1]]
                    if tf.key != src.key:
                        self.pushed_excluded.setdefault(ps[-1], [])
                        if src.key not in self.pushed_excluded[ps[-1]]:
                            self.pushed_excluded[ps[-1]].append(src.key)
                        if src.key not in tf.ref_by:
                            tf.ref_by.append(src.key)
                        if tf.cls != "ref":
                            tf.cls = "ref"
                            queue.append(tf)
                for i, seg in enumerate(ps):
                    for tf, full in targets.get(seg, ()):
                        if tf.cls == "ref" and src.key in tf.ref_by:
                            continue
                        if is_abs:
                            ok = list(ps[:i + 1]) == full
                        else:
                            k, ok = 1, True
                            while i - k >= 0 and len(full) - 1 - k >= 0:
                                if ps[i - k] != full[-1 - k]:
                                    ok = False
                                    break
                                k += 1
                            matched = k - 1
                            if ok:
                                ed = [j for j, s in enumerate(reversed(full)) if s in EDITION_DIRS]
                                need = (ed[0] if ed else 1)
                                ok = matched >= max(need, 1)
                        if not ok:
                            continue
                        # a name re-exported by an edition mod.rs: follow it to the defining file
                        hit = tf
                        if tf.rel.endswith("mod.rs") and i + 1 < len(ps) and ps[i + 1][:1].isupper():
                            r = self._resolve_type(tf.crate, tf.segs(), ps[i + 1])
                            if r is not None and r.cls in ("edition", "deadstep", "ref"):
                                hit = r
                            else:
                                continue
                        elif tf.rel.endswith("mod.rs"):
                            continue
                        was = hit.cls
                        if was in ("edition", "deadstep", "ref"):
                            hit.cls = "ref"
                            if src.key not in hit.ref_by:
                                hit.ref_by.append(src.key)
                            if was != "ref":
                                queue.append(hit)

    # ── queries ──
    def live(self, classes=("step", "shared", "ref")):
        return [f for f in self.files.values() if f.cls in classes]

    def liveness_section(self):
        n = {}
        for f in self.files.values():
            n[f.cls] = n.get(f.cls, 0) + 1
        L = []
        L.append("## Liveness basis")
        L.append("")
        L.append("Computed by `scripts/fast_inv_prompts.py` (class `Model`) and used by every `fast_inv_*.py`.")
        L.append("")
        L.append(f"- `make_step` builds a concrete step for **{len(self.dispatch)}** `StepId`s "
                 f"(`make_step_for` adds no BB2025 arm); {len(self.noop_ids)} ids are explicit `NoOpStep`.")
        L.append(f"- `java_step_dispatch.tsv` lists **{len(self.tsv)}** BB2025 step ids; "
                 f"{len(self.tsv_without_arm)} of them have no concrete `make_step` arm"
                 + (": " + ", ".join(f"`{x}`" for x in self.tsv_without_arm) if self.tsv_without_arm else "") + ".")
        L.append(f"- {len(self.arm_without_tsv)} `make_step` arms are not in the TSV's BB2025 rows.")
        L.append(f"  - Kept live, file outside `bb2016/` and `bb2020/` ({len(self.kept_dispatch)}): "
                 + ", ".join(f"`{s}` ({k.split('/', 1)[1]})" for s, k in self.kept_dispatch) + ".")
        pushed = sorted(self.pushed_excluded)
        L.append(f"  - File under `bb2016/` or `bb2020/`, but live code names the `StepId` (class `ref`, {len(pushed)}): "
                 + (", ".join(f"`{s}` (named by {', '.join(short(k) for k in sorted(self.pushed_excluded[s])[:2])})" for s in pushed) or "none") + ".")
        dead = [(s, k) for s, k in self.excluded_dispatch if s not in self.pushed_excluded]
        L.append(f"  - File under `bb2016/` or `bb2020/` and no live code names the `StepId`: **not live** ({len(dead)}): "
                 + ", ".join(f"`{s}` ({k.split('/', 1)[1]})" for s, k in dead) + ".")
        L.append(f"- Live step files (class `step`): **{len(self.live_steps)}** for "
                 f"{sum(len(v) for v in self.live_steps.values())} step ids.")
        L.append("")
        L.append("| class | files | meaning |")
        L.append("|---|---|---|")
        meaning = {
            "step": "a step file the BB2025 dispatch builds",
            "shared": "compiled, outside `bb2016/` and `bb2020/`, not an undispatched step file",
            "ref": "a `bb2016/` / `bb2020/` file or undispatched step file that live code names (check per row)",
            "edition": "a `bb2016/` / `bb2020/` file no live code names",
            "deadstep": "a `step_*.rs` step file the BB2025 dispatch never builds and nothing live names",
            "test": "compiled for tests only",
            "uncompiled": "no `mod` declaration reaches it",
        }
        for c in ("step", "shared", "ref", "edition", "deadstep", "test", "uncompiled"):
            L.append(f"| {c} | {n.get(c, 0)} | {meaning[c]} |")
        L.append("")
        L.append("Inside every file, `#[cfg(test)]` items are ignored, and so is code that runs only for another "
                 "edition: match arms whose pattern is only `Rules::Bb2016` / `Rules::Bb2020` (alone or in a tuple "
                 "without `Bb2025`), `if .. == Rules::Bb2016|Bb2020 { }` blocks without `||`, the `else { }` of a plain "
                 "`if x == Rules::Bb2025`, the block of a plain `if x != Rules::Bb2025`, and `fn build_bb2016` / "
                 "`fn build_bb2020`. Everything else in a live file counts as live: the unit is the file, so an arm a "
                 "BB2025 game cannot reach (a kick-off result of another edition's table, a skill no BB2025 roster "
                 "has) is still listed.")
        L.append("")
        L.append("A `ref` file is named from live code through a module path that contains its `bb2016` / `bb2020` "
                 "directory (or, for a step, through its `StepId`); whether a BB2025 game reaches it is to be read at "
                 "the naming site. `step/driver.rs`, `factory/step_id_factory.rs`, `step/framework.rs` and the report "
                 "factory tables name every edition and are not counted as naming sites.")
        L.append("")
        L.append("### Files of class `ref`")
        L.append("")
        L.append("| file | named by |")
        L.append("|---|---|")
        for f in sorted(self.live(("ref",)), key=lambda f: f.key):
            by = sorted(f.ref_by)
            L.append(f"| {f.key} | {', '.join(by[:3])}{' (+%d)' % (len(by) - 3) if len(by) > 3 else ''} |")
        L.append("")
        if self.notes:
            L.append("Parser notes: " + "; ".join(self.notes))
            L.append("")
        return L


# ───────────────────────────── shared parsing helpers ─────────────────────────────


def split_top(s, sep=","):
    out, depth, start = [], 0, 0
    i = 0
    while i < len(s):
        ch = s[i]
        if ch in "([{<":
            depth += 1
        elif ch in ")]}":
            depth -= 1
        elif ch == ">" and (i == 0 or s[i - 1] != "-") and depth > 0:
            depth -= 1
        elif ch == sep and depth == 0:
            out.append(s[start:i])
            start = i + 1
        i += 1
    out.append(s[start:])
    return [x.strip() for x in out if x.strip()]


def strip_attrs(s):
    out, pos = [], 0
    while True:
        i = s.find("#[", pos)
        if i < 0:
            out.append(s[pos:])
            break
        out.append(s[pos:i])
        pos = match_close(s, i + 1)
    return "".join(out)


def parse_fields(body):
    """`a: T, b: U` -> [(a, T), (b, U)] (attributes and `pub` dropped)."""
    res = []
    for part in split_top(strip_attrs(body)):
        part = re.sub(r"^pub(?:\([^)]*\))?\s+", "", part.strip())
        if ":" not in part:
            continue
        name, ty = part.split(":", 1)
        res.append((name.strip(), re.sub(r"\s+", " ", ty.strip())))
    return res


def parse_enum(noc, name):
    """Variants of `enum name` in comment-free text: [(variant, kind, fields)], kind in
    unit / struct / tuple; tuple fields are named 0, 1, ..."""
    m = re.search(r"\benum\s+" + re.escape(name) + r"\s*\{", noc)
    if not m:
        return None
    b = m.end() - 1
    body = strip_attrs(noc[b + 1:match_close(noc, b) - 1])
    out = []
    for part in split_top(body):
        vm = re.match(r"(\w+)\s*(.*)$", part, re.S)
        if not vm:
            continue
        vname, rest = vm.group(1), vm.group(2).strip()
        if rest.startswith("{"):
            out.append((vname, "struct", parse_fields(rest[1:match_close(rest, 0) - 1])))
        elif rest.startswith("("):
            tys = split_top(rest[1:match_close(rest, 0) - 1])
            out.append((vname, "tuple", [(str(i), re.sub(r"\s+", " ", t)) for i, t in enumerate(tys)]))
        else:
            out.append((vname, "unit", []))
    return out


def aliases(f, enum_name):
    """Names by which `enum_name` is reachable in file f: itself plus `use .. as X` aliases."""
    al = {enum_name}
    for m in re.finditer(r"\b" + re.escape(enum_name) + r"\s+as\s+(\w+)", f.code):
        al.add(m.group(1))
    return al


def _skip_ws(code, j):
    n = len(code)
    while j < n and code[j].isspace():
        j += 1
    return j


def _in_matches(code, pos):
    """Is `pos` inside the argument list of a `matches!(` / `assert_matches!(` call?"""
    depth, k, lo = 0, pos - 1, max(0, pos - 600)
    while k >= lo:
        ch = code[k]
        if ch in ")]}":
            depth += 1
        elif ch in "([{":
            if depth == 0:
                if ch == "(" and code[max(0, k - 9):k].rstrip().endswith("matches!"):
                    return True
                if ch == "{":
                    return False
            else:
                depth -= 1
        k -= 1
    return False


def use_kind(code, start, end):
    """'pattern' when the enum variant at code[start:end] is matched against, else 'construct'."""
    k = start - 1
    # step back over a leading path (`crate::action::`) and reference marks
    while k >= 0 and (code[k].isalnum() or code[k] in "_:&"):
        k -= 1
    while k >= 0 and code[k].isspace():
        k -= 1
    prev2 = code[max(0, k - 1):k + 1]
    if prev2 == "=>":
        return "construct"
    if code[k:k + 1] == "=" and prev2 not in ("==", "!=", "<=", ">="):
        return "construct"
    if code[k:k + 1] == "|" and prev2 != "||":
        # `A | B` alternation (a closure `|x| Variant` is caught by the forward look below)
        kk = k - 1
        while kk >= 0 and code[kk].isspace():
            kk -= 1
        if kk >= 0 and (code[kk] in ")}" or code[kk].isalnum() or code[kk] == "_"):
            # closure parameter lists end in an identifier too: `|x| V`; look for the opening bar
            seg = code[max(0, kk - 80):kk + 1]
            if not re.search(r"\|\s*[\w\s,&:()]*$", seg) or re.search(r"\w\s*(\{[^{}]*\}|\([^()]*\))?\s*\|\s*$", code[max(0, k - 200):k + 1]) and "::" in code[max(0, kk - 40):kk + 1]:
                return "pattern"
    j = _skip_ws(code, end)
    if j < len(code) and code[j] in "{(":
        j = match_close(code, j)
    for _ in range(4):
        j = _skip_ws(code, j)
        nxt = code[j:j + 2]
        if nxt == "=>":
            return "pattern"
        if nxt[:1] == "|" and nxt != "||":
            return "pattern"
        if nxt[:1] == "=" and nxt != "==":
            return "pattern"
        if re.match(r"if\b", code[j:j + 3]):
            return "pattern"
        if nxt[:1] == ",":
            # element of a tuple / argument list: go to the closing bracket of the group
            depth, q = 0, j
            while q < len(code):
                ch = code[q]
                if ch in "([{":
                    depth += 1
                elif ch in ")]}":
                    if depth == 0:
                        break
                    depth -= 1
                elif ch == ";" and depth == 0:
                    return "construct"
                q += 1
            if q >= len(code) or code[q] != ")":
                return "pattern" if _in_matches(code, start) else "construct"
            if _in_matches(code, start):
                return "pattern"
            j = q + 1
            continue
        if nxt[:1] == ")":
            if _in_matches(code, start):
                return "pattern"
            j += 1
            continue
        break
    return "construct"


def enum_uses(f, enum_name, variants):
    """[(variant, kind, pos)] for every `Enum::Variant` in f.code."""
    out = []
    for al in aliases(f, enum_name):
        for m in re.finditer(r"(?<![A-Za-z0-9_])" + re.escape(al) + r"::([A-Z]\w*)", f.code):
            v = m.group(1)
            if v in variants:
                out.append((v, use_kind(f.code, m.start(), m.end()), m.start()))
    return out


def enclosing_fn(f, pos, cache={}):
    """Name of the innermost `fn` whose body holds `pos` (or '')."""
    spans = cache.get(f.key)
    if spans is None:
        spans = []
        for m in re.finditer(r"\bfn\s+(\w+)", f.code):
            b, s = f.code.find("{", m.end()), f.code.find(";", m.end())
            if b < 0 or (0 <= s < b):
                continue
            spans.append((b, match_close(f.code, b), m.group(1)))
        cache[f.key] = spans
    best = ""
    for b, e, name in spans:
        if b <= pos < e:
            best = name
    return best


def short(key):
    """`ffb-engine/step/bb2025/x.rs` -> `step/bb2025/x.rs`; other crates keep their name."""
    crate, rel = key.split("/", 1)
    return rel if crate == "ffb-engine" else key


def file_list(counts):
    """{file key: n} -> 'a.rs, b.rs (2)'."""
    return ", ".join(f"{short(k)}" + (f" ({n})" if n > 1 else "") for k, n in sorted(counts.items())) or "-"


def emit(path, lines, check):
    text = "\n".join(lines).rstrip("\n") + "\n"
    if check:
        old = path.read_text(encoding="utf-8") if path.exists() else ""
        if old == text:
            print(f"{path.relative_to(ROOT).as_posix()}: up to date")
            return 0
        a, b = old.splitlines(), text.splitlines()
        sa, sb = set(a), set(b)
        gone = [x for x in a if x not in sb]
        new = [x for x in b if x not in sa]
        print(f"{path.relative_to(ROOT).as_posix()}: DRIFT ({len(gone)} rows gone, {len(new)} rows new)")
        for x in gone[:40]:
            print("  - " + x[:220])
        for x in new[:40]:
            print("  + " + x[:220])
        if not gone and not new:
            print("  (same rows, different order or count)")
        return 1
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8", newline="\n")
    print(f"wrote {path.relative_to(ROOT).as_posix()} ({len(lines)} lines)")
    return 0


# ───────────────────────────── F2.9 tables ─────────────────────────────

PLAYER_NAME = re.compile(r"(^|_)(player|target|defender|receiver|attacker|thrower)_id$")
ARG_NOTE = {
    "Move": "route of the move (list of squares); §7.1 keeps it in the move context, the u32 carries the target square",
    "MoveWithBallAndChainRr": "route plus the ball-and-chain re-roll setting name (server bridge only)",
    "BlitzMove": "route of the blitz move (may be empty); as Move",
    "MultiBlock": "two BlockTargets: defender id, block kind, original player state each",
    "UseMultiBlockDiceReRoll": "indexes of the block dice to re-roll (a 3-bit mask fits the argument)",
    "ArgueTheCall": "player ids argued for (empty = decline); a slot bitmask of one team (16 bits) does not fit 9 bits",
    "BlockOrReRollChoiceForTarget": "per-target die index, Pro die, re-roll source name and any-dice indexes",
    "KeywordSelection": "Getting Even keyword names chosen for the player",
    "PositionSelection": "team id and Raise Dead roster position ids",
    "BuyInducements": "inducement purchases (id, count), star / mercenary / staff position ids, mercenary skills",
    "BuyCard": "card type name (BB2016 cards)",
    "PlayCard": "card id string",
    "UseInducement": "inducement type name, card id and target player ids",
    "ApothecaryChoice": "PlayerState bit mask (u32) and serious injury name",
    "UseReRollForTarget": "re-rolled action name and re-roll source name",
    "PlayerChoice": "chosen player id(s) and the PlayerChoiceMode name",
    "ReRollModifierChoice": "optional modifier skills chosen and the re-rolled action name",
    "UseNamedReRoll": "re-roll source name (Team Mascot, Pro TRR, ...): a small fixed table index fits the argument",
    "UseNamedProReRollForBlock": "re-roll source name (a Pro composition): a small fixed table index fits the argument",
    "UseSingleBlockDieReRoll": "re-roll source name (Woodland Fury, Unstoppable Momentum, ...): a small table index fits the argument",
    "PettyCash": "gold amount (i32)",
}


def enum_size(model, name, cache={}):
    if name in cache:
        return cache[name]
    n = None
    for f in sorted(model.files.values(), key=lambda f: f.key):
        if f.crate not in LIVE_CRATES or f.cls in ("test", "uncompiled"):
            continue
        if re.search(r"\benum\s+" + re.escape(name) + r"\s*\{", f.noc):
            vs = parse_enum(f.noc, name)
            if vs:
                n = len(vs)
                break
    cache[name] = n
    return n


def bits_for(n):
    return max(1, math.ceil(math.log2(n))) if n and n > 1 else 1


def encode(model, vname, fields):
    """Map a payload onto slot (6) / square (9) / argument (9). Returns (slot, square, arg, bits, nofit)."""
    slot, square, arg, bits, nofit = "-", "-", [], 0, []
    for name, ty in fields:
        opt = ty.startswith("Option<")
        inner = ty[7:-1] if opt else ty
        last = inner.split("::")[-1]
        if inner in ("PlayerId",) or (inner == "String" and PLAYER_NAME.search(name)):
            if slot == "-":
                slot = name + (" (63 = none)" if opt else "")
            else:
                arg.append(f"{name}: slot 6b" + (" +none" if opt else ""))
                bits += 6
        elif inner == "FieldCoordinate":
            if square == "-":
                square = name + (" (511 = none)" if opt else "")
            else:
                nofit.append(f"{name}: {ty} (second square)")
        elif inner == "bool":
            arg.append(f"{name}: 1b")
            bits += 1
        elif inner in ("usize", "i32") and name.endswith("index"):
            arg.append(f"{name}: 2b" + (" (3 = -1)" if inner == "i32" else ""))
            bits += 2
        elif inner.startswith("Vec<") or inner in ("String", "u32", "i32"):
            nofit.append(f"{name}: {ty}")
        else:
            n = enum_size(model, last)
            if n is None:
                nofit.append(f"{name}: {ty}")
            else:
                b = bits_for(n + (1 if opt else 0))
                arg.append(f"{name}: {last} {n} values, {b}b")
                bits += b
    return slot, square, arg, bits, nofit


def build(model):
    eng = model.files
    pf = eng["ffb-model/prompts/agent_prompt.rs"]
    af = eng["ffb-engine/action/mod.rs"]
    prompts = parse_enum(pf.noc, "AgentPrompt")
    actions = parse_enum(af.noc, "Action")
    pnames = {v for v, _, _ in prompts}
    anames = {v for v, _, _ in actions}

    raise_sites = {v: {"step": {}, "shared": {}, "ref": {}} for v in pnames}
    match_sites = {v: {"step": {}, "shared": {}, "ref": {}} for v in pnames}
    handle = {v: {"step": {}, "shared": {}, "ref": {}} for v in anames}
    in_hc = {v: set() for v in anames}
    built = {v: {} for v in anames}
    for f in model.live():
        if f.crate != "ffb-engine":
            continue
        agent = f.rel.startswith("agent/")
        for v, kind, pos in enum_uses(f, "AgentPrompt", pnames):
            tgt = raise_sites if kind == "construct" else match_sites
            if agent and kind == "construct":
                continue
            d = tgt[v][f.cls]
            d[f.key] = d.get(f.key, 0) + 1
        for v, kind, pos in enum_uses(f, "Action", anames):
            if kind == "pattern":
                if agent:
                    continue
                d = handle[v][f.cls]
                d[f.key] = d.get(f.key, 0) + 1
                if enclosing_fn(f, pos).startswith("handle_command"):
                    in_hc[v].add(f.key)
            else:
                built[v][f.key] = built[v].get(f.key, 0) + 1

    L = []
    L.append("# F2.9 Prompts and actions (BB2025 live paths)")
    L.append("")
    L.append("Generated by `scripts/fast_inv_prompts.py`; `--check` fails when the source no longer matches. Do not edit.")
    L.append("")
    L.append("Sources: `crates/ffb-model/src/prompts/agent_prompt.rs` (`enum AgentPrompt`), "
             "`crates/ffb-engine/src/action/mod.rs` (`enum Action`), every non-test construction or match of a "
             "variant in `crates/ffb-engine/src`. File paths are relative to `crates/ffb-engine/src`; `(n)` is the "
             "number of sites in the file.")
    L.append("")
    L.extend(model.liveness_section())

    live_p = [v for v, _, _ in prompts if raise_sites[v]["step"] or raise_sites[v]["shared"]]
    ref_p = [v for v, _, _ in prompts if v not in live_p and raise_sites[v]["ref"]]
    L.append("## (a) AgentPrompt variants")
    L.append("")
    L.append(f"{len(prompts)} variants; **{len(live_p)}** raised on a live BB2025 path (class `step` or `shared`), "
             f"{len(ref_p)} raised only in `ref` files, {len(prompts) - len(live_p) - len(ref_p)} with no live raiser.")
    L.append("")
    L.append("A raiser is any non-test site that *constructs* the variant (`with_prompt(AgentPrompt::X ..)`, a helper "
             "returning the prompt, a field assignment). Sites that only match the variant are not raisers.")
    L.append("")
    L.append("| # | variant | payload | raised in live step files | raised in shared files | raised in `ref` files | status |")
    L.append("|---|---|---|---|---|---|---|")
    for i, (v, kind, fields) in enumerate(prompts):
        pay = "; ".join(f"`{n}: {t}`" for n, t in fields) or "-"
        st = "live" if v in live_p else ("ref only" if v in ref_p else "**no live BB2025 raiser**")
        L.append(f"| {i} | {v} | {pay} | {file_list(raise_sites[v]['step'])} | {file_list(raise_sites[v]['shared'])} | "
                 f"{file_list(raise_sites[v]['ref'])} | {st} |")
    L.append("")

    live_a = [v for v, _, _ in actions if handle[v]["step"] or handle[v]["shared"]]
    ref_a = [v for v, _, _ in actions if v not in live_a and handle[v]["ref"]]
    L.append("## (b) Action variants")
    L.append("")
    L.append(f"{len(actions)} variants; **{len(live_a)}** matched on a live BB2025 path, {len(ref_a)} only in `ref` "
             f"files, {len(actions) - len(live_a) - len(ref_a)} never matched outside the agents.")
    L.append("")
    L.append("A handler is any non-test site that matches the variant (`match` arm, `if let`, `matches!`), in "
             "`handle_command` or in a function it calls; files where the match is not inside a `fn handle_command*` "
             "carry `*`. `agent/` is left out. The last column lists the non-agent files that build the variant "
             "(driver rewrites, replays of a command).")
    L.append("")
    L.append("| # | variant | payload | matched in live step files | matched in shared files | matched in `ref` files | built in (non-agent) | status |")
    L.append("|---|---|---|---|---|---|---|---|")

    def hl(v, cls):
        d = handle[v][cls]
        return ", ".join(short(k) + ("" if k in in_hc[v] else "*") + (f" ({n})" if n > 1 else "") for k, n in sorted(d.items())) or "-"

    for i, (v, kind, fields) in enumerate(actions):
        pay = "; ".join(f"`{n}: {t}`" for n, t in fields) or "-"
        st = "live" if v in live_a else ("ref only" if v in ref_a else "**no live BB2025 handler**")
        b = {k: n for k, n in built[v].items() if not k.split("/", 1)[1].startswith("agent/")}
        L.append(f"| {i} | {v} | {pay} | {hl(v, 'step')} | {hl(v, 'shared')} | {hl(v, 'ref')} | {file_list(b)} | {st} |")
    L.append("")

    L.append("## (c) Proposed compact encoding of the live Action subset")
    L.append("")
    L.append("One `u32` = kind (8 bits) | slot (6) | square (9) | argument (9), spec §7.1. Kind numbers follow the "
             "order of `enum Action` over the live subset of (b). Mapping rules applied by the script: the first "
             "player id goes to *slot* (a second one to the argument, 6 bits); the first `FieldCoordinate` to *square* "
             "(26 x 17 = 442 squares < 512); `bool`, die indexes and plain enums share the *argument*, sized from the "
             "enum's variant count. A field that is a list, a free string or a wide integer does **not fit** and is "
             "listed with what it carries.")
    L.append("")
    L.append("| kind | variant | slot (6b) | square (9b) | argument (9b) | arg bits | does not fit | what the unfitting payload carries |")
    L.append("|---|---|---|---|---|---|---|---|")
    nofit_n, over_n = 0, 0
    for kind_no, v in enumerate(live_a):
        fields = next(fl for vn, _, fl in actions if vn == v)
        slot, square, arg, bits, nofit = encode(model, v, fields)
        flag = ""
        if bits > 9:
            flag = f" **> 9**"
            over_n += 1
        if nofit:
            nofit_n += 1
        note = ARG_NOTE.get(v, "(no note)") if nofit else "-"
        L.append(f"| {kind_no} | {v} | {slot} | {square} | {'; '.join(arg) or '-'} | {bits}{flag} | "
                 f"{'; '.join('`' + x + '`' for x in nofit) or '-'} | {note} |")
    L.append("")
    L.append(f"{len(live_a)} live kinds; {nofit_n} carry a payload that does not fit the three fields; "
             f"{over_n} need more than 9 argument bits.")
    L.append("")
    pac = parse_enum(af.noc, "PlayerActionChoice")
    L.append(f"`PlayerActionChoice` has {len(pac)} values ({bits_for(len(pac))} bits); `SkillId` has "
             f"{enum_size(model, 'SkillId')} values ({bits_for(enum_size(model, 'SkillId') or 2)} bits).")
    L.append("")
    return L, {"prompts": len(prompts), "live_prompts": len(live_p), "actions": len(actions), "live_actions": len(live_a),
               "nofit": nofit_n}


def main():
    check = "--check" in sys.argv[1:]
    model = Model()
    lines, stats = build(model)
    rc = emit(ROOT / "docs/fast/prompts.md", lines, check)
    print(stats)
    return rc


if __name__ == "__main__":
    sys.exit(main())
