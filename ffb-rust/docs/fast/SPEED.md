# Fast core: speed (F15, 12-27)

Branch `fast-core-start` (worktree `ffb-fast-start-wt`), on `origin/fast-core` at `39fd9264a`
(m31). Other agents' builds and runs shared the machine (16 logical CPUs) the whole time. So
every number comes with the existing engine's time from the same run (`alone_mean`) and the
ratio, and each A/B pair ran back to back. The engine's own time moved by up to 40 % between
runs on the same code, so read the ratios and the per-kind rows, not the absolute ns.

Executables (kept under `D:/ffb_fast/runs_start/`): `p1_bench_A.exe` is m31 as merged,
`p1_bench_F.exe` is the kept state. `B` to `E` are the intermediate builds named below.

## State at m38 (12-30, lane S line through `bcfb5d013`, exe `D:/ffb_fast/runs_start/m37s_c20.exe`)

The m38 tuning round, after the c13d-c17 cuts (the BLITZ_MOVE routes without trials at
InitMoving, the bare team-mate throw of a standing thrower and the Prayer dialog by rule) and
c20 (InitThrowTeamMate's two ends without trials). Interleaved, 5 rounds, medians
(`docs/fast/tools/speed_abc_m38s.sh 5 ...`, `speed_median.py`), one thread each. **Shared
machine, under load**: differences under about 5 % are noise. m37 = `m37s_cert.exe` (the m37
certified source), c9 = `m37s_c9.exe` (the m37 lane S line before the m38 cuts).

| measure (m37 / c9 / m38) | lineman | k1_scope | star (Morg v Varag) |
|---|---|---|---|
| `legal_hot` TOTAL ns | 4,056 / 1,969 / 1,957 | 5,711 / 2,771 / 2,294 | 6,138 / 3,001 / 2,387 |
| trials per decision | 5.3 / 1.8 / 1.8 | 9.8 / 2.0 / 1.7 | 7.6 / 2.1 / 1.7 |
| hash ns | 371 / 442 / 387 | 391 / 448 / 404 | 415 / 474 / 417 |
| self-play ns per decision | 11,236 / 6,272 / 6,587 | 14,388 / 8,085 / 7,987 | 16,540 / 9,196 / 7,849 |
| self-play µs per game | 2,625 / 1,518 / 1,598 | 3,194 / 1,773 / 1,748 | 3,381 / 1,952 / 1,667 |
| split start / legal / pick / apply ns (c9 / m38; m37 does not print it) | 312 / 3,209 / 1,741 / 1,378 → 320 / 3,103 / 1,673 / 1,271 | 410 / 4,558 / 2,200 / 1,507 → 436 / 3,885 / 2,260 / 1,587 | 482 / 4,674 / 2,587 / 1,587 → 455 / 3,827 / 2,585 / 1,451 |
| `--speed` copy + apply mean / min ns | 337 / 292, 349 / 300, 350 / 301 | (nurgle_sk) 404 / 344, 420 / 357, 414 / 357 | (human+Morg v orc+Varag) 369 / 316, 378 / 326, 384 / 330 |

`legal_hot` by step, star, ns per decision of the kind (m37 / c9 / m38): select 6,080 / 4,634 /
2,865; InitThrowTeamMate 31,160 / 9,628 / 6,230; InitBlocking 37,005 / 3,701 / 3,633; BlockRoll
2,725 / 915 / 904; InitSelecting (declared) 12,716 / 9,785 / 12,911; InitMoving 2,272 / 2,171 /
2,334; Setup 1,875 / 1,192 / 1,251.

The round's rule was "a cut that gives under 3 % of `legal_hot` is dropped". The select lister
cut (the near-player distances read only for the blockable opponents; the always-listed
declarations Move, Blitz, PassMove, HandOverMove and SecureTheBall without the per-declaration
arms) measured 2.5-2.9 % (select 2,897 → 2,650 ns on star, 2,525 → 2,261 on lineman, 3 rounds
against c18) and was dropped. The c20 cut measured InitThrowTeamMate 10,197 → 6,248 ns (star),
about 7 % of star's `legal_hot`.

### Measured remaining costs (not done)

Share of `legal_hot` × its TOTAL, ns per average decision, m38 build, the table above (lineman /
k1_scope / star):

1. **The select lister** (InitSelecting with nobody declared, no trials): 534 / 697 / 740. An
   rdtsc probe of `activations_direct` (star, 12,672 calls) split it into the declaration loop
   about 52 %, the per-player setup (masks, near players, `allowed`) about 31 %, the prelude
   about 10 %. The cost is spread over many small pieces; the two cheapest ideas together gave
   under 3 % (above). What is left is a different structure: a per-team cache of the
   declaration codes kept between decisions (the list changes only for players who moved or
   changed state), which needs a key or an invalidation rule in the `Lister`.
2. **InitThrowTeamMate**: - / 245 / 284. The bands' snapshot trials (one per Quick/Short band
   that runs past the throw) are what is left; each square is a code write.
3. **Setup** (PlacePlayer / ConfirmSetup lists): 223 / 262 / 279. A placement list writes up
   to 195 free squares of the half per player.
4. **BlockRoll**: 372 / 258 / 224. The trials left after the r19 class cuts (re-roll and dice
   choices).
5. **InitSelecting (declared)**: 223 / 184 / 169. The declared player's route codes (MOVE and
   BLITZ_MOVE) and the per-player tests; the route search itself is about 140 ns.
6. **InitMoving**: 153 / 140 / 119. Code emission of 250-570 route codes; no trials.
7. **InitBlocking**: 74 / 96 / 95.
8. **Intensive Training's skill trials** (inducement sets only: about 91 trials per Prayer
   decision, 1.2 ms a decision in the inducement diff set) and **ApplyKickoffResult** (3.5 trials,
   0.2 % of star): not cut, by the round's choice.
9. Outside `legal()`: the agent's pick is 1.7-2.6 µs per decision in self-play (more than
   `legal_hot`), apply 1.3-1.6 µs; copy + apply in `--speed` is unchanged since m37 (about
   300-360 ns min).

## State at m37 (12-29, the certified source `886f5ca35`, exe `D:/ffb_fast/m37.exe`)

The early stop is on by default (every trial stops at its first die; CERTIFICATION.md §1, §6),
plus the r19 cuts (BlockRoll's USE_PRO_BLOCK by class, a jumping player's routes by jump
square). Release profile, not the `fast` profile of m36. One thread, three repeats
(`docs/fast/tools/speed_m37s.sh`).

**Shared machine**: both lanes' certification runs used most cores during these runs.

| measure | lineman | k1_scope | star (Morg v Varag) |
|---|---|---|---|
| self-play ns per decision | 12,175 / 10,682 / 10,672 | 14,045 / 13,158 / 13,734 | 15,846 / 15,510 / 13,830 |
| `legal_hot` TOTAL ns | 3,882 / 3,800 / 4,198 | 5,639 / 5,600 / 5,417 | 5,945 / 6,190 / 5,541 |
| `--speed` fast copy + apply ns | 346.5 / 329.9 / 319.3 | (nurgle_sk) 397.8 / 386.2 / 377.6 | 356.6 / 350.3 / 351.6 |
| `--speed` existing engine ns | 113,029 / 106,139 / 100,382 | (nurgle_sk) 120,377 / 112,260 / 110,837 | 116,064 / 111,163 / 112,665 |

**Quiet machine, interleaved (lane T, round 17)**: copy + apply (min) **170.9 ns**, `legal_hot`
**2,858 ns** (lineman). Lane T's build `s1` is `886f5ca35` plus a change to a read API (its
table / Position split work), not the frozen exe; the rules code and `legal()` are the same.
So the lineman `legal()` target of 3 µs is met on a quiet machine; k1_scope's 5 µs was only
measured shared (5.4-5.6 µs).

Against m36 (r19's back-to-back runs, no early stop, shared): `legal_hot` about 6,800 → 3,900 ns
on lineman, 13,300 → 5,600 on k1_scope, 10,100 → 6,000 on star. The top costs left, the input
of the F15 tuning rounds (share of decisions × ns per decision of the kind, lineman / k1_scope /
star): the select lister of InitSelecting (no trials) about 800 / 1,330 / 1,520 ns;
InitThrowTeamMate, 83-112 trials, - / 1,110 / 1,100; InitBlocking, 23 trials, 570 / 740 /
1,000; BlockRoll, 8 trials, 1,000 / 770 / 600; InitSelecting (declared) 350-430.

## Round 22 (12-29): lists by verdict, the floor of `legal()`

Seven `legal.rs` cuts, one commit each. Each either lists a code by a verdict proven from the
state (class d, `put_alike`: debug builds and the oracle still try each code) or writes the
codes without a per-code test:

1. the bare team-mate throw ACTIVATE of select: always refused, as PASS is;
2. ApplyKickoffResult: two set-class verdicts, plus the always-accepted Quick Snap and Solid
   Defence placements;
3. Setup CONFIRM_SETUP by `check_setup`;
4. Mvp and the other player sets: contiguous eligible players written straight;
5. InitThrowTeamMate: a 7×7 range band table, and the squares with a known verdict written
   straight;
6. BlockRoll: the decline and the skill re-rolls a player cannot use, by the entry they leave;
7. Touchback: always accepted.

Every set checked equal on the final build `m37s_r22g`:
- skill_dir 646,002/646,002;
- forced2 523,719/523,719;
- star 4,946,203/4,946,203;
- debug scenes;
- fast paths 18,885 checked, 0 mismatches;
- debug k1_scope self-play;
- unit suites, release 1,613/122/9 and debug 1,619/122/9.

**Interleaved A/B against m37** (`speed_ab_m37s.sh`, 3 rounds, shared machine). The gain
covers rounds 20 to 22.

| `legal_hot` TOTAL ns | m37 | r22 |
|---|---|---|
| lineman | 4,342 / 4,418 / 4,405 | 2,069 / 2,118 / 2,113 |
| k1_scope | 6,125 / 5,837 / 6,051 | 2,537 / 2,526 / 2,466 |
| star | 6,500 / 6,332 / 6,327 | 2,600 / 2,622 / 2,491 |

Trials per decision fell from 5.3 / 9.8 / 7.6 to 1.7 / 1.8 / 1.8. Copy + apply did not change
(no apply cut): lineman 300-310 ns min, nurgle 358-361, star 321-338. Wall ns per decision of
self-play swung 2-6× between rounds on this machine and is not comparable.

**The floor** (k1_scope, `m37s_r22g --kinds 1`, shared; share of `legal_hot`, ns per list,
trial share of that time):

| kind | share | ns | trials | trial time | what the rest is |
|---|---|---|---|---|---|
| select | 26 % | 2,706 | 0 | 2.5 % | lister code: ~100 codes, the per-player activation tests and the near masks |
| InitThrowTeamMate | 17 % | 10,419 | 4 | 43 % | the two band trials plus the two ends; ~390 codes written from the band table, and the path snapshots |
| BlockRoll | 10.5 % | 964 | 2.6 | 76 % | the bare USE_RE_ROLL (the team re-roll's terms) and the die choices |
| Setup | 10.5 % | 1,261 | 0 | 0 | emission: ~2,230 codes, ~0.55 ns a code |
| declared | 8 % | 13,785 | 7.4 | 71 % | BLOCK per opponent under a blitz/block target, and the move squares |
| InitMoving | 5 % | 2,554 | 0 | 4 % | the move lister (routes) |
| InitBlocking | 3.6 % | 3,843 | 3 | 85 % | three trials (block, the ends) |
| SelectBlitzTarget | 3.5 % | 7,407 | 8.1 | 92 % | a trial per target |
| Pushback | 3.5 % | 3,481 | 10 | 76 % | a trial per push square |
| Mvp | 3.1 % | 8,827 | 0 | 0 | emission: ~2,470 codes, ~3.5 ns a code (the non-contiguous sets go through the spread table) |
| Touchback | 0.1 % | 234 | 0 | 0 | (was 4.1 %, 10.7 trials) |

Over all kinds, 35 % of `legal_hot` is trial time: the step run, plus the machine and position
compare, ~400 ns of each trial. About 20 % is code emission: Setup, Mvp and the TTM squares.
The rest, about 45 %, is lister code: select, the move lister, and the per-code eligibility tests.

Star has the same order (A/B rows): select ~27 %, TTM ~16 %, BlockRoll ~8 %, InitMoving ~5 %,
InitBlocking ~4.4 %, declared ~3.7 %.

## Round 21 (12-29): where self-play time goes, and the cold gap

**The split** (`fast-bench --selfplay` prints `SELFPLAY-SPLIT`; time stamp counter, one thread, shared machine). k1_scope, ns per decision:

| part | r20e | after the one-walk pick (fec679fb8) |
|---|---|---|
| total | 10,545 | about 8,100-8,400 |
| legal | 5,140 | about 4,700 |
| pick | 3,801 | about 1,950 |
| apply | 1,277 | about 1,150-1,250 |
| start | 312 | about 300-330 |
| status and the rest | about 15 | about 15 |

The two thirds that `legal_hot` did not explain were mostly the agent's pick, not apply.

**Apply** in self-play costs about twice its hot cost (hot about 520-550 ns). No single apply cut is worth more than about 1 % of self-play, so round 21 made none.

**The cold gap.** `legal()` in self-play costs about 1.6 µs more than the same list repeated hot. `FFB_SPLIT_TOUCH` reads memory before each timed list: 1 the game, 2 the scratch, 4 the route table, 8 the listed codes, 16 one untimed list first. k1_scope, 200 games × 3, 133,170 decisions; noise about ±300 ns.

| before the timed list | `legal` ns per decision |
|---|---|
| nothing (two runs) | 6,192 / 6,355 |
| the game read (7,000 B) | 5,963 |
| the scratch read (10,240 B) | 6,709 |
| game, scratch, route table (82,280 B) and codes read | 6,453 |
| the same list made once, untimed | 4,575 |

Warm data does not close the gap; only a repeat of the same list does. The gap is instruction-side: i-cache, µop cache and branch history for the decision's step code, after the pick and apply ran other code. So a compact Scratch, restoring a few fields in place of the Position copy, or a smaller route table would buy little.

Sizes: Game 7,000, Position 3,496, Machine 3,368, Scratch 10,240, LegalBuf 147,832 (codes 64 KB, Routes 82,280), Fx 2,480 bytes.

**The refused-trial compare.** New KINDS columns: `to_mcmp` and `to_pcmp`, the trials per decision that reach `same_machine` and `same_position` (counted in `Scratch::cmp`), and `mcmp_ns`.

On k1_scope, per decision:
- 3.5 trials;
- 2.71 reach the machine compare;
- 0.86 reach the position compare;
- 0.9 are refused.

The cheap rejects (a die drawn, then the path) were already first. Nearly every position compare is an equal one, which must read everything.

An equal compare, hot on game positions, costs about 330 ns:

| part | ns |
|---|---|
| `board.same_words` | 182 |
| `used` | 86 |
| `g` | 55 |
| `turn` | 25 |
| small fields | 21 |
| `acting` | 10 |
| players (pointer equal) | 10 |

`same_machine` alone costs about 50 ns.

The cut changes three compares, each with the same verdict and a debug assert against the old form:
- `same_machine`: the current step, waiting flag, bad gotos, stack length and forwarded command first, then the stack from the top down;
- `same_position`: the used sets compared by OR of XOR;
- `board.same_words`: `coord`, `state` and `tz` folded into one difference word, reading fields only, so no padding byte is read; the integer arrays keep `==`.

A unit test flips every word of every board field.

`board.rs` is in the conversion key, so cached games are converted again; the engine side still comes 100 % from the cache.

Interleaved A/B, cut 2 (`m37s_r21d.exe`) against this cut (`m37s_r21e.exe`). Three rounds, one thread, shared machine (two oracle runs and a debug scene run alongside).

| `legal_hot` ns, rounds 1 / 2 / 3 | lineman | k1_scope | star |
|---|---|---|---|
| TOTAL, before | 2,665 / 2,928 / 2,892 | 3,668 / 3,967 / 3,866 | 3,477 / 4,270 / 4,181 |
| TOTAL, after | 2,572 / 2,920 / 2,635 | 3,705 / 3,927 / 3,812 | 4,046 / 4,223 / 4,042 |
| BlockRoll, before | 2,144 / 2,319 / 2,281 | 2,124 / 2,272 / 2,232 | 1,820 / 2,243 / 2,218 |
| BlockRoll, after | 1,788 / 2,070 / 1,888 | 1,874 / 1,969 / 1,918 | 1,898 / 1,943 / 1,851 |

BlockRoll, which makes six machine compares a decision, is 10-17 % cheaper in eight of nine rounds. The TOTAL rows move by −4 % (lineman), −0.5 % (k1_scope) and +3 % (star, round 1 an outlier): within noise. Copy + apply is unchanged; the compares run in the trials only.

## Round 20 (12-29): m37 against the r20 state, interleaved A/B

The r20 state: m37 plus the cuts of round 20 (lane S):
- the skill-only declarations masked out (157ee946b);
- InitBlocking's BLOCK listed by its pre-die path (ab5364acc);
- BlockRoll's rolled and fresh die choices listed (e7ed04da1);
- the quiet throws masked out in the declaration loop (b9a4507e9);
- the second pass of a blitz without the commands it turns away (cut 5, committed after this text).

The exe is `D:/ffb_fast/runs_start/m37s_r20e.exe`, run against `D:/ffb_fast/m37.exe`. In each of three rounds, A then B ran back to back on each measure (`docs/fast/tools/speed_ab_m37s.sh`). One thread.

**Shared machine.** A two-thread debug run of this lane and another process (a python job of about 3.6 GB) ran throughout.

| measure (rounds 1 / 2 / 3) | lineman | k1_scope | star (Morg v Varag) |
|---|---|---|---|
| `legal_hot` TOTAL ns, m37 | 3,787 / 3,876 / 3,781 | 5,130 / 5,206 / 5,491 | 5,934 / 5,507 / 5,901 |
| `legal_hot` TOTAL ns, r20 | 2,313 / 2,346 / 2,700 | 3,850 / 3,889 / 4,069 | 4,522 / 3,653 / 3,956 |
| self-play ns per decision, m37 | 9,164 / 10,145 / 10,435 | 12,660 / 11,485 / 13,109 | 15,065 / 13,453 / 14,284 |
| self-play ns per decision, r20 | 8,779 / 8,690 / 8,892 | 10,945 / 11,122 / 11,467 | 14,375 / 11,266 / 12,863 |
| `--speed` copy + apply mean ns, m37 | 292.3 / 297.8 / 297.4 | (nurgle_sk) 343.2 / 362.3 / 347.1 | 319.2 / 337.7 / 315.9 |
| `--speed` copy + apply mean ns, r20 | 288.9 / 302.2 / 296.9 | (nurgle_sk) 349.5 / 363.9 / 340.2 | 312.4 / 341.0 / 322.8 |

**`legal_hot`.** The round means:
- lineman: 3,815 → 2,453 ns (−36 %);
- k1_scope: 5,276 → 3,936 ns (−25 %);
- star: 5,781 → 4,044 ns (−30 %).

**Self-play per decision:** −11 % (lineman), −10 % (k1_scope), −10 % (star).

**Copy + apply** is unchanged, within noise: round 20 did not touch apply.

**Trials per decision** (lineman, m37 → r20):

| kind | trials | `legal_hot` ns |
|---|---|---|
| InitBlocking | 23.0 → 3.0 | about 29,600 → 2,800 |
| BlockRoll | 8.2 → 6.9 | about 2,690 → 1,850 |
| InitSelecting (declared) | 68.4 → 9.5 | about 27,100 → 14,100 |

The InitSelecting select kind (no trials) went from about 3,520 to 2,100 ns.

**Lineman target.** The lineman `legal()` target of 3 µs is met even on the shared machine.

**k1_scope's 5 µs target** is met at 3.9 µs. Its top cost left is InitThrowTeamMate: 112 trials, about 24,000 ns, 4.3 % of decisions, about 1,000 ns a decision.

**Next costs** (lineman, share × ns):
- BlockRoll: about 670 ns a decision;
- the select lister: about 470;
- the declared arm: about 210.

**A sixth cut tried and dropped.** It listed BlockRoll's USE_PRO_BLOCK and USE_BRAWLER as accepted while no source is held. Trials went 6.9 → 6.2, which is under 2 % of `legal_hot` in an A/B, so it was not checked or kept. Its diff is in `D:/ffb_fast/runs_start/r20_cut4_5_6.diff`.

## m37 round 1 (12-27): what early stop could give, no speed change yet

Round 1 of m37 inventoried the unported sites (COVERAGE_STATUS "m37",
[UNPORTED_SITES.md](UNPORTED_SITES.md)); `legal()` is unchanged, so the m36 figures below stand
and nothing was re-timed. The ceiling of stopping every trial at its first die, from round 5's
probe (ns after the die per rolled code) and the m36 lineman self-play kinds (rolled codes per
decision, share of decisions):

| kind | after-die ns per rolled code | rolled per decision | share | ns per decision |
|---|---|---|---|---|
| InitMoving (jump routes) | 1,168 | 4.8 | 6.1 % | 342 |
| BlockRoll (re-roll codes) | 712 | 1.1 | 37.8 % | 296 |
| InitSelecting (declared) | 1,937 | 9.1 | 1.5 % | 264 |
| the rest | | | | < 100 |

About 0.9-1.0 µs of lineman's 4.5 µs (quiet machine), so early stop alone gives about 3.5 µs,
not the 3 µs target: InitBlocking draws its die after 34 steps, Pushback's 49 trials draw none,
and the select list has no trials. For k1_scope the team-mate throw's 53.6 rolled trials a
decision (InitThrowTeamMate, 41-44 % of its `legal()`) are the larger share. Which sites block
early stop, family by family, and the plan: COVERAGE_STATUS "m37".

## State at m36 (12-27, exe `D:/ffb_fast/m36.exe`, the certification build; round 6)

m35 plus the move part of the other actions in the fast path (`a6442862a`, COVERAGE_STATUS
"m36"). Sizes unchanged. Other people's jobs (replay processing, builds) shared the machine
during every run below, so each figure is paired back to back with m35 (A = `m35.exe`,
M = `m36.exe`), and absolute ns are higher than m35's quiet-machine table.

| measure (one thread) | lineman v lineman | k1_scope |
|---|---|---|
| `--speed` apply (`apply_mean`), A / M, back to back | 131.9 / 133.1 ns | M 142.1 ns |
| existing engine, same decisions, M run | 65,553 ns | 72,211 ns |
| **ratio**, M | **492.7** | **508.3** |
| copy, M | 44.3 ns | 43.3 ns |
| self-play ns per decision (`--kinds 1`), A1 / M1 / M2 / A2 | 11,388 / 11,892 / 10,481 / 12,840 | A 12,094 / M 12,077 |
| `legal_hot_ns` TOTAL, same runs | 6,123 / 6,561 / 5,411 / 6,953 | A 7,601 / M 7,283 |
| InitMoving `apply_hot_ns`, same runs | 1,672 / 1,266 / 1,070 / 1,897 | A 1,179 / M 844 |

- The kept change makes InitMoving's apply in listed-code self-play 30-40 % cheaper (the move
  part of blitzes, passes, hand-offs, fouls and team-mate throws now walks square by square in
  the fast path). It is 6 % of the decisions, so whole-decision figures move within the noise.
- The engine-agent `--speed` games never move inside those actions (the random agent blocks
  straight after the blitz target), so their apply and fast-path share are unchanged (87.5 %
  lineman, 82.6 % nurgle_sk, 6.9 % star).
- Tried and dropped: one `legal()` trial per band for the team-mate throw's open target
  squares. It saved no trial on k1_scope (55.6 trials per InitThrowTeamMate decision before
  and after): squares four clear of every player are almost never in throwing range.
- Not done: the jump routes' trials.
- Targets of the task (lineman under 3 µs, k1_scope under 5 µs for `legal()`): **not met**.
  The reason is in round 5 item 1 and in CERTIFICATION.md §4.

The k1_scope self-play M column ran on `D:/ffb_fast/runs/m36_B.exe`: m36 plus the dropped
open-squares code, which changed no trial. Outputs: `D:/ffb_fast/runs/m36_t_lin_{A,M}{1,2}`,
`m36_t_k1_{A,B}1`; `--speed` printed only.

## State at m35 (12-27, exe `D:/ffb_fast/m35.exe`; round 5 below)

fast-core at m34 plus round 5 (the `legal.rs` activation masks and the bench's copy
measurement). Sizes unchanged: Position 3,496 B, Machine 3,368 B, Ctx 3,624 B. No other run of
mine during the timings. A = m34's code (`D:/ffb_fast/runs/m35_A.exe`), M = m35, P = the
optional PGO build of m35 (`D:/ffb_fast/pgo35/fast-bench-pgo.exe`, see round 5 item 5). The
self-play rows ran in the order A M P, then P M A; each cell gives the two runs.

| measure (one thread unless said) | lineman v lineman | k1_scope |
|---|---|---|
| `legal()` hot (`legal_hot_ns`, TOTAL), A → M | 4,912 / 4,852 → **4,488 / 4,455** (−8.4 %) | 8,127 / 7,934 → **7,450 / 7,500** (−6.9 %) |
| InitSelecting (select) `legal_hot_ns`, A → M | 4,112 / 4,065 → 2,263 / 2,254 (−45 %) | 5,251 / 5,138 → 3,197 / 3,199 (−38 %) |
| ns per self-play decision (start + legal + pick + apply), A → M | 9,161 / 8,861 → **8,502 / 8,614** (−5.0 %) | 13,190 / 12,655 → **12,169 / 12,272** (−5.4 %) |
| same, P (PGO) | 7,709 / 7,736 (−9.8 % against M) | 11,749 / 11,709 (−4.0 % against M) |
| games/s, self-play with `legal()`, M / P | 496.5, 490.0 / 547.6, 545.7 | 368.7, 365.6 / 381.9, 383.2 |
| apply, listed-code self-play, hot (`apply_hot_ns`), M / P | 327 / 329 ; 310 / 300 | 344 / 345 ; 312 / 309 |
| copy, hot (`copy_ns`, now batched), M | 38 / 42 ns | 37 / 37 ns |
| hash, hot (`hash_ns`), M / P | 233 / 236 ; 256 / 246 ns | 239 / 239 ; 249 / 250 ns |
| apply, engine-agent mix (`--speed`, `apply_mean`), M / P | 124.1 / 91.0 ns | 140.2 ns (M) |
| copy, engine-agent mix, M | 44.4 ns | 43.4 ns |
| existing engine, same decisions (`alone_mean`), M run / P run | 66,102 / 56,540 ns | 68,545 ns |
| **ratio** existing engine / fast apply, same run | **532.7** (M build), 621.6 (P build: both sides PGO-built) | **489.0** |
| self-play decisions/s, `--scaling` lineman `--reps 50`, M: 1 / 2 / 4 / 8 / 16 threads | 119,125 / 223,525 / 426,520 / 674,820 / 891,996 | |
| efficiency | 1.00 / 0.94 / 0.90 / 0.71 / 0.47 | |

Targets of the task (lineman under 3 µs, k1_scope under 5 µs for `legal()`): **not met**
(4.47 / 7.48 µs). What is left is in round 5 item 1.

Java was not run (never allowed in this lane): there is no Java figure.

Outputs: `D:/ffb_fast/runs/m35_t_{lin,k1}_{A,M,P}{1,2}` (selfplay.txt), `m35_scaling`,
`m35_scal_B2`, `m35_proc2_*`, `m35_proc8_*`; `--speed` printed only.

## Round 5 (12-27, m35): the activation masks, scaling, copy, PGO

One change at a time, each measured against A (m34's code) back to back; parity after the
kept change (below). Executables: `D:/ffb_fast/runs/m35_A.exe` (m34 code), `m35_B.exe`
(the masks, before the bench's copy fix), `D:/ffb_fast/m35.exe` (frozen).

### 1. `legal()` cost

**Where a trial draws its first die.** A test-only probe
(`legal_selfplay::tests::probe_where_a_trial_draws_its_first_die`, ignored; `FFB_PROBE_*`
env) runs every listed code of every decision of lineman games on a copy, through a wrapper
rule set that records the step and the work before and after the first die (release, per
code):

| kind | ns / code | steps before the first die | ns after the die, per rolled code | first-die steps |
|---|---|---|---|---|
| InitBlocking | 1,259 | 34.3 | 10 | BlockRoll (every code) |
| BlockRoll | 186 | 1.4 | 712 | BlockRoll, DropFallingPlayers |
| InitSelecting (declared) | 4,035 | 120 | 1,937 | MoveDodge, GoForIt, BlockRoll, Foul |
| InitMoving (jumping) | 1,557 | 19 | 1,168 | Pass, Jump |
| InitPassing | 1,347 | 29 | 971 | Pass |

- InitBlocking, the costliest trial kind in lineman self-play, draws its die *last*: its 34
  steps (45 parameter publishes) all run before BlockRoll rolls, and the run waits 10 ns
  after. Stopping at the first die saves nothing there.
- Where a die is followed by work (BlockRoll's re-roll codes, the declared kinds, the passes),
  what follows is injury, apothecary, scatter, catch and landing chains. `Flow::Unported`
  is reachable from about 1,000 sites in those steps, so "no unported step can follow" has no
  per-step static answer: an "all successors ported" table would be false for nearly every
  step that rolls. A trial that stopped at the die would turn today's exact unported
  exclusion into the direct MOVE arm's "sound unported" (counted, not excluded), which the
  lists must not do. **Not done**, as in round 4.

**What was done: the activation masks, part 2** (`legal.rs` `activations_direct`; not in a
cache key). The section probe (ticks per select code, temporary, removed) put 55 of the 75
ns per code in the per-player loop over the 35 declarations:
- `declarable_mask`: which declarations `limits::allows` lets a player make, read once per
  decision for the team (`allows` reads the slot only for the acting player and for a player
  with a second foul (`ALLOWS_ADDITIONAL_FOUL`); those two get their own mask). The loop walks
  the mask's bits in `DECLARABLE` order, so the code order is unchanged.
- `has_block_target` from masks: the blockable opponents on the pitch once per decision, and
  per player `near1 & blockable`.
- `put_slot`: the ACTIVATE / ACTIVATE_BLOCK / ACTIVATE_WITH_TARGET codes are written with
  `slot_form` directly instead of building an `Action` (64-byte path) and `encode`.
- Debug builds assert each against the old reader (`declarable_mask(pos, slot, ..)`,
  `has_block_target`, `encode`). The debug ffb-fast tests and debug self-play of k1_scope
  (200 games), f1_matchups18 (720) and skill_dir (431) ran with every assert on: no failure,
  and the same games, ends and decisions as A (the lists are identical, so the random picks
  are).

Section probe: 55 → 26 ns per code in the declaration loop. Measured A → B, back to back:
lineman `legal_hot` 4,843 → 4,440 (select 4,109 → 2,317); k1_scope 8,024 → 7,531 (select
5,242 → 3,286). The m35 table above repeats it with the frozen exe.

Not done (measured, too small or not exact): the `move_squares_into` hunk (about 40 ns of a
19 µs InitMoving list); the jump-route trials at InitMoving (every route after a jump is
tried, 3.2 µs each, 4.8 a decision on average; their cost is the run after the jump die,
same argument as above); InitThrowTeamMate (41-44 % of k1_scope's `legal()`, 53.6 rolled
trials of 1.35 µs from the round 4 snapshot).

### 2. Multi-square fast path for blitz moves

Not done in this round (time went to item 1 and the parity runs). `--verify-fastpath` still
shows `NotMoveDeclaration` for every blitz activation (0.65 % of lineman decisions in the
engine-agent mix). In listed-code self-play 53 of 65 multi-square MOVE codes are blitz or
other moves (round 3), so this is the next apply item.

### 3. Copy and hash

- **Copy 129 ns in self-play against 46 ns in `--speed`: a measurement artefact.** The
  self-play column was one `Instant` pair around a single `copy_from`. On Windows `Instant`
  is QPC (100 ns ticks, about 20-30 ns a call), so a 40 ns copy read as 115-200 ns. The column
  now takes the fastest of four batches of eight copies (`legal_selfplay.rs`, the bench only):
  **37-42 ns**, the same as `--speed`'s 43-44 ns. No engine change was needed.
- **Hash** (222-239 ns hot): not changed. An incremental (Zobrist) hash would need every
  setter of every hashed field (board, acting, turn data, stack entries, move squares, pass
  block, scalars) to update it, and the stack payload words change on nearly every step; it
  cannot be proved equal in the time here without slowing apply. A faster full pass was tried
  in round 1 (no measurable win). Left as it is.

### 4. Scaling

`--scaling` lineman, `--reps 100` (about 4 s a thread count), exe B:

| threads | decisions/s | per thread | efficiency |
|---|---|---|---|
| 1 | 120,089 | 120,089 | 1.00 |
| 2 | 207,396 | 103,698 | 0.86 |
| 4 | 385,303 | 96,326 | 0.80 |
| 8 | 657,091 | 82,136 | 0.68 |
| 16 | 849,972 | 53,123 | 0.44 |

Independent processes, one thread each, started together (same exe, same work):
- 2 processes: 104,962 and 104,886 decisions/s each = **0.87** of one alone (2 threads: 0.86);
- 8 processes: 87,300-89,975 each, mean 88,700 = **0.74** (8 threads: 0.68-0.71).

So the loss is the machine, not shared state in the process: two separate processes lose the
same 13 % as two threads. The CPU is an i7-10700KF (8 cores, 16 logical, 16 MB L3): turbo
falls from 5.1 GHz (1-2 cores) to about 4.7 GHz all-core, and the cores share the L3 and the
memory bus. At 16 threads two threads share each core (SMT). The 3-6 % between 8 threads and
8 processes is the threads' own share (the start's table store `keep_table` takes a mutex once
a game, the allocator) and the processes' staggered start. Checked and not a cause: per-thread
buffers are separate boxes (`Bufs`), the hot path has no atomics (`counters` is a feature, off),
the `OnceLock`s are read-only after the first game. Nothing of ours to fix. (A pinned run with
`start /affinity` hung in Git Bash and was stopped; the process comparison answers the
question without it.)

### 5. PGO (optional, documented, not the default)

`docs/fast/tools/pgo_build.py` (`python -I docs/fast/tools/pgo_build.py --work DIR [--jobs N]
[--k1 FILE --k1-teams DIR]`):
1. builds fast-bench with `-Cprofile-generate` (the msvc toolchain) into `DIR/target_gen`;
2. runs the training set: lineman self-play 1-20 `--reps 3`, the k1_scope self-play, lineman
   `--speed --reps 3`;
3. merges the profiles with `llvm-profdata` from any installed toolchain's llvm-tools (here
   the windows-gnu toolchain's; both are rustc 1.95.0 / LLVM 22.1.2);
4. builds with `-Cprofile-use` into `DIR/target_use` and copies `DIR/fast-bench-pgo.exe`.

It changes no file of either cache key. The PGO exe's RUSTFLAGS are part of the slow key, so
it cannot read cache2; it was checked with the runs that need no cache.

Built as `D:/ffb_fast/pgo35/fast-bench-pgo.exe` from the m35 sources. Gain against M (the m35
table): self-play −9.8 % (lineman) and −4.0 % (k1_scope) per decision; engine-agent apply
124.1 → 91.0 ns (−27 %). The hash is 5-10 % slower under PGO and the `--kinds` `legal_hot` of
the select kind is higher (3.3 µs against 2.3 µs; the training's select decisions weigh less
than the timed ones), so the gain is in the apply and the trials, not everywhere.

Parity of the PGO exe: `--verify-fastpath` lineman 18,885 decisions, 0 mismatches, 0
differences, fast path 87.5 %; engine self-play k1_scope 200 games, 42,296 decisions, 0
differences (m35: the same 42,296); f1_matchups18 720 games, 151,930 decisions, 0 differences
(m35: the same).

### Parity of the kept state (exe `D:/ffb_fast/m35.exe`)

- Tests: ffb-fast 1,514 passed, 6 ignored, plus 3 source checks (debug and release);
  ffb-fast-bridge 109 passed, 7 ignored (the new probe), plus 2 (debug); ffb-fast-io and
  ffb-fast-start 10 passed, 1 ignored (debug and release).
- The eleven sets from `D:/ffb_fast/cache2` (`--diff --ledger --cache-only --threads 12
  --agent both`, each set's flags: bias and forced `--coverage-bias 1`; inducement, forced2,
  options2, forced3 `--coverage-bias 1 --inducement-cash 2000000`; inducement_same also
  `--hire-same-star`; output `D:/ffb_fast/runs/m35_<set>`): every set 0 differences, 0
  panics, 0 OUTs, 100 % hits, 0 recorded, 0 reconverted, 0 failed; games, decisions and stops
  equal to m34 (full 13,612 / 10,310,090 / 123; star 6,560 / 4,994,937 / 68 with the 4
  no-prompt games; skill_dir 862 / 655,604 / 38; options 1,000 / 762,361; bias 492 / 339,903;
  forced 720 / 497,443; forced2 760 / 534,282; options2 280 / 228,187; forced3 460 / 328,688;
  inducement 200 / 149,218; inducement_same 20 / 14,177). Keys unchanged (m34's).
- `--legal` (cache): skill_dir 0 agent misses, 0 sound refused, 7 sound unported, sound_ok
  223,128,549; full 0 / 0 / 161, sound_ok 3,628,221,775 (wall 592 s). Both equal to m34.
- `--legal-oracle` skill_dir: 655,160 checks, 655,153 equal, 0 missing, 0 extra refused, 7
  extra unported.
- `--legal-dialog` (live): 0 off-dialog rows on k1_scope, skill_dir and star slice 300; the
  agent's own off-dialog answers 5 / 34 / 19 and the decider mismatches 1,073 / 1,726 / 1,912,
  all as m34.
- Engine self-play (`--legal-engine-selfplay --no-cache --agent random`): a 151,930, b
  153,699, c 152,579 decisions, 0 differences (m34's counts).
- `--speed --verify-fastpath`: 0 differences and 0 mismatches on lineman (18,885, 87.5 %),
  the nurgle_sk mirror (9,548, 82.6 %) and the star games (108,986, 6.9 %, `unconfirmed=1` as
  m34).

## State at m34 (12-27, exe `D:/ffb_fast/m34.exe`)

The m34 build (fast-core after the merge of `origin/fast-core-start`, the `unsaved_json` loads
and the m34 legal arms). No other run of mine was going, and no build. The machine was not
fully idle: Windows showed 13-20 % CPU from other processes (about 2-3 of the 16 logical
CPUs), which shows most at 8 and 16 threads. Each figure was measured three times, back to back.
The table gives the mean and, in brackets, the lowest and highest of the three runs. Sizes:
Position 3,496 B, Machine 3,368 B, Ctx 3,624 B (m33: 4,520 / 3,368 / 4,648; the merged
used-skill compaction).

Two decision mixes:
- **engine-agent mix**: `--speed`. The engine's random agent plays the game, and the fast core
  applies the same commands. The existing engine is timed on the same decisions in the same run
  (`alone_mean`). lineman v lineman seeds 1-20 `--reps 100`; k1_scope = `human_search` mirror
  seeds 64001-64200 `--reps 10`.
- **listed-code self-play**: `--selfplay --kinds 1`. The fast core plays alone: `legal()`, a
  guided random pick from the list, then apply. lineman seeds 1-20 `--reps 100` (run 3 was
  repeated because something else loaded the machine during it; the disturbed run is
  `m34_sp_lineman_3`, kept apart); k1_scope.txt (200 games) `--reps 10`.

| measure (one thread unless said) | lineman v lineman | k1_scope |
|---|---|---|
| apply, engine-agent mix, hot (`apply_mean`) | 119.6 ns [119.2-120.2] | 137.7 ns [137.4-137.9] |
| apply, listed-code self-play, hot (`apply_hot_ns`) | 343 ns [342-344] | 364 ns [363-365] |
| copy (`--speed` / self-play `copy_ns`) | 41.1 ns [39.3-42.5] / 129 ns [126-134] | 42.1 ns [41.1-42.7] / 132 ns [129-136] |
| hash (hot, `hash_ns`) | 222 ns [221-222] | 232 ns [232-233] |
| `legal()` (hot, `legal_hot_ns`) | 4,907 ns [4,899-4,921] | 8,335 ns [8,321-8,347] |
| decisions per game, engine-agent mix | 944.3 | 982.6 |
| decisions per game, listed-code self-play | 236.9 | 222.9 |
| existing engine, ns per decision, same run (`alone_mean`) | 60,698 [60,249-61,484] | 64,462 [64,335-64,657] |
| **ratio** existing engine / fast apply (engine-agent mix) | **507.4** [505.3-511.6] | **468.2** [466.5-469.3] |
| games/s, stepping alone, engine-agent mix (1e9 / (apply × decisions per game)) | 8,852 [8,810-8,884] | 7,391 [7,380-7,407] |
| games/s, existing engine, same decisions | 17.45 [17.22-17.58] | 15.79 [15.74-15.82] |
| games/s, stepping alone, self-play (from `apply_hot` × decisions per game) | 12,307 | 12,326 |
| games/s, stepping + `legal()` + pick, self-play (`SELFPLAY-SPEED`) | 484.9 [481.0-490.9] | 354.5 [354.4-354.7] |
| ns per self-play decision (start + legal + pick + apply) | 8,706 [8,599-8,776] | 12,654 [12,648-12,659] |
| self-play decisions/s, 1 thread (lineman, `--scaling`, `--reps 50`) | 114,655 [114,203-115,164], eff. 1.00 | |
| 2 threads | 203,333 [200,374-207,953], eff. 0.89 [0.87-0.91] | |
| 4 threads | 390,733 [362,889-409,891], eff. 0.85 [0.79-0.89] | |
| 8 threads (8 physical cores) | 655,530 [641,311-673,850], eff. 0.71 [0.70-0.73] | |
| 16 threads (16 logical) | 909,105 [869,683-971,505], eff. 0.49 [0.47-0.53] | |

Reading it:
- On the same decisions, the fast core applies a command **about 470-510 times faster** than the
  existing Rust engine (`ffb-engine`), and plays about 8,900 / 7,400 games a second against
  17 / 16. Java was not run (never allowed in this lane), so there is no figure against Java
  here.
- A self-play decision with its list costs 8.7 µs (lineman) and 12.7 µs (k1_scope). That is
  still 7.0× and 5.1× less than one step of the existing engine, which makes no list. `legal()`
  is 56 % / 66 % of a self-play decision. The apply is 4 % / 3 %.
- The self-play apply (343 ns) costs more than the engine-agent mix's apply (120 ns) because the
  mixes differ: the random agent's list picks are mostly blocks, setups and block dice. The
  engine agent's game is mostly Move and EndPlayerAction, which the fast paths cover (87.5 %).
- Scaling: close to linear up to 4 threads (0.85-0.89). At 8 threads 0.71, and at 16 threads
  0.49: the SMT siblings share a core, and the other processes took 2-3 logical CPUs. At 16
  threads that is still 0.91 million decisions/s, about 3,840 lineman games a second.
- Parity of the same build: `--verify-fastpath` 0 mismatches on lineman (18,885 decisions,
  87.5 % fast path), the nurgle_sk mirror (9,548, 82.6 %) and the star games (108,986, 6.9 %).
  On the star games `unconfirmed=1` (the stalled game's last decision has no next decision);
  m34pre gives the same.

Outputs: `D:/ffb_fast/runs/m34_sp_lineman_{1,2,3b}`, `m34_sp_k1_{1,2,3}`,
`m34_scaling_{1,2,3}` (selfplay.txt); `--speed` printed only.

## Baseline (m31, exe A)

`fast-bench --speed --verify-fastpath --reps 100`; sizes: Position 4,520 B, Machine 3,368 B, Ctx
4,648 B.

| Matchup | seeds | decisions | apply mean / min ns | copy ns | engine alone_mean ns | ratio | fast path |
|---|---|---|---|---|---|---|---|
| lineman v lineman | 1-20 | 18,885 | 122.0 / 118.1 | 46.7 | 59,627 | 488.6 | 87.5 % |
| nurgle_sk mirror (`@data/teams_skills`, skill-heavy) | 31001-31010 | 9,548 | 218.0 / 211.1 | 51.3 | 75,644 | 347.0 | 80.6 % |
| chaos_dwarf+star.akhorne v khorne+star.max_spleenripper (stars) | 1-10 | 108,986 | 39.8 / 36.4 | 54.1 | 8,652 | 217.3 | 6.9 % |

The star row is dominated by 99,937 `Juggernaut <- UseSkill Block true` decisions: a loop of the
random agent. The diff harness stops it after 1,000 decisions ("no progress"); `--speed` does
not. Without that loop, the star games' rows are like the others.

Self-play on the legal lists (`--selfplay --matchups lineman:lineman --seeds 1-20 --reps 0
--kinds 2`): `legal()` takes 8.7-9.7 µs a decision, about 90 % of a decision. The hash takes
260 ns (hot: the fastest of four batches of 16), copy about 31 ns, apply 0.8-1.0 µs (this
column carries the clock's own cost). BlockRoll is 37 % of the decisions and InitMoving is
16.7 % of the `legal()` time (234 codes a decision).

In the nurgle games one row stood out: `InitSelecting <- EndTurn`, 207 times at 2,121 ns, all
of them off the fast path (`MISS TurnEndPlayer` 190, `NewHalf` 17). That was about 21 % of all
apply time, and it came from any Pick-me-up player on the pitch.

## Changes

| # | Change | Files | Measured (A/B back to back) | Kept |
|---|---|---|---|---|
| 1 | The end-of-turn fast path holds a Pick-me-up player only when PickMeUp's own search finds a prone team-mate within three squares (`pick_me_up::eligible`, taken out of `start` unchanged). Before, any Pick-me-up player on the pitch sent the turn end to the machine. | `fastpath.rs` (`turn_end_players`), `steps/pick_me_up.rs` | nurgle: apply mean 242.4 → 219.3 ns (−9.5 %), min 234.5 → 210.1; second pair 223.0 → 198.5 (−11.0 %), min 215.2 → 189.8 (−11.8 %). Ratio 352 → 429 and 360 → 437. `EndTurn` row 2,306 → 758 ns and 2,175 → 719 ns. Fast path 80.6 → 82.6 %. lineman: no change (no Pick-me-up players; 87.5 % both; the apply pairs were within noise, ±10 %). | yes |
| 2 | Hash: a stack carrying a fast-path mark (Select or Move constant) hashed as one cached digest of its constant. The board was hashed in one branch-free pass that packs the squares and states of the occupied slots only. Used skills were hashed as a mask plus the non-empty sets. | `state_hash.rs` | Hot hash 261 vs 260 ns (exes D vs E: the same bench, only `state_hash.rs` differs). A first version: 408 vs 408 ns (B vs A, mean of 16). | no: no measurable win |
| 3 | `Stack::copy_from` does nothing when the target and source carry the same mark other than 0 | `stack.rs` | Self-play copy 31 → 96 ns (slower). `--speed` copy 59.5 vs 61.7 (no change). | no |

## Tooling added (bridge, no cache key)

- `fast-bench --speed` takes the skill-directory and star matchup names (`nurgle_sk@data/...`,
  `team+star.x`), so the heavier matchups can be timed. Set `FFB_TEAMS_DIR` and
  `FFB_STARS_DIR`.
- `fast-bench --selfplay --kinds 2` adds a `hash_ns` column: per decision, the fastest of four
  batches of 16 `Game::hash` calls.
- `fast-bench --selfplay --scaling 1,2,4,8,14`: N threads each play the whole job list `--reps`
  times. The output is a `SELFPLAY-SCALING` line with decisions/s, per thread and efficiency.
- A test: at every decision of random games on the legal lists (lineman, human/orc,
  skaven/lizardman, undead/chaos), a fork hashes as its source. A fork whose stack lost its
  fast-path mark also hashes the same.
- The random action-tail test now plants a Pick-me-up player next to a prone team-mate in one
  case in ten, so the "moved on to PickMeUp" shape still occurs often enough to judge.

## Parity of the kept state (exe F)

- Tests: ffb-fast 1,499 passed, 4 ignored, plus 3 source checks; ffb-fast-bridge 102 passed,
  6 ignored, plus 2 source checks; ffb-fast-start 7 and ffb-fast-io 2 passed.
- The ten sets from `D:/ffb_fast/cache2` with `--ledger` (output `D:/ffb_fast/runs_start/p1_<set>`):

| Set | Games | Decisions | Differences | Panics | Outs | Hits | Wall |
|---|---|---|---|---|---|---|---|
| full | 13,612 | 10,310,090 | 0 | 0 | 0 | 100 % | 110.1 s |
| bias | 492 | 339,903 | 0 | 0 | 0 | 100 % | 3.7 s |
| skill_dir | 862 | 655,604 | 0 | 0 | 0 | 100 % | 6.8 s |
| options | 1,000 | 762,361 | 0 | 0 | 0 | 100 % | 8.4 s |
| star | 6,560 | 4,994,937 | 0 | 0 | 0 | 100 % | 48.2 s |
| inducement | 200 | 149,218 | 0 | 0 | 0 | 100 % | 1.4 s |
| inducement_same | 20 | 14,177 | 0 | 0 | 0 | 100 % | 0.2 s |
| forced | 720 | 497,443 | 0 | 0 | 0 | 100 % | 4.5 s |
| forced2 | 760 | 534,282 | 0 | 0 | 0 | 100 % | 5.0 s |
| options2 | 280 | 228,187 | 0 | 0 | 0 | 100 % | 2.1 s |

  The cache keys did not change (full: `afd7d2349f4804c7`, conversion `955629022686dde5`), and
  nothing was reconverted or recorded. No file that feeds a cache key was changed.
- `--verify-fastpath`: 0 mismatches on lineman (18,885 decisions), nurgle_sk (9,548) and the
  star games (108,986).
- Engine self-play (`--legal-engine-selfplay --no-cache`, f1_matchups18, 720 games): 0
  differences, 0 panics, 37.5 s.

## Scaling (exe F, lineman self-play, `--reps 20`, shared machine)

| Threads | decisions/s | per thread | efficiency |
|---|---|---|---|
| 1 | 57,920 | 57,920 | 1.00 |
| 2 | 111,870 | 55,935 | 0.97 |
| 4 | 196,533 | 49,133 | 0.85 |
| 8 | 218,366 | 27,296 | 0.47 |
| 14 | 299,790 | 21,414 | 0.37 |

Up to 4 threads the scaling is close to linear. From 8 threads on, the other lanes' runs and the
SMT siblings share the cores. The fast core has no shared mutable state on the hot path:
`Game` owns its position, machine and dice, and the per-match tables are read-only. So no
bottleneck inside the fast core was found. Re-measure on an idle machine before reading the
8/14 points as a limit.

## Not done, and why

- PGO: no `llvm-profdata` on the machine. Installing `llvm-tools-preview` changes the rustup
  components file, which is part of every lane's slow cache key: a whole-cache miss for all
  lanes. It needs a decision across the lanes first. The steps, once allowed: `rustup component
  add llvm-tools-preview`; build with `RUSTFLAGS=-Cprofile-generate=D:/pgo`; run `fast-bench
  --selfplay` and `--speed` on the ten matchup sets; `llvm-profdata merge -o D:/pgo/m.profdata
  D:/pgo`; rebuild with `-Cprofile-use=D:/pgo/m.profdata`; then all tests and the ten sets.
  Note that the slow key also covers RUSTFLAGS, so a PGO build needs its own cache.
- `target-cpu=native`: RUSTFLAGS are in the slow key, so the whole cache misses. It needs its
  own target dir and cache; not measured.
- Copy size and layout: the used-skill sets are about 2 KB of the 4,520 B Position. Compacting
  them, or moving the rarely written parts out of what is copied, changes `state.rs`. That file
  is in the conversion key, so every set reconverts. Left to the lane that owns the cache
  (another agent was re-recording it during this work).
- Precomputed per-player masks for the hot scans: `players.rs` is in the conversion key, same
  as above.
- `legal()` route-search reuse: `legal.rs` belongs to the legal lane. It is the biggest cost
  by far (about 90 % of a self-play decision; InitMoving at 31 µs and InitBlocking at 53 µs a
  decision), so it is the next place to win.

## Round 2 (12-27): what an apply costs, `legal()` and the route search

Executables under `D:/ffb_fast/runs_start/`: `p2_bench_G.exe` is round 1 plus new bench columns
(no engine change), `p2_bench_L.exe` is the kept state. The machine was shared and loaded the
whole time; only pairs run back to back are compared.

### Why `--speed` and self-play give different apply costs

Both time `Machine::apply` (`Game::apply` is that call plus a status read; self-play does not
use `apply_code`). They differ in what is applied and how it is timed:

| | `--speed` (lineman, random engine agent) | self-play (lineman, `--pick guided`) |
|---|---|---|
| decisions per game | 944 (18,885 / 20) | 238 (4,757 / 20) |
| timing | hot: 100 reps × 3 batches on one state, minus a fork-only batch | `apply_ns` cold, one clock pair (clock included); `apply_hot_ns` hot, as `--speed` |
| what a move is | one square per decision (the engine agent's commands) | a whole route per code (`squares` column) |
| mix | 84 % of decisions are three fast-path kinds: `InitSelecting <- Move` (one square), `InitMoving <- EndPlayerAction`, `InitSelecting <- ActivatePlayer Move`; 87.5 % on the fast path | the action kind is picked uniformly among the listed kinds, so blocks, blitzes, fouls and passes and their dice steps weigh much more: BlockRoll 37 % of decisions, selections 22 %, InitMoving 6.5 % |
| apply per decision | 112-122 ns mean on a quiet machine (212 ns in the loaded run of `p2_bench_L`) | hot 480-520 ns mean (quiet), cold 690-850 ns |
| apply per game | about 0.11 ms | about 0.12 ms hot, 0.17-0.2 ms cold |

Self-play by kind (hot apply, `p2_bench_K`, quiet moment): InitSelecting select 890 ns (37 %
of the apply time), InitMoving 1,780 ns (22 %), BlockRoll 133 ns (9.5 %), InitSelecting
declared 2,380 ns, Followup 1,160 ns, Setup 99 ns. By action (`--kinds-by-action`): a route of 4
or more squares about 1.5 µs a square (the fast path takes one-square paths only), an
ACTIVATE_WITH_TARGET about 2.4 µs, END_TURN 850 ns, an ACTIVATE (move) 650 ns.

So both numbers are right for their mix. Per game the apply cost is about the same (0.11-0.2 ms),
because one self-play decision does what several engine-agent decisions do. For a search, the
step is `copy + apply`, and `legal()` is 10-15 times the apply. Nothing avoidable was found in
the driver: `Game::apply` adds a status read only. A multi-square fast path (`plain_square` for
`path.len() > 1`) would cut the long routes; not done in this round.

### `legal()`: the refused-trial comparison was the hidden cost

A new bench column (`cmp_ns`: `same_machine` + `same_position` on two equal games) showed 3.4 µs
per comparison. `legal::trial` runs that comparison whenever a trial rolled no die and kept the
path: every refused trial, and Setup's one trial per decision. In `same_position` the per-slot
and per-square `while` loops with index reads were the cost: the same checks written as
iterator loops (the squares as columns of rows), and the player table skipped when both
positions point at the same shared table, take 0.65-0.9 µs. Every field is still compared; a
test checks the new function against the first version on 20,000 random positions with single
changes.

### The route search

How often (from `Lister::moves`): at most one search per list at a mover decision
(InitMoving, InitSelecting declared, a blitz move); MOVE and BLITZ_MOVE of one player reuse it
when their first steps agree (`searched`), and the second kind copies the first kind's codes
(`route_block`). So there is nothing to cache within a decision. Each `moves` call also copies
the Position to compute the move squares for the first-step mask (90-160 ns, the
`move_sq_ns` column). A search builds 169-302 cells in 7.5-9 layers; the
search is 20-30 % of a mover decision's `legal()`, not 90 %: InitMoving `legal()` is about
24-31 µs hot, of which the search is 5-6.5 µs.

Changes (all in `legal/routes.rs`, not keyed):

1. The per-layer sort is replaced by writing the layer's cells out in column order.
2. From the second layer on, each layer is pulled: the squares that can take a cell (free,
   next to a cell of the layer before, no route of probability 1 yet) are visited in square
   order and read their neighbours in the order the push met them, so cells, probabilities
   (to the bit) and parents are the push's, already in order. The dodge factors of a target
   are made once, at its first marked neighbour; the dodge probability is a table by minimum
   roll.
3. A test runs the pulled and the pushed search on 23,613 random boards (crowded and open,
   with jumps, masks and the ball) and compares every cell.

Measured in one process on the same 2,000 open boards (`probe_pull_cost`, release): push 4.8 µs,
pull 3.6 µs (−25 %). In self-play, back to back with G (loaded machine): InitMoving's search
8.8 → 6.5 µs, InitSelecting declared 11.7 → 8.4 µs, SelectBlitzTarget 11.5 → 8.5 µs. The rows
where the harness also searches for a player who is not moving (BlockRoll, InitBlocking: 277-302
cells, a marked start) did not change.

### `legal()` before and after (lineman self-play, `--kinds 1`, back to back, loaded machine)

| kind | share of decisions | G `legal_ns` | L `legal_ns` | change |
|---|---|---|---|---|
| BlockRoll | 37.1 % | 13,803 | 6,663 / 6,690 | −52 % |
| InitSelecting (select) | 22.1 % | 11,534 | 10,851 / 11,009 | −5 % |
| Setup | 19.7 % | 6,940 | 3,095 / 3,070 | −56 % |
| InitMoving | 6.5 % | 39,255 | 35,994 / 36,310 | −8 % |
| Pushback | 2.4 % | 25,680 | 25,417 / 25,903 | 0 % |
| InitBlocking | 1.6 % | 67,490 | 62,632 / 63,200 | −7 % |
| InitSelecting (declared) | 1.5 % | 86,062 | 57,000 / 56,375 | −34 % |
| total, per decision | | 16,812 | 12,501 / 12,679 | −25 % |

(`legal_ns` is one cold call per decision. The hot column `legal_hot_ns` of L is 10.3 µs on the
same run. At a quieter moment, K (L without the lazy dodge factors) gave 7.95 µs hot against
10.6 µs for J (the pulled search without the comparison change), back to back: the comparison
change alone is −25 % of `legal()`.)

### Parity of the kept state (exe L)

- Tests: ffb-fast 1,501 passed, 6 ignored (two of them timing probes), plus 3 source checks;
  ffb-fast-bridge 102 passed, 6 ignored, plus 2 source checks; ffb-fast-start 7, ffb-fast-io 2.
- `--legal-oracle` on skill_dir (from cache2): 655,160 checks, 655,153 equal, 0 missing, 7
  extra unported, as G and m31. Every per-step row is equal to G's, apart from the timing
  columns and `max_cells`/`max_layers`, which read a thread's last table and differ between two
  runs of the same build too (m31 against G).
- `--legal` on skill_dir, live (`--no-cache`): every row and every sample line equal to m31,
  route checks 314,219, equal 314,217, masked 249,398.
- `--legal` on full (cache2): 10,310,090 decisions, sound refused 0, 32 misses (Fumblerooskie);
  every row equal to m31 apart from `max_cells`/`max_layers`.
- Scope engine self-play (`k1_scope.txt`, 200 games): 44,111 decisions, 0 differences, 0 out of
  sync, as n2.
- Engine self-play (`f1_matchups18`, 720 games): 157,796 decisions, 0 differences, 0 out of
  sync, 709 over, 9 class B, as m31.
- The ten sets with `--ledger` from cache2: 0 differences, 0 panics, 0 outs, 100 % hits, nothing
  reconverted or recorded, the same keys as round 1.
- `--verify-fastpath` (lineman, 18,885 decisions): 0 mismatches, fast path 87.5 %.

No file that feeds a cache key was changed.

Scaling was not re-measured: the machine stayed at 100 % CPU from the other lanes for the rest
of the round, so a 1/2/4/8-thread run would have measured them, not the fast core.

### The three key-changing items: plan and expected gain (not done)

What each one changes in the keys (`ffb-fast-bridge/build.rs`): the slow key holds the engine
crates, the bridge's slow files, the active toolchain's `multirust-channel-manifest.toml` and
`components` files (`RUSTUP_HOME/toolchains/$RUSTUP_TOOLCHAIN/lib/rustlib/`), and the env
`RUSTFLAGS` / `CARGO_ENCODED_RUSTFLAGS` / `PROFILE` / `OPT_LEVEL`. The conversion key holds
`convert.rs`, `codec.rs`, `enum_maps.rs` and ffb-fast's `state.rs`, `board.rs`, `players.rs`,
`props.rs`, `enums.rs`, `geom.rs`, `pstate.rs`, `lib.rs`, `Cargo.toml`.

1. **Used-skill sets compacted, per-player masks** (conversion key only; the engine side of
   the cache stays, every game reconverts once).
   - `Position::used` is `[SkillSet; 64]`, 2,048 of the 4,520 bytes. Plan: a per-slot `u64` of
     the skills that can be marked used (an index table built from `props.rs`, at most 64 such
     skills; a skill past it is unported and counted), 512 bytes; `has_unused_prop`,
     `mark_used` and the hash read it through the same accessors. Position about 2,980 bytes.
   - Per-player masks: in the shared table (`players.rs`), per team a `u32` of the slots with
     each hot property (tackle zones, Dodge-like, Sure Hands, Guard, Pro...) so the scans of the
     legal arms and the steps read a mask instead of 32 `has_prop` calls.
   - Files: `state.rs`, `players.rs`, `convert.rs` (fill), `state_hash.rs`, the readers.
   - Expected: copy −30 to −35 % (cold copy about 220 ns now, part of every trial: a trial
     copies Machine 3,368 B and Position), so a trial −10 to −15 %; `legal()` −5 to −10 % on
     the trial-heavy kinds (BlockRoll, Pushback, InitSelecting declared, InitBlocking). The
     masks: activation and turn-end scans −20 to −40 % of their own time, about −3 to −5 % of
     self-play overall. Re-check: the four crates' tests, the ten sets (reconverted from the
     engine side, no re-record), the oracle and live `--legal` runs, the two self-plays.
2. **target-cpu=native** (slow key: `RUSTFLAGS`).
   - The CPU is an i7-10700KF (8 cores, 16 threads; AVX2, BMI1/2, POPCNT, LZCNT). The default
     target has no POPCNT: every `count_ones` (board zones, `count_next_to`, the route search,
     the hash, the legal arms) is a bit-twiddling sequence. `-Ctarget-cpu=native` (or the
     portable `-Ctarget-cpu=x86-64-v3`) makes it one instruction, and `trailing_zeros` TZCNT.
   - Measuring needs no cache: build into its own target dir with
     `RUSTFLAGS=-Ctarget-cpu=x86-64-v3`, run `--selfplay --kinds 1` and `--speed` back to back
     with the plain build. Only `--diff` runs need the cache, and they miss the whole slow key.
   - Floats: LLVM does not fuse `a * b + c` into FMA without fast-math flags, so the route
     probabilities stay the same to the bit; the oracle and live `--legal` runs prove it.
   - Expected: 5-15 % on the bitboard-heavy parts (route search, zones, hash), 3-8 % overall.
   - The slow-key cost could be avoided by a build.rs change that leaves `-Ctarget-cpu` out of
     the slow key (the engine's results do not depend on it), decided by the cache's owner.
3. **PGO** (slow key: `RUSTFLAGS`; the tool install need not touch it).
   - No `llvm-profdata` exists on the machine (searched: both rustup toolchains, Program Files,
     the VS 2022 Build Tools, msys64, ProgramData, AppData). The active toolchain is
     `stable-x86_64-pc-windows-msvc`; `stable-x86_64-pc-windows-gnu` is also installed. Both are
     rustc 1.95.0 with LLVM 22.1.2, so their profile formats are the same.
   - Install without touching the keyed files: `rustup component add llvm-tools --toolchain
     stable-x86_64-pc-windows-gnu`. That writes the gnu toolchain's `components` file only;
     build.rs reads the files of `$RUSTUP_TOOLCHAIN` (msvc). The tool is then at
     `~/.rustup/toolchains/stable-x86_64-pc-windows-gnu/lib/rustlib/x86_64-pc-windows-gnu/bin/llvm-profdata.exe`.
     (A standalone LLVM 22 release would do the same.)
   - Steps: build fast-bench into `D:/ffb_fast/target_pgo` with
     `RUSTFLAGS=-Cprofile-generate=D:/ffb_fast/pgo/raw`; run `--selfplay` (lineman and the
     skill matchups, `--kinds 0`), `--speed` on the three speed matchups, and a `--diff` of the
     skill_dir and star sets without the cache (the profile wants the legal arms and the
     fast paths, not the engine); `llvm-profdata merge -o D:/ffb_fast/pgo/m.profdata
     D:/ffb_fast/pgo/raw`; rebuild with `-Cprofile-use=D:/ffb_fast/pgo/m.profdata
     -Cllvm-args=-pgo-warn-missing-function`; then all parity checks with a separate cache
     (or the build.rs exclusion above).
   - Expected: 10-20 % on the branchy parts (step dispatch, the legal arms, the fast paths),
     about 10 % overall. To be measured with `--selfplay --kinds 1` and `--speed`, back to back.

If all three are scheduled together, one re-record (or one build.rs exclusion) covers 2 and 3,
and 1 costs one reconversion.

## Next steps

1. (Round 2: the search is already shared within a list.) Cut the trials per code where the
   direct rules can answer: BlockRoll (9 trials, now 4.4-5.5 µs a list), Pushback (48 trials,
   16-22 µs), InitSelecting declared (65 trials), ApplyKickoffResult (215 trials, 180-300 µs,
   rare). The trial's own copy of Machine and Position is the next floor (about 300-500 ns a
   trial). A multi-square fast path would cut the long routes' apply (about 1.5 µs a square).
2. An agreed cache-key change across the lanes, for the Position layout (used skills compacted)
   and per-player masks. Then re-run the ten sets once.
3. The remaining misses at the end of the turn and at activation in skill-heavy games
   (`NotMoveDeclaration` for Blitz, `NegatraitFailed`, `BlockSkill`), each about 0.4-1 % of
   decisions at 1-2 µs.
4. PGO and target-cpu, once a second cache is acceptable.

## Round 3 (12-27): used skills compacted, the multi-square fast path, the refused-trial compare

Executables under `D:/ffb_fast/runs_start/`:
- `p2_bench_L.exe`: round 2, as committed;
- `p3_bench_M.exe`: item 1;
- `p3_bench_N.exe`: items 1 and 2;
- `p3_bench_O.exe`: items 1, 2 and 3, plus an env-gated route probe (removed again);
- `p3_bench_P.exe`: the kept state.

The machine was quiet (CPU load 14-16 %). Each pair ran back to back, and the engine's
`alone_mean` from the same run is given with each `--speed` row.

### 1. Used skills compacted (conversion key)

- `Position::used` was `[SkillSet; 64]`: 4 words per slot, 2,048 of 4,520 bytes. It is now
  `[UsedSet; 64]`: 2 words per slot, 1,024 bytes.
- `UsedSet` (`state.rs`) is a bit set over `USED_ORDER`, 127 skills:
  - the 67 skills that are not regular-usage (`props::SKILLS_USAGE_REGULAR`);
  - the 42 regular skills that the engine or fast sources mark by name;
  - 18 further regular skills.
- A skill outside the order sets bit 127 (`OVERFLOW`) and fails a debug assertion. The
  conversion refuses a game with such a used skill (`UsedSet::of`), so nothing is lost
  silently.
- The per-turn and the Regular reset masks are built at compile time from the `SkillSet` masks
  (`UsedSet::of_lossy`).
- The hash writes the two words of each non-empty set. The form is canonical, so equal states
  hash equal.
- Tests:
  - every non-regular skill has a bit;
  - 20,000 random sets give the same answers as `SkillSet`;
  - an unindexed skill is refused;
  - Position is 3,496 B in release (`size_of` minus the test-cfg inline table plus 16).
- Per-player masks: not done. Copy size was the bigger, sure win, and the remaining time went
  to items 2 and 3.

| Run | position / ctx B | engine alone_mean ns | copy ns | apply mean ns | copy+apply ns | ratio |
|---|---|---|---|---|---|---|
| L (`--speed`, lineman 1-20, reps 100) | 4,520 / 4,648 | 69,372 | 50.7 | 128.6 | 179.4 | 539 |
| M | 3,496 / 3,624 | 68,139 | 45.8 | 133.8 | 179.6 | 509 |

Self-play (lineman 1-20, TOTAL row, ns):

| Pair | copy L → M | trial L → M | cmp L → M | legal_hot L → M |
|---|---|---|---|---|
| reps 3, `--kinds 2` | 158 → 134 | 568 → 567 | 508 → 483 | 5,898 → 5,884 |
| reps 10, `--kinds 1`, M first | 152 → 137 | 577 → 539 | 509 → 461 | 5,922 → 5,546 |

Result:
- the copy is 10-15 % cheaper;
- the compare is 5-9 % cheaper;
- `legal()` is 0-6 % cheaper.

Kept.

### 2. The multi-square fast path (`fastpath.rs`, not keyed)

`plain_route` takes a MOVE path of 2-16 squares at InitSelecting (a declared Move) and at
InitMoving:
- It trims the path as InitMoving does (`moves::trim_unsafe_move_stack`).
- It then runs `plain_square` per square and continues while the machine would wait at
  InitMoving with the rest of the path.
- If a later square ends anywhere else, it restores the snapshot (machine, position, path,
  dice) and leaves the command to the machine. This covers:
  - a failed dodge's dialog with squares left (EndMoving's `p[3]` carries the count, which
    the fast dialog stack does not);
  - a mover standing up (refused at select).

Tests:
- The random fastpath-vs-machine test now builds 2-7 square routes: 204 routes, 942 squares,
  all equal to the machine.
- The failed-dodge test uses 2-4 square routes one time in three: 7,824 route prompts, all
  left to the machine and equal.
- Debug builds hold every fast answer to the machine (`shortcut`), as before.

Measured:
- A route the fast path takes costs 0.34-0.76 µs, against 2.0-6.0 µs in the machine for the
  same command and state. Probe: the fastest of 4 × 8 copies of 20 self-play routes of 3-8
  squares.
- But in lineman self-play only 8 of 65 multi-square MOVE codes are plain Move actions. Of the
  rest:
  - 53 are blitz moves or other actions (`NotMoveAction`);
  - 2 are rushes;
  - 1 is a mover standing up.
- So self-play shows no measurable change. `--speed` (one square per decision) shows no
  regression: P against M gave 143.2 / 139.3 ns, then 138.1 / 142.8 ns with the order
  reversed.

Kept for the Move routes. The next step would be BLITZ_MOVE routes, which need the blitz
sequence's constants.

### 3. The refused-trial compare (`fastpath.rs` `same_position`, `board.rs`)

- `legal::trial` compares the trial's copy with its source whenever no die rolled and the path
  kept. That is every refused trial.
- A new `Board::same_words` compares the board's arrays word by word, unused entries
  included. Equal words imply that every reader answers the same, so the per-slot and
  per-square readers run only when some word differs.
- The players are still compared (skipped when they share the table).
- Debug builds assert that the word answer equals the readers' answer (all ffb-fast tests in
  debug pass with it).
- `legal.rs` is unchanged: this goes further than skipping the compare and needs no proof
  from the machine.

Self-play (lineman 1-20, reps 20, `--kinds 1`, back to back, N then O, ns):

| kind | cmp | trial | legal_hot | change in legal_hot |
|---|---|---|---|---|
| TOTAL | 486 → 267 | 584 → 537 | 6,086 → 5,511 | −9.4 % |
| BlockRoll | 485 → 275 | 240 → 222 | 3,159 → 2,666 | −16 % |
| InitBlocking | 566 → 320 | 856 → 695 | 31,717 → 27,100 | −15 % |
| InitSelecting (declared) | 486 → 265 | 1,914 → 1,667 | 27,548 → 23,021 | −16 % |
| Pushback | 485 → 252 | 285 → 262 | 12,683 → 11,429 | −10 % |

The whole decision (start + legal + pick + apply) went from 9,983 to 9,806 ns.

Kept.

### Parity of the kept state (exe P)

- Tests:
  - ffb-fast: 1,503 passed and 6 ignored, plus 3 source checks, in release and in debug;
  - ffb-fast-bridge: 102 passed, 6 ignored, plus 2;
  - ffb-fast-start: 7;
  - ffb-fast-io: 2.
- The bridge's random codec test had to change. With fewer random draws per used set it met
  a Furious Outburst marker (dodge 255) next to an entry on one of its derived squares. A
  real position never holds that (`insert_derived` removes such entries). After the codec's
  coordinate sort, the expansion kept the other copy. The random dodge now stays below the
  marker (test only; the conversion files are hashed without their tests).
- `--verify-fastpath`, 0 mismatches:
  - lineman (18,885 decisions, fast path 87.5 %);
  - nurgle_sk mirror (9,548, 82.6 %);
  - the star games (108,986, 6.9 %).
- The ten sets from a private copy of cache2's keys (`D:/ffb_fast/cache_p3`, so the
  reconversions are not written into cache2), with `--ledger` (output
  `D:/ffb_fast/runs_start/p3_<set>`). Every set: 0 differences, 0 panics, 0 OUTs, every game
  reconverted, 0 recorded:

| Set | Games | Decisions | Slow key | Wall (reconverting) |
|---|---|---|---|---|
| full | 13,612 | 10,310,090 | afd7d2349f4804c7 | 2,078.3 s |
| bias | 492 | 339,903 | 272028726c010ea3 | 60.9 s |
| skill_dir | 862 | 655,604 | 4853473c7b1ad82f | 78.5 s |
| options | 1,000 | 762,361 | afd7d2349f4804c7 | 116.2 s |
| star | 6,560 | 4,994,937 | 4853473c7b1ad82f | 1,197.8 s |
| inducement | 200 | 149,218 | 62a655452a506c17 | 39.5 s |
| inducement_same | 20 | 14,177 | bc19aeec3e03148e | 4.1 s |
| forced | 720 | 497,443 | b3585cd9e60bf3b6 | 107.2 s |
| forced2 | 760 | 534,282 | 62a655452a506c17 | 117.6 s |
| options2 | 280 | 228,187 | 62a655452a506c17 | 50.9 s |

- The conversion key is now `2a7ecf0131a1b9ef` (was `955629022686dde5`). It changed through
  `state.rs`, `board.rs` (the new reader), `codec.rs` and `convert.rs`. The slow keys did not
  change.
  - A run's slow key also hashes its `FFB_*` variables. `fast-bench` sets `FFB_TEAMS_DIR` and
    `FFB_STARS_DIR` itself, so a run that sets them by hand gets a new key and records again.
- `--legal-oracle` on skill_dir (from cache_p3): 655,160 checks, 655,153 equal, 0 missing,
  7 extra unported (as L and m31).
- Scope engine self-play (`k1_scope.txt`, 200 games): 44,111 decisions, 0 differences.
- Engine self-play (`f1_matchups18`, 720 games, `--legal-engine-selfplay --no-cache`):
  157,796 decisions, 0 differences, 0 panics.

### What is left in `legal()` (from routes.rs, moves.rs, fastpath.rs)

From the O run, `legal_hot` per decision:
- **InitMoving: 19.4 µs.**
  - The route search takes 3.4 µs (169 cells, 7.5 layers).
  - The first-step trials take 4.2 × 1.5 µs.
  - Most of the rest is writing and filtering the 234 codes (`filter_from`), including the
    move squares (`move_sq_ns` 83).
- **InitBlocking: 27 µs; InitSelecting declared: 23 µs.** Both are mostly trials (23 and 66,
  at 0.7-1.7 µs).
- **ApplyKickoffResult: 150 µs**, 216 trials. It is 0.4 % of decisions but 10 % of `legal()`
  time.

The Position copy in each `moves` call (legal.rs, not edited, for the legal lane). The current
code is:

```rust
        if regular && !check {
            let mut squares = *pos;                                   // 3,496 B copy
            if crate::moves::update_move_squares(&mut squares, false).is_ok() {
                for (d, (dx, dy)) in routes::DIRS.into_iter().enumerate() {
                    let t = from.add(dx, dy);
                    ok[d] = squares.move_squares.as_slice().iter().any(|m| m.c == t);
                }
```

The proposed hunk:

```rust
        if regular && !check {
            let mut squares = crate::state::MoveSquares::EMPTY;
            if crate::moves::move_squares_into(pos, false, &mut squares).is_ok() {
                for (d, (dx, dy)) in routes::DIRS.into_iter().enumerate() {
                    let t = from.add(dx, dy);
                    ok[d] = squares.as_slice().iter().any(|m| m.c == t);
                }
```

The jumping branch above it needs the same change (`let mut squares = *pos;` before
`update_move_squares(&mut squares, true)`). Making it work:
- `move_squares_into` would be `moves::move_squares_update` with the result written into a
  separate `MoveSquares` (`&Position` in, no Position written).
- `update_move_squares` would then be that call plus the store into `pos.move_squares`.
- The FO marker insert (`insert_derived`) reads the held squares, so the new function takes
  the held list as input.
- `moves.rs` is the fast lane's, `legal.rs` the legal lane's.

Expected gain: about 40-45 ns per mover list (the copy). That is under 0.3 % of an InitMoving
list, so it is low priority. The trial count is where the time is.

### Not done in round 3

- Item 4 (target-cpu), one first pair only. Build:
  - `RUSTFLAGS=-Ctarget-cpu=x86-64-v3`, into `D:/ffb_fast/target_start_cpu`, saved as
    `p3_bench_P_v3.exe`;
  - no cache use, and no parity run on that build.

  Lineman self-play (reps 20, `--kinds 1`), back to back with P, TOTAL row:

  | column | P | v3 | change |
  |---|---|---|---|
  | `legal_hot` | 5,156 | 4,965 | −3.7 % |
  | route search | 6,609 | 6,102 | −8 % |
  | `move_sq` | 55 | 36 | |
  | hash | 226 | 212 | |
  | copy | 131 | 103 | |
  | apply_hot | 356 | 346 | |

  The wall ns/decision of the same runs moved the other way (8,959 against 9,575; one run
  each, noisy). The FMA/float check (the oracle and live `--legal` runs on the v3 build) is
  not done. Needed: more pairs, `--speed`, and a parity run with its own cache.
- Item 5 (PGO) and item 6 (scaling 1/2/4/8): no time left after the parity runs. The plan and the install step are as in round 2. For shipping target-cpu, the
  smallest change is to leave `-Ctarget-cpu` out of the slow key in build.rs: the engine's
  results do not depend on it, and LLVM forms no FMA without fast-math flags.

## Round 4 (12-27): the legal lane merged, fewer and cheaper trials in `legal()`

`origin/fast-core-legal` merged into fast-core-start (clean merge, local commit). Executables
under `D:/ffb_fast/runs_start/`:
- `p4_bench_A.exe`: the merge, as merged;
- `p4_bench_B.exe`: A plus trial counters (`Scratch::refused`, `rolled`, `trial_ticks`);
- `p4_bench_C.exe`: B plus the kick-off player sets;
- `p4_bench_D.exe`: C plus the activation masks and the trial machine copy;
- `p4_bench_F.exe`: D plus the team-mate throw snapshot;
- `p4_bench_G.exe`: the kept state (F without the temporary section probes).

### Where the trials were (exe B, `--kinds 1`: one counted and timed `legal()` per decision)

`ns/trial` is the time inside `trial` (copy + apply + compare), read off the time stamp
counter. `rolled` counts accepted trials that drew a die.

k1_scope (200 games, 45,003 decisions):

| kind | share of `legal()` | legal_hot ns | trials | refused | rolled | ns/trial | trial time |
|---|---|---|---|---|---|---|---|
| InitThrowTeamMate | 41.7 % | 106,958 | 57.8 | 0 | 55.8 | 1,843 | 96 % |
| InitSelecting (select) | 13.9 % | 5,626 | 0.8 | 0.8 | 0 | | 14 % |
| BlockRoll | | 2,643 | 9.0 | 1.3 | 1.3 | 295 | 93 % |
| InitBlocking | | 29,080 | 23.4 | 1.0 | 20.4 | 1,233 | 97 % |
| InitSelecting (declared) | | 45,154 | 61.9 | 4.4 | 7.7 | 550 | 74 % |
| ApplyKickoffResult | | 143,876 | 273.7 | 0.8 | 15.6 | 466 | |
| Pushback | | 11,352 | 50.6 | 0 | 0 | 217 | 92 % |
| TOTAL | 100 % | 9,818 | 9.9 | 0.9 | 3.5 | 807 | 78 % |

Lineman 1-20 (reps 10, exe A): legal_hot TOTAL 5,124-5,373 ns. ApplyKickoffResult 175 µs
(218 trials, 14 % of the time) on 0.4 % of the decisions; InitSelecting (select) 4.6 µs with
no trials (21 %); BlockRoll 2.5 µs (9 trials, 18 %).

Refused trials are rare (0.9 of 9.9 a decision). Most trials are accepted, and most of those
drew a die: the cost is the trial count and the length of the run after a die is drawn, not
the compare.

### Changes (legal.rs, kickoff.rs; neither is in a cache key)

1. **The kick-off player sets** (`Lister::filter_kickoff_sets`, ApplyKickoffResult's
   KICKOFF_CHOICE in the regular turn mode, direct arm). `apply_kickoff_result::command`
   reads a set only through: empty or not; `selected_word` (none: unported); for a Solid
   Defence its size against `allowed` (more: unported). Every other effect is the same for
   each set of a class: the chosen players boxed, or the others' activation taken. So the
   lister decides the unported sets by the step's own predicates (`chosen_bits`, made `pub`,
   and `selected_word`) and tries one set per class (empty, valid non-empty). The other sets
   take that outcome (`put_alike`: debug builds and the oracle try each set).
   Lineman: 218 → 21.8 trials, 153 → 24 µs.
2. **The activation masks** (`activations_direct`): the slot loop walks the bits of the
   players on the pitch. `composite_target` is read off masks built once: the standing players
   once a decision; the others one step and up to two steps away once a player. The order of
   the codes is unchanged, and debug builds compare each mask bit with `composite_target`.
3. **The trial's machine** (`Scratch::m2`): `trial` copies the live stack entries into a
   machine kept in the scratch (`Machine::copy_from`) instead of copying the whole 3,368-byte
   machine. All trials get cheaper: BlockRoll 307 → 287 ns a trial.
4. **The team-mate throw snapshot** (InitThrowTeamMate, a square in range, direct arm).
   Before: one band trial, and when that trial went past the throw (the usual case), a whole
   trial per square. Now each band is run once up to the throw:
   - a rule set `UpToThrow` is Bb25 with StepThrowTeamMate unported, so the run halts just
     before that step starts;
   - this snapshot is kept only when the run got there and holds the square as
     `pass_coordinate`;
   - each square of the band then runs from a copy of the snapshot with its own coordinate
     (`trial_from_throw`, `run_tailed`) and is judged as a trial is;
   - a continuation that stops with the throw not made still sets the band outcome, as
     before.

   Debug builds try every square in full and assert the same outcome. A debug self-play of
   the 200 k1_scope games passed with every assert on. 1,843 → 1,473 ns a trial.

### Before and after (`legal_hot`, ns per decision, TOTAL row; `--kinds 1`, one thread)

Back to back on a quieter machine, during the work:

| set | before | after | change |
|---|---|---|---|
| lineman 1-20, reps 10 | A 5,373 | C 4,828, D 4,594 (G's code) | −14.5 % |
| k1_scope, 200 games | B 9,818 | D 9,225, E 8,519, F 8,474 (G's code) | −13.7 % |

The final pairs, A and G alternated (A G, then G A). The machine was loaded by the full
`--legal` run and other lanes, about 1.5× slower:

| set | A | G | A | G | mean A → G |
|---|---|---|---|---|---|
| lineman | 8,002 | 6,651 | 8,070 | 6,843 | 8,036 → 6,747 (−16 %) |
| k1_scope | 15,564 | 13,234 | 15,504 | 13,539 | 15,534 → 13,387 (−14 %) |

Per kind (k1_scope, quiet run, B → F): InitThrowTeamMate 106,958 → 88,724; ApplyKickoffResult
143,876 → 23,855 (273.7 → 21.6 trials); BlockRoll 2,643 → 2,476. Lineman: ApplyKickoffResult
153,110 → 21,130.

Lineman is under 5 µs on the quiet machine (4,594). k1_scope is cut by about 14 % in
`legal_hot`. The legal lane's 24 µs for k1 was `legal_ns` with 5 threads on a shared machine;
the same column here went 11,099 → 10,584 single-threaded. What is left there is the trials
that draw a die (3.4 a decision, more than 1 µs each at InitThrowTeamMate and InitBlocking),
and those cannot be cut without proving that nothing later is unported.

What a trial costs after a die is drawn (a team-mate throw that lands, a block that resolves)
is the run to the next decision, and that is the same work the chosen command will do. An
accepted trial that rolled could stop at the die if nothing later could be unported. That
cannot be proved for every path, and the lists must keep the unported exclusions, so it is
not done.

### Parity of the kept state (exe G)

- Tests:
  - ffb-fast: 1,510 passed and 6 ignored, plus 3, in debug (the new asserts included) and in
    release;
  - ffb-fast-bridge: 102 passed, 6 ignored, plus 2 (release);
  - ffb-fast-start: 8 passed, 1 ignored;
  - ffb-fast-io: 2.
- `--legal-oracle` skill_dir (cache_p3, 0 recorded): 655,160 checks, 655,153 equal,
  0 missing, 7 extra unported, 0 differences. The same as the legal lane's final numbers.
- `--legal` (cache_p3, every game a hit, 0 recorded, 0 reconverted; conversion key
  `2a7ecf0131a1b9ef`, unchanged by the merge):

| set | decisions | differences | agent misses | sound_refused |
|---|---|---|---|---|
| skill_dir | 655,604 | 0 | 0 | 0 |
| forced | 497,443 | 0 | 0 | 0 |
| forced2 | 534,282 | 0 | 0 | 0 |
| full | 10,310,090 | 0 | 0 | 0 |

  full: 13,612 games, 0 panics, 0 OUTs, wall 1,406 s; listed 10,290,455, unsupported 19,616,
  overflow 19. The legal lane's q1_b had 1 miss on full; this run has none.

  forced2 also ran on exe A (the merge only). Every list column is equal: listed 532,631,
  unsupported 1,534, overflow 117, sound_ok 215,279,494, sound_unported 608, avg_n 404.2. Only
  avg_trials (11.2 → 11.0) and the times differ.
- Engine self-play (`--legal-engine-selfplay --no-cache`, agent random): k1_scope 200 games,
  44,062 decisions, 0 differences; f1_matchups18 720 games, 158,326 decisions, 0 differences,
  0 panics.
- `--verify-fastpath`, 0 mismatches: lineman (18,885 decisions), nurgle_sk mirror (9,548), the
  star games (108,986).

### Item 4: target-cpu x86-64-v3 (round 3's open checks)

- Build: `RUSTFLAGS=-Ctarget-cpu=x86-64-v3`, into `D:/ffb_fast/target_start_cpu`, saved as
  `p4_bench_G_v3.exe` (the G sources). It was used with no cache: the slow key hashes
  RUSTFLAGS.
- FMA/float check. `llvm-objdump -d` (the gnu toolchain's llvm-tools) over both executables:
  0 `vfmadd`/`vfmsub`/`vfnmadd` instructions in either. The v3 build has 87,616 ymm lines
  against 125 in G, so AVX2 is used, but LLVM contracts no multiply-add, because Rust gives it
  no fast-math or contract flags. The float results cannot differ from the plain build.
- Parity of the v3 build:
  - engine self-play k1_scope: 44,062 decisions, 0 differences;
  - engine self-play f1_matchups18: 158,326 decisions, 0 differences;
  - `--verify-fastpath` lineman: 0 mismatches.

  The decision counts are the same as G's.

### Item 5: PGO

- The windows-gnu toolchain cannot instrument: its std has no `profiler_builtins` (`E0463` on
  the first crate).
- What worked:
  - `llvm-tools` was added to the non-active `stable-x86_64-pc-windows-gnu` toolchain only;
  - both toolchains are rustc 1.95.0 with LLVM 22.1.2, so the msvc build instruments
    (`-Cprofile-generate`, `D:/ffb_fast/target_pgo_gen`);
  - the gnu `llvm-profdata` merges the profile;
  - the msvc build uses it (`-Cprofile-use=D:/ffb_fast/pgo_merged.profdata`,
    `D:/ffb_fast/target_pgo_use`), saved as `p4_bench_G_pgo.exe`.
- Training: lineman self-play (reps 3), k1_scope self-play, lineman `--speed` (reps 3).
- Parity of the PGO build:
  - engine self-play k1_scope: 44,062 decisions, 0 differences;
  - `--verify-fastpath` lineman: 0 mismatches.

### Timing of the three builds (items 4 and 5)

Lineman self-play, 1-20, reps 20 (94,460 decisions a run), end to end (start + legal + pick +
apply, one thread). Three rounds, the order rotated (G V P, P V G, V G P). The machine was
shared with the full `--legal` run (5 threads) and other lanes, so the absolute numbers are
high. All builds ran under the same load.

| build | run 1 | run 2 | run 3 | mean ns/decision | change |
|---|---|---|---|---|---|
| G (plain release) | 11,879 | 12,502 | 11,888 | 12,090 | |
| G_v3 (x86-64-v3) | 12,609 | 12,749 | 13,641 | 13,000 | +7.5 % |
| G_pgo (PGO) | 9,429 | 10,910 | 11,060 | 10,466 | −13.4 % |

- target-cpu v3 is not faster end to end (round 3 saw the same in its wall numbers). It is
  not worth a key change.
- PGO is the one build-level gain. Shipping it needs:
  - a training run in the build;
  - the slow cache key to leave `-Cprofile-use` out (the engine's results do not depend on it);
  - llvm-tools, here taken from the gnu toolchain.

### Not done in round 4

- The `move_squares_into` hunk (d). Its expected gain is about 40 ns per mover list, under
  0.3 % of InitMoving. The time went to the trial count instead.
- InitSelecting (select): 4.6-5.6 µs with almost no trials. It is the per-player loop over
  the 35 declarations (the masks took the target loops out of it). A per-decision table of
  the declarations that pass `limits::allows`, and a per-player skill mask, would cut more;
  not measured.
- BlockRoll (9 trials, 0.3 µs each) and InitBlocking (23 trials, 20 of them accepted with
  dice): the command runs the whole block, so there is no exact predicate short of the run.
- Core scaling at 1/2/4/8 threads (3): the machine stayed at 53-100 % load (other lanes and
  the full `--legal` run), so a scaling figure would not mean anything. Not run.
