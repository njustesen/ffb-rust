"""FINISH_BACKLOG R7.3: for each report docs/NEVER_REACHED.md lists as reachable by code in an
edition, the Rust report class / ReportId and whether any ffb-engine file names one inside its
test module (`tested=Y`). Usage: python -I scripts/never_reached_tests.py <ffb-rust dir> [bb2025|bb2020|bb2016]"""
import os, re, sys
root = sys.argv[1]
nr = open(root + "/docs/NEVER_REACHED.md", encoding="utf-8").read()
ed = sys.argv[2] if len(sys.argv) > 2 else "bb2025"
sec = nr.split("## " + ed)[1].split("\n## ")[0]
live = re.findall(r"^- `(\w+)`: (.*)$", sec.split("**Reachable by code in " + ed)[1], re.M)
table = open(root + "/crates/ffb-model/src/report/report_factory_table.rs", encoding="utf-8").read()
rid = open(root + "/crates/ffb-model/src/report/report_id.rs", encoding="utf-8").read()
const_to_name = dict(re.findall(r"ReportId::(\w+) => \"(\w+)\"", rid))
name_to_cls = {}
for const, cls in re.findall(r"\(ReportId::(\w+), [^)]*\) => Box::new\(crate::report::[\w:]*::(\w+)::from_json", table):
    name_to_cls.setdefault(const_to_name.get(const), set()).add(cls)
    name_to_cls[const_to_name.get(const)].add("ReportId::" + const)
files = []
for d, _, fs in os.walk(root + "/crates/ffb-engine/src"):
    for f in fs:
        if f.endswith(".rs"):
            p = os.path.join(d, f)
            t = open(p, encoding="utf-8", errors="replace").read()
            i = t.find("#[cfg(test)]")
            files.append((p, t[:i] if i >= 0 else t, t[i:] if i >= 0 else ""))
for name, owner in live:
    classes = name_to_cls.get(name, set())
    pat = lambda c: re.escape(c) + r"\b"
    prod = sorted({os.path.relpath(p, root) for p, body, _ in files for c in classes if not c.startswith("ReportId") and re.search(r"\b" + c + r"\b", body)})
    tested = sorted({os.path.relpath(p, root) for p, _, tests in files for c in classes if re.search(pat(c), tests)})
    print(f"{name:40} tested={'Y' if tested else 'n'} prod={len(prod)} {owner[:60]}")
    if not tested:
        for p in prod[:4]:
            print("      ", p)
