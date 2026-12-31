"""The soak: a never-ending background parity run on new games, beside the fixed suites.

User, 2026-12-22: the test suites stay a fixed, deterministic seed set; beside them a soak plays new
games for ever in the background, to find the bugs the fixed set cannot show. It is NOT a test
suite, not part of a certificate and not a gate (docs/TEST_STRATEGY.md "The soak").

    python -I scripts/soak.py --name <name> [--revision head|base] [--exe E --jar J] [--workers 2]
        [--games N] [--root D:/ffb_soak]
    python -I scripts/soak.py --name <name> --replay <n> [--exe E --jar J] [--revision head|base]

Game number n = 0, 1, 2, ... is always the same game:
  * suite  = SUITES[n % 5]                       (mirror, cross, star, skill, options in turn)
  * cell   = cells(suite)[(n // 5) * stride % len]   the suite's own cell list in schedule order
             (scripts/seed_map.py `cells`), walked with a fixed stride (about 0.618 of the list's
             length, coprime to it), so every cell of a suite is played once before one comes round
             again and the races and editions mix from the first games on;
  * seed   = seed_map.soak_seed(n, revision)     head 1,000,000,001 + n, base 1,500,000,001 + n:
             the soak blocks, above every suite block and the fresh counter (seed_alloc.py).
The BC set is left out: a BC game needs the model server, ffb-server and two tape replays, and its
Java side replays the tape Rust recorded, so it cannot come from the Java-output cache.

A game is the harness command its suite runs for the cell (sweep_worker.ps1, cross_worker.ps1,
star_worker.ps1, sksweep.py, options_gate.py + gate.py), with `--seeds S-S`, through
scripts/java_cache.py: Java plays a game once, a second play of game n (after a Rust fix, on a
later exe) is Rust-only (`java=hit`). The verdict is cert_tally.py's `strict` on the PARITY /
REPORTS / EVENTS / STACK lines, plus gate.py's JAVA-CRASH and UNHANDLED_DIALOG checks.

Output root <root>/<name>/ (default D:/ffb_soak/<name>/):
  games.txt     one line per game: `n suite cell seed GREEN|RED seconds java=<hit|miss|...>`
                (the cell's words joined with "/")
  progress.txt  `OK <n>` / `BAD <n>` per game (scripts/progress_window.py read_suite_progress)
  reds.txt      per red: the one-line command that plays it again, then `# ` and what was seen
  state.json    the next n and the games handed out but not finished; a restart plays those
                first, then goes on: no game twice, none skipped
  games/<n>/    the game's output and logs; deleted when green, kept when red
  STOP          create it: no new game starts, the running ones finish, the soak exits
  PAUSE         while it exists no new game starts
Every line is written with a plain open / write / close. A game starts only while 5 GB of memory
are free. The children run at below-normal priority. Two games of one edition and match-up never
run at the same time. The cell lists are fingerprinted in state.json: if a suite's schedule
changed, n would name another game, so the soak stops and asks for --new-schedule (the recorded
games keep their line; --replay plays a recorded game as it was recorded).
"""
import argparse
import hashlib
import json
import math
import os
import re
import shutil
import subprocess
import sys
import threading
import time

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(HERE)                         # ffb-rust/: the harness's working directory
sys.path.insert(0, HERE)
import options_gate  # noqa: E402
import seed_map  # noqa: E402
from cert_tally import strict  # noqa: E402

SUITES = ("mirror", "cross", "star", "skill", "options")
STRIDE = 0.6180339887            # the walk's step as a share of a cell list's length (see stride)
MAPPING = "soak-v1 n%5 suite, (n//5)*stride%len cell"   # part of the schedule fingerprint
BIN = "D:/ffb_star/bin"
HEAD_REVISION = "u14head"        # FFB_SERVER_REVISION of the head oracle point, as the suites set it
MIN_FREE_MEMORY = 5 * 1024 ** 3
MIN_FREE_DISK = 10 * 1024 ** 3
GAME_TIMEOUT = 45 * 60           # seconds; a game that takes longer is killed and judged RED
FAIL_LINE = re.compile(r"PARITY FAIL|ACTIONS DIFF|EVENTS DIFF|STACK DIFF|REPORTS DIFF|panicked|JAVA-CRASH|stalled|UNHANDLED")


# --- n -> game -----------------------------------------------------------------------------------

def stride(length):
    """The step through a cell list of this length: about 0.618 of it (so neighbours in the walk
    are far apart in the list: the mirror list holds a race's three scales side by side), moved up
    to the next number coprime to the length (so the walk visits every cell before repeating)."""
    s = max(1, round(length * STRIDE))
    while math.gcd(s, length) != 1:
        s += 1
    return s


def schedule():
    """{suite: [cell identity, ...]} in the suites' schedule order."""
    return {s: list(seed_map.cells(s)) for s in SUITES}


def fingerprint(sched):
    h = hashlib.sha256(f"{MAPPING} {STRIDE}\n".encode("utf-8"))
    for s in SUITES:
        h.update(("\n".join([s] + sched[s]) + "\n\n").encode("utf-8"))
    return h.hexdigest()[:16]


def game_of(n, sched):
    """(suite, cell) of game number n."""
    suite = SUITES[n % len(SUITES)]
    cells = sched[suite]
    return suite, cells[(n // len(SUITES)) * stride(len(cells)) % len(cells)]


_OPTION_PLAN = {}
_STAR_HIRES = {}


def cell_command(suite, cell):
    """(harness arguments without --seeds, extra environment, match-up key) of a cell: what its
    suite runs for it."""
    f = cell.split()
    base = ["--tier", "3", "--no-abort", "--agent", "heuristic", "--heur-classes", "all"]
    env = {}
    if suite == "mirror":                       # sweep_worker.ps1: "<edition> <race> <scale>"
        ed, home, away, scale = f[0], f[1], f[1], f[2]
        args = []
    elif suite == "cross":                      # cross_worker.ps1: "<edition> <home> <away>"
        ed, home, away, scale = f[0], f[1], f[2], "1.0"
        args = []
    elif suite == "star":                       # star_worker.ps1: "<edition> <home> <hs> <away> <as>"
        ed, home, away, scale = f[0], f[1], f[3], "1.0"
        args = ["--home-star", f[2], "--away-star", f[4]]
    elif suite == "skill":                      # sksweep.py as cert_chain.ps1 calls it: 1.0, bias 0
        ed, home, away, scale = f[0], f[1], f[1], "1.0"
        args = ["--coverage-bias", "0", "--quiet"]
        if not _STAR_HIRES:
            with open(os.path.join(REPO, "data", "teams_skills", "star_hires.json"), encoding="utf-8") as fh:
                _STAR_HIRES.update(json.load(fh))
        star = _STAR_HIRES.get(ed, {}).get(home) if not ed.startswith("_") else None
        if star:
            args += ["--home-star", star]
    elif suite == "options":                    # options_gate.py -> gate.py "<ed>:<squad>[:<away>]"
        if not _OPTION_PLAN:
            for p in options_gate.plan():
                if p[8] is not None:
                    _OPTION_PLAN[p[0]] = p
        tag, _name, assignments, _skill, _stem, cell_env, cell_extra, ed, squad, star = _OPTION_PLAN[cell]
        home, _, away = squad.partition(":")
        away, scale = away or home, "1.0"
        args = cell_extra.split() + (["--home-star", star] if star else [])
        if assignments:
            env["FFB_GAME_OPTIONS"] = assignments
        env.update(cell_env)
    else:
        raise KeyError(f"soak: unknown suite {suite!r}")
    return (["--home", home, "--away", away, "--edition", ed, "--heur-scale", scale] + base + args, env,
            f"{ed} {home} {away}")


# --- small file helpers: plain open / write / close, retried while another process reads --------

def append_line(path, text):
    for _ in range(40):
        try:
            with open(path, "a", encoding="utf-8") as fh:
                fh.write(text + "\n")
            return
        except OSError:
            time.sleep(0.25)
    with open(path + ".lost", "a", encoding="utf-8") as fh:
        fh.write(text + "\n")


def read_lines(path):
    try:
        with open(path, encoding="utf-8", errors="replace") as fh:
            return fh.read().splitlines()
    except OSError:
        return []


def write_json(path, data):
    tmp = f"{path}.tmp{os.getpid()}"
    with open(tmp, "w", encoding="utf-8") as fh:
        json.dump(data, fh, indent=1)
    for _ in range(40):
        try:
            os.replace(tmp, path)
            return
        except OSError:
            time.sleep(0.25)
    raise OSError(f"cannot replace {path}")


def free_memory():
    if os.name != "nt":
        return MIN_FREE_MEMORY
    import ctypes

    class MemoryStatus(ctypes.Structure):
        _fields_ = [("dwLength", ctypes.c_ulong), ("dwMemoryLoad", ctypes.c_ulong)] + [
            (k, ctypes.c_ulonglong) for k in ("ullTotalPhys", "ullAvailPhys", "ullTotalPageFile", "ullAvailPageFile",
                                              "ullTotalVirtual", "ullAvailVirtual", "ullAvailExtendedVirtual")]
    st = MemoryStatus()
    st.dwLength = ctypes.sizeof(st)
    ctypes.windll.kernel32.GlobalMemoryStatusEx(ctypes.byref(st))
    return st.ullAvailPhys


def pid_alive(pid):
    if os.name != "nt":
        try:
            os.kill(pid, 0)
            return True
        except OSError:
            return False
    import ctypes
    h = ctypes.windll.kernel32.OpenProcess(0x1000, False, int(pid))  # QUERY_LIMITED_INFORMATION
    if not h:
        return False
    code = ctypes.c_ulong()
    ctypes.windll.kernel32.GetExitCodeProcess(h, ctypes.byref(code))
    ctypes.windll.kernel32.CloseHandle(h)
    return code.value == 259  # STILL_ACTIVE


def newest_pair(rev):
    """The newest frozen exe + jar in D:/ffb_star/bin for the revision (certNh = head, certN = base)."""
    rx = re.compile(r"ffb-parity-cert(\d+)" + ("h" if rev == "head" else "") + r"\.exe$")
    best = None
    for name in os.listdir(BIN):
        m = rx.match(name)
        jar = os.path.join(BIN, "ffb-ai-" + name[len("ffb-parity-"):-len(".exe")] + ".jar")
        if m and os.path.exists(jar) and (best is None or int(m.group(1)) > best[0]):
            best = (int(m.group(1)), os.path.join(BIN, name).replace("\\", "/"), jar.replace("\\", "/"))
    if not best:
        sys.exit(f"soak: no frozen {rev} pair in {BIN}; pass --exe and --jar")
    return best[1], best[2]


# --- one game ------------------------------------------------------------------------------------

def play(a, suite, cell, seed, game_dir, serve_dir):
    """Plays the game; returns (green, seconds, java word, detail)."""
    args, cell_env, _ = cell_command(suite, cell)
    # The persistent JVM reads the coverage bias ONCE (HeuristicDriver.COVERAGE_BIAS is a static
    # final, read at class load), so a server started on an unbiased game plays a biased cell
    # unbiased while Rust plays it biased: 35 false reds in the first 2,300 games (2026-12-23).
    # A biased cell gets its own server folder, so its JVM starts with the bias.
    bias = args[args.index("--coverage-bias") + 1] if "--coverage-bias" in args else "0"
    if bias != "0":
        serve_dir = f"{serve_dir}_bias{bias}"
    shutil.rmtree(game_dir, ignore_errors=True)
    os.makedirs(game_dir)
    # No FFB_* variable of the caller's shell reaches a game (options, bias, traces, a revision):
    # the game is its cell and the soak's own settings, nothing else.
    env = {k: v for k, v in os.environ.items() if not k.upper().startswith("FFB_")}
    env.update(PARITY_CP=a.jar, JAVA_TOOL_OPTIONS="-Xmx1g -XX:+UseSerialGC", PARITY_JVM_CORES="2",
               FFB_PARITY_ROOT=f"{game_dir}/root".replace("\\", "/"), FFB_JAVA_SERVE_DIR=serve_dir)
    if a.revision == "head":
        env["FFB_SERVER_REVISION"] = HEAD_REVISION
    env.update(cell_env)
    cmd = [sys.executable, "-I", os.path.join(HERE, "java_cache.py"), "run", "--cache", a.java_cache, "--",
           a.exe] + args + ["--seeds", f"{seed}-{seed}"]
    out = os.path.join(game_dir, "out.log")
    with open(os.path.join(game_dir, "command.txt"), "w", encoding="utf-8") as fh:
        fh.write(" ".join(cmd) + "\n" + "".join(f"{k}={env[k]}\n" for k in sorted(env)
                                                 if k.startswith(("FFB_", "PARITY_", "JAVA_TOOL"))))
    t0 = time.time()
    timed_out = False
    flags = getattr(subprocess, "BELOW_NORMAL_PRIORITY_CLASS", 0)
    # Output to a FILE, not a pipe: the worker's persistent JVM may inherit the handle (sksweep.py).
    with open(out, "w", encoding="utf-8", errors="replace") as fh:
        p = subprocess.Popen(cmd, cwd=REPO, env=env, stdin=subprocess.DEVNULL, stdout=fh, stderr=subprocess.STDOUT,
                             creationflags=flags)
        try:
            rc = p.wait(timeout=GAME_TIMEOUT)
        except subprocess.TimeoutExpired:
            timed_out = True
            if os.name == "nt":
                subprocess.run(["taskkill", "/T", "/F", "/PID", str(p.pid)], stdout=subprocess.DEVNULL,
                               stderr=subprocess.DEVNULL)
            else:
                p.kill()
            rc = p.wait()
    seconds = time.time() - t0
    lines = read_lines(out)

    def last(prefix, want=None):
        hits = [l for l in lines if l.startswith(prefix)]
        if want:
            return next((l for l in reversed(hits) if want in l), hits[-1] if hits else None)
        return hits[-1] if hits else None

    v = last("PARITY: ", "games match") or f"NO VERDICT exit={rc}"
    parts = [v] + [last(k) or f"{k}NONE" for k in ("REPORTS: ", "EVENTS: ", "STACK: ")]
    unhandled = sum(1 for l in lines if "UNHANDLED_DIALOG" in l)
    verdict = "  ".join(parts) + (f"  unhandled={unhandled}" if unhandled else "") + f"  seeds={seed}-{seed}"
    green = (not timed_out and strict(verdict, 1, False) and "games match" in v and "JAVA-CRASH" not in v
             and unhandled == 0)
    jc = next((l for l in lines if l.startswith("JAVA-CACHE ")), None)
    java = jc.split()[1] if jc else "none"
    fail = next((l.strip() for l in lines if FAIL_LINE.search(l)), "")
    detail = ("TIMEOUT  " if timed_out else "") + verdict + (f"  | {fail[:200]}" if fail and not green else "")
    return green, seconds, java, detail, (jc or "JAVA-CACHE none")


def repro_command(a, n):
    return (f"python -I scripts/soak.py --root {a.root} --name {a.name} --replay {n} --exe {a.exe} --jar {a.jar} "
            f"--revision {a.revision}")


# --- the run -------------------------------------------------------------------------------------

class Soak:
    def __init__(self, a, out, sched):
        self.a, self.out, self.sched = a, out, sched
        self.lock = threading.Lock()
        self.busy = set()                      # match-ups in play
        self.handed = 0
        self.state_path = os.path.join(out, "state.json")
        self.games_path = os.path.join(out, "games.txt")
        done = {int(l.split()[0]) for l in read_lines(self.games_path) if l.split() and l.split()[0].isdigit()}
        fp = fingerprint(sched)
        if os.path.exists(self.state_path):
            with open(self.state_path, encoding="utf-8") as fh:
                self.state = json.load(fh)
            if self.state.get("revision") != a.revision:
                sys.exit(f"soak: {out} is a {self.state.get('revision')} soak; --revision {a.revision} needs its own --name")
            if self.state.get("schedule") != fp:
                if not a.new_schedule:
                    sys.exit(f"soak: the suites' cell lists changed since {out} was started (schedule "
                             f"{self.state.get('schedule')} -> {fp}): game n now names another cell. Start a new "
                             f"--name, or pass --new-schedule to go on here (recorded games keep their line).")
                self.state.setdefault("schedule_changes", []).append({"at": self.state["next"], "schedule": fp})
                self.state["schedule"] = fp
        else:
            self.state = {"next": (max(done) + 1 if done else 0), "open": [], "revision": a.revision, "schedule": fp}
        # games handed out by a run that was killed: played first; anything already judged is done
        self.state["open"] = sorted(n for n in self.state.get("open", []) if n not in done)
        self.done = done
        self.save()

    def save(self):
        self.state["updated"] = time.strftime("%Y-%m-%d %H:%M:%S")
        write_json(self.state_path, self.state)

    def take(self, mine):
        """The next game number for a worker, or None when --games is reached. `mine` is the set
        of numbers this process is already playing."""
        with self.lock:
            if self.a.games is not None and self.handed >= self.a.games:
                return None
            pending = [n for n in self.state["open"] if n not in mine]
            if pending:
                n = pending[0]
            else:
                n = self.state["next"]
                while n in self.done:              # a games.txt line without its state update
                    n += 1
                self.state["next"] = n + 1
                self.state["open"].append(n)
                self.save()
            mine.add(n)
            self.handed += 1
            return n

    def finish(self, n, suite, cell, seed, green, seconds, java, detail, mine):
        a = self.a
        with self.lock:
            append_line(self.games_path, f"{n} {suite} {'/'.join(cell.split())} {seed} {'GREEN' if green else 'RED'} "
                                         f"{seconds:.0f} java={java}")
            append_line(os.path.join(self.out, "progress.txt"), f"{'OK' if green else 'BAD'} {n}")
            if not green:
                append_line(os.path.join(self.out, "reds.txt"),
                            f"{repro_command(a, n)}  # {n} {suite} {'/'.join(cell.split())} seed {seed}: {detail[:600]}")
            self.done.add(n)
            self.state["open"] = [m for m in self.state["open"] if m != n]
            self.save()
            mine.discard(n)
        print(f"{'OK ' if green else 'BAD'} {n} {suite} {'/'.join(cell.split())} seed={seed} {seconds:.0f}s java={java}",
              flush=True)

    def worker(self, k, mine):
        out, a = self.out, self.a
        serve_dir = f"{out}/jvm_w{k}"
        while True:
            if os.path.exists(os.path.join(out, "STOP")):
                return
            if os.path.exists(os.path.join(out, "PAUSE")):
                time.sleep(5)
                continue
            if free_memory() < MIN_FREE_MEMORY or shutil.disk_usage(out).free < MIN_FREE_DISK:
                time.sleep(30)
                continue
            n = self.take(mine)
            if n is None:
                return
            suite, cell = game_of(n, self.sched)
            seed = seed_map.soak_seed(n, a.revision)
            key = cell_command(suite, cell)[2]
            while True:                            # never two games of one match-up at once
                with self.lock:
                    if key not in self.busy:
                        self.busy.add(key)
                        break
                time.sleep(2)
            game_dir = f"{out}/games/{n}"
            try:
                green, seconds, java, detail, _ = play(a, suite, cell, seed, game_dir, serve_dir)
            except Exception as e:  # noqa: BLE001 -- a game that cannot be played is a red, not a dead soak
                green, seconds, java, detail = False, 0.0, "none", f"soak error: {e!r}"
            finally:
                with self.lock:
                    self.busy.discard(key)
            self.finish(n, suite, cell, seed, green, seconds, java, detail, mine)
            if green:
                shutil.rmtree(game_dir, ignore_errors=True)


def replay(a, out, sched):
    """--replay n: the game again, as recorded (games.txt) or as the schedule names it."""
    n = a.replay
    suite, cell = game_of(n, sched)
    seed = seed_map.soak_seed(n, a.revision)
    was = None
    for l in read_lines(os.path.join(out, "games.txt")):
        f = l.split()
        if len(f) >= 5 and f[0] == str(n):
            was = f
    if was:
        rec_cell = " ".join(was[2].split("/"))
        if (was[1], rec_cell, int(was[3])) != (suite, cell, seed):
            print(f"note: game {n} was recorded as {was[1]} {was[2]} seed {was[3]}; playing it as recorded "
                  f"(the schedule or --revision now gives {suite} {'/'.join(cell.split())} seed {seed})")
            suite, cell, seed = was[1], rec_cell, int(was[3])
    game_dir = f"{out}/replay/{n}"
    serve_dir = f"{out}/jvm_replay"
    green, seconds, java, detail, jc = play(a, suite, cell, seed, game_dir, serve_dir)
    line = f"{n} {suite} {'/'.join(cell.split())} {seed} {'GREEN' if green else 'RED'} {seconds:.0f} java={java}"
    append_line(os.path.join(out, "replays.txt"), f"{line} exe={os.path.basename(a.exe)}")
    print(("was    " + " ".join(was)) if was else "was    (not in games.txt)")
    print("replay " + line)
    print("       " + detail)
    print("       " + jc)
    print(f"       log: {game_dir}/out.log")
    return 0 if green else 1


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--name", required=True, help="the soak's directory under --root")
    ap.add_argument("--root", default="D:/ffb_soak")
    ap.add_argument("--revision", choices=("head", "base"), default="head",
                    help="head sets FFB_SERVER_REVISION=u14head (the suites' head runs), base leaves it unset")
    ap.add_argument("--exe", help="frozen ffb-parity exe (default: the newest pair of the revision in D:/ffb_star/bin)")
    ap.add_argument("--jar", help="frozen ffb-ai jar (default: the one frozen with the exe)")
    ap.add_argument("--workers", type=int, default=2)
    ap.add_argument("--games", type=int, default=None, help="stop after N games (default: endless)")
    ap.add_argument("--replay", type=int, default=None, help="play game number n again; nothing is recorded in games.txt")
    ap.add_argument("--java-cache", default=os.environ.get("FFB_JAVA_CACHE") or "D:/ffb_java_cache")
    ap.add_argument("--new-schedule", action="store_true",
                    help="go on in this root although the suites' cell lists changed")
    ap.add_argument("--show", type=int, default=None, metavar="N", help="print games 0..N-1 of the schedule and stop")
    a = ap.parse_args()
    if bool(a.exe) != bool(a.jar):
        ap.error("--exe and --jar go together (a frozen pair)")
    if not a.exe:
        a.exe, a.jar = newest_pair(a.revision)
    a.exe, a.jar, a.root = a.exe.replace("\\", "/"), a.jar.replace("\\", "/"), a.root.replace("\\", "/")
    for p in (a.exe, a.jar):
        if not os.path.isfile(p):
            sys.exit(f"soak: no file {p}")
    sched = schedule()
    if a.show is not None:
        for n in range(a.show):
            suite, cell = game_of(n, sched)
            print(n, suite, "/".join(cell.split()), seed_map.soak_seed(n, a.revision))
        return 0
    out = os.path.join(a.root, a.name).replace("\\", "/")
    os.makedirs(out, exist_ok=True)
    if a.replay is not None:
        return replay(a, out, sched)

    pid_path = os.path.join(out, "soak.pid")
    old = (read_lines(pid_path) or [""])[0].strip()
    if old.isdigit() and int(old) != os.getpid() and pid_alive(int(old)):
        sys.exit(f"soak: {out} is already being run by process {old}")
    with open(pid_path, "w", encoding="utf-8") as fh:
        fh.write(str(os.getpid()))
    if os.name == "nt":
        import ctypes
        k = ctypes.windll.kernel32
        k.SetPriorityClass(k.GetCurrentProcess(), 0x4000)  # BELOW_NORMAL: the children inherit it
    soak = Soak(a, out, sched)
    print(f"soak {out}: {a.revision} on {a.exe} + {a.jar}, {a.workers} workers, next game {soak.state['next']}, "
          f"{len(soak.state['open'])} unfinished, schedule {soak.state['schedule']}"
          + (f", {a.games} games" if a.games is not None else ""), flush=True)
    mine = set()
    threads = [threading.Thread(target=soak.worker, args=(k, mine), daemon=True) for k in range(1, max(1, a.workers) + 1)]
    for t in threads:
        t.start()
    try:
        while any(t.is_alive() for t in threads):
            time.sleep(1)
    except KeyboardInterrupt:
        print("soak: interrupted; the unfinished games stay in state.json and are played first next time", flush=True)
        return 130
    finally:
        try:
            os.remove(pid_path)
        except OSError:
            pass
    stopped = os.path.exists(os.path.join(out, "STOP"))
    lines = read_lines(os.path.join(out, "progress.txt"))
    print(f"soak {'stopped (STOP file)' if stopped else 'done'}: {len(lines)} games judged in {out}, "
          f"{sum(l.startswith('BAD') for l in lines)} red, next game {soak.state['next']}", flush=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
