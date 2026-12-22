"""Goal check for BACKLOG §O (replay processing parity). Exit 0 + 'DONE' only when it is met.

User goal (2026-11-22): "check all the downloaded replays and make sure we can process all of them;
get all states and actions. Make sure Rust engine does the same as Java in that respect."

Meaning, as checked here:
  * The corpus is EVERY downloaded FUMBBL replay (*.ffbr) in the CORPUS directories below, finished
    and unfinished alike, deduplicated by replay id.
  * Java (the harness's replay processor, on the in-repo engine) processes every replay completely:
    no exception, 0 skipped model syncs, 0 record-building errors, and the replayed end state equals
    the replay's own end state (end check OK).
  * Rust processes every replay the same way and produces, for every replay,
      - the SAME state sequence: one line per model sync, the sha256 of the canonical full Game JSON
        (Java Game.toJsonValue(), keys sorted) after that sync is applied, and
      - the SAME action records (the decision records the Java parser extracts), byte for byte.
  * Model-change ids that the in-repo engine does not know (a newer FUMBBL server) are dropped on
    both sides and only reported; they carry state this engine version has no field for.

Where the outputs are: docs/replay_manifest.json
  {"java": {"tool": <jar path>, "out": <dir>}, "rust": {"tool": <exe path>, "out": <dir>}}
Each out dir holds run_info.json {"tool_sha256": ...} and, per replay id:
  <id>.states        one line per applied model sync: "<sync index> <sha256>"
  <id>.actions.jsonl the action records, one JSON object per line
  <id>.status.json   {"exception": null|str, "skipped_syncs": int, "record_errors": {kind: n},
                      "end_check": "OK"|<text>, "unknown_model_changes": {id: n}}
The run_info tool_sha256 must equal the current sha256 of the manifest's tool, so an output can
only count if it came from the tool the manifest names.

Java side by fingerprint (2026-12-15): when the manifest's java entry carries "fingerprint", the
out dir must hold java_fingerprint.json with that fingerprint (scripts/replay_java_fingerprint.py:
the dump's code boundary in the jar + the corpus files' sizes and mtimes), intact and with the
corpus unchanged on disk. The jar may then be deleted; if it still exists its fingerprint must
match. --java-jar <jar> looks up a saved output with that jar's fingerprint and uses it (no JVM),
or prints the scripts/replay_java_run.py command that makes one.

Further frozen sets (U3.1, 2026-12-14) live in the manifest's "sets" map, each checked alone:
  "sets": {<name>: {"corpus": [<dir>...], "ids": [<replay id>...], "java": {...}, "rust": {...}}}
The set's corpus must hold exactly its frozen "ids" (a replay added or lost is red).

Usage (from ffb-rust/): python -I scripts/replay_parity_check.py [--verbose] [--set <name>] [--java-jar <jar>]
"""
import glob
import hashlib
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
sys.path.insert(0, HERE)
import replay_java_fingerprint as rjf  # noqa: E402
MANIFEST = os.path.join(ROOT, 'docs', 'replay_manifest.json')
CORPUS = [
    'D:/ffb_replays/fumbbl',
    'D:/ffb_replays/partial',
    'D:/ffb_replays/window',
    'D:/ffb_replays/fumbbl_night_20261122',
    'D:/ffb_replays/fumbbl_night_20261122/partial',
]
SHOW = 8


def sha256(path):
    h = hashlib.sha256()
    with open(path, 'rb') as f:
        for chunk in iter(lambda: f.read(1 << 20), b''):
            h.update(chunk)
    return h.hexdigest()


def corpus_ids(corpus=CORPUS):
    ids = {}
    for d in corpus:
        for f in glob.glob(os.path.join(d, '*.ffbr')):
            ids.setdefault(os.path.basename(f)[:-len('.ffbr')], f)
    return ids


def read(path, mode='rb'):
    try:
        with open(path, mode) as f:
            return f.read()
    except OSError:
        return None


def status_problems(st):
    out = []
    if st is None:
        return ['no status']
    if st.get('exception'):
        out.append('exception: ' + str(st['exception'])[:120])
    if st.get('skipped_syncs', 1):
        out.append('skipped syncs %s' % st.get('skipped_syncs'))
    if st.get('record_errors', {'?': 1}):
        out.append('record errors %s' % st.get('record_errors'))
    if st.get('end_check') != 'OK':
        out.append('end check: %s' % st.get('end_check'))
    return out


def java_fingerprint_ok(cfg, corpus, lines):
    """Java side with a "fingerprint": the out dir's stamp must carry it, intact, on the same corpus.
    The jar may be gone; if it is still there its fingerprint must match too."""
    out, want = cfg.get('out') or '', cfg['fingerprint']
    rec = rjf.load(out)
    if rec is None or rec.get('fingerprint') != want:
        lines.append('TODO java outputs in %s are not stamped with fingerprint %s... (stamp %s)'
                     % (out, want[:12], (rec or {}).get('fingerprint', 'none')[:12]))
        return False
    why = rjf.verify_saved(out, corpus)
    if why:
        lines.append('TODO java ' + why)
        return False
    tool = cfg.get('tool')
    if tool and os.path.isfile(tool):
        have = rjf.fingerprint(tool, cfg.get('classes'), corpus)['fingerprint']
        if have != want:
            lines.append('TODO java tool %s has fingerprint %s..., the manifest says %s...'
                         % (tool, have[:12], want[:12]))
            return False
    lines.append('ok   java outputs in %s carry fingerprint %s... (jar %s)'
                 % (out, want[:12], tool if tool and os.path.isfile(tool) else 'gone, not needed'))
    return True


def side(name, cfg, ids, lines, corpus=None):
    """Validate one engine's outputs; return {id: (states sha256, actions sha256, out dir)} for the
    good ones."""
    tool, out = cfg.get('tool'), cfg.get('out')
    if name == 'java' and cfg.get('fingerprint'):
        if not java_fingerprint_ok(cfg, corpus, lines):
            return None
    else:
        if not tool or not os.path.isfile(tool):
            lines.append('TODO %s tool missing: %s' % (name, tool))
            return None
        info = read(os.path.join(out or '', 'run_info.json'), 'r')
        if info is None:
            lines.append('TODO %s run_info.json missing in %s' % (name, out))
            return None
        want = sha256(tool)
        if json.loads(info).get('tool_sha256') != want:
            lines.append('TODO %s outputs in %s were not made by %s (sha256 %s...)' % (name, out, tool, want[:12]))
            return None
    good, missing, bad, unknown = {}, [], [], {}
    for rid in sorted(ids, key=lambda s: int(s) if s.isdigit() else 0):
        states = read(os.path.join(out, rid + '.states'))
        actions = read(os.path.join(out, rid + '.actions.jsonl'))
        st_raw = read(os.path.join(out, rid + '.status.json'), 'r')
        if states is None or actions is None or st_raw is None:
            missing.append(rid)
            continue
        st = json.loads(st_raw)
        for k, v in (st.get('unknown_model_changes') or {}).items():
            unknown[k] = unknown.get(k, 0) + v
        probs = status_problems(st)
        if probs:
            bad.append((rid, probs))
        # Digests, not the bytes: both sides' 2,224 outputs held whole took ~13 GB (U8.1, 12-22).
        # A differing replay is re-read from <out> for its first differing line.
        good[rid] = (hashlib.sha256(states).digest(), hashlib.sha256(actions).digest(), out)
    clean = len(ids) - len(missing) - len(bad)
    tag = 'ok  ' if clean == len(ids) else 'TODO'
    lines.append('%s %s processes %d/%d replays completely (missing outputs %d, incomplete %d)'
                 % (tag, name, clean, len(ids), len(missing), len(bad)))
    for rid in missing[:SHOW]:
        lines.append('       %s %s: no outputs' % (name, rid))
    for rid, probs in bad[:SHOW]:
        lines.append('       %s %s: %s' % (name, rid, '; '.join(probs)))
    if bad:
        kinds = {}
        for _, probs in bad:
            for p in probs:
                key = p.split(':')[0].split(' {')[0]
                kinds[key] = kinds.get(key, 0) + 1
        lines.append('       %s incomplete by kind: %s' % (name, kinds))
    if unknown:
        lines.append('info %s dropped model changes unknown to the in-repo engine: %s' % (name, unknown))
    return good if clean == len(ids) else {k: v for k, v in good.items() if k not in dict(bad)}


def first_diff(rid, ext, java, rust):
    """The first differing line of <rid><ext> between the two sides' out dirs."""
    a = (read(os.path.join(java[rid][2], rid + ext)) or b'').decode()
    b = (read(os.path.join(rust[rid][2], rid + ext)) or b'').decode()
    al, bl = a.splitlines(), b.splitlines()
    for i in range(min(len(al), len(bl))):
        if al[i] != bl[i]:
            return 'line %d' % (i + 1)
    return 'length %d vs %d lines' % (len(al), len(bl))


def main():
    verbose = '--verbose' in sys.argv
    set_name = sys.argv[sys.argv.index('--set') + 1] if '--set' in sys.argv else None
    lines = []
    raw = read(MANIFEST, 'r')
    if raw is None:
        lines.append('TODO docs/replay_manifest.json missing (no certified Java + Rust run yet)')
        print('\n'.join(lines))
        print('NOT DONE')
        return 1
    man = json.loads(raw)
    frozen_ok = True
    if set_name is None:
        ids = corpus_ids()
        lines.append('info corpus: %d replays in %d directories' % (len(ids), len(CORPUS)))
    else:
        man = (man.get('sets') or {}).get(set_name)
        if man is None:
            print('TODO set %s not in docs/replay_manifest.json' % set_name)
            print('NOT DONE')
            return 1
        ids = corpus_ids(man['corpus'])
        frozen = set(str(r) for r in man.get('ids', []))  # the manifest holds them as numbers
        extra, lost = sorted(set(ids) - frozen), sorted(frozen - set(ids))
        frozen_ok = not extra and not lost
        lines.append('%s set %s: %d replays on disk, %d frozen (extra %d, lost %d)'
                     % ('ok  ' if frozen_ok else 'TODO', set_name, len(ids), len(frozen), len(extra), len(lost)))
        ids = {r: f for r, f in ids.items() if r in frozen}
    corpus = CORPUS if set_name is None else man['corpus']
    java_cfg = man.get('java', {})
    if '--java-jar' in sys.argv:
        jar = sys.argv[sys.argv.index('--java-jar') + 1]
        fp = rjf.fingerprint(jar, None, corpus)['fingerprint']
        hit = rjf.find_output(fp)
        if hit is None:
            print('TODO no saved Java output with fingerprint %s for %s; run (in the background):' % (fp, jar))
            print('  python -I scripts/replay_java_run.py --jar %s --out <new dir> --corpus %s'
                  % (jar, ' '.join(corpus)))
            print('NOT DONE')
            return 1
        java_cfg = {'tool': jar, 'out': hit, 'fingerprint': fp}
        lines.append('info --java-jar %s: reusing %s (no JVM); manifest java entry: %s'
                     % (jar, hit, json.dumps(java_cfg)))
    java = side('java', java_cfg, ids, lines, corpus)
    rust = side('rust', man.get('rust', {}), ids, lines)
    done = frozen_ok and java is not None and rust is not None and len(java) == len(ids) and len(rust) == len(ids)
    if java is not None and rust is not None:
        both = sorted(set(java) & set(rust))
        sdiff = [r for r in both if java[r][0] != rust[r][0]]
        adiff = [r for r in both if java[r][1] != rust[r][1]]
        n = len(ids)
        lines.append('%s states identical: %d/%d replays' % ('ok  ' if not sdiff and len(both) == n else 'TODO',
                                                             len(both) - len(sdiff), n))
        for r in sdiff[:SHOW if not verbose else None]:
            lines.append('       states %s differ at %s' % (r, first_diff(r, '.states', java, rust)))
        lines.append('%s actions identical: %d/%d replays' % ('ok  ' if not adiff and len(both) == n else 'TODO',
                                                              len(both) - len(adiff), n))
        for r in adiff[:SHOW if not verbose else None]:
            lines.append('       actions %s differ at %s' % (r, first_diff(r, '.actions.jsonl', java, rust)))
        done = done and not sdiff and not adiff
    print('\n'.join(lines))
    print('DONE' if done else 'NOT DONE')
    return 0 if done else 1


if __name__ == '__main__':
    sys.exit(main())
