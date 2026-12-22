"""U8.1 "all tapes": replay every saved tape set with one frozen Rust tape_replay and compare each
tape with the earlier Rust verdicts. Rust only: the tapes were recorded by the Java follower and
are kept on disk; no Java runs.

usage:
  cert_tapes.py <exe> <outdir> [--workers 9] [--sets a,b,...]   replay (resumable) + compare
  cert_tapes.py list                                             print the sets

Per set: <outdir>/<set>/<id>.out (the replayer's full output; an existing one is not redone),
<outdir>/<set>.txt (one verdict line per tape, the last OK/DIVERGED/ERROR/FAIL line, as the
earlier verdict files), <outdir>/<set>.cmp.txt (per tape: new verdict, earlier Rust verdict,
earlier Java count, class) and a summary line in <outdir>/summary.txt.
Classes: same (OK, same command count), REGRESSION (earlier OK, now not OK or another count),
fixed (earlier red, now OK), still-red (red before and now; `same place` if the first differing
line is the same), new (no earlier Rust verdict), and count-differs for an OK whose count differs
from the earlier Java count where there is no earlier Rust OK.
Earlier sources (read, in order; a later file overrides an earlier one per tape): verdict files
(`OK <dir> N commands, ended` lines), refollow logs with `=== java` / `=== rust` sections, and
refollow_all.py's per-tape tapes/<id>.rust / .java files.
Free memory is checked before each tape: under 5 GB, a tape waits.
"""
import concurrent.futures as cf
import glob
import os
import re
import subprocess
import sys
import threading
import time

S = 'D:/ffb_scratch'
TAPE = re.compile(r'^(OK|DIVERGED|ERROR|FAIL)\S*\s+(\S+?):?(\s|$)')
COUNT = re.compile(r'\b(\d+) commands\b')


def tape_dirs(base):
    return sorted(os.path.dirname(p) for p in glob.glob(os.path.join(base, '*', 'commands.jsonl')))


def verdict_dirs(f):
    out = []
    for l in open(f, encoding='utf-8', errors='replace'):
        m = TAPE.match(l)
        if m:
            out.append(m.group(2))
    return out


# name -> (tape dirs, [earlier rust sources], [earlier java sources]); a source is
# ('file', path) for a verdict file or a log with === sections, ('dir', path) for tapes/<id>.<side>.
def sets():
    d = {}
    for k in range(1, 12):
        c = 'bb25_c%02d' % k
        log = ('file', '%s/tapes_%s.log' % (S, c))
        d['r61_' + c] = (lambda c=c: tape_dirs('%s/%s' % (S, c)), [log], [log])
    for name, base, log in (('r61_791', 'stops25', 'tapes_stops25.log'),
                            ('r61_bb2020_39', 'bb2020_39', 'tapes_bb2020_39.log'),
                            ('r61f_follow40', 'follow40', 'tapes40.log'),
                            ('r61f_follow60', 'follow60', 'tapes_follow60.log')):
        src = ('file', '%s/%s' % (S, log))
        d[name] = (lambda b=base: tape_dirs('%s/%s' % (S, b)), [src], [src])
    for name, base in (('u21_run', 'u21/run'), ('u32_b20', 'u21/b20')):
        src = ('dir', '%s/%s/tapes' % (S, base))
        d[name] = (lambda b=base: tape_dirs('%s/%s' % (S, b)), [src], [src])
    u31 = ['%s/u32_final_rust.log' % S, '%s/u41_bb2020_reds_cert27.txt' % S]
    d['u31_bb2020'] = (lambda: sorted(set(verdict_dirs(u31[0]))), [('file', f) for f in u31],
                       [('file', '%s/tapes_bb2020_300.log' % S), ('file', '%s/tapes_bb2020_stops.log' % S)])
    d['u33_bb2016_92h'] = (lambda: tape_dirs('%s/bb2016_92h' % S), [('file', '%s/u33_tapes/all92h.txt' % S)],
                           [('file', '%s/tapes_bb2016_92h.log' % S)])
    d['u33_bb2016_92'] = (lambda: tape_dirs('%s/bb2016_92' % S), [('file', '%s/u33_tapes/all92.txt' % S)],
                          [('file', '%s/tapes_bb2016_92.log' % S)])
    rs = [('replay_suite_d22b', '%s/replay_suite_d22b' % S)]
    rs += [('replay_suite_' + os.path.basename(p), p.replace('\\', '/'))
           for p in sorted(glob.glob('D:/ffb_replay_suite/cert*')) if os.path.exists(os.path.join(p, 'tapes.log'))]
    for name, base in rs:
        src = ('file', base + '/tapes.log')
        d[name] = (lambda b=base: tape_dirs(b), [src], [src])
    return d


def norm(p):
    return p.replace('\\', '/').rstrip(':').lower()


def parse_line(l):
    m = TAPE.match(l)
    if not m:
        return None
    c = COUNT.search(l)
    return norm(m.group(2)), (m.group(1), int(c.group(1)) if c else None, l.strip())


def read_sources(srcs, side, dirs):
    """{norm dir: (verdict, count, line)} for one side."""
    by_id = {os.path.basename(norm(x)): norm(x) for x in dirs}
    out = {}
    for kind, path in srcs:
        if kind == 'dir':
            for x in dirs:
                f = os.path.join(path, os.path.basename(x) + '.' + side)
                if os.path.exists(f):
                    v = last_verdict(open(f, encoding='utf-8', errors='replace').read())
                    if v:
                        out[norm(x)] = v[1]
            continue
        if not os.path.exists(path):
            continue
        text = open(path, encoding='utf-8', errors='replace').read()
        if '=== ' in text:
            parts = re.split(r'^=== (\w+)\s*$', text, flags=re.M)
            text = ''.join(parts[i + 1] for i in range(1, len(parts) - 1, 2) if parts[i] == side)
        elif side != 'rust':
            continue  # a plain verdict file is a Rust tape_replay output
        for l in text.splitlines():
            r = parse_line(l)
            if r:
                k = r[0] if r[0] in by_id.values() else by_id.get(os.path.basename(r[0]))
                if k:
                    out[k] = r[1]
    return out


def last_verdict(text):
    got = None
    for l in text.splitlines():
        r = parse_line(l)
        if r:
            got = r
    return got


_mem = [0.0, 99.0]
_mem_lock = threading.Lock()


def free_gb():
    with _mem_lock:
        if time.time() - _mem[0] > 15:
            try:
                o = subprocess.run(['powershell', '-NoProfile', '-Command',
                                    '(Get-CimInstance Win32_OperatingSystem).FreePhysicalMemory'],
                                   stdout=subprocess.PIPE, stderr=subprocess.DEVNULL).stdout
                _mem[1] = int(o.strip()) / 1048576.0
            except (ValueError, OSError):
                _mem[1] = 99.0
            _mem[0] = time.time()
        return _mem[1]


def replay(exe, d, out):
    if os.path.exists(out):
        return
    while free_gb() < 5.0:
        time.sleep(30)
    p = subprocess.run([exe, d], stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    with open(out + '.tmp', 'w', encoding='utf-8') as f:
        f.write(p.stdout.decode('utf-8', errors='replace'))
    os.replace(out + '.tmp', out)


def first_place(line):
    # the first differing line's position: "before command N" / "before the end" and the dice
    m = re.search(r'(before [^:]*):.*?after (\d+) dice', line or '')
    return m.group(1) + ' dice ' + m.group(2) if m else (line or '')[:80]


def run_set(name, spec, exe, outdir, workers):
    dirs_fn, rsrc, jsrc = spec
    dirs = [x.replace('\\', '/') for x in dirs_fn()]
    ids = [os.path.basename(x) for x in dirs]
    assert len(set(ids)) == len(ids), name + ': duplicate tape ids'
    sd = os.path.join(outdir, name)
    os.makedirs(sd, exist_ok=True)
    t0 = time.time()
    with cf.ThreadPoolExecutor(workers) as pool:
        list(pool.map(lambda x: replay(exe, x, os.path.join(sd, os.path.basename(x) + '.out')), dirs))
    wall = time.time() - t0
    early_r = read_sources(rsrc, 'rust', dirs)
    early_j = read_sources(jsrc, 'java', dirs)
    lines, cmp_lines, cls = [], [], {}
    for x in dirs:
        text = open(os.path.join(sd, os.path.basename(x) + '.out'), encoding='utf-8', errors='replace').read()
        v = last_verdict(text)
        nv = v[1] if v else ('NONE', None, (text.strip().splitlines() or [''])[-1])
        lines.append(nv[2])
        er = early_r.get(norm(x))
        ej = early_j.get(norm(x))
        if er is None:
            c = 'new' if nv[0] == 'OK' else 'NEW-RED'
            if nv[0] == 'OK' and ej and ej[0] == 'OK' and ej[1] != nv[1]:
                c = 'COUNT-DIFFERS-JAVA'
        elif er[0] == 'OK':
            c = 'same' if nv[0] == 'OK' and nv[1] == er[1] else 'REGRESSION'
        else:
            if nv[0] == 'OK':
                c = 'fixed'
                if ej and ej[0] == 'OK' and ej[1] != nv[1]:
                    c = 'COUNT-DIFFERS-JAVA'
            else:
                c = 'still-red (same place)' if first_place(nv[2]) == first_place(er[2]) else 'still-red (MOVED)'
        cls[c] = cls.get(c, 0) + 1
        cmp_lines.append('%s\t%s\tnew: %s\tearlier rust: %s\tearlier java: %s' % (
            c, x, nv[2][:220], er[2][:220] if er else '-', ej[2][:120] if ej else '-'))
    with open(os.path.join(outdir, name + '.txt'), 'w', encoding='utf-8') as f:
        f.write('\n'.join(lines) + '\n')
    with open(os.path.join(outdir, name + '.cmp.txt'), 'w', encoding='utf-8') as f:
        f.write('\n'.join(sorted(cmp_lines)) + '\n')
    ok = sum(1 for l in lines if l.startswith('OK'))
    cmds = sum(int(COUNT.search(l).group(1)) for l in lines if l.startswith('OK') and COUNT.search(l))
    summ = '%s: tapes %d, OK %d, not OK %d, commands %d, wall %.0f s; %s' % (
        name, len(dirs), ok, len(dirs) - ok, cmds, wall, ', '.join('%s %d' % kv for kv in sorted(cls.items())))
    print(summ, flush=True)
    with open(os.path.join(outdir, 'summary.txt'), 'a', encoding='utf-8') as f:
        f.write(summ + '\n')
    for l in sorted(cmp_lines):
        if not l.startswith(('same', 'fixed', 'new\t')):
            print('  ' + l, flush=True)


def main():
    if len(sys.argv) >= 2 and sys.argv[1] == 'list':
        for k, v in sets().items():
            print(k, len(v[0]()))
        return
    if len(sys.argv) < 3:
        sys.exit(__doc__)
    exe, outdir = sys.argv[1], sys.argv[2]
    workers = int(sys.argv[sys.argv.index('--workers') + 1]) if '--workers' in sys.argv else 9
    all_sets = sets()
    names = sys.argv[sys.argv.index('--sets') + 1].split(',') if '--sets' in sys.argv else list(all_sets)
    os.makedirs(outdir, exist_ok=True)
    print('exe %s, %d workers, sets %s' % (exe, workers, ', '.join(names)), flush=True)
    for n in names:
        run_set(n, all_sets[n], exe, outdir, workers)


if __name__ == '__main__':
    main()
