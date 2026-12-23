#!/usr/bin/env python3
"""F2.8 inventory: every caller of the route searches.

    python -I scripts/fast_inv_routes.py            write docs/fast/routes.md
    python -I scripts/fast_inv_routes.py --check    exit 1 when the file differs from the source

Reads only the Rust source below crates/. Runs nothing else.
"""
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "docs", "fast", "routes.md")
PF_DIR = "crates/ffb-model/src/util/pathfinding/"
MDE = "crates/ffb-parity/src/replay/mde.rs"
PP = "crates/ffb-mechanics/src/mechanics/path_probability.rs"
DR = "crates/ffb-parity/src/decision_record.rs"

# search id -> (title, defining file, entry-point function names)
SEARCHES = [
    ("a1", "PathFinderWithPassBlockSupport (A*, shortest path)", PF_DIR + "path_finder_with_pass_block_support.rs",
     ["get_shortest_path_to_coord", "get_shortest_path_to_player", "get_shortest_path_for_player", "allow_pass_block_move"]),
    ("a2", "PathFinderWithMultiJump (A* with jumps, blitz target)", PF_DIR + "path_finder_with_multi_jump.rs",
     ["get_path_to_blitz_target"]),
    ("a3", "PathFinderExtension (squares under a jump, no search)", PF_DIR + "path_finder_extension.rs",
     ["has_prone_or_stunned_player_on_path", "has_prone_or_stunned_players", "find_possible_path_squares"]),
    ("b", "mde::find_routes (layered routes: shortest and safest)", MDE, ["find_routes", "reach_of"]),
    ("b2", "mde::find_all_paths (one most-probable route per square)", MDE, ["find_all_paths", "find_all_paths_for"]),
    ("c", "path_probability::find_all_paths (Dijkstra on success probability)", PP, ["find_all_paths"]),
]
BY_ID = {s[0]: s for s in SEARCHES}

# Hand notes: (file below crates/, function) -> what the caller does with the result.
NOTES = {
    ("ffb-engine/src/step/bb2025/shared/stalling_extension.rs", "is_considered_stalling"):
        "stalling check, guard 4: an unmarked ball carrier with a path to the end zone it attacks (target = all end-zone "
        "squares, move used = 0) is stalling. Read by step_forgone_stalling.rs:98, step_init_selecting.rs:1658 and "
        "stalling_extension.rs:44; a staller gets `handle_staller`, which rolls `die(6)` and `roll_x_coordinate` "
        "(dice and state)",
    ("ffb-engine/src/step/bb2020/shared/step_check_stalling.rs", "has_open_path_to_endzone"):
        "stalling check of the BB2020 step (not live for BB2025)",
    ("ffb-mechanics/src/bb2025/jump_mechanic.rs", "is_valid_jump"):
        "jump: without Leap a two-square move is a jump only over a prone or stunned player. Read by "
        "util_server_player_move.rs:70 and :247 (which move squares exist, whether a move is a jump and so rolls the "
        "jump), legal_actions/mod.rs:1085 and the heuristic agent (state, and through the jump roll dice)",
    ("ffb-mechanics/src/bb2016/on_the_ball_mechanic.rs", "path_finder_allow_pass_block_move_is_provided"):
        "pass block: which players may move in the pass-block window (BB2016 only)",
}

# ── Rust source scanning (shared by the fast_inv_* scripts, copied, not imported) ──────────

_TOKEN = re.compile(
    r'//[^\n]*|/\*.*?\*/|b?"(?:\\.|[^"\\])*"|b?r(#*)".*?"\1|\'(?:\\.[^\']*|[^\\\'])\'', re.S)


def strip_code(src):
    def blank(m):
        return "".join(c if c == "\n" else " " for c in m.group(0))
    return _TOKEN.sub(blank, src)


_TEST_HDR = re.compile(r"cfg\(\s*(?:test\b|all\(\s*test\b|any\(\s*test\b)|#\[\s*test\s*\]|#\[tokio::test")
_FN = re.compile(r"\bfn\s+(\w+)")
_IMPL = re.compile(r"(?:^|\s)impl\b\s*(?:<[^{]*?>\s*)?(?:[\w:]+(?:<[^{]*?>)?\s+for\s+)?(?:&\s*)?((?:\w+::)*)(\w+)", re.S)


class Block:
    __slots__ = ("start", "end", "header", "parent")

    def __init__(self, start, header, parent):
        self.start, self.end, self.header, self.parent = start, None, header, parent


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


def is_fn(b):
    return bool(_FN.search(b.header)) and not b.header.rstrip().endswith("=>")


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

    def fn_of(self, off):
        for b in self.chain(off):
            if is_fn(b):
                return _FN.search(b.header).group(1)
        return "-"

    def impl_type(self, off):
        for b in self.chain(off):
            if not is_fn(b):
                m = _IMPL.search(b.header)
                if m and re.match(r"\s*(?:unsafe\s+)?impl\b", b.header.split("]")[-1]):
                    return m.group(2)
        return None


def rust_files():
    out = []
    for base, _dirs, files in os.walk(os.path.join(ROOT, "crates")):
        if os.sep + "target" + os.sep in base + os.sep:
            continue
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
        if "/tests/" in rel or "/benches/" in rel:
            out.add(rel)
    return out


# ── The inventory ────────────────────────────────────────────────────────────────────────

ALL_NAMES = sorted({n for s in SEARCHES for n in s[3]}, key=len, reverse=True)
CALL = re.compile(r"(?<![\w])(" + "|".join(ALL_NAMES) + r")\s*\(")


def defines(src, name):
    return re.search(r"\bfn\s+" + name + r"\b", src.code) is not None


def which_search(src, name, off):
    """The search a call of `name` at `off` in `src` belongs to, or (None, reason)."""
    rel = src.rel
    before = src.code[max(0, off - 160):off]
    qual = re.search(r"((?:\w+::)+)$", before)
    q = qual.group(1) if qual else ""
    method = before.rstrip().endswith(".")
    if name == "find_all_paths":
        if rel == PP:
            return "c", ""
        if rel == MDE:
            return "b2", ""
        if "path_probability::" in q or "mechanics::" in q:
            return "c", ""
        if "mde::" in q:
            return "b2", ""
        if re.search(r"use\s+[^;]*path_probability[^;]*find_all_paths|use\s+[^;]*mechanics::\{?[^;]*find_all_paths", src.code):
            return "c", ""
        if re.search(r"use\s+[^;]*mde[^;]*find_all_paths", src.code):
            return "b2", ""
        return None, "find_all_paths not resolved"
    if name in ("find_routes", "reach_of", "find_all_paths_for"):
        if rel == MDE or "mde::" in q or re.search(r"use\s+[^;]*mde[^;]*\b" + name + r"\b", src.code):
            return ("b2" if name == "find_all_paths_for" else "b"), ""
        return None, name + " not resolved"
    for sid, _t, home, names in SEARCHES[:3]:
        if name in names:
            if rel == home:
                return sid, ""
            # a file that declares a function of the same name calls its own one through `self.`
            if defines(src, name) and not rel.startswith(PF_DIR):
                recv = re.search(r"([\w.()]+)\s*\.\s*$", before)
                r = recv.group(1) if recv else ""
                if r in ("self", "m") or not method:
                    return None, "local function of the same name"
            return sid, ""
    return None, "unknown"


def role_of(rel, test, fn):
    if test:
        return "test"
    key = (rel[len("crates/"):], fn)
    if rel.startswith(PF_DIR) or rel in (MDE, PP):
        if rel == MDE and fn not in ALL_NAMES:
            return "agent"  # the move policy of mde.rs (Java MoveDecisionEngine port)
        return "search (internal call)"
    if rel.startswith("crates/ffb-engine/src/agent/") or rel.endswith("/model_agent.rs") or rel.endswith("ffb-server/src/bot.rs"):
        return "agent"
    if rel.startswith("crates/ffb-engine/src/") or rel.startswith("crates/ffb-mechanics/src/") or rel.startswith("crates/ffb-model/src/"):
        return "rules"
    if rel.startswith("crates/ffb-client/"):
        return "tool (client UI)"
    return "tool"


def live_of(rel):
    if "/bb2016/" in rel or "/bb2020/" in rel:
        return "no (edition path)"
    return "yes"


def collect():
    sources = {rel: Source(rel) for rel in rust_files()}
    tests = test_only_files(sources)
    rows, local = [], []
    for rel, src in sources.items():
        for m in CALL.finditer(src.code):
            name, off = m.group(1), m.start(1)
            if re.search(r"\bfn\s+$", src.code[max(0, off - 12):off]):
                continue
            sid, why = which_search(src, name, off)
            fn = src.fn_of(off)
            test = rel in tests or src.in_test(off)
            row = {"file": rel[len("crates/"):], "line": src.line_of(off), "fn": fn, "name": name,
                   "search": sid, "test": test, "role": role_of(rel, test, fn), "live": live_of(rel),
                   "note": NOTES.get((rel[len("crates/"):], fn), ""), "why": why}
            (rows if sid else local).append(row)
    key = lambda r: (r["file"], r["line"], r["name"])
    return sorted(rows, key=key), sorted(local, key=key), sources


def entry_points(sources):
    """Public functions of the pathfinding directory, by file."""
    out = []
    for rel in sorted(sources):
        if not rel.startswith(PF_DIR):
            continue
        src = sources[rel]
        for m in re.finditer(r"\bpub(?:\([a-z]+\))?\s+fn\s+(\w+)\s*(?:<[^>]*>)?\s*\(", src.code):
            if src.in_test(m.start()):
                continue
            depth, i = 0, m.end() - 1
            while i < len(src.code):
                if src.code[i] == "(":
                    depth += 1
                elif src.code[i] == ")":
                    depth -= 1
                    if depth == 0:
                        break
                i += 1
            j = i + 1
            while j < len(src.code) and src.code[j] not in "{;":
                j += 1
            ret = " ".join(src.code[i + 1:j].split())
            out.append((rel[len("crates/"):], src.line_of(m.start()), src.impl_type(m.start()) or "-", m.group(1), ret))
    return out


def esc(s):
    return s.replace("|", "\\|")


def record_writer(sources):
    """Which search fills the decision records: read from decision_record.rs and its callers."""
    out = []
    src = sources.get(DR)
    if src is None:
        return ["`" + DR + "` not found"]
    for m in re.finditer(r"\bfn\s+(\w+)\s*\(([^)]*)\)", src.code):
        if "mde::Reach" in m.group(2):
            out.append("`%s:%d` `fn %s(%s)`" % (DR[len("crates/"):], src.line_of(m.start()), m.group(1), " ".join(m.group(2).split())))
    return out


def render(rows, local, sources):
    L = []
    L.append("# F2.8 Route searches and their callers")
    L.append("")
    L.append("Generated by `scripts/fast_inv_routes.py`; `--check` fails when the source and this file differ. "
             "The call sites are found in the source; the note column of the rules callers is kept in the script's `NOTES` table.")
    L.append("")
    L.append("Scope: every `.rs` file below `crates/`. A caller is a call of one of the entry-point names below (comments and strings blanked). "
             "`find_all_paths` exists twice: a call is assigned by its path qualifier, the file's `use` lines, or the file it is in. "
             "A file that declares its own function of the same name (the BB2020 jump mechanic) is listed apart.")
    L.append("")
    L.append("Role: **rules** = engine, mechanics or model code, the result can change dice or state; **agent** = picks a decision; "
             "**tool** = parity harness, replay tooling, client UI; **search (internal call)** = one search calling another or itself; **test**.")
    L.append("")
    L.append("## The searches")
    L.append("")
    L.append("| id | search | file | entry points |")
    L.append("|---|---|---|---|")
    for sid, title, home, names in SEARCHES:
        L.append("| %s | %s | `%s` | %s |" % (sid, title, home[len("crates/"):], ", ".join("`%s`" % n for n in names)))
    L.append("")
    L.append("The task named three searches (a, b, c). `mde.rs` holds a fourth, `find_all_paths` (b2), which `find_routes` does not call; it is listed so its callers are not mistaken for callers of (c).")
    L.append("")
    L.append("## (a) Public functions of `ffb-model/src/util/pathfinding/`")
    L.append("")
    L.append("| file | line | type | function | returns |")
    L.append("|---|---|---|---|---|")
    for f, line, ty, fn, ret in entry_points(sources):
        L.append("| `%s` | %d | `%s` | `%s` | `%s` |" % (f, line, ty, fn, esc(ret.lstrip("-> ").strip()) or "()"))
    L.append("")
    L.append("## Counts")
    L.append("")
    roles = sorted({r["role"] for r in rows})
    L.append("| search | " + " | ".join(roles) + " | total |")
    L.append("|---|" + "---|" * (len(roles) + 1))
    for sid, _t, _h, _n in SEARCHES:
        mine = [r for r in rows if r["search"] == sid]
        L.append("| %s | " % sid + " | ".join(str(sum(1 for r in mine if r["role"] == ro)) for ro in roles) + " | %d |" % len(mine))
    L.append("")
    L.append("## Rules callers (the result can change dice or state)")
    L.append("")
    L.append("| file | line | function | search | entry point | BB2025 live | what it decides |")
    L.append("|---|---|---|---|---|---|---|")
    for r in rows:
        if r["role"] == "rules":
            L.append("| `%s` | %d | `%s` | %s | `%s` | %s | %s |" % (
                r["file"], r["line"], r["fn"], r["search"], r["name"], r["live"], esc(r["note"]) or "NOT DESCRIBED"))
    L.append("")
    L.append("## All callers")
    L.append("")
    L.append("| file | line | function | search | entry point | role | BB2025 live |")
    L.append("|---|---|---|---|---|---|---|")
    for r in rows:
        L.append("| `%s` | %d | `%s` | %s | `%s` | %s | %s |" % (
            r["file"], r["line"], r["fn"], r["search"], r["name"], r["role"], r["live"]))
    L.append("")
    L.append("## Same name, not a caller")
    L.append("")
    if local:
        L.append("| file | line | function | name | why |")
        L.append("|---|---|---|---|---|")
        for r in local:
            L.append("| `%s` | %d | `%s` | `%s` | %s |" % (r["file"], r["line"], r["fn"], r["name"], r["why"]))
    else:
        L.append("None.")
    L.append("")
    L.append("## Which search writes the routes of the decision records")
    L.append("")
    L.append("Search (b), `mde::find_routes`, through `mde::reach_of` (a `Reach` per square: the safest route and, when shorter, the shortest). "
             "The functions of `decision_record.rs` that take the result:")
    L.append("")
    for line in record_writer(sources):
        L.append("- " + line)
    L.append("")
    L.append("Callers of `reach_of` that hand the result to them:")
    L.append("")
    for r in rows:
        if r["name"] == "reach_of" and r["role"] != "search (internal call)":
            L.append("- `%s:%d` `%s` (%s)" % (r["file"], r["line"], r["fn"], r["role"]))
    L.append("")
    c_live = [r for r in rows if r["search"] == "c" and r["role"] not in ("test", "search (internal call)")]
    L.append("## Search (c) outside its tests")
    L.append("")
    if c_live:
        for r in c_live:
            L.append("- `%s:%d` `%s` (%s)" % (r["file"], r["line"], r["fn"], r["role"]))
    else:
        L.append("No caller: `path_probability::find_all_paths` is re-exported by `ffb-mechanics/src/mechanics/mod.rs` and called only by the tests in its own file.")
    L.append("")
    return "\n".join(L)


def main():
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    rows, local, sources = collect()
    text = render(rows, local, sources)
    if "--check" in sys.argv:
        try:
            with open(OUT, encoding="utf-8") as f:
                old = f.read()
        except FileNotFoundError:
            print("missing " + OUT)
            return 1
        bad = False
        if old != text:
            a, b = old.split("\n"), text.split("\n")
            sa, sb = set(a), set(b)
            for line in a:
                if line not in sb:
                    print("- " + line)
            for line in b:
                if line not in sa:
                    print("+ " + line)
            print("routes.md differs from the source")
            bad = True
        for r in rows:
            if r["role"] == "rules" and not r["note"]:
                print("RULES CALLER WITHOUT A NOTE %s:%d %s" % (r["file"], r["line"], r["fn"]))
                bad = True
        used = {(r["file"], r["fn"]) for r in rows}
        for k in NOTES:
            if k not in used:
                print("STALE NOTE %s %s" % k)
                bad = True
        if not bad:
            print("routes.md is up to date")
        return 1 if bad else 0
    os.makedirs(os.path.dirname(OUT), exist_ok=True)
    with open(OUT, "w", encoding="utf-8", newline="\n") as f:
        f.write(text)
    print("wrote %s: %d callers, %d same-name rows" % (OUT, len(rows), len(local)))
    return 0


if __name__ == "__main__":
    sys.exit(main())
