#!/usr/bin/env python3
"""F2.13 inventory: game options and where they are read -> docs/fast/options.md.

    python -I scripts/fast_inv_options.py            regenerate the table
    python -I scripts/fast_inv_options.py --check    exit 1 when the source no longer matches it
"""
import importlib.util
import re
import sys
from pathlib import Path

_spec = importlib.util.spec_from_file_location("fast_inv_prompts", Path(__file__).with_name("fast_inv_prompts.py"))
lib = importlib.util.module_from_spec(_spec)
sys.modules["fast_inv_prompts"] = lib
_spec.loader.exec_module(lib)

OUT = lib.ROOT / "docs" / "fast" / "options.md"
ID_FILE = "ffb-model/option/game_option_id.rs"
FACTORY = "ffb-model/factory/game_option_factory.rs"
DEFINITION_FILES = {ID_FILE, FACTORY, "ffb-model/factory/game_option_id_factory.rs"}
STORE_FILE = "ffb-model/model/game_options.rs"
STORE_WRITE_FNS = {"add_option", "with_rules_version", "add_option_internal"}
WRITERS = {"set", "insert", "set_value", "add_option", "remove", "set_option", "with_option"}
DEFAULTING = {"is_option_enabled", "get_int_option", "get_option_with_default", "get_option_value"}
RAW = {"get", "is_enabled", "get_int", "get_str_option", "contains_key"}


def callee_of(code, pos):
    """Expression text before the innermost `(` that is still open at `pos` ('' if none)."""
    depth, k, lo = 0, pos - 1, max(0, pos - 400)
    while k >= lo:
        ch = code[k]
        if ch in ")]}":
            depth += 1
        elif ch in "([{":
            if depth == 0:
                if ch != "(":
                    return ""
                j = k
                while j > 0 and (code[j - 1].isalnum() or code[j - 1] in "_.:!?&<> \n"):
                    if code[j - 1] in " \n" and not re.search(r"[.:]\s*$", code[max(0, j - 12):j - 1] + " ") \
                            and not code[j:k].lstrip().startswith((".", "::")):
                        break
                    j -= 1
                return re.sub(r"\s+", "", code[j:k])
            depth -= 1
        elif ch == ";" and depth == 0:
            return ""
        k -= 1
    return ""


def parse_defs(model):
    f = model.files[ID_FILE]
    consts = dict(re.findall(r'\bpub const (\w+)\s*:\s*&str\s*=\s*"(\w+)"\s*;', f.noc))
    variants = [v for v, _k, _f in lib.parse_enum(f.noc, "GameOptionId")]
    names = {}
    gm = re.search(r"\bfn get_name\b[^{]*\{", f.noc)
    gb = f.noc[gm.end() - 1:lib.match_close(f.code, gm.end() - 1)]
    for v, c in re.findall(r"Self::(\w+)\s*=>\s*(\w+|\"\w+\")", gb):
        names[v] = c.strip('"') if c.startswith('"') else consts.get(c, "?")
    intro = {}
    im = re.search(r"\bfn introduced_by\b[^{]*\{", f.noc)
    ib = f.noc[im.end() - 1:lib.match_close(f.code, im.end() - 1)]
    for m in re.finditer(r"((?:Self::\w+\s*\|?\s*)+)=>\s*\{?\s*Some\(sw::(\w+)\)", ib):
        for v in re.findall(r"Self::(\w+)", m.group(1)):
            intro[v] = m.group(2)
    legacy = {}
    fm = re.search(r"\bpub fn for_name\b[^{]*\{", f.noc)
    fb = f.noc[fm.end() - 1:lib.match_close(f.code, fm.end() - 1)]
    for alias, v in re.findall(r'"(\w+)"\s*=>\s*Some\(Self::(\w+)\)', fb):
        legacy.setdefault(v, []).append(alias)
    return consts, variants, names, intro, legacy


def parse_factory(model):
    """{variant: (type, default)} from `create_game_option`."""
    f = model.files[FACTORY]
    m = re.search(r"\bfn create_game_option\b[^{]*\{", f.noc)
    b = m.end() - 1
    e = lib.match_close(f.code, b)
    code, noc = f.code[b:e], f.noc[b:e]
    out = {}
    arms = list(re.finditer(r"((?:\b[A-Z][A-Z0-9_]+\s*\|\s*)*\b[A-Z][A-Z0-9_]+)\s*=>\s*\{", code))
    for a in arms:
        bb = a.end() - 1
        body = noc[bb:lib.match_close(code, bb)]
        tm = re.search(r"GameOption(Boolean|Int|String)::new", body)
        dm = re.search(r"\.\s*set_default\(", body)
        default = "(none set)"
        if dm:
            pe = lib.match_close(body, dm.end() - 1)
            default = re.sub(r"\s+", " ", body[dm.end():pe - 1]).strip()
        ty = {"Boolean": "bool", "Int": "int", "String": "string"}.get(tm.group(1), "?") if tm else "?"
        for v in re.findall(r"[A-Z][A-Z0-9_]+", a.group(1)):
            out[v] = (ty, default)
    return out


def find_sites(model, consts, variants, names):
    """{variant: [(file key, line, kind, callee, form)]}; kind in read / write."""
    by_const = {c: c for c in consts}                 # const NAME -> variant (same identifier)
    by_name = {}
    for v in variants:
        by_name.setdefault(names.get(v, "?"), v)
    vset = set(variants)
    sites = {v: [] for v in variants}
    loose = []

    def add(f, pos, v, form):
        cal = callee_of(f.code, pos)
        last = re.split(r"[.:]+", cal)[-1] if cal else ""
        kind = "write" if last in WRITERS else "read"
        if f.key == STORE_FILE and lib.enclosing_fn(f, pos) in STORE_WRITE_FNS:
            kind = "write"
        sites[v].append((f.key, f.line(pos), kind, last or "-", form))

    pub_alias = {}       # pub const ALIAS -> variant, declared outside the definition files
    for f in model.files.values():
        if f.key in DEFINITION_FILES or f.cls in ("test", "uncompiled"):
            continue
        for m in re.finditer(r'\bpub(?:\([^)]*\))?\s+const\s+(\w+)\s*:\s*&(?:\'static\s+)?str\s*=\s*"(\w+)"', f.noc):
            if m.group(2) in by_name and not f.code[m.start():m.start() + 3].isspace():
                pub_alias[m.group(1)] = by_name[m.group(2)]

    # modules that re-export the name constants: `pub mod opt { pub use ..game_option_id::*; }`
    reexports = set()
    for f in model.files.values():
        for m in re.finditer(r"\bmod\s+(\w+)\s*\{\s*pub\s+use\s+[^;{}]*game_option_id::\*\s*;", f.code):
            reexports.add(m.group(1))
    find_sites.reexports = sorted(reexports)
    find_sites.unknown_quals = {}
    for f in model.files.values():
        if f.key in DEFINITION_FILES or f.cls in ("test", "uncompiled"):
            continue
        code, noc = f.code, f.noc
        seen = set()
        # 1. qualified: game_option_id::NAME, GameOptionId::NAME, alias::NAME
        quals = {"game_option_id", "GameOptionId"} | lib.aliases(f, "GameOptionId") | reexports
        for m in re.finditer(r"(?<![\w])(\w+)::([A-Z][A-Z0-9_]+)\b(?!\s*::)", code):
            if m.group(2) in vset and m.group(1) not in quals and m.group(1) not in ("Self", "sw"):
                d = find_sites.unknown_quals.setdefault(m.group(1), set())
                d.add(m.group(2))
        for am in re.finditer(r"\bgame_option_id\s+as\s+(\w+)", code):
            quals.add(am.group(1))
        for m in re.finditer(r"(?<![\w])(" + "|".join(sorted(map(re.escape, quals))) + r")::(?:GameOptionId::)?([A-Z][A-Z0-9_]+)\b", code):
            v = m.group(2)
            if v in vset:
                st = m.start()
                # the whole path may start earlier (ffb_model::option::game_option_id::X)
                seen.add(m.start(2))
                add(f, st, v, "path")
        # 2. names imported from game_option_id / GameOptionId::*
        local, glob = {}, False
        use_spans = []
        for u in lib._USE.finditer(code):
            use_spans.append((u.start(), u.end()))
            txt = re.sub(r"\s+", " ", u.group(1))
            if "game_option_id" not in txt and "GameOptionId" not in txt:
                continue
            for p in lib.expand_use(u.group(1)):
                ps = p.split("::")
                if ps[-1] == "*" and len(ps) >= 2 and ps[-2] in ("game_option_id", "GameOptionId"):
                    glob = True
                elif ps[-1] in vset and len(ps) >= 2 and ps[-2] in ("game_option_id", "GameOptionId"):
                    local[ps[-1]] = ps[-1]
            for am in re.finditer(r"\b([A-Z][A-Z0-9_]+)\s+as\s+([A-Z][A-Z0-9_]+)", txt):
                if am.group(1) in vset:
                    local[am.group(2)] = am.group(1)
        cand = set(local) | (vset if glob else set())
        if cand:
            for m in re.finditer(r"(?<![\w:])(" + "|".join(sorted(map(re.escape, cand), key=len, reverse=True)) + r")(?![\w])(?!\s*::)", code):
                if m.start() in seen or any(a <= m.start() < b for a, b in use_spans):
                    continue
                add(f, m.start(), local.get(m.group(1), m.group(1)), "import")
        # 3. string literals
        for m in re.finditer(r'"(\w+)"', noc):
            v = by_name.get(m.group(1))
            if v is None or code[m.start() + 1:m.end() - 1].strip():
                continue
            cm = re.search(r"\bconst\s+(\w+)\s*:\s*&(?:'static\s+)?str\s*=\s*$", code[max(0, m.start() - 80):m.start()])
            if cm:
                # a local constant holding the option's name: its uses are the sites
                alias = cm.group(1)
                for um in re.finditer(r"(?<![\w])" + re.escape(alias) + r"(?![\w])", code):
                    if um.start() < m.start() and m.start() - um.start() < 80:
                        continue
                    add(f, um.start(), v, "local const " + alias)
                continue
            before = code[max(0, m.start() - 3):m.start()].rstrip()
            after = code[m.end():m.end() + 4].lstrip()
            if before.endswith("[") or after.startswith(":") or after.startswith("=>"):
                continue
            cal = callee_of(code, m.start())
            if "option" in cal.lower():
                add(f, m.start(), v, "literal")
            else:
                loose.append((f.key, f.line(m.start()), m.group(1), cal or "-", f.cls))
    # uses of a `pub const` alias from another file
    if pub_alias:
        pat = re.compile(r"(?<![\w])(" + "|".join(map(re.escape, pub_alias)) + r")(?![\w])")
        for f in model.files.values():
            if f.key in DEFINITION_FILES or f.cls in ("test", "uncompiled"):
                continue
            have = {(k, l) for v in sites.values() for k, l, *_ in v if k == f.key}
            for m in pat.finditer(f.code):
                if re.search(r"\bconst\s+$", f.code[max(0, m.start() - 12):m.start()]):
                    continue
                if (f.key, f.line(m.start())) in have:
                    continue
                add(f, m.start(), pub_alias[m.group(1)], "pub const " + m.group(1))
    return sites, loose


def cls_group(model, key):
    c = model.files[key].cls
    if key.startswith("ffb-engine/agent/"):
        return "other"
    if c in ("step", "shared"):
        return "live"
    if c == "other":
        return "other"
    return "edition"


def fmt_sites(model, lst, group, kind, cap=14):
    items = []
    for key, line, k, cal, _form in sorted(set(lst)):
        if k != kind or cls_group(model, key) != group:
            continue
        mark = "" if cal in DEFAULTING else ("*" if cal in RAW else "")
        items.append(f"{lib.short(key)}:{line}{mark}")
    if not items:
        return "-"
    return ", ".join(items[:cap]) + (f" (+{len(items) - cap})" if len(items) > cap else "")


def build(model):
    consts, variants, names, intro, legacy = parse_defs(model)
    factory = parse_factory(model)
    sites, loose = find_sites(model, consts, variants, names)
    L = ["# F2.13 Game options (BB2025)", "",
         "Generated by `scripts/fast_inv_options.py`; `--check` compares this file with the source.", "",
         "Liveness classes are those of `docs/fast/prompts.md`: *live* = class `step` or `shared`; *other editions* = "
         "`ref`, `edition`, `deadstep`; *other crates* = `ffb-server`, `ffb-parity`, `ffb-protocol`, `ffb-client`, "
         "`ffb-fast*`.", "",
         "## How an option is defined and read", "",
         f"- Ids: `enum GameOptionId` ({len(variants)} values) and the `pub const NAME: &str` names "
         f"({len(consts)}) in `crates/ffb-model/src/option/game_option_id.rs`.",
         "- Type and default: `GameOptionFactory::create_game_option` in `crates/ffb-model/src/factory/game_option_factory.rs`.",
         "- Storage: `GameOptions` (`model/game_options.rs`) keeps `name -> value` strings; an option nobody set is absent.",
         "- Two kinds of read, and they differ for an unset option:",
         "  - `util_game_option::is_option_enabled` / `get_int_option` and `GameOptions::get_option_with_default` fall "
         "back to the **factory default**;",
         "  - `game.options.get` / `is_enabled` / `get_int` and `get_str_option` read the raw map: unset = `None` / "
         "`false` / the caller's own default. Those sites carry `*` below.",
         "- `GRAB_CANCELS_SIDESTEP_DURING_BLITZ`: `is_option_enabled` returns `true` for the unset option when switch "
         "`GRAB_BLITZ_DEFAULT_ON` is on (it is, under the default revision), although the factory default is `false`.",
         "- A read site is any non-test mention of the option outside the two definition files: a path "
         "(`game_option_id::X`, `GameOptionId::X`), a name imported from `game_option_id`, or the string literal of "
         "its name inside a call whose callee mentions `option`, or a local constant that holds the name. A mention "
         "whose innermost enclosing call is `set` / `insert` / `add_option` is a write; so are the mentions inside "
         "`GameOptions::add_option` (mutual exclusion of the piling-on and foul-bonus pairs) and `with_rules_version`.",
         "- `crates/ffb-engine/src/agent/` is not the engine: its reads are listed with the other crates and do not "
         "make an option live.",
         "- The inducement collections (`ffb-model/inducement/**/inducement_collection.rs`) name a cost option and a "
         "max option per inducement type (accessor `Some`); the value is read later through "
         "`InducementType::availability` / the cost lookup with `get_option_with_default`, so these count as reads "
         "with the factory default.", ""]
    rows = []
    n_live, never, only_writes = 0, [], []
    for i, v in enumerate(variants):
        ty, default = factory.get(v, ("?", "(no factory arm)"))
        s = sites[v]
        live_r = fmt_sites(model, s, "live", "read")
        ed_r = fmt_sites(model, s, "edition", "read", 5)
        ot_r = fmt_sites(model, s, "other", "read", 5)
        wr = []
        for g in ("live", "edition", "other"):
            x = fmt_sites(model, s, g, "write", 4)
            if x != "-":
                wr.append(x)
        if live_r != "-":
            status = "read live"
            n_live += 1
        else:
            status = "**never read live**"
            never.append(v)
        acc = sorted({cal for key, _l, k, cal, _f in s if k == "read" and cls_group(model, key) == "live"})
        note = []
        if v in intro:
            note.append(f"since switch `{intro[v]}`")
        if v in legacy:
            note.append("legacy name " + "/".join(legacy[v]))
        rows.append(f"| {i} | {v} | `{names.get(v, '?')}` | {ty} | `{default}` | {live_r} | {', '.join(acc) or '-'} | "
                    f"{ed_r} | {ot_r} | {'; '.join(wr) or '-'} | {'; '.join(note) or '-'} | {status} |")
    L += ["## Options", "",
          f"{len(variants)} options; **{n_live}** are read on a live BB2025 path, **{len(never)}** never.", "",
          "| # | id | name | type | factory default | live reads (`*` = raw map read, no factory default) | live accessors | reads in other editions | reads in agents and other crates | writes (non-test) | notes | status |",
          "|---|---|---|---|---|---|---|---|---|---|---|---|"] + rows + [""]
    L += ["### Never read on a live BB2025 path", "", ", ".join(f"`{v}`" for v in never) or "none", ""]
    no_arm = [v for v in variants if v not in factory]
    L += ["Options without a factory arm: " + (", ".join(f"`{v}`" for v in no_arm) or "none") + ".", ""]
    orphan = sorted(c for c in consts if c not in set(variants))
    L += ["Name constants without an enum value: " + (", ".join(f"`{c}`" for c in orphan) or "none") + ".", ""]
    # generic readers
    L += ["## Generic readers (every option at once)", "",
          "Sites that walk the whole option set instead of naming one option; a typed-options struct has to serve them too.", ""]
    gen = []
    for f in sorted(model.files.values(), key=lambda f: f.key):
        if f.cls in ("test", "uncompiled") or f.key in DEFINITION_FILES or f.key == "ffb-model/model/game_options.rs":
            continue
        for m in re.finditer(r"GameOptionId::values\(\)|\.changed_options\(\)|options\.to_json_value\(\)|options\.init_from\(|\.get_options\(\)|options\.init\(", f.code):
            gen.append(f"- {lib.short(f.key)}:{f.line(m.start())} `{m.group(0)}` ({cls_group(model, f.key)})")
    L += gen + [""]
    L += ["## Other paths that end in an option's identifier", "",
          "Modules that re-export the name constants (their `X::NAME` paths are counted above): "
          + (", ".join(f"`{x}`" for x in find_sites.reexports) or "none") + ".", "",
          "`Q::NAME` paths whose `NAME` is also an option id but whose qualifier is another type (not counted; "
          "listed so a missed alias can be seen):", ""]
    for q in sorted(find_sites.unknown_quals):
        L.append(f"- `{q}::` {', '.join(sorted(find_sites.unknown_quals[q]))}")
    L.append("")
    L += [f"## String literals equal to an option name, outside an option call ({len(loose)})", "",
          "Not counted above: the innermost enclosing call does not mention `option` (JSON keys, report fields, "
          "dialog ids). Listed so a missed read can be seen; live classes first.", ""]
    order = {"step": 0, "shared": 1, "ref": 2, "edition": 3, "deadstep": 4, "other": 5}
    agg = {}
    for key, line, name, cal, cls in loose:
        agg.setdefault((order.get(cls, 9), cls, key, name, cal), []).append(line)
    for (_o, cls, key, name, cal), lines in sorted(agg.items()):
        if cls == "other":
            continue
        L.append(f"- [{cls}] {lib.short(key)}:{','.join(map(str, sorted(lines)[:6]))}{'...' if len(lines) > 6 else ''} `\"{name}\"` in `{cal}`")
    n_other = sum(len(v) for k, v in agg.items() if k[1] == "other")
    L += ["", f"Plus {n_other} such literals in the other crates (protocol and client JSON keys), not listed.", ""]
    stats = {"options": len(variants), "consts": len(consts), "read_live": n_live, "never_live": len(never),
             "no_factory_arm": len(no_arm), "loose_literals": len(loose)}
    return L, stats


def main():
    check = "--check" in sys.argv[1:]
    model = lib.Model(with_other=True)
    lines, stats = build(model)
    rc = lib.emit(OUT, lines, check)
    print(stats)
    return rc


if __name__ == "__main__":
    sys.exit(main())
