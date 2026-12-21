"""Classify follower stops by known-limit signature: classify_stops.py <set>...
For each NO_MATCH line in D:/ffb_scratch/<set>.log, reads the stop text and the first miss
diff of D:/ffb_scratch/<set>/<id>/miss1_{java,replay}.txt and names a K, else a coarse class.
Prints class counts, then up to 8 replay ids per class."""
import collections
import os
import re
import sys

ROOT = 'D:/ffb_scratch/'
PAT = re.compile(r'(\d+) EQUAL sync \d+ \| NO_MATCH sync (\d+) \(step (\S+) turnMode (\S+) dialog (\S+) acting (\S+)\): (.*?) \|\| retried.*\| (\d+) replay syncs')


def miss_diff(d, n='1'):
    jf, rf = d + '/miss%s_java.txt' % n, d + '/miss%s_replay.txt' % n
    if not (os.path.exists(jf) and os.path.exists(rf)):
        return [], []
    j = [l.strip() for l in open(jf, encoding='utf-8', errors='replace') if l.strip()]
    r = [l.strip() for l in open(rf, encoding='utf-8', errors='replace') if l.strip() and not l.startswith('==')]
    cj, cr = collections.Counter(j), collections.Counter(r)
    return list(cj - cr), list(cr - cj)


def ids(items, key):
    out = []
    for it in items:
        m = re.search(r'"%s":"([^"]+)"' % key, it)
        if m:
            out.append(m.group(1))
    return out


# Stops traced by hand through a carried partial (FFB_FOLLOW_NO_PARTIAL_AT), where the stop's own
# miss diff no longer shows the cause.
TRACED = {
    # 'use Stand Firm' differs only by Java's gettingEvenRoll for a seriously hurt Star (K17)
    '1965900': 'K17 getting even for a star or mercenary (traced: carried Stand Firm)',
    '1964875': 'K17 getting even for a star or mercenary (traced: carried Stand Firm)',
}


def classify(step, dialog, text, jonly, ronly):
    if CARRY.get('rid') in TRACED:
        return TRACED[CARRY['rid']]
    jr, rr = ids(jonly, 'reportId'), ids(ronly, 'reportId')
    jm, rm = ids(jonly, 'modelChangeId'), ids(ronly, 'modelChangeId')
    # No D8 label: on the 0909+ points the follower keeps the replay's confused-bit changes since
    # the -f4 jars (ReplayFollow.addSync; 1963620 file 1264: 770 -> 258 is compared again), so a
    # Java-only player state there is another difference (1963643: an unset multi-block target).
    if CARRY.get('skill_reroll'):
        # N1: Java's re-roll dialog names a skill re-roll the replay's server does not offer
        # (1963627 file 178: Secure the Ball without Sure Hands, upstream 658695091; 1963628 file
        # 2220: Dodge, upstream beeff0090 / d93a19f48, merged after b53c68235).
        return 'N1 the point\'s re-roll dialog names a skill re-roll the replay\'s server does not (%s)' % CARRY['skill_reroll']
    if len(jonly) == 1 and not ronly and '"dialogId":"playerChoice"' in jonly[0] \
            and '"playerChoiceMode":"catch"' in jonly[0]:
        # U2.2 12-21 (1964863 1965089 1964250 1965031): the point asks the catching team for its
        # catcher (DIVING_CATCH_CHOICE, upstream c9f8dc6b4 08-28; bb2025 StepCatchScatterThrowIn
        # :475 DialogPlayerChoiceParameter CATCH); the replay's server shows no dialog.
        return 'catch choice dialog the replay\'s server does not show (DIVING_CATCH_CHOICE)'
    if diving_tackle_squares(jonly, ronly):
        return 'K20 diving tackle counted in the move squares'
    if 'foulAppearanceRoll' in jr and 'foulAppearanceRoll' not in rr:
        return 'K1 foul appearance in blitz'
    if jr == rr == ['foulAppearanceRoll'] and len(jonly) == len(ronly) == 1 and not jm and not rm:
        # K1 after a dodging blitz move (U2.2 12-21, 1964380 1965053 1965664): Java rolled Foul
        # Appearance on the blitz move as well (the tape's move takes 2 dice: the dodge and the
        # roll), the follower released that die for the block (blitzMoveFoulAppearance), and the
        # block's roll then takes another replay die: the two reports differ in the roll only.
        return 'K1 foul appearance in blitz (after a dodge the block\'s roll takes another die)'
    if step == 'PUSHBACK' and re.search(r'hidden die d6 \(rollBlockDice\)[^|]*StepBlockRoll:92', text.split(' | ')[0]):
        # K1 at a Frenzy second block: all 3 (1963721, 1964385, 1965984) are a Frenzy blocker
        # against a Foul Appearance defender; the replay rolls Foul Appearance again before the
        # second block (1963721 file syncs 135, 147) and Java's second block finds no dice.
        return 'K1? frenzy second block against Foul Appearance'
    if step == 'FOUL_APPEARANCE':
        # K1 one command later: Java rolled Foul Appearance on the blitz move, the replay at the
        # block; the follower took the block as a partial (1965029, 1964573).
        return 'K1 foul appearance in blitz (stop at the roll)'
    if 'projectileVomit' in ' '.join(jonly + ronly) or step == 'PROJECTILE_VOMIT':
        return 'K2? projectile vomit'
    carried = ' '.join(re.findall(r'carried in: (\{.*?\}) from \[', text))
    if '"reportId":"foulAppearanceRoll"' in carried:
        return 'K1? carried: a blitz against Foul Appearance not replayed'
    if '"reportId":"hypnoticGazeRoll"' in carried and CARRY.get('replay') and gaze_after_failed_blood_lust(CARRY['replay']):
        return 'K13 gaze after a failed Blood Lust'
    if CARRY.get('any_blitz_move') and CARRY.get('acting_skills') and 'Projectile Vomit' in CARRY['acting_skills']:
        # K2 at its own sync: Java's vomiting blitzer goes back to blitzMove with move squares
        # (StepEndBlocking :388-405); the replay server ends the activation.
        return 'K2? projectile vomit (blitz moves on)'
    if '"reportId":"projectileVomit"' in carried:
        return 'K2? projectile vomit (carried)'
    if 'InjuryTypeBallAndChain' in text or 'StepHandleDropPlayerContext:139' in text:
        return 'K3? ball and chain double injury'
    if 'rollPlayerLoss' in text:
        return 'K4? concession player loss'
    if step == 'KICKOFF' and 'leader' in jr and 'leader' not in rr:
        return 'K5? leader re-roll at a later kick-off'
    if 'break tackle' in ' '.join(jonly + ronly).lower():
        return 'K7? break tackle'
    if step == 'SIDESTEP' or any('sideStep' in x or '"skill":"Sidestep"' in x for x in ronly):
        return 'K8? sidestep dialog'
    if ('gettingEvenRoll' in jr and 'gettingEvenRoll' not in rr) or 'StepGettingEven:85' in text.split(' | ')[0]:
        # K17: Java bb2025 StepApothecary :357-372 rolls Getting Even for any seriously injured
        # player; the replay server never does for a Star or a Mercenary (0 of 931 rolls).
        return 'K17 getting even for a star or mercenary'
    if step == 'SWOOP' and 'no sync' in text.split(' | ')[0] and CARRY.get('replay') \
            and replay_has(CARRY['replay'], b'swoopDirectionRoll'):
        # K14 one command earlier: the point waits in StepSwoop for the coach's square (bb2025
        # StepSwoop :76-82), the replay's server rolled the direction, so no square answer
        # syncs (1964954 1965426 1965475, each with a swoopDirectionRoll in the file).
        return 'K14 swoop direction rolled (no sync at the point\'s square dialog)'
    if step == 'SWOOP' and 'swoopDirectionRoll' in rr:
        # K14: Java bb2025 StepSwoop :246-248 puts up the orthogonal squares for the coach;
        # the replay server rolls a direction (swoopDirectionRoll) and offers one square.
        return 'K14 swoop direction rolled'
    m = re.search(r'hidden die d6 \(rollInjury\).*?; own fields((?: \d+\.\d+=\d+(?: used)?)+)', text.split(' | ')[0])
    if m and all(x.endswith('used') for x in re.findall(r'\d+\.\d+=\d+(?: used)?', m.group(1))) \
            and CARRY.get('ball_chain'):
        # K3 carried: an earlier Ball & Chain injury (InjuryTypeBallAndChain, no armour) took the
        # next injury report's dice (1964844: follower sync 1706 took sync 1734's).
        return 'K3 carried: a Ball & Chain injury took a later report\'s dice'
    if 'fieldModelSetWeather' in jm and 'fieldModelSetWeather' not in rm:
        # K16: Java restores the weather a Weather Mage replaced at the next turn end
        # (GameState.restoreWeather :398-410); the replay server keeps it (1965300 sync 643).
        return 'K16 weather mage weather kept past the turn end'
    if step == 'TRICKSTER' and dialog == 'DialogPickUpChoiceParameter':
        # K15: Java bb2025 StepTrickster :209-212 asks the pick-up choice when the defender is
        # moved onto the bouncing ball; the replay server rolls the pick-up without asking.
        return 'K15 trickster pick-up without a choice'
    first = text.split(' | ')[0]
    if 'carried in' in first and CARRY.get('origin') or 'carried in' in text and CARRY.get('origin', '').startswith('K1'):
        # Downstream of an earlier partial match: grouped by the command whose leftover items
        # the follower carried (the last run of partials with left > 0 in partials.txt).
        if CARRY['origin'] == 'end setup' and CARRY.get('replay') and offers_dwarfen_wisdom(CARRY['replay']):
            # K19: the replay server offers a 'dwarfenWisdom' inducement after the setup (a
            # useInducement dialog between the end setup and the kick-off); this Java has no
            # such InducementType (1966023 file sync 55, 1965996 file sync 44).
            return 'K19 dwarfenWisdom inducement (newer server)'
        if CARRY['origin'] == 'enforce timeout':
            # K18: the replay server re-arms timeoutPossible and lets the timed-out coach go on
            # declaring; Java ends the turn at the next declaration (1965504 sync 142-144).
            return 'K18 timeout enforced, the turn goes on'
        if CARRY['origin'] == 'block die #' and '"dialogId":"skillUse"' in first and '"skill":"Dodge"' in first:
            # K20: the replay server asks the defender about Dodge on every block (client setting
            # dodgeBlockAlways); Java asks only for a choice (mixed StepBlockDodge findDodgeChoice
            # :103-143) and the dialog left in the carry spoils a later block die (1966037 syncs
            # 269-271; the follower's round-trip cancel, onlyDodgeDialogRoundTrip, does not reach a
            # partial pick).
            return 'K20 defender Dodge dialog on every block (carried)'
        return 'carried from: ' + CARRY['origin']
    if re.search(r'hidden die d6 \(rollBlockDice\).*served \[rollSkill d6=\d @\d+\.blockRoll', first):
        # Java's Foul Appearance roll (rollSkill) before the block took a block die the replay's
        # server never rolled one for: K1 reached as a hidden die (12-12, 1963839 and others).
        return 'K1 foul appearance in blitz (hidden block die)'
    if re.search(r'hidden die d\d+ \(RollMechanic\.rollCasualty\)', first):
        return 'K12 apothecary without the second casualty roll'
    if 'hidden die' in first:
        m = re.search(r'hidden die d\d+ \((\S+)\).*?asked by Fortuna:\d+ (\S+)', text.split(' | ')[0])
        return 'hidden die %s <- %s' % (m.group(1), m.group(2)) if m else 'hidden die'
    if text.startswith('no sync') or ': no sync' in text or 'no sync' in text.split(' | ')[0]:
        return 'no sync ' + step
    if 'exception' in text.split(' | ')[0]:
        return 'exception'
    sig = 'J[' + ','.join(sorted(set(jr + jm)))[:70] + '] R[' + ','.join(sorted(set(rr + rm)))[:70] + ']'
    return step + ' ' + sig


CARRY = {}


def miss_files(d):
    """The follow's missN_java.txt files, without those an earlier follow of the same replay left
    (older than the follow's init.json)."""
    import glob
    try:
        t0 = os.path.getmtime(d + '/init.json') - 1
    except OSError:
        t0 = 0
    return [f for f in glob.glob(d + '/miss*_java.txt') if os.path.getmtime(f) >= t0]


def any_java_only(d, needle):
    """Some candidate's Java-only items (missN_java.txt) hold `needle` and its replay side does not."""
    for jf in miss_files(d):
        rf = jf.replace('_java.txt', '_replay.txt')
        j = open(jf, encoding='utf-8', errors='replace').read()
        r = open(rf, encoding='utf-8', errors='replace').read() if os.path.exists(rf) else ''
        if needle in j and needle not in r:
            return True
    return False


def diving_tackle_squares(jonly, ronly):
    # K20: only move squares differ, and on each square the replay's dodge target is the
    # Java one + 2 (the newest server counts a possible Diving Tackle; 1966130 command 174).
    import json as _json
    def squares(items):
        out = {}
        for it in items:
            try:
                d = _json.loads(it)
            except Exception:
                return None
            if d.get('modelChangeId') != 'fieldModelAddMoveSquare':
                return None
            v = d['modelChangeValue']
            out[tuple(v['coordinate'])] = v['minimumRollDodge']
        return out
    j, r = squares(jonly), squares(ronly)
    if not j or not r or j.keys() != r.keys():
        return False
    return all(r[k] == min(j[k] + 2, 6) and r[k] != j[k] for k in j)


def skill_reroll_offered(d):
    """'<action> with <skill>' when some candidate's Java re-roll dialog names a skill re-roll and
    the replay's dialog for the same action and player names none (skill null)."""
    import gzip
    rx = re.compile(r'"dialogId": ?"reRollProperties", ?"playerId": ?"(\d+)", ?"reRolledAction": ?"([^"]+)".*?"skill": ?(null|"[^"]+")')
    replay = None
    for jf in miss_files(d):
        for pid, action, skill in rx.findall(open(jf, encoding='utf-8', errors='replace').read()):
            if skill == 'null':
                continue
            if replay is None:
                try:
                    replay = gzip.decompress(open(CARRY['replay'], 'rb').read()).decode('utf-8', 'replace')
                except Exception:
                    replay = ''
            r = set(rx.findall(replay))
            if (pid, action, 'null') in r and (pid, action, skill) not in r:
                return '%s with %s' % (action, skill.strip('"'))
    return None


def tape_point(d):
    """The oracle point a tape was followed at: meta.json "revision" ('3.2.0' or a commit)."""
    import json
    try:
        rev = json.load(open(d + '/meta.json', encoding='utf-8')).get('revision', '3.2.0')
    except Exception:
        return '3.2.0'
    return rev or '3.2.0'


def replay_has(replay, needle):
    import gzip
    try:
        return needle in gzip.decompress(open(replay, 'rb').read())
    except OSError:
        return False


def offers_dwarfen_wisdom(replay):
    import gzip
    raw = gzip.decompress(open(replay, 'rb').read())
    return b'"inducementTypeArray": ["dwarfenWisdom"]' in raw or b'"inducementTypeArray":["dwarfenWisdom"]' in raw


def player_skills(replay, pid):
    import gzip, json
    if not replay or not pid or pid == 'null':
        return []
    try:
        c = json.loads(gzip.decompress(open(replay, 'rb').read()))['commandArray']
    except Exception:
        return []
    g = next((x for x in c if x.get('netCommandId') == 'serverGameState'), None)
    if not g:
        return []
    for t in ('teamHome', 'teamAway'):
        for q in g['game'][t]['playerArray']:
            if q['playerId'] == pid:
                return q.get('skillArray', [])
    return []


def fields_ball_and_chain(replay):
    """Any player of the start state with Ball & Chain."""
    import gzip, json
    try:
        c = json.loads(gzip.decompress(open(replay, 'rb').read()))['commandArray']
    except Exception:
        return False
    g = next((x for x in c if x.get('netCommandId') == 'serverGameState'), None)
    return bool(g) and any('Ball and Chain' in q.get('skillArray', [])
                           for t in ('teamHome', 'teamAway') for q in g['game'][t]['playerArray'])


def gaze_after_failed_blood_lust(replay):
    """K13: the replay rolls a gaze right after a failed Blood Lust; Java bb2025
    BloodLustBehaviour :113-129 sends a failed GAZE to END_MOVING instead."""
    import gzip, json
    try:
        c = json.loads(gzip.decompress(open(replay, 'rb').read()))['commandArray']
    except Exception:
        return False
    reps = [r for x in c if x.get('netCommandId') == 'serverModelSync' for r in x['reportList']['reports']]
    for i, r in enumerate(reps):
        if r.get('reportId') == 'bloodLustRoll' and not r.get('successful'):
            if 'hypnoticGazeRoll' in [q.get('reportId') for q in reps[i + 1:i + 4]]:
                return True
    return False


def blitzes_foul_appearance(replay, mover):
    """The replay's mover blitzes a Foul Appearance player at some point (selectBlitzTarget report
    whose defender has the skill) and the replay rolls Foul Appearance for the mover. Heuristic:
    the follower's sync index is not the file's, so the move is not pinned to one sync."""
    import gzip, json
    try:
        c = json.loads(gzip.decompress(open(replay, 'rb').read()))['commandArray']
    except Exception:
        return False
    g = next((x for x in c if x.get('netCommandId') == 'serverGameState'), None)
    if not g:
        return False
    g = g['game']
    fa = {q['playerId'] for t in ('teamHome', 'teamAway') for q in g[t]['playerArray']
          if 'Foul Appearance' in q.get('skillArray', [])}
    target, rolled = False, False
    for x in c:
        if x.get('netCommandId') != 'serverModelSync':
            continue
        for r in x['reportList']['reports']:
            if r.get('reportId') == 'selectBlitzTarget' and r.get('attackerId') == mover and r.get('defenderId') in fa:
                target = True
            if r.get('reportId') == 'foulAppearanceRoll' and r.get('playerId') == mover:
                rolled = True
    return target and rolled


def carry_origin(d):
    """The command that started the last run of partials with leftover items: its verb, e.g.
    'block', 'kick', 'end setup' (numbers and ids dropped)."""
    path = d + '/partials.txt'
    if not os.path.exists(path):
        return None
    start, before, prev = None, None, None
    for line in open(path, encoding='utf-8', errors='replace'):
        m = re.match(r'n=\d+ sync=(\d+) left=(\d+) (.*)', line.strip())
        if not m:
            continue
        if int(m.group(2)) == 0:
            start = None
        elif start is None:
            start, before = m.group(3), prev
        prev = m.group(3)
    if start is None:
        return None
    # K1 reached as a carry: the blitz move against a Foul Appearance target fails in Java (an
    # extra foulAppearanceRoll), the follower falls back to the bare block and carries the move;
    # or the carry starts at the blitz move right after the target selection.
    m = re.match(r'block (\d+)', start)
    mv = re.match(r'move (\d+) ', start)
    if mv and CARRY.get('replay') and blitzes_foul_appearance(CARRY['replay'], mv.group(1)):
        return 'K1 (a blitz move against Foul Appearance)'
    if m and os.path.exists(d + '/init.json'):
        init = open(d + '/init.json', encoding='utf-8', errors='replace').read()
        p = re.search(r'"playerId":"%s"[^}]*?"skillArray":\[([^\]]*)\]' % m.group(1), init)
        if p and 'Foul Appearance' in p.group(1):
            return 'K1 (a blitz block against Foul Appearance)'
    verb = re.sub(r'@(home|away)$', '', start)
    verb = re.sub(r'\b\d+\b', '#', verb)
    verb = re.sub(r'\(#,#\)', '(x,y)', verb)
    return verb


OTHER = re.compile(r'^(\d{7}) (?:EQUAL sync \d+ \| )?(STOP|NO_DECISION|NO_PROGRESS|ERROR|NO_GAME_STATE)(?: sync (\d+))?(.*)')


def other_label(kind, rest):
    """A stop that is not a NO_MATCH: the follower's own reason, numbers and ids dropped."""
    if kind == 'STOP':
        m = re.match(r'\s*after (.*?) \(partial', rest)
        verb = re.sub(r'\b\d+\b', '#', m.group(1)) if m else ''
        verb = re.sub(r'@(home|away)$', '', re.sub(r'\(#,#\)', '(x,y)', verb))
        why = rest.split('): ', 1)[1] if '): ' in rest else rest
        why = 'hidden die' if why.startswith('hidden die') else re.sub(r'\d+', '#', why)[:60]
        return 'STOP after %s: %s' % (verb, why)
    if kind == 'NO_DECISION':
        return 'no decision ' + re.sub(r'\d+', '#', rest.split(': ', 1)[-1])[:80]
    if kind == 'NO_PROGRESS':
        return 'no progress after ' + re.sub(r'\b\d+\b', '#', rest.split('after ', 1)[-1])[:60]
    return 'exception ' + rest.strip()[:80]


def sets(argv):
    """(follow log, tape root, {id: replay path}, tag) per argument: a set name under
    D:/ffb_scratch (<set>.log, <set>/, <set>.txt) or, with --run, a refollow_all.py out dir
    (<dir>/follow.log, <dir>/<id>/) and its list (--list)."""
    if '--run' in argv:
        run = argv[argv.index('--run') + 1]
        lst = argv[argv.index('--list') + 1] if '--list' in argv else None
        reps = {}
        if lst:
            for p in open(lst, encoding='utf-8'):
                if p.strip():
                    reps[os.path.basename(p.strip()).split('.')[0]] = p.strip()
        # --chunks: read the chunk logs <run>/follow/*.log of a run still going (no tally, so
        # nothing is written into its out dir); a replay's last line wins, as in tally
        log = os.path.join(run, 'follow.log')
        if '--chunks' in argv:
            import glob
            lines = {}
            for f in sorted(glob.glob(os.path.join(run, 'follow', '*.log'))):
                for l in open(f, encoding='utf-8', errors='replace'):
                    m = re.match(r'^(\d+) (EQUAL|NO_GAME|ERROR)', l)
                    if m:
                        lines[m.group(1)] = l
            log = lines.values()
        return [(log, run, reps, '')]
    out = []
    for s in argv:
        if s.startswith('--'):
            continue
        reps = {}
        if os.path.exists(ROOT + s + '.txt'):
            for p in open(ROOT + s + '.txt', encoding='utf-8'):
                if p.strip():
                    reps[os.path.basename(p.strip()).split('.')[0]] = p.strip()
        out.append((ROOT + s + '.log', ROOT + s, reps, s[-3:] + ':'))
    return out


def classify_all(argv):
    """{class: ['<tag><id>@<% of the game reached>', ...]} and the stop count."""
    classes = collections.defaultdict(list)
    total = 0
    base_reach = None
    if '--run' in argv:
        sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
        import reach_vs_base
        base_reach = reach_vs_base.base()
    for log, root, reps, tag in sets(argv):
        for line in (open(log, encoding='utf-8', errors='replace') if isinstance(log, str) else log):
            m = PAT.match(line)
            if not m:
                o = OTHER.match(line)
                if o and 'END game finished' not in line:
                    rid, kind, sync, rest = o.groups()
                    n = re.search(r'\| (\d+) replay syncs', line)
                    classes[other_label(kind, rest)].append('%s%s@%d%%' % (
                        tag, rid, int(sync or 0) * 100 // max(1, int(n.group(1)) if n else 1)))
                    total += 1
                continue
            rid, sync, step, tm, dialog, acting, cands, nsync = m.groups()
            d = os.path.join(root, rid).replace('\\', '/')
            jonly, ronly = miss_diff(d)
            CARRY['rid'] = rid
            CARRY['replay'] = reps.get(rid)
            CARRY['acting_skills'] = player_skills(CARRY['replay'], acting)
            CARRY['any_blitz_move'] = any_java_only(d, '"modelChangeValue":"blitzMove"')
            CARRY['origin'] = carry_origin(d)
            CARRY['ball_chain'] = fields_ball_and_chain(CARRY['replay'])
            CARRY['point'] = tape_point(d)
            CARRY['skill_reroll'] = skill_reroll_offered(d)
            c = classify(step, dialog, cands, jonly, ronly)
            if base_reach is not None and CARRY['point'] != '3.2.0' and rid in base_reach \
                    and not c.startswith('D8'):
                bk, bs = base_reach[rid]
                if bk == 'whistle' or bs > int(sync):
                    # the coordinator's named limit (U1.6, UPSTREAM_MERGE.md "Middle oracle point"):
                    # the replay's server is a 3.2.x release build with cherry-picks; the point
                    # of its date stops before 3.2.0 did. The signature names the differing line.
                    c = 'R 3.2.x release build (3.2.0 went %s): %s' % (
                        'to the whistle' if bk == 'whistle' else 'further', c)
            classes[c].append('%s%s@%d%%' % (tag, rid, int(sync) * 100 // max(1, int(nsync))))
            total += 1
    return classes, total


CLASSES = [
    ('R', 'Named limit "the server is a 3.2.x release build" (U1.6): followed on the oracle point of '
          'its date the replay stops before the 3.2.0 jar did; the signature names the differing step'),
    ('K', 'Named known limit (Java line + replay evidence in FINISH_BACKLOG R6.1g, mapped to upstream '
          'commits in UPSTREAM_MERGE.md "The named limits and drifts mapped to commits")'),
    ('T1', 'Follower carry: an earlier decision was a partial pick (the replay item set was only '
           'partly reproduced, listed in the replay\'s partials.txt) and a later command contradicts it'),
    ('T2', 'No sync: the replay answers a dialog or step for which the follower has no candidate '
           'command, or the oracle sends nothing for it'),
    ('T3', 'Hidden die: Java rolls a die at the named Java line that the replay\'s server did not roll'),
    ('T4', 'Model-change difference at the named step: the item kinds only one side has are listed '
           '(J = only Java, R = only the replay)'),
    ('T5', 'The follower\'s own stop after a pick (STOP: the picked command failed for real; no '
           'decision / no progress; an exception)'),
]


def cls(label):
    if label.startswith('R '):
        return 'R'
    if label.startswith(('K', 'N', 'D8')):
        return 'K'
    if label.startswith('carried from'):
        return 'T1'
    if label.startswith('no sync'):
        return 'T2'
    if label.startswith('hidden die'):
        return 'T3'
    if label.startswith(('STOP after', 'no decision', 'no progress', 'exception')):
        return 'T5'
    return 'T4'


def closure(label, closures):
    """How a bucket closed: the first (regex, text) of `closures` whose regex matches the label."""
    for rx, text in closures:
        if re.search(rx, label):
            return text
    return ''


def write_doc(dst, head, classes, closures, min_bucket=3):
    """The stops document: a summary table of the buckets of at least `min_bucket` stops with how
    each closed, then every class with all its signatures and replays."""
    rows = [(cls(c), len(l), c, ' '.join(x.split(':')[-1] for x in l)) for c, l in classes.items()]
    out = list(head)
    out.append('## Buckets of %d or more stops, and how each closed\n' % min_bucket)
    out.append('| stops | class | signature | closed as |')
    out.append('|---|---|---|---|')
    for k, n, label, _ in sorted(rows, key=lambda r: (-r[1], r[2])):
        if n >= min_bucket:
            out.append('| %d | %s | %s | %s |' % (n, k, label.replace('|', '/'), closure(label, closures) or 'OPEN'))
    small = sum(n for _, n, _, _ in rows if n < min_bucket)
    out.append('\nBelow the bucket size (no per-replay work, U2.2): %d stops in %d signatures.\n'
               % (small, sum(1 for r in rows if r[1] < min_bucket)))
    out.append('## Classes\n')
    out.append('| class | meaning | stops |')
    out.append('|---|---|---|')
    for c, m in CLASSES:
        out.append('| %s | %s | %d |' % (c, m, sum(n for k, n, _, _ in rows if k == c)))
    out.append('')
    for c, m in CLASSES:
        out.append('## %s\n' % c)
        out.append('| stops | signature | replays (id@% of the game reached) |')
        out.append('|---|---|---|')
        for k, n, label, ids in sorted((r for r in rows if r[0] == c), key=lambda r: (-r[1], r[2])):
            out.append('| %d | %s | %s |' % (n, label.replace('|', '/'), ids))
        out.append('')
    with open(dst, 'w', encoding='utf-8') as f:
        f.write('\n'.join(out))


# How each bucket of 3 or more closed (U2.2): the first regex that matches the bucket's label.
CLOSURES = [
    (r'catch choice dialog',
     'named limit "the server is a 3.2.x release build": since upstream c9f8dc6b4 (08-28, switch '
     'DIVING_CATCH_CHOICE) the point asks the catching team for its catcher among the direct catcher and '
     'the adjacent Diving Catch players (bb2025 StepCatchScatterThrowIn.java:475, DialogPlayerChoiceParameter '
     'PlayerChoiceMode.CATCH), also with one candidate; the replay\'s 3.2.x server has the old Diving Catch '
     'flow and shows no dialog (1964250 sync 74, 1965031 sync 1839: a kick-off return move)'),
    # U2.2 12-15 (second pass, jars ffb-ai-u22-{0909,1121}-f8): follower fixes, matched before the
    # R label they used to carry.
    (r'N1 .*\((Dodge with Dodge|Pick Up with Sure Hands)\)|(INIT_MOVING|INIT_SELECTING) J\[gameSetDialogParameter\] R\[\]',
     'follower fix D26: the oracle point\'s ReRollService (89c9e67de 08-08, 0909 ReRollService.java:37-44) '
     'fills a null re-roll skill that bb2025 StepMoveDodge :445-448 / :489 (Tackle cancels Dodge, '
     ':564-576) and StepPickUp :260 (Secure the Ball) pass on purpose; the 3.2.x servers show skill null, '
     'or no dialog when the skill was the only option. The dialog\'s skill is compared as null, and a '
     'skill-only dialog the replay never shows is answered "no re-roll" (ReplayFollow.withoutResolvedReRollSkill, '
     'continueUnaskedDialog; jar ffb-ai-u22-0909-f5): re-followed 116, 103 to the whistle, tapes 116/116 '
     'OK in Java and Rust'),
    (r'carried from: concede confirmed',
     'follower fix D27: the replay\'s server zeroes a conceding player\'s currentSpps (bb2025 '
     'StepInitEndGame.adjustScore -> PlayerResult.clearSpp :386-398), filled from the roster at load '
     '(GameCache :293-296) and absent from the replay\'s start state; playerResultSetCurrentSpps is '
     'compared out. Then the conceded game\'s touchdowns (bb2025 StepAssignTouchdowns :113-119, one '
     'player per choice): a candidate for the player of the next "is awarded a touchdown" report. Jars '
     'ffb-ai-u22-{0909,1121}-f8: 9/9 to the whistle'),
    (r'BLOCK_ROLL J\[.*\] R\[actingPlayerMarkSkillUsed,block,blockReRoll',
     'follower fix: Pro with a team re-roll behind it (upstream e5011c445 2025-12-23; bb2025 StepBlockRoll '
     ':126-136 reads ClientCommandUseProReRollForBlock.getReRollSource(), ReRollSourceComposer); the '
     'replay\'s coach sent PRO_TRR. Candidates for the composed Pro sources by die (ffb-ai-u22-1121-f7): '
     '3/3 to the whistle'),
    (r'^R .*(no sync INIT_MOVING|carried from: choose (named )?# SHADOWING)',
     'named limit "the server is a 3.2.x release build", move path: since upstream 2986325bc (09-03) the '
     'point trims a CLIENT_MOVE path before its second square that needs a roll (bb2025 StepInitMoving '
     ':160 / :175 -> UtilServerPlayerMove.trimUnsafeMoveStack :238-268) where the 3.2.x server walks it '
     'whole (1963896 file 784-793: a dodge, a Shadowing roll, the move goes on). The 1121 follower\'s '
     'path continuation (U1.4) was ported to the 0909 jar (u22-0909-f8, also after a Shadowing or '
     're-roll answer); none of the 8 moved: each starts at an earlier partial pick (1964105 sync 3436: '
     'the replay\'s move squares carry dodge minimums the point does not send)'),
    (r'^carried from: choose (named )?# SHADOWING',
     'named limit, move path (U2.2 12-21: 1965011 1965185 1965226): the same carry as the R bucket above '
     '(a Shadowing answer taken as a partial pick after the point trimmed the move path, upstream 2986325bc, '
     'UtilServerPlayerMove.trimUnsafeMoveStack :238-268); here the 3.2.0 jar stopped no later on the same '
     'replay, so it carries no R. The f8 path continuation is in; the Java-only items are the move\'s track '
     'numbers and move squares (1965226 sync 814: track 5 at (14,10) where the replay has 7 at (14,8))'),
    (r'^K1 foul appearance in blitz \(after a dodge',
     'named limit K1 (server version): Java rolls Foul Appearance on the blitz move (bb2025 Move sequence '
     'FOUL_APPEARANCE, FoulAppearanceBehaviour :47-73) and again at the block (BlitzBlock :37); the replay\'s '
     'server rolls once, at the block. When the blitz move also dodges, the follower\'s die release '
     '(ReplayFollow.blitzMoveFoulAppearance) leaves the block\'s roll another replay die (1964380: the tape\'s '
     'last move takes 2 dice, dodge 3 and Foul Appearance 3; the block then rolls 4 where the replay has 3)'),
    (r'^no sync INIT_SELECTING',
     'not one cause (U2.2 12-15, 1963915 1964092 1964324 1964293 1964007): the replay is already in a '
     'setup, a turn end or a stand-up while the point waits in REGULAR INIT_SELECTING; each follows an '
     'earlier partial pick (partials.txt), so it is worked under the bucket of that pick'),
    (r'^K14',
     'named limit K14 (server version): the point\'s Swoop shows the squares next to the player and waits for '
     'CLIENT_SWOOP (bb2025 StepSwoop :76-82, :249-251; SwoopBehaviour :62-88 rolls once towards the square); '
     'the replay\'s server rolls swoopDirectionRoll per square and moves one square at a time (1963649 sync '
     '1266-1267). The u22 jars answer the point\'s square dialog (one candidate per square): the stops move on '
     'but none reaches the whistle'),
    (r'^TOUCHBACK J\[gameSetTurnMode,turnDataSetFirstTurnAfterKickoff\]',
     'named limit (server 3.2.1, bucket A, followed on 3.2.0): upstream e571c04ed (04-03) StepTouchback '
     ':112-125 sets TurnMode.REGULAR where 3.2.0 sets KICKOFF; the three April replays 1887697-9'),
    (r'^R ','named limit "the server is a 3.2.x release build" (UPSTREAM_MERGE.md "Middle oracle point"): '
             'the 3.2.0 jar went further on the same replay; the signature names the step that differs'),
    (r'^D8 ', 'follower fix: D8 (the confused bit) is dropped on the 3.2.0 point only; from b53c68235 on '
              'the engine sets and clears it itself (bb2025 BoneHeadBehaviour :149) -- ReplayFollow.addSync, '
              'jars ffb-ai-u21-{0909,1121,head}-f4'),
    (r'^N1 .*Dodge', 'named limit (3.2.x release build): the 0909 point offers the Dodge skill re-roll '
                     '(b53c68235 bb2025 StepMoveDodge.java:489 askForReRollIfAvailable); the replay\'s server '
                     'asks with no skill and the coach takes the team re-roll'),
    (r'^N1 .*Sure Hands', 'named limit (3.2.x release build): the 0909 point offers Sure Hands on a failed '
                          'Secure the Ball (b53c68235 bb2025 StepPickUp.java:260); the replay\'s server does '
                          'not (upstream fixed it in 658695091, 11-22)'),
    (r'^N1 ', 'named limit (3.2.x release build): a skill re-roll offered by the point, not by the server'),
    (r'^K13', 'named limit K13: a failed Blood Lust ends a gaze (bb2025 BloodLustBehaviour :113-129, bb2020 '
              'BloodLustBehaviour.java:113-129 goToLabelOnFailure); the replay\'s server rolls the gaze'),
    (r'^K3', 'named limit K3: Ball & Chain double injury (StepHandleDropPlayerContext :138 -> '
             'UtilServerInjury.dropPlayer :339-342 adds a second InjuryTypeBallAndChain)'),
    (r'^K20', 'named limit K20 (server version): the replay\'s server asks the defender about Dodge on '
              'every block (client setting dodgeBlockAlways); Java asks only for a choice (mixed '
              'StepBlockDodge findDodgeChoice :103-143). A follower cancel that also accepts the '
              'round trip without waiting flags was tried 12-15 and moved none of the 8 stops'),
    (r'^K8', 'named limit K8 (server version): Grab cancels Sidestep on a blitz in this engine (skill/mixed/'
             'Grab.java CancelSkillProperty canChooseOwnPushedBackSquare; bb2025 SidestepBehaviour :44-56 shows '
             'no dialog); the replay\'s server asks the defender (BB2025 FAQ, Grab not used in a Blitz)'),
    (r'^K\d', 'named limit (FINISH_BACKLOG R6.1g, UPSTREAM_MERGE.md "The named limits and drifts mapped to commits")'),
    (r'^no sync BLOOD_LUST', 'follower fix: the keep-action answer sends no sync in Java (bb2020 StepBloodLust '
                             ':74-79); the follower takes it with the replay\'s dialog close'),
    (r'^no sync WEATHER_MAGE', 'follower fix: the information dialog\'s confirm (StepWeatherMage :61-64)'),
    (r'PRAYER', 'follower fix: skill selection candidates (IntensiveTrainingHandler :39-40) and Bad Habits '
                'inverted from the prayer report'),
]


if __name__ == '__main__':
    if '--doc' in sys.argv:
        dst = sys.argv[sys.argv.index('--doc') + 1]
        title = sys.argv[sys.argv.index('--title') + 1] if '--title' in sys.argv else 'Replay stops'
        argv = [a for k, a in enumerate(sys.argv[1:], 1)
                if a not in ('--doc', '--title') and sys.argv[k - 1] not in ('--doc', '--title')]
        classes, total = classify_all(argv)
        head = ['# %s\n' % title,
                'Generated by `python -I scripts/classify_stops.py %s` (U2.2). %d stops.\n'
                % (' '.join(sys.argv[1:]), total)]
        if os.environ.get('HEAD_NOTE'):
            head.append(open(os.environ['HEAD_NOTE'], encoding='utf-8').read())
        write_doc(dst, head, classes, CLOSURES)
        print('wrote', dst, total, 'stops')
        sys.exit(0)
    classes, total = classify_all(sys.argv[1:])
    print(total, 'stops')
    for c, l in sorted(classes.items(), key=lambda kv: -len(kv[1])):
        print(len(l), c, '|', ' '.join(l if os.environ.get('ALL') else l[:8]))
