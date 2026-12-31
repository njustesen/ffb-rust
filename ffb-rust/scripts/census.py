"""UPSTREAM_BACKLOG U4.1: one census over all parity evidence on disk, per edition.

    python -I scripts/census.py cert27 [--replay-suite DIR] [--bb2016-tapes DIR] [--bb2016-verdicts FILE]
                                       [--bb2020-verdicts F1,F2] [--views-cert CERT]
                                       [--bc-set NAME] [--suite-root DIR] [--out docs/CENSUS.md]
                                       [--json D:/ffb_scratch/census_<cert>.json]
                                       [--revision head|base] [--head-src D:/ffb_scratch/u14_head]

--revision base (default) reads the denominators as described below: the 3.2.0 Java sources in
ffb-java/ and the tables the engine loads. --revision head (a cert run with FFB_SERVER_REVISION set)
reads every Java-source denominator from the head checkout --head-src (read only): the StepFactory
registry, the dialog sites, DialogId and NetCommandId; and derives from the same sources the lists
that otherwise come from a Rust table or a data file: report kinds (java_report_tables, not
report_factory_table.rs), inducements (java_inducement_tables, not the Rust InducementCollection)
and prayers (java_prayer_tables: the edition's Prayers.java, not data/prayers). No file the engine
loads is changed. Stars stay data/star_players (Java has no star list in its sources).

Counts what green runs kept on disk; plays nothing. The evidence and what each kept:

  views    D:/ffb_view_<cert>_{mirror0,mirror1.0,mirror1e6,cross,star}: one `<job>.coverage.json`
           per game (ffb-parity FFB_COVERAGE_JSON), the only source of Rust step run counts.
           Green = an `OK` line in the root's summary.txt (cert_tally.VIEW_GREEN). A cert that ran
           no view suite (cert27) takes the step counts alone from the newest earlier cert with all
           five roots (--views-cert).
  game     the mirror, bias, cross and star suites' per-game logs: D:/ffb_star/{mirror,bias,cross}_<cert>
           and D:/ffb_star/<cert> (star), files as skill. Green = the seeds of a cert_tally.strict
           line in <suite-root>/<suite>_<cert>/scratch/sweep_w*.log (seeds are unique per run).
  skill    D:/ffb_sksweep/<cert>/root_<ed>_<squad>/...: per seed `seed_N_{java,rust}.jsonl`,
           `_java_reports.jsonl`, `_rust_reports.jsonl`, `_rust_events.jsonl`. Green = a
           results.txt line matching cert_tally.SKILL_GREEN; only that line's seeds are read.
  options  D:/ffb_options/<cert>/<option>_<value>_<ed>/...: same files as skill. Green = a
           summary.txt line cert_tally.strict accepts; only that line's seeds are read.
  star     <suite-root>/starjobs_<cert>/scratch/sweep_w*.log verdict lines `[star.A|star.B]`
           (cert_tally.GREEN): the stars each green gate fielded.
  tapes    the replay suite (D:/ffb_replay_suite/<cert>/<id>/, green = both `java` and `rust` OK in
           tapes.log, as replay_suite.tape_results reads it), the bb2016 92 and the bb2020 300
           (U3.2 set bb2020_u31) tapes (green = an `OK` line in a verdicts file: Rust tape_replay;
           Java recorded them; a replay already in the replay suite is not counted twice) and the BC set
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
  dialogs        the U6.2 `decision` lines (`{"i":N,"type":"decision","dialog":"<DialogId name>",...}`,
                 ParityRunner.observeDialog, from cert25 on) in the green games' seed_N_java.jsonl.
                 Denominator: the DialogIds the Java server builds a parameter for in the edition
                 (dialog_registry: `new Dialog<X>Parameter(` sites in ffb-server by @RulesCollection).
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


_SERVER_FILES = []


def java_server_files():
    """(path, path relative to the server package, source, source with comments / strings blanked) of
    every ffb-server .java file; read once."""
    if not _SERVER_FILES:
        for dp, _, fns in os.walk(JAVA_SERVER):
            for fn in sorted(fns):
                if fn.endswith('.java'):
                    path = os.path.join(dp, fn)
                    raw = read(path)
                    rel = os.path.relpath(path, JAVA_SERVER).replace('\\', '/').replace('com/fumbbl/ffb/server/', '')
                    _SERVER_FILES.append((path, rel, raw, _strip_java(raw)))
    return _SERVER_FILES


def java_decls(raw, t, rel):
    """The class declarations of one file: name, abstract, extends, the Rules values of its
    @RulesCollection(s) ([] without one), body span, line."""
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
    return decls


def dialog_registry():
    """U4.1: the DialogIds the Java server can raise per edition.

    A dialog reaches a game only as an IDialogParameter the server builds (`new Dialog<X>Parameter(`
    in ffb-server; UtilServerDialog.showDialog sets it on the game, ParityRunner.observeDialog logs
    `getId().getName()`). Each parameter class names its DialogId in `getId() { return DialogId.X; }`
    (ffb-common/.../dialog/). The edition of a construction site is the @RulesCollection of the
    innermost enclosing server class that has one (Scanner.java:145-169, as for steps); a site in a
    class with none (a handler, a util) counts for every edition. Client-only ids (about, keyBindings,
    ...) are never built by the server and so are not in any edition.
    Returns ({edition: {dialog name: [site, ...]}}, {DialogId name: CONST}, [unresolved parameter classes])."""
    did = read(os.path.join(JAVA_COMMON, 'dialog', 'DialogId.java'))
    const_to_name = dict(re.findall(r'\b([A-Z][A-Z_0-9]+)\(\s*"(\w+)"', did))
    param_id = {}
    for dp, _, fns in os.walk(os.path.join(JAVA_COMMON, 'dialog')):
        for fn in fns:
            if fn.endswith('Parameter.java'):
                t = _strip_java(read(os.path.join(dp, fn)))
                g = re.search(r'DialogId\s+getId\s*\(\s*\)\s*\{\s*return\s+DialogId\.(\w+)\s*;', t)
                if g:
                    param_id[fn[:-5]] = const_to_name.get(g.group(1), g.group(1))
    reg = {e: defaultdict(list) for e in EDITIONS}
    unresolved = set()
    for path, rel, raw, t in java_server_files():
        news = list(re.finditer(r'new\s+(Dialog\w+Parameter)\s*\(', t))
        if not news:
            continue
        decls = java_decls(raw, t, rel)
        for g in news:
            name = param_id.get(g.group(1))
            if not name:
                unresolved.add(g.group(1))
                continue
            inner = sorted((d for d in decls if d['start'] <= g.start() <= d['end']), key=lambda d: -d['start'])
            rules = next((d['rules'] for d in inner if d['rules']), [])
            site = '%s:%d' % (rel, raw.count('\n', 0, g.start()) + 1)
            for e in EDITIONS:
                if not rules or 'COMMON' in rules or e.upper() in rules:
                    reg[e][name].append(site)
    return {e: dict(v) for e, v in reg.items()}, const_to_name, sorted(unresolved)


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
    for path, rel, raw, t in java_server_files():
        decls = java_decls(raw, t, rel)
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


def java_report_tables():
    """report_tables() read from the Java sources (JAVA_COMMON/report) instead of the Rust table: what
    ReportFactory registers per edition (scripts/gen_report_factory_table.py's reading: every
    concrete class under report/, its @RulesCollection editions, the ReportId of its getId() or of
    its superclass's). Used for the head oracle, whose report classes the generated Rust table
    (written from ffb-java/, 3.2.0) need not list. Returns as report_tables()."""
    rdir = os.path.join(JAVA_COMMON, 'report')
    const_to_name = dict(re.findall(r'\b([A-Z][A-Z_0-9]+)\(\s*"(\w+)"', read(os.path.join(rdir, 'ReportId.java'))))
    get_id = re.compile(r'getId\(\)\s*\{\s*return\s+ReportId\.(\w+)')
    per = {e: set() for e in EDITIONS}
    for dp, _, fns in os.walk(rdir):
        for fn in sorted(fns):
            if not fn.endswith('.java'):
                continue
            src = read(os.path.join(dp, fn))
            if re.search(r'\babstract\s+class\b', src) or 'interface ' + fn[:-5] in src:
                continue
            rules = [r for g in re.findall(r'@RulesCollection\(([^)]*)\)', src) for r in re.findall(r'Rules\.(\w+)', g)]
            idm = get_id.search(src)
            if not idm:
                ext = re.search(r'extends\s+(?:[\w.]+\.)?(\w+)', src)
                sup = os.path.join(rdir, ext.group(1) + '.java') if ext else ''
                idm = get_id.search(read(sup)) if sup and os.path.exists(sup) else None
            name = const_to_name.get(idm.group(1)) if idm else None
            if not name:
                continue
            for e in EDITIONS:
                if 'COMMON' in rules or e.upper() in rules:
                    per[e].add(name)
    return {e: sorted(v) for e, v in per.items()}, sorted(set(const_to_name.values()) - {'none'})


def java_inducement_tables():
    """inducement_tables() read from the Java sources: the `new InducementType("<id>"` entries of the
    common InducementCollection and of the edition's (ffb-common/.../inducement[/<ed>])."""
    d = os.path.join(JAVA_COMMON, 'inducement')
    rx = re.compile(r'new\s+InducementType\(\s*"(\w+)"')
    base = rx.findall(_strip_keep_strings(read(os.path.join(d, 'InducementCollection.java'))))
    return {e: sorted(set(base) | set(rx.findall(_strip_keep_strings(read(os.path.join(d, e, 'InducementCollection.java'))))))
            for e in EDITIONS}


def java_prayer_tables():
    """prayer_tables() read from the Java sources: the edition's Prayers.java roll table
    (`put(<roll>, Prayer.<ID>)`, ffb-common/.../inducement/<ed>/) with each prayer's name from the
    Prayer enum beside it. An edition without a Prayers.java (bb2016) has none."""
    out = {}
    for e in EDITIONS:
        d = os.path.join(JAVA_COMMON, 'inducement', e)
        if not os.path.exists(os.path.join(d, 'Prayers.java')):
            out[e] = []
            continue
        names = dict(re.findall(r'\b([A-Z][A-Z_0-9]+)\(\s*"([^"]*)"', read(os.path.join(d, 'Prayer.java'))))
        rolls = re.findall(r'put\(\s*(\d+)\s*,\s*Prayer\.(\w+)\s*\)', _strip_keep_strings(read(os.path.join(d, 'Prayers.java'))))
        out[e] = [{'roll': int(r), 'id': p, 'name': names.get(p, p)} for r, p in sorted(rolls, key=lambda x: int(x[0]))]
    return out


def _strip_keep_strings(t):
    """Java comments blanked, string literals kept."""
    return re.sub(r'/\*.*?\*/|//[^\n]*|("(?:\\.|[^"\\\n])*")', lambda m: m.group(1) or '', t, flags=re.S)


def use_java_sources(root):
    """Point every Java-source denominator at another checkout: `root` holds ffb-common/ and
    ffb-server/ (the head oracle: D:/ffb_scratch/u14_head). Read-only."""
    global JAVA_COMMON, JAVA_SERVER
    common = os.path.join(root, 'ffb-common', 'src', 'main', 'java', 'com', 'fumbbl', 'ffb')
    server = os.path.join(root, 'ffb-server', 'src', 'main', 'java')
    for p in (common, server):
        if not os.path.isdir(p):
            sys.exit('census: no Java sources at %s' % p)
    JAVA_COMMON, JAVA_SERVER = common, server
    del _SERVER_FILES[:]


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


def views_complete(cert):
    return all(os.path.exists('D:/ffb_view_%s_%s/summary.txt' % (cert, s)) for s in VIEW_SUFFIXES)


def views_fallback(cert):
    """U4.1: the newest certification before `cert` whose five view roots all have a summary.txt."""
    m = re.match(r'cert(\d+)$', cert)
    for n in range(int(m.group(1)) - 1, 0, -1) if m else ():
        if views_complete('cert%d' % n):
            return 'cert%d' % n
    return None


def views(cen, cert, steps_only=False):
    """steps_only: the views of another certification, read for the Rust step run counts alone (the
    one column with no other per-game source); reports, events and prayers stay this cert's."""
    for suffix in VIEW_SUFFIXES:
        root = 'D:/ffb_view_%s_%s' % (cert, suffix)
        summ = os.path.join(root, 'summary.txt')
        if not os.path.exists(summ):
            cen.notes.append('views %s: no summary.txt, not counted' % root)
            continue
        src = ('steps@%s-view-' % cert if steps_only else 'view-') + suffix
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
            if steps_only:
                continue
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
                if line.startswith('{"i":') and '"type":"decision"' in line[:40]:
                    # U6.2: one line per dialog the game carried (ParityRunner.observeDialog: the
                    # DialogId name, once per step index, id and legal set); green games compare them
                    # with Rust's (ACTIONS), so Java's line stands for both.
                    m = re.search(r'"dialog":"(\w+)"', line)
                    if m:
                        cen.add(ed, 'dialog', m.group(1))
                    continue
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
                # the keys are written sorted ({"home_won":..,"i":..,"type":..}), so the top-level
                # `type` is not first: parse the line (a nested object may carry a `type` too)
                try:
                    ev = json.loads(line)
                except ValueError:
                    continue
                kind = ev.get('type') if isinstance(ev, dict) else None
                if not kind:
                    continue
                cen.add(ed, 'event', kind)
                if kind == 'prayerRoll' and ev.get('prayer_id'):
                    cen.add(ed, 'prayer', ev['prayer_id'])


def index_seeds(root):
    """{seed: {suffix: path}} for every seed_N_* file under root."""
    out = defaultdict(dict)
    for dp, dns, fns in os.walk(root):
        dns[:] = [d for d in dns if d != 'java_server' and not d.startswith('jvm_')]   # roster copies, JVM scratch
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


# U4.1: the game suites keep each game's logs (ffb-parity's --out root per cell) on D:; the verdict
# lines in <suite-root>/<suite>_<cert>/scratch/sweep_w*.log name each cell's seeds, and seeds are
# unique across runs (seed_alloc.py), so a green line's seeds find its games under the suite's root.
# Games per cell a green line may name: mirror / bias / star 2; cross 1 on the fixed seed set
# (scripts/seed_map.py, 2026-12-21), 2 before it. cert40h's census passed 2 for every suite and so
# dropped all 4,012 one-game cross cells.
GAME_SUITES = (('mirror', 'mirror_%s', 'D:/ffb_star/mirror_%s', 2), ('bias', 'bias_%s', 'D:/ffb_star/bias_%s', 2),
               ('cross', 'cross_%s', 'D:/ffb_star/cross_%s', (1, 2)), ('star', 'starjobs_%s', 'D:/ffb_star/%s', 2))


def game_suites(cen, cert, suite_root):
    for label, logdir, root, per_cell in GAME_SUITES:
        logs = sorted(glob.glob(os.path.join(suite_root, logdir % cert, 'scratch', 'sweep_w*.log')) +
                      glob.glob(os.path.join(suite_root, logdir % cert, 'scratch', 'sweep_w*.lost')))
        root = root % cert
        if not logs or not os.path.isdir(root):
            cen.notes.append('%s suite: no verdict logs or no game root (%s)' % (label, root))
            continue
        idx = index_seeds(root)
        src = 'game-' + label
        for f in logs:
            for line in open(f, encoding='utf-8', errors='replace'):
                if 'PARITY:' not in line or not cert_tally.strict(line, per_cell, False):
                    continue
                m = re.search(r' (bb20\d\d) ', line)
                if not m:
                    continue
                ed = m.group(1)
                for s in seeds_of(line):
                    if s in idx:
                        cen.games[ed][src] += 1
                        engine_game(cen, ed, idx[s])
                    else:
                        cen.notes.append('%s suite %s: green seed %d not on disk under %s' % (label, ed, s, root))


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
    # A replay is counted once: the replay suite's tape (followed by the cert's own jar) before the
    # same replay's tape in a set below.
    seen = set()
    for k, suite in enumerate([args.replay_suite] + [s for s in args.extra_replay_suites.split(',')
                                                     if s and os.path.normcase(s) != os.path.normcase(args.replay_suite)]):
        log = os.path.join(suite, 'tapes.log')
        if not os.path.exists(log):
            cen.notes.append('replay suite: no %s' % log)
            continue
        label = 'tape-replay-suite' if k == 0 else 'tape-' + os.path.basename(suite.rstrip('/\\'))
        for rid, v in sorted(replay_suite.tape_results(log).items()):
            if v.get('java') == 'OK' and v.get('rust') == 'OK' and rid not in seen:
                seen.add(rid)
                tape(cen, os.path.join(suite, rid), label, stars, prayers)
    # tape sets: green = an OK line naming the tape directory (Rust tape_replay; Java recorded the
    # tape). The bb2016 92 (U3.3) and the bb2020 300 (U3.2, set bb2020_u31).
    for label, tdir, verdicts in (('tape-bb2016', args.bb2016_tapes, args.bb2016_verdicts),
                                  ('tape-bb2020', None, args.bb2020_verdicts)):
        files = [v for v in verdicts.split(',') if v]
        for vf in files:
            if not os.path.exists(vf):
                cen.notes.append('%s: no %s' % (label, vf))
                continue
            for line in open(vf, encoding='utf-8', errors='replace'):
                m = re.match(r'OK (\S+) ', line)
                if not m:
                    continue
                path = m.group(1).rstrip('/\\')
                rid = re.split(r'[/\\]', path)[-1]
                d = os.path.join(tdir, rid) if tdir else path
                if rid in seen or not os.path.isdir(d):
                    continue
                seen.add(rid)
                tape(cen, d, label, stars, prayers)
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
    ap.add_argument('--replay-suite', default=None,
                    help='the replay suite run (default D:/ffb_replay_suite/<cert> when it exists, '
                         'else D:/ffb_scratch/replay_suite_d22b)')
    ap.add_argument('--extra-replay-suites', default='D:/ffb_scratch/replay_suite_d22b',
                    help='comma-separated earlier replay-suite runs whose green tapes are other replays '
                         '(d22b: the pre-U2.4 sample of 100 bb2025 replays, a different draw); a replay '
                         'already counted is skipped')
    ap.add_argument('--bb2016-tapes', default='D:/ffb_scratch/bb2016_92h')
    ap.add_argument('--bb2016-verdicts', default='D:/ffb_scratch/u33_tapes/all92h.txt')
    ap.add_argument('--bb2020-verdicts',
                    default='D:/ffb_scratch/u32_final_rust.log,D:/ffb_scratch/u41_bb2020_reds_cert27.txt',
                    help='comma-separated verdict files of the bb2020_u31 tapes (`OK <tape dir> ...` lines): '
                         'U3.2\'s final Rust run (295 OK) and the 5 it left red, replayed OK on '
                         'tape_replay-cert27 for U4.1')
    ap.add_argument('--views-cert', default=None,
                    help='certification whose client views give the Rust step run counts (default: the '
                         'cert when its five view roots exist, else the newest earlier one that has them)')
    ap.add_argument('--bc-set', default='bc8')
    ap.add_argument('--suite-root', default=None,
                    help='directory holding <suite>_<cert>/ (default: the runs/ directory cert_tally uses, '
                         'else C:/Users/Admin/niels/ffb-rust/runs)')
    ap.add_argument('--out', default=os.path.join(ROOT, 'docs', 'CENSUS.md'))
    ap.add_argument('--json', default=None)
    ap.add_argument('--revision', choices=('head', 'base'), default='base',
                    help='the oracle the cert ran on. base (default): the denominators as before, from the '
                         '3.2.0 sources in ffb-java/ and the tables the engine loads. head: every Java-source '
                         'denominator (StepFactory registry, dialog sites, DialogId, NetCommandId) from '
                         '--head-src, and the report, inducement and prayer lists from the same sources '
                         'instead of report_factory_table.rs, the Rust InducementCollection and data/prayers')
    ap.add_argument('--head-src', default='D:/ffb_scratch/u14_head',
                    help='the head Java checkout (ffb-common/, ffb-server/; read only), for --revision head')
    a = ap.parse_args()
    head = a.revision == 'head'
    if head:
        use_java_sources(a.head_src)
    a.json = a.json or 'D:/ffb_scratch/census_%s.json' % a.cert
    if a.replay_suite is None:
        own = 'D:/ffb_replay_suite/%s' % a.cert
        a.replay_suite = own if os.path.exists(os.path.join(own, 'tapes.log')) else 'D:/ffb_scratch/replay_suite_d22b'
    if a.views_cert is None:
        a.views_cert = a.cert if views_complete(a.cert) else (views_fallback(a.cert) or a.cert)
    if a.suite_root is None:
        # U9.7: the run folders live in <checkout root>/runs (scripts/run_paths.py)
        import run_paths
        for cand in (run_paths.RUNS, run_paths.runs_of('C:/Users/Admin/niels/ffb-rust')):
            if os.path.isdir(os.path.join(cand, 'starjobs_' + a.cert)):
                a.suite_root = cand
                break
        else:
            a.suite_root = run_paths.RUNS
    t0 = time.time()

    dispatch = dispatch_tables()
    all_steps = step_ids()
    step_by_norm = {norm(s): s for s in all_steps}
    java_reg, unannotated = java_step_registry()
    java_steps = {e: {java_to_rust_step(j, step_by_norm) or 'unmapped:' + j: srcs for j, srcs in java_reg[e].items()}
                  for e in EDITIONS}
    reports, all_reports = java_report_tables() if head else report_tables()
    rolls = roll_events()
    roll_eds = roll_event_editions(rolls, reports, all_reports, java_steps)
    dialogs = java_ids(os.path.join('dialog', 'DialogId.java'))
    dialog_reg, _, dialog_unresolved = dialog_registry()
    commands = [c for c in java_ids(os.path.join('net', 'NetCommandId.java'))
                if c.startswith('client') or c in ('targetSelected', 'blitzTargetSelected')]
    game_commands = [c for c in commands if c not in SESSION_COMMANDS]
    inducements = java_inducement_tables() if head else inducement_tables()
    prayers = java_prayer_tables() if head else prayer_tables()
    stars = star_tables()
    src_java = a.head_src.replace('\\', '/') if head else 'ffb-java/ffb'
    den_report = ('Java ReportFactory read from %s/ffb-common/.../report' % src_java if head
                  else 'report_factory_table.rs (Java ReportFactory')
    den_report += ' for %s; %d report ids in all' + ('' if head else ')')

    cen = Census()
    if unannotated:   # Scanner.java:164-166 throws on these; none expected
        cen.notes.append('Java step classes with a getId but no @RulesCollection: %s' % ', '.join(unannotated))
    timing = {}
    if dialog_unresolved:
        cen.notes.append('dialog parameter classes built by the server with no `getId() { return DialogId.X; }`: %s'
                         % ', '.join(dialog_unresolved))
    if a.views_cert != a.cert:
        cen.notes.append('views: %s kept no client-view roots (D:/ffb_view_%s_*); the Rust step run counts are '
                         '%s\'s green views (steps only)' % (a.cert, a.cert, a.views_cert))
    for label, fn in (('views', lambda: views(cen, a.views_cert, a.views_cert != a.cert)),
                      ('skill', lambda: skill_suite(cen, a.cert)),
                      ('options', lambda: options_suite(cen, a.cert)),
                      ('star suite', lambda: star_suite(cen, a.cert, a.suite_root)),
                      ('game suites', lambda: game_suites(cen, a.cert, a.suite_root)),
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
           'notes': cen.notes, 'editions': {}, 'revision': a.revision, 'denominator_java_sources': src_java}
    L = ['# Census (%s)' % a.cert, '',
         'UPSTREAM_BACKLOG U4.1. Generated by `python -I scripts/census.py %s%s` (%s); machine-readable copy'
         % (a.cert, ' --revision head' if head else '', out['generated']),
         '`%s`. Counts of what green runs kept on disk; nothing was played for it. Counts, not' % a.json,
         'verdicts: `docs/NEVER_REACHED.md` classifies every zero (U4.2).', '',
         ('Denominators: the head oracle\'s Java sources, `%s` (`--revision head`): StepFactory registry, dialog '
          'sites, DialogId, NetCommandId, and the report, inducement and prayer lists read from the same sources '
          '(not from report_factory_table.rs, the Rust InducementCollection or data/prayers).' % src_java) if head else
         'Denominators: the 3.2.0 Java sources in `ffb-java/` and the tables the engine loads (`--revision base`).', '',
         '## Evidence', '',
         '| Source | Where | Green filter | What it kept |', '|---|---|---|---|',
         ('| views | `D:/ffb_view_%s_{%s}` | `OK` line in summary.txt | one `<job>.coverage.json` per game: '
          'Rust StepIds run, report ids (Java, Rust), GameEvent kinds, prayers |' % (a.cert, ','.join(VIEW_SUFFIXES)))
         if a.views_cert == a.cert else
         ('| views (steps only) | `D:/ffb_view_%s_{%s}` | `OK` line in summary.txt | %s ran no client-view suite, so '
          'its Rust step run counts are the newest complete views, %s\'s (same coverage JSON, StepIds only; '
          'every other column is %s\'s own) |' % (a.views_cert, ','.join(VIEW_SUFFIXES), a.cert, a.views_cert, a.cert)),
         '| game suites | `D:/ffb_star/{mirror,bias,cross}_%s`, `D:/ffb_star/%s` (star) | the seeds of a '
         '`cert_tally.strict` line in `<suite>_%s/scratch/sweep_w*.log` | per game as skill (each cell\'s '
         '`--out` root) |' % (a.cert, a.cert, a.cert),
         '| skill | `D:/ffb_sksweep/%s` | results.txt `parity=n/n reports=n/n rc=0`, that line\'s seeds | per seed '
         'Java / Rust decision logs (Java step stack at each logged decision), report JSONL both engines, Rust events |' % a.cert,
         '| options | `D:/ffb_options/%s` | summary.txt line passing `cert_tally.strict`, its seeds | as skill |' % a.cert,
         '| star suite | `%s/starjobs_%s/scratch/sweep_w*.log` | `cert_tally.GREEN` | the two stars each gate fielded |'
         % (a.suite_root.replace('\\', '/'), a.cert),
         '| replay-suite tapes | `%s/<id>/` | Java and Rust `OK` in tapes.log | client commands, dice (sides), '
         'game at the tape start (inducements, prayers, hired stars) |' % a.replay_suite,
         '| earlier replay-suite tapes | `%s` | as above | other replays than the cert\'s suite (recorded on an '
         'earlier pair, both engines OK then) |' % a.extra_replay_suites,
         '| bb2016 tapes | `%s/<id>/` | `OK` line in `%s` (Rust tape_replay; Java recorded the tape) | as above |'
         % (a.bb2016_tapes, a.bb2016_verdicts),
         '| bb2020 tapes (U3.2 `bb2020_u31`) | the directory each verdict line names | `OK` line in `%s` (Rust '
         'tape_replay; Java recorded the tape) | as above |' % '`, `'.join(a.bb2020_verdicts.split(',')),
         '| BC tapes | `%s/games/s<seed>/tape/*/` | `bc GREEN` verdict | as above, plus the '
         'pregame (clientBuyInducements) |' % os.path.join('D:/ffb_bcset', a.bc_set).replace('\\', '/'), '',
         'A replay is counted once: its replay-suite tape before the same id in a tape set. '
         '**Gaps in the evidence:** steps, reports and dice events have no tape source (the tapes keep '
         'commands and dice, not what the engines did with them); a bb2020 tape starts before the '
         'kick-off prayers are rolled, so its prayers are not on the tape either. Inducement kinds in the '
         'engine suites (the purchase reports carry counts only). Steps in the engine suites: their logs '
         'keep only the Java stack at each activation decision (the Select sequence, plus the kick-off '
         'or pass steps under it), so the Rust step run counts come from the client views alone.', '',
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
                         'evidence': 'views step_ids_rust (%s); skill/options/game-suite java.jsonl stack' % a.views_cert}
        L += ['### Step ids: %d of %d Java registers reached, %d zero'
              % (len(den) - len(zero), len(den), len(zero)), '',
              'Denominator: the StepIds Java\'s StepFactory registers for %s (StepFactory.java:93-118: every '
              'non-abstract IStep class whose @RulesCollection is %s or COMMON, Scanner.java:145-169; read from '
              'ffb-server sources by `java_step_registry`), plus a step a registered class pushes by `new` '
              'past the factory. Evidence: Rust driver run counts (%s views) and the '
              'Java step stack at logged decisions (skill, options, game suites; a step on the stack was pushed, not '
              'necessarily run).' % (ed, ed.upper(), a.views_cert), '',
              '**Zero (%d of %d):** %s' % (len(zero), len(den), ', '.join(zero) or 'none'), '',
              '**Not in this edition (%d):** StepIds Rust\'s `make_step_for(_, %s)` builds but Java registers '
              'no class for in %s (a zero here is not a zero): %s' % (len(not_in_ed), ed, ed, ', '.join(not_in_ed) or 'none'), '']
        if only_stack:
            L += ['On the Java stack only, never in a Rust run count (%s views): %s' % (a.views_cert, ', '.join(only_stack)), '']
        if outside:
            L += ['Seen but not in the Java denominator for %s (Rust-only StepId or NoOp fallback): %s'
                  % (ed, ', '.join('%s %d/%d' % (k, ran[k], stack[k]) for k in outside)), '']
        L += ['Rust run counts (%s views): %s' % (a.views_cert, fmt(Counter({s: ran[s] for s in den if ran[s]}))), '',
              'Java stack at decisions (skill, options, game suites): %s' % fmt(Counter({s: stack[s] for s in den if stack[s]})), '']

        # report kinds
        den = reports[ed]
        rj, rr = c['report_java'], c['report_rust']
        zero = [r for r in den if rj[r] == 0 and rr[r] == 0]
        differ = [r for r in den if (rj[r] == 0) != (rr[r] == 0)]
        outside = sorted(k for k in set(rj) | set(rr) if k not in den)
        zeros['report_kinds'] = zero
        e['report_kinds'] = {'denominator': den, 'java': dict(rj), 'rust': dict(rr), 'zero': zero,
                             'one_engine_only': differ, 'outside_table': outside,
                             'evidence': 'views report_kinds_java/_rust; skill/options/game-suite *_reports.jsonl'}
        L += ['### Report kinds: %d of %d registered reached, %d zero' % (len(den) - len(zero), len(den), len(zero)), '',
              'Denominator: ' + den_report % (ed, len(all_reports)) + '. '
              'Evidence: views, skill, options, game suites; counts are Java / Rust.', '',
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
                                           'evidence': 'views event_type_counts; skill/options/game-suite rust_events'},
                           'die_sizes_tapes': dict(dice), 'evidence_die_sizes': 'tapes dice.tape'}
        L += ['### Dice kinds', '',
              '(a) Roll events, GameEvent kinds named `...Roll` (%d in game_event.rs, which has no edition '
              'table). Denominator for %s: the events whose Java report (same name, with or without `Roll`) or '
              'Java step (name without `Roll`) is registered for %s, the events with neither (every edition: %s), '
              'and any event seen in %s. Evidence: views, skill, options, game suites.'
              % (len(rolls), ed, ed, ', '.join(untabled) or 'none', ed), '',
              '**Zero (%d of %d):** %s' % (len(zero), len(den), ', '.join(zero) or 'none'), '',
              '**Not in this edition (%d):** %s' % (len(not_in_ed), ', '.join(
                  '%s (%s)' % (r, ', '.join(roll_eds[r][1])) for r in not_in_ed) or 'none'), '',
              'Counts: %s' % fmt(Counter({r: ev[r] for r in rolls if ev[r]})), '',
              '(b) Die sizes served on the green tapes: %s' % (fmt(dice) if dice else 'no tape evidence for %s' % ed), '']

        # dialogs
        dl = c['dialog']
        den = sorted(dialog_reg[ed])
        zero = [x for x in den if dl[x] == 0]
        outside = sorted(k for k in dl if k not in den)
        never = [x for x in dialogs if not any(x in dialog_reg[e2] for e2 in EDITIONS)]
        zeros['dialogs'] = zero
        e['dialogs'] = {'denominator': den, 'java_sites': dialog_reg[ed], 'counts': dict(dl), 'zero': zero,
                        'seen_outside_denominator': outside, 'never_built_by_server': never,
                        'evidence': 'U6.2 decision lines (seed_N_java.jsonl `"type":"decision"`) of the green '
                                    'skill, options, mirror, bias, cross and star games'}
        L += ['### Dialogs: %d of %d the %s server raises reached, %d zero' % (len(den) - len(zero), len(den), ed, len(zero)), '',
              'Denominator: the DialogIds whose parameter class the Java server builds for %s: every `new '
              'Dialog<X>Parameter(` in ffb-server, the parameter\'s `getId()` DialogId (ffb-common dialog/), '
              'kept when the innermost enclosing class with a @RulesCollection names %s or COMMON, or when '
              'no enclosing class has one (handlers, utils: every edition) (`dialog_registry`). Evidence: the '
              'U6.2 `decision` lines (ParityRunner.observeDialog: one per step index, dialog id and legal '
              'set) of the green engine-suite games; Rust\'s lines are compared with them (ACTIONS).' % (ed, ed.upper()), '',
              '**Zero (%d of %d):** %s' % (len(zero), len(den), ', '.join(zero) or 'none'), '']
        if outside:
            L += ['Seen but not built for %s by the server scan: %s' % (ed, ', '.join('%s %d' % (k, dl[k]) for k in outside)), '']
        L += ['Counts: %s' % fmt(Counter({x: dl[x] for x in den if dl[x]})), '',
              'Never built by the server in any edition (client-only or unused; %d of %d DialogIds): %s'
              % (len(never), len(dialogs), ', '.join(never)), '']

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
                        'evidence': 'views prayer_rolls; skill/options/game-suite prayerRoll events; tapes inducementSet prayers'}
        if den:
            L += ['### Prayers: %d of %d reached, %d zero' % (len(den) - len(zero), len(den), len(zero)), '',
                  'Denominator: %s. Evidence: prayer rolls in views, skill, options, game suites; '
                  'prayers in force at a green tape\'s start.'
                  % ('the roll table of %s/ffb-common/.../inducement/%s/Prayers.java' % (src_java, ed) if head
                     else 'data/prayers/%s_prayers.json' % ed), '',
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
