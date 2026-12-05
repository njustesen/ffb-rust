"""Collect Java-written report JSON (the parity runs' seed_*_java_reports.jsonl) into a committed
fixture: up to three examples per (edition, reportId) with distinct key sets, Java's own wire form.
The Rust ReportFactory test decodes each and re-encodes it (R5.7b / R5.1).

    python -I ffb-rust/scripts/gen_report_fixtures.py
"""
import glob
import json
import os

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..')
OUT = os.path.join(ROOT, 'crates', 'ffb-model', 'src', 'report', 'java_report_fixtures.jsonl')


def main():
    seen = {}
    for edition in ('bb2016', 'bb2020', 'bb2025'):
        files = sorted(glob.glob(os.path.join(ROOT, 'parity', edition, '*', 'seed_*_java_reports.jsonl')))
        for path in files:
            with open(path, encoding='utf-8') as f:
                for line in f:
                    line = line.strip()
                    if not line:
                        continue
                    try:
                        r = json.loads(line)
                    except ValueError:
                        continue
                    r.pop('i', None)
                    rid = r.get('reportId')
                    if not rid:
                        continue
                    shape = tuple(sorted(k for k, v in r.items() if v is not None))
                    bucket = seen.setdefault((edition, rid), {})
                    if shape not in bucket and len(bucket) < 3:
                        bucket[shape] = r
    with open(OUT, 'w', encoding='utf-8', newline='\n') as f:
        for (edition, rid) in sorted(seen):
            for r in seen[(edition, rid)].values():
                f.write(json.dumps({'rules': edition, 'report': r}, separators=(',', ':')) + '\n')
    print(len(seen), 'report kinds,', sum(len(b) for b in seen.values()), 'examples ->', OUT)


if __name__ == '__main__':
    main()
