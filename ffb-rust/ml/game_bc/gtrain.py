"""Train the full-game policy by behavioural cloning.

    python gtrain.py --shards D:/ffb_game_bc/shards --out runs/g1 --epochs 3 --resume

Play decisions come from the shards (build.py); every --setup-every play batches one batch of
kick-off formation steps from ml/setup_bc is trained through the formation heads of the same
model. Resumable (`--resume`), and it stops by itself at --stop-at (compute window, night.py).
A checkpoint `epoch_NN.pt` is kept per epoch so each can be played against the scripted agent.
"""
from __future__ import annotations

import argparse
import collections
import glob
import json
import math
import os
import time

import numpy as np
import torch
import torch.nn.functional as F

from gfeatures import KINDS, N_ACT, P, dyn_feats, flip_actions, flip_squares
from gmodel import VALUE_HEADS, GamePolicy
from night import must_stop

HERE = os.path.dirname(os.path.abspath(__file__))
SPLITS = {"train": 0, "val": 1, "test": 2}


class Shard:
    def __init__(self, path: str):
        z = np.load(path)
        self.a = {k: z[k] for k in z.files}

    def indices(self, split: str) -> np.ndarray:
        return np.nonzero(self.a["split"] == SPLITS[split])[0]

    def collate(self, idx: np.ndarray, flip: bool) -> dict:
        a = self.a
        B = len(idx)
        legal = np.zeros((B, N_ACT), bool)
        prob = np.zeros((B, N_ACT), np.float32)
        label = a["label"][idx].astype(np.int64)
        for n, i in enumerate(idx):
            lo, hi = a["offsets"][i], a["offsets"][i + 1]
            keys = a["legal"][lo:hi].astype(np.int64)
            if flip:
                keys = flip_actions(keys)
            legal[n, keys] = True
            prob[n, keys] = a["prob"][lo:hi] / 255.0
        pxy, ball = a["pxy"][idx].astype(np.int64), a["ball"][idx].astype(np.int64)
        if flip:
            label, pxy, ball = flip_actions(label), flip_squares(pxy), flip_squares(ball)
        home = a["home"][idx].astype(bool)
        acting, defender = a["acting"][idx].astype(np.int64), a["defender"][idx].astype(np.int64)
        dyn = dyn_feats(a["pstate"][idx], a["pstat"][idx].astype(np.float32), a["pflag"][idx], pxy, home, acting,
                        defender, a["actf"][idx], ball,
                        a["subject"][idx].astype(np.int64) if "subject" in a else None)
        rosters, inv = np.unique(a["roster"][idx], return_inverse=True)
        out = {
            "dyn": dyn, "pxy": pxy, "pused": a["pused"][idx].astype(np.int64), "acting": acting, "ball": ball,
            "glob": a["glob"][idx].astype(np.float32), "legal": legal, "prob": prob, "label": label,
            "kind": a["kind"][idx].astype(np.int64),
            "r_feats": a["r_feats"][rosters], "r_skills": a["r_skills"][rosters].astype(np.int64), "r_inv": inv,
        }
        if "tgt" in a:                                    # g15: pass target, inducement head inputs
            tgt = a["tgt"][idx].astype(np.int64)
            out["tgt"] = flip_squares(tgt) if flip else tgt
            out["buyx"] = a["buyx"][idx].astype(np.float32)
            out["pcost"] = a["pcost"][idx].astype(np.float32)
        if "v_game" in a:                                 # outcome labels (build.annotate_outcomes)
            out["v"] = np.stack([a["v_game"][idx], a["v_half"][idx], a["v_drive"][idx]], 1).astype(np.int64)
        return out


def to_torch(batch: dict, device) -> dict:
    return {k: torch.as_tensor(v).to(device, non_blocking=True) for k, v in batch.items()}


def play_batches(files, split, rng, size, augment):
    order = rng.permutation(len(files)) if augment else np.arange(len(files))
    for f in order:
        shard = Shard(files[f])
        idx = shard.indices(split)
        if augment:
            idx = rng.permutation(idx)
        for lo in range(0, len(idx), size):
            yield shard.collate(idx[lo:lo + size], flip=augment and rng.random() < 0.5)


def count(files, split) -> int:
    return int(sum((np.load(f)["split"] == SPLITS[split]).sum() for f in files))


@torch.no_grad()
def evaluate(model, files, split, device, size=256) -> dict:
    """Loss and top-1 accuracy per decision kind on fixed (unaugmented) batches."""
    model.eval()
    tot = collections.defaultdict(lambda: [0.0, 0.0, 0])
    vtot = np.zeros((len(VALUE_HEADS), 2))               # per outcome head: summed nll, hits
    vcount = np.zeros((len(VALUE_HEADS), 3))             # per outcome head: how often each class occurs
    rng = np.random.default_rng(0)
    for b in play_batches(files, split, rng, size, augment=False):
        t = to_torch(b, device)
        logits, v = model.forward_play(t, values=True)
        if v is not None and "v" in t:
            for i in range(len(VALUE_HEADS)):
                vtot[i, 0] += F.cross_entropy(v[:, i], t["v"][:, i], reduction="sum").item()
                vtot[i, 1] += (v[:, i].argmax(-1) == t["v"][:, i]).sum().item()
                vcount[i] += np.bincount(b["v"][:, i], minlength=3)[:3]
        loss = F.cross_entropy(logits, t["label"], reduction="none")
        hit = (logits.argmax(-1) == t["label"]).float()
        for k in t["kind"].unique().tolist():
            m = t["kind"] == k
            tot[KINDS[k]][0] += loss[m].sum().item()
            tot[KINDS[k]][1] += hit[m].sum().item()
            tot[KINDS[k]][2] += int(m.sum())
    n = sum(v[2] for v in tot.values())
    out = {"nll": sum(v[0] for v in tot.values()) / max(n, 1), "acc": sum(v[1] for v in tot.values()) / max(n, 1), "n": n}
    out["kinds"] = {k: {"nll": v[0] / v[2], "acc": v[1] / v[2], "n": v[2]} for k, v in tot.items()}
    if vcount.sum() > 0:
        # "prior" = always answering with the class frequencies of this split: what the head must beat
        out["values"] = {}
        for i, name in enumerate(VALUE_HEADS):
            m = vcount[i].sum()
            freq = vcount[i] / m
            out["values"][name] = {
                "nll": vtot[i, 0] / m, "acc": vtot[i, 1] / m,
                "prior_nll": float(-(freq[freq > 0] * np.log(freq[freq > 0])).sum()), "prior_acc": float(freq.max()),
                "classes": [round(float(f), 4) for f in freq]}
    return out


def setup_stream(args, vocab, rng):
    """Endless batches of formation steps from ml/setup_bc, or None when --setup-data is not given."""
    if not args.setup_data:
        return None, None
    from train import batches, load_protos            # ml/setup_bc
    _, data, _ = load_protos(args.setup_data, vocab=vocab)
    print(f"formations: train {len(data['train'])}, val {len(data['val'])}  ({time.strftime('%H:%M:%S')})", flush=True)

    def stream():
        while True:
            yield from batches(data["train"], rng, args.setup_batch, augment=True, random_subset=0.5)
    return stream(), data


@torch.no_grad()
def evaluate_setup(model, protos, device) -> dict:
    from model import set_loss                        # ml/setup_bc
    from train import batches
    model.eval()
    tot, n = 0.0, 0
    for b in batches(protos, np.random.default_rng(123), 16, augment=False):   # ~13 steps per formation
        t = to_torch(b, device)
        loss = set_loss(model.forward_setup(t), t["target"])
        tot += loss.sum().item()
        n += len(loss)
    return {"nll": tot / max(n, 1), "n": n}


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--shards", required=True)
    ap.add_argument("--out", default="runs/g1")
    ap.add_argument("--epochs", type=int, default=3)
    ap.add_argument("--batch", type=int, default=256)
    ap.add_argument("--lr", type=float, default=1e-3)
    ap.add_argument("--wd", type=float, default=1e-4)
    ap.add_argument("--channels", type=int, default=96)
    ap.add_argument("--blocks", type=int, default=10)
    ap.add_argument("--dropout", type=float, default=0.1)
    ap.add_argument("--setup-data", default=None, help="ml/setup_bc/data/setups_h.jsonl: also train the formation heads")
    ap.add_argument("--setup-every", type=int, default=20, help="one formation batch per this many play batches")
    ap.add_argument("--setup-batch", type=int, default=48)
    ap.add_argument("--init-encoder", default=None, help="a ml/setup_bc checkpoint to start the static encoder from")
    ap.add_argument("--init-from", default=None,
                    help="a game_bc checkpoint to start all weights from (a new run with a fresh schedule)")
    ap.add_argument("--value-weight", type=float, default=0.0,
                    help="> 0: train the game / half / drive outcome heads too, their summed loss times this")
    ap.add_argument("--limit-shards", type=int, default=0)
    ap.add_argument("--epoch-shards", type=int, default=0,
                    help="shards per epoch (0 = all): short epochs, so a run can stop and resume often; "
                         "successive epochs walk through a shuffled list of all shards")
    ap.add_argument("--val-shards", type=int, default=0, help="validate on the first N shards only (0 = all)")
    ap.add_argument("--overfit", type=int, default=0, help="sanity check: train on the first N decisions of one shard")
    ap.add_argument("--amp", action="store_true", help="mixed precision (bfloat16) for the forward passes: faster, less memory")
    ap.add_argument("--g15", action="store_true",
                    help="target odds on the legal planes, a pass-target plane, the inducement head (shards with tgt/buyx/pcost)")
    ap.add_argument("--dugout-norm", action="store_true",
                    help="the dugout embedding ends in a LayerNorm instead of a ReLU (whose units died in g11_all)")
    ap.add_argument("--until-converged", action="store_true",
                    help="no fixed length: hold the learning rate, cut it by --lr-factor whenever the validation "
                         "loss has not improved for --patience epochs, stop once it would fall below --min-lr "
                         "(--epochs is then only a ceiling; best.pt is the model). A --resume of a one-cycle run "
                         "continues from its weights and optimizer at --lr")
    ap.add_argument("--finish-by", default=None,
                    help="HH:MM (with --until-converged and --stop-at at the same time): a run that has not "
                         "converged by then still gets its three learning-rate cuts, each at least 40 minutes "
                         "before the next or the end")
    ap.add_argument("--patience", type=int, default=12)
    ap.add_argument("--lr-factor", type=float, default=0.3)
    ap.add_argument("--min-lr", type=float, default=1e-5)
    ap.add_argument("--resume", action="store_true")
    ap.add_argument("--max-minutes", type=float, default=0)
    ap.add_argument("--stop-at", default="08:00", help="HH:MM: stop cleanly at this time (see night.py)")
    ap.add_argument("--window-start", default="20:00", help="HH:MM: when the compute window opens (night.py)")
    ap.add_argument("--seed", type=int, default=1)
    args = ap.parse_args()

    torch.manual_seed(args.seed)
    rng = np.random.default_rng(args.seed)
    device = torch.device("cuda" if torch.cuda.is_available() else "cpu")
    os.makedirs(args.out, exist_ok=True)
    files = sorted(glob.glob(os.path.join(args.shards, "shard_*.npz")))
    if args.limit_shards:
        files = files[:args.limit_shards]
    with open(os.path.join(args.shards, "vocab.json")) as f:
        vocab = json.load(f)
    n_train = args.overfit or count(files, "train")
    print(f"{len(files)} shards, {n_train} training decisions, {len(vocab)} skills, device {device}")

    hp = {"n_skills": len(vocab) + 2, "ch": args.channels, "blocks": args.blocks, "drop": args.dropout}
    if args.dugout_norm:
        hp["dug_norm"] = True
    if args.g15:
        if "buyx" not in np.load(files[0]).files:
            raise SystemExit("--g15 needs shards built with the g15 features (tgt, buyx, pcost)")
        hp["g15"] = True
    if args.value_weight > 0:
        if "v_game" not in np.load(files[0]).files:
            raise SystemExit("--value-weight needs shards with outcome labels (build.py --actions-dir)")
        hp["values"] = True
    model = GamePolicy(**hp).to(device)
    print(f"{sum(p.numel() for p in model.parameters()):,} parameters")
    if args.init_encoder and not (args.resume and os.path.exists(os.path.join(args.out, 'last.pt'))):
        ck = torch.load(args.init_encoder, map_location=device, weights_only=False)
        same = ck["vocab"] == vocab
        print(f"static encoder from {args.init_encoder}: "
              + (f"{model.load_setup_encoder(ck['model'])} tensors" if same else "skipped (different vocabulary)"))
    if args.init_from and not (args.resume and os.path.exists(os.path.join(args.out, 'last.pt'))):
        ck = torch.load(args.init_from, map_location=device, weights_only=False)
        same = {k: v for k, v in ck["hp"].items() if k != "values"} == {k: v for k, v in hp.items() if k != "values"}
        if ck["vocab"] != vocab or not same:
            raise SystemExit(f"{args.init_from}: different vocabulary or model size")
        missing = model.load_state_dict(ck["model"], strict=False)
        odd = [k for k in list(missing.missing_keys) + list(missing.unexpected_keys) if not k.startswith("value.")]
        if odd:
            raise SystemExit(f"{args.init_from}: weights do not fit: {odd[:5]}")
        print(f"all weights from {args.init_from} (epoch {ck['epoch']}, val {ck['val']['nll']:.4f})")
    opt = torch.optim.AdamW(model.parameters(), lr=args.lr, weight_decay=args.wd)
    per_epoch = min(args.epoch_shards or len(files), len(files))
    steps_per_epoch = math.ceil(n_train * per_epoch / len(files) / args.batch) + per_epoch   # short last batches
    until = args.until_converged
    # until-converged: a linear warm-up over the first epoch, then a held rate cut on plateaus
    sched = None if until else torch.optim.lr_scheduler.OneCycleLR(
        opt, args.lr, total_steps=args.epochs * steps_per_epoch + 1, pct_start=0.1)
    plateau = {"lr": args.lr, "since": 0, "cuts": 0, "warm": 0}   # warm = warm-up steps done
    setup, setup_data = setup_stream(args, vocab, rng)

    def set_lr(lr: float):
        for g in opt.param_groups:
            g["lr"] = lr
            g["betas"] = (0.9, 0.999)                             # one-cycle also cycles beta1

    best, log, first = float("inf"), [], 1
    last = os.path.join(args.out, "last.pt")
    if args.resume and os.path.exists(last):
        st = torch.load(last, map_location=device, weights_only=False)
        model.load_state_dict(st["model"])
        opt.load_state_dict(st["opt"])
        if until:
            # a run begun on the one-cycle schedule has done its warm-up already
            plateau = st.get("plateau") or dict(plateau, warm=steps_per_epoch)
            set_lr(plateau["lr"])
        else:
            sched.load_state_dict(st["sched"])
        rng.bit_generator.state = st["rng"]
        best, log, first = st["best"], st["log"], st["epoch"] + 1
        print(f"resumed after epoch {st['epoch']} (best val {best:.4f})"
              + (f", lr {plateau['lr']:.2e}, {plateau['since']} epochs since the best" if until else ""))

    deadline = None
    if until and args.finish_by:
        hh, mm = map(int, args.finish_by.split(":"))
        now = time.localtime()
        deadline = time.mktime(now[:3] + (hh, mm, 0) + now[6:])
        if deadline <= time.time():
            deadline += 86400
    started = time.time()
    for epoch in range(first, args.epochs + 1):
        if must_stop(args.stop_at, start=args.window_start) or(args.max_minutes and (time.time() - started) / 60 > args.max_minutes):
            print(f"stopping before epoch {epoch}; rerun with --resume")
            return
        model.train()
        t0, run, n, srun, sn, step, vrun = time.time(), 0.0, 0, 0.0, 0, 0, 0.0
        if args.overfit:
            shard = Shard(files[0])
            fixed = shard.collate(shard.indices("train")[:args.overfit], flip=False)
            source = (fixed for _ in range(50))
        else:
            # epoch e trains on the next `per_epoch` shards of an endless shuffled walk (resume-safe)
            lo = (epoch - 1) * per_epoch
            walk = []
            for cycle in range(lo // len(files), (lo + per_epoch - 1) // len(files) + 1):
                walk += [files[i] for i in np.random.default_rng(args.seed * 1000 + cycle).permutation(len(files))]
            start = lo - (lo // len(files)) * len(files)
            source = play_batches(walk[start:start + per_epoch], "train", rng, args.batch, augment=True)
        for b in source:
            if until and plateau["warm"] < steps_per_epoch:
                plateau["warm"] += 1
                set_lr(plateau["lr"] * plateau["warm"] / steps_per_epoch)
            t = to_torch(b, device)
            with torch.autocast("cuda", dtype=torch.bfloat16, enabled=args.amp and device.type == "cuda"):
                logits, v = model.forward_play(t, values=True)
            logits = logits.float()
            loss = F.cross_entropy(logits, t["label"])
            total = loss
            if v is not None:
                vloss = sum(F.cross_entropy(v[:, i], t["v"][:, i]) for i in range(len(VALUE_HEADS)))
                total = total + args.value_weight * vloss
                vrun += vloss.item() * len(b["label"])
            if setup is not None and step % args.setup_every == 0:
                from model import set_loss             # ml/setup_bc
                s = to_torch(next(setup), device)
                with torch.autocast("cuda", dtype=torch.bfloat16, enabled=args.amp and device.type == "cuda"):
                    slogits = model.forward_setup(s)
                sloss = set_loss(slogits.float(), s["target"]).mean()
                total = total + sloss
                srun += sloss.item()
                sn += 1
            opt.zero_grad(set_to_none=True)
            total.backward()
            torch.nn.utils.clip_grad_norm_(model.parameters(), 1.0)
            opt.step()
            if sched is not None and sched.last_epoch < sched.total_steps - 1:
                sched.step()
            run += loss.item() * len(b["label"])
            n += len(b["label"])
            step += 1
            if step % 100 == 0:
                print(f"  epoch {epoch} step {step}/{steps_per_epoch}  train {run / n:.4f}  "
                      f"{(time.time() - t0) / step * 1000:.0f} ms/step", flush=True)
        val = evaluate(model, files[:args.val_shards or len(files)], "train" if args.overfit else "val", device)
        row = {"epoch": epoch, "train_nll": run / n, "val": val, "sec": time.time() - t0}
        if "values" in val:
            row["train_value_nll"] = vrun / n / len(VALUE_HEADS)
        if setup is not None:
            row["setup_train_nll"] = srun / max(sn, 1)
            row["setup_val"] = evaluate_setup(model, setup_data["val"], device)
        if until:
            row["lr"] = plateau["lr"]
        log.append(row)
        print(f"epoch {epoch:3d}  train {row['train_nll']:.4f}  val {val['nll']:.4f}  acc {val['acc']:.3f}"
              + (f"  formations val {row['setup_val']['nll']:.4f}" if setup is not None else "")
              + f"  {row['sec'] / 60:.1f} min", flush=True)
        for k in KINDS:
            if k in val["kinds"]:
                v = val["kinds"][k]
                print(f"    {k:15s} n {v['n']:7d}  nll {v['nll']:.4f}  acc {v['acc']:.3f}")
        for name, m in val.get("values", {}).items():
            print(f"    outcome {name:6s} nll {m['nll']:.4f} (prior {m['prior_nll']:.4f})  "
                  f"acc {m['acc']:.3f} (prior {m['prior_acc']:.3f})")
        ck = {"model": model.state_dict(), "hp": hp, "vocab": vocab, "epoch": epoch, "val": val, "split": "coach"}
        torch.save(ck, os.path.join(args.out, f"epoch_{epoch:02d}.pt"))
        improved = val["nll"] < best
        if improved:
            best = val["nll"]
            torch.save(ck, os.path.join(args.out, "best.pt"))
        done = False
        if until:
            plateau["since"] = 0 if improved else plateau["since"] + 1
            forced = (deadline is not None and plateau["cuts"] < 3
                      and deadline - time.time() <= (3 - plateau["cuts"]) * 40 * 60)
            if forced:
                print(f"  {args.finish_by} is near: learning-rate cut {plateau['cuts'] + 1} of 3 made on the clock", flush=True)
                plateau["forced"] = plateau.get("forced", 0) + 1
            if plateau["since"] >= args.patience or forced:
                plateau.update(lr=plateau["lr"] * args.lr_factor, since=0, cuts=plateau["cuts"] + 1)
                done = plateau["lr"] < args.min_lr
                if not done:
                    set_lr(plateau["lr"])
                    print(f"  lr -> {plateau['lr']:.2e}" + ("" if forced else f" (no better validation loss for {args.patience} epochs)"), flush=True)
        torch.save({"model": model.state_dict(), "opt": opt.state_dict(),
                    "sched": sched.state_dict() if sched is not None else None, "plateau": plateau,
                    "rng": rng.bit_generator.state, "best": best, "log": log, "epoch": epoch}, last + ".tmp")
        os.replace(last + ".tmp", last)                           # a kill mid-write must not cost the run
        with open(os.path.join(args.out, "log.json"), "w") as f:
            json.dump(log, f, indent=1)
        if done:
            print(f"converged: validation loss {best:.4f} did not improve at lr {plateau['lr'] / args.lr_factor:.2e}; "
                  f"best.pt is the model")
            return


if __name__ == "__main__":
    main()
