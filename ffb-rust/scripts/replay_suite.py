"""The `replay` suite (FINISH_BACKLOG R6.1f, REPLAY_PARITY_PLAN N5): 100 FUMBBL bb2025 replays
followed by the Java engine (ReplayFollower), their dice + decision tapes replayed by Java
(TapeReplay) and Rust (tape_replay), each replay checked against docs/replay_suite.json.

Each manifest entry names the replay, the sync the follower ends at, and the expected end:
"whistle" (the final whistle) or a known limit "K1".."K8" (FINISH_BACKLOG R6.1, the newer
FUMBBL server differs from this engine; Java is the truth). A replay is green when the follower
ends where the manifest says (a stop at a known limit at exactly its sync, or the whistle) and
both tapes end OK. A follower stop BEFORE the manifest sync is a regression; one AFTER it is an
improvement the manifest must take (rerun with --write after reading the new stop).

usage:
  replay_suite.py run <outdir> [--workers N] [--build] [--jar J] [--rust EXE] [--profile P]
                                                          follow + tapes + check (pin it: pinned.cmd)
  replay_suite.py check <outdir>                          check an existing run
  replay_suite.py write <outdir>                          rewrite the manifest's syncs from a run
                                                          (outcome labels are kept; new stops
                                                          must be labelled by hand)
  replay_suite.py sample <n> --seed S [--replay-dir D]    draw the suite: n replays, a seeded
                                                          random sample of the corpus directory
The replays are read from --replay-dir (default D:/ffb_replays/fumbbl_night_20261122).
--jar / --rust run a frozen pair (cert_chain.ps1 -suites replay) instead of the in-repo jar and
target-fix's tape_replay.

UPSTREAM_BACKLOG U3.4: a bb2020 and a bb2016 section, each a seeded sample of its own corpus:
  replay_suite.py section <edition> <n> --seed S (--replay-dir D | --ids-dir D)
draws n replays of that edition (from the .ffbr files of D, or the ids named by the
sub-directories of D, each found under D:/ffb_replays/*/) and puts them in the manifest with
their own path and edition, replacing that edition's section; an entry with no edition is
bb2025. --manifest M works on another manifest file (to record a section without touching the
one a running certification reads).

UPSTREAM_BACKLOG U2.4: the suite is a fixed, seeded random sample, not hand-picked (`sample`);
a known-limit stop is checked by its signature (the follower's "(step .. turnMode .. dialog ..
acting ..)" at the stop), not only by its sync; the commands both tapes replayed are counted.
`run` writes <outdir>/verdict.txt, which cert_tally.py reads.

UPSTREAM_BACKLOG U1.6: each replay is followed at the oracle point of its date
(scripts/replay_profile.py): the follower runs that point's jar (--jar for 3.2.0, the U1.4
oracle jars for 0909 / 1121 / u14head), the tape's meta.json names the point, Java's TapeReplay
runs the jar that recorded the tape and Rust's tape_replay the matching ServerRevision.
  --profile auto     a point per replay by its date
  --profile <point>  every replay at one point (3.2.0: the single-jar run)
Without --profile the manifest's "profile" holds, else 3.2.0: docs/replay_suite.json was recorded
on the 3.2.0 jar, and U1.6 measured that the date's point is not yet better everywhere
(UPSTREAM_MERGE.md "U1.6").
`check` also reports a tape whose meta revision is not the point its replay's date picks.
"""
import concurrent.futures as cf
import glob
import json
import os
import random
import re
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import replay_profile  # noqa: E402

RUST_ROOT = os.path.dirname(HERE)
REPO = os.path.dirname(RUST_ROOT)
MANIFEST = os.path.join(RUST_ROOT, 'docs', 'replay_suite.json')
SERVER_DIR = os.path.join(REPO, 'ffb-java', 'ffb', 'ffb-server')
JAR = os.path.join(REPO, 'ffb-java', 'ffb', 'ffb-ai', 'target', 'ffb-ai-jar-with-dependencies.jar')
RUST = os.path.join(os.path.dirname(REPO), 'target-fix', 'release', 'tape_replay.exe')
JAVA = ['java', '--add-opens', 'java.base/java.util=ALL-UNNAMED', '-cp', JAR]

# U3.4: the follower also ends a replay with `STOP sync N after <reason> | ...` (a bb2020 replay
# whose command syncs differ); its reason is the stop's signature.
LINE = re.compile(r'^(\d+) EQUAL sync \d+ \| (?:END game finished at sync (\d+)|(?:NO_MATCH|STOP) sync (\d+)'
                  r'(?: \(([^)]*)\)| (?!\()([^|]*?)\s*(?:\||$))?)')
TAPE = re.compile(r'^(OK|DIVERGED|ERROR|FAIL)\S*\s+\S*?[\\/](\d+)\s')
COMMANDS = re.compile(r'\b(\d+) commands\b')


def arg(name, default):
    if name in sys.argv:
        return sys.argv[sys.argv.index(name) + 1]
    return default


# A frozen pair for a certification (cert_chain.ps1 -suites replay).
MANIFEST = arg('--manifest', MANIFEST)
JAR = arg('--jar', JAR)
RUST = arg('--rust', RUST)
JAVA = ['java', '--add-opens', 'java.base/java.util=ALL-UNNAMED', '-cp', JAR]


def java(jar):
    return ['java', '--add-opens', 'java.base/java.util=ALL-UNNAMED', '-cp', jar]


def profile_mode(manifest):
    """U1.6: 'auto' (a point per replay by its date) or one oracle point for every replay."""
    mode = arg('--profile', manifest.get('profile', '3.2.0'))
    if mode != 'auto' and mode not in replay_profile.NAMES:
        sys.exit('--profile must be auto or one of %s' % replay_profile.NAMES)
    return mode


def replay_point(path, mode):
    return replay_profile.profile(path) if mode == 'auto' else mode


def tape_jar(tape_dir):
    """The jar that recorded a tape (its meta.json revision), for Java's TapeReplay."""
    try:
        with open(os.path.join(tape_dir, 'meta.json'), encoding='utf-8') as f:
            revision = json.load(f).get('revision', '3.2.0')
        return replay_profile.jar(replay_profile.point_of_revision(revision), JAR)
    except (OSError, ValueError, KeyError):
        return JAR


def load_manifest():
    with open(MANIFEST, encoding='utf-8') as f:
        return json.load(f)


def follow_results(log):
    """{id: (kind, sync, signature)}; the signature is the follower's state at a stop."""
    out = {}
    for line in open(log, encoding='utf-8', errors='replace'):
        m = LINE.match(line)
        if m:
            out[m.group(1)] = ('whistle', int(m.group(2)), None) if m.group(2) else \
                ('stop', int(m.group(3)), m.group(4) if m.group(4) is not None else m.group(5))
    return out


def tape_results(log, counts=None):
    """{id: {'java': verdict, 'rust': verdict}} from the tapes log ('=== java' / '=== rust').
    With `counts` (a dict), the commands each side replayed are summed into counts[side]."""
    out, side = {}, None
    for line in open(log, encoding='utf-8', errors='replace'):
        if line.startswith('=== '):
            side = line[4:].strip()
            continue
        m = TAPE.match(line)
        if m and side:
            out.setdefault(m.group(2), {})[side] = m.group(1)
            c = COMMANDS.search(line)
            if counts is not None and c:
                counts[side] = counts.get(side, 0) + int(c.group(1))
    return out


def sample(n, seed):
    """U2.4: the suite's replays are a seeded random sample of the corpus directory."""
    replay_dir = arg('--replay-dir', 'D:/ffb_replays/fumbbl_night_20261122')
    corpus = sorted(os.path.basename(p)[:-5] for p in glob.glob(os.path.join(replay_dir, '*.ffbr')))
    ids = sorted(random.Random(seed).sample(corpus, n), key=int)
    manifest = {
        'about': 'U2.4 replay suite: %d FUMBBL bb2025 replays drawn by random.Random(%d).sample from '
                 'the %d in %s; each with the sync the Java follower ends at, the expected end '
                 '(whistle or a stop label) and, for a stop, its signature. Checked by '
                 'scripts/replay_suite.py.' % (n, seed, len(corpus), replay_dir),
        'replay_dir': replay_dir,
        'sample': {'seed': seed, 'n': n, 'corpus': len(corpus)},
        'recorded': 'not yet: run `replay_suite.py run <dir>` then `write <dir>`',
        'replays': [{'id': i, 'end': 'UNRUN', 'sync': 0} for i in ids],
    }
    with open(MANIFEST, 'w', encoding='utf-8') as f:
        json.dump(manifest, f, indent=1)
        f.write('\n')
    print('wrote', MANIFEST, '(%d of %d, seed %d)' % (n, len(corpus), seed))
    return 0


def section(edition, n, seed):
    """U3.4: a seeded sample of one edition's corpus, stored with each replay's own path."""
    manifest = load_manifest()
    taken = {e['id'] for e in manifest['replays'] if e.get('edition', 'bb2025') != edition}
    if arg('--ids-dir', None):
        ids_dir = arg('--ids-dir', None)
        ids = sorted(os.path.basename(p.rstrip('/\\')) for p in glob.glob(os.path.join(ids_dir, '*', '')))
        paths = {}
        for d in sorted(glob.glob('D:/ffb_replays/*/')):
            for i in ids:
                p = os.path.join(d, i + '.ffbr')
                if i not in paths and os.path.exists(p):
                    paths[i] = p.replace('\\', '/')
        source = 'the ids of %s' % ids_dir
    else:
        replay_dir = arg('--replay-dir', None)
        if not replay_dir:
            sys.exit('section needs --replay-dir or --ids-dir')
        paths = {os.path.basename(p)[:-5]: p.replace('\\', '/') for p in glob.glob(os.path.join(replay_dir, '*.ffbr'))}
        source = replay_dir
    corpus = sorted(i for i in paths if i not in taken)
    ids = sorted(random.Random(seed).sample(corpus, n), key=int)
    keep = [e for e in manifest['replays'] if e.get('edition', 'bb2025') != edition]
    manifest['replays'] = keep + [{'id': i, 'edition': edition, 'path': paths[i], 'end': 'UNRUN', 'sync': 0}
                                  for i in ids]
    manifest.setdefault('sections', {})[edition] = {
        'seed': seed, 'n': n, 'corpus': len(corpus), 'source': source,
        'about': 'U3.4: %d %s replays drawn by random.Random(%d).sample from %d (%s)'
                 % (n, edition, seed, len(corpus), source)}
    with open(MANIFEST, 'w', encoding='utf-8') as f:
        json.dump(manifest, f, indent=1)
        f.write('\n')
    print('wrote', MANIFEST, '(%s: %d of %d, seed %d)' % (edition, n, len(corpus), seed))
    return 0


def run(outdir, workers, build):
    manifest = load_manifest()
    replay_dir = arg('--replay-dir', manifest.get('replay_dir', 'D:/ffb_replays/fumbbl_night_20261122'))
    replays = [e.get('path') or os.path.join(replay_dir, e['id'] + '.ffbr') for e in manifest['replays']]
    os.makedirs(outdir, exist_ok=True)
    t0 = time.time()
    if build:
        rc = subprocess.call(['mvn', '-o', '-q', '-DskipTests', 'package'], cwd=os.path.join(REPO, 'ffb-java', 'ffb'),
                             shell=True)
        if rc != 0:
            sys.exit('mvn package failed rc=%d' % rc)
    # U1.6: the replays grouped by the jar of their oracle point; at most `workers` JVMs at once.
    mode = profile_mode(manifest)
    groups = {}
    for path in replays:
        groups.setdefault(replay_profile.jar(replay_point(path, mode), JAR), []).append(path)
    for path in list(groups) + [RUST]:
        if not os.path.exists(path):
            sys.exit('missing ' + path)
    print('profile %s: %s' % (mode, ', '.join('%s %d' % (os.path.basename(j), len(g)) for j, g in groups.items())),
          flush=True)
    jobs = []
    for j, group in groups.items():
        for i in range(min(workers, len(group))):
            jobs.append((j, group[i::workers]))
    logs = [os.path.join(outdir, 'follow_w%d.log' % i) for i in range(len(jobs))]

    def follow_job(k):
        j, share = jobs[k]
        with open(logs[k], 'w', encoding='utf-8') as f:
            subprocess.call(java(j) + ['com.fumbbl.ffb.ai.simulation.ReplayFollower', outdir, '--follow'] + share,
                            cwd=SERVER_DIR, stdout=f, stderr=subprocess.STDOUT)

    with cf.ThreadPoolExecutor(workers) as pool:
        list(pool.map(follow_job, range(len(jobs))))
    with open(os.path.join(outdir, 'follow.log'), 'w', encoding='utf-8') as f:
        for log in logs:
            f.write(open(log, encoding='utf-8', errors='replace').read())
    print('follow done in %.0f s' % (time.time() - t0), flush=True)

    ids = [e['id'] for e in manifest['replays']]
    dirs = [os.path.join(outdir, i) for i in ids if os.path.isdir(os.path.join(outdir, i))]

    def one(cmd, cwd):
        p = subprocess.run(cmd, cwd=cwd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        return p.stdout.decode('utf-8', errors='replace')

    with open(os.path.join(outdir, 'tapes.log'), 'w', encoding='utf-8') as f:
        for side, make in (('java', lambda d: (java(tape_jar(d)) + ['com.fumbbl.ffb.ai.parity.TapeReplay', '.', d],
                                               SERVER_DIR)),
                           ('rust', lambda d: ([RUST, d], None))):
            f.write('=== %s\n' % side)
            with cf.ThreadPoolExecutor(workers) as pool:
                for text in pool.map(lambda d: one(*make(d)), dirs):
                    f.write(text)
            f.flush()
    print('tapes done; total %.0f s' % (time.time() - t0), flush=True)
    return check(outdir)


def check(outdir):
    manifest = load_manifest()
    follow = follow_results(os.path.join(outdir, 'follow.log'))
    counts = {}
    tapes = tape_results(os.path.join(outdir, 'tapes.log'), counts)
    green, regress, improve, bad_tape, missing, profile = [], [], [], [], [], []
    mode = profile_mode(manifest)
    replay_dir = manifest.get('replay_dir', 'D:/ffb_replays/fumbbl_night_20261122')
    for e in manifest['replays']:
        rid, want, sync = e['id'], e['end'], e['sync']
        got = follow.get(rid)
        t = tapes.get(rid, {})
        if got is None:
            missing.append(rid)
            continue
        # U1.6: the tape was followed at the point its replay's date picks
        point = replay_point(e.get('path') or os.path.join(replay_dir, rid + '.ffbr'), mode)
        try:
            with open(os.path.join(outdir, rid, 'meta.json'), encoding='utf-8') as f:
                taped = replay_profile.point_of_revision(json.load(f).get('revision', '3.2.0'))
        except (OSError, ValueError, KeyError):
            taped = None
        if taped != point:
            profile.append('%s tape at %s, its date picks %s' % (rid, taped, point))
        kind, at, sig = got
        if t.get('java') != 'OK' or t.get('rust') != 'OK':
            bad_tape.append('%s java=%s rust=%s' % (rid, t.get('java'), t.get('rust')))
        if want == 'whistle':
            ok = kind == 'whistle'
            (green if ok else regress).append('%s %s at %d (want whistle)' % (rid, kind, at))
        elif kind == 'whistle' or at > sync:
            improve.append('%s %s at %d (manifest %s at %d)' % (rid, kind, at, want, sync))
        elif at < sync:
            regress.append('%s stop at %d (manifest %s at %d)' % (rid, at, want, sync))
        elif e.get('sig') is not None and sig != e['sig']:
            # U2.4: the same sync but a different stop is a different limit, not the known one.
            regress.append('%s stop at %d with (%s), manifest %s (%s)' % (rid, at, sig, want, e['sig']))
        else:
            green.append(rid)
    n = len(manifest['replays'])
    whistles = sum(1 for e in manifest['replays'] if e['end'] == 'whistle')
    lines = ['replay suite: %d/%d as the manifest (%d to the whistle, %d on known limits); '
             'regressions %d, improvements %d, tape failures %d, missing %d, profile %s (%d off)'
             % (len(green), n, whistles, n - whistles, len(regress), len(improve), len(bad_tape), len(missing),
                mode, len(profile)),
             'commands compared: java %d, rust %d' % (counts.get('java', 0), counts.get('rust', 0))]
    editions = sorted({e.get('edition', 'bb2025') for e in manifest['replays']})
    if len(editions) > 1:
        # U3.4: one line per section
        ok = {g.split()[0] for g in green}  # a whistle row is "<id> whistle at N (...)"
        for ed in editions:
            rows = [e for e in manifest['replays'] if e.get('edition', 'bb2025') == ed]
            lines.append('  %s: %d/%d as the manifest (%d to the whistle)'
                         % (ed, sum(1 for e in rows if e['id'] in ok), len(rows),
                            sum(1 for e in rows if e['end'] == 'whistle')))
    for title, rows in (('REGRESSION', regress), ('IMPROVEMENT', improve), ('TAPE', bad_tape), ('MISSING', missing),
                        ('PROFILE', profile)):
        for r in rows:
            lines.append('  %s %s' % (title, r))
    verdict = not regress and not bad_tape and not missing and not improve and not profile
    lines.append('VERDICT %s' % ('GREEN' if verdict else 'RED'))
    print('\n'.join(lines))
    with open(os.path.join(outdir, 'verdict.txt'), 'w', encoding='utf-8') as f:
        f.write('\n'.join(lines) + '\n')
    return 0 if verdict else 1


def write(outdir):
    manifest = load_manifest()
    follow = follow_results(os.path.join(outdir, 'follow.log'))
    for e in manifest['replays']:
        got = follow.get(e['id'])
        if got is None:
            continue
        kind, at, sig = got
        if kind == 'whistle':
            e['end'], e['sync'] = 'whistle', at
            e.pop('sig', None)
        else:
            if e['end'] in ('whistle', 'UNRUN'):
                e['end'] = 'UNLABELLED'
            e['sync'] = at
            e['sig'] = sig
    manifest['profile'] = profile_mode(manifest)
    manifest['recorded'] = 'from run %s (profile %s)' % (outdir, manifest['profile'])
    with open(MANIFEST, 'w', encoding='utf-8') as f:
        json.dump(manifest, f, indent=1)
        f.write('\n')
    print('wrote', MANIFEST)
    return 0


if __name__ == '__main__':
    if len(sys.argv) < 3:
        sys.exit(__doc__)
    mode, out = sys.argv[1], sys.argv[2]
    if mode == 'run':
        sys.exit(run(out, int(arg('--workers', '6')), '--build' in sys.argv))
    if mode == 'check':
        sys.exit(check(out))
    if mode == 'write':
        sys.exit(write(out))
    if mode == 'sample':
        sys.exit(sample(int(out), int(arg('--seed', '2412'))))
    if mode == 'section':
        sys.exit(section(out, int(sys.argv[3]), int(arg('--seed', '2412'))))
    sys.exit(__doc__)
