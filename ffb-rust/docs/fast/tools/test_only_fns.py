"""The pub functions of crates/ffb-fast/src that no production code calls (tests only).

Production code: every crates/*/src/**/*.rs file (binaries included) with comments, string and
char literals and #[cfg(test)] items removed. crates/*/tests/ is test code.

Functions are named by module: `steps::pushback::chains` for a free function,
`players::Raise::with_temp` for a method (the impl's type, without generics; pub fns of trait
impls are not listed). A use counts when:

- free function `m::f` (module path ending in `m`):
  - the word `f` on another line of its own file;
  - `m::f` in another file (any path that ends in the module's last segment);
  - in another file whose `use` items name `f` from a path containing `m` (`use ...::m::f`,
    `use ...::m::{.., f, ..}`) or import `m::*`: the word `f` outside its `use` items;
  - a `pub use` naming `m` and `f` (or `m::*`) re-exports it: the re-exporting module's last
    segment then counts as `m` too; so does `alias` of any `use ...::m as alias`.
- method `T::f`: `.f(`, `.f::<`, `T::f` or `Self::f` anywhere. The receiver of `.f(` is not
  resolved: a method shares its uses with every method of the same name.
- either: a macro body's `$m::f` (the step dispatch of steps/mod.rs `wired!`) uses every `f`.

So a listed function has no use by these rules; a method with a same-named method elsewhere
may be missed. Functions that are API for code outside crates/ (the search API of
docs/fast/SEARCH_API.md) or for downstream crates' tests are kept in the allow-list
docs/fast/tools/test_only_allow.txt: one key per line, `#` starts a comment (the reason).

Usage: python -I test_only_fns.py [--check]
  without --check: every listed function (file:line key, `(allowed)` marked);
  --check: exit 1 when a listed function is not in the allow-list, or an allow-list key is no
  longer listed (stale), naming each.
"""
import os
import re
import sys
from collections import defaultdict

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, "..", "..", ".."))
CRATES = os.path.join(ROOT, "crates")
FAST = os.path.normpath(os.path.join(CRATES, "ffb-fast", "src"))
ALLOW = os.path.join(HERE, "test_only_allow.txt")

IDENT = r"[A-Za-z_][A-Za-z0-9_]*"
RAW = re.compile(r'(?:br|r)(#*)"')
CHAR = re.compile(r"'(\\u\{[0-9a-fA-F]+\}|\\x[0-9a-fA-F]{2}|\\.|[^\\'\n])'")
CFG_TEST = re.compile(r"#\[cfg\(test\)\]")
KW = re.compile(r"(mod|impl|trait|fn)\b")
MOD = re.compile(r"mod\s+(" + IDENT + r")\s*([{;])")
TRAIT = re.compile(r"trait\s+(" + IDENT + ")")
FN = re.compile(r"fn\s+(" + IDENT + ")")
VIS = re.compile(r"\bpub(\s*\((crate|super|in [^)]*)\))?\s+((const|unsafe|async|extern\s+\"[^\"]*\")\s+)*$")
USE = re.compile(r"(\bpub(?:\s*\([^)]*\))?\s+)?\buse\s+([^;]+);")
WORD = re.compile(IDENT)
# Each `a::b` of a path, overlapping (`x::a::b` gives `x::a` and `a::b`).
QUAL = re.compile(r"\b(" + IDENT + r")(?=\s*::\s*(" + IDENT + "))")
# A macro's `$m::b`: a use of `b` in any module the macro is given.
MACRO_QUAL = re.compile(r"\$" + IDENT + r"\s*::\s*(" + IDENT + ")")
DOT = re.compile(r"\.\s*(" + IDENT + r")\s*(?:\(|::\s*<)")


def strip_comments_strings(src):
    """Comments and literals blanked; every newline kept (line numbers stay)."""
    out = []
    i, n = 0, len(src)
    while i < n:
        c = src[i]
        if c == "/" and src.startswith("//", i):
            j = src.find("\n", i)
            i = n if j < 0 else j
        elif c == "/" and src.startswith("/*", i):
            depth, i = 1, i + 2
            while i < n and depth:
                if src.startswith("/*", i):
                    depth, i = depth + 1, i + 2
                elif src.startswith("*/", i):
                    depth, i = depth - 1, i + 2
                else:
                    if src[i] == "\n":
                        out.append("\n")
                    i += 1
        elif c in "rb" and (i == 0 or not (src[i - 1].isalnum() or src[i - 1] == "_")) and RAW.match(src, i):
            m = RAW.match(src, i)
            end = '"' + m.group(1)
            j = src.find(end, m.end())
            j = n - len(end) if j < 0 else j
            out.append('""' + "\n" * src.count("\n", i, j + len(end)))
            i = j + len(end)
        elif c == '"':
            j = i + 1
            while j < n and src[j] != '"':
                j += 2 if src[j] == "\\" else 1
            out.append('""' + "\n" * src.count("\n", i, j + 1))
            i = j + 1
        elif c == "'":
            m = CHAR.match(src, i)
            if m:
                out.append("' '")
                i = m.end()
            else:
                out.append(c)
                i += 1
        else:
            out.append(c)
            i += 1
    return "".join(out)


def strip_cfg_test(src):
    """Each #[cfg(test)] item blanked: up to its `;` before any `{`, or to the matching `}`."""
    out, i = [], 0
    while True:
        m = CFG_TEST.search(src, i)
        if not m:
            out.append(src[i:])
            return "".join(out)
        out.append(src[i:m.start()])
        j, depth = m.end(), 0
        while j < len(src):
            ch = src[j]
            if ch == ";" and depth == 0:
                j += 1
                break
            if ch == "{":
                depth += 1
            elif ch == "}":
                depth -= 1
                if depth == 0:
                    j += 1
                    break
            j += 1
        out.append("\n" * src.count("\n", m.start(), j))
        i = j


def crate_of(path):
    return os.path.relpath(path, CRATES).replace("\\", "/").split("/")[0]


def module_of(path):
    """`crates/ffb-fast/src/steps/pushback.rs` -> ['steps', 'pushback']; lib.rs, main.rs: []."""
    rel = os.path.relpath(path, os.path.join(CRATES, crate_of(path), "src")).replace("\\", "/")
    parts = rel[:-3].split("/")
    if parts[-1] in ("lib", "main", "mod"):
        parts = parts[:-1]
    return parts


def scan_defs(text, module):
    """The pub fns of one stripped file: (key, line, kind, name, type, module path)."""
    defs = []
    stack = []  # (scope, depth): scope ('mod', name) / ('impl', ty) / ('timpl', ty) / ('trait', n) / ('fn', None) / ('block', None)
    depth = 0
    pending = None
    i, n = 0, len(text)
    while i < n:
        ch = text[i]
        if ch == "{":
            depth += 1
            stack.append((pending or ("block", None), depth))
            pending = None
            i += 1
            continue
        if ch == "}":
            if stack and stack[-1][1] == depth:
                stack.pop()
            depth -= 1
            i += 1
            continue
        if ch == ";" and pending is not None and pending[0] == "fn":
            pending = None
            i += 1
            continue
        if not (ch in "mitf" and (i == 0 or not (text[i - 1].isalnum() or text[i - 1] == "_"))):
            i += 1
            continue
        m = KW.match(text, i)
        if not m:
            i += 1
            continue
        kw = m.group(1)
        if kw == "mod":
            mm = MOD.match(text, i)
            if mm and mm.group(2) == "{":
                pending = ("mod", mm.group(1))
            i += 3
            continue
        if kw == "trait":
            mm = TRAIT.match(text, i)
            if mm:
                pending = ("trait", mm.group(1))
            i += 5
            continue
        if kw == "impl":
            j = text.find("{", i)
            head = re.sub(r"^impl\s*(<[^{]*?>)?", "", text[i:j], count=1).strip()
            head = re.split(r"\bwhere\b", head)[0].strip()
            parts = re.split(r"\s+for\s+", head)
            ty = re.sub(r"<.*", "", parts[-1]).strip().split("::")[-1]
            pending = ("timpl" if len(parts) > 1 else "impl", ty)
            i += 4
            continue
        mm = FN.match(text, i)
        if not mm:
            i += 2
            continue
        name = mm.group(1)
        in_fn = any(s[0][0] == "fn" for s in stack)
        if not in_fn and VIS.search(text, max(0, i - 80), i):
            scope = [s[0] for s in stack]
            mods = [nm for k, nm in scope if k == "mod"]
            owner = next((s for s in reversed(scope) if s[0] in ("impl", "timpl", "trait")), None)
            line = text.count("\n", 0, i) + 1
            path = module + mods
            if owner is None:
                defs.append(("::".join(path + [name]), line, "fn", name, None, path))
            elif owner[0] == "impl":
                defs.append(("::".join(path + [owner[1], name]), line, "method", name, owner[1], path))
        pending = ("fn", None)
        i = mm.end()
    return defs


def main():
    check = "--check" in sys.argv[1:]
    files = {}
    for dirpath, _, filenames in os.walk(CRATES):
        rel = os.path.relpath(dirpath, CRATES).replace("\\", "/").split("/")
        if len(rel) < 2 or rel[1] != "src":
            continue
        for f in filenames:
            if f.endswith(".rs"):
                p = os.path.normpath(os.path.join(dirpath, f))
                with open(p, encoding="utf-8") as fh:
                    files[p] = strip_cfg_test(strip_comments_strings(fh.read()))

    defs = []
    for p, text in files.items():
        if p.startswith(FAST + os.sep):
            for d in scan_defs(text, module_of(p)):
                defs.append((p,) + d)

    # Indexes.
    word_lines = {}  # file -> word -> set of lines
    qual = defaultdict(set)  # name -> {(prefix, file)}
    dot = defaultdict(int)  # name -> count of `.name(`
    macro_qual = set()  # names called as `$m::name` in a macro
    uses = {}  # file -> [(is_pub, text)]
    body_words = {}  # file -> words outside its use items
    for p, text in files.items():
        wl = defaultdict(set)
        for k, ln in enumerate(text.split("\n"), 1):
            for w in WORD.findall(ln):
                wl[w].add(k)
        word_lines[p] = wl
        for a, b in QUAL.findall(text):
            qual[b].add((a, p))
        for b in MACRO_QUAL.findall(text):
            macro_qual.add(b)
        for b in DOT.findall(text):
            dot[b] += 1
        uses[p] = [(m.group(1) is not None, m.group(2)) for m in USE.finditer(text)]
        body_words[p] = set(WORD.findall(USE.sub("", text)))

    pub_uses = [(q, u) for q, items in uses.items() for is_pub, u in items if is_pub]
    as_aliases = defaultdict(set)  # module segment -> its `as` names
    for items in uses.values():
        for _, u in items:
            for a, b in re.findall(r"\b(" + IDENT + r")\s+as\s+(" + IDENT + ")", u):
                as_aliases[a].add(b)

    def words(u):
        return set(WORD.findall(u))

    def aliases(name, mod_last):
        out = {mod_last}
        # `use ...::m as alias` (in any file): the alias names the module there.
        for a in as_aliases.get(mod_last, ()):
            out.add(a)
        for q, u in pub_uses:
            w = words(u)
            if mod_last in w and (name in w or u.rstrip().endswith("*")):
                mq = module_of(q)
                out.add(mq[-1] if mq else crate_of(q).replace("-", "_"))
        return out

    def fn_used(p, line, name, path):
        if word_lines[p].get(name, set()) - {line} or name in macro_qual:
            return True
        mod_last = path[-1] if path else crate_of(p).replace("-", "_")
        names = aliases(name, mod_last)
        if any(a in names and q != p for a, q in qual.get(name, ())):
            return True
        # `super::name` in a child module's file (steps/x.rs naming steps/mod.rs's fn).
        def child(q):
            return q != p and crate_of(q) == crate_of(p) and module_of(q)[:-1] == path
        if any(a == "super" and child(q) for a, q in qual.get(name, ())):
            return True
        for q, items in uses.items():
            if q == p or name not in body_words[q]:
                continue
            for _, u in items:
                w = words(u)
                if "super" in w and name in w and child(q):
                    return True
                if names & w and (name in w or re.search(r"\b(?:" + "|".join(map(re.escape, names)) + r")\s*::\s*\*", u)):
                    return True
        return False

    def method_used(name, ty):
        return dot.get(name, 0) > 0 or name in macro_qual or any(a in (ty, "Self") for a, _ in qual.get(name, ()))

    listed = []
    for p, key, line, kind, name, ty, path in defs:
        used = method_used(name, ty) if kind == "method" else fn_used(p, line, name, path)
        if not used:
            listed.append((os.path.relpath(p, ROOT).replace("\\", "/"), line, key))

    allow = set()
    if os.path.exists(ALLOW):
        with open(ALLOW, encoding="utf-8") as fh:
            for ln in fh:
                k = ln.split("#", 1)[0].strip()
                if k:
                    allow.add(k)

    keys = {k for _, _, k in listed}
    if not check:
        for f, line, key in sorted(listed):
            print(f"{f}:{line} {key}{'  (allowed)' if key in allow else ''}")
        print(f"{len(listed)} of {len(defs)} pub fns have no production use; {len(keys & allow)} allowed", file=sys.stderr)
        return 0
    bad = sorted((f, line, key) for f, line, key in listed if key not in allow)
    stale = sorted(allow - keys)
    for f, line, key in bad:
        print(f"test-only: {f}:{line} {key}")
    for key in stale:
        print(f"stale allow-list key: {key}")
    if bad or stale:
        print(f"FAIL: {len(bad)} test-only, {len(stale)} stale", file=sys.stderr)
        return 1
    print(f"test_only_fns: ok ({len(defs)} pub fns, {len(keys)} allowed)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
