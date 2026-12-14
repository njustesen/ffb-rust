"""UPSTREAM_BACKLOG U4.1: one census over all parity evidence on disk, per edition.

    python -I scripts/census.py cert24 [--replay-suite DIR] [--bb2016-tapes DIR] [--bb2016-verdicts FILE]
                                       [--bc-set NAME] [--suite-root DIR] [--out docs/CENSUS.md]
                                       [--json D:/ffb_scratch/census_<cert>.json]

Counts what green runs kept on disk; plays nothing. The evidence and what each kept:

  views    D:/ffb_view_<cert>_{mirror0,mirror1.0,mirror1e6,cross,star}: one `<job>.coverage.json`
           per game (ffb-parity FFB_COVERAGE_JSON). The client-view suites replay the cert's
           mirror / cross / star cells; the sweep runs themselves keep only verdict logs
           (`<suite>_<cert>/scratch/sweep_w*.log`), so the views are those suites' per-game record.
           Green = an `OK` line in the root's summary.txt (cert_tally.VIEW_GREEN).
  skill    D:/ffb_sksweep/<cert>/root_<ed>_<squad>/...: per seed `seed_N_{java,rust}.jsonl`,
           `_java_reports.jsonl`, `_rust_reports.jsonl`, `_rust_events.jsonl`. Green = a
           results.txt line matching cert_tally.SKILL_GREEN; only that line's seeds are read.
  options  D:/ffb_options/<cert>/<option>_<value>_<ed>/...: same files as skill. Green = a
           summary.txt line cert_tally.strict accepts; only that line's seeds are read.
  star     <suite-root>/starjobs_<cert>/scratch/sweep_w*.log verdict lines `[star.A|star.B]`
           (cert_tally.GREEN): the stars each green gate fielded.
  tapes    the replay suite (<dir>/<id>/, green = both `java` and `rust` OK in tapes.log, as
           replay_suite.tape_results reads it), the bb2016 tapes (<dir>/<id>/, green = an `OK`
           line in the verdicts file: Rust tape_replay; Java recorded them) and the BC set
           (D:/ffb_bcset/<name>/games/s<seed>/tape/*/, green = a `bc GREEN` verdict, Java and Rust
           both replayed it). Each tape: commands.jsonl (client commands), dice.tape
           (`<sides> <value>` per die), init.json (the game at the tape's start: edition from the
           rulesVersion option, inducements, prayers and hired players already in it).

Columns and denominators (per edition):
  step ids       Rust driver run counts (views `step_ids_rust`, driver::take_step_counts) and the
                 Java step stack at each logged decision (skill / options `seed_N_java.jsonl`
                 `stack`; STACK is identical in green games). Denominator (U4.2): the StepIds Java's
                 StepFactory registers for the edition (java_step_registry: @RulesCollection of the
                 edition or COMMON). StepIds Rust's `make_step_for` builds but Java does not register
                 there are listed apart as "not in this edition", not as zeros.
  report kinds   Java and Rust report ids (views `report_kinds_java` / `_rust`; skill / options report
                 JSONL). Denominator: report_factory_table.rs (Java ReportFactory per edition).
  dice kinds     (a) roll events: GameEvent kinds named `...Roll` (not `...ReRoll`), from the views'
                 `event_type_counts` and skill / options `rust_events`; denominator (U4.2): the
                 GameEvent roll kinds whose Java report or step is registered for the edition
                 (roll_event_editions), those with no Java table, and any seen in the edition.
                 (b) die sizes from the tapes' dice.tape.
  dialogs        no evidence source: the logs record decisions at activations only (`dialog` is
                 always None); the per-prompt counter R1.1 left open does not exist yet.
                 Denominator listed: DialogId.java.
  client commands  tapes only (the engine suites call the engines directly). Denominator:
                 NetCommandId.java client commands that reach a game (session / UI ones listed apart).
  inducements    tapes: held (init.json inducementSet, BC clientBuyInducements) and used
                 (clientUseInducement, clientWizardSpell). Engine suites: the purchase reports carry
                 only counts (`nrOfInducements`), shown as games with any inducement bought.
                 Denominator: the edition's InducementCollection (Rust port, ffb-model/src/inducement).
  prayers        views `prayer_rolls`, skill / options `prayerRoll` events (`prayer_id`), tapes'
                 `prayers` in the inducement set at the start. Denominator: data/prayers/<ed>_prayers.json.
  stars          star suite gates, star views, tapes (hired Star players by name; BC
                 starPlayerPositionIds through the roster). Denominator: data/star_players/<ed>.json.
"""
import argparse
import glob
import json
import os
import re
import sys
import time
from collections import Counter, defaultdict

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)                  # ffb-rust/
REPO = os.path.dirname(ROOT)
sys.path.insert(0, HERE)
import cert_tally  # noqa: E402
import replay_suite  # noqa: E402

EDITIONS = ('bb2016', 'bb2020', 'bb2025')
ENGINE = os.path.join(ROOT, 'crates', 'ffb-engine', 'src')
MODEL = os.path.join(ROOT, 'crates', 'ffb-model', 'src')
JAVA_COMMON = os.path.join(REPO, 'ffb-java', 'ffb', 'ffb-common', 'src', 'main', 'java', 'com', 'fumbbl', 'ffb')
VIEW_SUFFIXES = ('mirror0', 'mirror1.0', 'mirror1e6', 'cross', 'star')
# NetCommandId client commands that never reach a game's steps (session, chat, replay, markings, sketches).
SESSION_COMMANDS = {
    'clientJoin', 'clientTalk', 'clientTeamSetupLoad', 'clientTeamSetupSave', 'clientTeamSetupDelete',
    'clientPasswordChallenge', 'clientRequestVersion', 'clientDebugClientState', 'clientUserSettings',
    'clientReplay', 'clientSetMarker', 'clientCloseSession', 'clientPing', 'clientUpdatePlayerMarkings',
    'clientLoadPlayerMarkings', 'clientReplayStatus', 'clientJoinReplay', 'clientTransferReplayControl',
    'clientAddSketch', 'clientRemoveSketches', 'clientSketchAddCoordinate', 'clientSketchSetColor',
    'clientSketchSetLabel', 'clientClearSketches', 'clientSetPreventSketching'}


def read(path):
    with open(path, encoding='utf-8', errors='replace') as f:
        return f.read()


def norm(name):
    return re.sub(r'[^a-z0-9]', '', name.lower())


# ── denominators ────────────────────────────────────────────────────────────────────────────────

def step_ids():
    t = read(os.path.join(ENGINE, 'step', 'framework.rs'))
    body = t[t.index('pub enum StepId {'):]
    body = body[:body.index('\n}')]
    body = re.sub(r'//[^\n]*', '', body)
    return re.findall(r'\b([A-Z]\w*)\b', body.split('{', 1)[1])


def arms(text):
    """StepIds of the match arms in `text` whose step is not the NoOp fallback."""
    out = set()
    pos = [(m.start(), m.end(), re.findall(r'StepId::(\w+)', m.group(1)))
           for m in re.finditer(r'((?:StepId::\w+\s*\|\s*)*StepId::\w+)\s*=>', text)]
    for i, (s, e, ids) in enumerate(pos):
        rhs = text[e:pos[i + 1][0] if i + 1 < len(pos) else len(text)]
        # the arm's own body: up to the next line that opens another arm, the fallback or a comment
        rhs = re.split(r'\n\s*(?:other\b|_\s*=>|//)', rhs)[0]
        if 'NoOpStep' not in rhs:
            out.update(ids)
    return out


def dispatch_tables():
    t = read(os.path.join(ENGINE, 'step', 'driver.rs'))
    i = t.index('pub fn make_step(id: StepId)')
    base = arms(t[i:t.index('\n}\n', i)])
    j = t.index('pub fn make_step_for(')
    f = t[j:t.index('\n}\n', j)]
    b20 = f[f.index('if rules == Rules::Bb2020'):f.index('if rules == Rules::Bb2016')]
    b16 = f[f.index('if rules == Rules::Bb2016'):]
    return {'bb2025': sorted(base), 'bb2020': sorted(base | arms(b20)), 'bb2016': sorted(base | arms(b16))}


JAVA_SERVER = os.path.join(REPO, 'ffb-java', 'ffb', 'ffb-server', 'src', 'main', 'java')
CLASS_RE = re.compile(r'\b((?:(?:public|protected|private|static|abstract|final)\s+)*)class\s+(\w+)'
                      r'(?:\s*<[^{]*?>)?(?:\s+extends\s+([\w.]+))?[^{;]*\{')


# Java StepId constants whose Rust StepId is spelled differently (StepId.java:119, :132).
JAVA_STEP_ALIAS = {'KICK_TM_DOUBLE_ROLLED': 'KickTeamMateDoubleRolled', 'MULTI_BLOCK_FORK': 'MultipleBlockFork'}


def java_to_rust_step(name, step_by_norm):
    return JAVA_STEP_ALIAS.get(name) or step_by_norm.get(norm(name))


def _strip_java(t):
    """Comments and string literals blanked (same length), so braces and offsets stay true."""
    def blank(m):
        return re.sub(r'[^\n]', ' ', m.group(0))
    return re.sub(r'/\*.*?\*/|//[^\n]*|"(?:\\.|[^"\\\n])*"', blank, t, flags=re.S)


def java_step_registry():
    """What Java's StepFactory registers per edition.

    StepFactory.initialize (ffb-server/.../step/StepFactory.java:93-118) puts every class
    `new Scanner<>(IStep.class).getInstancesImplementing(options, ...)` returns into its registry
    under `step.getId()`. Scanner.filterClassesForRulesVersion (ffb-common/.../util/Scanner.java:145-169)
    keeps a non-abstract class (RawScanner.java:35) whose @RulesCollection / @RulesCollections names a
    Rules value the game's rulesVersion `isOrExtends`: the edition itself or COMMON
    (RulesCollection.java:12-15: BB2016, BB2020 and BB2025 each extend COMMON only). Read here from the
    sources: per class (nested static classes too) its annotations, `abstract`, `extends` and the
    `return StepId.X` of its getId(); a class without its own getId() takes its superclass's. A step
    an edition's class pushes by `new` (not through the factory) is added for that edition.
    Returns ({edition: {STEP_ID: [class@Rules, ...]}}, [classes with a getId but no annotation])."""
    classes = {}   # simple name -> dict
    for dp, _, fns in os.walk(JAVA_SERVER):
        for fn in fns:
            if not fn.endswith('.java'):
                continue
            path = os.path.join(dp, fn)
            raw = read(path)
            t = _strip_java(raw)
            rel = os.path.relpath(path, JAVA_SERVER).replace('\\', '/').replace('com/fumbbl/ffb/server/', '')
            decls = []
            for m in CLASS_RE.finditer(t):
                # body span by brace matching
                depth, i = 0, m.end() - 1
                while i < len(t):
                    if t[i] == '{':
                        depth += 1
                    elif t[i] == '}':
                        depth -= 1
                        if depth == 0:
                            break
                    i += 1
                # annotations: the lines right above the declaration that are annotation lines
                head = t[:m.start()].split('\n')
                ann, k = [], len(head) - 1
                tail = head[k].strip() if head else ''
                if tail:
                    ann.append(tail)
                k -= 1
                while k >= 0:
                    s = head[k].strip()
                    if s.startswith('@') or (ann and s and re.match(r'^[@)}\s,]', s)) or s.startswith('Rules'):
                        ann.append(s)
                        k -= 1
                        continue
                    break
                ann_text = ' '.join(ann)
                rules = re.findall(r'Rules\.(\w+)', ann_text) if 'RulesCollection' in ann_text else []
                if 'RulesCollection' in ann_text and not rules:
                    rules = ['COMMON']          # @RulesCollection with the default value
                line = raw.count('\n', 0, m.start()) + 1
                decls.append({'name': m.group(2), 'abstract': 'abstract' in m.group(1), 'extends': (m.group(3) or '').split('.')[-1],
                              'rules': rules, 'start': m.end(), 'end': i, 'file': rel, 'line': line, 'id': None})
            for g in re.finditer(r'StepId\s+getId\s*\(\s*\)\s*\{\s*return\s+StepId\.(\w+)\s*;', t):
                inner = [d for d in decls if d['start'] <= g.start() <= d['end']]
                if inner:
                    max(inner, key=lambda d: d['start'])['id'] = g.group(1)
            imports = dict((m.group(2), m.group(1)) for m in re.finditer(r'import\s+([\w.]+\.(\w+))\s*;', raw))
            pkg = os.path.dirname(rel)
            # steps a class pushes by constructor, past the factory (`getStepStack().push(new StepX(`)
            news = [(g.group(1), raw.count('\n', 0, g.start()) + 1, g.start())
                    for g in re.finditer(r'push\(\s*new\s+(Step\w+)\s*\(', t)]
            for d in decls:
                d['imports'], d['pkg'] = imports, pkg
                d['news'] = [(n, ln) for n, ln, pos in news if d['start'] <= pos <= d['end']]
                classes.setdefault(d['name'], []).append(d)

    def resolve(name, d):
        """Class `name` as seen from class d: the imported one, else the one in d's package."""
        cands = classes.get(name, [])
        if len(cands) <= 1:
            return cands[0] if cands else None
        imp = d['imports'].get(name, '').replace('.', '/').replace('com/fumbbl/ffb/server/', '')
        for c in cands:
            if imp and c['file'] == imp + '.java' or not imp and c['pkg'] == d['pkg']:
                return c
        return None

    def superclass(d):
        cands = classes.get(d['extends'], [])
        if len(cands) <= 1:
            return cands[0] if cands else None
        imp = d['imports'].get(d['extends'], '').replace('.', '/').replace('com/fumbbl/ffb/server/', '')
        for c in cands:   # the imported one, else the one in the same package
            if imp and c['file'] == imp + '.java' or not imp and c['pkg'] == d['pkg']:
                return c
        return None

    def step_id(d, seen=()):
        if d['id']:
            return d['id']
        sup = superclass(d)
        return step_id(sup, seen + (id(d),)) if sup and id(sup) not in seen else None

    reg = {e: defaultdict(list) for e in EDITIONS}
    unannotated = []
    for d in (d for ds in classes.values() for d in ds):
        sid = step_id(d)
        if not sid or d['abstract']:
            continue
        if not d['rules']:
            unannotated.append('%s (%s:%d)' % (d['name'], d['file'], d['line']))
            continue
        for e in EDITIONS:
            if 'COMMON' in d['rules'] or e.upper() in d['rules']:
                reg[e][sid].append('%s:%d' % (d['file'], d['line']))
    # A registered class of the edition that pushes `new StepX(...)` makes StepX runnable there even
    # when the factory does not register it (bb2016 StepEndInducement.java:102 pushes the bb2020
    # StepCheckStalling).
    for d in (d for ds in classes.values() for d in ds):
        for name, ln in d.get('news', []):
            target = resolve(name, d)
            sid = step_id(target) if target else None
            if not sid:
                continue
            for e in EDITIONS:
                if d['rules'] and ('COMMON' in d['rules'] or e.upper() in d['rules']) and sid not in reg[e]:
                    reg[e][sid].append('pushed by new at %s:%d' % (d['file'], ln))
    return {e: dict(v) for e, v in reg.items()}, sorted(unannotated)


def report_tables():
    rid = read(os.path.join(MODEL, 'report', 'report_id.rs'))
    const_to_name = dict(re.findall(r'ReportId::(\w+) => "(\w+)"', rid))
    table = read(os.path.join(MODEL, 'report', 'report_factory_table.rs'))
    per = {e: set() for e in EDITIONS}
    for const, pat in re.findall(r'\(ReportId::(\w+), ([^)]*?)\) =>', table):
        name = const_to_name.get(const)
        if not name:
            continue
        eds = EDITIONS if pat.strip() == '_' else [e for e in EDITIONS if 'Rules::' + e.capitalize() in pat]
        for e in eds:
            per[e].add(name)
    return {e: sorted(v) for e, v in per.items()}, sorted(set(const_to_name.values()) - {'none'})


def roll_events():
    t = read(os.path.join(MODEL, 'events', 'game_event.rs'))
    body = t[t.index('pub enum GameEvent'):]
    body = body[body.index('{') + 1:]
    depth, variants, cur = 0, [], ''
    for line in body.splitlines():
        s = re.sub(r'//.*', '', line)
        if depth == 0:
            m = re.match(r'\s*([A-Z]\w*)\s*[\{\(,]?', s)
            if m and not s.strip().startswith('#'):
                variants.append(m.group(1))
            if s.strip() == '}':
                break
        depth += s.count('{') + s.count('(') - s.count('}') - s.count(')')
        if depth < 0:
            break
    names = [v[0].lower() + v[1:] for v in variants]
    return sorted(n for n in names if n.endswith('Roll') and not n.lower().endswith('reroll'))


def roll_event_editions(rolls, reports, all_reports, java_steps):
    """Per roll event, the editions a Java table registers it for, or None (no table: every edition).

    game_event.rs has no edition table. An event is tied to the Java report of its name (with or
    without `Roll`; report_factory_table.rs) and to the Java step of its name without `Roll`
    (java_step_registry); its editions are the union of those registrations. An event seen in an
    edition outside that union is counted there anyway (the main loop adds it): Rust emits it there."""
    rep_by_norm = {norm(r): r for r in all_reports}
    out = {}
    for ev in rolls:
        stem = ev[:-4]
        eds, tied = set(), []
        for key in (norm(ev), norm(stem)):
            rep = rep_by_norm.get(key)
            if rep:
                tied.append('report ' + rep)
                eds |= {e for e in EDITIONS if rep in reports[e]}
        for e in EDITIONS:
            for s in java_steps[e]:
                if norm(s) == norm(stem):
                    eds.add(e)
                    if 'step ' + s not in tied:
                        tied.append('step ' + s)
        out[ev] = (sorted(eds), tied) if tied else (None, [])
    return out


def java_ids(rel):
    return re.findall(r'\b[A-Z][A-Z_0-9]+\(\s*"(\w+)"', read(os.path.join(JAVA_COMMON, rel)))


def inducement_tables():
    d = os.path.join(MODEL, 'inducement')
    base = re.findall(r'InducementTypeEntry::new\("(\w+)"', read(os.path.join(d, 'inducement_collection.rs')))
    return {e: sorted(set(base) | set(re.findall(r'InducementTypeEntry::new\("(\w+)"',
                                                  read(os.path.join(d, e, 'inducement_collection.rs')))))
            for e in EDITIONS}


def prayer_tables():
    out = {}
    for e in EDITIONS:
        p = os.path.join(ROOT, 'data', 'prayers', '%s_prayers.json' % e)
        out[e] = json.loads(read(p))['prayers'] if os.path.exists(p) else []
    return out


def star_tables():
    out = {}
    for e in EDITIONS:
        stars = json.loads(read(os.path.join(ROOT, 'data', 'star_players', '%s.json' % e)))['stars']
        by_name = {}
        for s in stars:
            by_name[norm(s['name'])] = s['id']
            for pl in s.get('players', []):
                by_name[norm(pl['position']['name'])] = s['id']
        out[e] = (sorted(s['id'] for s in stars), by_name)
    return out


# ── evidence readers ───────────────────────────────────────────────────────────────────────────

class Census:
    def __init__(self):
        self.c = {e: defaultdict(Counter) for e in EDITIONS}   # edition -> column -> kind -> count
        self.games = {e: Counter() for e in EDITIONS}           # edition -> source -> games
        self.notes = []

    def add(self, ed, col, kind, n=1):
        if ed in self.c and n:
            self.c[ed][col][kind] += n


def seeds_of(line):
    m = cert_tally.SEEDS.search(line)
    return range(int(m.group(1)), int(m.group(2)) + 1) if m else range(0)


def views(cen, cert):
    for suffix in VIEW_SUFFIXES:
        root = 'D:/ffb_view_%s_%s' % (cert, suffix)
        summ = os.path.join(root, 'summary.txt')
        if not os.path.exists(summ):
            cen.notes.append('views %s: no summary.txt, not counted' % root)
            continue
        src = 'view-' + suffix
        for line in open(summ, encoding='utf-8', errors='replace'):
            if not cert_tally.VIEW_GREEN.search(line):
                continue
            job = line.split()[1]
            ed = job.split('_', 1)[0]
            try:
                d = json.loads(read(os.path.join(root, job + '.coverage.json')))
            except (OSError, ValueError):
                cen.notes.append('views %s: green job %s has no coverage JSON' % (root, job))
                continue
            cen.games[ed][src] += d.get('games', 0)
            for k, v in (d.get('step_ids_rust') or {}).items():
                cen.add(ed, 'step_rust', k, v)
            for k, v in (d.get('report_kinds_java') or {}).items():
                cen.add(ed, 'report_java', k, v)
            for k, v in (d.get('report_kinds_rust') or {}).items():
                cen.add(ed, 'report_rust', k, v)
            for k, v in (d.get('event_type_counts') or {}).items():
                cen.add(ed, 'event', k, v)
            for k, v in (d.get('prayer_rolls') or {}).items():
                cen.add(ed, 'prayer', k, v)
            for k, v in (d.get('inducements_bought') or {}).items():
                cen.add(ed, 'ind_engine', k, v)
            if suffix == 'star' and '__' in job:
                for s in job.split('__')[1:]:
                    cen.add(ed, 'star_view', 'star.' + s)


def engine_game(cen, ed, files):
    """One skill / options game: its seed files."""
    jl = files.get('java.jsonl')
    if jl:
        with open(jl, encoding='utf-8', errors='replace') as f:
            for line in f:
                m = re.search(r'"stack":"([^"]*)"', line)
                if m:
                    for name in {e.split(':', 1)[0] for e in m.group(1).split(';') if e}:
                        cen.add(ed, 'step_java_stack', name)
    for key, col in (('java_reports.jsonl', 'report_java'), ('rust_reports.jsonl', 'report_rust')):
        p = files.get(key)
        if not p:
            continue
        with open(p, encoding='utf-8', errors='replace') as f:
            for line in f:
                m = re.search(r'"reportId":"(\w+)"', line)
                if not m:
                    continue
                cen.add(ed, col, m.group(1))
                if col == 'report_java' and '"nrOfInducements":' in line:
                    n = re.search(r'"nrOfInducements":(\d+)', line)
                    if n and int(n.group(1)) > 0:
                        cen.add(ed, 'ind_engine', 'any inducement bought (count only)')
    p = files.get('rust_events.jsonl')
    if p:
        with open(p, encoding='utf-8', errors='replace') as f:
            for line in f:
                m = re.match(r'\{"type":"(\w+)"', line)
                if not m:
                    continue
                cen.add(ed, 'event', m.group(1))
                if m.group(1) == 'prayerRoll':
                    pm = re.search(r'"prayer_id":"(\w+)"', line)
                    if pm:
                        cen.add(ed, 'prayer', pm.group(1))


def index_seeds(root):
    """{seed: {suffix: path}} for every seed_N_* file under root."""
    out = defaultdict(dict)
    for dp, _, fns in os.walk(root):
        for fn in fns:
            m = re.match(r'seed_(\d+)_(.+)$', fn)
            if m:
                out[int(m.group(1))][m.group(2)] = os.path.join(dp, fn)
    return out


def skill_suite(cen, cert):
    base = os.path.join('D:/ffb_sksweep', cert)
    res = os.path.join(base, 'results.txt')
    if not os.path.exists(res):
        cen.notes.append('skill: no %s' % res)
        return
    # U4.2: the stars the skill suite hires on the home side (sksweep.py:40-57 reads this table)
    hires = json.loads(read(os.path.join(ROOT, 'data', 'teams_skills', 'star_hires.json')))
    for line in open(res, encoding='utf-8', errors='replace'):
        if not cert_tally.SKILL_GREEN.search(line):
            continue
        ed, squad = line.split()[:2]
        idx = index_seeds(os.path.join(base, 'root_%s_%s' % (ed, squad)))
        star = (hires.get(ed) or {}).get(squad.split('@')[0])
        for s in seeds_of(line):
            if s in idx:
                cen.games[ed]['skill'] += 1
                engine_game(cen, ed, idx[s])
                if star:
                    cen.add(ed, 'star_skill', star)
            else:
                cen.notes.append('skill %s %s: seed %d not on disk' % (ed, squad, s))


def options_suite(cen, cert):
    base = os.path.join('D:/ffb_options', cert)
    summ = os.path.join(base, 'summary.txt')
    if not os.path.exists(summ):
        cen.notes.append('options: no %s' % summ)
        return
    for line in open(summ, encoding='utf-8', errors='replace'):
        if 'PARITY:' not in line or not cert_tally.strict(line, None, False):
            continue
        m = re.match(r'(\S+) (bb20\d\d) (\S+): ', line)
        if not m:
            continue
        tag, ed = m.group(1), m.group(2)
        stem = tag.replace('=', '_').replace('+', '_') if '=' in tag else tag.replace('+', '_')
        cell = os.path.join(base, '%s_%s' % (stem, ed))
        if not os.path.isdir(cell):
            cen.notes.append('options: green cell %s has no directory %s' % (tag, cell))
            continue
        idx = index_seeds(cell)
        for s in seeds_of(line):
            if s in idx:
                cen.games[ed]['options'] += 1
                engine_game(cen, ed, idx[s])
            else:
                cen.notes.append('options %s %s: seed %d not on disk' % (tag, ed, s))


def star_suite(cen, cert, suite_root):
    files = sorted(glob.glob(os.path.join(suite_root, 'starjobs_' + cert, 'scratch', 'sweep_w*.log')))
    if not files:
        cen.notes.append('star suite: no sweep logs under %s' % suite_root)
    for f in files:
        for line in open(f, encoding='utf-8', errors='replace'):
            if 'PARITY:' not in line or not cert_tally.GREEN.search(line):
                continue
            m = re.search(r' (bb20\d\d) .*?\[([^\]|]+)\|([^\]]+)\]', line)
            g = cert_tally.GAMES.search(line)
            if not m or not g:
                continue
            ed, n = m.group(1), int(g.group(2))
            cen.games[ed]['star-suite'] += n
            for s in (m.group(2), m.group(3)):
                cen.add(ed, 'star_suite', s, n)


def tape_edition(init):
    for o in init['game'].get('gameOptions', {}).get('gameOptionArray', []):
        if o.get('gameOptionId') == 'rulesVersion':
            return o.get('gameOptionValue', '').lower()
    return None


def tape(cen, d, src, stars, prayers):
    try:
        init = json.loads(read(os.path.join(d, 'init.json')))
    except (OSError, ValueError):
        cen.notes.append('%s: %s has no readable init.json' % (src, d))
        return
    ed = tape_edition(init)
    if ed not in EDITIONS:
        cen.notes.append('%s: %s edition %r' % (src, d, ed))
        return
    cen.games[ed][src] += 1
    g = init['game']
    star_ids, by_name = stars[ed]
    prayer_by_name = {norm(p['name']): p['id'] for p in prayers[ed]}
    positions = {}

    def held(iset):
        for i in (iset or {}).get('inducementArray', []):
            if i.get('value', 0) > 0:
                cen.add(ed, 'ind_held', i['inducementType'])
        for p in (iset or {}).get('prayers', []):
            cen.add(ed, 'prayer_tape', prayer_by_name.get(norm(p), 'unmapped:' + p))

    def star(name):
        sid = by_name.get(norm(name))
        cen.add(ed, 'star_tape', sid or 'unmapped:' + name)

    for side in ('turnDataHome', 'turnDataAway'):
        held((g.get(side) or {}).get('inducementSet'))
    for side in ('teamHome', 'teamAway'):
        team = g.get(side) or {}
        for pos in ((team.get('roster') or {}).get('positionArray') or []):
            positions[str(pos.get('positionId'))] = pos.get('positionName') or pos.get('name') or ''
        for pl in team.get('playerArray', []):
            if pl.get('playerType') == 'Star':
                star(pl.get('playerName', ''))
    with open(os.path.join(d, 'commands.jsonl'), encoding='utf-8', errors='replace') as f:
        for line in f:
            if not line.strip():
                continue
            cmd = json.loads(line).get('cmd') or {}
            cid = cmd.get('netCommandId')
            if not cid:
                continue
            cen.add(ed, 'command', cid)
            if cid == 'clientBuyInducements':
                held(cmd.get('inducementSet'))
                for pid in cmd.get('starPlayerPositionIds') or []:
                    star(positions.get(str(pid), 'position ' + str(pid)))
            elif cid == 'clientUseInducement' and cmd.get('inducementType'):
                cen.add(ed, 'ind_used', cmd['inducementType'])
            elif cid == 'clientWizardSpell':
                cen.add(ed, 'ind_used', 'wizard')
    dt = os.path.join(d, 'dice.tape')
    if os.path.exists(dt):
        with open(dt, encoding='utf-8', errors='replace') as f:
            for line in f:
                p = line.split()
                if len(p) == 2:
                    cen.add(ed, 'die', 'd' + p[0])


def tapes(cen, args, stars, prayers):
    # replay suite: green = both replays OK in tapes.log (replay_suite.tape_results)
    log = os.path.join(args.replay_suite, 'tapes.log')
    if os.path.exists(log):
        for rid, v in sorted(replay_suite.tape_results(log).items()):
            if v.get('java') == 'OK' and v.get('rust') == 'OK':
                tape(cen, os.path.join(args.replay_suite, rid), 'tape-replay-suite', stars, prayers)
    else:
        cen.notes.append('replay suite: no %s' % log)
    # bb2016 tapes: green = an OK line in the verdicts file naming the tape directory
    if os.path.exists(args.bb2016_verdicts):
        for line in open(args.bb2016_verdicts, encoding='utf-8', errors='replace'):
            m = re.match(r'OK (\S+) ', line)
            if m:
                d = os.path.join(args.bb2016_tapes, os.path.basename(m.group(1).rstrip('/\\')))
                if os.path.isdir(d):
                    tape(cen, d, 'tape-bb2016', stars, prayers)
    else:
        cen.notes.append('bb2016 tapes: no %s' % args.bb2016_verdicts)
    # BC set: green = `bc GREEN ... seed=N`
    bc = os.path.join('D:/ffb_bcset', args.bc_set)
    ver = os.path.join(bc, 'verdicts.txt')
    if os.path.exists(ver):
        for line in open(ver, encoding='utf-8', errors='replace'):
            m = re.search(r'seed=(\d+)', line)
            if cert_tally.BC_GREEN.search(line) and m:
                for d in sorted(glob.glob(os.path.join(bc, 'games', 's' + m.group(1), 'tape', '*'))):
                    if os.path.isdir(d):
                        tape(cen, d, 'tape-bc', stars, prayers)
    else:
        cen.notes.append('BC set: no %s' % ver)


# ── output ─────────────────────────────────────────────────────────────────────────────────────

def fmt(counter, keys=None):
    items = sorted(counter.items(), key=lambda kv: (-kv[1], kv[0])) if keys is None else [(k, counter[k]) for k in keys]
    return ', '.join('%s %d' % kv for kv in items) if items else 'none'


def main():
    ap = argparse.ArgumentParser(description=__doc__.split('\n')[0])
    ap.add_argument('cert')
    ap.add_argument('--replay-suite', default='D:/ffb_scratch/replay_suite_d22b')
    ap.add_argument('--bb2016-tapes', default='D:/ffb_scratch/bb2016_92h')
    ap.add_argument('--bb2016-verdicts', default='D:/ffb_scratch/u33_tapes/all92h.txt')
    ap.add_argument('--bc-set', default='bc8')
    ap.add_argument('--suite-root', default=None,
                    help='directory holding <suite>_<cert>/ (default: the checkout root cert_tally uses, '
                         'else C:/Users/Admin/niels/ffb-rust)')
    ap.add_argument('--out', default=os.path.join(ROOT, 'docs', 'CENSUS.md'))
    ap.add_argument('--json', default=None)
    a = ap.parse_args()
    a.json = a.json or 'D:/ffb_scratch/census_%s.json' % a.cert
    if a.suite_root is None:
        for cand in (REPO, 'C:/Users/Admin/niels/ffb-rust'):
            if os.path.isdir(os.path.join(cand, 'starjobs_' + a.cert)):
                a.suite_root = cand
                break
        else:
            a.suite_root = REPO
    t0 = time.time()

    dispatch = dispatch_tables()
    all_steps = step_ids()
    step_by_norm = {norm(s): s for s in all_steps}
    java_reg, unannotated = java_step_registry()
    java_steps = {e: {java_to_rust_step(j, step_by_norm) or 'unmapped:' + j: srcs for j, srcs in java_reg[e].items()}
                  for e in EDITIONS}
    reports, all_reports = report_tables()
    rolls = roll_events()
    roll_eds = roll_event_editions(rolls, reports, all_reports, java_steps)
    dialogs = java_ids(os.path.join('dialog', 'DialogId.java'))
    commands = [c for c in java_ids(os.path.join('net', 'NetCommandId.java'))
                if c.startswith('client') or c in ('targetSelected', 'blitzTargetSelected')]
    game_commands = [c for c in commands if c not in SESSION_COMMANDS]
    inducements = inducement_tables()
    prayers = prayer_tables()
    stars = star_tables()

    cen = Census()
    if unannotated:   # Scanner.java:164-166 throws on these; none expected
        cen.notes.append('Java step classes with a getId but no @RulesCollection: %s' % ', '.join(unannotated))
    timing = {}
    for label, fn in (('views', lambda: views(cen, a.cert)), ('skill', lambda: skill_suite(cen, a.cert)),
                      ('options', lambda: options_suite(cen, a.cert)),
                      ('star suite', lambda: star_suite(cen, a.cert, a.suite_root)),
                      ('tapes', lambda: tapes(cen, a, stars, prayers))):
        t = time.time()
        fn()
        timing[label] = round(time.time() - t, 1)

    # Java stack names (lower case) onto StepIds
    for ed in EDITIONS:
        js = Counter()
        for k, v in cen.c[ed]['step_java_stack'].items():
            js[step_by_norm.get(norm(k), 'unmapped:' + k)] += v
        cen.c[ed]['step_java_stack'] = js

    out = {'cert': a.cert, 'generated': time.strftime('%Y-%m-%d %H:%M'), 'timing_s': timing,
           'notes': cen.notes, 'editions': {}}
    L = ['# Census (%s)' % a.cert, '',
         'UPSTREAM_BACKLOG U4.1. Generated by `python -I scripts/census.py %s` (%s); machine-readable copy'
         % (a.cert, out['generated']),
         '`%s`. Counts of what green runs kept on disk; nothing was played for it. Counts, not' % a.json,
         'verdicts: `docs/NEVER_REACHED.md` classifies every zero (U4.2).', '',
         '## Evidence', '',
         '| Source | Where | Green filter | What it kept |', '|---|---|---|---|',
         '| views | `D:/ffb_view_%s_{%s}` | `OK` line in summary.txt | one `<job>.coverage.json` per game: '
         'Rust StepIds run, report ids (Java, Rust), GameEvent kinds, prayers. The mirror / cross / star '
         'sweeps themselves keep only verdict logs, so the views are their per-game record |' % (a.cert, ','.join(VIEW_SUFFIXES)),
         '| skill | `D:/ffb_sksweep/%s` | results.txt `parity=n/n reports=n/n rc=0`, that line\'s seeds | per seed '
         'Java / Rust decision logs (Java step stack at each logged decision), report JSONL both engines, Rust events |' % a.cert,
         '| options | `D:/ffb_options/%s` | summary.txt line passing `cert_tally.strict`, its seeds | as skill |' % a.cert,
         '| star suite | `%s/starjobs_%s/scratch/sweep_w*.log` | `cert_tally.GREEN` | the two stars each gate fielded |'
         % (a.suite_root.replace('\\', '/'), a.cert),
         '| replay-suite tapes | `%s/<id>/` | Java and Rust `OK` in tapes.log | client commands, dice (sides), '
         'game at the tape start (inducements, prayers, hired stars) |' % a.replay_suite,
         '| bb2016 tapes | `%s/<id>/` | `OK` line in `%s` (Rust tape_replay; Java recorded the tape) | as above |'
         % (a.bb2016_tapes, a.bb2016_verdicts),
         '| BC tapes | `D:/ffb_bcset/%s/games/s<seed>/tape/*/` | `bc GREEN` verdict | as above, plus the '
         'pregame (clientBuyInducements) |' % a.bc_set, '',
         '**Columns without an evidence source:** dialogs (per prompt / dialog id): every logged decision '
         'records `dialog: None` (decisions are logged at activations), no run counts prompts, and the '
         'per-prompt counter R1.1 left open is still not built; the dialog ids are listed below as '
         '*unmeasured*, not as zeros. Client commands for bb2020 (no bb2020 tapes yet, U3.2). Steps, '
         'reports and dice events have no tape source (the tapes keep commands and dice, not what the '
         'engines did with them). Inducement kinds in the engine suites (the purchase reports carry counts '
         'only, and every one on disk is 0). Steps run in the skill and options suites: those keep only '
         'the Java stack at each logged decision, so a step that never sits under a decision (a kick-off '
         'step, say) is not seen there even when it runs.', '',
         'Games counted per edition and source:', '']
    srcs = sorted({s for ed in EDITIONS for s in cen.games[ed]})
    L += ['| Edition | ' + ' | '.join(srcs) + ' |', '|---|' + '---:|' * len(srcs)]
    for ed in EDITIONS:
        L.append('| %s | ' % ed + ' | '.join(str(cen.games[ed][s]) for s in srcs) + ' |')
    L.append('')

    zeros_all = {}
    for ed in EDITIONS:
        c = cen.c[ed]
        e = {'games': dict(cen.games[ed])}
        zeros = {}
        L += ['## %s' % ed, '']

        # step ids: the denominator is what Java's StepFactory registers for the edition
        den = sorted(java_steps[ed])
        ran = c['step_rust']
        stack = c['step_java_stack']
        zero = [s for s in den if ran[s] == 0 and stack[s] == 0]
        only_stack = [s for s in den if ran[s] == 0 and stack[s] > 0]
        not_in_ed = sorted(set(dispatch[ed]) - set(den))
        outside = sorted(k for k in set(ran) | set(stack) if k not in den)
        zeros['step_ids'] = zero
        e['step_ids'] = {'denominator': den, 'java_classes': java_steps[ed], 'rust_ran': dict(ran),
                         'java_stack': dict(stack), 'zero': zero, 'only_on_java_stack': only_stack,
                         'not_in_edition': not_in_ed, 'seen_outside_java_registry': outside,
                         'rust_dispatch_table': dispatch[ed],
                         'evidence': 'views step_ids_rust; skill/options java.jsonl stack'}
        L += ['### Step ids: %d of %d Java registers reached, %d zero'
              % (len(den) - len(zero), len(den), len(zero)), '',
              'Denominator: the StepIds Java\'s StepFactory registers for %s (StepFactory.java:93-118: every '
              'non-abstract IStep class whose @RulesCollection is %s or COMMON, Scanner.java:145-169; read from '
              'ffb-server sources by `java_step_registry`), plus a step a registered class pushes by `new` '
              'past the factory. Evidence: Rust driver run counts (views) and the '
              'Java step stack at logged decisions (skill, options; a step on the stack was pushed, not '
              'necessarily run).' % (ed, ed.upper()), '',
              '**Zero (%d of %d):** %s' % (len(zero), len(den), ', '.join(zero) or 'none'), '',
              '**Not in this edition (%d):** StepIds Rust\'s `make_step_for(_, %s)` builds but Java registers '
              'no class for in %s (a zero here is not a zero): %s' % (len(not_in_ed), ed, ed, ', '.join(not_in_ed) or 'none'), '']
        if only_stack:
            L += ['On the Java stack only, never in a Rust run count (views): %s' % ', '.join(only_stack), '']
        if outside:
            L += ['Seen but not in the Java denominator for %s (Rust-only StepId or NoOp fallback): %s'
                  % (ed, ', '.join('%s %d/%d' % (k, ran[k], stack[k]) for k in outside)), '']
        L += ['Rust run counts (views): %s' % fmt(Counter({s: ran[s] for s in den if ran[s]})), '',
              'Java stack at decisions (skill, options): %s' % fmt(Counter({s: stack[s] for s in den if stack[s]})), '']

        # report kinds
        den = reports[ed]
        rj, rr = c['report_java'], c['report_rust']
        zero = [r for r in den if rj[r] == 0 and rr[r] == 0]
        differ = [r for r in den if (rj[r] == 0) != (rr[r] == 0)]
        outside = sorted(k for k in set(rj) | set(rr) if k not in den)
        zeros['report_kinds'] = zero
        e['report_kinds'] = {'denominator': den, 'java': dict(rj), 'rust': dict(rr), 'zero': zero,
                             'one_engine_only': differ, 'outside_table': outside,
                             'evidence': 'views report_kinds_java/_rust; skill/options *_reports.jsonl'}
        L += ['### Report kinds: %d of %d registered reached, %d zero' % (len(den) - len(zero), len(den), len(zero)), '',
              'Denominator: report_factory_table.rs (Java ReportFactory for %s; %d report ids in all). '
              'Evidence: views, skill, options; counts are Java / Rust.' % (ed, len(all_reports)), '',
              '**Zero (%d of %d):** %s' % (len(zero), len(den), ', '.join(zero) or 'none'), '']
        if differ:
            L += ['Reached by one engine only: %s' % ', '.join('%s %d/%d' % (r, rj[r], rr[r]) for r in differ), '']
        if outside:
            L += ['Produced but not registered for %s: %s' % (ed, ', '.join('%s %d/%d' % (r, rj[r], rr[r]) for r in outside)), '']
        L += ['Counts: %s' % ', '.join('%s %d/%d' % (r, rj[r], rr[r]) for r in den if rj[r] or rr[r]), '']

        # dice kinds
        ev = c['event']
        den = [r for r in rolls if roll_eds[r][0] is None or ed in roll_eds[r][0] or ev[r]]
        not_in_ed = [r for r in rolls if r not in den]
        untabled = [r for r in den if roll_eds[r][0] is None]
        zero = [r for r in den if ev[r] == 0]
        dice = c['die']
        zeros['dice_roll_events'] = zero
        e['dice_kinds'] = {'roll_events': {'denominator': den, 'counts': {r: ev[r] for r in rolls if ev[r]},
                                           'zero': zero, 'not_in_edition': not_in_ed, 'no_edition_table': untabled,
                                           'tied_to': {r: roll_eds[r][1] for r in rolls},
                                           'evidence': 'views event_type_counts; skill/options rust_events'},
                           'die_sizes_tapes': dict(dice), 'evidence_die_sizes': 'tapes dice.tape'}
        L += ['### Dice kinds', '',
              '(a) Roll events, GameEvent kinds named `...Roll` (%d in game_event.rs, which has no edition '
              'table). Denominator for %s: the events whose Java report (same name, with or without `Roll`) or '
              'Java step (name without `Roll`) is registered for %s, the events with neither (every edition: %s), '
              'and any event seen in %s. Evidence: views, skill, options.'
              % (len(rolls), ed, ed, ', '.join(untabled) or 'none', ed), '',
              '**Zero (%d of %d):** %s' % (len(zero), len(den), ', '.join(zero) or 'none'), '',
              '**Not in this edition (%d):** %s' % (len(not_in_ed), ', '.join(
                  '%s (%s)' % (r, ', '.join(roll_eds[r][1])) for r in not_in_ed) or 'none'), '',
              'Counts: %s' % fmt(Counter({r: ev[r] for r in rolls if ev[r]})), '',
              '(b) Die sizes served on the green tapes: %s' % (fmt(dice) if dice else 'no tape evidence for %s' % ed), '']

        # dialogs
        e['dialogs'] = {'denominator': dialogs, 'counts': None, 'evidence': None,
                        'note': 'no evidence source: decisions are logged at activations (dialog None); '
                                'no per-prompt counter exists'}
        L += ['### Dialogs: no evidence source', '',
              'Unmeasured (%d DialogId values, DialogId.java): %s' % (len(dialogs), ', '.join(dialogs)), '']

        # client commands
        cmd = c['command']
        has_tapes = any(s.startswith('tape') for s in cen.games[ed])
        e['client_commands'] = {'denominator': game_commands, 'session_ui_commands': sorted(SESSION_COMMANDS),
                                'counts': dict(cmd), 'evidence': 'tapes commands.jsonl' if has_tapes else None}
        if has_tapes:
            zero = [x for x in game_commands if cmd[x] == 0]
            zeros['client_commands'] = zero
            e['client_commands']['zero'] = zero
            L += ['### Client commands: %d of %d game commands on the tapes, %d zero'
                  % (len(game_commands) - len(zero), len(game_commands), len(zero)), '',
                  'Denominator: NetCommandId.java client commands that reach a game (%d session / UI ones '
                  'left out: %s). Evidence: the green tapes.' % (len(SESSION_COMMANDS), ', '.join(sorted(SESSION_COMMANDS))), '',
                  '**Zero (%d of %d):** %s' % (len(zero), len(game_commands), ', '.join(zero) or 'none'), '',
                  'Counts: %s' % fmt(cmd), '']
        else:
            L += ['### Client commands: no evidence source for %s (no green %s tapes)' % (ed, ed), '',
                  'Unmeasured: %s' % ', '.join(game_commands), '']

        # inducements
        den = inducements[ed]
        held, used, eng = c['ind_held'], c['ind_used'], c['ind_engine']
        zero = [i for i in den if held[i] == 0 and used[i] == 0]
        zeros['inducements'] = zero if has_tapes else None
        e['inducements'] = {'denominator': den, 'held_on_tapes': dict(held), 'used_on_tapes': dict(used),
                            'engine_suites': dict(eng), 'zero': zero if has_tapes else None,
                            'evidence': 'tapes (init inducementSet, clientBuyInducements, clientUseInducement, '
                                        'clientWizardSpell); engine suites: purchase-report counts only'}
        L += ['### Inducements', '',
              'Denominator: the %s InducementCollection (%d). Evidence: the green tapes (held at the start or '
              'bought: init.json / clientBuyInducements; used: clientUseInducement, clientWizardSpell). The '
              'engine suites\' purchase reports name no kind; games with any inducement bought there: %d.'
              % (ed, len(den), sum(eng.values())), '']
        if has_tapes:
            L += ['**Zero (%d of %d):** %s' % (len(zero), len(den), ', '.join(zero) or 'none'), '',
                  'Held: %s' % fmt(held), '', 'Used: %s' % fmt(used), '']
        else:
            L += ['No tape evidence for %s: all %d unmeasured (%s).' % (ed, len(den), ', '.join(den)), '']

        # prayers
        den = [p['id'] for p in prayers[ed]]
        pr, pt = c['prayer'], c['prayer_tape']
        zero = [p for p in den if pr[p] == 0 and pt[p] == 0]
        zeros['prayers'] = zero
        e['prayers'] = {'denominator': den, 'engine': dict(pr), 'tapes_held': dict(pt), 'zero': zero,
                        'evidence': 'views prayer_rolls; skill/options prayerRoll events; tapes inducementSet prayers'}
        if den:
            L += ['### Prayers: %d of %d reached, %d zero' % (len(den) - len(zero), len(den), len(zero)), '',
                  'Denominator: data/prayers/%s_prayers.json. Evidence: prayer rolls in views, skill, options; '
                  'prayers in force at a green tape\'s start.' % ed, '',
                  '**Zero (%d of %d):** %s' % (len(zero), len(den), ', '.join(zero) or 'none'), '',
                  'Rolled (engine suites): %s' % fmt(pr), '', 'In force on tapes: %s' % fmt(pt), '']
        else:
            L += ['### Prayers: none in %s (no prayer table)' % ed, '']
            if pr or pt:
                L += ['Seen anyway: %s %s' % (fmt(pr), fmt(pt)), '']

        # stars
        den, _ = stars[ed]
        ss, sv, st, sk = c['star_suite'], c['star_view'], c['star_tape'], c['star_skill']
        zero = [s for s in den if ss[s] == 0 and sv[s] == 0 and st[s] == 0 and sk[s] == 0]
        outside = sorted(k for k in set(ss) | set(sv) | set(st) | set(sk) if k not in den)
        zeros['stars'] = zero
        e['stars'] = {'denominator': den, 'star_suite_games': dict(ss), 'star_view_games': dict(sv),
                      'tape_games': dict(st), 'skill_suite_games': dict(sk), 'zero': zero, 'outside_catalog': outside,
                      'evidence': 'star suite sweep logs; star views; tapes; skill-suite hires (star_hires.json)'}
        L += ['### Stars: %d of %d fielded, %d zero' % (len(den) - len(zero), len(den), len(zero)), '',
              'Denominator: data/star_players/%s.json. Evidence: star suite gates (games), star views, green '
              'tapes (hired Star players by name), green skill-suite games of a squad that hires a star '
              '(data/teams_skills/star_hires.json).' % ed, '',
              '**Zero (%d of %d):** %s' % (len(zero), len(den), ', '.join(zero) or 'none'), '']
        if outside:
            L += ['Not in the catalog: %s' % ', '.join(outside), '']
        L += ['Games (suite / view / tapes / skill): %s' % ', '.join(
            '%s %d/%d/%d/%d' % (s[len('star.'):], ss[s], sv[s], st[s], sk[s])
            for s in den if ss[s] or sv[s] or st[s] or sk[s]), '']
        out['editions'][ed] = e
        zeros_all[ed] = zeros

    if cen.notes:
        L += ['## Notes', ''] + ['- %s' % n for n in cen.notes[:200]] + ['']
    L += ['Run time: %s (total %.0f s).' % (', '.join('%s %.0f s' % kv for kv in timing.items()), time.time() - t0)]
    out['zeros'] = zeros_all
    out['timing_s']['total'] = round(time.time() - t0, 1)
    with open(a.out, 'w', encoding='utf-8', newline='\n') as f:
        f.write('\n'.join(L) + '\n')
    os.makedirs(os.path.dirname(a.json), exist_ok=True)
    with open(a.json, 'w', encoding='utf-8') as f:
        json.dump(out, f, indent=1, sort_keys=True)
    print('wrote %s and %s in %.0f s' % (a.out, a.json, time.time() - t0))
    for ed in EDITIONS:
        print(ed, ', '.join('%s %s' % (k, 'n/a' if v is None else len(v)) for k, v in zeros_all[ed].items()),
              'games', dict(cen.games[ed]))
    return 0


if __name__ == '__main__':
    sys.exit(main())
