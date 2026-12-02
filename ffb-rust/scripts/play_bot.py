"""Play in the Java client against the Rust server's built-in agent (BACKLOG §P P6).

Starts `ffb-server` with `FFB_BOT` (the agent takes the second coach's seat) and one Java Swing
client for the human coach. In the client: enter any game name, press Create, pick a team; the
agent joins with its team at once and the game starts.

    python -I scripts/play_bot.py                       # scripted agent, BattleLore's humans
    python -I scripts/play_bot.py --agent model         # the learned policy (ml/game_bc)
    python -I scripts/play_bot.py --agent model --ckpt ml/game_bc/runs/<run>/epoch_NN.pt
    python -I scripts/play_bot.py --team teamOrcBattleLore --coach Kalimar

The agent's team must belong to another coach than --coach (teams/*.xml of the Java server tree).
Closing the client window stops the server. The server log goes to --log.
"""
import argparse
import glob
import os
import subprocess
import sys
import time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
JAVA_SERVER = os.path.normpath(os.path.join(ROOT, '..', 'ffb-java', 'ffb', 'ffb-server'))
JAR = os.path.normpath(os.path.join(ROOT, '..', 'ffb-java', 'ffb', 'ffb-ai', 'target',
                                    'ffb-ai-jar-with-dependencies.jar'))
GAME_BC = os.path.join(ROOT, 'ml', 'game_bc')


def newest_checkpoint():
    files = glob.glob(os.path.join(GAME_BC, 'runs', '*', 'epoch_*.pt'))
    return max(files, key=os.path.getmtime) if files else None


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument('--agent', default='heuristic', choices=['heuristic', 'random', 'model'])
    ap.add_argument('--team', default='teamHumanBattleLore', help="the agent's team id")
    ap.add_argument('--coach', default='Kalimar', help='the human coach (owner of the teams offered in the client)')
    ap.add_argument('--human-team', default='', help="the human coach's team id (e.g. teamHumanKalimar): with it the "
                    'client asks for a game name only, no password and no team pick')
    ap.add_argument('--human-team-name', default='', help='its name, as shown in the client')
    ap.add_argument('--ckpt', default='', help='model checkpoint (default: the newest under ml/game_bc/runs)')
    ap.add_argument('--device', default='cpu', help='where the model runs (serve.py --device)')
    ap.add_argument('--port', type=int, default=22227)
    ap.add_argument('--exe', default=os.path.join(ROOT, 'target', 'debug', 'ffb-server.exe'))
    ap.add_argument('--jar', default=JAR)
    ap.add_argument('--log', default=os.path.join('D:' + os.sep, 'ffb_gui_check', 'play_bot_server.log'))
    ap.add_argument('--seconds', type=float, default=0, help='stop after this many seconds (smoke test)')
    args = ap.parse_args()

    env = dict(os.environ, RUST_LOG='info,ffb_server=debug', FFB_BOT=f'{args.team}:{args.agent}')
    if args.human_team:
        # The server opens the game itself (FFB_BOT_GAME); it is the first game, id 1, which the client
        # joins by id, so no login dialog is shown at all.
        env['FFB_BOT_GAME'] = 'play'
    if args.agent == 'model':
        ckpt = os.path.abspath(args.ckpt) if args.ckpt else newest_checkpoint()
        if not ckpt or not os.path.exists(ckpt):
            print('no model checkpoint: pass --ckpt')
            return 2
        serve = os.path.join(GAME_BC, 'serve.py')
        env['FFB_BOT_MODEL_CMD'] = f'"{sys.executable}" "{serve}" --ckpt "{ckpt}" --device {args.device}'
        # the label round of the current checkpoints (declared actions, own hires), as the arena sets it
        env.setdefault('FFB_MODEL_JOINT', '1')
        env.setdefault('FFB_MODEL_HIRE', '1')
        print('model:', ckpt)
    os.makedirs(os.path.dirname(args.log), exist_ok=True)
    with open(args.log, 'w') as server_err:
        server = subprocess.Popen([args.exe, f'127.0.0.1:{args.port}'], cwd=JAVA_SERVER, stderr=server_err,
                                  stdout=subprocess.DEVNULL, env=env)
    deadline = time.time() + 60
    listening = False
    while time.time() < deadline and not listening and server.poll() is None:
        time.sleep(0.5)
        with open(args.log, encoding='utf-8', errors='replace') as f:
            listening = 'listening' in f.read()
    if not listening:
        server.kill()
        print('the server did not start; see', args.log)
        return 1
    print(f'server on port {args.port}, agent {args.agent} with team {args.team}; log {args.log}')
    client_args = ['java', '-cp', args.jar, 'com.fumbbl.ffb.client.FantasyFootballClientAwt',
                   '-player', '-coach', args.coach, '-server', 'localhost', '-port', str(args.port)]
    if args.human_team:
        # Java ClientStateLogin: with -auth the login dialog has no password field, and with a team id
        # the join carries the team, so the coach only types a game name and presses Create.
        client_args += ['-auth', 'local', '-gameId', '1', '-teamId', args.human_team,
                        '-teamName', args.human_team_name or args.human_team]
    client = subprocess.Popen(client_args)
    try:
        if args.seconds:
            time.sleep(args.seconds)
        else:
            client.wait()
    finally:
        if client.poll() is None:
            client.kill()
            client.wait()
        server.kill()
        server.wait()
    print('client exit code:', client.poll())
    return 0


if __name__ == '__main__':
    sys.exit(main())
