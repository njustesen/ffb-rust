"""Decision records -> compact arrays -> model inputs, for the full-game policy.

Records come from `ffb-replay decisions` (crates/ffb-parity/src/replay/decisions.rs). Everything
is CANONICAL: the deciding team attacks to the right (the home team does so natively; for an away
decision x is mirrored). The player table keeps the record order (rows 0..31 home, 32..63 away);
whose player a row is, is a feature.

Action space of the play head, one masked softmax:
    spatial type t, square s  ->  t * 390 + s        (S types)
    non-spatial n             ->  S * 390 + n        (N actions)
"""
from __future__ import annotations

import os
import sys

import numpy as np

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "setup_bc"))
from features import EDITIONS, H, K_MAX, N_FEATS, N_SQ, W, WEATHERS, player_feats  # noqa: E402

TEAM = 32
P = 2 * TEAM
U_MAX = 2                    # used skills kept per player

SPATIAL = ["ACT_MOVE", "ACT_BLOCK", "ACT_BLITZ", "ACT_PASS", "ACT_HANDOFF", "ACT_FOUL",
           "MOVE_TO", "BLOCK_TARGET", "PUSH_TO", "HANDOFF_TO", "FOUL_TARGET", "PASS_TO", "MOVE_SHORT", "KICK_TO",
           "ACT_ATTACK", "ACT_SECURE", "ACT_TTM", "ACT_KTM", "ACT_BOMB", "ACT_CONFUSION", "ACT_FORGO", "ACT_MULTI",
           "ACT_PUNT", "ACT_CHOMP", "SPECIAL_TARGET"]
# The special activations. No player has two actions on one layer:
#   ACT_ATTACK     the player's special attack on an adjacent opponent: Stab, Projectile Vomit,
#                  Breathe Fire, Chainsaw or Hypnotic Gaze (no player in the data has two of them)
#   ACT_SECURE     Secure the Ball          ACT_TTM / ACT_KTM   Throw / Kick Team-Mate
#   ACT_BOMB       throw a bomb             ACT_CONFUSION       Remove Confusion
#   ACT_FORGO      Forgo                    ACT_MULTI           Multiple Block
#   ACT_PUNT       Punt                     ACT_CHOMP           Chomp (Monstrous Mouth)
# SPECIAL_TARGET = act on this player now instead of moving on: the opponent to gaze at, the
# team-mate to throw or kick.
# MOVE_TO = the safest route to the square (the shortest among equally safe ones); MOVE_SHORT = the
# shortest route (the safest of that length), legal only where it is shorter than the safest one.
# KICK_TO = the square a kick-off is aimed at.
# YES / NO answer the questions the server asks a coach (use a re-roll, a skill, the apothecary,
# argue the call, receive the kick-off); YES_ALT = re-roll with something other than a team re-roll.
NONSPATIAL = ["END_TURN", "END_ACTION", "DIE_SKULL", "DIE_BOTH_DOWN", "DIE_PUSH", "DIE_STUMBLE", "DIE_POW",
              "FOLLOW", "STAY", "YES", "NO", "YES_ALT"]
# buying inducements before the game: one more of a type, or done
BUY = ["biasedRef", "bloodweiserBabes", "bribes", "extraTeamTraining", "halflingMasterChef", "mortuaryAssistant",
       "partTimeCoach", "plagueDoctor", "prayers", "riotousRookies", "teamMascot", "tempCheerleader",
       "wanderingApothecaries", "weatherMage", "wizard"]
NONSPATIAL += ["BUY_" + b.upper() for b in BUY] + ["BUY_DONE"]
USE_TYPES = ["throwARock", "weatherMage", "wizard"]              # inducements used during the game
# kind "pick": one of a short list of options (players that need not be on the pitch, or names)
K_PICK = 20
NONSPATIAL += [f"PICK_{i}" for i in range(K_PICK)]
PICK_WHAT = ["mvp", "ironMan", "knuckleDusters", "blessedStatueOfNuffle", "assignTouchdown", "skill", "position",
             "keyword", "weather", "spell"]
# options with a fixed meaning keep a fixed action each; all others are numbered as they are offered
PICK_NAMES = {"spell": ["fireball", "lightning", "zap"],
              "weather": ["BLIZZARD", "NICE", "POURING_RAIN", "SWELTERING_HEAT", "VERY_SUNNY"]}
CHOOSE_MODES = ["animalSavagery", "armBar", "charge", "divingTackle", "feed", "shadowing", "tentacles", "highKick",
                "solidDefence", "divingCatch", "other"]
S, N = len(SPATIAL), len(NONSPATIAL)
N_ACT = S * N_SQ + N
T = {name: i for i, name in enumerate(SPATIAL)}
NS = {name: S * N_SQ + i for i, name in enumerate(NONSPATIAL)}
ACT_OF = {"MOVE": "ACT_MOVE", "BLOCK": "ACT_BLOCK", "BLITZ": "ACT_BLITZ", "PASS": "ACT_PASS",
          "HANDOFF": "ACT_HANDOFF", "FOUL": "ACT_FOUL", "SECURE": "ACT_SECURE",
          "GAZE": "ACT_ATTACK", "STAB": "ACT_ATTACK", "VOMIT": "ACT_ATTACK", "FIRE": "ACT_ATTACK", "CHAINSAW": "ACT_ATTACK",
          "TTM": "ACT_TTM", "KTM": "ACT_KTM", "BOMB": "ACT_BOMB", "CONFUSION": "ACT_CONFUSION", "FORGO": "ACT_FORGO",
          "MULTI": "ACT_MULTI", "PUNT": "ACT_PUNT", "CHOMP": "ACT_CHOMP"}
DIE_FACE = {1: 0, 2: 1, 3: 2, 4: 2, 5: 3, 6: 4}      # block die value -> skull, both down, push, stumble, pow

KINDS = ["turn", "move", "block_target", "block_die", "push", "follow_up", "handoff_target", "foul_target",
         "pass_target", "reroll", "skill", "apothecary", "argue", "receive", "kick",
         "throw_target", "touchback", "coin", "bloodlust", "intercept", "bribe",
         "choose_player", "apo_choice", "use_inducement", "buy", "pick"]
# throw_target = the square a team-mate or a bomb is thrown to (PASS_TO); touchback = the player
# given the ball (SPECIAL_TARGET); coin = the call (YES = heads); bloodlust = bite or not;
# choose_player = one of the players offered (SPECIAL_TARGET), or none of them (NO): whom to bite,
# who shadows, who moves in a kick-off blitz; apo_choice = take the apothecary's new result;
# use_inducement = use it now; buy = one more inducement of a type, or done -- or, where the record
# offers them ("hire"), a star player or mercenary to hire (SPECIAL_TARGET on the candidate's square)
ASKED = ("reroll", "skill", "apothecary", "argue", "receive", "coin", "bloodlust", "intercept", "bribe",
         "apo_choice", "use_inducement")                            # answered with YES / NO
ACTION_CATS = ["MOVE", "BLOCK", "BLITZ", "PASS", "HANDOFF", "FOUL", "GAZE", "SECURE", "ATTACK", "TTM", "KTM",
               "BOMB", "PUNT", "MULTI", "OTHER", "NONE"]
# what a question is about (rec["x"]): the roll a re-roll would repeat, the skill, the injury
ROLLS = ["block", "dodge", "rush", "pick", "catch", "pass", "other"]
ASK_SKILLS = ["standfirm", "wrestle", "fend", "dodge", "juggernaut", "steadyfooting", "dumpoff", "kick", "taunt",
              "bullseye", "grab", "hitandrun", "pass", "divingtackle", "pro", "sidestep", "shadowing", "tentacles", "pickmeup", "piledriver", "swoop",
              "saboteur", "pickup", "divingcatch", "punttocrowd", "safepairofhands", "other"]
INJURIES = {5: 0, 6: 1, 7: 2, 8: 3}                                 # knocked out, badly hurt, serious injury, dead
# + the apothecary's new result (4), a move that is a Hit and Run step or a Trickster step (2),
#   the inducement to use (3), picks left in a kick-off blitz (1), gold left and what was bought
#   + what a pick is of, the mode of a player choice, the spell a target square is for (3) and
#   whether it is where Safe Pair of Hands puts the ball (1), and a move or activation that is a
#   Quick Snap step, a Solid Defence re-placement or a Swarming entry (3)
N_ASK = (2 + len(ROLLS) + len(ASK_SKILLS) + 4 + 4 + 2 + len(USE_TYPES) + 1 + 1 + len(BUY)
         + len(PICK_WHAT) + len(CHOOSE_MODES) + 3 + 1 + 3)
N_GLOBALS = len(KINDS) + 2 + 2 + 3 + len(WEATHERS) + len(EDITIONS) + 16 + 2 + 3 + 5 + 1 + len(ACTION_CATS) + 2 + N_ASK
# the inducement head's inputs: 11 for the team's situation, then price, offered, bought per type
N_BUY_CTX = 11
N_BUYX = N_BUY_CTX + 3 * len(BUY)

# BB2025 range ruler (Java bb2025 PassMechanic.throwingRangeTable), [dy][dx]: 0 quick, 1 short,
# 2 long, 3 bomb, None out of range or the thrower's own square
_RANGE = ["TQQQSSSLLLLBBB", "QQQQSSSLLLLBBB", "QQQSSSSLLLLBBB", "QQSSSSSLLLBBB ", "SSSSSSLLLLBBB ",
          "SSSSSLLLLBBB  ", "SSSSLLLLLBBB  ", "LLLLLLLLBBB   ", "LLLLLLLBBBB   ", "LLLLLBBBBB    ",
          "LLLBBBBBB     ", "BBBBBBB       ", "BBBBB         ", "BBB           "]


def pass_band(dx: int, dy: int):
    if dx >= 14 or dy >= 14:
        return None
    return {"Q": 0, "S": 1, "L": 2, "B": 3}.get(_RANGE[dy][dx])


def plain(name) -> str:
    return "".join(c for c in str(name or "").lower() if c.isalnum())


def roll_of(action) -> int:
    """The roll a re-roll question is about (Java ReRolledAction name) -> index in ROLLS."""
    a = plain(action)
    a = "rush" if "goforit" in a or a == "gfi" else a
    return next((i for i, r in enumerate(ROLLS[:-1]) if r in a), len(ROLLS) - 1)


def pick_slots(x: dict) -> list[int]:
    """The PICK action of every option of a pick question (-1 = no action left for it)."""
    names = x.get("names")
    fixed = PICK_NAMES.get(x.get("what"))
    if names is None or fixed is None:
        n = len(names if names is not None else x.get("players") or [])
        return [i if i < K_PICK else -1 for i in range(n)]
    out, extra = [], len(fixed)
    for name in names:
        if name in fixed:
            out.append(fixed.index(name))
        else:
            out.append(extra if extra < K_PICK else -1)
            extra += 1
    return out
N_DYN = 31

# PlayerState: low byte = base, then flag bits
BASES = {0x01: 0, 0x0c: 0, 0x02: 1, 0x03: 2, 0x04: 3, 0x05: 4, 0x06: 5, 0x07: 5, 0x08: 5, 0x09: 6}   # else 7
BIT_ACTIVE, BIT_CONFUSED, BIT_ROOTED, BIT_HYPNOTIZED, BIT_USED_PRO = 0x100, 0x200, 0x400, 0x800, 0x2000


def cat_of(action_debug: str | None) -> str:
    """ActingPlayer.player_action (Rust Debug name) -> category."""
    if not action_debug:
        return "NONE"
    a = action_debug.lower()
    for key, cat in (("multipleblock", "MULTI"), ("throwteammate", "TTM"), ("kickteammate", "KTM"), ("bomb", "BOMB"),
                     ("punt", "PUNT"), ("gaze", "GAZE"), ("secure", "SECURE"), ("stab", "ATTACK"), ("vomit", "ATTACK"),
                     ("fire", "ATTACK"), ("chainsaw", "ATTACK"), ("chomp", "ATTACK"),
                     ("blitz", "BLITZ"), ("handover", "HANDOFF"), ("pass", "PASS"), ("foul", "FOUL"),
                     ("block", "BLOCK"), ("move", "MOVE")):
        if key in a:
            return cat
    return "OTHER"


class Roster:
    """The static part: one per roster line."""

    def __init__(self, line: dict, vocab: dict[str, int]):
        self.edition = line["edition"]
        self.feats = np.zeros((P, N_FEATS), np.float32)
        self.skills = np.zeros((P, K_MAX), np.int16)
        self.sheet = np.zeros((P, 5), np.int16)          # ma st ag pa av at roster time
        self.row: list[int] = []                          # record index -> table row
        self.names: list[list[str]] = []
        n = {"home": 0, "away": 0}
        for p in line["players"]:
            side = p["side"]
            r = (0 if side == "home" else TEAM) + n[side]
            n[side] += 1
            if n[side] > TEAM:
                self.row.append(-1)
                continue
            self.row.append(r)
            self.feats[r] = player_feats(p, self.edition)
            self.sheet[r] = [p["ma"], p["st"], p["ag"], p["pa"], p["av"]]
            for k, s in enumerate(p["skills"][:K_MAX]):
                self.skills[r, k] = vocab.get(s, 1)


def encode(rec: dict, roster: Roster, vocab: dict[str, int]):
    """One decision record -> dict of compact arrays, or (None, reason)."""
    # ruff: noqa: E702
    s, kind, home = rec["s"], rec["k"], rec["home"]
    cx = (lambda x: x) if home else (lambda x: W - 1 - x)
    row = roster.row

    def sq(x, y):
        return cx(x) * H + y

    def psq(i):
        x, y = s["p"][i][0], s["p"][i][1]
        return None if x < 0 else sq(x, y)

    legal: dict[int, float] = {}
    label = None
    y = rec.get("y")                     # absent at inference (serve.py): only the legal set is built
    infer = "y" not in rec
    if kind == "turn":
        for i, cats in rec["legal"]:
            q = psq(i)
            if q is None:
                continue
            for c in cats:
                if c in ACT_OF:
                    legal[T[ACT_OF[c]] * N_SQ + q] = 1.0
        legal[NS["END_TURN"]] = 1.0
        if infer:
            pass
        elif y.get("end"):
            label = NS["END_TURN"]
        elif y["a"] in ACT_OF and psq(y["p"]) is not None:
            label = T[ACT_OF[y["a"]]] * N_SQ + psq(y["p"])
        else:
            return None, f"turn: action {y.get('a')} not modelled"
    elif kind in ("move", "block_target"):
        reach = rec["legal"] if kind == "move" else (rec.get("reach") or [])
        targets = (rec.get("bt") or []) if kind == "move" else rec["legal"]
        for item in reach:
            x, yy, p = item[:3]
            legal[T["MOVE_TO"] * N_SQ + sq(x, yy)] = float(p)
            if len(item) > 3:
                legal[T["MOVE_SHORT"] * N_SQ + sq(x, yy)] = float(item[3])
        if (reach or kind == "move") and not rec.get("no_end"):
            legal[NS["END_ACTION"]] = 1.0
        for i in targets:
            if psq(i) is not None:
                legal[T["BLOCK_TARGET"] * N_SQ + psq(i)] = 1.0
        # what the acting player's declared action lets it do from here instead of moving on:
        # hand the ball to / foul a neighbour, or throw to a square. With the blitzer's block
        # targets above, "move on" and "act now" are one decision with one label.
        for key, t in (("ht", "HANDOFF_TO"), ("ft", "FOUL_TARGET"), ("gt", "SPECIAL_TARGET"), ("mt", "SPECIAL_TARGET")):
            for i in rec.get(key) or []:
                if psq(i) is not None:
                    legal[T[t] * N_SQ + psq(i)] = 1.0
        for x, yy in rec.get("pt") or []:
            legal[T["PASS_TO"] * N_SQ + sq(x, yy)] = 1.0
        if infer:
            pass
        elif kind == "block_target":
            label = None if psq(y) is None else T["BLOCK_TARGET"] * N_SQ + psq(y)
        elif "block" in y or "handoff" in y or "foul" in y or "gaze" in y or "mate" in y:
            key, t = next((k, t) for k, t in (("block", "BLOCK_TARGET"), ("handoff", "HANDOFF_TO"), ("foul", "FOUL_TARGET"),
                                              ("gaze", "SPECIAL_TARGET"), ("mate", "SPECIAL_TARGET")) if k in y)
            label = None if psq(y[key]) is None else T[t] * N_SQ + psq(y[key])
        elif "pass" in y:
            label = T["PASS_TO"] * N_SQ + sq(*y["pass"])
        else:
            move = T["MOVE_SHORT" if y.get("short") else "MOVE_TO"]
            label = NS["END_ACTION"] if y.get("end") else move * N_SQ + sq(*y["to"])
    elif kind == "block_die":
        dice = rec["x"]["dice"]
        for d in dice:
            legal[NS["DIE_SKULL"] + DIE_FACE[abs(d)]] = 1.0
        label = None if infer else NS["DIE_SKULL"] + DIE_FACE[abs(dice[y])]
    elif kind == "push":
        for x, yy in rec["legal"]:
            legal[T["PUSH_TO"] * N_SQ + sq(x, yy)] = 1.0
        label = None if infer else T["PUSH_TO"] * N_SQ + sq(*y)
    elif kind == "follow_up":
        legal[NS["FOLLOW"]] = legal[NS["STAY"]] = 1.0
        label = None if infer else (NS["FOLLOW"] if y else NS["STAY"])
    elif kind in ("handoff_target", "foul_target"):
        t = T["HANDOFF_TO" if kind == "handoff_target" else "FOUL_TARGET"]
        for i in rec["legal"]:
            if psq(i) is not None:
                legal[t * N_SQ + psq(i)] = 1.0
        label = None if infer or psq(y) is None else t * N_SQ + psq(y)
    elif kind == "choose_player":
        for i in rec["legal"]:
            if psq(i) is not None:
                legal[T["SPECIAL_TARGET"] * N_SQ + psq(i)] = 1.0
        if (rec.get("x") or {}).get("none"):
            legal[NS["NO"]] = 1.0
        if not infer:
            label = NS["NO"] if y is None else None if psq(y) is None else T["SPECIAL_TARGET"] * N_SQ + psq(y)
    elif kind == "buy":
        for name in rec["legal"]:
            if name in BUY:
                legal[NS["BUY_" + name.upper()]] = 1.0
        legal[NS["BUY_DONE"]] = 1.0
        # "hire": the star players and mercenaries on offer. Each is a player of the record's own
        # roster line (its sheet), in reserve, standing on a square of its own: it is picked as any
        # player offered is (choose_player), by that square. A record without "hire" (every record
        # before hires were labelled, and every request of an agent that does not hire) is unchanged.
        for i in rec.get("hire") or []:
            if i < len(row) and row[i] >= 0 and psq(i) is not None:
                legal[T["SPECIAL_TARGET"] * N_SQ + psq(i)] = 1.0
        if infer:
            pass
        elif isinstance(y, dict):
            i = y.get("hire")
            ok = isinstance(i, int) and 0 <= i < len(row) and row[i] >= 0 and psq(i) is not None
            label = T["SPECIAL_TARGET"] * N_SQ + psq(i) if ok else None
        else:
            label = NS["BUY_DONE"] if y == "done" else NS.get("BUY_" + str(y).upper())
    elif kind == "pick":
        slots = pick_slots(rec["x"])
        for sl in slots:
            if sl >= 0:
                legal[NS["PICK_0"] + sl] = 1.0
        if not infer:
            label = NS["PICK_0"] + slots[y] if isinstance(y, int) and 0 <= y < len(slots) and slots[y] >= 0 else None
    elif kind == "touchback":
        for i in rec["legal"]:
            if psq(i) is not None:
                legal[T["SPECIAL_TARGET"] * N_SQ + psq(i)] = 1.0
        label = None if infer or psq(y) is None else T["SPECIAL_TARGET"] * N_SQ + psq(y)
    elif kind == "throw_target":
        for x, yy in rec["legal"]:
            legal[T["PASS_TO"] * N_SQ + sq(x, yy)] = 1.0
        label = None if infer else T["PASS_TO"] * N_SQ + sq(*y)
    elif kind == "pass_target":
        # training: any square; play: the squares of the possible receivers
        squares = [sq(x, yy) for x, yy in rec["legal"]] if rec.get("legal") else range(N_SQ)
        for q in squares:
            legal[T["PASS_TO"] * N_SQ + q] = 1.0
        label = None if infer else T["PASS_TO"] * N_SQ + sq(*y)
    elif kind == "reroll":
        x = rec["x"]
        legal[NS["NO"]] = 1.0
        if x.get("team"):
            legal[NS["YES"]] = 1.0
        if x.get("alt"):
            legal[NS["YES_ALT"]] = 1.0
        label = None if infer else NS[{"no": "NO", "team": "YES", "other": "YES_ALT"}[y]]
    elif kind in ASKED:
        legal[NS["YES"]] = legal[NS["NO"]] = 1.0
        label = None if infer else NS["YES" if y else "NO"]
    elif kind == "kick":
        # any square of the other half (canonical: the deciding team attacks to the right)
        for x in range(W // 2, W):
            for yy in range(H):
                legal[T["KICK_TO"] * N_SQ + x * H + yy] = 1.0
        label = None if infer else T["KICK_TO"] * N_SQ + sq(*y)
    else:
        return None, f"unknown kind {kind}"
    if infer:
        label = -1
        if not legal:
            return None, f"{kind}: nothing legal"
    else:
        if label is None or label not in legal:
            return None, f"{kind}: label outside the legal set"
        if len(legal) < 2:
            return None, f"{kind}: no choice"

    # the odds behind the targets (decision_record::target_values): a legal target square carries
    # them instead of 1, as a move square carries its reach probability
    tv = s.get("tv") or {}
    for plane, pairs in (("BLOCK_TARGET", tv.get("block")), ("FOUL_TARGET", tv.get("foul")), ("HANDOFF_TO", tv.get("catch"))):
        for i, v in pairs or []:
            q = psq(i) if i < len(s["p"]) else None
            if q is not None and T[plane] * N_SQ + q in legal:
                legal[T[plane] * N_SQ + q] = max(float(v), 0.01)
    act0 = s.get("acting")
    if tv.get("pass") and act0 and psq(act0["p"]) is not None:
        tq = psq(act0["p"])
        catches = {} if kind == "throw_target" else {psq(i): v for i, v in tv.get("catch") or [] if psq(i) is not None}
        base = T["PASS_TO"] * N_SQ
        for key in [k for k in legal if base <= k < base + N_SQ]:
            q = key - base
            band = pass_band(abs(q // H - tq // H), abs(q % H - tq % H))
            if band is not None:
                legal[key] = max(tv["pass"][band] * catches.get(q, 1.0), 0.01)
    tgt = sq(*s["pass_to"]) if s.get("pass_to") else -1

    # the inducement head's inputs (buy records): the team's situation and the 15 types on offer;
    # a star or mercenary for hire is a player of the record's roster with its cost in `pcost`
    buyx = np.zeros(N_BUYX, np.float32)
    pcost = np.zeros(P, np.float16)
    if kind == "buy":
        xq0 = rec.get("x") or {}
        c = xq0.get("ctx") or {}
        gold = float(xq0.get("gold") or 0)
        tvl, opp = float(c.get("tv") or 0), float(c.get("opp_tv") or 0)
        treasury = float(c.get("treasury") or 0)
        buyx[:11] = [tvl / 1e6, opp / 1e6, (opp - tvl) / 1e6, gold / 1e6, treasury / 1e6, max(gold - treasury, 0.0) / 1e6,
                     (c.get("rerolls") or 0) / 8.0, c.get("apothecaries") or 0, (c.get("cheerleaders") or 0) / 4.0,
                     (c.get("coaches") or 0) / 4.0, (c.get("fans") or 0) / 7.0]
        prices, bought = xq0.get("prices") or {}, xq0.get("bought") or {}
        for j, name in enumerate(BUY):
            buyx[11 + 3 * j:14 + 3 * j] = [(prices.get(name) or 0) / 1e5, name in prices, (bought.get(name) or 0) / 4.0]
        for i, cost in zip(rec.get("hire") or [], xq0.get("hire_cost") or []):
            if i < len(row) and row[i] >= 0:
                pcost[row[i]] = cost / 1e5

    pxy = np.full(P, -1, np.int16)
    pstate = np.zeros(P, np.int32)
    pstat = np.zeros((P, 5), np.int8)
    pflag = np.zeros((P, 2), np.int8)                     # acted this turn, row in use
    pused = np.zeros((P, U_MAX), np.int16)
    acted = set(s["acted"][0]) | set(s["acted"][1])
    for i, pr in enumerate(s["p"]):
        r = row[i] if i < len(row) else -1
        if r < 0:
            continue
        q = None if pr[0] < 0 else sq(pr[0], pr[1])
        pxy[r] = -1 if q is None else q
        pstate[r] = pr[2]
        pstat[r] = np.clip(np.array(pr[3:8]) - roster.sheet[r], -8, 8)
        pflag[r] = [i in acted, 1]
    for i, names in s["used_skills"].items():
        r = row[int(i)]
        if r >= 0:
            for k, name in enumerate(names[:U_MAX]):
                pused[r, k] = vocab.get(name, 1)

    def tr(i):
        return -1 if i is None or i >= len(row) or row[i] < 0 else row[i]

    act = s["acting"]
    acting = tr(act["p"]) if act else -1
    actf = np.zeros(5, np.float32)
    if act and acting >= 0:
        ma = int(s["p"][act["p"]][3])
        actf[:] = [act["move"] / 9.0, max(ma - act["move"], -2) / 9.0, act["has_blocked"], act["has_moved"],
                   act["standing_up"]]

    me, them = (0, 1) if home else (1, 0)
    g = np.zeros(N_GLOBALS, np.float32)
    o = 0
    g[o + KINDS.index(kind)] = 1; o += len(KINDS)
    g[o] = s["half"] == 2; g[o + 1] = s["half"] > 2; o += 2
    g[o] = s["turn"][me] / 8.0; g[o + 1] = s["turn"][them] / 8.0; o += 2
    g[o] = s["score"][me] / 4.0; g[o + 1] = s["score"][them] / 4.0
    g[o + 2] = (s["score"][me] - s["score"][them]) / 4.0; o += 3
    wname = s["weather"].lower()
    for k, w in enumerate(WEATHERS):
        g[o + k] = w in wname
    o += len(WEATHERS)
    g[o + EDITIONS.index(roster.edition)] = 1; o += len(EDITIONS)
    for side in (me, them):
        g[o:o + 8] = [s["rerolls"][side] / 8.0, s["reroll_used"][side], s["apothecaries"][side],
                      s["bribes"][side] / 3.0, s["blitz_used"][side], s["pass_used"][side],
                      s["handoff_used"][side], s["foul_used"][side]]
        o += 8
    g[o] = s["ball_in_play"]; g[o + 1] = s["ball_moving"]; o += 2
    mode = s["mode"].lower()
    g[o + (0 if mode == "regular" else 1 if mode == "blitz" else 2)] = 1; o += 3
    xq = rec.get("x") or {}
    if kind == "block_die" or (kind == "reroll" and xq.get("dice")):
        for d in xq["dice"]:
            g[o + DIE_FACE[abs(d)]] += 0.5
        g[o + 5] = xq.get("own", True)
    o += 6
    g[o + ACTION_CATS.index(cat_of(act["action"] if act else None))] = 1; o += len(ACTION_CATS)
    on = [0, 0]
    for i, pr in enumerate(s["p"]):
        if pr[0] >= 0 and i < len(row) and row[i] >= 0:
            on[0 if row[i] < TEAM else 1] += 1
    g[o] = on[me] / 11.0; g[o + 1] = on[them] / 11.0; o += 2
    # what the question is about
    if kind == "reroll":
        g[o] = (xq.get("min") or 0) / 6.0; g[o + 1] = bool(xq.get("fumble"))
        g[o + 2 + roll_of(xq.get("action"))] = 1
    elif kind == "skill":
        g[o] = (xq.get("min") or 0) / 6.0
        name = plain(xq.get("skill"))
        g[o + 2 + len(ROLLS) + (ASK_SKILLS.index(name) if name in ASK_SKILLS else len(ASK_SKILLS) - 1)] = 1
    elif kind == "apothecary":
        inj = INJURIES.get(int(xq.get("state") or 0) & 0xFF)
        if inj is not None:
            g[o + 2 + len(ROLLS) + len(ASK_SKILLS) + inj] = 1
    q = o + 2 + len(ROLLS) + len(ASK_SKILLS) + 4
    if kind == "apo_choice":
        for key, at in (("state", q - 4), ("new", q)):
            inj = INJURIES.get(int(xq.get(key) or 0) & 0xFF)
            if inj is not None:
                g[at + inj] = 1
    q += 4
    g[q] = bool(rec.get("hr")); g[q + 1] = bool(rec.get("tr")); q += 2
    if kind == "use_inducement" and xq.get("type") in USE_TYPES:
        g[q + USE_TYPES.index(xq["type"])] = 1
    q += len(USE_TYPES)
    g[q] = (xq.get("room") or 0) / 11.0 if kind == "choose_player" else 0.0; q += 1
    if kind == "buy":
        g[q] = min(float(xq.get("gold") or 0) / 500_000.0, 2.0)
        for name, n in (xq.get("bought") or {}).items():
            if name in BUY:
                g[q + 1 + BUY.index(name)] = n / 4.0
    q += 1 + len(BUY)
    if kind == "pick" and xq.get("what") in PICK_WHAT:
        g[q + PICK_WHAT.index(xq["what"])] = 1
    q += len(PICK_WHAT)
    if kind == "choose_player":
        mode = xq.get("mode")
        g[q + (CHOOSE_MODES.index(mode) if mode in CHOOSE_MODES else len(CHOOSE_MODES) - 1)] = 1
    q += len(CHOOSE_MODES)
    if kind == "throw_target":
        if xq.get("spell") in PICK_NAMES["spell"]:
            g[q + PICK_NAMES["spell"].index(xq["spell"])] = 1
        g[q + 3] = bool(xq.get("place"))
    q += 4
    g[q] = bool(rec.get("qs")); g[q + 1] = bool(rec.get("sd")); g[q + 2] = bool(rec.get("sw")); q += 3
    assert q == o + N_ASK
    o += N_ASK
    assert o == N_GLOBALS

    ball = s["ball"]
    keys = np.fromiter(legal.keys(), np.int16, len(legal))
    return {
        "kind": KINDS.index(kind), "home": home, "pxy": pxy, "pstate": pstate, "pstat": pstat, "pflag": pflag,
        "pused": pused, "acting": acting, "defender": tr(s["defender"]), "actf": actf, "glob": g.astype(np.float16),
        "subject": tr(xq.get("player")),
        "tgt": np.int16(tgt), "buyx": buyx.astype(np.float16), "pcost": pcost,
        "ball": -1 if ball is None else sq(ball[0], ball[1]), "label": label,
        "legal": keys, "prob": np.fromiter((int(round(v * 255)) for v in legal.values()), np.uint8, len(legal)),
    }, None


def dyn_feats(pstate, pstat, pflag, pxy, home, acting, defender, actf, ball, subject=None):
    """Compact arrays of a batch -> [B, P, N_DYN] float32 (tackle zones are added by the model)."""
    B = pstate.shape[0]
    d = np.zeros((B, P, N_DYN), np.float32)
    d[:, :, 0:5] = pstat / 3.0
    base = pstate & 0xFF
    cls = np.full(base.shape, 7, np.int64)
    for b, c in BASES.items():
        cls[base == b] = c
    used = pflag[:, :, 1] > 0
    bi, pi = np.nonzero(used)
    d[bi, pi, 5 + cls[bi, pi]] = 1
    for k, bit in enumerate((BIT_ACTIVE, BIT_CONFUSED, BIT_ROOTED, BIT_HYPNOTIZED, BIT_USED_PRO)):
        d[:, :, 13 + k] = (pstate & bit) > 0
    own = (np.arange(P)[None, :] < TEAM) == home[:, None]
    d[:, :, 18] = own & used
    d[:, :, 19] = (pxy == ball[:, None]) & (pxy >= 0)
    rows = np.arange(B)
    ok = acting >= 0
    d[rows[ok], acting[ok], 20] = 1
    d[rows[ok], acting[ok], 24:29] = actf[ok]
    ok = defender >= 0
    d[rows[ok], defender[ok], 21] = 1
    d[:, :, 22] = pflag[:, :, 0]
    d[:, :, 23] = pxy >= 0
    # 29 = opposing tackle zones on the square (model)
    # 30 = the player a question is about (the one rolling, hurt or using the skill)
    if subject is not None:
        ok = subject >= 0
        d[rows[ok], subject[ok], 30] = 1
    return d


def flip_actions(a: np.ndarray) -> np.ndarray:
    """Mirror flat actions top <-> bottom."""
    spatial = a < S * N_SQ
    q = a % N_SQ
    flipped = a - q + (q // H) * H + (H - 1 - q % H)
    return np.where(spatial, flipped, a)


def flip_squares(q: np.ndarray) -> np.ndarray:
    return np.where(q >= 0, (q // H) * H + (H - 1 - q % H), q)


def decode_action(a: int, home: bool) -> dict:
    """Flat canonical action -> {"type", "x", "y"} in real pitch coordinates."""
    if a >= S * N_SQ:
        return {"type": NONSPATIAL[a - S * N_SQ]}
    t, q = divmod(a, N_SQ)
    x, y = divmod(q, H)
    return {"type": SPATIAL[t], "x": x if home else W - 1 - x, "y": y}
