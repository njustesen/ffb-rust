"""BACKLOG §P done-check: the unmodified Java client plays whole games on the Rust ffb-server.

Plays N games, each with a fresh `ffb-server` (working dir = the Java `ffb-server` tree, so it
loads `teams/`, `rosters/` and `setups/` exactly as Java standalone does) and two headless Java
clients (`AiMain`, the real Swing client with a hidden window) for coaches Kalimar (home) and
BattleLore (away), cycling through their team pairs.

A game passes when the server logs `GAME FINISHED` and none of these happened:
  - a server panic, an engine panic or an undecodable / undecoded client command,
  - an exception in either Java client,
  - the engine waiting for a decision with no Java dialog set (the client could not answer).
  - a command the engine ignored mid-game (Java's UNHANDLED_COMMAND), except the kinds Java
    ignores too: a re-sent CLIENT_START_GAME, a CLIENT_ACTING_PLAYER outside the activation steps,
    a command before the game started and anything after GAME FINISHED (`java_ignored_commands`).
Reported but allowed: whole-game fallbacks (a model change the diff does not express yet).

Prints DONE when every game passes. Logs go to --out (outside git: they carry coach names).

Usage: python -I scripts/gui_check.py [--games N] [--timeout S] [--out DIR] [--jar JAR] [--exe EXE]
       [--bot NAME | --bots A,B] [--generate-setups [--only-generated]] [--server-revision TAG]

--server-revision (UPSTREAM_BACKLOG U1.7) runs the Rust server as that upstream Java server; the
--jar must be the client of the same commit (u14head: D:/ffb_star/bin/ffb-ai-u17-head.jar).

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
    kinds Java ignores as well -- a CLIENT_START_GAME the client re-sends once StepInitStartGame
    is gone, a command before the game started, and any command after GAME FINISHED (the
    end-of-game CLIENT_CONFIRMs) -- and the rest,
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
            # CLIENT_ACTING_PLAYER outside Java's activation steps: Java leaves it unhandled too.
            # `game not started`: a command (AiMain's first CLIENT_ACTING_PLAYER) from the coach who
            # joined first, before the opponent's join started the game. Java routes it to the game
            # (ServerCommunication.handleByGameState :175-191) whose step stack is still empty:
            # GameState.handleCommand :238-243 pops nothing (StepStack.pop :47-52 returns null) and
            # drops it. A race on who joins when, not a lost decision (cert24 resume / admin /
            # generated game02 each failed on exactly this one line).
            if finished or re.search(r'StartGame \{[^}]*\} unhandled while|CLIENT_ACTING_PLAYER unhandled while'
                                     r'|engine rejected action from session \d+: game not started', line):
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


def game_id_in(log):
    """The id of the game the server is running (its first `game N:` line with N > 0), or None."""
    if not os.path.exists(log):
        return None
    with open(log, encoding='utf-8', errors='replace') as f:
        for line in f:
            m = re.search(r'\bgame (\d+):', line)
            if m and int(m.group(1)) > 0:
                return int(m.group(1))
    return None


def start_client(args, tag, coach, extra, log_name=None):
    """A headless AiMain client (muted unless --sound); returns (process, out, err)."""
    name = log_name or coach
    out = open(os.path.join(args.out, f'{tag}_{name}.log'), 'w')
    err = open(os.path.join(args.out, f'{tag}_{name}.err'), 'w')
    cmd = ['java', '-cp', args.jar, 'com.fumbbl.ffb.ai.AiMain', '-coach', coach, '-password', 'test',
           '-server', 'localhost', '-port', str(PORT)] + extra
    # User rule 2026-12-09: no sound unless a video is being recorded (--sound).
    if not args.sound:
        cmd.append('-nosound')
    return subprocess.Popen(cmd, stdout=out, stderr=err), out, err


def start_server(args, log, env):
    # Another run's server on the port: this server would fail to bind, yet print `listening`
    # first, and the clients would join the other run's server (cert40gf 12-22 did; --port).
    if not wait_for(lambda: not port_open(PORT), 120):
        sys.exit(f'port {PORT} is held by another server (another gui_check run?): pass --port')
    server_err = open(log, 'w')
    server = subprocess.Popen([args.exe, f'127.0.0.1:{PORT}', '-override', args.override], cwd=SERVER_ROOT,
                              stderr=server_err, stdout=subprocess.DEVNULL, env=env)
    deadline = time.time() + 60
    while time.time() < deadline and count(log, 'listening') == 0:
        time.sleep(0.5)
    return server, server_err


def admin_response(challenge_hex, password_md5_hex):
    """Java PasswordChallenge.createResponse (:86-96): md5(opad + md5(ipad + challenge)) with the
    md5 of the password as the key (0x5c / 0x36 pads), hex."""
    import hashlib
    key = bytes.fromhex(password_md5_hex)
    challenge = bytes.fromhex(challenge_hex)
    opad = bytes(b ^ 0x5c for b in key)
    ipad = bytes(b ^ 0x36 for b in key)
    return hashlib.md5(opad + hashlib.md5(ipad + challenge).digest()).hexdigest()


def admin_get(command, params=None):
    """One admin servlet command (`/admin/<command>`) after a fresh challenge; returns the XML."""
    import urllib.parse
    import urllib.request
    base = f'http://127.0.0.1:{PORT}/admin/'
    with urllib.request.urlopen(base + 'challenge', timeout=10) as r:
        challenge = re.search(r'<challenge>([0-9a-fA-F]+)</challenge>', r.read().decode()).group(1)
    password_md5 = ADMIN_PASSWORD_MD5
    query = urllib.parse.urlencode({'response': admin_response(challenge, password_md5), **(params or {})})
    with urllib.request.urlopen(f'{base}{command}?{query}', timeout=10) as r:
        return r.read().decode()


# The shipped server.ini's admin.password (md5 of "admin").
ADMIN_PASSWORD_MD5 = '21232f297a57a5a743894a0e4a801fc3'


# Scenarios that read the database: resume (the second server loads the game from it) and admin
# (AdminServlet.handleList answers from DbAdminListByStatusQuery / DbAdminListByIdQuery only).
DB_SCENARIOS = ('resume', 'admin')


def override_has_db(path):
    """Whether the override file sets a non-empty db.url (Java's -override keys, `key=value`)."""
    if not os.path.exists(path):
        return False
    with open(path, encoding='utf-8', errors='replace') as f:
        for line in f:
            key, _, value = line.strip().partition('=')
            if key.strip() == 'db.url' and value.strip():
                return True
    return False


def port_open(port):
    import socket
    with socket.socket() as s:
        s.settimeout(0.5)
        return s.connect_ex(('127.0.0.1', port)) == 0


def wait_for(predicate, seconds):
    deadline = time.time() + seconds
    while time.time() < deadline:
        if predicate():
            return True
        time.sleep(1)
    return False


def stop(clients):
    for proc, out, err in clients:
        proc.kill()
        proc.wait()
        out.close()
        err.close()


def play_scenario(n, home, away, args):
    """FINISH_BACKLOG R5.10 (b): one game with a scenario on top.
    spectator -- a third client (LordCrunchy) joins the running game by id as a spectator and
                 follows it to the end (its log reaches the SPECTATE state, no client exception);
    resume    -- (needs --override naming a database) 90 s into the game the server and both
                 clients are killed; a new server on the same database and the two clients
                 rejoining by game id must finish the game (the server loads it from the DB);
    admin     -- (needs --override naming a database: the list comes from the DB) 20 s into the
                 game the admin servlet (challenge-response, the shipped
                 admin.password) lists the active games, which must name this one, and sends an
                 admin message, which must reach both coaches' sessions;
    replay    -- once the game is over a fourth client (LordMisery) replays it by id on the same
                 server: it must reach the replay state and be sent the game's serverReplay;
    timer     -- the home coach sends `/option turntime 1` (a standalone game is a test game);
                 the server must confirm the option and, once a turn runs past a second, send
                 gameSetTimeoutPossible true (UtilServerTimer.syncTime); the game still ends."""
    tag = f'game{n:02d}_{args.scenario}'
    env = dict(os.environ, RUST_LOG='info,ffb_server=debug')
    logs = [os.path.join(args.out, f'{tag}_server.log')]
    server, server_err = start_server(args, logs[0], env)
    home_extra = ['-teamId', home[0], '-teamName', home[1], '-home']
    if args.scenario == 'timer':
        # TalkHandlerOption (a standalone game is a test game): turns longer than 1 s can time out.
        home_extra += ['-talk', '/option turntime 1']
    clients = [start_client(args, tag, 'Kalimar', home_extra)]
    time.sleep(1)
    clients.append(start_client(args, tag, 'BattleLore', ['-teamId', away[0], '-teamName', away[1]]))
    client_logs = ['Kalimar', 'BattleLore']
    start = time.time()
    game_id = None
    if wait_for(lambda: game_id_in(logs[0]) is not None and count(logs[0], r'KickoffResult|kickoff') > 0, 180):
        game_id = game_id_in(logs[0])
    extra = {'game_id': game_id}
    if game_id is not None and args.scenario == 'admin':
        time.sleep(20)
        try:
            listing = admin_get('list', {'status': 'active'})
            # AdminListEntry.addToXml (:191): `<game id="N" ...>` per listed game.
            extra['admin_lists_game'] = re.search(rf'<game[^>]*\bid="{game_id}"', listing) is not None
            admin_get('message', {'message': 'gui_check admin message'})
            extra['admin_error'] = ''
        except Exception as e:  # noqa: BLE001 -- the verdict names it
            extra['admin_lists_game'] = False
            extra['admin_error'] = str(e)[:80]
    if game_id is not None and args.scenario == 'spectator':
        clients.append(start_client(args, tag, 'LordCrunchy', ['-spectator', '-gameId', str(game_id)]))
        client_logs.append('LordCrunchy')
    if game_id is not None and args.scenario == 'resume':
        time.sleep(90)
        # The server dies first (a crash), then the clients. The other order is not a crash but
        # two coaches leaving: on the last socket close the server (Java's and ours alike) runs
        # ServerCommandHandlerSocketClosed :95-96 -> GameCache.closeGame :349-360 -> removeGame
        # :148-166, which queues a DB delete for a test game (every standalone game is one,
        # ffb_games_info.testing=1) -- the resumed server then has nothing to load (cert24
        # resume: resumed_from_db=False, the game's row gone).
        server.kill()
        server.wait()
        server_err.close()
        stop(clients)
        extra['killed_after_s'] = round(time.time() - start)
        time.sleep(3)
        logs.append(os.path.join(args.out, f'{tag}_server2.log'))
        server, server_err = start_server(args, logs[1], env)
        clients = [start_client(args, tag, 'Kalimar', ['-gameId', str(game_id)], 'Kalimar2')]
        time.sleep(1)
        clients.append(start_client(args, tag, 'BattleLore', ['-gameId', str(game_id)], 'BattleLore2'))
        client_logs += ['Kalimar2', 'BattleLore2']
    finished = False
    while time.time() - start < args.timeout:
        time.sleep(2)
        if count(logs[-1], 'GAME FINISHED') > 0 or server.poll() is not None:
            finished = count(logs[-1], 'GAME FINISHED') > 0
            time.sleep(3)
            break
    if args.scenario == 'replay' and finished and game_id is not None:
        # The finished game is still in the cache: UtilServerReplay.startServerReplay sends it.
        clients.append(start_client(args, tag, 'LordMisery', ['-replay', '-gameId', str(game_id)], 'replay'))
        client_logs.append('replay')
        replay_log = os.path.join(args.out, f'{tag}_replay.log')
        extra['replay_watched'] = wait_for(lambda: count(replay_log, r'(?i)state=replay') > 0, 90)
        # serverReplay batches (keys sorted: `commandArray` leads; the debug line is truncated).
        # The head client logs state=replay before the server has written the batches (U1.7), so
        # wait for them rather than counting at once.
        replay_batch = r'-> \{"commandArray":\[\{"commandNr"'
        wait_for(lambda: count(logs[-1], replay_batch) > 0, 30)
        extra['replay_sent'] = count(logs[-1], replay_batch)
    stop(clients)
    server.kill()
    server.wait()
    server_err.close()
    client_exceptions = sum(count(os.path.join(args.out, f'{tag}_{c}.err'), r'Exception') for c in client_logs)
    total = lambda pattern: sum(count(log, pattern) for log in logs)
    result = {
        'game': tag, 'home': home[0], 'away': away[0], 'finished': finished,
        'seconds': round(time.time() - start), **extra,
        'panics': total(r'panicked|engine panicked'),
        'client_exceptions': client_exceptions,
        'undecoded': total(r'decode error|undecodable'),
        'missing_dialogs': total(r'P2 worklist'),
    }
    for log in logs:
        for k, v in ignored_commands(log).items():
            result[k] = result.get(k, 0) + v
    ok = game_id is not None
    if args.scenario == 'spectator':
        spectator_log = os.path.join(args.out, f'{tag}_LordCrunchy.log')
        result['spectator_saw_game'] = count(spectator_log, r'(?i)state=spectate') > 0
        # A spectator sends no game command: the server must not have logged one from it.
        result['spectator_commands'] = count(logs[0], r'from session 3, neither coach')
        ok = ok and result['spectator_saw_game'] and result['spectator_commands'] == 0
    if args.scenario == 'timer':
        # UtilServerTimer.syncTime: a turn past TURNTIME seconds makes a timeout possible.
        result['option_set'] = count(logs[0], r'Setting game option turntime to value 1') > 0
        result['timeout_possible_sent'] = count(logs[0], r'"gameSetTimeoutPossible","modelChangeKey":null,"modelChangeValue":true')
        ok = ok and result['option_set'] and result['timeout_possible_sent'] > 0
    if args.scenario == 'replay':
        ok = ok and extra.get('replay_watched', False) and extra.get('replay_sent', 0) > 0
    if args.scenario == 'admin':
        # The admin message goes to every session (ServerCommunication.sendAdminMessage).
        result['admin_message_sent'] = count(logs[0], r'-> \{.*gui_check admin message')
        ok = ok and extra.get('admin_lists_game') and result['admin_message_sent'] >= 2
    if args.scenario == 'resume':
        # The second server knows the game only from the database, and the rejoining clients
        # carry no team (they cannot start a new game), so play under the same id there is a resume.
        result['resumed_from_db'] = count(logs[-1], rf'\bgame {game_id}:') > 0
        ok = ok and result['resumed_from_db']
    result['pass'] = (ok and finished and result['panics'] == 0 and client_exceptions == 0
                      and result['undecoded'] == 0 and result['missing_dialogs'] == 0
                      and result['ignored_commands'] == 0)
    return result


def play(n, home, away, args):
    """One game; returns the verdict dict."""
    if args.scenario:
        return play_scenario(n, home, away, args)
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
    if args.java_server:
        # R5.10: the unmodified Java server (its standalone zip, extracted to --java-server with a
        # root/ holding teams, rosters, setups, server.ini and the override) for the comparison.
        root = os.path.join(args.java_server, 'root')
        cp = os.path.join(args.java_server, 'FantasyFootballServer.jar') + os.pathsep + os.path.join(args.java_server, 'lib', '*')
        with open(log, 'w') as server_err:
            server = subprocess.Popen(['java', '-cp', cp, 'com.fumbbl.ffb.server.FantasyFootballServer', 'standalone',
                                       '-inifile', 'server.ini', '-override', args.override],
                                      cwd=root, stderr=server_err, stdout=server_err)
        wait_for(lambda: port_open(PORT), 60)
    else:
        with open(log, 'w') as server_err:
            server = subprocess.Popen([args.exe, f'127.0.0.1:{PORT}', '-override', args.override], cwd=SERVER_ROOT, stderr=server_err,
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
    # The Java server writes no GAME FINISHED line: the home client's [GAME_RESULT] marks the end.
    home_log = os.path.join(args.out, f'{tag}_Kalimar.log')
    done = lambda: count(log, 'GAME FINISHED') > 0 or (args.java_server and count(home_log, r'\[GAME_RESULT\]') > 0)
    while time.time() - start < args.timeout:
        time.sleep(2)
        if done() or server.poll() is not None:
            finished = done()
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


def free_memory_gb():
    """Free physical memory in GB (Windows GlobalMemoryStatusEx); None where it cannot be read."""
    if os.name != 'nt':
        return None
    import ctypes

    class MemoryStatusEx(ctypes.Structure):
        _fields_ = [('dwLength', ctypes.c_ulong), ('dwMemoryLoad', ctypes.c_ulong),
                    ('ullTotalPhys', ctypes.c_ulonglong), ('ullAvailPhys', ctypes.c_ulonglong),
                    ('ullTotalPageFile', ctypes.c_ulonglong), ('ullAvailPageFile', ctypes.c_ulonglong),
                    ('ullTotalVirtual', ctypes.c_ulonglong), ('ullAvailVirtual', ctypes.c_ulonglong),
                    ('ullAvailExtendedVirtual', ctypes.c_ulonglong)]
    status = MemoryStatusEx()
    status.dwLength = ctypes.sizeof(MemoryStatusEx)
    if not ctypes.windll.kernel32.GlobalMemoryStatusEx(ctypes.byref(status)):
        return None
    return status.ullAvailPhys / 2 ** 30


def wait_for_free_memory(min_gb):
    """A gui_check run takes a server and two JVMs: start it only once `min_gb` is free."""
    deadline = time.time() + 3600
    while time.time() < deadline:
        free = free_memory_gb()
        if free is None or free >= min_gb:
            return
        print(f'free memory {free:.1f} GB < {min_gb} GB: waiting', flush=True)
        time.sleep(60)


def main():
    global PORT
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
    ap.add_argument('--override', default=LOCAL_OVERRIDE,
                    help='the server override file (default: no DB, no debug log); a file naming a '
                         'database runs the server on it (R5.10 resume)')
    ap.add_argument('--java-server', default='',
                    help="R5.10: run the unmodified Java server instead (the folder of its extracted "
                         "standalone zip, with root/ = the server's working dir); needs --override with its DB")
    ap.add_argument('--scenario', default='', choices=['', 'spectator', 'resume', 'admin', 'replay', 'timer'],
                    help='R5.10 (b): a spectator joins by game id, or the server is restarted mid-game '
                         'and the game resumed from the database (resume needs --override with a DB)')
    ap.add_argument('--server-revision', default='',
                    help='U1.7: the upstream revision the Rust server plays as (FFB_SERVER_REVISION: '
                         'u14head, 1121, 0909, 3.2.0, ...); pair it with the --jar of the same commit. '
                         'Default: the 3.2.0 base, the in-repo jar\'s')
    ap.add_argument('--sound', action='store_true',
                    help='play the clients\' sound (only when recording a video; muted by default)')
    ap.add_argument('--generate-setups', action='store_true',
                    help='run the server from a scratch copy with a generated setup for every team without one')
    ap.add_argument('--only-generated', action='store_true',
                    help='with --generate-setups: play only the teams whose setup was generated')
    ap.add_argument('--min-free-gb', type=float, default=4.0,
                    help='wait (up to an hour) until this much physical memory is free before starting')
    ap.add_argument('--port', type=int, default=PORT,
                    help='the server port; give each concurrent gui_check run its own')
    args = ap.parse_args()
    PORT = args.port
    wait_for_free_memory(args.min_free_gb)
    if args.scenario in DB_SCENARIOS and not override_has_db(args.override):
        # Without a database these two cannot pass on either server: the restarted server has no
        # game to load (resume), and AdminServlet.handleList (:578-589) lists games only from the
        # DB queries (admin). cert24 ran both on the DB-less default override and FAILed on that.
        print(f'--scenario {args.scenario} needs --override naming a database (db.url); '
              f'{args.override} names none')
        return 2
    os.makedirs(args.out, exist_ok=True)
    if args.server_revision:
        # Every server this run starts inherits it (play / play_scenario copy os.environ).
        os.environ['FFB_SERVER_REVISION'] = args.server_revision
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
