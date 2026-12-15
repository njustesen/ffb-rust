"""The Java replay-dump fingerprint (scripts/replay_java_fingerprint.py) changes exactly when the
dump's inputs change: same inputs -> same hash; a dependent class changed -> different; an
unrelated harness class changed -> same. Plus the corpus part, the stamp and the checker's use.

Run: python -I scripts/test_replay_java_fingerprint.py   (exit 0 = every case behaves)
Optional: --real <jar> also checks the boundary on a real ffb-ai jar.
"""
import os
import shutil
import sys
import tempfile
import zipfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import replay_java_fingerprint as rjf  # noqa: E402
import replay_parity_check as rpc  # noqa: E402

AI = 'com/fumbbl/ffb/ai/'
# Fake class files: the reference scan reads names out of the bytes, as in the constant pool.
BASE = {
    AI + 'simulation/FumbblReplayParser.class':
        b'\xca\xfe\xba\xbe Lcom/fumbbl/ffb/ai/simulation/HeadlessFantasyFootballServer; com/fumbbl/ffb/model/Game',
    AI + 'simulation/FumbblReplayParser$PerReplay.class': b'\xca\xfe\xba\xbe per-replay v1',
    AI + 'simulation/HeadlessFantasyFootballServer.class':
        b'\xca\xfe\xba\xbe com/fumbbl/ffb/ai/MoveDecisionEngine.class',  # name runs into ".class"
    AI + 'MoveDecisionEngine.class': b'\xca\xfe\xba\xbe "com.fumbbl.ffb.ai.PolicySampler"',  # dot form
    AI + 'PolicySampler.class': b'\xca\xfe\xba\xbe sampler v1',
    AI + 'parity/ParityRunner.class': b'\xca\xfe\xba\xbe com/fumbbl/ffb/ai/simulation/FumbblReplayParser',
    AI + 'mcts/BbMctsSearch.class': b'\xca\xfe\xba\xbe mcts v1',
    'com/fumbbl/ffb/model/Game.class': b'\xca\xfe\xba\xbe game v1',
    'com/fumbbl/ffb/server/step/bb2025/StepBlockRoll.class': b'\xca\xfe\xba\xbe step v1',
    'com/eclipsesource/json/JsonValue.class': b'\xca\xfe\xba\xbe json v1',
    'META-INF/MANIFEST.MF': b'Built-By: someone\n',
    'META-INF/maven/com.fumbbl.ffb/ffb-ai/pom.properties': b'#Tue Dec 15 12:00:00 2026\n',
}


def jar(tmp, name, entries, reverse=False):
    path = os.path.join(tmp, name)
    with zipfile.ZipFile(path, 'w', zipfile.ZIP_DEFLATED) as z:
        items = sorted(entries.items(), reverse=reverse)
        for n, data in items:
            info = zipfile.ZipInfo(n, date_time=(2026, 12, 15, 12, 0, 0) if not reverse else (2020, 1, 1, 0, 0, 0))
            z.writestr(info, data)
    return path


def changed(key, data):
    e = dict(BASE)
    e[key] = data
    return e


def code(path, classes=None):
    return rjf.code_fingerprint(path, classes)[0]


def main():
    tmp = tempfile.mkdtemp(prefix='rjf_test_')
    cases = []
    try:
        base = code(jar(tmp, 'a.jar', BASE))
        cases.append(('same inputs, rebuilt jar (other entry order, timestamps) -> same',
                      code(jar(tmp, 'b.jar', BASE, reverse=True)) == base))
        cases.append(('same jar hashed twice -> same', code(os.path.join(tmp, 'a.jar')) == base))
        for what, key in [('the root parser', AI + 'simulation/FumbblReplayParser.class'),
                          ('a class the parser references', AI + 'simulation/HeadlessFantasyFootballServer.class'),
                          ('a class reached through ".class" run-on', AI + 'MoveDecisionEngine.class'),
                          ('a class reached by its dotted name', AI + 'PolicySampler.class'),
                          ('a nested class of a reached class', AI + 'simulation/FumbblReplayParser$PerReplay.class'),
                          ('an ffb-common class', 'com/fumbbl/ffb/model/Game.class'),
                          ('an ffb-server step', 'com/fumbbl/ffb/server/step/bb2025/StepBlockRoll.class'),
                          ('a third-party library class', 'com/eclipsesource/json/JsonValue.class')]:
            cases.append(('dependent: %s changed -> different' % what,
                          code(jar(tmp, 'd.jar', changed(key, BASE[key] + b' v2'))) != base))
        cases.append(('dependent: a new ffb-server class -> different',
                      code(jar(tmp, 'n.jar', changed('com/fumbbl/ffb/server/New.class', b'x'))) != base))
        for what, key in [('ParityRunner (refers TO the parser, not reached from it)', AI + 'parity/ParityRunner.class'),
                          ('an MCTS agent class', AI + 'mcts/BbMctsSearch.class'),
                          ('MANIFEST.MF', 'META-INF/MANIFEST.MF'),
                          ('maven pom.properties (build time)', 'META-INF/maven/com.fumbbl.ffb/ffb-ai/pom.properties')]:
            cases.append(('unrelated: %s changed -> same' % what,
                          code(jar(tmp, 'u.jar', changed(key, BASE[key] + b' v2'))) == base))
        cases.append(('unrelated: a new harness class -> same',
                      code(jar(tmp, 'h.jar', changed(AI + 'parity/TapeReplay.class', b'x'))) == base))
        # a classes dir laid ahead of the jar overrides it
        cdir = os.path.join(tmp, 'classes', 'com', 'fumbbl', 'ffb', 'ai', 'simulation')
        os.makedirs(cdir)
        a = os.path.join(tmp, 'a.jar')
        with open(os.path.join(cdir, 'HeadlessFantasyFootballServer.class'), 'wb') as f:
            f.write(BASE[AI + 'simulation/HeadlessFantasyFootballServer.class'])
        cases.append(('classes dir with an identical class -> same', code(a, os.path.join(tmp, 'classes')) == base))
        with open(os.path.join(cdir, 'HeadlessFantasyFootballServer.class'), 'wb') as f:
            f.write(b'\xca\xfe\xba\xbe patched')
        cases.append(('classes dir overriding a reached class -> different',
                      code(a, os.path.join(tmp, 'classes')) != base))

        # corpus part
        c1, c2 = os.path.join(tmp, 'c1'), os.path.join(tmp, 'c2')
        os.makedirs(c1)
        os.makedirs(c2)
        for rid in ('100', '101'):
            with open(os.path.join(c1, rid + '.ffbr'), 'wb') as f:
                f.write(b'replay ' + rid.encode())
        corpus = [c1, c2]
        k0, n0 = rjf.corpus_fingerprint(corpus)
        cases.append(('corpus: two replays counted', n0 == 2))
        cases.append(('corpus: same files -> same', rjf.corpus_fingerprint(corpus)[0] == k0))
        with open(os.path.join(c2, '100.ffbr'), 'wb') as f:
            f.write(b'a later duplicate id, never read (first wins)')
        cases.append(('corpus: duplicate id in a later dir -> same', rjf.corpus_fingerprint(corpus)[0] == k0))
        with open(os.path.join(c2, '102.ffbr'), 'wb') as f:
            f.write(b'new')
        k1 = rjf.corpus_fingerprint(corpus)[0]
        cases.append(('corpus: a replay added -> different', k1 != k0))
        with open(os.path.join(c1, '101.ffbr'), 'ab') as f:
            f.write(b' grown')
        cases.append(('corpus: a replay changed size -> different', rjf.corpus_fingerprint(corpus)[0] != k1))

        # stamp, find, and the checker with the jar deleted
        root = os.path.join(tmp, 'parity')
        out = os.path.join(root, 'run_java')
        os.makedirs(out)
        fp = rjf.fingerprint(a, None, corpus)
        with open(os.path.join(out, 'run_info.json'), 'w') as f:
            f.write('{"tool": "x", "tool_sha256": "y", "replays": 3}\n')
        for rid in ('100', '101'):
            open(os.path.join(out, rid + '.status.json'), 'w').close()
        try:
            rjf.stamp(out, fp)
            refused = False
        except SystemExit:
            refused = True
        cases.append(('stamp refuses an unfinished run (2 of 3 status files)', refused))
        open(os.path.join(out, '102.status.json'), 'w').close()
        rjf.stamp(out, fp)
        cases.append(('find_output finds the stamped run by fingerprint',
                      rjf.find_output(fp['fingerprint'], [root]) is not None))
        other = rjf.fingerprint(jar(tmp, 'o.jar', changed('com/fumbbl/ffb/model/Game.class', b'v9')), None, corpus)
        cases.append(('find_output does not find it for a jar with changed dump code',
                      rjf.find_output(other['fingerprint'], [root]) is None))
        rehome = rjf.fingerprint(jar(tmp, 'r.jar', changed(AI + 'parity/ParityRunner.class', b'v9')), None, corpus)
        cases.append(('find_output finds it for a jar that changed only the harness',
                      rjf.find_output(rehome['fingerprint'], [root]) is not None))
        cfg = {'tool': os.path.join(tmp, 'deleted.jar'), 'out': out, 'fingerprint': fp['fingerprint']}
        lines = []
        cases.append(('checker: jar deleted, stamped output -> accepted', rpc.java_fingerprint_ok(cfg, corpus, lines)))
        cfg_bad = dict(cfg, tool=os.path.join(tmp, 'o.jar'))
        cases.append(('checker: manifest jar present with other dump code -> refused',
                      not rpc.java_fingerprint_ok(cfg_bad, corpus, [])))
        cases.append(('checker: other corpus dir list -> refused', not rpc.java_fingerprint_ok(cfg, [c1], [])))
        with open(os.path.join(c1, '100.ffbr'), 'ab') as f:
            f.write(b' edited')
        cases.append(('checker: corpus changed on disk since the stamp -> refused',
                      not rpc.java_fingerprint_ok(cfg, corpus, [])))
    finally:
        shutil.rmtree(tmp, ignore_errors=True)

    if '--real' in sys.argv:
        real = sys.argv[sys.argv.index('--real') + 1]
        reached = rjf.reached_ai_classes(rjf.read_entries(real))
        cases.append(('real jar: the parser is in the boundary', AI + 'simulation/FumbblReplayParser' in reached))
        cases.append(('real jar: HeadlessFantasyFootballServer is in the boundary',
                      AI + 'simulation/HeadlessFantasyFootballServer' in reached))
        cases.append(('real jar: ParityRunner is outside', AI + 'parity/ParityRunner' not in reached))
        cases.append(('real jar: ReplayFollow is outside', AI + 'simulation/ReplayFollow' not in reached))

    bad = 0
    for name, ok in cases:
        print('%s %s' % ('ok  ' if ok else 'FAIL', name))
        bad += not ok
    print('%d/%d cases behave' % (len(cases) - bad, len(cases)))
    return 1 if bad else 0


if __name__ == '__main__':
    sys.exit(main())
