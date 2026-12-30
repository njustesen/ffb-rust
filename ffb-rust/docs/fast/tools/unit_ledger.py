"""F14.4 unit-test ledger recount: every BB2025 engine step and every skill, star, inducement,
prayer and kick-off event row of the fast-core backlog, mapped to the fast unit tests that
cover it.

Usage (from anywhere): python -I docs/fast/tools/unit_ledger.py [--check]

Writes docs/fast/UNIT_LEDGER.md. With --check it only compares and exits 1 when the file is out
of date.

Sources:
  rows   crates/ffb-engine/src/step/java_step_dispatch.tsv (edition bb2025),
         docs/FAST_CORE_SPEC.md F9 and F10.3 (**Skills:** lists), data/star_players/bb2025.json,
         data/inducements/bb2025_inducements.json (+ Wizard from F12.19),
         data/prayers/bb2025_prayers.json, the eleven kick-off results of F7.3-F7.13.
  tests  every #[test] fn in crates/ffb-fast, ffb-fast-start and ffb-fast-io (src/ and tests/).
         ffb-fast-bridge is not counted: it is the differential harness against the existing
         engine, not a fast unit test.

Matching (a test covers a row when):
  step     the test body names `StepId::<V>`, or the test sits in the module that implements
           the step (its own file steps/<m>.rs, or `mod <m>` / a `<m>::` call inside a shared
           file), the module taken from the `wired!` table of crates/ffb-fast/src/steps/mod.rs;
  skill    the test body names `SkillId::<V>` for the skill's variant (all variants whose
           lower-case name equals the normalised skill name);
  star     the test body names the star's own special-rule skill variant, or its id / name;
  others   the test body holds one of the row's tokens (listed in the tables below).
A body with `use SkillId::*;` (or `use ..::SkillId::{.., V, ..}`) names a variant by its bare
name too (the same for StepId). Doc comments and comments are not part of a body.
"""

import json
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, "..", "..", ".."))
OUT = os.path.join(ROOT, "docs", "fast", "UNIT_LEDGER.md")
CRATES = ["ffb-fast", "ffb-fast-start", "ffb-fast-io"]

sys.path.insert(0, HERE)
from unported_sites import NOT_REACHED  # noqa: E402  (live bb2025 kinds no generator pushes)


def read(p):
    with open(os.path.join(ROOT, p), encoding="utf-8") as f:
        return f.read()


# ---------------------------------------------------------------- Rust lexing

def strip_rust(src):
    """Blank out comments and string / char literal contents (keeping offsets and newlines)."""
    out = list(src)
    i, n = 0, len(src)

    def blank(a, b):
        for k in range(a, b):
            if out[k] != "\n":
                out[k] = " "

    while i < n:
        c = src[i]
        if c == "/" and i + 1 < n and src[i + 1] == "/":
            j = src.find("\n", i)
            j = n if j < 0 else j
            blank(i, j)
            i = j
        elif c == "/" and i + 1 < n and src[i + 1] == "*":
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
        elif c == "r" and re.match(r'r#*"', src[i:i + 8]) and (i == 0 or not (src[i - 1].isalnum() or src[i - 1] == "_")):
            m = re.match(r'r(#*)"', src[i:])
            close = '"' + m.group(1)
            j = src.find(close, i + len(m.group(0)))
            j = n if j < 0 else j + len(close)
            blank(i + len(m.group(0)), j - len(close))
            i = j
        elif c == '"':
            j = i + 1
            while j < n and src[j] != '"':
                j += 2 if src[j] == "\\" else 1
            # keep the string text (tokens such as star ids live in strings), drop braces only
            for k in range(i + 1, min(j, n)):
                if out[k] in "{}":
                    out[k] = " "
            i = j + 1
        elif c == "'":
            m = re.match(r"'(\\u\{[0-9a-fA-F]+\}|\\.|[^\\'])'", src[i:])
            if m:
                blank(i + 1, i + len(m.group(0)) - 1)
                i += len(m.group(0))
            else:
                i += 1  # a lifetime
        else:
            i += 1
    return "".join(out)


def match_brace(s, i):
    """Index after the brace that closes the one at s[i]."""
    depth = 0
    n = len(s)
    while i < n:
        if s[i] == "{":
            depth += 1
        elif s[i] == "}":
            depth -= 1
            if depth == 0:
                return i + 1
        i += 1
    return n


TEST_RE = re.compile(r"#\[test\]")
FN_RE = re.compile(r"\bfn\s+([A-Za-z_][A-Za-z0-9_]*)")
MOD_RE = re.compile(r"\bmod\s+([A-Za-z_][A-Za-z0-9_]*)\s*\{")


def tests_of_file(rel):
    src = strip_rust(read(rel))
    mods = []  # (start, end, name)
    for m in MOD_RE.finditer(src):
        b = m.end() - 1
        mods.append((b, match_brace(src, b), m.group(1)))
    found = []
    test_mods = set()
    for m in TEST_RE.finditer(src):
        f = FN_RE.search(src, m.end())
        if not f:
            continue
        b = src.find("{", f.end())
        if b < 0:
            continue
        e = match_brace(src, b)
        chain = [name for (a, z, name) in mods if a < b < z]
        for (a, z, name) in mods:
            if a < b < z:
                test_mods.add((a, z))
        found.append({"file": rel.replace("\\", "/"), "name": f.group(1), "body": src[b:e], "mods": chain})
    # Helpers: the non-test fns inside a module that holds tests (position builders and the
    # like). A test's body takes in the helpers it calls, transitively.
    helpers = {}
    for (a, z) in test_mods:
        for f in FN_RE.finditer(src, a, z):
            b = src.find("{", f.end())
            semi = src.find(";", f.end())
            if b < 0 or b > z or (0 <= semi < b):
                continue
            helpers.setdefault(f.group(1), src[b:match_brace(src, b)])
    for t in found:
        seen, todo, extra = {t["name"]}, [t["body"]], []
        while todo:
            text = todo.pop()
            for name in set(re.findall(r"\b([a-z_][a-z0-9_]*)\s*(?:::<[^>]*>)?\s*\(", text)):
                if name in helpers and name not in seen:
                    seen.add(name)
                    extra.append(helpers[name])
                    todo.append(helpers[name])
        t["direct"] = t["body"]
        t["body"] = t["body"] + "\n".join(extra)
    return found


def all_tests():
    tests = []
    for c in CRATES:
        for sub in ("src", "tests", "benches"):
            base = os.path.join(ROOT, "crates", c, sub)
            if not os.path.isdir(base):
                continue
            for dp, _, fs in os.walk(base):
                for fn in sorted(fs):
                    if fn.endswith(".rs"):
                        rel = os.path.relpath(os.path.join(dp, fn), ROOT)
                        tests.extend(tests_of_file(rel))
    tests.sort(key=lambda t: (t["file"], t["name"]))
    return tests


# ---------------------------------------------------------------- rows

def camel(step_id):
    return "".join(w.capitalize() for w in step_id.lower().split("_"))


def enum_variants(name):
    src = read("crates/ffb-fast/src/enums.rs")
    m = re.search(r"pub enum " + name + r"\s*\{(.*?)\n\}", src, re.S)
    body = strip_rust(m.group(1))
    return [v for v in re.findall(r"^\s*([A-Z][A-Za-z0-9_]*)\s*,", body, re.M)]


def step_rows():
    rows = []
    for line in read("crates/ffb-engine/src/step/java_step_dispatch.tsv").splitlines():
        if line.startswith("#") or not line.strip():
            continue
        parts = line.split("\t")
        if len(parts) >= 4 and parts[2] == "bb2025":
            rows.append((parts[0], parts[3]))
    return rows


def wired_modules():
    """StepId variant -> (file, submodule or None) from steps/mod.rs."""
    src = read("crates/ffb-fast/src/steps/mod.rs")
    shared = {}  # alias -> (file, real submodule)
    for m in re.finditer(r"use\s+([a-z_]+)::\{([^}]*)\};", src):
        parent = m.group(1)
        for item in m.group(2).split(","):
            item = item.strip()
            if not item:
                continue
            if " as " in item:
                real, alias = [x.strip() for x in item.split(" as ")]
            else:
                real = alias = item
            shared[alias] = ("crates/ffb-fast/src/steps/%s.rs" % parent, real)
    out = {
        "GotoLabel": ("crates/ffb-fast/src/steps/mod.rs", "goto_label"),
        "InitSelecting": ("crates/ffb-fast/src/init_selecting.rs", None),
        "NextStepAndRepeat": ("crates/ffb-fast/src/steps/mod.rs", None),
    }
    w = re.search(r"wired!\s*\{(.*?)\n\}", src, re.S).group(1)
    for v, mname in re.findall(r"([A-Z][A-Za-z0-9]*)\s*=>\s*([a-z_0-9]+)", w):
        if mname in shared:
            out[v] = shared[mname]
        else:
            out[v] = ("crates/ffb-fast/src/steps/%s.rs" % mname, None)
    return out


def spec_skills():
    spec = read("docs/FAST_CORE_SPEC.md")
    a = spec.index("### F9 ")
    b = spec.index("### F11 ")
    sec = spec[a:b]
    rows = []
    for item in re.finditer(r"- \[[ x]\] \*\*(F\d+\.\d+)[^*]*\*\*(.*?)(?=\n- \[|\n### |\Z)", sec, re.S):
        tag, body = item.group(1), " ".join(item.group(2).split())
        m = re.search(r"\*\*Skills:\*\*\s*(.*?)(?:\*\*|\. One row|$)", body)
        if not m:
            continue
        text = m.group(1).strip().rstrip(".")
        for name in text.split(";"):
            name = name.strip().rstrip(".")
            if name:
                rows.append((tag, name))
    return rows


SKILL_ALIAS = {
    "+ag": ["AgilityIncrease"], "+av": ["ArmourIncrease"], "+ma": ["MovementIncrease"],
    "+pa": ["PassingIncrease"], "+st": ["StrengthIncrease"], "claws": ["Claw"],
}


def norm(s):
    return re.sub(r"[^a-z0-9]", "", s.lower())


def skill_variants(name, variants):
    key = name.lower().strip()
    if key in SKILL_ALIAS:
        return SKILL_ALIAS[key]
    k = norm(name)
    return [v for v in variants if v.lower() == k]


# `ity::` = the inducement type constants of crates/ffb-fast/src/state.rs (`mod ity`); the
# Rust collection's bloodweiserBabes is the JSON's bloodweiserKegs (KNOCKOUT_RECOVERY), its
# biasedRef the JSON's biasedReferee, and Josef Bugman the one infamous staff member of the data.
INDUCEMENT_TOKENS = {
    "teamMascot": ["teamMascot", "ind::MASCOT", "ity::TEAM_MASCOT"],
    "bloodweiserKegs": ["bloodweiserKegs", "bloodweiserBabes", "ity::BLOODWEISER_BABES", "ko_recovery_bonus"],
    "bribes": ["\"bribes\"", "StepId::Bribes", "bribes::", "ity::BRIBES"],
    "briberyAndCorruption": ["briberyAndCorruption", "CONDITIONAL_REROLL", "ity::BRIBERY_AND_CORRUPTION"],
    "halflingMasterChef": ["halflingMasterChef", "StepId::MasterChef", "master_chef::", "ity::HALFLING_MASTER_CHEF"],
    "mortuaryAssistant": ["mortuaryAssistant", "MORTUARY_ASSISTANT"],
    "plagueDoctor": ["plagueDoctor", "PLAGUE_DOCTOR"],
    "riotousRookies": ["riotousRookies", "StepId::RiotousRookies", "riotous_rookies::", "ity::RIOTOUS_ROOKIES"],
    "tempCheerleader": ["tempCheerleader", "ity::TEMP_CHEERLEADER", "add_cheerleaders"],
    "partTimeCoach": ["partTimeCoach", "ity::PART_TIME_COACH", "add_coaches"],
    "weatherMage": ["weatherMage", "WEATHER_MAGE", "StepId::WeatherMage", "weather_mage::"],
    "biasedReferee": ["biasedReferee", "biasedRef", "ity::BIASED_REF"],
    "bugmansXXXXXX": ["bugmansXXXXXX", "ity::BUGMANS_XXXXXX"],
    "throwARock": ["throwARock", "ty::THROW_A_ROCK", "ity::THROW_A_ROCK", "StepId::ThrowARock", "throw_a_rock::"],
    "prayers": ["\"prayers\"", "StepId::Prayers", "prayers::", "ity::PRAYERS"],
    "infamousStaff": ["infamousStaff", "infamous", "ity::JOSEF_BUGMAN", "name:infamous"],
    "starPlayer": ["starPlayer", "\"star.", "hire_star", "star_player", "ity::STAR_PLAYERS", "ity::MERCENARIES",
                   "hire_cmd", "name:star_player", "name:hiring_"],
    "wizard": ["\"wizard\"", "ty::WIZARD", "ity::WIZARD", "StepId::Wizard", "wizard::"],
}


def test_has(t, tok):
    """`name:<s>`: the test's name holds <s>; else the body holds the token."""
    if tok.startswith("name:"):
        return tok[5:] in t["name"]
    return body_has(t["body"], tok)


def body_has(body, tok):
    if re.fullmatch(r"[A-Za-z0-9_:]+", tok):
        if re.search(r"(?<![A-Za-z0-9_])" + re.escape(tok) + r"(?![A-Za-z0-9_])", body):
            return True
        # `use SkillId::*;` (or `use SkillId::{.., V, ..}`) in the body: the bare variant counts.
        m = re.fullmatch(r"(SkillId|StepId)::([A-Za-z0-9_]+)", tok)
        if m:
            enum, v = m.groups()
            glob = r"\buse\s+(?:[a-z_]+::)*" + enum + r"::(?:\*|\{[^}]*(?<![A-Za-z0-9_])" + v + r"(?![A-Za-z0-9_]))"
            if re.search(glob, body):
                return re.search(r"(?<![A-Za-z0-9_:])" + v + r"(?![A-Za-z0-9_])", body) is not None
        return False
    return tok in body


# ---------------------------------------------------------------- build

BROAD = 25  # a test naming more distinct StepId:: (SkillId::) values than this is a table test


def cover(tests, pred):
    return [t for t in tests if pred(t)]


def focused(ts, enum):
    """The tests of `ts` that are not table tests for `enum`."""
    out = []
    for t in ts:
        n = len(set(re.findall(r"\b" + enum + r"::([A-Z][A-Za-z0-9]*)", t["body"])))
        if n <= BROAD:
            out.append(t)
    return out


def cite(ts, k=3):
    if not ts:
        return "**none**"
    names = ["`%s::%s`" % (os.path.basename(t["file"])[:-3], t["name"]) for t in ts[:k]]
    more = " +%d" % (len(ts) - k) if len(ts) > k else ""
    return ", ".join(names) + more


def build():
    tests = all_tests()
    step_variants = set(enum_variants("StepId"))
    skill_vars = enum_variants("SkillId")
    wired = wired_modules()
    sections = []
    gaps = []
    weak = []
    not_reached = []
    summary = []

    # steps
    rows = []
    n_cov = 0
    for sid, jclass in step_rows():
        # the fast StepId variant: the Java class name without `Step` when that is a variant
        # (MULTI_BLOCK_FORK is StepMultipleBlockFork), else the camel-cased id
        v = os.path.basename(jclass)[:-5]
        v = v[4:] if v.startswith("Step") else v
        if v not in step_variants:
            v = camel(sid)
        known = v in step_variants
        mod = wired.get(v)
        tok = "StepId::" + v

        def pred(t, v=v, mod=mod, tok=tok):
            if body_has(t["body"], tok):
                return True
            if mod is None:
                return False
            f, sub = mod
            if t["file"] != f:
                return False
            if sub is None:
                return f != "crates/ffb-fast/src/steps/mod.rs"
            return sub in t["mods"] or (sub + "::") in t["body"]

        ts = cover(tests, pred)
        fs = focused(ts, "StepId")
        state = "ported" if mod else ("in StepId, not wired" if known else "no StepId")
        rows.append((sid, v, state, len(ts), len(fs), cite(fs or ts), jclass))
        if mod is None and v in NOT_REACHED:
            rows[-1] = (sid, v, "not reached in bb2025 (unported_sites.py NOT_REACHED)", len(ts), len(fs), cite(fs or ts), jclass)
            not_reached.append(sid)
        elif ts and mod:
            n_cov += 1
            if not fs:
                weak.append(("step", sid, cite(ts)))
        elif ts:
            gaps.append(("step", sid, "%s; named only by %s" % (state, cite(ts))))
        else:
            gaps.append(("step", sid, state))
    summary.append(("BB2025 engine steps (not reached in bb2025: %d)" % len(not_reached), len(rows) - len(not_reached), n_cov))
    lines = ["| STEP_ID | fast | tests | not table tests | examples | Java class |", "|---|---|---|---|---|---|"]
    for sid, v, state, n, nf, c, j in rows:
        lines.append("| `%s` | %s | %d | %d | %s | `%s` |" % (sid, state, n, nf, c, j))
    sections.append(("Steps (java_step_dispatch.tsv, edition bb2025)", lines))

    # skills
    rows, n_cov, seen = [], 0, set()
    for tag, name in spec_skills():
        if name in seen:
            continue
        seen.add(name)
        vs = skill_variants(name, skill_vars)
        toks = ["SkillId::" + x for x in vs] + ['"%s"' % name]
        ts = cover(tests, lambda t, toks=toks: any(body_has(t["body"], k) for k in toks))
        fs = focused(ts, "SkillId")
        rows.append((tag, name, ", ".join(vs) or "**no SkillId**", len(ts), len(fs), cite(fs or ts)))
        if ts:
            n_cov += 1
            if not fs:
                weak.append(("skill", name, cite(ts)))
        else:
            gaps.append(("skill", name, tag))
    summary.append(("Skills (F9, F10.3)", len(rows), n_cov))
    lines = ["| item | skill | SkillId | tests | not table tests | examples |", "|---|---|---|---|---|---|"]
    for r in rows:
        lines.append("| %s | %s | %s | %d | %d | %s |" % r)
    sections.append(("Skills (FAST_CORE_SPEC F9.1-F9.8, F10.3)", lines))

    # stars
    stars = json.loads(read("data/star_players/bb2025.json"))
    if isinstance(stars, dict):
        stars = stars.get("stars", list(stars.values()))
    rows, n_cov = [], 0
    for s in stars:
        sid, name = s["id"], s["name"]
        own = []
        for p in s.get("players", []):
            sk = p.get("skills") or (p.get("position") or {}).get("skills") or []
            if sk:
                last = sk[-1] if isinstance(sk[-1], str) else sk[-1].get("name", "")
                last = re.sub(r"\(.*\)$", "", last).strip().strip('"')
                own.append(last)
        vs = sorted({v for o in own for v in skill_variants(o, skill_vars)})
        toks = ["SkillId::" + v for v in vs] + [sid, sid.split(".", 1)[-1]]
        ts = cover(tests, lambda t, toks=toks: any(body_has(t["body"], k) for k in toks))
        fs = focused(ts, "SkillId")
        rows.append((name, " / ".join(own), ", ".join(vs) or "-", len(ts), len(fs), cite(fs or ts)))
        if ts:
            n_cov += 1
            if not fs:
                weak.append(("star", name, cite(ts)))
        else:
            gaps.append(("star", name, " / ".join(own)))
    summary.append(("Stars (data/star_players/bb2025.json)", len(rows), n_cov))
    lines = ["| star | special rule | SkillId | tests | not table tests | examples |", "|---|---|---|---|---|---|"]
    for r in rows:
        lines.append("| %s | %s | %s | %d | %d | %s |" % r)
    sections.append(("Stars (by their special-rule skill, id or name)", lines))

    # inducements
    inds = json.loads(read("data/inducements/bb2025_inducements.json"))
    if isinstance(inds, dict):
        inds = inds.get("inducements", list(inds.values()))
    items = [(i["id"], i["name"]) for i in inds] + [("wizard", "Wizard (F12.19)")]
    rows, n_cov = [], 0
    for iid, name in items:
        toks = INDUCEMENT_TOKENS.get(iid, [iid])
        ts = cover(tests, lambda t, toks=toks: any(test_has(t, k) for k in toks))
        # the most specific first: fewest distinct inducement types named
        ts.sort(key=lambda t: len(set(re.findall(r"\bity::([A-Z_]+)", t["body"]))))
        rows.append((iid, name, ", ".join("`%s`" % k for k in toks), len(ts), cite(ts)))
        if ts:
            n_cov += 1
        else:
            gaps.append(("inducement", "%s (%s)" % (name, iid), ""))
    summary.append(("Inducements (bb2025_inducements.json + Wizard)", len(rows), n_cov))
    lines = ["| id | name | tokens | tests | examples |", "|---|---|---|---|---|"]
    for r in rows:
        lines.append("| `%s` | %s | %s | %d | %s |" % r)
    sections.append(("Inducements", lines))

    # prayers
    prs = json.loads(read("data/prayers/bb2025_prayers.json"))
    if isinstance(prs, dict):
        prs = prs.get("prayers", list(prs.values()))
    rows, n_cov = [], 0
    for p in prs:
        pid = p["id"]
        toks = [pid]
        if pid == "THROW_A_ROCK":
            toks = ["prayer::THROW_A_ROCK", "roll::THROW_A_ROCK", "THROW_A_ROCK"]
        ts = cover(tests, lambda t, toks=toks: any(body_has(t["body"], k) for k in toks))
        rows.append((p.get("roll", ""), pid, p.get("name", ""), len(ts), cite(ts)))
        if ts:
            n_cov += 1
        else:
            gaps.append(("prayer", "%s (%s)" % (p.get("name", ""), pid), ""))
    summary.append(("Prayers (bb2025_prayers.json)", len(rows), n_cov))
    lines = ["| roll | id | name | tests | examples |", "|---|---|---|---|---|"]
    for r in rows:
        lines.append("| %s | `%s` | %s | %d | %s |" % r)
    sections.append(("Prayers (token: the prayer constant)", lines))

    # kick-off events
    ko = ["GET_THE_REF", "TIME_OUT", "SOLID_DEFENCE", "HIGH_KICK", "CHEERING_FANS", "BRILLIANT_COACHING",
          "WEATHER_CHANGE", "QUICK_SNAP", "CHARGE", "DODGY_SNACK", "PITCH_INVASION"]
    rows, n_cov = [], 0
    for k in ko:
        def pred(t, k=k):
            if body_has(t["body"], "result::" + k):
                return True
            return t["file"].endswith("steps/kickoff.rs") and body_has(t["body"], k)
        ts = cover(tests, pred)
        rows.append((k, len(ts), cite(ts)))
        if ts:
            n_cov += 1
        else:
            gaps.append(("kick-off", k, ""))
    summary.append(("Kick-off events (F7.3-F7.13)", len(rows), n_cov))
    lines = ["| result | tests | examples |", "|---|---|---|"]
    for r in rows:
        lines.append("| `%s` | %d | %s |" % r)
    sections.append(("Kick-off events (token: `result::<NAME>`, or the bare name in steps/kickoff.rs)", lines))

    # render
    out = []
    out.append("# Fast-core unit-test ledger (F14.4 recount)")
    out.append("")
    out.append("Generated by `docs/fast/tools/unit_ledger.py`; do not edit by hand. Re-run it after "
               "adding tests (`--check` fails when this file is stale). It replaces the hand count "
               "of `UNIT_TEST_LEDGER.md` (12-24) for the rows below; that file still holds the "
               "engine-test-by-engine-test classes (P / a / c).")
    out.append("")
    out.append("Tests counted: %d `#[test]` functions in %s. The matching rules are in the "
               "script's header: a row is covered when a test names it (`StepId::`, `SkillId::`, "
               "the constant or id) or, for a step, sits in the step's own module. A step the fast "
               "core does not wire (`steps::def` is `None`) counts as without a test whatever names "
               "it, unless `unported_sites.py` lists it in `NOT_REACHED` (a class no bb2025 "
               "generator pushes: the four Kick Team-Mate classes); those rows are left out of the "
               "step total. A covered row says a test touches it, not that every branch is tested." % (len(tests), ", ".join("`%s`" % c for c in CRATES)))
    out.append("")
    out.append("## Summary")
    out.append("")
    out.append("| rows | total | with a fast unit test | without |")
    out.append("|---|---|---|---|")
    tt = tc = 0
    for name, total, cov in summary:
        out.append("| %s | %d | %d | %d |" % (name, total, cov, total - cov))
        tt += total
        tc += cov
    out.append("| **all** | **%d** | **%d** | **%d** |" % (tt, tc, tt - tc))
    out.append("")
    out.append("## Rows with no fast unit test (%d)" % len(gaps))
    out.append("")
    out.append("| kind | row | note |")
    out.append("|---|---|---|")
    for kind, row, note in gaps:
        out.append("| %s | %s | %s |" % (kind, row, note))
    out.append("")
    out.append("## Rows named only by table tests (%d)" % len(weak))
    out.append("")
    out.append("A table test names more than %d distinct `StepId::` (or `SkillId::`) values, its "
               "helpers included (enum maps, random position builders that hand out skills). "
               "These rows count as covered above, but no focused test names them." % BROAD)
    out.append("")
    out.append("| kind | row | table tests |")
    out.append("|---|---|---|")
    for kind, row, note in weak:
        out.append("| %s | %s | %s |" % (kind, row, note))
    out.append("")
    for title, lines in sections:
        out.append("## " + title)
        out.append("")
        out.extend(lines)
        out.append("")
    return "\n".join(out), summary, gaps, weak


def main():
    text, summary, gaps, weak = build()
    if "--check" in sys.argv:
        cur = open(OUT, encoding="utf-8").read() if os.path.exists(OUT) else ""
        if cur != text:
            print("UNIT_LEDGER.md is out of date; run docs/fast/tools/unit_ledger.py")
            sys.exit(1)
        print("UNIT_LEDGER.md up to date")
        return
    with open(OUT, "w", encoding="utf-8", newline="\n") as f:
        f.write(text)
    for name, total, cov in summary:
        print("%-50s %4d %4d %4d" % (name, total, cov, total - cov))
    print("gaps", len(gaps), "table-only", len(weak))
    for kind, row, note in weak:
        print("  weak", kind, row, note)


if __name__ == "__main__":
    main()
