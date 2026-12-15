"""UPSTREAM_BACKLOG U2.1 / U2.2: each replay's reach on its date's oracle point (a refollow_all.py
run) against its last 3.2.0 reach.

The 3.2.0 reach is read from the follower logs of the last full 3.2.0 runs (D:/ffb_scratch):
bb25_c01..c11 (2,101 replays) and follow40 / follow60 (the other 100), each replay's newest line
taken from stops25.log (the 791 that stopped, followed again on the last 3.2.0 jar) where present.

usage: reach_vs_base.py <run dir> [--list-earlier FILE]
prints: whistles both / auto only / base only, stopped later / earlier / same; with
--list-earlier the ids that stop earlier on auto than on 3.2.0 go to FILE (one per line,
"<id> <base end> <auto end>").
"""
import glob
import os
import re
import sys

S = 'D:/ffb_scratch/'
LINE = re.compile(r'^(\d{7}) (?:EQUAL|ERROR|NO_GAME)')
SYNC = re.compile(r'(?:NO_MATCH|STOP|NO_DECISION|NO_PROGRESS) sync (\d+)')


def ends(paths):
    out = {}
    for p in paths:
        if not os.path.exists(p):
            continue
        for l in open(p, encoding='utf-8', errors='replace'):
            m = LINE.match(l)
            if not m:
                continue
            if 'END game finished' in l:
                out[m.group(1)] = ('whistle', 10 ** 9)
            else:
                s = SYNC.search(l)
                out[m.group(1)] = ('stop', int(s.group(1)) if s else 0)
    return out


def base():
    b = ends(sorted(glob.glob(S + 'bb25_c[0-9][0-9].log')) + [S + 'follow40.log', S + 'follow60.log'])
    b.update(ends([S + 'stops25.log']))
    return b


if __name__ == '__main__':
    run = sys.argv[1]
    a = ends([os.path.join(run, 'follow.log')])
    b = base()
    both = auto_only = base_only = later = earlier = same = nobase = 0
    early = []
    for i, (k, s) in sorted(a.items()):
        if i not in b:
            nobase += 1
            continue
        bk, bs = b[i]
        if k == 'whistle' and bk == 'whistle':
            both += 1
        elif k == 'whistle':
            auto_only += 1
        elif bk == 'whistle':
            base_only += 1
            early.append('%s whistle %d' % (i, s))
        elif s > bs:
            later += 1
        elif s < bs:
            earlier += 1
            early.append('%s %d %d' % (i, bs, s))
        else:
            same += 1
    print('auto run %d replays (%d without a 3.2.0 line): whistles on both %d, auto only %d, 3.2.0 only %d; '
          'both stopped: later %d, earlier %d, same %d' % (len(a), nobase, both, auto_only, base_only, later,
                                                          earlier, same))
    if '--list-earlier' in sys.argv:
        with open(sys.argv[sys.argv.index('--list-earlier') + 1], 'w', encoding='utf-8') as f:
            f.write('\n'.join(early) + '\n')
