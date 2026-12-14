"""Inference server for the Rust ModelAgent: JSON lines in on stdin, one JSON line out per request.

    python serve.py --ckpt runs/g1/best.pt [--temperature 0]

Requests (the record shapes of `ffb-replay decisions`, without the label):
    {"t":"roster", ...}                 remembered for the decisions that follow; no reply
    {"t":"d","k":KIND,"home":..,"s":..,"legal":..}
                                        -> {"type":"MOVE_TO","x":..,"y":..,"p":prob} (real pitch coordinates)
                                           or {"type":"END_TURN","p":..}, or {"error":..}
    {"t":"setup","record":<setup record>,"side":"home"|"away"}
                                        -> {"place":[[player id, x, y], ...]}
    {"t":"quit"}
"""
from __future__ import annotations

import argparse
import json
import os
import sys
import time

import numpy as np
import torch

from gfeatures import N_ACT, NS, Roster, decode_action, dyn_feats, encode, pick_slots
from gmodel import GamePolicy


class SetupView(torch.nn.Module):
    """The formation heads behind the call signature ml/setup_bc expects of a model."""

    def __init__(self, model):
        super().__init__()
        self.model = model

    def forward(self, b):
        return self.model.forward_setup(b)


def pick_reply(logp, slots: list[int], chosen: int) -> dict:
    """The reply to a pick question: the index of the option whose action was chosen, and the
    probability of every option (the engine takes the most probable ones when it needs several)."""
    first = NS["PICK_0"]
    probs = [round(float(logp[first + sl].exp()), 4) if sl >= 0 else 0.0 for sl in slots]
    i = slots.index(chosen - first) if chosen - first in slots else int(np.argmax(probs))
    return {"type": "PICK", "i": i, "probs": probs}


def decision_batch(e: dict, roster: Roster) -> dict:
    one = lambda v: np.asarray(v)[None]                                   # noqa: E731
    legal = np.zeros((1, N_ACT), bool)
    prob = np.zeros((1, N_ACT), np.float32)
    keys = e["legal"].astype(np.int64)
    legal[0, keys] = True
    prob[0, keys] = e["prob"] / 255.0
    pxy = one(e["pxy"]).astype(np.int64)
    acting, defender, ball = one(e["acting"]), one(e["defender"]), one(e["ball"])
    dyn = dyn_feats(one(e["pstate"]), one(e["pstat"]).astype(np.float32), one(e["pflag"]), pxy,
                    one(e["home"]).astype(bool), acting, defender, one(e["actf"]), ball, one(e["subject"]))
    return {"dyn": dyn, "pxy": pxy, "pused": one(e["pused"]).astype(np.int64), "acting": acting, "ball": ball,
            "glob": one(e["glob"]).astype(np.float32), "legal": legal, "prob": prob,
            "r_feats": roster.feats[None], "r_skills": roster.skills[None].astype(np.int64),
            "r_inv": np.zeros(1, np.int64), "kind": one(e["kind"]).astype(np.int64),
            # g15 (gfeatures, gtrain.collate): pass target, inducement head inputs
            "tgt": one(e["tgt"]).astype(np.int64), "buyx": one(e["buyx"]).astype(np.float32),
            "pcost": one(e["pcost"]).astype(np.float32)}


def serve_tcp(port: int, model, setup_view, vocab, device, max_batch: int, temperature: float = 0.0, seed: int = 0):
    """One model for many games: every connection is one agent (its own roster), speaking the same
    JSON lines as stdin/stdout mode. Decisions from all connections are answered in batches -- the
    forward pass is 95% of a decision's cost and a batch costs little more than one -- the most
    likely action, or with `temperature` > 0 one sampled from the policy at that temperature."""
    import queue
    import socketserver
    import threading

    pending: queue.Queue = queue.Queue()
    setup_lock = threading.Lock()
    gen = torch.Generator(device="cpu").manual_seed(seed)

    def worker():
        while True:
            items = [pending.get()]
            while len(items) < max_batch:
                try:
                    items.append(pending.get(timeout=0.0005 if len(items) < 4 else 0))
                except queue.Empty:
                    break
            try:
                parts = [decision_batch(e, roster) for e, roster, _, _ in items]
                b = {k: np.concatenate([p[k] for p in parts]) for k in parts[0] if k != "r_inv"}
                b["r_inv"] = np.arange(len(items), dtype=np.int64)       # one roster row per request
                with torch.no_grad():
                    t = {k: torch.as_tensor(v).to(device) for k, v in b.items()}
                    logp = torch.log_softmax(model.forward_play(t).float(), -1)
                    if temperature > 0:
                        probs = torch.softmax(logp / temperature, -1).cpu()
                        best = torch.multinomial(probs, 1, generator=gen).squeeze(1).numpy()
                    else:
                        best = logp.argmax(-1).cpu().numpy()
                    p = logp.max(-1).values.exp().cpu().numpy()
                for i, (e, _, home, slot) in enumerate(items):
                    if "_slots" in e:
                        reply = pick_reply(logp[i].cpu(), e["_slots"], int(best[i]))
                    else:
                        reply = decode_action(int(best[i]), home)
                    reply["p"] = round(float(p[i]), 4)
                    slot.append(reply)
            except Exception as ex:  # noqa: BLE001
                for *_, slot in items:
                    slot.append({"error": f"{type(ex).__name__}: {ex}"})
            for *_, slot in items:
                slot.done.set()

    class Slot(list):
        def __init__(self):
            super().__init__()
            self.done = threading.Event()

    class Handler(socketserver.StreamRequestHandler):
        def handle(self):
            roster = None
            for raw in self.rfile:
                line = raw.decode("utf-8").strip()
                if not line:
                    continue
                req = json.loads(line)
                kind = req.get("t")
                if kind == "quit":
                    break
                if kind == "roster":
                    roster = Roster(req, vocab)
                    continue
                try:
                    if kind == "setup":
                        from watch import set_up                           # ml/setup_bc
                        with setup_lock, torch.no_grad():
                            steps, _ = set_up(setup_view, vocab, req["record"], req["side"], device, temperature,
                                              seed=int(torch.randint(0, 2**31 - 1, (1,), generator=gen)))
                        reply = {"place": [[s["id"], s["to"][0], s["to"][1]] for s in steps if "to" in s]}
                    else:
                        e, why = encode(req, roster, vocab)
                        if e is None:
                            reply = {"error": why}
                        else:
                            if req.get("k") == "pick":
                                e["_slots"] = pick_slots(req["x"])
                            slot = Slot()
                            pending.put((e, roster, bool(req["home"]), slot))
                            slot.done.wait()
                            reply = slot[0]
                except Exception as ex:  # noqa: BLE001
                    reply = {"error": f"{type(ex).__name__}: {ex}"}
                self.wfile.write((json.dumps(reply) + "\n").encode("utf-8"))
                self.wfile.flush()

    class Server(socketserver.ThreadingTCPServer):
        allow_reuse_address = True
        daemon_threads = True

    threading.Thread(target=worker, daemon=True).start()
    with Server(("127.0.0.1", port), Handler) as server:
        print(json.dumps({"ready": True, "port": port}), flush=True)
        server.serve_forever()


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--ckpt", required=True)
    ap.add_argument("--temperature", type=float, default=0.0, help="0 = always the most likely action")
    ap.add_argument("--seed", type=int, default=0)
    ap.add_argument("--device", default="auto", choices=["auto", "cpu", "cuda"])
    ap.add_argument("--listen", type=int, default=0,
                    help="serve many games at once on this local TCP port, batching their decisions "
                         "(greedy only; the games connect through serve_client.py)")
    ap.add_argument("--max-batch", type=int, default=32)
    ap.add_argument("--log-prefix", default=None,
                    help="also write every decision's distribution to <prefix>.<pid>.jsonl (policy_video.py)")
    args = ap.parse_args()
    log = open(f"{args.log_prefix}.{os.getpid()}.jsonl", "w") if args.log_prefix else None
    sides = []
    # one decision at a time is fast enough on the CPU, and leaves the GPU to a training run
    device = torch.device(args.device if args.device != "auto" else "cuda" if torch.cuda.is_available() else "cpu")
    if device.type == "cpu":
        torch.set_num_threads(2)
    ck = torch.load(args.ckpt, map_location=device, weights_only=False)
    model = GamePolicy(**ck["hp"]).to(device)
    model.load_state_dict(ck["model"])
    model.eval()
    vocab = ck["vocab"]
    setup_view = SetupView(model)
    gen = torch.Generator(device="cpu").manual_seed(args.seed)
    roster = None
    if args.listen:
        serve_tcp(args.listen, model, setup_view, vocab, device, args.max_batch, args.temperature, args.seed)
        return
    print(json.dumps({"ready": True, "epoch": ck["epoch"]}), flush=True)

    prof = {"parse": 0.0, "encode": 0.0, "batch": 0.0, "forward": 0.0, "n": 0}
    for line in sys.stdin:
        line = line.strip()
        if not line:
            continue
        tp = time.perf_counter()
        req = json.loads(line)
        prof["parse"] += time.perf_counter() - tp
        kind = req.get("t")
        if kind == "quit":
            if os.environ.get("FFB_SERVE_PROFILE") and prof["n"]:
                n = prof["n"]
                print("serve profile, ms per decision: " + ", ".join(
                    f"{k} {1000 * prof[k] / n:.1f}" for k in ("parse", "encode", "batch", "forward")) + f" ({n} decisions)",
                    file=sys.stderr, flush=True)
            break
        if kind == "roster":
            roster = Roster(req, vocab)
            sides = [p["side"] == "home" for p in req["players"]]
            continue
        try:
            if kind == "setup":
                from watch import set_up                                   # ml/setup_bc
                steps, _ = set_up(setup_view, vocab, req["record"], req["side"], device, args.temperature,
                                  seed=args.seed)
                reply = {"place": [[s["id"], s["to"][0], s["to"][1]] for s in steps if "to" in s]}
                if log:
                    # one line per placement step: the formation head's distribution over squares
                    board = {p["id"]: [p.get("x", -1), p.get("y", -1), p.get("side") == "home"]
                             for p in req["record"]["players"] if p.get("state") == "STANDING" or p.get("side") != req["side"]}
                    names = {p["id"]: p.get("position_id", "").split(".")[-1].replace("_", " ") for p in req["record"]["players"]}
                    placed = 0
                    for s in steps:
                        acts = [["PLACE", x, y, p] for x, y, p in s["heat"]] + [["SKIP", -1, -1, s["skip"]]]
                        chosen = ({"type": "PLACE", "x": s["to"][0], "y": s["to"][1], "p": s["p"]} if "to" in s
                                  else {"type": "SKIP", "p": s["skip"]})
                        log.write(json.dumps({
                            # the placements are applied one engine action each: step i shows after i of them
                            "pos": req.get("pos", 0) + placed, "k": "setup", "home": req["side"] == "home", "acts": acts,
                            "chosen": chosen, "n_legal": len(acts), "label": names.get(s["id"], "player"),
                            "formation": req.get("kind"),
                            "players": [v for v in board.values() if v[0] is not None and v[0] >= 0], "ball": None,
                            "acting": None,
                        }) + "\n")
                        if "to" in s:
                            board[s["id"]] = [s["to"][0], s["to"][1], req["side"] == "home"]
                            placed += 1
                    log.flush()
            else:
                t0 = time.perf_counter()
                e, why = encode(req, roster, vocab)
                if e is None:
                    reply = {"error": why}
                else:
                    t1 = time.perf_counter()
                    with torch.no_grad():
                        b = {k: torch.as_tensor(v).to(device) for k, v in decision_batch(e, roster).items()}
                        t2 = time.perf_counter()
                        logits, v = model.forward_play(b, values=True)
                        logp = torch.log_softmax(logits[0].float().cpu(), -1)
                        # outcome heads: [game, half, drive] x [worse, level, better] for the decider
                        outcome = None if v is None else torch.softmax(v[0].float().cpu(), -1).tolist()
                    t3 = time.perf_counter()
                    prof["encode"] += t1 - t0
                    prof["batch"] += t2 - t1
                    prof["forward"] += t3 - t2
                    prof["n"] += 1
                    if args.temperature > 0:
                        a = int(torch.multinomial(torch.softmax(logp / args.temperature, -1), 1, generator=gen))
                    else:
                        a = int(logp.argmax())
                    reply = (pick_reply(logp, pick_slots(req["x"]), a) if req.get("k") == "pick"
                             else decode_action(a, bool(req["home"])))
                    reply["p"] = round(float(logp[a].exp()), 4)
                    if log:
                        home = bool(req["home"])
                        p = logp.exp().numpy()
                        acts = []
                        for i in np.nonzero(p >= 0.002)[0]:
                            d = decode_action(int(i), home)
                            acts.append([d["type"], d.get("x", -1), d.get("y", -1), round(float(p[i]), 4)])
                        s = req["s"]
                        log.write(json.dumps({
                            "pos": req.get("pos", 0), "k": req["k"], "home": home, "acts": acts,
                            "chosen": dict(decode_action(a, home), p=reply["p"]) if req.get("k") == "pick" else reply,
                            "n_legal": int(len(e["legal"])), "players": [[r[0], r[1], bool(h)] for r, h in zip(s["p"], sides)],
                            "ball": s.get("ball"), "acting": (s.get("acting") or {}).get("p"), "x": req.get("x"),
                            "values": None if outcome is None else [[round(x, 4) for x in row] for row in outcome],
                        }) + "\n")
                        log.flush()
        except Exception as ex:  # noqa: BLE001  -- the agent falls back to the scripted one
            reply = {"error": f"{type(ex).__name__}: {ex}"}
        print(json.dumps(reply), flush=True)


if __name__ == "__main__":
    main()
