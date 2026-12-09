"""BACKLOG §P done-check: the unmodified Java client plays whole games on the Rust ffb-server.

Plays N games, each with a fresh `ffb-server` (working dir = the Java `ffb-server` tree, so it
loads `teams/`, `rosters/` and `setups/` exactly as Java standalone does) and two headless Java
clients (`AiMain`, the real Swing client with a hidden window) for coaches Kalimar (home) and
BattleLore (away), cycling through their team pairs.

A game passes when the server logs `GAME FINISHED` and none of these happened:
  - a server panic, an engine panic or an undecodable / undecoded client command,
  - an exception in either Java client,
  - the engine waiting for a decision with no Java dialog set (the client could not answer).
  - a command the engine ignored mid-game (Java's UNHANDLED_COMMAND), except the two kinds Java
    ignores too: a re-sent CLIENT_START_GAME and anything after GAME FINISHED (`java_ignored_commands`).
Reported but allowed: whole-game fallbacks (a model change the diff does not express yet).

Prints DONE when every game passes. Logs go to --out (outside git: they carry coach names).

Usage: python -I scripts/gui_check.py [--games N] [--timeout S] [--out DIR] [--jar JAR] [--exe EXE]
       [--bot NAME | --bots A,B] [--generate-setups [--only-generated]]

--bot seats the server's agent as the away coach (human v agent), --bots plays agent v agent.
--generate-setups (FINISH_BACKLOG R5.10) runs the server from a scratch copy of the Java tree's
teams/ rosters/ setups/ server.ini with a generated legal setup for every team without a saved
one (518 of 541 teams on 12-09), so every team can be played; --only-generated plays those.
"""
import argparse
import glob
import os
import re
import subprocess
import sys
import time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
JAVA_SERVER = os.path.normpath(os.path.join(ROOT, '..', 'ffb-java', 'ffb', 'ffb-server'))
DEFAULT_EXE = os.path.join(ROOT, 'target', 'debug', 'ffb-server.exe')
# R5.6e: the server reads Java's server.ini; this override runs it without its DB, logs and backup.
LOCAL_OVERRIDE = os.path.join(ROOT, 'scripts', 'server_local.override.ini')
DEFAULT_JAR = os.path.normpath(os.path.join(ROOT, '..', 'ffb-java', 'ffb', 'ffb-ai', 'target',
                                            'ffb-ai-jar-with-dependencies.jar'))
PORT = 22227
# The directory the server runs in (teams/, rosters/, setups/, server.ini): the Java tree, or with
# --generate-setups a scratch copy that adds a setup for every team without one (FINISH_BACKLOG
# R5.10; the Java tree's setups/ is Java data and is not touched).
SERVER_ROOT = JAVA_SERVER

# A legal kick-off formation in setup coordinates (the home half, line of scrimmage at x=12, wide
# zones y 0-3 and 11-14): three on the line first, at most two per wide zone.
SETUP_TEMPLATE = [(12, 6), (12, 7), (12, 8), (11, 2), (11, 12), (10, 5), (10, 9), (7, 4), (7, 10), (12, 4), (12, 10)]


def make_server_root(out):
    """A scratch server directory: the Java tree's teams/, rosters/, setups/ and server.ini, plus a
    generated setup (`SETUP_TEMPLATE` over the team's first eleven player numbers) for every team
    without a saved one. Returns the directory and how many setups were generated."""
    import shutil
    root = os.path.join(out, 'server_root')
    if os.path.exists(root):
        shutil.rmtree(root)
    for d in ('teams', 'rosters', 'setups'):
        shutil.copytree(os.path.join(JAVA_SERVER, d), os.path.join(root, d))
    shutil.copy(os.path.join(JAVA_SERVER, 'server.ini'), root)
    with_setup = setup_team_ids(root)
    generated = 0
    for path in sorted(glob.glob(os.path.join(root, 'teams', '*.xml'))):
        with open(path, encoding='utf-8', errors='replace') as f:
            text = f.read()
        i = re.search(r'<team id="([^"]*)"', text)
        if not i or i.group(1) in with_setup:
            continue
        numbers = sorted({int(n) for n in re.findall(r'<player nr="(\d+)"', text)})[:len(SETUP_TEMPLATE)]
        if len(numbers) < 3:
            continue
        players = ''.join(f'  <player nr="{nr}">\n    <coordinate x="{x}" y="{y}" />\n  </player>\n'
                          for nr, (x, y) in zip(numbers, SETUP_TEMPLATE))
        xml = (f'<?xml version="1.0" encoding="UTF-8"?>\n<teamSetup teamId="{i.group(1)}" name="Generated">\n'
               f'{players}</teamSetup>\n')
        with open(os.path.join(root, 'setups', f'setup_generated_{i.group(1)}.xml'), 'w', encoding='utf-8') as f:
            f.write(xml)
        generated += 1
    return root, generated


def setup_team_ids(root=None):
    """Team ids with a saved setup in `setups/*.xml` -- AiMain can only set up by loading one
    (`sendTeamSetupLoad`), so a team without one loops on the setup screen, on the Java server too."""
    ids = set()
    for path in glob.glob(os.path.join(root or SERVER_ROOT, 'setups', '*.xml')):
        with open(path, encoding='utf-8', errors='replace') as f:
            m = re.search(r'teamId="([^"]*)"', f.read())
        if m:
            ids.add(m.group(1))
    return ids


def teams_of(coach):
    """(team id, team name) of every `teams/*.xml` whose <coach> is `coach` and that has a saved
    setup, sorted by id."""
    with_setup = setup_team_ids()
    out = []
    for path in sorted(glob.glob(os.path.join(SERVER_ROOT, 'teams', '*.xml'))):
        with open(path, encoding='utf-8', errors='replace') as f:
            text = f.read()
        c = re.search(r'<coach>([^<]*)</coach>', text)
        i = re.search(r'<team id="([^"]*)"', text)
        n = re.search(r'<name>([^<]*)</name>', text)
        if c and i and n and c.group(1).strip() == coach and i.group(1) in with_setup:
            out.append((i.group(1), n.group(1).strip()))
    return out


def ignored_commands(log):
    """Commands the engine did not take (Java's UNHANDLED_COMMAND), split (BACKLOG §Q4.5) into the
    two kinds Java ignores as well -- a CLIENT_START_GAME the client re-sends once StepInitStartGame
    is gone, and any command after GAME FINISHED (the end-of-game CLIENT_CONFIRMs) -- and the rest,
    which fail the game: a command the client sends mid-game that no step took is a lost decision."""
    java_ignores = other = 0
    finished = False
    if not os.path.exists(log):
        return {'ignored_commands': 0, 'java_ignored_commands': 0}
    with open(log, encoding='utf-8', errors='replace') as f:
        for line in f:
            if 'GAME FINISHED' in line:
                finished = True
            if not re.search(r'unhandled while|engine rejected', line):
                continue
            if finished or re.search(r'StartGame \{[^}]*\} unhandled while', line):
                java_ignores += 1
            else:
                other += 1
    return {'ignored_commands': other, 'java_ignored_commands': java_ignores}


def count(path, pattern):
    if not os.path.exists(path):
        return 0
    rx = re.compile(pattern)
    with open(path, encoding='utf-8', errors='replace') as f:
        return sum(1 for line in f if rx.search(line))


def play(n, home, away, args):
    """One game; returns the verdict dict."""
    tag = f'game{n:02d}'
    log = os.path.join(args.out, f'{tag}_server.log')
    env = dict(os.environ, RUST_LOG='info,ffb_server=debug')
    if args.bot:
        # the away coach is the server's built-in agent (ffb-server `bot.rs`): one Java client only
        env['FFB_BOT'] = f'{away[0]}:{args.bot}'
        env.setdefault('FFB_BOT_DELAY_MS', '0')
    if args.bots:
        # both coaches are built-in agents playing their own game: no Java client at all
        first, second = (args.bots.split(',') + [args.bots])[:2]
        env['FFB_BOT'] = f'{home[0]}:{first},{away[0]}:{second}'
        env['FFB_BOT_GAME'] = 'BotGame'
        env.setdefault('FFB_BOT_DELAY_MS', '0')
    with open(log, 'w') as server_err:
        server = subprocess.Popen([args.exe, f'127.0.0.1:{PORT}', '-override', LOCAL_OVERRIDE], cwd=SERVER_ROOT, stderr=server_err,
                                  stdout=subprocess.DEVNULL, env=env)
    deadline = time.time() + 60
    while time.time() < deadline and count(log, 'listening') == 0:
        time.sleep(0.5)
    clients = []
    coaches = (('Kalimar', home, ['-home']), ('BattleLore', away, []))
    for coach, (team_id, team_name), extra in () if args.bots else coaches[:1] if args.bot else coaches:
        out = open(os.path.join(args.out, f'{tag}_{coach}.log'), 'w')
        err = open(os.path.join(args.out, f'{tag}_{coach}.err'), 'w')
        cmd = ['java', '-cp', args.jar, 'com.fumbbl.ffb.ai.AiMain', '-coach', coach, '-password', 'test',
               '-server', 'localhost', '-port', str(PORT), '-teamId', team_id, '-teamName', team_name] + extra
        # User rule 2026-12-09: no sound unless a video is being recorded (--sound).
        if not args.sound:
            cmd.append('-nosound')
        clients.append((subprocess.Popen(cmd, stdout=out, stderr=err), out, err))
        time.sleep(1)
    start = time.time()
    finished = False
    while time.time() - start < args.timeout:
        time.sleep(2)
        if count(log, 'GAME FINISHED') > 0 or server.poll() is not None:
            finished = count(log, 'GAME FINISHED') > 0
            time.sleep(3)  # let the end-of-game dialogs settle
            break
    for proc, out, err in clients:
        proc.kill()
        out.close()
        err.close()
    server.kill()
    server.wait()
    client_exceptions = sum(count(os.path.join(args.out, f'{tag}_{c}.err'), r'Exception')
                            for c in ('Kalimar', 'BattleLore'))
    result = {
        'game': tag, 'home': home[0], 'away': away[0], 'finished': finished,
        'seconds': round(time.time() - start),
        'panics': count(log, r'panicked|engine panicked'),
        'client_exceptions': client_exceptions,
        'undecoded': count(log, r'decode error|undecodable'),
        'missing_dialogs': count(log, r'P2 worklist'),
        'whole_game_fallbacks': count(log, r'sending the whole game'),
        **ignored_commands(log),
    }
    score = None
    with open(log, encoding='utf-8', errors='replace') as f:
        for line in f:
            if 'GAME FINISHED' in line:
                score = line.split('GAME FINISHED', 1)[1].strip()
                break
    result['score'] = score
    result['pass'] = (finished and result['panics'] == 0 and client_exceptions == 0
                      and result['undecoded'] == 0 and result['missing_dialogs'] == 0
                      and result['ignored_commands'] == 0)
    return result


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--games', type=int, default=5)
    ap.add_argument('--start', type=int, default=0, help='first team-pair index')
    ap.add_argument('--timeout', type=int, default=600)
    ap.add_argument('--out', default=os.path.join('D:' + os.sep, 'ffb_gui_check', time.strftime('%Y%m%d_%H%M%S')))
    ap.add_argument('--jar', default=DEFAULT_JAR)
    ap.add_argument('--exe', default=DEFAULT_EXE)
    ap.add_argument('--bots', default='', help="both coaches are built-in agents, 'home,away' or one name "
                                               "for both (heuristic, random, model); no Java client")
    ap.add_argument('--bot', default='', help="seat the server's built-in agent as the away coach "
                                              "(heuristic, random); only the home Java client is started")
    ap.add_argument('--sound', action='store_true',
                    help='play the clients\' sound (only when recording a video; muted by default)')
    ap.add_argument('--generate-setups', action='store_true',
                    help='run the server from a scratch copy with a generated setup for every team without one')
    ap.add_argument('--only-generated', action='store_true',
                    help='with --generate-setups: play only the teams whose setup was generated')
    args = ap.parse_args()
    os.makedirs(args.out, exist_ok=True)
    global SERVER_ROOT
    saved = setup_team_ids(JAVA_SERVER)
    if args.generate_setups:
        SERVER_ROOT, generated = make_server_root(args.out)
        print(f'generated {generated} setups in {SERVER_ROOT}', flush=True)
    homes, aways = teams_of('Kalimar'), teams_of('BattleLore')
    if args.only_generated:
        homes = [t for t in homes if t[0] not in saved] or homes
        aways = [t for t in aways if t[0] not in saved] or aways
    if not homes or not aways:
        print('no Kalimar / BattleLore teams in', JAVA_SERVER)
        return 2
    results = []
    for n in range(args.start, args.start + args.games):
        r = play(n, homes[n % len(homes)], aways[n % len(aways)], args)
        results.append(r)
        print(('PASS ' if r['pass'] else 'FAIL ') + ' '.join(f'{k}={v}' for k, v in r.items() if k != 'pass'),
              flush=True)
    passed = sum(r['pass'] for r in results)
    print(f'{passed}/{len(results)} games passed; logs in {args.out}')
    if passed == len(results):
        print('DONE')
        return 0
    return 1


if __name__ == '__main__':
    sys.exit(main())
