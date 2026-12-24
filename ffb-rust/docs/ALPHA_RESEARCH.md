# Research for the AlphaGo-style agent (backlog A)

Read 2026-12-23 and 12-24, before any implementation. This file is the full record; the short
form is the section "Research notes" in `ALPHA_BACKLOG.md`, and the plan that follows from it
is "Plan of work" there.

Ten questions were asked. For each: what the sources say, what it means for our agent, and
what could not be verified. A claim is marked by how it was checked:

- **[text]** read in the source's own text (paper PDF extracted locally, or the page verbatim).
- **[summary]** the page was partly cut and summarised by a model; less reliable.
- **[second-hand]** stated by another source about this one.
- **[computed]** worked out by us from a formula in the source.

Nothing here was measured on our own engine. Every number is from another game.

## Summary

| # | Question | Finding | Effect on the plan |
|---|---|---|---|
| 1 | Parallel search | Batching inside one search costs strength; running many games at once does not | Many games at once, each with a sequential search |
| 2 | Dice in the tree | Sampling outcomes by probability and averaging is the standard | The vanilla chance node is the standard one |
| 3 | Value training | Whole games make the value network memorise results | Few positions per game, more games first |
| 4 | Small budgets | PUCT can fail with few simulations; sequential halving at the root does not | New rung |
| 5 | Human-data prior | The human-trained policy searched better than the stronger RL policy | BC stays the prior |
| 6 | Long turns | No Blood Bowl agent with a learned value and search exists; RL from a cloned policy collapsed | BC loss mixed into RL |
| 7 | Testing ideas | Chess engines use a sequential test on game pairs | New test rule for rungs |
| 8 | GPU inference | TensorRT with FP16 and I/O binding is the fast path | Order of work in A2 |
| 9 | Cost of batching | 8 batches of 32 lost to 64 sequential evaluations | Confirms 1 |
| 10 | Where to spend | Stop when the leader cannot be caught | Two new rungs |

## 1. Parallel search

**Sources say.**
- AlphaGo 2016 **[text]**: "40 search threads, 48 CPUs, and 8 GPUs"; a virtual loss
  discourages threads from the same path; "All updates are performed lock-free".
- AlphaGo Zero 2017 **[text]**: "Multiple simulations are executed in parallel on separate
  search threads"; leaves are evaluated with a "mini-batch size of 8; the search thread is
  locked until evaluation completes"; "We use virtual loss to ensure each thread evaluates
  different nodes".
- KataGo self-play **[summary]**: many games at once, one search thread per game, leaves from
  all games gathered into one batch for the GPU.
- Liu et al., arXiv 2006.08785 **[text]**: "virtual loss punishes performance under even four
  workers (Mirsoleimani et al., 2017)"; counting unfinished simulations as visits without a
  fake loss (WU-UCT) gave the best trade-off in their comparison.
- Cazenave 2021 **[text]**: see question 9 for the numbers.

**For us.** Three levels. Across games: 16 or more games at once, each with its own sequential
search, their leaves batched for the GPU; this is free of any strength loss and is what all
training data and all comparisons use. Inside one simulation: nothing to parallelise. Inside
one search: only for the bot a human plays, where one game must be fast; one thread gathers a
small batch (8 to start) and counts leaves in flight as visits.

**Not verified.** Mirsoleimani et al. 2017 was not read. Leela's batch size and its strength
note come from a search summary.

## 2. Dice in the tree

**Sources say.**
- Stochastic MuZero **[text]**: an *afterstate* is "the hypothetical state of the environment
  after an action is applied but before the environment has transitioned to a true state".
  Decision nodes and chance nodes alternate: "the parent of each decision node is a chance
  node". At a chance node "a code is selected by sampling the prior distribution"; a footnote
  says that in practice a quasi-random rule from Ozair et al. 2021 is used. Values are backed
  up as in MuZero. Outcomes are sampled, never enumerated.
- Its results **[text]**: backgammon, trained with 1,600 simulations, "matched the
  performance of AlphaZero" and of GNUbg Grandmaster, and exceeded GNUbg above about 1,000
  simulations; 2048 with 100 simulations per move beat the earlier best "while using only a
  quarter of the training data"; Go matched MuZero.
- OpenSpiel `mcts.py` **[text]**: chance outcomes are sampled from their distribution in the
  descent; results are credited to the decision-maker above; there is no explicit expectation,
  so a chance node's value is a visit-weighted mean (our reading of the code).
- Lanctot et al. 2013 **[text]**: classic expectimax and *-minimax visit every outcome and
  their time "scales exponentially in the branching factor at chance nodes". Sampling `c`
  outcomes with replacement and averaging them: "the mcms variants outperform their equivalent
  classic counterparts in every case" on Pig, EinStein würfelt nicht, Can't Stop and Ra (85 %
  in Can't Stop, about 60 % in Ra), but "the sampling introduces variance".
- Progressive widening, as described by Lanctot **[second-hand]**: a node may have
  `k = ceil(C · v^α)` children at `v` visits; a newly sampled outcome becomes a child only
  while there are fewer than `k`; "double" means both decision and chance nodes are widened.
  Tuned α in that paper: 0.1 to 0.3.

**For us.** The vanilla chance node (one branch per outcome, created on first visit, sampled
by probability, mean backed up) is exactly the standard. Two of our ideas are not in the
literature and stay rungs to be tested: creating all outcomes of a small roll at once with an
exact expectation (plausible because common Blood Bowl rolls have 2 to 4 outcomes, where
sampling variance is pure waste), and cutting a large roll into a leaf for the value network.
The sampled node with widening is the literature's answer to large rolls and is the
comparison the user asked for.

**Not verified.** The exact quasi-random rule; Couëtoux's original paper and constants (the
copy was blocked); the size of Stochastic MuZero's code book.

## 3. Training the value network

**Sources say.**
- AlphaGo 2016 **[text]**: "The naive approach of predicting game outcomes from data
  consisting of complete games leads to overfitting. The problem is that successive positions
  are strongly correlated ... but the regression target is shared for the entire game." On
  human games the network "memorized the game outcomes rather than generalizing", error 0.37
  on test against 0.19 in training. The cure: "30 million distinct positions, each sampled
  from a separate game", error 0.234 against 0.226. A single value evaluation "approached the
  accuracy of Monte Carlo rollouts using the RL policy network ... but using 15,000 times less
  computation".
- KataGo paper **[text]**: extra training targets (opponent's reply, ownership, score).
  Removing a component costs this much more training for the same strength: ownership and
  score targets 1.65 times, playout cap randomisation 1.37, the opponent-policy target 1.30,
  forced playouts and pruning 1.25.
- Playout cap randomisation **[text]**: a full search (600 nodes) on a quarter of the turns, a
  cheap one (100) on the rest; only full-search turns give policy targets. The reason: "it
  would likely be beneficial for value training to use only a small number of playouts per
  turn to generate more games".
- KataGo methods **[text]**: "KataGo trains the neural net to predict several auxiliary value
  targets, which exponentially average future MCTS values", at about 6, 16 and 50 turns;
  "neural nets seem to train slightly faster and achieve slightly better value and score loss
  on the main head".

**For us.**
- The November failure is explained: value heads trained on every position of 2,224 replays.
- Value data: a few positions per game spread over the drives, split by game, the train / test
  gap reported; when the gap opens the answer is more games, not more positions.
- Games are generated cheaply (raw BC policy, no search) for the first value network. That is
  both AlphaGo's recipe and KataGo's advice.
- The drive and half heads are the same idea as KataGo's short-term targets. The gain there
  was called slight, so they are a rung, not part of vanilla.

**Not verified.** How many games a Blood Bowl value network needs. 50,000 is our guess; a
Blood Bowl game has about 16 drives' worth of loosely related positions, which suggests more
usable positions per game than Go's one, but that is not shown anywhere.

## 4. Small budgets

**Sources say** (Danihelka et al. **[text]**, appendices **[summary]**):
- AlphaZero "can fail to improve its policy network, if not visiting all actions at the root
  of a search tree". Example: values (0, 0, 1) with prior (0.5, 0.3, 0.2); looking only at the
  top two by prior gives 0, worse than the prior's own 0.2.
- At the root: the top `m` actions are drawn without replacement (`m = min(n, 16)`), then
  sequential halving "divides the budget of n simulations equally to log2(m) phases. In each
  phase, all considered actions are visited equally often. After each phase, one half of the
  actions is rejected."
- Below the root: a deterministic rule that makes visit counts follow the improved policy;
  "sampling at non-root nodes adds unwanted variance".
- An action not visited is given the node's value, so it has "zero advantage".
- Results: in 9x9 Go "MuZero fails to learn from 16 or less simulations. Strikingly, Gumbel
  MuZero learns reliably even with 2 simulations"; at 400 simulations it "is not worse". The
  gain is "most helpful when using a small number of simulations, relative to the number of
  actions".

**For us.** A Blood Bowl decision can have a hundred legal actions and we plan a few hundred
evaluations, which is the regime the paper is about. Sequential halving at the root is a new
rung. It also suits a GPU: one phase evaluates many root actions together without the
strength loss of question 9, because the choice of what to evaluate does not depend on
results still in flight. Giving an unvisited action its parent's value agrees with question 5.

**Not verified.** The paper's evidence is for training from scratch. Whether it helps at play
time with a fixed strong prior is not shown; it is why this is a rung and not vanilla.

## 5. A human-data prior in search

**Sources say.**
- AlphaGo 2016 **[text]**: "the SL policy network performed better in AlphaGo than the
  stronger RL policy network, presumably because humans select a diverse beam of promising
  moves, whereas RL optimizes for the single best move. However, the value function derived
  from the stronger RL policy network performed better".
- AlphaGo 2016 **[text]**: the equal mix of value network and rollouts "performed best,
  winning ≥95% of games against other variants"; the value network alone still beat every
  other Go program.
- Cazenave 2021 **[text]**: the value assumed for a root action not yet visited. A constant
  won 13 % of games against the paper's mean-based choice at 32 and 64 evaluations, and under
  5 % at 128 and more; "best mean" won 27 to 38 %.

**For us.** BC stays the prior even after an RL policy exists; the RL policy's job is to
generate better games for the value network. The value of an unvisited action is a named
setting of the vanilla agent (start: the parent's current value) and the first thing tuned.
The rollout mix stays a late rung: AlphaGo Zero dropped it, and rollouts are dear in Blood
Bowl.

**Not verified.** The exact formula of Cazenave's best variant; whether a prior temperature
helps (AlphaGo's value was not found in the text read).

## 6. Long turns of many actions

**Sources say.**
- Justesen et al. 2019 **[text]**: 1 to 395 actions per step; measured 29.8 choices per step
  and 10.6 steps per turn for random play, 17.2 and 41.6 for the scripted GrodBot; a turn-wise
  branching factor near 10^50 against about 30 in chess and 300 in Go. "a random agent was
  unable to score any points in 350,000 Blood Bowl matches". Their Python state was "slow to
  clone. Tree search is possible, but not very feasible".
- botbowl MCTS example **[text]**: explicit chance nodes, outcomes stored by a hash of the
  game state, UCB1, a hand-written evaluator, 5 seconds per decision. Against the random
  agent on the full board: 7 wins of 20 without rollouts, 2 of 20 with; "rollouts are
  expensive in Blood Bowl".
- Bot Bowl III **[text]**: first MimicBot (learned, no search), second GrodBot (scripted),
  third Dryad (MCTS with a simple heuristic, called a proof of concept).
- MimicBot **[text / summary]**: behavioural cloning of a scripted bot (400,000 state-action
  pairs), then A2C. RL started from the cloned policy suffered "policy collapse" until
  imitation updates were mixed in; the imitation weight was dropped only after 12 million
  steps. No search is used.

**For us.**
- What we are building (learned prior, learned value, tree search, on a fast engine) has not
  been done for Blood Bowl in anything read here. The earlier attempts lacked a fast state and
  a learned value, which are the two things we have.
- A few hundred evaluations cannot reach the end of a 40-step turn. The search improves the
  next few actions and the value network judges positions in the middle of a turn, so it must
  be trained on every kind of decision state.
- One action is committed at a time and its subtree kept.
- The RL stage mixes the BC loss into every update (A5.2).

**Not verified.** The Hero Academy paper (non-exploring and bridge-burning MCTS, online
evolution) could not be fetched from any copy. What `MCTS_SEARCH_SPEC.md` says about it is
unchecked. Placement of the other Bot Bowl entries (the table is an image).

## 7. Testing one idea at a time

**Sources say.**
- SPRT **[text]**: two hypotheses, "elo difference is exactly Elo_0" and "exactly Elo_1"; the
  log-likelihood ratio is updated after each game; the test stops at `ln(β / (1 − α))` or
  `ln((1 − β) / α)`, about ±2.94 at α = β = 0.05. Stockfish's bounds are [0, 2] Elo for short
  games and [0.5, 2.5] for long; the page suggests [0, 5] or [0, 10] for weaker engines.
- Pairs **[text]**: two games from the same opening with colours swapped are one trial with
  five results. The usual three-result model is wrong for such pairs and overstates the
  variance, so "the number of games required ... are also over estimated"; the five-result
  model gives "a substantial saving of testing resources". Leela's guide: always pairs, a
  unique opening per pair.
- Elo and score **[text, computed]**: `E = 1 / (1 + 10^(−Δ/400))`; +50 Elo is 57.1 %, +100 is
  64.0 %, +200 is 76.0 %.
- Likelihood of superiority **[text]**: `½ [1 + erf((W − L) / √(2W + 2L))]`; draws drop out.

**For us.**
- A fixed 200 games has a 95 % half-width of about seven points of win rate **[computed]**,
  more than most single ideas will give.
- A rung is judged by a sequential test on seed pairs. The two games of a seed (sides swapped,
  same dice stream) are one pair, scored together. "No gain" against "+40 Elo" (56 %), 5 %
  error each way, stopped at a bound or at 800 games.
- Numbers that are quoted (G1, G2, the budget curve) stay fixed-size runs.
- Our "opening" is the seed: both agents see the same coin toss, weather and kick-off.

**Not verified.** How many games the sequential test saves on average; the size of the bias in
the estimated difference after early stopping (the pages name the topic but do not treat it).
The stated reason for fixed-size quoted numbers is therefore our caution, not a cited result.

## 8. Network speed on one 8 GB GPU

**Sources say.**
- ONNX Runtime CUDA provider **[text]**: "The I/O Binding feature should be utilized to avoid
  overhead resulting from copies on inputs and outputs."
- TensorRT provider **[text / summary]**: "better inferencing performance on the same hardware
  compared to generic GPU acceleration"; `trt_fp16_enable` for half precision; an engine cache
  that must be cleared when the model or a version changes; a variable batch needs minimum,
  optimum and maximum shapes together.
- I/O binding **[text]**: without it "ORT copies it from the CPU as part of the Run() call"
  and copies outputs back.
- Rust crate `ort` **[text]**: version 2.0.0-rc.15, "A safe Rust wrapper for ONNX Runtime
  1.31".
- KataGo's configuration **[text]**: its own CUDA and TensorRT back ends "are likely faster"
  than its ONNX back end.

**For us.** A2.4 starts with the CUDA provider, I/O binding and a few fixed batch sizes. A2.6
measures evaluations per second and then tries TensorRT with half precision, accepted only if
the policy's top action and the value agree with full precision on the 10,000 test positions.
Every search budget in the plan is stated in evaluations, so the plan does not depend on the
speed found.

**Not verified.** That `ort` exposes CUDA, TensorRT and I/O binding on Windows (its feature
list and its own site were not readable). No throughput number was found for a network of our
size. Fall-back if the crate fails: the existing Python server with batched requests.

## 9. Strength lost by batching inside one search

**Sources say** (Cazenave 2021, Go, 400 games per cell **[text]**). Opponent: a sequential
search with 64 evaluations.

| Batched search | Evaluations | Virtual loss | Virtual mean |
|---|---|---|---|
| 8 batches of 32 | up to 256 | 13 to 21 % | 24 to 31 % |
| 32 batches of 32 | up to 1,024 | 77 to 79 % | 95 to 97 % |

- The virtual mean "increases the number of simulation of the move as in the virtual loss but
  it also adds the mean of the move to the sum of its evaluations".
- With a final unbatched phase ("last iteration"), 8 batches of 32 reached 44 to 53 % against
  64 sequential evaluations, and 32 batches of 32 reached 63 to 68 % against 512.
- Results of the network are kept in a table apart from the tree, so a state reached twice is
  evaluated once.

**For us.** With four times the evaluations, eight large batches still lost. The number of
sequential steps matters more than the number of evaluations. So: no batching inside a search
in any comparison; for the playable bot a batch is at most 8 leaves and at most 1/32 of the
decision's budget, with the virtual mean or in-flight visit counts, never plain virtual loss.
An evaluation cache apart from the tree is a late rung.

**Not verified.** Whether chance nodes soften this in Blood Bowl by spreading simulations
(our expectation, untested).

## 10. Where to spend the evaluations

**Sources say.**
- Leela Chess Zero options **[text]**, page dated 2019: smart pruning, "Do not spend time on
  the moves which cannot become bestmove given the remaining time to search. When no other
  move can overtake the current best, the search stops, saving the time." Part of the saved
  time is "added to the budget to the next move". An optional rule aborts when the search's
  distribution has stopped changing.
- Cazenave's second-move rule **[text]**: when the leader's lead exceeds the remaining budget,
  give the rest to the runner-up and play whichever has the better mean.
- KataGo's configuration **[text]**: no early stop for an obvious move; it searches less when
  far ahead (factor 0.40 above 95 % win probability).

**For us.** Two rungs. First, stop a search once the most visited action cannot be overtaken
and carry the saved evaluations to the later decisions of the same turn; this is cheap, loses
nothing by construction and comes first on the ladder. Later, a budget per turn in place of a
budget per decision. Decisions with a single legal action already cost nothing.

**Not verified.** Leela's time-allocation formula.

## What changed in the plan

- Vanilla is confirmed as the standard design. Two settings were named in it: the value of an
  unvisited action, and few positions per game for value data.
- Rungs are judged by a sequential test on seed pairs in place of a fixed 200 games.
- Three rungs were added: early stop with carry-over (first), sequential halving at the root
  (sixth), a budget per turn (tenth).
- The RL stage mixes the BC loss into its updates.
- Batching inside one search moved to the end and is only for the playable bot.

## What stays open

- Games needed for the value network.
- Sequential halving with a fixed prior at play time.
- The Rust ONNX binding's GPU support on Windows.
- The Hero Academy paper.

## Sources

- Silver et al., "Mastering the game of Go with deep neural networks and tree search", Nature 2016. https://storage.googleapis.com/deepmind-media/alphago/AlphaGoNaturePaper.pdf
- Silver et al., "Mastering the game of Go without human knowledge", Nature 2017. https://discovery.ucl.ac.uk/id/eprint/10045895/1/agz_unformatted_nature.pdf
- Silver et al., AlphaZero, arXiv 1712.01815. https://arxiv.org/abs/1712.01815
- Antonoglou et al., "Planning in Stochastic Environments with a Learned Model", ICLR 2022. https://object.cloud.sdsc.edu/v1/AUTH_da4962d3368042ac8337e2dfdd3e7bf3/ml-papers-txt/ICLR/2022/planning_in_stochastic_environments_with_a_learned_model__e7378725.txt
- Danihelka et al., "Policy improvement by planning with Gumbel", ICLR 2022. https://object.cloud.sdsc.edu/v1/AUTH_da4962d3368042ac8337e2dfdd3e7bf3/ml-papers-txt/ICLR/2022/policy_improvement_by_planning_with_gumbel__15d5fc26.txt
- Lanctot et al., "Monte Carlo *-Minimax Search", IJCAI 2013. https://ar5iv.labs.arxiv.org/html/1304.6057
- OpenSpiel `mcts.py`. https://github.com/google-deepmind/open_spiel/blob/master/open_spiel/python/algorithms/mcts.py
- Wu, "Accelerating Self-Play Learning in Go". https://ar5iv.labs.arxiv.org/html/1902.10565
- KataGo methods. https://raw.githubusercontent.com/lightvector/KataGo/master/docs/KataGoMethods.md
- KataGo GTP configuration. https://raw.githubusercontent.com/lightvector/KataGo/master/cpp/configs/gtp_example.cfg
- Cazenave, "Batch Monte Carlo Tree Search". https://arxiv.org/abs/2104.04278
- Liu et al., "On Effective Parallelization of Monte Carlo Tree Search". https://arxiv.org/abs/2006.08785
- Justesen et al., "Blood Bowl: A New Board Game Challenge and Competition for AI", 2019. https://njustesen.github.io/njustesen/publications/justesen2019blood.pdf
- Pezzotti, "MimicBot". https://ar5iv.labs.arxiv.org/html/2108.09478
- botbowl MCTS tutorial. https://github.com/njustesen/botbowl/blob/main/docs/mcts.md
- Bot Bowl III. https://njustesen.github.io/botbowl/bot-bowl-iii
- Sequential Probability Ratio Test. https://www.chessprogramming.org/Sequential_Probability_Ratio_Test
- Match Statistics. https://www.chessprogramming.org/Match_Statistics
- Fishtest mathematics. https://official-stockfish.github.io/docs/fishtest-wiki/Fishtest-Mathematics.html
- Lc0 testing guide. https://lczero.org/dev/wiki/testing-guide/
- Lc0 options. https://lczero.org/dev/wiki/lc0-options/
- ONNX Runtime CUDA provider. https://onnxruntime.ai/docs/execution-providers/CUDA-ExecutionProvider.html
- ONNX Runtime TensorRT provider. https://onnxruntime.ai/docs/execution-providers/TensorRT-ExecutionProvider.html
- ONNX Runtime I/O binding. https://onnxruntime.ai/docs/performance/tune-performance/iobinding.html
- `ort` crate. https://docs.rs/ort/latest/ort/

Could not be read: Couëtoux et al. on progressive widening (HAL blocked); Justesen et al.,
"Playing Multi-Action Adversarial Games" (all copies gone or blocked); Mirsoleimani et al.
2017 on virtual loss; Ozair et al. 2021; the `ort` site.
