"""UPSTREAM_BACKLOG U2.1: follow a list of FUMBBL replays at the oracle point of each replay's date
(`--profile auto`, scripts/replay_profile.py) and replay every tape in Java and Rust. Resumable:
work is cut into chunks (one follower JVM per chunk) and per-tape results; a finished chunk or
tape is never redone, so the same command continues an interrupted run.

usage:
  refollow_all.py follow <list.txt> <outdir> --base-jar J [--workers 2] [--chunk 25] [--xmx 4g] [--tag T]
  refollow_all.py tapes  <list.txt> <outdir> --base-jar J --rust EXE [--workers 2] [--redo-rust] [--rust-only]
  refollow_all.py tally  <list.txt> <outdir>

<list.txt>: one .ffbr path per line. <outdir>/<id>/ holds each tape (the follower's), and
<outdir>/follow/<point>_<k>.log the follower lines of each chunk (a chunk is done when its
.done file exists). Tapes: <outdir>/tapes/<id>.java / <id>.rust hold each side's output.
`tally` prints replays followed, whistles, stops, tapes OK per side, commands compared, writes
<outdir>/follow.log (all follower lines, the replay_suite / classify_stops format) and
<outdir>/tapes.log ('=== java' / '=== rust' sections).
--base-jar: the 3.2.0 point's jar (a replay before 09-09). --redo-rust: replay every Rust tape
again (after a Rust fix), keeping the Java side. --rust-only: never run a Java tape (a Rust
build's re-run over Java tapes that exist; a missing Java tape stays missing).
--tag T: chunk logs are <outdir>/follow/T_<point>_<k>.log, e.g. a re-follow of a sub-list into
the same out dir on newer jars. The tag sorts after the digits, so its lines win in `tally`
(first move the old tapes/<id>.* of the re-followed replays away, or they are kept).
Free memory is checked before each JVM: under 5 GB, a job waits.
"""
import concurrent.futures as cf
import os
import re
import subprocess
import sys
import threading
import time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import replay_profile  # noqa: E402

RUST_ROOT = os.path.dirname(HERE)
REPO = os.path.dirname(RUST_ROOT)
SERVER_DIR = os.path.join(REPO, 'ffb-java', 'ffb', 'ffb-server')
LINE = re.compile(r'^(\d+) (EQUAL|NO_GAME|ERROR)')
TAPE = re.compile(r'^(OK|DIVERGED|ERROR|FAIL)\S*')
COMMANDS = re.compile(r'\b(\d+) commands\b')


def arg(name, default):
    if name in sys.argv:
        return sys.argv[sys.argv.index(name) + 1]
    return default


def free_gb():
    try:
        out = subprocess.run(['powershell', '-NoProfile', '-Command',
                              '(Get-CimInstance Win32_OperatingSystem).FreePhysicalMemory'],
                             stdout=subprocess.PIPE, stderr=subprocess.DEVNULL).stdout
        return int(out.strip()) / 1048576.0
    except (ValueError, OSError):
        return 99.0


MEM_LOCK = threading.Lock()


def wait_memory():
    with MEM_LOCK:
        while free_gb() < 5.0:
            print('free memory under 5 GB, waiting', flush=True)
            time.sleep(60)


def point_jars():
    """--point-jar <point>=<jar> (repeatable): a follower jar other than replay_profile's for a
    point, e.g. one built with a follower fix (U2.2: D:/ffb_scratch/u21/ffb-ai-u21-0909-f4.jar)."""
    out = {}
    for k, a in enumerate(sys.argv):
        if a == '--point-jar':
            point, jar = sys.argv[k + 1].split('=', 1)
            out[point] = jar
    return out


def point_jar(point, base_jar):
    return point_jars().get(point) or replay_profile.jar(point, base_jar)


def java(jar, xmx):
    return ['java', '-Xmx' + xmx, '--add-opens', 'java.base/java.util=ALL-UNNAMED', '-cp', jar]


def replays(lst):
    return [l.strip() for l in open(lst, encoding='utf-8') if l.strip()]


def rid(path):
    return os.path.basename(path)[:-5]


def follow(lst, out, base_jar, workers, chunk, xmx, rust=None, tag=''):
    pre = tag + '_' if tag else ''
    groups = {}
    for p in replays(lst):
        groups.setdefault(replay_profile.profile(p), []).append(p)
    jobs = []
    for point, ps in sorted(groups.items()):
        jar = point_jar(point, base_jar)
        if not os.path.exists(jar):
            sys.exit('missing ' + jar)
        for k in range(0, len(ps), chunk):
            jobs.append((point, k // chunk, jar, ps[k:k + chunk]))
    jobs.sort(key=lambda j: (j[1], j[0]))  # the points interleaved, so every point shows early
    os.makedirs(os.path.join(out, 'follow'), exist_ok=True)
    todo = [j for j in jobs if not os.path.exists(os.path.join(out, 'follow', pre + '%s_%03d.done' % j[:2]))]
    print('profile auto: %s; chunks %d, to do %d' % (
        ', '.join('%s %d' % (k, len(v)) for k, v in sorted(groups.items())), len(jobs), len(todo)), flush=True)

    active = [0]
    lock = threading.Lock()

    def allowed():
        # <outdir>/workers.txt: lower the number of chunks running at once while the run goes on
        try:
            return int(open(os.path.join(out, 'workers.txt')).read().strip())
        except (OSError, ValueError):
            return workers

    def one(job):
        while True:
            with lock:
                if active[0] < allowed():
                    active[0] += 1
                    break
            time.sleep(20)
        try:
            run_chunk(job)
        finally:
            with lock:
                active[0] -= 1

    def run_chunk(job):
        point, k, jar, ps = job
        base = os.path.join(out, 'follow', pre + '%s_%03d' % (point, k))
        wait_memory()
        t0 = time.time()
        with open(base + '.log', 'w', encoding='utf-8') as f:
            subprocess.call(java(jar, xmx) + ['com.fumbbl.ffb.ai.simulation.ReplayFollower', out, '--follow'] + ps,
                            cwd=SERVER_DIR, stdout=f, stderr=subprocess.STDOUT)
        got = sum(1 for l in open(base + '.log', encoding='utf-8', errors='replace') if LINE.match(l))
        t1 = time.time()
        if rust:
            # pipelined: the chunk's tapes, Rust then Java, in this worker
            ids = [rid(p) for p in ps if os.path.exists(os.path.join(out, rid(p), 'meta.json'))]
            for side in ('rust', 'java'):
                for i in ids:
                    tape_one(out, i, side, base_jar, rust, False)
        if got == len(ps):
            open(base + '.done', 'w').close()
        print(pre + '%s_%03d: %d/%d lines, follow %.0f s, tapes %.0f s' % (point, k, got, len(ps), t1 - t0,
                                                                   time.time() - t1), flush=True)

    with cf.ThreadPoolExecutor(workers) as pool:
        list(pool.map(one, todo))


def tape_one(out, i, side, base_jar, rust, redo_rust):
    tdir = os.path.join(out, 'tapes')
    os.makedirs(tdir, exist_ok=True)

    def tape_jar(d):
        import json
        try:
            with open(os.path.join(d, 'meta.json'), encoding='utf-8') as f:
                revision = json.load(f).get('revision', '3.2.0')
            return point_jar(replay_profile.point_of_revision(revision), base_jar)
        except (OSError, ValueError, KeyError):
            return base_jar

    res = os.path.join(tdir, i + '.' + side)
    d = os.path.join(out, i)
    # A result older than its tape is stale: the chunk was followed again (a run restarted after
    # the chunk's tapes were written; U2.1 12-21: 48 Java results of an earlier follow)
    try:
        stale = os.path.getmtime(res) < os.path.getmtime(os.path.join(d, 'commands.jsonl'))
    except OSError:
        stale = False
    if os.path.exists(res) and not stale and not (side == 'rust' and redo_rust):
        return
    if side == 'java':
        wait_memory()
        cmd, cwd = java(tape_jar(d), '3g') + ['com.fumbbl.ffb.ai.parity.TapeReplay', '.', d], SERVER_DIR
    else:
        while not os.path.exists(rust):
            print('waiting for', rust, flush=True)
            time.sleep(60)
        cmd, cwd = [rust, d], None
    p = subprocess.run(cmd, cwd=cwd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    with open(res + '.tmp', 'w', encoding='utf-8') as f:
        f.write(p.stdout.decode('utf-8', errors='replace'))
    os.replace(res + '.tmp', res)


def tapes(lst, out, base_jar, rust, workers, redo_rust, rust_only=False):
    tdir = os.path.join(out, 'tapes')
    os.makedirs(tdir, exist_ok=True)
    # only tapes whose follow has finished (its verdict line is in a chunk log): a chunk still
    # running writes its tapes as it goes
    done = set()
    fdir = os.path.join(out, 'follow')
    for f in os.listdir(fdir) if os.path.isdir(fdir) else []:
        if f.endswith('.log'):
            for l in open(os.path.join(fdir, f), encoding='utf-8', errors='replace'):
                m = LINE.match(l)
                if m:
                    done.add(m.group(1))
    ids = [rid(p) for p in replays(lst)
           if rid(p) in done and os.path.exists(os.path.join(out, rid(p), 'meta.json'))]
    for side in ('rust',) if rust_only else ('rust', 'java'):
        with cf.ThreadPoolExecutor(workers) as pool:
            list(pool.map(lambda i: tape_one(out, i, side, base_jar, rust, redo_rust), ids))
        print('tapes %s done (%d)' % (side, len(ids)), flush=True)


def verdict(text):
    for l in text.splitlines():
        m = TAPE.match(l)
        if m:
            c = COMMANDS.search(l)
            return m.group(1), int(c.group(1)) if c else 0, l
    return 'NONE', 0, text.strip().splitlines()[-1] if text.strip() else ''


def tally(lst, out):
    want = [rid(p) for p in replays(lst)]
    lines = {}
    for f in sorted(os.listdir(os.path.join(out, 'follow'))):
        if f.endswith('.log'):
            for l in open(os.path.join(out, 'follow', f), encoding='utf-8', errors='replace'):
                m = LINE.match(l)
                if m:
                    lines[m.group(1)] = l
    with open(os.path.join(out, 'follow.log'), 'w', encoding='utf-8') as f:
        for i in want:
            if i in lines:
                f.write(lines[i])
    whistles = sum(1 for i in want if i in lines and ' END game finished' in lines[i])
    stops = sum(1 for i in want if i in lines and ' END game finished' not in lines[i])
    sides = {'java': {}, 'rust': {}}
    cmds = {'java': 0, 'rust': 0}
    bad = []
    tlog = []
    for side in ('java', 'rust'):
        tlog.append('=== ' + side)
        for i in want:
            p = os.path.join(out, 'tapes', i + '.' + side)
            if os.path.exists(p):
                v, n, l = verdict(open(p, encoding='utf-8', errors='replace').read())
                sides[side][i] = v
                cmds[side] += n
                tlog.append(l if l.startswith(v) else '%s %s/%s %s' % (v, out, i, l))
                if v != 'OK':
                    bad.append('%s %s %s' % (side, i, l[:200]))
    with open(os.path.join(out, 'tapes.log'), 'w', encoding='utf-8') as f:
        f.write('\n'.join(tlog) + '\n')
    pts = {}
    for p in replays(lst):
        pts[replay_profile.profile(p)] = pts.get(replay_profile.profile(p), 0) + 1
    print('replays %d (%s); followed %d: whistles %d, stops %d' % (
        len(want), ', '.join('%s %d' % kv for kv in sorted(pts.items())), len(lines), whistles, stops))
    for side in ('java', 'rust'):
        ok = sum(1 for v in sides[side].values() if v == 'OK')
        print('tapes %s: %d replayed, %d OK, commands %d' % (side, len(sides[side]), ok, cmds[side]))
    for b in bad:
        print('  RED', b)


if __name__ == '__main__':
    if len(sys.argv) < 4:
        sys.exit(__doc__)
    mode, lst, out = sys.argv[1:4]
    if mode == 'follow':
        follow(lst, out, arg('--base-jar', None), int(arg('--workers', '2')), int(arg('--chunk', '25')),
               arg('--xmx', '4g'), arg('--rust', None), arg('--tag', ''))
    elif mode == 'tapes':
        tapes(lst, out, arg('--base-jar', None), arg('--rust', None), int(arg('--workers', '2')),
              '--redo-rust' in sys.argv, '--rust-only' in sys.argv)
    elif mode == 'tally':
        tally(lst, out)
    else:
        sys.exit(__doc__)
