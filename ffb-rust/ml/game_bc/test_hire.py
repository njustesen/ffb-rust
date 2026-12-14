"""Hiring star players and mercenaries at the buy prompt: record -> arrays -> model (fixtures, CPU).

A player for hire is one more sheet of the buy decision's own roster line and one more row of its
state, in reserve and standing on a square of its own; it is picked by that square (SPECIAL_TARGET),
as any player offered is. No new action, no new parameter: a checkpoint trained before these
records loads as it is and, asked without "hire", cannot hire.
"""
import os

import numpy as np
import pytest
import torch

from gfeatures import N_ACT, N_SQ, NS, T, TEAM, Roster, decode_action, encode
from gmodel import GamePolicy
from serve import decision_batch

HERE = os.path.dirname(os.path.abspath(__file__))
VOCAB = {"Block": 2, "Dodge": 3, "Loner": 4}
RESERVE = 0x09


def sheet(pid, side, **over):
    p = {"id": pid, "side": side, "nr": 1, "position_id": "lineman", "ma": 6, "st": 3, "ag": 3, "pa": 4, "av": 9,
         "skills": [], "cost": 50000, "niggling": 0, "injuries": [], "big_guy": False, "lineman": True}
    p.update(over)
    return p


def square(home, j):
    """decision_record::hire_square: column by column from the buying team's own end zone."""
    cx, y = divmod(j, 15)
    return [cx if home else 25 - cx, y]


def buy_record(home, candidates, y, team=11, gold=300000):
    """A buy decision before the game: both teams in the reserves box, `candidates` for hire."""
    me = "home" if home else "away"
    players = [sheet(f"h{i}", "home") for i in range(team)] + [sheet(f"a{i}", "away") for i in range(team)]
    rows = [[-1, -1, RESERVE, 6, 3, 3, 4, 9] for _ in players]
    hire = []
    for j, c in enumerate(candidates):
        hire.append(len(players))
        players.append(dict(c, side=me))
        rows.append(square(home, j) + [RESERVE, c["ma"], c["st"], c["ag"], c["pa"], c["av"]])
    line = {"t": "roster", "edition": "bb2025", "home": {"race": "human", "team_value": 1000000},
            "away": {"race": "orc", "team_value": 1100000}, "players": players}
    state = {"half": 0, "mode": "null", "home_playing": True, "weather": "Nice Weather", "turn": [0, 0],
             "score": [0, 0], "rerolls": [3, 3], "reroll_used": [False, False], "apothecaries": [1, 1],
             "bribes": [0, 0], "blitz_used": [False, False], "pass_used": [False, False],
             "handoff_used": [False, False], "foul_used": [False, False], "acted": [[], []], "ball": None,
             "ball_in_play": False, "ball_moving": False, "acting": None, "defender": None, "p": rows,
             "used_skills": {}, "temp_skills": {}}
    rec = {"t": "d", "k": "buy", "cmd": 7, "home": home, "s": state, "legal": ["bribes", "wizard"],
           "x": {"gold": gold, "bought": {}, "prices": {"bribes": 100000, "wizard": 150000}}}
    if hire:
        rec["hire"] = hire
        rec["x"]["hire_cost"] = [c.get("price", c["cost"]) for c in candidates]
    if y is not None:
        rec["y"] = {"hire": hire[y]} if isinstance(y, int) else y
    return line, rec


GRIFF = sheet("hire:star:griff", "home", position_id="griff", ma=7, st=4, ag=2, pa=3, av=9, skills=["Block", "Dodge"],
              cost=280000, lineman=False, hire="star", price=280000)
MERC = sheet("hire:mercenary:blitzer", "home", position_id="blitzer", ma=7, skills=["Block", "Loner"], cost=90000,
             lineman=False, hire="mercenary", price=120000)


def test_a_hire_is_a_player_picked_by_its_square():
    for home in (True, False):
        line, rec = buy_record(home, [GRIFF, MERC], y=1)
        roster = Roster(line, VOCAB)
        e, why = encode(rec, roster, VOCAB)
        assert e is not None, why
        legal = set(int(k) for k in e["legal"])
        # canonical squares: candidate j on column j // 15 of the buyer's own end, whichever side buys
        star, merc = T["SPECIAL_TARGET"] * N_SQ + 0, T["SPECIAL_TARGET"] * N_SQ + 1
        assert legal == {star, merc, NS["BUY_BRIBES"], NS["BUY_WIZARD"], NS["BUY_DONE"]}
        assert e["label"] == merc
        # the candidates are rows of the buyer's side with their own sheets, on those squares
        base = 0 if home else TEAM
        r_star, r_merc = base + 11, base + 12
        assert e["pxy"][r_star] == 0 and e["pxy"][r_merc] == 1
        assert (np.delete(e["pxy"], [r_star, r_merc]) == -1).all()
        assert roster.feats[r_star][6] == pytest.approx(280000 / 200000.0)          # the sheet's cost
        assert list(roster.skills[r_star][:2]) == [VOCAB["Block"], VOCAB["Dodge"]]
        assert list(roster.skills[r_merc][:2]) == [VOCAB["Block"], VOCAB["Loner"]]
        assert (e["pstate"][[r_star, r_merc]] & 0xFF == RESERVE).all() and e["pflag"][r_star][1] == 1
        # the reply the agent gets back names the candidate's square in real pitch coordinates
        assert decode_action(merc, home) == {"type": "SPECIAL_TARGET", "x": square(home, 1)[0], "y": 1}


def test_types_and_done_are_labelled_as_before_next_to_candidates():
    line, rec = buy_record(True, [GRIFF], y="wizard")
    e, _ = encode(rec, Roster(line, VOCAB), VOCAB)
    assert e["label"] == NS["BUY_WIZARD"]
    line, rec = buy_record(True, [GRIFF], y="done")
    e, _ = encode(rec, Roster(line, VOCAB), VOCAB)
    assert e["label"] == NS["BUY_DONE"] and T["SPECIAL_TARGET"] * N_SQ in e["legal"]


def test_a_record_without_hire_is_what_it_was():
    line, rec = buy_record(True, [], y="bribes")
    assert "hire" not in rec
    e, why = encode(rec, Roster(line, VOCAB), VOCAB)
    assert e is not None, why
    assert set(int(k) for k in e["legal"]) == {NS["BUY_BRIBES"], NS["BUY_WIZARD"], NS["BUY_DONE"]}
    assert e["label"] == NS["BUY_BRIBES"] and (e["pxy"] == -1).all()


def test_a_candidate_without_a_table_row_is_not_offered():
    # 31 players on the team: one row left, so the second candidate cannot be shown or chosen
    line, rec = buy_record(True, [GRIFF, MERC], y=1, team=31)
    e, why = encode(rec, Roster(line, VOCAB), VOCAB)
    assert e is None and "label outside" in why
    line, rec = buy_record(True, [GRIFF, MERC], y=0, team=31)
    e, why = encode(rec, Roster(line, VOCAB), VOCAB)
    assert e is not None, why
    assert T["SPECIAL_TARGET"] * N_SQ + 0 in e["legal"] and T["SPECIAL_TARGET"] * N_SQ + 1 not in e["legal"]


def test_a_hire_label_that_was_not_offered_is_dropped():
    line, rec = buy_record(True, [GRIFF], y=0)
    rec["y"] = {"hire": 3}                      # a team player, not a candidate: not on a square
    e, why = encode(rec, Roster(line, VOCAB), VOCAB)
    assert e is None and "label outside" in why


def answer(model, line, rec):
    roster = Roster(line, VOCAB)
    e, why = encode(rec, roster, VOCAB)
    assert e is not None, why
    with torch.no_grad():
        b = {k: torch.as_tensor(v) for k, v in decision_batch(e, roster).items()}
        logits = model.forward_play(b)[0]
    return logits, decode_action(int(logits.argmax()), bool(rec["home"]))


def test_the_model_scores_candidates_and_learns_to_hire():
    torch.manual_seed(0)
    model = GamePolicy(n_skills=8, ch=32, blocks=2)
    line, rec = buy_record(True, [GRIFF, MERC], y=None)
    logits, _ = answer(model, line, rec)
    assert logits.shape == (N_ACT,) and int(torch.isfinite(logits).sum()) == 5
    # the same two candidates in the other order: the label follows the SHEET, not the slot
    data = []
    for cands, y in (([GRIFF, MERC], 0), ([MERC, GRIFF], 1)):
        line, r = buy_record(True, cands, y=y)
        roster = Roster(line, VOCAB)
        e, _ = encode(r, roster, VOCAB)
        data.append(({k: torch.as_tensor(v) for k, v in decision_batch(e, roster).items()}, int(e["label"])))
    opt = torch.optim.Adam(model.parameters(), 3e-3)
    model.train()
    for _ in range(80):
        loss = sum(torch.nn.functional.cross_entropy(model.forward_play(b), torch.tensor([y])) for b, y in data)
        opt.zero_grad()
        loss.backward()
        opt.step()
    model.eval()
    for cands, slot in (([GRIFF, MERC], 0), ([MERC, GRIFF], 1)):
        line, r = buy_record(True, cands, y=None)
        _, reply = answer(model, line, r)
        assert reply == {"type": "SPECIAL_TARGET", "x": 0, "y": slot}


def test_no_new_parameters_and_an_old_request_cannot_hire(tmp_path):
    """What gtrain saves and serve loads: the state dict of a model built from the checkpoint's
    own hyper-parameters, strictly. Hiring adds nothing to it."""
    torch.manual_seed(1)
    hp = {"n_skills": 8, "ch": 32, "blocks": 2}
    path = str(tmp_path / "old.pt")
    torch.save({"model": GamePolicy(**hp).state_dict(), "hp": hp, "vocab": VOCAB, "epoch": 3}, path)
    ck = torch.load(path, map_location="cpu", weights_only=False)
    model = GamePolicy(**ck["hp"])
    model.load_state_dict(ck["model"])                       # strict
    model.eval()
    heads = {k.split(".")[0] for k in ck["model"]}
    assert heads == {"encoder", "used", "mixer", "geometry", "ring", "dugout", "gmlp", "stem", "blocks", "norm",
                     "play_sq", "play_ns", "form_sq", "form_skip"}
    # the request of an agent that does not hire (no "hire"): only types and "done" can come back
    line, rec = buy_record(True, [], y=None)
    logits, reply = answer(model, line, rec)
    assert int(torch.isfinite(logits).sum()) == 3 and reply["type"].startswith("BUY_")


@pytest.mark.parametrize("name", ["g12_dugout_norm/best.pt"])
def test_a_real_earlier_checkpoint_still_loads_and_buys(name):
    path = os.path.join(HERE, "runs", name)
    if not os.path.exists(path):
        pytest.skip("no such checkpoint on this machine")
    ck = torch.load(path, map_location="cpu", weights_only=False)
    model = GamePolicy(**ck["hp"])
    model.load_state_dict(ck["model"])                       # strict: same parameter shapes as ever
    model.eval()
    line, rec = buy_record(True, [], y=None)
    roster = Roster(line, ck["vocab"])
    e, why = encode(rec, roster, ck["vocab"])
    assert e is not None, why
    with torch.no_grad():
        b = {k: torch.as_tensor(v) for k, v in decision_batch(e, roster).items()}
        logits = model.forward_play(b)[0]
    assert decode_action(int(logits.argmax()), True)["type"].startswith("BUY_")
