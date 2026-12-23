"""Where a certification's run folders and chain logs live: <checkout root>/runs/ (U9.7).

    runs/mirror_<cert>/scratch/   runs/cross_<cert>/scratch/   runs/starjobs_<cert>/scratch/
    runs/bias_<cert>/scratch/     runs/<cert>_chain.log, runs/<cert>_view_*.log, ...

Until 2026-12-23 they lay in the checkout root itself. cert_chain.ps1 writes them ($runs),
cert_tally.py, seed_map.py --check, census.py and fix_round.py read them through RUNS.
FFB_RUNS_DIR names another directory (the checkout root itself gives the old layout).

The job files (crossjobs_cert2/, starjobs_full/, ffb-rust/sweepjobs/) are schedule inputs, not run
output: they stay where they are (seed_map.JOBS_OUTER).
"""
import os

HERE = os.path.dirname(os.path.abspath(__file__))
OUTER = os.path.dirname(os.path.dirname(HERE))       # the checkout root (holds ffb-rust/, ffb-java/)
RUNS = os.environ.get("FFB_RUNS_DIR") or os.path.join(OUTER, "runs")


def runs_of(outer):
    """The runs directory of another checkout root."""
    return os.path.join(outer, "runs")
