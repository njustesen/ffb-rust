#!/usr/bin/env python3
"""F2.14 inventory: server-revision switches and where they are read -> docs/fast/revisions.md.

    python -I scripts/fast_inv_revisions.py            regenerate the table
    python -I scripts/fast_inv_revisions.py --check    exit 1 when the source no longer matches it
"""
import importlib.util
import re
import sys
from pathlib import Path

_spec = importlib.util.spec_from_file_location("fast_inv_prompts", Path(__file__).with_name("fast_inv_prompts.py"))
lib = importlib.util.module_from_spec(_spec)
sys.modules["fast_inv_prompts"] = lib
_spec.loader.exec_module(lib)

OUT = lib.ROOT / "docs" / "fast" / "revisions.md"
REV = "ffb-model/model/server_revision.rs"


def parse_revision_file(model):
    f = model.files[REV]
    raw_noc = lib.mask(f.raw)[1]                      # strings kept, comments blanked, tests kept
    sm = re.search(r"\bpub const SWITCHES\s*:[^=]*=\s*&\[", raw_noc)
    sb = raw_noc[sm.end() - 1:lib.match_close(lib.mask(f.raw)[0], sm.end() - 1)]
    switches = re.findall(r'Switch\s*\{\s*name:\s*"(\w+)"\s*,\s*commit:\s*"(\w+)"\s*,\s*date:\s*"([\d-]+)"\s*\}', sb)
    om = re.search(r"\bpub const ORACLE_POINTS\s*:[^=]*=\s*&\[", raw_noc)
    ob = raw_noc[om.end() - 1:lib.match_close(lib.mask(f.raw)[0], om.end() - 1)]
    oracles = re.findall(r'OraclePoint\s*\{\s*name:\s*"(\w+)"\s*,\s*commit:\s*"(\w+)"\s*,\s*date:\s*"([\d-]+)"\s*,\s*version:\s*"([\w.]+)"', ob)
    base = dict(re.findall(r'\bpub const (BASE_\w+)\s*:\s*&str\s*=\s*"([^"]+)"', raw_noc))
    consts = re.findall(r'\bpub const (\w+)\s*:\s*usize\s*=\s*index_of\(\s*"(\w+)"\s*\)', raw_noc)
    dm = re.search(r"impl\s+Default\s+for\s+ServerRevision\s*\{[^}]*?fn default\(\)\s*->\s*Self\s*\{\s*([^}]*?)\s*\}", raw_noc)
    default_expr = re.sub(r"\s+", " ", dm.group(1)) if dm else "?"
    nm = re.search(r"pub fn newest\(\)\s*->\s*Self\s*\{\s*([^\n]*?)\s*\}\s*\n", raw_noc)
    newest_expr = nm.group(1).strip() if nm else "?"
    return switches, oracles, base, consts, default_expr, newest_expr


def find_sites(model, const_names):
    """{const: [(file key, line, kind, enclosing fn)]}; kind: gate / !gate / introduced / other."""
    out = {c: [] for c in const_names}
    cset = set(const_names)
    for f in model.files.values():
        if f.key == REV or f.cls in ("test", "uncompiled"):
            continue
        code = f.code
        quals = {"sw"}
        for m in re.finditer(r"\bserver_revision::sw\s+as\s+(\w+)", code):
            quals.add(m.group(1))
        local, glob, spans = {}, False, []
        for u in lib._USE.finditer(code):
            spans.append((u.start(), u.end()))
            for p in lib.expand_use(u.group(1)):
                ps = p.split("::")
                if len(ps) >= 2 and ps[-2] == "sw":
                    if ps[-1] == "*":
                        glob = True
                    elif ps[-1] in cset:
                        local[ps[-1]] = ps[-1]
        hits = []
        for m in re.finditer(r"(?<![\w])(" + "|".join(sorted(quals)) + r")::([A-Z][A-Z0-9_]+)\b", code):
            if m.group(2) in cset:
                hits.append((m.start(), m.group(2)))
        cand = set(local) | (cset if glob else set())
        if cand:
            for m in re.finditer(r"(?<![\w:])(" + "|".join(sorted(cand, key=len, reverse=True)) + r")(?![\w])", code):
                if any(a <= m.start() < b for a, b in spans):
                    continue
                hits.append((m.start(), m.group(1)))
        for pos, name in hits:
            fn = lib.enclosing_fn(f, pos)
            # innermost open call
            depth, k, callee = 0, pos - 1, ""
            lo = max(0, pos - 300)
            while k >= lo:
                ch = code[k]
                if ch in ")]}":
                    depth += 1
                elif ch in "([{":
                    if depth == 0:
                        if ch == "(":
                            j = k
                            while j > 0 and (code[j - 1].isalnum() or code[j - 1] in "_.:!"):
                                j -= 1
                            callee = code[j:k]
                        break
                    depth -= 1
                k -= 1
            if callee.endswith("is_on"):
                # negation sits in front of the receiver chain: `!game.server_revision.is_on(`
                chain = code[max(0, k - 120):k]
                neg = bool(re.search(r"!\s*[\w.:()]*$", chain))
                kind = "!gate" if neg else "gate"
            elif fn == "introduced_by" or callee.endswith("Some"):
                kind = "introduced"
            else:
                kind = "other"
            out[name].append((f.key, f.line(pos), kind, fn))
    return out


def group(model, key):
    c = model.files[key].cls
    if key.startswith("ffb-engine/agent/"):
        return "other"
    if c in ("step", "shared"):
        return "live"
    return "other" if c == "other" else "edition"


MARK = {"gate": "", "!gate": "!", "introduced": "^", "other": "?"}


def cell(model, lst, grp, cap=12):
    items = [f"{lib.short(k)}:{ln}{MARK[kind]}" for k, ln, kind, _fn in sorted(set(lst)) if group(model, k) == grp]
    if not items:
        return "-"
    return ", ".join(items[:cap]) + (f" (+{len(items) - cap})" if len(items) > cap else "")


def build(model):
    switches, oracles, base, consts, default_expr, newest_expr = parse_revision_file(model)
    by_switch = {}
    for cname, sname in consts:
        by_switch.setdefault(sname, []).append(cname)
    sites = find_sites(model, [c for c, _s in consts])
    n = len(switches)
    L = ["# F2.14 Server-revision switches (BB2025)", "",
         "Generated by `scripts/fast_inv_revisions.py`; `--check` compares this file with the source.", "",
         "Source: `crates/ffb-model/src/model/server_revision.rs`. Liveness classes are those of "
         "`docs/fast/prompts.md` (*live* = `step` or `shared`; `agent/` counts with the other crates).", "",
         "## Revisions", "",
         f"- Base: upstream `{base.get('BASE_COMMIT', '?')[:9]}`, version {base.get('BASE_VERSION', '?')}, "
         f"{base.get('BASE_DATE', '?')}: no switch on.",
         f"- `SWITCHES` has **{n}** rows in master-date order; `ServerRevision::is_on(i)` is `i < switches_on`.",
         f"- Default of a new game: `ServerRevision::default()` = `{default_expr}`; `newest()` = `{newest_expr}`: "
         f"**all {n} switches ON**.",
         "- A switch is on at an oracle point when its master date is on or before the point's date.", "",
         "| oracle point | commit | date | version | switches on |", "|---|---|---|---|---|"]
    for name, commit, date, version in oracles:
        on = sum(1 for _n, _c, d in switches if d <= date)
        L.append(f"| {name} | `{commit[:9]}` | {date} | {version} | {on} of {n} |")
    L += ["", "## Switches", "",
          "Site marks: none = `is_on(sw::X)` gate; `!` = negated gate; `^` = an `introduced_by` table (the id, "
          "name or enum value is known to a loader from this switch on); `?` = any other mention. A `!` in front of a "
          "parenthesised group that holds the gate is not marked.", "",
          "| # | switch | commit | master date | first oracle point | default | live sites | sites in other editions | sites in agents and other crates | status |",
          "|---|---|---|---|---|---|---|---|---|---|"]
    never, intro_only, n_live = [], [], 0
    total_sites = 0
    for i, (name, commit, date) in enumerate(switches):
        first = next((o[0] for o in oracles if date <= o[2]), "(after the last point)")
        s = []
        for c in by_switch.get(name, []):
            s += sites[c]
        total_sites += len(set(s))
        live = [x for x in s if group(model, x[0]) == "live"]
        if not live:
            status = "**never read live**"
            never.append(name)
        elif all(x[2] == "introduced" for x in live):
            status = "live, loader table only"
            intro_only.append(name)
            n_live += 1
        else:
            status = "read live"
            n_live += 1
        if name not in by_switch:
            status += "; no `sw::` constant"
        L.append(f"| {i} | {name} | `{commit[:9]}` | {date} | {first} | ON | {cell(model, s, 'live')} | "
                 f"{cell(model, s, 'edition', 5)} | {cell(model, s, 'other', 5)} | {status} |")
    L.append("")
    names = {s[0] for s in switches}
    orphan = sorted(c for c, sname in consts if sname not in names)
    L += [f"**{n_live}** of {n} switches have a live BB2025 site ({len(intro_only)} of them only in loader tables); "
          f"{len(never)} have none: " + (", ".join(f"`{x}`" for x in never) or "none") + ".", "",
          f"`sw::` constants: {len(consts)}; without a `SWITCHES` row: " + (", ".join(orphan) or "none")
          + "; rows without a constant: " + (", ".join(sorted(names - {s for _c, s in consts})) or "none") + ".", "",
          f"Distinct mention sites outside `server_revision.rs` and tests: {total_sites}.", ""]
    # per live file summary
    per_file = {}
    for c, lst in sites.items():
        for k, ln, kind, fn in set(lst):
            if group(model, k) == "live" and kind in ("gate", "!gate"):
                per_file.setdefault(k, set()).add(ln)
    L += ["## Live files with revision gates", "",
          f"{len(per_file)} live files hold {sum(len(v) for v in per_file.values())} `is_on` gates. With the default "
          "revision every gate takes its ON branch; a BB2025-only engine pinned to the newest revision can drop "
          "the OFF branches.", "", "| file | class | gates |", "|---|---|---|"]
    for k in sorted(per_file, key=lambda k: (-len(per_file[k]), k)):
        L.append(f"| {lib.short(k)} | {model.files[k].cls} | {len(per_file[k])} |")
    L.append("")
    # other readers of the revision
    L += ["## Other readers of the revision value", "",
          "Mentions of `loading_revision()`, `set_process_revision(`, `LoadingRevision::set(`, `ServerRevision::at(` / "
          "`::base()` and `switches_on()` outside `server_revision.rs` and tests.", ""]
    oth = []
    pat = re.compile(r"\bloading_revision\(\)|\bset_process_revision\(|LoadingRevision::set\(|ServerRevision::(?:at|base|newest)\(|\.switches_on\(\)")
    for f in sorted(model.files.values(), key=lambda f: f.key):
        if f.key == REV or f.cls in ("test", "uncompiled"):
            continue
        d = {}
        for m in pat.finditer(f.code):
            d.setdefault(m.group(0), []).append(f.line(m.start()))
        for what, lines in sorted(d.items()):
            oth.append(f"- [{group(model, f.key)}] {lib.short(f.key)}:{','.join(map(str, lines[:8]))}{'...' if len(lines) > 8 else ''} `{what}`")
    L += oth + [""]
    stats = {"switches": n, "sw_consts": len(consts), "live": n_live, "loader_table_only": len(intro_only),
             "never_live": len(never), "sites": total_sites, "gate_files": len(per_file),
             "gates": sum(len(v) for v in per_file.values())}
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
