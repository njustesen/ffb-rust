"""FINISH_BACKLOG R5.4e: Rust step files that write step JSON (`fn json_fields`) but never read it
back (`fn init_json_fields`). A reloaded step of that kind silently keeps its defaults
(StepKickoffAnimation lost `touchback` and caught a touchback ball).

Usage: python -I scripts/step_json_reader_gap.py
"""
from pathlib import Path

RUST = Path(__file__).resolve().parent.parent / "crates/ffb-engine/src/step"

missing = []
for p in sorted(RUST.rglob("*.rs")):
    src = p.read_text(encoding="utf-8", errors="replace")
    writers = src.count("fn json_fields(")
    readers = src.count("fn init_json_fields(")
    if writers > readers:
        missing.append(f"{p.relative_to(RUST).as_posix()}: {writers} writer(s), {readers} reader(s)")

print(f"step files with a writer but no reader: {len(missing)}")
for m in missing:
    print(" ", m)
