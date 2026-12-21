"""FINISH_BACKLOG R9.1: the BC parity set -- the behaviour-cloned model plays both sides, Java
replays the same game.

    python scripts/bc_set.py --name bc1 --games 1000 --workers 4

Per game:
  1. a seed: with --fixed game i plays seed i, the same set every run (user 2026-12-21: "the same
     set of seeds per parity suite run"); without it a fresh one (seed_alloc.py; never reused);
  2. two teams sampled with that seed from the FUMBBL replays' teams (D:/ffb_scratch/stops25/*/
     init.json, home and away from different replays), the hired stars / mercenaries / riotous
     rookies taken out (the team as it was before the game's inducements);
  3. the Rust server (ffb-server) plays the game BB2025, a model bot in each seat, sampling its
     policy (serve.py --temperature, seeded from the game seed), the dice from the game seed
     (FFB_GAME_SEED), recorded as a tape (FFB_TAPE_DIR): each bot decision as the client commands
     a Java client sends for it (bot_wire.rs);
  4. the tape replayed by Rust (tape_replay: the server's own command path) and by Java
     (TapeReplay: GameState.handleCommand), each checking the state hash and dice count before
     every bot decision and at the end;
  5. (U5.1) the two replays against each other: the state hash, dice and step stack before every
     tape line (the lines the live game cannot check too), the report streams, and the Rust
     events against the reports (`tape_replay --compare`).

A game is GREEN when both replays reach the end line with the recorded hash and dice and the
comparison is SAME. `--reverdict SET` judges an earlier set's tapes again without new games.

One verdict line per game in <root>/<name>/verdicts.txt (ending with the seed), a summary in
<root>/<name>/summary.txt. Resumable: a rerun plays the games still missing (with --fixed the seeds not yet judged).
"""
import argparse
import concurrent.futures
import glob
import json
import os
import random
import re
import shutil
import socket
import subprocess
import sys
import threading
import time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)                       # ffb-rust/
REPO = os.path.dirname(ROOT)
sys.path.insert(0, HERE)
from seed_alloc import allocate  # noqa: E402

SERVER_DIR = os.path.join(REPO, 'ffb-java', 'ffb', 'ffb-server')
JAR = os.path.join(REPO, 'ffb-java', 'ffb', 'ffb-ai', 'target', 'ffb-ai-jar-with-dependencies.jar')
TARGET = os.environ.get('CARGO_TARGET_DIR', os.path.join(ROOT, 'target'))
REPLAYS = 'D:/ffb_scratch/stops25'
# The model lives in the main checkout only (ml/ is not tracked).
GAME_BC = 'C:/Users/Admin/niels/ffb-rust/ffb-rust/ml/game_bc'
CKPT = GAME_BC + '/runs/g17_seed2/epoch_117.pt'
# players a coach hires for one game: not part of the team
HIRED = {'Star', 'Mercenary', 'RiotousRookie'}
RESULT = re.compile(r'^(OK|DIVERGED|ERROR|FAIL)\b.*$', re.M)
LOCK = threading.Lock()
BIND_ATTEMPTS, BIND_WAIT = 5, 30  # a busy server port: tries and seconds between them


def free_port():
    """A port no process listens on now (a `--repro` must not take a running set's ports)."""
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as s:
        s.bind(('127.0.0.1', 0))
        return s.getsockname()[1]


def team_pool(replays):
    """Every replay team with eleven players fit to play once the hired ones are gone."""
    pool = []
    for d in sorted(os.listdir(replays)):
        p = os.path.join(replays, d, 'init.json')
        if not os.path.exists(p):
            continue
        with open(p, encoding='utf-8') as f:
            game = json.load(f)['game']
        for side in ('teamHome', 'teamAway'):
            team = game[side]
            players = [pl for pl in team['playerArray'] if pl.get('playerType') not in HIRED]
            if sum(1 for pl in players if not pl.get('recoveringInjury')) >= 11:
                pool.append((d, side, team['teamId']))
    return pool


def load_team(replays, replay, side, coach):
    with open(os.path.join(replays, replay, 'init.json'), encoding='utf-8') as f:
        team = json.load(f)['game'][side]
    team['playerArray'] = [pl for pl in team['playerArray'] if pl.get('playerType') not in HIRED]
    team['coach'] = coach
    return team


def sample_teams(pool, seed):
    rng = random.Random(seed)
    home = rng.choice(pool)
    while True:
        away = rng.choice(pool)
        if away[2] != home[2]:
            return home, away


def run(cmd, cwd, timeout, env=None, result=RESULT):
    try:
        p = subprocess.run(cmd, cwd=cwd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=timeout, env=env)
        text = p.stdout.decode('utf-8', 'replace')
    except subprocess.TimeoutExpired:
        return 'FAIL timeout'
    m = result.search(text)
    return m.group(0).strip() if m else 'FAIL ' + (text.strip().splitlines() or ['no output'])[-1][:200]


COMPARE = re.compile(r'^(SAME|DIFFER)\b.*$', re.M)


def replay_verdict(args, tape, streams, commands, secs):
    """Both replays of a finished tape, then the two replays against each other (U5.1).

    Each replay checks the state hash and dice before every checked tape line against the live
    game; under FFB_TAPE_STREAMS each also writes its states (hash, dice, step stack before every
    line, unchecked ones included), its reports and (Rust) its events, and `tape_replay --compare`
    holds them against each other. GREEN = both replays reach the end and the comparison is SAME."""
    os.makedirs(streams, exist_ok=True)
    env = dict(os.environ, FFB_TAPE_STREAMS=streams)
    tape_replay = args.tape_replay or os.path.join(args.target, 'release', 'tape_replay.exe')
    rust = run([tape_replay, tape], SERVER_DIR, args.timeout, env)
    java = run(['java', '--add-opens', 'java.base/java.util=ALL-UNNAMED', '-cp', args.jar,
                'com.fumbbl.ffb.ai.parity.TapeReplay', '.', tape], SERVER_DIR, args.timeout, env)
    replayed = rust.startswith('OK') and rust.endswith('ended') and java.startswith('OK') and java.endswith('ended')
    same = run([tape_replay, '--compare', streams], SERVER_DIR, args.timeout, env, COMPARE)
    short = lambda s: s.replace(tape, '').strip()[:220]  # noqa: E731
    kind = 'GREEN' if replayed and same.startswith('SAME') else ('RED compare' if replayed else 'RED replay')
    return (f'{kind} commands={commands} secs={secs} '
            f'rust="{short(rust)}" java="{short(java)}" compare="{same[:300]}"')


BC_SEED_BASE = 80000  # --fixed: game i plays seed 80,000 + i (the BC block of scripts/seed_map.py)


def play(args, pool, out, k, port, seed=None):
    # a red game is played again with its own seed (--repro); every other game takes a fresh one
    seed = seed if seed is not None else int(allocate(1).split('-')[0])
    home, away = sample_teams(pool, seed)
    gdir = os.path.join(out, 'games', f's{seed}')
    os.makedirs(gdir, exist_ok=True)
    files = []
    for name, (replay, side, _) in (('home', home), ('away', away)):
        path = os.path.join(gdir, f'{name}.json').replace('\\', '/')
        with open(path, 'w', encoding='utf-8') as f:
            json.dump(load_team(REPLAYS, replay, side, 'bc' + name.capitalize()), f)
        files.append(path)
    tape_root = os.path.join(gdir, 'tape')
    serve = os.path.join(GAME_BC, 'serve.py')
    env = dict(os.environ,
               FFB_BOT=f'{files[0]}:model,{files[1]}:model',
               FFB_BOT_GAME='bc',
               FFB_BOT_MODEL_CMD=f'"{sys.executable}" "{serve}" --ckpt "{args.ckpt}" --device cpu '
                                 f'--temperature {args.temperature} --seed {{seed}}',
               FFB_MODEL_JOINT='1', FFB_MODEL_HIRE='1',
               FFB_GAME_SEED=str(seed), FFB_TAPE_DIR=tape_root,
               FFB_BOT_DELAY_MS='0', FFB_BOT_EXIT_ON_END='1',
               RUST_LOG=os.environ.get('FFB_BC_LOG', 'info'))
    exe = args.server_exe or os.path.join(args.target, 'release', 'ffb-server.exe')
    override = os.path.join(HERE, 'server_local.override.ini')
    for attempt in range(BIND_ATTEMPTS):
        start = time.time()
        with open(os.path.join(gdir, 'server.log'), 'w') as log:
            server = subprocess.Popen([exe, f'127.0.0.1:{port}', '-override', override], cwd=SERVER_DIR,
                                      stdout=subprocess.DEVNULL, stderr=log, env=env)
            try:
                server.wait(timeout=args.game_timeout)
            except subprocess.TimeoutExpired:
                server.kill()
                server.wait()
        secs = int(time.time() - start)
        # Another process held the port (cert30: a `--repro` on the set's first port made 7 games
        # `unfinished commands=0`): no game was played, so play the same seed again, after a wait.
        with open(os.path.join(gdir, 'server.log'), encoding='utf-8', errors='replace') as f:
            if 'failed to bind' not in f.read():
                break
        for old in glob.glob(os.path.join(tape_root, 'game_*')):
            shutil.rmtree(old, ignore_errors=True)
        time.sleep(BIND_WAIT)
    else:
        verdict = f'RED harness "port {port} busy after {BIND_ATTEMPTS} attempts"'
        line = f'bc {verdict} home={home[0]}:{home[1]} away={away[0]}:{away[1]} seed={seed}'
        with LOCK:
            with open(os.path.join(out, 'verdicts.txt'), 'a', encoding='utf-8') as f:
                f.write(line + '\n')
        print(line, flush=True)
        return line
    tapes = glob.glob(os.path.join(tape_root, 'game_*'))
    teams = f'home={home[0]}:{home[1]} away={away[0]}:{away[1]}'
    if not tapes:
        verdict = f'RED nogame secs={secs}'
    else:
        tape = tapes[0]
        with open(os.path.join(tape, 'commands.jsonl'), encoding='utf-8') as f:
            lines = f.read().splitlines()
        last = json.loads(lines[-1]) if lines else {}
        if 'unencoded' in last:
            verdict = f'RED unencoded n={last.get("n")} "{last["unencoded"][:120]}" secs={secs}'
        elif not last.get('end'):
            verdict = f'RED unfinished commands={len(lines)} secs={secs}'
        else:
            verdict = replay_verdict(args, tape, os.path.join(gdir, 'streams'), len(lines) - 1, secs)
    line = f'bc {verdict} {teams} seed={seed}'
    with LOCK:
        with open(os.path.join(out, 'verdicts.txt'), 'a', encoding='utf-8') as f:
            f.write(line + '\n')
    print(line, flush=True)
    return line


def summarise(out, target):
    path = os.path.join(out, 'verdicts.txt')
    lines = open(path, encoding='utf-8').read().splitlines() if os.path.exists(path) else []
    lines = [ln for ln in lines if ln.startswith('bc ')]
    kinds = {}
    for ln in lines:
        kind = ' '.join(ln.split()[1:3]) if ln.split()[1] == 'RED' else 'GREEN'
        kinds[kind] = kinds.get(kind, 0) + 1
    green = kinds.get('GREEN', 0)
    text = (f'bc set {os.path.basename(out)}: {len(lines)}/{target} games, {green} GREEN, '
            f'{len(lines) - green} RED  ' + ', '.join(f'{k} {v}' for k, v in sorted(kinds.items())) + '\n')
    with open(os.path.join(out, 'summary.txt'), 'w', encoding='utf-8') as f:
        f.write(text)
    print(text, end='')
    return len(lines)


def reverdict(args):
    """The verdict again for every finished tape of an earlier set: the same tapes replayed by the
    current tape_replay / TapeReplay (no game is played, no seed drawn). A game whose tape did not
    finish keeps its old verdict kind. Lines go to <root>/<name>/verdicts.txt, as a set's do."""
    src = os.path.join(args.root, args.reverdict)
    out = os.path.join(args.root, args.name)
    os.makedirs(out, exist_ok=True)
    old = {}
    for ln in open(os.path.join(src, 'verdicts.txt'), encoding='utf-8').read().splitlines():
        m = re.search(r' (home=\S+ away=\S+) seed=(\d+)$', ln)
        if ln.startswith('bc ') and m:
            old[int(m.group(2))] = (ln, m.group(1))
    for seed in sorted(old):
        line, teams = old[seed]
        gdir = os.path.join(src, 'games', f's{seed}')
        tapes = glob.glob(os.path.join(gdir, 'tape', 'game_*'))
        lines = open(os.path.join(tapes[0], 'commands.jsonl'), encoding='utf-8').read().splitlines() if tapes else []
        if not lines or not json.loads(lines[-1]).get('end'):
            new = line  # unfinished or unencoded: nothing to replay
        else:
            streams = os.path.join(out, 'streams', f's{seed}')
            new = f'bc {replay_verdict(args, tapes[0], streams, len(lines) - 1, 0)} {teams} seed={seed}'
        with open(os.path.join(out, 'verdicts.txt'), 'a', encoding='utf-8') as f:
            f.write(new + '\n')
        print(new, flush=True)
    summarise(out, len(old))
    return 0


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--name', default='bc1')
    ap.add_argument('--games', type=int, default=1000, help='the set\'s size (a rerun plays the missing ones)')
    ap.add_argument('--workers', type=int, default=4)
    ap.add_argument('--root', default='D:/ffb_bcset')
    ap.add_argument('--ckpt', default=CKPT)
    ap.add_argument('--jar', default=JAR)
    ap.add_argument('--temperature', type=float, default=1.0, help='the policy is sampled at this temperature')
    ap.add_argument('--timeout', type=int, default=3600, help='seconds per replay (Rust, Java, compare)')
    # Review 2026-12-15 §8b: an unfinished game used to burn the 3,600 s of --timeout. Finished
    # games took 18-988 s in cert25 (999 games, p99 538) and 45-448 s in cert30 (217 games, p99
    # 395); 1,200 s is above every finished game of both sets and about 2.7x cert30's longest.
    ap.add_argument('--game-timeout', type=int, default=1200,
                    help='seconds the live game may run before it is cut off (RED unfinished)')
    ap.add_argument('--port', type=int, default=None,
                    help='first server port; worker i uses port + i (default 22400; a --repro takes a free port)')
    ap.add_argument('--fixed', action='store_true',
                    help='game i plays seed 80,000+i (the fixed set, user 12-21); default: a fresh seed per game')
    ap.add_argument('--repro', type=int, default=None, help='play this seed again (verdict in <name>_repro)')
    ap.add_argument('--target', default=TARGET, help='cargo target dir holding release/ffb-server.exe and tape_replay.exe')
    # A frozen pair names its binaries (D:/ffb_star/bin/ffb-server-<cert>.exe, tape_replay-<cert>.exe);
    # these override the <target>/release paths (scripts/fix_round.py passes them).
    ap.add_argument('--server-exe', default=None, help='ffb-server.exe to play with (default <target>/release)')
    ap.add_argument('--tape-replay', default=None, help='tape_replay.exe to replay with (default <target>/release)')
    ap.add_argument('--reverdict', default=None, metavar='SET',
                    help='judge the finished tapes of <root>/SET again, no new games (verdicts in <name>)')
    args = ap.parse_args()
    if args.reverdict is not None:
        return reverdict(args)
    if args.repro is not None:
        out = os.path.join(args.root, args.name + '_repro')
        os.makedirs(out, exist_ok=True)
        play(args, team_pool(REPLAYS), out, 0, args.port or free_port(), seed=args.repro)
        return 0
    args.port = args.port or 22400
    out = os.path.join(args.root, args.name)
    os.makedirs(out, exist_ok=True)
    done = summarise(out, args.games)
    todo = max(0, args.games - done)
    if not todo:
        return 0
    pool = team_pool(REPLAYS)
    print(f'{len(pool)} replay teams; {todo} games to play on {args.workers} workers', flush=True)
    ports = list(range(args.port, args.port + args.workers))
    free = threading.Semaphore(args.workers)
    port_lock = threading.Lock()

    # User 2026-12-21: "the same set of seeds per parity suite run". --fixed: game i plays seed i
    # (1..--games); a rerun plays the seeds not judged yet. Without it each game draws a fresh seed.
    seeds = [None] * todo
    if args.fixed:
        vpath = os.path.join(out, 'verdicts.txt')
        vtext = open(vpath, encoding='utf-8').read() if os.path.exists(vpath) else ''
        judged = {int(s) for s in re.findall(r'seed=s?(\d+)', vtext)}
        # The BC set's block in the suite seed map (user 12-21: every game its own seed): 80,001+.
        seeds = [s for s in range(BC_SEED_BASE + 1, BC_SEED_BASE + args.games + 1) if s not in judged]

    def job_seed(k, seed):
        with port_lock:
            port = ports.pop()
        try:
            return play(args, pool, out, k, port, seed)
        except Exception as e:  # a harness failure is a verdict too, never a silent gap
            line = f'bc RED harness "{str(e)[:160]}" seed={seed if seed is not None else "none"}'
            with LOCK:
                with open(os.path.join(out, 'verdicts.txt'), 'a', encoding='utf-8') as f:
                    f.write(line + '\n')
            return line
        finally:
            with port_lock:
                ports.append(port)
            free.release()

    with concurrent.futures.ThreadPoolExecutor(args.workers) as pool_x:
        for k, seed in enumerate(seeds):
            free.acquire()
            pool_x.submit(job_seed, k, seed)
    summarise(out, args.games)
    return 0


if __name__ == '__main__':
    sys.exit(main())
