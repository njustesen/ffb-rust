"""U1.1: our local engine patches on the upstream base, as a git patch series.

Creates branch `local-hooks` in a checkout of the upstream base (D:/ffb_scratch/u11_base) with one
commit per group below, each file taken from our HEAD (git blob, so line endings are upstream's),
then writes `git format-patch` output to ffb-java/upstream_patches/. U1.4 rebases this branch onto
the upstream head. Read-only on our repository.

Usage: python -I scripts/upstream_patches.py --ours <repo> --base-dir D:/ffb_scratch/u11_base
"""
import argparse
import os
import subprocess

S = "ffb-server/src/main/java/com/fumbbl/ffb/server/"
C = "ffb-common/src/main/java/com/fumbbl/ffb/"
GROUPS = [
    ("Harness hook: seeded RNG delegate and call counter (parity dice)",
     [S + "util/rng/Fortuna.java", S + "DiceRoller.java"]),
    ("Harness hook: step-chain depth guard for MCTS rollouts (off unless enabled per thread)",
     [S + "GameState.java"]),
    ("Debug output only: parity probes (stderr; most behind ffb.parityDebug / FFB_TRACE / FFB_ET_TRACE)",
     [C + "mechanics/mixed/StatsMechanic.java", S + "inducements/mixed/prayers/PlayerSelector.java",
      S + "step/bb2016/StepApplyKickoffResult.java", S + "step/bb2020/StepApplyKickoffResult.java",
      S + "step/bb2025/StepEndTurn.java", S + "step/bb2025/kickoff/StepApplyKickoffResult.java",
      S + "step/bb2025/kickoff/StepKickoffScatterRoll.java", S + "step/bb2025/move/StepGoForIt.java",
      S + "step/bb2025/move/StepPickUp.java", S + "step/bb2025/shared/StepCatchScatterThrowIn.java",
      S + "step/mixed/pass/StepPassBlock.java", S + "step/mixed/start/StepSpectators.java"]),
    ("Upstream 421834c89 (2026-04-17) 'Reference correct generator': bb2025 StepEndFouling uses the bb2025 Move",
     [S + "step/bb2025/foul/StepEndFouling.java"]),
    ("Local: Prehensile Tail counted for the DodgeContext's acting player, 0 when none "
     "(engine-neutral: every engine site passes game.getActingPlayer())",
     [C + "factory/DodgeModifierFactory.java"]),
]


def git(repo, *args, **kw):
    return subprocess.run(["git", "-C", repo] + list(args), check=True, capture_output=True, **kw).stdout


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--ours", required=True)
    ap.add_argument("--base-dir", required=True)
    a = ap.parse_args()
    git(a.base_dir, "checkout", "-q", "-B", "local-hooks")
    for msg, files in GROUPS:
        for f in files:
            blob = git(a.ours, "show", "HEAD:ffb-java/ffb/" + f)
            with open(os.path.join(a.base_dir, f), "wb") as fh:
                fh.write(blob)
        git(a.base_dir, "add", *files)
        git(a.base_dir, "-c", "user.name=ffb-rust", "-c", "user.email=ffb-rust@localhost",
            "commit", "-q", "-m", msg)
    out = os.path.join(a.ours, "ffb-java", "upstream_patches")
    os.makedirs(out, exist_ok=True)
    base = git(a.base_dir, "rev-parse", "HEAD~%d" % len(GROUPS), text=True).strip()
    print(git(a.base_dir, "format-patch", "-o", out, base, text=True))
    print("unpatched engine files left:",
          git(a.base_dir, "status", "--porcelain", text=True).strip() or "none")


if __name__ == "__main__":
    main()
