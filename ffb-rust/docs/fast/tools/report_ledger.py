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
BRIDGE = os.path.join(ROOT, "crates", "ffb-fast-bridge", "src", "reports.rs")
FAST = os.path.join(ROOT, "crates", "ffb-fast", "src")


def refresh(paths):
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
    rows = []
    n_ported = n_partial = 0
    for k, n in kinds:
        where = sites(patterns.get(k, [])) if k in patterns else []
        if k in ported:
            status = "ported"
            n_ported += 1
        elif where:
            status = "partial"
            n_partial += 1
        else:
            status = "not yet"
        rows.append(f"| {k} | {n} | {', '.join(where) or '-'} | {status} |")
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
        f"**{n_ported} ported, {n_partial} partial, {len(kinds) - n_ported - n_partial} not yet, of {len(kinds)} kinds.**",
        "",
        "| kind | engine count | fast modules | status |",
        "|---|---|---|---|",
    ]
    out += rows
    m = re.search(r"pub const PORTED_INJURY: &\[&str\] = &\[(.*?)\];", open(BRIDGE, encoding="utf-8").read(), re.S)
    injury_types = re.findall(r'"([^"]+)"', m.group(1)) if m else []
    out += [
        "",
        "`injury` is compared for the injury types of `reports::PORTED_INJURY`: "
        + ", ".join(injury_types or ["none"])
        + ". The engine's injury reports of the other types are counted as `injury:<type>`.",
    ]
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
    problems = [f"model-view need {g} of reports::MODEL_VIEW_NEEDS is not in model_view_needs.tsv" for g in mv_code if g not in mv_listed]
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
