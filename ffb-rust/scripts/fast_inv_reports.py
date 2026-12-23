#!/usr/bin/env python3
"""F2.11 inventory: report kinds and GameEvent variants live under BB2025 -> docs/fast/reports.md.

    python -I scripts/fast_inv_reports.py            regenerate the table
    python -I scripts/fast_inv_reports.py --check    exit 1 when the source no longer matches it
"""
import importlib.util
import re
import sys
from pathlib import Path

_spec = importlib.util.spec_from_file_location("fast_inv_prompts", Path(__file__).with_name("fast_inv_prompts.py"))
lib = importlib.util.module_from_spec(_spec)
sys.modules["fast_inv_prompts"] = lib
_spec.loader.exec_module(lib)

OUT = lib.ROOT / "docs" / "fast" / "reports.md"
MODULES = ("bb2016", "bb2020", "bb2025", "mixed")
SKIP_SOURCES = {"ffb-model/report/report_factory.rs", "ffb-model/report/report_factory_table.rs"}
BASE_FIELDS = [("player_id", "Option<String>"), ("successful", "bool"), ("roll", "i32"),
               ("minimum_roll", "i32"), ("re_rolled", "bool"), ("roll_modifier_names", "Vec<String>")]


# ───────────────────────────── key-field marking ─────────────────────────────

def field_tag(name, ty):
    """Class of a report / event field; '' = non-key."""
    n, t = name.lower(), ty.replace(" ", "")
    if "ReRollSource" in t or re.search(r"re_?roll_source", n):
        return "rr-src"
    if "FieldCoordinate" in t or re.search(r"coord|square", n):
        return "coord"
    if re.search(r"modifier", n) and t != "bool":
        return "mods"
    if re.search(r"knockout_recover|heat_exhaustion", n):
        return "pid+roll"
    if re.search(r"(^|_)team(_id)?s?$|team_id|^coach|_coach$", n) and "String" in t:
        return "team"
    if re.search(r"card|skill|prayer|inducement|position|keyword|action|message|status|type$", n):
        return ""
    if "PlayerId" in t or (re.search(r"(_id|_ids)$|player|attacker|defender|catcher|thrower|victim|target$", n)
                           and ("String" in t)):
        return "pid"
    if re.search(r"minimum|(^|_)target(_number)?$|needed|required", n) and re.search(r"i32|u8|u32|i64|usize", t):
        return "min"
    if re.search(r"roll|dice|die(_|$)|d6|d8|d16|d3|direction_roll", n) and re.search(r"i32|u8|u32|i64|usize", t) \
            and not re.search(r"re_?rolls?_(lost|stolen|saved|left)|^re_?rolls?$", n):
        return "roll"
    if t == "bool" and re.search(r"success|fumble|failed|failure|escaped|confused|^won$|_won$|saved|knock|prone$|passed|caught|banned|^used$", n):
        return "ok"
    if "Direction" in t and "roll" not in n:
        return "coord"
    return ""


def fmt_fields(fields):
    if not fields:
        return "-"
    out = []
    for n, t in fields:
        tag = field_tag(n, t)
        out.append(f"`{n}: {t}`" + (f" **[{tag}]**" if tag else ""))
    return "; ".join(out)


# ───────────────────────────── report structs ─────────────────────────────

def report_module(f):
    parts = f.rel.split("/")          # report/<mod>/file.rs or report/file.rs
    return parts[1] if len(parts) == 3 and parts[1] in MODULES else "root"


def parse_structs(model):
    """[(module, struct, fields, [ReportId], file key)] for every struct with `impl IReport`."""
    out = []
    for f in sorted(model.files.values(), key=lambda f: f.key):
        if f.crate != "ffb-model" or not f.rel.startswith("report/") or f.cls in ("test", "uncompiled"):
            continue
        for im in re.finditer(r"\bimpl\s+(?:\w+::)*IReport\s+for\s+(\w+)\s*\{", f.code):
            name = im.group(1)
            body = f.code[im.end() - 1:lib.match_close(f.code, im.end() - 1)]
            gm = re.search(r"\bfn\s+get_id\b[^{]*\{", body)
            ids = []
            if gm:
                gb = body[gm.end() - 1:lib.match_close(body, gm.end() - 1)]
                ids = sorted(set(re.findall(r"ReportId::(\w+)", gb)))
            sm = re.search(r"\bstruct\s+" + re.escape(name) + r"\s*(\{|\(|;)", f.noc)
            fields = []
            if sm and sm.group(1) == "{":
                b = sm.end() - 1
                fields = lib.parse_fields(f.noc[b + 1:lib.match_close(f.noc, b) - 1])
            elif sm and sm.group(1) == "(":
                b = sm.end() - 1
                tys = lib.split_top(lib.strip_attrs(f.noc[b + 1:lib.match_close(f.noc, b) - 1]))
                fields = [(str(i), re.sub(r"^pub\s+", "", t)) for i, t in enumerate(tys)]
            out.append([report_module(f), name, fields, ids, f.key])
    # embedded reports: `base: ReportSkillRoll` and `base: <another report struct>` are flattened
    table = {(s[0], s[1]): s for s in out}
    names = {}
    for s in out:
        names.setdefault(s[1], []).append(s[0])

    def flatten(s, depth=0):
        f = model.files[s[4]]
        imps = file_imports(f)
        flat = []
        for n, t in s[2]:
            tn = t.split("::")[-1]
            if tn == "ReportSkillRoll":
                flat.extend((n + "." + bn, bt) for bn, bt in BASE_FIELDS)
                continue
            cand = [segs for _p, loc, segs in imps if loc == tn]
            real = cand[0][-1] if cand else tn
            mod = path_module(cand[0]) if cand else (path_module(t.split("::")) or s[0])
            inner = table.get((mod, real))
            if inner is not None and inner is not s and depth < 3:
                flat.extend((n + "." + a, b) for a, b in flatten(inner, depth + 1))
                embedded.setdefault((mod, real), []).append(f"{s[1]} ({s[0]})")
            else:
                flat.append((n, t))
        return flat

    global embedded
    embedded = {}
    res = [(s[0], s[1], flatten(s), s[3], s[4]) for s in out]
    return res


embedded = {}


# ───────────────────────────── constructor sites ─────────────────────────────

def expand_use_alias(text):
    """Flat [(path segments, local name)] of one `use` tree; local name '*' for a glob."""
    text = re.sub(r"\s+", " ", text.strip())
    out = []

    def rec(prefix, t):
        t = t.strip()
        if not t:
            return
        b = t.find("{")
        if b < 0:
            am = re.search(r"\s+as\s+(\w+)$", t)
            alias = am.group(1) if am else None
            if am:
                t = t[:am.start()]
            segs = [s for s in (prefix + t).replace(" ", "").split("::") if s]
            if not segs:
                return
            if segs[-1] == "self":
                segs = segs[:-1]
            out.append((segs, alias or segs[-1]))
            return
        head = t[:b]
        end = lib.match_close(t, b)
        inner = t[b + 1:end - 1]
        for part in lib.split_top(inner):
            rec(prefix + head, part)

    rec("", text)
    return out


def file_imports(f):
    """[(pos, local name, path segments)] for every `use` in the file, in source order."""
    imps = []
    for m in lib._USE.finditer(f.code):
        for segs, local in expand_use_alias(m.group(1)):
            imps.append((m.start(), local, segs))
    return imps


def path_module(segs):
    """Report module named by a path, or None when the path does not go through `report`."""
    if "report" not in segs:
        return None
    i = len(segs) - 1 - segs[::-1].index("report")
    nxt = segs[i + 1] if i + 1 < len(segs) else ""
    return nxt if nxt in MODULES else "root"


EDFN_MARK = "in fn "
_SITE = re.compile(r"(?<![\w:])((?:\w+::)*)(Report\w+)\s*(?:::\s*([a-z_]\w*)\s*\(|(\{))")


def find_sites(model, by_name):
    """{(module, struct): {file key: [(line, how)]}} plus the unresolved list."""
    sites, unresolved = {}, []
    for f in model.live():
        if f.key in SKIP_SOURCES or (f.crate == "ffb-model" and f.rel.startswith("report/")):
            continue
        imps = None
        for m in _SITE.finditer(f.code):
            prefix, name, fn, brace = m.group(1), m.group(2), m.group(3), m.group(4)
            if fn in ("from_json", "from_json_value"):
                continue
            if brace:
                k = m.start() - 1
                while k >= 0 and f.code[k].isspace():
                    k -= 1
                before = f.code[max(0, k - 5):k + 1]
                if before.endswith("->") or re.search(r"\b(for|impl|struct|enum|trait|mod|as)$", before) or before.endswith(":"):
                    continue
                if lib.use_kind(f.code, m.start(), m.end() - 1) == "pattern":
                    continue
            if imps is None:
                imps = file_imports(f)
            segs = [s for s in prefix.split("::") if s]
            real, module = name, None
            full = None
            if segs:
                head = segs[0]
                if head in ("crate", "self", "super") or head in lib.CRATE_IDENT:
                    full = segs + [name]
                else:
                    cand = [s for p, loc, s in imps if loc == head and p <= m.start()] or [s for p, loc, s in imps if loc == head]
                    full = (cand[-1] if cand else []) + segs[1:] + [name]
                    if not cand and head in MODULES:
                        full = ["report"] + segs + [name]
                module = path_module(full)
            else:
                cand = [(p, s) for p, loc, s in imps if loc == name]
                before = [c for c in cand if c[0] <= m.start()]
                pick = (before[-1] if before else (cand[0] if cand else None))
                if pick:
                    full = pick[1]
                    real = full[-1]
                    module = path_module(full)
            options = by_name.get(real, [])
            if not options:
                continue                      # not a report struct (ReportId, ReportList, a local type)
            if module is None or module not in options:
                globs = [path_module(s) for p, loc, s in imps if loc == "*"]
                gl = [g for g in globs if g in options]
                if len(options) == 1:
                    module = options[0]
                elif len(set(gl)) == 1:
                    module = gl[0]
                else:
                    unresolved.append((f.key, f.line(m.start()), real, options))
                    continue
            how = "literal" if brace else fn
            efn = lib.enclosing_fn(f, m.start())
            if re.search(r"bb20(16|20)", efn):
                how = EDFN_MARK + efn
            sites.setdefault((module, real), {}).setdefault(f.key, []).append((f.line(m.start()), how))
    return sites, unresolved


def cell(model, fmap, classes):
    parts = []
    for k in sorted(fmap):
        if model.files[k].cls not in classes:
            continue
        lines = sorted(l for l, _h in fmap[k])
        hows = sorted({h for _l, h in fmap[k]} - {"new"})
        parts.append(f"{lib.short(k)}:{','.join(str(l) for l in lines)}" + (f" ({'/'.join(hows)})" if hows else ""))
    return ", ".join(parts) or "-"


# ───────────────────────────── game events ─────────────────────────────

def bridge_map(model):
    """{GameEvent variant: [ReportId]} for `drain_report_events`."""
    drv = model.files["ffb-engine/step/driver.rs"]
    m = re.search(r"\bfn\s+drain_report_events\b[^{]*\{", drv.code)
    if not m:
        return {}, (0, 0)
    b = m.end() - 1
    e = lib.match_close(drv.code, b)
    body = drv.code[b:e]
    arms = [(a.start(), re.findall(r"ReportId::(\w+)", a.group(0)))
            for a in re.finditer(r"ReportId::\w+\s*(?:\|\s*ReportId::\w+\s*)*=>", body)]
    out = {}
    for g in re.finditer(r"GameEvent::(\w+)", body):
        cur = [ids for pos, ids in arms if pos < g.start()]
        if cur:
            for i in cur[-1]:
                if i not in out.setdefault(g.group(1), []):
                    out[g.group(1)].append(i)
    return out, (b, e)


def build(model):
    structs = parse_structs(model)
    by_name = {}
    for mod, name, _f, _ids, _k in structs:
        by_name.setdefault(name, []).append(mod)
    sites, unresolved = find_sites(model, by_name)

    rid_file = model.files["ffb-model/report/report_id.rs"]
    rid_enum = [v for v, _k, _f in lib.parse_enum(rid_file.noc, "ReportId")]
    rid_names = dict(re.findall(r"ReportId::(\w+)\s*=>\s*\"(\w+)\"", rid_file.noc))

    L = ["# F2.11 Report kinds and game events (BB2025)", "",
         "Generated by `scripts/fast_inv_reports.py`; `--check` compares this file with the source.", "",
         "Liveness classes (`step`, `shared`, `ref`) are those of `docs/fast/prompts.md`, section *Liveness basis*.", "",
         "## Key-field marks", "",
         "A field is **key** (it has to be equal between the engines for the report to count as the same) when it "
         "carries one of the marks below; an unmarked field is non-key. The marks are assigned from the field name "
         "and type by `field_tag` in the script.", "",
         "| mark | meaning |", "|---|---|",
         "| `pid` | player id (or a list of them) |",
         "| `team` | team id / coach (added to the task's list: it decides whose roll it is) |",
         "| `roll` | a rolled value or a list of dice |",
         "| `min` | minimum roll / target number |",
         "| `mods` | roll-modifier name list |",
         "| `ok` | success / outcome flag |",
         "| `coord` | square or direction |",
         "| `rr-src` | re-roll source |",
         "| `pid+roll` | list of nested records that hold a player id and a roll (`KnockoutRecovery`, `HeatExhaustion`) |", "",
         "Not marked, by the task's definition, but compared by the Java report stream all the same: `re_rolled`, "
         "and outcome values held as an enum or a name (`player_state`, `serious_injury`, `kickoff_result`, "
         "`passing_distance`, `result`, `skill`, `injury_type`, `weather`).", ""]

    # (a)
    rows, live_n, ref_only, dead, ed_fn, emb_only = [], 0, 0, [], [], []
    for mod, name, fields, ids, key in sorted(structs, key=lambda s: (s[1], s[0])):
        fmap = sites.get((mod, name), {})
        st = cell(model, fmap, ("step",))
        sh = cell(model, fmap, ("shared",))
        rf = cell(model, fmap, ("ref",))
        live_hows = [h for k, v in fmap.items() if model.files[k].cls in ("step", "shared") for _l, h in v]
        emb = embedded.get((mod, name))
        if live_hows and all(h.startswith(EDFN_MARK) for h in live_hows):
            status = "edition-named fn only"
            ed_fn.append(f"{name} ({mod})")
        elif live_hows:
            status = "live"
            live_n += 1
        elif rf != "-":
            status = "ref only"
            ref_only += 1
        elif emb:
            status = "embedded in " + ", ".join(sorted(set(emb))) + " only"
            emb_only.append(f"{name} ({mod})")
        else:
            status = "**never constructed live**"
            dead.append(f"{name} ({mod})")
        idtxt = ", ".join(f"`{i}`" + (f" \"{rid_names[i]}\"" if i in rid_names else "") for i in ids) or "?"
        rows.append(f"| {name} | {mod} | {idtxt} | {fmt_fields(fields)} | {st} | {sh} | {rf} | {status} |")
    L += ["## (a) Report kinds", "",
          f"{len(structs)} report structs (`impl IReport`) under `crates/ffb-model/src/report/`; **{live_n}** are built on a "
          f"live BB2025 path, {ref_only} only in `ref` files, {len(ed_fn)} only inside a function named for another "
          f"edition ({', '.join(ed_fn) or 'none'}), {len(emb_only)} only as the embedded base of another report "
          f"({', '.join(emb_only) or 'none'}), {len(dead)} never.", "",
          "A constructor site is `ReportX::new(` (or another associated function, named in brackets), or a struct "
          "literal `ReportX { .. }`, outside `#[cfg(test)]`, outside the report module itself and outside "
          "`report_factory*.rs` (the JSON readers). The module of a name used by several structs "
          "(`ReportInjury`, `ReportPickupRoll`, ...) is taken from the inline path or the nearest `use`. "
          "`base.*` fields are those of the embedded `ReportSkillRoll`. Cells are `file:line,line`.", "",
          "| struct | module | ReportId | fields | built in live step files | built in shared files | built in `ref` files | status |",
          "|---|---|---|---|---|---|---|---|"] + rows + [""]
    used_ids = {i for _m, _n, _f, ids, _k in structs for i in ids}
    no_struct = [i for i in rid_enum if i not in used_ids]
    L += [f"`ReportId` has {len(rid_enum)} values; {len(no_struct)} have no struct: "
          + (", ".join(f"`{i}`" for i in no_struct) or "none") + ".", ""]
    live_ids = sorted({i for mod, name, _f, ids, _k in structs for i in ids
                       if any(model.files[k].cls in ("step", "shared") for k in sites.get((mod, name), {}))})
    L += [f"Report ids with a live constructor: **{len(live_ids)}**.", ""]
    if unresolved:
        L += ["Constructor sites whose module could not be resolved (counted nowhere above):", ""]
        for k, ln, name, opts in sorted(unresolved):
            L.append(f"- {k}:{ln} `{name}` ({' / '.join(opts)})")
        L.append("")
    else:
        L += ["Every constructor site of an ambiguous struct name was resolved to one module.", ""]

    # indirect adds
    ind = []
    for f in model.live():
        if f.crate == "ffb-model" and f.rel.startswith("report/"):
            continue
        for m in re.finditer(r"\breport_list\s*\.\s*(add|add_boxed)\s*\(\s*([^\s(]+)", f.code):
            arg = m.group(2)
            if "Report" in arg:
                continue
            ind.append(f"{lib.short(f.key)}:{f.line(m.start())} `{m.group(1)}({arg.rstrip(');,')})`")
    L += [f"### `report_list.add(` sites whose argument is not a constructor ({len(ind)})", "",
          "The value is built earlier in the same function or handed in; its constructor is counted in the table above.", ""]
    L += [f"- {x}" for x in sorted(ind)] + [""]

    # (b)
    ev_file = model.files["ffb-model/events/game_event.rs"]
    variants = lib.parse_enum(ev_file.noc, "GameEvent")
    vnames = {v for v, _k, _f in variants}
    bridge, (bb, be) = bridge_map(model)
    prod = {}      # variant -> {file key: n}
    how = {}       # variant -> set of sinks
    for f in model.live():
        for v, kind, pos in lib.enum_uses(f, "GameEvent", vnames):
            if kind != "construct":
                continue
            if f.key == "ffb-engine/step/driver.rs" and bb <= pos < be:
                continue
            prod.setdefault(v, {}).setdefault(f.key, 0)
            prod[v][f.key] += 1
            back = f.code[max(0, pos - 160):pos]
            sm = re.findall(r"\.\s*(with_event|with_events|push|extend|insert)\s*\(|\b(vec)!\s*\[", back)
            sink = (sm[-1][0] or sm[-1][1]) if sm else "value"
            how.setdefault(v, set()).add(sink)
    rows, n_live, n_bridge, n_none = [], 0, 0, []
    for i, (v, _kind, fields) in enumerate(variants):
        fm = prod.get(v, {})
        st = lib.file_list({k: n for k, n in fm.items() if model.files[k].cls == "step"})
        sh = lib.file_list({k: n for k, n in fm.items() if model.files[k].cls == "shared"})
        rf = lib.file_list({k: n for k, n in fm.items() if model.files[k].cls == "ref"})
        br = ", ".join(f"`{x}`" for x in bridge.get(v, [])) or "-"
        direct = st != "-" or sh != "-"
        if direct:
            n_live += 1
        if br != "-":
            n_bridge += 1
        if direct and br != "-":
            status = "live + bridge"
        elif direct:
            status = "live"
        elif br != "-":
            status = "bridge only"
        elif rf != "-":
            status = "ref only"
        else:
            status = "**no live producer**"
            n_none.append(v)
        sinks = ", ".join(sorted(how.get(v, []))) or "-"
        rows.append(f"| {i} | {v} | {fmt_fields(fields)} | {st} | {sh} | {rf} | {br} | {sinks} | {status} |")
    L += ["## (b) GameEvent variants", "",
          f"{len(variants)} variants; **{n_live}** built directly in live code, {n_bridge} derived from a report by "
          f"`drain_report_events` (`step/driver.rs`), {len(n_none)} without any live producer.", "",
          "A producer is a non-test site that builds the variant (matches against it are left out). The *sink* column "
          "is the call the value is handed to (`with_event`, `push`, ...), read from the 160 characters before the "
          "site; `value` = bound to a variable or returned first. The bridge column names the `ReportId` arm of `drain_report_events` that builds the variant from a "
          "report. `GameEvent`s are coverage only: none is part of the state hash (comment above "
          "`drain_report_events`).", "",
          "| # | variant | fields | built in live step files | built in shared files | built in `ref` files | bridge from report | sink | status |",
          "|---|---|---|---|---|---|---|---|---|"] + rows + [""]
    L += ["Variants without a live producer: " + (", ".join(f"`{v}`" for v in n_none) or "none") + ".", ""]
    stats = {"structs": len(structs), "live_structs": live_n, "ref_only": ref_only, "dead": len(dead),
             "report_ids": len(rid_enum), "live_ids": len(live_ids), "unresolved": len(unresolved),
             "events": len(variants), "live_events": n_live, "bridge": n_bridge, "no_producer": len(n_none)}
    return L, stats


def main():
    check = "--check" in sys.argv[1:]
    model = lib.Model()
    lines, stats = build(model)
    rc = lib.emit(OUT, lines, check)
    print(stats)
    return rc


if __name__ == "__main__":
    sys.exit(main())
