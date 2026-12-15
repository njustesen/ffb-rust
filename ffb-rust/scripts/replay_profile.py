"""UPSTREAM_BACKLOG U1.6: the oracle point (Java jar + Rust ServerRevision) a FUMBBL replay is
followed at, chosen from the replay's date.

A FUMBBL replay was played by the server FUMBBL ran on its date. A `.ffbr` names no server
version, so the date decides (UPSTREAM_MERGE.md "Which server played a replay"): the game's
`started` (the first command's `game.started`, FUMBBL's clock) against the dates from which each
oracle point is the nearest build FUMBBL ran.

  point    from (replay start)    jar                                        why
  3.2.0    -                      the in-repo / cert jar (--jar)             the base; buckets A, B
                                                                             (04-12, 05-06, a 3.2.3
                                                                             server) have no point of
                                                                             their own, nor the bb2016
                                                                             (2011-era) replays
  0909     2026-09-09T19:34       D:/ffb_star/bin/ffb-ai-u14-0909-f3.jar     b53c68235's commit time:
                                                                             no server ran it before;
                                                                             bucket OLD (691 games,
                                                                             11-13 to 11-21 08:36)
  1121     2026-11-21T09:00       D:/ffb_star/bin/ffb-ai-u14-1121-f3.jar     the FUMBBL deploy seen in
                                                                             the corpus, between 08:36
                                                                             (last OLD finish) and 09:47
                                                                             (first NEW start); bucket NEW
  u14head  2026-12-13T00:00       D:/ffb_star/bin/ffb-ai-u14-head-f3.jar     the head's master date; no
                                                                             replay of the corpus

The follower jar writes its own oracle point into each tape's meta.json ("revision": "3.2.0" or
the point's short commit), and Rust's tape_replay replays the tape at that ServerRevision
(`ServerRevision::at`, server_revision.rs ORACLE_POINTS), so choosing the jar chooses both sides'
profile. A game that straddles the 11-21 deploy (bucket STR, 7 games) is taken at its start.

usage: replay_profile.py <replay.ffbr>...        print "<id> <started> <point> <jar>" per replay
"""
import gzip
import json
import os
import re
import sys

JAR_DIR = 'D:/ffb_star/bin'
# The build of the oracle jars: -f<N> = the in-repo ffb-ai harness carried onto each u14 tree
# (branches u14-head / u14-1121 / u14-0909 of D:/ffb_upstream, worktrees D:/ffb_scratch/u14_*).
# f3 = the harness at u15 613d2fcf2 (u14-head 3392fe294, u14-1121 0c535df2a, u14-0909 3f97dc54b),
# with every step-over and drift exclusion: U1.6 measured that the oracle jars still need them
# (UPSTREAM_MERGE.md "U1.6"). FFB_ORACLE_JAR_BUILD names another build, to compare followers.
JAR_BUILD = os.environ.get('FFB_ORACLE_JAR_BUILD', 'f3')
# (point, first replay start it serves, jar or None for the base jar, the commit tapes name)
POINTS = [
    ('3.2.0', '', None, '3.2.0'),
    ('0909', '2026-09-09T19:34', JAR_DIR + '/ffb-ai-u14-0909-%s.jar' % JAR_BUILD, 'b53c68235'),
    ('1121', '2026-11-21T09:00', JAR_DIR + '/ffb-ai-u14-1121-%s.jar' % JAR_BUILD, 'e078d7989'),
    ('u14head', '2026-12-13T00:00', JAR_DIR + '/ffb-ai-u14-head-%s.jar' % JAR_BUILD, '25e2eec3e'),
]
NAMES = [p[0] for p in POINTS]
_START = re.compile(rb'"started"\s*:\s*"([^"]+)"')


def started(path):
    """The replay's game.started (ISO, FUMBBL's clock), '' when the file names none."""
    with open(path, 'rb') as f:
        raw = f.read()
    try:
        raw = gzip.decompress(raw)
    except OSError:
        pass
    # The first "started" is the initial game state's (commandArray[0].game); a full JSON parse
    # of a 5 MB replay is not needed for one field.
    m = _START.search(raw)
    if m:
        return m.group(1).decode('ascii', 'replace')
    try:
        return json.loads(raw)['commandArray'][0]['game'].get('started') or ''
    except (ValueError, KeyError, IndexError, TypeError):
        return ''


def point_for(start):
    """The oracle point serving a replay started at `start` (ISO text; '' -> the base)."""
    chosen = POINTS[0][0]
    for name, frm, _jar, _commit in POINTS[1:]:
        if start and start[:len(frm)] >= frm:
            chosen = name
    return chosen


def profile(path):
    return point_for(started(path))


def jar(point, base_jar):
    """The follower jar of an oracle point; the base point runs `base_jar` (in-repo or cert)."""
    for name, _frm, j, _commit in POINTS:
        if name == point:
            return j or base_jar
    raise KeyError(point)


def point_of_revision(revision):
    """The oracle point a tape's meta.json "revision" names (its jar's ORACLE_REVISION)."""
    for name, _frm, _jar, commit in POINTS:
        if revision == name or (len(revision) >= 7 and commit.startswith(revision[:9])):
            return name
    raise KeyError(revision)


if __name__ == '__main__':
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    for p in sys.argv[1:]:
        s = started(p)
        pt = point_for(s)
        print(os.path.basename(p)[:-5], s or '-', pt, jar(pt, '<base jar>'))
