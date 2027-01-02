"""F17.1 report ledger: every report kind the existing engine makes under BB2025, the fast step
modules that emit it, and its status (docs/fast/F17_SCOPE.md, "F17.1 design").

Inputs:
  docs/fast/report_kinds.tsv   the engine's report kinds under BB2025 with their counts, made by
                               --refresh from coverage ledgers (ledger.tsv `report` rows).
  crates/ffb-fast-bridge/src/reports.rs
                               PORTED (the compared kinds) and `kind()` (record pattern -> kind).
  crates/ffb-fast/src/**.rs    the record sites (`Rep::Variant` / `RollId::X`), test modules left out.

Output: docs/fast/REPORT_LEDGER.md.

Usage:
  python -I report_ledger.py                 write the ledger
  python -I report_ledger.py --check         exit 1 when the ledger file is stale, or a PORTED kind
                                             has no record site or is not an engine kind
  python -I report_ledger.py --refresh L...  rewrite report_kinds.tsv from the ledger.tsv files L
  python -I report_ledger.py --compared NAME=DIR...
                                             rewrite report_compared.tsv from the reports.txt of
                                             the --diff --reports runs DIR (summed; NAME labels)

The compared counts (report_compared.tsv) are what makes a kind or an injury type done: a ported
one with 0 compared reports across the runs is not done (a --check problem), unless
report_dead.tsv states why bb2025 never makes it. A report_dead.tsv reason that starts with
"unreachable" marks a type the engine makes, but only after a command no legal action offers (a
GUI client's), so no harness run can compare it.

A compared count lower than the one in the committed report_compared.tsv (git HEAD) is a silent
loss of coverage: `--compared` refuses to write it and the ledger build fails, unless
report_drops.tsv (key, reason) states why.
"""

import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, "..", "..", ".."))
KINDS = os.path.join(ROOT, "docs", "fast", "report_kinds.tsv")
OUT = os.path.join(ROOT, "docs", "fast", "REPORT_LEDGER.md")
GAPS = os.path.join(ROOT, "docs", "fast", "state_gaps.tsv")
MODEL_VIEW = os.path.join(ROOT, "docs", "fast", "model_view_needs.tsv")
COMPARED = os.path.join(ROOT, "docs", "fast", "report_compared.tsv")
DEAD = os.path.join(ROOT, "docs", "fast", "report_dead.tsv")
DROPS = os.path.join(ROOT, "docs", "fast", "report_drops.tsv")
STEP_JSON = os.path.join(ROOT, "crates", "ffb-engine", "src", "step", "step_json.rs")
BRIDGE = os.path.join(ROOT, "crates", "ffb-fast-bridge", "src", "reports.rs")
FAST = os.path.join(ROOT, "crates", "ffb-fast", "src")


def refresh(paths):
    if not paths:
        sys.exit("report_ledger: --refresh needs the ledger.tsv files (it would empty report_kinds.tsv)")
    totals = {}
    for p in paths:
        with open(p, encoding="utf-8") as f:
            for line in f.read().splitlines()[1:]:
                parts = line.split("\t")
                if len(parts) == 5 and parts[0] == "report":
                    totals[parts[1]] = totals.get(parts[1], 0) + int(parts[4])
    rows = sorted(((k, n) for k, n in totals.items() if n > 0), key=lambda x: (-x[1], x[0]))
    text = "kind\tengine_total\n" + "".join(f"{k}\t{n}\n" for k, n in rows)
    with open(KINDS, "w", encoding="utf-8", newline="\n") as f:
        f.write(text)
    print(f"report_ledger: wrote {KINDS} ({len(rows)} kinds from {len(paths)} ledgers)")


def compared_refresh(args):
    totals = {}
    where = {}
    for a in args:
        name, d = a.split("=", 1)
        with open(os.path.join(d, "reports.txt"), encoding="utf-8") as f:
            for line in f.read().splitlines():
                m = re.match(r"(REPORTKIND|REPORTINJURY|REPORTMODELVIEW) (\S+) (?:equal|reports)=(\d+)", line)
                if not m:
                    continue
                prefix = {"REPORTKIND": "", "REPORTINJURY": "injury:", "REPORTMODELVIEW": "modelview:"}[m.group(1)]
                key = prefix + m.group(2)
                n = int(m.group(3))
                totals[key] = totals.get(key, 0) + n
                if n:
                    where.setdefault(key, []).append(name)
                # The kind's reports equal but for model-view data (`modelview=`, since F17.1
                # 12-31; older runs write none): counted as compared, in their own column.
                mv = re.search(r" modelview=(\d+)", line) if m.group(1) == "REPORTKIND" else None
                if mv:
                    key = "kindmodelview:" + m.group(2)
                    totals[key] = totals.get(key, 0) + int(mv.group(1))
                    if int(mv.group(1)):
                        where.setdefault(key, []).append(name)
                # (m39d) The kind's reports accepted by the one hash-order tolerance
                # (`hashorder=`, reports::HASH_ORDER_PAIR; older runs write none): not compared
                # equal, in their own column.
                for field, prefix in ((" hashorder=", "kindhashorder:"), (" hashorderabsent=", "kindhashorderabsent:")):
                    ho = re.search(re.escape(field) + r"(\d+)", line) if m.group(1) == "REPORTKIND" else None
                    if ho and int(ho.group(1)):
                        key = prefix + m.group(2)
                        totals[key] = totals.get(key, 0) + int(ho.group(1))
                        where.setdefault(key, []).append(name)
    dropped = compared_drops(totals)
    if dropped:
        for p in dropped:
            print("FAIL " + p)
        sys.exit("report_ledger: report_compared.tsv not rewritten: a count dropped against the committed one "
                 "(add the runs that made it, or state the reason in report_drops.tsv)")
    rows = sorted(totals)
    text = "key\tcompared\tsets\n" + "".join(f"{k}\t{totals[k]}\t{','.join(where.get(k, [])) or '-'}\n" for k in rows)
    with open(COMPARED, "w", encoding="utf-8", newline="\n") as f:
        f.write(text)
    print(f"report_ledger: wrote {COMPARED} ({len(rows)} keys from {len(args)} runs)")


def committed_compared():
    """report_compared.tsv as committed (HEAD); {} when git or the file is not there."""
    import subprocess
    rel = os.path.relpath(COMPARED, os.path.join(ROOT, "..")).replace("\\", "/")
    try:
        text = subprocess.run(["git", "-C", ROOT, "show", "HEAD:" + rel], capture_output=True, text=True, check=True).stdout
    except (OSError, subprocess.CalledProcessError):
        return {}
    rows = [l.split("\t") for l in text.splitlines()[1:] if l.strip()]
    return {r[0]: int(r[1]) for r in rows if len(r) > 1}


def compared_drops(totals):
    """A compared count lower than the committed one is a silent loss of coverage (a run left
    out, a scene played cached) unless report_drops.tsv (key, reason) states why."""
    allowed = {r[0] for r in tsv_rows(DROPS)}
    old = committed_compared()
    return [f"compared count of {k} dropped: {n} committed, {totals.get(k, 0)} now"
            for k, n in sorted(old.items()) if totals.get(k, 0) < n and k not in allowed]


def tsv_rows(path):
    if not os.path.exists(path):
        return []
    with open(path, encoding="utf-8") as f:
        return [l.split("\t") for l in f.read().splitlines()[1:] if l.strip()]


def engine_injury_types():
    text = open(STEP_JSON, encoding="utf-8").read()
    names = set(re.findall(r'\("InjuryType\w+", "(\w+)"\)', text))
    # With the fast core's names (`reports::INJURY_TYPES`; the foul types are not in the table).
    bridge = open(BRIDGE, encoding="utf-8").read()
    body = bridge[bridge.find("const INJURY_TYPES"):]
    body = body[: body.find("];")]
    names |= set(re.findall(r'\(t::\w+, "(\w+)"\)', body))
    return sorted(names)


def engine_kinds():
    with open(KINDS, encoding="utf-8") as f:
        lines = f.read().splitlines()[1:]
    return [(l.split("\t")[0], int(l.split("\t")[1])) for l in lines if l.strip()]


def without_tests(text):
    at = text.find("#[cfg(test)]\nmod ")
    return text if at < 0 else text[:at]


def bridge_tables():
    text = open(BRIDGE, encoding="utf-8").read()
    m = re.search(r"pub const PORTED: &\[&str\] = &\[(.*?)\];", text, re.S)
    ported = re.findall(r'"([^"]+)"', m.group(1)) if m else []
    body = text[text.find("pub fn kind(") :]
    body = body[: body.find("\n}\n")]
    patterns = {}
    for arm in re.findall(r"(Rep::\w+(?: \{[^}]*\})?) => \"(\w+)\"", body):
        pat, kind = arm
        rid = re.search(r"RollId::(\w+)", pat)
        needle = f"RollId::{rid.group(1)}" if rid else re.match(r"Rep::\w+", pat).group(0)
        patterns.setdefault(kind, []).append(needle)
    # The kinds of a shared record told apart by an id (`Rep::SkillRoll { id: SkillRollId::X }`):
    # the site names the id.
    for sub, kind in re.findall(r"\b(\w+Id::\w+) => \"(\w+)\"", body):
        if not sub.startswith("RollId::"):
            patterns.setdefault(kind, []).append(sub)
    return ported, patterns


def state_gaps():
    text = open(BRIDGE, encoding="utf-8").read()
    m = re.search(r"pub const STATE_GAPS: &\[&str\] = &\[(.*?)\];", text, re.S)
    code = re.findall(r'"([^"]+)"', m.group(1)) if m else []
    rows = []
    if os.path.exists(GAPS):
        with open(GAPS, encoding="utf-8") as f:
            rows = [l.split("\t") for l in f.read().splitlines()[1:] if l.strip()]
    return code, rows


def named_rows(const, path):
    text = open(BRIDGE, encoding="utf-8").read()
    m = re.search(r"pub const " + const + r": &\[&str\] = &\[(.*?)\];", text, re.S)
    code = re.findall(r'"([^"]+)"', m.group(1)) if m else []
    rows = []
    if os.path.exists(path):
        with open(path, encoding="utf-8") as f:
            rows = [l.split("\t") for l in f.read().splitlines()[1:] if l.strip()]
    return code, rows


def sites(needles):
    found = set()
    for d, _, files in os.walk(FAST):
        for name in files:
            if not name.endswith(".rs") or name == "report.rs":
                continue
            path = os.path.join(d, name)
            code = without_tests(open(path, encoding="utf-8").read().replace("\r\n", "\n"))
            if any(re.search(re.escape(n) + r"\b", code) for n in needles):
                found.add(os.path.relpath(path, FAST).replace("\\", "/"))
    return sorted(found)


def ledger_text():
    ported, patterns = bridge_tables()
    kinds = engine_kinds()
    names = {k for k, _ in kinds}
    compared = {r[0]: int(r[1]) for r in tsv_rows(COMPARED)}
    dead = {r[0]: r[1] for r in tsv_rows(DEAD)}
    rows = []
    n_ported = n_partial = 0
    for k, n in kinds:
        where = sites(patterns.get(k, [])) if k in patterns else []
        mv = compared.get("kindmodelview:" + k, 0)
        if k in ported:
            status = "ported" if compared.get(k, 0) + mv else "ported, 0 compared (not done)"
            n_ported += 1
        elif where:
            status = "partial"
            n_partial += 1
        else:
            status = "not yet"
        ho = compared.get("kindhashorder:" + k, 0)
        ha = compared.get("kindhashorderabsent:" + k, 0)
        rows.append(f"| {k} | {n} | {compared.get(k, 0)} | {mv} | {ho} | {ha} | {', '.join(where) or '-'} | {status} |")
    out = [
        "# F17.1 report ledger",
        "",
        "Generated by `docs/fast/tools/report_ledger.py`; do not edit. Every report kind the existing",
        "engine makes under BB2025 (`docs/fast/report_kinds.tsv`, with its count over the coverage",
        "ledgers it was made from), the fast-core modules that make its record (`ffb_fast::report::Rep`",
        "sites), and its status:",
        "",
        "- **ported**: compared by `fast-bench --diff --reports` (`reports::PORTED`);",
        "- **partial**: some sites record it, the kind is not compared yet;",
        "- **not yet**: no record.",
        "",
        "*compared*: the reports compared equal over the runs of `docs/fast/report_compared.tsv`",
        "(`--compared`); *model view*: the reports equal but for roster data the model view holds",
        "(`REPORTMODELVIEW`), compared too; a ported kind with neither is not done. A count lower",
        "than the committed `report_compared.tsv` fails the build unless `docs/fast/report_drops.tsv`",
        "states why. *hash order* and *hash order absent* (m39d): the reports accepted by the",
        "comparison's one tolerance, the engine's process-random order of the Take Root and Monstrous",
        "Mouth strip-ball events (`reports::HASH_ORDER_PAIR`, `REPORTHASHORDER`): the engine's",
        "\"rooted\" text against the fast \"chomped\" one, and, with the ball moving, no engine event",
        "against the fast \"chomped\" one; neither is counted as compared.",
        "",
        f"**{n_ported} ported, {n_partial} partial, {len(kinds) - n_ported - n_partial} not yet, of {len(kinds)} kinds.**",
        "",
        "| kind | engine count | compared | model view | hash order | hash order absent | fast modules | status |",
        "|---|---|---|---|---|---|---|---|",
    ]
    out += rows
    m = re.search(r"pub const PORTED_INJURY: &\[&str\] = &\[(.*?)\];", open(BRIDGE, encoding="utf-8").read(), re.S)
    injury_types = re.findall(r'"([^"]+)"', m.group(1)) if m else []
    out += [
        "",
        "`injury` is compared for the injury types of `reports::PORTED_INJURY`: "
        + ", ".join(injury_types or ["none"])
        + ". The engine's injury reports of the other types are counted as `injury:<type>`.",
        "",
        "## Injury types",
        "",
        "Every injury type the engine names (`step_json.rs`), the `injury` reports of it compared equal",
        "over the runs, and its status; *dead in bb2025* comes from `docs/fast/report_dead.tsv`.",
        "",
        "| injury type | compared | status |",
        "|---|---|---|",
    ]
    problems = []
    for ty in engine_injury_types():
        key = "injury:" + ty
        n = compared.get(key, 0)
        if key in dead and dead[key].startswith("unreachable"):
            # Ported, but no legal action reaches it (only a GUI client's command does).
            status = ("ported, " if ty in injury_types else "") + dead[key]
        elif key in dead:
            status = "dead in bb2025: " + dead[key]
            if ty in injury_types:
                problems.append(f"injury type {ty} is ported and listed dead")
        elif ty in injury_types:
            status = "ported" if n else "ported, 0 compared (not done)"
            if not n:
                problems.append(f"injury type {ty} is ported with 0 compared reports")
        else:
            status = "not yet"
        out.append(f"| {ty} | {n} | {status} |")
    problems += [f"PORTED kind {k} has 0 compared reports" for k in ported
                 if not compared.get(k, 0) + compared.get("kindmodelview:" + k, 0) and k not in dead]
    problems += compared_drops(compared)
    problems += [f"report_dead.tsv names {k}, not an engine injury type" for k in dead
                 if k.startswith("injury:") and k[7:] not in engine_injury_types()]
    gaps_code, gap_rows = state_gaps()
    out += [
        "",
        "## State gaps: carried in the recorder",
        "",
        "Data a report needs that `Position` does not keep from the apply that knows it to the apply",
        "that reports it (`docs/fast/state_gaps.tsv`, kept by hand; `reports::STATE_GAPS` names them).",
        "The recorder carries it (`reports::RecCarry`: outside `Position`, not hashed, written by the",
        "steps through `Dice::report` only and never read by them). Save/resume of a recording game",
        "and the replacement's model view must keep it. Nothing is added to `Position` for it.",
        "",
        "| gap | kinds | what the report needs | what Position holds | how the recorder carries it |",
        "|---|---|---|---|---|",
    ]
    out += ["| " + " | ".join(r) + " |" for r in gap_rows]
    mv_code, mv_rows = named_rows("MODEL_VIEW_NEEDS", MODEL_VIEW)
    out += [
        "",
        "## Needs the model view (F17.2)",
        "",
        "Data a report needs that is roster data, fixed per game: the replacement's model view holds",
        "it, the records do not (`docs/fast/model_view_needs.tsv`, kept by hand;",
        "`reports::MODEL_VIEW_NEEDS` names them). `--reports` counts a report equal to the engine's but",
        "for such data under its name (`REPORTMODELVIEW`); any other rebuild failure or difference is a",
        "fault (`REPORTFAIL`, the run fails).",
        "",
        "| need | kinds | what the report needs | where the model view has it |",
        "|---|---|---|---|",
    ]
    out += ["| " + " | ".join(r) + " |" for r in mv_rows]
    mv_listed = {r[0] for r in mv_rows}
    problems += [f"model-view need {g} of reports::MODEL_VIEW_NEEDS is not in model_view_needs.tsv" for g in mv_code if g not in mv_listed]
    problems += [f"model-view need {g} of model_view_needs.tsv is not in reports::MODEL_VIEW_NEEDS" for g in mv_listed if g not in mv_code]
    problems += [f"PORTED kind {k} is not an engine kind" for k in ported if k not in names]
    problems += [f"PORTED kind {k} has no record site" for k in ported if not sites(patterns.get(k, []))]
    listed = {r[0] for r in gap_rows}
    problems += [f"state gap {g} of reports::STATE_GAPS is not in state_gaps.tsv" for g in gaps_code if g not in listed]
    problems += [f"state gap {g} of state_gaps.tsv is not in reports::STATE_GAPS" for g in listed if g not in gaps_code]
    return "\n".join(out) + "\n", problems, (n_ported, len(kinds))


def main(argv):
    if argv[:1] == ["--refresh"]:
        refresh(argv[1:])
        return 0
    if argv[:1] == ["--compared"]:
        compared_refresh(argv[1:])
        return 0
    text, problems, (n_ported, n) = ledger_text()
    if argv[:1] == ["--check"]:
        old = open(OUT, encoding="utf-8").read().replace("\r\n", "\n") if os.path.exists(OUT) else ""
        if old != text:
            problems.append("REPORT_LEDGER.md is stale: run report_ledger.py")
        for p in problems:
            print("FAIL " + p)
        print(f"REPORT_LEDGER ported={n_ported} kinds={n} problems={len(problems)}")
        return 1 if problems else 0
    with open(OUT, "w", encoding="utf-8", newline="\n") as f:
        f.write(text)
    for p in problems:
        print("FAIL " + p)
    print(f"report_ledger: wrote {OUT}: ported={n_ported} of {n} kinds")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
