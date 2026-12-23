#!/usr/bin/env python3
"""Fast-core inventory F2.1: StepParameter flow (docs/fast/params.md).

    python -I scripts/fast_inv_params.py           regenerate docs/fast/params.md
    python -I scripts/fast_inv_params.py --check   compare with the checked-in table, exit 1 on drift

This file also holds the source model shared by fast_inv_flow.py and fast_inv_step_fields.py
(sanitiser, fn / impl / struct finder, the BB2025 StepId -> struct map read from driver.rs).
Everything is regex + bracket matching over the Rust text; no cargo, no rustc.
"""
import os
import re
import sys
import difflib
from bisect import bisect_right

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SRC = os.path.join(ROOT, 'crates', 'ffb-engine', 'src')
DOCS = os.path.join(ROOT, 'docs', 'fast')
DRIVER = 'step/driver.rs'
FRAMEWORK = 'step/framework.rs'
DISPATCH_TSV = os.path.join(SRC, 'step', 'java_step_dispatch.tsv')


# ── text model ───────────────────────────────────────────────────────────────

TOKEN_RE = re.compile(
    r'''//[^\n]*|/\*.*?\*/|b?r(#*)".*?"\1|b?"(?:\\.|[^"\\])*"|'(?:\\.[^'\n]*|[^'\\\n])\'''', re.S)
NOT_NL = re.compile(r'[^\n]')


def _blank_token(m):
    tok = m.group()
    if tok[0] == '/':
        return NOT_NL.sub(' ', tok)
    q = "'" if tok[0] == "'" else '"'
    if len(tok) < 2:
        return tok
    return q + NOT_NL.sub(' ', tok[1:-1]) + q


def sanitize(text):
    """Same length as `text`; comments and the contents of string / char literals are spaces
    (a string keeps one quote at each end). Nested block comments are not handled."""
    return TOKEN_RE.sub(_blank_token, text)


OPEN = '([{'
CLOSE = ')]}'
BRACKET_RE = re.compile(r'[()\[\]{}]')


def bracket_pairs(san):
    close_of, parent_of, openers, stack = {}, {}, [], []
    for m in BRACKET_RE.finditer(san):
        k = m.start()
        if m.group() in OPEN:
            parent_of[k] = stack[-1] if stack else None
            openers.append(k)
            stack.append(k)
        elif stack:
            close_of[stack.pop()] = k
    for k in stack:
        close_of[k] = len(san) - 1
    return close_of, parent_of, openers


ITEM_STOP = re.compile(r'[;{(\[]')


def item_end(san, pos, close_of):
    """End (exclusive) of the item starting at `pos`: through `;` or the matching `}`."""
    k = pos
    while True:
        m = ITEM_STOP.search(san, k)
        if not m:
            return len(san)
        if m.group() == ';':
            return m.end()
        if m.group() == '{':
            return close_of.get(m.start(), len(san) - 1) + 1
        k = close_of.get(m.start(), len(san) - 1) + 1


TEST_ATTR = re.compile(r'#\[\s*(?:cfg\(\s*test\s*\)|test)\s*\]')
ATTR = re.compile(r'\s*#\[[^\]]*\]')


def strip_tests(san):
    """Blank every item under #[cfg(test)] / #[test]."""
    if not TEST_ATTR.search(san):
        return san
    close_of = bracket_pairs(san)[0]
    parts = []
    pos = 0
    while True:
        m = TEST_ATTR.search(san, pos)
        if not m:
            parts.append(san[pos:])
            return ''.join(parts)
        k = m.end()
        while True:
            a = ATTR.match(san, k)
            if not a:
                break
            k = a.end()
        end = item_end(san, k, close_of)
        parts.append(san[pos:m.start()])
        parts.append(NOT_NL.sub(' ', san[m.start():end]))
        pos = end


class Fn:
    __slots__ = ('name', 'start', 'open', 'close', 'impl', 'sig')

    def __init__(self, name, start, open_, close, sig):
        self.name, self.start, self.open, self.close, self.sig = name, start, open_, close, sig
        self.impl = None


class Impl:
    __slots__ = ('start', 'open', 'close', 'trait', 'type')


class Struct:
    __slots__ = ('name', 'start', 'kind', 'fields')


FN_RE = re.compile(r'\bfn\s+(\w+)')
IMPL_RE = re.compile(r'^[ \t]*(?:unsafe\s+)?impl\b', re.M)
STRUCT_RE = re.compile(r'^[ \t]*(?:pub(?:\([^)]*\))?\s+)?struct\s+(\w+)', re.M)


def last_segment(type_text):
    t = re.sub(r'<.*', '', type_text.strip(), flags=re.S).strip()
    return t.split('::')[-1].strip()


def split_top(text, sep=','):
    parts = []
    depth = 0
    cur = []
    i = 0
    while i < len(text):
        ch = text[i]
        if ch == '-' and text[i:i + 2] == '->':
            cur.append('->')
            i += 2
            continue
        if ch in '([{<':
            depth += 1
        elif ch in ')]}>':
            depth -= 1
        if ch == sep and depth == 0:
            parts.append(''.join(cur))
            cur = []
        else:
            cur.append(ch)
        i += 1
    if ''.join(cur).strip():
        parts.append(''.join(cur))
    return parts


def squash(text):
    return re.sub(r'\s+', ' ', text).strip()


class Source:
    def __init__(self, path):
        self.path = path
        self.rel = os.path.relpath(path, SRC).replace('\\', '/')
        with open(path, encoding='utf-8', newline='') as fh:
            self.raw = fh.read().replace('\r\n', '\n')
        self.san = strip_tests(sanitize(self.raw))
        self._line_starts = [0] + [m.end() for m in re.finditer('\n', self.raw)]
        self._parse_brackets()
        self._parse_items()

    def line(self, off):
        return bisect_right(self._line_starts, off)

    def _parse_brackets(self):
        self.close_of, self.parent_of, self.openers = bracket_pairs(self.san)

    def enclosing(self, off):
        """Openers enclosing `off`, innermost first."""
        i = bisect_right(self.openers, off) - 1
        cur = self.openers[i] if i >= 0 else None
        while cur is not None and self.close_of.get(cur, -1) < off:
            cur = self.parent_of[cur]
        chain = []
        while cur is not None:
            chain.append(cur)
            cur = self.parent_of[cur]
        return chain

    def callee(self, opener):
        """The path / method / macro name written just before an opening bracket."""
        m = re.search(r'([A-Za-z_][\w:.!]*)\s*$', self.san[max(0, opener - 120):opener])
        return m.group(1) if m else ''

    def _parse_items(self):
        san = self.san
        self.impls = []
        for m in IMPL_RE.finditer(san):
            k = m.end()
            depth = 0
            while k < len(san):
                ch = san[k]
                if ch in '([':
                    depth += 1
                elif ch in ')]':
                    depth -= 1
                elif ch == '{' and depth == 0:
                    break
                elif ch == ';' and depth == 0:
                    k = -1
                    break
                k += 1
            if k < 0 or k >= len(san):
                continue
            header = san[m.end():k]
            header = re.sub(r'^\s*<[^>]*(?:<[^>]*>[^>]*)*>', '', header)
            header = re.split(r'\bwhere\b', header)[0]
            im = Impl()
            im.start, im.open, im.close = m.start(), k, self.close_of.get(k, len(san))
            if re.search(r'\bfor\b', header):
                trait, typ = re.split(r'\bfor\b', header, maxsplit=1)
                im.trait, im.type = last_segment(trait), last_segment(typ)
            else:
                im.trait, im.type = None, last_segment(header)
            self.impls.append(im)
        self.fns = []
        for m in FN_RE.finditer(san):
            k = m.end()
            depth = 0
            open_ = None
            while k < len(san):
                ch = san[k]
                if ch in '([':
                    depth += 1
                elif ch in ')]':
                    depth -= 1
                elif ch == '{' and depth == 0:
                    open_ = k
                    break
                elif ch == ';' and depth == 0:
                    break
                k += 1
            if open_ is None:
                continue
            f = Fn(m.group(1), m.start(), open_, self.close_of.get(open_, len(san)), squash(san[m.start():open_]))
            for im in self.impls:
                if im.open < f.start < im.close and (f.impl is None or im.open > f.impl.open):
                    f.impl = im
            self.fns.append(f)
        self.structs = {}
        for m in STRUCT_RE.finditer(san):
            st = Struct()
            st.name, st.start = m.group(1), m.start()
            k = m.end()
            g = re.match(r'\s*<[^>{;(]*>', san[k:])
            if g:
                k += g.end()
            w = re.match(r'\s*', san[k:])
            k += w.end()
            ch = san[k] if k < len(san) else ';'
            st.fields = []
            if ch == '{':
                st.kind = 'named'
                body = san[k + 1:self.close_of[k]]
                body = re.sub(r'#\[[^\]]*\]', ' ', body)
                for part in split_top(body):
                    fm = re.match(r'\s*(?:pub(?:\([^)]*\))?\s+)?(\w+)\s*:\s*(.+)$', part, re.S)
                    if fm:
                        st.fields.append((fm.group(1), squash(fm.group(2))))
            elif ch == '(':
                st.kind = 'tuple'
                body = san[k + 1:self.close_of[k]]
                for idx, part in enumerate(split_top(body)):
                    t = re.sub(r'^\s*(?:pub(?:\([^)]*\))?\s+)?', '', part)
                    st.fields.append((str(idx), squash(t)))
            else:
                st.kind = 'unit'
            self.structs.setdefault(st.name, st)

    def fn_at(self, off):
        best = None
        for f in self.fns:
            if f.open <= off <= f.close and (best is None or f.open > best.open):
                best = f
        return best

    def fns_of(self, type_name, fn_name, trait=False):
        """fns named `fn_name` in an impl block of `type_name` (trait=True: `impl Step for`)."""
        res = []
        for f in self.fns:
            if f.name != fn_name or f.impl is None or f.impl.type != type_name:
                continue
            if trait and f.impl.trait != 'Step':
                continue
            res.append(f)
        return res

    def step_types(self):
        return sorted({im.type for im in self.impls if im.trait == 'Step'})


class Tree:
    """All .rs files under crates/ffb-engine/src."""

    def __init__(self):
        self.files = {}
        for dirpath, dirnames, filenames in os.walk(SRC):
            dirnames.sort()
            for fn in sorted(filenames):
                if fn.endswith('.rs'):
                    s = Source(os.path.join(dirpath, fn))
                    self.files[s.rel] = s

    def module_file(self, segs):
        """`['step','bb2025','block','step_x']` -> rel path of the module file, or None."""
        base = '/'.join(segs)
        for cand in (base + '.rs', base + '/mod.rs'):
            if cand in self.files:
                return cand
        return None

    def find_struct_under(self, dir_segs, name, need_step=True):
        """Files under a module directory that define `struct name` (and `impl Step for name`)."""
        base = '/'.join(dir_segs)
        def ok(s):
            return name in s.structs and (not need_step or name in s.step_types())
        direct = [r for r, s in self.files.items()
                  if os.path.dirname(r) == base and ok(s)]
        if direct:
            return sorted(direct)
        return sorted(r for r, s in self.files.items() if r.startswith(base + '/') and ok(s))


# ── BB2025 StepId -> struct map (driver.rs make_step_for / make_step) ───────────

def camel_to_screaming(name):
    return re.sub(r'(?<=[a-z0-9])(?=[A-Z])', '_', name).upper()


class LiveStep:
    __slots__ = ('step_id', 'struct', 'file', 'candidates', 'expr', 'java', 'via')

    def label(self):
        return self.struct


ARM_RE = re.compile(r'StepId::(\w+)\s*=>')


def parse_arms(src, open_, close):
    """`StepId::X => ...` arms inside [open_, close) -> {X: arm text}."""
    san = src.san
    marks = [(m.start(), m.group(1), m.end()) for m in ARM_RE.finditer(san, open_, close)]
    fall = re.compile(r'\b(?:other|_)\s*=>').search(san, marks[-1][2] if marks else open_, close)
    arms = {}
    for i, (start, sid, end) in enumerate(marks):
        stop = marks[i + 1][0] if i + 1 < len(marks) else (fall.start() if fall else close)
        arms[sid] = san[end:stop]
    return arms


BOX_RE = re.compile(r'Box::new\(\s*([A-Za-z_][\w:]*?)\s*(?:::(?:new|default)\s*\(|\(|\))')


def resolve_step_path(tree, path, uses, globs):
    """A constructor path as written in make_step -> (struct, [candidate files])."""
    segs = path.split('::')
    name = segs[-1]
    mods = segs[:-1]
    if name in uses and not mods:
        mods = uses[name][:-1]
    if mods and mods[0] == 'crate':
        bases = [mods[1:]]
    elif mods:
        bases = [g + mods for g in globs]
    else:
        bases = list(globs)
    found = []
    for base in bases:
        f = tree.module_file(base)
        if f and name in tree.files[f].structs and name in tree.files[f].step_types():
            found.append(f)
            continue
        if f and f.endswith('/mod.rs'):
            found.extend(tree.find_struct_under(base, name))
    return name, sorted(set(found))


def java_dispatch():
    """Java step name (column 2) -> Java class, for the bb2025 rows of java_step_dispatch.tsv."""
    table = {}
    with open(DISPATCH_TSV, encoding='utf-8') as fh:
        for line in fh:
            if line.startswith('#') or not line.strip():
                continue
            cols = line.rstrip('\r\n').split('\t')
            if len(cols) >= 4 and cols[2] == 'bb2025':
                table[cols[1]] = cols[3]
    return table


def step_id_java_names(tree):
    """StepId variant -> Java name, from `StepIdFactory::name_for` (`StepId::X => "x"`)."""
    src = tree.files['factory/step_id_factory.rs']
    names = {}
    for m in re.finditer(r'StepId::(\w+)\s*=>\s*"', src.san):
        end = src.raw.find('"', m.end())
        names.setdefault(m.group(1), src.raw[m.end():end])
    return names


def live_steps(tree):
    """[LiveStep] for every StepId `make_step_for(id, Rules::Bb2025)` builds a concrete struct for,
    plus the list of StepIds that fall to NoOpStep and the problems found."""
    drv = tree.files[DRIVER]
    san = drv.san
    problems = []
    by_name = {}
    for f in drv.fns:
        if f.impl is None and f.name in ('make_step', 'make_step_for'):
            by_name[f.name] = f
    ms, msf = by_name['make_step'], by_name['make_step_for']
    # function-level `use` lines of make_step
    uses, globs = {}, []
    match_pos = re.compile(r'\bmatch\s+id\s*\{').search(san, ms.open, ms.close)
    for m in re.finditer(r'\buse\s+([\w:]+?)(::\*)?\s*;', san[ms.open:match_pos.start()]):
        segs = m.group(1).split('::')
        if m.group(2):
            globs.append(segs[1:] if segs[0] == 'crate' else segs)
        else:
            uses[segs[-1]] = segs
    arms = parse_arms(drv, match_pos.end(), ms.close)
    # edition blocks of make_step_for: only a `Rules::Bb2025` block overrides make_step
    overrides = {}
    for m in re.finditer(r'\bif\s+rules\s*==\s*Rules::(\w+)\s*\{', san[msf.open:msf.close]):
        block_open = msf.open + m.end() - 1
        if m.group(1) == 'Bb2025':
            overrides.update(parse_arms(drv, block_open, drv.close_of[block_open]))
    for m in re.finditer(r'Rules::Bb2025\b', san[msf.open:msf.close]):
        ctx = san[msf.open + max(0, m.start() - 40):msf.open + m.end() + 4]
        if not re.search(r'if\s+rules\s*==\s*Rules::Bb2025\s*\{', ctx):
            problems.append('make_step_for mentions Rules::Bb2025 outside an `if rules ==` block: ' + squash(ctx))
    java = java_dispatch()
    java_name = step_id_java_names(tree)
    steps, noop = [], []
    for sid in sorted(set(arms) | set(overrides)):
        text = overrides.get(sid, arms.get(sid))
        local_uses = dict(uses)
        for m in re.finditer(r'\buse\s+([\w:]+)\s*;', text):
            segs = m.group(1).split('::')
            local_uses[segs[-1]] = segs
        b = BOX_RE.search(text)
        if not b:
            problems.append(f'StepId::{sid}: no Box::new(..) found in its arm')
            continue
        path = b.group(1)
        if path.split('::')[-1] == 'NoOpStep':
            noop.append(sid)
            continue
        ls = LiveStep()
        ls.step_id, ls.expr = sid, path
        ls.via = 'make_step_for[Bb2025]' if sid in overrides else 'make_step'
        ls.struct, ls.candidates = resolve_step_path(tree, path, local_uses, globs)
        ls.file = ls.candidates[0] if len(ls.candidates) == 1 else None
        if not ls.candidates:
            problems.append(f'StepId::{sid}: struct {path} not found')
        elif len(ls.candidates) > 1:
            problems.append(f'StepId::{sid}: {path} is ambiguous: ' + ', '.join(ls.candidates))
        if sid not in java_name:
            problems.append(f'StepId::{sid}: no Java name in factory/step_id_factory.rs name_for')
        ls.java = java.get(java_name.get(sid))
        steps.append(ls)
    known = {java_name.get(s.step_id) for s in steps}
    for jname in sorted(set(java) - known):
        problems.append(f'java_step_dispatch.tsv bb2025 row `{jname}` has no concrete arm in make_step')
    return steps, noop, problems


IF_COND = re.compile(r'\bif\s+([^{};]*)$')
OTHER = r'(?:\w+::)*Rules::(?:Bb2016|Bb2020)'
COND_OTHER = re.compile(
    r'(?:matches!\s*\(\s*[\w.()]+\s*,\s*' + OTHER + r'(?:\s*\|\s*' + OTHER + r')*\s*\)'
    r'|[\w.()]+\s*==\s*' + OTHER + r'|' + OTHER + r'\s*==\s*[\w.()]+)')


MATCH_HEAD = re.compile(r'\bmatch\b[^{};]*$')
RULES_PAT = re.compile(r'\s*(?:(?:\w+::)*Rules::\w+\s*\|\s*)*(?:\w+::)*Rules::\w+\s*')
# A BB2025 game has `rules == Rules::Bb2025`; `Rules::Common` is no game's edition.
NOT_BB2025 = ('Bb2016', 'Bb2020', 'Common')


def _arm_pattern(src, match_open, pos):
    """The pattern text of the match arm of `match .. {` at `match_open` that holds `pos`."""
    san = src.san
    k = match_open + 1
    last_arrow = None
    last_sep = match_open
    while k < pos:
        ch = san[k]
        if ch in OPEN:
            c = src.close_of.get(k, pos)
            if c >= pos:
                break
            if ch == '{' and last_arrow is not None and not san[last_arrow + 2:k].strip():
                last_sep, last_arrow = c, None
            k = c + 1
            continue
        if ch == '=' and san[k + 1] == '>':
            last_arrow = k
            k += 2
            continue
        if ch == ',':
            last_sep, last_arrow = k, None
        k += 1
    if last_arrow is None:
        return None
    return san[last_sep + 1:last_arrow]


def other_edition_only(src, off):
    """True when the code at `off` runs only for BB2016 / BB2020: it sits in a fn named after
    one of them, in a match arm whose whole pattern is `Rules::Bb2016 | Rules::Bb2020`, or in
    the block of `if <x> == Rules::Bb2020 [&& ..] {` / `if matches!(<x>, Rules::Bb2020) {`.
    Anything less plain (else branches, `!=`, guards) is not recognised and counts as BB2025."""
    fn = src.fn_at(off)
    if fn is not None and re.search(r'bb20(?:16|20)', fn.name) and 'bb2025' not in fn.name:
        return True
    san = src.san
    inner = off
    for opener in src.enclosing(off):
        pos, inner = inner, opener
        if san[opener] != '{':
            continue
        before = san[max(0, opener - 300):opener]
        if MATCH_HEAD.search(before):
            pat = _arm_pattern(src, opener, pos)
            if pat is not None and RULES_PAT.fullmatch(pat):
                rules = re.findall(r'Rules::(\w+)', pat)
                if all(r in NOT_BB2025 for r in rules):
                    return True
            continue
        m = IF_COND.search(before)
        if m and '||' not in m.group(1):
            if any(COND_OTHER.fullmatch(part.strip()) for part in m.group(1).split('&&')):
                return True
    return False


class Model:
    """The tree, the live map, and the file classes used by all three inventories."""

    def __init__(self):
        self.tree = Tree()
        self.steps, self.noop, self.problems = live_steps(self.tree)
        self.by_file = {}
        for s in self.steps:
            for f in ([s.file] if s.file else s.candidates):
                self.by_file.setdefault(f, []).append(s)
        self.live_structs = {(f, s.struct) for f, ss in self.by_file.items() for s in ss}
        self._classify()

    def _classify(self):
        """file -> 'live' | 'gen' | 'helper' | 'edition'.

        'edition' = a file that is not live and either sits under a `bb2016` / `bb2020` directory
        or holds a Step struct that BB2025 does not build. Such a file is in scope only when a
        file in scope names its module path (fixpoint), outside driver.rs and mod.rs; a
        generator naming a `generator/bb2016|bb2020` generator does not count (that is the
        hand-over to the other edition's sequence)."""
        self.kind = {}
        for rel, src in self.tree.files.items():
            segs = rel.split('/')[:-1]
            if rel in self.by_file:
                k = 'live'
            elif rel != DRIVER and ('bb2016' in segs or 'bb2020' in segs or src.step_types()):
                k = 'edition'
            elif rel.startswith('step/generator/'):
                k = 'gen'
            else:
                k = 'helper'
            self.kind[rel] = k
        self.twin_refs = {}
        path_re = re.compile(r'(?:\w+::)+\w+')
        group_re = re.compile(r'((?:\w+::)+)\{([^{}]*)\}')
        by_stem = {}
        for r in sorted(self.tree.files):
            if r == DRIVER or r.endswith('/mod.rs'):
                continue
            san = self.tree.files[r].san
            paths = {}
            for pm in path_re.finditer(san):
                paths.setdefault(pm.group(), []).append(pm.start())
            for g in group_re.finditer(san):
                for item in g.group(2).split(','):
                    item = item.strip()
                    if re.fullmatch(r'[\w:]+', item or '-'):
                        paths.setdefault(g.group(1) + item, []).append(g.start())
            here = r[:-3].split('/')[:-1]
            for p, offs in paths.items():
                segs = p.split('::')
                if segs[0] == 'super':
                    base = list(here)
                    while len(segs) > 1 and segs[1] == 'super':
                        segs = segs[1:]
                        base = base[:-1]
                    segs = ['crate'] + base + segs[1:]
                for seg in segs:
                    by_stem.setdefault(seg, []).append((r, '::'.join(segs), offs))
        all_refs = {}
        for rel in sorted(r for r, k in self.kind.items() if k == 'edition'):
            segs = rel[:-3].split('/')
            if segs[-1] == 'mod':
                continue
            tail = '::'.join(segs[1:]) if segs[0] == 'step' else '::'.join(segs)
            pat = re.compile(r'(?<![\w])' + re.escape(tail) + r'(?![\w])')
            is_gen = rel.startswith('step/generator/')
            refs = set()
            for r, p, offs in by_stem.get(segs[-1], ()):
                if r == rel or r in refs or not pat.search(p):
                    continue
                if is_gen and r.startswith('step/generator/'):
                    continue
                if any(not other_edition_only(self.tree.files[r], off) for off in offs):
                    refs.add(r)
            all_refs[rel] = refs
        scope = {r for r, k in self.kind.items() if k != 'edition'}
        grew = True
        while grew:
            grew = False
            for rel, refs in all_refs.items():
                if rel not in scope and refs & scope:
                    scope.add(rel)
                    grew = True
        for rel, refs in all_refs.items():
            if rel in scope:
                self.twin_refs[rel] = sorted(refs & scope)

    def in_scope(self, rel):
        return self.kind[rel] != 'edition' or rel in self.twin_refs

    def owner(self, rel, fn):
        """Display name of the code owner of an occurrence: the live struct, or the file."""
        steps = self.by_file.get(rel)
        if steps:
            if fn is not None and fn.impl is not None:
                for s in steps:
                    if s.struct == fn.impl.type:
                        return s.struct
            names = sorted({s.struct for s in steps})
            if len(names) == 1:
                return names[0]
            return '/'.join(names)
        return None

    def short(self, rel):
        return rel[len('step/'):] if rel.startswith('step/') else '~/' + rel

    def step_label(self, s):
        """`StepX` — unique among live steps, else with its directory."""
        same = [o for o in self.steps if o.struct == s.struct and o.file != s.file]
        mark = '' if s.java else '†'
        if same and s.file:
            return f'{s.struct}{mark}({os.path.dirname(self.short(s.file))})'
        return s.struct + mark

    def label_for(self, rel, struct):
        for s in self.by_file.get(rel, []):
            if s.struct == struct:
                return self.step_label(s)
        return f'{struct}({self.short(rel)})'

    def resolve_type(self, rel, type_text):
        """A field type written in `rel` -> (file, struct) of the Step struct it names, or None."""
        t = re.sub(r'^(?:Box|Option)\s*<(.*)>$', r'\1', type_text.strip())
        t = re.sub(r'<.*', '', t).strip()
        segs = [x for x in t.split('::') if x]
        if not segs:
            return None
        src = self.tree.files[rel]
        name = segs[-1]
        if len(segs) == 1:
            if name in src.structs and name in src.step_types():
                return rel, name
            m = re.search(r'\buse\s+([\w:]+?)(?:\s+as\s+' + re.escape(name) + r')?\s*;', src.san)
            for m in re.finditer(r'\buse\s+([\w:]+)(?:\s+as\s+(\w+))?\s*;', src.san):
                alias = m.group(2) or m.group(1).split('::')[-1]
                if alias == name:
                    segs = m.group(1).split('::')
                    name = segs[-1]
                    break
            else:
                return None
        mods = segs[:-1]
        if mods and mods[0] == 'crate':
            mods = mods[1:]
        elif mods and mods[0] == 'super':
            base = rel[:-3].split('/')[:-1]
            if rel.endswith('/mod.rs'):
                base = base[:-1]
            while mods and mods[0] == 'super':
                mods = mods[1:]
                if mods and mods[0] == 'super':
                    base = base[:-1]
            mods = base + mods
        f = self.tree.module_file(mods)
        if f and name in self.tree.files[f].structs:
            return f, name
        if f and f.endswith('/mod.rs'):
            c = self.tree.find_struct_under(mods, name)
            if len(c) == 1:
                return c[0], name
        return None


# ── same-file call closure ───────────────────────────────────────────────────

CALL_RE = re.compile(r'\b(\w+)\s*\(')


def closure(src, roots, type_name=None):
    """fns of `src` reachable from `roots` by name through calls written in the same file.
    Methods are followed when they sit in an impl of `type_name` or outside any impl."""
    by_name = {}
    for f in src.fns:
        if f.impl is None or type_name is None or f.impl.type == type_name:
            by_name.setdefault(f.name, []).append(f)
    seen, todo = [], list(roots)
    ids = set()
    while todo:
        f = todo.pop()
        if id(f) in ids:
            continue
        ids.add(id(f))
        seen.append(f)
        body = src.san[f.open:f.close]
        for m in CALL_RE.finditer(body):
            for g in by_name.get(m.group(1), ()):
                if id(g) not in ids and g.name not in ('new', 'default'):
                    todo.append(g)
    return seen


def in_any(fns, off):
    return any(f.open <= off <= f.close for f in fns)


# ── skill-behaviour hooks ────────────────────────────────────────────────────

HOOK_CALL_RE = re.compile(r'\b(execute_step_hooks\w*|handle_skill_command\w*)\s*\(')


def hook_files(model):
    """StepId -> sorted files in scope under skill_behaviour/ whose `applies_to` names the id."""
    res = {}
    for rel in sorted(model.tree.files):
        if not rel.startswith('skill_behaviour/') or not model.in_scope(rel):
            continue
        src = model.tree.files[rel]
        for f in src.fns:
            if f.name != 'applies_to':
                continue
            for m in re.finditer(r'\bStepId::(\w+)', src.san[f.open:f.close]):
                res.setdefault(m.group(1), set()).add(rel)
    return {k: sorted(v) for k, v in res.items()}


# ── writes to `self.<field>` ─────────────────────────────────────────────────

MUTATORS = (r'push\w*|insert\w*|extend\w*|clear\w*|retain\w*|take|remove\w*|pop\w*|append|truncate|'
            r'sort\w*|dedup\w*|drain|get_or_insert\w*|replace|entry|as_mut|as_deref_mut|iter_mut|get_mut|'
            r'values_mut|last_mut|first_mut|swap|reverse|resize|set\w*|init_json\w*|reset\w*|add\w*|'
            r'update\w*|mark\w*|apply\w*|record\w*|increment\w*|decrement\w*|next|toggle\w*')
WRITE_RE = re.compile(
    r'(?P<mut>&mut\s+)?\bself\.(?P<field>\w+)(?P<tail>(?:\.\w+|\[[^\]]*\])*?)'
    r'(?:\s*(?P<assign>(?:[-+*/|&^%]|<<|>>)?=)(?!=)|\.(?P<call>' + MUTATORS + r')\s*\(|(?=[^\w.\[]|$))')


def field_writes(src, start, end):
    """[(field, how, offset)] for writes to `self.<field>` in san[start:end]: how is `=` (assigned,
    also through a sub-field or an index), `&mut` (borrowed mutably) or `.name()` (a method from
    the mutator-name list: a guess, there is no type information)."""
    out = []
    for m in WRITE_RE.finditer(src.san, start, end):
        if m.group('assign'):
            if src.san[m.end():m.end() + 1] == '>':
                continue
            out.append((m.group('field'), '=', m.start()))
        elif m.group('call'):
            out.append((m.group('field'), '.' + m.group('call') + '()', m.start()))
        elif m.group('mut'):
            out.append((m.group('field'), '&mut', m.start()))
    return out


def field_param_map(model, rel, struct):
    """field -> sorted variants whose `set_parameter` / `init_parameter` arm writes the field."""
    src = model.tree.files[rel]
    san = src.san
    roots = []
    for n in ('set_parameter', 'init_parameter'):
        roots += src.fns_of(struct, n, trait=True)
    res = {}
    for f in closure(src, roots, struct):
        occs = list(OCC_RE.finditer(san, f.open, f.close))
        for i, m in enumerate(occs):
            arrow = re.compile(r'=>|=(?!=)').search(san, m.end(), f.close)
            if not arrow:
                continue
            stop = f.close
            for nxt in occs[i + 1:]:
                if nxt.start() > arrow.end():
                    stop = nxt.start()
                    break
            for field, how, _ in field_writes(src, arrow.end(), stop):
                res.setdefault(field, set()).add(m.group(1))
    return {k: sorted(v) for k, v in res.items()}


# ── output helpers ───────────────────────────────────────────────────────────

def emit(path, text, check, label):
    """Write `text` to `path`, or with check=True compare and report the changed rows."""
    text = text.rstrip('\n') + '\n'
    if not check:
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, 'w', encoding='utf-8', newline='\n') as fh:
            fh.write(text)
        print(f'wrote {os.path.relpath(path, ROOT)} ({label})')
        return 0
    try:
        with open(path, encoding='utf-8', newline='') as fh:
            old = fh.read().replace('\r\n', '\n')
    except FileNotFoundError:
        print(f'{os.path.relpath(path, ROOT)}: missing; run without --check')
        return 1
    if old == text:
        print(f'{os.path.relpath(path, ROOT)}: up to date ({label})')
        return 0
    print(f'{os.path.relpath(path, ROOT)}: DRIFT, the source no longer matches the checked-in table')
    section = ''
    shown = 0
    old_lines, new_lines = old.split('\n'), text.split('\n')
    sm = difflib.SequenceMatcher(None, old_lines, new_lines, autojunk=False)
    for tag, i1, i2, j1, j2 in sm.get_opcodes():
        if tag == 'equal':
            continue
        for k in range(i1 - 1, -1, -1):
            if old_lines[k].startswith('#'):
                section = old_lines[k]
                break
        print(f'  in {section or "(top)"}:')
        for ln in old_lines[i1:i2]:
            print('  - ' + ln[:300])
        for ln in new_lines[j1:j2]:
            print('  + ' + ln[:300])
        shown += 1
    print(f'  {shown} changed block(s)')
    return 1


def md_escape(text):
    return text.replace('|', '\\|')


def live_map_table(model):
    lines = ['| StepId | struct | file (under `crates/ffb-engine/src/`) | built by | Java class (dispatch tsv, bb2025) |',
             '|---|---|---|---|---|']
    for s in model.steps:
        f = s.file or ('AMBIGUOUS: ' + ', '.join(s.candidates) if s.candidates else 'NOT FOUND')
        lines.append(f'| {s.step_id} | {s.struct} | `{f}` | {s.via} | {s.java or "— (no bb2025 row)"} |')
    return lines


# ── F2.1 parameter flow ───────────────────────────────────────────────────────

OCC_RE = re.compile(r'\bStepParameter::([A-Z]\w*)')
INIT_CALLEES = {'add', 'add_labelled', 'with_params', 'labelled', 'insert_hooks'}
ACCEPT_FNS = ('set_parameter', 'init_parameter', 'set_parameter_in_game')


def enum_variants(tree):
    src = tree.files[FRAMEWORK]
    m = re.search(r'\benum\s+StepParameter\s*\{', src.san)
    open_ = m.end() - 1
    body = src.san[open_ + 1:src.close_of[open_]]
    body = re.sub(r'#\[[^\]]*\]', ' ', body)
    out = []
    for part in split_top(body):
        vm = re.match(r'\s*(\w+)\s*(?:\((.*)\))?\s*$', part, re.S)
        if vm:
            out.append((vm.group(1), squash(vm.group(2) or '')))
    return out


def short_type(t):
    t = re.sub(r'\b(?:[a-z_][a-z0-9_]*::)+', '', t)
    return t


class Occ:
    __slots__ = ('variant', 'rel', 'off', 'line', 'fn', 'cat', 'detail')


def classify_occurrences(model):
    """Every non-test `StepParameter::X` in the tree -> Occ with a category:
    pattern | publish | init | discriminant | construct (a value built some other way)."""
    occs = []
    for rel in sorted(model.tree.files):
        src = model.tree.files[rel]
        san = src.san
        for m in OCC_RE.finditer(san):
            o = Occ()
            o.variant, o.rel, o.off = m.group(1), rel, m.start()
            o.line = src.line(o.off)
            o.fn = src.fn_at(o.off)
            e = m.end()
            if e < len(san) and san[e] == '(':
                e = src.close_of[e] + 1
            rest = san[e:e + 400]
            chain = src.enclosing(o.off)
            if o.fn is not None:
                chain = [c for c in chain if c >= o.fn.open]
            callees = [(c, san[c], src.callee(c)) for c in chain]
            o.cat, o.detail = classify_one(src, o, rest, callees)
            occs.append(o)
    return occs


def classify_one(src, o, rest, callees):
    san = src.san
    if re.match(r'[\s)\]]*(?:=>|\|(?!\|)|=(?![=>])|if\b[^;{}]*=>)', rest):
        return 'pattern', ''
    for pos, ch, name in callees:
        last = name.split('::')[-1].split('.')[-1]
        if last == 'matches!':
            return 'pattern', ''
        if last in ('Some', 'Ok', '') and ch == '(':
            continue
        break
    for pos, ch, name in callees:
        last = name.split('::')[-1].split('.')[-1]
        if last == 'discriminant':
            return 'discriminant', ''
        if ch == '(' and last in INIT_CALLEES:
            args = san[pos + 1:src.close_of[pos]]
            if last == 'insert_hooks':
                hm = re.search(r'HookPoint::(\w+)', args)
                return 'init', f'hooks({hm.group(1) if hm else "?"})'
            sm = re.match(r'\s*StepId::(\w+)', args)
            if sm:
                return 'init', sm.group(1)
            if 'SequenceStep' in name or last in ('add', 'add_labelled'):
                first = squash(split_top(args)[0]) if args.strip() else '?'
                if re.fullmatch(r'[\w.*&]+', first) and (last != 'add' or name.count('.') >= 1) and 'report' not in name:
                    return 'init', f'({first})'
        if ch == '{' and name.split('::')[-1] == 'SequenceStep':
            args = san[pos + 1:src.close_of[pos]]
            sm = re.search(r'step_id\s*:\s*StepId::(\w+)', args)
            return 'init', sm.group(1) if sm else '(step_id)'
        if ch == '(' and last in ('publish', 'then_publish', 'Publish'):
            return 'publish', last
        if ch == '(' and last == 'push':
            recv = name[:-len('.push')] if name.endswith('.push') else name
            if recv.endswith('published'):
                return 'publish', 'published.push'
            return var_use(src, o, recv.split('.')[-1], 'push')
        if ch == '[' and last == 'vec!':
            before = san[max(0, pos - 160):pos]
            if re.search(r'\bpublished\s*:\s*vec!$', before):
                return 'publish', 'published: vec!'
            lm = re.search(r'\blet\s+(?:mut\s+)?(\w+)\s*(?::[^=;]+)?=\s*vec!$', before)
            if lm:
                return var_use(src, o, lm.group(1), 'vec')
            am = re.search(r'(?<![\w.])(\w+)\s*=\s*vec!$', before)
            if am:
                return var_use(src, o, am.group(1), 'vec')
    return 'construct', ''


def var_use(src, o, var, how):
    """A value collected in local `var`: an init site when the fn hands `var` to a step entry."""
    if o.fn is None or not re.fullmatch(r'\w+', var):
        return 'construct', f'{how} {var}'
    body = src.san[o.fn.open:o.fn.close]
    v = re.escape(var)
    targets = set()
    for m in re.finditer(r'StepId::(\w+)\s*,\s*(?:[^,()]+,\s*)?&?(?:mut\s+)?' + v + r'\b(?:\.clone\(\))?\s*[,)]', body):
        targets.add(m.group(1))
    for m in re.finditer(r'step_id\s*:\s*StepId::(\w+)[^{}]*?params\s*:\s*' + v + r'\b', body):
        targets.add(m.group(1))
    if targets:
        return 'init', '/'.join(sorted(targets))
    if re.search(r'insert_hooks\s*\([^;]*\b' + v + r'\b', body):
        hm = re.search(r'insert_hooks\s*\([^;]*?HookPoint::(\w+)', body)
        return 'init', f'hooks({hm.group(1) if hm else "?"})'
    return 'construct', f'{how} {var}'


class StepParams:
    """What one Step struct does with parameters (set / init / consume), delegation followed."""

    def __init__(self):
        self.set = {}          # variant -> tags
        self.init_only = set()
        self.consume = {}
        self.notes = []


def step_param_info(model, rel, struct, depth=0, memo=None):
    memo = memo if memo is not None else {}
    key = (rel, struct)
    if key in memo:
        return memo[key]
    info = StepParams()
    memo[key] = info
    src = model.tree.files[rel]
    san = src.san

    def variants_in(fns):
        found = {}
        for f in fns:
            for m in OCC_RE.finditer(san, f.open, f.close):
                found.setdefault(m.group(1), f.name)
        return found

    def delegates(fns, method):
        res = []
        for f in fns:
            body = san[f.open:f.close]
            for m in re.finditer(r'self\.(\w+)\.(' + method + r')\s*\(', body):
                res.append(m.group(1))
        return res

    def follow(field, what):
        st = src.structs.get(struct)
        ftype = dict(st.fields).get(field) if st else None
        target = model.resolve_type(rel, ftype) if ftype else None
        if not target or depth > 3:
            info.notes.append(f'{what} delegates to field `{field}`: `{ftype}` (not resolved)')
            return None
        return step_param_info(model, target[0], target[1], depth + 1, memo), target

    roots_set = src.fns_of(struct, 'set_parameter', trait=True)
    roots_game = src.fns_of(struct, 'set_parameter_in_game', trait=True)
    roots_init = src.fns_of(struct, 'init_parameter', trait=True)
    roots_cons = src.fns_of(struct, 'consumes_parameter', trait=True)
    set_fns = closure(src, roots_set, struct)
    for v in variants_in(set_fns):
        info.set.setdefault(v, set())
    for v in variants_in(closure(src, roots_game, struct)):
        info.set.setdefault(v, set()).add('game')
    for field in delegates(set_fns, 'set_parameter'):
        r = follow(field, 'set_parameter')
        if r:
            sub, target = r
            for v in sub.set:
                info.set.setdefault(v, set()).add('via ' + target[1])
            info.notes.append(f'set_parameter delegates to `{field}`: {target[1]} in `{target[0]}`')
    if roots_set and not info.set:
        body = squash(san[roots_set[0].open + 1:roots_set[0].close])
        if body not in ('false', 'let _ = param; false', 'let _ = _param; false'):
            info.notes.append('set_parameter names no variant: `' + body[:160] + '`')
    if roots_init:
        init_fns = closure(src, roots_init, struct)
        init_vars = variants_in(init_fns)
        calls_set = any(re.search(r'\bset_parameter\s*\(', san[f.open:f.close]) for f in roots_init)
        for field in delegates(init_fns, 'init_parameter'):
            r = follow(field, 'init_parameter')
            if r:
                sub, target = r
                for v in list(sub.set) + list(sub.init_only):
                    init_vars.setdefault(v, 'via ' + target[1])
                calls_set = True
        for v in init_vars:
            if v not in info.set:
                info.init_only.add(v)
        if not calls_set:
            for v in info.set:
                if v not in init_vars:
                    info.set[v].add('publish-only')
            info.notes.append('init_parameter is overridden and does not fall back to set_parameter')
    cons_fns = closure(src, roots_cons, struct)
    for v in variants_in(cons_fns):
        info.consume.setdefault(v, set())
    for f in roots_cons:
        body = squash(san[f.open + 1:f.close])
        cond = re.sub(r'matches!\s*\((?:[^()]|\([^()]*\))*\)', 'M', body)
        if not OCC_RE.search(body):
            if not re.fullmatch(r'(false|true)', body) and not re.search(r'self\.\w+\.consumes_parameter', body):
                info.notes.append('consumes_parameter is dynamic: `' + body[:200] + '`')
                info.consume.setdefault('*dynamic*', set())
        elif cond.strip() != 'M' and not re.fullmatch(r'match \w+ \{.*\}', cond):
            info.notes.append('consumes_parameter is conditional: `' + body[:240] + '`')
            for v in info.consume:
                info.consume[v].add('cond')
    for field in delegates(cons_fns, 'consumes_parameter'):
        r = follow(field, 'consumes_parameter')
        if r:
            sub, target = r
            for v, tags in sub.consume.items():
                info.consume.setdefault(v, set()).update(tags | {'via ' + target[1]})
            info.notes.append(f'consumes_parameter delegates to `{field}`: {target[1]} in `{target[0]}`')
    return info


def fmt_tags(name, tags):
    tags = sorted(tags)
    return name + ('[' + ', '.join(tags) + ']' if tags else '')


def build_params(model):
    tree = model.tree
    variants = enum_variants(tree)
    names = [v for v, _ in variants]
    occs = classify_occurrences(model)
    memo = {}
    infos = {}
    for s in model.steps:
        if s.file:
            infos[s.step_id] = step_param_info(model, s.file, s.struct, 0, memo)

    # fns that hold accept/consume patterns of a live step, per file (to tell them from other readers)
    accept_fn_ids = set()
    for s in model.steps:
        if not s.file:
            continue
        src = tree.files[s.file]
        roots = []
        for n in ACCEPT_FNS + ('consumes_parameter',):
            roots += src.fns_of(s.struct, n, trait=True)
        for f in closure(src, roots, s.struct):
            accept_fn_ids.add(id(f))

    pubs = {n: {} for n in names}        # variant -> {owner label: count}
    helper_pubs = {n: {} for n in names}
    inits = {n: {} for n in names}       # variant -> {(file, target): count}
    readers = {n: {} for n in names}
    discr = {n: {} for n in names}
    unknown = []
    gated = []
    skipped_twin = {n: 0 for n in names}
    stats = {'pattern': 0, 'publish': 0, 'init': 0, 'discriminant': 0, 'construct': 0}
    construct_rows = []
    for o in occs:
        if o.variant not in pubs:
            unknown.append(o)
            continue
        kind = model.kind[o.rel]
        fn_name = o.fn.name if o.fn else '(top level)'
        in_step_trait_accept = o.fn is not None and (
            id(o.fn) in accept_fn_ids
            or (o.fn.impl is not None and o.fn.name in ACCEPT_FNS + ('consumes_parameter',)))
        if not model.in_scope(o.rel):
            if o.cat in ('publish', 'construct') and not in_step_trait_accept:
                skipped_twin[o.variant] += 1
            continue
        if o.rel == FRAMEWORK:
            continue
        if not in_step_trait_accept and other_edition_only(tree.files[o.rel], o.off):
            gated.append(o)
            continue
        stats[o.cat] += 1
        owner = model.owner(o.rel, o.fn)
        if owner:
            for s in model.by_file[o.rel]:
                if s.struct == owner:
                    owner = model.step_label(s)
        if o.cat == 'pattern' or in_step_trait_accept:
            if not in_step_trait_accept:
                who = (owner or '`' + model.short(o.rel) + '`') + '::' + fn_name
                readers[o.variant][who] = readers[o.variant].get(who, 0) + 1
            continue
        if o.cat == 'discriminant':
            who = (owner or '`' + model.short(o.rel) + '`') + '::' + fn_name
            discr[o.variant][who] = discr[o.variant].get(who, 0) + 1
            continue
        if o.cat == 'init' or (o.rel.startswith('step/generator/') and o.cat == 'construct'):
            target = o.detail if o.cat == 'init' else '?'
            where = owner or '`' + model.short(o.rel) + '`'
            key = (where, target)
            inits[o.variant][key] = inits[o.variant].get(key, 0) + 1
            continue
        if o.cat == 'construct':
            construct_rows.append(o)
        tag = '' if o.cat == 'publish' else '*'
        if owner:
            pubs[o.variant][owner + tag] = pubs[o.variant].get(owner + tag, 0) + 1
        else:
            who = '`' + model.short(o.rel) + '`::' + fn_name + tag
            helper_pubs[o.variant][who] = helper_pubs[o.variant].get(who, 0) + 1

    acceptors = {n: [] for n in names}
    init_acceptors = {n: [] for n in names}
    consumers = {n: [] for n in names}
    dynamic_consumers = []
    for s in model.steps:
        info = infos.get(s.step_id)
        if not info:
            continue
        lab = model.step_label(s)
        for v, tags in info.set.items():
            if v in acceptors:
                acceptors[v].append(fmt_tags(lab, tags))
        for v in info.init_only:
            if v in init_acceptors:
                init_acceptors[v].append(lab + '[init-only]')
        for v, tags in info.consume.items():
            if v == '*dynamic*':
                dynamic_consumers.append(lab)
            elif v in consumers:
                consumers[v].append(fmt_tags(lab, tags))

    def cell(d):
        if not d:
            return '—'
        return '<br>'.join(k + (f' ×{c}' if c > 1 else '') for k, c in sorted(d.items()))

    L = []
    L.append('# F2.1 Parameter flow (BB2025 live steps)')
    L.append('')
    L.append('Generated by `scripts/fast_inv_params.py` from `crates/ffb-engine/src`. Do not edit; '
             'run `python -I scripts/fast_inv_params.py --check` to test for drift.')
    L.append('')
    L.append('## How to read it, and the parsing limits')
    L.append('')
    L.append('- **Delivery order** (`driver.rs` `apply_effects`, `DriverStepStack::publish`): an outcome first '
             'clears / cleans the stack, then pushes `pushes`, then delivers each published parameter to the '
             'publishing step itself (`set_parameter`, `set_parameter_in_game`, `consumes_parameter`) and then '
             'down the stack from the top, stopping after the first step whose `consumes_parameter` is true '
             '(that step still receives it). So a publish reaches the steps of sequences pushed by the same '
             'outcome, and every sequence below until a consumer. `ordered` effects (`then_push` / '
             '`then_publish`) run after that, in order. Init parameters go through `init_parameter` when the '
             'sequence is pushed (default: `set_parameter`).')
    L.append('- **Scope.** A step is live when `make_step_for(id, Rules::Bb2025)` builds a struct for it; that '
             'function has no `Rules::Bb2025` block, so the map is the `make_step` match (the script reads a '
             '`Rules::Bb2025` block first if one appears). Steps with no bb2025 row in '
             '`java_step_dispatch.tsv` are built by `make_step` all the same and are kept, marked `†` '
             '(Java never dispatches them for BB2025, or the tsv predates the step). Occurrences are read '
             'from live step files, from generators and from files that hold no step (helpers: '
             '`drop_player_context.rs`, `util_server_injury.rs`, skill behaviours, deferred commands, ...). '
             'A file under a `bb2016` / `bb2020` directory, or a step file whose struct BB2025 does not '
             'build, is read only when a file in scope names its module path (listed under "Other-edition '
             'files in scope"; the reference may sit on a `Rules::Bb2020` branch, so those rows can be '
             'dead for BB2025). Test code (`#[cfg(test)]`, `#[test]`) is dropped.')
    L.append('- **Publishers** are every place a `StepParameter::X` value is built that is not a pattern, an '
             'init site or a `discriminant(..)` key. A plain name means the value sits inside '
             '`.publish(..)`, `.then_publish(..)`, `OrderedEffect::Publish(..)` or `published.push(..)`. A '
             'trailing `*` means it is built some other way (returned in a `Vec<StepParameter>`, pushed to a '
             'local, stored in a field) and is assumed to be published; these are listed with line numbers '
             'under "Values built outside a publish call". Helper publishers are attributed to the helper '
             'file and fn; which step calls the helper is not resolved.')
    L.append('- **Init sites** are values inside `seq.add(StepId::Y, ..)`, `add_labelled`, '
             '`SequenceStep::with_params / labelled / { .. }`, `insert_hooks`, or collected in a local `Vec` '
             'that the same fn passes to one of those (`let mut p = vec![..]; p.push(..); seq.add(StepId::Y, '
             'p)`). Shown as `where → target StepId`. `(name)` is a step id held in a variable; `?` is a '
             'generator value whose target the script could not find.')
    L.append('- **Acceptors / consumers** are the variants named inside `set_parameter` / `init_parameter` / '
             '`set_parameter_in_game` / `consumes_parameter` of the live struct, and inside same-file fns those '
             'call (by name). `self.<field>.set_parameter(..)` delegation is followed to the field\'s step '
             'type (`[via T]`). Tags: `[game]` named in `set_parameter_in_game`; `[init-only]` accepted by '
             '`init_parameter` but not by `set_parameter`; `[publish-only]` `init_parameter` is overridden and '
             'does not take it; `[cond]` the consume has a condition beside the variant match. Whether an arm '
             'returns `true` or ignores the value is not read.')
    L.append('- **Other readers**: pattern matches on the variant outside those fns (a step inspecting a '
             'helper\'s result, the driver, `legal_actions`).')
    L.append('- **Limits.** Regex and bracket matching, no type information. A variant reached through a '
             'variable of type `StepParameter` (moved, cloned, passed to a fn) is seen only where it is '
             'written. A pattern is recognised by what follows the variant (`=>`, `|`, `=`, a guard) or an '
             'enclosing `matches!`; anything else counts as a built value. Same-file call closure is by fn '
             'name, without overload or receiver resolution. Macros are not expanded. '
             '`StepConsumeParameter`-style dynamic consumers are listed in their own section, from the '
             '`discriminant(&StepParameter::X(..))` keys.')
    L.append('')
    L.append('## Live step map')
    L.append('')
    n_tsv = sum(1 for s in model.steps if s.java)
    L.append(f'{len(model.steps)} StepIds build a concrete struct for BB2025; {n_tsv} of them have a bb2025 row in '
             f'`java_step_dispatch.tsv` ({len(java_dispatch())} rows). StepIds that fall to `NoOpStep`: '
             + (', '.join(model.noop) if model.noop else 'none named') + ' and every id without an arm.')
    L.append('')
    L += live_map_table(model)
    L.append('')
    if model.problems:
        L.append('### Map problems')
        L.append('')
        L += ['- ' + p for p in model.problems]
        L.append('')
    L.append('## Other-edition files in scope')
    L.append('')
    L.append('Files of another edition that a file in scope refers to by module path; what they publish is '
             'listed under "publishers: helpers".')
    L.append('')
    L.append('| file | referred to from |')
    L.append('|---|---|')
    for rel in sorted(model.twin_refs):
        L.append(f'| `{model.short(rel)}` | ' + ', '.join('`' + model.short(r) + '`' for r in model.twin_refs[rel]) + ' |')
    L.append('')
    L.append('## Parameters')
    L.append('')
    L.append(f'{len(variants)} variants. Paths under `step/` are written without the prefix; `~/` is '
             '`crates/ffb-engine/src/`.')
    L.append('')
    L.append('| variant | payload | publishers: live steps | publishers: helpers | init sites (where → step) | '
             'acceptors | consumers | other readers |')
    L.append('|---|---|---|---|---|---|---|---|')
    for name, payload in variants:
        init_cell = '—'
        if inits[name]:
            init_cell = '<br>'.join(f'{w} → {t}' + (f' ×{c}' if c > 1 else '')
                                    for (w, t), c in sorted(inits[name].items()))
        acc = sorted(acceptors[name]) + sorted(init_acceptors[name])
        cons = sorted(consumers[name])
        rd = dict(readers[name])
        L.append('| ' + ' | '.join([
            name, '`' + md_escape(short_type(payload)) + '`' if payload else '—',
            cell(pubs[name]), cell(helper_pubs[name]), init_cell,
            '<br>'.join(acc) if acc else '—', '<br>'.join(cons) if cons else '—', cell(rd)]) + ' |')
    L.append('')

    has_pub = lambda n: bool(pubs[n] or helper_pubs[n])
    has_acc = lambda n: bool(acceptors[n] or init_acceptors[n])
    L.append('## Published but accepted by no live step')
    L.append('')
    rows = [n for n in names if has_pub(n) and not acceptors[n]]
    L.append('| variant | publishers | init-only acceptors | dynamic keys |')
    L.append('|---|---|---|---|')
    for n in rows:
        L.append(f'| {n} | {cell({**pubs[n], **helper_pubs[n]})} | '
                 + ('<br>'.join(sorted(init_acceptors[n])) or '—') + f' | {cell(discr[n])} |')
    if not rows:
        L.append('| — | | | |')
    L.append('')
    L.append('## Accepted but never published and never an init parameter')
    L.append('')
    rows = [n for n in names if has_acc(n) and not has_pub(n) and not inits[n]]
    L.append('| variant | acceptors |')
    L.append('|---|---|')
    for n in rows:
        L.append(f'| {n} | ' + '<br>'.join(sorted(acceptors[n]) + sorted(init_acceptors[n])) + ' |')
    if not rows:
        L.append('| — | |')
    L.append('')
    L.append('## Accepted from init sites only (never published)')
    L.append('')
    rows = [n for n in names if has_acc(n) and not has_pub(n) and inits[n]]
    L.append(', '.join(rows) if rows else '—')
    L.append('')
    L.append('## Never published, never an init parameter, never accepted')
    L.append('')
    rows = [n for n in names if not has_acc(n) and not has_pub(n) and not inits[n]]
    L.append(', '.join(rows) if rows else '—')
    L.append('')
    L.append('## Dynamic consumers')
    L.append('')
    L.append('Steps whose `consumes_parameter` names no variant (it tests a stored key list): '
             + (', '.join(sorted(dynamic_consumers)) or '—') + '. The key lists are built with '
             '`std::mem::discriminant(&StepParameter::X(..))`:')
    L.append('')
    L.append('| where | variants |')
    L.append('|---|---|')
    by_where = {}
    for n in names:
        for who in discr[n]:
            by_where.setdefault(who, []).append(n)
    for who in sorted(by_where):
        L.append(f'| {who} | ' + ', '.join(by_where[who]) + ' |')
    L.append('')
    L.append('## Acceptor notes per live step')
    L.append('')
    any_note = False
    for s in model.steps:
        info = infos.get(s.step_id)
        if info and info.notes:
            any_note = True
            for note in sorted(set(info.notes)):
                L.append(f'- {model.step_label(s)}: ' + md_escape(note))
    if not any_note:
        L.append('—')
    L.append('')
    L.append('## Values built outside a publish call')
    L.append('')
    L.append('The `*` publishers: check each when a typed context replaces the parameter.')
    L.append('')
    L.append('| variant | file | line | fn | how |')
    L.append('|---|---|---|---|---|')
    for o in sorted(construct_rows, key=lambda o: (o.variant, o.rel, o.line)):
        if o.rel.startswith('step/generator/'):
            continue
        L.append(f'| {o.variant} | `{model.short(o.rel)}` | {o.line} | {o.fn.name if o.fn else "—"} | '
                 f'{o.detail or "expression"} |')
    L.append('')
    L.append('## Left out: under a BB2016 / BB2020-only branch')
    L.append('')
    L.append('Occurrences in files in scope that sit in a fn named after bb2016 / bb2020, in a match arm '
             'whose whole pattern is `Rules::Bb2016` / `Rules::Bb2020` / `Rules::Common`, or in the block of '
             '`if <x> == Rules::Bb2020 [&& ..] {` / `if matches!(<x>, Rules::Bb2020) {`. They are in none of '
             'the tables above. `else` branches, `!=` tests and guarded arms are not recognised: code there '
             'counts as BB2025.')
    L.append('')
    L.append('| variant | file | line | fn | kind |')
    L.append('|---|---|---|---|---|')
    for o in sorted(gated, key=lambda o: (o.variant, o.rel, o.line)):
        L.append(f'| {o.variant} | `{model.short(o.rel)}` | {o.line} | {o.fn.name if o.fn else "—"} | {o.cat} |')
    if not gated:
        L.append('| — | | | | |')
    L.append('')
    if unknown:
        L.append('## Names that are not variants')
        L.append('')
        for o in unknown:
            L.append(f'- `StepParameter::{o.variant}` at `{o.rel}`:{o.line}')
        L.append('')
    L.append('## Counts')
    L.append('')
    n_rows = len(variants)
    L.append(f'- variants: {n_rows}; live steps: {len(model.steps)}; with a bb2025 dispatch row: {n_tsv}')
    L.append(f'- occurrences read in scope: ' + ', '.join(f'{k} {v}' for k, v in sorted(stats.items())))
    L.append(f'- variants with a publisher: {sum(1 for n in names if has_pub(n))}; with an init site: '
             f'{sum(1 for n in names if inits[n])}; with an acceptor: {sum(1 for n in names if has_acc(n))}; '
             f'with a consumer: {sum(1 for n in names if consumers[n])}')
    out_of_scope = sum(skipped_twin.values())
    L.append(f'- built values left out because their file is a step of another edition that nothing in scope '
             f'refers to: {out_of_scope}')
    return '\n'.join(L), {'variants': n_rows, 'steps': len(model.steps)}


def main(argv):
    check = '--check' in argv
    model = Model()
    text, info = build_params(model)
    return emit(os.path.join(DOCS, 'params.md'), text, check,
                f'{info["variants"]} variants, {info["steps"]} live steps')


if __name__ == '__main__':
    sys.exit(main(sys.argv[1:]))
