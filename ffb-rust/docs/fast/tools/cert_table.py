"""Prints one markdown row per run directory of fast-bench (`--diff`, with or without
`--legal-oracle` / `--legal-early`), for the certification report.

Usage: python -I cert_table.py LABEL=DIR [LABEL=DIR ...]

Reads DIR/summary.txt (FASTDIFF, STOPS, OUTS, CACHE) and, when present, DIR/legal.txt (the
TOTAL row's oracle columns and the `EARLY stops` line). A column with no source prints "-".
Columns: set, games, decisions, differences, panics, STOPs, OUTs, oracle equal / checks,
missing, extra (refused + unported + accepted), unsupported and overflow (the decisions with
no list, which the oracle does not check), early stops, early wrong, cache hits.
"""
import os
import sys


def kv(line):
    out = {}
    for tok in line.split():
        if "=" in tok:
            k, v = tok.split("=", 1)
            out.setdefault(k, v)
    return out


def summary(d):
    s = {}
    p = os.path.join(d, "summary.txt")
    if not os.path.exists(p):
        return s
    with open(p, encoding="utf-8", errors="replace") as f:
        for line in f:
            if line.startswith("FASTDIFF "):
                s.update(kv(line))
            elif line.startswith("STOPS "):
                s["stops"] = kv(line).get("games", "-")
            elif line.startswith("OUTS "):
                s["outs"] = kv(line).get("total", "-")
            elif line.startswith("CACHE "):
                c = kv(line)
                s["hits"] = c.get("hits", "-")
    return s


def legal(d):
    out = {}
    p = os.path.join(d, "legal.txt")
    if not os.path.exists(p):
        return out
    head = None
    with open(p, encoding="utf-8", errors="replace") as f:
        for line in f:
            if head is None and line.startswith("step\t"):
                head = line.rstrip("\n").split("\t")
            elif head is not None and line.startswith("BuyInducements\t"):
                # (12-29) The purchase is a game-start input, not a listed decision: its
                # unsupported decisions are the "input" column, not "unsupported".
                row = dict(zip(head, line.rstrip("\n").split("\t")))
                out["input"] = row.get("unsupported", "0")
            elif head is not None and line.startswith("TOTAL\t"):
                row = dict(zip(head, line.rstrip("\n").split("\t")))
                out["checks"] = row.get("oracle_checks", "-")
                out["equal"] = row.get("oracle_equal", "-")
                out["missing"] = row.get("oracle_missing", "-")
                # (12-29) The decisions `legal()` did not list: the oracle checks none of them.
                out["unsupported"] = row.get("unsupported", "-")
                out["overflow"] = row.get("overflow", "-")
                try:
                    out["extra"] = str(sum(int(row.get(k, "0")) for k in ("extra_refused", "extra_unported", "extra_accepted")))
                except ValueError:
                    out["extra"] = "-"
            elif line.startswith("TRUNCATED total "):
                # (12-29) Lists cut at CAP (only Mvp past 17 eligible; listed, every code legal).
                out["truncated"] = line.split()[2]
            elif line.startswith("EARLY stops "):
                t = line.split()
                out["early"] = t[2]
                out["wrong"] = t[4]
    try:
        out["unsupported"] = str(int(out.get("unsupported", "0")) - int(out.get("input", "0")))
    except ValueError:
        pass
    return out


def num(v):
    try:
        return "{:,}".format(int(v))
    except (TypeError, ValueError):
        return v if v else "-"


def main():
    print("| set | games | decisions | differences | panics | STOPs | OUTs | oracle equal / checks | missing | extra | unsupported | overflow | input (purchases) | truncated (Mvp) | early stops | early wrong | cache hits |")
    print("|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|")
    for arg in sys.argv[1:]:
        label, d = arg.split("=", 1)
        s, l = summary(d), legal(d)
        oracle = "-"
        if l.get("checks") not in (None, "-", "0"):
            oracle = "%s / %s" % (num(l["equal"]), num(l["checks"]))
        cells = [label, num(s.get("games")), num(s.get("decisions")), num(s.get("differences")), num(s.get("panics")),
                 num(s.get("stops")), num(s.get("outs")), oracle,
                 num(l.get("missing")) if oracle != "-" else "-", num(l.get("extra")) if oracle != "-" else "-",
                 num(l.get("unsupported")), num(l.get("overflow")), num(l.get("input")), num(l.get("truncated")),
                 num(l.get("early")), num(l.get("wrong")), num(s.get("hits"))]
        print("| " + " | ".join(cells) + " |")


if __name__ == "__main__":
    main()
