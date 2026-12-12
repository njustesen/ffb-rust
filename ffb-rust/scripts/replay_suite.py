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
  replay_suite.py run <outdir> [--workers N] [--build]   follow + tapes + check (pin it: pinned.cmd)
  replay_suite.py check <outdir>                          check an existing run
  replay_suite.py write <outdir>                          rewrite the manifest's syncs from a run
                                                          (outcome labels are kept; new stops
                                                          must be labelled by hand)
The replays are read from --replay-dir (default D:/ffb_replays/fumbbl_night_20261122).
"""
import concurrent.futures as cf
import json
import os
import re
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
RUST_ROOT = os.path.dirname(HERE)
REPO = os.path.dirname(RUST_ROOT)
MANIFEST = os.path.join(RUST_ROOT, 'docs', 'replay_suite.json')
SERVER_DIR = os.path.join(REPO, 'ffb-java', 'ffb', 'ffb-server')
JAR = os.path.join(REPO, 'ffb-java', 'ffb', 'ffb-ai', 'target', 'ffb-ai-jar-with-dependencies.jar')
RUST = os.path.join(os.path.dirname(REPO), 'target-fix', 'release', 'tape_replay.exe')
JAVA = ['java', '--add-opens', 'java.base/java.util=ALL-UNNAMED', '-cp', JAR]

LINE = re.compile(r'^(\d+) EQUAL sync \d+ \| (?:END game finished at sync (\d+)|NO_MATCH sync (\d+))')
TAPE = re.compile(r'^(OK|DIVERGED|ERROR|FAIL)\S*\s+\S*?[\\/](\d+)\s')


def arg(name, default):
    if name in sys.argv:
        return sys.argv[sys.argv.index(name) + 1]
    return default


def load_manifest():
    with open(MANIFEST, encoding='utf-8') as f:
        return json.load(f)


def follow_results(log):
    out = {}
    for line in open(log, encoding='utf-8', errors='replace'):
        m = LINE.match(line)
        if m:
            out[m.group(1)] = ('whistle', int(m.group(2))) if m.group(2) else ('stop', int(m.group(3)))
    return out


def tape_results(log):
    """{id: {'java': verdict, 'rust': verdict}} from the tapes log ('=== java' / '=== rust')."""
    out, side = {}, None
    for line in open(log, encoding='utf-8', errors='replace'):
        if line.startswith('=== '):
            side = line[4:].strip()
            continue
        m = TAPE.match(line)
        if m and side:
            out.setdefault(m.group(2), {})[side] = m.group(1)
    return out


def run(outdir, workers, build):
    manifest = load_manifest()
    replay_dir = arg('--replay-dir', manifest.get('replay_dir', 'D:/ffb_replays/fumbbl_night_20261122'))
    replays = [os.path.join(replay_dir, e['id'] + '.ffbr') for e in manifest['replays']]
    os.makedirs(outdir, exist_ok=True)
    t0 = time.time()
    if build:
        rc = subprocess.call(['mvn', '-o', '-q', '-DskipTests', 'package'], cwd=os.path.join(REPO, 'ffb-java', 'ffb'),
                             shell=True)
        if rc != 0:
            sys.exit('mvn package failed rc=%d' % rc)
    for path in (JAR, RUST):
        if not os.path.exists(path):
            sys.exit('missing ' + path)
    shares = [replays[i::workers] for i in range(workers)]
    logs, procs = [], []
    for i, share in enumerate(shares):
        if not share:
            continue
        log = os.path.join(outdir, 'follow_w%d.log' % i)
        logs.append(log)
        f = open(log, 'w', encoding='utf-8')
        procs.append(subprocess.Popen(JAVA + ['com.fumbbl.ffb.ai.simulation.ReplayFollower', outdir, '--follow'] + share,
                                      cwd=SERVER_DIR, stdout=f, stderr=subprocess.STDOUT))
    for p in procs:
        p.wait()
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
        for side, make in (('java', lambda d: (JAVA + ['com.fumbbl.ffb.ai.parity.TapeReplay', '.', d], SERVER_DIR)),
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
    tapes = tape_results(os.path.join(outdir, 'tapes.log'))
    green, regress, improve, bad_tape, missing = [], [], [], [], []
    for e in manifest['replays']:
        rid, want, sync = e['id'], e['end'], e['sync']
        got = follow.get(rid)
        t = tapes.get(rid, {})
        if got is None:
            missing.append(rid)
            continue
        kind, at = got
        if t.get('java') != 'OK' or t.get('rust') != 'OK':
            bad_tape.append('%s java=%s rust=%s' % (rid, t.get('java'), t.get('rust')))
        if want == 'whistle':
            ok = kind == 'whistle'
            (green if ok else regress).append('%s %s at %d (want whistle)' % (rid, kind, at))
        elif kind == 'whistle' or at > sync:
            improve.append('%s %s at %d (manifest %s at %d)' % (rid, kind, at, want, sync))
        elif at < sync:
            regress.append('%s stop at %d (manifest %s at %d)' % (rid, at, want, sync))
        else:
            green.append(rid)
    n = len(manifest['replays'])
    whistles = sum(1 for e in manifest['replays'] if e['end'] == 'whistle')
    print('replay suite: %d/%d as the manifest (%d to the whistle, %d on known limits); '
          'regressions %d, improvements %d, tape failures %d, missing %d'
          % (len(green), n, whistles, n - whistles, len(regress), len(improve), len(bad_tape), len(missing)))
    for title, rows in (('REGRESSION', regress), ('IMPROVEMENT', improve), ('TAPE', bad_tape), ('MISSING', missing)):
        for r in rows:
            print('  %s %s' % (title, r))
    verdict = not regress and not bad_tape and not missing and not improve
    print('VERDICT', 'GREEN' if verdict else 'RED')
    return 0 if verdict else 1


def write(outdir):
    manifest = load_manifest()
    follow = follow_results(os.path.join(outdir, 'follow.log'))
    for e in manifest['replays']:
        got = follow.get(e['id'])
        if got is None:
            continue
        kind, at = got
        if kind == 'whistle':
            e['end'], e['sync'] = 'whistle', at
        else:
            if e['end'] == 'whistle':
                e['end'] = 'UNLABELLED'
            e['sync'] = at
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
    sys.exit(__doc__)
