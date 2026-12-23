#!/usr/bin/env python3
"""FAST_CORE_SPEC backlog F2.6 -- inventory of the model state read and written on BB2025 live paths.

    python -I scripts/fast_inv_state.py            regenerate docs/fast/state.md
    python -I scripts/fast_inv_state.py --check    exit 1 (and print the changed rows) when the
                                                   checked-in table no longer matches the source

The table is produced from the Rust source by text analysis (no compiler). The method and its
limits are written into the generated file ("How this table is made" / "Parsing limits").

The first half of this file (masking, live-file selection, struct / impl / fn parsing, skill
tables) is also imported by scripts/fast_inv_hooks.py.
"""
import difflib
import re
import sys
from collections import defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CRATES = ROOT / "crates"
ENGINE = CRATES / "ffb-engine" / "src"
MECH = CRATES / "ffb-mechanics" / "src"
MODEL = CRATES / "ffb-model" / "src"
OUT = ROOT / "docs" / "fast" / "state.md"

IDENT = re.compile(r"[A-Za-z_][A-Za-z0-9_]*")


# ───────────────────────────── lexing helpers ─────────────────────────────

def mask(src):
    """Blank comments and the contents of string / char literals; offsets and newlines are kept."""
    out = list(src)
    n = len(src)

    def blank(a, b):
        for k in range(a, min(b, n)):
            if out[k] != "\n":
                out[k] = " "

    i = 0
    while i < n:
        c = src[i]
        if c == "/" and src.startswith("//", i):
            j = src.find("\n", i)
            j = n if j < 0 else j
            blank(i, j)
            i = j
        elif c == "/" and src.startswith("/*", i):
            depth, j = 1, i + 2
            while j < n and depth:
                if src.startswith("/*", j):
                    depth += 1
                    j += 2
                elif src.startswith("*/", j):
                    depth -= 1
                    j += 2
                else:
                    j += 1
            blank(i, j)
            i = j
        elif c == '"':
            j = i + 1
            while j < n and src[j] != '"':
                j += 2 if src[j] == "\\" else 1
            blank(i + 1, j)
            i = j + 1
        elif c == "r" and (i == 0 or not (src[i - 1].isalnum() or src[i - 1] == "_")) and re.match(r'r#*"', src[i:i + 10]):
            m = re.match(r'r(#*)"', src[i:i + 10])
            end = '"' + m.group(1)
            j = src.find(end, i + len(m.group(0)))
            j = n if j < 0 else j
            blank(i + len(m.group(0)), j)
            i = j + len(end)
        elif c == "'":
            m = re.match(r"'(\\.[^']*|[^\\'])'", src[i:i + 14])
            if m:
                blank(i + 1, i + len(m.group(0)) - 1)
                i += len(m.group(0))
            else:
                i += 1
        else:
            i += 1
    return "".join(out)


def match_fwd(text, i, o, c):
    """Index of the bracket closing the one at text[i]; len(text)-1 when unbalanced."""
    depth = 0
    n = len(text)
    while i < n:
        ch = text[i]
        if ch == o:
            depth += 1
        elif ch == c:
            depth -= 1
            if depth == 0:
                return i
        i += 1
    return n - 1


def match_back(text, i, o, c):
    """Index of the bracket opening the one closed at text[i]; 0 when unbalanced."""
    depth = 0
    while i >= 0:
        ch = text[i]
        if ch == c:
            depth += 1
        elif ch == o:
            depth -= 1
            if depth == 0:
                return i
        i -= 1
    return 0


CFG_TEST = re.compile(r"#\[cfg\((?:all\(\s*)?test\b[^\]]*\]")


def strip_tests(m):
    """Blank every item under #[cfg(test)] in masked text. Returns (text, names of `mod x;`)."""
    out = list(m)
    mods = []
    done_to = 0
    for mt in CFG_TEST.finditer(m):
        if mt.start() < done_to:
            continue
        i = mt.end()
        while True:
            while i < len(m) and m[i] in " \t\r\n":
                i += 1
            if m.startswith("#[", i):
                i = match_fwd(m, i + 1, "[", "]") + 1
            else:
                break
        j = i
        while j < len(m) and m[j] not in "{;":
            j += 1
        if j >= len(m):
            continue
        if m[j] == ";":
            mm = re.match(r"(?:pub(?:\([^)]*\))?\s+)?mod\s+(\w+)", m[i:j])
            if mm:
                mods.append(mm.group(1))
            end = j + 1
        else:
            end = match_fwd(m, j, "{", "}") + 1
        for k in range(mt.start(), end):
            if out[k] != "\n":
                out[k] = " "
        done_to = end
    return "".join(out), mods


def line_of(text, pos):
    return text.count("\n", 0, pos) + 1


class Src:
    """One source file: raw text, masked text without test items, impl and fn ranges."""

    def __init__(self, path):
        self.path = path
        self.rel = path.relative_to(CRATES).as_posix()
        self.raw = path.read_text(encoding="utf-8", errors="replace").replace("\r\n", "\n")
        self.code, self.test_mods = strip_tests(mask(self.raw))
        self._impls = None
        self._fns = None
        self._line_starts = None

    def line(self, pos):
        if self._line_starts is None:
            self._line_starts = [0] + [m.end() for m in re.finditer("\n", self.raw)]
        import bisect
        return bisect.bisect_right(self._line_starts, pos)

    def loc(self, pos):
        return "%s:%d" % (short(self.rel), self.line(pos))

    IMPL = re.compile(r"\bimpl\b(?:\s*<[^{;]*?>)?\s+(?:(!?[\w:]+)(?:<[^{;]*?>)?\s+for\s+)?&?\s*([\w:]+)")

    @property
    def impls(self):
        """[(start, end, type, trait or None)]"""
        if self._impls is None:
            res = []
            for m in self.IMPL.finditer(self.code):
                j = self.code.find("{", m.end())
                semi = self.code.find(";", m.end())
                if j < 0 or (0 <= semi < j):
                    continue
                end = match_fwd(self.code, j, "{", "}")
                res.append((j, end, m.group(2).split("::")[-1], m.group(1).split("::")[-1] if m.group(1) else None))
            self._impls = res
        return self._impls

    FN = re.compile(r"\bfn\s+(\w+)")

    @property
    def fns(self):
        """[(sig_start, body_start, body_end, name, owner type or None, trait or None, signature)]"""
        if self._fns is None:
            res = []
            for m in self.FN.finditer(self.code):
                p = self.code.find("(", m.end())
                if p < 0:
                    continue
                q = match_fwd(self.code, p, "(", ")")
                j = q
                while j < len(self.code) and self.code[j] not in "{;":
                    j += 1
                if j >= len(self.code) or self.code[j] == ";":
                    continue
                end = match_fwd(self.code, j, "{", "}")
                owner = trait = None
                for (a, b, t, tr) in self.impls:
                    if a < m.start() < b:
                        owner, trait = t, tr
                res.append((m.start(), j, end, m.group(1), owner, trait, self.code[m.start():j]))
            self._fns = res
        return self._fns

    def fn_at(self, pos):
        best = None
        for f in self.fns:
            if f[1] <= pos <= f[2] and (best is None or f[1] > best[1]):
                best = f
        return best

    def impl_at(self, pos):
        best = None
        for im in self.impls:
            if im[0] <= pos <= im[1] and (best is None or im[0] > best[0]):
                best = im
        return best


def short(rel):
    """crates/-relative path without the `/src` segment noise: ffb-engine/src/x -> engine/x."""
    return (rel.replace("ffb-engine/src/", "engine/")
            .replace("ffb-mechanics/src/", "mechanics/")
            .replace("ffb-model/src/", "model/"))


# ───────────────────────────── live files ─────────────────────────────

STEP_DIRS = ("bb2025", "mixed", "action", "phase", "game", "bb2016", "bb2020")


def bb2025_step_files():
    """Step files `make_step_for(id, Rules::Bb2025)` builds: {posix path under engine/src: [StepId]}.

    make_step_for falls through to make_step for BB2025 (its two edition blocks return early for
    BB2020 / BB2016 only), so the arms of make_step are resolved against its `use` lines."""
    drv = Src(ENGINE / "step" / "driver.rs")
    code = drv.code
    a = code.index("pub fn make_step(")
    body_s = code.index("{", a)
    body_e = match_fwd(code, body_s, "{", "}")
    body = code[body_s:body_e]
    globs = re.findall(r"use crate::step::([\w:]+)::\*;", body)
    explicit = {}
    for path, name in re.findall(r"use crate::step::([\w:]+)::(Step\w+);", body):
        explicit[name] = path
    all_steps = {}
    for p in sorted((ENGINE / "step").rglob("*.rs")):
        t = p.read_text(encoding="utf-8", errors="replace")
        for nm in re.findall(r"^impl(?:<[^>]*>)?\s+(?:[\w:]+::)?Step\s+for\s+(\w+)", t, re.M):
            all_steps.setdefault(nm, []).append(p.relative_to(ENGINE).as_posix())
    result = defaultdict(list)
    unresolved = []
    ms = code.index("match id", body_s)
    arms_s = code.index("{", ms)
    arms = code[arms_s + 1:match_fwd(code, arms_s, "{", "}")]
    for am in re.finditer(r"StepId::(\w+)\s*=>\s*(.*)", arms):
        sid, expr = am.group(1), am.group(2)
        full = re.search(r"crate::step::([\w:]+)::(Step\w+)", expr)
        modq = re.search(r"\b(step_\w+)::(Step\w+)", expr)
        bare = re.search(r"\b(Step[A-Z]\w+)::", expr) or re.search(r"\b(Step[A-Z]\w+)\b", expr)
        path = None
        if full:
            path = "step/" + full.group(1).replace("::", "/") + ".rs"
        elif modq:
            for g in globs:
                cand = "step/" + g.replace("::", "/") + "/" + modq.group(1) + ".rs"
                if (ENGINE / cand).exists():
                    path = cand
                    break
        elif bare:
            name = bare.group(1)
            if name in explicit:
                path = "step/" + explicit[name].replace("::", "/") + ".rs"
            else:
                for g in globs:
                    d = "step/" + g.replace("::", "/") + "/"
                    hit = [f for f in all_steps.get(name, []) if f.startswith(d) and "/" not in f[len(d):]]
                    if hit:
                        path = hit[0]
                        break
        if path and (ENGINE / path).exists():
            result[path].append(sid)
        elif "NoOpStep" not in expr:
            unresolved.append(sid)
    return dict(result), all_steps, unresolved


_LIVE_CACHE = {}


def live_sources():
    """All Src objects of live code, with .zone set. Cached."""
    if "v" in _LIVE_CACHE:
        return _LIVE_CACHE["v"]
    step_live, all_steps, unresolved = bb2025_step_files()
    step_files_all = set()
    for files in all_steps.values():
        step_files_all.update(files)
    srcs = []
    excluded_steps = []
    routed_edition_steps = []
    for base in (ENGINE, MECH, MODEL):
        files = sorted(base.rglob("*.rs"))
        test_mod_paths = set()
        objs = {}
        for p in files:
            rel = p.relative_to(base).as_posix()
            parts = rel.split("/")
            if any(x in ("tests", "testdata", "java_defects") for x in parts) or parts[-1] in ("tests.rs",) or parts[-1].endswith("_tests.rs"):
                continue
            in_edition_dir = any(x in ("bb2016", "bb2020") for x in parts)
            if base == ENGINE and rel in step_files_all and parts[0] == "step" and rel != "step/driver.rs":
                if rel not in step_live:
                    if not in_edition_dir:
                        excluded_steps.append(rel)
                    continue
                if in_edition_dir:
                    routed_edition_steps.append(rel)
            elif in_edition_dir:
                continue
            s = Src(p)
            objs[rel] = s
            for mname in s.test_mods:
                d = p.parent if p.name in ("mod.rs", "lib.rs") else p.parent / p.stem
                test_mod_paths.add((d / (mname + ".rs")).as_posix())
                test_mod_paths.add((d / mname).as_posix() + "/")
        for rel, s in objs.items():
            ap = s.path.as_posix()
            if ap in test_mod_paths or any(ap.startswith(t) for t in test_mod_paths if t.endswith("/")):
                continue
            s.zone = zone_of(base, rel)
            srcs.append(s)
    info = {"step_live": step_live, "excluded_steps": sorted(excluded_steps),
            "routed_edition_steps": sorted(routed_edition_steps), "unresolved": unresolved}
    _LIVE_CACHE["v"] = (srcs, info)
    return _LIVE_CACHE["v"]


SRV_ENGINE = re.compile(r"^(marking/|server_|replay_|talk\.rs|game_log\.rs|i_server|i_game_id|session_mode|server_mode|"
                        r"id_generator|game_engine\.rs|util/util_server_db|util/util_server_timer|game_start_mode|"
                        r"step/step_json\.rs|step/step_factory\.rs|factory/)")
SRV_MODEL = re.compile(r"^(model/change/|model/sketch/|json/|xml/|report/|dialog/|marking/|events/|prompts/|factory/|"
                       r"model/game_list|model/team_list|model/chat|model/client)")


def zone_of(base, rel):
    if base == ENGINE:
        if rel.startswith("agent/"):
            return "agent"
        if SRV_ENGINE.match(rel):
            return "srv"
        return "rules"
    if base == MECH:
        return "rules"
    if rel == "util/state_hash.rs":
        return "hash"
    if SRV_MODEL.match(rel):
        return "srv"
    return "model"


# ───────────────────────────── struct parsing ─────────────────────────────

def parse_structs(src):
    """{name: [(field, type, doc, pos)]} for every `struct X { named fields }` in a Src (non-test)."""
    res = {}
    for m in re.finditer(r"\bstruct\s+(\w+)\s*(?:<[^{;(]*>)?\s*(?:where[^{;]*)?\{", src.code):
        s = m.end() - 1
        e = match_fwd(src.code, s, "{", "}")
        fields = []
        depth = 0
        seg_start = s + 1
        i = s + 1
        segs = []
        while i < e:
            ch = src.code[i]
            if ch in "<([{":
                depth += 1
            elif ch in ">)]}":
                if not (ch == ">" and src.code[i - 1] == "-"):
                    depth -= 1
            elif ch == "," and depth == 0:
                segs.append((seg_start, i))
                seg_start = i + 1
            i += 1
        segs.append((seg_start, e))
        for (a, b) in segs:
            seg = src.code[a:b]
            fm = re.search(r"(?:^|\s)(?:pub(?:\([^)]*\))?\s+)?(\w+)\s*:\s*(.+)$", re.sub(r"#\[[^\]]*\]", " ", seg).strip(), re.S)
            if not fm:
                continue
            name = fm.group(1)
            typ = " ".join(fm.group(2).split())
            raw = src.raw[a:b]
            doc_lines = [ln.strip()[3:].strip() for ln in raw.split("\n") if ln.strip().startswith("///")]
            pos = a + seg.find(name)
            fields.append((name, typ, " ".join(doc_lines), pos))
        if fields:
            res[m.group(1)] = fields
    return res


def first_sentence(doc, cap=170):
    doc = doc.strip()
    if not doc:
        return ""
    m = re.search(r"(?<=[^.\s][.!?])\s+(?=[A-Z`(\[])", doc)
    s = doc[:m.start()] if m else doc
    if len(s) > cap:
        s = s[:cap - 1].rstrip() + "…"
    return s


def md(s):
    return s.replace("|", "\\|").replace("\n", " ")


# ───────────────────────────── skill tables (shared with fast_inv_hooks) ─────────────────────────────

def bb2025_skills():
    """[(SkillId variant, Java name)] from RULESET_SKILL_NAMES, in file order, plus upstream extras."""
    t = (MODEL / "factory" / "ruleset_skill_names.rs").read_text(encoding="utf-8")
    a = re.search(r"\b(?:const|static)\s+RULESET_SKILL_NAMES\b", t).start()
    b = t.index("];", a)
    base = [(sid, name.replace('\\"', '"')) for name, sid in
            re.findall(r'\(Rules::Bb2025,\s*"((?:[^"\\]|\\.)*)",\s*SkillId::(\w+)\)', t[a:b])]
    t2 = (MODEL / "factory" / "skill_factory.rs").read_text(encoding="utf-8")
    ups = []
    um = re.search(r"\b(?:const|static)\s+UPSTREAM_SKILL_NAMES\b", t2)
    if um:
        a = um.start()
        b = t2.index("];", a)
        ups = [(sid, name) for name, sid in
               re.findall(r'\(Rules::Bb2025,\s*"((?:[^"\\]|\\.)*)",\s*SkillId::(\w+)\s*,', t2[a:b])]
    return base, ups


def bb2025_usage_types():
    """{SkillId: usage type} as usage_type_for(Bb2025) resolves it."""
    t = (MODEL / "factory" / "ruleset_skill_names.rs").read_text(encoding="utf-8")
    table = dict(re.findall(r"\(Rules::Bb2025,\s*SkillId::(\w+),\s*SkillUsageType::(\w+)\)", t))
    s = Src(MODEL / "enums" / "skill_id.rs")
    f = [x for x in s.fns if x[3] == "usage_type"][0]
    body = s.code[f[1]:f[2]]
    fallback = {}
    for arm in re.finditer(r"((?:SkillId::\w+\s*\|?\s*)+)=>\s*(\w+)", body):
        for sid in re.findall(r"SkillId::(\w+)", arm.group(1)):
            fallback[sid] = arm.group(2)

    def usage(sid):
        return table.get(sid) or fallback.get(sid, "Regular")
    return usage


def named_properties():
    """{CONST_NAME: "javaName"}"""
    res = {}
    for p in sorted((MODEL / "model" / "property").rglob("*.rs")):
        t = p.read_text(encoding="utf-8")
        for k, v in re.findall(r'pub const (\w+): &(?:\'static )?str = "([^"]+)";', t):
            res[k] = v
    return res


def bb2025_properties():
    """{SkillId: [property]} as properties_for(Bb2025) resolves it (edition arm, else properties())."""
    s = Src(MODEL / "enums" / "skill_id.rs")

    def arms(fn_name):
        f = [x for x in s.fns if x[3] == fn_name][0]
        a, b = f[1], f[2]
        out = []
        for m in re.finditer(r"=>\s*&\[", s.code[a:b]):
            arrow = a + m.start()
            lb = a + m.end() - 1
            rb = match_fwd(s.code, lb, "[", "]")
            k = arrow - 1
            while k > a and s.code[k] in " \t\r\n":
                k -= 1
            if s.code[k] == ")":
                ps = match_back(s.code, k, "(", ")")      # a tuple pattern: (SkillId::X, Rules::A | Rules::B)
            else:
                ps = arrow
                while ps > a and s.code[ps - 1] not in ",{}":
                    ps -= 1
            pat = s.code[ps:arrow]
            props = re.findall(r'"([^"]+)"', s.raw[lb:rb])
            out.append((pat, props))
        return out

    edition = {}
    for pat, props in arms("properties_for"):
        if "Bb2025" not in pat:
            continue
        for sid in re.findall(r"SkillId::(\w+)", pat):
            edition[sid] = props
    union = {}
    for pat, props in arms("properties"):
        for sid in re.findall(r"SkillId::(\w+)", pat):
            union[sid] = props

    def props(sid):
        if sid in edition:
            return edition[sid]
        return union.get(sid, [])
    return props


# ───────────────────────────── the state inventory ─────────────────────────────

INVENTORIED = ["Game", "FieldModel", "Player", "Team", "TurnData", "ActingPlayer", "GameResult", "TeamResult",
               "PlayerResult", "InducementSet", "Inducement", "PrayerState", "TargetSelectionState",
               "BlitzTurnState", "ZappedPlayer", "CarriedPlayer", "PushbackSquare", "MoveSquare"]

MUT_METHODS = set("""insert push push_str clear remove retain extend take entry get_mut iter_mut values_mut as_mut
as_deref_mut truncate drain sort sort_by sort_by_key sort_unstable sort_unstable_by sort_unstable_by_key pop append
get_or_insert get_or_insert_with replace dedup dedup_by_key swap_remove resize reverse push_back push_front pop_front
pop_back extend_from_slice split_off retain_mut swap fill or_insert or_insert_with or_default last_mut first_mut
shuffle borrow_mut add set reset""".split())
MUT_PREFIX = re.compile(r"^(set|add|remove|clear|push|insert|reset|take|apply|update|mark|inc|dec|increment|decrement|"
                        r"use|replace|restore|activate|deactivate|select|deselect|register|observe|record|commit|"
                        r"shuffle|next)_")
PASS_BACK = set("unwrap expect as_ref as_mut as_deref as_deref_mut unwrap_or_default borrow borrow_mut clone cloned "
                "copied iter iter_mut values values_mut first last get get_mut next".split())
PASS_FWD = {"unwrap", "expect"}
STD_COMMON = set("""new default clone clear get len is_empty iter insert remove contains push set add name id eq fmt
reset update init from into to_string as_str hash cmp partial_cmp next map filter find any all count take""".split())
ASSIGN = re.compile(r"=(?![=>])|\+=|-=|\*=|/=|%=|\|=|&=(?!&)|\^=|<<=|>>=")
SER_FNS = re.compile(r"^(to_json\w*|init_from\w*|from_json\w*|\w*_xml_\w*|\w*xml\w*|fmt)$")
IDENT_HINT = {"game": "Game", "g": "Game", "fm": "FieldModel", "field_model": "FieldModel",
              "ap": "ActingPlayer", "acting": "ActingPlayer", "acting_player": "ActingPlayer",
              "td": "TurnData", "turn_data": "TurnData", "team": "Team",
              "player": "Player", "p": "Player", "attacker": "Player", "defender": "Player",
              "thrower": "Player", "catcher": "Player"}
# closure parameters of state_hash.rs that no annotation types
HASH_HINT = {"r": "PlayerResult", "tr": "TeamResult", "set": "InducementSet", "i": "Inducement",
             "m": "MoveSquare", "td": "TurnData", "ap": "ActingPlayer", "fm": "FieldModel", "p": "Player",
             "player": "Player"}
PREGAME = re.compile(r"(step/game/start/|step/mixed/start/|step/bb2025/start/step_buy_inducements|"
                     r"step/phase/inducement/step_riotous_rookies|step/phase/kickoff/step_coin_choice|"
                     r"step/phase/kickoff/step_receive_choice|util/util_server_start_game|util/util_server_setup)")
DISPLAY_NAME = re.compile(r"(sound|animation|dialog|marker|decoration|bloodspot|track_number|debug|"
                          r"_update_pending$|_create_pending$|_mapping_pending$|"
                          r"turn_time|game_time|fumbbl|^url_|icon|portrait|logo|^scheduled$|^started$|^finished$|"
                          r"admin_mode|^testing$|report_list|range_ruler|waiting_for_opponent|^inside_|_map$|"
                          r"_null$|^command_|unknown_skill_slots|^injury_current$|^current_skill_value$)")
DISPLAY_DOC = re.compile(r"(Not game state|Not state\b|not state\b|Client-side display|for the client|"
                         r"carried for the Java JSON|carried for the replay JSON|\(transient\))")


def is_ident(c):
    return c.isalnum() or c == "_"


class Inventory:
    def __init__(self):
        self.srcs, self.info = live_sources()
        self.by_rel = {s.rel: s for s in self.srcs}
        self.struct_fields = {}       # inventoried struct -> [(field, type, doc)]
        self.struct_file = {}
        self.all_field_owners = defaultdict(set)   # field name -> {struct}
        for s in self.srcs:
            for name, fields in parse_structs(s).items():
                for (f, t, d, _pos) in fields:
                    self.all_field_owners[f].add(name)
                if name in INVENTORIED and s.rel.startswith("ffb-model/") and name not in self.struct_fields:
                    self.struct_fields[name] = [(f, t, d) for (f, t, d, _p) in fields]
                    self.struct_file[name] = s.rel
        self.inv = [n for n in INVENTORIED if n in self.struct_fields]
        self.field_set = {(S, f) for S in self.inv for (f, _t, _d) in self.struct_fields[S]}
        self.field_names = {f for (_S, f) in self.field_set}
        self.field_type = {(S, f): t for S in self.inv for (f, t, _d) in self.struct_fields[S]}
        inv_re = re.compile(r"\b(" + "|".join(self.inv) + r")\b")
        self.inv_re = inv_re
        # holder field name -> struct (when every inventoried owner of that name agrees)
        holder = defaultdict(set)
        for (S, f) in self.field_set:
            found = set(inv_re.findall(self.field_type[(S, f)]))
            holder[f].add(tuple(sorted(found)))
        self.holder = {f: v[0] for f, vs in holder.items() for v in [list(vs)[0]] if len(vs) == 1 and len(v) == 1}
        # methods of inventoried structs, and all method owners by name
        self.methods = {}             # (S, name) -> (src, body_start, body_end, sig)
        self.method_owners = defaultdict(set)
        self.callret = defaultdict(set)
        for s in self.srcs:
            for (sig_s, bs, be, name, owner, trait, sig) in s.fns:
                if owner is None:
                    continue
                self.method_owners[name].add(owner)
                if owner in self.inv and trait not in ("IXmlReadable", "Serialize", "Deserialize"):
                    if SER_FNS.match(name):
                        continue
                    self.methods.setdefault((owner, name), (s, bs, be, sig))
                    ret = sig.split("->", 1)[1] if "->" in sig else ""
                    found = set(inv_re.findall(ret))
                    if "Self" in re.findall(r"\bSelf\b", ret):
                        found.add(owner)
                    self.callret[name].add(tuple(sorted(found)))
        self.callret = {k: list(v)[0][0] for k, v in self.callret.items() if len(v) == 1 and len(list(v)[0]) == 1}
        self.method_names = {m for (_S, m) in self.methods}
        self._locals_cache = {}
        self.effects = self._method_effects()

    # ── receiver resolution ──

    def locals_for(self, src, fn):
        key = (src.rel, fn[0] if fn else -1)
        if key in self._locals_cache:
            return self._locals_cache[key]
        res = {}
        bad = set()

        def put(var, S):
            if var in res and res[var] != S:
                bad.add(var)
            res[var] = S

        if fn:
            text = src.code[fn[0]:fn[2]]
            base = fn[0]
        else:
            text, base = "", 0
        names = "|".join(self.inv)
        for m in re.finditer(r"\b(\w+)\s*:\s*(?:Option<\s*)?&?\s*(?:'\w+\s+)?(?:mut\s+)?(?:\w+::)*(" + names + r")\b(?!::)", text):
            put(m.group(1), m.group(2))
        for m in re.finditer(r"\blet\s+(?:Some\(\s*)?(?:mut\s+)?(\w+)\s*\)?\s*(?::[^=;]+)?=\s*([^;{]+?)\s*(?:;|\{|\belse\b)", text):
            var, expr = m.group(1), m.group(2).rstrip()
            expr = re.sub(r"(\.(clone|as_mut|as_ref|unwrap|as_deref)\(\)|\?)+$", "", expr)
            if not expr or var in ("_",):
                continue
            end = base + m.start(2) + len(expr)
            S = self.resolve_end(src, end, None, {})
            if S:
                put(var, S)
        for b in bad:
            res[b] = None
        self._locals_cache[key] = res
        return res

    def resolve_end(self, src, i, impl_type, local, depth=0):
        """Struct of the expression whose last character is just before index i (None = unknown)."""
        text = src.code
        if depth > 6:
            return None
        j = i - 1
        while j >= 0 and text[j] in " \t\r\n":
            j -= 1
        if j < 0:
            return None
        c = text[j]
        if c == "?":
            return self.resolve_end(src, j, impl_type, local, depth + 1)
        if c == ")":
            o = match_back(text, j, "(", ")")
            s = o
            while s > 0 and is_ident(text[s - 1]):
                s -= 1
            name = text[s:o]
            if not name:
                return None
            k = s - 1
            while k >= 0 and text[k] in " \t\r\n":
                k -= 1
            if name in PASS_BACK and k >= 0 and text[k] == ".":
                return self.resolve_end(src, k, impl_type, local, depth + 1)
            return self.callret.get(name)
        if c == "]":
            o = match_back(text, j, "[", "]")
            return self.resolve_end(src, o, impl_type, local, depth + 1)
        if is_ident(c):
            s = j
            while s > 0 and is_ident(text[s - 1]):
                s -= 1
            name = text[s:j + 1]
            if name == "self":
                return impl_type
            if name in local:
                return local[name]
            if name in self.holder:
                return self.holder[name]
            if src.zone == "hash" and name in HASH_HINT:
                return HASH_HINT[name]
            return IDENT_HINT.get(name)
        return None

    @staticmethod
    def expr_start(text, i):
        j = i
        while True:
            k = j - 1
            while k >= 0 and text[k] in " \t\r\n":
                k -= 1
            if k < 0:
                return 0
            c = text[k]
            if c == "?":
                j = k
                continue
            if c in ")]":
                o = match_back(text, k, "(" if c == ")" else "[", c)
                s = o
                while s > 0 and is_ident(text[s - 1]):
                    s -= 1
                j = s
            elif is_ident(c):
                s = k
                while s > 0 and is_ident(text[s - 1]):
                    s -= 1
                j = s
            else:
                return j
            k = j - 1
            while k >= 0 and text[k] in " \t\r\n":
                k -= 1
            if k >= 0 and text[k] == "." and not (k >= 1 and text[k - 1] == "."):
                j = k
                continue
            if k >= 1 and text[k - 1:k + 1] == "::":
                j = k - 1
                continue
            return j

    def forward(self, text, e):
        """What happens to the place expression that ends at index e: write / path / plain / read."""
        i = e
        n = len(text)
        while True:
            while i < n and text[i] in " \t\r\n":
                i += 1
            if i >= n:
                return "read"
            c = text[i]
            if c == "?":
                i += 1
                continue
            if c == "[":
                i = match_fwd(text, i, "[", "]") + 1
                continue
            if c == "." and not text.startswith("..", i):
                m = IDENT.match(text, i + 1)
                if not m:
                    d = re.compile(r"\d+").match(text, i + 1)
                    if d:
                        i = d.end()
                        continue
                    return "read"
                name = m.group(0)
                k = m.end()
                kk = k
                while kk < n and text[kk] in " \t":
                    kk += 1
                if text.startswith("(", kk) or text.startswith("::<", kk):
                    if name in MUT_METHODS or MUT_PREFIX.match(name):
                        return "write"
                    if name in PASS_FWD:
                        p = text.find("(", kk)
                        i = match_fwd(text, p, "(", ")") + 1
                        continue
                    return "read"
                if name in self.field_names:
                    return "path"
                i = k
                continue
            if ASSIGN.match(text, i):
                return "write"
            return "plain"

    # ── site scanning ──

    SITE = re.compile(r"\.\s*([a-z_][a-z0-9_]*)\b")

    def sites(self, src, a, b):
        """Yield (pos, kind, struct or None, name, rw) for field and method sites in src.code[a:b].
        kind: 'field' | 'call'. struct None = receiver unresolved (shared name)."""
        text = src.code
        for m in self.SITE.finditer(text, a, b):
            name = m.group(1)
            is_field_name = name in self.field_names
            is_method_name = name in self.method_names
            if not (is_field_name or is_method_name):
                continue
            dot = m.start()
            if dot > 0 and text[dot - 1] == ".":
                continue
            e = m.end()
            kk = e
            while kk < len(text) and text[kk] in " \t":
                kk += 1
            is_call = text.startswith("(", kk) or text.startswith("::<", kk)
            fn = src.fn_at(dot)
            im = src.impl_at(dot)
            impl_type = im[2] if im else None
            local = self.locals_for(src, fn)
            recv = self.resolve_end(src, dot, impl_type, local)
            if is_call:
                if not is_method_name:
                    continue
                if recv and (recv, name) in self.methods:
                    yield (dot, "call", recv, name, None)
                elif recv is None and name not in STD_COMMON:
                    owners = self.method_owners[name]
                    if len(owners) == 1 and list(owners)[0] in self.inv and (list(owners)[0], name) in self.methods:
                        yield (dot, "call", list(owners)[0], name, None)
                continue
            if not is_field_name:
                continue
            fw = self.forward(text, e)
            if fw == "plain":
                st = self.expr_start(text, dot)
                pre = text[max(0, st - 8):st].rstrip()
                rw = "W" if pre.endswith("&mut") else "R"
            elif fw == "write":
                rw = "W"
            else:
                rw = "R"
            if recv and (recv, name) in self.field_set:
                yield (dot, "field", recv, name, rw)
            else:
                owners = self.all_field_owners[name]
                inv_owners = [S for S in self.inv if (S, name) in self.field_set]
                if recv is None and len(owners) == 1 and len(inv_owners) == 1:
                    yield (dot, "field", inv_owners[0], name, rw)
                elif recv is None or recv not in self.inv or True:
                    yield (dot, "field", None, name, rw)

    def _method_effects(self):
        """(S, method) -> set of (S2, field, 'R'|'W') reached directly or through other methods."""
        direct = {}
        calls = {}
        for key, (src, bs, be, sig) in self.methods.items():
            S = key[0]
            eff = set()
            cl = set()
            for (pos, kind, T, name, rw) in self.sites(src, bs, be):
                if kind == "field" and T:
                    eff.add((T, name, rw))
                elif kind == "call":
                    cl.add((T, name))
            if re.search(r"\*\s*self\s*=(?!=)", src.code[bs:be]):
                for (f, _t, _d) in self.struct_fields[S]:
                    eff.add((S, f, "W"))
            direct[key] = eff
            calls[key] = cl
        changed = True
        while changed:
            changed = False
            for key in direct:
                for c in calls[key]:
                    add = direct.get(c, set()) - direct[key]
                    if add:
                        direct[key] |= add
                        changed = True
        return direct

    # ── counting ──

    def count(self):
        """counts[(S, f)][zone][rw] = set of site locations; shared[name][zone][rw] likewise."""
        counts = defaultdict(lambda: defaultdict(lambda: defaultdict(set)))
        shared = defaultdict(lambda: defaultdict(lambda: defaultdict(set)))
        pregame_only = defaultdict(lambda: True)     # (S,f) -> every non-definition write is pregame
        has_write = defaultdict(bool)
        whole = defaultdict(list)
        hashcov = defaultdict(set)
        defs = defaultdict(lambda: defaultdict(int))
        self.defs = defs
        self.weak_write = defaultdict(bool)
        self.weak_live_write = defaultdict(bool)
        method_ranges = defaultdict(list)
        for (S, mname), (src, bs, be, _sig) in self.methods.items():
            method_ranges[src.rel].append((bs, be, S))
        for src in self.srcs:
            zone = src.zone
            ser = [(f[1], f[2]) for f in src.fns if SER_FNS.match(f[3])]
            ser += [(a, b) for (a, b, _t, tr) in src.impls if tr in ("IXmlReadable",)]
            for (pos, kind, T, name, rw) in self.sites(src, 0, len(src.code)):
                if any(a <= pos <= b for (a, b) in ser):
                    continue
                loc = src.loc(pos)
                in_own_method = any(a <= pos <= b for (a, b, _S) in method_ranges.get(src.rel, ()))
                if zone == "hash":
                    if kind == "field":
                        if T:
                            hashcov[(T, name)].add(src.line(pos))
                        else:
                            for S in self.inv:
                                if (S, name) in self.field_set:
                                    hashcov[(S, name)].add(-src.line(pos))
                    else:
                        for (S2, f2, _rw2) in self.effects.get((T, name), ()):
                            hashcov[(S2, f2)].add(src.line(pos))
                    continue
                if in_own_method and zone == "model":
                    # the body of an accessor: its call sites are the sites, not its definition
                    if kind == "field" and T:
                        defs[(T, name)][rw] += 1
                    continue
                if kind == "field":
                    if T:
                        counts[(T, name)][zone][rw].add(loc)
                        if rw == "W":
                            self._note_write((T, name), src, in_own_method, pregame_only, has_write)
                            t = self.field_type[(T, name)]
                            tm = re.fullmatch(r"(?:Option<)?(?:[\w]+::)*(\w+)>?", t)
                            if tm and tm.group(1) in self.inv and zone in ("rules", "model") \
                                    and re.match(r"\.\s*" + name + r"\s*=(?!=)", src.code[pos:pos + len(name) + 40]):
                                whole[tm.group(1)].append(loc)
                    else:
                        shared[name][zone][rw].add(loc)
                        if rw == "W":
                            for S in self.inv:
                                if (S, name) in self.field_set:
                                    self._note_write((S, name), src, in_own_method, pregame_only, has_write, weak=True)
                else:
                    for (S2, f2, rw2) in self.effects.get((T, name), ()):
                        counts[(S2, f2)][zone][rw2].add(loc)
                        if rw2 == "W":
                            self._note_write((S2, f2), src, in_own_method, pregame_only, has_write)
        self.counts, self.shared, self.pregame_only, self.has_write = counts, shared, pregame_only, has_write
        self.whole, self.hashcov = whole, hashcov

    def _note_write(self, key, src, in_own_method, pregame_only, has_write, weak=False):
        if in_own_method and src.zone == "model":
            return          # the definition of an accessor; its call sites are what counts
        if src.zone in ("srv", "agent"):
            return
        if weak:
            # a write through an untyped receiver: only used for fields with no typed site at all
            self.weak_write[key] = True
            if not PREGAME.search(src.rel):
                self.weak_live_write[key] = True
            return
        has_write[key] = True
        if not PREGAME.search(src.rel):
            pregame_only[key] = False


EXPLICIT = {
    # (struct, field): (class, reason) -- hand decisions where the automatic rule is wrong, each one
    # checked against the source.
    ("Game", "command_from_home"): ("rules state", "input of the command being handled: set by ffb-server "
                                    "(not scanned), read by StepPenaltyShootout"),
    ("Game", "rules"): ("static per match", "set when the game is built"),
    ("Game", "step_sound"): ("display/server only", "written by steps, taken by the driver for the client sync"),
    ("Game", "step_animation"): ("display/server only", "written by steps, taken by the driver for the client sync"),
    ("Game", "debug_lines"): ("display/server only", "server debug log; the one read is the driver's"),
    ("Game", "report_list"): ("display/server only", "report stream: written by rules, read only by the driver; "
                              "the parity suites compare it"),
}


# structs that live inside a rules-state holder and are built anew by struct literal during play
VALUE_STRUCTS = {"CarriedPlayer", "PushbackSquare", "MoveSquare", "TargetSelectionState", "BlitzTurnState"}


def n(counts, zone, rw):
    return len(counts[zone][rw]) if zone in counts and rw in counts[zone] else 0


def cell(own, sh):
    if sh:
        return "%d+%d?" % (own, sh)
    return str(own)


def unbounded(t):
    return bool(re.search(r"\b(Vec|HashMap|HashSet|BTreeMap|BTreeSet|String|VecDeque|PlayerId|ReportList)\b", t))


def classify(inv, S, f, t, doc):
    c = inv.counts.get((S, f), {})
    sh = inv.shared.get(f, {})
    shared_name = len(inv.all_field_owners[f]) > 1
    r_rules, r_model, r_agent = n(c, "rules", "R"), n(c, "model", "R"), n(c, "agent", "R")
    w_rules, w_model = n(c, "rules", "W"), n(c, "model", "W")
    s_r = n(sh, "rules", "R") + n(sh, "model", "R") if shared_name else 0
    s_ra = n(sh, "agent", "R") if shared_name else 0
    notes = []
    if (S, f) in EXPLICIT:
        cls, why = EXPLICIT[(S, f)]
        return cls, [why]
    reads = r_rules + r_model
    disp_name = bool(DISPLAY_NAME.search(f))
    disp = disp_name or (reads == 0 and bool(DISPLAY_DOC.search(doc)))
    if t in inv.inv or (inv.holder.get(f) and inv.inv_re.search(t)):
        notes.append("container of " + (inv.inv_re.search(t).group(1)))
        if reads + s_r + r_agent:
            return "rules state", notes
    if disp and reads == 0:
        return "display/server only", notes
    if reads + s_r == 0:
        if r_agent + s_ra:
            notes.append("agent reads only")
        return "never read on a live path", notes
    if reads == 0 and s_r:
        notes.append("only shared-name sites: verify")
    if disp_name:
        notes.append("display-like name, yet read by rules code")
    own_sites = sum(len(v) for z in c.values() for v in z.values())
    if own_sites == 0:
        written, live_written = inv.weak_write[(S, f)], inv.weak_live_write[(S, f)]
    else:
        written, live_written = inv.has_write[(S, f)], inv.has_write[(S, f)] and not inv.pregame_only[(S, f)]
    if not written:
        if S in VALUE_STRUCTS:
            notes.append("written only where the value is built (struct literal)")
            return "rules state", notes
        notes.append("no write site in the scanned code")
        return "static per match", notes
    if not live_written:
        return "static per match", notes
    return "rules state", notes


def build():
    inv = Inventory()
    inv.count()
    usage = bb2025_usage_types()
    props = bb2025_properties()
    named = named_properties()
    base_skills, upstream = bb2025_skills()
    L = []
    w = L.append
    w("# Fast core inventory F2.6: state read and written (BB2025 live paths)")
    w("")
    w("Generated by `python -I scripts/fast_inv_state.py`; do not edit by hand. `--check` exits non-zero when")
    w("the source no longer produces this text and prints the rows that changed.")
    w("")
    w("## How this table is made")
    w("")
    w("- **Scanned code.** `ffb-engine/src`, `ffb-mechanics/src` and `ffb-model/src`, without directories named")
    w("  `bb2016/` or `bb2020/`, without `#[cfg(test)]` items, test files and `java_defects/`. A step file")
    w("  (one with `impl Step for`) counts only when `make_step_for(id, Rules::Bb2025)` builds its struct;")
    w("  %d step files outside the edition directories are therefore left out, and %d step files inside" % (
        len(inv.info["excluded_steps"]), len(inv.info["routed_edition_steps"])))
    w("  `bb2016/` / `bb2020/` are counted because the BB2025 dispatch builds them (listed at the end).")
    w("- **Zones.** *rules* = engine (without `agent/`, the server / replay / marking files) plus mechanics;")
    w("  *agent* = `ffb-engine/src/agent/`; *model* = `ffb-model/src` without JSON / XML / report / dialog /")
    w("  model-change code; *srv* = the rest (server, replay, client sync, serialisation). `to_json*`,")
    w("  `init_from*`, XML handlers and `fmt` bodies are not counted anywhere. The bodies of the inventoried")
    w("  structs' own methods are not counted either: a method is counted where it is called.")
    w("- **A site** is one textual place: a `.field` access, or a call of a method of an inventoried struct")
    w("  whose body (directly or through other such methods) reads or writes the field. A site is a *write*")
    w("  when the place is assigned (`=`, `+=`, ...), mutably borrowed (`&mut x.f`), or receives a mutating")
    w("  method (`insert`, `push`, `clear`, `retain`, `take`, `get_mut`, `iter_mut`, `set_*`, `add_*`, ...).")
    w("- **Receiver typing.** The struct a `.field` belongs to is taken from `self` inside an `impl`, from")
    w("  typed parameters and simple `let` bindings of the enclosing function, from the holder field before")
    w("  it (`game.turn_data_home.rerolls`), from the return type of a model method (`game.player(id)`), or")
    w("  from conventional variable names (`game`, `fm`, `td`, `p`, `player`, ...). Sites whose receiver")
    w("  could not be typed and whose field name is declared by more than one struct are *shared*: they are")
    w("  shown as `own+shared?` on every inventoried struct that has a field of that name.")
    w("- **Columns.** `R` / `W` = read / write sites. `hash` = the canonical state string")
    w("  (`util/state_hash.rs` `state_string`) reads the field (`n` = by a shared name only). Flags: `U` =")
    w("  unbounded type (`Vec`, map, set, `String`), `B` = the doc comment calls it a Rust-only bridge flag,")
    w("  `N` = field name also declared by other structs (ambiguity).")
    w("- **Class.** *display/server only*: display-like name or doc and no read in rules or model code.")
    w("  *never read on a live path*: no read site in rules, model or agent code. *static per match*: read,")
    w("  and every write site (accessor definitions aside) lies in a pre-kick-off file (start-of-game steps,")
    w("  inducement purchase, coin toss) or there is none. *rules state*: everything else.")
    w("")

    rows_by_struct = {}
    summary = defaultdict(lambda: defaultdict(int))
    not_covered = []
    unbounded_rules = []
    bridge = []
    for S in inv.inv:
        rows = []
        for (f, t, doc) in inv.struct_fields[S]:
            c = inv.counts.get((S, f), {})
            shared_name = len(inv.all_field_owners[f]) > 1
            sh = inv.shared.get(f, {}) if shared_name else {}
            cls, notes = classify(inv, S, f, t, doc)
            hc = inv.hashcov.get((S, f), set())
            if any(x > 0 for x in hc):
                hcell = "yes"
            elif hc:
                hcell = "n"
            else:
                hcell = "-"
            flags = ""
            if unbounded(t):
                flags += "U"
            if re.search(r"Rust-only|no Java field", doc):
                flags += "B"
                bridge.append((S, f, cls, n(c, "rules", "R"), n(c, "rules", "W")))
            if shared_name:
                flags += "N"
            summary[S][cls] += 1
            container = any(x.startswith("container of") for x in notes)
            if cls in ("rules state", "static per match") and hcell != "yes" and not container:
                not_covered.append((S, f, t, cls, hcell))
            if cls == "rules state" and unbounded(t) and not container:
                unbounded_rules.append((S, f, t))
            rows.append("| `%s` | `%s` | %s | %s | %s | %s | %s | %s | %s | %s | %s | %s |" % (
                f, md(t), md(first_sentence(doc)),
                cell(n(c, "rules", "R"), n(sh, "rules", "R")), cell(n(c, "rules", "W"), n(sh, "rules", "W")),
                cell(n(c, "agent", "R"), n(sh, "agent", "R")),
                cell(n(c, "model", "R"), n(sh, "model", "R")), cell(n(c, "model", "W"), n(sh, "model", "W")),
                "%s/%s" % (cell(n(c, "srv", "R"), n(sh, "srv", "R")), cell(n(c, "srv", "W"), n(sh, "srv", "W"))),
                hcell, flags or "-", cls + (" (" + "; ".join(notes) + ")" if notes else "")))
        rows_by_struct[S] = rows

    classes = ["rules state", "static per match", "display/server only", "never read on a live path"]
    w("## Summary")
    w("")
    w("| struct | file | fields | " + " | ".join(classes) + " |")
    w("|---|---|---|" + "---|" * len(classes))
    tot = defaultdict(int)
    for S in inv.inv:
        w("| `%s` | `%s` | %d | %s |" % (S, short(inv.struct_file[S]), len(rows_by_struct[S]),
                                         " | ".join(str(summary[S][c]) for c in classes)))
        for c in classes:
            tot[c] += summary[S][c]
    w("| **total** | | %d | %s |" % (sum(len(r) for r in rows_by_struct.values()), " | ".join(str(tot[c]) for c in classes)))
    w("")
    for S in inv.inv:
        w("## `%s`" % S)
        w("")
        w("| field | type | doc (first sentence) | rules R | rules W | agent R | model R | model W | srv R/W | hash | flags | class |")
        w("|---|---|---|---|---|---|---|---|---|---|---|---|")
        L.extend(rows_by_struct[S])
        w("")

    w("## Whole-struct assignments")
    w("")
    w("Places where a holder field of an inventoried struct type is assigned as a whole (`x.holder = ...`).")
    w("Every field of the struct is written there, although the per-field tables do not count these sites.")
    w("`*self = ...` inside a method of the struct is counted (as a write of every field at each call site).")
    w("")
    w("| struct | sites |")
    w("|---|---|")
    for S in inv.inv:
        if inv.whole.get(S):
            w("| `%s` | %s |" % (S, ", ".join(sorted(set(inv.whole[S]), key=loc_key))))
    w("")

    used_section(inv, L, usage, props, named, base_skills, upstream)
    player_state_section(inv, L)

    w("## Canonical state string coverage")
    w("")
    w("`state_string` (`model/util/state_hash.rs`) reads these fields, directly or through a model method")
    w("(line numbers are in `state_hash.rs`; `~` marks a site matched by field name only):")
    w("")
    w("| struct | field | lines |")
    w("|---|---|---|")
    ncov = 0
    for S in inv.inv:
        for (f, _t, _d) in inv.struct_fields[S]:
            hc = inv.hashcov.get((S, f))
            if hc:
                ncov += 1
                w("| `%s` | `%s` | %s |" % (S, f, ", ".join(("~%d" % -x) if x < 0 else str(x) for x in sorted(hc, key=abs))))
    w("")
    w("Partial coverage to keep in mind when reading the list: `Player.temporary_skills` is covered by its")
    w("length only, the `temporary_*` source lists by source name only, `FieldModel.player_coordinates` only")
    w("for squares on the pitch (box coordinates read as -1,-1), and stats through the `*_with_modifiers`")
    w("getters (base value and temporary deltas are not told apart).")
    w("")
    w("### Rules-state and static fields the state string does NOT cover")
    w("")
    w("| struct | field | type | class | note |")
    w("|---|---|---|---|---|")
    for (S, f, t, cls, hcell) in not_covered:
        w("| `%s` | `%s` | `%s` | %s | %s |" % (S, f, md(t), cls, "name-only match in state_hash.rs" if hcell == "n" else ""))
    w("")
    w("### Rules-state fields of unbounded size")
    w("")
    w("| struct | field | type |")
    w("|---|---|---|")
    for (S, f, t) in unbounded_rules:
        w("| `%s` | `%s` | `%s` |" % (S, f, md(t)))
    w("")
    w("### Rust-only bridge flags")
    w("")
    w("| struct | field | class | rules R | rules W |")
    w("|---|---|---|---|---|")
    for (S, f, cls, r, wr) in bridge:
        w("| `%s` | `%s` | %s | %d | %d |" % (S, f, cls, r, wr))
    w("")
    w("## Step files and the BB2025 dispatch")
    w("")
    w("Step files in `bb2016/` / `bb2020/` that `make_step` builds for BB2025 (counted as live):")
    w("")
    for rel in inv.info["routed_edition_steps"]:
        w("- `engine/%s` (%s)" % (rel, ", ".join(inv.info["step_live"][rel])))
    w("")
    w("Step files outside the edition directories that the BB2025 dispatch never builds (not counted):")
    w("")
    for rel in inv.info["excluded_steps"]:
        w("- `engine/%s`" % rel)
    if inv.info["unresolved"]:
        w("")
        w("`make_step` arms whose file could not be resolved: " + ", ".join(inv.info["unresolved"]))
    w("")
    w("## Parsing limits")
    w("")
    w("- Counts are textual sites, not executions; a site in a helper called from many steps counts once.")
    w("- Struct literals (`Foo { field: v, .. }`), destructuring patterns and `..base` updates are not sites.")
    w("- Free functions that take `&mut Game` are counted where they touch a field, not at their call sites;")
    w("  only methods of the inventoried structs are attributed to their callers.")
    w("- A method call with an untyped receiver is attributed only when the method name belongs to exactly")
    w("  one type in the scanned code and is not a common std name (`clear`, `get`, `insert`, ...).")
    w("- Receiver typing by variable name can be wrong where a local reuses a conventional name for another")
    w("  type; such a site is then counted for the field of that name on the wrong struct. The `N` flag marks")
    w("  the names where this can happen.")
    w("- A mutation through a custom method of a non-inventoried field type is seen as a write only when the")
    w("  method name starts with `set_`, `add_`, `remove_`, `clear_`, `push_`, `reset_`, `take_`, `apply_`,")
    w("  `update_`, `mark_`, `use_`, ... (`GameOptions`, `ReportList`, `CollectionsRng`).")
    w("- `bb2016/` / `bb2020/` helper modules that a routed step file calls are not scanned.")
    w("- Macros are scanned as plain text.")
    w("- A method of an inventoried struct that both reads and writes a field (a setter with a change")
    w("  check, `set_turn_mode`) adds one read and one write at each call site, so read counts of such")
    w("  fields are upper bounds (`Game.turn_mode_null`). A reset method (`TurnData::reset_for_turn`,")
    w("  `ActingPlayer::set_player`) adds one write per field at each call site.")
    w("- `step/driver.rs` saves and restores step-stack state as JSON; those sites count as rules sites.")
    w("- `ffb-server` and `ffb-parity` are not scanned: a field written only there shows no write site.")
    w("- Recording sites: the skill is resolved from a `SkillId::X` literal, or by following `let` bindings")
    w("  inside the function to a literal or a `NamedProperties` constant. `dynamic` rows take the skill")
    w("  from a step field, a loop or a helper's return value and need the source to be read.")
    w("")
    return "\n".join(L) + "\n"


def loc_key(loc):
    f, _, ln = loc.rpartition(":")
    return (f, int(ln))


def arg_list(text, p):
    """Split the argument list opening at text[p] == '(' at top-level commas."""
    e = match_fwd(text, p, "(", ")")
    args, depth, s = [], 0, p + 1
    for i in range(p + 1, e):
        ch = text[i]
        if ch in "([{<":
            depth += 1
        elif ch in ")]}>":
            if not (ch == ">" and text[i - 1] in "-="):
                depth -= 1
        elif ch == "," and depth == 0:
            args.append(text[s:i].strip())
            s = i + 1
    last = text[s:e].strip()
    if last:
        args.append(last)
    return args, e


def resolve_skill_expr(src, pos, expr, named, props_of, skills):
    """Turn the skill argument at a recording site into skill names where the source allows it."""
    lit = re.findall(r"SkillId::(\w+)", expr)
    if lit:
        return ", ".join(sorted(set(lit))), "literal"
    var = re.match(r"[*&\s]*(?:mut\s+)?(\w+)", expr)
    fn = src.fn_at(pos)
    if var and fn:
        v = var.group(1)
        found = _trace_binding(src, fn, v, pos, 0, set())
        if found:
            lits, pns = found
            if lits:
                return ", ".join(sorted(lits)), "binding"
            out = []
            for c in sorted(pns):
                pv = named.get(c, c)
                having = sorted(s for s in skills if pv in props_of(s))
                out.append("property `%s` -> %s" % (pv, ", ".join(having) or "(no BB2025 skill)"))
            return "; ".join(out), "property"
        sig = fn[6]
        if re.search(r"\b" + re.escape(v) + r"\s*:", sig):
            return "parameter `%s` of `%s`" % (v, fn[3]), "param"
        if re.search(r"\bself\s*\.\s*" + re.escape(v) + r"\b", expr):
            return "step field `self.%s`" % v, "field"
    return "dynamic `%s`" % " ".join(expr.split())[:60], "dynamic"


RUST_KW = set("let if else match Some None Ok Err true false self mut ref as in for while return move and_then map "
              "filter find unwrap or_else then clone copied cloned iter game rules player".split())


def _trace_binding(src, fn, v, pos, depth, seen):
    """Follow `let v = ...` / `if let Some(v) = ...` backwards inside one fn until a SkillId literal or a
    NamedProperties constant is found. Returns (literals, property constants) or None."""
    if depth > 3 or v in seen:
        return None
    seen = seen | {v}
    body = src.code[fn[1]:pos]
    best = None
    for m in re.finditer(r"\blet\b[^=;{}]*?\b" + re.escape(v) + r"\b[^=;{}]*?=(?!=)", body):
        best = m
    if not best:
        return None
    i = fn[1] + best.end()
    d = 0
    j = i
    code = src.code
    while j < pos:
        ch = code[j]
        if ch in "([":
            d += 1
        elif ch in ")]":
            d -= 1
        elif ch == "{" and d > 0:
            j = match_fwd(code, j, "{", "}")
        elif (ch == ";" or ch == "{") and d <= 0:
            break
        j += 1
    rhs = code[i:j]
    lits = set(re.findall(r"SkillId::(\w+)", rhs))
    pns = set(re.findall(r"NamedProperties::(\w+)", rhs))
    if lits or pns:
        return lits, pns
    for ident in dict.fromkeys(IDENT.findall(rhs)):
        if ident in RUST_KW or ident == v:
            continue
        r = _trace_binding(src, fn, ident, fn[1] + best.start(), depth + 1, seen)
        if r:
            return r
    return None


def used_section(inv, L, usage, props_of, named, base_skills, upstream):
    w = L.append
    skills = [s for s, _ in base_skills] + [s for s, _ in upstream]
    w("## Skills recorded as used")
    w("")
    w("Two sets exist. `ActingPlayer.used_skills` is per activation (cleared when another player is set).")
    w("`Player.used_skills` outlives the activation; `step/util_server_steps.rs` `mark_skill_used` and the")
    w("re-roll helpers add a skill there only when its usage type is not `Regular`")
    w("(`SkillUsageType::track_outside_activation`), `Game::mark_skill_used` and `Player::mark_used_property`")
    w("add unconditionally.")
    w("")
    tracked = [(s, usage(s)) for s in skills if usage(s) != "Regular"]
    w("### BB2025 skills with a usage type other than `Regular` (%d of %d)" % (len(tracked), len(skills)))
    w("")
    w("These are the skills `usage_type_for(Bb2025)` lets reach `Player.used_skills`; the reset that")
    w("clears each is `Player::reset_used_skills_in(<type>)`.")
    w("")
    w("| usage type | skills |")
    w("|---|---|")
    by = defaultdict(list)
    for s, u in tracked:
        by[u].append(s)
    for u in sorted(by):
        w("| `%s` | %s |" % (u, ", ".join(sorted(by[u]))))
    w("")
    w("### Recording sites")
    w("")
    w("| site | call | set | skill | how resolved |")
    w("|---|---|---|---|---|")
    pat = re.compile(r"\b(mark_skill_used|mark_used_property|add_used_skill)\s*\(|\bused_skills\s*\.\s*(insert|extend)\s*\(")
    resets = []
    literal_player = set()
    rows = []
    for src in inv.srcs:
        if src.zone not in ("rules", "model"):
            continue
        for m in pat.finditer(src.code):
            if re.search(r"\bfn\s+$", src.code[max(0, m.start() - 12):m.start()]):
                continue    # the definition itself
            p = m.end() - 1
            args, _e = arg_list(src.code, p)
            raw_args, _ = arg_list(src.raw, p)
            call = m.group(1) or ("used_skills." + m.group(2))
            if m.group(1) in ("mark_skill_used",):
                expr = raw_args[-1] if raw_args else ""
                dot = src.code.rfind(".", max(0, m.start() - 2), m.start())
                is_method = dot >= 0 and src.code[dot:m.start()].strip() == "."
                target = "Player (always)" if is_method else "ActingPlayer; Player if tracked"
            elif m.group(1) == "mark_used_property":
                expr = raw_args[-1] if raw_args else ""
                target = "Player (always)"
            elif m.group(1) == "add_used_skill":
                expr = raw_args[0] if raw_args else ""
                target = "TargetSelectionState"
            elif m.group(1) == "mark_used":
                expr = raw_args[0] if raw_args else ""
                target = "?"
            else:
                expr = raw_args[0] if raw_args else ""
                us = src.code.rfind("used_skills", 0, m.end())
                dot = src.code.rfind(".", 0, us)
                fnc = src.fn_at(us)
                im = src.impl_at(us)
                T = inv.resolve_end(src, dot, im[2] if im else None, inv.locals_for(src, fnc))
                target = T or "? (untyped receiver)"
            if m.group(1) == "mark_used_property":
                pn = re.findall(r"NamedProperties::(\w+)", expr)
                if pn:
                    pv = named.get(pn[0], pn[0])
                    skill = "property `%s` -> %s" % (pv, ", ".join(sorted(s for s in skills if pv in props_of(s))) or "(none)")
                    how = "property"
                else:
                    skill, how = resolve_skill_expr(src, m.start(), expr, named, props_of, skills)
                    if how in ("dynamic", "param"):
                        skill = "first unused skill with " + skill
            else:
                skill, how = resolve_skill_expr(src, m.start(), expr, named, props_of, skills)
            rows.append((src.loc(m.start()), call, target, skill, how))
    for r in sorted(rows, key=lambda r: loc_key(r[0])):
        w("| `%s` | `%s` | %s | %s | %s |" % (r[0], r[1], r[2], md(r[3]), r[4]))
    w("")
    w("### Clearing and removal sites")
    w("")
    w("| site | call |")
    w("|---|---|")
    pat2 = re.compile(r"\b(mark_skill_unused|reset_used_skills(?:_in)?)\s*\(([^;]*?)\)|\bused_skills\s*\.\s*(remove|clear|retain)\s*\(")
    rows = []
    for src in inv.srcs:
        if src.zone not in ("rules", "model"):
            continue
        for m in pat2.finditer(src.code):
            pre = src.code[max(0, m.start() - 12):m.start()]
            if re.search(r"\bfn\s+$", pre):
                continue
            txt = " ".join(src.raw[m.start():m.end()].split())
            rows.append((src.loc(m.start()), txt[:90]))
    for r in sorted(rows, key=lambda r: loc_key(r[0])):
        w("| `%s` | `%s` |" % (r[0], md(r[1])))
    w("")


PS_MUTATORS = ["change_base", "change_active", "change_confused", "change_rooted", "change_hypnotized",
               "recover_tacklezones", "change_eye_gouged", "clear_eye_gouge", "change_chomped",
               "change_selected_stab_target", "change_selected_block_target", "add_selected_blitz_target",
               "remove_selected_blitz_target", "change_selected_gaze_target", "remove_all_target_selections",
               "change_used_pro", "change_bit"]


def player_state_section(inv, L):
    w = L.append
    w("## PlayerState changes")
    w("")
    w("`PlayerState` is a `u32`: base state in the low bits plus flag bits (`model/enums/player.rs`). A new")
    w("value is made by one of the methods below or by `PlayerState::new(..)` / `PlayerState(..)`, and stored")
    w("with `FieldModel::set_player_state` (or a direct `player_states.insert`). Every such place in live")
    w("rules and model code:")
    w("")
    w("| change | sites | where |")
    w("|---|---|---|")
    pats = [(mname, re.compile(r"\.\s*" + mname + r"\s*\(")) for mname in PS_MUTATORS]
    pats.append(("PlayerState::new / PlayerState(..)", re.compile(r"\bPlayerState\s*(?:::\s*new\s*)?\(")))
    pats.append(("set_player_state (store)", re.compile(r"\.\s*set_player_state\s*\(")))
    pats.append(("player_states.insert / remove (store)", re.compile(r"\bplayer_states\s*\.\s*(?:insert|remove|clear|retain|get_mut|entry)\s*\(")))
    pats.append(("remove_player (drops the state)", re.compile(r"\.\s*remove_player\s*\(")))
    total = 0
    for label, rx in pats:
        locs = []
        for src in inv.srcs:
            if src.zone not in ("rules", "model"):
                continue
            for m in rx.finditer(src.code):
                if label.startswith("PlayerState::new"):
                    pre = src.code[max(0, m.start() - 8):m.start()]
                    if re.search(r"(struct|fn|impl)\s+$", pre):
                        continue
                locs.append(src.loc(m.start()))
        locs = sorted(set(locs), key=loc_key)
        total += len(locs)
        grouped = defaultdict(list)
        for l in locs:
            f, _, ln = l.rpartition(":")
            grouped[f].append(ln)
        where = "; ".join("%s:%s" % (f, ",".join(grouped[f])) for f in sorted(grouped))
        w("| `%s` | %d | %s |" % (label, len(locs), where or "-"))
    w("")
    w("Base-state constants written (`change_base(PS_X)` and `PlayerState::new(PS_X)` arguments, by count):")
    w("")
    cnt = defaultdict(int)
    for src in inv.srcs:
        if src.zone not in ("rules", "model"):
            continue
        for m in re.finditer(r"(?:change_base|PlayerState\s*::\s*new|PlayerState)\s*\(([^()]*)\)", src.code):
            for c in re.findall(r"\bPS_[A-Z_]+\b", m.group(1)):
                cnt[c] += 1
    w(", ".join("`%s` %d" % (k, cnt[k]) for k in sorted(cnt)) or "-")
    w("")


def show_sites(spec):
    """--sites Struct.field : print every counted site (a spot-check aid, not part of the table)."""
    inv = Inventory()
    inv.count()
    for one in spec.split(","):
        S, f = one.split(".")
        print("== %s.%s" % (S, f))
        for label, table in (("own", inv.counts.get((S, f), {})), ("shared-name", inv.shared.get(f, {}))):
            for zone in sorted(table):
                for rw in sorted(table[zone]):
                    locs = sorted(table[zone][rw], key=loc_key)
                    more = "" if len(locs) <= 40 else " ... (%d more)" % (len(locs) - 40)
                    print("%s %s %s (%d): %s%s" % (label, zone, rw, len(locs), " ".join(locs[:40]), more))
        print("accessor-body sites (not counted): %s" % dict(inv.defs.get((S, f), {})))
        print("state_hash lines: %s" % sorted(inv.hashcov.get((S, f), ())))
    return 0


def main():
    if "--sites" in sys.argv:
        return show_sites(sys.argv[sys.argv.index("--sites") + 1])
    text = build()
    if "--check" in sys.argv:
        old = OUT.read_text(encoding="utf-8").replace("\r\n", "\n") if OUT.exists() else ""
        if old == text:
            print("fast_inv_state: docs/fast/state.md matches the source")
            return 0
        diff = [d for d in difflib.unified_diff(old.split("\n"), text.split("\n"), "checked-in", "regenerated", lineterm="", n=0)
                if d[:1] in "+-" and d[:3] not in ("+++", "---")]
        print("fast_inv_state: docs/fast/state.md is out of date; %d changed rows:" % len(diff))
        for d in diff[:200]:
            print(d.encode("ascii", "replace").decode())
        if len(diff) > 200:
            print("... %d more" % (len(diff) - 200))
        return 1
    OUT.parent.mkdir(parents=True, exist_ok=True)
    with open(OUT, "w", encoding="utf-8", newline="\n") as fh:
        fh.write(text)
    print("fast_inv_state: wrote %s (%d lines)" % (OUT.relative_to(ROOT).as_posix(), text.count("\n")))
    return 0


if __name__ == "__main__":
    sys.exit(main())
