# Backlog §A: an AlphaGo-style agent for Blood Bowl

Written 2026-12-23 at the user's request. Lives on branch `fast-core` (worktree
`C:/Users/Admin/niels/ffb-fast-wt`) because it is built on the fast engine (`ffb-fast`,
`docs/FAST_CORE_SPEC.md` §F). Nothing in this file is implemented yet.

**Goal.** A correct AlphaGo-style agent for BB2025 (policy prior from behavioural cloning, a
value network trained on self-play, tree search with chance nodes on the fast engine) that
**beats the pure BC agent, with a win rate near 100 %**. Plus: **videos** of it playing, and
**the user can play against it** in the GUI client.

**Not the goal.** The strongest possible agent. Compute is limited (one PC: 16 logical cores,
one 8 GB GPU) and the human data is the 2,224 FUMBBL replays. Every training and self-play run
below is sized for that; the pipeline must be right, not big.

**Status legend:** `[ ]` open · `[~]` in progress (note what is left below it) · `[x]` done
(commit hash) · `[!]` blocked (the question for the user). Sizes: S under a day, M one to three
days, L more.

## RESUME HERE

2026-12-23: file written, nothing implemented. Read "Plan of work" first: step 0 (fresh BC
model), step 1 (vanilla agent, gate G1), step 2 (one idea per rung), step 3 (gate G2). First
open item A0.1. The search core on the toy game (A3.1–A3.3), the export (A2.1) and the value
training script (A4.2) do not need the fast engine to be finished; everything that plays
games waits for A1.

## Decisions (user)

- 2026-12-23 **AlphaGo for Blood Bowl from the pieces we have**: the BC model and the fast
  engine. "The goal here is not to train and run the ultimate version since we only have limited
  compute and 2k replays. We just need to have the right implementation and show that an
  AlphaGo-style agent can outperform the pure BC agent. I expect near 100% win rate."
- 2026-12-23 **Videos** of the agent playing, and **the user plays it himself**.
- 2026-12-23 **The fast engine on the fast branch** is the simulator.
- 2026-12-23 **Rolls with more than 10 outcomes are never rolled in the tree.** The state
  just before the roll is a leaf evaluated by the value network ("E.g. the ball goes out of
  bounds - evaluate that state just before the ball is thrown in again").
- 2026-12-23 **"Try both approaches and compare them"**: roll leaves and sampled nodes are
  both built and compared (A7.4b).
- 2026-12-23 **A roll leaf's state must say where the ball is "even if it is 'in air' or out
  of bounds"**, and whatever else its evaluation needs (section "Inputs of a roll leaf",
  A4.1b–A4.1d).
- 2026-12-23 **Subtrees of chance nodes are truncated into a roll leaf, except the block /
  re-roll / armour / injury chain; branches are outcomes, not dice results** (section "Chains
  of rolls").
- 2026-12-23 **Several evaluation heads: end of drive, end of half, end of game** (A4.1,
  "Value from three horizons").
- 2026-12-23 **"I want leaf nodes whenever a drive starts or ends."** The tree never crosses a
  drive boundary (section "Drive leaves").
- 2026-12-24 **Block outcomes depend on the players blocking.** "There are two push results on
  a die. Also, in most cases, depending on the attacker and defender skills, defender stumbles
  and defender down, and in some cases both down are the same. Introduce an abstraction that
  depends on the players blocking." A block roll's branch is the set of *effect classes*
  showing, not the raw faces: the two Push faces are always one class; Stumble joins Pow (no
  Dodge, or Tackle cancels it, or no tackle zones) or joins Push (Dodge used without a
  question); Both Down joins Skull only for a Block defender where no step asks; repeats count
  only when the attacker has a re-roll of one block die. Built and proven on the fast engine
  (`ffb-fast/src/block_class.rs`, branch `fast-core-search`, 13.16 M comparisons equal). Enumerating classes
  by running the engine would not have merged these: the die-choice prompt still holds the
  raw dice. Measured: 4.1 / 10.5 / 16.8 outcomes on average with 1 / 2 / 3 dice (raw 6 / 36 /
  216, unordered 5 / 15 / 35).

- 2026-12-23 **Vanilla first, then one idea at a time.** "I want a vanilla version implemented
  first. Normal chance nodes etc. Hopefully, it beats BC. Then, we add one of ideas and test
  if it improves it, then another."
- 2026-12-23 **Everything is done on this PC.** "When we have found the approach and proved it
  is solid, we scale it up on a server."
- 2026-12-23 **A search tree viewer**: an abstract view of the tree (depth, width,
  iterations), watchable, and inspectable after each decision (group A12).
- 2026-12-23 **The BC model may be retrained** on the current engine, with whatever more the
  replays can give ("Plan of work", step 0).

## Plan of work

This section decides the order. The design sections further down ("Chance nodes" and its
subsections, "Value from three horizons") are the **catalogue of ideas**: none of them is on
in the vanilla agent, each is a switch tried on its own rung of the ladder. The item groups
A0 to A11 hold the work; where an item describes one of the ideas, it belongs to that idea's
rung, not to step 1.

**Rules.**

- Everything runs on this PC (16 logical cores, one 8 GB GPU). No cloud, no server.
- A server comes later, on the user's word, once the approach is found and proved solid:
  it beats raw BC on every match-up of the arena set, the result repeats on a second block of
  seeds, and every game re-plays to the same result on the old engine (A7.3).
- The code is written so that move is cheap: settings in one config file, no fixed paths,
  every run resumable and repeatable from its seed.

**Step 0: a fresh BC model.**

- Why: the engine and the extraction code have changed since the current model (12-02), and
  the search runs on the fast engine.
- One encoder: the Rust encoder on the fast engine (A2.2) writes the training features and is
  the same code used in play. A2.2's "equal to the Python features" check then only guards
  the port; the model no longer depends on it.
- Measure first what the replays can still give: decisions in the replays against decisions
  extracted, with the reason for each one dropped. No new downloads.
- Fix the drop reasons worth fixing, re-extract all 2,224 replays, rebuild the shards. The
  game, half and drive results of the human games are kept as extra value data.
- Train to convergence on two or three seeds (play strength swung 0.82 to 0.96 between seeds
  of one recipe); pick by games played, not by loss.
- Check: at least as strong as the current model against the scripted agent, and head to
  head. Then it is frozen as the baseline and the prior (C2), before any self-play, because
  everything after depends on it. The paper keeps its own model unless the user says
  otherwise.

**Step 1: the vanilla agent.**

- Prior: the frozen BC policy. Set-up, purchases and kick-off decisions, also inside the
  tree: BC's top choice, not searched.
- Value: one network, one head (win / draw / loss), trained on about 50,000 BC self-play
  games; leaf value P(win) − P(loss).
- Search: plain PUCT, single thread first, the most visited action played.
- Normal chance nodes: one per roll, one branch per outcome (knocked out is one branch, 7 and
  8 are not), a branch created when first visited, descent sampled by probability, value the
  average of the simulations through it. This is what Stochastic MuZero and OpenSpiel do
  (research note 1).
- An action not yet visited is valued at its parent's current value; this is a named
  setting, because it matters a great deal at small budgets (note 4).
- Value data: a few positions per game, more games before more positions (note 2).
- Many games run at once, each with its own sequential search; nothing is batched inside a
  search (notes 8 and "Parallelism").
- Nothing else: no roll leaves, no drive leaves, no cut chains, no extra heads, no rollouts,
  no RL policy.
- **Gate G1** (A7.2): 200 games v raw BC, both sides of each seed, lower end of the 95 %
  interval above 0.50. If it fails, the hand-made evaluator (A3.9) and the one-simulation
  check (A3.6) say whether the value network or the search is at fault; that is fixed before
  any idea is added.
- The search tree viewer (A12.1–A12.7) is built with the vanilla agent, before G1: it is
  how a search that plays badly is understood.
- Videos (A8) and the playable bot (A9, with the live viewer A12.8) follow G1 directly, on
  the vanilla agent.

**Step 2: the ladder.** Each idea is a switch, off in vanilla. A rung turns one switch on,
alone, against the best agent so far, head to head, on the same seeds and at equal network
evaluations per decision. Kept if it is stronger, or equally strong and cheaper; otherwise it
stays off and stays in the code as a setting.

*The test of a rung* (research note 6): a sequential test on seed pairs. Both sides of one
seed are a pair and are scored together. Hypotheses "no gain" against "+40 Elo" (56 %), 5 %
error each way; it stops at a bound or at 800 games. The 200-game figures in the items of A7
are the fixed-size runs for numbers that are quoted (G1, G2, the budget curve, the
comparisons the user asked for); a rung's keep-or-drop decision uses the sequential test.

Order, cheapest and most likely first (reviewed against the research notes 12-24):

1. Stop when the leader cannot be overtaken; the saved evaluations go to the later decisions
   of the same turn (note 9).
2. All outcomes of a small roll created at once, exact expectation backed up.
3. Drive leaves.
4. Large rolls: roll leaf against sampled node (A7.4b).
5. Chains of rolls cut at placement rolls; then `bounce_after_roll`.
6. Sequential halving at the root (note 3).
7. Drive and half heads as training targets only.
8. Composed value (A4.5b).
9. Result vector in the tree with `draw_value` (A7.4c).
10. A budget per turn instead of per decision (note 9).
11. Rollout mix (A6); RL policy and second-round value data (A5, A4.6); batching inside one
    search (A3.7, needed for the playable bot, note 8); evaluation cache.

Each rung's result is a row in "Results" and a line in the Log.

**Step 3: the goal.** Budget curve (A7.5), ablations of what was kept (A7.6), gate G2 (A7.7:
0.95 over 1,000 games). The AlphaZero-style loop (A10) only on a plateau.

## Research notes (2026-12-23 and 12-24)

The full record, with quotes, numbers and links, is `docs/ALPHA_RESEARCH.md`; this is the
short form. What is standard, what we do, what stays unverified. Claims marked *read* were checked in the
source's own text; the rest is flagged. Parallel search has its own section ("Parallelism").

**1. Dice in the tree.**
- *Standard.* Stochastic MuZero (*read*) alternates decision nodes and chance nodes
  ("afterstates"); a chance outcome is chosen "by sampling the prior distribution", in
  practice by a quasi-random rule; it samples outcomes, it does not enumerate them; values
  are backed up as in MuZero. With 1,600 simulations it matched GNUbg Grandmaster at
  backgammon. OpenSpiel's MCTS (*read*) samples chance outcomes from their distribution and
  keeps a visit-weighted mean. Lanctot et al. 2013 (*read*): classic expectimax enumerates
  every outcome; sampling outcomes beat enumeration in every game they tried (Pig, EinStein
  würfelt nicht, Can't Stop, Ra), at the price of variance; progressive widening adds a child
  when `ceil(C · v^α)` exceeds the number of children.
- *We.* The vanilla chance node (sampled by probability, children on first visit, mean
  backup) **is** the standard. Creating all outcomes at once with exact expectation is our
  own idea, cheap only because Blood Bowl's common rolls have 2 to 4 outcomes; the
  literature does not say it wins, so it stays a rung.
- *Unverified.* The exact quasi-random rule (it is in Ozair et al. 2021, not read); the
  constants of the original progressive-widening paper.

**2. Training the value network.**
- *Standard.* AlphaGo 2016 (*read*): training on whole games "leads to overfitting", the
  network "memorized the game outcomes" (test error 0.37 against 0.19 in training); the cure
  was 30 million positions "each sampled from a separate game" (0.234 against 0.226).
  KataGo (*read*): auxiliary targets speed learning (removing ownership and score targets
  costs 1.65 times the training); it also trains value targets that average the future over
  about 6, 16 and 50 turns, "slightly better value and score loss on the main head"; and it
  prefers many cheaply played games for the value head ("it would likely be beneficial for
  value training to use only a small number of playouts per turn to generate more games").
- *We.* More games before more positions per game: A4.3 keeps a few positions per game,
  spread over the drives, and A4.4 reports the train / test gap on a split by game; if the
  gap opens, the answer is more games. The user's three horizons (drive, half, game) are what
  KataGo does with its short-term targets. This is exactly what went wrong with the
  replay-trained heads in November: 2,224 games, every position used.
- *Unverified.* How many games a Blood Bowl value network needs; 50,000 is our guess.

**3. Small budgets.**
- *Standard.* Gumbel AlphaZero / MuZero (*read*): AlphaZero "can fail to improve its policy
  network, if not visiting all actions at the root". At the root it takes the top `m`
  actions (16) and runs sequential halving: the budget is split into `log2(m)` phases, all
  surviving actions are visited equally, half are dropped after each phase. It "learns
  reliably even with 2 simulations" where MuZero fails at 16 or fewer, and at 400 it is not
  worse. The gain is "most helpful when using a small number of simulations, relative to the
  number of actions".
- *We.* A Blood Bowl decision can have a hundred legal actions and we have a few hundred
  evaluations, so this is our regime. Sequential halving at the root becomes a rung. It also
  batches well: a phase evaluates many root actions at once.
- *Unverified.* The paper shows the gain in training; whether it helps a fixed, strong prior
  at play time is not shown.

**4. A human-data prior in search.**
- *Standard.* AlphaGo 2016 (*read*): the supervised policy "performed better in AlphaGo than
  the stronger RL policy network, presumably because humans select a diverse beam of
  promising moves"; the value network was better when trained on the RL policy's games; the
  mix of value network and rollouts "performed best, winning ≥95% of games against other
  variants". Cazenave 2021 (*read*): the value given to actions not yet visited matters
  enormously at small budgets (a constant value won 13 % against a mean-based one at 32 to
  64 evaluations).
- *We.* BC stays the prior even if the RL policy is stronger (C3). The value of an unvisited
  action is a named setting of the vanilla agent (start: the parent's current value) and the
  first thing tuned in A7.4. The rollout mix stays a rung.
- *Unverified.* The exact definition of Cazenave's best variant; a prior temperature.

**5. Long turns of many actions.**
- *Standard.* The Blood Bowl paper of 2019 (*read*): about 17 to 30 choices per step and 10
  to 42 steps per turn, a turn-wise branching factor around 10^50; a random agent scored in
  none of 350,000 games; the Python state was "slow to clone" and tree search "not very
  feasible". The botbowl MCTS example (*read*): chance nodes keyed by a state hash, a
  hand-made evaluator, 7 of 20 wins against the random agent on the full board. Bot Bowl III
  (*read*): won by MimicBot (imitation, then RL, no search), second a scripted bot, third an
  MCTS bot with a simple heuristic. MimicBot (*read*): RL started from the cloned policy
  "suffered policy collapse" until imitation updates were mixed in.
- *We.* A few hundred evaluations cannot reach the end of a 40-step turn at any width. The
  search is a local improvement of the next few actions, and the value network must judge
  mid-turn positions; it is trained on every decision state for that reason. Committing one
  action at a time and keeping the subtree is the practical answer to turn length. A5 mixes
  the BC loss into the RL updates (A5.2), because of MimicBot's collapse.
- *Unverified.* The Hero Academy paper (non-exploring and bridge-burning MCTS) could not be
  read; what `MCTS_SEARCH_SPEC.md` says about it is not checked here.

**6. Testing one idea at a time.**
- *Standard.* Chess engines use a sequential probability ratio test (*read*): two hypotheses
  (no gain; a gain of a set size), the log-likelihood ratio is updated after each game and
  the test stops at `ln(β / (1 − α))` or `ln((1 − β) / α)`, about ±2.94 at 5 %. Games are
  played in pairs from the same opening with colours swapped and scored as pairs, which
  gives the right, smaller variance (*read*). Expected score is `1 / (1 + 10^(−Δ/400))`:
  +50 Elo is 57 %, +100 is 64 %, +200 is 76 % (computed).
- *We.* 200 games see only a difference of about seven points of win rate, more than most
  rungs will give. Each rung is a sequential test on seed pairs (both sides of a seed are one
  pair, scored together): "no gain" against "+40 Elo" (56 %), 5 % error each way, stopped at
  the bound or at 800 games. Clear wins and clear failures end early. Numbers quoted as
  results (G1, G2, the budget curve) stay fixed-size runs, because an early-stopped test
  overstates the effect.
- *Unverified.* How many games this saves on average; the size of the early-stopping bias.

**7. Network speed on one 8 GB GPU.**
- *Standard.* ONNX Runtime (*read*): the CUDA provider; the TensorRT provider, faster "on
  the same hardware", with FP16 (`trt_fp16_enable`), an engine cache, and shape profiles
  (minimum, optimum, maximum) for a variable batch; I/O binding "to avoid overhead resulting
  from copies". The Rust crate `ort` 2.0 wraps ONNX Runtime 1.31 (*read*). KataGo's own
  note: its native CUDA and TensorRT back ends are "likely faster" than ONNX.
- *We.* A2.4 starts with the CUDA provider, I/O binding and a few fixed batch sizes; A2.6
  then tries TensorRT with FP16. FP16 is accepted only if the policy's top action and the
  value agree with full precision on the 10,000 test positions. If `ort` gives trouble on
  Windows, the fall-back is the Python server with batched requests.
- *Unverified.* That the `ort` crate exposes CUDA, TensorRT and I/O binding on Windows (its
  feature list was not read); any throughput number.

**8. Strength lost by batching inside one search.**
- *Standard.* Cazenave 2021, Go, 400 games per cell (*read*): against a sequential search
  with 64 evaluations, 8 batches of 32 (four times the evaluations) won only 13 to 21 % with
  virtual loss and 24 to 31 % with virtual mean; 32 batches of 32 won 77 to 79 % and 95 to
  97 %. The number of sequential steps matters more than the number of evaluations, and the
  virtual mean is clearly better than virtual loss.
- *We.* Confirms "Parallelism": comparisons never batch inside a search; for a single game a
  batch is at most 8 leaves and at most 1/32 of the decision's budget, with in-flight visits
  or the virtual mean, never plain virtual loss.
- *Unverified.* Mirsoleimani et al. 2017 on virtual loss was not read, only cited by others.

**9. Where to spend the evaluations.**
- *Standard.* Leela Chess Zero (*read*): "When no other move can overtake the current best,
  the search stops", and the time saved goes to later moves; an optional stop when the
  search has stopped changing its mind. Cazenave's "second move" rule (*read*): once the
  leader cannot be caught, the rest of the budget goes to the runner-up and the better mean
  wins. KataGo plays faster when far ahead.
- *We.* Two rungs: stop a search when the leader cannot be overtaken and bank the saved
  evaluations for the later decisions of the same turn; and a budget per turn instead of per
  decision. Decisions with one legal action already cost nothing.
- *Unverified.* Leela's time-allocation formula (not read).

Sources: AlphaGo 2016 and AlphaGo Zero 2017 (Nature); Antonoglou et al., "Planning in
Stochastic Environments with a Learned Model" (ICLR 2022); Danihelka et al., "Policy
improvement by planning with Gumbel" (ICLR 2022); Lanctot et al., "Monte Carlo *-Minimax
Search" (arXiv 1304.6057); Wu, "Accelerating Self-Play Learning in Go" (arXiv 1902.10565) and
KataGo's `docs/KataGoMethods.md` and configs; Cazenave, "Batch Monte Carlo Tree Search"
(arXiv 2104.04278); Liu et al., arXiv 1810.11755 and 2006.08785; Justesen et al., "Blood
Bowl: A New Board Game Challenge and Competition for AI" (2019); Pezzotti, "MimicBot" (arXiv
2108.09478); botbowl `docs/mcts.md` and the Bot Bowl III page; chessprogramming.org
"Sequential Probability Ratio Test" and "Match Statistics"; the Fishtest mathematics page;
Lc0 options; onnxruntime.ai execution-provider and I/O-binding pages; docs.rs `ort`;
OpenSpiel `mcts.py`; DeepMind `mctx`.

## Decisions (Claude, each reversible; say so if one is wrong)

| # | Decision | Why |
|---|---|---|
| C1 | **Win rate = (wins + ½ draws) / games**, as in the BC paper's tables, with wins, draws and losses always shown beside it. | One convention across BC and search results. |
| C2 | **The baseline is frozen**: the BC model of step 0 (until it exists, the paper's checkpoint `ml/game_bc/runs/g17_seed2/epoch_117.pt` of 12-02), greedy, all decisions by the model. Once frozen it is never retrained during §A. | "Outperform the pure BC agent" needs a fixed opponent. |
| C3 | **AlphaGo (2016) is the template, not AlphaZero**: supervised policy → RL policy by self-play → value network on self-play games → search using the supervised policy as prior and the value network (mixed with fast rollouts) as evaluator. Training the policy on search visit counts (AlphaZero) is group A9, used only if the goal is not reached without it. | It is what was asked for and it is the cheaper pipeline: the search is used only at test time. |
| C4 | **Dice are chance nodes.** Blood Bowl without cards has no hidden information, so the only change to AlphaGo's tree is a chance node per roll. | `FAST_CORE_SPEC.md` §9.2; the user's 11-26 search design (`docs/MCTS_SEARCH_SPEC.md`). |
| C5 | **Pregame purchases, kick-off formations and the decisions of the kick-off itself** (kick target, touchback, kick-off event moves) **are not searched** in the first version: the BC policy answers them. The search runs from the first turn of a drive to its end. | A formation is one move with an enormous branching factor; the gain is in play. Revisit in A9. |
| C6 | **Search needs a fully native game.** A game that hands a step back to the old engine cannot be forked. §A therefore runs on an **arena set** of match-ups that play 100 % natively (A1.2), not on the whole of BB2025, and does not wait for the F14.4 certification run. In exchange every evaluation game is re-played on the old engine from its tape (A7.3). | Lets §A start before §F is finished without trusting an uncertified engine. |
| C7 | **Seeds:** arena games use their own fixed block of the seed map, every game its own seed, both agents play both sides of each seed. No Java is ever run. | `docs/TEST_STRATEGY.md`; N6. |
| C8 | **The Java GUI client** (a client, not the Java engine) is used for the videos and for the human game, as `ml/game_bc/watch.py` and `scripts/play_bot.py` do today. | Needed for both user wishes; N6 forbids the Java *engine*. |

## The agent in one page

```
            2,224 replays                 self-play on the fast engine
                 │                                   │
        BC policy p_σ (have)  ──►  RL policy p_ρ  ──►  value network v_θ
                 │                    (A5)                 (A4)
                 │                                          │
   fast rollout policy p_π (A6) ──────────┐                 │
                 │                        ▼                 ▼
                 └──── prior ────►  search with chance nodes (A3)
                                    leaf value = (1-λ)·v_θ + λ·rollout
```

- **Decision node:** a prompt for one coach. Children are the legal actions, with the BC
  policy's probabilities as prior. Selection is PUCT. Values are stored from the home side's
  view and read with the sign of the side to move (a turn is many decisions by one side).
- **Chance node:** one per roll; see "Chance nodes" below.
- **Leaf:** evaluated by the value network, in batches on the GPU; optionally mixed with a
  truncated rollout by the cheap rollout policy.
- **Move played:** the most visited root action. The subtree below it and the dice that fell is
  kept.

## Chance nodes

Reviewed 2026-12-23; this replaces the one-line design of the first version of this file. The
changes and their reasons are in the table at the end of the section.

**One node per roll, in a hierarchy.** A dodge that fails leads to an armour roll, that to an
injury roll. Each is its own chance node, so the tree grows by the *sum* of the rolls' outcomes
along a chain, not their product. A re-roll offer between two rolls is an ordinary decision
node of the coach who owns it.

**Outcome classes are found by running the engine, not declared.** At a new chance node every
face of the roll (every face combination of a multi-die roll, up to 216) is applied to a copy
of the state and the engine runs to its next stop (the next roll, the next decision, or the end
of the game). Faces that reach the same state hash are one class; its probability is its share
of the faces. This costs microseconds per node against hundreds for a network call. It gives
the exact probability with every modifier and skill included, it merges faces that do not
matter (an armour roll that fails to break is one class whatever was rolled), and it cannot
disagree with the engine. The declared classes of F16.4 become a cross-check, not the source.
A roll with one class is not a node at all.

**Two kinds.**

- **Enumerated** (at most `K = 10` classes: covers a d6 against a target, block dice, a d8
  bounce). All children are created when the node is created, and all
  decision-node leaves below it, through nested enumerated nodes, are evaluated in one network
  batch. No child is ever "not yet visited".
- **Roll leaf** (user, 2026-12-23: more than 10 classes, a roll whose faces cannot be listed,
  or a placement roll inside a chain of rolls, see "Chains of rolls": an inaccurate pass, a
  throw-in, the bounce after a failed pick-up). The roll is **not made** in the tree.
  The state just before it is a leaf, evaluated by the value network, and nothing is searched
  below it. Details in "Roll leaves" below.

### Chains of rolls: player rolls are followed, everything else is cut

User, 2026-12-23: "I want any sub tree of chance nodes to be truncated into a roll leaf.
However, we must make sure this doesn't affect block rolls, with possible skill and team
re-roll effects, armor rolls etc. A chance node must of course not branch out for every roll
result, but for every outcome result. E.g. Knocked out is one outcome branch. 7 and 8 are
not." This replaces the earlier design of provisional leaves that open on a later visit.

**Branches are outcomes, not dice results.** This is what grouping by state does ("Outcome
classes are found by running the engine"): an armour roll has two branches (broken, not
broken), an injury roll three (stunned, knocked out, casualty), a pass roll four. One guard is
needed: if the engine state keeps the dice it rolled (for a report or a later re-roll
display), a 7 and an 8 would differ in the hash and split. The search therefore groups on a
hash that leaves such fields out, and a unit test fixes the branch counts of the common rolls
(A3.3).

**Every roll belongs to one of two families** (a generated table, one row per dice site of
`docs/fast/dice.md`, A3.3b):

- **Player rolls:** what happens to a player or whether he succeeds. Block dice; every test
  against a target (dodge, rush, pick-up, catch, pass, interception, leap, the skill tests
  such as Bone Head); armour, injury, casualty, regeneration, the apothecary's roll; and the
  re-rolls of all of these.
- **Placement rolls:** where something lands or who is picked. Bounce, scatter, deviation,
  throw-in, the scatter of a thrown player or a bomb, a random player or square.

**The rule for a chain of rolls with no decision between them:**

1. **Player rolls are always followed, however deep the chain.** Block dice → (a Brawler or
   Pro re-roll) → armour → injury → casualty stays a full nested tree with exact
   probabilities, and so does both players falling. A team re-roll or an apothecary is a
   decision node in the middle of it, as before. Nothing here is ever truncated.
2. **A placement roll that follows another roll is a roll leaf.** A failed pick-up or catch
   ends at "ball about to bounce from this square", one network value.
3. **A placement roll straight after a decision** (a player pushed onto the ball) is opened if
   it has at most 10 outcomes, and **every outcome of it that needs another roll is a roll
   leaf** (the catch by the player it landed on). With more than 10 outcomes it is a roll leaf
   itself.

So a subtree of chance nodes exists only inside a player-roll chain. A safety cap of 64 leaves
per simulation stays as an alarm, not a mechanism: the census (A3.4c) reports whether any
player-roll chain reaches it, and a chain that does is cut with a roll leaf and logged.

Consequence for the value network: catch and bounce states are roll leaves often, so the
pre-roll encoding (A4.1b) and the recorded pre-roll states (A4.3) cover every roll kind.

Consequence to know: after a failed pick-up the search does not see where the ball goes; the
network's value of "loose ball here, turnover" stands in. Rule 2 could instead open one layer
of a bounce after a player roll; that is a setting (`bounce_after_roll = leaf | open | near_root`)
for A7.4 to measure, default `leaf` as asked. `near_root` opens the bounce only below the
actions the agent is choosing between right now (the first roll chain under the root) and
keeps the leaf deeper in the tree: the rare bad bounce is seen where the decision is made, at
a few extra evaluations per search. A4.5 reports, for the bounce, how often one outcome's
value lies far from the pre-roll value (the "rare but really bad" cases) and the network's
error on exactly those.

### Drive leaves

User, 2026-12-23: "I want leaf nodes whenever a drive starts or ends." The tree never crosses
a drive boundary.

- **A drive ends** with a touchdown or the end of a half. That state is a leaf: the real
  result if the game is over, else one call of the value network on the *between-drives*
  state. Nothing of the kick-off that follows is ever in the tree: no knock-out recovery, no
  set-up, no kick deviation, no kick-off event.
- **Between-drives encoding** (A4.1b): no board. Score, half, turns left for both teams, who
  kicks next, both squads with each player's status (available, knocked out, casualty, sent
  off: the existing dugout embedding), re-rolls, apothecaries and bribes left, weather,
  inducements still in hand. The knock-out rolls have not been made; the network learns their
  average.
- **A drive starts** with decisions of its own: kick target, touchback, the moves of a Blitz,
  Quick Snap, Solid Defence or High Kick event. With the tree stopping at the drive boundary
  these are never inside a search. When one of them is the decision to make, the BC policy
  answers it, as it does for set-up (C5, Claude). The search starts at the first turn of the
  drive.
- **What the value network gains:** a touchdown is no longer something the search must look
  past; the "drive" and "half" outcome heads are exact at these leaves' labels.

### Roll leaves

- **What is evaluated:** the state at the moment the engine asks for the roll, e.g. the ball
  out of bounds before the throw-in, or in the air over its target square before the scatter.
  One network call, no dice, no noise; the network has learned the average over the roll's
  outcomes from the games it was trained on.
- **The value network must know these states.** They are not decision points, so nothing in
  the BC pipeline encodes them. The encoder gets a pre-roll form (A4.1b): the same board and
  players, plus the pending roll's kind, the square it concerns (kick or pass target, where
  the ball left the pitch) and whose turn it is; no legal-action planes. Self-play records
  every such state with the game's result (A4.3), and the value network is trained on them
  beside the decision states.
- **What the encoding must hold** is the table "Inputs of a roll leaf" below; the rule behind
  it is that everything the rest of the action depends on, and that the board does not show,
  is an input.
- **A decided game is not evaluated.** If the roll comes after the last turn (MVP, winnings,
  fans), the leaf's value is the real result.
- **The check** (A4.5): on held-out self-play, the network's value of the pre-roll state
  against the mean of its values over 64 rolled outcomes of that same state. If the two agree,
  the leaf is as good as sampling at a fraction of the cost. If they do not, the network has
  not learned the roll for that kind.
- **After the real roll** the search starts fresh from the new state; there is no subtree to
  keep. The evaluation cache remains.
- **Known cost:** an action that leads straight to a roll leaf (a kick-off target) is judged
  by the network alone, one ply deep. The search cannot plan around a scatter.

### Inputs of a roll leaf

User, 2026-12-23: "We need state info like, where the ball is right now, even if it is 'in
air' or out of bounds, maybe other details that are needed for such roll leaves to be
correctly evaluated."

At a decision the BC encoding gives the ball as one square (none when it is off the pitch) and
two flags, `ball_in_play` and `ball_moving`. That is not enough before a roll. A roll leaf
adds:

| Input | Form | Why |
|---|---|---|
| **Ball status** | one of: held, on the ground, in the air (kick), in the air (pass), about to bounce, out of bounds, carried by a thrown player, not in play | The same square means different things in each |
| **Ball square** | a plane: where it lies; in the air, the square it is aimed at; out of bounds, the last square it was on | A throw-in starts from the exit square; a scatter from the target |
| **Where it came from** | a plane: the thrower's or kicker's square | A wildly inaccurate pass deviates from the thrower, not the target |
| **Exit edge** | which side line or end line, and the direction the ball was travelling | Fixes the throw-in template; a corner square alone is ambiguous |
| **Pending roll** | one-hot over the roll kinds that become leaves (from the census, A3.4c) | Kick deviation, kick-off table, throw-in, pass deviation or scatter, thrown-player scatter, bomb scatter, ... |
| **The action under way** | the action category the BC encoding already has (pass, throw team-mate, kick team-mate, bomb, punt, ...), now also set during a kick-off | Says what follows the roll |
| **Results so far in this action** | pass or throw quality (accurate, inaccurate, wildly inaccurate, fumbled); whether Kick, a re-roll or a skill was already used on it | They change the rolls that follow and are not on the board |
| **Players the roll concerns** | the existing acting / defender / subject marks: thrower, intended receiver, thrown player, kicker | A thrown player is off his square while in the air |
| **Whose turn, and who kicks** | the team whose turn is running; at a kick-off the kicking and the receiving team | No coach is "deciding", so the view must be stated; a touchback depends on the receiving half |
| **Turnover already certain** | flag | Whether the turn goes on after the roll decides most of the value |
| **What is left of the turn** | per player: has acted, can still act; the acting player's movement left; blitz / pass / hand-off / foul used | Already in the BC encoding, kept |
| **Match state** | half, turns left for both, score, weather, re-rolls, bribes, apothecaries | Already in the BC encoding, kept |

Some of these are not fields of the fast state but of the pending step's own context (the
throw-in's start square, the thrown player, the pass quality). The encoder reads them there.

**Finding what is missing, mechanically (A4.1c).** The fast state is the whole truth of a
game, so the audit is a table with one row per field of the fast state and of every step
context that can be pending at a roll leaf: *encoded as*, *derivable from*, or *left out
because*. No row may be empty. This covers the decision states too, where the value network
may need things the BC policy never had (prayers and kick-off results in effect,
once-per-game skills used).

### Rolls that can have 10 or more outcomes

Read 2026-12-23 from the generated dice inventory `docs/fast/dice.md` (181 live main-stream
draw sites, 6 shuffle sites). "Outcomes" below is the number of distinct dice results; the
number of distinct *states* is lower where results coincide, and the census (A3.4c) measures
it on real games. Every other live site is one d6 or d3 against a target, or 2d6 against a
threshold (armour, injury), with 2 to 4 outcomes.

| # | Event | Dice (file) | Outcomes | When |
|---|---|---|---|---|
| 1 | **Kick-off deviation** | d8 direction, d6 distance (`step_kickoff_scatter_roll`) | up to 48 | every kick-off |
| 2 | **Kick-off event** | 2d6 table (`step_kickoff_result_roll`) | 11 | every kick-off |
| 3 | Kick-off event effects: Pitch Invasion, Officious Ref, Dodgy Snack (random players), Cheering Fans, Charge / Solid Defence / Quick Snap (d3 players), weather change with ball scatter | d6s, d3, pick among players on the pitch (`step_apply_kickoff_result`) | tens to thousands | some kick-offs |
| 4 | **Throw-in** | d3 direction, 2d6 distance (`throw_in_ball`) | 33 | ball leaves the pitch |
| 5 | **Inaccurate pass** | three d8 in a row (`step_missed_pass`, `scatter_ball`) | up to 512 | a pass that misses |
| 6 | Wildly inaccurate pass, deviation | d8, d6 | up to 48 | a pass that misses badly |
| 7 | **Bounce chain** | d8 per bounce, each followed by a catch roll or another bounce (`bounce_ball`) | 8 per bounce; over 10 from the second | failed pick-up or catch, ball on a prone player's square |
| 8 | Thrown team-mate scatter | three d8 (`scatter_thrown_player`), then landing and perhaps a bounce | up to 512 | Throw Team-Mate |
| 9 | Kick Team-Mate distance | d6s (`step_kick_team_mate`), then scatter | over 10 with the scatter | Kick Team-Mate |
| 10 | Bomb scatter | d8s (`step_init_bomb`, `scatter_bomb`) | up to 512 | Bombardier |
| 11 | Punt | d6 direction, d6 distance (`step_punt_direction`, `step_punt_distance`), then bounce | 36 and more | Punt |
| 12 | **Casualty** | d16, d6 for a lasting injury (`roll_casualty`) | 16 and more by dice; about 9 kinds of result | every casualty |
| 13 | **Block with two or three dice** | block dice (`step_block_roll`) | effect classes of the two players (decision 2026-12-24): at most 15 with two dice, 35 with three; 10.5 and 16.8 on average | most blocks |
| 14 | Multiple Block | two block rolls at once (`step_block_roll_multiple`) | product of the two | Multiple Block |
| 15 | Knock-out recovery | d6 per knocked-out player (`step_end_turn`) | 2 per player: 16 with four | end of every drive |
| 16 | Sweltering Heat | d3 players per team, picked at random (`step_end_turn`) | many | end of a drive in that weather |
| 17 | Throw a Rock, stalling penalty | d6, then a d26 column or a random player (`step_throw_a_rock`, `stalling_extension`) | 26 and more | inducement; stalling |
| 18 | Weather (start, Weather Mage) | 2d6 (`roll_weather`) | 11 by sum, 5 weathers | start of game, inducement |
| 19 | Prayers to Nuffle | shuffled table, random player (`step_prayers`, `player_selector`) | 16 and more | before the game |
| 20 | Master Chef | 3d6 per team (`step_master_chef`) | 4 per team, 16 with both | start of each half |
| 21 | Riotous Rookies, spectators, coin | d3s, shuffles | many | before the game |
| 22 | MVP, winnings, dedicated fans, player loss, penalty shoot-out | picks and d6s (`step_mvp`, `step_dedicated_fans`, ...) | many | after the last turn |

How each is treated:

- **Never in the tree, because of the drive leaves: 1–3, 15, 16, 18–22.** The list that
  matters inside a search is 4–14 and 17.
- **4–6, 8–11, 14, 17:** roll leaf (or sampled node, per A7.4b).
- **7, bounce chains:** cut, as in "Chains of rolls": a bounce after another roll is a roll
  leaf; a bounce straight after a decision is opened one layer.
- **12–13, the knock-down chain** (block dice, re-rolls, armour, injury, casualty) is never
  cut.
- **13, blocks, are the exception: always enumerated, never a leaf.** A two-dice block is the
  most common roll in the game and the search must see through it; 15 children each needing
  one evaluation is affordable. Three dice (35) is the open cost: the census gives its share,
  and A7.4 tries enumerating it in full against keeping only the distinct *choices* (the
  chooser's best face decides, so many pairs lead to the same continuation).
- **12, casualty:** enumerated if the census finds 10 or fewer distinct states, which is
  likely, as the injured player leaves the pitch whatever the result.

### Sampled nodes (the second approach)

User, 2026-12-23: "Try both approaches and compare them". Both are built behind one setting
(`large_rolls = leaf | sampled`) and compared in A7.4b; the winner becomes the default.

- **A sample is a whole chain.** One sample rolls this roll and every roll after it until the
  next decision or the end of the game. The children of a sampled node are therefore decision
  (or terminal) states, never further chance nodes: for a scatter, "where the ball ended and
  who holds it". Samples that end in the same state hash are one child with a count.
- **Where the dice come from.** A generator owned by the search, seeded from the game seed,
  the decision's number and the sample's index. Never the game's own dice stream: the search
  must not see the rolls the game is going to make. Same seed, same search.
- **First visit: a batch.** A new sampled node draws `m₀` samples (start 4) and evaluates them
  in one network batch, for the same reason enumerated nodes are created whole: one lucky or
  unlucky first sample must not decide whether the action above is explored again.
- **Widening.** After `n` visits the node may hold `max(m₀, ceil(c · n^α))` samples (start
  `c = 2`, `α = 0.5`). A visit draws a new sample while there is room; otherwise it descends
  into the child with the fewest visits relative to its count.
- **Value:** the mean of the children's values weighted by their counts. Sampling is with
  replacement from the true distribution, so this is an unbiased estimate of the expectation
  over the children's current values.
- **Promotion.** If the classes of the first roll are known (it could be listed but had more
  than `K`) and every one of them has been drawn, and the chain below is short, the node is
  rebuilt as an enumerated node with exact probabilities.
- **Same dice for sibling actions.** The sample with index `j` uses the same dice under every
  action of one decision node, so two kick targets or two pass targets are compared on the same
  scatter rolls, not on different luck.
- **After the real roll:** the child with the real outcome's hash is kept if it exists;
  otherwise the search starts fresh (the evaluation cache remains).

**Value of a chance node** is always computed from its children, never a running average of
simulation returns: enumerated `Σ pᵢ · Qᵢ` with the exact `pᵢ`; sampled the mean over children
weighted by sample count. After a simulation the nodes on its path are recomputed bottom-up:
chance nodes as above, decision nodes as the visit-weighted mean of their children and their
own evaluation. So dice noise never enters the value of an enumerated roll.

**Descent through a chance node:** the child with the largest `pᵢ / (1 + nᵢ)`, so visits follow
the probabilities without sampling noise. At a sampled node: a new sample when widening allows,
else the least-visited child relative to its count.

**After the real roll** the search keeps the child whose class the real dice fell in. If a
sampled node has no such child, the search starts fresh from the new state; the evaluation
cache still holds what was computed.

**The tree is a tree.** Positions reached by two orders of activation share their *network
evaluation* through a cache keyed on the position hash, but not their node. Sharing nodes makes
a graph, and in a graph the recomputed values of the other parents go stale. Node sharing is an
option to measure later (A7.4), not part of the first version.

**The budget is counted in network evaluations**, with simulations reported beside it, because
one simulation costs one evaluation at a plain move and fifteen at a two-dice block.

| Changed from the first version | Why |
|---|---|
| Classes found by applying faces, not from the F16.4 table | Exact with all modifiers, no table to get wrong, microseconds |
| All classes of a small roll created and evaluated at once | Visiting the likeliest class first (usually success) made every risky action look good until its failure branch was reached: an optimism bias on exactly the decisions that lose games |
| Value from children with exact probabilities | Removes dice variance from the backup; the visit-count average only approximates it |
| Tree, with a shared evaluation cache | Keeps the recomputed values correct |
| Large rolls are leaves valued before the roll (user, 12-23, as in the 11-26 design) | One evaluation, no sampling noise, no widening machinery; the price is pre-roll states in the value network's training (A4.1b, A4.3) |
| Budget in evaluations | Simulations are not of equal cost |

## Risks (read before starting)

- **"Near 100 %" against BC may be capped by dice.** BC beats the scripted agent 0.958, and
  that is the size of gap asked for here, against a much better opponent. Draws are common in
  Blood Bowl. If the curve of win rate against search budget flattens below 0.95, that is a
  finding to report with the curve, and A9 is the next lever. The gates below are G1 (search is
  better, statistically) and G2 (0.95).
- **The value network is the weak part.** The outcome heads trained on replays memorised the
  games (`MCTS_SEARCH_SPEC.md` §4). Here the value network is trained on tens of thousands of
  self-play games instead; A4.5 is the check, and A3.9 gives a hand-made evaluator as control so
  a failure can be placed on the evaluator or on the search.
- **The network, not the engine, is the bottleneck.** At 1.5 µs per engine decision the GPU
  decides the simulation rate. A2.6 measures evaluations per second first; every budget below
  is an estimate until then.
- **The encoder must match Python value for value** (A2.2), or the BC prior is silently wrong.
  The check is 10,000 positions, equal to the last bit of the float.
- **The fast engine is not certified.** Mitigated by C6 and A7.3.

---

## A0 — Baseline and protocol

- [ ] **A0.1 Freeze the baseline.** Confirm the paper's current checkpoint and its engine
  build; copy both to `D:/ffb_alpha/baseline/` with a manifest (checkpoint hash, shards,
  command). **Done:** manifest written; the number in C2 corrected if it moved. (S)
- [ ] **A0.2 Arena protocol.** Written into this file: arena set (A1.2), teams (the fixed
  `data/teams/bb2025` specs), seed block (`scripts/seed_map.py`, new suite `alpha25`), both
  sides per seed, the win rate of C1 with a 95 % interval (paired bootstrap over seeds), games
  per measurement: 200 for a comparison, 1,000 for a headline number. **Done:** section "Arena
  protocol" below filled; seed block reserved. (S)
- [ ] **A0.3 BC against itself and against scripted on the old engine.** The reference numbers
  for the arena set, from saved games where they exist (no re-run of games whose inputs did not
  change). **Done:** table "Results" has its first rows. (S)
- [ ] **A0.4 Data root.** `D:/ffb_alpha/` (`baseline`, `selfplay`, `value`, `rl`, `arena`,
  `video`); `ml/alpha/` for the Python; `crates/ffb-search` for the Rust. **Done:** layout in
  this file. (S)

## A1 — What the fast engine must provide

These are §F items; they are worked in `FAST_CORE_SPEC.md` and ticked there. This group only
names the ones §A stands on and adds two of its own.

| Need | §F item |
|---|---|
| A game starts in the fast engine from two team files | F12.27 |
| Action encoding, `legal()` for every prompt kind | F13.1, F13.2, F13.8, F13.9 |
| Routes as the BC labels use them (`find_routes`, path probability) | F13.4, F13.5 |
| Dice back ends: tape, stop-at-roll, policy | F16.1–F16.3 |
| Declared outcome classes, as a cross-check only (A3.3) | F16.4 |
| Fast engine against itself is deterministic | F14.2 |

Not needed for §A: the certification run (F14.4), tuning (F15), the server replacement (F17).

- [ ] **A1.1 Critical path agreed with the §F work.** The table above is put at the head of the
  §F queue after the action groups that the arena set needs. **Done:** `FAST_CORE_SPEC.md`
  RESUME HERE names the order. (S)
- [ ] **A1.2 Arena set: match-ups that are 100 % native.** Start with human v orc (the video
  match-up), grow to the eight races of the BC paper as §F ports their steps. A match-up
  enters the set when 200 games by the random agent and 200 by the BC agent finish with zero
  hand-backs and zero differences in the differential runner. Equal team values, so the
  purchase prompt offers nothing. **Dep:** the table above. **Done:** list in this file, with
  the build hash. (M)
- [ ] **A1.3 No-hand-back build.** A `ffb-fast` feature that panics instead of handing back,
  used by everything in §A. **Dep:** A1.2. **Done:** unit test; arena set plays on it. (S)

## A2 — The network on the fast engine

- [ ] **A2.1 Export.** `ml/alpha/export.py`: the BC checkpoint to ONNX (play head, formation
  heads, later the value head), fixed opset, dynamic batch. **Done:** ONNX outputs equal PyTorch
  within 1e-5 on 1,000 saved positions. (S)
- [ ] **A2.2 Observation encoder in Rust** (= F16.6). From the fast state straight into the
  batch tensor: player-embedding inputs, dugout, global features, reach planes, legal mask.
  **Cites:** `decision_record::state_json`, `ml/game_bc/gfeatures.py`. **Dep:** A1 table.
  **Done:** value for value equal to the Python features on 10,000 positions of every decision
  kind, taken from arena-set games. (L)
- [ ] **A2.3 Action index** (= F16.7). Policy-head index ↔ fast-engine action, both ways,
  `MOVE_TO` / `MOVE_SHORT` included. **Done:** round trip on every legal action of the 10,000
  positions; BC's top action through the index equals the present pipeline's. (M)
- [ ] **A2.4 In-process inference** (= F16.12). ONNX Runtime with the GPU provider inside
  `ffb-search`; CPU provider as fall-back. **Dep:** A2.1. **Done:** outputs equal
  `ml/game_bc/serve.py` within float tolerance. (M)
- [ ] **A2.5 Batcher** (= F16.11). Workers park at a leaf and write its observation into a
  shared batch; one inference thread runs full batches or partial ones after a deadline.
  **Done:** unit test with a stub network; no worker ever waits for a batch of one. (M)
- [ ] **A2.6 Measure evaluations per second.** Batch 1 to 1,024, GPU and CPU, half precision
  tried. **Dep:** A2.4, A2.5. **Done:** table in this file; the budgets of A4, A5 and A7
  recomputed from it. (S)
- [ ] **A2.7 BC agent on the fast engine.** The raw policy plays whole games in process, no
  Python. This is the "pure BC agent" of every comparison. **Dep:** A2.2–A2.4, A1.3. **Done:**
  same action as the present `ModelAgent` at every decision of 20 games (same seeds, old engine
  beside it); 1,000 games v itself are 0.50 within the interval. (M)
- [ ] **A2.8 Game runner (`VecEnv`, = F16.5).** N games per thread feeding one batcher; game
  records (positions, actions, dice tape, result) written as shards. **Dep:** A2.7. **Done:**
  games per second recorded for BC self-play. (M)

## A3 — Search

Developed against a `SearchGame` trait and a small dice game with a known optimal answer, so it
does not wait for A1 or A2.

- [ ] **A3.1 `SearchGame` trait and the toy game.** `legal`, `apply`, `roll` (the pending
  roll's dice and sides, or "cannot be listed"), `apply_faces`, `terminal`, `to_move`, `hash`.
  Toy: a short push-your-luck game with nested rolls, a re-roll decision and one many-outcome
  roll, solved exactly by expectimax in the test. **Done:** U. (S)
- [ ] **A3.2 Tree** (= F16.9). Decision and chance nodes in an arena, children as index
  ranges; a tree, not a graph; evaluation cache keyed on the position hash; states kept at the
  root and at turn boundaries and rebuilt elsewhere by replaying actions and stored dice.
  **Done:** U; memory per million nodes and the cache hit rate measured. (L)
- [ ] **A3.3 Outcome classes by enumeration.** Apply every face, run to the next stop, group
  by hash ("Chance nodes"). Single-class rolls make no node. **Dep:** A3.1. **Done:** U on the
  toy game; on the fast engine (with A3.5): a 3+ dodge is 4/6 and 2/6, a two-dice block has the
  right face-pair probabilities, an armour roll has two classes; where F16.4 declares classes
  they equal the enumerated ones. (M)
- [ ] **A3.3b Roll families and the search hash.** Every live dice site of
  `docs/fast/dice.md` marked player or placement (generated, no empty row; the fast
  `RollKind::Other` is split as far as this needs). The search hash: the position hash without
  fields that only remember dice. **Dep:** A3.3. **Done:** U on the fast engine: armour 2
  branches, injury 3 on a plain player, pass 4, a 3+ dodge 2, two block dice at most 15;
  the table checked in. (M)
- [ ] **A3.4 Enumerated nodes, roll leaves, drive leaves.** Full creation and batched
  evaluation of enumerated nodes; the three rules of "Chains of rolls"; roll leaves as in
  "Roll leaves"; a leaf at every drive end ("Drive leaves"). Also tested, on fast-engine
  fixtures: a block with both players down, a Brawler re-roll and a casualty is a full nested
  tree whose leaf probabilities equal brute force over all dice; a failed pick-up ends in one
  roll leaf; a push onto the ball opens 8 squares and the catch below is a roll leaf; no
  chance node lies below a placement roll; no node exists past a drive end.
  **Dep:** A3.3. **Done:** U: probabilities sum to 1 at every enumerated node; leaf
  probabilities equal brute-force enumeration of all dice on small hierarchies; a risky action
  has its failure branch valued after its first simulation; no node is ever created below a
  roll leaf; the search never reads the game's dice stream (a test with a poisoned game
  generator); two searches of one position are identical. (M)
- [ ] **A3.4e Sampled nodes.** The second approach to large rolls, as in "Sampled nodes",
  selected by `large_rolls = sampled`. **Dep:** A3.4. **Done:** U: on the toy game's
  many-outcome roll the sampled value converges to the exact expectation; same seed, same
  search; the poisoned-generator test of A3.4 passes in this mode too. (M)
- [ ] **A3.4b One simulation and the backup.** PUCT descent; `pᵢ / (1 + nᵢ)` at chance nodes;
  expansion with the prior; path recomputed bottom-up on the result vector `(pW, pD, pL)`
  (chance from children with exact probabilities, decision as visit-weighted mean); the
  `draw_value` utility of the side to move applied only when selecting; terminal nodes use the
  real result. **Dep:** A3.4. **Done:** U: on the toy game the root values converge to
  expectimax, and with every roll enumerated they equal it exactly once the tree is full. (M)
- [ ] **A3.4c Chance census.** From 200 arena-set games: every roll kind with its number of
  classes (distribution), share enumerated / sampled, leaves per simulation. Sets `K`, the leaf
  cap and the widening constants. **Dep:** A3.3, A3.5. **Done:** table in this file. (S)
- [ ] **A3.4d Probabilities against the real dice.** At 1,000 chance nodes taken from games,
  play the roll 10,000 times with the seeded dice of the engine; class frequencies must agree
  with the enumerated probabilities (chi-square). Catches a roll the engine makes that the
  stop-at-roll dice do not see. **Dep:** A3.3, A3.5. **Done:** U, no node rejected. (S)
- [ ] **A3.5 `FastGame`: the trait on the fast engine.** Fork by copy, `ChanceDice`. **Dep:**
  A1 table, A3.1. **Done:** U: fork at every decision of 20 games, same actions and dice on
  both copies, equal hash. (M)
- [ ] **A3.6 Search agent, single thread.** Budget in network evaluations per decision
  (simulations reported beside it); skips decisions
  with one legal action; plays the most visited action; keeps the subtree. Setup and purchases
  by the BC heads (C5). **Dep:** A3.4b, A3.5, A2.7. **Done:** with one simulation and no
  exploration it plays the raw policy's action at every decision of 20 games. (M)
- [ ] **A3.7 Parallel search** (= F16.10). See "Parallelism" below: (a) several simulations
  in flight in one tree on one thread, held apart by virtual loss, their leaves evaluated as
  one batch; (b) only if a profile shows the tree or the engine, not the GPU, as the limit:
  several threads on one tree with atomic statistics. **Dep:** A3.6, A2.5. **Done:** same win rate as the
  single thread at the same budget, within the interval; simulations per second by thread
  count. (L)
- [ ] **A3.8 Self-play options.** Dirichlet noise at the root, temperature on the visit counts
  for the first decisions of a turn. Off in every evaluation. **Done:** U. (S)
- [ ] **A3.9 Hand-made evaluator.** Score, time left, ball position and possession, players on
  the pitch. The control for the value network. **Done:** U; search with it v raw BC measured
  on 200 games. (S)
- [ ] **A3.10 Search log.** Per decision about 20 snapshots (simulations 1, 2, 4, … and the
  last): every root action with prior, visits and value; the root value; the action played.
  **Done:** file read by A8.2. (S)

### Parallelism

The engine costs microseconds per step and the network hundreds per position, and there is
one GPU. So the aim is full GPU batches, not busy cores. Three levels:

1. **Across games (in the vanilla agent from the start).** Each game's search is sequential
   and deterministic. Worker threads each hold many games as state machines; a search that
   reaches a leaf parks and the worker moves to another game; one inference thread evaluates
   the leaves of all games as a batch (A2.5, A2.8, A7.1). A 200-game comparison runs as a few
   hundred searches at once. Nothing about the search changes, so a game's result does not
   depend on how many run beside it.
2. **Inside one simulation.** When all outcomes of a roll are created at once (ladder rung
   1), their leaves are one batch by themselves.
3. **Inside one search (A3.7), for when only one game runs:** the bot against a person, the
   videos. Several simulations in flight in one tree, evaluated together. This changes the
   search (later simulations do not yet know what earlier ones found), so it is a rung of the
   ladder, measured at equal evaluations and at equal seconds per decision. Design, from the
   research below:
   - **One thread gathers the batch.** It descends the tree several times, each descent
     ending at a leaf that waits for the network, then sends them together. The engine costs
     microseconds, so threads would add locks and lose repeatability for nothing; they come
     only if a profile shows the gathering, not the GPU, as the limit.
   - **In-flight visits, not virtual loss.** A descent in flight adds 1 to the visit counts
     on its path (so the exploration term sends the next descent elsewhere) and leaves the
     values alone; the count becomes a real visit when the evaluation returns. Classic virtual
     loss, which pretends the pending descents were lost, is the comparison setting.
   - **Small batches at small budgets:** start at 8 leaves per batch (AlphaGo Zero's number),
     try 16 and 32. A batch may not exceed a fixed share of the decision's budget.
   - **No waiting for what is already known:** a leaf that is the end of a game, or whose
     position is in the evaluation cache, is backed up at once and does not take a batch
     slot.
   - **Chance nodes help:** descents in flight are spread over a roll's outcomes by
     `pᵢ / (1 + nᵢ)` with in-flight visits counted, so they collide less than in a game
     without dice (our expectation, to be measured as collisions per batch).

Self-play without search (A4.3) is level 1 with one network call per decision. The cores are
shared with the other work on this PC; the worker count is a setting.

**What is standard (read 2026-12-23).**

- AlphaGo (2016): one shared tree, 40 search threads on 48 CPUs, networks on 8 GPUs, virtual
  loss, lock-free updates. Threads were needed because its rollouts ran on the CPUs.
- AlphaGo Zero (2017): simulations in parallel on search threads; leaves go to a queue and
  are evaluated in mini-batches of 8; virtual loss keeps the threads on different nodes.
- KataGo's self-play configuration: 128 games at once, **one search thread per game**,
  network batch 128. This is level 1. For a single game it uses several threads on one tree,
  the number tuned by a benchmark.
- Leela Chess Zero: one tree, batches gathered by repeated descents (default 256), with the
  note that larger batches "may reduce strength a bit, especially with a small number of
  playouts"; cached and finished positions are evaluated out of order.
- Research: Chaslot et al. (2008) name leaf, root and tree parallelisation; virtual loss made
  tree parallelisation the standard. Later work reports that virtual loss costs strength
  already at four workers and proposes counting in-flight simulations in the visit term
  instead (Liu et al., "Watch the Unobserved", ICLR 2020), or adding the current mean
  rather than a loss and keeping the evaluation cache apart from the tree (Cazenave, "Batch
  Monte Carlo Tree Search", 2021). DeepMind's `mctx` runs whole searches as a batch over many
  positions, level 1 again.

So level 1 is what everyone uses to produce and compare games, and it is exact. Level 3 is
what everyone uses to play one game fast, and it always costs some strength per evaluation;
the open question for us is only how much at a few hundred evaluations per decision, which
the rung measures.

## A4 — Value network

AlphaGo trained its value network on positions from self-play, one per game, because positions
of one game are too alike. Here: a few positions per game, spread over the drives.

- [ ] **A4.1 Targets: three horizons** (user, 2026-12-23). One trunk, heads trained together:
  **drive** (who scores this drive, or nobody; and on which turn the drive ends, so the clock
  is part of the answer), **half** (score difference at the end of the half, as classes),
  **game** (win / draw / loss). Auxiliary regression targets that cost nothing to label:
  players each side loses before the drive ends. How the search turns them into one number is
  "Value from three horizons" below; A4.5b picks the form.
  **Cites:** `ml/game_bc/build.py` `annotate_outcomes`, `gmodel.py` `VALUE_HEADS`. **Done:**
  written here; unit test on the labels of a recorded game. (S)
**Value from three horizons.** The game result is the only thing that matters, but it is the
noisiest label: dozens of turns of dice lie between a mid-drive position and the final
whistle. The drive result is close and is decided mostly by the position on the board. Three
ways to use the heads, all from one trained network:

1. **Game head alone:** `P(win) − P(loss)`. Right objective, weakest signal.
2. **Fixed mix** of the three heads (the 11-26 design: drive 0.5, half 0.3, game 0.2). Sharper,
   but the objective is wrong where they disagree: one touchdown up with two turns left, a
   team should run the clock, not score.
3. **Composed:** `V(s) = Σ P_drive(outcome, end turn | s) · W(state after that drive)`. The
   drive head says how this drive ends and when; `W` is the win probability of the
   between-drives state that follows (score, turns left, who kicks, squads), which is the
   game head evaluated at a drive leaf. `W` has a small input and one sample per drive of
   every self-play game, so it is learned well. The objective stays the game result and the
   clock is handled, yet the hard part of the prediction is the short one.

**The tree carries probabilities, not one number** (user's idea, 2026-12-23). Every head is a
distribution over three results (game: home wins, draw, away wins; drive: home scores, no
score, away scores). The search backs up the game vector `(pW, pD, pL)` itself: chance nodes
average vectors with their exact probabilities, decision nodes take the visit-weighted
vector. Only *selection* turns it into a number, with a utility that is a setting:

- `draw_value = 0` (default): win 1, draw 0, loss −1; this is the C1 win rate.
- `draw_value = +1`: a draw is as good as a win, i.e. **minimise the chance of losing**.
- `draw_value = −1`: only a win counts; the agent takes risks when level.
- Per side, so the opponent in the tree can be given its own (default: the same as ours,
  mirrored).

Because the final result has only three values, every attitude to risk about the result is
one such utility; nothing beyond the vector is needed. A drive-level utility ("score this
drive at any price") is available as a style setting but is not the game objective; form 3
above is how drive probabilities properly become game probabilities. All of this needs the
three probabilities to be calibrated, the draw class above all (A4.5).

In all three the half and drive heads also help as auxiliary targets: they give the trunk
gradient from labels that are much less noisy than the game result.

- [ ] **A4.5b Which value form.** Offline, on held-out self-play games: loss and calibration
  of forms 1 to 3 against the real game result, by game phase. In play: search with each
  form v raw BC, 200 games, same seeds. **Dep:** A4.4, A7.2. **Done:** table; the form
  chosen; the losing forms stay as settings. (S)
- [ ] **A4.1b Pre-roll and between-drives states in the encoder.** Two more forms of the Rust
  encoder. Between drives: as in "Drive leaves", fixtures after a touchdown and at half-time.
  Pre-roll, for every roll kind (any can be a provisional leaf): board and players as at a
  decision, plus every row of "Inputs of a roll leaf"; no legal planes. It has no Python counterpart to match (replays do not yield
  these states), so its test is a hand-built fixture per roll kind in the census: a kick in
  the air, a ball out of bounds at a side line, at an end line and at a corner, an inaccurate
  and a wildly inaccurate pass, a thrown player with and without the ball, a bomb. **Dep:**
  A2.2, A3.4c. **Done:** U, one fixture per leaf roll kind. (M)
- [ ] **A4.1c State audit.** The table of "Finding what is missing, mechanically": every
  field of the fast state and of each step context pending at a roll leaf, marked encoded,
  derivable or left out with its reason; generated from the struct definitions so a new field
  shows up as an empty row. The events of "Rolls that can have 10 or more outcomes" are its
  checklist of pending step contexts. **Dep:** A4.1b. **Done:** table in `docs/`, no empty row; a test
  fails when a field is added without a row. (M)
- [ ] **A4.1d Two states, one encoding.** Over the pre-roll and decision states of 1,000
  self-play games: any two states with equal encodings but different position hashes are
  listed with the fields that differ. Finds what the audit judged wrongly. **Dep:** A4.1c,
  A2.8. **Done:** list empty, or each pair explained. (S)
- [ ] **A4.2 Training script.** `ml/alpha/vtrain.py`: the BC trunk as initialisation, a value
  head on top, a separate network from the policy so the frozen prior cannot drift; game-level
  train / validation / test split; early stopping on validation. **Done:** runs on a fixture.
  (M)
- [ ] **A4.3 Self-play data, round 1: BC v BC.** Sampled play (temperature 1) on the arena set,
  no search. Estimate before A2.6: about 700 network calls per game, so 50,000 games is hours,
  not days. Each game re-played from its tape on a second thread as a determinism check on a
  1 % sample. Every drive-end state and every large-roll state of every game is recorded
  too, and a fixed share of the small-roll states (they are many). **Dep:** A2.8, A4.1b.
  **Done:** 50,000 games in `D:/ffb_alpha/selfplay/r1`; result
  distribution and game length recorded. (M)
- [ ] **A4.4 Train v1.** On round 1. **Dep:** A4.2, A4.3. **Done:** test loss against the
  prior-only baseline (the result frequencies) and against the replay-trained outcome heads.
  (M)
- [ ] **A4.5 Is the value network any good?** Calibration plot by game phase; held-out FUMBBL
  replays as a second test set (does a network trained on BC games rate human games sensibly?);
  the roll-leaf check per roll kind (value before the roll against the mean value over 64
  rolled outcomes); search with v1 against search with the hand-made evaluator, 200 games. **Dep:** A4.4, A3.9.
  **Done:** figures in `D:/ffb_alpha/value/`, verdict here. (S)
- [ ] **A4.6 Round 2 data from the RL policy** (AlphaGo's recipe: the value network evaluates
  the stronger policy's games). Only if A5.4 says the RL policy is stronger. **Dep:** A5.4.
  **Done:** v2 trained and compared to v1 inside the search, 200 games. (M)

## A5 — RL policy network

AlphaGo's second stage: the supervised policy improved by policy-gradient self-play against a
pool of its earlier versions. In AlphaGo the RL policy was *not* the search prior (the
supervised one was better there); it produced the games for the value network. Kept small.

- [ ] **A5.1 Trainer.** `ml/alpha/rl.py`: REINFORCE on the game result with the value network
  as baseline, opponent drawn from a pool of earlier checkpoints, games from the A2.8 runner,
  starts from the BC weights, formation heads frozen. **Dep:** A2.8, A4.4. **Done:** fixture
  test; one iteration end to end. (M)
- [ ] **A5.2 Guard rails.** The BC loss on replay batches is mixed into every RL update and
  only lowered while play keeps improving (MimicBot's cloned policy collapsed under plain RL,
  research note 5). KL to the BC policy logged per decision kind; stop and roll back
  when the raw win rate against BC falls; a checkpoint every N iterations into the pool.
  **Done:** U. (S)
- [ ] **A5.3 Run.** Budget: 20,000 to 50,000 games, set after A2.6. **Dep:** A5.1, A5.2.
  **Done:** curve of raw win rate v BC by iteration. (M)
- [ ] **A5.4 Verdict.** RL raw v BC raw, 1,000 games; and RL as search prior v BC as search
  prior, 200 games (AlphaGo's finding, checked here). **Done:** rows in "Results"; the prior
  and the value data source chosen. If RL is not stronger, A4.6 is closed as not needed and
  the report says so. (S)

## A6 — Fast rollout policy

AlphaGo mixed the value network with the result of a fast rollout (λ = 0.5). Earlier Blood
Bowl work found *random* rollouts worthless, and the user's 11-26 design has none. The fast
engine makes a cheap learned rollout affordable, so it is built and measured; λ = 0 is an
allowed outcome.

- [ ] **A6.1 Rollout policy.** A small network on the CPU (linear or one hidden layer over the
  encoder's per-action features), distilled from the BC policy on the replay shards. **Done:**
  top-1 against BC and microseconds per decision recorded. (M)
- [ ] **A6.2 Truncated rollout.** From the leaf to the end of the drive or N turns, then the
  value network; many per second per core. **Dep:** A6.1, A3.5. **Done:** U; rollouts per
  second. (S)
- [ ] **A6.3 Mixing.** Leaf value (1 − λ)·v + λ·rollout; λ ∈ {0, 0.25, 0.5} at equal time per
  decision, 200 games each v raw BC. **Dep:** A6.2, A4.4. **Done:** λ chosen, rows in
  "Results". (S)

## A7 — Evaluation and the goal

- [ ] **A7.1 Arena on the fast engine.** Any two agents (raw BC, raw RL, search with its
  options), the protocol of A0.2, resumable, results as JSON lines. **Dep:** A3.6. **Done:**
  raw BC v raw BC is 0.50 within the interval. (S)
- [ ] **A7.2 GATE G1: search beats its own prior.** Search (BC prior, value v1, 200
  evaluations per decision) v raw BC, 200 games. **Done:** lower end of the 95 % interval above 0.50. If
  not: A4.5 and A3.9 say whether the evaluator or the search is at fault; fix before going on.
  (S)
- [ ] **A7.3 Every evaluation game verified on the old engine.** The game's actions and dice
  tape are re-played on the existing Rust engine; final score and canonical state must be
  equal. The same re-play writes the replay file the videos use. **Cites:** F16.1,
  `ffb-parity` `replay_record.rs`. **Done:** zero differences on every game counted in
  "Results"; a difference is an §F bug report and the game is not counted. (M)
- [ ] **A7.4 Tuning.** Exploration constant, children kept per node, the chance settings (`K`,
  leaf cap, widening), node sharing across activation orders, λ, value-head mix; each on 200
  games at equal evaluations per decision, one change at a time. **Dep:** A7.2. **Done:** settings
  table here. (M)
- [ ] **A7.4b Roll leaves against sampled nodes.** The same value network (trained with the
  pre-roll states, which the sampled mode simply does not use), the same seeds, equal
  evaluations per decision, at two budgets (the default and four times it, since sampling
  should gain more from a larger budget). Three measurements: each mode v raw BC, 200 games;
  the two modes head to head, 200 games; and offline, the A4.5 roll-leaf check per roll kind.
  Also recorded: evaluations spent on large rolls, and the share of decisions where the two
  modes choose a different action. **Dep:** A7.2, A3.4e, A4.5. **Done:** table here; the
  default chosen (per roll kind if the answer differs by kind); if the difference is inside
  the interval, roll leaves win as the simpler and cheaper. (M)
- [ ] **A7.4c Risk settings.** `draw_value` −1, 0, +1 for the search agent v raw BC, 200 games
  each on the same seeds. Expected: wins / draws / losses shift (fewer losses and more draws
  at +1, more wins and more losses at −1) while the C1 win rate is best at 0. **Dep:** A7.2.
  **Done:** table; a surprise (no shift) means the draw probabilities are not calibrated. (S)
- [ ] **A7.5 Budget curve.** Win rate v raw BC at seven budgets, each double the last, in
  evaluations per decision (range set by A3.4c), 200 games each; simulations and seconds per
  decision beside it. **Done:** figure. (M)
- [ ] **A7.6 Ablations.** No value network (hand-made evaluator); no prior (uniform); RL
  prior; rollouts only; and two for the chance design, at equal evaluations: dice sampled
  once per simulation with no chance nodes, chance nodes with lazy children and visit-average
  backup (the first version of this file). 200 games each. **Done:**
  table. (M)
- [ ] **A7.7 GATE G2: the goal.** Best setting v raw BC, 1,000 games over the arena set, both
  sides. **Done:** win rate ≥ 0.95 with wins / draws / losses and interval; or the plateau is
  documented with A7.5 and A9 starts. Losses and draws of the search agent are saved as replays
  and looked at. (M)
- [ ] **A7.8 Other opponents.** v the scripted agent and v search with half the budget, 200
  games each, so the result is not only relative to BC. **Done:** rows in "Results". (S)
- [ ] **A7.9 Behaviour table.** Touchdowns, turnovers, players unused at a turnover, cages,
  one-turn touchdowns: search v BC v coaches. **Cites:** `crates/ffb-parity/src/behaviour.rs`.
  **Done:** table. (S)

## A8 — Videos

- [ ] **A8.1 Replay of a searched game.** From A7.3's re-play: a replay file the Java client
  opens. **Cites:** `ml/game_bc/watch.py`. **Done:** one human v orc game, search v BC, opens
  in the client. (S)
- [ ] **A8.2 Search overlay.** `policy_video.py` search mode from the A3.10 log: at each
  searched decision the board holds while the snapshots play; candidate squares coloured by
  value and sized by visits; a panel with the top actions (value bar, visits, prior as a thin
  marker); simulation counter; root value over the game against the value network's own
  estimate. Single-option decisions are not held. **Cites:** `MCTS_SEARCH_SPEC.md` §7. **Done:**
  frames of three decisions checked by eye; video opened for the user. (M)
- [ ] **A8.3 The set.** Three videos: search v BC (a win), search v BC (a loss or draw, to show
  what is missing), search v search. With sound (the recording exception). **Done:** files in
  `D:/ffb_alpha/video/`, opened. (S)

## A12 — Search tree viewer

User, 2026-12-23: "a visualization tool, that allows me to watch an abstract view of the
search tree and get an idea of the depth, width, iterations, etc. and inspect the search tree
after each decision is made." Built with the vanilla agent (step 1), because it is also the
tool for finding out why a search plays badly. Runs on this PC: one HTML page opened from
disk, no server, no internet.

- [ ] **A12.1 Tree dump.** After each searched decision the agent writes the whole tree to
  `<game>.tree/<decision>.bin.gz`: per node its parent, kind (decision, chance, roll leaf,
  drive leaf, end of game), side to move, the action or outcome that leads to it (with the
  outcome's probability), prior, visits, value (the result vector when that rung is on), depth
  and the simulation in which it was created; per decision the budget, evaluations, time, the
  action played and, once known, the outcome the real dice gave. A setting chooses every
  decision, every n-th, or none. **Dep:** A3.6. **Done:** U: a dump read back equals the tree;
  size per decision and per game recorded. (S)
- [ ] **A12.2 Growth record.** So the search can be *watched*, not only seen finished: the
  creation simulation of every node (A12.1) plus root-child visits and values at about 50
  points during the search (extends the A3.10 log). **Done:** the viewer rebuilds the tree as
  it stood at any simulation. (S)
- [ ] **A12.3 The abstract view.** `tools/tree_viewer.html`, loads a dump by file picker or
  drag and drop. The tree as an icicle (one row per depth, a node's width its share of
  visits), with a switch to a radial layout: colour is value on one fixed diverging scale,
  decision / chance / leaf kinds have their own outline, the path of the action played and
  the most visited line are marked. No board, no player names: the shape of the search.
  **Dep:** A12.1. **Done:** a 5,000-node tree draws and zooms smoothly; checked by eye
  against the numbers of A12.4 on three decisions. (M)
- [ ] **A12.4 The numbers beside it.** Simulations, network evaluations, nodes, seconds;
  depth: maximum, mean of the simulations, of the most visited line; width: children per
  decision node (mean, maximum), nodes and visits per depth as a bar chart; share of visits on
  the top one, two, three root actions; counts of each node kind; how far the tree got in
  game terms (activations and turns ahead, whether it reached the opponent's turn or the
  drive end). **Dep:** A12.1. **Done:** each number has a unit test against a hand-built
  tree. (S)
- [ ] **A12.5 Watching.** A slider and a play button over the simulations: the tree grows,
  widths and colours move, the counters run. Speed setting; jump to the simulation where the
  final choice first took the lead. **Dep:** A12.2, A12.3. **Done:** shown on one decision.
  (S)
- [ ] **A12.6 Inspecting.** Click a node: a small pitch with the position (ball status as in
  "Inputs of a roll leaf"), the line of actions and outcomes from the root in words, and a
  table of its children (action or outcome, probability or prior, visits, value, network
  value before any search). Click a child to walk down; a search box for "the node where X
  blocked Y". **Dep:** A12.3; the position is rebuilt from the root state and the path, so
  the dump stays small. **Done:** the position shown at ten sampled nodes equals the engine's
  state there. (M)
- [ ] **A12.7 A whole game.** A strip of all decisions of a game (searched ones marked, size
  by tree nodes, colour by root value); click one to load its tree; arrows to step to the
  previous and next decision; after a decision with dice, the outcome that really fell is
  marked in the tree, and "kept subtree" shows what was carried to the next search. **Dep:**
  A12.1, A12.3. **Done:** one full game browsed from kick-off to whistle. (S)
- [ ] **A12.8 Live, while it plays.** The bot of A9 writes the dump after each of its
  decisions and the viewer, left open, picks up the newest one; with A12.5 it can replay how
  that decision was reached while the user thinks about his own move. Off by default in
  rated comparisons (it costs time). **Dep:** A9.1, A12.7. **Done:** used in one game against
  the bot. (S)
- [ ] **A12.9 Two trees side by side.** The same decision searched with two settings (a rung
  of the ladder on and off): both shapes, the numbers of A12.4 in two columns, and the nodes
  that exist in one tree only. **Dep:** A12.3, A12.4. **Done:** used in the write-up of one
  rung. (S)

## A9 — Play against it

The server stays on the old engine (F17 is not needed). At each prompt for its seat the bot
converts the server's game to a fast state (the conversion the differential runner does at
every decision), searches, and answers with the mapped action.

- [ ] **A9.1 `search` agent in the bot seat.** `FFB_BOT=<teamId>:search` with the checkpoint
  paths and a time budget per decision (default 3 s). **Cites:** `crates/ffb-server/src/bot.rs`,
  `scripts/play_bot.py`, `ffb-fast-bridge` `convert.rs`. **Dep:** A3.7, A1.2. **Done:** unit
  test on the conversion at every prompt kind of 20 arena-set games; the bot plays a full game
  against the scripted agent on the server. (M)
- [ ] **A9.2 Outside the arena set.** A match-up or a position the fast engine cannot play
  natively: the bot falls back to raw BC for that decision and says so in the log. **Done:**
  U; the count of fall-backs is shown at the end of a game. (S)
- [ ] **A9.3 One command.** `python scripts/play_alpha.py --team <mine> --opponent <race>
  [--seconds 3]` starts the server, the bot and the GUI client, muted. **Done:** a full game
  played by a person to the final whistle. (S)
- [ ] **A9.4 What it is thinking.** Optional window or chat line per decision: root value and
  the top three actions with visits. **Done:** shown in one game. (S)
- [ ] **A9.5 The user's game.** **Done:** the user has played it. (user)

## A10 — If G2 is not reached: the improvement loop (AlphaZero-style)

Starts only on a documented plateau in A7.7.

- [ ] **A10.1 Self-play with search.** Low budget (50 to 100 simulations), A3.8 options on;
  visit counts and results recorded. **Done:** games per hour; first 5,000 games. (M)
- [ ] **A10.2 Retrain.** Policy on visit counts (replay labels kept in the mix), value on the
  results; a new network replaces the old one only if search with it beats search with the old
  one, 200 games. **Done:** one full round; rows in "Results". (L)
- [ ] **A10.3 Rounds** while the win rate v raw BC still rises. **Done:** G2 reached or the
  curve of rounds documented. (L)
- [ ] **A10.4 Searched formations.** The top-k sampled formations as root actions at a
  kick-off (lifts C5). **Done:** measured on 200 games. (M)

## A11 — Write-up

- [ ] **A11.1 Results report.** `docs/ALPHA_RESULTS.md`: the pipeline figure, "Results",
  budget curve, ablations, behaviour table, what the losses show, compute spent per stage.
  **Done:** file written, figures rendered. (S)
- [ ] **A11.2 `MCTS_SEARCH_SPEC.md` retired** (= F16.15): a pointer to this file. **Done:**
  edited. (S)
- [ ] **A11.3 F16 ticked.** The §F items named "(= F16.x)" above are marked done in
  `FAST_CORE_SPEC.md` with the §A item as their proof. **Done:** `fast_backlog_check.py`
  green. (S)

---

## Order of work

"Plan of work" at the head of this file decides the order (step 0, vanilla, ladder, goal).
The list below is the dependency order of the item groups inside that plan.

1. Now, beside the §F work: A0, A2.1, A3.1–A3.4b (on the toy game), A3.8–A3.10, A4.1–A4.2, A6.1.
2. When the A1 table is native for human v orc: A1.2–A1.3, A2.2–A2.8, A3.5–A3.6, A7.1.
3. A4.3–A4.5 (value v1), then **G1** (A7.2).
4. A3.7, A7.3, A7.4–A7.6; A5 and A6 in parallel; A4.6.
5. **G2** (A7.7), A7.8–A7.9.
6. A8 and A9 as soon as G1 holds; they do not wait for G2.
7. A10 only on a plateau. A11 last.

## Compute

Estimates until A2.6 measures the network. Assumed there: a few thousand evaluations per second
on the GPU in large batches; about 370 decisions per side per game.

| Run | Size | Estimate |
|---|---|---|
| A4.3 BC self-play | 50,000 games, no search | hours |
| A4.4 value training | one network | hours |
| A5.3 RL | 20,000–50,000 games | a night |
| 200-game comparison at 200 evaluations per decision | ~15 M evaluations (fewer with the cache and single-option decisions) | about an hour |
| A7.7 headline, 1,000 games | at the chosen budget | a night |

The machine is shared with the soak and the §F work; GPU runs are one at a time.

## Arena protocol

(A0.2 fills this in.)

## Results

| Agent | v | Games | W / D / L | Win rate (C1) | 95 % | Budget | Item |
|---|---|---|---|---|---|---|---|
| | | | | | | | |

## Log

- 2026-12-23 File written. Nothing implemented.
- 2026-12-23 Chance-node design reviewed at the user's request: section "Chance nodes" added,
  A3.3–A3.4d rewritten, budgets in evaluations, chance ablations in A7.6.
- 2026-12-24 Research finished (user: "continue your research until you have a solid plan"):
  section "Research notes", nine topics with sources; "Plan of work" reviewed against them
  (vanilla settings named, ladder reordered with three new rungs, rungs judged by a
  sequential test on seed pairs); "Parallelism" and A12 (tree viewer) added 12-23.
- 2026-12-23 User decision: large rolls are roll leaves (section "Roll leaves", A3.4, A4.1b,
  A4.3, A4.5); sampled nodes are A3.4e. Then: both are built and compared (A7.4b).
- 2026-12-24 Decision "block outcomes depend on the players blocking" added; row 13 of the
  roll table updated. The abstraction exists on branch `fast-core-search`.
