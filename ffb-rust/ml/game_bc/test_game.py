"""Fixtures-only checks of the full-game pipeline (seconds, CPU): record -> arrays -> model."""
import numpy as np
import torch

from gfeatures import (KINDS, N_ACT, N_DYN, N_GLOBALS, NS, P, S, T, TEAM, N_SQ, Roster, dyn_feats, encode,
                       flip_actions, flip_squares)
from gmodel import GamePolicy
from night import must_stop


def player(i, side):
    return {"id": f"{side}{i}", "side": side, "nr": i + 1, "position_id": "x", "ma": 6, "st": 3, "ag": 3, "pa": 4,
            "av": 9, "skills": ["Block"] if i == 0 else [], "cost": 50000, "niggling": 0, "injuries": [],
            "big_guy": False, "lineman": True}


def roster_line():
    return {"t": "roster", "edition": "bb2025", "home": {"race": "human", "team_value": 1000000},
            "away": {"race": "orc", "team_value": 1000000},
            "players": [player(i, "home") for i in range(12)] + [player(i, "away") for i in range(12)]}


def state(acting=None):
    rows = []
    for i in range(24):
        home = i < 12
        k = i % 12
        if k == 11:
            rows.append([-1, -1, 0x09, 6, 3, 3, 4, 9])                     # one reserve each
        else:
            rows.append([(12 if home else 13) - (k // 6 if home else -(k // 6)), 2 + k, 0x101, 6, 3, 3, 4, 9])
    return {"half": 1, "mode": "regular", "home_playing": True, "weather": "Nice Weather", "turn": [3, 2],
            "score": [1, 0], "rerolls": [2, 3], "reroll_used": [False, False], "apothecaries": [1, 0],
            "bribes": [0, 0], "blitz_used": [False, False], "pass_used": [False, False],
            "handoff_used": [False, False], "foul_used": [False, False], "acted": [[1], []], "ball": [12, 2],
            "ball_in_play": True, "ball_moving": False, "acting": acting, "defender": None, "p": rows,
            "used_skills": {"0": ["Block"]}, "temp_skills": {}}


ACTING = {"p": 0, "action": "Blitz", "move": 2, "gfi": False, "standing_up": False, "jumping": False,
          "has_moved": True, "has_blocked": False, "has_passed": False, "has_fouled": False}


def records():
    return [
        {"t": "d", "k": "turn", "cmd": 1, "home": True, "s": state(), "legal": [[0, ["MOVE", "BLOCK", "BLITZ"]], [2, ["MOVE"]]],
         "y": {"p": 0, "a": "BLITZ", "raw": "BLITZ_MOVE"}},
        {"t": "d", "k": "turn", "cmd": 2, "home": True, "s": state(), "legal": [[0, ["MOVE"]]], "y": {"end": True}},
        {"t": "d", "k": "move", "cmd": 3, "home": True, "s": state(ACTING), "legal": [[11, 1, 1.0], [10, 1, 1.0, 0.83]],
         "y": {"to": [10, 1], "risky": True, "short": True}, "bt": [12]},
        {"t": "d", "k": "block_die", "cmd": 4, "home": False, "s": state(ACTING), "legal": 2, "y": 1,
         "x": {"dice": [1, 6], "own": False, "defender": 12}},
        {"t": "d", "k": "follow_up", "cmd": 5, "home": True, "s": state(ACTING), "legal": None, "y": True},
        {"t": "d", "k": "pass_target", "cmd": 6, "home": False, "s": state(ACTING), "legal": None, "y": [20, 7]},
    ]


def encoded():
    vocab = {"Block": 2}
    roster = Roster(roster_line(), vocab)
    out = []
    for rec in records():
        e, why = encode(rec, roster, vocab)
        assert e is not None, why
        out.append(e)
    return roster, out


def test_encode_labels_and_mirror():
    _, e = encoded()
    assert e[0]["label"] == T["ACT_BLITZ"] * N_SQ + 12 * 15 + 2
    assert e[1]["label"] == NS["END_TURN"]
    # a direct risky step where a longer way round is safe: the coach chose "shortest route"
    assert e[2]["label"] == T["MOVE_SHORT"] * N_SQ + 10 * 15 + 1
    assert T["MOVE_TO"] * N_SQ + 10 * 15 + 1 in e[2]["legal"] and T["MOVE_SHORT"] * N_SQ + 11 * 15 + 1 not in e[2]["legal"]
    assert T["BLOCK_TARGET"] * N_SQ + 13 * 15 + 2 in e[2]["legal"]          # the blitz alternative
    assert NS["END_ACTION"] in e[2]["legal"]
    assert e[3]["label"] == NS["DIE_POW"] and len(e[3]["legal"]) == 2
    assert e[4]["label"] == NS["FOLLOW"]
    # an away decision is mirrored: x -> 25 - x
    assert e[5]["label"] == T["PASS_TO"] * N_SQ + (25 - 20) * 15 + 7
    assert e[5]["pxy"][0] == (25 - 12) * 15 + 2 and e[0]["pxy"][0] == 12 * 15 + 2
    assert e[0]["pxy"][TEAM] == 13 * 15 + 2 and e[0]["pxy"][11] == -1
    assert e[0]["glob"].shape == (N_GLOBALS,)


def test_flip_is_an_involution():
    a = np.array([0, 14, 389, 5 * N_SQ + 77, S * N_SQ + 3])
    assert (flip_actions(flip_actions(a)) == a).all()
    assert flip_actions(a)[0] == 14 and flip_actions(a)[-1] == a[-1]
    assert (flip_squares(np.array([-1, 0, 16])) == np.array([-1, 14, 28])).all()


def batch(flip=False):
    roster, enc = encoded()
    B = len(enc)
    stack = lambda k: np.stack([e[k] for e in enc])                           # noqa: E731
    legal = np.zeros((B, N_ACT), bool)
    prob = np.zeros((B, N_ACT), np.float32)
    for n, e in enumerate(enc):
        legal[n, e["legal"].astype(np.int64)] = True
        prob[n, e["legal"].astype(np.int64)] = e["prob"] / 255.0
    home = np.array([e["home"] for e in enc])
    acting = np.array([e["acting"] for e in enc])
    defender = np.array([e["defender"] for e in enc])
    ball = np.array([e["ball"] for e in enc])
    dyn = dyn_feats(stack("pstate"), stack("pstat").astype(np.float32), stack("pflag"), stack("pxy").astype(np.int64),
                    home, acting, defender, stack("actf"), ball)
    return {"dyn": dyn, "pxy": stack("pxy").astype(np.int64), "pused": stack("pused").astype(np.int64),
            "acting": acting, "ball": ball, "glob": stack("glob").astype(np.float32), "legal": legal, "prob": prob,
            "label": np.array([e["label"] for e in enc]), "r_feats": roster.feats[None],
            "r_skills": roster.skills[None].astype(np.int64), "r_inv": np.zeros(B, np.int64)}


def test_dyn_features():
    b = batch()
    d = b["dyn"]
    assert d.shape == (6, P, N_DYN)
    assert d[0, 0, 18] == 1 and d[0, TEAM, 18] == 0          # home decision: home rows are "own"
    assert d[3, 0, 18] == 0 and d[3, TEAM, 18] == 1          # away decision
    assert d[0, 0, 19] == 1                                   # carries the ball
    assert d[2, 0, 20] == 1 and d[0, 0, 20] == 0              # acting player
    assert d[0, 1, 22] == 1                                   # acted this turn
    assert d[0, 11, 5 + 6] == 1 and d[0, 0, 5] == 1           # reserve / standing


def test_model_forward_and_learns():
    torch.manual_seed(0)
    b = {k: torch.as_tensor(v) for k, v in batch().items()}
    model = GamePolicy(n_skills=4, ch=32, blocks=3)
    logits = model.forward_play(b)
    assert logits.shape == (6, N_ACT)
    assert torch.isfinite(logits[b["legal"]]).all() and torch.isinf(logits[~b["legal"]]).all()
    opt = torch.optim.Adam(model.parameters(), 3e-3)
    first = None
    for _ in range(60):
        loss = torch.nn.functional.cross_entropy(model.forward_play(b), b["label"])
        first = first or loss.item()
        opt.zero_grad()
        loss.backward()
        opt.step()
    assert loss.item() < 0.3 * first


def test_setup_path_shares_the_trunk():
    from features import BENCH, N_FEATS, N_GLOBALS as SG, P_MAX, K_MAX, N_ACT as SETUP_ACT
    torch.manual_seed(0)
    B = 3
    feats = torch.zeros(B, P_MAX, N_FEATS)
    feats[:, :12] = 0.5
    feats[:, 24:36] = 0.5
    board = torch.zeros(B, N_SQ, dtype=torch.long)
    board[:, 12 * 15 + 7] = 2                                 # table row 1 already placed
    legal = torch.zeros(B, SETUP_ACT, dtype=torch.bool)
    legal[:, :100] = True
    legal[:, N_SQ] = True
    b = {"feats": feats, "skills": torch.zeros(B, P_MAX, K_MAX, dtype=torch.long), "board": board,
         "cur": torch.tensor([1, 3, 4]), "legal": legal, "head": torch.tensor([0, 1, 1]),
         "globals": torch.zeros(B, SG), "own_bench": torch.zeros(B, BENCH, dtype=torch.long),
         "opp_bench": torch.zeros(B, BENCH, dtype=torch.long)}
    b["own_bench"][:, 0] = 3
    logits = GamePolicy(n_skills=4, ch=32, blocks=2).forward_setup(b)
    assert logits.shape == (B, SETUP_ACT)
    assert torch.isfinite(logits[legal]).all() and torch.isinf(logits[~legal]).all()


def test_compute_window():
    assert must_stop("08:00", "08:00") and must_stop("08:00", "13:30") and must_stop("08:00", "19:59")
    assert not must_stop("08:00", "20:00") and not must_stop("08:00", "23:10") and not must_stop("08:00", "07:59")
    assert not must_stop(None, "12:00")
    assert len(KINDS) == 9
