"""R8.1's human game: two Java client windows on the Rust ffb-server, one person playing both coaches.

Starts `ffb-server` (DB-less local mode, working dir = a private copy of the Java server's teams /
rosters / setups with player icons, see play_bot.prepare_server_dir) and two unmodified Java Swing
clients: coach Kalimar (home) and coach BattleLore (away). Any password is accepted.

    python -I scripts/play_two.py              # sound on
    python -I scripts/play_two.py --mute       # both clients muted

In the first window (Kalimar): type a game name, press Create, pick a team.
In the second window (BattleLore): type the SAME game name, press Join, pick a team.
The game starts when both coaches have a team. Closing both windows stops the server.
Setup guide for a fresh computer: docs/HUMAN_GAME.md.
"""
import argparse
import os
import subprocess
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import play_bot  # noqa: E402

ROOT = play_bot.ROOT


def default_exe():
    for kind in ('release', 'debug'):
        p = os.path.join(ROOT, 'target', kind, 'ffb-server.exe' if os.name == 'nt' else 'ffb-server')
        if os.path.exists(p):
            return p
    return os.path.join(ROOT, 'target', 'release', 'ffb-server')


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument('--port', type=int, default=22227)
    ap.add_argument('--exe', default=default_exe(), help='the Rust server (default: target/release, else target/debug)')
    ap.add_argument('--jar', default=play_bot.JAR, help='the Java client jar (ffb-ai jar-with-dependencies)')
    ap.add_argument('--out', default=os.path.join(ROOT, 'target', 'play_two'), help='server copy + server log')
    ap.add_argument('--home', default='Kalimar')
    ap.add_argument('--away', default='BattleLore')
    ap.add_argument('--mute', action='store_true', help='start both clients without sound')
    ap.add_argument('--seconds', type=float, default=0, help='smoke test: stop everything after this many seconds')
    args = ap.parse_args()

    for path, what in ((args.exe, 'Rust server (cargo build --release -p ffb-server)'),
                       (args.jar, 'Java client jar (mvn -o -q -DskipTests package in ffb-java/ffb)')):
        if not os.path.exists(path):
            print(f'missing {what}: {path}')
            return 2
    os.makedirs(args.out, exist_ok=True)
    server_dir = play_bot.prepare_server_dir(os.path.join(args.out, 'server'))
    log = os.path.join(args.out, 'server.log')
    env = dict(os.environ, RUST_LOG='info,ffb_server=debug')
    override = os.path.join(ROOT, 'scripts', 'server_local.override.ini')
    with open(log, 'w') as server_err:
        server = subprocess.Popen([args.exe, f'127.0.0.1:{args.port}', '-override', override], cwd=server_dir,
                                  stderr=server_err, stdout=subprocess.DEVNULL, env=env)
    deadline = time.time() + 60
    listening = False
    while time.time() < deadline and not listening and server.poll() is None:
        time.sleep(0.5)
        with open(log, encoding='utf-8', errors='replace') as f:
            listening = 'listening' in f.read()
    if not listening:
        server.kill()
        print('the server did not start; see', log)
        return 1
    print(f'Rust server on port {args.port}; log {log}')
    main_class = ('com.fumbbl.ffb.ai.client.MutedClientMain' if args.mute
                  else 'com.fumbbl.ffb.client.FantasyFootballClientAwt')
    clients = []
    for coach in (args.home, args.away):
        clients.append(subprocess.Popen(['java', '-cp', args.jar, main_class, '-player', '-coach', coach,
                                         '-server', 'localhost', '-port', str(args.port)]))
        time.sleep(2)
    print(f'clients: {args.home} (create the game) and {args.away} (join it by name)')
    try:
        if args.seconds:
            time.sleep(args.seconds)
            print('clients running after', args.seconds, 's:', [c.poll() is None for c in clients])
        else:
            for c in clients:
                c.wait()
    except KeyboardInterrupt:
        pass
    finally:
        for c in clients:
            if c.poll() is None:
                c.kill()
        server.kill()
        server.wait()
    print('server stopped; its log:', log)
    return 0


if __name__ == '__main__':
    sys.exit(main())
