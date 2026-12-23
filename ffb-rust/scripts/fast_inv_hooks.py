#!/usr/bin/env python3
"""FAST_CORE_SPEC backlog F2.10 -- inventory of skill hooks, roll modifiers and skill properties
on BB2025 live paths.

    python -I scripts/fast_inv_hooks.py            regenerate docs/fast/hooks.md
    python -I scripts/fast_inv_hooks.py --check    exit 1 (and print the changed rows) when the
                                                   checked-in table no longer matches the source

Uses the source helpers of scripts/fast_inv_state.py (masking, live-file selection, skill tables).
"""
import difflib
import importlib.util
import re
import sys
from collections import defaultdict
from pathlib import Path

HERE = Path(__file__).resolve().parent
_spec = importlib.util.spec_from_file_location("fast_inv_state", HERE / "fast_inv_state.py")
S = importlib.util.module_from_spec(_spec)
sys.modules["fast_inv_state"] = S
_spec.loader.exec_module(S)

ROOT = S.ROOT
ENGINE = S.ENGINE
MODEL = S.MODEL
OUT = ROOT / "docs" / "fast" / "hooks.md"
md = S.md
loc_key = S.loc_key


def group_locs(locs):
    """['f:1','f:9','g:3'] -> 'f:1,9; g:3'"""
    g = defaultdict(list)
    for l in sorted(set(locs), key=loc_key):
        f, _, ln = l.rpartition(":")
        g[f].append(ln)
    return "; ".join("%s:%s" % (f, ",".join(g[f])) for f in sorted(g))


def squeeze(s, cap=150):
    s = " ".join(s.split())
    return s if len(s) <= cap else s[:cap - 1].rstrip() + "…"


# ───────────────────────────── (a) hooks ─────────────────────────────

def expand_use(tree, prefix=""):
    """'a::{b::C, d::{E, F}}' -> ['a::b::C', 'a::d::E', 'a::d::F']"""
    tree = tree.strip()
    if "{" not in tree:
        return [prefix + tree] if tree else []
    i = tree.index("{")
    j = S.match_fwd(tree, i, "{", "}")
    head = prefix + tree[:i]
    out, depth, s = [], 0, i + 1
    for k in range(i + 1, j):
        if tree[k] == "{":
            depth += 1
        elif tree[k] == "}":
            depth -= 1
        elif tree[k] == "," and depth == 0:
            out += expand_use(tree[s:k], head)
            s = k + 1
    out += expand_use(tree[s:j], head)
    return out


def registry_order():
    """[(behaviour name, file under engine/src, [call args])] in build_bb2025 order."""
    src = S.Src(ENGINE / "skill_behaviour" / "registry.rs")
    f = [x for x in src.fns if x[3] == "build_bb2025"][0]
    body = src.code[f[1]:f[2]]
    names = {}
    for m in re.finditer(r"\buse\s+crate::([^;]+);", body):
        for path in expand_use(" ".join(m.group(1).split()).replace(" ", "")):
            parts = path.split("::")
            names[parts[-1]] = "/".join(parts[:-1]) + ".rs"
    order = []
    for m in re.finditer(r"((?:crate::[\w:]+::)?\w+)::register_into\s*\(", body):
        q = m.group(1)
        if q.startswith("crate::"):
            parts = q[len("crate::"):].split("::")
            name, path = parts[-1], "/".join(parts[:-1]) + ".rs"
        else:
            name, path = q, names.get(q)
        args, _ = S.arg_list(body, m.end() - 1)
        order.append((name, path, args[1:]))
    return order


def default_priority():
    t = (ENGINE / "model" / "step_modifier.rs").read_text(encoding="utf-8")
    m = re.search(r"fn priority\(&self\) -> i32 \{\s*(-?\d+)\s*\}", t)
    return int(m.group(1)) if m else 0


def behaviours():
    """Rows: dict(skill, behaviour, file, modifier, kind, steps, priority, methods, reg_index, line)."""
    dprio = default_priority()
    rows = []
    for idx, (name, path, args) in enumerate(registry_order()):
        if not path or not (ENGINE / path).exists():
            rows.append(dict(skill="?", behaviour=name, file=str(path), modifier="(file not found)", kind="?",
                             steps=[], priority=None, methods=[], reg=idx, line=0))
            continue
        src = S.Src(ENGINE / path)
        reg = None
        for fn in src.fns:
            if fn[3] == "register_into" and fn[4] == name:
                reg = fn
        if reg is None:
            continue
        body = src.code[reg[1]:reg[2]]
        skill = None
        sk = re.search(r"SkillId::(\w+)", body)
        if sk:
            skill = sk.group(1)
        else:
            for a in args:
                am = re.search(r"SkillId::(\w+)", a)
                if am:
                    skill = am.group(1)
        step_mods = re.findall(r"register_step_modifier\s*\(\s*Box::new\(\s*(\w+)", body)
        player_mods = re.findall(r"register_player_modifier\s*\(\s*Box::new\(\s*(\w+)", body)
        player_mods += [m for m in re.findall(r"\bregister\s*\(\s*registry\s*,\s*SkillId::\w+\s*,\s*Box::new\(\s*(\w+)", body)]
        param_prio = None
        sig_params = [p.split(":")[0].strip() for p in S.arg_list(src.code, src.code.index("(", reg[0]))[0]]
        if "priority" in sig_params:
            i = sig_params.index("priority") - 1
            if 0 <= i < len(args):
                param_prio = args[i].strip()
        for mname in step_mods:
            steps, prio, methods, line = [], dprio, [], 0
            for (a, b, t, tr) in src.impls:
                if t == mname and tr == "StepModifierTrait":
                    line = src.line(a)
                    for fn in src.fns:
                        if a < fn[0] < b:
                            fb = src.code[fn[1]:fn[2] + 1]
                            if fn[3] == "applies_to":
                                steps = sorted(set(re.findall(r"StepId::(\w+)", fb)))
                            elif fn[3] == "priority":
                                pm = re.search(r"\{\s*(-?\d+)\s*\}", fb)
                                if pm:
                                    prio = int(pm.group(1))
                                elif "self.priority" in fb.replace(" ", "") and param_prio is not None:
                                    prio = int(param_prio)
                                else:
                                    prio = None
                            elif fn[3] in ("handle_execute_step", "handle_command"):
                                methods.append(fn[3])
            rows.append(dict(skill=skill, behaviour=name, file=path, modifier=mname, kind="step", steps=steps,
                             priority=prio, methods=sorted(methods), reg=idx, line=line))
        for mname in player_mods:
            rows.append(dict(skill=skill, behaviour=name, file=path, modifier=mname, kind="player stat", steps=[],
                             priority=None, methods=[], reg=idx, line=src.line(reg[0])))
        if not step_mods and not player_mods:
            rows.append(dict(skill=skill, behaviour=name, file=path, modifier="(none registered)", kind="-",
                             steps=[], priority=None, methods=[], reg=idx, line=src.line(reg[0])))
    return rows


HOOK_CALL = re.compile(r"\b(execute_step_hooks|handle_skill_command)(_with_registry)?\s*\(")


def hook_call_sites(srcs):
    """[(StepId or 'dynamic', kind, loc, src.rel)] in live rules code, definitions excluded."""
    out = []
    for src in srcs:
        if src.zone != "rules" or src.rel.endswith("skill_behaviour/dispatch.rs"):
            continue
        for m in HOOK_CALL.finditer(src.code):
            if re.search(r"\bfn\s+$", src.code[max(0, m.start() - 8):m.start()]):
                continue
            args, _ = S.arg_list(src.code, m.end() - 1)
            sid = None
            for a in args:
                am = re.search(r"StepId::(\w+)", a)
                if am:
                    sid = am.group(1)
                    break
            if sid is None:
                sid = "dynamic: `%s`" % squeeze(", ".join(args), 60)
            out.append((sid, "execute" if m.group(1) == "execute_step_hooks" else "command", src.loc(m.start()), src.rel))
    return out


# ───────────────────────────── (b) roll modifiers ─────────────────────────────

MOD_CTOR = re.compile(r"\b(\w*(?:Modifier|Mod|ModifierEntry))\s*::\s*(new\w*)\s*\(")
ROLL_TYPES = [
    ("FoulAssist", "foul (armour roll)"), ("StaticArmour", "armour"), ("VariableArmour", "armour"),
    ("SpecialEffectArmour", "armour"), ("Armor", "armour"), ("Armour", "armour"),
    ("Casualty", "casualty"), ("Injury", "injury"),
    ("GoForIt", "rush (go for it)"), ("Dodge", "dodge"), ("Pickup", "pick-up"), ("PickUp", "pick-up"),
    ("Catch", "catch"), ("Interception", "interception"), ("Pass", "pass"), ("JumpUp", "jump up"),
    ("Jump", "jump"), ("RightStuff", "landing (right stuff)"), ("Gaze", "gaze"),
    ("StatBased", "stat-based roll"), ("TemporaryStat", "temporary stat"), ("Block", "block"),
]
NOT_ROLL = re.compile(r"^(StepModifier|PlayerModifier|InjuryTypeModifier)$")


def roll_type(tname, rel):
    for key, label in ROLL_TYPES:
        if key in tname:
            return label
    base = rel.rsplit("/", 1)[-1]
    for key, label in (("dodge", "dodge"), ("go_for_it", "rush (go for it)"), ("pickup", "pick-up"), ("pick_up", "pick-up"),
                       ("catch", "catch"), ("intercept", "interception"), ("pass", "pass"), ("jump_up", "jump up"),
                       ("jump", "jump"), ("right_stuff", "landing (right stuff)"), ("gaze", "gaze"),
                       ("armo", "armour"), ("injury", "injury"), ("casualty", "casualty"), ("foul", "foul"),
                       ("block", "block")):
        if key in base:
            return label
    return "other (`%s`)" % tname


def enclosing_blocks(src, pos, stop):
    """Headers of the blocks around pos, innermost first, up to the fn body start `stop`:
    [(header text, block open index)]."""
    out = []
    i = pos
    depth = 0
    code = src.code
    while i > stop:
        i -= 1
        ch = code[i]
        if ch == "}":
            depth += 1
        elif ch == "{":
            if depth:
                depth -= 1
            else:
                j = i
                d = 0
                while j > stop:
                    j -= 1
                    c2 = code[j]
                    if c2 in ")]":
                        d += 1
                    elif c2 in "([":
                        if d == 0:
                            break
                        d -= 1
                    elif c2 in ";{}" and d == 0:
                        break
                    elif c2 == "," and d == 0 and "=>" in code[j:i]:
                        break
                out.append((re.sub(r"//[^\n]*", "", src.raw[j + 1:i]).strip(), i, j))
    return out


EDITION_OTHER = re.compile(r"Bb2016|Bb2020|bb2016|bb2020|BB2016|BB2020")
EDITION_25 = re.compile(r"Bb2025|bb2025|BB2025")


def edition_of(src, pos, fn):
    """'bb2025' | 'other' | 'shared' for a site, from the conditions and fn name around it."""
    if fn is None:
        return "shared", []
    conds = []
    verdict = "shared"
    if EDITION_OTHER.search(fn[3]) and not EDITION_25.search(fn[3]):
        return "other", ["fn " + fn[3]]
    if EDITION_25.search(fn[3]):
        verdict = "bb2025"
    for (hdr, open_i, hdr_start) in enclosing_blocks(src, pos, fn[1]):
        h = " ".join(hdr.split())
        if not h:
            continue
        is_else = re.fullmatch(r"else", h) is not None
        if is_else:
            # the condition of the `if` this `else` closes
            k = hdr_start
            while k > fn[1] and src.code[k] != "}":
                k -= 1
            o = S.match_back(src.code, k, "{", "}")
            prev = enclosing_header(src, o, fn[1])
            h = "else of: " + prev
            if EDITION_25.search(prev) and not EDITION_OTHER.search(prev) and "!=" not in prev and "==" in prev:
                return "other", [h]
            if EDITION_OTHER.search(prev) and not EDITION_25.search(prev) and "!=" in prev:
                return "other", [h]
        else:
            if re.search(r"\b(if|match|=>|while)\b|=>", h) or "=>" in h:
                has_o, has_25 = EDITION_OTHER.search(h), EDITION_25.search(h)
                neg = "!=" in h or re.search(r"!\s*matches!", h)
                if has_o and not has_25 and not neg:
                    return "other", [h]
                if has_25 and not has_o and neg:
                    return "other", [h]
                if has_25 and not neg:
                    verdict = "bb2025"
        if re.match(r"(else of:|if\b|else if\b|match\b|for\b|while\b)", h) or "=>" in h:
            conds.append(h)
    return verdict, conds


def enclosing_header(src, open_i, stop):
    j = open_i
    d = 0
    code = src.code
    while j > stop:
        j -= 1
        c2 = code[j]
        if c2 in ")]":
            d += 1
        elif c2 in "([":
            if d == 0:
                break
            d -= 1
        elif c2 in ";{}" and d == 0:
            break
    return " ".join(re.sub(r"//[^\n]*", "", src.raw[j + 1:open_i]).split())


def name_of_arg(src, fn, raw_arg, pos):
    """A modifier name from its first argument: a literal, or the format! behind a variable."""
    a = raw_arg.strip()
    m = re.match(r'^&?"((?:[^"\\]|\\.)*)"(?:\.\w+\(\))*$', a)
    if m:
        return m.group(1), True
    m = re.match(r'^&?format!\(\s*"((?:[^"\\]|\\.)*)"', a)
    if m:
        return m.group(1) + "  (format)", True
    v = re.match(r"^&?(\w+)(?:\.\w+\(\))*$", a)
    if v and fn:
        body_raw = src.raw[fn[1]:pos]
        body = src.code[fn[1]:pos]
        best = None
        for bm in re.finditer(r"\blet\s+(?:mut\s+)?" + re.escape(v.group(1)) + r"\b[^=;]*=", body):
            best = bm
        if best:
            end = body.find(";", best.end())
            stmt = body_raw[best.end():end if end >= 0 else len(body_raw)]
            lits = re.findall(r'"((?:[^"\\]|\\.)*)"', stmt)
            lits = [l for l in lits if l.strip()]
            if lits:
                return " / ".join(lits[:4]) + "  (built: `%s`)" % v.group(1), True
        if re.search(r"\b" + re.escape(v.group(1)) + r"\s*:", fn[6]):
            return "(parameter `%s` of `%s`)" % (v.group(1), fn[3]), False
    return "(expression `%s`)" % squeeze(a, 50), False


def modifier_rows(srcs):
    rows, skipped = [], []
    for src in srcs:
        if src.zone not in ("rules", "model"):
            continue
        for m in MOD_CTOR.finditer(src.code):
            tname = m.group(1)
            if NOT_ROLL.match(tname) or tname == "Self":
                continue
            if re.search(r"\bfn\s+$", src.code[max(0, m.start() - 8):m.start()]):
                continue
            p = m.end() - 1
            raw_args, e = S.arg_list(src.raw, p)
            if not raw_args:
                continue
            fn = src.fn_at(m.start())
            name, named = name_of_arg(src, fn, raw_args[0], m.start())
            if not named:
                lits = [l for l in re.findall(r'"((?:[^"\\]|\\.)*)"', raw_args[0]) if l.strip()]
                if not lits:
                    continue        # a wrapper that passes a name through, not a named roll modifier
                name = " / ".join(lits[:4]) + "  (expression)"
            if not name.strip():
                continue            # the empty default value of the modifier type
            value = "variable"
            for a in raw_args[1:]:
                a2 = a.strip()
                if a2.startswith('"') or "to_string" in a2 or "format!" in a2 or a2.startswith("report"):
                    continue        # a second (report) name
                if re.fullmatch(r"-?\d+", a2):
                    value = "%+d" % int(a2) if int(a2) else "0"
                elif re.fullmatch(r"-?\(?[a-z_][\w.]*(?: as i32)?\)?", a2) and a2 not in ("true", "false"):
                    value = "`%s`" % a2
                else:
                    value = "variable"
                break
            # predicate that follows the constructor
            tail = src.code[e + 1:e + 40]
            pred = ""
            pm = re.match(r"\s*\.\s*with_predicate\s*\(", tail)
            if pm:
                ps = e + 1 + pm.end() - 1
                pe = S.match_fwd(src.code, ps, "(", ")")
                pred = squeeze(src.raw[ps + 1:pe], 170)
            ed, conds = edition_of(src, m.start(), fn)
            rules_args = {a.strip() for a in raw_args if re.fullmatch(r"\s*Rules::\w+\s*", a)}
            if rules_args & {"Rules::Bb2016", "Rules::Bb2020"}:
                ed = "other"
            elif "Rules::Bb2025" in rules_args:
                ed = "bb2025"
            rt = roll_type(tname, src.rel)
            if tname in ("Modifier", "RollModifier"):
                fname = fn[3] if fn else ""
                before = src.code[max(0, m.start() - 200):m.start()]
                cn = re.findall(r"\bconst\s+(\w+)\s*:", before)
                ctx = " ".join(conds)
                if "casualty" in src.rel:
                    rt = "casualty"
                elif "jump_up" in src.rel:
                    rt = "jump up"
                elif re.search(r"armou?r", fname) or (cn and cn[-1].startswith("ARMOR")):
                    rt = "armour"
                elif (re.search(r"injury", fname) and fname != "handle_injury") or (cn and cn[-1].startswith("INJURY")):
                    rt = "injury"
                elif "!self.ctx.armor_broken" in ctx:
                    rt = "armour"
                elif "self.ctx.armor_broken" in ctx:
                    rt = "injury"
                elif "/injury" in src.rel:
                    rt = "armour or injury (injury type)"
            const_name = None
            if fn is None:
                cm = re.findall(r"\b(?:const|static)\s+(\w+)\s*:", src.code[max(0, m.start() - 200):m.start()])
                const_name = cm[-1] if cm else None
            row = dict(const=const_name, roll=rt, name=name, value=value, type=tname + "::" + m.group(2),
                       loc=src.loc(m.start()), rel=src.rel, fn=(fn[3] if fn else "?"),
                       owner=(fn[4] if fn and fn[4] else ""), pred=pred,
                       conds=[squeeze(c, 110) for c in conds[:3]], edition=ed,
                       raw=src.raw[max(0, m.start() - 600):e + 400], pos=m.start())
            if ed == "other":
                skipped.append(row)
            else:
                rows.append(row)
    return rows, skipped


# ───────────────────────────── (c) properties ─────────────────────────────

PROP_CALL = re.compile(r"\b(has_skill_property\w*|has_unused_skill\w*|has_skill_to_cancel_property\w*|"
                       r"skill_id_with_property\w*|get_skill_with_property\w*|get_unused_skill_with_property\w*|"
                       r"has_unused_skill_with_property\w*|get_skill_int_value\w*|mark_used_property|"
                       r"has_property\w*|has_skill_with_property\w*|get_skill_cancelling\w*|"
                       r"cancels_property\w*|skill_with_property\w*|find_skill_with_property\w*)\s*\(")


def property_sites(srcs, named):
    """{property java name: {'const': [loc], 'lit': [loc]}} for live rules / model / agent code."""
    by_value = {v: k for k, v in named.items()}
    out = defaultdict(lambda: defaultdict(list))
    skip = re.compile(r"(enums/skill_id\.rs|model/property/|factory/ruleset_skill|factory/skill_factory)")
    for src in srcs:
        if src.zone not in ("rules", "model", "agent") or skip.search(src.rel):
            continue
        for m in re.finditer(r"\bNamedProperties::(\w+)", src.code):
            c = m.group(1)
            if c in named:
                out[named[c]]["const"].append((src.loc(m.start()), src.zone))
        for m in re.finditer(r'"([A-Za-z][A-Za-z0-9]*)"', src.raw):
            if src.code[m.start()] != '"':
                continue            # inside a comment or a test item
            v = m.group(1)
            if v in by_value:
                out[v]["lit"].append((src.loc(m.start()), src.zone))
    return out


# ───────────────────────────── (d) direct SkillId checks ─────────────────────────────

# skills whose name is also the name of a basic action: `step_block_*`, `step_pass`, `step_catch_*`
# and `step_kick*` are the action's steps, not the skill's
ACTION_WORDS = {"Block", "Pass", "Catch", "Kick"}


def skill_id_sites(srcs):
    """{SkillId: [(loc, kind, zone)]}; kind = has_skill | other."""
    out = defaultdict(list)
    skip = re.compile(r"(enums/skill_id\.rs|factory/ruleset_skill|factory/skill_factory|skill_behaviour/registry\.rs|"
                      r"enums/skill\.rs|model/skill/|json/|xml/|report/|ffb-mechanics/src/skills/mod\.rs)")
    for src in srcs:
        if src.zone not in ("rules", "model", "agent") or skip.search(src.rel):
            continue
        for m in re.finditer(r"\bSkillId::([A-Z]\w+)", src.code):
            pre = src.code[max(0, m.start() - 60):m.start()]
            if re.search(r"\bregister\s*\(\s*(registry\s*,\s*)?$", pre) or re.search(r"\bregister_into\s*\([^()]*$", pre):
                continue            # the skill's own registration
            kind = "has_skill" if re.search(r"\bhas_(unused_)?skill\w*\s*\(\s*&?\s*$", pre) or \
                re.search(r"\bhas_(unused_)?skill\w*\s*\([^()]*,\s*&?\s*$", pre) else "other"
            out[m.group(1)].append((src.loc(m.start()), kind, src.zone))
    return out


# ───────────────────────────── build ─────────────────────────────

def build():
    srcs, info = S.live_sources()
    base_skills, upstream = S.bb2025_skills()
    skills = base_skills + upstream
    skill_name = dict(skills)
    usage = S.bb2025_usage_types()
    props_of = S.bb2025_properties()
    named = S.named_properties()

    beh = behaviours()
    calls = hook_call_sites(srcs)
    mods, skipped = modifier_rows(srcs)
    psites = property_sites(srcs, named)
    sid_sites = skill_id_sites(srcs)

    L = []
    w = L.append
    w("# Fast core inventory F2.10: skill hooks, roll modifiers, skill properties (BB2025 live paths)")
    w("")
    w("Generated by `python -I scripts/fast_inv_hooks.py`; do not edit by hand. `--check` exits non-zero when")
    w("the source no longer produces this text and prints the rows that changed.")
    w("")
    w("Scanned code and the meaning of *live* are those of `docs/fast/state.md` (BB2025 dispatch of")
    w("`make_step_for`, no `bb2016/` / `bb2020/` directories apart from the step files BB2025 builds, no test")
    w("code). Paths are relative to `crates/`, with `ffb-engine/src` written `engine`, `ffb-mechanics/src`")
    w("`mechanics`, `ffb-model/src` `model`.")
    w("")

    # ── (a) ──
    w("## (a) Skill hook call sites")
    w("")
    w("A hook point is a `StepId` passed to `skill_behaviour::dispatch::execute_step_hooks` (every registered")
    w("skill's step modifiers that `applies_to` the step run in ascending `priority()`; a modifier that")
    w("returns `true` stops the chain) or to `handle_skill_command` (only the modifiers registered under the")
    w("skill the CLIENT_USE_SKILL command names, in registration order). The registry is")
    w("`SkillRegistry::build_bb2025` (`engine/skill_behaviour/registry.rs`). Equal priorities are ordered by")
    w("the registry's map iteration, which the source does not fix: the table lists them in registration")
    w("order and marks the tie.")
    w("")
    by_step = defaultdict(list)
    for (sid, kind, loc, rel) in calls:
        by_step[sid].append((kind, loc))
    impl_by_step = defaultdict(list)
    for r in beh:
        for st in r["steps"]:
            impl_by_step[st].append(r)
    all_steps = sorted(set(by_step) | set(impl_by_step))
    n_exec = sum(1 for c in calls if c[1] == "execute")
    n_cmd = sum(1 for c in calls if c[1] == "command")
    w("%d hook points; %d call sites in live code (%d `execute_step_hooks`, %d `handle_skill_command`); "
      "%d registered step modifiers and %d player-stat modifiers for %d skills." % (
          len(all_steps), len(calls), n_exec, n_cmd, sum(1 for r in beh if r["kind"] == "step"),
          sum(1 for r in beh if r["kind"] == "player stat"), len({r["skill"] for r in beh})))
    w("")
    w("| hook point (StepId) | execute call sites | command call sites | skills in dispatch order (priority; methods) |")
    w("|---|---|---|---|")
    for st in all_steps:
        ex = group_locs([loc for (k, loc) in by_step.get(st, []) if k == "execute"]) or "-"
        cm = group_locs([loc for (k, loc) in by_step.get(st, []) if k == "command"]) or "-"
        impls = sorted(impl_by_step.get(st, []), key=lambda r: (r["priority"] if r["priority"] is not None else 0, r["reg"]))
        prios = [r["priority"] for r in impls if "handle_execute_step" in r["methods"]]
        parts = []
        for r in impls:
            tie = " TIE" if "handle_execute_step" in r["methods"] and prios.count(r["priority"]) > 1 else ""
            meth = "+".join(x.replace("handle_", "").replace("_step", "") for x in r["methods"]) or "no handler"
            parts.append("%s (%s%s; %s)" % (r["skill"], "?" if r["priority"] is None else r["priority"], tie, meth))
        note = ""
        if not impls:
            note = "none registered for BB2025"
        if st not in by_step:
            note = "NOT CALLED from live code: " + (", ".join(parts) or "")
            parts = []
        w("| `%s` | %s | %s | %s |" % (st, ex, cm, md(", ".join(parts) or note) if not note or parts == [] else md(", ".join(parts))))
    w("")
    w("### Registered behaviours (registration order)")
    w("")
    w("| # | skill | behaviour | modifier | kind | hook points | priority | handlers | defined at |")
    w("|---|---|---|---|---|---|---|---|---|")
    for r in beh:
        w("| %d | %s | `%s` | `%s` | %s | %s | %s | %s | `engine/%s:%d` |" % (
            r["reg"] + 1, r["skill"], r["behaviour"], r["modifier"], r["kind"],
            ", ".join("`%s`" % s for s in r["steps"]) or "-",
            "-" if r["kind"] != "step" else ("?" if r["priority"] is None else r["priority"]),
            ", ".join(r["methods"]) or "-", r["file"], r["line"]))
    w("")
    w("### Call sites by file")
    w("")
    w("| file | calls |")
    w("|---|---|")
    by_file = defaultdict(list)
    for (sid, kind, loc, rel) in calls:
        by_file[loc.rpartition(":")[0]].append("%s `%s` :%s" % (kind, sid, loc.rpartition(":")[2]))
    for f in sorted(by_file):
        w("| `%s` | %s |" % (f, md("; ".join(by_file[f]))))
    w("")

    # ── (b) ──
    w("## (b) Roll modifiers")
    w("")
    w("Roll modifiers are not registered on skill classes in this engine: they are built by hand where a")
    w("roll is made (collections and factories in `mechanics/modifiers`, selection services in")
    w("`engine/util`, injury types in `engine/injury`). Each row is one constructor call")
    w("(`<X>Modifier::new*(name, value, ..)`) in live code. *condition* is the `.with_predicate(..)` closure")
    w("of the modifier when it has one, and the `if` / `match` / loop headers around the constructor call")
    w("(innermost first). Rows under a condition that names only BB2016 or BB2020 are left out")
    w("(%d rows, listed by count at the end); *edition* says `bb2025` when a condition or function name" % len(skipped))
    w("names BB2025 and `shared` otherwise. *refs* is the number of other live files that name the enclosing")
    w("type or function (`+own` = also called inside its own file): a bare `0` means nothing in live code was")
    w("found to call it. The generic `Modifier` type (`mechanics/modifiers/modifiers.rs`) carries armour and")
    w("injury modifiers as (name, value) pairs; its rows are sorted by the function they are built in.")
    w("")
    # reference counts of the enclosing type / fn
    ref_cache = {}

    def refs(row):
        key = row["owner"] if (row["owner"] and row["fn"] in ("new", "default", "build", "create")) else row["fn"]
        if row["owner"] and row["fn"] not in ("new", "default", "build", "create") and len(row["fn"]) < 6:
            key = row["owner"]
        if row["const"]:
            key = row["const"]
        ck = (key, row["rel"])
        if ck not in ref_cache:
            rx = re.compile(r"\b" + re.escape(key) + r"\b")
            n_other = sum(1 for s in srcs if s.rel != row["rel"] and s.zone in ("rules", "model") and rx.search(s.code))
            own = [s for s in srcs if s.rel == row["rel"]]
            own_calls = len(re.findall(r"\b" + re.escape(key) + r"\s*\(", own[0].code)) - 1 if own and key == row["fn"] else 0
            ref_cache[ck] = "%d%s" % (n_other, "+own" if own_calls > 0 else "")
        return key, ref_cache[ck]

    by_roll = defaultdict(list)
    for r in mods:
        by_roll[r["roll"]].append(r)
    order = ["dodge", "rush (go for it)", "pick-up", "catch", "pass", "interception", "jump", "jump up",
             "landing (right stuff)", "armour", "foul (armour roll)", "injury", "casualty", "block", "gaze",
             "stat-based roll", "temporary stat"]
    rolls = [x for x in order if x in by_roll] + sorted(x for x in by_roll if x not in order)
    w("| roll type | rows | distinct names |")
    w("|---|---|---|")
    for rt in rolls:
        w("| %s | %d | %d |" % (rt, len(by_roll[rt]), len({r["name"] for r in by_roll[rt]})))
    w("| **total** | %d | %d |" % (len(mods), len({(r["roll"], r["name"]) for r in mods})))
    w("")
    for rt in rolls:
        w("### %s" % rt)
        w("")
        w("| name | value | condition | edition | constructor | where (fn; refs) |")
        w("|---|---|---|---|---|---|")
        for r in sorted(by_roll[rt], key=lambda r: (loc_key(r["loc"]))):
            cond = []
            if r["pred"]:
                cond.append("predicate: `%s`" % r["pred"])
            for c in r["conds"]:
                cond.append("`%s`" % c)
            key, nref = refs(r)
            w("| %s | %s | %s | %s | `%s` | `%s` (`%s`; %s) |" % (
                md(r["name"]), r["value"], md(" ← ".join(cond)) or "always (when the list is consulted)", r["edition"],
                r["type"], r["loc"], key, nref))
        w("")
    w("### Rows left out as BB2016 / BB2020 only")
    w("")
    sk = defaultdict(int)
    for r in skipped:
        sk[r["loc"].rpartition(":")[0]] += 1
    w("| file | rows |")
    w("|---|---|")
    for f in sorted(sk):
        w("| `%s` | %d |" % (f, sk[f]))
    w("")

    # ── (c) ──
    w("## (c) Skill properties")
    w("")
    w("`SkillId::properties_for(Rules::Bb2025)`: the edition arm when one exists, else the edition-neutral")
    w("`properties()`. %d skills from `RULESET_SKILL_NAMES` (%d distinct ids) plus %d from `UPSTREAM_SKILL_NAMES`." % (
        len(base_skills), len({s for s, _ in base_skills}), len(upstream)))
    w("")
    w("| # | skill (Java name) | SkillId | usage | properties |")
    w("|---|---|---|---|---|")
    allprops = defaultdict(list)
    for i, (sid, name) in enumerate(skills):
        ps = props_of(sid)
        for p in ps:
            allprops[p].append(sid)
        w("| %d | %s%s | `%s` | %s | %s |" % (i + 1, md(name), " (upstream)" if i >= len(base_skills) else "", sid,
                                           usage(sid), ", ".join("`%s`" % p for p in ps) or "-"))
    w("")
    w("### Read sites per property")
    w("")
    w("A read site is a `NamedProperties::CONST` reference or the property's name as a string literal in")
    w("live code (rules, model and agent zones; the definition tables in `enums/skill_id.rs` and")
    w("`model/property/` are not counted). Properties of BB2025 skills with no read site are the ones")
    w("no live code asks for.")
    w("")
    w("| property | BB2025 skills | rules+model sites | agent sites | files |")
    w("|---|---|---|---|---|")
    prop_names = sorted(set(allprops) | set(psites))
    n_unread = 0
    for p in prop_names:
        sites = psites.get(p, {})
        both = sites.get("const", []) + sites.get("lit", [])
        rm = sorted({l for (l, z) in both if z != "agent"}, key=loc_key)
        ag = sorted({l for (l, z) in both if z == "agent"}, key=loc_key)
        if not allprops.get(p):
            continue
        if not rm and not ag:
            n_unread += 1
        files = sorted({l.rpartition(":")[0] for l in rm})
        w("| `%s` | %s | %d | %d | %s |" % (p, ", ".join(allprops[p]), len(rm), len(ag),
                                           md(", ".join(f.rsplit("/", 1)[-1] for f in files[:8]) + (" …" if len(files) > 8 else "")) or "-"))
    w("")
    orphan = [p for p in prop_names if not allprops.get(p)]
    w("%d properties are carried by BB2025 skills, %d of them have no read site. Properties read in live" % (
        len([p for p in prop_names if allprops.get(p)]), n_unread))
    w("code that no BB2025 skill carries (%d): %s" % (len(orphan), ", ".join("`%s` (%d)" % (
        p, len({l for (l, z) in psites[p].get("const", []) + psites[p].get("lit", [])})) for p in orphan) or "-"))
    w("")

    # ── (d) ──
    w("## (d) Skill -> where it acts")
    w("")
    w("Per skill: its hook points (a), the roll-modifier rows whose name is the skill's name or whose")
    w("condition names its `SkillId` or one of its properties (b), the read sites of its properties (c),")
    w("and every direct `SkillId::X` reference in live rules, model and agent code (`H` = inside a")
    w("`has_skill(..)` call; other references are comparisons, `mark_skill_used`, report arguments, match")
    w("arms). The class column sorts the skills for porting: *hook* = has a registered step modifier,")
    w("*own step* = a live step file is named after the skill, *modifier* = named by roll-modifier rows,")
    w("*property* = reached through property checks, *id* = checked directly by id, *none* = nothing found.")
    w("")
    step_files = sorted(info["step_live"])
    hooks_by_skill = defaultdict(list)
    for r in beh:
        if r["kind"] == "step":
            hooks_by_skill[r["skill"]].append("%s(%s)" % ("/".join(r["steps"]) or "?", "?" if r["priority"] is None else r["priority"]))
        elif r["kind"] == "player stat":
            hooks_by_skill[r["skill"]].append("player-stat modifier")

    def snake(s):
        return re.sub(r"(?<!^)(?=[A-Z])", "_", s).lower()

    w("| skill | class | hook points | own step files | modifier rows | property read sites | direct SkillId references |")
    w("|---|---|---|---|---|---|---|")
    class_count = defaultdict(int)
    summary = []
    for (sid, name) in skills:
        ps = props_of(sid)
        # modifiers
        mrows = []
        lname = name.lower()
        for r in mods:
            n0 = r["name"].lower()
            n0 = n0.split("  (")[0]
            hit = n0 == lname or re.match(re.escape(lname) + r"( st\b| [+-]?\d)", n0) is not None \
                or n0.replace(" ", "") == sid.lower() or n0.rstrip("s") == lname.rstrip("s")
            if not hit:
                ctx = r["pred"] + " " + " ".join(r["conds"])
                if re.search(r"SkillId::" + sid + r"\b", ctx):
                    hit = True
                else:
                    for p in ps:
                        c = [k for k, v in named.items() if v == p]
                        if (c and re.search(r"NamedProperties::" + c[0] + r"\b", ctx)) or ('"%s"' % p) in ctx:
                            hit = True
                            break
            if hit:
                mrows.append(r)
        mg = defaultdict(list)
        for r in mrows:
            mg[(r["roll"], r["value"])].append(r["loc"])
        mparts = []
        for (roll, value) in sorted(mg):
            files = sorted({l.rpartition(":")[0].rsplit("/", 1)[-1] for l in mg[(roll, value)]})
            mparts.append("%s %s ×%d (%s%s)" % (roll, value, len(mg[(roll, value)]), ", ".join(files[:3]),
                                                 " …" if len(files) > 3 else ""))
        mtxt = "; ".join(mparts)
        # properties
        ptxt = []
        pn = 0
        for p in ps:
            sites = psites.get(p, {})
            cnt = len({l for (l, z) in sites.get("const", []) + sites.get("lit", []) if z != "agent"})
            pn += cnt
            ptxt.append("`%s` %d" % (p, cnt))
        # direct ids
        ds = sid_sites.get(sid, [])
        d_rules = [(l, k) for (l, k, z) in ds if z != "agent"]
        g = defaultdict(list)
        for (l, k) in sorted(set(d_rules), key=lambda x: (loc_key(x[0]), x[1])):
            f, _, ln = l.rpartition(":")
            g[f].append(ln + ("H" if k == "has_skill" else ""))
        dtxt = "; ".join("%s:%s" % (f.replace("engine/step/", "step/").replace("engine/skill_behaviour/", "sb/"), ",".join(g[f])) for f in sorted(g))
        nfiles = len(g)
        # own steps
        sn = snake(sid)
        own = [] if sid in ACTION_WORDS else [
            f for f in step_files
            if re.search(r"/step_(init_|end_|select_|resolve_|first_move_|second_move_)?" + re.escape(sn) + r"(_\w+)?\.rs$", f)]
        cls = []
        if any(r["kind"] == "step" for r in beh if r["skill"] == sid):
            cls.append("hook")
        if any(r["kind"] == "player stat" for r in beh if r["skill"] == sid):
            cls.append("stat")
        if own:
            cls.append("own step")
        if mrows:
            cls.append("modifier")
        if pn:
            cls.append("property")
        if d_rules:
            cls.append("id")
        if not cls:
            cls = ["none"]
        class_count[" + ".join(cls)] += 1
        summary.append((sid, cls, len(d_rules), nfiles, pn, len(mrows), len(own)))
        w("| %s | %s | %s | %s | %s | %s | %s |" % (
            sid, " + ".join(cls), ", ".join(hooks_by_skill.get(sid, [])) or "-",
            ", ".join("`%s`" % f.replace("step/", "", 1) for f in own) or "-", md(mtxt) or "-",
            ", ".join(ptxt) or "-",
            (("%d refs in %d files: " % (len(d_rules), nfiles)) + dtxt) if d_rules else "-"))
    w("")
    w("### Porting classes")
    w("")
    w("| class | skills |")
    w("|---|---|")
    for c in sorted(class_count, key=lambda c: (-class_count[c], c)):
        w("| %s | %d |" % (c, class_count[c]))
    w("")
    only_mod = sorted(s for (s, cls, *_r) in summary if cls == ["modifier"])
    only_prop = sorted(s for (s, cls, *_r) in summary if cls == ["property"])
    mod_prop = sorted(s for (s, cls, *_r) in summary if set(cls) <= {"modifier", "property"} and len(cls) == 2)
    none = sorted(s for (s, cls, *_r) in summary if cls == ["none"])
    own_step = sorted(s for (s, cls, *_r) in summary if "own step" in cls)
    many = sorted(((nf, nd, s) for (s, cls, nd, nf, *_r) in summary if nf >= 4), reverse=True)
    most = sorted(((nd, nf, s) for (s, cls, nd, nf, *_r) in summary if nd >= 10), reverse=True)
    w("- Skills acting only through roll-modifier rows (%d): %s" % (len(only_mod), ", ".join(only_mod) or "-"))
    w("- Skills acting only through property checks (%d): %s" % (len(only_prop), ", ".join(only_prop) or "-"))
    w("- Skills acting through modifier rows and property checks only (%d): %s" % (len(mod_prop), ", ".join(mod_prop) or "-"))
    w("- Skills with a step file of their own (%d): %s" % (len(own_step), ", ".join(own_step) or "-"))
    w("- Skills checked directly by id in four or more files (%d): %s" % (
        len(many), ", ".join("%s (%d files, %d refs)" % (s, nf, nd) for (nf, nd, s) in many) or "-"))
    w("- Skills with ten or more direct id references (%d): %s" % (
        len(most), ", ".join("%s (%d refs, %d files)" % (s, nd, nf) for (nd, nf, s) in most) or "-"))
    w("- Skills with nothing found in live code (%d): %s" % (len(none), ", ".join(none) or "-"))
    w("")
    w("## Parsing limits")
    w("")
    w("- (a) A call whose step id is not a `StepId::X` literal is listed as `dynamic`. Priorities are read")
    w("  from `fn priority` bodies that are one integer literal (or the registry argument for the dodging")
    w("  behaviour); the default is the trait's.")
    w("- (b) Only constructor calls are found. A modifier whose value or name is computed is shown with the")
    w("  expression; names built by `format!` in a loop (`1 Tacklezone` .. `n Tacklezones`) appear once with")
    w("  the literals of the building statement. The condition is source text cut to length, not an")
    w("  evaluated predicate: read the site for the exact rule. Edition gating is recognised only from")
    w("  `Rules::Bb20xx` / `bb20xx` in the function name and in enclosing `if` / `match` headers (and the")
    w("  `else` of such an `if`); a function that is only ever called for another edition is not excluded,")
    w("  which is what the *refs* number is for. Value-less marker modifiers show `0`.")
    w("- (b) Strength and assist arithmetic for blocks (`server_util_block.rs`, `block_dice_count`) uses no")
    w("  modifier objects and is not in this table; see the property and SkillId columns of (d).")
    w("- (c) A property name used as a string literal for another purpose would be counted as a read site.")
    w("  Sites inside generic helpers (`has_skill_property(name)`) count once, at the caller that names the")
    w("  property.")
    w("- (d) Modifier rows are matched to a skill by name (the row name equals or starts with the skill's")
    w("  Java name) or by a `SkillId` / property named in the row's condition text; a modifier guarded by")
    w("  a check further up the function is missed. Own step files are matched by file name")
    w("  (`step_[init_|end_|select_|resolve_]<skill>[_*].rs`); Block, Pass, Catch and Kick are left out there")
    w("  because their names are action names. A skill handled inside a shared step (Frenzy in the block")
    w("  sequence, Guard in the assist count) shows only as *property*. References from the agent zone and")
    w("  the static skill table `mechanics/skills/mod.rs` are not listed.")
    w("")
    return "\n".join(L) + "\n"


def main():
    text = build()
    if "--check" in sys.argv:
        old = OUT.read_text(encoding="utf-8").replace("\r\n", "\n") if OUT.exists() else ""
        if old == text:
            print("fast_inv_hooks: docs/fast/hooks.md matches the source")
            return 0
        diff = [d for d in difflib.unified_diff(old.split("\n"), text.split("\n"), "checked-in", "regenerated", lineterm="", n=0)
                if d[:1] in "+-" and d[:3] not in ("+++", "---")]
        print("fast_inv_hooks: docs/fast/hooks.md is out of date; %d changed rows:" % len(diff))
        for d in diff[:200]:
            print(d[:400].encode("ascii", "replace").decode())
        if len(diff) > 200:
            print("... %d more" % (len(diff) - 200))
        return 1
    OUT.parent.mkdir(parents=True, exist_ok=True)
    with open(OUT, "w", encoding="utf-8", newline="\n") as fh:
        fh.write(text)
    print("fast_inv_hooks: wrote %s (%d lines)" % (OUT.relative_to(ROOT).as_posix(), text.count("\n")))
    return 0


if __name__ == "__main__":
    sys.exit(main())
