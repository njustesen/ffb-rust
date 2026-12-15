# Parity suite review, 2026-12-15 (for approval)

Asked by the user: do we need all the suites, do they overlap, should some go, must everything
run every time, must Java run every time.

**Status 12-15 20:40:** the user answered "Consider this going forward". Applied: steps 2, 3, 4, 7
(written into `TEST_STRATEGY.md`); steps 1 and 5 and the fix-round script are in progress (an
agent). Step 6 (recorded Java logs, relaxing two earlier rules) is put to the user as an explicit
question and not applied. The running U1.8 chain (cert32h) finishes as the U1.8 baseline; its
reds are fixed in fix rounds, not a new cert. The cert29 cross view was stopped at 2,513 / 4,012
(0 BAD).

**Update 12-15 late evening:** section 8 revises the proposal after cert29 and the cert30 BC set.
It is proposed, not applied; `TEST_STRATEGY.md` is unchanged by it. It also corrects the line
above: the cert29 cross view has one BAD cell.

## 1. What a certification is today

Wall times are cert27's chain (5 workers, `cert27_chain.log`). The views and the BC set ran
outside that chain.

| suite | cells x seeds | games | wall time | reds in cert26 / cert27 |
|---|---|---:|---:|---|
| star | 4,012 x 2 | 8,024 | 2 h 50 | 5 / 2 |
| cross | 4,012 x 2 | 8,024 | 2 h 23 | 0 / 0 |
| options | 129 x 10 | 1,290 | 53 min | 1 (a bug star had already shown) / 0 |
| replay | 150 replays | 150 | 31 min | 0 / 0 |
| skill | 118 x 10 | 1,180 | 16 min | 1 / 0 |
| bias | 330 x 2 | 660 | 10 min | 0 / 0 |
| mirror | 330 x 2 | 660 | 9 min | 0 / 0 |
| **chain total** | | **19,988** | **7 h 12** | |
| view mirror / cross / star | 330 x 2, 4,012 x 1, 4,012 x 1 | 8,684 | about 4 to 5 h (cert23, cert24) | not run since cert24 |
| BC set | 1,000 games | 1,000 | not measured here | 23 on cert25's binaries |
| gui_check | scripted scenarios | | not measured here | 4 on cert24, fixed |

Three findings:

1. **Star and cross are 73 % of the chain, and they are the same schedule.** Both play the same
   4,012 match-ups (the per-edition counts are identical: 812 / 1,560 / 1,640 cells). Star adds a
   hired star to each side. In cert26 and cert27 cross found nothing in 16,048 games; star found 7.
2. **The chain got about 2.5 times slower per cell in two days.** cert24 played the star suite
   in 1 h 08 and cross in 1 h 11 (6 workers). cert27 took 2 h 50 and 2 h 23 (5 workers). Between
   them came the EVENTS, STACK and ACTIONS comparisons (U0.1, U6.2), and the machine was shared
   with the BC set and with agents. Which of these costs the time has not been measured.
3. **The chain is being re-run far too often.** Certs went from cert24 to cert30 between 12-13
   and 12-15. Each one found a handful of reds, they were fixed, and a whole new chain was frozen
   and started. `TEST_STRATEGY.md` already says "no re-running a whole suite because one cell was
   red"; the cert loop does exactly that one level up. This, more than any single suite, is why
   it feels slow.

## 2. Do we need all of them? Overlaps

| suite | unique reach | verdict |
|---|---|---|
| star | every star player; the same match-ups as cross | keep at 2 seeds |
| cross | the 4,012 match-ups without stars | **overlaps star; cut to 1 seed** |
| mirror | 3 agent scales (0, 1.0, 1e6); the only suite at scales 0 and 1e6 | keep (9 min) |
| bias | the mirror cells with the coverage bias | keep (10 min) |
| skill | squads built so each skill fires | keep (16 min) |
| options | one game option per cell | keep; run it on several workers, it is serial today |
| replay | real coaches' games | keep (31 min) |
| BC set | games played by the model; the best bug finder per game right now | keep |
| view cross, view star | plays the cross and star cells a second time to compare client views | **drop from the cert; run only when server or view code changed** |
| view mirror | the same on 330 cells | keep in the cert as the view check |

Nothing should be deleted outright. Two things are redundant at their present size: cross at 2
seeds, and the cross and star views as a separate second pass.

## 3. Do we need to run everything every time? No

Proposed levels (the first two exist; the third is the change):

| level | what | when |
|---|---|---|
| smoke | 15 games + the match-ups that exercise the change | every backlog item (unchanged) |
| re-check | the red cell, 2 to 5 seeds | after its fix (unchanged) |
| **fix round** | every cell that was red in the open cert, plus mirror, bias and skill (35 min together) | after a batch of fixes, **instead of a new cert** |
| certification | the full chain, as cut down in section 2 | only at a real milestone: the end of a backlog group (U1.5, U8.1), before a merge to main |

A cert stays "open" while its reds are fixed and re-checked on the head. A new full chain starts
only at the next milestone, not because the last one had reds.

## 4. Do we need to run Java every time? Only for new seeds

Java's side of a cell is fixed by the jar, the cell, the seed and the flags. `ffb-parity` already
has `--reuse-java`, which skips the JVM when a fingerprint proves the logs on disk came from the
same inputs. The replay tapes and the BC set already work this way: Java records once, Rust
replays.

What stops us using it in the suites is the 2026-12-05 rule "one unique seed per run": new seeds
mean Java has nothing recorded. So this is a decision for the user:

- **Option A (recommended): a recorded fix-round set.** The fix round of section 3 plays a fixed
  set of seeds whose Java logs are kept per jar. Rust-only, so it can run after every fix batch.
  The certification keeps fresh seeds and runs Java, as now. The recorded set is re-recorded
  whenever the jar changes (the fingerprint refuses a stale one).
- **Option B: no change.** Java runs for every game; the saving then comes only from sections 2,
  3 and 5.

Caveat for A: the jar has changed at almost every cert lately, because harness fixes
(`ffb-ai`) are in the same jar as the oracle. A recorded set pays off once the harness is quiet.
I have not measured how much of a cell's time is Java; step 1 below does.

Option A relaxes two earlier decisions and needs an explicit yes: unique seeds (2026-12-05), for
the fix round only, and "no recorded test cases" (2026-12-04), in the narrow sense of cached
Java logs for existing suite cells.

## 5. Steps, in order

| # | step | saves | needs approval |
|---|---|---|---|
| 1 | Measure one star worker for 100 cells: Java time, Rust time, compare time, with and without the ACTIONS / EVENTS / STACK compare. Fix what the 2.5x is. | up to about 3 h per chain | no (measurement) |
| 2 | Stop the cert-per-fix loop: introduce the fix round, keep a cert open until the next milestone. Write it into `TEST_STRATEGY.md`. | most of the time spent since 12-13 | **yes** (changes the strategy) |
| 3 | Cross from 2 seeds to 1. | about 1 h 10 per chain | **yes** (a fixed suite size) |
| 4 | View cross and view star out of the cert; run them when `ffb-server` or the view code changed. View mirror stays. | about 4 h per cert | **yes** |
| 5 | Options suite on several workers. | about 40 min per chain | no |
| 6 | Recorded Java logs for the fix round (section 4, option A). | fix round becomes Rust-only | **yes** (two earlier rules) |
| 7 | BC set: 1,000 games at a certification, 200 in between. | not measured | **yes** |

With steps 1 to 5 a certification is roughly 3 to 4 hours instead of 11 to 12, and it runs a few
times per backlog group instead of several times a day.

## 6. What this gives up

- Cross at 1 seed: half the star-less games. Accepted risk: a difference that only shows without
  a star on the pitch and only on the dropped seed.
- No cross / star views in the cert: a client-view difference in a cell outside the 330 mirror
  cells is found only when the view suites next run.
- A recorded fix round does not find a difference on a seed outside the set. The certification,
  on fresh seeds, still does.

## 7. Not checked for this review

- The share of a cell's time that is Java.
- The wall time of the BC set and of `gui_check`.
- What cert28 to cert30 found (the table uses cert26 and cert27). Section 8 adds cert29 and the
  cert30 BC set.

## 8. Revision after cert29 and the cert30 BC set (12-15 late evening, for approval)

What the newer runs showed (`cert_tally.py cert29`, `cert_tally.py cert30`):

| run | result |
|---|---|
| cert29 mirror, cross, star, bias, skill, options, replay | all green |
| cert29 view mirror, view star | green |
| cert29 view cross | stopped; 1 BAD in the cells judged |
| cert30 BC set | 5 reds in 214 games judged (209 green) |

**Unchanged.** Cross at 1 seed (cross green in cert26, cert27 and cert29), no cert per fix, cross
and star views out of the cert.

**Three changes proposed:**

| # | change | why |
|---|---|---|
| 8a | The fix round also plays about 100 BC games. The BC set stays at 1,000 at a certification. | On cert29 the game suites found nothing; the BC set found 5 reds in 214. The fix round as written (red cells, mirror, bias, skill) is built from the suites that find the least. |
| 8b | A shorter time limit per BC game. | One of the five cert30 reds is a game that ran 3,600 s without finishing. The right limit is not measured; the finished games in the verdicts took 65 to 387 s. |
| 8c | Two oracle points: the full chain runs on the head jar only. The 3.2.0 jar gets a fix-round-sized check (mirror, bias, skill, replay suite at its own profile). | The review assumed one jar. `UPSTREAM_BACKLOG.md` says both oracle points stay green after every group; taken literally that doubles every cert. cert29 already certified the suites on 3.2.0. |

8c changes a ground rule of §U and needs an explicit yes.

**Step 6 (recorded Java logs): hold.** Recommended in section 4; now deferred until step 1 has
measured how much of a cell's time is Java. Two jars mean two recorded sets, and the head harness
was still being changed on 12-15, which invalidates a recorded set each time.

**Handled 12-15 ~20:50 (lead):** 8a and 8b are with the agent doing steps 1 and 5 (fix_round.py
plays ~100 BC games; bc_set.py gets a time limit derived from the measured finished-game times).
The user then: "You don't need my explicit yes. Make your own best judgement." **8c decided yes**
(recorded in `UPSTREAM_BACKLOG.md` ground rules and `TEST_STRATEGY.md`). **Step 6 decided later**,
from step 1's measurement of the Java share and once the head harness stops changing.

**Step 1 measured (12-15 21:30, agent, branch merged):** a star cell is about 52 % Java, 42 % Rust,
2.6 % comparisons; ACTIONS / EVENTS / STACK cost about 0.08 s a cell (~2 %). The 2.5x was machine
load, not code: the cert26 and cert27 binaries take the same time per cell under the same load;
cert27's star run hit windows where Java and Rust were both 2-7x slower while a BC set ran beside
it. One harness fix (stack digest only for logged decisions, Rust -5 %). Steps 3, 5, 8a, 8b and
`scripts/fix_round.py` are in (cross `fresh:1`, `options_gate.py --workers`, BC game limit
1,200 s). **Step 6 decided: not now.** Rust-only would save about half of a ~35-minute fix round,
but the head jar changed twice on 12-15 and each change invalidates a recorded set; revisit when
the harness has been quiet for a cert. Lesson for scheduling: don't stack a BC set and agents on a
full chain when its wall time matters. The BAD cell below is with the agent on the cert32h reds.

**To re-check, not to drop:** the cert29 cross view's BAD cell,
`bb2020_necromantic_vs_ogre`, seed 1301269 (`D:/ffb_view_cert29_cross/summary.txt`). Its PARITY,
REPORTS and EVENTS lines differ, so it is a game difference and not a view-only one. The status
line at the top says 0 BAD. It belongs in the next fix round on the head.
