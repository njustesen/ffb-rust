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


ICON_OVERRIDES = {  # bb2025 positions whose id has no LRB6 twin: (LRB6 roster file, LRB6 position id)
    'human.halfling_hopeful': ('roster_halfling.xml', 'halfling.halfling'),
    'orc.big_un_blocker': ('roster_orc.xml', 'orc.blackorc'),
}


def lrb6_icons(roster_path):
    """position id -> (portrait, icon set, number of icons) of an LRB6 roster file."""
    import re
    out, base = {}, None
    if not os.path.exists(roster_path):
        return out, base
    text = open(roster_path, encoding='utf-8').read()
    m = re.search(r'<baseIconPath>([^<]*)</baseIconPath>', text)
    base = m.group(1) if m else None
    for pos in re.finditer(r'<position id="([^"]+)">(.*?)</position>', text, re.S):
        icon = re.search(r'<iconSet size="(\d+)"[^>]*>([^<]+)</iconSet>', pos.group(2))
        portrait = re.search(r'<portrait>([^<]+)</portrait>', pos.group(2))
        if icon:
            out[pos.group(1)] = (portrait.group(1) if portrait else None, icon.group(2), icon.group(1))
    return out, base


def prepare_server_dir(dest):
    """A private copy of the server's rosters / teams / setups in which the bb2025 rosters carry
    player icons. The generated bb2025 roster files have none (the parity suites never draw), and
    the shared files must not change while a certification reads them. Icons come from the LRB6
    roster of the same race, by position id, with ICON_OVERRIDES for renamed positions and the
    race's first icon set as the last resort."""
    import re
    import shutil
    for sub in ('rosters', 'teams', 'setups'):
        src = os.path.join(JAVA_SERVER, sub)
        if os.path.isdir(src):
            shutil.copytree(src, os.path.join(dest, sub), dirs_exist_ok=True)
    rosters = os.path.join(dest, 'rosters')
    for name in os.listdir(rosters):
        m = re.match(r'roster_(.+?)(_sk|_st)?_bb2025\.xml$', name)
        if not m:
            continue
        path = os.path.join(rosters, name)
        text = open(path, encoding='utf-8').read()
        if '<iconSet' in text:
            continue
        icons, base = lrb6_icons(os.path.join(JAVA_SERVER, 'rosters', f'roster_{m.group(1)}.xml'))
        fallback = next(iter(icons.values()), None)

        def add_icons(pos):
            pid, body = pos.group(1), pos.group(2)
            found = icons.get(pid)
            if not found and pid in ICON_OVERRIDES:
                other, other_id = ICON_OVERRIDES[pid]
                found = lrb6_icons(os.path.join(JAVA_SERVER, 'rosters', other))[0].get(other_id)
            found = found or fallback
            if not found:
                return pos.group(0)
            portrait, icon, size = found
            extra = (f'\t\t<portrait>{portrait}</portrait>\n' if portrait else '') + \
                f'\t\t<iconSet size="{size}">{icon}</iconSet>\n'
            return f'<position id="{pid}">{body}{extra}\t</position>'

        text = re.sub(r'<position id="([^"]+)">(.*?)</position>', add_icons, text, flags=re.S)
        if base and '<baseIconPath>' not in text:
            text = text.replace('</name>', f'</name>\n\t<baseIconPath>{base}</baseIconPath>', 1)
        with open(path, 'w', encoding='utf-8', newline='\n') as f:
            f.write(text)
    return dest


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
    ap.add_argument('--seconds', type=float, default=0, help='stop after this many seconds (smoke test; muted)')
    ap.add_argument('--mute', action='store_true', help='start the client without sound')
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
    server_dir = JAVA_SERVER
    if args.human_team:
        server_dir = prepare_server_dir(os.path.join(os.path.dirname(args.log), 'play_server'))
        print('server files (bb2025 rosters with icons):', server_dir)
    with open(args.log, 'w') as server_err:
        # R5.6e: the server reads Java's server.ini; the override runs it without its DB, logs, backup
        override = os.path.join(ROOT, 'scripts', 'server_local.override.ini')
        server = subprocess.Popen([args.exe, f'127.0.0.1:{args.port}', '-override', override], cwd=server_dir, stderr=server_err,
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
    # User rule 2026-12-09: the GUI runs without sound unless a video is recorded. A timed smoke
    # run (--seconds) or --mute uses the harness's muted client; a person's own game keeps sound.
    client_main = ('com.fumbbl.ffb.ai.client.MutedClientMain' if (args.mute or args.seconds > 0)
                   else 'com.fumbbl.ffb.client.FantasyFootballClientAwt')
    client_args = ['java', '-cp', args.jar, client_main,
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
