"""Java-output cache for ffb-parity cells (user, 2026-12-21: "we need a stable test set to see that
we are progressing" -- with fixed seeds the Java side of a cell repeats run after run, so it is
played once and kept).

    python -I scripts/java_cache.py run [--cache DIR] [--mask M] [--cwd DIR] -- <ffb-parity.exe> <args...>
    python -I scripts/java_cache.py stats [--cache DIR]

`run` plays one cell exactly as `<exe> <args>` would, with the Java side served through this
script. It sets FFB_JAVA_SERVER for the harness to a port of its own (the persistent-JVM protocol of
FINISH_BACKLOG S1, ParityServe.java: one JSON request line, then "O"/"E" output lines and
"DONE <rc>"), so it works with every ffb-parity build that speaks S1, frozen ones included; the
harness itself is unchanged. For the request it computes a key from everything Java's output
depends on:

  * the jar: sha256 of its bytes (PARITY_CP, else the in-repo jar the harness would resolve);
  * the Java-side data: sha256 of every file under <server dir>/teams and <server dir>/rosters
    (HeadlessGameSetup loads both directories whole; a star cell's private server dir included)
    and of the skill policy file (FFB_SKILL_POLICY);
  * the java executable (path, size, mtime) and JAVA_TOOL_OPTIONS;
  * FFB_SERVER_REVISION, and every other FFB_* variable the request carries (game options, stars,
    coverage bias, inducement cash, cards, ...) except the path-only ones in PATH_ONLY;
  * the ParityRunner arguments: team ids, first seed, --seed-end, tier, ruleset, agent, scale,
    class mask (the output paths are reduced to their file names).

A key found complete in the cache (manifest, every file present, every file's sha256 right) is a
HIT: the Java logs are written where the harness expects them and the recorded output is replayed;
no JVM starts. Anything else is a MISS: the request goes to the worker's persistent JVM
(FFB_JAVA_SERVE_DIR, started here the way runner.rs starts it) and, when the batch returned rc 0
with a log for every seed, the outputs are stored. A partial or corrupt entry is a miss and is
replaced. A request that writes files elsewhere (client view, game state, server JSON dumps) is
passed through uncached (BYPASS).

After the harness exits one line says what Java was for this cell:
    JAVA-CACHE hit key=<12 hex> ...        (compared against the cache, no JVM)
    JAVA-CACHE miss stored key=<12 hex> ...
    JAVA-CACHE miss not-stored (<why>) ...
    JAVA-CACHE bypass (<why>)
    JAVA-CACHE none (...)                  (the harness ran Java itself: a traced run)
The suite workers copy the word after JAVA-CACHE into the verdict line as `java=<word>`.

The cache lives in D:/ffb_java_cache (--cache, or FFB_JAVA_CACHE; FFB_JAVA_CACHE=off disables
it): <key[:2]>/<key>/ with manifest.json, out.txt.gz (the recorded output lines) and one .gz per
Java log. An entry is written in a temp dir and renamed into place, so a killed run leaves no
half entry under a key. Nothing is stored while the disk has less than 5 GB free.
"""
import argparse
import gzip
import hashlib
import json
import os
import shutil
import socket
import subprocess
import sys
import tempfile
import threading
import time

DEFAULT_CACHE = "D:/ffb_java_cache"
VERSION = 1
MIN_FREE = 5 * 1024 ** 3
# FFB_* variables that carry only a path or a harness setting, never something Java plays by.
PATH_ONLY = {"FFB_PARITY_ROOT", "FFB_JAVA_SERVE_DIR", "FFB_JAVA_SERVER", "FFB_COVERAGE_JSON",
             "FFB_JAVA_CACHE", "FFB_SEED_COUNTER", "FFB_ALLOW_LARGE_SEED_RANGE",
             # hashed by content below
             "FFB_SKILL_POLICY", "FFB_SERVER_DIR"}
# FFB_* variables under which Java writes files besides its logs: such a cell is not cached.
SIDE_OUTPUT = ("FFB_CLIENT_VIEW_DIR", "FFB_GAMESTATE_DIR", "FFB_SKILL_DUMP", "FFB_CAPTURE_SERVER_JSON",
               "FFB_SERVER_DEBUG")
JAR_CANDIDATES = ["../ffb-java/ffb/ffb-ai/target/ffb-ai-jar-with-dependencies.jar",
                  "ffb-java/ffb/ffb-ai/target/ffb-ai-jar-with-dependencies.jar",
                  "ffb-ai/target/ffb-ai-jar-with-dependencies.jar"]


def read(path, mode="rb", **kw):
    """The whole file, the handle closed at once (Windows refuses to delete an open file)."""
    with open(path, mode, **kw) as f:
        return f.read()


def sha256_file(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def resolve_cp(cwd):
    """The jar the harness runs (runner.rs resolve_parity_cp)."""
    cp = os.environ.get("PARITY_CP")
    if cp:
        return cp
    for c in JAR_CANDIDATES:
        if os.path.exists(os.path.join(cwd, c)):
            return c
    return "ffb-ai-jar-with-dependencies.jar"


def jar_sha256(cache, jar):
    """sha256 of the jar's bytes, remembered per (path, size, mtime) in <cache>/_jar_sha256.json
    so a 200 MB jar is read once, not once per cell (a rebuilt jar has a new mtime)."""
    st = os.stat(jar)
    memo_path = os.path.join(cache, "_jar_sha256.json")
    ident = [os.path.abspath(jar).replace("\\", "/").lower(), st.st_size, st.st_mtime_ns]
    try:
        memo = json.loads(read(memo_path, "r", encoding="utf-8"))
    except (OSError, ValueError):
        memo = {}
    rec = memo.get(ident[0])
    if rec and rec[0] == ident[1] and rec[1] == ident[2]:
        return rec[2]
    digest = sha256_file(jar)
    memo[ident[0]] = [ident[1], ident[2], digest]
    try:
        os.makedirs(cache, exist_ok=True)
        tmp = f"{memo_path}.{os.getpid()}"
        with open(tmp, "w", encoding="utf-8") as f:
            json.dump(memo, f)
        os.replace(tmp, memo_path)
    except OSError:
        pass
    return digest


def text_sha256(path):
    """sha256 of an XML / JSON data file with CRLF read as LF: a git checkout with autocrlf writes
    the same commit with other line ends, which neither the XML parser (the XML spec normalises
    line ends) nor the JSON parser sees."""
    return hashlib.sha256(read(path).replace(b"\r\n", b"\n")).hexdigest()


def data_sha256(server_dir):
    """sha256 over every file Java's HeadlessGameSetup loads: <server_dir>/teams and /rosters."""
    h = hashlib.sha256()
    n = 0
    for sub in ("teams", "rosters"):
        base = os.path.join(server_dir, sub)
        for dirpath, dirnames, files in os.walk(base):
            dirnames.sort()
            for name in sorted(files):
                p = os.path.join(dirpath, name)
                rel = os.path.relpath(p, server_dir).replace("\\", "/")
                h.update(f"{rel}={text_sha256(p)}\n".encode())
                n += 1
    return f"{h.hexdigest()}:{n}"


def java_identity():
    java = shutil.which("java")
    if not java:
        return "none"
    st = os.stat(java)
    return f"{os.path.abspath(java)}:{st.st_size}:{st.st_mtime_ns}"


def plan(request, cwd, cache):
    """(key, material, outputs) for a request, or (None, reason, None) when it is not cacheable.
    outputs = [(file name in the entry, absolute target path)] for every seed's log and reports."""
    args = list(request.get("args", []))
    env = dict(request.get("env", {}))
    side = [v for v in SIDE_OUTPUT if v in env]
    if side:
        return None, f"{','.join(side)} set", None
    if len(args) < 5 or "{seed}" not in args[4]:
        return None, "request without a {seed} output template", None
    server_dir = os.path.join(cwd, args[0])
    if not os.path.isdir(server_dir):
        return None, f"server dir {args[0]} not found", None
    try:
        first = int(args[3])
        last = int(args[args.index("--seed-end") + 1]) if "--seed-end" in args else first
    except (ValueError, IndexError):
        return None, "unreadable seed range", None
    if last < first or last - first > 1000:
        return None, "seed range", None
    templates = [args[4]]
    if "--reports" in args:
        templates.append(args[args.index("--reports") + 1])
    jar = os.path.join(cwd, resolve_cp(cwd))
    if not os.path.isfile(jar):
        return None, f"jar {jar} not found", None
    keyed_args = ["<server_dir>"] + [os.path.basename(a) if "{seed}" in a else a for a in args[1:]]
    keyed_env = {k: v for k, v in sorted(env.items()) if k not in PATH_ONLY}
    policy = env.get("FFB_SKILL_POLICY")
    material = {
        "version": VERSION,
        "jar_sha256": jar_sha256(cache, jar),
        "data_sha256": data_sha256(server_dir),
        "skill_policy_sha256": text_sha256(policy) if policy and os.path.isfile(policy) else None,
        "java": java_identity(),
        "java_tool_options": os.environ.get("JAVA_TOOL_OPTIONS", ""),
        "server_revision": env.get("FFB_SERVER_REVISION", ""),
        "args": keyed_args,
        "env": keyed_env,
    }
    key = hashlib.sha256(json.dumps(material, sort_keys=True).encode()).hexdigest()
    outputs = []
    for s in range(first, last + 1):
        for t in templates:
            target = os.path.join(cwd, t.replace("{seed}", str(s)))
            outputs.append((os.path.basename(target), os.path.abspath(target)))
    return key, material, outputs


def entry_dir(cache, key):
    return os.path.join(cache, key[:2], key)


def load_entry(cache, key, material, outputs):
    """The cached (lines, rc, {name: bytes}, absent names), or None: a missing, partial or corrupt
    entry is a miss (a corrupt one is removed)."""
    d = entry_dir(cache, key)
    mf = os.path.join(d, "manifest.json")
    if not os.path.isfile(mf):
        return None
    try:
        m = json.loads(read(mf, "r", encoding="utf-8"))
        if m.get("key") != key or m.get("material") != material:
            raise ValueError("manifest does not match the key")
        files = {}
        for name, _ in outputs:
            if name in m["absent"]:
                continue
            rec = m["files"][name]
            data = gzip.decompress(read(os.path.join(d, name + ".gz")))
            if len(data) != rec["size"] or hashlib.sha256(data).hexdigest() != rec["sha256"]:
                raise ValueError(f"{name} does not match its manifest")
            files[name] = data
        raw = gzip.decompress(read(os.path.join(d, "out.txt.gz")))
        if hashlib.sha256(raw).hexdigest() != m["out_sha256"]:
            raise ValueError("out.txt does not match its manifest")
        lines = raw.decode("utf-8").split("\n")[:-1] if raw else []
        return lines, int(m["rc"]), files, set(m["absent"])
    except Exception as e:  # noqa: BLE001 -- any doubt is a miss
        sys.stderr.write(f"JAVA-CACHE corrupt entry {key[:12]} ({e}); removed\n")
        shutil.rmtree(d, ignore_errors=True)
        return None


def store_entry(cache, key, material, outputs, lines, rc):
    """Writes the entry; returns None or the reason it was not stored."""
    if rc != 0:
        return f"rc {rc}"
    if shutil.disk_usage(os.path.dirname(os.path.abspath(cache)) or cache).free < MIN_FREE:
        return "less than 5 GB free"
    files, absent = {}, []
    for name, target in outputs:
        if os.path.isfile(target) and os.path.getsize(target) > 0:
            files[name] = read(target)
        elif name.endswith("_java.jsonl"):
            return f"no Java log {name}"
        else:
            absent.append(name)
    final = entry_dir(cache, key)
    tmp = f"{final}.tmp{os.getpid()}"
    shutil.rmtree(tmp, ignore_errors=True)
    os.makedirs(tmp)
    rec = {}
    for name, data in files.items():
        with open(os.path.join(tmp, name + ".gz"), "wb") as f:
            f.write(gzip.compress(data, 6))
        rec[name] = {"size": len(data), "sha256": hashlib.sha256(data).hexdigest()}
    raw = "".join(line + "\n" for line in lines).encode("utf-8")
    with open(os.path.join(tmp, "out.txt.gz"), "wb") as f:
        f.write(gzip.compress(raw, 6))
    manifest = {"key": key, "material": material, "rc": rc, "files": rec, "absent": absent,
                "out_sha256": hashlib.sha256(raw).hexdigest(),
                "created": time.strftime("%Y-%m-%d %H:%M:%S")}
    with open(os.path.join(tmp, "manifest.json"), "w", encoding="utf-8") as f:
        json.dump(manifest, f, indent=1)
    shutil.rmtree(final, ignore_errors=True)  # a corrupt or partial entry under this key
    try:
        os.rename(tmp, final)
    except OSError:
        shutil.rmtree(tmp, ignore_errors=True)
        if not os.path.isfile(os.path.join(final, "manifest.json")):
            return "rename failed"
    return None


def restore(outputs, files, absent):
    for name, target in outputs:
        if name in absent:
            if os.path.exists(target):
                os.remove(target)  # a stale file from an earlier run must not be compared
            continue
        os.makedirs(os.path.dirname(target), exist_ok=True)
        tmp = f"{target}.tmp{os.getpid()}"
        with open(tmp, "wb") as f:
            f.write(files[name])
        os.replace(tmp, target)


# -- the worker's persistent JVM (runner.rs ensure_java_server, the same files and arguments) --

def jvm_args(cwd):
    a = ["-cp", resolve_cp(cwd)]
    cores = os.environ.get("PARITY_JVM_CORES", "").strip()
    if cores.isdigit() and int(cores) >= 1:
        a.append(f"-XX:ActiveProcessorCount={int(cores)}")
    return a + ["--add-opens", "java.base/java.util=ALL-UNNAMED"]


def alive(port):
    try:
        socket.create_connection(("127.0.0.1", int(port.strip())), timeout=0.5).close()
        return True
    except (OSError, ValueError):
        return False


def ensure_server(serve_dir, cwd, idle_ms):
    os.makedirs(serve_dir, exist_ok=True)
    port_file = os.path.join(serve_dir, "port")
    args_file = os.path.join(serve_dir, "jvm_args")
    jargs = jvm_args(cwd)
    wanted = "\x1f".join(jargs)
    try:
        port = read(port_file, "r")
        if read(args_file, "r", encoding="utf-8") == wanted and alive(port):
            return port.strip()
    except OSError:
        pass
    try:
        os.remove(port_file)
    except OSError:
        pass
    with open(args_file, "w", encoding="utf-8", newline="") as f:
        f.write(wanted)
    flags = 0x00000008 | 0x00000200 if os.name == "nt" else 0  # DETACHED, NEW_PROCESS_GROUP
    with open(os.path.join(serve_dir, "serve.out"), "w") as so, \
            open(os.path.join(serve_dir, "serve.err"), "w") as se:
        subprocess.Popen(["java"] + jargs + ["com.fumbbl.ffb.ai.parity.ParityRunner", "--serve-port", "0",
                                             "--port-file", port_file, "--idle-exit-ms", str(idle_ms)],
                         cwd=cwd, stdin=subprocess.DEVNULL, stdout=so, stderr=se,
                         creationflags=flags, close_fds=True)
    deadline = time.time() + 60
    while time.time() < deadline:
        try:
            port = read(port_file, "r")
            if alive(port):
                return port.strip()
        except OSError:
            pass
        time.sleep(0.1)
    raise RuntimeError(f"no Java server port in {port_file} after 60 s")


class Proxy:
    def __init__(self, cache, cwd, enabled):
        self.cache, self.cwd, self.enabled = cache, cwd, enabled
        self.sock = socket.socket()
        self.sock.bind(("127.0.0.1", 0))
        self.sock.listen(4)
        self.port = self.sock.getsockname()[1]
        self.status = []
        self.thread = threading.Thread(target=self.loop, daemon=True)
        self.thread.start()

    def loop(self):
        while True:
            try:
                conn, _ = self.sock.accept()
            except OSError:
                return
            try:
                self.handle(conn)
            except Exception as e:  # noqa: BLE001
                self.status.append(f"miss not-stored (proxy error: {e})")
            finally:
                conn.close()

    def handle(self, conn):
        rf = conn.makefile("rb")
        raw = rf.readline()
        if not raw:
            return
        request = json.loads(raw)
        key = None
        if self.enabled:
            key, material, outputs = plan(request, self.cwd, self.cache)
            if key is None:
                why = material
        else:
            why = "cache off"
        if key:
            hit = load_entry(self.cache, key, material, outputs)
            if hit:
                lines, rc, files, absent = hit
                restore(outputs, files, absent)
                payload = "".join(line + "\n" for line in lines) + f"DONE {rc}\n"
                conn.sendall(payload.encode("utf-8"))
                seeds = request["args"][3]
                self.status.append(f"hit key={key[:12]} seeds={seeds}.. ({len(files)} Java files from "
                                   f"{entry_dir(self.cache, key)}, no JVM)")
                return
        serve_dir = os.environ.get("FFB_JAVA_SERVE_DIR")
        idle = 600000
        if not serve_dir:
            serve_dir = os.path.join(tempfile.gettempdir(), f"ffb_java_cache_jvm_{os.getpid()}")
            idle = 60000
        port = ensure_server(serve_dir, self.cwd, idle)
        up = socket.create_connection(("127.0.0.1", int(port)))
        up.sendall(raw if raw.endswith(b"\n") else raw + b"\n")
        lines, rc = [], None
        for line in up.makefile("rb"):
            text = line.decode("utf-8", "replace").rstrip("\n")
            if text.startswith("DONE "):
                rc = int(text[5:].strip() or 1)
                break
            lines.append(text)
            conn.sendall(line if line.endswith(b"\n") else line + b"\n")
        up.close()
        if rc is None:
            self.status.append("miss not-stored (the Java server closed without DONE; the harness ran its own JVM)")
            return
        if key:
            why_not = store_entry(self.cache, key, material, outputs, lines, rc)
            self.status.append(f"miss stored key={key[:12]}" if why_not is None
                               else f"miss not-stored ({why_not}) key={key[:12]}")
        else:
            self.status.append(f"bypass ({why})")
        conn.sendall(f"DONE {rc}\n".encode("utf-8"))

    def close(self):
        self.sock.close()
        self.thread.join(timeout=30)


def set_own_affinity(mask):
    if os.name != "nt" or not mask:
        return
    try:
        import ctypes
        k = ctypes.windll.kernel32
        k.SetProcessAffinityMask(k.GetCurrentProcess(), int(mask, 0))
    except Exception:  # noqa: BLE001
        pass


def cmd_run(a, rest):
    cache = a.cache or os.environ.get("FFB_JAVA_CACHE") or DEFAULT_CACHE
    enabled = cache.lower() not in ("off", "none", "0")
    cwd = os.path.abspath(a.cwd or os.getcwd())
    set_own_affinity(a.mask)
    proxy = Proxy(cache, cwd, enabled)
    env = dict(os.environ, FFB_JAVA_SERVER=str(proxy.port))
    sys.stdout.flush()
    rc = subprocess.call(rest, cwd=cwd, env=env)
    proxy.close()
    st = proxy.status or ["none (the harness made no Java request: a traced run or a JVM of its own)"]
    for s in st:
        print(f"JAVA-CACHE {s}", flush=True)
    return rc


def cmd_stats(a):
    cache = a.cache or os.environ.get("FFB_JAVA_CACHE") or DEFAULT_CACHE
    n = size = games = 0
    for dirpath, _, files in os.walk(cache):
        if "manifest.json" in files and ".tmp" not in dirpath:
            n += 1
            m = json.loads(read(os.path.join(dirpath, "manifest.json"), "r", encoding="utf-8"))
            games += sum(1 for f in m["files"] if f.endswith("_java.jsonl"))
        size += sum(os.path.getsize(os.path.join(dirpath, f)) for f in files)
    print(f"{cache}: {n} entries, {games} games, {size / 1e6:.1f} MB"
          + (f", {size / games / 1e3:.0f} kB per game" if games else ""))


def main():
    argv = sys.argv[1:]
    rest = []
    if "--" in argv:
        i = argv.index("--")
        argv, rest = argv[:i], argv[i + 1:]
    ap = argparse.ArgumentParser()
    ap.add_argument("cmd", choices=["run", "stats"])
    ap.add_argument("--cache")
    ap.add_argument("--cwd")
    ap.add_argument("--mask", help="CPU affinity for this process, the harness and a JVM it starts")
    a = ap.parse_args(argv)
    if a.cmd == "stats":
        cmd_stats(a)
        return 0
    if not rest:
        ap.error("run needs -- <ffb-parity.exe> <args...>")
    return cmd_run(a, rest)


if __name__ == "__main__":
    sys.exit(main())
