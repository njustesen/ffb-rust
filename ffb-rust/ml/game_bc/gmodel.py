"""The full-game policy: one trunk, three heads.

    tokens   static encoder (player sheet, once per roster)  ->  state mixer (every decision)
    trunk    FiLM-conditioned ResNet over the 26 x 15 board of tokens + tactical planes
    heads    defense formation | offense formation | play (S spatial types x 390 + N non-spatial)

`forward_play` takes decision batches (gtrain.collate), `forward_setup` the formation batches of
ml/setup_bc (features.stack); both go through the same encoder, mixer and trunk.
"""
from __future__ import annotations

import torch
import torch.nn as nn
import torch.nn.functional as F

from gfeatures import N_DYN, N_GLOBALS, S, N, T, TEAM, N_SQ, W, H
from features import N_GLOBALS as SETUP_GLOBALS, TEAM_MAX   # ml/setup_bc
from model import EMB, PlayerEncoder                        # ml/setup_bc

TOK = 32
USED = 8
DUG = 48                     # size of one team's dugout embedding
BOX = 16                     # players per dugout box (bench, knocked out)
# own / opp occupancy, own / opp tackle zones, ball, ball carried, success probability of the
# safest route to the square, and of the shortest route where that is a different one
N_TACTICAL = 8
N_GEOMETRY = 6
C_IN = 2 * TOK + N_TACTICAL + N_GEOMETRY + S + 1     # + the formation heads' legal plane
VALUE_HEADS = ("game", "half", "drive")


def geometry() -> torch.Tensor:
    """[6, W, H]: x, y, own end zone, opposing end zone, wide zones, own half (we attack right)."""
    x = torch.arange(W).float()[:, None].expand(W, H)
    y = torch.arange(H).float()[None, :].expand(W, H)
    return torch.stack([x / (W - 1), y / (H - 1), (x == 0).float(), (x == W - 1).float(),
                        ((y <= 3) | (y >= 11)).float(), (x <= 12).float()])


class Block(nn.Module):
    """Pre-activation residual block with FiLM conditioning and a squeeze-excite gate."""

    def __init__(self, ch: int, gdim: int, drop: float, dilation: int):
        super().__init__()
        self.n1, self.n2 = nn.GroupNorm(8, ch), nn.GroupNorm(8, ch)
        self.c1 = nn.Conv2d(ch, ch, 3, padding=dilation, dilation=dilation)
        self.c2 = nn.Conv2d(ch, ch, 3, padding=1)
        self.film = nn.Linear(gdim, 2 * ch)
        self.se = nn.Sequential(nn.Linear(ch, ch // 4), nn.ReLU(), nn.Linear(ch // 4, ch))
        self.drop = nn.Dropout2d(drop)

    def forward(self, x, g):
        h = self.c1(F.relu(self.n1(x)))
        gamma, beta = self.film(g).chunk(2, -1)
        h = h * (1 + gamma[..., None, None]) + beta[..., None, None]
        h = self.c2(self.drop(F.relu(self.n2(h))))
        h = h * torch.sigmoid(self.se(h.mean((2, 3))))[..., None, None]
        return x + h


class Dugout(nn.Module):
    """One team's dugout -> one embedding: the tokens of its bench (reserves) and of its
    knocked-out players, up to 16 each. Every token passes a small network of its own box, the
    results are summed per box (a sum keeps how many players there are, a mean would not) and the
    two sums are mixed."""

    def __init__(self, out: int = DUG, norm: bool = False):
        super().__init__()
        self.bench = nn.Sequential(nn.Linear(TOK, 64), nn.ReLU(), nn.Linear(64, 64))
        self.ko = nn.Sequential(nn.Linear(TOK, 64), nn.ReLU(), nn.Linear(64, 64))
        # norm=False ends in a ReLU; in runs/g11_all 45 of its 48 units died during training (they
        # are never above zero), so the dugout said almost nothing. norm=True ends in a LayerNorm,
        # which cannot die.
        self.mix = nn.Sequential(nn.Linear(2 * 64 + 2, out), nn.LayerNorm(out) if norm else nn.ReLU())

    @staticmethod
    def first(mask, n: int = BOX):
        """The first `n` set entries of every row of `mask` [B,P]."""
        return mask & (mask.long().cumsum(1) <= n)

    def forward(self, tok, bench, ko):
        """tok [B,P,TOK]; bench, ko [B,P] bool: the team's players in each box."""
        bench, ko = self.first(bench), self.first(ko)
        b = (self.bench(tok) * bench[..., None]).sum(1)
        k = (self.ko(tok) * ko[..., None]).sum(1)
        n = torch.stack([bench.sum(1), ko.sum(1)], -1).to(tok.dtype) / BOX
        return self.mix(torch.cat([b, k, n], -1))


class InducementHead(nn.Module):
    """The purchases before the game (g15), without the board: a transformer layer over the team's
    situation (one vector), every player's embedding (own team, opponents, and the stars and
    mercenaries for hire with their cost) and the 15 inducement types (price, offered, bought so
    far). One step per purchase: hire this candidate, buy one more of this type, or done (the
    situation's vector). Scores land on the play head's actions (SPECIAL_TARGET on a candidate's
    square, BUY_<type>, BUY_DONE), so training, the legal mask and serving are unchanged."""

    def __init__(self, d: int = 64, drop: float = 0.1):
        super().__init__()
        from gfeatures import BUY, N_BUY_CTX
        self.n_types = len(BUY)
        self.ctx = nn.Sequential(nn.Linear(N_BUY_CTX, d), nn.ReLU(), nn.Linear(d, d))
        self.player = nn.Sequential(nn.Linear(TOK + 3, d), nn.ReLU(), nn.Linear(d, d))
        self.type_emb = nn.Embedding(self.n_types, d)
        self.item = nn.Linear(3, d)
        self.layer = nn.TransformerEncoderLayer(d, 4, 2 * d, drop, batch_first=True)
        self.score = nn.Linear(d, 1)

    def forward(self, tok, valid, own, pxy, pcost, buyx):
        """tok [B,P,TOK], valid/own [B,P], pxy [B,P], pcost [B,P], buyx [B,N_BUYX] -> [B, N_ACT] logits."""
        from gfeatures import N_ACT, NS, N_BUY_CTX
        B, P_ = pxy.shape
        cand = pcost > 0
        players = self.player(torch.cat([tok, own.float()[..., None], cand.float()[..., None], pcost[..., None]], -1))
        items = buyx[:, N_BUY_CTX:].view(B, self.n_types, 3)
        types = self.type_emb.weight[None].expand(B, -1, -1) + self.item(items)
        x = torch.cat([self.ctx(buyx[:, :N_BUY_CTX])[:, None], players, types], 1)
        pad = torch.cat([valid.new_zeros(B, 1), ~valid, valid.new_zeros(B, self.n_types)], 1)
        h = self.layer(x, src_key_padding_mask=pad)
        s = self.score(h).squeeze(-1).float()                                          # [B, 1 + P + types]
        out = s.new_full((B, N_ACT), float("-inf"))
        rows = torch.arange(B, device=s.device)[:, None].expand(B, P_)
        hire = cand & (pxy >= 0)
        out[rows[hire], (T["SPECIAL_TARGET"] * N_SQ + pxy)[hire]] = s[:, 1:1 + P_][hire]
        first = NS["BUY_" + "biasedRef".upper()]
        out[:, first:first + self.n_types] = s[:, 1 + P_:]
        out[:, NS["BUY_DONE"]] = s[:, 0]
        return out


class GamePolicy(nn.Module):
    def __init__(self, n_skills: int, ch: int = 96, blocks: int = 10, gdim: int = 128, drop: float = 0.1,
                 values: bool = False, dug_norm: bool = False, g15: bool = False):
        super().__init__()
        # g15: the legal planes carry each target's odds, a plane marks the pass target, and the
        # purchases before the game come from the inducement head
        self.g15 = g15
        self.inducement = InducementHead(drop=drop) if g15 else None
        # outcome heads (state evaluators), each 3 classes from the deciding team's point of view:
        # game (lose / draw / win), half (outscored / level / outscores), drive (opponent scores
        # next / nobody before the half ends / the team scores next). See build.annotate_outcomes.
        self.value = (nn.Sequential(nn.Linear(ch + gdim, 128), nn.ReLU(), nn.Linear(128, 3 * len(VALUE_HEADS)))
                      if values else None)
        self.encoder = PlayerEncoder(n_skills)                     # static: sheet -> EMB
        self.used = nn.Embedding(n_skills, USED, padding_idx=0)
        self.mixer = nn.Sequential(nn.Linear(EMB + N_DYN + USED, 64), nn.ReLU(), nn.Linear(64, TOK))
        self.register_buffer("geometry", geometry())
        self.register_buffer("ring", torch.tensor([[1., 1., 1.], [1., 0., 1.], [1., 1., 1.]])[None, None])
        self.dugout = Dugout(norm=dug_norm)                        # shared by both teams
        self.gmlp = nn.Sequential(nn.Linear(N_GLOBALS + SETUP_GLOBALS + 1 + TOK + 2 * DUG, 256), nn.ReLU(),
                                  nn.Linear(256, gdim), nn.ReLU())
        self.stem = nn.Conv2d(C_IN + int(g15), ch, 3, padding=1)
        self.blocks = nn.ModuleList(Block(ch, gdim, drop, 2 if i % 3 == 2 else 1) for i in range(blocks))
        self.norm = nn.GroupNorm(8, ch)
        self.play_sq = nn.Sequential(nn.Conv2d(ch, 64, 1), nn.ReLU(), nn.Conv2d(64, S, 1))
        self.play_ns = nn.Sequential(nn.Linear(ch + gdim, 128), nn.ReLU(), nn.Linear(128, N))
        # formation heads: 0 = defense (kicking side), 1 = offense (receiving side)
        self.form_sq = nn.ModuleList(
            nn.Sequential(nn.Conv2d(ch, 32, 1), nn.ReLU(), nn.Conv2d(32, 1, 1)) for _ in range(2))
        self.form_skip = nn.ModuleList(
            nn.Sequential(nn.Linear(ch + gdim, 64), nn.ReLU(), nn.Linear(64, 1)) for _ in range(2))

    # ------------------------------------------------------------------ shared pieces
    def tokens(self, static, dyn, used, valid):
        tok = self.mixer(torch.cat([static, dyn, self.used(used).sum(2)], -1))
        return tok * valid[..., None]

    @staticmethod
    def scatter(values, pxy):
        """[B,P,C] values of players standing on squares pxy [B,P] (-1 = off the pitch) -> [B,C,W,H]."""
        B, P_, C = values.shape
        idx = torch.where(pxy >= 0, pxy, torch.full_like(pxy, N_SQ)).long()
        grid = values.new_zeros(B, N_SQ + 1, C)
        grid.scatter_add_(1, idx[..., None].expand(B, P_, C), values)
        return grid[:, :N_SQ].transpose(1, 2).reshape(B, C, W, H)

    def trunk(self, x, g):
        x = self.stem(x)
        for blk in self.blocks:
            x = blk(x, g)
        x = F.relu(self.norm(x))
        return x, torch.cat([x.mean((2, 3)), g], -1)

    @staticmethod
    def pooled(tok, mask):
        m = mask.float()[..., None]
        return (tok * m).sum(1) / m.sum(1).clamp(min=1)

    # ------------------------------------------------------------------ in-game decisions
    def forward_play(self, b: dict, values: bool = False):
        """-> [B, S*390 + N] logits, illegal actions at -inf; with `values` also the outcome heads'
        logits [B, 3 heads, 3 classes] (None for a model without them)."""
        dyn, pxy, legal = b["dyn"].clone(), b["pxy"].long(), b["legal"]
        B, P_ = pxy.shape
        rows = torch.arange(B, device=pxy.device)
        static = self.encoder(b["r_feats"], b["r_skills"].long())[b["r_inv"].long()]   # once per roster
        valid = dyn[..., 5:13].sum(-1) > 0
        on = pxy >= 0
        own = dyn[..., 18] > 0
        tz = on & ((dyn[..., 5] + dyn[..., 6]) > 0) & (dyn[..., 14] == 0) & (dyn[..., 16] == 0)
        marks = torch.stack([on & own, on & ~own & valid, tz & own, tz & ~own], -1).float()
        occ = self.scatter(marks, pxy)                                                  # [B,4,W,H]
        zones = F.conv2d(occ[:, 2:4].reshape(B * 2, 1, W, H), self.ring, padding=1).reshape(B, 2, W, H) / 4.0
        # opposing tackle zones on every player's own square
        flat = zones.flatten(2)                                                         # [B,2,390]
        at = pxy.clamp(min=0)
        dyn[..., 29] = torch.where(own, flat[:, 1].gather(1, at), flat[:, 0].gather(1, at)) * on

        tok = self.tokens(static, dyn, b["pused"].long(), valid)
        grid = self.scatter(tok * on[..., None], pxy)
        acting = b["acting"].long()
        act_tok = tok[rows, acting.clamp(min=0)] * (acting >= 0)[:, None]
        ball = b["ball"].long()
        ball_plane = F.one_hot(ball.clamp(min=0), N_SQ).float() * (ball >= 0)[:, None]
        ball_plane = ball_plane.view(B, 1, W, H)
        carried = ball_plane * (occ[:, 0:1] + occ[:, 1:2]).clamp(max=1)
        reach = b["prob"][:, T["MOVE_TO"] * N_SQ:(T["MOVE_TO"] + 1) * N_SQ].view(B, 1, W, H)
        short = b["prob"][:, T["MOVE_SHORT"] * N_SQ:(T["MOVE_SHORT"] + 1) * N_SQ].view(B, 1, W, H)
        # g15: a legal square carries its odds (block dice, catch, pass, armour), not just 1
        marks_in = (b["prob"] if self.g15 else legal.float())[:, :S * N_SQ].view(B, S, W, H)
        planes = [
            grid, act_tok[:, :, None, None].expand(B, TOK, W, H),
            occ[:, 0:2], zones, ball_plane, carried, reach, short,
            self.geometry[None].expand(B, -1, -1, -1),
            marks_in,
            grid.new_zeros(B, 1, W, H),
        ]
        if self.g15:
            tgt = b["tgt"].long()
            planes.append((F.one_hot(tgt.clamp(min=0), N_SQ).float() * (tgt >= 0)[:, None]).view(B, 1, W, H))
        x = torch.cat(planes, 1)
        reserve = valid & ~on & (dyn[..., 11] > 0)
        ko = valid & ~on & (dyn[..., 9] > 0)
        g = self.gmlp(torch.cat([
            b["glob"], b["glob"].new_zeros(B, SETUP_GLOBALS + 1), act_tok,
            self.dugout(tok, reserve & own, ko & own), self.dugout(tok, reserve & ~own, ko & ~own)], -1))
        h, pool = self.trunk(x, g)
        logits = torch.cat([self.play_sq(h).flatten(1), self.play_ns(pool)], 1)
        if self.inducement is not None:
            from gfeatures import KINDS
            buy = b["kind"].long() == KINDS.index("buy")
            if buy.any():
                head = self.inducement(tok[buy], valid[buy], own[buy], pxy[buy], b["pcost"][buy].float(), b["buyx"][buy].float())
                logits = logits.float().clone()
                logits[buy] = head
        logits = logits.masked_fill(~legal, float("-inf"))
        if values:
            return logits, (self.value(pool).view(B, len(VALUE_HEADS), 3) if self.value is not None else None)
        return logits

    # ------------------------------------------------------------------ kick-off formations
    def forward_setup(self, b: dict) -> torch.Tensor:
        """A ml/setup_bc batch -> [B, 392] logits (390 squares, skip, end), illegal at -inf."""
        feats, board, legal = b["feats"], b["board"].long(), b["legal"]
        B, P_ = feats.shape[:2]
        rows = torch.arange(B, device=feats.device)
        static = self.encoder(feats, b["skills"].long())
        valid = feats.abs().sum(-1) > 0
        pxy = torch.full((B, P_ + 1), -1, device=feats.device, dtype=torch.long)
        pxy.scatter_(1, board, torch.arange(N_SQ, device=feats.device)[None].expand(B, N_SQ))
        pxy = pxy[:, 1:]
        on = pxy >= 0
        own = (torch.arange(P_, device=feats.device) < TEAM_MAX)[None].expand(B, P_)
        cur = b["cur"].long() - 1                                    # table row of the player to place
        dyn = feats.new_zeros(B, P_, N_DYN)
        off = ~on & valid
        where = b["pstate"].long()                                   # 0 bench, 1 knocked out, 2 out
        reserve, ko = off & (where == 0), off & (where == 1)
        dyn[..., 5] = (on & valid).float()                           # standing
        dyn[..., 11] = reserve.float()                               # in reserve
        dyn[..., 9] = ko.float()                                     # knocked out
        dyn[..., 10] = (off & (where == 2)).float()                  # hurt, dead or sent off
        dyn[..., 18] = (own & valid).float()
        dyn[..., 23] = on.float()
        dyn[rows[cur >= 0], cur[cur >= 0], 20] = 1
        tok = self.tokens(static, dyn, torch.zeros(B, P_, 1, dtype=torch.long, device=feats.device), valid)
        grid = self.scatter(tok * on[..., None], pxy)
        cur_tok = tok[rows, cur.clamp(min=0)] * (cur >= 0)[:, None]
        occ = self.scatter(torch.stack([on & own, on & ~own], -1).float(), pxy)
        x = torch.cat([
            grid, cur_tok[:, :, None, None].expand(B, TOK, W, H),
            occ, grid.new_zeros(B, N_TACTICAL - 2, W, H),
            self.geometry[None].expand(B, -1, -1, -1),
            grid.new_zeros(B, S, W, H),
            legal[:, :N_SQ].view(B, 1, W, H).float(),
        ] + ([grid.new_zeros(B, 1, W, H)] if self.g15 else []), 1)
        g = self.gmlp(torch.cat([
            feats.new_zeros(B, N_GLOBALS), b["globals"], feats.new_ones(B, 1), cur_tok,
            self.dugout(tok, reserve & own, ko & own), self.dugout(tok, reserve & ~own, ko & ~own)], -1))
        h, pool = self.trunk(x, g)
        per_head = [torch.cat([sq(h).flatten(1), sk(pool), pool.new_full((B, 1), float("-inf"))], 1)
                    for sq, sk in zip(self.form_sq, self.form_skip)]
        logits = torch.stack(per_head, 1)[rows, b["head"].long()]
        return logits.masked_fill(~legal, float("-inf"))

    def load_setup_encoder(self, state: dict) -> int:
        """Initialise the static encoder from a ml/setup_bc checkpoint (same vocabulary only)."""
        own = self.encoder.state_dict()
        take = {k[len("encoder."):]: v for k, v in state.items()
                if k.startswith("encoder.") and own.get(k[len("encoder."):]) is not None
                and own[k[len("encoder."):]].shape == v.shape}
        self.encoder.load_state_dict(take, strict=False)
        return len(take)


assert TEAM >= TEAM_MAX
