"""Fingerprint of what the Java replay dump (FumbblReplayParser --per-replay) depends on.

The replays are fixed inputs, so a Java replay output dir is a pure function of
  (1) the code that turns a replay into <id>.states / <id>.actions.jsonl / <id>.status.json, and
  (2) the corpus: which replay file each replay id resolves to.
If both are unchanged, a saved output is reused and no JVM runs (scripts/replay_java_run.py).

Code boundary ("jar-minus-unreached-ffb-ai", BOUNDARY below):
  * EVERY entry of the jar (or of a classes dir laid ahead of it) is hashed by content: ffb-common,
    ffb-server, ffb-client-logic, all third-party libraries and resources. ffb-common and
    ffb-server load classes by classpath scanning (classgraph, factory registries), so a static
    reference walk would miss them; they are taken whole.
  * EXCEPT the ffb-ai classes (com/fumbbl/ffb/ai/**) that the dump cannot reach: the ffb-ai part
    is the transitive closure of class references from ROOTS, found by scanning each class file
    for the names of other ffb-ai classes (constant pool, descriptors, signatures and string
    constants, slash and dot forms: an over-approximation, so it errs towards "changed"). ffb-ai
    has no reflective loading of its own classes (only sun.misc.Unsafe in ReplayFollow). The
    parity runner, agents, MCTS, ONNX, BC tooling that change for unrelated reasons fall outside.
  * Build metadata is skipped: directory entries, META-INF/MANIFEST.MF, META-INF/maven/**.
The corpus part: the id -> file map exactly as FumbblReplayParser.runPerReplay builds it (input
dirs in order, *.ffbr sorted by name, first id wins), each file with its size and mtime.

Commands (from ffb-rust/):
  python -I scripts/replay_java_fingerprint.py show  --jar J [--classes C] [--corpus D ...]
  python -I scripts/replay_java_fingerprint.py stamp --jar J --out O [--classes C] [--corpus D ...]
  python -I scripts/replay_java_fingerprint.py find  --jar J [--classes C] [--corpus D ...]  (a saved output?)
  python -I scripts/replay_java_fingerprint.py diff  --jar A B           (which boundary entries differ)
  python -I scripts/replay_java_fingerprint.py reached --jar J           (the ffb-ai classes in the boundary)
stamp refuses unless O holds a complete run (run_info.json and a status file for every replay).
"""
import glob
import hashlib
import json
import os
import re
import sys
import time
import zipfile

BOUNDARY = 'v1 jar-minus-unreached-ffb-ai'
FINGERPRINT_FILE = 'java_fingerprint.json'
AI_PREFIX = 'com/fumbbl/ffb/ai/'
ROOTS = ('com/fumbbl/ffb/ai/simulation/FumbblReplayParser',)
DEFAULT_CORPUS = [
    'D:/ffb_replays/fumbbl',
    'D:/ffb_replays/partial',
    'D:/ffb_replays/window',
    'D:/ffb_replays/fumbbl_night_20261122',
    'D:/ffb_replays/fumbbl_night_20261122/partial',
]
_AI_NAME = re.compile(rb'com[/.]fumbbl[/.]ffb[/.]ai[/.][A-Za-z0-9_$/.]+')


def skipped(name):
    return name.endswith('/') or name == 'META-INF/MANIFEST.MF' or name.startswith('META-INF/maven/')


class Entries(dict):
    """{entry name: sha256 digest} of a classpath; .ai_bytes holds the ffb-ai class files."""

    def __init__(self):
        super().__init__()
        self.ai_bytes = {}

    def put(self, name, data):
        self[name] = hashlib.sha256(data).digest()
        if name.startswith(AI_PREFIX) and name.endswith('.class'):
            self.ai_bytes[name] = data


def read_entries(jar, classes=None):
    """Entries of the classpath `classes;jar` (classes dir wins), metadata skipped."""
    out = Entries()
    if jar:
        with zipfile.ZipFile(jar) as z:
            for info in z.infolist():
                if not skipped(info.filename):
                    out.put(info.filename, z.read(info))
    if classes:
        for path in glob.glob(os.path.join(classes, '**', '*'), recursive=True):
            if os.path.isfile(path):
                name = os.path.relpath(path, classes).replace('\\', '/')
                if not skipped(name):
                    with open(path, 'rb') as f:
                        out.put(name, f.read())
    return out


def reached_ai_classes(entries, roots=ROOTS):
    """Class names (no .class) under com/fumbbl/ffb/ai/ reachable from roots by name references."""
    ai = {n[:-len('.class')] for n in entries if n.startswith(AI_PREFIX) and n.endswith('.class')}
    seen, todo = set(), [r for r in roots if r in ai]
    while todo:
        c = todo.pop()
        if c in seen:
            continue
        seen.add(c)
        for m in _AI_NAME.findall(entries.ai_bytes[c + '.class']):
            name = m.decode('ascii').replace('.', '/')
            # a match may run into a following ".class"/"." or carry a trailing '/' ; try prefixes
            while name and name not in ai:
                cut = max(name.rfind('/'), name.rfind('$'))
                if cut <= len(AI_PREFIX) - 1:
                    name = ''
                    break
                name = name[:cut]
            if name and name not in seen:
                todo.append(name)
        # nested classes of a reached class are part of it
        for other in ai:
            if other.startswith(c + '$') and other not in seen:
                todo.append(other)
    return seen


def code_fingerprint(jar, classes=None, entries=None):
    """(sha256 hex, info dict) over the boundary entries."""
    if entries is None:
        entries = read_entries(jar, classes)
    reached = reached_ai_classes(entries)
    h = hashlib.sha256()
    h.update(BOUNDARY.encode() + b'\n')
    n = 0
    for name in sorted(entries):
        if name.startswith(AI_PREFIX) and (not name.endswith('.class') or name[:-6] not in reached):
            continue
        h.update(name.encode() + b'\0' + entries[name])
        n += 1
    ai_total = sum(1 for k in entries if k.startswith(AI_PREFIX) and k.endswith('.class'))
    return h.hexdigest(), {'entries_hashed': n, 'ffb_ai_classes_reached': len(reached),
                           'ffb_ai_classes_total': ai_total}


def corpus_map(dirs):
    """{replay id: path}, the FumbblReplayParser.runPerReplay rule (dirs in order, names sorted)."""
    by_id = {}
    for d in dirs:
        files = sorted((f for f in glob.glob(os.path.join(d, '*.ffbr')) if os.path.isfile(f)),
                       key=os.path.basename)
        for f in files:
            by_id.setdefault(os.path.basename(f)[:-len('.ffbr')], f)
    return by_id


def corpus_fingerprint(dirs):
    h = hashlib.sha256()
    h.update(json.dumps([d.replace('\\', '/').rstrip('/') for d in dirs]).encode() + b'\n')
    m = corpus_map(dirs)
    for rid in sorted(m):
        st = os.stat(m[rid])
        h.update(('%s %s %d %d\n' % (rid, m[rid].replace('\\', '/'), st.st_size, int(st.st_mtime))).encode())
    return h.hexdigest(), len(m)


def combine(code_sha, corpus_sha):
    return hashlib.sha256(('%s\n%s\n%s\n' % (BOUNDARY, code_sha, corpus_sha)).encode()).hexdigest()


def fingerprint(jar, classes=None, corpus=None):
    corpus = corpus or DEFAULT_CORPUS
    code_sha, info = code_fingerprint(jar, classes)
    corpus_sha, n = corpus_fingerprint(corpus)
    return {'fingerprint': combine(code_sha, corpus_sha), 'boundary': BOUNDARY,
            'code_sha256': code_sha, 'corpus_sha256': corpus_sha, 'corpus': corpus, 'replays': n,
            'jar': jar.replace('\\', '/') if jar else None, 'classes': classes, **info}


def load(out):
    try:
        with open(os.path.join(out, FINGERPRINT_FILE)) as f:
            return json.load(f)
    except (OSError, ValueError):
        return None


def complete(out):
    """None if out holds a finished run (run_info + a status file per replay), else the reason."""
    try:
        with open(os.path.join(out, 'run_info.json')) as f:
            info = json.load(f)
    except (OSError, ValueError):
        return 'no run_info.json in %s' % out
    n = len(glob.glob(os.path.join(out, '*.status.json')))
    if n < info.get('replays', 0):
        return '%s holds %d status files of %d replays' % (out, n, info.get('replays', 0))
    return None


SEARCH_ROOTS = ['D:/ffb_replay_parity']


def find_output(fingerprint_hex, roots=None):
    """A stamped, complete output dir (a direct child of a root) with this fingerprint, or None."""
    for root in roots or SEARCH_ROOTS:
        for d in sorted(glob.glob(os.path.join(root, '*', FINGERPRINT_FILE))):
            out = os.path.dirname(d)
            rec = load(out)
            if rec and rec.get('fingerprint') == fingerprint_hex and complete(out) is None:
                return out.replace('\\', '/')
    return None


def verify_saved(out, corpus):
    """None if out's stamp is intact and its corpus is unchanged on disk, else the reason."""
    rec = load(out)
    if rec is None:
        return 'no %s in %s' % (FINGERPRINT_FILE, out)
    if rec.get('boundary') != BOUNDARY:
        return '%s stamped with boundary %r, this script is %r' % (out, rec.get('boundary'), BOUNDARY)
    if combine(rec.get('code_sha256'), rec.get('corpus_sha256')) != rec.get('fingerprint'):
        return '%s: fingerprint does not match its parts' % out
    norm = [d.replace('\\', '/').rstrip('/') for d in corpus]
    if [d.replace('\\', '/').rstrip('/') for d in rec.get('corpus', [])] != norm:
        return '%s was made from corpus %s, not %s' % (out, rec.get('corpus'), norm)
    now, _ = corpus_fingerprint(corpus)
    if now != rec.get('corpus_sha256'):
        return 'the corpus changed on disk since %s was stamped' % out
    return complete(out)


def stamp(out, fp):
    why = complete(out)
    if why:
        raise SystemExit('refusing to stamp: ' + why)
    rec = dict(fp, stamped=time.strftime('%Y-%m-%d %H:%M:%S'))
    with open(os.path.join(out, FINGERPRINT_FILE), 'w') as f:
        json.dump(rec, f, indent=1)
        f.write('\n')
    return rec


def _args(argv):
    opts = {'--jar': [], '--corpus': [], '--classes': None, '--out': None}
    key = None
    for a in argv:
        if a in opts:
            key = a
            continue
        if key in ('--jar', '--corpus'):
            opts[key].append(a)
        elif key:
            opts[key] = a
            key = None
    return opts


def main(argv):
    cmd, o = argv[0], _args(argv[1:])
    jar = o['--jar'][0] if o['--jar'] else None
    if cmd == 'show':
        print(json.dumps(fingerprint(jar, o['--classes'], o['--corpus']), indent=1))
    elif cmd == 'stamp':
        rec = stamp(o['--out'], fingerprint(jar, o['--classes'], o['--corpus']))
        print('stamped %s: %s' % (os.path.join(o['--out'], FINGERPRINT_FILE), rec['fingerprint']))
    elif cmd == 'find':
        fp = fingerprint(jar, o['--classes'], o['--corpus'])
        hit = find_output(fp['fingerprint'])
        print('%s %s' % (fp['fingerprint'], hit or 'none'))
        return 0 if hit else 1
    elif cmd == 'reached':
        for c in sorted(reached_ai_classes(read_entries(jar, o['--classes']))):
            print(c)
    elif cmd == 'diff':
        a, b = (read_entries(j) for j in o['--jar'][:2])
        ra, rb = reached_ai_classes(a), reached_ai_classes(b)

        def inside(name, reached):
            return not name.startswith(AI_PREFIX) or (name.endswith('.class') and name[:-6] in reached)
        names = sorted(set(a) | set(b))
        inb = [n for n in names if (inside(n, ra) or inside(n, rb)) and a.get(n) != b.get(n)]
        out = [n for n in names if not (inside(n, ra) or inside(n, rb)) and a.get(n) != b.get(n)]
        print('boundary entries that differ: %d' % len(inb))
        for n in inb:
            print('  ' + n)
        print('entries outside the boundary that differ: %d' % len(out))
        for n in out[:40]:
            print('  ' + n)
    else:
        print(__doc__)
        return 2
    return 0


if __name__ == '__main__':
    sys.exit(main(sys.argv[1:]))
