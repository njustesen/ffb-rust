"""Java side of the replay parity check, run only when its fingerprint is new.

  python -I scripts/replay_java_run.py --jar J --out O [--classes C] [--corpus D ...] [--xmx 6g]

1. Computes the fingerprint of J (+ C) and the corpus (scripts/replay_java_fingerprint.py).
2. If a stamped, complete output with that fingerprint exists under D:/ffb_replay_parity/*, prints
   "REUSE <dir> <fingerprint>" and exits 0: no JVM. Point the manifest's java "out" at <dir> and set
   its "fingerprint".
3. Otherwise runs FumbblReplayParser --per-replay in the FOREGROUND (start this script in the
   background for the 7-hour full corpus), logs to O.log / O.err, and when the run is complete
   stamps O/java_fingerprint.json with the fingerprint computed at launch (so deleting the jar
   afterwards costs nothing). Prints "STAMPED <dir> <fingerprint>".
The default corpus is the main 2,224-replay corpus; give --corpus for a frozen set.
"""
import os
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import replay_java_fingerprint as rjf  # noqa: E402


def main(argv):
    xmx = '6g'
    if '--xmx' in argv:
        i = argv.index('--xmx')
        xmx, argv = argv[i + 1], argv[:i] + argv[i + 2:]
    o = rjf._args(argv)
    jar, out, classes = (o['--jar'] or [None])[0], o['--out'], o['--classes']
    corpus = o['--corpus'] or rjf.DEFAULT_CORPUS
    if not jar or not out:
        print(__doc__)
        return 2
    fp = rjf.fingerprint(jar, classes, corpus)
    hit = rjf.find_output(fp['fingerprint'])
    if hit:
        print('REUSE %s %s' % (hit, fp['fingerprint']))
        return 0
    if os.path.exists(os.path.join(out, 'run_info.json')):
        print('refusing: %s already holds a run with another fingerprint' % out)
        return 1
    cp = classes + os.pathsep + jar if classes else jar
    cmd = ['java', '-Xmx' + xmx, '-cp', cp, 'com.fumbbl.ffb.ai.simulation.FumbblReplayParser',
           '--per-replay', out, '--tool', jar] + list(corpus)
    print('RUN %s (fingerprint %s)' % (' '.join(cmd), fp['fingerprint']), flush=True)
    with open(out.rstrip('/\\') + '.log', 'w') as log, open(out.rstrip('/\\') + '.err', 'w') as err:
        code = subprocess.call(cmd, stdout=log, stderr=err)
    if code != 0:
        print('java exited %d; not stamped' % code)
        return 1
    rec = rjf.stamp(out, fp)
    print('STAMPED %s %s' % (out, rec['fingerprint']))
    return 0


if __name__ == '__main__':
    sys.exit(main(sys.argv[1:]))
