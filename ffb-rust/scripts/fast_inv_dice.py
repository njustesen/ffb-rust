#!/usr/bin/env python3
"""F2.5 dice sites: every random draw in ffb-engine, ffb-model and ffb-mechanics.

    python -I scripts/fast_inv_dice.py            regenerate docs/fast/dice.md
    python -I scripts/fast_inv_dice.py --check    exit 1 when the source no longer matches it

One row per call site of a drawing method of `GameRng` (main stream) and per use of the
second stream (`collections_rng`, `collections_shuffle`, `JavaRandom::next_int`). Code inside
`#[cfg(test)]` / `#[test]` is left out. Read-only on the source.
"""
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "docs", "fast", "dice.md")
CRATES = ["crates/ffb-engine/src", "crates/ffb-model/src", "crates/ffb-mechanics/src"]
DRIVER = "crates/ffb-engine/src/step/driver.rs"
TSV = "crates/ffb-engine/src/step/java_step_dispatch.tsv"

# ── Rust source scanning (shared by the fast_inv_* scripts, copied, not imported) ──────────

_TOKEN = re.compile(
    r'//[^\n]*|/\*.*?\*/|b?"(?:\\.|[^"\\])*"|b?r(#*)".*?"\1|\'(?:\\.[^\']*|[^\\\'])\'', re.S)


def strip_code(src):
    """The source with comments and the insides of string / char literals blanked; offsets and
    line breaks are kept."""
    def blank(m):
        return "".join(c if c == "\n" else " " for c in m.group(0))
    return _TOKEN.sub(blank, src)


_TEST_HDR = re.compile(r"cfg\(\s*(?:test\b|all\(\s*test\b|any\(\s*test\b)|#\[\s*test\s*\]|#\[tokio::test")
_FN = re.compile(r"\bfn\s+(\w+)")


class Block:
    __slots__ = ("start", "end", "header", "parent")

    def __init__(self, start, header, parent):
        self.start, self.end, self.header, self.parent = start, None, header, parent


def parse_blocks(code):
    """Every `{ .. }` block with its header (the text since the previous `;`, `{` or `}` at
    the same nesting) and its parent."""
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
            b = Block(i, code[last:i].strip(), stack[-1] if stack else None)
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


class Source:
    def __init__(self, rel):
        self.rel = rel
        with open(os.path.join(ROOT, rel), encoding="utf-8") as f:
            self.text = f.read()
        self.code = strip_code(self.text)
        self.blocks = parse_blocks(self.code)
        self.starts = [0]
        for m in re.finditer(r"\n", self.text):
            self.starts.append(m.end())
        self.lines = self.text.split("\n")

    def line_of(self, off):
        lo, hi = 0, len(self.starts) - 1
        while lo < hi:
            mid = (lo + hi + 1) // 2
            if self.starts[mid] <= off:
                lo = mid
            else:
                hi = mid - 1
        return lo + 1

    def enclosing(self, off):
        """Innermost block around `off`, or None."""
        best = None
        for b in self.blocks:
            if b.start < off < b.end and (best is None or b.start > best.start):
                best = b
        return best

    def chain(self, off):
        b, out = self.enclosing(off), []
        while b is not None:
            out.append(b)
            b = b.parent
        return out          # innermost first

    def in_test(self, off):
        return any(_TEST_HDR.search(b.header) for b in self.chain(off))

    def fn_of(self, off):
        """(name, block) of the innermost enclosing `fn`, or ("-", None)."""
        for b in self.chain(off):
            m = _FN.search(b.header)
            if m and not b.header.rstrip().endswith("=>"):
                return m.group(1), b
        return "-", None

    def impl_of(self, off):
        for b in self.chain(off):
            m = re.match(r"(?:unsafe\s+)?impl\b(?:<[^>]*>)?\s*(.*)", b.header, re.S)
            if m:
                return " ".join(m.group(1).split())
        return ""


def rust_files():
    out = []
    for crate in CRATES:
        for base, _dirs, files in os.walk(os.path.join(ROOT, crate)):
            for f in files:
                if f.endswith(".rs"):
                    out.append(os.path.relpath(os.path.join(base, f), ROOT).replace("\\", "/"))
    return sorted(out)


def test_only_files(files):
    """Files that are a `#[cfg(test)] mod name;` of their parent."""
    out = set()
    decl = re.compile(r"#\[cfg\(test\)\]\s*(?:pub(?:\([a-z]+\))?\s+)?mod\s+(\w+)\s*;")
    fileset = set(files)
    for rel in files:
        with open(os.path.join(ROOT, rel), encoding="utf-8") as f:
            text = f.read()
        if "cfg(test)" not in text:
            continue
        d = os.path.dirname(rel)
        stem = os.path.basename(rel)[:-3]
        homes = [d] if stem in ("mod", "lib", "main") else [d + "/" + stem, d]
        for m in decl.finditer(strip_code(text)):
            for h in homes:
                for cand in (h + "/" + m.group(1) + ".rs", h + "/" + m.group(1) + "/mod.rs"):
                    if cand in fileset:
                        out.add(cand)
    for rel in files:
        if any(rel.startswith(os.path.dirname(t) + "/") and t.endswith("/mod.rs") for t in out):
            out.add(rel)
    return out


# ── BB2025 liveness of step files ─────────────────────────────────────────────────────────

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


def live_step_files(files):
    """(files `make_step` builds for a BB2025-live StepId, ids that could not be resolved)."""
    src = Source(DRIVER)
    m = re.search(r"pub fn make_step\(id: StepId\)[^{]*\{", src.code)
    body_block = next(b for b in src.blocks if b.start == m.end() - 1)
    body = src.code[body_block.start:body_block.end]
    step_dir = "crates/ffb-engine/src/step/"
    globs, named = [], {}
    for u in re.finditer(r"use crate::step::([\w:]+)::(\*|\w+);", body):
        if u.group(2) == "*":
            globs.append(u.group(1).replace("::", "/"))
        else:
            named[u.group(2)] = u.group(1).replace("::", "/")
    fileset = set(files)
    struct_home = {}
    for rel in files:
        if rel.startswith(step_dir):
            with open(os.path.join(ROOT, rel), encoding="utf-8") as f:
                for s in re.finditer(r"^pub struct (\w+)", f.read(), re.M):
                    struct_home.setdefault(s.group(1), []).append(rel)
    live_ids = bb2025_step_ids()
    live, unresolved = set(), []
    for arm in re.finditer(r"StepId::(\w+)\s*=>\s*(.*)", body):
        sid, expr = arm.group(1), arm.group(2)
        in_tsv = sid in live_ids
        found = None
        u = re.search(r"use crate::step::([\w:]+)::(\w+);", expr)
        b = re.search(r"Box::new\(\s*((?:\w+::)*)(\w+)(?:::(?:new|default)\b|\s*\))", expr)
        if u:
            found = step_dir + u.group(1).replace("::", "/") + ".rs"
        elif b:
            path, struct = b.group(1).rstrip(":"), b.group(2)
            if path.startswith("crate::step::"):
                found = step_dir + path[len("crate::step::"):].replace("::", "/") + ".rs"
            elif path:
                for g in globs:
                    cand = step_dir + g + "/" + path.replace("::", "/") + ".rs"
                    if cand in fileset:
                        found = cand
                        break
            elif struct in named:
                found = step_dir + named[struct] + ".rs"
            else:
                homes = [h for h in struct_home.get(struct, [])
                         if any(h.startswith(step_dir + g + "/") for g in globs)]
                if len(homes) == 1:
                    found = homes[0]
        if not in_tsv:
            # a StepId the tsv does not list (a step of a later upstream merge): live when
            # make_step builds it from a file below step/bb2025/
            if found in fileset and found.startswith(step_dir + "bb2025/"):
                live.add(found)
                EXTRA_LIVE.append(sid)
            continue
        if found in fileset:
            live.add(found)
        else:
            unresolved.append(sid)
    return live, sorted(set(unresolved))


EXTRA_LIVE = []


# ── Draw shapes ───────────────────────────────────────────────────────────────────────────

# method -> (sides, count, note)
FIXED = {
    "d6": ("6", "1", ""),
    "d8": ("8", "1", ""),
    "d3": ("3", "1", ""),
    "d6_two": ("6", "2", "sum of two draws"),
    "roll_block_die": ("6", "1", "category Block (test-roll queue), then die(6)"),
    "roll_scatter_direction": ("8", "1", "category Direction (test-roll queue), then die(8)"),
    "roll_weather": ("6", "2", "[d6, d6]"),
    "roll_x_coordinate": ("26", "1", "die(26) - 1"),
    "roll_gender": ("4", "1", ""),
    "roll_riotous_rookies": ("3", "2", "[d3, d3]"),
    "bool": ("2", "1", "range(2) == 0"),
}
ARG = {"die": "die", "range": "range", "choose": "choose", "roll_category": "roll_category"}
UNIQUE = set(FIXED) - {"bool"} | {"roll_category"}
MAIN = re.compile(r"((?:[\w&]+(?:\(\))?\s*\.\s*)*[\w]+(?:\(\))?)\s*\.\s*(%s)\s*\(" %
                  "|".join(sorted(list(FIXED) + list(ARG), key=len, reverse=True)))
RNG_RECV = re.compile(r"rng|dice|roller", re.I)
COLL = re.compile(r"\bcollections_shuffle\s*\(|\.\s*next_int\s*\(|\bJavaRandom::new\s*\(|\bcollections_rng\b")
REROLL = re.compile(r"ReRoll|use_reroll|re_roll|reroll", re.I)
LOOP = re.compile(r"^\s*(?:'\w+:\s*)?(?:for|while|loop)\b")


def call_args(code, open_paren):
    depth = 0
    for i in range(open_paren, len(code)):
        if code[i] in "([{":
            depth += 1
        elif code[i] in ")]}":
            depth -= 1
            if depth == 0:
                return " ".join(code[open_paren + 1:i].split())
    return ""


def what(src, off):
    """Name the draw is bound to, and the nearest comment above (same block of lines)."""
    ln = src.line_of(off)
    line = src.lines[ln - 1]
    bits = []
    stmt = src.code[max(0, off - 400):off]
    stmt = re.split(r"[;{}]", stmt)[-1]
    m = re.search(r"\blet\s+(?:mut\s+)?(\(?[\w,\s]+\)?)\s*(?::[^=]+)?=", stmt)
    if m:
        bits.append("`" + " ".join(m.group(1).split()) + "`")
    else:
        m = re.search(r"([\w\.\[\]]+)\s*[+\-]?=\s*[^=]*$", stmt)
        if m:
            bits.append("`" + m.group(1) + "`")
    comment = ""
    c = line.find("//", off - src.starts[ln - 1])
    if c >= 0 and src.code[src.starts[ln - 1] + c:src.starts[ln - 1] + c + 2] == "  ":
        comment = line[c:].lstrip("/! ").strip()
    if not comment:
        k = ln - 2
        while k >= 0 and k >= ln - 4:
            s = src.lines[k].strip()
            if s.startswith("//"):
                comment = s.lstrip("/! ").strip()
                break
            if s:
                break
            k -= 1
    if comment:
        bits.append(comment[:90])
    return "; ".join(bits) if bits else "-"


def esc(s):
    return s.replace("|", "\\|").replace("\n", " ")


def collect():
    files = rust_files()
    tests = test_only_files(files)
    live_steps, unresolved = live_step_files(files)
    step_dir = "crates/ffb-engine/src/step/"
    rows, odd = [], []
    for rel in files:
        if rel in tests or rel.endswith("/tests.rs") or rel.endswith("_tests.rs"):
            continue
        with open(os.path.join(ROOT, rel), encoding="utf-8") as f:
            raw = f.read()
        if not (MAIN.search(raw) or COLL.search(raw)):
            continue
        src = Source(rel)
        if re.search(r"/bb20(16|20)/", "/" + rel):
            live = "live: dispatched for BB2025" if rel in live_steps else "not live: path"
        elif rel.startswith(step_dir) and os.path.basename(rel).startswith("step_") \
                and "impl Step for" in src.text and rel not in live_steps:
            live = "not live: step not built for a BB2025 StepId"
        else:
            live = "live"
        file_reroll = bool(REROLL.search(src.code))
        hits = []
        for m in MAIN.finditer(src.code):
            recv, meth = " ".join(m.group(1).split()), m.group(2)
            args = call_args(src.code, m.end() - 1)
            if meth == "bool" and src.code[m.end():m.end() + 1] != ")":
                continue
            if rel.endswith("util/rng.rs") and recv.startswith("self"):
                kind = "inside GameRng"
            else:
                kind = "draw"
            if kind == "draw" and meth not in UNIQUE and not RNG_RECV.search(recv):
                if not src.in_test(m.start()):
                    odd.append((rel, src.line_of(m.start()), recv + "." + meth + "(" + args + ")"))
                continue
            if meth in FIXED:
                sides, count, note = FIXED[meth]
            elif meth == "die":
                sides, count, note = args, "1", ""
            elif meth == "range":
                sides, count, note = args, "1", "0-based: die(n) - 1; no draw when n == 0"
            elif meth == "choose":
                sides, count, note = "len(" + args + ")", "1", "index = range(len); no draw when empty"
            else:
                a = args.rsplit(",", 1)
                sides, count, note = a[-1].strip(), "1", "category " + a[0].strip() + " (test-roll queue)"
            hits.append((m.start(2), "main", recv + "." + meth + "(" + args + ")", sides, count, note, kind, meth))
        coll_hits, draw_lines = [], set()
        for m in COLL.finditer(src.code):
            t = m.group(0)
            if "collections_shuffle" in t:
                args = call_args(src.code, m.end() - 1)
                if src.code[max(0, m.start() - 3):m.start()] == "fn ":
                    continue
                draw_lines.add(src.line_of(m.start()))
                coll_hits.append((m.start(), "collections", "collections_shuffle(" + args + ")",
                                  "i+1 for i = len-1 .. 1", "len - 1", "java.util.Collections.shuffle order", "draw", "collections_shuffle"))
            elif "next_int" in t:
                args = call_args(src.code, m.end() - 1)
                if src.code[max(0, m.start() - 3):m.start()] == "fn ":
                    continue
                recv = re.search(r"([\w\.\(\)]+)\s*$", src.code[max(0, m.start() - 60):m.start()])
                draw_lines.add(src.line_of(m.start()))
                coll_hits.append((m.start(), "collections", (recv.group(1) if recv else "?") + ".next_int(" + args + ")",
                                  args, "1", "java.util.Random.nextInt(bound), 0-based", "draw", "next_int"))
            elif "JavaRandom::new" in t:
                args = call_args(src.code, m.end() - 1)
                coll_hits.append((m.start(), "collections", "JavaRandom::new(" + args + ")", "-", "0",
                                  "seeds a stream", "seed", "-"))
            else:
                line = src.lines[src.line_of(m.start()) - 1].strip()
                if re.search(r"collections_rng\s*:", src.code[m.start():m.start() + 20]):
                    kind, note = "declare", "parameter or field of the stream"
                else:
                    kind, note = "handoff", "passes or locks the stream"
                coll_hits.append((m.start(), "collections", line[:100], "-", "0", note, kind, "-"))
        seen_lines = set()
        for h in coll_hits:
            ln = src.line_of(h[0])
            if h[6] in ("handoff", "declare"):
                if ln in draw_lines or ln in seen_lines:
                    continue
                seen_lines.add(ln)
            hits.append(h)
        for off, stream, call, sides, count, note, kind, meth in sorted(hits):
            if src.in_test(off):
                continue
            fn, fb = src.fn_of(off)
            fn_reroll = bool(fb and REROLL.search(src.code[fb.start:fb.end]))
            loop = any(LOOP.match(b.header.split("\n")[-1]) or LOOP.match(b.header)
                       for b in src.chain(off) if fb and b.start >= fb.start and b is not fb)
            ln = src.line_of(off)
            if not loop and re.search(r"\.map\(|\.for_each\(|\.filter\(", src.code[src.starts[ln - 1]:off]):
                loop = True
            impl = src.impl_of(off)
            rows.append({
                "file": rel, "line": ln, "fn": fn, "impl": impl, "stream": stream, "call": call, "meth": meth,
                "sides": sides, "count": count, "note": note, "kind": kind, "live": live,
                "what": what(src, off), "loop": "yes" if loop else "no",
                "reroll": ("fn" if fn_reroll else ("file" if file_reroll else "no")),
                "in_step": "yes" if "Step for" in impl or (rel.startswith(step_dir) and os.path.basename(rel).startswith("step_")) else "no",
            })
    return rows, odd, unresolved


ENTROPY = re.compile(r"thread_rng|\brand::|getrandom|OsRng|SystemTime::now|Instant::now|new_v4|RandomState|fastrand")


def other_entropy():
    files = rust_files()
    tests = test_only_files(files)
    out = []
    for rel in files:
        if rel in tests:
            continue
        with open(os.path.join(ROOT, rel), encoding="utf-8") as f:
            if not ENTROPY.search(f.read()):
                continue
        src = Source(rel)
        for m in ENTROPY.finditer(src.code):
            if not src.in_test(m.start()):
                ln = src.line_of(m.start())
                out.append((rel, ln, src.fn_of(m.start())[0], src.lines[ln - 1].strip()[:110]))
    return out


HEAD = "| file | line | function | call | sides | draws | in loop | what it rolls | re-roll path | note |\n" \
       "|---|---|---|---|---|---|---|---|---|---|\n"


def table(rows):
    out = [HEAD]
    for r in rows:
        out.append("| `%s` | %d | `%s` | `%s` | %s | %s | %s | %s | %s | %s |\n" % (
            r["file"].replace("crates/", ""), r["line"], r["fn"], esc(r["call"]), esc(r["sides"]),
            r["count"], r["loop"], esc(r["what"]), r["reroll"], esc(r["note"]) or "-"))
    return "".join(out)


def render():
    rows, odd, unresolved = collect()
    is_live = lambda r: r["live"].startswith("live")
    draws = [r for r in rows if r["kind"] == "draw"]
    main_live = [r for r in draws if r["stream"] == "main" and is_live(r)]
    coll_live = [r for r in rows if r["stream"] == "collections" and is_live(r)]
    not_live = [r for r in rows if not is_live(r) and r["kind"] in ("draw", "seed", "handoff", "declare")]
    inside = [r for r in rows if r["kind"] == "inside GameRng"]
    outside_steps = {}
    for r in main_live + [c for c in coll_live if c["kind"] == "draw"]:
        if r["in_step"] == "no":
            outside_steps.setdefault((r["file"], r["fn"]), []).append(r)
    o = []
    o.append("# F2.5 Dice sites (BB2025)\n\n")
    o.append("Generated by `scripts/fast_inv_dice.py`; `--check` fails when the source and this file differ. Do not edit by hand.\n\n")
    o.append("Scope: `ffb-engine`, `ffb-model`, `ffb-mechanics`, outside `#[cfg(test)]`. A file is **not live** when its path "
             "has a `bb2016/` or `bb2020/` component (unless `make_step` builds that step file for a StepId the dispatch table "
             "lists for bb2025), or when it is a step file that `make_step` does not build for a BB2025 StepId.\n\n")
    o.append("Columns: *sides* is the die (an expression when it depends on run-time data); *draws* the number of stream values "
             "one execution of the call consumes, before rejection sampling; *in loop* says the call sits in a `for` / `while` / "
             "iterator closure, so the number of draws depends on run-time data; *re-roll path* is `fn` when the enclosing function "
             "mentions `ReRoll` / `use_reroll` / `re_roll`, `file` when only another function of the file does, else `no`.\n\n")
    o.append("## Counts\n\n")
    o.append("| | rows |\n|---|---|\n")
    o.append("| main stream, live | %d |\n" % len(main_live))
    o.append("| collections stream, live (draws) | %d |\n" % len([r for r in coll_live if r["kind"] == "draw"]))
    o.append("| collections stream, live (seed / hand-off / declaration) | %d |\n" % len([r for r in coll_live if r["kind"] != "draw"]))
    o.append("| not live | %d |\n" % len(not_live))
    o.append("| inside `GameRng` (the primitives) | %d |\n" % len(inside))
    o.append("| live draws outside a step file | %d in %d functions |\n\n" % (
        sum(len(v) for v in outside_steps.values()), len(outside_steps)))
    shapes = {}
    for r in main_live:
        shapes[r["meth"]] = shapes.get(r["meth"], 0) + 1
    o.append("Main-stream methods used on live paths: " + ", ".join("`%s` %d" % kv for kv in sorted(shapes.items())) + ".\n\n")
    o.append("## The primitives (`ffb-model/src/util/rng.rs`)\n\n")
    o.append("Every main-stream method ends in `GameRng::die(sides)`: test-roll queue, then the `DieSource` if one is set, "
             "else Xoshiro256** with rejection sampling (`call_count` counts raw values, rejected ones included).\n\n")
    o.append(table(inside))
    o.append("\n## Main stream, live\n\n")
    o.append(table(main_live))
    o.append("\n## Collections stream, live\n\n")
    o.append("`Game.collections_rng` (`CollectionsRng`, a mutex around `JavaRandom`). Draw rows are `collections_shuffle` and "
             "`next_int`; the other rows show where the stream is seeded, declared and handed on.\n\n")
    o.append("| file | line | function | kind | text | sides | draws | in loop | note |\n|---|---|---|---|---|---|---|---|---|\n")
    for r in coll_live:
        o.append("| `%s` | %d | `%s` | %s | `%s` | %s | %s | %s | %s |\n" % (
            r["file"].replace("crates/", ""), r["line"], r["fn"], r["kind"], esc(r["call"]), esc(r["sides"]),
            r["count"], r["loop"], esc(r["note"])))
    o.append("\n## Live draws outside a step file\n\n")
    o.append("Functions that draw but are not a step: the `Dice` trait has to reach these too.\n\n")
    o.append("| file | function | sites | lines | calls |\n|---|---|---|---|---|\n")
    for (f, fn), rs in sorted(outside_steps.items()):
        o.append("| `%s` | `%s` | %d | %s | %s |\n" % (
            f.replace("crates/", ""), fn, len(rs), ", ".join(str(r["line"]) for r in rs),
            ", ".join(sorted({"`" + r["meth"] + "`" for r in rs}))))
    o.append("\n## Not live under BB2025\n\n")
    o.append("| file | line | function | stream | call | sides | draws | reason |\n|---|---|---|---|---|---|---|---|\n")
    for r in not_live:
        o.append("| `%s` | %d | `%s` | %s | `%s` | %s | %s | %s |\n" % (
            r["file"].replace("crates/", ""), r["line"], r["fn"], r["stream"], esc(r["call"]), esc(r["sides"]),
            r["count"], r["live"].split(": ", 1)[1]))
    o.append("\n## Other entropy and clock reads\n\n")
    o.append("Not dice, but not a function of the seed either (`SystemTime::now`, `Instant::now`, `rand::`, `thread_rng`, "
             "`RandomState`, uuid). Outside tests.\n\n")
    o.append("| file | line | function | text |\n|---|---|---|---|\n")
    for f, ln, fn, t in other_entropy():
        o.append("| `%s` | %d | `%s` | `%s` |\n" % (f.replace("crates/", ""), ln, fn, esc(t)))
    o.append("\n## Calls left out\n\n")
    o.append("`.die(` / `.range(` / `.choose(` / `.bool()` on a receiver whose name has no `rng`, `dice` or `roller` in it. "
             "Each must be something other than a `GameRng`.\n\n")
    if odd:
        o.append("| file | line | call |\n|---|---|---|\n")
        for f, ln, c in odd:
            o.append("| `%s` | %d | `%s` |\n" % (f.replace("crates/", ""), ln, esc(c)))
    else:
        o.append("None.\n")
    o.append("\n## Step ids `make_step` could not be resolved to a file\n\n")
    o.append((", ".join("`%s`" % u for u in unresolved) if unresolved else "None.") + "\n")
    o.append("\n## Step ids counted as live although `java_step_dispatch.tsv` does not list them\n\n")
    o.append("`make_step` builds them from a file below `step/bb2025/` (steps of later upstream merges): ")
    o.append((", ".join("`%s`" % u for u in sorted(set(EXTRA_LIVE))) if EXTRA_LIVE else "none") + ".\n")
    return "".join(o)


def main():
    text = render()
    if "--check" in sys.argv:
        try:
            with open(OUT, encoding="utf-8") as f:
                old = f.read()
        except FileNotFoundError:
            print("missing " + OUT)
            return 1
        if old == text:
            print("dice.md is up to date")
            return 0
        a, b = old.split("\n"), text.split("\n")
        sa, sb = set(a), set(b)
        for line in a:
            if line not in sb:
                print("- " + line)
        for line in b:
            if line not in sa:
                print("+ " + line)
        print("dice.md differs from the source")
        return 1
    os.makedirs(os.path.dirname(OUT), exist_ok=True)
    with open(OUT, "w", encoding="utf-8", newline="\n") as f:
        f.write(text)
    print("wrote " + OUT)
    return 0


if __name__ == "__main__":
    sys.exit(main())
