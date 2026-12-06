"""FINISH_BACKLOG R5.4e1: Java step classes whose toJsonValue adds keys, against the Rust step
file of the same name (edition dir preferred) that has no `fn json_fields`.

Usage: python -I scripts/step_json_gap.py
"""
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent.parent
JAVA = ROOT / "ffb-java/ffb/ffb-server/src/main/java/com/fumbbl/ffb/server/step"
RUST = ROOT / "ffb-rust/crates/ffb-engine/src/step"

def snake(name):
    return re.sub(r"(?<!^)(?=[A-Z])", "_", name).lower()

rust_files = {}
for p in RUST.rglob("*.rs"):
    rust_files.setdefault(p.stem, []).append(p)

missing, have = [], 0
for j in sorted(JAVA.rglob("Step*.java")):
    src = j.read_text(encoding="utf-8", errors="replace")
    m = re.search(r"toJsonValue\(\)\s*\{(.*?)return", src, re.S)
    if not m:
        continue
    keys = re.findall(r"(?:IServerJsonOption|IJsonOption)\.(\w+)\.addTo", m.group(1))
    if not keys:
        continue
    rel = j.relative_to(JAVA).parent.as_posix()  # e.g. bb2025/move
    stem = snake(j.stem)
    cands = rust_files.get(stem, [])
    # pick the candidate whose path matches the edition dir best
    ed = rel.split("/")[0]
    pick = [c for c in cands if f"/{ed}/" in c.as_posix().replace("\\", "/")] or cands
    if not pick:
        missing.append((rel, j.stem, "NO RUST FILE", keys))
        continue
    rs = pick[0].read_text(encoding="utf-8", errors="replace")
    if "fn json_fields" in rs:
        have += 1
    else:
        missing.append((rel, j.stem, pick[0].relative_to(RUST).as_posix(), keys))

print(f"with json_fields: {have}; missing: {len(missing)}")
for rel, name, rs, keys in missing:
    print(f"{rel}/{name} -> {rs}: {','.join(keys)}")
