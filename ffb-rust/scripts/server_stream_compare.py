"""FINISH_BACKLOG R5.10: compare what the Rust server and the unmodified Java server send to the
Java client, by shape.

Both servers write Java's DebugLog (`logServerCommand`, at DEBUG): one line per command sent, the
command's JSON after the header. The two games roll their own dice (Fortuna), so the streams are
not compared value for value. Compared per kind instead, over whole games:

  - net commands (`netCommandId`) and their JSON keys,
  - model changes in `serverModelSync` (`modelChangeId`) and the keys of their value,
  - reports (`reportId`, in a sync's `reportList` and in `serverGameState`) and their keys.

A kind or a key the Rust server sends and Java never does is a difference (`RUST ONLY`). A kind
Java sends that Rust never did is listed as `JAVA ONLY` -- often only not reached in that game.

Usage: python -I scripts/server_stream_compare.py <java log or folder> <rust log or folder>
Exit 1 when there is a RUST ONLY line.
"""
import json
import os
import sys
from collections import defaultdict


def log_files(path):
    """A log, a folder of logs, or several of either joined by ',' (e.g. the Java game's log
    and the Java-recorded fixtures, `java_server_command_fixtures.jsonl`)."""
    for part in path.split(','):
        if os.path.isdir(part):
            for d, _, fs in os.walk(part):
                for f in sorted(fs):
                    if f.endswith('.log') or f.endswith('.jsonl'):
                        yield os.path.join(d, f)
        else:
            yield part


def commands(path):
    for f in log_files(path):
        with open(f, encoding='utf-8', errors='replace') as fh:
            for line in fh:
                if line.startswith('{"'):
                    # A fixture line (`*.jsonl`): one command Java's server sent, no log header.
                    try:
                        value = json.loads(line)
                    except ValueError:
                        continue
                    if isinstance(value, dict) and 'netCommandId' in value:
                        yield value
                    continue
                i = line.find(' {"')
                # Only what the server sent: DebugLog's server flags start with "->" (->H, ->A,
                # ->HS, ->AC, ->S, ->?, ->AR); client flags end with it (H->, A->, ?->).
                header = line[:i].split() if i >= 0 else []
                if len(header) < 3 or not header[-1].startswith('->'):
                    continue
                try:
                    value = json.loads(line[i + 1:])
                except ValueError:
                    continue
                if isinstance(value, dict) and 'netCommandId' in value:
                    yield value


def keys(obj):
    """The keys with a value: a key written as null reads as absent on the client (and the
    report comparison treats null == absent), so it is not a shape difference."""
    return {k for k, v in obj.items() if v is not None}


def shapes(path):
    """{(layer, kind): set of non-null keys} over every command the server sent."""
    out = defaultdict(set)

    def add_reports(reports):
        for report in reports or []:
            if isinstance(report, dict):
                out[('report', report.get('reportId'))] |= keys(report)

    n = 0
    for cmd in commands(path):
        n += 1
        out[('command', cmd['netCommandId'])] |= keys(cmd)
        changes = (cmd.get('modelChangeList') or {}).get('modelChangeArray') or []
        for change in changes:
            if not isinstance(change, dict):
                continue
            kind = change.get('modelChangeId')
            out[('modelChange', kind)] |= keys(change)
            value = change.get('modelChangeValue')
            if isinstance(value, dict):
                out[('modelChangeValue', kind)] |= keys(value)
        add_reports((cmd.get('reportList') or {}).get('reports'))
    return out, n


def main():
    if len(sys.argv) != 3:
        print(__doc__)
        return 2
    java, n_java = shapes(sys.argv[1])
    rust, n_rust = shapes(sys.argv[2])
    print(f'java: {n_java} commands, {len(java)} kinds; rust: {n_rust} commands, {len(rust)} kinds')
    rust_only = 0
    for key in sorted(set(java) | set(rust), key=lambda k: (k[0], str(k[1]))):
        layer, kind = key
        if key not in java:
            print(f'RUST ONLY {layer} {kind} keys={sorted(rust[key])}')
            rust_only += 1
        elif key not in rust:
            print(f'JAVA ONLY {layer} {kind}')
        else:
            extra, missing = rust[key] - java[key], java[key] - rust[key]
            if extra:
                print(f'RUST ONLY {layer} {kind} keys {sorted(extra)}')
                rust_only += 1
            if missing:
                print(f'JAVA ONLY {layer} {kind} keys {sorted(missing)}')
    print(f'{rust_only} RUST ONLY')
    return 1 if rust_only else 0


if __name__ == '__main__':
    sys.exit(main())
